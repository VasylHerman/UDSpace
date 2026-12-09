//! The UDSpace application process on macOS.

use std::process::ExitCode;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

use crate::permission::{self, Outcome};

/// What the user is told once the permission is granted, until window management exists.
const NOT_YET: &str = "\
This version of UDSpace does not arrange windows yet; that arrives in the next releases. \
You do not need to grant the permission again after an update.";

/// Starts UDSpace: sets up the application, makes sure it has the Accessibility permission,
/// and runs the window manager.
///
/// Must be called on the main thread of the process.
pub fn run() -> ExitCode {
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("udspace: must be started on the main thread");
        return ExitCode::FAILURE;
    };
    let app = NSApplication::sharedApplication(mtm);
    // No Dock icon and no menu bar: UDSpace is driven from the keyboard.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    match permission::ensure(mtm) {
        Outcome::Declined => {
            eprintln!("udspace: quit without the Accessibility permission");
            ExitCode::FAILURE
        }
        Outcome::Granted => {
            permission::confirm_granted(mtm, NOT_YET);
            ExitCode::SUCCESS
        }
        Outcome::AlreadyGranted => {
            eprintln!(
                "udspace: the Accessibility permission is granted; window management is not \
                 implemented yet"
            );
            ExitCode::SUCCESS
        }
    }
}
