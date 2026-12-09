//! The monitors, as macOS reports them.

use std::ptr::NonNull;

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFRetained, CFUUID};
use objc2_foundation::{NSNumber, NSRect, NSString};
use udspace_core::layout::Rect;
use udspace_core::monitors::{Monitor, MonitorId};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayIsBuiltin(display: u32) -> u32;
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> *mut CFUUID;
}

/// The number macOS gives a display while it is connected.
fn display_number(screen: &NSScreen) -> Option<u32> {
    let key = NSString::from_str("NSScreenNumber");
    let value = screen.deviceDescription().objectForKey(&key)?;
    let number = value.downcast::<NSNumber>().ok()?;
    Some(number.unsignedIntValue())
}

/// The identifier of a display that stays the same when it is unplugged and plugged in again.
fn display_uuid(display: u32) -> Option<String> {
    // SAFETY: plain call with a value; the result is null for a display that is gone.
    let uuid = NonNull::new(unsafe { CGDisplayCreateUUIDFromDisplayID(display) })?;
    // SAFETY: the function follows the "create" rule, so the caller owns the object.
    let uuid = unsafe { CFRetained::from_raw(uuid) };
    CFUUID::new_string(None, Some(&uuid)).map(|text| text.to_string())
}

/// The identifier UDSpace uses for a monitor: the one of the display when it has one, else
/// its name, numbered when `copies` monitors before it have the same name.
fn identifier(uuid: Option<String>, name: &str, copies: usize) -> String {
    match uuid {
        Some(uuid) if !uuid.is_empty() => uuid,
        _ if copies == 0 => name.to_owned(),
        _ => format!("{name} ({})", copies + 1),
    }
}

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
            let display = display_number(&screen);
            let id = identifier(display.and_then(display_uuid), &name, copies);
            // SAFETY: plain call with a value.
            let is_built_in =
                display.is_some_and(|display| unsafe { CGDisplayIsBuiltin(display) != 0 });
            Monitor {
                id: MonitorId::new(id),
                frame: flip(screen.frame(), main_height),
                visible: flip(screen.visibleFrame(), main_height),
                is_main: index == 0,
                is_built_in,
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
    fn when_a_display_has_an_identifier_then_the_monitor_uses_it() {
        let uuid = "37D8832A-2D66-02CA-B9F7-8F30A301B230".to_owned();
        assert_eq!(identifier(Some(uuid.clone()), "Studio Display", 1), uuid);
    }

    #[test]
    fn when_a_display_has_no_identifier_then_the_monitor_uses_its_name() {
        assert_eq!(identifier(None, "Studio Display", 0), "Studio Display");
        assert_eq!(
            identifier(Some(String::new()), "Studio Display", 0),
            "Studio Display"
        );
    }

    #[test]
    fn when_two_displays_without_identifier_share_a_name_then_the_later_one_is_numbered() {
        assert_eq!(identifier(None, "Studio Display", 1), "Studio Display (2)");
    }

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
