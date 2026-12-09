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

use crate::arrange::{Arrange, Fullscreen};
use crate::command::{Command, MouseTarget};
use crate::config::Config;
use crate::directional::Directional;
use crate::focus::Focus;
use crate::keys::KeyCombo;
use crate::layout::{LayoutInput, Rect, layout};
use crate::monitors::{Monitor, MonitorId, Monitors};
use crate::rules::{Rules, WindowFacts};
use crate::tree::{
    Location, Normalization, Orientation, Slot, Target, Tree, WindowId, WorkspaceId,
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
    /// Frames of floating windows from before they went fullscreen.
    restore: BTreeMap<WindowId, Rect>,
    hidden: BTreeSet<WindowId>,
    /// The window the backend has focused, as far as the engine knows.
    backend_focus: Option<WindowId>,
    started: bool,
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
            restore: BTreeMap::new(),
            hidden: BTreeSet::new(),
            backend_focus: None,
            started: false,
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
            Event::WindowGone(window) => self.gone(&window),
            Event::WindowMoved { window, frame } | Event::WindowResized { window, frame } => {
                if let Some(info) = self.windows.get_mut(&window) {
                    info.frame = frame;
                }
            }
            Event::WindowFocused(window) => self.backend_focused(&window),
            Event::AppLaunched { .. } => {}
            Event::AppQuit { app_id } => {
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
                let commands = self
                    .config
                    .mode(&self.mode)
                    .and_then(|mode| mode.commands(combo))
                    .map_or_default(<[Command]>::to_vec);
                for command in &commands {
                    self.run_and_report(command, false);
                }
            }
            Event::Command(command) => self.run_and_report(&command, true),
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
        self.focused_monitor_callback();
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
        for info in windows {
            self.appear(info, during_startup);
        }
        if let Some(window) = focused {
            self.backend_focused(window);
        }
        if !self.started {
            self.started = true;
            self.register_hotkeys();
            self.focused_monitor = self.monitor_in_focus();
            for command in &self.config.after_startup_command.clone() {
                self.run_and_report(command, false);
            }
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
            for command in &self.config.on_focused_monitor_changed.clone() {
                self.run_and_report(command, false);
            }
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
        for command in &self.config.on_mode_changed.clone() {
            self.run_and_report(command, false);
        }
        self.in_mode_callback = false;
        Ok(())
    }

    fn appear(&mut self, info: WindowInfo, during_startup: bool) {
        let id = info.id.clone();
        if self.tree.node_of(&id).is_some() {
            self.windows.insert(id, info);
            return;
        }
        let workspace = self.focus.workspace();
        let target = match info.kind {
            WindowKind::Dialog => Target::Slot(workspace, Slot::Floating),
            WindowKind::Normal => self.place_for_new_window(workspace),
        };
        if self.tree.insert_window(id.clone(), target).is_err() {
            return;
        }
        self.windows.insert(id.clone(), info);
        self.normalize();
        let commands = self.rule_commands(&id, during_startup, false);
        self.run_for_window(&id, &commands);
    }

    /// A new tiled window goes right after the focused one, or after the window used last.
    fn place_for_new_window(&self, workspace: WorkspaceId) -> Target {
        let Some(root) = self.tree.root(workspace) else {
            return Target::Slot(workspace, Slot::Floating);
        };
        self.focus
            .window(&self.tree)
            .filter(|node| self.tree.parent(*node).is_some())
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

    fn rule_commands(
        &mut self,
        window: &WindowId,
        during_startup: bool,
        again: bool,
    ) -> Vec<Command> {
        let Some(info) = self.windows.get(window) else {
            return Vec::new();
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
        let commands = if again {
            self.rules.rerun(rules, window, &facts)
        } else {
            self.rules.detect(rules, window, &facts)
        };
        commands.into_iter().cloned().collect()
    }

    /// Runs commands as if `window` were focused, which a new window is about to be anyway.
    fn run_for_window(&mut self, window: &WindowId, commands: &[Command]) {
        if commands.is_empty() || !self.focus.focus_window(&mut self.tree, window) {
            return;
        }
        for command in commands {
            self.run_and_report(command, false);
        }
    }

    fn gone(&mut self, window: &WindowId) {
        let _ = self.tree.remove_window(window);
        self.windows.remove(window);
        self.requested.remove(window);
        self.restore.remove(window);
        self.hidden.remove(window);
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
        for window in self.windows_of(app_id) {
            let Some(node) = self.tree.node_of(&window) else {
                continue;
            };
            let Some(workspace) = self.tree.workspace_of(node) else {
                continue;
            };
            let is_hidden = matches!(
                self.tree.location(node),
                Some(Location::Slot(_, Slot::HiddenApp))
            );
            let target = match (hidden, is_hidden) {
                (true, false) => Target::Slot(workspace, Slot::HiddenApp),
                (false, true) => match self.windows.get(&window).map(|info| info.kind) {
                    Some(WindowKind::Dialog) => Target::Slot(workspace, Slot::Floating),
                    _ => self
                        .tree
                        .root(workspace)
                        .map_or(Target::Slot(workspace, Slot::Floating), Target::end_of),
                },
                _ => continue,
            };
            let _ = self.tree.move_node(node, target);
        }
        self.normalize();
        self.fullscreen.forget_stale(&self.tree);
    }

    // Commands.

    fn register_hotkeys(&mut self) {
        let combos = self
            .config
            .mode(&self.mode)
            .map_or_default(|mode| mode.bindings.iter().map(|binding| binding.combo).collect());
        self.effects.push(Effect::RegisterHotkeys(combos));
    }

    fn run_and_report(&mut self, command: &Command, tell_everything: bool) {
        if let Err(refusal) = self.run(command)
            && (tell_everything || refusal.is_worth_telling())
        {
            self.effects
                .push(Effect::ShowMessage(format!("{command}: {refusal}")));
        }
    }

    /// Runs one command on the focused window or workspace.
    ///
    /// # Errors
    ///
    /// Returns why the command changed nothing.
    pub fn run(&mut self, command: &Command) -> Result<(), Refusal> {
        match command {
            Command::Focus(direction) => self.directional().focus(*direction),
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
            Command::Layout(names) => self.arrange().layout(names),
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
        for window in &windows {
            let commands = self.rule_commands(window, false, true);
            self.run_for_window(window, &commands);
        }
        if for_every_window {
            // Going through every window must not leave focus on the last one.
            self.focus.focus_workspace(before.workspace);
            if let Some(window) = &before.window {
                self.focus.focus_window(&mut self.tree, window);
            }
            self.workspaces().settle();
        }
        Ok(())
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

        // Visibility first, so a window is not seen moving into place.
        let managed: Vec<WindowId> = self
            .tree
            .workspaces()
            .flat_map(|workspace| self.shown_windows(workspace))
            .collect();
        for window in &managed {
            if visible.contains(window) {
                if self.hidden.remove(window) {
                    self.effects.push(Effect::Show(window.clone()));
                }
            } else if self.hidden.insert(window.clone()) {
                self.effects.push(Effect::Hide(window.clone()));
            }
        }

        let placed: BTreeSet<WindowId> = frames.iter().map(|(window, ..)| window.clone()).collect();
        for (window, frame, tiled) in frames {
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

        if let Some(window) = self.focus.focused(&self.tree).window
            && self.backend_focus.as_ref() != Some(&window)
        {
            self.backend_focus = Some(window.clone());
            self.effects.push(Effect::Focus(window));
        }
    }
}
