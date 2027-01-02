//! What runs on the computer, and how to end it.

use std::collections::HashMap;
use std::time::Instant;

use azos_core::tasks::{Process, Reading};
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, STATUS_INFO_LENGTH_MISMATCH, STILL_ACTIVE};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetActiveProcessorCount, GetExitCodeProcess, GetProcessTimes, IsProcessCritical, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
};
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;
use windows::core::{BOOL, Error, HSTRING, PCWSTR, Result, w};

use crate::windows::program;

/// Reads the computer again and again.
pub struct Reader {
    start: Instant,
    /// The program of each process, asked once.
    programs: HashMap<(u32, i64), Option<String>>,
    /// Kept: it takes about a megabyte.
    buffer: Vec<u64>,
}

impl Default for Reader {
    fn default() -> Self {
        Reader {
            start: Instant::now(),
            programs: HashMap::new(),
            buffer: vec![0; 64 * 1024],
        }
    }
}

impl Reader {
    pub fn read(&mut self) -> Result<Reading> {
        let (mut processes, idle) = self.processes()?;
        let mut programs = std::mem::take(&mut self.programs);
        for process in &mut processes {
            let id = (process.id, process.started);
            let known = programs.remove(&id).unwrap_or_else(|| program(process.id));
            process.program.clone_from(&known);
            // Those that ended are left behind.
            self.programs.insert(id, known);
        }
        let mut memory = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: a local that gives its size.
        unsafe { GlobalMemoryStatusEx(&mut memory)? };
        let (received, sent) = network();
        const ALL_GROUPS: u16 = 0xFFFF;
        Ok(Reading {
            at: (self.start.elapsed().as_nanos() / 100) as u64,
            // SAFETY: no pointer.
            cores: unsafe { GetActiveProcessorCount(ALL_GROUPS) },
            processes,
            idle,
            memory: memory.ullTotalPhys,
            memory_free: memory.ullAvailPhys,
            received,
            sent,
        })
    }

    /// All of them, those of the system too, which Windows does not let us open, and the time of none.
    fn processes(&mut self) -> Result<(Vec<Process>, u64)> {
        loop {
            let (size, mut needed) = (size_of_val(self.buffer.as_slice()), 0);
            // SAFETY: the buffer has this size, and the alignment that the structures want.
            let status = unsafe {
                NtQuerySystemInformation(
                    SystemProcessInformation,
                    self.buffer.as_mut_ptr().cast(),
                    size as u32,
                    &mut needed,
                )
            };
            if status != STATUS_INFO_LENGTH_MISMATCH {
                status.ok()?;
                break;
            }
            // With some room: others start meanwhile.
            let more = (needed as usize).max(size) + 64 * 1024;
            self.buffer.resize(more.div_ceil(8), 0);
        }
        let (mut processes, mut idle) = (Vec::new(), 0);
        let mut at = self.buffer.as_ptr().cast::<u8>();
        loop {
            // SAFETY: Windows wrote a chain of these structures in the buffer, each one 8 bytes aligned. `Reserved1` holds
            // the private memory, two counters, the cycles, and then these three times. The name lies in the buffer.
            let (entry, own, started, user, kernel, name) = unsafe {
                let entry = &*at.cast::<SYSTEM_PROCESS_INFORMATION>();
                let kept = entry.Reserved1.as_ptr().cast::<i64>();
                let long = |i| kept.add(i).read_unaligned();
                let name = if entry.ImageName.Buffer.is_null() {
                    String::new()
                } else {
                    let length = usize::from(entry.ImageName.Length) / 2;
                    String::from_utf16_lossy(std::slice::from_raw_parts(entry.ImageName.Buffer.0, length))
                };
                (entry, long(0), long(3), long(4), long(5), name)
            };
            let id = entry.UniqueProcessId.0 as usize as u32;
            if id == 0 {
                idle = kernel.max(0) as u64;
            } else {
                processes.push(Process {
                    id,
                    started,
                    name,
                    program: None,
                    busy: (user.max(0) + kernel.max(0)) as u64,
                    memory: own.max(0) as u64,
                });
            }
            if entry.NextEntryOffset == 0 {
                return Ok((processes, idle));
            }
            // SAFETY: the next one, in the buffer.
            at = unsafe { at.add(entry.NextEntryOffset as usize) };
        }
    }
}

/// The bytes that the adapters of the computer received and sent.
fn network() -> (u64, u64) {
    /// The first bit: a real adapter, not one over another, which would count twice.
    const HARDWARE: u8 = 1;
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: Windows gives a table with its length, freed once read.
    unsafe {
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return (0, 0);
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let real = rows
            .iter()
            .filter(|r| r.InterfaceAndOperStatusFlags._bitfield & HARDWARE != 0);
        let all = real.fold((0, 0), |(i, o), r| (i + r.InOctets, o + r.OutOctets));
        FreeMibTable(table.cast());
        all
    }
}

/// The name that a program gives itself, such as `Windows Explorer`.
pub fn title(program: &str) -> Option<String> {
    let path = HSTRING::from(program);
    // SAFETY: the block has the size that Windows asked for, and what it points to lives in it.
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut block = vec![0u32; (size as usize).div_ceil(4)];
        GetFileVersionInfoW(&path, None, size, block.as_mut_ptr().cast()).ok()?;
        let value = |name: PCWSTR| {
            let (mut at, mut length) = (std::ptr::null_mut(), 0);
            let found = VerQueryValueW(block.as_ptr().cast(), name, &mut at, &mut length).as_bool();
            (found && !at.is_null() && length > 0).then_some((at.cast::<u16>().cast_const(), length as usize))
        };
        let (language, words) = value(w!(r"\VarFileInfo\Translation"))?;
        if words < 4 {
            return None;
        }
        let (language, page) = (*language, *language.add(1));
        let name = HSTRING::from(format!(
            r"\StringFileInfo\{language:04x}{page:04x}\FileDescription"
        ));
        let (text, length) = value(PCWSTR(name.as_ptr()))?;
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        let text = text.trim_end_matches('\0').trim();
        (!text.is_empty()).then(|| text.to_string())
    }
}

/// A process, closed when dropped.
struct Open(HANDLE);

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: ours, and not used after.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Ends a process at once: what it has not saved is lost. One that already ended is fine.
pub fn end(id: u32, started: i64) -> std::result::Result<(), String> {
    let words = |e: Error| e.message();
    // SAFETY: a number, and the handle is closed by `Open`.
    let opened = unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, id) };
    let process = match opened {
        Ok(handle) => Open(handle),
        // No process has this number any more.
        Err(e) if e.code() == windows::Win32::Foundation::ERROR_INVALID_PARAMETER.to_hresult() => {
            return Ok(());
        }
        Err(e) => return Err(words(e)),
    };
    let (mut start, mut end, mut kernel, mut user) = <[FILETIME; 4]>::default().into();
    // SAFETY: an open process and locals.
    unsafe { GetProcessTimes(process.0, &mut start, &mut end, &mut kernel, &mut user) }.map_err(words)?;
    if (i64::from(start.dwHighDateTime) << 32 | i64::from(start.dwLowDateTime)) != started {
        // Another one took its number.
        return Ok(());
    }
    let mut critical = BOOL(1);
    // SAFETY: as above.
    unsafe { IsProcessCritical(process.0, &mut critical) }.map_err(words)?;
    if critical.as_bool() {
        return Err("Windows would stop with it.".into());
    }
    // SAFETY: as above.
    unsafe { TerminateProcess(process.0, 1) }.or_else(|e| {
        // One that ended stays there, and is refused, while another program holds it.
        let mut code = 0;
        // SAFETY: as above.
        let asked = unsafe { GetExitCodeProcess(process.0, &mut code) };
        if asked.is_ok() && code != STILL_ACTIVE.0 as u32 {
            Ok(())
        } else {
            Err(words(e))
        }
    })
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::Duration;

    use azos_core::tasks::{load, tasks};

    use super::*;

    #[test]
    fn measures_this_process() {
        let mut reader = Reader::default();
        let before = reader.read().expect("Windows lists its processes");
        let since = Instant::now();
        let held = vec![1u8; 64 << 20];
        while since.elapsed() < Duration::from_millis(500) {
            std::hint::black_box(&held);
        }
        let now = reader.read().expect("again");
        let here = |r: &Reading| {
            r.processes
                .iter()
                .find(|p| p.id == std::process::id())
                .cloned()
                .expect("this one")
        };
        let (was, is) = (here(&before), here(&now));
        assert!(is.busy - was.busy > 2_000_000, "{was:?} {is:?}");
        assert!(is.memory >= 64 << 20, "{is:?}");
        assert_eq!(
            is.program,
            std::env::current_exe().unwrap().to_str().map(Into::into)
        );
        let all = tasks(&before, &now);
        let task = all
            .iter()
            .find(|t| t.processes.contains(&(is.id, is.started)))
            .unwrap();
        assert!(task.processor > 1.0, "{task:?}");
        let load = load(&before, &now);
        assert!(
            load.processor > 1.0 && load.memory > 1.0 && load.memory < 100.0,
            "{load:?}"
        );
        // Those of the system have a name too.
        assert!(now.processes.iter().any(|p| p.name == "csrss.exe"));
    }

    #[test]
    fn ends_a_process_and_not_the_one_after() {
        let mut child = Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("ping starts");
        let all = Reader::default().read().expect("the processes").processes;
        let started = all
            .iter()
            .find(|p| p.id == child.id())
            .expect("the child")
            .started;
        end(child.id(), started + 1).expect("another one");
        assert!(child.try_wait().unwrap().is_none());
        end(child.id(), started).expect("ends");
        assert!(!child.wait().unwrap().success());
        end(child.id(), started).expect("already ended");
    }

    #[test]
    fn reads_the_title_of_a_program() {
        let root = std::env::var("SystemRoot").unwrap();
        assert_eq!(
            title(&format!(r"{root}\explorer.exe")).as_deref(),
            Some("Windows Explorer")
        );
        assert_eq!(title(r"C:\nothing.exe"), None);
    }
}
