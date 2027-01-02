//! Reads and changes the settings of Windows, for the user of the session only: nothing here asks for an
//! administrator.

use std::ffi::c_void;
use std::path::PathBuf;

use azos_core::settings::{
    self, Change, Computer, Devices, Display, Drive, From, Idle, Keys, Mode, Pointer, Power, Program,
    Settings, Startup,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{E_FAIL, HLOCAL, LPARAM, LocalFree, WIN32_ERROR, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CDS_TEST, CDS_TYPE, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
    DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICEW, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH,
    ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplayDevicesW, EnumDisplaySettingsW,
};
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
    eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Power::{
    PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex, PowerSetActiveScheme,
    PowerWriteACValueIndex, PowerWriteDCValueIndex,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::SystemServices::{
    GUID_SLEEP_SUBGROUP, GUID_STANDBY_TIMEOUT, GUID_VIDEO_POWERDOWN_TIMEOUT, GUID_VIDEO_SUBGROUP,
};
use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, HWND_BROADCAST, SM_SWAPBUTTON, SMTO_ABORTIFHUNG, SPI_GETDESKWALLPAPER,
    SPI_GETKEYBOARDDELAY, SPI_GETKEYBOARDSPEED, SPI_GETMOUSE, SPI_GETMOUSESPEED, SPI_GETWHEELSCROLLLINES,
    SPI_SETDESKWALLPAPER, SPI_SETKEYBOARDDELAY, SPI_SETKEYBOARDSPEED, SPI_SETMOUSE, SPI_SETMOUSEBUTTONSWAP,
    SPI_SETMOUSESPEED, SPI_SETWHEELSCROLLLINES, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SW_SHOWNORMAL,
    SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageTimeoutW,
    SystemParametersInfoW, WM_SETTINGCHANGE,
};
use windows::core::{Error, GUID, HSTRING, PCWSTR, PWSTR, Result, w};
use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE, Type};

use crate::com::Com;

/// What cannot be read stays empty.
pub fn read() -> Settings {
    let _com = Com::multithreaded();
    let theme = |name| {
        let key = CURRENT_USER.open(THEME);
        key.and_then(|k| k.get_u32(name)).unwrap_or(1) != 0
    };
    Settings {
        dark: !theme("AppsUseLightTheme"),
        transparency: theme("EnableTransparency"),
        wallpaper: wallpaper().ok().filter(|path| !path.is_empty()),
        speakers: devices(eRender).unwrap_or_default(),
        microphones: devices(eCapture).unwrap_or_default(),
        displays: displays(),
        pointer: pointer().unwrap_or_default(),
        keys: keys().unwrap_or_default(),
        power: power().ok(),
        drives: drives(),
        startup: startup(),
        programs: programs(),
        computer: computer(),
    }
}

pub fn apply(change: &Change) -> Result<()> {
    let _com = Com::multithreaded();
    match change {
        Change::Dark(on) => {
            let key = CURRENT_USER.create(THEME)?;
            for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
                key.set_u32(name, u32::from(!on))?;
            }
            tell_theme();
            Ok(())
        }
        Change::Transparency(on) => {
            CURRENT_USER
                .create(THEME)?
                .set_u32("EnableTransparency", u32::from(*on))?;
            tell_theme();
            Ok(())
        }
        Change::Wallpaper(path) => {
            let path = HSTRING::from(path);
            set(SPI_SETDESKWALLPAPER, 0, path.as_ptr().cast_mut().cast())
        }
        Change::Speaker(id) | Change::Microphone(id) => use_device(id),
        Change::Display(id, mode) => use_mode(id, *mode, false),
        Change::KeepDisplay(id, mode) => use_mode(id, *mode, true),
        Change::Pointer(wanted) => set_pointer(*wanted),
        Change::Keys(keys) => {
            set(SPI_SETKEYBOARDDELAY, keys.delay, std::ptr::null_mut())?;
            set(SPI_SETKEYBOARDSPEED, keys.speed, std::ptr::null_mut())
        }
        Change::Power(power) => set_power(*power),
        Change::Startup(app) => set_startup(app),
        Change::Uninstall(program) => uninstall(program),
    }
}

// The theme and the wallpaper

const THEME: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// The apps read the theme again.
fn tell_theme() {
    // SAFETY: a constant text. The answer does not matter, and an app that hangs is not waited for.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            200,
            None,
        );
    }
}

fn wallpaper() -> Result<String> {
    let mut path = [0u16; 1024];
    get(SPI_GETDESKWALLPAPER, path.len() as u32, path.as_mut_ptr().cast())?;
    Ok(text(&path))
}

/// Up to its zero.
fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn get(what: SYSTEM_PARAMETERS_INFO_ACTION, size: u32, into: *mut c_void) -> Result<()> {
    // SAFETY: the callers give the room that `what` fills.
    unsafe { SystemParametersInfoW(what, size, Some(into), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }
}

/// Now, and for the next sessions.
fn set(what: SYSTEM_PARAMETERS_INFO_ACTION, number: u32, value: *mut c_void) -> Result<()> {
    // SAFETY: the callers give what `what` reads.
    unsafe { SystemParametersInfoW(what, number, Some(value), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }
}

// The sound

fn enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: COM is started by the callers.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn devices(flow: EDataFlow) -> Result<Devices> {
    let take = |id: PWSTR| {
        // SAFETY: a text of Windows, which is ours to free.
        unsafe {
            let copy = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0 as *const c_void));
            copy
        }
    };
    let enumerator = enumerator()?;
    let mut all = Vec::new();
    // SAFETY: COM calls on this thread.
    unsafe {
        let found = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for i in 0..found.GetCount()? {
            // One may leave meanwhile.
            let device = || {
                let device = found.Item(i)?;
                let name = device
                    .OpenPropertyStore(STGM_READ)?
                    .GetValue(&PKEY_Device_FriendlyName)?;
                Ok::<_, Error>((take(device.GetId()?), name.to_string()))
            };
            all.extend(device());
        }
        let used = enumerator.GetDefaultAudioEndpoint(flow, eMultimedia);
        let used = used.and_then(|device| device.GetId()).map(take).ok();
        Ok(Devices { all, used })
    }
}

/// Windows has no public call to choose the device. This one is what its own sound panel uses, the same since
/// Windows 7.
mod policy {
    // The names of Windows; the methods before the last one only hold their place.
    #![allow(non_snake_case, clippy::missing_safety_doc)]

    use windows::Win32::Media::Audio::ERole;
    use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, interface};

    pub const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        fn GetMixFormat(&self) -> HRESULT;
        fn GetDeviceFormat(&self) -> HRESULT;
        fn ResetDeviceFormat(&self) -> HRESULT;
        fn SetDeviceFormat(&self) -> HRESULT;
        fn GetProcessingPeriod(&self) -> HRESULT;
        fn SetProcessingPeriod(&self) -> HRESULT;
        fn GetShareMode(&self) -> HRESULT;
        fn SetShareMode(&self) -> HRESULT;
        fn GetPropertyValue(&self) -> HRESULT;
        fn SetPropertyValue(&self) -> HRESULT;
        pub fn SetDefaultEndpoint(&self, device: PCWSTR, role: ERole) -> HRESULT;
    }
}

fn use_device(id: &str) -> Result<()> {
    let id = HSTRING::from(id);
    // SAFETY: COM is started by the caller, and `id` outlives the calls.
    unsafe {
        let policy: policy::IPolicyConfig = CoCreateInstance(&policy::CLIENT, None, CLSCTX_ALL)?;
        let roles: [ERole; 3] = [eConsole, eMultimedia, eCommunications];
        roles
            .into_iter()
            .try_for_each(|role| policy.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok())
    }
}

// The displays

fn displays() -> Vec<Display> {
    let mut all = Vec::new();
    for i in 0.. {
        let mut device = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: `device` is a local that gives its size.
        if !unsafe { EnumDisplayDevicesW(None, i, &mut device, 0) }.as_bool() {
            break;
        }
        if !device.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) {
            continue;
        }
        let id = text(&device.DeviceName);
        let Some(used) = raw_mode(&id, ENUM_CURRENT_SETTINGS) else {
            continue;
        };
        let modes = (0..).map_while(|i| raw_mode(&id, ENUM_DISPLAY_SETTINGS_MODE(i)));
        // The ones that Windows itself offers: in full color, and not tiny.
        let modes = modes.filter(|m| m.dmBitsPerPel == 32 && m.dmPelsHeight >= 600);
        let mut modes: Vec<Mode> = modes.map(|m| mode(&m)).collect();
        modes.push(mode(&used));
        modes.sort_unstable_by(|a, b| b.cmp(a));
        modes.dedup();
        all.push(Display {
            name: format!("Display {}", all.len() + 1),
            id,
            mode: mode(&used),
            modes,
        });
    }
    all
}

fn raw_mode(display: &str, which: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: `mode` is a local that gives its size.
    unsafe { EnumDisplaySettingsW(&HSTRING::from(display), which, &mut mode) }
        .as_bool()
        .then_some(mode)
}

fn mode(raw: &DEVMODEW) -> Mode {
    Mode {
        width: raw.dmPelsWidth,
        height: raw.dmPelsHeight,
        rate: raw.dmDisplayFrequency,
    }
}

/// Kept, it comes back in the next sessions.
fn use_mode(display: &str, wanted: Mode, keep: bool) -> Result<()> {
    let raw = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY,
        dmPelsWidth: wanted.width,
        dmPelsHeight: wanted.height,
        dmDisplayFrequency: wanted.rate,
        ..Default::default()
    };
    let name = HSTRING::from(display);
    for how in [CDS_TEST, if keep { CDS_UPDATEREGISTRY } else { CDS_TYPE(0) }] {
        // SAFETY: `raw` and `name` outlive the call.
        let answer = unsafe { ChangeDisplaySettingsExW(&name, Some(&raw), None, how, None) };
        if answer != DISP_CHANGE_SUCCESSFUL {
            return Err(Error::new(E_FAIL, "the display does not take this mode"));
        }
    }
    Ok(())
}

// The mouse and the keyboard

fn number(what: SYSTEM_PARAMETERS_INFO_ACTION) -> Result<u32> {
    let mut number = 0u32;
    get(what, 0, (&raw mut number).cast())?;
    Ok(number)
}

/// Two thresholds, then whether the pointer goes faster past them.
fn acceleration() -> Result<[i32; 3]> {
    let mut mouse = [0i32; 3];
    get(SPI_GETMOUSE, 0, mouse.as_mut_ptr().cast())?;
    Ok(mouse)
}

fn pointer() -> Result<Pointer> {
    Ok(Pointer {
        speed: number(SPI_GETMOUSESPEED)?,
        precise: acceleration()?[2] != 0,
        // SAFETY: no pointer.
        left_handed: unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0,
        lines: number(SPI_GETWHEELSCROLLLINES)?,
    })
}

fn set_pointer(wanted: Pointer) -> Result<()> {
    let now = pointer()?;
    if wanted.speed != now.speed {
        // Here the number takes the place of the pointer.
        let speed = wanted.speed.clamp(1, 20) as usize;
        set(SPI_SETMOUSESPEED, 0, std::ptr::without_provenance_mut(speed))?;
    }
    if wanted.precise != now.precise {
        // What the box of Windows writes.
        let mut mouse = if wanted.precise { [6, 10, 1] } else { [0i32; 3] };
        set(SPI_SETMOUSE, 0, mouse.as_mut_ptr().cast())?;
    }
    if wanted.left_handed != now.left_handed {
        set(
            SPI_SETMOUSEBUTTONSWAP,
            u32::from(wanted.left_handed),
            std::ptr::null_mut(),
        )?;
    }
    if wanted.lines != now.lines {
        set(SPI_SETWHEELSCROLLLINES, wanted.lines, std::ptr::null_mut())?;
    }
    Ok(())
}

fn keys() -> Result<Keys> {
    Ok(Keys {
        delay: number(SPI_GETKEYBOARDDELAY)?,
        speed: number(SPI_GETKEYBOARDSPEED)?,
    })
}

// The power

/// The plan in use.
fn plan() -> Result<GUID> {
    let mut plan = std::ptr::null_mut();
    // SAFETY: on a success, `plan` is a copy that is ours to free.
    unsafe {
        PowerGetActiveScheme(None, &mut plan).ok()?;
        let copy = *plan;
        LocalFree(Some(HLOCAL(plan.cast())));
        Ok(copy)
    }
}

const SCREEN: (GUID, GUID) = (GUID_VIDEO_SUBGROUP, GUID_VIDEO_POWERDOWN_TIMEOUT);
const SLEEP: (GUID, GUID) = (GUID_SLEEP_SUBGROUP, GUID_STANDBY_TIMEOUT);

fn power() -> Result<Power> {
    let plan = plan()?;
    let minutes = |(group, setting): (GUID, GUID), plugged: bool| {
        let mut seconds = 0;
        let (plan, group, setting) = (
            Some(&raw const plan),
            Some(&raw const group),
            Some(&raw const setting),
        );
        // SAFETY: locals that outlive the calls.
        let read = unsafe {
            if plugged {
                PowerReadACValueIndex(None, plan, group, setting, &mut seconds)
            } else {
                WIN32_ERROR(PowerReadDCValueIndex(None, plan, group, setting, &mut seconds))
            }
        };
        // Less than a minute is not never.
        read.ok().map(|()| seconds.div_ceil(60))
    };
    let idle = |plugged| {
        Ok::<_, Error>(Idle {
            screen: minutes(SCREEN, plugged)?,
            sleep: minutes(SLEEP, plugged)?,
        })
    };
    Ok(Power {
        plugged: idle(true)?,
        battery: idle(false)?,
    })
}

fn set_power(power: Power) -> Result<()> {
    let plan = plan()?;
    let write = |(group, setting): (GUID, GUID), minutes: u32, plugged: bool| {
        let (group, setting, seconds) = (Some(&raw const group), Some(&raw const setting), minutes * 60);
        // SAFETY: locals that outlive the calls.
        let written = unsafe {
            if plugged {
                PowerWriteACValueIndex(None, &plan, group, setting, seconds)
            } else {
                WIN32_ERROR(PowerWriteDCValueIndex(None, &plan, group, setting, seconds))
            }
        };
        written.ok()
    };
    let now = self::power()?;
    for (idle, now, plugged) in [
        (power.plugged, now.plugged, true),
        (power.battery, now.battery, false),
    ] {
        if idle.screen != now.screen {
            write(SCREEN, idle.screen, plugged)?;
        }
        if idle.sleep != now.sleep {
            write(SLEEP, idle.sleep, plugged)?;
        }
    }
    // Windows reads the plan again.
    // SAFETY: a local that outlives the call.
    unsafe { PowerSetActiveScheme(None, Some(&plan)) }.ok()
}

// The drives

pub fn drives() -> Vec<Drive> {
    // SAFETY: no argument.
    let there = unsafe { GetLogicalDrives() };
    let letters = ('A'..='Z')
        .enumerate()
        .filter(|(i, _)| there & (1 << i) != 0)
        .map(|(_, letter)| letter);
    letters.filter_map(drive).collect()
}

/// A disk or a key; `None` for a network, which may take long to answer.
fn drive(letter: char) -> Option<Drive> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    let root = HSTRING::from(format!("{letter}:\\"));
    let (mut name, mut size, mut free) = ([0u16; 64], 0, 0);
    // SAFETY: locals that outlive the calls.
    unsafe {
        if ![REMOVABLE, FIXED].contains(&GetDriveTypeW(&root)) {
            return None;
        }
        GetDiskFreeSpaceExW(&root, None, Some(&mut size), Some(&mut free)).ok()?;
        let _ = GetVolumeInformationW(&root, Some(&mut name), None, None, None, None);
    }
    Some(Drive {
        letter: format!("{letter}:"),
        name: text(&name),
        size,
        free,
    })
}

// What opens with the session

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where the apps of 32 bits write theirs.
const RUN_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

fn startup() -> Vec<Startup> {
    let mut all = Vec::new();
    for (root, run, approvals, from) in [
        (CURRENT_USER, RUN, "Run", From::Registry),
        (LOCAL_MACHINE, RUN, "Run", From::Everyone),
        (LOCAL_MACHINE, RUN_32, "Run32", From::Everyone),
    ] {
        let Ok(key) = root.open(run) else { continue };
        let Ok(values) = key.values() else { continue };
        // The value without a name is not an app.
        let names = values.map(|(name, _)| name).filter(|name| !name.is_empty());
        let approvals = root.open(format!(r"{APPROVED}\{approvals}")).ok();
        all.extend(names.map(|name| Startup {
            on: is_approved(approvals.as_ref(), &name),
            name,
            from,
        }));
    }
    let approvals = CURRENT_USER.open(format!(r"{APPROVED}\StartupFolder")).ok();
    let files = startup_folder().and_then(|folder| std::fs::read_dir(folder).ok());
    for file in files.into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if !name.eq_ignore_ascii_case("desktop.ini") {
            all.push(Startup {
                on: is_approved(approvals.as_ref(), &name),
                name,
                from: From::Folder,
            });
        }
    }
    all.sort_by_cached_key(|app| app.name.to_lowercase());
    all
}

fn startup_folder() -> Option<PathBuf> {
    let data = PathBuf::from(std::env::var_os("APPDATA")?);
    Some(data.join(r"Microsoft\Windows\Start Menu\Programs\Startup"))
}

fn is_approved(approvals: Option<&Key>, name: &str) -> bool {
    let value = approvals.and_then(|key| key.get_value(name).ok());
    settings::approved(value.as_deref())
}

/// As the Task Manager does: what starts the app stays where it is.
fn set_startup(app: &Startup) -> Result<()> {
    let approvals = match app.from {
        From::Registry => "Run",
        From::Folder => "StartupFolder",
        From::Everyone => return Err(Error::new(E_FAIL, "only an administrator can change it")),
    };
    let key = CURRENT_USER.create(format!(r"{APPROVED}\{approvals}"))?;
    key.set_bytes(&app.name, Type::Bytes, &settings::approval(app.on))
}

// The programs

fn programs() -> Vec<Program> {
    const PROGRAMS: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    const PROGRAMS_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut all = Vec::new();
    for (root, path) in [
        (CURRENT_USER, PROGRAMS),
        (LOCAL_MACHINE, PROGRAMS),
        (LOCAL_MACHINE, PROGRAMS_32),
    ] {
        let Ok(key) = root.open(path) else { continue };
        let Ok(names) = key.keys() else { continue };
        all.extend(names.filter_map(|name| program(&key.open(name).ok()?)));
    }
    all.sort_by_cached_key(|p: &Program| p.name.to_lowercase());
    all.dedup_by(|a, b| a.name == b.name && a.version == b.version);
    all
}

/// `None` for what Windows does not list either: its own parts, and the updates of another program.
fn program(key: &Key) -> Option<Program> {
    let text = |name| key.get_string(name).unwrap_or_default().trim().to_string();
    let hidden = key.get_u32("SystemComponent").unwrap_or(0) != 0
        || key.get_u32("NoRemove").unwrap_or(0) != 0
        || key.get_value("ParentKeyName").is_ok();
    let program = Program {
        name: text("DisplayName"),
        publisher: text("Publisher"),
        version: text("DisplayVersion"),
        size: key
            .get_u32("EstimatedSize")
            .ok()
            .filter(|size| *size != 0)
            .map(|kilobytes| u64::from(kilobytes) * 1024),
        uninstall: text("UninstallString"),
    };
    (!hidden && !program.name.is_empty() && !program.uninstall.is_empty()).then_some(program)
}

/// Starts what the program gave to remove it, which asks for an administrator by itself when it needs one.
fn uninstall(program: &Program) -> Result<()> {
    let (file, arguments) = settings::removal(&program.uninstall)
        .ok_or_else(|| Error::new(E_FAIL, "the program does not say how to remove it"))?;
    let (file, arguments) = (HSTRING::from(file), HSTRING::from(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` gives its own size, and the texts outlive the call.
    unsafe { ShellExecuteExW(&mut info) }
}

// The computer

fn computer() -> Computer {
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: a local that gives its size.
    let _ = unsafe { GlobalMemoryStatusEx(&mut memory) };
    let read = |path: &str, name: &str| {
        let value = LOCAL_MACHINE.open(path).and_then(|key| key.get_string(name));
        value.unwrap_or_default().trim().to_string()
    };
    let release = read(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "DisplayVersion");
    let version = crate::system::version()
        .map(|v| v.to_string())
        .unwrap_or_default();
    Computer {
        name: std::env::var("COMPUTERNAME").unwrap_or_default(),
        processor: read(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        ),
        memory: memory.ullTotalPhys,
        windows: if release.is_empty() {
            version
        } else {
            format!("{version}, {release}")
        },
    }
}

/// Opens a page of the Settings of Windows, for what AzOS does not change: `ms-settings:bluetooth`.
pub fn open_page(page: &str) -> Result<()> {
    let page = HSTRING::from(page);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(page.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` gives its own size, and `page` outlives the call.
    unsafe { ShellExecuteExW(&mut info) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_settings() {
        let now = read();
        println!("{now:#?}");
        assert!(now.drives.iter().any(|d| d.size > d.free && d.free > 0));
        assert!((1..=20).contains(&now.pointer.speed));
        assert!(now.power.is_some() && !now.programs.is_empty());
        assert!(!now.computer.processor.is_empty() && now.computer.memory > 0);
        for display in &now.displays {
            assert!(display.modes.contains(&display.mode));
        }
    }

    /// Only on a machine of the CI: this changes the session.
    #[test]
    fn changes_the_settings_and_puts_them_back() {
        if std::env::var_os("CI").is_none() {
            return;
        }
        let before = read();
        let power = before.power.unwrap();
        let other = Power {
            plugged: Idle {
                screen: power.plugged.screen + 7,
                ..power.plugged
            },
            ..power
        };
        let pointer = Pointer {
            speed: if before.pointer.speed == 5 { 6 } else { 5 },
            precise: !before.pointer.precise,
            lines: before.pointer.lines + 1,
            ..before.pointer
        };
        let keys = Keys {
            delay: (before.keys.delay + 1) % 4,
            speed: (before.keys.speed + 1) % 32,
        };
        apply(&Change::Dark(!before.dark)).unwrap();
        apply(&Change::Power(other)).unwrap();
        apply(&Change::Pointer(pointer)).unwrap();
        apply(&Change::Keys(keys)).unwrap();
        let now = read();
        for change in [
            Change::Dark(before.dark),
            Change::Power(power),
            Change::Pointer(before.pointer),
            Change::Keys(before.keys),
        ] {
            apply(&change).unwrap();
        }
        assert_eq!(
            (now.dark, now.power, now.pointer, now.keys),
            (!before.dark, Some(other), pointer, keys)
        );
        let back = read();
        assert_eq!(
            (back.dark, back.power, back.pointer, back.keys),
            (before.dark, before.power, before.pointer, before.keys)
        );
    }

    #[test]
    fn turns_an_app_of_the_startup_off() {
        let name = format!("AzOS test {}", std::process::id());
        let run = CURRENT_USER.create(RUN).unwrap();
        run.set_string(&name, "azos-no-such-program.exe").unwrap();
        let mut seen = Vec::new();
        for on in [false, true] {
            let app = Startup {
                name: name.clone(),
                on,
                from: From::Registry,
            };
            let done = apply(&Change::Startup(app));
            seen.push((done, startup().into_iter().find(|s| s.name == name)));
        }
        run.remove_value(&name).unwrap();
        let approvals = CURRENT_USER.create(format!(r"{APPROVED}\Run")).unwrap();
        approvals.remove_value(&name).unwrap();
        for (on, (done, app)) in [false, true].into_iter().zip(seen) {
            done.unwrap();
            assert_eq!(app.map(|a| a.on), Some(on));
        }
    }
}
