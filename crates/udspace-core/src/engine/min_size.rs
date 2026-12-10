//! A tiled window that takes more room than its place: an application with a smallest size.
//!
//! The window keeps the size it took, and the neighbour on the side it grew over gives the
//! room, as when the user pulls the edge of the window. Such a window keeps the top-left corner
//! it was given; a frame elsewhere is not a smallest size but a frame from before the window
//! was placed, such as the one it had maximized on another monitor, and changes nothing. A
//! window that takes a little less than its place, such as a terminal that sizes in steps of a
//! character, changes nothing either.

use super::Engine;
use super::grab::MEANT;
use crate::layout::Rect;
use crate::tree::{Orientation, WindowId};

impl Engine {
    /// The backend reported the frame a window took. When a tiled window kept the top-left
    /// corner of the frame last asked for it and is larger, its neighbours give it the room.
    pub(super) fn took_frame(&mut self, window: &WindowId, frame: Rect) {
        if self.held_window() == Some(window) || self.hidden.contains(window) {
            return;
        }
        let Some(&(asked, _)) = self.requested.get(window) else {
            return;
        };
        let Some(node) = self.tree.node_of(window) else {
            return;
        };
        if self.tree.parent(node).is_none() {
            return;
        }
        if (frame.x, frame.y) != (asked.x, asked.y) {
            return;
        }
        let wider = frame.width - asked.width;
        let taller = frame.height - asked.height;
        if wider < MEANT && taller < MEANT {
            return;
        }
        let Some(input) = self
            .tree
            .workspace_of(node)
            .and_then(|workspace| self.input_for(workspace))
        else {
            return;
        };
        // The window keeps its top-left corner and grows to the right and down: the neighbour
        // after it gives the room, or the one before it when it is the last.
        for (grow, orientation) in [
            (wider, Orientation::Horizontal),
            (taller, Orientation::Vertical),
        ] {
            if grow >= MEANT && !self.pull_edge(node, orientation, false, grow, &input) {
                let _ = self.pull_edge(node, orientation, true, grow, &input);
            }
        }
    }
}
