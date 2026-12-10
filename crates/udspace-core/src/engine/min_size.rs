//! A tiled window that takes more room than its place: an application with a smallest size.
//!
//! The window keeps the size it took, and the neighbour on the side it grew over gives the
//! room, as when the user pulls the edge of the window. The size is remembered as the smallest
//! size of the window, and a neighbour never gives room below its own smallest size or
//! [`super::grab`]'s smallest share, so windows whose smallest sizes do not fit together come
//! to rest with the last one covering part of its neighbour.
//!
//! Only a report that answers the latest request teaches a smallest size:
//!
//! - It keeps the top-left corner asked for. A frame elsewhere is from before the window was
//!   placed, such as the one it had maximized on another monitor.
//! - It is not a frame asked for the window earlier: that report is late, and only leads to
//!   asking again. When the window still answers with it after being asked again, it is
//!   believed.
//!
//! A window raises its smallest size at most [`MAX_RAISES`] times, so the layout comes to rest
//! in a bounded number of steps whatever the windows answer. A window that takes a little less
//! than its place, such as a terminal that sizes in steps of a character, changes nothing.

use std::collections::BTreeMap;

use super::Engine;
use super::grab::MEANT;
use crate::layout::Rect;
use crate::tree::{Orientation, WindowId};

/// How many frames asked for a window are remembered to tell a late report.
const REMEMBERED: usize = 8;

/// How many times the smallest size of a window is raised. An application has one smallest
/// size; a window that seems to need more every time is not believed any further.
const MAX_RAISES: u8 = 2;

/// What is known about the smallest size of a window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Smallest {
    width: i32,
    height: i32,
    raises: u8,
}

/// Remembers a frame asked for a window, for [`Engine::took_frame`] to tell a late report.
pub(super) fn remember_asked(
    asked_before: &mut BTreeMap<WindowId, Vec<Rect>>,
    window: &WindowId,
    frame: Rect,
) {
    let frames = asked_before.entry(window.clone()).or_default();
    frames.retain(|earlier| *earlier != frame);
    frames.push(frame);
    if frames.len() > REMEMBERED {
        frames.remove(0);
    }
}

impl Engine {
    /// The smallest size learned for a window along `orientation`, 0 when none is known.
    pub(super) fn smallest_along(&self, window: &WindowId, orientation: Orientation) -> i32 {
        self.smallest
            .get(window)
            .map_or(0, |smallest| match orientation {
                Orientation::Horizontal => smallest.width,
                Orientation::Vertical => smallest.height,
            })
    }

    /// The backend reported the frame a window took. When a tiled window answered the latest
    /// request with a larger frame at the same top-left corner, its neighbours give it the room.
    pub(super) fn took_frame(&mut self, window: &WindowId, frame: Rect) {
        if self.held_window() == Some(window) || self.hidden.contains(window) {
            return;
        }
        let Some(&(asked, corrections)) = self.requested.get(window) else {
            return;
        };
        let Some(node) = self.tree.node_of(window) else {
            return;
        };
        if self.tree.parent(node).is_none() || (frame.x, frame.y) != (asked.x, asked.y) {
            return;
        }
        let wider = frame.width - asked.width >= MEANT;
        let taller = frame.height - asked.height >= MEANT;
        if !wider && !taller {
            return;
        }
        // A frame asked for earlier is a late report, unless the window was asked again since.
        let late = self
            .asked_before
            .get(window)
            .is_some_and(|frames| frames.contains(&frame));
        if late && corrections == 0 {
            return;
        }
        let known = self.smallest.get(window).copied().unwrap_or_default();
        if known.raises >= MAX_RAISES {
            return;
        }
        let learned = Smallest {
            width: if wider {
                known.width.max(frame.width)
            } else {
                known.width
            },
            height: if taller {
                known.height.max(frame.height)
            } else {
                known.height
            },
            raises: known.raises + 1,
        };
        if (learned.width, learned.height) == (known.width, known.height) {
            return;
        }
        self.smallest.insert(window.clone(), learned);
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
            (learned.width - asked.width, Orientation::Horizontal),
            (learned.height - asked.height, Orientation::Vertical),
        ] {
            if grow >= MEANT && !self.pull_edge(node, orientation, false, grow, &input, true) {
                let _ = self.pull_edge(node, orientation, true, grow, &input, true);
            }
        }
    }
}
