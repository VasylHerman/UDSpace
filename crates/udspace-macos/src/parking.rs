//! Where the windows of a workspace that is not shown are kept.
//!
//! macOS has no way to hide one window of an application that suits a window manager, so such a
//! window is *parked*: moved almost completely past an edge of its monitor, with one point left
//! on it. The edge is chosen so that the window does not show on a neighbouring monitor.

use udspace_core::layout::Rect;

/// The position to park a window at: the top-left corner it gets.
///
/// `monitors` are the frames of all monitors; `window` is where the window is now. The window
/// is parked on the monitor it is on.
#[must_use]
pub fn spot(monitors: &[Rect], window: Rect) -> (i32, i32) {
    let Some(home) = home_of(monitors, window) else {
        return (window.x, window.y);
    };
    let right = home.x.saturating_add(home.width).saturating_sub(1);
    let left = home.x.saturating_sub(window.width).saturating_add(1);
    let bottom = home.y.saturating_add(home.height).saturating_sub(1);
    // Beside the monitor, the window must not reach below it, where another monitor may be.
    let lowest = home
        .y
        .saturating_add(home.height)
        .saturating_sub(window.height);
    let beside = window.y.min(lowest).max(home.y);
    // macOS does not always let a window go as low as asked: it may keep it higher on the
    // same side. A corner is therefore free only when nothing is beside the monitor on that
    // side at any height, and nothing below it.
    let whole_side = home.height.saturating_add(window.height);
    let candidates = [
        (
            (right, bottom),
            Rect::new(right, home.y, window.width, whole_side),
        ),
        (
            (left, bottom),
            Rect::new(left, home.y, window.width, whole_side),
        ),
        (
            (right, beside),
            Rect::new(right, beside, window.width, window.height),
        ),
        (
            (left, beside),
            Rect::new(left, beside, window.width, window.height),
        ),
    ];
    candidates
        .into_iter()
        .find(|(_, reach)| {
            monitors
                .iter()
                .filter(|monitor| **monitor != home)
                .all(|monitor| !overlap(*reach, *monitor))
        })
        .map_or(candidates[0].0, |(spot, _)| spot)
}

/// Whether a parked window shows on a monitor by at most a line one point wide.
#[must_use]
pub fn is_out_of_sight(monitors: &[Rect], window: Rect) -> bool {
    monitors.iter().all(|monitor| {
        let (width, height) = shared(window, *monitor);
        width <= 1 || height <= 1
    })
}

/// The monitor a window is on: the one holding its centre, or else the one it overlaps most.
fn home_of(monitors: &[Rect], window: Rect) -> Option<Rect> {
    let centre_x = i64::from(window.x) + i64::from(window.width) / 2;
    let centre_y = i64::from(window.y) + i64::from(window.height) / 2;
    let holds_centre = |monitor: &&Rect| {
        (i64::from(monitor.x)..i64::from(monitor.x) + i64::from(monitor.width)).contains(&centre_x)
            && (i64::from(monitor.y)..i64::from(monitor.y) + i64::from(monitor.height))
                .contains(&centre_y)
    };
    monitors.iter().find(holds_centre).copied().or_else(|| {
        monitors.iter().copied().max_by_key(|monitor| {
            let (width, height) = shared(window, *monitor);
            width * height
        })
    })
}

/// The width and height two rectangles have in common.
fn shared(a: Rect, b: Rect) -> (i64, i64) {
    let span = |a_start: i32, a_len: i32, b_start: i32, b_len: i32| {
        let start = i64::from(a_start).max(i64::from(b_start));
        let end =
            (i64::from(a_start) + i64::from(a_len)).min(i64::from(b_start) + i64::from(b_len));
        (end - start).max(0)
    };
    (
        span(a.x, a.width, b.x, b.width),
        span(a.y, a.height, b.y, b.height),
    )
}

fn overlap(a: Rect, b: Rect) -> bool {
    let (width, height) = shared(a, b);
    width > 0 && height > 0
}

/// Where a window returning to `frame` should go: `frame` itself when part of it is on a
/// monitor, else the same size at the top left of the first monitor, so that a window does
/// not return to a monitor that was unplugged.
#[must_use]
pub fn on_a_monitor(monitors: &[Rect], frame: Rect) -> Rect {
    match monitors.first() {
        Some(first) if !monitors.iter().any(|monitor| overlap(frame, *monitor)) => Rect {
            x: first.x,
            y: first.y,
            ..frame
        },
        _ => frame,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_a_window_returns_to_a_monitor_that_is_connected_then_its_frame_is_kept() {
        let frame = Rect::new(1100, 50, 400, 300);
        let right = Rect::new(1000, 0, 1000, 1000);
        assert_eq!(on_a_monitor(&[LEFT, right], frame), frame);
    }

    #[test]
    fn when_a_window_returns_to_a_monitor_that_is_gone_then_it_goes_to_the_first_one() {
        let frame = Rect::new(1100, 50, 400, 300);
        assert_eq!(on_a_monitor(&[LEFT], frame), Rect::new(0, 0, 400, 300));
    }

    #[test]
    fn when_no_monitor_is_known_then_the_frame_is_kept() {
        let frame = Rect::new(1100, 50, 400, 300);
        assert_eq!(on_a_monitor(&[], frame), frame);
    }

    const LEFT: Rect = Rect {
        x: 0,
        y: 0,
        width: 1000,
        height: 800,
    };

    fn parked(monitors: &[Rect], window: Rect) -> Rect {
        let (x, y) = spot(monitors, window);
        Rect::new(x, y, window.width, window.height)
    }

    fn assert_hidden_everywhere(monitors: &[Rect], window: Rect) {
        let parked = parked(monitors, window);
        assert!(
            is_out_of_sight(monitors, parked),
            "{parked:?} shows on one of {monitors:?}"
        );
        let home = home_of(monitors, window).unwrap();
        // Wherever on that side macOS keeps the window, it must not show on another monitor.
        for raised_to in [parked.y, home.y, home.y + home.height / 2] {
            let raised = Rect::new(
                parked.x,
                raised_to.min(parked.y),
                parked.width,
                parked.height,
            );
            for other in monitors {
                if *other != home {
                    assert!(!overlap(raised, *other), "{raised:?} shows on {other:?}");
                }
            }
        }
    }

    #[test]
    fn when_there_is_one_monitor_then_the_window_is_parked_past_its_bottom_right_corner() {
        let window = Rect::new(100, 100, 400, 300);
        assert_eq!(spot(&[LEFT], window), (999, 799));
        assert_hidden_everywhere(&[LEFT], window);
    }

    #[test]
    fn when_monitors_are_side_by_side_then_no_parked_window_shows_on_either() {
        let right = Rect::new(1000, 0, 1000, 800);
        let monitors = [LEFT, right];
        let on_left = Rect::new(100, 100, 400, 300);
        let on_right = Rect::new(1200, 100, 400, 300);
        assert_eq!(spot(&monitors, on_left), (-399, 799));
        assert_eq!(spot(&monitors, on_right), (1999, 799));
        assert_hidden_everywhere(&monitors, on_left);
        assert_hidden_everywhere(&monitors, on_right);
    }

    #[test]
    fn when_monitors_are_stacked_then_no_parked_window_shows_on_either() {
        let below = Rect::new(0, 800, 1000, 800);
        let monitors = [LEFT, below];
        let on_top = Rect::new(100, 600, 400, 300);
        let on_bottom = Rect::new(100, 900, 400, 300);
        // Beside the upper monitor, and raised so that it does not reach the lower one.
        assert_eq!(spot(&monitors, on_top), (999, 500));
        assert_eq!(spot(&monitors, on_bottom), (999, 1599));
        assert_hidden_everywhere(&monitors, on_top);
        assert_hidden_everywhere(&monitors, on_bottom);
    }

    #[test]
    fn when_a_monitor_is_below_and_one_to_the_right_then_the_left_side_is_used() {
        let right = Rect::new(1000, 0, 1000, 800);
        let below = Rect::new(0, 800, 1000, 800);
        let monitors = [LEFT, right, below];
        let window = Rect::new(100, 100, 400, 300);
        assert_eq!(spot(&monitors, window), (-399, 100));
        assert_hidden_everywhere(&monitors, window);
    }

    #[test]
    fn when_a_taller_monitor_is_beside_then_a_window_kept_higher_still_does_not_show_on_it() {
        // The right monitor is taller than the window's own, so it is beside every height.
        let tall = Rect::new(1000, -200, 1000, 1400);
        let monitors = [LEFT, tall];
        let window = Rect::new(100, 100, 400, 300);
        assert_eq!(spot(&monitors, window), (-399, 799));
        assert_hidden_everywhere(&monitors, window);
    }

    #[test]
    fn when_monitors_differ_in_size_then_no_parked_window_shows_on_the_other() {
        let small = Rect::new(1000, 200, 600, 400);
        let monitors = [LEFT, small];
        for window in [Rect::new(50, 50, 900, 700), Rect::new(1100, 250, 300, 300)] {
            assert_hidden_everywhere(&monitors, window);
        }
    }

    #[test]
    fn when_a_window_is_off_every_monitor_then_the_one_it_overlaps_most_is_its_home() {
        let right = Rect::new(1000, 0, 1000, 800);
        let window = Rect::new(1900, 700, 400, 300);
        assert_eq!(home_of(&[LEFT, right], window), Some(right));
    }

    #[test]
    fn when_there_is_no_monitor_then_the_window_stays_where_it_is() {
        assert_eq!(spot(&[], Rect::new(10, 20, 300, 200)), (10, 20));
    }
}
