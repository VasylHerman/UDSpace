//! What the icon of UDSpace shows, in the menu bar of macOS or the top bar of GNOME, worked out
//! from the state of the window manager.
//!
//! Nothing here touches the screen: each backend draws what this module describes.

use std::collections::BTreeMap;

use crate::command::Command;
use crate::engine::{Effect, Engine, Event, MAIN_MODE};
use crate::tree::{Slot, WindowId, WorkspaceId};

/// The version of UDSpace, shown on the status line.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where the documentation is, for [`Action::OpenDocs`].
pub const DOCS: &str = "https://vasylherman.github.io/UDSpace/";

/// Where the changes of the running version are listed, for [`Action::OpenReleaseNotes`]: its
/// release on GitHub.
pub const RELEASE_NOTES: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/releases/tag/v",
    env!("CARGO_PKG_VERSION")
);

/// The most characters the applications of a workspace row take; a longer list is cut.
const MAX_APPS: usize = 40;

/// The most characters a window line of a submenu takes; a longer one is cut.
const MAX_WINDOW: usize = 60;

/// What a cut line ends with.
const ELLIPSIS: char = '…';

/// What marks the workspace a monitor shows now.
const SHOWN_MARK: char = '•';

/// What follows a floating window in the submenu of its workspace.
const FLOATING_MARK: &str = "(floating)";

/// What follows a window in the full screen of the system in the submenu of its workspace.
const FULLSCREEN_MARK: &str = "(full screen)";

/// A window as listed in the submenu of its workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowLine {
    /// Identifier of the window.
    pub id: String,
    /// Name of its application.
    pub app: String,
    /// Title of the window.
    pub title: String,
    /// Whether it floats instead of being tiled.
    pub floating: bool,
    /// Whether it is in the full screen of the system.
    pub fullscreen: bool,
}

/// A workspace as listed in the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLine {
    /// Name of the workspace.
    pub name: String,
    /// Its tiled windows in the order of the layout, then its floating windows, then its
    /// windows in the full screen of the system.
    pub windows: Vec<WindowLine>,
    /// Whether it is the active workspace.
    pub focused: bool,
    /// Whether a monitor shows it now.
    pub shown: bool,
    /// The place in [`Status::monitors`] of the monitor it belongs to.
    pub monitor: usize,
    /// The key that switches to it in the main mode, as written in the config.
    pub key: Option<String>,
}

/// Everything the menu-bar icon shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// The version of UDSpace.
    pub version: String,
    /// Name of the active workspace.
    pub workspace: String,
    /// The workspace each monitor shows, in the order of the monitors from left to right.
    pub shown: Vec<String>,
    /// The names of the monitors, from left to right.
    pub monitors: Vec<String>,
    /// Name of the active binding mode.
    pub mode: String,
    /// Whether UDSpace arranges windows; `false` while the user switched it off.
    pub enabled: bool,
    /// The active workspace and every workspace with windows.
    pub workspaces: Vec<WorkspaceLine>,
    /// Things the user should know about, such as a config that could not be loaded.
    pub problems: Vec<String>,
}

/// What the menu-bar item shows next to the clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    /// Whether the pause symbol of the system shows, before the text: UDSpace does not
    /// arrange windows.
    pub paused: bool,
    /// The text; empty while paused unless there is something unread.
    pub text: String,
}

impl Title {
    /// The title as plain text, with `⏸` for the symbol; for tests and logs.
    #[must_use]
    pub fn plain(&self) -> String {
        match (self.paused, self.text.is_empty()) {
            (true, true) => "⏸".to_owned(),
            (true, false) => format!("⏸ {}", self.text),
            (false, _) => self.text.clone(),
        }
    }
}

/// Something the user can choose in the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Show this workspace.
    Workspace(String),
    /// Focus the window with this identifier, showing its workspace.
    FocusWindow(String),
    /// Resume (`true`) or pause (`false`) arranging windows.
    SetEnabled(bool),
    /// Read the config file again.
    ReloadConfig,
    /// Open the config file in a text editor.
    OpenConfig,
    /// Open the documentation in a browser.
    OpenDocs,
    /// Open the release notes of the running version in a browser: see [`RELEASE_NOTES`].
    OpenReleaseNotes,
    /// Open a new issue in a browser, filled in with what is needed to reproduce a problem:
    /// see [`crate::report`].
    ReportProblem,
    /// End UDSpace.
    Quit,
}

/// A line of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A line between groups.
    Separator,
    /// A line of text that cannot be chosen.
    Text(String),
    /// A line that can be chosen.
    Item {
        /// What the line says.
        title: String,
        /// What choosing it does.
        action: Action,
        /// Whether it has a check mark.
        checked: bool,
    },
    /// A line that opens a menu of its own and can also be chosen itself.
    Submenu {
        /// What the line says.
        title: String,
        /// What choosing the line itself does.
        action: Action,
        /// Whether it has a check mark.
        checked: bool,
        /// The lines of the menu it opens.
        entries: Vec<Entry>,
    },
}

impl Status {
    /// Reads the state of the window manager.
    #[must_use]
    pub fn of(engine: &Engine, enabled: bool, problems: Vec<String>) -> Self {
        let tree = engine.tree();
        let config = engine.config();
        let focused = engine.focus().workspace();
        let monitors = engine.monitors();
        let infos: BTreeMap<_, _> = engine.windows().map(|info| (&info.id, info)).collect();
        let window_line = |node, floating, fullscreen| {
            let id = tree.window(node)?;
            let info = infos.get(id);
            Some(WindowLine {
                id: id.as_str().to_owned(),
                app: info.map_or_else(String::new, |info| info.app_name.clone()),
                title: info.map_or_else(String::new, |info| info.title.clone()),
                floating,
                fullscreen,
            })
        };
        let place_of = |workspace: WorkspaceId| {
            monitors
                .monitor_for(tree, config, workspace, None)
                .and_then(|monitor| monitors.list().iter().position(|m| m.id == monitor.id))
                .unwrap_or(0)
        };
        let workspaces = tree
            .workspaces()
            .filter_map(|workspace| {
                let tiled = tree
                    .root(workspace)
                    .map_or_else(Vec::new, |root| tree.windows_in(root));
                let windows: Vec<WindowLine> = tiled
                    .into_iter()
                    .filter_map(|node| window_line(node, false, false))
                    .chain(
                        tree.slot(workspace, Slot::Floating)
                            .iter()
                            .filter_map(|&node| window_line(node, true, false)),
                    )
                    .chain(
                        tree.slot(workspace, Slot::NativeFullscreen)
                            .iter()
                            .filter_map(|&node| window_line(node, false, true)),
                    )
                    .collect();
                let is_focused = workspace == focused;
                if !is_focused && windows.is_empty() {
                    return None;
                }
                let name = tree
                    .workspace_name(workspace)
                    .unwrap_or_default()
                    .to_owned();
                Some(WorkspaceLine {
                    key: key_for(engine, &name),
                    name,
                    windows,
                    focused: is_focused,
                    shown: monitors.showing(workspace).is_some(),
                    monitor: place_of(workspace),
                })
            })
            .collect();
        let shown = monitors
            .list()
            .iter()
            .filter_map(|monitor| monitors.shown_on(&monitor.id))
            .filter_map(|workspace| tree.workspace_name(workspace))
            .map(str::to_owned)
            .collect();
        Self {
            version: VERSION.to_owned(),
            workspace: tree.workspace_name(focused).unwrap_or_default().to_owned(),
            shown,
            monitors: monitors
                .list()
                .iter()
                .map(|monitor| monitor.name.clone())
                .collect(),
            mode: engine.mode().to_owned(),
            enabled,
            workspaces,
            problems,
        }
    }

    /// Forgets the messages the user has `seen` that are no longer in this status, so that one
    /// that comes back is unread again. Call it before [`Status::title`] each time the status
    /// changes.
    pub fn forget_seen_that_are_over(&self, seen: &mut Vec<String>) {
        seen.retain(|problem| self.problems.contains(problem));
    }

    /// Whether a problem is there that is not among those the user has `seen`.
    #[must_use]
    pub fn has_unread(&self, seen: &[String]) -> bool {
        self.problems.iter().any(|problem| !seen.contains(problem))
    }

    /// What shows next to the clock: the active workspace, the mode when it is not the main
    /// one, and a mark when there is something in the menu the user has not `seen` yet. With
    /// several monitors it lists the workspace of each one, with a star before the active
    /// workspace. While UDSpace does not arrange windows it is the pause symbol alone, with
    /// the mark when there is something unread.
    #[must_use]
    pub fn title(&self, seen: &[String]) -> Title {
        let mut text = if !self.enabled {
            String::new()
        } else if self.shown.len() > 1 {
            self.shown
                .iter()
                .map(|name| {
                    if *name == self.workspace {
                        format!("*{name}")
                    } else {
                        name.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(" | ")
        } else {
            self.workspace.clone()
        };
        if self.enabled && self.mode != MAIN_MODE && !self.mode.is_empty() {
            text.push_str(" · ");
            text.push_str(&self.mode);
        }
        if self.has_unread(seen) {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push('!');
        }
        Title {
            paused: !self.enabled,
            text,
        }
    }

    /// The line at the top of the menu: the version and what UDSpace is doing. Choosing it opens
    /// the release notes of the version.
    #[must_use]
    pub fn status_line(&self) -> String {
        let state = if !self.enabled {
            "paused".to_owned()
        } else if self.mode != MAIN_MODE && !self.mode.is_empty() {
            format!("mode {}", self.mode)
        } else {
            "arranging".to_owned()
        };
        format!("UDSpace {} · {state}", self.version)
    }

    /// The lines of the menu, top to bottom.
    #[must_use]
    pub fn entries(&self) -> Vec<Entry> {
        let mut entries = vec![
            Entry::Item {
                title: self.status_line(),
                action: Action::OpenReleaseNotes,
                checked: false,
            },
            Entry::Separator,
        ];
        if !self.problems.is_empty() {
            entries.extend(self.problems.iter().cloned().map(Entry::Text));
            entries.push(Entry::Separator);
        }
        if self.enabled {
            entries.extend(self.workspace_entries());
            entries.push(Entry::Separator);
        }
        entries.push(Entry::Item {
            title: if self.enabled {
                "Pause".to_owned()
            } else {
                "Resume".to_owned()
            },
            action: Action::SetEnabled(!self.enabled),
            checked: false,
        });
        entries.push(Entry::Separator);
        for (title, action) in [
            ("Reload config", Action::ReloadConfig),
            ("Open config", Action::OpenConfig),
            ("Open documentation", Action::OpenDocs),
            ("Report a problem…", Action::ReportProblem),
        ] {
            entries.push(Entry::Item {
                title: title.to_owned(),
                action,
                checked: false,
            });
        }
        entries.push(Entry::Separator);
        entries.push(Entry::Item {
            title: "Quit UDSpace".to_owned(),
            action: Action::Quit,
            checked: false,
        });
        entries
    }

    /// The workspace rows, under a heading per monitor when there are several monitors.
    fn workspace_entries(&self) -> Vec<Entry> {
        let several = self.monitors.len() > 1;
        let name_width = self
            .workspaces
            .iter()
            .map(|line| line.name.chars().count())
            .max()
            .unwrap_or(0);
        let apps: Vec<String> = self
            .workspaces
            .iter()
            .map(|line| applications(&line.windows, MAX_APPS))
            .collect();
        let apps_width = apps
            .iter()
            .map(|apps| apps.chars().count())
            .max()
            .unwrap_or(0);
        let row = |line: &WorkspaceLine, apps: &str| {
            let mut title = String::new();
            if several {
                title.push(if line.shown { SHOWN_MARK } else { ' ' });
                title.push(' ');
            }
            title.push_str(&pad(&line.name, name_width));
            title.push_str("   ");
            if let Some(key) = &line.key {
                title.push_str(&pad(apps, apps_width));
                title.push_str("   ");
                title.push_str(key);
            } else {
                title.push_str(apps);
            }
            Entry::Submenu {
                title: title.trim_end().to_owned(),
                action: Action::Workspace(line.name.clone()),
                checked: line.focused,
                entries: windows_menu(line),
            }
        };
        let mut entries = Vec::new();
        if several {
            for (place, monitor) in self.monitors.iter().enumerate() {
                let rows: Vec<Entry> = self
                    .workspaces
                    .iter()
                    .zip(&apps)
                    .filter(|(line, _)| line.monitor == place)
                    .map(|(line, apps)| row(line, apps))
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                entries.push(Entry::Text(monitor.clone()));
                entries.extend(rows);
            }
        } else {
            entries.extend(
                self.workspaces
                    .iter()
                    .zip(&apps)
                    .map(|(line, apps)| row(line, apps)),
            );
        }
        entries
    }
}

/// Focuses a window chosen in the menu, and returns what the backend must do for it. The
/// window manager takes the window as focused, which shows its workspace when it is not
/// shown, and the window is then given keyboard focus.
pub fn focus_window(engine: &mut Engine, window: &WindowId) -> Vec<Effect> {
    let mut effects = engine.handle(Event::WindowFocused(window.clone()));
    if engine.tree().node_of(window).is_some() {
        effects.push(Effect::Focus(window.clone()));
    }
    effects
}

/// The key bound in the main mode to switch to the workspace `name`, and to nothing else.
fn key_for(engine: &Engine, name: &str) -> Option<String> {
    engine
        .config()
        .mode(MAIN_MODE)?
        .bindings
        .iter()
        .find(|binding| {
            matches!(binding.commands.single(), Some(Command::Workspace(target)) if target == name)
        })
        .map(|binding| binding.key.clone())
}

/// The applications of these windows in the order of their first window, each with a count
/// when it has several windows: `Safari ×2, Ghostty`. A list longer than `max` characters
/// ends after the last application that fits, with an ellipsis.
fn applications(windows: &[WindowLine], max: usize) -> String {
    let mut apps: Vec<(&str, usize)> = Vec::new();
    for window in windows {
        match apps.iter_mut().find(|(app, _)| *app == window.app) {
            Some((_, count)) => *count += 1,
            None => apps.push((&window.app, 1)),
        }
    }
    let names: Vec<String> = apps
        .iter()
        .map(|&(app, count)| {
            if count > 1 {
                format!("{app} ×{count}")
            } else {
                app.to_owned()
            }
        })
        .collect();
    let all = names.join(", ");
    if all.chars().count() <= max {
        return all;
    }
    // Room is kept for the ellipsis after the last name that fits.
    let mut kept = String::new();
    for name in &names {
        let next = if kept.is_empty() {
            name.clone()
        } else {
            format!("{kept}, {name}")
        };
        if next.chars().count() + 1 > max {
            break;
        }
        kept = next;
    }
    if kept.is_empty() {
        return cut(&all, max);
    }
    kept.push(ELLIPSIS);
    kept
}

/// The submenu of a workspace row: a line that switches to it, then one line per window.
fn windows_menu(line: &WorkspaceLine) -> Vec<Entry> {
    let mut entries = vec![Entry::Item {
        title: format!("Show workspace {}", line.name),
        action: Action::Workspace(line.name.clone()),
        checked: false,
    }];
    if !line.windows.is_empty() {
        entries.push(Entry::Separator);
    }
    for window in &line.windows {
        let mut title = if window.title.is_empty() || window.title == window.app {
            window.app.clone()
        } else {
            format!("{} — {}", window.app, window.title)
        };
        title = cut(&title, MAX_WINDOW);
        if window.floating {
            title.push_str("  ");
            title.push_str(FLOATING_MARK);
        }
        if window.fullscreen {
            title.push_str("  ");
            title.push_str(FULLSCREEN_MARK);
        }
        entries.push(Entry::Item {
            title,
            action: Action::FocusWindow(window.id.clone()),
            checked: false,
        });
    }
    entries
}

/// `text`, cut to at most `max` characters with an ellipsis at the end when it is longer.
/// What would be left dangling before the ellipsis, such as a comma, is cut too.
fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    let mut kept = kept
        .trim_end_matches(|c: char| c == ',' || c.is_whitespace())
        .to_owned();
    kept.push(ELLIPSIS);
    kept
}

/// `text` followed by spaces up to `width` characters.
fn pad(text: &str, width: usize) -> String {
    let missing = width.saturating_sub(text.chars().count());
    format!("{text}{}", " ".repeat(missing))
}

#[cfg(test)]
mod tests {
    use crate::engine::{WindowKind, WindowState};
    use crate::sim::{Sim, monitor};

    use super::*;

    fn status(sim: &Sim) -> Status {
        Status::of(&sim.engine, true, Vec::new())
    }

    const CONFIG: &str = "
[mode.main.binding]
alt-r = 'mode resize'

[mode.resize.binding]
esc = 'mode main'
";

    const KEYS: &str = "
[mode.main.binding]
alt-1 = 'workspace 1'
alt-shift-2 = ['workspace 2', 'mode main']
";

    fn two_monitors(config: &str) -> Sim {
        Sim::new(
            config,
            vec![
                monitor("left", 0, 1200, 900),
                monitor("right", 1200, 1200, 900),
            ],
        )
    }

    /// The title and check mark of every workspace row, and the monitor headings.
    fn rows(status: &Status) -> Vec<String> {
        let entries = status.entries();
        let first = entries
            .iter()
            .position(|entry| matches!(entry, Entry::Submenu { .. }))
            .unwrap_or(entries.len());
        let start = entries[..first]
            .iter()
            .rposition(|entry| *entry == Entry::Separator)
            .map_or(0, |at| at + 1);
        entries[start..]
            .iter()
            .take_while(|entry| **entry != Entry::Separator)
            .map(|entry| match entry {
                Entry::Submenu { title, checked, .. } => {
                    format!("{}{title}", if *checked { "✓" } else { "-" })
                }
                Entry::Text(text) => format!("# {text}"),
                other => format!("{other:?}"),
            })
            .collect()
    }

    /// The submenu of the workspace row whose title starts with `name`.
    fn submenu(status: &Status, name: &str) -> Vec<Entry> {
        status
            .entries()
            .into_iter()
            .find_map(|entry| match entry {
                Entry::Submenu { title, entries, .. }
                    if title
                        .trim_start_matches([SHOWN_MARK, ' '])
                        .starts_with(name) =>
                {
                    Some(entries)
                }
                _ => None,
            })
            .unwrap_or_default()
    }

    #[test]
    fn when_a_workspace_is_active_then_the_title_is_its_name() {
        let mut sim = Sim::single("");
        assert_eq!(status(&sim).title(&[]).plain(), "1");
        sim.command("workspace web");
        assert_eq!(status(&sim).title(&[]).plain(), "web");
    }

    #[test]
    fn when_another_mode_is_active_then_the_title_names_it() {
        let mut sim = Sim::single(CONFIG);
        sim.command("mode resize");
        assert_eq!(status(&sim).title(&[]).plain(), "1 · resize");
        sim.command("mode main");
        assert_eq!(status(&sim).title(&[]).plain(), "1");
    }

    #[test]
    fn when_two_monitors_are_connected_then_the_title_lists_both_and_marks_the_active_one() {
        let mut sim = two_monitors(CONFIG);
        assert_eq!(status(&sim).title(&[]).plain(), "*1 | 2");
        sim.command("focus-monitor right");
        assert_eq!(status(&sim).title(&[]).plain(), "1 | *2");
        sim.command("workspace web");
        assert_eq!(status(&sim).title(&[]).plain(), "1 | *web");
    }

    #[test]
    fn when_two_monitors_are_connected_then_the_mode_and_the_mark_follow_the_workspaces() {
        let mut sim = two_monitors(CONFIG);
        sim.command("mode resize");
        let status = Status::of(&sim.engine, true, vec!["a problem".to_owned()]);
        assert_eq!(status.title(&[]).plain(), "*1 | 2 · resize !");
    }

    #[test]
    fn when_the_second_monitor_comes_and_goes_then_the_title_changes_form() {
        let mut sim = Sim::single("");
        assert_eq!(status(&sim).title(&[]).plain(), "1");
        sim.connect(vec![
            monitor("main", 0, 1200, 900),
            monitor("right", 1200, 1200, 900),
        ]);
        assert_eq!(status(&sim).title(&[]).plain(), "*1 | 2");
        sim.connect(vec![monitor("main", 0, 1200, 900)]);
        assert_eq!(status(&sim).title(&[]).plain(), "1");
    }

    #[test]
    fn when_there_is_a_message_then_the_menu_shows_it_and_the_mark_goes_once_it_was_seen() {
        let sim = Sim::single("");
        let error = "config.toml, line 3: unknown command `wrkspace`".to_owned();
        let status = Status::of(&sim.engine, true, vec![error.clone()]);
        assert_eq!(status.title(&[]).plain(), "1 !");
        assert!(status.has_unread(&[]));
        assert_eq!(status.entries()[2], Entry::Text(error.clone()));

        let seen = status.problems.clone();
        assert_eq!(status.title(&seen).plain(), "1");
        assert!(!status.has_unread(&seen));
        assert_eq!(
            status.entries()[2],
            Entry::Text(error),
            "a message that was read stays in the menu while it lasts"
        );

        let newer = Status::of(&sim.engine, true, vec!["something else".to_owned()]);
        assert_eq!(
            newer.title(&seen).plain(),
            "1 !",
            "a new message is unread again"
        );
    }

    #[test]
    fn when_a_message_that_was_seen_goes_and_comes_back_then_it_is_unread_again() {
        let sim = Sim::single("");
        let error = "config.toml, line 3: unknown command `wrkspace`".to_owned();
        let broken = Status::of(&sim.engine, true, vec![error.clone()]);
        let mut seen = vec![error.clone()];
        broken.forget_seen_that_are_over(&mut seen);
        assert_eq!(
            seen,
            std::slice::from_ref(&error),
            "a message still there stays read"
        );

        Status::of(&sim.engine, true, Vec::new()).forget_seen_that_are_over(&mut seen);
        assert_eq!(seen, Vec::<String>::new());

        let again = Status::of(&sim.engine, true, vec![error]);
        again.forget_seen_that_are_over(&mut seen);
        assert_eq!(again.title(&seen).plain(), "1 !");
    }

    #[test]
    fn when_the_version_line_is_chosen_then_the_release_of_that_version_opens() {
        assert_eq!(
            RELEASE_NOTES,
            format!("https://github.com/VasylHerman/UDSpace/releases/tag/v{VERSION}")
        );
    }

    #[test]
    fn when_the_menu_is_built_then_it_starts_with_the_version_and_the_state() {
        let mut sim = Sim::single(CONFIG);
        let line = |status: &Status| status.entries()[0].clone();
        let item = |title: String| Entry::Item {
            title,
            action: Action::OpenReleaseNotes,
            checked: false,
        };
        assert_eq!(
            line(&status(&sim)),
            item(format!("UDSpace {VERSION} · arranging"))
        );
        sim.command("mode resize");
        assert_eq!(
            line(&status(&sim)),
            item(format!("UDSpace {VERSION} · mode resize"))
        );
        let stopped = Status::of(&sim.engine, false, Vec::new());
        assert_eq!(line(&stopped), item(format!("UDSpace {VERSION} · paused")));
        assert_eq!(stopped.entries()[1], Entry::Separator);
    }

    #[test]
    fn when_workspaces_have_windows_then_each_row_names_its_applications() {
        let mut sim = Sim::single("");
        sim.open_window("a", "ghostty", "shell", WindowKind::Normal);
        sim.open_window("b", "iterm2", "logs", WindowKind::Normal);
        sim.open_window("c", "safari", "news", WindowKind::Normal);
        sim.open_window("d", "safari", "mail", WindowKind::Normal);
        sim.open_window("e", "notes", "list", WindowKind::Normal);
        sim.command("move-node-to-workspace web");
        sim.command("workspace 3");

        assert_eq!(
            rows(&status(&sim)),
            ["-1     ghostty, iterm2, safari ×2", "-web   notes", "✓3",]
        );
    }

    #[test]
    fn when_a_workspace_has_many_applications_then_its_row_is_cut_with_an_ellipsis() {
        let mut sim = Sim::single("");
        for app in ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot"] {
            sim.open_window(app, &format!("{app}-application"), app, WindowKind::Normal);
        }
        let rows = rows(&status(&sim));
        let apps = rows[0].trim_start_matches("✓1   ");
        assert_eq!(apps, "alpha-application, bravo-application…");
        assert!(apps.chars().count() <= MAX_APPS, "{apps}");
    }

    #[test]
    fn when_the_first_application_alone_is_too_long_then_its_name_is_cut() {
        let window = WindowLine {
            id: "a".to_owned(),
            app: "a".repeat(50),
            title: String::new(),
            floating: false,
            fullscreen: false,
        };
        let apps = applications(&[window], MAX_APPS);
        assert_eq!(apps.chars().count(), MAX_APPS);
        assert!(apps.ends_with(ELLIPSIS));
    }

    #[test]
    fn when_a_text_is_cut_then_no_comma_or_space_is_left_before_the_ellipsis() {
        assert_eq!(cut("short", 10), "short");
        assert_eq!(cut("one, two, three", 6), "one…");
        assert_eq!(cut("one, two, three", 10), "one, two…");
    }

    #[test]
    fn when_two_monitors_are_connected_then_rows_are_grouped_and_shown_workspaces_are_marked() {
        let mut sim = two_monitors(CONFIG);
        sim.open("editor");
        sim.command("workspace 3");
        sim.open("notes");
        sim.command("focus-monitor right");
        sim.open("browser");

        assert_eq!(
            rows(&status(&sim)),
            [
                "# left",
                "-  1   editor",
                "-• 3   notes",
                "# right",
                "✓• 2   browser",
            ]
        );
    }

    #[test]
    fn when_a_workspace_row_is_chosen_then_it_switches_to_that_workspace() {
        let mut sim = two_monitors(CONFIG);
        sim.open("editor");
        sim.command("workspace web");
        sim.open("browser");
        let actions: Vec<Action> = status(&sim)
            .entries()
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Submenu { action, .. } => Some(action),
                _ => None,
            })
            .collect();
        assert_eq!(
            actions,
            [
                Action::Workspace("1".to_owned()),
                Action::Workspace("web".to_owned()),
            ]
        );
    }

    #[test]
    fn when_one_monitor_is_connected_then_there_are_no_headings_and_no_dots() {
        let mut sim = Sim::single("");
        sim.open("editor");
        assert_eq!(rows(&status(&sim)), ["✓1   editor"]);
    }

    #[test]
    fn when_a_workspace_switch_is_bound_to_a_key_then_its_row_shows_the_key() {
        let mut sim = Sim::single(KEYS);
        sim.open("editor");
        sim.command("workspace 2");
        sim.open("browser");
        sim.command("workspace 3");
        sim.open("notes");

        assert_eq!(
            rows(&status(&sim)),
            ["-1   editor    alt-1", "-2   browser", "✓3   notes"],
            "a key that does more than switch is no hint"
        );
    }

    #[test]
    fn when_a_row_is_opened_then_its_submenu_lists_the_windows_and_marks_floating_ones() {
        let mut sim = Sim::single("");
        sim.open_window("a", "Safari", "News", WindowKind::Normal);
        sim.open_window("b", "Ghostty", "Ghostty", WindowKind::Normal);
        sim.open_window("c", "Finder", "Copy", WindowKind::Dialog);

        assert_eq!(
            submenu(&status(&sim), "1"),
            [
                Entry::Item {
                    title: "Show workspace 1".to_owned(),
                    action: Action::Workspace("1".to_owned()),
                    checked: false,
                },
                Entry::Separator,
                Entry::Item {
                    title: "Safari — News".to_owned(),
                    action: Action::FocusWindow("a".to_owned()),
                    checked: false,
                },
                Entry::Item {
                    title: "Ghostty".to_owned(),
                    action: Action::FocusWindow("b".to_owned()),
                    checked: false,
                },
                Entry::Item {
                    title: format!("Finder — Copy  {FLOATING_MARK}"),
                    action: Action::FocusWindow("c".to_owned()),
                    checked: false,
                },
            ]
        );
    }

    #[test]
    fn when_a_window_is_in_the_fullscreen_of_macos_then_its_workspace_is_listed_and_it_is_marked() {
        let mut sim = Sim::single("");
        sim.open_window("idea", "IDEA", "project", WindowKind::Normal);
        sim.set_state("idea", WindowState::NativeFullscreen);
        sim.command("workspace 2");

        let status = status(&sim);

        assert!(
            rows(&status).iter().any(|row| row.contains("IDEA")),
            "{:?}",
            rows(&status)
        );
        assert_eq!(
            submenu(&status, "1").last(),
            Some(&Entry::Item {
                title: format!("IDEA — project  {FULLSCREEN_MARK}"),
                action: Action::FocusWindow("idea".to_owned()),
                checked: false,
            })
        );
    }

    #[test]
    fn when_a_window_in_the_fullscreen_of_macos_is_chosen_then_it_gets_focus() {
        let mut sim = Sim::single("");
        sim.open_window("idea", "IDEA", "project", WindowKind::Normal);
        sim.set_state("idea", WindowState::NativeFullscreen);
        sim.command("workspace 2");

        let effects = focus_window(&mut sim.engine, &WindowId::new("idea"));

        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::Focus(id) if id.as_str() == "idea")),
            "{effects:?}"
        );
    }

    #[test]
    fn when_a_window_of_a_hidden_workspace_is_chosen_then_its_workspace_shows_and_it_has_focus() {
        let mut sim = Sim::single("");
        sim.open("editor");
        sim.command("workspace 2");
        sim.open("browser");
        let entries = submenu(&status(&sim), "1");
        assert!(entries.contains(&Entry::Item {
            title: "editor".to_owned(),
            action: Action::FocusWindow("editor".to_owned()),
            checked: false,
        }));

        let editor = WindowId::new("editor");
        let effects = focus_window(&mut sim.engine, &editor);
        assert!(
            effects.contains(&Effect::Show(editor.clone())),
            "{effects:?}"
        );
        assert!(
            effects.contains(&Effect::Hide(WindowId::new("browser"))),
            "{effects:?}"
        );
        assert_eq!(effects.last(), Some(&Effect::Focus(editor)));
        assert_eq!(status(&sim).workspace, "1");
    }

    #[test]
    fn when_a_window_that_is_gone_is_chosen_then_nothing_happens() {
        let mut sim = Sim::single("");
        sim.open("editor");
        let effects = focus_window(&mut sim.engine, &WindowId::new("closed"));
        assert!(effects.is_empty(), "{effects:?}");
    }

    #[test]
    fn when_udspace_is_paused_then_the_title_is_the_pause_symbol_and_the_menu_offers_to_resume() {
        let sim = Sim::single("");
        let status = Status::of(&sim.engine, false, Vec::new());
        assert_eq!(
            status.title(&[]),
            Title {
                paused: true,
                text: String::new(),
            }
        );
        assert_eq!(status.title(&[]).plain(), "⏸");
        let entries = status.entries();
        assert!(entries.contains(&Entry::Item {
            title: "Resume".to_owned(),
            action: Action::SetEnabled(true),
            checked: false,
        }));
        assert!(
            !entries
                .iter()
                .any(|entry| matches!(entry, Entry::Submenu { .. })),
            "{entries:?}"
        );
    }

    #[test]
    fn when_udspace_is_paused_with_an_unread_message_then_the_symbol_has_the_mark() {
        let sim = Sim::single(CONFIG);
        let status = Status::of(&sim.engine, false, vec!["a problem".to_owned()]);
        assert_eq!(status.title(&[]).plain(), "⏸ !");
        assert_eq!(status.title(&status.problems).plain(), "⏸");
    }

    #[test]
    fn when_udspace_arranges_then_the_title_has_no_symbol_and_the_menu_offers_to_pause() {
        let sim = Sim::single("");
        let status = status(&sim);
        assert!(!status.title(&[]).paused);
        assert!(status.entries().contains(&Entry::Item {
            title: "Pause".to_owned(),
            action: Action::SetEnabled(false),
            checked: false,
        }));
    }

    #[test]
    fn when_the_menu_is_built_then_the_actions_keep_their_order_and_it_ends_with_quit() {
        let sim = Sim::single("");
        let actions: Vec<Action> = status(&sim)
            .entries()
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Item { action, .. } => Some(action),
                _ => None,
            })
            .collect();
        assert_eq!(
            actions,
            [
                Action::OpenReleaseNotes,
                Action::SetEnabled(false),
                Action::ReloadConfig,
                Action::OpenConfig,
                Action::OpenDocs,
                Action::ReportProblem,
                Action::Quit,
            ]
        );
    }
}
