//! The commands that switch workspaces and move windows and workspaces between monitors.

use std::fmt;

use crate::command::{Cycle, MonitorTarget};
use crate::config::Config;
use crate::focus::Focus;
use crate::monitors::{MonitorId, Monitors};
use crate::tree::{Location, NodeId, Normalization, Slot, Target, Tree, WindowId, WorkspaceId};

/// Why a command changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// No monitor is connected.
    NoMonitor,
    /// There is no monitor in that direction.
    NoSuchMonitor,
    /// No window is focused.
    NoWindow,
    /// No other workspace was active before.
    NoPreviousWorkspace,
    /// The focused window floats, and the command works on tiled windows only.
    Floating {
        /// Name of the command.
        command: &'static str,
    },
    /// The focused window is in the system's own fullscreen, and the command works on tiled
    /// windows only.
    SystemFullscreen {
        /// Name of the command.
        command: &'static str,
    },
    /// There is no window in that direction.
    NothingThere,
    /// The window is at the edge of its workspace and cannot move further.
    Edge,
    /// `split` would be undone at once, because single-child containers are flattened.
    SplitFlattens,
    /// No container around the window can give or take space in that direction.
    NothingToResize,
    /// A nested container must have the opposite orientation of the one around it.
    OrientationFixed,
    /// The config has no mode with this name.
    UnknownMode(String),
    /// The config pins the workspace to a connected monitor.
    Pinned {
        /// Name of the workspace.
        workspace: String,
        /// Name of the monitor it is pinned to.
        monitor: String,
    },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMonitor => f.write_str("no monitor is connected"),
            Self::NoSuchMonitor => f.write_str("there is no monitor in that direction"),
            Self::NoWindow => f.write_str("no window is focused"),
            Self::NoPreviousWorkspace => f.write_str("there is no previous workspace"),
            Self::Floating { command } => write!(
                f,
                "'{command}' works on tiled windows, and the focused window is floating"
            ),
            Self::SystemFullscreen { command } => write!(
                f,
                "'{command}' works on tiled windows, and the focused window is in the \
                 fullscreen of the system"
            ),
            Self::NothingThere => f.write_str("there is no window in that direction"),
            Self::Edge => f.write_str("the window is at the edge of its workspace"),
            Self::SplitFlattens => f.write_str(
                "'split' has no effect while enable-normalization-flatten-containers is true; \
                 use 'join-with' or turn the setting off",
            ),
            Self::NothingToResize => {
                f.write_str("the window has no neighbour to take space from in that direction")
            }
            Self::OrientationFixed => f.write_str(
                "a nested container keeps the opposite orientation of the one around it while \
                 enable-normalization-opposite-orientation-for-nested-containers is true",
            ),
            Self::UnknownMode(name) => write!(f, "there is no mode named '{name}'"),
            Self::Pinned { workspace, monitor } => write!(
                f,
                "workspace '{workspace}' is pinned to monitor '{monitor}' by \
                 workspace-to-monitor-force-assignment"
            ),
        }
    }
}

impl Refusal {
    /// Whether the user should be told even when the command came from a key press. Reaching an
    /// edge is part of normal use; a command that can never work as configured is not.
    #[must_use]
    pub fn is_worth_telling(&self) -> bool {
        matches!(
            self,
            Self::Floating { .. }
                | Self::SystemFullscreen { .. }
                | Self::SplitFlattens
                | Self::OrientationFixed
                | Self::Pinned { .. }
                | Self::UnknownMode(_)
        )
    }
}

impl std::error::Error for Refusal {}

/// The state the workspace commands work on, borrowed for one command.
#[derive(Debug)]
pub struct Workspaces<'a> {
    /// The window tree.
    pub tree: &'a mut Tree,
    /// What is focused.
    pub focus: &'a mut Focus,
    /// The monitors and what they show.
    pub monitors: &'a mut Monitors,
    /// The loaded config.
    pub config: &'a Config,
}

impl Workspaces<'_> {
    /// The monitor that shows the focused workspace.
    #[must_use]
    pub fn focused_monitor(&self) -> Option<MonitorId> {
        self.monitors
            .showing(self.focus.workspace())
            .map(|monitor| monitor.id.clone())
    }

    /// Restores the rules of [`Monitors`], keeping the focused workspace in view.
    pub fn settle(&mut self) {
        self.monitors
            .settle(self.tree, self.config, Some(self.focus.workspace()));
    }

    /// Finds a workspace by name, creating it when it does not exist yet.
    fn named(&mut self, name: &str) -> WorkspaceId {
        let orientation = self
            .focused_monitor()
            .map_or(crate::tree::Orientation::Horizontal, |monitor| {
                self.monitors.root_orientation(self.config, &monitor)
            });
        self.tree
            .add_workspace(name, self.config.default_root_container_layout, orientation)
    }

    /// The error for a workspace that the config keeps away from `monitor`.
    fn pinned_elsewhere(&self, workspace: WorkspaceId, monitor: &MonitorId) -> Option<Refusal> {
        let name = self.tree.workspace_name(workspace)?;
        let pinned = self
            .monitors
            .pinned(&self.config.workspace_monitors, name)?;
        (pinned.id != *monitor).then(|| Refusal::Pinned {
            workspace: name.to_owned(),
            monitor: pinned.name.clone(),
        })
    }

    fn switch(&mut self, workspace: WorkspaceId) {
        let fallback = self.focused_monitor();
        // Without a monitor the workspace is still focused; it appears when a monitor does.
        let _ = self
            .monitors
            .show(self.tree, self.config, workspace, fallback.as_ref());
        self.focus.focus_workspace(workspace);
        self.settle();
    }

    /// `workspace <name>`: shows a workspace on its monitor and focuses it.
    ///
    /// On the workspace that is focused already, with a window in the fullscreen of the system
    /// and another window that can take focus, it switches between the two kinds: see
    /// [`Self::other_kind`].
    pub fn switch_to(&mut self, name: &str) {
        let workspace = self.named(name);
        let again = workspace == self.focus.workspace();
        self.switch(workspace);
        if again && let Some(window) = self.other_kind(workspace) {
            self.focus.focus_window(self.tree, &window);
        }
    }

    /// The window that `workspace <name>` gives focus to on the workspace that is focused
    /// already, or `None` when the workspace lacks windows in the fullscreen of the system or
    /// other windows that can take focus.
    ///
    /// From an ordinary window it is the window in fullscreen focused last. From a window in
    /// fullscreen it is the next window in fullscreen not focused since an ordinary window
    /// was, in the order of the workspace, and once all were, the ordinary window focused last.
    fn other_kind(&self, workspace: WorkspaceId) -> Option<WindowId> {
        let in_fullscreen = self.tree.slot(workspace, Slot::NativeFullscreen);
        let ordered = self.focus.windows_by_recency(self.tree, workspace);
        let (&current, _) = ordered.split_first()?;
        let ordinary = ordered
            .iter()
            .copied()
            .find(|node| !in_fullscreen.contains(node))?;
        let next = if in_fullscreen.contains(&current) {
            // The windows in fullscreen focused since the ordinary window was.
            let visited: Vec<NodeId> = ordered
                .iter()
                .copied()
                .take_while(|node| *node != ordinary)
                .collect();
            let start = in_fullscreen.iter().position(|node| *node == current)?;
            in_fullscreen
                .iter()
                .cycle()
                .skip(start + 1)
                .take(in_fullscreen.len())
                .copied()
                .find(|node| !visited.contains(node))
                .unwrap_or(ordinary)
        } else {
            ordered
                .iter()
                .copied()
                .find(|node| in_fullscreen.contains(node))?
        };
        self.tree.window(next).cloned()
    }

    /// `workspace-back-and-forth`: returns to the workspace that was active before.
    ///
    /// # Errors
    ///
    /// Refuses when no other workspace was active before.
    pub fn back_and_forth(&mut self) -> Result<(), Refusal> {
        let previous = self
            .focus
            .previous_workspace()
            .ok_or(Refusal::NoPreviousWorkspace)?;
        self.switch(previous);
        Ok(())
    }

    fn move_window(&mut self, workspace: WorkspaceId) -> Result<(), Refusal> {
        let node = self.focus.window(self.tree).ok_or(Refusal::NoWindow)?;
        self.move_node(node, workspace)
    }

    fn move_node(&mut self, node: NodeId, workspace: WorkspaceId) -> Result<(), Refusal> {
        if self.tree.workspace_of(node) == Some(workspace) {
            return Ok(());
        }
        let target = match self.tree.location(node) {
            Some(Location::Slot(_, slot)) => Target::Slot(workspace, slot),
            _ => Target::end_of(self.tree.root(workspace).ok_or(Refusal::NoWindow)?),
        };
        self.tree
            .move_node(node, target)
            .map_err(|_| Refusal::NoWindow)?;
        self.tree.normalize(Normalization::from_config(self.config));
        Ok(())
    }

    /// Sends a window to a workspace, whether it is focused or not: what
    /// `move-node-to-workspace` does when a window rule runs it.
    ///
    /// # Errors
    ///
    /// Refuses a window that is not in the tree.
    pub fn send_to_workspace(&mut self, window: &WindowId, name: &str) -> Result<(), Refusal> {
        let node = self.tree.node_of(window).ok_or(Refusal::NoWindow)?;
        let workspace = self.named(name);
        self.move_node(node, workspace)
    }

    /// `move-node-to-workspace <name>`: sends the focused window to a workspace. Focus stays.
    ///
    /// # Errors
    ///
    /// Refuses when no window is focused.
    pub fn move_window_to_workspace(&mut self, name: &str) -> Result<(), Refusal> {
        if self.focus.window(self.tree).is_none() {
            return Err(Refusal::NoWindow);
        }
        let workspace = self.named(name);
        self.move_window(workspace)
    }

    /// `move-node-to-monitor`: sends the focused window to the workspace another monitor shows.
    ///
    /// # Errors
    ///
    /// Refuses when no window is focused or there is no such monitor.
    pub fn move_window_to_monitor(
        &mut self,
        target: MonitorTarget,
        wrap_around: bool,
    ) -> Result<(), Refusal> {
        let workspace = self.neighbour_workspace(target, wrap_around)?;
        self.move_window(workspace)
    }

    fn neighbour(&self, target: MonitorTarget, wrap_around: bool) -> Result<MonitorId, Refusal> {
        let from = self.focused_monitor().ok_or(Refusal::NoMonitor)?;
        self.monitors
            .neighbour(&from, target, wrap_around)
            .map(|monitor| monitor.id.clone())
            .ok_or(Refusal::NoSuchMonitor)
    }

    fn neighbour_workspace(
        &self,
        target: MonitorTarget,
        wrap_around: bool,
    ) -> Result<WorkspaceId, Refusal> {
        let monitor = self.neighbour(target, wrap_around)?;
        self.monitors
            .shown_on(&monitor)
            .ok_or(Refusal::NoSuchMonitor)
    }

    /// `focus-monitor`: focuses the workspace another monitor shows.
    ///
    /// # Errors
    ///
    /// Refuses when there is no such monitor.
    pub fn focus_monitor(&mut self, target: MonitorTarget) -> Result<(), Refusal> {
        let workspace = self.neighbour_workspace(target, false)?;
        self.focus.focus_workspace(workspace);
        Ok(())
    }

    /// `move-workspace-to-monitor`: moves the focused workspace to another monitor.
    ///
    /// # Errors
    ///
    /// Refuses when there is no such monitor, or the config pins the workspace elsewhere.
    pub fn move_workspace_to_monitor(
        &mut self,
        target: Cycle,
        wrap_around: bool,
    ) -> Result<(), Refusal> {
        let workspace = self.focus.workspace();
        let monitor = self.neighbour(MonitorTarget::Cycle(target), wrap_around)?;
        if let Some(refusal) = self.pinned_elsewhere(workspace, &monitor) {
            return Err(refusal);
        }
        self.monitors.place(workspace, &monitor);
        self.settle();
        Ok(())
    }

    /// `summon-workspace <name>`: brings a workspace to the focused monitor and focuses it.
    ///
    /// # Errors
    ///
    /// Refuses when no monitor is connected, or the config pins the workspace elsewhere.
    pub fn summon(&mut self, name: &str) -> Result<(), Refusal> {
        let monitor = self.focused_monitor().ok_or(Refusal::NoMonitor)?;
        let workspace = self.named(name);
        if let Some(refusal) = self.pinned_elsewhere(workspace, &monitor) {
            return Err(refusal);
        }
        self.monitors.place(workspace, &monitor);
        self.focus.focus_workspace(workspace);
        self.settle();
        Ok(())
    }
}
