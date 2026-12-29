//! Sound, network and battery: read them, follow them, change the volume.

use std::ffi::c_void;
use std::sync::mpsc;
use std::thread::JoinHandle;

use azos_core::status::{Battery, Network, Sound, Status};
use windows::Win32::Foundation::{E_ABORT, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::NetworkManagement::IpHelper::{
    CancelMibChangeNotify2, GetNetworkConnectivityHint, NotifyNetworkConnectivityHintChange,
};
use windows::Win32::Networking::WinSock::{
    NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintInternetAccess,
    NetworkConnectivityLevelHintNone, NetworkConnectivityLevelHintUnknown,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetSystemPowerStatus, HPOWERNOTIFY, PowerSettingRegisterNotification,
    PowerSettingUnregisterNotification, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::SystemServices::{GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING};
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;
use windows::core::{Error, PCWSTR, Result, implement};

use crate::com::Com;

pub fn read() -> Status {
    let _com = Com::multithreaded();
    status(speaker().ok().as_ref())
}

/// From 0 to 100.
pub fn set_volume(volume: u8) -> Result<()> {
    let _com = Com::multithreaded();
    let level = f32::from(volume.min(100)) / 100.0;
    // SAFETY: no context.
    unsafe { speaker()?.SetMasterVolumeLevelScalar(level, std::ptr::null()) }
}

pub fn set_muted(muted: bool) -> Result<()> {
    let _com = Com::multithreaded();
    // SAFETY: no context.
    unsafe { speaker()?.SetMute(muted, std::ptr::null()) }
}

fn devices() -> Result<IMMDeviceEnumerator> {
    // SAFETY: COM is started by the callers.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// The volume of the output in use. An error when there is none.
fn speaker() -> Result<IAudioEndpointVolume> {
    // SAFETY: COM is started by the callers.
    unsafe {
        devices()?
            .GetDefaultAudioEndpoint(eRender, eMultimedia)?
            .Activate(CLSCTX_ALL, None)
    }
}

fn status(speaker: Option<&IAudioEndpointVolume>) -> Status {
    Status {
        sound: speaker.and_then(|s| sound(s).ok()),
        network: network(),
        battery: battery(),
    }
}

fn sound(speaker: &IAudioEndpointVolume) -> Result<Sound> {
    // SAFETY: plain reads.
    unsafe {
        Ok(Sound {
            volume: (speaker.GetMasterVolumeLevelScalar()? * 100.0).round() as u8,
            muted: speaker.GetMute()?.as_bool(),
        })
    }
}

#[allow(non_upper_case_globals)] // The names of Windows.
fn network() -> Network {
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    // SAFETY: `hint` is a local.
    if unsafe { GetNetworkConnectivityHint(&mut hint) }.is_err() {
        return Network::Offline;
    }
    match hint.ConnectivityLevel {
        NetworkConnectivityLevelHintUnknown | NetworkConnectivityLevelHintNone => Network::Offline,
        NetworkConnectivityLevelHintInternetAccess => Network::Internet,
        _ => Network::Limited,
    }
}

fn battery() -> Option<Battery> {
    let mut power = SYSTEM_POWER_STATUS::default();
    // SAFETY: `power` is a local.
    unsafe { GetSystemPowerStatus(&mut power) }.ok()?;
    Battery::from_raw(
        power.ACLineStatus,
        power.BatteryFlag,
        power.BatteryLifePercent,
        power.BatteryLifeTime,
    )
}

/// What wakes the thread of a [`Watcher`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wake {
    Changed,
    /// Another output is in use: headphones plugged in…
    OtherSpeaker,
    Stop,
}

/// Follows the state from a thread of its own, until it is dropped.
pub struct Watcher {
    wake: mpsc::Sender<Wake>,
    join: Option<JoinHandle<()>>,
}

impl Watcher {
    /// `on_change` is called on the thread of the watcher: at once with the present state, then at each
    /// change.
    pub fn new(on_change: impl FnMut(Status) + Send + 'static) -> Result<Watcher> {
        let (wake, wakes) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let sender = wake.clone();
        let join = std::thread::Builder::new()
            .name("AzOS status".into())
            .spawn(move || follow(on_change, &sender, &wakes, &ready))
            .map_err(|e| Error::new(E_ABORT, e.to_string()))?;
        started
            .recv()
            .unwrap_or_else(|_| Err(Error::new(E_ABORT, "the thread of the status stopped")))?;
        Ok(Watcher {
            wake,
            join: Some(join),
        })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.wake.send(Wake::Stop);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn follow(
    mut on_change: impl FnMut(Status),
    wake: &mpsc::Sender<Wake>,
    wakes: &mpsc::Receiver<Wake>,
    ready: &mpsc::Sender<Result<()>>,
) {
    // This thread waits on a channel, without a message loop: COM must not count on one.
    let _com = Com::multithreaded();
    // Before the first read: a change in between wakes us.
    let _system = match SystemEvents::new(wake) {
        Ok(events) => events,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    // Without the audio service there is no sound to follow, but the rest still works.
    let _outputs = OutputEvents::new(wake).ok();
    let mut volume = VolumeEvents::new(wake).ok();
    let _ = ready.send(Ok(()));

    let mut last = None;
    loop {
        let now = status(volume.as_ref().map(|v| &v.speaker));
        if last != Some(now) {
            last = Some(now);
            on_change(now);
        }
        let Ok(first) = wakes.recv() else { return };
        // Moving the volume sends many at once: one read answers them all.
        let all: Vec<Wake> = std::iter::once(first).chain(wakes.try_iter()).collect();
        if all.contains(&Wake::Stop) {
            return;
        }
        if all.contains(&Wake::OtherSpeaker) {
            volume = VolumeEvents::new(wake).ok();
        }
    }
}

/// The volume of one output.
struct VolumeEvents {
    speaker: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

impl VolumeEvents {
    fn new(wake: &mpsc::Sender<Wake>) -> Result<VolumeEvents> {
        let speaker = speaker()?;
        let callback = OnVolume(wake.clone()).into();
        // SAFETY: unregistered in `drop`.
        unsafe { speaker.RegisterControlChangeNotify(&callback) }?;
        Ok(VolumeEvents { speaker, callback })
    }
}

impl Drop for VolumeEvents {
    fn drop(&mut self) {
        // SAFETY: registered in `new`.
        let _ = unsafe { self.speaker.UnregisterControlChangeNotify(&self.callback) };
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct OnVolume(mpsc::Sender<Wake>);

impl IAudioEndpointVolumeCallback_Impl for OnVolume_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Wake::Changed);
        Ok(())
    }
}

/// Which output is in use.
struct OutputEvents {
    devices: IMMDeviceEnumerator,
    callback: IMMNotificationClient,
}

impl OutputEvents {
    fn new(wake: &mpsc::Sender<Wake>) -> Result<OutputEvents> {
        let devices = devices()?;
        let callback = OnOutput(wake.clone()).into();
        // SAFETY: unregistered in `drop`.
        unsafe { devices.RegisterEndpointNotificationCallback(&callback) }?;
        Ok(OutputEvents { devices, callback })
    }
}

impl Drop for OutputEvents {
    fn drop(&mut self) {
        // SAFETY: registered in `new`.
        let _ = unsafe {
            self.devices
                .UnregisterEndpointNotificationCallback(&self.callback)
        };
    }
}

#[implement(IMMNotificationClient)]
struct OnOutput(mpsc::Sender<Wake>);

impl IMMNotificationClient_Impl for OnOutput_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            let _ = self.0.send(Wake::OtherSpeaker);
        }
        Ok(())
    }

    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Network and battery.
struct SystemEvents {
    network: Option<HANDLE>,
    power: Vec<HPOWERNOTIFY>,
}

impl SystemEvents {
    fn new(wake: &mpsc::Sender<Wake>) -> Result<SystemEvents> {
        // Never freed: Windows does not say that no call is running any more once the battery is
        // unregistered. A few bytes for each watcher.
        let context: &'static mpsc::Sender<Wake> = Box::leak(Box::new(wake.clone()));
        let context = std::ptr::from_ref(context).cast::<c_void>();
        let mut events = SystemEvents {
            network: None,
            power: Vec::new(),
        };
        let mut handle = HANDLE::default();
        // SAFETY: `context` lives for ever; undone in `drop`.
        unsafe { NotifyNetworkConnectivityHintChange(Some(on_network), Some(context), false, &mut handle) }
            .ok()?;
        events.network = Some(handle);
        let recipient = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(on_power),
            Context: context.cast_mut(),
        };
        for setting in [GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING] {
            let mut handle = std::ptr::null_mut();
            // SAFETY: `recipient` is read during the call, `context` lives for ever; undone in `drop`.
            unsafe {
                PowerSettingRegisterNotification(
                    &setting,
                    DEVICE_NOTIFY_CALLBACK,
                    HANDLE((&raw const recipient).cast_mut().cast()),
                    &mut handle,
                )
            }
            .ok()?;
            events.power.push(HPOWERNOTIFY(handle as isize));
        }
        Ok(events)
    }
}

impl Drop for SystemEvents {
    fn drop(&mut self) {
        // SAFETY: registered in `new`, undone once.
        unsafe {
            if let Some(network) = self.network {
                let _ = CancelMibChangeNotify2(network);
            }
            for &power in &self.power {
                let _ = PowerSettingUnregisterNotification(power);
            }
        }
    }
}

/// # Safety
/// `context` is the sender of [`SystemEvents::new`].
unsafe fn changed(context: *const c_void) {
    // SAFETY: it is never freed, and a sender works from any thread.
    let _ = unsafe { &*context.cast::<mpsc::Sender<Wake>>() }.send(Wake::Changed);
}

unsafe extern "system" fn on_network(context: *const c_void, _: NL_NETWORK_CONNECTIVITY_HINT) {
    // SAFETY: the context we registered.
    unsafe { changed(context) };
}

unsafe extern "system" fn on_power(context: *const c_void, _: u32, _: *const c_void) -> u32 {
    // SAFETY: the context we registered.
    unsafe { changed(context) };
    0
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn follows_the_state_and_the_volume() {
        let (send, states) = mpsc::channel();
        let watcher = Watcher::new(move |status| {
            let _ = send.send(status);
        })
        .unwrap();
        let first = states.recv_timeout(Duration::from_secs(5)).unwrap();
        println!("{first:?}");
        assert_ne!(first.network, Network::Offline, "this test needs a network");

        // The machines of the CI may have no sound at all.
        if let Some(before) = first.sound {
            let volume = if before.volume > 50 { 20 } else { 80 };
            set_volume(volume).unwrap();
            let heard = states.recv_timeout(Duration::from_secs(5));
            set_volume(before.volume).unwrap();
            assert_eq!(heard.unwrap().sound.unwrap().volume, volume);
        }
        drop(watcher);
    }
}
