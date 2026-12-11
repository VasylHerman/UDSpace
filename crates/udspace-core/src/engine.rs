//! The window manager as a function: an event goes in, effects come out.
//!
//! [`Engine`] owns all state. A backend turns what the operating system reports into [`Event`]s
//! and carries out the [`Effect`]s it gets back. Both are plain data: identifiers are opaque
//! strings chosen by the backend, and coordinates are logical points with the origin at the
//! top-left corner of the main monitor.
//!
//! An effect says what must be true, not how to achieve it. The engine remembers what it last
//! asked for and what the backend last reported, and only emits the difference.

use std::collections::{BTreeMap, BTreeSet};

mod grab;
mod hover;
mod min_size;
mod persist;

use crate::arrange::{Arrange, Fullscreen};
use crate::command::{Chain, Command, LayoutName, MouseTarget};
use crate::config::Config;
use crate::directional::Directional;
use crate::focus::Focus;
use crate::keys::KeyCombo;
use crate::layout::{LayoutInput, Rect, layout};
use crate::monitors::{Monitor, MonitorId, Monitors};
use crate::rules::{Rules, WindowFacts};
use crate::tree::{
    Location, NodeId, Normalization, Orientation, Slot, Target, Tree, WindowId, WorkspaceId,
};
use crate::workspaces::{Refusal, Workspaces};

/// The name of the mode that is active at start.
pub const MAIN_MODE: &str = "main";

/// How many times a window that does not take the frame it was given is asked again.
const MAX_CORRECTIONS: u8 = 2;

/// How a window should be treated when it appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WindowKind {
    /// An ordinary window: it is tiled.
    #[default]
    Normal,
    /// A dialog, panel or other window that should not be tiled: it floats.
    Dialog,
}

/// What the system did to a window that takes it out of the layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WindowState {
    /// Nothing: the window is where the layout puts it.
    #[default]
    Normal,
    /// The window is minimized.
    Minimized,
    /// The window is in the fullscreen of the operating system.
    NativeFullscreen,
}

/// Where a window was before the system took it out of the layout.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Home {
    /// Among the floating windows.
    Floating,
    /// In a container, at this position and with this share of the space.
    Tiled {
        parent: NodeId,
        index: usize,
        weight: Option<f64>,
    },
}

/// What a backend knows about a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    /// Identifier chosen by the backend, stable while the window exists.
    pub id: WindowId,
    /// Identifier of the application.
    pub app_id: String,
    /// Name of the application.
    pub app_name: String,
    /// Title of the window.
    pub title: String,
    /// Where the window is now.
    pub frame: Rect,
    /// Whether the window should be tiled.
    pub kind: WindowKind,
}

/// What a backend can do, declared once at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// The backend reports every window that closes. Without this the engine asks for scans.
    pub reports_closed_windows: bool,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            reports_closed_windows: true,
        }
    }
}

/// Something that happened outside the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Everything the backend can see right now. The first scan starts the window manager;
    /// later scans correct whatever single events missed.
    Scan {
        /// Connected monitors.
        monitors: Vec<Monitor>,
        /// Every window that can be managed.
        windows: Vec<WindowInfo>,
        /// The window that has keyboard focus.
        focused: Option<WindowId>,
    },
    /// A window opened.
    WindowAppeared(WindowInfo),
    /// What the backend knows about a window changed: its title, application or kind. A
    /// window whose kind changed is placed again, a dialog floating and an ordinary window
    /// tiled, unless its placement was chosen with `layout floating` or `layout tiling`, by the
    /// user or by a window rule. Its frame is the one the core knows. A window the core does
    /// not know is left alone.
    WindowChanged(WindowInfo),
    /// A window closed.
    WindowGone(WindowId),
    /// A window was moved by the user or by its application.
    WindowMoved {
        /// The window.
        window: WindowId,
        /// Its new frame.
        frame: Rect,
    },
    /// A window was resized by the user or by its application.
    WindowResized {
        /// The window.
        window: WindowId,
        /// Its new frame.
        frame: Rect,
    },
    /// The user took a window with the pointer, to drag it or to pull one of its edges. Until
    /// [`Event::WindowReleased`] the window is left where the user puts it.
    WindowGrabbed(WindowId),
    /// The user let go of the window. Where it was left decides what changes: pulled by an
    /// edge, it takes room from its neighbour on that side; dropped on another tiled window,
    /// the two change places; dropped on another monitor, it moves to the workspace there.
    WindowReleased {
        /// The window.
        window: WindowId,
        /// Where the pointer was when the button was let go.
        pointer: (i32, i32),
    },
    /// The pointer came to rest over this window, with no button held and nothing such as a
    /// menu above it. With `focus-follows-mouse` the window gets focus.
    PointerOver(WindowId),
    /// The system minimized a window, put it in its own fullscreen, or undid that. It may
    /// arrive before the window appears, as at startup: the state is then applied when the
    /// window appears, so that a window found in the fullscreen of the system is never tiled.
    WindowState {
        /// The window.
        window: WindowId,
        /// What is true about it now.
        state: WindowState,
    },
    /// A window got keyboard focus.
    WindowFocused(WindowId),
    /// An application started.
    AppLaunched {
        /// Identifier of the application.
        app_id: String,
    },
    /// An application quit. Its windows are gone.
    AppQuit {
        /// Identifier of the application.
        app_id: String,
    },
    /// An application was hidden or shown again by the system.
    AppHidden {
        /// Identifier of the application.
        app_id: String,
        /// `true` when it was hidden, `false` when it is shown again.
        hidden: bool,
    },
    /// Monitors were connected, disconnected or rearranged.
    MonitorsChanged(Vec<Monitor>),
    /// A registered key combination was pressed.
    HotkeyPressed(KeyCombo),
    /// A command arrived from outside, such as the command line.
    Command(Command),
    /// The config file was read again.
    ConfigChanged(Box<Config>),
}

/// Something the backend must make true.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Put a window at this frame.
    SetFrame {
        /// The window.
        window: WindowId,
        /// Where it goes.
        frame: Rect,
    },
    /// Give a window keyboard focus.
    Focus(WindowId),
    /// Take a window out of sight: its workspace is not shown.
    Hide(WindowId),
    /// Bring a hidden window back.
    Show(WindowId),
    /// Ask a window to close.
    Close(WindowId),
    /// Move the pointer.
    MovePointer {
        /// Target x.
        x: i32,
        /// Target y.
        y: i32,
        /// Leave the pointer alone when it is already inside this rectangle.
        unless_within: Option<Rect>,
    },
    /// Listen for exactly these key combinations and no others.
    RegisterHotkeys(Vec<KeyCombo>),
    /// Tell the user something.
    ShowMessage(String),
    /// Read the config file and send [`Event::ConfigChanged`], or tell the user why not.
    ReloadConfig,
    /// Confirm that `run-callback on-window-detected` ran the window rules again.
    WindowRulesApplied {
        /// How many windows a rule moved or changed.
        changed: usize,
    },
    /// Leave the fullscreen of the system for the desktop. The window that had focus is in the
    /// fullscreen of the system on a workspace that is no longer shown, and the focused
    /// workspace has no window to focus that would bring the desktop back by itself.
    ShowDesktop,
    /// Have a window that is in the fullscreen of the system on this monitor, in fullscreen:
    /// its workspace is shown there. The system does not move such a window by itself, so the
    /// backend takes it out of fullscreen, moves it and puts it back. A window that is on the
    /// monitor already is left alone.
    MoveFullscreen {
        /// The window.
        window: WindowId,
        /// The part of the monitor windows may use.
        to: Rect,
    },
}

/// The window manager.
#[derive(Debug, Clone)]
pub struct Engine {
    config: Config,
    capabilities: Capabilities,
    tree: Tree,
    focus: Focus,
    monitors: Monitors,
    fullscreen: Fullscreen,
    rules: Rules,
    mode: String,
    /// What the backend last reported about each window; the frame is updated when a frame is
    /// asked for, on the assumption that the window takes it.
    windows: BTreeMap<WindowId, WindowInfo>,
    /// The frame last asked for, and how often it was asked again after the window left it.
    requested: BTreeMap<WindowId, (Rect, u8)>,
    /// The last frames asked for each window, newest last: a report of one of them is old.
    asked_before: BTreeMap<WindowId, Vec<Rect>>,
    /// The smallest size learned for each window that took more room than its place.
    smallest: BTreeMap<WindowId, min_size::Smallest>,
    /// Frames of floating windows from before they went fullscreen.
    restore: BTreeMap<WindowId, Rect>,
    hidden: BTreeSet<WindowId>,
    /// Windows that appeared and have been neither shown nor hidden since.
    unseen: BTreeSet<WindowId>,
    /// Windows the system minimized or put in its own fullscreen.
    states: BTreeMap<WindowId, WindowState>,
    /// The monitor the system shows each window on that is in its fullscreen.
    fullscreen_on: BTreeMap<WindowId, MonitorId>,
    /// Whether to ask again for every such window to be on the monitor of its workspace: the
    /// backend may not have carried out what was asked before.
    fullscreen_again: bool,
    /// Applications the system has hidden.
    hidden_apps: BTreeSet<String>,
    /// Where each window was before the system took it out of the layout.
    homes: BTreeMap<WindowId, Home>,
    /// Windows whose placement, floating or tiled, was chosen with a `layout` command, by the
    /// user or by a window rule: a change of their kind does not place them again.
    placed_by_command: BTreeSet<WindowId>,
    /// The window the backend has focused, as far as the engine knows.
    backend_focus: Option<WindowId>,
    started: bool,
    /// The window the user holds with the pointer.
    held: Option<grab::Held>,
    /// A saved layout to build at the first scan.
    to_restore: Option<crate::saved::Saved>,
    /// The monitor that showed the focused workspace after the last event.
    focused_monitor: Option<MonitorId>,
    /// Set while `on-mode-changed` runs, so it cannot start itself again.
    in_mode_callback: bool,
    effects: Vec<Effect>,
}

impl Engine {
    /// A window manager with no monitors and no windows. Send it a [`Event::Scan`] to start.
    #[must_use]
    pub fn new(config: Config, capabilities: Capabilities) -> Self {
        let mut tree = Tree::new();
        let first = config
            .persistent_workspaces
            .first()
            .map_or("1", String::as_str);
        let workspace = tree.add_workspace(
            first,
            config.default_root_container_layout,
            Orientation::Horizontal,
        );
        Self {
            config,
            capabilities,
            tree,
            focus: Focus::new(workspace),
            monitors: Monitors::new(),
            fullscreen: Fullscreen::new(),
            rules: Rules::new(),
            mode: MAIN_MODE.to_owned(),
            windows: BTreeMap::new(),
            requested: BTreeMap::new(),
            asked_before: BTreeMap::new(),
            smallest: BTreeMap::new(),
            restore: BTreeMap::new(),
            hidden: BTreeSet::new(),
            unseen: BTreeSet::new(),
            states: BTreeMap::new(),
            fullscreen_on: BTreeMap::new(),
            fullscreen_again: false,
            hidden_apps: BTreeSet::new(),
            homes: BTreeMap::new(),
            placed_by_command: BTreeSet::new(),
            backend_focus: None,
            started: false,
            to_restore: None,
            held: None,
            focused_monitor: None,
            in_mode_callback: false,
            effects: Vec::new(),
        }
    }

    /// The window tree.
    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// What is focused.
    #[must_use]
    pub fn focus(&self) -> &Focus {
        &self.focus
    }

    /// The monitors and the workspaces they show.
    #[must_use]
    pub fn monitors(&self) -> &Monitors {
        &self.monitors
    }

    /// The loaded config.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The name of the active binding mode.
    #[must_use]
    pub fn mode(&self) -> &str {
        &self.mode
    }

    /// What the system did to a window that takes it out of the layout, as last reported.
    #[must_use]
    pub fn window_state(&self, window: &WindowId) -> WindowState {
        self.states.get(window).copied().unwrap_or_default()
    }

    /// What is known about every managed window, in the order of their identifiers.
    pub fn windows(&self) -> impl Iterator<Item = &WindowInfo> {
        self.windows.values()
    }

    /// Whether the backend should scan from time to time, because it cannot report every change.
    #[must_use]
    pub fn wants_periodic_scans(&self) -> bool {
        !self.capabilities.reports_closed_windows
    }

    /// Takes in one event and returns what the backend must do about it, in order.
    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Scan {
                monitors,
                windows,
                focused,
            } => self.scan(monitors, windows, focused.as_ref()),
            Event::WindowAppeared(info) => self.appear(info, false),
            Event::WindowChanged(info) => self.changed(info),
            Event::WindowGone(window) => self.gone(&window),
            Event::WindowMoved { window, frame } | Event::WindowResized { window, frame } => {
                if let Some(info) = self.windows.get_mut(&window) {
                    info.frame = frame;
                }
                self.took_frame(&window, frame);
            }
            Event::WindowState { window, state } => {
                if state == WindowState::Normal {
                    self.states.remove(&window);
                } else {
                    self.states.insert(window.clone(), state);
                }
                self.place_by_state(&window);
                self.normalize();
                self.fullscreen.forget_stale(&self.tree);
            }
            Event::PointerOver(window) => self.pointer_over(&window),
            Event::WindowGrabbed(window) => self.grabbed(&window),
            Event::WindowReleased { window, pointer } => self.released(&window, pointer),
            Event::WindowFocused(window) => self.backend_focused(&window),
            Event::AppLaunched { .. } => {}
            Event::AppQuit { app_id } => {
                self.hidden_apps.remove(&app_id);
                for window in self.windows_of(&app_id) {
                    self.gone(&window);
                }
            }
            Event::AppHidden { app_id, hidden } => self.app_hidden(&app_id, hidden),
            Event::MonitorsChanged(monitors) => {
                self.monitors.update(monitors);
                self.workspaces().settle();
            }
            Event::HotkeyPressed(combo) => {
                let chain = self
                    .config
                    .mode(&self.mode)
                    .and_then(|mode| mode.commands(combo))
                    .cloned()
                    .unwrap_or_default();
                let _ = self.run_and_report(&chain, false);
            }
            Event::Command(command) => {
                let _ = self.run_and_report(&Chain::from(command), true);
            }
            Event::ConfigChanged(config) => {
                self.config = *config;
                if self.config.mode(&self.mode).is_none() {
                    MAIN_MODE.clone_into(&mut self.mode);
                }
                self.register_hotkeys();
                self.workspaces().settle();
                self.normalize();
            }
        }
        self.finish()
    }

    /// Runs a command text that came from outside, such as the command line, like
    /// [`Event::Command`] does for one command, and also returns the result of the whole text.
    ///
    /// Every failure that no `||` handles is told in an [`Effect::ShowMessage`].
    pub fn handle_chain(&mut self, chain: &Chain) -> (Result<(), Refusal>, Vec<Effect>) {
        let result = self.run_and_report(chain, true);
        (result, self.finish())
    }

    /// What every event ends with: the monitor callback, and the effects of the new state.
    fn finish(&mut self) -> Vec<Effect> {
        self.focused_monitor_callback();
        self.sync();
        std::mem::take(&mut self.effects)
    }

    /// Forgets what the backend was told and says all of it again: the key combinations,
    /// which windows are hidden, the frames that differ and the focus. For a backend that was
    /// told to leave the windows alone for a while.
    pub fn resync(&mut self) -> Vec<Effect> {
        self.hidden.clear();
        self.requested.clear();
        self.backend_focus = None;
        self.fullscreen_again = true;
        self.register_hotkeys();
        self.sync();
        std::mem::take(&mut self.effects)
    }

    // Views for the command modules.

    fn workspaces(&mut self) -> Workspaces<'_> {
        Workspaces {
            tree: &mut self.tree,
            focus: &mut self.focus,
            monitors: &mut self.monitors,
            config: &self.config,
        }
    }

    fn directional(&mut self) -> Directional<'_> {
        Directional {
            tree: &mut self.tree,
            focus: &mut self.focus,
            monitors: &self.monitors,
            config: &self.config,
        }
    }

    fn arrange(&mut self) -> Arrange<'_> {
        Arrange {
            tree: &mut self.tree,
            focus: &mut self.focus,
            fullscreen: &mut self.fullscreen,
            config: &self.config,
        }
    }

    fn normalize(&mut self) {
        self.tree
            .normalize(Normalization::from_config(&self.config));
    }

    fn windows_of(&self, app_id: &str) -> Vec<WindowId> {
        self.windows
            .values()
            .filter(|info| info.app_id == app_id)
            .map(|info| info.id.clone())
            .collect()
    }

    // Events.

    fn scan(
        &mut self,
        monitors: Vec<Monitor>,
        windows: Vec<WindowInfo>,
        focused: Option<&WindowId>,
    ) {
        self.monitors.update(monitors);
        self.workspaces().settle();
        let gone: Vec<WindowId> = self
            .windows
            .keys()
            .filter(|known| !windows.iter().any(|info| info.id == **known))
            .cloned()
            .collect();
        for window in gone {
            self.gone(&window);
        }
        let during_startup = !self.started;
        if during_startup {
            self.build_saved(&windows);
        }
        for info in windows {
            self.appear(info, during_startup);
        }
        // A state reported for a window that did not appear belongs to no window.
        let known = &self.windows;
        self.states.retain(|window, _| known.contains_key(window));
        if let Some(window) = focused {
            self.backend_focused(window);
        }
        if !self.started {
            self.started = true;
            self.register_hotkeys();
            self.focused_monitor = self.monitor_in_focus();
            let _ = self.run_and_report(&self.config.after_startup_command.clone(), false);
        }
    }

    fn monitor_in_focus(&self) -> Option<MonitorId> {
        self.monitors
            .showing(self.focus.workspace())
            .map(|monitor| monitor.id.clone())
    }

    /// Runs `on-focused-monitor-changed` when focus is on another monitor than after the last
    /// event. What the callback itself changes does not run it again.
    fn focused_monitor_callback(&mut self) {
        let now = self.monitor_in_focus();
        if now == self.focused_monitor {
            return;
        }
        let moved = self.started && now.is_some() && self.focused_monitor.is_some();
        self.focused_monitor = now;
        if moved {
            let _ = self.run_and_report(&self.config.on_focused_monitor_changed.clone(), false);
            self.focused_monitor = self.monitor_in_focus();
        }
    }

    /// Activates a mode, registers its bindings and runs `on-mode-changed`.
    fn set_mode(&mut self, name: &str) -> Result<(), Refusal> {
        if self.config.mode(name).is_none() {
            return Err(Refusal::UnknownMode(name.to_owned()));
        }
        if self.mode == name {
            return Ok(());
        }
        name.clone_into(&mut self.mode);
        self.register_hotkeys();
        if self.in_mode_callback {
            self.effects.push(Effect::ShowMessage(format!(
                "on-mode-changed changed the mode to '{name}'; it was not run again for that change"
            )));
            return Ok(());
        }
        self.in_mode_callback = true;
        let _ = self.run_and_report(&self.config.on_mode_changed.clone(), false);
        self.in_mode_callback = false;
        Ok(())
    }

    fn appear(&mut self, info: WindowInfo, during_startup: bool) {
        let id = info.id.clone();
        if self.tree.node_of(&id).is_some() {
            // Placed already, as from the saved layout.
            self.unseen.insert(id.clone());
            self.windows.insert(id.clone(), info);
            self.place_reported_state(&id);
            return;
        }
        let workspace = self.workspace_for_new_window(&info);
        let target = match info.kind {
            WindowKind::Dialog => Target::Slot(workspace, Slot::Floating),
            WindowKind::Normal => self.place_for_new_window(workspace),
        };
        if self.tree.insert_window(id.clone(), target).is_err() {
            return;
        }
        self.unseen.insert(id.clone());
        self.windows.insert(id.clone(), info);
        self.normalize();
        let commands = self.rule_commands(&id, during_startup, false);
        self.run_for_window(&id, &commands);
        // After the rules, so that the window is set aside on the workspace they chose.
        self.place_reported_state(&id);
    }

    /// Sets a window aside when its state was reported before it appeared.
    fn place_reported_state(&mut self, window: &WindowId) {
        if self.states.contains_key(window) {
            self.place_by_state(window);
            self.normalize();
            self.fullscreen.forget_stale(&self.tree);
        }
    }

    /// The workspace a new window goes to before the rules run: the focused one. A window that
    /// is in the fullscreen of the system already, as found at startup, goes to the workspace
    /// shown on the monitor where the system shows it.
    fn workspace_for_new_window(&self, info: &WindowInfo) -> WorkspaceId {
        let focused = self.focus.workspace();
        if self.states.get(&info.id) != Some(&WindowState::NativeFullscreen) {
            return focused;
        }
        self.monitor_at(info.frame)
            .and_then(|monitor| self.monitors.shown_on(&monitor.id))
            .unwrap_or(focused)
    }

    /// The monitor that holds the centre of a frame.
    fn monitor_at(&self, frame: Rect) -> Option<&Monitor> {
        let (x, y) = (
            frame.x.saturating_add(frame.width / 2),
            frame.y.saturating_add(frame.height / 2),
        );
        self.monitors.list().iter().find(|monitor| {
            let area = monitor.frame;
            x >= area.x && x < area.right() && y >= area.y && y < area.bottom()
        })
    }

    /// Asks for every window in the fullscreen of the system to be on the monitor that shows
    /// its workspace. Nothing is asked for a workspace that no monitor shows: the window is
    /// moved when the workspace comes into view. After [`Engine::resync`] it is asked for every
    /// such window that is shown, and the backend leaves alone the ones that are there already.
    fn move_native_fullscreen(&mut self) {
        let again = std::mem::take(&mut self.fullscreen_again);
        let in_fullscreen: Vec<WindowId> = self
            .states
            .iter()
            .filter(|(_, state)| **state == WindowState::NativeFullscreen)
            .map(|(window, _)| window.clone())
            .collect();
        self.fullscreen_on
            .retain(|window, _| in_fullscreen.contains(window));
        for window in in_fullscreen {
            let Some(info) = self.windows.get(&window) else {
                continue;
            };
            let wanted = self
                .tree
                .node_of(&window)
                .and_then(|node| self.tree.workspace_of(node))
                .and_then(|workspace| self.monitors.showing(workspace));
            // Where the system shows it is where it was when it entered fullscreen.
            let known = self
                .fullscreen_on
                .get(&window)
                .filter(|monitor| self.monitors.get(monitor).is_some())
                .cloned()
                .or_else(|| {
                    self.monitor_at(info.frame)
                        .map(|monitor| monitor.id.clone())
                });
            let Some(wanted) = wanted else {
                if let Some(known) = known {
                    self.fullscreen_on.insert(window, known);
                }
                continue;
            };
            let (to, wanted) = (wanted.visible, wanted.id.clone());
            if again || known.is_some_and(|known| known != wanted) {
                self.effects.push(Effect::MoveFullscreen {
                    window: window.clone(),
                    to,
                });
            }
            self.fullscreen_on.insert(window, wanted);
        }
    }

    /// A new tiled window goes right after the focused one, or after the window used last.
    fn place_for_new_window(&self, workspace: WorkspaceId) -> Target {
        let Some(root) = self.tree.root(workspace) else {
            return Target::Slot(workspace, Slot::Floating);
        };
        self.focus
            .window(&self.tree)
            .filter(|node| {
                self.tree.parent(*node).is_some()
                    && self.tree.workspace_of(*node) == Some(workspace)
            })
            .or_else(|| self.tree.most_recent_window(root))
            .and_then(|anchor| {
                let parent = self.tree.parent(anchor)?;
                let index = self
                    .tree
                    .children(parent)
                    .iter()
                    .position(|child| *child == anchor)?;
                Some(Target::Container {
                    parent,
                    index: index + 1,
                })
            })
            .unwrap_or_else(|| Target::end_of(root))
    }

    fn rule_commands(&mut self, window: &WindowId, during_startup: bool, again: bool) -> Chain {
        let Some(info) = self.windows.get(window) else {
            return Chain::default();
        };
        let workspace = self
            .tree
            .node_of(window)
            .and_then(|node| self.tree.workspace_of(node))
            .and_then(|workspace| self.tree.workspace_name(workspace))
            .unwrap_or_default();
        let facts = WindowFacts {
            app_id: &info.app_id,
            app_name: &info.app_name,
            title: &info.title,
            workspace,
            during_startup,
        };
        let rules = &self.config.window_rules;
        if again {
            self.rules.rerun(rules, window, &facts)
        } else {
            self.rules.detect(rules, window, &facts)
        }
    }

    /// Runs commands as if `window` were focused, which a new window is about to be anyway.
    fn run_for_window(&mut self, window: &WindowId, commands: &Chain) {
        if commands.is_empty() || !self.focus.focus_window(&mut self.tree, window) {
            return;
        }
        let _ = self.run_and_report(commands, false);
    }

    /// New facts about a window the core knows. See [`Event::WindowChanged`].
    fn changed(&mut self, mut info: WindowInfo) {
        let Some(known) = self.windows.get(&info.id) else {
            return;
        };
        let kind_changed = known.kind != info.kind;
        info.frame = known.frame;
        let id = info.id.clone();
        self.windows.insert(id.clone(), info);
        if kind_changed && !self.placed_by_command.contains(&id) {
            self.place_by_kind(&id);
        }
    }

    /// Puts a window where its kind belongs: a dialog floating, an ordinary window tiled. A
    /// window the system took out of the layout goes there when it comes back.
    fn place_by_kind(&mut self, window: &WindowId) {
        let Some(node) = self.tree.node_of(window) else {
            return;
        };
        let Some(workspace) = self.tree.workspace_of(node) else {
            return;
        };
        let Some(kind) = self.windows.get(window).map(|info| info.kind) else {
            return;
        };
        let tiled = self.tree.parent(node).is_some();
        let floating = self.tree.slot(workspace, Slot::Floating).contains(&node);
        if !tiled && !floating {
            // Minimized, in the fullscreen of the system, or of a hidden application: without
            // a home it returns where its kind belongs.
            self.homes.remove(window);
            return;
        }
        let target = match kind {
            WindowKind::Dialog if tiled => Target::Slot(workspace, Slot::Floating),
            WindowKind::Normal if floating => self.place_for_new_window(workspace),
            _ => return,
        };
        if self.tree.move_node(node, target).is_ok() {
            self.normalize();
            self.fullscreen.forget_stale(&self.tree);
        }
    }

    fn gone(&mut self, window: &WindowId) {
        if self.held_window() == Some(window) {
            self.held = None;
        }
        let _ = self.tree.remove_window(window);
        self.windows.remove(window);
        self.requested.remove(window);
        self.asked_before.remove(window);
        self.smallest.remove(window);
        self.restore.remove(window);
        self.hidden.remove(window);
        self.unseen.remove(window);
        self.states.remove(window);
        self.homes.remove(window);
        self.placed_by_command.remove(window);
        if self.backend_focus.as_ref() == Some(window) {
            self.backend_focus = None;
        }
        self.normalize();
        self.focus.forget_closed_windows(&self.tree);
        self.rules.forget_closed_windows(&self.tree);
        self.fullscreen.forget_stale(&self.tree);
    }

    fn backend_focused(&mut self, window: &WindowId) {
        if self.tree.node_of(window).is_none() {
            return;
        }
        self.backend_focus = Some(window.clone());
        if self.focus.focus_window(&mut self.tree, window) {
            // The window may be on a workspace that is not shown: show it.
            self.workspaces().settle();
        }
    }

    fn app_hidden(&mut self, app_id: &str, hidden: bool) {
        if hidden {
            self.hidden_apps.insert(app_id.to_owned());
        } else {
            self.hidden_apps.remove(app_id);
        }
        for window in self.windows_of(app_id) {
            self.place_by_state(&window);
        }
        self.normalize();
        self.fullscreen.forget_stale(&self.tree);
    }

    /// Takes a window out of the layout when the system minimized it, put it in its own
    /// fullscreen or hid its application, and returns it to where it was when that is over.
    fn place_by_state(&mut self, window: &WindowId) {
        let Some(node) = self.tree.node_of(window) else {
            return;
        };
        let Some(workspace) = self.tree.workspace_of(node) else {
            return;
        };
        let info = self.windows.get(window);
        let app_is_hidden = info.is_some_and(|info| self.hidden_apps.contains(&info.app_id));
        let wanted = match self.states.get(window) {
            Some(WindowState::Minimized) => Some(Slot::Minimized),
            Some(WindowState::NativeFullscreen) => Some(Slot::NativeFullscreen),
            _ if app_is_hidden => Some(Slot::HiddenApp),
            _ => None,
        };
        let location = self.tree.location(node);
        let aside = match location {
            Some(Location::Slot(
                _,
                slot @ (Slot::Minimized | Slot::NativeFullscreen | Slot::HiddenApp),
            )) => Some(slot),
            _ => None,
        };
        if wanted == aside {
            return;
        }
        let Some(slot) = wanted else {
            self.return_home(window, node, workspace);
            return;
        };
        // Only the place in the layout is remembered, not a place in another of these sets.
        if aside.is_none() {
            let home = match location {
                Some(Location::Container(parent)) => Home::Tiled {
                    parent,
                    index: self
                        .tree
                        .children(parent)
                        .iter()
                        .position(|child| *child == node)
                        .unwrap_or(usize::MAX),
                    weight: self.tree.weight(node),
                },
                _ => Home::Floating,
            };
            self.homes.insert(window.clone(), home);
        }
        let _ = self.tree.move_node(node, Target::Slot(workspace, slot));
    }

    /// Puts a window back where it was before the system took it out of the layout. When that
    /// place is gone, a tiled window goes to the end of its workspace.
    fn return_home(&mut self, window: &WindowId, node: NodeId, workspace: WorkspaceId) {
        let floating = Target::Slot(workspace, Slot::Floating);
        let end_of_workspace = self.tree.root(workspace).map_or(floating, Target::end_of);
        let home = self.homes.remove(window);
        let target = match home {
            Some(Home::Tiled { parent, index, .. })
                if self.tree.is_container(parent)
                    && self.tree.workspace_of(parent) == Some(workspace) =>
            {
                Target::Container { parent, index }
            }
            Some(Home::Floating) => floating,
            Some(Home::Tiled { .. }) => end_of_workspace,
            None => match self.windows.get(window).map(|info| info.kind) {
                Some(WindowKind::Dialog) => floating,
                _ => end_of_workspace,
            },
        };
        if self.tree.move_node(node, target).is_ok()
            && let (
                Some(Home::Tiled {
                    weight: Some(weight),
                    ..
                }),
                Target::Container { index, .. },
            ) = (home, target)
            && index != usize::MAX
        {
            let _ = self.tree.set_weight(node, weight);
        }
    }

    // Commands.

    fn register_hotkeys(&mut self) {
        let combos = self
            .config
            .mode(&self.mode)
            .map_or_default(|mode| mode.bindings.iter().map(|binding| binding.combo).collect());
        self.effects.push(Effect::RegisterHotkeys(combos));
    }

    /// Runs a chain and tells the user about each failure that no `||` handles: every one of
    /// them with `tell_everything`, otherwise only those worth telling after a key press.
    /// Returns the result of the whole chain.
    fn run_and_report(&mut self, chain: &Chain, tell_everything: bool) -> Result<(), Refusal> {
        chain.run(|command, handled| {
            let result = self.run(command);
            if let Err(refusal) = &result
                && !handled
                && (tell_everything || refusal.is_worth_telling())
            {
                self.effects
                    .push(Effect::ShowMessage(format!("{command}: {refusal}")));
            }
            result
        })
    }

    /// Runs one command on the focused window or workspace.
    ///
    /// # Errors
    ///
    /// Returns why the command changed nothing.
    pub fn run(&mut self, command: &Command) -> Result<(), Refusal> {
        match command {
            Command::Focus(direction) => match self.floating_focused() {
                Some(node) => {
                    let start = self.tiled_at_centre_of(node);
                    self.directional().focus_from(start, *direction)
                }
                None => self.directional().focus(*direction),
            },
            Command::Move(direction) => self.directional().move_window(*direction),
            Command::Swap(direction) => self.directional().swap(*direction),
            Command::JoinWith(direction) => self.directional().join_with(*direction),
            Command::Split(orientation) => self.directional().split(*orientation),
            Command::FocusMonitor(target) => self.workspaces().focus_monitor(*target),
            Command::MoveMouse(target) => self.move_mouse(*target),
            Command::Resize(dimension, amount) => {
                let input = self
                    .input_for(self.focus.workspace())
                    .ok_or(Refusal::NoMonitor)?;
                self.arrange().resize(*dimension, *amount, &input)
            }
            Command::BalanceSizes => {
                self.arrange().balance_sizes();
                Ok(())
            }
            Command::Layout(names) => {
                let window = self
                    .focus
                    .window(&self.tree)
                    .and_then(|node| self.tree.window(node).cloned());
                let result = self.arrange().layout(names);
                let places = names
                    .iter()
                    .any(|name| matches!(name, LayoutName::Floating | LayoutName::Tiling));
                if let (Ok(()), true, Some(window)) = (&result, places, window) {
                    self.placed_by_command.insert(window);
                }
                result
            }
            Command::Fullscreen => self.arrange().fullscreen(),
            Command::FlattenWorkspaceTree => {
                self.arrange().flatten_workspace_tree();
                Ok(())
            }
            Command::Workspace(name) => {
                self.workspaces().switch_to(name);
                Ok(())
            }
            Command::WorkspaceBackAndForth => self.workspaces().back_and_forth(),
            Command::MoveNodeToWorkspace(name) => self.workspaces().move_window_to_workspace(name),
            Command::MoveNodeToMonitor {
                wrap_around,
                target,
            } => self
                .workspaces()
                .move_window_to_monitor(*target, *wrap_around),
            Command::MoveWorkspaceToMonitor {
                wrap_around,
                target,
            } => self
                .workspaces()
                .move_workspace_to_monitor(*target, *wrap_around),
            Command::SummonWorkspace(name) => self.workspaces().summon(name),
            Command::Close => {
                let window = self
                    .focus
                    .focused(&self.tree)
                    .window
                    .ok_or(Refusal::NoWindow)?;
                self.effects.push(Effect::Close(window));
                Ok(())
            }
            Command::CloseAllWindowsButCurrent => {
                let keep = self
                    .focus
                    .focused(&self.tree)
                    .window
                    .ok_or(Refusal::NoWindow)?;
                for window in self.shown_windows(self.focus.workspace()) {
                    if window != keep {
                        self.effects.push(Effect::Close(window));
                    }
                }
                Ok(())
            }
            Command::Mode(name) => self.set_mode(name),
            Command::ReloadConfig => {
                self.effects.push(Effect::ReloadConfig);
                Ok(())
            }
            Command::RunWindowRules { for_every_window } => {
                self.run_window_rules(*for_every_window)
            }
        }
    }

    fn run_window_rules(&mut self, for_every_window: bool) -> Result<(), Refusal> {
        let before = self.focus.focused(&self.tree);
        let windows: Vec<WindowId> = if for_every_window {
            self.windows.keys().cloned().collect()
        } else {
            vec![before.window.clone().ok_or(Refusal::NoWindow)?]
        };
        let mut changed = 0;
        for window in &windows {
            let commands = self.rule_commands(window, false, true);
            if commands.is_empty() {
                continue;
            }
            // Focus is not a change: the commands run as if the window had focus.
            let shape = (self.tree.without_use_order(), self.fullscreen.clone());
            self.run_for_window(window, &commands);
            if (self.tree.without_use_order(), self.fullscreen.clone()) != shape {
                changed += 1;
            }
        }
        if for_every_window {
            // Going through every window must not leave focus on the last one.
            self.focus.focus_workspace(before.workspace);
            if let Some(window) = &before.window {
                self.focus.focus_window(&mut self.tree, window);
            }
            self.workspaces().settle();
        }
        self.effects.push(Effect::WindowRulesApplied { changed });
        Ok(())
    }

    /// The focused window, when it floats.
    fn floating_focused(&self) -> Option<NodeId> {
        let node = self.focus.window(&self.tree)?;
        matches!(
            self.tree.location(node),
            Some(Location::Slot(_, Slot::Floating))
        )
        .then_some(node)
    }

    /// The tiled window under the centre of a floating window, or the one nearest to it. Where
    /// frames overlap, as in an accordion, the most recently used of them: the one on top.
    fn tiled_at_centre_of(&self, node: NodeId) -> Option<NodeId> {
        let workspace = self.tree.workspace_of(node)?;
        let frame = self.windows.get(self.tree.window(node)?)?.frame;
        let x = i64::from(frame.x) + i64::from(frame.width) / 2;
        let y = i64::from(frame.y) + i64::from(frame.height) / 2;
        // How far a point lies outside a span: zero inside it.
        let off = |point: i64, start: i32, end: i32| {
            (i64::from(start) - point)
                .max(point - i64::from(end))
                .max(0)
        };
        let input = self.input_for(workspace)?;
        let recency = self.focus.windows_by_recency(&self.tree, workspace);
        let rank = |node: NodeId| {
            recency
                .iter()
                .position(|n| *n == node)
                .unwrap_or(usize::MAX)
        };
        layout(&self.tree, workspace, &input)
            .into_iter()
            .filter(|placement| self.tree.parent(placement.node).is_some())
            .min_by_key(|placement| {
                let rect = placement.rect;
                let dx = off(x, rect.x, rect.right() - 1);
                let dy = off(y, rect.y, rect.bottom() - 1);
                (dx * dx + dy * dy, rank(placement.node))
            })
            .map(|placement| placement.node)
    }

    fn move_mouse(&mut self, target: MouseTarget) -> Result<(), Refusal> {
        let workspace = self.focus.workspace();
        let area = match target {
            MouseTarget::MonitorLazyCenter | MouseTarget::MonitorForceCenter => {
                self.monitors
                    .showing(workspace)
                    .ok_or(Refusal::NoMonitor)?
                    .frame
            }
            MouseTarget::WindowLazyCenter | MouseTarget::WindowForceCenter => {
                let node = self.focus.window(&self.tree).ok_or(Refusal::NoWindow)?;
                let input = self.input_for(workspace).ok_or(Refusal::NoMonitor)?;
                layout(&self.tree, workspace, &input)
                    .into_iter()
                    .find(|placement| placement.node == node)
                    .map(|placement| placement.rect)
                    .or_else(|| {
                        let window = self.tree.window(node)?;
                        Some(self.windows.get(window)?.frame)
                    })
                    .ok_or(Refusal::NoWindow)?
            }
        };
        let lazy = matches!(
            target,
            MouseTarget::MonitorLazyCenter | MouseTarget::WindowLazyCenter
        );
        self.effects.push(Effect::MovePointer {
            x: area.x.saturating_add(area.width / 2),
            y: area.y.saturating_add(area.height / 2),
            unless_within: lazy.then_some(area),
        });
        Ok(())
    }

    // From state to effects.

    /// What the layout of a workspace depends on, when a monitor shows it.
    fn input_for(&self, workspace: WorkspaceId) -> Option<LayoutInput> {
        let monitor = self.monitors.showing(workspace)?;
        Some(LayoutInput {
            area: monitor.visible,
            gaps: self
                .config
                .gaps
                .for_monitor(|pattern| self.monitors.matches(pattern, monitor)),
            accordion_padding: i32::try_from(self.config.accordion_padding).unwrap_or(i32::MAX),
            fullscreen: self.fullscreen.on(&self.tree, workspace),
        })
    }

    /// The tiled and floating windows of a workspace.
    fn shown_windows(&self, workspace: WorkspaceId) -> Vec<WindowId> {
        let tiled = self
            .tree
            .root(workspace)
            .map_or_default(|root| self.tree.windows_in(root));
        tiled
            .iter()
            .chain(self.tree.slot(workspace, Slot::Floating))
            .filter_map(|node| self.tree.window(*node).cloned())
            .collect()
    }

    /// Emits the effects that bring the backend in line with the state.
    fn sync(&mut self) {
        if self.monitors.list().is_empty() {
            return;
        }
        let mut visible = BTreeSet::new();
        let mut frames = Vec::new();
        for workspace in self.tree.workspaces().collect::<Vec<_>>() {
            let Some(input) = self.input_for(workspace) else {
                continue;
            };
            visible.extend(self.shown_windows(workspace));
            for placement in layout(&self.tree, workspace, &input) {
                if let Some(window) = self.tree.window(placement.node) {
                    let tiled = self.tree.parent(placement.node).is_some();
                    frames.push((window.clone(), placement.rect, tiled));
                }
            }
        }

        self.move_native_fullscreen();

        // Visibility first, so a window is not seen moving into place.
        let come_into_sight = self.show_and_hide(&visible);

        let placed: BTreeSet<WindowId> = frames.iter().map(|(window, ..)| window.clone()).collect();
        for window in come_into_sight {
            if !placed.contains(&window) {
                self.bring_into_sight(window);
            }
        }
        let held = self.held_window().cloned();
        for (window, frame, tiled) in frames {
            // A window the user holds is where the user wants it for now.
            if held.as_ref() == Some(&window) {
                continue;
            }
            let Some(info) = self.windows.get_mut(&window) else {
                continue;
            };
            let ask = match self.requested.get_mut(&window) {
                Some((asked, corrections)) if *asked == frame => {
                    // The window left the frame it was given: put it back, a few times at most.
                    let moved = info.frame != frame && *corrections < MAX_CORRECTIONS;
                    if moved {
                        *corrections += 1;
                    }
                    moved
                }
                _ => {
                    self.requested.insert(window.clone(), (frame, 0));
                    info.frame != frame
                }
            };
            if ask {
                if !tiled {
                    self.restore.entry(window.clone()).or_insert(info.frame);
                }
                info.frame = frame;
                min_size::remember_asked(&mut self.asked_before, &window, frame);
                self.effects.push(Effect::SetFrame { window, frame });
            }
        }
        // A floating window that is no longer fullscreen returns to where it was.
        let returning: Vec<WindowId> = self
            .restore
            .keys()
            .filter(|window| !placed.contains(*window))
            .cloned()
            .collect();
        for window in returning {
            self.requested.remove(&window);
            if let (Some(frame), Some(info)) =
                (self.restore.remove(&window), self.windows.get_mut(&window))
            {
                info.frame = frame;
                self.effects.push(Effect::SetFrame { window, frame });
            }
        }
        self.requested.retain(|window, _| placed.contains(window));

        match self.focus.focused(&self.tree).window {
            Some(window) => {
                if self.backend_focus.as_ref() != Some(&window) {
                    self.backend_focus = Some(window.clone());
                    self.effects.push(Effect::Focus(window));
                }
            }
            None => {
                if self
                    .backend_focus
                    .as_ref()
                    .is_some_and(|window| self.left_in_native_fullscreen(window))
                {
                    self.backend_focus = None;
                    self.effects.push(Effect::ShowDesktop);
                }
            }
        }
    }

    /// Shows the managed windows in `visible` and hides the others. Returns the windows that
    /// came into sight: the ones that appeared or were shown again.
    fn show_and_hide(&mut self, visible: &BTreeSet<WindowId>) -> Vec<WindowId> {
        let managed: Vec<WindowId> = self
            .tree
            .workspaces()
            .flat_map(|workspace| self.shown_windows(workspace))
            .collect();
        let mut come_into_sight = Vec::new();
        for window in &managed {
            let appeared = self.unseen.remove(window);
            if visible.contains(window) {
                let shown_again = self.hidden.remove(window);
                if shown_again {
                    self.effects.push(Effect::Show(window.clone()));
                }
                if appeared || shown_again {
                    come_into_sight.push(window.clone());
                }
            } else if self.hidden.insert(window.clone()) {
                self.effects.push(Effect::Hide(window.clone()));
            }
        }
        come_into_sight
    }

    /// Puts a floating window that is out of sight on every monitor at the centre of the monitor
    /// of its workspace, at its own size. An application that quit while its window was hidden
    /// opens it again where it was hidden.
    fn bring_into_sight(&mut self, window: WindowId) {
        let Some(node) = self.tree.node_of(&window) else {
            return;
        };
        let Some(workspace) = self.tree.workspace_of(node) else {
            return;
        };
        if !self.tree.slot(workspace, Slot::Floating).contains(&node) {
            return;
        }
        let Some(area) = self
            .monitors
            .showing(workspace)
            .map(|monitor| monitor.visible)
        else {
            return;
        };
        let Some(info) = self.windows.get_mut(&window) else {
            return;
        };
        let monitors: Vec<Rect> = self.monitors.list().iter().map(|m| m.frame).collect();
        if !out_of_sight(&monitors, info.frame) {
            return;
        }
        let frame = Rect::new(
            area.x.saturating_add((area.width - info.frame.width) / 2),
            area.y.saturating_add((area.height - info.frame.height) / 2),
            info.frame.width,
            info.frame.height,
        );
        info.frame = frame;
        self.effects.push(Effect::SetFrame { window, frame });
    }

    /// Whether a window is in the fullscreen of the system on a workspace no monitor shows.
    fn left_in_native_fullscreen(&self, window: &WindowId) -> bool {
        self.states.get(window) == Some(&WindowState::NativeFullscreen)
            && self
                .tree
                .node_of(window)
                .and_then(|node| self.tree.workspace_of(node))
                .is_some_and(|workspace| self.monitors.showing(workspace).is_none())
    }
}

/// Whether a window shows on no monitor by more than a line one point wide, as a hidden window
/// does.
fn out_of_sight(monitors: &[Rect], window: Rect) -> bool {
    let shared = |start: i32, length: i32, other_start: i32, other_length: i32| {
        let from = i64::from(start).max(i64::from(other_start));
        let to = (i64::from(start) + i64::from(length))
            .min(i64::from(other_start) + i64::from(other_length));
        to - from
    };
    monitors.iter().all(|monitor| {
        shared(window.x, window.width, monitor.x, monitor.width) <= 1
            || shared(window.y, window.height, monitor.y, monitor.height) <= 1
    })
}
