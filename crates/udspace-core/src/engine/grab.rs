//! A window the user holds with the pointer: dragged to another place or pulled by an edge.
//!
//! While the window is held, nothing puts it back. When it is let go, where it was left says
//! what the user meant, and the tree is changed to say the same.

use super::Engine;
use crate::config::Layout;
use crate::layout::{LayoutInput, Rect, layout, tiled_rects};
use crate::tree::{NodeId, Orientation, WindowId, WorkspaceId};

/// A change of size below this many points is not meant: applications round their sizes.
pub(super) const MEANT: i32 = 8;

/// The smallest size a window keeps when a neighbour is pulled over it, in points.
const SMALLEST: f64 = 60.0;

/// The window the user holds.
#[derive(Debug, Clone)]
pub(super) struct Held {
    pub(super) window: WindowId,
    /// Where the window was when it was taken.
    from: Rect,
}

fn contains(rect: Rect, (x, y): (i32, i32)) -> bool {
    x >= rect.x && x < rect.right() && y >= rect.y && y < rect.bottom()
}

impl Engine {
    /// The user took a window with the pointer.
    pub(super) fn grabbed(&mut self, window: &WindowId) {
        if self.held.is_some() {
            return;
        }
        if let Some(info) = self.windows.get(window) {
            self.held = Some(Held {
                window: window.clone(),
                from: info.frame,
            });
        }
    }

    /// The window the user holds, which is left where the user puts it.
    pub(super) fn held_window(&self) -> Option<&WindowId> {
        self.held.as_ref().map(|held| &held.window)
    }

    /// The user let go of the window, with the pointer at `pointer`.
    pub(super) fn released(&mut self, window: &WindowId, pointer: (i32, i32)) {
        let Some(held) = self.held.take() else {
            return;
        };
        if held.window != *window {
            return;
        }
        // Whatever happens next, the window is asked into its place again.
        self.requested.remove(window);
        let (Some(info), Some(node)) = (self.windows.get(window), self.tree.node_of(window)) else {
            return;
        };
        let now = info.frame;
        let tiled = self.tree.parent(node).is_some();
        let wider = now.width - held.from.width;
        let taller = now.height - held.from.height;
        if tiled && (wider.abs() >= MEANT || taller.abs() >= MEANT) {
            let Some(input) = self
                .tree
                .workspace_of(node)
                .and_then(|workspace| self.input_for(workspace))
            else {
                return;
            };
            if wider.abs() >= MEANT {
                let at_start = now.x != held.from.x;
                let _ = self.pull_edge(
                    node,
                    Orientation::Horizontal,
                    at_start,
                    wider,
                    &input,
                    false,
                );
            }
            if taller.abs() >= MEANT {
                let at_start = now.y != held.from.y;
                let _ =
                    self.pull_edge(node, Orientation::Vertical, at_start, taller, &input, false);
            }
            return;
        }
        if now.x == held.from.x && now.y == held.from.y {
            return;
        }
        if tiled && let Some(other) = self.tiled_window_at(pointer, node) {
            let _ = self.tree.swap(node, other);
            self.normalize();
            return;
        }
        self.carry_to_monitor_at(window, node, pointer);
    }

    /// The tiled window in sight that is laid out under a point, other than `except`.
    fn tiled_window_at(&self, point: (i32, i32), except: NodeId) -> Option<NodeId> {
        for workspace in self.tree.workspaces() {
            let Some(input) = self.input_for(workspace) else {
                continue;
            };
            let found = layout(&self.tree, workspace, &input)
                .into_iter()
                .find(|placement| {
                    placement.node != except
                        && self.tree.parent(placement.node).is_some()
                        && contains(placement.rect, point)
                });
            if let Some(found) = found {
                return Some(found.node);
            }
        }
        None
    }

    /// Moves a window to the workspace of the monitor under a point, when that is another
    /// workspace than its own.
    fn carry_to_monitor_at(&mut self, window: &WindowId, node: NodeId, point: (i32, i32)) {
        let target: Option<WorkspaceId> = self
            .monitors
            .list()
            .iter()
            .find(|monitor| contains(monitor.frame, point))
            .and_then(|monitor| self.monitors.shown_on(&monitor.id));
        let Some(target) = target else {
            return;
        };
        if self.tree.workspace_of(node) == Some(target) {
            return;
        }
        let Some(name) = self.tree.workspace_name(target).map(str::to_owned) else {
            return;
        };
        if self.workspaces().send_to_workspace(window, &name).is_ok() {
            self.focus.focus_window(&mut self.tree, window);
            self.normalize();
        }
    }

    /// Gives a window `grow` more points along `orientation`, taken from the neighbour on the
    /// side of the edge that was pulled: before the window when `at_start`, after it
    /// otherwise. Without a neighbour on that side nothing changes and false is returned.
    /// With `keep_smallest`, a neighbour that is a window keeps the smallest size learned for
    /// it, besides the [`SMALLEST`] every neighbour keeps.
    pub(super) fn pull_edge(
        &mut self,
        node: NodeId,
        orientation: Orientation,
        at_start: bool,
        grow: i32,
        input: &LayoutInput,
        keep_smallest: bool,
    ) -> bool {
        // Climb to the container that divides this direction and has a neighbour there.
        let mut child = node;
        let mut found = None;
        for _ in 0..=self.tree.node_limit() {
            let Some(container) = self.tree.parent(child) else {
                break;
            };
            let siblings = self.tree.children(container);
            let own = siblings.iter().position(|sibling| *sibling == child);
            if let (Some((Layout::Tiles, along)), Some(own)) = (self.tree.layout(container), own)
                && along == orientation
            {
                let neighbour = if at_start {
                    own.checked_sub(1)
                } else {
                    Some(own + 1).filter(|next| *next < siblings.len())
                };
                if let Some(neighbour) = neighbour {
                    found = Some((container, own, neighbour));
                    break;
                }
            }
            child = container;
        }
        let Some((container, own, neighbour)) = found else {
            return false;
        };
        let Some(workspace) = self.tree.workspace_of(node) else {
            return false;
        };
        let Some(rect) = tiled_rects(&self.tree, workspace, input)
            .into_iter()
            .find(|placement| placement.node == container)
            .map(|placement| placement.rect)
        else {
            return false;
        };
        let siblings = self.tree.children(container).to_vec();
        let count = i32::try_from(siblings.len()).unwrap_or(i32::MAX);
        let gaps = input.gaps.inner(orientation).saturating_mul(count - 1);
        let usable = f64::from((rect.span(orientation).1 - gaps).max(count));
        let weights: Vec<f64> = siblings
            .iter()
            .map(|sibling| self.tree.weight(*sibling).unwrap_or(1.0))
            .collect();
        let total: f64 = weights.iter().sum();
        // From here on the weights of this container are its sizes in points.
        let mut sizes: Vec<f64> = weights
            .iter()
            .map(|weight| usable * weight / total)
            .collect();
        let smallest = SMALLEST.min(sizes[own]).min(sizes[neighbour]);
        let learned = if keep_smallest {
            self.tree
                .window(siblings[neighbour])
                .map_or(0, |window| self.smallest_along(window, orientation))
        } else {
            0
        };
        let keep = smallest.max(f64::from(learned));
        let most = (sizes[neighbour] - keep).max(0.0);
        let least = -(sizes[own] - smallest).max(0.0);
        let grow = f64::from(grow).clamp(least, most);
        sizes[own] += grow;
        sizes[neighbour] -= grow;
        for (sibling, size) in siblings.iter().zip(sizes) {
            let _ = self.tree.set_weight(*sibling, size);
        }
        true
    }
}
