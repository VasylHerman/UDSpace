//! Keeps the two directions of focus from fighting.
//!
//! When UDSpace asks macOS to focus a window, macOS takes a moment, and meanwhile it may still
//! report the window that had focus before. Believing such a late report would undo the
//! command. So after an order, reports about other windows are held back until macOS reports
//! the ordered window or a short time is over.

use std::time::{Duration, Instant};

use udspace_core::tree::WindowId;

/// How long macOS gets to carry out a focus order.
const WAIT: Duration = Duration::from_millis(500);

/// Decides which focus reports of macOS reach the window manager.
#[derive(Debug, Default)]
pub struct FocusGate {
    /// The window UDSpace ordered focused, and until when to wait for it.
    ordered: Option<(WindowId, Instant)>,
    /// The last report held back while waiting.
    held: Option<WindowId>,
}

impl FocusGate {
    /// UDSpace ordered this window focused.
    pub fn order(&mut self, window: WindowId, now: Instant) {
        self.ordered = Some((window, now + WAIT));
        self.held = None;
    }

    /// macOS reported that this window has focus. Returns the window to tell the window
    /// manager about, if any.
    pub fn report(&mut self, window: WindowId, now: Instant) -> Option<WindowId> {
        match &self.ordered {
            Some((ordered, until)) if now < *until => {
                if *ordered == window {
                    self.ordered = None;
                    self.held = None;
                    Some(window)
                } else {
                    self.held = Some(window);
                    None
                }
            }
            _ => {
                self.ordered = None;
                self.held = None;
                Some(window)
            }
        }
    }

    /// When the wait for an order ends, if one is running.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.ordered.as_ref().map(|(_, until)| *until)
    }

    /// Ends a wait that is over. Returns the window macOS reported meanwhile, if the ordered
    /// one never got focus: that is where focus really is.
    pub fn expire(&mut self, now: Instant) -> Option<WindowId> {
        match &self.ordered {
            Some((_, until)) if now >= *until => {
                self.ordered = None;
                self.held.take()
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> WindowId {
        WindowId::new(name)
    }

    #[test]
    fn when_nothing_was_ordered_then_every_report_passes() {
        let mut gate = FocusGate::default();
        let now = Instant::now();
        assert_eq!(gate.report(id("a"), now), Some(id("a")));
        assert_eq!(gate.report(id("b"), now), Some(id("b")));
        assert_eq!(gate.deadline(), None);
    }

    #[test]
    fn when_a_late_report_names_the_window_before_then_it_is_held_back() {
        let mut gate = FocusGate::default();
        let now = Instant::now();
        gate.order(id("b"), now);
        assert_eq!(gate.report(id("a"), now + Duration::from_millis(20)), None);
        assert_eq!(
            gate.report(id("b"), now + Duration::from_millis(40)),
            Some(id("b"))
        );
        // The order is done: the user may focus anything again.
        assert_eq!(
            gate.report(id("a"), now + Duration::from_millis(60)),
            Some(id("a"))
        );
    }

    #[test]
    fn when_orders_follow_quickly_then_only_the_last_one_counts() {
        let mut gate = FocusGate::default();
        let now = Instant::now();
        gate.order(id("b"), now);
        gate.order(id("c"), now + Duration::from_millis(10));
        assert_eq!(gate.report(id("b"), now + Duration::from_millis(30)), None);
        assert_eq!(
            gate.report(id("c"), now + Duration::from_millis(50)),
            Some(id("c"))
        );
        assert_eq!(gate.expire(now + Duration::from_secs(5)), None);
    }

    #[test]
    fn when_the_ordered_window_never_gets_focus_then_the_held_report_is_believed() {
        let mut gate = FocusGate::default();
        let now = Instant::now();
        gate.order(id("b"), now);
        assert_eq!(gate.report(id("a"), now + Duration::from_millis(20)), None);
        assert_eq!(gate.expire(now + Duration::from_millis(100)), None);
        assert_eq!(gate.expire(now + WAIT), Some(id("a")));
        assert_eq!(gate.deadline(), None);
    }

    #[test]
    fn when_the_wait_is_over_then_reports_pass_again() {
        let mut gate = FocusGate::default();
        let now = Instant::now();
        gate.order(id("b"), now);
        assert_eq!(gate.report(id("a"), now + WAIT), Some(id("a")));
        assert_eq!(gate.expire(now + WAIT), None);
    }
}
