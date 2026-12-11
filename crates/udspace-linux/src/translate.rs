//! What the shell reports, in the terms of the core, and what the core decides, in the terms
//! of the shell.

use udspace_core::engine::{Effect, WindowInfo, WindowKind, WindowState};
use udspace_core::menu::{Action, Entry, Status};
use udspace_core::monitors::{Monitor, MonitorId};
use udspace_core::tree::WindowId;

use crate::protocol::{MenuAction, MenuEntry, ShellMonitor, ShellWindow, State, ToShell};

/// How the core treats a window of this kind, or `None` when it leaves the window alone.
///
/// An ordinary window is tiled, unless it belongs to another window. Dialogs, utility windows,
/// toolbars and splash screens float. Menus, tooltips, notifications, docks, the desktop and
/// kinds this build does not know are not managed.
#[must_use]
pub fn classify(window: &ShellWindow) -> Option<WindowKind> {
    match window.kind.as_str() {
        "normal" if window.transient_for.is_none() => Some(WindowKind::Normal),
        "normal" | "dialog" | "modal_dialog" | "utility" | "toolbar" | "splashscreen" => {
            Some(WindowKind::Dialog)
        }
        _ => None,
    }
}

/// What the core knows about a window it manages, or `None` when it leaves the window alone.
#[must_use]
pub fn window_info(window: &ShellWindow) -> Option<WindowInfo> {
    let kind = classify(window)?;
    let app_id = window
        .app_id
        .clone()
        .or_else(|| window.wm_class.clone())
        .unwrap_or_default();
    let app_name = if window.app_name.is_empty() {
        app_id.clone()
    } else {
        window.app_name.clone()
    };
    Some(WindowInfo {
        id: WindowId::new(window.id.as_str()),
        app_id,
        app_name,
        title: window.title.clone(),
        frame: window.frame.into(),
        kind,
    })
}

/// The state of a window in the terms of the core.
#[must_use]
pub fn window_state(state: State) -> WindowState {
    match state {
        // A maximized window is still in the layout: the core puts it back in its place.
        State::Normal | State::Maximized => WindowState::Normal,
        State::Minimized => WindowState::Minimized,
        State::Fullscreen => WindowState::NativeFullscreen,
    }
}

/// A monitor in the terms of the core.
#[must_use]
pub fn monitor(monitor: &ShellMonitor) -> Monitor {
    Monitor {
        id: MonitorId::new(monitor.id.as_str()),
        name: monitor.name.clone(),
        frame: monitor.frame.into(),
        visible: monitor.usable.into(),
        is_main: monitor.primary,
        is_built_in: monitor.built_in,
    }
}

/// The message that carries out an effect, or `None` for an effect the UDSpace process
/// handles itself or that has no meaning in the shell.
#[must_use]
pub fn message(effect: &Effect) -> Option<ToShell> {
    let id = |window: &WindowId| window.as_str().to_owned();
    Some(match effect {
        Effect::SetFrame { window, frame } => ToShell::SetFrame {
            window: id(window),
            frame: (*frame).into(),
        },
        Effect::Focus(window) => ToShell::Focus { window: id(window) },
        Effect::Hide(window) => ToShell::Hide { window: id(window) },
        Effect::Show(window) => ToShell::Show { window: id(window) },
        Effect::Close(window) => ToShell::Close { window: id(window) },
        Effect::MovePointer {
            x,
            y,
            unless_within,
        } => ToShell::MovePointer {
            x: *x,
            y: *y,
            unless_within: unless_within.map(Into::into),
        },
        Effect::RegisterHotkeys(combos) => ToShell::BindKeys {
            keys: combos.iter().map(ToString::to_string).collect(),
        },
        Effect::MoveFullscreen { window, to } => ToShell::MoveFullscreen {
            window: id(window),
            to: (*to).into(),
        },
        Effect::ShowMessage(text) => ToShell::Message { text: text.clone() },
        // The process reads the config itself and words the confirmation of the rules. Full
        // screen in the shell is on the desktop of its workspace: there is no screen of its own
        // to leave.
        Effect::ReloadConfig | Effect::WindowRulesApplied { .. } | Effect::ShowDesktop => {
            return None;
        }
    })
}

/// What the top-bar icon shows: the title and the menu of `status`, with the mark of an unread
/// message unless every problem is among those the user has `seen`.
#[must_use]
pub fn status(status: &Status, seen: &[String]) -> ToShell {
    let title = status.title(seen);
    ToShell::Status {
        text: title.text,
        paused: title.paused,
        menu: status.entries().iter().map(menu_entry).collect(),
    }
}

/// A line of the menu in the terms of the shell.
fn menu_entry(entry: &Entry) -> MenuEntry {
    match entry {
        Entry::Separator => MenuEntry::Separator {},
        Entry::Text(text) => MenuEntry::Text { text: text.clone() },
        Entry::Item {
            title,
            action,
            checked,
        } => MenuEntry::Item {
            title: title.clone(),
            action: menu_action(action),
            checked: *checked,
        },
        Entry::Submenu {
            title,
            action,
            checked,
            entries,
        } => MenuEntry::Submenu {
            title: title.clone(),
            action: menu_action(action),
            checked: *checked,
            entries: entries.iter().map(menu_entry).collect(),
        },
    }
}

/// An action of the menu in the terms of the shell.
fn menu_action(action: &Action) -> MenuAction {
    match action {
        Action::Workspace(name) => MenuAction::Workspace { name: name.clone() },
        Action::FocusWindow(window) => MenuAction::FocusWindow {
            window: window.clone(),
        },
        Action::SetEnabled(enabled) => MenuAction::SetEnabled { enabled: *enabled },
        Action::ReloadConfig => MenuAction::ReloadConfig {},
        Action::OpenConfig => MenuAction::OpenConfig {},
        Action::OpenDocs => MenuAction::OpenDocs {},
        Action::OpenReleaseNotes => MenuAction::OpenReleaseNotes {},
        Action::ReportProblem => MenuAction::ReportProblem {},
        Action::Quit => MenuAction::Quit {},
    }
}

#[cfg(test)]
mod tests {
    use udspace_core::keys::KeyCombo;
    use udspace_core::layout::Rect;

    use super::*;
    use crate::protocol::Frame;

    fn window(kind: &str, transient_for: Option<&str>) -> ShellWindow {
        ShellWindow {
            id: "1".to_owned(),
            app_id: None,
            wm_class: Some("xterm".to_owned()),
            app_name: String::new(),
            title: "t".to_owned(),
            kind: kind.to_owned(),
            transient_for: transient_for.map(str::to_owned),
            frame: Frame {
                x: 1,
                y: 2,
                width: 3,
                height: 4,
            },
            state: State::Normal,
        }
    }

    #[test]
    fn when_a_window_is_ordinary_then_it_tiles_and_when_it_belongs_to_another_it_floats() {
        assert_eq!(classify(&window("normal", None)), Some(WindowKind::Normal));
        assert_eq!(
            classify(&window("normal", Some("2"))),
            Some(WindowKind::Dialog)
        );
        assert_eq!(
            classify(&window("modal_dialog", Some("2"))),
            Some(WindowKind::Dialog)
        );
    }

    #[test]
    fn when_a_window_is_a_menu_or_of_an_unknown_kind_then_it_is_not_managed() {
        for kind in ["popup_menu", "tooltip", "dock", "desktop", "something_new"] {
            assert_eq!(classify(&window(kind, None)), None, "{kind}");
        }
    }

    #[test]
    fn when_an_x11_window_has_no_application_identifier_then_its_class_stands_in() {
        let info = window_info(&window("normal", None)).expect("managed");
        assert_eq!(info.app_id, "xterm");
        assert_eq!(info.app_name, "xterm");
        assert_eq!(info.frame, Rect::new(1, 2, 3, 4));
    }

    #[test]
    fn when_keys_are_registered_then_the_shell_gets_them_written_out() {
        let combos = ["alt-h", "cmd-shift-1"]
            .iter()
            .map(|text| KeyCombo::parse(text).expect("a combination"))
            .collect();
        assert_eq!(
            message(&Effect::RegisterHotkeys(combos)),
            Some(ToShell::BindKeys {
                keys: vec!["alt-h".to_owned(), "cmd-shift-1".to_owned()]
            })
        );
    }

    #[test]
    fn when_an_effect_is_for_the_process_itself_then_no_message_is_sent() {
        assert_eq!(message(&Effect::ReloadConfig), None);
        assert_eq!(message(&Effect::ShowDesktop), None);
    }
}
