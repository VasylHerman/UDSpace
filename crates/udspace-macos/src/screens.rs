//! The monitors, as macOS reports them.

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_foundation::NSRect;
use udspace_core::layout::Rect;
use udspace_core::monitors::{Monitor, MonitorId};

/// Every connected monitor. The first one is the main monitor.
#[must_use]
pub fn monitors(mtm: MainThreadMarker) -> Vec<Monitor> {
    let screens = NSScreen::screens(mtm);
    // macOS measures from the bottom-left corner of the first screen, upwards. Windows and
    // UDSpace measure from its top-left corner, downwards.
    let Some(main_height) = screens
        .iter()
        .next()
        .map(|screen| screen.frame().size.height)
    else {
        return Vec::new();
    };
    let mut seen: Vec<String> = Vec::new();
    screens
        .iter()
        .enumerate()
        .map(|(index, screen)| {
            let name = screen.localizedName().to_string();
            // Two monitors of the same model have the same name: number the later ones.
            let copies = seen.iter().filter(|other| **other == name).count();
            seen.push(name.clone());
            let id = if copies == 0 {
                name.clone()
            } else {
                format!("{name} ({})", copies + 1)
            };
            Monitor {
                id: MonitorId::new(id),
                frame: flip(screen.frame(), main_height),
                visible: flip(screen.visibleFrame(), main_height),
                is_main: index == 0,
                is_built_in: name.starts_with("Built-in"),
                name,
            }
        })
        .collect()
}

/// Converts a rectangle measured upwards from the bottom of the main screen into one measured
/// downwards from its top.
fn flip(rect: NSRect, main_height: f64) -> Rect {
    from_bottom_left(
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
        main_height,
    )
}

#[allow(clippy::cast_possible_truncation)]
fn from_bottom_left(x: f64, y: f64, width: f64, height: f64, main_height: f64) -> Rect {
    // Screen coordinates are far inside the range of `i32`.
    let whole = |value: f64| {
        value
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
    };
    Rect::new(
        whole(x),
        whole(main_height - (y + height)),
        whole(width),
        whole(height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_the_main_screen_is_converted_then_its_origin_stays_at_zero() {
        assert_eq!(
            from_bottom_left(0.0, 0.0, 1728.0, 1117.0, 1117.0),
            Rect::new(0, 0, 1728, 1117)
        );
    }

    #[test]
    fn when_the_dock_is_at_the_bottom_then_the_usable_area_starts_below_the_menu_bar() {
        // Usable area: 70 points of Dock below it, 33 points of menu bar above it.
        assert_eq!(
            from_bottom_left(0.0, 70.0, 1728.0, 1014.0, 1117.0),
            Rect::new(0, 33, 1728, 1014)
        );
    }

    #[test]
    fn when_a_screen_is_above_the_main_one_then_its_top_is_negative() {
        assert_eq!(
            from_bottom_left(0.0, 1117.0, 1920.0, 1080.0, 1117.0),
            Rect::new(0, -1080, 1920, 1080)
        );
    }

    #[test]
    fn when_a_screen_is_below_the_main_one_then_it_starts_at_the_main_height() {
        assert_eq!(
            from_bottom_left(0.0, -1080.0, 1920.0, 1080.0, 1117.0),
            Rect::new(0, 1117, 1920, 1080)
        );
    }
}
