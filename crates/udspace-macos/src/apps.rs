//! The applications that are running.

use std::collections::BTreeMap;

use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};

/// A running application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    /// Process identifier.
    pub pid: i32,
    /// Bundle identifier, or the name when the application has none.
    pub id: String,
    /// Name shown to the user.
    pub name: String,
    /// The application has no icon in the Dock: a menu-bar app or a helper.
    pub no_dock_icon: bool,
}

/// Every running application that can own windows a user works with: the ones macOS shows in
/// the Dock, and the ones without a Dock icon that can still show windows, such as menu-bar
/// apps. UDSpace itself is left out.
#[must_use]
pub fn running() -> Vec<AppInfo> {
    let own_pid = i32::try_from(std::process::id()).unwrap_or(-1);
    NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|app| {
            let policy = app.activationPolicy();
            (policy == NSApplicationActivationPolicy::Regular
                || policy == NSApplicationActivationPolicy::Accessory)
                && !app.isTerminated()
        })
        .filter_map(|app| {
            let pid = app.processIdentifier();
            if pid <= 0 || pid == own_pid {
                return None;
            }
            let name = app
                .localizedName()
                .map_or_else(|| format!("pid {pid}"), |name| name.to_string());
            let id = app
                .bundleIdentifier()
                .map_or_else(|| name.clone(), |id| id.to_string());
            let no_dock_icon = app.activationPolicy() != NSApplicationActivationPolicy::Regular;
            Some(AppInfo {
                pid,
                id,
                name,
                no_dock_icon,
            })
        })
        .collect()
}

/// What changed between two looks at the running applications.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Applications that started.
    pub launched: Vec<AppInfo>,
    /// Applications that quit.
    pub quit: Vec<AppInfo>,
}

/// Compares the applications known so far with the ones running now.
///
/// A process identifier that now belongs to another application counts as one that quit and one
/// that started.
#[must_use]
pub fn changes(known: &BTreeMap<i32, AppInfo>, now: &[AppInfo]) -> Changes {
    let mut changes = Changes::default();
    for app in now {
        match known.get(&app.pid) {
            Some(old) if old.id == app.id => {}
            _ => changes.launched.push(app.clone()),
        }
    }
    for old in known.values() {
        if !now.iter().any(|app| app.pid == old.pid && app.id == old.id) {
            changes.quit.push(old.clone());
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(pid: i32, id: &str) -> AppInfo {
        AppInfo {
            pid,
            id: id.to_owned(),
            name: id.to_owned(),
            no_dock_icon: false,
        }
    }

    fn known(apps: &[AppInfo]) -> BTreeMap<i32, AppInfo> {
        apps.iter().map(|app| (app.pid, app.clone())).collect()
    }

    #[test]
    fn when_nothing_changed_then_nothing_is_reported() {
        let apps = [app(1, "editor"), app(2, "browser")];
        assert_eq!(changes(&known(&apps), &apps), Changes::default());
    }

    #[test]
    fn when_an_application_starts_then_it_is_launched() {
        let before = [app(1, "editor")];
        let after = [app(1, "editor"), app(2, "browser")];
        let changes = changes(&known(&before), &after);
        assert_eq!(changes.launched, [app(2, "browser")]);
        assert_eq!(changes.quit, Vec::new());
    }

    #[test]
    fn when_an_application_quits_then_it_is_quit() {
        let before = [app(1, "editor"), app(2, "browser")];
        let changes = changes(&known(&before), &[app(1, "editor")]);
        assert_eq!(changes.quit, [app(2, "browser")]);
        assert_eq!(changes.launched, Vec::new());
    }

    #[test]
    fn when_a_process_identifier_is_reused_then_one_quits_and_one_starts() {
        let changes = changes(&known(&[app(7, "editor")]), &[app(7, "browser")]);
        assert_eq!(changes.quit, [app(7, "editor")]);
        assert_eq!(changes.launched, [app(7, "browser")]);
    }
}
