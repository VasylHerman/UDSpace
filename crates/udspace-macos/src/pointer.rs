//! Where the mouse pointer is, and moving it.

use std::ffi::c_void;

use objc2_core_foundation::CGPoint;
use udspace_core::layout::Rect;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *mut c_void) -> CGPoint;
    fn CGWarpMouseCursorPosition(position: CGPoint) -> i32;
    fn CGAssociateMouseAndMouseCursorPosition(connected: u32) -> i32;
    fn CFRelease(object: *mut c_void);
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
}

/// Where the pointer is, in screen coordinates with the origin at the top left of the main
/// display.
#[must_use]
pub fn position() -> Option<(i32, i32)> {
    // SAFETY: a null source is allowed and gives an event that carries the current pointer
    // position. The event is owned by the caller and released below, after its last use.
    let point = unsafe {
        let event = CGEventCreate(std::ptr::null());
        if event.is_null() {
            return None;
        }
        let point = CGEventGetLocation(event);
        CFRelease(event);
        point
    };
    Some((round(point.x), round(point.y)))
}

/// Whether the main button of the mouse or trackpad is held down.
#[must_use]
pub fn button_is_down() -> bool {
    // What every input device together says, for the left button.
    const ALL_DEVICES: i32 = 0;
    const LEFT: u32 = 0;
    // SAFETY: a plain call with two constants that only reads the state of the button.
    unsafe { CGEventSourceButtonState(ALL_DEVICES, LEFT) }
}

/// Whether the pointer should be moved: always, or only when it is outside `unless_within`.
#[must_use]
pub fn should_move(position: Option<(i32, i32)>, unless_within: Option<Rect>) -> bool {
    match (position, unless_within) {
        (Some((x, y)), Some(area)) => {
            let inside_x = x >= area.x && x < area.x.saturating_add(area.width);
            let inside_y = y >= area.y && y < area.y.saturating_add(area.height);
            !(inside_x && inside_y)
        }
        // Nothing to compare with, or the position is unknown: move.
        _ => true,
    }
}

/// Puts the pointer at this point, unless it is inside `unless_within` already.
pub fn move_to(x: i32, y: i32, unless_within: Option<Rect>) {
    if !should_move(position(), unless_within) {
        return;
    }
    let point = CGPoint {
        x: f64::from(x),
        y: f64::from(y),
    };
    // SAFETY: plain calls with values. The second call ends the short pause macOS puts
    // between a jump of the pointer and the next movement of the mouse.
    unsafe {
        CGWarpMouseCursorPosition(point);
        CGAssociateMouseAndMouseCursorPosition(1);
    }
}

#[allow(clippy::cast_possible_truncation)]
fn round(value: f64) -> i32 {
    // Screen coordinates are far inside the range of `i32`; the clamp makes the cast exact.
    value
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };

    #[test]
    fn when_no_area_is_given_then_the_pointer_moves() {
        assert!(should_move(Some((400, 300)), None));
    }

    #[test]
    fn when_the_pointer_is_inside_the_area_then_it_stays() {
        assert!(!should_move(Some((400, 300)), Some(AREA)));
        assert!(!should_move(Some((100, 100)), Some(AREA)));
        assert!(!should_move(Some((899, 699)), Some(AREA)));
    }

    #[test]
    fn when_the_pointer_is_outside_the_area_then_it_moves() {
        assert!(should_move(Some((99, 300)), Some(AREA)));
        assert!(should_move(Some((900, 300)), Some(AREA)));
        assert!(should_move(Some((400, 700)), Some(AREA)));
        assert!(should_move(Some((-500, 300)), Some(AREA)));
    }

    #[test]
    fn when_the_position_is_unknown_then_the_pointer_moves() {
        assert!(should_move(None, Some(AREA)));
    }
}
