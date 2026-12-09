//! What is on top at a point of the screen, as the window server sees it.
//!
//! Focus follows mouse must not act on a window the user cannot see at the pointer: a menu
//! that hangs over it, the Dock, or a window of another application that UDSpace does not
//! manage.

use std::ffi::c_void;

use objc2_core_foundation::CGRect;

type Ref = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> Ref;
    fn CGRectMakeWithDictionaryRepresentation(dictionary: Ref, rect: *mut CGRect) -> bool;
    static kCGWindowLayer: Ref;
    static kCGWindowBounds: Ref;
    static kCGWindowOwnerPID: Ref;
    static kCGWindowAlpha: Ref;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> bool;
    fn CFRelease(object: *mut c_void);
}

/// Windows that are on screen, without the desktop and its icons.
const ON_SCREEN_WITHOUT_DESKTOP: u32 = 1 | 16;
const SINT32: isize = 3;
const FLOAT64: isize = 13;

/// The layer of ordinary windows.
const ORDINARY: i32 = 0;
/// The layers of things that are in the way of the window under them: a menu torn off its
/// bar, the menu bar, the menus of status items, and menus that are open. Other layers hold
/// things that let the pointer through, and some of those cover the whole screen without
/// showing anything: the Dock and the notifications have such windows.
const IN_THE_WAY: [i32; 4] = [3, 24, 25, 101];

/// A window that covers the point, as far as it matters here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Covering {
    /// The layer of the window: 0 for ordinary windows, higher for panels, the Dock, the
    /// menu bar and menus.
    pub layer: i32,
    /// The process the window belongs to.
    pub pid: i32,
    /// How opaque the window is, from 0 to 1.
    pub alpha: f64,
}

/// Whether an ordinary window of the process `pid` is what the user sees at the point.
/// `covering` are the windows that cover the point, the one in front first.
#[must_use]
pub fn is_ordinary_window_of(covering: &[Covering], pid: i32) -> bool {
    covering
        .iter()
        .find(|window| {
            window.alpha > 0.0 && (window.layer == ORDINARY || IN_THE_WAY.contains(&window.layer))
        })
        .is_some_and(|window| window.layer == ORDINARY && window.pid == pid)
}

/// The windows that cover a point of the screen, the one in front first.
#[must_use]
pub fn covering((x, y): (i32, i32)) -> Vec<Covering> {
    let (x, y) = (f64::from(x), f64::from(y));
    let mut found = Vec::new();
    // SAFETY: the list is a new array of dictionaries owned here and released below. Each
    // value is checked for null before it is read, and read as the type the window server
    // documents for its key: numbers for the layer, the owner and the opacity, a dictionary
    // that describes a rectangle for the bounds. The out-pointers are valid for one value.
    unsafe {
        let list = CGWindowListCopyWindowInfo(ON_SCREEN_WITHOUT_DESKTOP, 0);
        if list.is_null() {
            return found;
        }
        for index in 0..CFArrayGetCount(list) {
            let window = CFArrayGetValueAtIndex(list, index);
            if window.is_null() {
                continue;
            }
            let bounds = CFDictionaryGetValue(window, kCGWindowBounds);
            let mut rect = CGRect::default();
            if bounds.is_null() || !CGRectMakeWithDictionaryRepresentation(bounds, &raw mut rect) {
                continue;
            }
            let inside = x >= rect.origin.x
                && x < rect.origin.x + rect.size.width
                && y >= rect.origin.y
                && y < rect.origin.y + rect.size.height;
            if !inside {
                continue;
            }
            let int = |key: Ref| {
                let number = CFDictionaryGetValue(window, key);
                let mut value = 0i32;
                (!number.is_null() && CFNumberGetValue(number, SINT32, (&raw mut value).cast()))
                    .then_some(value)
            };
            let alpha = {
                let number = CFDictionaryGetValue(window, kCGWindowAlpha);
                let mut value = 1.0f64;
                if !number.is_null() {
                    CFNumberGetValue(number, FLOAT64, (&raw mut value).cast());
                }
                value
            };
            if let (Some(layer), Some(pid)) = (int(kCGWindowLayer), int(kCGWindowOwnerPID)) {
                found.push(Covering { layer, pid, alpha });
            }
        }
        CFRelease(list.cast_mut());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(layer: i32, pid: i32) -> Covering {
        Covering {
            layer,
            pid,
            alpha: 1.0,
        }
    }

    #[test]
    fn when_the_window_is_in_front_then_it_is_what_the_user_sees() {
        assert!(is_ordinary_window_of(&[window(0, 7), window(0, 9)], 7));
    }

    #[test]
    fn when_a_window_of_another_application_is_in_front_then_it_is_not() {
        assert!(!is_ordinary_window_of(&[window(0, 9), window(0, 7)], 7));
    }

    #[test]
    fn when_a_menu_hangs_over_the_window_then_it_is_not() {
        assert!(!is_ordinary_window_of(&[window(101, 7), window(0, 7)], 7));
    }

    #[test]
    fn when_the_menu_bar_or_the_menu_of_a_status_item_is_at_the_point_then_it_is_not() {
        assert!(!is_ordinary_window_of(&[window(24, 3), window(0, 7)], 7));
        assert!(!is_ordinary_window_of(&[window(25, 3), window(0, 7)], 7));
    }

    #[test]
    fn when_layers_that_let_the_pointer_through_are_in_front_then_they_do_not_count() {
        // As on a real screen: notifications and the Dock cover everything, unseen.
        let stack = [window(21, 466), window(20, 453), window(0, 7)];
        assert!(is_ordinary_window_of(&stack, 7));
        assert!(is_ordinary_window_of(&[window(2000, 3), window(0, 7)], 7));
    }

    #[test]
    fn when_a_window_that_cannot_be_seen_is_in_front_then_it_does_not_count() {
        let unseen = Covering {
            layer: 0,
            pid: 9,
            alpha: 0.0,
        };
        assert!(is_ordinary_window_of(&[unseen, window(0, 7)], 7));
    }

    #[test]
    fn when_nothing_is_at_the_point_then_there_is_no_window() {
        assert!(!is_ordinary_window_of(&[], 7));
    }
}
