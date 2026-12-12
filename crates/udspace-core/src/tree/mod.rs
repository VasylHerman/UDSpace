//! The window tree: workspaces, the containers that tile their windows, and the windows.
//!
//! All nodes live in one arena and refer to each other by [`NodeId`], so the tree has no reference
//! cycles and an id that outlives its node is detected, never followed. Every workspace has one
//! tiling root, which is always a container, and four sets of windows that are not tiled.
//!
//! Operations keep the structure consistent but do not tidy it: [`Tree::normalize`] does that, and
//! [`Tree::check`] and [`Tree::repair`] guard against a bug elsewhere having damaged it.

mod check;
mod normalize;

use std::collections::BTreeMap;
use std::fmt;

pub use check::{Violation, ViolationKind};
pub use normalize::Normalization;

use crate::config::Layout;

/// Direction in which a container places its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Orientation {
    /// Left to right.
    Horizontal,
    /// Top to bottom.
    Vertical,
}

impl Orientation {
    /// The other orientation.
    #[must_use]
    pub fn opposite(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

/// Identifier a backend gives a window. The core never looks inside it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(String);

impl WindowId {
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

impl fmt::Display for WindowId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Handle of a node in the tree. A handle of a removed node is never valid again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId {
    index: u32,
    generation: u32,
}

/// Handle of a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorkspaceId(u32);

/// A set of windows of a workspace that are not tiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    /// Windows that float above the tiled ones.
    Floating,
    /// Windows in the operating system's own fullscreen.
    NativeFullscreen,
    /// Minimized windows.
    Minimized,
    /// Windows of an application the user has hidden.
    HiddenApp,
}

impl Slot {
    /// Every slot, in the order they are listed in a snapshot.
    pub const ALL: [Self; 4] = [
        Self::Floating,
        Self::NativeFullscreen,
        Self::Minimized,
        Self::HiddenApp,
    ];

    fn index(self) -> usize {
        match self {
            Self::Floating => 0,
            Self::NativeFullscreen => 1,
            Self::Minimized => 2,
            Self::HiddenApp => 3,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Floating => "floating",
            Self::NativeFullscreen => "native-fullscreen",
            Self::Minimized => "minimized",
            Self::HiddenApp => "hidden-app",
        }
    }
}

/// Where a node sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Location {
    /// A child of a container.
    Container(NodeId),
    /// The tiling root of a workspace.
    Root(WorkspaceId),
    /// A member of a non-tiled set of a workspace.
    Slot(WorkspaceId, Slot),
}

/// Where to put a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Into a container, before the child at `index`. An index past the end means the end.
    Container {
        /// The container that receives the node.
        parent: NodeId,
        /// Position among the children.
        index: usize,
    },
    /// Into a non-tiled set of a workspace. Only windows can go there.
    Slot(WorkspaceId, Slot),
}

impl Target {
    /// After the last child of a container.
    #[must_use]
    pub fn end_of(parent: NodeId) -> Self {
        Self::Container {
            parent,
            index: usize::MAX,
        }
    }
}

/// Why an operation on the tree was refused. The tree is unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeError {
    /// No window with this identifier is in the tree.
    UnknownWindow(WindowId),
    /// A window with this identifier is already in the tree.
    DuplicateWindow(WindowId),
    /// The node handle does not refer to a node of this tree.
    UnknownNode,
    /// The workspace handle does not refer to a workspace of this tree.
    UnknownWorkspace,
    /// The node must be a container.
    NotAContainer,
    /// The node must be a window.
    NotAWindow,
    /// The tiling root of a workspace cannot be moved, wrapped or removed.
    IsRoot,
    /// A container cannot be moved into itself or one of its descendants.
    IntoItself,
    /// The node must be a child of a container.
    NotTiled,
    /// A weight must be a finite number above zero.
    BadWeight,
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownWindow(id) => write!(f, "window {id} is not in the tree"),
            Self::DuplicateWindow(id) => write!(f, "window {id} is already in the tree"),
            Self::UnknownNode => f.write_str("the node is not in the tree"),
            Self::UnknownWorkspace => f.write_str("the workspace is not in the tree"),
            Self::NotAContainer => f.write_str("the node is not a container"),
            Self::NotAWindow => f.write_str("the node is not a window"),
            Self::IsRoot => f.write_str("the root of a workspace cannot be moved or wrapped"),
            Self::IntoItself => f.write_str("a container cannot be moved into itself"),
            Self::NotTiled => f.write_str("the node is not inside a container"),
            Self::BadWeight => f.write_str("a weight must be a finite number above zero"),
        }
    }
}

impl std::error::Error for TreeError {}

#[derive(Debug, Clone, PartialEq)]
struct Container {
    layout: Layout,
    orientation: Orientation,
    children: Vec<NodeId>,
    /// The same nodes as `children`, most recently used first.
    recent: Vec<NodeId>,
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Window(WindowId),
    Container(Container),
}

#[derive(Debug, Clone, PartialEq)]
struct Node {
    location: Location,
    /// Share of the parent container this node takes, relative to its siblings.
    weight: f64,
    kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    generation: u32,
    node: Option<Node>,
}

#[derive(Debug, Clone, PartialEq)]
struct Workspace {
    name: String,
    root: NodeId,
    slots: [Vec<NodeId>; 4],
}

/// The window tree.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tree {
    entries: Vec<Entry>,
    free: Vec<u32>,
    workspaces: Vec<Workspace>,
    names: BTreeMap<String, WorkspaceId>,
    windows: BTreeMap<WindowId, NodeId>,
}

const DEFAULT_WEIGHT: f64 = 1.0;

impl Tree {
    /// An empty tree with no workspaces.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    // Reading.

    fn node(&self, id: NodeId) -> Option<&Node> {
        self.entries
            .get(id.index as usize)
            .filter(|entry| entry.generation == id.generation)
            .and_then(|entry| entry.node.as_ref())
    }

    fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.entries
            .get_mut(id.index as usize)
            .filter(|entry| entry.generation == id.generation)
            .and_then(|entry| entry.node.as_mut())
    }

    fn container_of(&self, id: NodeId) -> Option<&Container> {
        match &self.node(id)?.kind {
            Kind::Container(container) => Some(container),
            Kind::Window(_) => None,
        }
    }

    fn container_mut(&mut self, id: NodeId) -> Option<&mut Container> {
        match &mut self.node_mut(id)?.kind {
            Kind::Container(container) => Some(container),
            Kind::Window(_) => None,
        }
    }

    fn workspace_ref(&self, id: WorkspaceId) -> Option<&Workspace> {
        self.workspaces.get(id.0 as usize)
    }

    /// Handles of every live node, in arena order.
    fn live(&self) -> Vec<NodeId> {
        (0u32..)
            .zip(&self.entries)
            .filter(|(_, entry)| entry.node.is_some())
            .map(|(index, entry)| NodeId {
                index,
                generation: entry.generation,
            })
            .collect()
    }

    /// Whether the handle refers to a node of this tree.
    #[must_use]
    pub fn contains(&self, node: NodeId) -> bool {
        self.node(node).is_some()
    }

    /// The workspace with this name.
    #[must_use]
    pub fn workspace(&self, name: &str) -> Option<WorkspaceId> {
        self.names.get(name).copied()
    }

    /// Every workspace, in the order they were added.
    pub fn workspaces(&self) -> impl Iterator<Item = WorkspaceId> + use<> {
        (0u32..).take(self.workspaces.len()).map(WorkspaceId)
    }

    /// The name of a workspace.
    #[must_use]
    pub fn workspace_name(&self, workspace: WorkspaceId) -> Option<&str> {
        self.workspace_ref(workspace).map(|ws| ws.name.as_str())
    }

    /// The tiling root of a workspace.
    #[must_use]
    pub fn root(&self, workspace: WorkspaceId) -> Option<NodeId> {
        self.workspace_ref(workspace).map(|ws| ws.root)
    }

    /// The windows in a non-tiled set of a workspace.
    #[must_use]
    pub fn slot(&self, workspace: WorkspaceId, slot: Slot) -> &[NodeId] {
        self.workspace_ref(workspace)
            .map_or(&[], |ws| ws.slots[slot.index()].as_slice())
    }

    /// The node that holds a window.
    #[must_use]
    pub fn node_of(&self, window: &WindowId) -> Option<NodeId> {
        self.windows.get(window).copied()
    }

    /// The window a node holds, or `None` for a container.
    #[must_use]
    pub fn window(&self, node: NodeId) -> Option<&WindowId> {
        match &self.node(node)?.kind {
            Kind::Window(id) => Some(id),
            Kind::Container(_) => None,
        }
    }

    /// Whether the node is a container.
    #[must_use]
    pub fn is_container(&self, node: NodeId) -> bool {
        self.container_of(node).is_some()
    }

    /// The children of a container, in layout order. Empty for a window.
    #[must_use]
    pub fn children(&self, node: NodeId) -> &[NodeId] {
        self.container_of(node)
            .map_or(&[], |container| container.children.as_slice())
    }

    /// The children of a container, most recently used first. Empty for a window.
    #[must_use]
    pub fn recent(&self, node: NodeId) -> &[NodeId] {
        self.container_of(node)
            .map_or(&[], |container| container.recent.as_slice())
    }

    /// The layout and orientation of a container.
    #[must_use]
    pub fn layout(&self, node: NodeId) -> Option<(Layout, Orientation)> {
        self.container_of(node)
            .map(|container| (container.layout, container.orientation))
    }

    /// Where a node sits.
    #[must_use]
    pub fn location(&self, node: NodeId) -> Option<Location> {
        self.node(node).map(|node| node.location)
    }

    /// The share of its container a node takes, relative to its siblings.
    #[must_use]
    pub fn weight(&self, node: NodeId) -> Option<f64> {
        self.node(node).map(|node| node.weight)
    }

    /// The container a tiled node is a child of.
    #[must_use]
    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        match self.location(node)? {
            Location::Container(parent) => Some(parent),
            Location::Root(_) | Location::Slot(..) => None,
        }
    }

    /// An upper bound on the number of nodes, for loops that must end even on a damaged tree.
    #[must_use]
    pub fn node_limit(&self) -> usize {
        self.entries.len()
    }

    /// The workspace a node belongs to.
    #[must_use]
    pub fn workspace_of(&self, node: NodeId) -> Option<WorkspaceId> {
        let mut current = node;
        // A sound tree is never deeper than it has nodes; the bound stops a damaged one.
        for _ in 0..=self.entries.len() {
            match self.node(current)?.location {
                Location::Container(parent) => current = parent,
                Location::Root(workspace) | Location::Slot(workspace, _) => {
                    return Some(workspace);
                }
            }
        }
        None
    }

    /// Whether `node` is `ancestor` or lies below it.
    fn is_within(&self, node: NodeId, ancestor: NodeId) -> bool {
        let mut current = node;
        for _ in 0..=self.entries.len() {
            if current == ancestor {
                return true;
            }
            match self.node(current).map(|node| node.location) {
                Some(Location::Container(parent)) => current = parent,
                _ => return false,
            }
        }
        false
    }

    /// The windows below a node, in layout order. A window node yields itself.
    #[must_use]
    pub fn windows_in(&self, node: NodeId) -> Vec<NodeId> {
        let mut found = Vec::new();
        let mut stack = vec![node];
        let mut budget = self.entries.len();
        while let Some(current) = stack.pop() {
            match self.node(current).map(|node| &node.kind) {
                Some(Kind::Window(_)) => found.push(current),
                Some(Kind::Container(container)) if budget > 0 => {
                    budget -= 1;
                    stack.extend(container.children.iter().rev());
                }
                _ => {}
            }
        }
        found
    }

    /// The most recently used window below a node. A window node yields itself.
    #[must_use]
    pub fn most_recent_window(&self, node: NodeId) -> Option<NodeId> {
        let mut current = node;
        for _ in 0..=self.entries.len() {
            match &self.node(current)?.kind {
                Kind::Window(_) => return Some(current),
                Kind::Container(container) => {
                    // An empty container can sit before a full one until the tree is normalized.
                    current = *container
                        .recent
                        .iter()
                        .find(|child| !self.windows_in(**child).is_empty())?;
                }
            }
        }
        None
    }

    // Building blocks.

    fn allocate(&mut self, node: Node) -> NodeId {
        if let Some(index) = self.free.pop()
            && let Some(entry) = self.entries.get_mut(index as usize)
        {
            entry.node = Some(node);
            return NodeId {
                index,
                generation: entry.generation,
            };
        }
        let index = u32::try_from(self.entries.len()).unwrap_or(u32::MAX);
        self.entries.push(Entry {
            generation: 0,
            node: Some(node),
        });
        NodeId {
            index,
            generation: 0,
        }
    }

    /// Frees one node. The caller has already unlinked it.
    fn release(&mut self, id: NodeId) {
        if let Some(entry) = self.entries.get_mut(id.index as usize)
            && entry.generation == id.generation
            && let Some(node) = entry.node.take()
        {
            entry.generation = entry.generation.wrapping_add(1);
            self.free.push(id.index);
            if let Kind::Window(window) = node.kind
                && self.windows.get(&window) == Some(&id)
            {
                self.windows.remove(&window);
            }
        }
    }

    /// Removes a node from the place it sits in. Its own location field is left stale.
    fn unlink(&mut self, id: NodeId) {
        match self.node(id).map(|node| node.location) {
            Some(Location::Container(parent)) => {
                if let Some(container) = self.container_mut(parent) {
                    container.children.retain(|child| *child != id);
                    container.recent.retain(|child| *child != id);
                }
            }
            Some(Location::Slot(workspace, slot)) => {
                if let Some(ws) = self.workspaces.get_mut(workspace.0 as usize) {
                    ws.slots[slot.index()].retain(|member| *member != id);
                }
            }
            Some(Location::Root(_)) | None => {}
        }
    }

    /// Puts an unlinked node at a target that has already been checked.
    fn link(&mut self, id: NodeId, target: Target) {
        match target {
            Target::Container { parent, index } => {
                let weight = self.mean_child_weight(parent);
                if let Some(container) = self.container_mut(parent) {
                    let index = index.min(container.children.len());
                    container.children.insert(index, id);
                    container.recent.insert(0, id);
                }
                if let Some(node) = self.node_mut(id) {
                    node.location = Location::Container(parent);
                    node.weight = weight;
                }
            }
            Target::Slot(workspace, slot) => {
                if let Some(ws) = self.workspaces.get_mut(workspace.0 as usize) {
                    ws.slots[slot.index()].push(id);
                }
                if let Some(node) = self.node_mut(id) {
                    node.location = Location::Slot(workspace, slot);
                    node.weight = DEFAULT_WEIGHT;
                }
            }
        }
    }

    /// The part of its container that a tiled node takes: its weight over the sum of the
    /// weights of every child of the container.
    #[must_use]
    pub fn share(&self, node: NodeId) -> Option<f64> {
        let parent = self.parent(node)?;
        let total: f64 = self
            .children(parent)
            .iter()
            .filter_map(|child| self.weight(*child))
            .sum();
        let share = self.weight(node)? / total;
        (share.is_finite() && share > 0.0).then_some(share)
    }

    /// The weight that makes a child take `share` of `parent`, next to the children the
    /// container has now other than `except`. `None` when there are no such children, or the
    /// share is not between zero and one.
    #[must_use]
    pub fn weight_for_share(&self, parent: NodeId, except: NodeId, share: f64) -> Option<f64> {
        let others: f64 = self
            .children(parent)
            .iter()
            .filter(|child| **child != except)
            .filter_map(|child| self.weight(*child))
            .sum();
        let weight = share * others / (1.0 - share);
        (share > 0.0 && share < 1.0 && weight.is_finite() && weight > 0.0).then_some(weight)
    }

    /// The weight a new child gets: the mean of its siblings, so it takes an equal share.
    #[must_use]
    pub fn mean_child_weight(&self, parent: NodeId) -> f64 {
        let mut sum = 0.0;
        let mut count = 0.0;
        for child in self.children(parent) {
            if let Some(weight) = self.weight(*child) {
                sum += weight;
                count += 1.0;
            }
        }
        if count > 0.0 && sum.is_finite() && sum > 0.0 {
            sum / count
        } else {
            DEFAULT_WEIGHT
        }
    }

    fn check_target(&self, target: Target) -> Result<(), TreeError> {
        match target {
            Target::Container { parent, .. } => {
                if !self.contains(parent) {
                    Err(TreeError::UnknownNode)
                } else if self.is_container(parent) {
                    Ok(())
                } else {
                    Err(TreeError::NotAContainer)
                }
            }
            Target::Slot(workspace, _) => self
                .workspace_ref(workspace)
                .map(|_| ())
                .ok_or(TreeError::UnknownWorkspace),
        }
    }

    fn new_container(
        &mut self,
        location: Location,
        layout: Layout,
        orientation: Orientation,
    ) -> NodeId {
        self.allocate(Node {
            location,
            weight: DEFAULT_WEIGHT,
            kind: Kind::Container(Container {
                layout,
                orientation,
                children: Vec::new(),
                recent: Vec::new(),
            }),
        })
    }

    // Changing.

    /// Adds a workspace with an empty tiling root, or returns the existing one with this name.
    pub fn add_workspace(
        &mut self,
        name: &str,
        layout: Layout,
        orientation: Orientation,
    ) -> WorkspaceId {
        if let Some(existing) = self.workspace(name) {
            return existing;
        }
        let id = WorkspaceId(u32::try_from(self.workspaces.len()).unwrap_or(u32::MAX));
        let root = self.new_container(Location::Root(id), layout, orientation);
        self.workspaces.push(Workspace {
            name: name.to_owned(),
            root,
            slots: Default::default(),
        });
        self.names.insert(name.to_owned(), id);
        id
    }

    /// Adds a window. In a container it becomes the most recently used child.
    ///
    /// # Errors
    ///
    /// Refuses a window that is already in the tree and a target that does not exist.
    pub fn insert_window(&mut self, window: WindowId, target: Target) -> Result<NodeId, TreeError> {
        if self.windows.contains_key(&window) {
            return Err(TreeError::DuplicateWindow(window));
        }
        self.check_target(target)?;
        let id = self.allocate(Node {
            // Replaced by `link`; any valid location will do until then.
            location: Location::Root(WorkspaceId(0)),
            weight: DEFAULT_WEIGHT,
            kind: Kind::Window(window.clone()),
        });
        self.windows.insert(window, id);
        self.link(id, target);
        Ok(id)
    }

    /// Removes a window.
    ///
    /// # Errors
    ///
    /// Refuses a window that is not in the tree.
    pub fn remove_window(&mut self, window: &WindowId) -> Result<(), TreeError> {
        let id = self
            .node_of(window)
            .ok_or_else(|| TreeError::UnknownWindow(window.clone()))?;
        self.unlink(id);
        self.release(id);
        Ok(())
    }

    /// Moves a window, or a container with everything below it, to another place.
    ///
    /// # Errors
    ///
    /// Refuses to move a root, to move a container into itself or into a non-tiled set, and a
    /// node or target that does not exist.
    pub fn move_node(&mut self, node: NodeId, target: Target) -> Result<(), TreeError> {
        match self.location(node).ok_or(TreeError::UnknownNode)? {
            Location::Root(_) => return Err(TreeError::IsRoot),
            Location::Container(_) | Location::Slot(..) => {}
        }
        self.check_target(target)?;
        let mut target = target;
        match &mut target {
            Target::Container { parent, index } => {
                if self.is_within(*parent, node) {
                    return Err(TreeError::IntoItself);
                }
                // Removing the node first shifts the children after it one place left.
                if self.location(node) == Some(Location::Container(*parent))
                    && let Some(old) = self.children(*parent).iter().position(|c| *c == node)
                    && old < *index
                {
                    *index = index.saturating_sub(1);
                }
            }
            Target::Slot(..) => {
                if self.is_container(node) {
                    return Err(TreeError::NotAWindow);
                }
            }
        }
        self.unlink(node);
        self.link(node, target);
        Ok(())
    }

    /// Puts a new container in the place of a tiled node and makes the node its only child.
    ///
    /// # Errors
    ///
    /// Refuses a node that is not a child of a container.
    pub fn wrap(
        &mut self,
        node: NodeId,
        layout: Layout,
        orientation: Orientation,
    ) -> Result<NodeId, TreeError> {
        let parent = match self.location(node).ok_or(TreeError::UnknownNode)? {
            Location::Container(parent) => parent,
            Location::Root(_) => return Err(TreeError::IsRoot),
            Location::Slot(..) => return Err(TreeError::NotTiled),
        };
        let weight = self.weight(node).unwrap_or(DEFAULT_WEIGHT);
        let wrapper = self.new_container(Location::Container(parent), layout, orientation);
        if let Some(container) = self.container_mut(parent) {
            for list in [&mut container.children, &mut container.recent] {
                for child in list.iter_mut().filter(|child| **child == node) {
                    *child = wrapper;
                }
            }
        }
        if let Some(container) = self.container_mut(wrapper) {
            container.children.push(node);
            container.recent.push(node);
        }
        if let Some(wrapper) = self.node_mut(wrapper) {
            wrapper.weight = weight;
        }
        if let Some(node) = self.node_mut(node) {
            node.location = Location::Container(wrapper);
            node.weight = DEFAULT_WEIGHT;
        }
        Ok(wrapper)
    }

    /// Exchanges the places of two tiled nodes. Each takes the other's position and share.
    ///
    /// # Errors
    ///
    /// Refuses a node that does not exist or is not tiled, and a node inside the other one.
    pub fn swap(&mut self, first: NodeId, second: NodeId) -> Result<(), TreeError> {
        let place = |tree: &Self, node| match tree.location(node) {
            Some(Location::Container(parent)) => Ok(parent),
            Some(Location::Root(_)) => Err(TreeError::IsRoot),
            Some(Location::Slot(..)) => Err(TreeError::NotTiled),
            None => Err(TreeError::UnknownNode),
        };
        let parents = [place(self, first)?, place(self, second)?];
        if first == second {
            return Ok(());
        }
        if self.is_within(first, second) || self.is_within(second, first) {
            return Err(TreeError::IntoItself);
        }
        let distinct = if parents[0] == parents[1] {
            &parents[..1]
        } else {
            &parents[..]
        };
        for parent in distinct {
            if let Some(container) = self.container_mut(*parent) {
                for list in [&mut container.children, &mut container.recent] {
                    for child in list.iter_mut() {
                        if *child == first {
                            *child = second;
                        } else if *child == second {
                            *child = first;
                        }
                    }
                }
            }
        }
        let weights = [self.weight(first), self.weight(second)];
        for (node, parent, weight) in [
            (first, parents[1], weights[1]),
            (second, parents[0], weights[0]),
        ] {
            if let Some(node) = self.node_mut(node) {
                node.location = Location::Container(parent);
                node.weight = weight.unwrap_or(DEFAULT_WEIGHT);
            }
        }
        Ok(())
    }

    /// Changes the layout and orientation of a container.
    ///
    /// # Errors
    ///
    /// Refuses a node that is not a container.
    pub fn set_layout(
        &mut self,
        node: NodeId,
        layout: Layout,
        orientation: Orientation,
    ) -> Result<(), TreeError> {
        if !self.contains(node) {
            return Err(TreeError::UnknownNode);
        }
        let container = self.container_mut(node).ok_or(TreeError::NotAContainer)?;
        container.layout = layout;
        container.orientation = orientation;
        Ok(())
    }

    /// Sets the share of its container a node takes, relative to its siblings.
    ///
    /// # Errors
    ///
    /// Refuses a weight that is not a finite number above zero.
    pub fn set_weight(&mut self, node: NodeId, weight: f64) -> Result<(), TreeError> {
        if !(weight.is_finite() && weight > 0.0) {
            return Err(TreeError::BadWeight);
        }
        self.node_mut(node).ok_or(TreeError::UnknownNode)?.weight = weight;
        Ok(())
    }

    /// The same tree without the order in which nodes were used, so that two trees that differ
    /// only in focus compare equal.
    #[must_use]
    pub fn without_use_order(&self) -> Self {
        let mut tree = self.clone();
        for entry in &mut tree.entries {
            if let Some(Node {
                kind: Kind::Container(container),
                ..
            }) = &mut entry.node
            {
                container.recent.clear();
            }
        }
        tree
    }

    /// Marks a node as the most recently used: in its container and in every container above.
    ///
    /// # Errors
    ///
    /// Refuses a node that does not exist.
    pub fn touch(&mut self, node: NodeId) -> Result<(), TreeError> {
        if !self.contains(node) {
            return Err(TreeError::UnknownNode);
        }
        let mut current = node;
        for _ in 0..=self.entries.len() {
            let Some(Location::Container(parent)) = self.location(current) else {
                break;
            };
            if let Some(container) = self.container_mut(parent)
                && let Some(position) = container.recent.iter().position(|c| *c == current)
            {
                container.recent[..=position].rotate_right(1);
            }
            current = parent;
        }
        Ok(())
    }

    /// Marks a node as the least recently used in its container. Containers above it keep
    /// their order.
    ///
    /// # Errors
    ///
    /// Refuses a node that does not exist.
    pub fn make_least_recent(&mut self, node: NodeId) -> Result<(), TreeError> {
        let location = self.location(node).ok_or(TreeError::UnknownNode)?;
        if let Location::Container(parent) = location
            && let Some(container) = self.container_mut(parent)
            && let Some(position) = container.recent.iter().position(|c| *c == node)
        {
            container.recent[position..].rotate_left(1);
        }
        Ok(())
    }

    // Showing.

    fn write_node(&self, f: &mut fmt::Formatter<'_>, id: NodeId, depth: usize) -> fmt::Result {
        let indent = "  ".repeat(depth);
        match self.node(id).map(|node| &node.kind) {
            Some(Kind::Window(window)) => writeln!(f, "{indent}window {window}"),
            Some(Kind::Container(container)) => {
                let layout = match container.layout {
                    Layout::Tiles => "tiles",
                    Layout::Accordion => "accordion",
                };
                let orientation = match container.orientation {
                    Orientation::Horizontal => "horizontal",
                    Orientation::Vertical => "vertical",
                };
                writeln!(f, "{indent}{layout} {orientation}")?;
                // Depth is bounded so that showing a damaged tree cannot recurse forever.
                if depth > self.entries.len() {
                    return writeln!(f, "{indent}  ...");
                }
                container
                    .children
                    .iter()
                    .try_for_each(|child| self.write_node(f, *child, depth + 1))
            }
            None => writeln!(f, "{indent}<missing node>"),
        }
    }
}

impl fmt::Display for Tree {
    /// Writes the tree as indented text, one node per line. Tests compare against this text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for workspace in &self.workspaces {
            writeln!(f, "workspace {}", workspace.name)?;
            self.write_node(f, workspace.root, 1)?;
            for slot in Slot::ALL {
                let members = &workspace.slots[slot.index()];
                if members.is_empty() {
                    continue;
                }
                let names: Vec<String> = members
                    .iter()
                    .map(|member| {
                        self.window(*member)
                            .map_or_else(|| "<not a window>".to_owned(), ToString::to_string)
                    })
                    .collect();
                writeln!(f, "  {}: {}", slot.label(), names.join(", "))?;
            }
        }
        Ok(())
    }
}
