//! The date and time of the user.

use azos_core::clock::Clock;
use windows::Win32::System::SystemInformation::GetLocalTime;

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
