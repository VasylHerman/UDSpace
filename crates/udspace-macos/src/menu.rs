//! What the menu-bar icon shows, worked out from the state of the window manager.
//!
//! Nothing here touches the screen: [`crate::menu_bar`] draws what this module describes.

use udspace_core::engine::Engine;
use udspace_core::tree::Slot;

/// The binding mode that is active on start; it is not shown in the title.
const MAIN_MODE: &str = "main";

/// A workspace as listed in the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLine {
    /// Name of the workspace.
    pub name: String,
    /// Number of tiled and floating windows on it.
    pub windows: usize,
    /// Whether it is the active workspace.
    pub focused: bool,
}

/// Everything the menu-bar icon shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// Name of the active workspace.
    pub workspace: String,
    /// The workspace each monitor shows, in the order of the monitors from left to right.
    pub shown: Vec<String>,
    /// Name of the active binding mode.
    pub mode: String,
    /// Whether UDSpace arranges windows; `false` while the user switched it off.
    pub enabled: bool,
    /// The active workspace and every workspace with windows.
    pub workspaces: Vec<WorkspaceLine>,
    /// Things the user should know about, such as a config that could not be loaded.
    pub problems: Vec<String>,
}

/// Something the user can choose in the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Show this workspace.
    Workspace(String),
    /// Start or stop arranging windows.
    SetEnabled(bool),
    /// Read the config file again.
    ReloadConfig,
    /// Open the config file in a text editor.
    OpenConfig,
    /// Open the documentation in a browser.
    OpenDocs,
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
}

impl Status {
    /// Reads the state of the window manager.
    #[must_use]
    pub fn of(engine: &Engine, enabled: bool, problems: Vec<String>) -> Self {
        let tree = engine.tree();
        let focused = engine.focus().workspace();
        let workspaces = tree
            .workspaces()
            .filter_map(|workspace| {
                let tiled = tree
                    .root(workspace)
                    .map_or(0, |root| tree.windows_in(root).len());
                let windows = tiled + tree.slot(workspace, Slot::Floating).len();
                let is_focused = workspace == focused;
                (is_focused || windows > 0).then(|| WorkspaceLine {
                    name: tree
                        .workspace_name(workspace)
                        .unwrap_or_default()
                        .to_owned(),
                    windows,
                    focused: is_focused,
                })
            })
            .collect();
        let monitors = engine.monitors();
        let shown = monitors
            .list()
            .iter()
            .filter_map(|monitor| monitors.shown_on(&monitor.id))
            .filter_map(|workspace| tree.workspace_name(workspace))
            .map(str::to_owned)
            .collect();
        Self {
            workspace: tree.workspace_name(focused).unwrap_or_default().to_owned(),
            shown,
            mode: engine.mode().to_owned(),
            enabled,
            workspaces,
            problems,
        }
    }

    /// The text next to the clock: the active workspace, the mode when it is not the main
    /// one, and a mark when there is something to read in the menu. With several monitors
    /// it lists the workspace of each one, with a star before the active workspace.
    #[must_use]
    pub fn title(&self) -> String {
        let mut title = if !self.enabled {
            "off".to_owned()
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
            title.push_str(" · ");
            title.push_str(&self.mode);
        }
        if !self.problems.is_empty() {
            title.push_str(" !");
        }
        title
    }

    /// The lines of the menu, top to bottom.
    #[must_use]
    pub fn entries(&self) -> Vec<Entry> {
        let mut entries = Vec::new();
        if !self.problems.is_empty() {
            entries.extend(self.problems.iter().cloned().map(Entry::Text));
            entries.push(Entry::Separator);
        }
        if self.enabled {
            for line in &self.workspaces {
                let windows = match line.windows {
                    0 => "empty".to_owned(),
                    1 => "1 window".to_owned(),
                    count => format!("{count} windows"),
                };
                entries.push(Entry::Item {
                    title: format!("Workspace {} ({windows})", line.name),
                    action: Action::Workspace(line.name.clone()),
                    checked: line.focused,
                });
            }
            entries.push(Entry::Separator);
        }
        entries.push(Entry::Item {
            title: if self.enabled {
                "Stop arranging windows".to_owned()
            } else {
                "Arrange windows again".to_owned()
            },
            action: Action::SetEnabled(!self.enabled),
            checked: false,
        });
        entries.push(Entry::Separator);
        for (title, action) in [
            ("Reload config", Action::ReloadConfig),
            ("Open config", Action::OpenConfig),
            ("Open documentation", Action::OpenDocs),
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
}

#[cfg(test)]
mod tests {
    use udspace_core::sim::{Sim, monitor};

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

    #[test]
    fn when_a_workspace_is_active_then_the_title_is_its_name() {
        let mut sim = Sim::single("");
        assert_eq!(status(&sim).title(), "1");
        sim.command("workspace web");
        assert_eq!(status(&sim).title(), "web");
    }

    #[test]
    fn when_another_mode_is_active_then_the_title_names_it() {
        let mut sim = Sim::single(CONFIG);
        sim.command("mode resize");
        assert_eq!(status(&sim).title(), "1 · resize");
        sim.command("mode main");
        assert_eq!(status(&sim).title(), "1");
    }

    fn two_monitors() -> Sim {
        Sim::new(
            CONFIG,
            vec![
                monitor("left", 0, 1200, 900),
                monitor("right", 1200, 1200, 900),
            ],
        )
    }

    #[test]
    fn when_two_monitors_are_connected_then_the_title_lists_both_and_marks_the_active_one() {
        let mut sim = two_monitors();
        assert_eq!(status(&sim).title(), "*1 | 2");
        sim.command("focus-monitor right");
        assert_eq!(status(&sim).title(), "1 | *2");
        sim.command("workspace web");
        assert_eq!(status(&sim).title(), "1 | *web");
    }

    #[test]
    fn when_two_monitors_are_connected_then_the_mode_and_the_mark_follow_the_workspaces() {
        let mut sim = two_monitors();
        sim.command("mode resize");
        let status = Status::of(&sim.engine, true, vec!["a problem".to_owned()]);
        assert_eq!(status.title(), "*1 | 2 · resize !");
    }

    #[test]
    fn when_the_second_monitor_comes_and_goes_then_the_title_changes_form() {
        let mut sim = Sim::single("");
        assert_eq!(status(&sim).title(), "1");
        sim.connect(vec![
            monitor("main", 0, 1200, 900),
            monitor("right", 1200, 1200, 900),
        ]);
        assert_eq!(status(&sim).title(), "*1 | 2");
        sim.connect(vec![monitor("main", 0, 1200, 900)]);
        assert_eq!(status(&sim).title(), "1");
    }

    #[test]
    fn when_there_is_a_problem_then_the_title_is_marked_and_the_menu_starts_with_it() {
        let sim = Sim::single("");
        let status = Status::of(
            &sim.engine,
            true,
            vec!["the config has 2 problems".to_owned()],
        );
        assert_eq!(status.title(), "1 !");
        assert_eq!(
            status.entries()[0],
            Entry::Text("the config has 2 problems".to_owned())
        );
    }

    #[test]
    fn when_workspaces_have_windows_then_the_menu_lists_them_and_marks_the_active_one() {
        let mut sim = Sim::single("");
        sim.open("editor");
        sim.open("browser");
        sim.command("move-node-to-workspace 2");
        sim.command("workspace 3");

        let listed: Vec<(String, bool)> = status(&sim)
            .entries()
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Item {
                    title,
                    action: Action::Workspace(_),
                    checked,
                } => Some((title, checked)),
                _ => None,
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("Workspace 1 (1 window)".to_owned(), false),
                ("Workspace 2 (1 window)".to_owned(), false),
                ("Workspace 3 (empty)".to_owned(), true),
            ]
        );
    }

    #[test]
    fn when_udspace_is_switched_off_then_the_title_says_so_and_the_menu_offers_to_go_on() {
        let sim = Sim::single("");
        let status = Status::of(&sim.engine, false, Vec::new());
        assert_eq!(status.title(), "off");
        let entries = status.entries();
        assert!(entries.contains(&Entry::Item {
            title: "Arrange windows again".to_owned(),
            action: Action::SetEnabled(true),
            checked: false,
        }));
        assert!(
            !entries.iter().any(|entry| matches!(
                entry,
                Entry::Item {
                    action: Action::Workspace(_),
                    ..
                }
            )),
            "{entries:?}"
        );
    }

    #[test]
    fn when_the_menu_is_built_then_it_ends_with_quit() {
        let sim = Sim::single("");
        assert_eq!(
            status(&sim).entries().last(),
            Some(&Entry::Item {
                title: "Quit UDSpace".to_owned(),
                action: Action::Quit,
                checked: false,
            })
        );
    }
}
