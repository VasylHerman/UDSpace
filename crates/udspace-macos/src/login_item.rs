//! Starting UDSpace when the user logs in.
//!
//! macOS keeps a list of applications to start at login and lets an application put itself
//! on it. There are no generated bindings in use for that service, so the three messages
//! needed are sent by name.

use std::ptr;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::NSError;

// The class used below lives in this framework; linking it makes the class available.
#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

/// What macOS says about UDSpace as a login item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registration {
    /// Not on the list.
    NotRegistered,
    /// On the list: UDSpace starts at login.
    Enabled,
    /// On the list, but the user must allow it in System Settings first.
    NeedsApproval,
    /// macOS cannot find the application, as when UDSpace is not run from its bundle.
    NotFound,
}

impl Registration {
    fn from_status(status: isize) -> Self {
        match status {
            1 => Self::Enabled,
            2 => Self::NeedsApproval,
            3 => Self::NotFound,
            _ => Self::NotRegistered,
        }
    }
}

/// What to do so that the list agrees with the setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The list agrees already.
    Nothing,
    /// Put UDSpace on the list.
    Register,
    /// Take UDSpace off the list.
    Unregister,
}

/// Decides what to do for the setting `start_at_login`, given what macOS says now.
#[must_use]
pub fn step(start_at_login: bool, now: Registration) -> Step {
    match (start_at_login, now) {
        (true, Registration::NotRegistered | Registration::NotFound) => Step::Register,
        (false, Registration::Enabled | Registration::NeedsApproval) => Step::Unregister,
        _ => Step::Nothing,
    }
}

/// What to tell the user after trying to make the list agree with the setting, if anything.
#[must_use]
pub fn message(start_at_login: bool, after: Registration) -> Option<String> {
    match (start_at_login, after) {
        (true, Registration::NeedsApproval) => Some(
            "UDSpace is set to start at login, but macOS wants you to allow it: System Settings \
             > General > Login Items."
                .to_owned(),
        ),
        (true, Registration::NotRegistered | Registration::NotFound) => Some(
            "UDSpace could not be set to start at login. It must be started as an application, \
             with `open -a UDSpace`."
                .to_owned(),
        ),
        _ => None,
    }
}

fn service() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"SMAppService")?;
    // SAFETY: `mainAppService` is a class method without arguments that returns an object.
    unsafe { msg_send![class, mainAppService] }
}

fn registration(service: &AnyObject) -> Registration {
    // SAFETY: `status` takes no arguments and returns an integer the size of a pointer.
    let status: isize = unsafe { msg_send![service, status] };
    Registration::from_status(status)
}

/// Makes the list of login items agree with the setting. Returns what to tell the user, if
/// anything.
#[must_use]
pub fn apply(start_at_login: bool) -> Option<String> {
    let service = service()?;
    let no_error = ptr::null_mut::<*mut NSError>();
    match step(start_at_login, registration(&service)) {
        Step::Nothing => {}
        // SAFETY: both messages take a place for an error, which may be null, and return
        // whether they worked. What macOS says afterwards is read below.
        Step::Register => {
            let _: bool = unsafe { msg_send![&*service, registerAndReturnError: no_error] };
        }
        Step::Unregister => {
            let _: bool = unsafe { msg_send![&*service, unregisterAndReturnError: no_error] };
        }
    }
    message(start_at_login, registration(&service))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_the_setting_is_on_and_udspace_is_not_on_the_list_then_it_is_registered() {
        assert_eq!(step(true, Registration::NotRegistered), Step::Register);
        assert_eq!(step(true, Registration::NotFound), Step::Register);
    }

    #[test]
    fn when_the_setting_is_off_and_udspace_is_on_the_list_then_it_is_taken_off() {
        assert_eq!(step(false, Registration::Enabled), Step::Unregister);
        assert_eq!(step(false, Registration::NeedsApproval), Step::Unregister);
    }

    #[test]
    fn when_the_list_agrees_with_the_setting_then_nothing_is_done() {
        assert_eq!(step(true, Registration::Enabled), Step::Nothing);
        assert_eq!(step(true, Registration::NeedsApproval), Step::Nothing);
        assert_eq!(step(false, Registration::NotRegistered), Step::Nothing);
        assert_eq!(step(false, Registration::NotFound), Step::Nothing);
    }

    #[test]
    fn when_macos_wants_approval_then_the_user_is_told_where() {
        let text = message(true, Registration::NeedsApproval).unwrap();
        assert!(text.contains("Login Items"), "{text}");
    }

    #[test]
    fn when_registering_did_not_work_then_the_user_is_told_how_to_start_udspace() {
        let text = message(true, Registration::NotFound).unwrap();
        assert!(text.contains("open -a UDSpace"), "{text}");
    }

    #[test]
    fn when_all_is_as_set_then_there_is_nothing_to_tell() {
        assert_eq!(message(true, Registration::Enabled), None);
        assert_eq!(message(false, Registration::NotRegistered), None);
        assert_eq!(message(false, Registration::NotFound), None);
    }

    #[test]
    fn when_macos_reports_a_status_then_it_is_read_as_documented() {
        assert_eq!(Registration::from_status(0), Registration::NotRegistered);
        assert_eq!(Registration::from_status(1), Registration::Enabled);
        assert_eq!(Registration::from_status(2), Registration::NeedsApproval);
        assert_eq!(Registration::from_status(3), Registration::NotFound);
    }
}
