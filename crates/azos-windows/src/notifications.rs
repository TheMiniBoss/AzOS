//! What the apps tell, as Windows keeps it. Windows gives it only once the user allows it, in its own Settings.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use azos_core::clock::Clock;
use azos_core::notifications::{Ask, Note};
use windows::UI::Notifications::Management::{
    UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access,
};
use windows::UI::Notifications::{NotificationKinds, UserNotification};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::core::Result;

use crate::com::Com;

/// Windows only tells a packaged app when they change.
const EVERY: Duration = Duration::from_secs(3);
/// The page of Windows that allows it.
const PAGE: &str = "ms-settings:privacy-notifications";

/// The last ones first. `None`: Windows does not let us read them.
pub fn read() -> Result<Option<Vec<Note>>> {
    let _com = Com::multithreaded();
    notes(&Listener::Current()?)
}

fn notes(listener: &Listener) -> Result<Option<Vec<Note>>> {
    if listener.GetAccessStatus()? != Access::Allowed {
        return Ok(None);
    }
    let all = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut all: Vec<_> = all
        .into_iter()
        .filter_map(|n| Some((n.CreationTime().ok()?.UniversalTime, note(&n).ok()?)))
        .collect();
    all.sort_by_key(|(at, note)| std::cmp::Reverse((*at, note.id)));
    Ok(Some(all.into_iter().map(|(_, note)| note).collect()))
}

fn note(of: &UserNotification) -> Result<Note> {
    // Some apps have no name for Windows.
    let app = of.AppInfo();
    let text = |t: Result<windows::core::HSTRING>| t.map(|t| t.to_string()).unwrap_or_default();
    let id = text(
        app.as_ref()
            .map_err(Clone::clone)
            .and_then(|a| a.AppUserModelId()),
    );
    let name = text(app.and_then(|a| a.DisplayInfo()?.DisplayName()));
    let mut lines = Vec::new();
    for part in of.Notification()?.Visual()?.Bindings()? {
        for line in part.GetTextElements()? {
            lines.push(line.Text()?.to_string());
        }
    }
    Ok(Note::new(
        of.Id()?,
        (id, name),
        lines,
        local(of.CreationTime()?.UniversalTime)?,
    ))
}

/// The time here.
fn local(at: i64) -> Result<Clock> {
    let time = FILETIME {
        dwLowDateTime: at as u32,
        dwHighDateTime: (at >> 32) as u32,
    };
    let (mut world, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: only locals.
    unsafe {
        FileTimeToSystemTime(&time, &mut world)?;
        SystemTimeToTzSpecificLocalTime(None, &world, &mut here)?;
    }
    Ok(Clock {
        weekday: here.wDayOfWeek,
        day: here.wDay,
        month: here.wMonth,
        year: here.wYear,
        hour: here.wHour,
        minute: here.wMinute,
    })
}

fn answer(listener: &Listener, shown: &[Note], ask: Ask) -> Result<()> {
    match ask {
        Ask::Remove(id) => listener.RemoveNotification(id),
        // Only those that were shown. Windows clears them all at once for a packaged app only.
        Ask::Clear => {
            for note in shown {
                // The user may have removed it elsewhere.
                let _ = listener.RemoveNotification(note.id);
            }
            Ok(())
        }
        Ask::Access => {
            // Windows asks by itself, or only its page can change the answer.
            if listener.RequestAccessAsync()?.join()? != Access::Allowed {
                crate::settings::open_page(PAGE)?;
            }
            Ok(())
        }
    }
}

/// Follows them from a thread of its own, as long as AzOS runs, and does what is sent to it. `on_change` is called there,
/// at once, then at each change.
pub fn follow(mut on_change: impl FnMut(Option<Vec<Note>>) + Send + 'static) -> mpsc::Sender<Ask> {
    let (ask, asked) = mpsc::channel();
    std::thread::spawn(move || {
        let _com = Com::multithreaded();
        let listener = match Listener::Current() {
            Ok(listener) => listener,
            Err(e) => return eprintln!("AzOS: no answer from the notifications: {e}"),
        };
        let mut last = None;
        loop {
            // An error lasts a moment: the next time will do.
            if let Ok(now) = notes(&listener)
                && last.as_ref() != Some(&now)
            {
                on_change(now.clone());
                last = Some(now);
            }
            match asked.recv_timeout(EVERY) {
                Ok(ask) => {
                    let shown = last.iter().flatten().flatten().cloned().collect::<Vec<_>>();
                    if let Err(e) = answer(&listener, &shown, ask) {
                        eprintln!("AzOS: no answer from the notifications: {e}");
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    ask
}
