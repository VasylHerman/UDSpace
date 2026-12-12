//! The commands that change sizes and layouts: `resize`, `balance-sizes`, `layout`,
//! `fullscreen` and `flatten-workspace-tree`.

use std::collections::BTreeMap;

use crate::command::{LayoutName, ResizeAmount, ResizeDimension};
use crate::config::{Config, Layout};
use crate::focus::Focus;
use crate::layout::{LayoutInput, tiled_rects};
use crate::tree::{
    Location, NodeId, Normalization, Orientation, Slot, Target, Tree, WindowId, WorkspaceId,
};
use crate::workspaces::Refusal;

/// The window shown fullscreen on each workspace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fullscreen {
    windows: BTreeMap<WorkspaceId, WindowId>,
}

impl Fullscreen {
    /// No window is fullscreen.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The fullscreen window of a workspace. A window that was closed, minimized or moved to
    /// another workspace is no longer fullscreen.
    #[must_use]
    pub fn on(&self, tree: &Tree, workspace: WorkspaceId) -> Option<NodeId> {
        let node = tree.node_of(self.windows.get(&workspace)?)?;
        let shown = matches!(
            tree.location(node)?,
            Location::Container(_) | Location::Slot(_, Slot::Floating)
        );
        (shown && tree.workspace_of(node) == Some(workspace)).then_some(node)
    }

    /// Forgets windows that are no longer fullscreen.
    pub fn forget_stale(&mut self, tree: &Tree) {
        let stale: Vec<WorkspaceId> = self
            .windows
            .keys()
            .filter(|workspace| self.on(tree, **workspace).is_none())
            .copied()
            .collect();
        for workspace in stale {
            self.windows.remove(&workspace);
        }
    }
}

/// The state the size and layout commands work on, borrowed for one command.
#[derive(Debug)]
pub struct Arrange<'a> {
    /// The window tree.
    pub tree: &'a mut Tree,
    /// What is focused.
    pub focus: &'a mut Focus,
    /// Which windows are fullscreen.
    pub fullscreen: &'a mut Fullscreen,
    /// The loaded config.
    pub config: &'a Config,
}

impl Arrange<'_> {
    fn window(&self) -> Result<NodeId, Refusal> {
        self.focus.window(self.tree).ok_or(Refusal::NoWindow)
    }

    /// The container around a tiled window, for `layout`.
    fn container_of(&self, tile: Option<NodeId>) -> Result<NodeId, Refusal> {
        tile.and_then(|tile| self.tree.parent(tile))
            .ok_or(Refusal::Floating { command: "layout" })
    }

    fn tiled(&self, command: &'static str) -> Result<(NodeId, NodeId), Refusal> {
        let node = self.window()?;
        let parent = self
            .tree
            .parent(node)
            .ok_or(Refusal::Floating { command })?;
        Ok((node, parent))
    }

    fn normalize(&mut self) {
        self.tree.normalize(Normalization::from_config(self.config));
    }

    /// `resize`: changes the size of the focused window by or to a number of pixels.
    ///
    /// The size is changed in the nearest tiles container with the right orientation that has
    /// more than one child. The other children share the difference in proportion to their
    /// sizes. `input` describes the monitor area, to turn pixels into shares.
    ///
    /// # Errors
    ///
    /// Refuses when the focused window floats or has no neighbour in that direction.
    pub fn resize(
        &mut self,
        dimension: ResizeDimension,
        amount: ResizeAmount,
        input: &LayoutInput,
    ) -> Result<(), Refusal> {
        let (node, parent) = self.tiled("resize")?;
        let wanted = match dimension {
            ResizeDimension::Width => Some(Orientation::Horizontal),
            ResizeDimension::Height => Some(Orientation::Vertical),
            ResizeDimension::Smart => None,
        };
        // Climb to the container whose division decides this size.
        let mut child = node;
        let mut container = parent;
        let mut orientation = Orientation::Horizontal;
        let mut found = false;
        for _ in 0..=self.tree.node_limit() {
            if let Some((Layout::Tiles, own)) = self.tree.layout(container)
                && wanted.is_none_or(|wanted| wanted == own)
                && self.tree.children(container).len() > 1
            {
                orientation = own;
                found = true;
                break;
            }
            child = container;
            match self.tree.parent(container) {
                Some(above) => container = above,
                None => break,
            }
        }
        if !found {
            return Err(Refusal::NothingToResize);
        }

        let workspace = self.tree.workspace_of(node).ok_or(Refusal::NoWindow)?;
        let rect = tiled_rects(self.tree, workspace, input)
            .into_iter()
            .find(|placement| placement.node == container)
            .ok_or(Refusal::NothingToResize)?
            .rect;
        let siblings = self.tree.children(container).to_vec();
        let count = i32::try_from(siblings.len()).unwrap_or(i32::MAX);
        let gaps = input.gaps.inner(orientation).saturating_mul(count - 1);
        let usable = f64::from((rect.span(orientation).1 - gaps).max(count));
        let weights: Vec<f64> = siblings
            .iter()
            .map(|sibling| self.tree.weight(*sibling).unwrap_or(1.0))
            .collect();
        let total: f64 = weights.iter().sum();
        let own = siblings
            .iter()
            .position(|sibling| *sibling == child)
            .ok_or(Refusal::NothingToResize)?;
        let current = usable * weights[own] / total;
        let target = match amount {
            ResizeAmount::Add(pixels) => current + f64::from(pixels),
            ResizeAmount::Subtract(pixels) => current - f64::from(pixels),
            ResizeAmount::Set(pixels) => f64::from(pixels),
        };
        // Every child keeps at least one pixel.
        let target = target.clamp(1.0, usable - f64::from(count - 1));
        let others = total - weights[own];
        // From here on the weights of this container are its sizes in pixels.
        for (index, sibling) in siblings.iter().enumerate() {
            let size = if index == own {
                target
            } else {
                (usable - target) * weights[index] / others
            };
            let _ = self.tree.set_weight(*sibling, size);
        }
        Ok(())
    }

    /// `balance-sizes`: gives every child of every container on the focused workspace an equal
    /// share.
    pub fn balance_sizes(&mut self) {
        let Some(root) = self.tree.root(self.focus.workspace()) else {
            return;
        };
        let mut pending = vec![root];
        let mut budget = self.tree.node_limit() + 1;
        while let Some(node) = pending.pop() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let _ = self.tree.set_weight(node, 1.0);
            pending.extend_from_slice(self.tree.children(node));
        }
    }

    /// Whether a layout name describes the focused window as it is now.
    fn describes(&self, name: LayoutName, node: NodeId, tile: Option<NodeId>) -> bool {
        let container = tile
            .and_then(|tile| self.tree.parent(tile))
            .and_then(|p| self.tree.layout(p));
        let tiled = self.tree.parent(node).is_some();
        match name {
            LayoutName::Floating => !tiled,
            LayoutName::Tiling => tiled,
            LayoutName::Tiles => matches!(container, Some((Layout::Tiles, _))),
            LayoutName::Accordion => matches!(container, Some((Layout::Accordion, _))),
            LayoutName::Horizontal => matches!(container, Some((_, Orientation::Horizontal))),
            LayoutName::Vertical => matches!(container, Some((_, Orientation::Vertical))),
        }
    }

    /// `layout`: applies the first name in the list that does not describe the focused window
    /// already, so repeating the command goes through the list.
    ///
    /// `tiles` and `accordion` set the layout of the container around the window, `horizontal`
    /// and `vertical` its orientation, `floating` and `tiling` take the window out of the tree
    /// and put it back. For a floating window the container is that of `under`: the tiled
    /// window under it.
    ///
    /// # Errors
    ///
    /// Refuses when no window is focused, when a container layout is asked for a floating
    /// window with no tiled window under it, and when the orientation of a nested container is
    /// fixed by the config.
    pub fn layout(&mut self, names: &[LayoutName], under: Option<NodeId>) -> Result<(), Refusal> {
        let node = self.window()?;
        let tile = if self.tree.parent(node).is_some() {
            Some(node)
        } else {
            under
        };
        let Some(name) = names
            .iter()
            .find(|name| !self.describes(**name, node, tile))
        else {
            return Ok(());
        };
        let workspace = self.tree.workspace_of(node).ok_or(Refusal::NoWindow)?;
        match name {
            LayoutName::Floating => {
                self.relocate(node, Target::Slot(workspace, Slot::Floating))?;
            }
            LayoutName::Tiling => {
                let root = self.tree.root(workspace).ok_or(Refusal::NoWindow)?;
                // Next to the window used last, like a window that has just opened.
                let anchor = self.tree.most_recent_window(root);
                let target = anchor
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
                    .unwrap_or_else(|| Target::end_of(root));
                self.relocate(node, target)?;
            }
            LayoutName::Tiles | LayoutName::Accordion => {
                let parent = self.container_of(tile)?;
                let (_, orientation) = self.tree.layout(parent).ok_or(Refusal::NoWindow)?;
                let layout = if *name == LayoutName::Tiles {
                    Layout::Tiles
                } else {
                    Layout::Accordion
                };
                let _ = self.tree.set_layout(parent, layout, orientation);
            }
            LayoutName::Horizontal | LayoutName::Vertical => {
                let parent = self.container_of(tile)?;
                if self.config.opposite_orientation_for_nested_containers
                    && self.tree.parent(parent).is_some()
                {
                    return Err(Refusal::OrientationFixed);
                }
                let (layout, _) = self.tree.layout(parent).ok_or(Refusal::NoWindow)?;
                let orientation = if *name == LayoutName::Horizontal {
                    Orientation::Horizontal
                } else {
                    Orientation::Vertical
                };
                let _ = self.tree.set_layout(parent, layout, orientation);
            }
        }
        self.normalize();
        Ok(())
    }

    fn relocate(&mut self, node: NodeId, target: Target) -> Result<(), Refusal> {
        self.tree
            .move_node(node, target)
            .map_err(|_| Refusal::NoWindow)?;
        if let Some(window) = self.tree.window(node).cloned() {
            self.focus.focus_window(self.tree, &window);
        }
        Ok(())
    }

    /// `fullscreen`: makes the focused window cover its monitor, or ends that. One window per
    /// workspace can be fullscreen; choosing another one replaces it.
    ///
    /// # Errors
    ///
    /// Refuses when no window is focused.
    pub fn fullscreen(&mut self) -> Result<(), Refusal> {
        let node = self.window()?;
        let workspace = self.tree.workspace_of(node).ok_or(Refusal::NoWindow)?;
        if self.fullscreen.on(self.tree, workspace) == Some(node) {
            self.fullscreen.windows.remove(&workspace);
        } else if let Some(window) = self.tree.window(node) {
            self.fullscreen.windows.insert(workspace, window.clone());
        }
        Ok(())
    }

    /// `flatten-workspace-tree`: puts every tiled window of the focused workspace directly in
    /// its root, in the order they have on screen, with equal shares.
    pub fn flatten_workspace_tree(&mut self) {
        let Some(root) = self.tree.root(self.focus.workspace()) else {
            return;
        };
        let focused = self.focus.focused(self.tree).window;
        for window in self.tree.windows_in(root) {
            let _ = self.tree.move_node(window, Target::end_of(root));
        }
        self.normalize();
        for child in self.tree.children(root).to_vec() {
            let _ = self.tree.set_weight(child, 1.0);
        }
        // Moving windows marked each as used; the focused one must stay the most recent.
        if let Some(window) = focused {
            self.focus.focus_window(self.tree, &window);
        }
    }
}
