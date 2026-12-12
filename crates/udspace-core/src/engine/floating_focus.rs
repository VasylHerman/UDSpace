//! `focus <direction>` with floating windows: for the move only, every floating window of the
//! workspace counts as beside the tiled window under its centre, or the nearest one, in the
//! direction pressed.

use super::Engine;
use crate::command::Direction;
use crate::config::Layout;
use crate::layout::{LayoutInput, Placement, Rect, layout};
use crate::tree::{NodeId, Orientation, Slot, Target, Tree, WorkspaceId};

/// What a floating window goes beside in the layout used for one move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Beside {
    /// A tiled window, in a container of their own with the orientation of the direction.
    Tile(NodeId),
    /// The windows of an accordion that is laid out along the direction: every window of it
    /// is under the floating window in turn, so it goes at the start or the end.
    Accordion(NodeId),
    /// Nothing: the workspace has no tiled window.
    Nothing,
}

/// Where a floating window goes in the layout used for one move.
struct Place {
    /// The floating window.
    node: NodeId,
    /// What it goes beside.
    beside: Beside,
    /// Whether it goes after rather than before.
    after: bool,
    /// Its centre along the direction, to order several floating windows at one place.
    key: i64,
}

/// How far a point lies from a rectangle, squared: zero inside it.
fn distance(rect: Rect, (x, y): (i64, i64)) -> i64 {
    // How far a point lies outside a span: zero inside it.
    let off = |point: i64, start: i32, end: i32| {
        (i64::from(start) - point)
            .max(point - i64::from(end) + 1)
            .max(0)
    };
    let dx = off(x, rect.x, rect.right());
    let dy = off(y, rect.y, rect.bottom());
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}

/// The tile nearest to a point; where frames overlap, as in an accordion, the one on top: the
/// most recently used, by `rank`.
fn nearest(
    placements: &[Placement],
    point: (i64, i64),
    tiled: impl Fn(NodeId) -> bool,
    rank: impl Fn(NodeId) -> usize,
) -> Option<&Placement> {
    placements
        .iter()
        .filter(|p| tiled(p.node))
        .min_by_key(|p| (distance(p.rect, point), rank(p.node)))
}

/// The start and the end of a rectangle along an orientation.
fn edges(rect: Rect, orientation: Orientation) -> (i64, i64) {
    let (start, length) = rect.span(orientation);
    (i64::from(start), i64::from(start) + i64::from(length))
}

fn along((x, y): (i64, i64), orientation: Orientation) -> i64 {
    match orientation {
        Orientation::Horizontal => x,
        Orientation::Vertical => y,
    }
}

impl Engine {
    /// The tiled window under the centre of a floating window, or the nearest one: the window
    /// that container commands act on while the floating window is focused.
    pub(super) fn tile_under(&self, node: NodeId) -> Option<NodeId> {
        let frame = self
            .tree
            .window(node)
            .and_then(|w| self.windows.get(w))?
            .frame;
        let workspace = self.tree.workspace_of(node)?;
        let placements = layout(&self.tree, workspace, &self.input_for(workspace)?);
        let recency = self.focus.windows_by_recency(&self.tree, workspace);
        let rank = |node: NodeId| {
            recency
                .iter()
                .position(|n| *n == node)
                .unwrap_or(usize::MAX)
        };
        let centre = (
            i64::from(frame.x) + i64::from(frame.width) / 2,
            i64::from(frame.y) + i64::from(frame.height) / 2,
        );
        nearest(&placements, centre, |n| self.tree.parent(n).is_some(), rank).map(|p| p.node)
    }

    /// The start and the end that decide the half a floating window is in: those of the tile,
    /// and in an accordion those of the whole accordion, whose windows are offset from each
    /// other, so that the half does not change with the window shown.
    fn extent(
        &self,
        beside: Beside,
        tile: &Placement,
        placements: &[Placement],
        orientation: Orientation,
    ) -> (i64, i64) {
        let own = edges(tile.rect, orientation);
        let Beside::Accordion(accordion) = beside else {
            return own;
        };
        let windows = self.tree.windows_in(accordion);
        placements
            .iter()
            .filter(|p| windows.contains(&p.node))
            .map(|p| edges(p.rect, orientation))
            .fold(own, |(start, end), (s, e)| (start.min(s), end.max(e)))
    }

    /// What a floating window over a tile goes beside when moving in this orientation: the
    /// accordion when the nearest container around the tile with that orientation is one,
    /// the tile otherwise. Every window of such an accordion is under the floating window in
    /// turn, so this does not depend on which of them was used last.
    fn beside(&self, tile: NodeId, orientation: Orientation) -> Beside {
        let mut child = tile;
        for _ in 0..=self.tree.node_limit() {
            let Some(parent) = self.tree.parent(child) else {
                break;
            };
            match self.tree.layout(parent) {
                Some((Layout::Accordion, along)) if along == orientation => {
                    return Beside::Accordion(parent);
                }
                Some((_, along)) if along == orientation => break,
                _ => child = parent,
            }
        }
        Beside::Tile(tile)
    }

    /// The tree that `focus <direction>` moves in: the window tree with every floating window
    /// of the focused workspace, and of every workspace a monitor shows, so that focus that
    /// crosses to the next monitor finds them too, beside the tiled window under its centre, or the nearest one
    /// when the centre is in a gap or off the tiles, in the direction pressed: for left and
    /// right after it when the centre is in its right half or beyond it, before it otherwise;
    /// for up and down the same with the lower half. The tiled window and its floating windows
    /// share a container of that orientation, whatever the layout and orientation around them,
    /// so one press reaches the floating window and the next goes on as from the tiled window.
    /// In an accordion laid out along the direction the floating window goes at its start or
    /// its end instead, so it is passed once on the way through.
    /// On a workspace with no tiled window the floating windows make the layout alone. The
    /// floating windows are the least recently used in their containers, so entering a
    /// container across its orientation reaches the same window as without them.
    pub(super) fn focus_layout(&self, direction: Direction) -> Tree {
        let orientation = match direction {
            Direction::Left | Direction::Right => Orientation::Horizontal,
            Direction::Up | Direction::Down => Orientation::Vertical,
        };
        let mut tree = self.tree.clone();
        let mut workspaces = vec![self.focus.workspace()];
        for monitor in self.monitors.list() {
            if let Some(shown) = self.monitors.shown_on(&monitor.id)
                && !workspaces.contains(&shown)
            {
                workspaces.push(shown);
            }
        }
        for workspace in workspaces {
            self.place_floating(&mut tree, workspace, orientation);
        }
        tree
    }

    /// Puts the floating windows of one workspace into `tree` for [`Engine::focus_layout`].
    fn place_floating(&self, tree: &mut Tree, workspace: WorkspaceId, orientation: Orientation) {
        let Some(root) = self.tree.root(workspace) else {
            return;
        };
        // Where the tiles are without `fullscreen`, so that a window shown over the others
        // does not change where the floating windows go.
        let placements = self.input_for(workspace).map_or_else(Vec::new, |input| {
            let input = LayoutInput {
                fullscreen: None,
                ..input
            };
            layout(&self.tree, workspace, &input)
        });
        let recency = self.focus.windows_by_recency(&self.tree, workspace);
        let rank = |node: NodeId| {
            recency
                .iter()
                .position(|n| *n == node)
                .unwrap_or(usize::MAX)
        };

        let mut places: Vec<Place> = Vec::new();
        for &node in self.tree.slot(workspace, Slot::Floating) {
            let Some(info) = self.tree.window(node).and_then(|w| self.windows.get(w)) else {
                continue;
            };
            let frame = info.frame;
            let centre = (
                i64::from(frame.x) + i64::from(frame.width) / 2,
                i64::from(frame.y) + i64::from(frame.height) / 2,
            );
            let key = along(centre, orientation);
            let under = nearest(&placements, centre, |n| self.tree.parent(n).is_some(), rank);
            let place = match under {
                Some(tile) => {
                    let beside = self.beside(tile.node, orientation);
                    let (start, end) = self.extent(beside, tile, &placements, orientation);
                    Place {
                        node,
                        beside,
                        after: 2 * key >= start + end,
                        key,
                    }
                }
                None => Place {
                    node,
                    beside: Beside::Nothing,
                    after: true,
                    key,
                },
            };
            places.push(place);
        }
        if places.is_empty() {
            return;
        }
        places.sort_by_key(|place| place.key);

        // Each tile with floating windows beside it goes into a container of its own with the
        // orientation of the direction; a workspace with no tile lays its root out that way.
        let mut boxes: Vec<(Beside, NodeId)> = Vec::new();
        for place in &places {
            if boxes.iter().any(|(beside, _)| *beside == place.beside) {
                continue;
            }
            let container = match place.beside {
                Beside::Tile(tile) => tree.wrap(tile, Layout::Tiles, orientation).ok(),
                Beside::Accordion(accordion) => Some(accordion),
                Beside::Nothing => tree
                    .set_layout(root, Layout::Tiles, orientation)
                    .ok()
                    .map(|()| root),
            };
            if let Some(container) = container {
                boxes.push((place.beside, container));
            }
        }
        // Before the tile in the order of the centres, each at the start in reverse; after it
        // in the order of the centres, each at the end.
        let before = places.iter().rev().filter(|place| !place.after);
        let after = places.iter().filter(|place| place.after);
        for place in before.chain(after) {
            let Some(&(_, container)) = boxes.iter().find(|(beside, _)| *beside == place.beside)
            else {
                continue;
            };
            let target = if place.after {
                Target::end_of(container)
            } else {
                Target::Container {
                    parent: container,
                    index: 0,
                }
            };
            if tree.move_node(place.node, target).is_ok() {
                let _ = tree.make_least_recent(place.node);
            }
        }
    }
}
