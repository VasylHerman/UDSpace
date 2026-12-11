//! `focus <direction>` with floating windows: for the move only, every floating window of the
//! workspace counts as a neighbour of the tiled window under its centre.

use super::Engine;
use crate::config::Layout;
use crate::layout::{Rect, layout};
use crate::tree::{NodeId, Orientation, Slot, Target, Tree};

/// Where a floating window goes in the layout used for one move.
struct Place {
    /// The floating window.
    node: NodeId,
    /// The tiled node it goes next to; `None` for the end of an empty root.
    anchor: Option<NodeId>,
    /// Whether it goes after the anchor rather than before it.
    after: bool,
    /// Its centre along the orientation of the container it goes into, to order several
    /// floating windows at one place.
    key: i64,
}

fn contains(rect: Rect, (x, y): (i64, i64)) -> bool {
    x >= i64::from(rect.x)
        && x < i64::from(rect.right())
        && y >= i64::from(rect.y)
        && y < i64::from(rect.bottom())
}

fn along((x, y): (i64, i64), orientation: Orientation) -> i64 {
    match orientation {
        Orientation::Horizontal => x,
        Orientation::Vertical => y,
    }
}

impl Engine {
    /// The tree that `focus <direction>` moves in: the window tree with every floating window
    /// of the focused workspace put in the tiled layout, next to the tiled window under its
    /// centre, in the same container: after it when the centre is in its right (or lower)
    /// half, before it otherwise. In an accordion it goes to the start or the end of the
    /// container. A floating window over no tiled window goes first in the workspace. The
    /// floating windows are the least recently used in their containers, so entering a
    /// container across its orientation reaches the same window as without them.
    pub(super) fn focus_layout(&self) -> Tree {
        let mut tree = self.tree.clone();
        let workspace = self.focus.workspace();
        let Some(root) = self.tree.root(workspace) else {
            return tree;
        };
        let placements = self
            .input_for(workspace)
            .map_or_else(Vec::new, |input| layout(&self.tree, workspace, &input));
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
            // Where frames overlap, as in an accordion, the one on top: the most recently used.
            let under = placements
                .iter()
                .filter(|p| self.tree.parent(p.node).is_some() && contains(p.rect, centre))
                .min_by_key(|p| rank(p.node));
            let place = under.and_then(|tile| {
                let parent = self.tree.parent(tile.node)?;
                let (kind, orientation) = self.tree.layout(parent)?;
                let key = along(centre, orientation);
                let (start, length) = tile.rect.span(orientation);
                let after = 2 * (key - i64::from(start)) >= i64::from(length);
                let children = self.tree.children(parent);
                let anchor = match kind {
                    Layout::Tiles => Some(tile.node),
                    Layout::Accordion if after => children.last().copied(),
                    Layout::Accordion => children.first().copied(),
                };
                Some(Place {
                    node,
                    anchor,
                    after,
                    key,
                })
            });
            let place = place.unwrap_or_else(|| {
                let orientation = self
                    .tree
                    .layout(root)
                    .map_or(Orientation::Horizontal, |(_, o)| o);
                Place {
                    node,
                    anchor: self.tree.children(root).first().copied(),
                    after: false,
                    key: along(centre, orientation),
                }
            });
            places.push(place);
        }
        places.sort_by_key(|place| place.key);

        // Before an anchor in the order of the centres; after it in reverse, each right after
        // the anchor, so both sides end up in the order of the centres.
        let before = places.iter().filter(|place| !place.after);
        let after = places.iter().rev().filter(|place| place.after);
        for place in before.chain(after) {
            let target = match place.anchor {
                Some(anchor) => {
                    let Some(parent) = tree.parent(anchor) else {
                        continue;
                    };
                    let Some(index) = tree.children(parent).iter().position(|c| *c == anchor)
                    else {
                        continue;
                    };
                    Target::Container {
                        parent,
                        index: index + usize::from(place.after),
                    }
                }
                None => Target::end_of(root),
            };
            if tree.move_node(place.node, target).is_ok() {
                let _ = tree.make_least_recent(place.node);
            }
        }
        tree
    }
}
