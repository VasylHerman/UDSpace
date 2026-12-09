//! The Accessibility permission, which macOS requires before one application may move the
//! windows of another.
//!
//! macOS grants it per application, identified by its bundle identifier and the certificate it
//! is signed with. A build signed with the same certificate keeps the permission.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSWorkspace};
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, CFType};
use objc2_foundation::{NSDate, NSRunLoop, NSString, NSURL};

/// Opens the Accessibility list in System Settings.
pub const SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

/// Headline of the dialog shown when the permission is missing.
pub const EXPLANATION_TITLE: &str = "UDSpace needs your permission to arrange windows";

/// Body of the dialog shown when the permission is missing.
pub const EXPLANATION: &str = "\
UDSpace arranges the windows of other applications. macOS allows that only to applications \
you approve.

1. Click “Open System Settings” below. It opens the right page and adds UDSpace to the list.
2. Turn on the switch next to UDSpace.

macOS will also ask in a dialog of its own; choose “Open System Settings” there too.

The page is under Privacy & Security. It is called “Device Control and Data Access” on \
macOS 27 and “Accessibility” on macOS 26. It is not the Accessibility item in the sidebar.

UDSpace continues by itself as soon as the switch is on. It reads no window content and sends \
nothing anywhere.";

/// Headline of the dialog shown once the permission was granted.
pub const GRANTED_TITLE: &str = "UDSpace has the permission it needs";

/// How often the permission is checked while waiting for the user, in seconds.
const POLL_INTERVAL: f64 = 0.5;

/// How the permission flow ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The permission was there already.
    AlreadyGranted,
    /// The user granted the permission during this run.
    Granted,
    /// The user chose to quit instead.
    Declined,
}

/// Whether this process may control the windows of other applications.
#[must_use]
pub fn is_granted() -> bool {
    // SAFETY: the function takes no arguments, only reads the permission database, and may be
    // called from any thread.
    unsafe { AXIsProcessTrusted() }
}

/// Asks macOS to list UDSpace under Accessibility and to show its own prompt. Returns whether
/// the permission is granted already.
fn register_with_system() -> bool {
    // SAFETY: the static is a constant string that lives as long as the framework is loaded.
    let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
    let value: &CFType = CFBoolean::new(true);
    let key: &CFType = key;
    let options = CFDictionary::from_slices(&[key], &[value]);
    // SAFETY: `options` is a valid dictionary with the one key the function documents, and it
    // outlives the call.
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
}

fn alert(mtm: MainThreadMarker, title: &str, text: &str, buttons: &[&str]) -> isize {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(text));
    for button in buttons {
        alert.addButtonWithTitle(&NSString::from_str(button));
    }
    // An application without a Dock icon is not brought forward by itself.
    NSApplication::sharedApplication(mtm).activate();
    let choice = alert.runModal();
    // The dialog leaves the screen only when the application handles events again, so take it
    // away now and let that happen before doing anything slow.
    alert.window().orderOut(None);
    wait(mtm, 0.05);
    choice
}

/// Lets the application handle events for a while. Waiting this way, and never by sleeping,
/// keeps UDSpace responsive: a sleeping main thread makes macOS show it as not responding.
fn wait(_mtm: MainThreadMarker, seconds: f64) {
    NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
}

fn open_settings() {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(SETTINGS_URL)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

/// Makes sure UDSpace has the Accessibility permission, guiding the user when it does not.
///
/// When the permission is missing this explains why it is needed, opens System Settings at
/// the right place, and waits until the switch is turned on. It must run on the main thread,
/// which the marker proves.
#[must_use]
pub fn ensure(mtm: MainThreadMarker) -> Outcome {
    if is_granted() {
        return Outcome::AlreadyGranted;
    }
    let choice = alert(
        mtm,
        EXPLANATION_TITLE,
        EXPLANATION,
        &["Open System Settings", "Quit"],
    );
    if choice != NSAlertFirstButtonReturn {
        return Outcome::Declined;
    }
    // Listing UDSpace first means the user only has to flip a switch, not find the app.
    if !register_with_system() {
        open_settings();
        eprintln!("udspace: waiting for the Accessibility permission in System Settings");
        while !is_granted() {
            wait(mtm, POLL_INTERVAL);
        }
    }
    eprintln!("udspace: the Accessibility permission is granted");
    Outcome::Granted
}

/// Tells the user that setup is complete.
pub fn confirm_granted(mtm: MainThreadMarker, text: &str) {
    alert(mtm, GRANTED_TITLE, text, &["OK"]);
}
