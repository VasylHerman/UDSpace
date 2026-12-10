//! The UDSpace application process on macOS.

use std::panic;
use std::path::PathBuf;
use std::process::ExitCode;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicI32, Ordering};
use std::thread;
use std::time::Duration;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationWillTerminateNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter};
use udspace_core::config::Config;
use udspace_core::engine::{Capabilities, Engine};
use udspace_core::saved::Saved;

use crate::announce::NotLoaded;
use crate::manager::{self, Handle};
use crate::menu_bar;
use crate::permission::{self, Outcome};

/// What the user is told once the permission is granted.
const RUNNING: &str = "\
UDSpace now arranges your windows. Try Option-2 to switch to workspace 2 and Option-1 to come \
back. \
To stop UDSpace and get every window back, run `pkill -x udspace`. \
You do not need to grant the permission again after an update.";

/// How long UDSpace waits, when it ends, for applications to take their windows back.
const BRING_BACK_WAIT: Duration = Duration::from_millis(1500);

/// The writing end of the pipe that wakes the thread waiting for a signal to end.
static WAKE: AtomicI32 = AtomicI32::new(-1);

/// Sent through the pipe when a signal asks UDSpace to end.
const ASKED_TO_END: u8 = 1;
/// Sent through the pipe when a part of UDSpace failed.
const FAULT: u8 = 2;

/// Starts UDSpace: sets up the application, makes sure it has the Accessibility permission,
/// and runs the window manager with this config until it is ended.
///
/// `saved` is the layout of the last run, to build again, and `save` writes the layout down for
/// the next one.
/// `config_path` is the file the menu-bar icon opens for editing. `read_config` reads the config file again when a command asks for it; its error is a
/// sentence for the user. `on_started` is called once the window manager runs, with the way to reach it.
///
/// Must be called on the main thread of the process.
pub fn run(
    config: Config,
    config_path: Option<PathBuf>,
    read_config: impl Fn() -> Result<Config, NotLoaded> + Send + 'static,
    saved: Option<Saved>,
    save: impl Fn(&Saved) + Send + 'static,
    on_started: impl FnOnce(Handle),
) -> ExitCode {
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("udspace: must be started on the main thread");
        return ExitCode::FAILURE;
    };
    let app = NSApplication::sharedApplication(mtm);
    // No Dock icon and no menus of its own: UDSpace shows only its menu-bar icon.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    match permission::ensure(mtm) {
        Outcome::Declined => {
            eprintln!("udspace: quit without the Accessibility permission");
            return ExitCode::FAILURE;
        }
        Outcome::Granted => permission::confirm_granted(mtm, RUNNING),
        Outcome::AlreadyGranted => {}
    }

    menu_bar::install(mtm, config_path);
    let mut engine = Engine::new(config, Capabilities::default());
    if let Some(saved) = saved {
        engine.restore(saved);
    }
    let Some(running) = manager::start(mtm, engine, read_config, save) else {
        eprintln!("udspace: cannot start a thread");
        return ExitCode::FAILURE;
    };
    bring_windows_back_on_signal(running.handle());
    on_started(running.handle());

    // Quitting the application the usual way also brings the windows back first.
    let handle = running.handle();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| {
        handle.bring_windows_back(BRING_BACK_WAIT);
    });
    // SAFETY: the name is a valid static provided by AppKit; no object filter is given; the
    // block only sends on a channel and waits, which is safe on any thread.
    let _observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationWillTerminateNotification),
            None,
            None,
            &block,
        )
    };

    app.run();
    ExitCode::SUCCESS
}

/// Called by the system when UDSpace is asked to end. Only wakes the waiting thread: almost
/// nothing else is allowed here.
extern "C" fn on_signal(_signal: libc::c_int) {
    wake(ASKED_TO_END);
}

/// Wakes the thread that ends UDSpace. `why` is [`ASKED_TO_END`] or [`FAULT`].
fn wake(why: u8) {
    let fd = WAKE.load(Ordering::Relaxed);
    let byte = why;
    // SAFETY: `write` may be called from a signal handler; the pointer is valid for one byte.
    unsafe {
        libc::write(fd, (&raw const byte).cast(), 1);
    }
}

/// When UDSpace is asked to end by a signal, or a part of it failed, brings every window back
/// first, then ends.
fn bring_windows_back_on_signal(handle: Handle) {
    let mut ends = [0; 2];
    // SAFETY: `ends` is a valid place for the two descriptors.
    if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
        return;
    }
    let [read_end, write_end] = ends;
    WAKE.store(write_end, Ordering::Relaxed);
    // A fault anywhere in UDSpace ends it the same way: windows first.
    let report = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        report(info);
        wake(FAULT);
    }));
    let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: the handler only calls `write`, which is allowed in a signal handler.
        unsafe {
            libc::signal(signal, handler);
        }
    }
    let _ = thread::Builder::new()
        .name("signals".to_owned())
        .spawn(move || {
            let mut byte = 0u8;
            // SAFETY: the pointer is valid for one byte; the descriptor stays open.
            let got = unsafe { libc::read(read_end, (&raw mut byte).cast(), 1) };
            if got == 1 {
                handle.bring_windows_back(BRING_BACK_WAIT);
                if byte == FAULT {
                    // The thread that failed brings its own windows back; give it the time.
                    thread::sleep(BRING_BACK_WAIT);
                    std::process::exit(1);
                }
                std::process::exit(0);
            }
        });
}
