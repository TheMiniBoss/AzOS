//! A thread with a message loop, stopped when its [`Loop`] is dropped.

use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{E_ABORT, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
use windows::core::{Error, Result};

pub(crate) struct Loop {
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Loop {
    /// `body` makes its message queue, sends the id of its thread (or why it cannot start), then runs until
    /// `WM_QUIT`.
    pub(crate) fn start(
        name: &str,
        body: impl FnOnce(&mpsc::Sender<Result<u32>>) + Send + 'static,
    ) -> Result<Loop> {
        let (ready, started) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || body(&ready))
            .map_err(|e| Error::new(E_ABORT, e.to_string()))?;
        match started.recv() {
            Ok(Ok(thread)) => Ok(Loop {
                thread,
                join: Some(join),
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(Error::new(E_ABORT, "the thread stopped at once")),
        }
    }
}

impl Drop for Loop {
    fn drop(&mut self) {
        // SAFETY: the thread had its message queue before `start` returned.
        let told = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok();
        if let Some(join) = self.join.take()
            && told
        {
            let _ = join.join();
        }
    }
}
