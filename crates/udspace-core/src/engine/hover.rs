//! Focus follows mouse: the window under the pointer gets focus without a click.

use super::Engine;
use crate::layout::{Rect, layout};
use crate::tree::{Slot, WindowId};

fn contains(rect: Rect, (x, y): (i32, i32)) -> bool {
    x >= rect.x && x < rect.right() && y >= rect.y && y < rect.bottom()
}

impl Engine {
    /// The window that should get focus because the pointer is over it at `point`.
    ///
    /// `None` when `focus-follows-mouse` is off, when the user holds a window, when the
    /// pointer is over the focused window or over no window in sight. Floating windows are
    /// above tiled ones.
    #[must_use]
    pub fn window_under(&self, point: (i32, i32)) -> Option<WindowId> {
        if !self.config.focus_follows_mouse || self.held_window().is_some() {
            return None;
        }
        let focused = self.focus.focused(&self.tree).window;
        let mut floating = None;
        let mut tiled = None;
        for workspace in self.tree.workspaces() {
            let Some(input) = self.input_for(workspace) else {
                continue;
            };
            for node in self.tree.slot(workspace, Slot::Floating) {
                let Some(window) = self.tree.window(*node) else {
                    continue;
                };
                let over = self
                    .windows
                    .get(window)
                    .is_some_and(|info| contains(info.frame, point));
                if over && (floating.is_none() || focused.as_ref() == Some(window)) {
                    floating = Some(window.clone());
                }
            }
            for placement in layout(&self.tree, workspace, &input) {
                let Some(window) = self.tree.window(placement.node) else {
                    continue;
                };
                let is_tiled = self.tree.parent(placement.node).is_some();
                if is_tiled
                    && contains(placement.rect, point)
                    && (tiled.is_none() || focused.as_ref() == Some(window))
                {
                    tiled = Some(window.clone());
                }
            }
        }
        // Windows that overlap, as in an accordion: the focused one stays focused.
        floating
            .or(tiled)
            .filter(|window| focused.as_ref() != Some(window))
    }

    /// The pointer came to rest over a window: it gets focus, as after a click.
    pub(super) fn pointer_over(&mut self, window: &WindowId) {
        if !self.config.focus_follows_mouse || self.tree.node_of(window).is_none() {
            return;
        }
        self.focus.focus_window(&mut self.tree, window);
    }
}
