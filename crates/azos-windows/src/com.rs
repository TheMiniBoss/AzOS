//! COM on the current thread, for the time a [`Com`] lives.

use std::marker::PhantomData;

use windows::Win32::System::Com::{
    COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
};

/// Stays on the thread that made it.
pub(crate) struct Com {
    started: bool,
    _thread: PhantomData<*const ()>,
}

impl Com {
    /// Does nothing when the thread already has COM of another kind: it works the same for us.
    pub(crate) fn new() -> Self {
        Com::start(COINIT_APARTMENTTHREADED)
    }

    /// For a thread without a message loop that receives calls.
    pub(crate) fn multithreaded() -> Self {
        Com::start(COINIT_MULTITHREADED)
    }

    fn start(kind: COINIT) -> Self {
        Com {
            // SAFETY: undone in `drop`, on the same thread (`Com` is not `Send`).
            started: unsafe { CoInitializeEx(None, kind) }.is_ok(),
            _thread: PhantomData,
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.started {
            // SAFETY: the matching `CoInitializeEx` succeeded on this thread.
            unsafe { CoUninitialize() };
        }
    }
}
