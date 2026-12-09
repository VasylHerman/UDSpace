//! Focus: which workspace is active and which window in it receives the keyboard.
//!
//! Focus is stored as identifiers and looked up in the tree each time it is read. It therefore
//! cannot point at a window that is gone: when the focused window closes, the next read simply
//! finds the window used before it.

use crate::tree::{Location, NodeId, Slot, Tree, WindowId, WorkspaceId};

/// What is focused: a workspace, and a window on it unless the workspace has none to focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Focused {
    /// The active workspace.
    pub workspace: WorkspaceId,
    /// The focused window, or `None` on a workspace without a window that can take focus.
    pub window: Option<WindowId>,
}

/// A change of focus, for callbacks and for whoever listens to the window manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusEvent {
    /// Another workspace became active.
    WorkspaceChanged {
        /// The workspace that was active.
        previous: WorkspaceId,
        /// The workspace that is active now.
        current: WorkspaceId,
    },
    /// Another window, or none, has focus.
    WindowChanged {
        /// The window that had focus.
        previous: Option<WindowId>,
        /// The window that has focus now.
        current: Option<WindowId>,
    },
}

/// The focus of the window manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Focus {
    workspace: WorkspaceId,
    previous_workspace: Option<WorkspaceId>,
    /// Windows that have had focus, most recent first, across all workspaces.
    recent: Vec<WindowId>,
}

/// Whether a window at this place can take focus. Minimized and hidden windows cannot.
fn takes_focus(location: Location) -> bool {
    match location {
        Location::Container(_) | Location::Slot(_, Slot::Floating | Slot::NativeFullscreen) => true,
        Location::Root(_) | Location::Slot(_, Slot::Minimized | Slot::HiddenApp) => false,
    }
}

impl Focus {
    /// Focus on a workspace, with no history.
    #[must_use]
    pub fn new(workspace: WorkspaceId) -> Self {
        Self {
            workspace,
            previous_workspace: None,
            recent: Vec::new(),
        }
    }

    /// The active workspace.
    #[must_use]
    pub fn workspace(&self) -> WorkspaceId {
        self.workspace
    }

    /// The workspace that was active before the current one, for going back and forth.
    #[must_use]
    pub fn previous_workspace(&self) -> Option<WorkspaceId> {
        self.previous_workspace
    }

    /// The node of a window if it is on `workspace` and can take focus.
    fn candidate(tree: &Tree, workspace: WorkspaceId, window: &WindowId) -> Option<NodeId> {
        let node = tree.node_of(window)?;
        let focusable = tree.location(node).is_some_and(takes_focus);
        (focusable && tree.workspace_of(node) == Some(workspace)).then_some(node)
    }

    /// The windows of a workspace that can take focus, most recently focused first, followed by
    /// those never focused in the order the tree would pick them.
    #[must_use]
    pub fn windows_by_recency(&self, tree: &Tree, workspace: WorkspaceId) -> Vec<NodeId> {
        let mut ordered: Vec<NodeId> = self
            .recent
            .iter()
            .filter_map(|window| Self::candidate(tree, workspace, window))
            .collect();
        let Some(root) = tree.root(workspace) else {
            return ordered;
        };
        let mut rest = Vec::new();
        rest.extend(tree.most_recent_window(root));
        rest.extend(tree.windows_in(root));
        rest.extend(tree.slot(workspace, Slot::Floating));
        rest.extend(tree.slot(workspace, Slot::NativeFullscreen));
        for node in rest {
            if !ordered.contains(&node) {
                ordered.push(node);
            }
        }
        ordered
    }

    /// The window a workspace would give focus to.
    #[must_use]
    pub fn window_on(&self, tree: &Tree, workspace: WorkspaceId) -> Option<NodeId> {
        self.windows_by_recency(tree, workspace).first().copied()
    }

    /// The focused window.
    #[must_use]
    pub fn window(&self, tree: &Tree) -> Option<NodeId> {
        self.window_on(tree, self.workspace)
    }

    /// What is focused right now.
    #[must_use]
    pub fn focused(&self, tree: &Tree) -> Focused {
        Focused {
            workspace: self.workspace,
            window: self
                .window(tree)
                .and_then(|node| tree.window(node))
                .cloned(),
        }
    }

    /// The events that describe going from one focus to another. Empty when nothing changed.
    #[must_use]
    pub fn events(before: &Focused, after: &Focused) -> Vec<FocusEvent> {
        let mut events = Vec::new();
        if before.workspace != after.workspace {
            events.push(FocusEvent::WorkspaceChanged {
                previous: before.workspace,
                current: after.workspace,
            });
        }
        if before.window != after.window {
            events.push(FocusEvent::WindowChanged {
                previous: before.window.clone(),
                current: after.window.clone(),
            });
        }
        events
    }

    /// Makes a workspace active. Its most recently focused window gets focus.
    pub fn focus_workspace(&mut self, workspace: WorkspaceId) {
        if workspace != self.workspace {
            self.previous_workspace = Some(self.workspace);
            self.workspace = workspace;
        }
    }

    /// Gives focus to a window and makes its workspace active.
    ///
    /// Returns `false`, changing nothing, when the window is not in the tree or cannot take
    /// focus because it is minimized or hidden.
    pub fn focus_window(&mut self, tree: &mut Tree, window: &WindowId) -> bool {
        let Some(node) = tree.node_of(window) else {
            return false;
        };
        if !tree.location(node).is_some_and(takes_focus) {
            return false;
        }
        let Some(workspace) = tree.workspace_of(node) else {
            return false;
        };
        self.focus_workspace(workspace);
        self.recent.retain(|known| known != window);
        self.recent.insert(0, window.clone());
        // The tree keeps its own order per container; keep it in step.
        let _ = tree.touch(node);
        true
    }

    /// Forgets windows that are no longer in the tree, so the history does not grow for ever.
    pub fn forget_closed_windows(&mut self, tree: &Tree) {
        self.recent.retain(|window| tree.node_of(window).is_some());
    }
}
