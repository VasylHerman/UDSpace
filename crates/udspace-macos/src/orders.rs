//! What the window manager wants done to the windows of one application.
//!
//! Orders wait here until the worker of the application gets to them. A newer order for a
//! window replaces the older one, so a slow application is asked only for the latest state and
//! never for every step on the way to it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use udspace_core::layout::Rect;
use udspace_core::tree::WindowId;

/// Whether a window is to be taken out of sight or brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sight {
    /// Park the window. Holds the frames of all monitors, to choose where.
    Out(Arc<[Rect]>),
    /// Bring the window back to where it was, or to the frame ordered with it.
    Back,
}

/// The latest wishes for one window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
    /// The frame the window should have.
    pub frame: Option<Rect>,
    /// Whether it should be in sight.
    pub sight: Option<Sight>,
}

/// The orders waiting for one worker.
#[derive(Debug, Default)]
pub struct Orders(Mutex<BTreeMap<WindowId, Order>>);

impl Orders {
    /// Changes the order of a window. Returns whether nothing was waiting before, which is when
    /// the worker has to be woken.
    fn change(&self, window: WindowId, change: impl FnOnce(&mut Order)) -> bool {
        // A panic while holding the lock leaves the map usable: every change is one assignment.
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let was_empty = waiting.is_empty();
        change(waiting.entry(window).or_default());
        was_empty
    }

    /// Orders a frame for a window.
    pub fn frame(&self, window: WindowId, frame: Rect) -> bool {
        self.change(window, |order| order.frame = Some(frame))
    }

    /// Orders a window out of sight.
    pub fn park(&self, window: WindowId, monitors: Arc<[Rect]>) -> bool {
        self.change(window, |order| order.sight = Some(Sight::Out(monitors)))
    }

    /// Orders a window back into sight.
    pub fn bring_back(&self, window: WindowId) -> bool {
        self.change(window, |order| order.sight = Some(Sight::Back))
    }

    /// Puts back an order that could not be carried out, under any newer order for the
    /// window: what the newer one says wins, the rest of the older one stays.
    pub fn retry(&self, window: WindowId, order: Order) {
        let _ = self.change(window, |newer| {
            newer.frame = newer.frame.or(order.frame);
            newer.sight = newer.sight.take().or(order.sight);
        });
    }

    /// Takes everything that is waiting.
    #[must_use]
    pub fn take(&self) -> BTreeMap<WindowId, Order> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(name: &str) -> WindowId {
        WindowId::new(name)
    }

    fn monitors() -> Arc<[Rect]> {
        Arc::from([Rect::new(0, 0, 1000, 800)])
    }

    #[test]
    fn when_a_newer_frame_is_ordered_then_the_older_one_is_dropped() {
        let orders = Orders::default();
        orders.frame(window("a"), Rect::new(0, 0, 100, 100));
        orders.frame(window("a"), Rect::new(50, 50, 200, 200));
        let waiting = orders.take();
        assert_eq!(waiting.len(), 1);
        assert_eq!(
            waiting[&window("a")].frame,
            Some(Rect::new(50, 50, 200, 200))
        );
    }

    #[test]
    fn when_a_window_is_parked_and_brought_back_before_the_worker_looks_then_it_only_comes_back() {
        let orders = Orders::default();
        orders.park(window("a"), monitors());
        orders.bring_back(window("a"));
        assert_eq!(orders.take()[&window("a")].sight, Some(Sight::Back));
    }

    #[test]
    fn when_a_frame_and_a_return_are_ordered_then_both_are_kept() {
        let orders = Orders::default();
        orders.bring_back(window("a"));
        orders.frame(window("a"), Rect::new(1, 2, 3, 4));
        let order = &orders.take()[&window("a")];
        assert_eq!(order.sight, Some(Sight::Back));
        assert_eq!(order.frame, Some(Rect::new(1, 2, 3, 4)));
    }

    #[test]
    fn when_an_order_is_retried_then_a_newer_order_wins_and_the_rest_stays() {
        let orders = Orders::default();
        orders.park(window("a"), monitors());
        let failed = orders.take().remove(&window("a")).expect("an order for a");
        orders.frame(window("a"), Rect::new(1, 2, 3, 4));
        orders.bring_back(window("b"));
        orders.retry(window("a"), failed);
        orders.retry(
            window("b"),
            Order {
                frame: None,
                sight: Some(Sight::Out(monitors())),
            },
        );
        let waiting = orders.take();
        assert_eq!(waiting[&window("a")].sight, Some(Sight::Out(monitors())));
        assert_eq!(waiting[&window("a")].frame, Some(Rect::new(1, 2, 3, 4)));
        assert_eq!(waiting[&window("b")].sight, Some(Sight::Back));
    }

    #[test]
    fn when_nothing_was_waiting_then_the_worker_has_to_be_woken_once() {
        let orders = Orders::default();
        assert!(orders.frame(window("a"), Rect::new(0, 0, 1, 1)));
        assert!(!orders.frame(window("b"), Rect::new(0, 0, 1, 1)));
        assert!(!orders.park(window("a"), monitors()));
        let _ = orders.take();
        assert!(orders.bring_back(window("a")));
    }

    #[test]
    fn when_orders_are_taken_then_nothing_is_waiting() {
        let orders = Orders::default();
        orders.frame(window("a"), Rect::new(0, 0, 1, 1));
        assert_eq!(orders.take().len(), 1);
        assert_eq!(orders.take().len(), 0);
    }
}
