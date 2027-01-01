//! What AzOS and its rescue program tell each other: "ready" once, then a sign of life now and then.
//!
//! Two events of Windows, whose name goes to AzOS in an environment variable.

use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use azos_core::rescue::{End, Limits};
use azos_core::update;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForMultipleObjects,
};
use windows::core::{Error, HSTRING, Result};

/// The variable that holds the name of the events.
pub const VARIABLE: &str = "AZOS_RESCUE";

/// An event of Windows, closed when dropped.
struct Event(HANDLE);

// SAFETY: a handle to an event works from any thread.
unsafe impl Send for Event {}
// SAFETY: same; `SetEvent` can be called from several threads at once.
unsafe impl Sync for Event {}

impl Event {
    fn create(name: &str) -> Result<Event> {
        // SAFETY: no security attributes; resets by itself once a wait has seen it.
        unsafe { CreateEventW(None, false, false, &HSTRING::from(name)) }.map(Event)
    }

    fn open(name: &str) -> Result<Event> {
        // SAFETY: no pointer kept.
        unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &HSTRING::from(name)) }.map(Event)
    }

    fn set(&self) -> Result<()> {
        // SAFETY: our handle, open until dropped.
        unsafe { SetEvent(self.0) }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: ours, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn names(base: &str) -> (String, String) {
    (format!("{base}.ready"), format!("{base}.beat"))
}

/// The side of AzOS.
pub struct Patient {
    ready: Event,
    beat: Event,
}

impl Patient {
    /// `None` when AzOS was not started by the rescue program.
    pub fn from_env() -> Option<Patient> {
        let (ready, beat) = names(&std::env::var(VARIABLE).ok()?);
        Some(Patient {
            ready: Event::open(&ready).ok()?,
            beat: Event::open(&beat).ok()?,
        })
    }

    /// AzOS is on screen.
    pub fn ready(&self) -> Result<()> {
        self.ready.set()
    }

    /// A sign of life. To send from the thread of the interface, more often than [`Limits::beat`]: sent from
    /// another thread, it would hide that the interface is frozen.
    pub fn beat(&self) -> Result<()> {
        self.beat.set()
    }
}

/// The side of the rescue program: new signals for each start of AzOS.
pub struct Signals {
    name: String,
    ready: Event,
    beat: Event,
}

impl Signals {
    pub fn new() -> Result<Signals> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            r"Local\AzOS.{}.{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let (ready, beat) = names(&name);
        Ok(Signals {
            ready: Event::create(&ready)?,
            beat: Event::create(&beat)?,
            name,
        })
    }

    /// The value of [`VARIABLE`] for AzOS.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Waits until AzOS ends, and stops it when it no longer answers.
    pub fn follow(&self, azos: &mut Child, limits: &Limits) -> std::io::Result<End> {
        match wait(azos, &self.ready, limits.ready)? {
            Heard::Signal => {}
            Heard::Ended => return ended(azos),
            Heard::Nothing => return stop(azos, End::NeverReady),
        }
        let mut missed = 0;
        loop {
            match wait(azos, &self.beat, limits.beat)? {
                Heard::Signal => missed = 0,
                Heard::Ended => return ended(azos),
                Heard::Nothing => {
                    missed += 1;
                    if missed >= limits.missed_beats {
                        return stop(azos, End::Frozen);
                    }
                }
            }
        }
    }
}

enum Heard {
    Signal,
    Ended,
    Nothing,
}

fn wait(azos: &Child, event: &Event, time: Duration) -> std::io::Result<Heard> {
    /// The answer for the second handle.
    const SIGNAL: u32 = WAIT_OBJECT_0.0 + 1;
    let handles = [HANDLE(azos.as_raw_handle()), event.0];
    // Never `u32::MAX`, which means "for ever".
    let time = u32::try_from(time.as_millis()).unwrap_or(u32::MAX - 1);
    // SAFETY: both handles stay open during the call.
    match unsafe { WaitForMultipleObjects(&handles, false, time) } {
        WAIT_OBJECT_0 => Ok(Heard::Ended),
        WAIT_TIMEOUT => Ok(Heard::Nothing),
        other if other.0 == SIGNAL => Ok(Heard::Signal),
        _ => Err(Error::from_thread().into()),
    }
}

fn ended(azos: &mut Child) -> std::io::Result<End> {
    let status = azos.wait()?;
    Ok(match status.code() {
        Some(0) => End::Quit,
        Some(update::EXIT) => End::Update,
        code => End::Crashed(code.unwrap_or(-1)),
    })
}

fn stop(azos: &mut Child, end: End) -> std::io::Result<End> {
    azos.kill()?;
    azos.wait()?;
    Ok(end)
}
