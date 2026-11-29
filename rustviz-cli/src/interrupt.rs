//! Translate Ctrl-C during a render into the runner's cancellation flag.

use std::{
    error::Error,
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

use rustviz_lib::Rustviz;

static INTERRUPTED: AtomicBool = AtomicBool::new(false);
// Handler registration is process-wide. Serialize renders through this CLI.
static RENDER: Mutex<()> = Mutex::new(());

pub(super) fn render(code: &str) -> Result<Rustviz, Box<dyn Error>> {
    let _lock = RENDER.lock()?;
    INTERRUPTED.store(false, Ordering::Relaxed);
    let handler = platform::Handler::install()?;
    let result = Rustviz::new_with_cancellation(code, &INTERRUPTED);
    drop(handler);

    if INTERRUPTED.load(Ordering::Relaxed) {
        if let Err(error) = &result {
            // Keep real render or cleanup errors visible.
            if !error
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::Interrupted)
            {
                return result;
            }
        }
        platform::exit_interrupted();
        return Err(io::Error::new(io::ErrorKind::Interrupted, "Visualization interrupted").into());
    }
    result
}

#[cfg(unix)]
mod platform {
    use super::{io, Ordering, INTERRUPTED};

    pub(super) struct Handler(libc::sigaction);

    extern "C" fn on_interrupt(_: libc::c_int) {
        INTERRUPTED.store(true, Ordering::Relaxed);
    }

    impl Handler {
        pub(super) fn install() -> io::Result<Self> {
            // SAFETY: Both actions are initialized, and the handler only stores an atomic flag.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                let mut previous: libc::sigaction = std::mem::zeroed();
                libc::sigemptyset(&mut action.sa_mask);
                action.sa_sigaction = on_interrupt as *const () as libc::sighandler_t;
                action.sa_flags = libc::SA_RESTART;
                if libc::sigaction(libc::SIGINT, &action, &mut previous) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(Self(previous))
            }
        }
    }

    impl Drop for Handler {
        fn drop(&mut self) {
            // SAFETY: This action was saved by sigaction before installing ours.
            unsafe { libc::sigaction(libc::SIGINT, &self.0, std::ptr::null_mut()) };
        }
    }

    pub(super) fn exit_interrupted() {
        // SAFETY: The original SIGINT disposition has been restored.
        unsafe { libc::raise(libc::SIGINT) };
    }
}

#[cfg(windows)]
mod platform {
    use super::{io, Ordering, INTERRUPTED};
    use windows_sys::Win32::{
        Foundation::STATUS_CONTROL_C_EXIT,
        System::Console::{SetConsoleCtrlHandler, CTRL_C_EVENT},
    };

    pub(super) struct Handler;

    unsafe extern "system" fn on_interrupt(event: u32) -> i32 {
        if event == CTRL_C_EVENT {
            INTERRUPTED.store(true, Ordering::Relaxed);
            return 1;
        }
        0
    }

    impl Handler {
        pub(super) fn install() -> io::Result<Self> {
            // SAFETY: The handler has the system ABI and only stores an atomic flag.
            if unsafe { SetConsoleCtrlHandler(Some(on_interrupt), 1) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self)
        }
    }

    impl Drop for Handler {
        fn drop(&mut self) {
            // SAFETY: This removes the same callback installed by this guard.
            unsafe { SetConsoleCtrlHandler(Some(on_interrupt), 0) };
        }
    }

    pub(super) fn exit_interrupted() {
        std::process::exit(STATUS_CONTROL_C_EXIT);
    }
}
