//! Monitors and the workspace each of them shows.
//!
//! Three rules hold whenever [`Monitors::settle`] has run:
//!
//! - every connected monitor shows exactly one workspace;
//! - no workspace is shown on two monitors;
//! - a workspace pinned to a connected monitor is never shown on another one.

use std::collections::{BTreeMap, BTreeSet};

use crate::command::{Cycle, Direction, MonitorTarget};
use crate::config::{Config, MonitorPattern, RootOrientation, WorkspaceMonitors};
use crate::layout::Rect;
use crate::pattern::Pattern;
use crate::tree::{Orientation, Tree, WorkspaceId};

/// Identifier a backend gives a monitor. It stays the same when the monitor is unplugged and
/// plugged in again, and does not depend on where the monitor is placed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MonitorId(String);

impl MonitorId {
    /// Wraps a backend identifier.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The backend identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A connected monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// Stable identifier.
    pub id: MonitorId,
    /// Name shown to the user and matched by monitor descriptions.
    pub name: String,
    /// The whole monitor, in the coordinates shared by all monitors.
    pub frame: Rect,
    /// The part windows may use: the frame without system bars.
    pub visible: Rect,
    /// Whether the system treats this as the main monitor.
    pub is_main: bool,
    /// Whether this is the display built into the computer.
    pub is_built_in: bool,
}

impl Monitor {
    fn centre(&self) -> (i64, i64) {
        (
            i64::from(self.frame.x) + i64::from(self.frame.width) / 2,
            i64::from(self.frame.y) + i64::from(self.frame.height) / 2,
        )
    }
}

/// Which monitor may show a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Claim {
    /// The config pins the workspace to this connected monitor.
    Pinned(MonitorId),
    /// The user last put the workspace on this connected monitor.
    Home(MonitorId),
    /// Any monitor: the workspace was never placed, or its monitor is not connected.
    Free,
}

/// The connected monitors and the workspace each one shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Monitors {
    /// Connected monitors, left to right, then top to bottom.
    list: Vec<Monitor>,
    shown: BTreeMap<MonitorId, WorkspaceId>,
    /// The monitor the user last put each workspace on. It may not be connected now.
    home: BTreeMap<WorkspaceId, MonitorId>,
    /// What each disconnected monitor was showing, so it can show it again when it returns.
    remembered: BTreeMap<MonitorId, WorkspaceId>,
}

impl Monitors {
    /// No monitors yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Connected monitors, left to right, then top to bottom.
    #[must_use]
    pub fn list(&self) -> &[Monitor] {
        &self.list
    }

    /// The connected monitor with this identifier.
    #[must_use]
    pub fn get(&self, id: &MonitorId) -> Option<&Monitor> {
        self.list.iter().find(|monitor| monitor.id == *id)
    }

    /// The main monitor, or the first one when the system names none.
    #[must_use]
    pub fn main(&self) -> Option<&Monitor> {
        self.list
            .iter()
            .find(|monitor| monitor.is_main)
            .or_else(|| self.list.first())
    }

    /// The workspace a monitor shows.
    #[must_use]
    pub fn shown_on(&self, monitor: &MonitorId) -> Option<WorkspaceId> {
        self.shown.get(monitor).copied()
    }

    /// The monitor that shows a workspace right now.
    #[must_use]
    pub fn showing(&self, workspace: WorkspaceId) -> Option<&Monitor> {
        self.shown
            .iter()
            .find(|(_, shown)| **shown == workspace)
            .and_then(|(id, _)| self.get(id))
    }

    /// Whether a description from the config selects a monitor.
    #[must_use]
    pub fn matches(&self, pattern: &MonitorPattern, monitor: &Monitor) -> bool {
        match pattern {
            MonitorPattern::Main => self.main().is_some_and(|main| main.id == monitor.id),
            MonitorPattern::Secondary => {
                self.list.len() == 2 && self.main().is_some_and(|main| main.id != monitor.id)
            }
            MonitorPattern::BuiltIn => monitor.is_built_in,
            MonitorPattern::Index(position) => usize::try_from(*position)
                .ok()
                .and_then(|position| position.checked_sub(1))
                .and_then(|index| self.list.get(index))
                .is_some_and(|at| at.id == monitor.id),
            MonitorPattern::Name(pattern) => Pattern::is_match(pattern, &monitor.name),
        }
    }

    /// The connected monitor a workspace is pinned to by the config, if any.
    #[must_use]
    pub fn pinned(&self, pins: &[WorkspaceMonitors], name: &str) -> Option<&Monitor> {
        let pin = pins.iter().find(|pin| pin.workspace == name)?;
        pin.monitors.iter().find_map(|pattern| {
            self.list
                .iter()
                .find(|monitor| self.matches(pattern, monitor))
        })
    }

    fn claim(&self, tree: &Tree, config: &Config, workspace: WorkspaceId) -> Claim {
        let name = tree.workspace_name(workspace).unwrap_or_default();
        if let Some(monitor) = self.pinned(&config.workspace_monitors, name) {
            return Claim::Pinned(monitor.id.clone());
        }
        match self.home.get(&workspace) {
            Some(home) if self.get(home).is_some() => Claim::Home(home.clone()),
            _ => Claim::Free,
        }
    }

    /// The monitor a workspace would appear on if it were shown now. `fallback` is used for a
    /// workspace that no monitor has a claim on.
    #[must_use]
    pub fn monitor_for<'a>(
        &'a self,
        tree: &Tree,
        config: &Config,
        workspace: WorkspaceId,
        fallback: Option<&'a Monitor>,
    ) -> Option<&'a Monitor> {
        match self.claim(tree, config, workspace) {
            Claim::Pinned(id) | Claim::Home(id) => self.get(&id),
            Claim::Free => self.showing(workspace).or(fallback).or_else(|| self.main()),
        }
    }

    /// The monitor reached from `from` by a direction or by going through the list.
    #[must_use]
    pub fn neighbour(
        &self,
        from: &MonitorId,
        target: MonitorTarget,
        wrap_around: bool,
    ) -> Option<&Monitor> {
        let index = self.list.iter().position(|monitor| monitor.id == *from)?;
        match target {
            MonitorTarget::Cycle(cycle) => {
                let count = self.list.len();
                let next = match cycle {
                    Cycle::Next if index + 1 < count => index + 1,
                    Cycle::Next if wrap_around => 0,
                    Cycle::Prev if index > 0 => index - 1,
                    Cycle::Prev if wrap_around => count.checked_sub(1)?,
                    Cycle::Next | Cycle::Prev => return None,
                };
                self.list.get(next).filter(|monitor| monitor.id != *from)
            }
            MonitorTarget::Direction(direction) => {
                let (x, y) = self.list[index].centre();
                // Distance along the direction, then the offset across it.
                let score = |monitor: &&Monitor| {
                    let (other_x, other_y) = monitor.centre();
                    match direction {
                        Direction::Left => (x - other_x, (y - other_y).abs()),
                        Direction::Right => (other_x - x, (y - other_y).abs()),
                        Direction::Up => (y - other_y, (x - other_x).abs()),
                        Direction::Down => (other_y - y, (x - other_x).abs()),
                    }
                };
                self.list
                    .iter()
                    .filter(|monitor| score(monitor).0 > 0)
                    .min_by_key(score)
            }
        }
    }

    /// Replaces the list of connected monitors. Call [`Monitors::settle`] afterwards.
    pub fn update(&mut self, mut monitors: Vec<Monitor>) {
        monitors.sort_by_key(|monitor| (monitor.frame.x, monitor.frame.y, monitor.id.clone()));
        monitors.dedup_by(|second, first| second.id == first.id);
        let gone: Vec<MonitorId> = self
            .shown
            .keys()
            .filter(|id| !monitors.iter().any(|monitor| monitor.id == **id))
            .cloned()
            .collect();
        for id in gone {
            if let Some(workspace) = self.shown.remove(&id) {
                self.remembered.insert(id, workspace);
            }
        }
        self.list = monitors;
    }

    /// The monitor the user last put a workspace on. It may not be connected now.
    #[must_use]
    pub fn home_of(&self, workspace: WorkspaceId) -> Option<&MonitorId> {
        self.home.get(&workspace)
    }

    /// Records that a workspace belongs on a monitor, without showing it.
    pub fn set_home(&mut self, workspace: WorkspaceId, monitor: &MonitorId) {
        self.home.insert(workspace, monitor.clone());
    }

    /// Shows a workspace on a monitor and records that the user put it there.
    pub fn place(&mut self, workspace: WorkspaceId, monitor: &MonitorId) {
        self.shown.retain(|_, shown| *shown != workspace);
        self.shown.insert(monitor.clone(), workspace);
        self.home.insert(workspace, monitor.clone());
    }

    /// Shows a workspace on a monitor without changing where it belongs, for a workspace whose
    /// own monitor is not connected.
    fn lend(&mut self, workspace: WorkspaceId, monitor: &MonitorId) {
        self.shown.retain(|_, shown| *shown != workspace);
        self.shown.insert(monitor.clone(), workspace);
        self.home
            .entry(workspace)
            .or_insert_with(|| monitor.clone());
    }

    /// Shows a workspace on the monitor that has a claim on it, or on `fallback`.
    ///
    /// Returns the monitor, or `None` when no monitor is connected.
    pub fn show(
        &mut self,
        tree: &Tree,
        config: &Config,
        workspace: WorkspaceId,
        fallback: Option<&MonitorId>,
    ) -> Option<MonitorId> {
        let fallback = fallback.and_then(|id| self.get(id));
        let monitor = self
            .monitor_for(tree, config, workspace, fallback)?
            .id
            .clone();
        self.lend(workspace, &monitor);
        Some(monitor)
    }

    /// Whether a workspace should be listed: it is shown, holds windows, or is persistent.
    #[must_use]
    pub fn exists(&self, tree: &Tree, config: &Config, workspace: WorkspaceId) -> bool {
        let name = tree.workspace_name(workspace).unwrap_or_default();
        self.showing(workspace).is_some()
            || has_windows(tree, workspace)
            || config
                .persistent_workspaces
                .iter()
                .any(|known| known == name)
    }

    /// Restores the three rules of this module after monitors or workspaces changed.
    ///
    /// `keep` is the workspace the user is looking at: it stays shown when its monitor goes away.
    pub fn settle(&mut self, tree: &mut Tree, config: &Config, keep: Option<WorkspaceId>) {
        // Persistent workspaces always exist.
        let orientation = self
            .main()
            .map(|main| main.id.clone())
            .map_or(Orientation::Horizontal, |main| {
                self.root_orientation(config, &main)
            });
        for name in &config.persistent_workspaces {
            tree.add_workspace(name, config.default_root_container_layout, orientation);
        }
        // A workspace must not stay on a monitor when another connected monitor has a claim on it.
        let connected: Vec<MonitorId> =
            self.list.iter().map(|monitor| monitor.id.clone()).collect();
        self.shown.retain(|id, _| connected.contains(id));
        for id in &connected {
            if let Some(workspace) = self.shown_on(id)
                && !self.may_show(tree, config, workspace, id)
            {
                self.shown.remove(id);
            }
        }
        // The workspace in view moves to a monitor that may show it.
        if let Some(workspace) = keep
            && self.showing(workspace).is_none()
        {
            let monitor = self
                .monitor_for(tree, config, workspace, None)
                .map(|monitor| monitor.id.clone());
            if let Some(monitor) = monitor {
                self.lend(workspace, &monitor);
            }
        }
        // The main monitor chooses first, then the others from left to right.
        let mut order = connected;
        if let Some(main) = self.main().map(|monitor| monitor.id.clone()) {
            order.retain(|id| *id != main);
            order.insert(0, main);
        }
        for id in order {
            if !self.shown.contains_key(&id) {
                let workspace = self.choose(tree, config, &id);
                self.lend(workspace, &id);
            }
            self.remembered.remove(&id);
        }
    }

    fn may_show(
        &self,
        tree: &Tree,
        config: &Config,
        workspace: WorkspaceId,
        monitor: &MonitorId,
    ) -> bool {
        match self.claim(tree, config, workspace) {
            Claim::Pinned(id) | Claim::Home(id) => id == *monitor,
            Claim::Free => true,
        }
    }

    /// Picks a workspace for a monitor that shows none.
    fn choose(&self, tree: &mut Tree, config: &Config, monitor: &MonitorId) -> WorkspaceId {
        let taken: BTreeSet<WorkspaceId> = self.shown.values().copied().collect();
        let available: Vec<(WorkspaceId, Claim)> = tree
            .workspaces()
            .filter(|workspace| !taken.contains(workspace))
            .map(|workspace| (workspace, self.claim(tree, config, workspace)))
            .collect();

        // What it showed before it was disconnected.
        if let Some(before) = self.remembered.get(monitor)
            && !taken.contains(before)
            && self.may_show(tree, config, *before, monitor)
        {
            return *before;
        }
        // A workspace that belongs to it, one with windows first.
        if let Some((workspace, _)) = available
            .iter()
            .filter(
                |(_, claim)| matches!(claim, Claim::Pinned(id) | Claim::Home(id) if id == monitor),
            )
            .min_by_key(|(workspace, _)| !has_windows(tree, *workspace))
        {
            return *workspace;
        }
        // A persistent workspace no monitor has a claim on, in the order of the config.
        let free = |name: &str| {
            available
                .iter()
                .find(|(workspace, _)| tree.workspace_name(*workspace) == Some(name))
                .filter(|(_, claim)| *claim == Claim::Free)
                .map(|(workspace, _)| *workspace)
        };
        if let Some(workspace) = config
            .persistent_workspaces
            .iter()
            .find_map(|name| free(name))
        {
            return workspace;
        }
        // Otherwise an empty workspace with the lowest free number.
        let orientation = self.root_orientation(config, monitor);
        let layout = config.default_root_container_layout;
        let name = (1..=u32::MAX)
            .map(|number| number.to_string())
            .find(|name| match tree.workspace(name) {
                Some(existing) => free(name).is_some() && !has_windows(tree, existing),
                None => self
                    .pinned(&config.workspace_monitors, name)
                    .is_none_or(|pinned| pinned.id == *monitor),
            })
            .unwrap_or_else(|| "1".to_owned());
        tree.add_workspace(&name, layout, orientation)
    }

    /// The orientation a new workspace gets on a monitor.
    #[must_use]
    pub fn root_orientation(&self, config: &Config, monitor: &MonitorId) -> Orientation {
        match config.default_root_container_orientation {
            RootOrientation::Horizontal => Orientation::Horizontal,
            RootOrientation::Vertical => Orientation::Vertical,
            RootOrientation::Auto => match self.get(monitor) {
                Some(monitor) if monitor.visible.height > monitor.visible.width => {
                    Orientation::Vertical
                }
                _ => Orientation::Horizontal,
            },
        }
    }
}

/// Whether a workspace holds any window, tiled or not.
#[must_use]
pub fn has_windows(tree: &Tree, workspace: WorkspaceId) -> bool {
    let tiled = tree
        .root(workspace)
        .is_some_and(|root| !tree.windows_in(root).is_empty());
    tiled
        || crate::tree::Slot::ALL
            .iter()
            .any(|slot| !tree.slot(workspace, *slot).is_empty())
}
