//! The date and time of the user, and the sound of an alarm.

use azos_core::clock::Clock;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_LOOP};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{PCWSTR, w};

pub fn now() -> Clock {
    // SAFETY: no argument.
    let time = unsafe { GetLocalTime() };
    Clock {
        weekday: time.wDayOfWeek,
        day: time.wDay,
        month: time.wMonth,
        year: time.wYear,
        hour: time.wHour,
        minute: time.wMinute,
    }
}

/// Plays the sound that the user chose in Windows for the alarms, again and again, or stops it.
pub fn ring(on: bool) {
    // SAFETY: a constant name, or none to stop. Without a loudspeaker, it does nothing.
    let _ = unsafe {
        if on {
            PlaySoundW(
                w!("Notification.Looping.Alarm"),
                None,
                SND_ALIAS | SND_ASYNC | SND_LOOP,
            )
        } else {
            PlaySoundW(PCWSTR::null(), None, SND_ASYNC)
        }
    };
}
