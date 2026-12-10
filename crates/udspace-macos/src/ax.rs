//! The Accessibility calls UDSpace makes, behind safe functions.
//!
//! Every call that asks another application something can block until that application
//! answers or the timeout passes. Such calls are made only on the worker thread of that
//! application, never on the main thread.

use std::ffi::{CStr, c_void};
use std::ptr::{self, NonNull};
use std::sync::OnceLock;

use objc2_application_services::{AXError, AXObserver, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFData, CFRetained, CFRunLoop, CFRunLoopSource, CFString, CFType, CGPoint,
    CGSize, kCFRunLoopDefaultMode,
};
use udspace_core::layout::Rect;

/// Makes the handle of an element from the token that identifies it, or returns null.
type MakeFromToken = unsafe extern "C" fn(token: &CFData) -> *mut AXUIElement;

/// The function that makes an element from its token. It is not in the public headers of the
/// Accessibility framework, but it is part of it and needs no other permission; see decision
/// 35 of the docs. It is looked up when UDSpace runs, not linked: a macOS without it starts
/// UDSpace as before, only without finding windows by number.
const MAKE_FROM_TOKEN: &CStr = c"_AXUIElementCreateWithRemoteToken";

/// The tag in a token that marks an element of an application's own interface.
const TOKEN_TAG: i32 = 0x636f_636f;

/// The address of a function in the libraries UDSpace has loaded, or `None` without it.
fn lookup(name: &CStr) -> Option<NonNull<c_void>> {
    // SAFETY: `name` is a valid C string for the whole call; the function only reads it and
    // returns an address or null.
    NonNull::new(unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) })
}

fn make_from_token() -> Option<MakeFromToken> {
    static FOUND: OnceLock<Option<MakeFromToken>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let address = lookup(MAKE_FROM_TOKEN)?;
        // SAFETY: the symbol of this name in the Accessibility framework is a C function that
        // takes a data object and returns a new element or null, which is `MakeFromToken`.
        Some(unsafe { std::mem::transmute::<*mut c_void, MakeFromToken>(address.as_ptr()) })
    })
}

/// Why an Accessibility call gave no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The window or application no longer exists.
    Gone,
    /// The application did not answer in time, or is not ready to answer yet.
    NoAnswer,
    /// The element has no such attribute or value.
    NoValue,
    /// Any other error, with the code macOS gave.
    Other(i32),
}

impl Failure {
    fn from_error(error: AXError) -> Self {
        if error == AXError::InvalidUIElement {
            Self::Gone
        } else if error == AXError::CannotComplete {
            Self::NoAnswer
        } else if error == AXError::NoValue || error == AXError::AttributeUnsupported {
            Self::NoValue
        } else {
            Self::Other(error.0)
        }
    }
}

fn check(error: AXError) -> Result<(), Failure> {
    if error == AXError::Success {
        Ok(())
    } else {
        Err(Failure::from_error(error))
    }
}

/// A handle to an application or to one of its windows.
///
/// Two handles to the same window compare equal.
#[derive(Debug, Clone, PartialEq)]
pub struct Element(CFRetained<AXUIElement>);

// SAFETY: an `AXUIElement` is an immutable Core Foundation object holding a process identifier
// and a token. Core Foundation reference counting is atomic, and the Accessibility functions
// taking an element may be called from any thread.
unsafe impl Send for Element {}

impl Element {
    /// The handle of an application.
    #[must_use]
    pub fn application(pid: i32) -> Self {
        // SAFETY: the function accepts any process identifier and returns a new object.
        Self(unsafe { AXUIElement::new_application(pid) })
    }

    /// Whether [`Element::by_number`] can work on this macOS.
    #[must_use]
    pub fn can_find_by_number() -> bool {
        make_from_token().is_some()
    }

    /// The handle of the element an application numbered `number`, whether or not it exists.
    /// Unlike the list of windows, this reaches windows on desktops that are not shown, such
    /// as the one of a window in the fullscreen of macOS. Asks nothing of the application.
    /// `None` when macOS gives no handle, or has no way to make one.
    #[must_use]
    pub fn by_number(pid: i32, number: u64) -> Option<Self> {
        let make = make_from_token()?;
        let mut token = [0_u8; 20];
        token[0..4].copy_from_slice(&pid.to_ne_bytes());
        token[8..12].copy_from_slice(&TOKEN_TAG.to_ne_bytes());
        token[12..20].copy_from_slice(&number.to_ne_bytes());
        let token = CFData::from_bytes(&token);
        // SAFETY: the token is a valid data object for the whole call; the function reads it
        // and returns a new element or null.
        let element = NonNull::new(unsafe { make(&token) })?;
        // SAFETY: the function follows the "create" rule, so the caller owns the object.
        Some(Self(unsafe { CFRetained::from_raw(element) }))
    }

    /// The process the element belongs to. Asks nothing of the application.
    #[must_use]
    pub fn pid(&self) -> Option<i32> {
        let mut pid: i32 = 0;
        // SAFETY: `pid` is a valid place for the result for the whole call.
        let error = unsafe { self.0.pid(NonNull::from(&mut pid)) };
        (error == AXError::Success).then_some(pid)
    }

    /// Limits how long any call on this application waits for it to answer.
    pub fn set_timeout(&self, seconds: f32) {
        // SAFETY: the element is valid; the call only stores the number.
        let _ = unsafe { self.0.set_messaging_timeout(seconds) };
    }

    fn attribute(&self, name: &str) -> Result<CFRetained<CFType>, Failure> {
        let name = CFString::from_str(name);
        let mut value: *const CFType = ptr::null();
        // SAFETY: `value` is a valid place for the result for the whole call.
        check(unsafe {
            self.0
                .copy_attribute_value(&name, NonNull::from(&mut value))
        })?;
        let value = NonNull::new(value.cast_mut()).ok_or(Failure::NoValue)?;
        // SAFETY: on success the function returned an object the caller owns (the "copy" rule).
        Ok(unsafe { CFRetained::from_raw(value) })
    }

    /// A text attribute such as `AXTitle` or `AXRole`.
    ///
    /// # Errors
    ///
    /// When the application does not answer, the element is gone, or the value is not text.
    pub fn string(&self, name: &str) -> Result<String, Failure> {
        self.attribute(name)?
            .downcast::<CFString>()
            .map(|text| text.to_string())
            .map_err(|_| Failure::NoValue)
    }

    /// The windows of an application.
    ///
    /// # Errors
    ///
    /// When the application does not answer or is gone.
    pub fn windows(&self) -> Result<Vec<Self>, Failure> {
        let array = self
            .attribute("AXWindows")?
            .downcast::<CFArray>()
            .map_err(|_| Failure::NoValue)?;
        // SAFETY: a Core Foundation array handed out by the system holds Core Foundation
        // objects, so reading its items as `CFType` is sound. Each one is type-checked below.
        let array = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(array) };
        Ok(array
            .to_vec()
            .into_iter()
            .filter_map(|item| item.downcast::<AXUIElement>().ok())
            .map(Self)
            .collect())
    }

    fn value<T: Default>(&self, name: &str, kind: AXValueType) -> Result<T, Failure> {
        let value = self
            .attribute(name)?
            .downcast::<AXValue>()
            .map_err(|_| Failure::NoValue)?;
        let mut out = T::default();
        // SAFETY: callers pair `T` with the `kind` that has exactly that layout, and the
        // function writes nothing when the value is of another kind.
        let ok = unsafe { value.value(kind, NonNull::from(&mut out).cast::<c_void>()) };
        if ok { Ok(out) } else { Err(Failure::NoValue) }
    }

    /// Where a window is, in screen coordinates with the origin at the top left of the main
    /// display.
    ///
    /// # Errors
    ///
    /// When the application does not answer or the window is gone.
    pub fn frame(&self) -> Result<Rect, Failure> {
        let origin: CGPoint = self.value("AXPosition", AXValueType::CGPoint)?;
        let size: CGSize = self.value("AXSize", AXValueType::CGSize)?;
        Ok(Rect::new(
            round(origin.x),
            round(origin.y),
            round(size.width),
            round(size.height),
        ))
    }

    fn set(&self, name: &str, value: &CFType) -> Result<(), Failure> {
        let name = CFString::from_str(name);
        // SAFETY: both objects are valid for the whole call.
        check(unsafe { self.0.set_attribute_value(&name, value) })
    }

    fn set_value<T>(&self, name: &str, kind: AXValueType, value: &T) -> Result<(), Failure> {
        // SAFETY: callers pair `T` with the `kind` that has exactly that layout; the function
        // copies the value before it returns.
        let value = unsafe { AXValue::new(kind, NonNull::from(value).cast::<c_void>()) }
            .ok_or(Failure::NoValue)?;
        self.set(name, &value)
    }

    /// Moves a window so that its top-left corner is at this point.
    ///
    /// # Errors
    ///
    /// When the application does not answer, the window is gone or it cannot be moved.
    pub fn set_position(&self, x: i32, y: i32) -> Result<(), Failure> {
        let point = CGPoint {
            x: f64::from(x),
            y: f64::from(y),
        };
        self.set_value("AXPosition", AXValueType::CGPoint, &point)
    }

    /// Gives a window this size. The application may choose another size close to it.
    ///
    /// # Errors
    ///
    /// When the application does not answer, the window is gone or it cannot be resized.
    pub fn set_size(&self, width: i32, height: i32) -> Result<(), Failure> {
        let size = CGSize {
            width: f64::from(width),
            height: f64::from(height),
        };
        self.set_value("AXSize", AXValueType::CGSize, &size)
    }

    /// An attribute that is another element, such as the `AXFocusedWindow` of an application.
    ///
    /// # Errors
    ///
    /// When the application does not answer or has no such element.
    pub fn element(&self, name: &str) -> Result<Self, Failure> {
        self.attribute(name)?
            .downcast::<AXUIElement>()
            .map(Self)
            .map_err(|_| Failure::NoValue)
    }

    /// Asks the element to do something it offers, such as `AXRaise` for a window.
    ///
    /// # Errors
    ///
    /// When the application does not answer or the element does not offer the action.
    pub fn perform(&self, action: &str) -> Result<(), Failure> {
        let action = CFString::from_str(action);
        // SAFETY: both objects are valid for the whole call.
        check(unsafe { self.0.perform_action(&action) })
    }

    /// Whether the element has this attribute with a value.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.attribute(name).is_ok()
    }

    /// Whether this attribute of the element can be set.
    #[must_use]
    pub fn can_set(&self, name: &str) -> bool {
        let name = CFString::from_str(name);
        let mut settable: u8 = 0;
        // SAFETY: `settable` is a valid place for the result for the whole call.
        let asked = check(unsafe {
            self.0
                .is_attribute_settable(&name, NonNull::from(&mut settable))
        });
        asked.is_ok() && settable != 0
    }

    /// A yes-or-no attribute such as `AXMinimized`.
    ///
    /// # Errors
    ///
    /// When the application does not answer or has no such attribute.
    pub fn flag(&self, name: &str) -> Result<bool, Failure> {
        self.attribute(name)?
            .downcast::<CFBoolean>()
            .map(|value| value.as_bool())
            .map_err(|_| Failure::NoValue)
    }

    /// Sets a yes-or-no attribute.
    ///
    /// # Errors
    ///
    /// When the application does not answer or does not let the attribute be set.
    pub fn set_flag(&self, name: &str, value: bool) -> Result<(), Failure> {
        self.set(name, CFBoolean::new(value))
    }
}

/// Rounds a screen coordinate to whole points.
#[allow(clippy::cast_possible_truncation)]
fn round(value: f64) -> i32 {
    // Screen coordinates are far inside the range of `i32`; the clamp makes the cast exact.
    value
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// Something an application announced about one of its elements.
#[derive(Debug)]
pub struct Notice {
    /// The application.
    pub pid: i32,
    /// The window or application the announcement is about.
    pub element: Element,
    /// The name of the announcement, such as `AXWindowCreated`.
    pub name: String,
}

/// Where announcements are delivered. Called on the main thread; must return quickly and must
/// not ask any application anything.
pub struct Route(Box<dyn Fn(Notice) + Send + Sync>);

impl Route {
    /// A route that lives for the rest of the process.
    ///
    /// It is never freed, so that an announcement arriving late can still be delivered safely.
    /// Create one route, not one per application.
    pub fn leak(deliver: impl Fn(Notice) + Send + Sync + 'static) -> &'static Self {
        Box::leak(Box::new(Self(Box::new(deliver))))
    }
}

/// Called by macOS on the main thread for every announcement.
unsafe extern "C-unwind" fn deliver(
    _observer: NonNull<AXObserver>,
    element: NonNull<AXUIElement>,
    notification: NonNull<CFString>,
    refcon: *mut c_void,
) {
    // SAFETY: `refcon` is always the `&'static Route` given to `Observer::watch`.
    let Some(route) = (unsafe { refcon.cast::<Route>().as_ref() }) else {
        return;
    };
    // SAFETY: macOS passes valid objects that live at least until this function returns; the
    // element is retained here to keep it longer.
    let (element, name) = unsafe {
        (
            Element(CFRetained::retain(element)),
            notification.as_ref().to_string(),
        )
    };
    if let Some(pid) = element.pid() {
        (route.0)(Notice { pid, element, name });
    }
}

/// Listens to the announcements of one application.
///
/// Created and dropped on the worker thread of the application; the announcements themselves
/// arrive on the main thread, through the [`Route`].
pub struct Observer {
    inner: CFRetained<AXObserver>,
    source: CFRetained<CFRunLoopSource>,
    route: &'static Route,
}

impl Observer {
    /// Starts listening to an application.
    ///
    /// # Errors
    ///
    /// When the application is gone or not ready yet.
    pub fn new(pid: i32, route: &'static Route) -> Result<Self, Failure> {
        let mut raw: *mut AXObserver = ptr::null_mut();
        // SAFETY: `raw` is a valid place for the result, and `deliver` has the signature the
        // function expects.
        check(unsafe { AXObserver::create(pid, Some(deliver), NonNull::from(&mut raw)) })?;
        let raw = NonNull::new(raw).ok_or(Failure::NoAnswer)?;
        // SAFETY: on success the function returned an object the caller owns.
        let observer = unsafe { CFRetained::from_raw(raw) };
        // SAFETY: the observer is valid.
        let source = unsafe { observer.run_loop_source() };
        let main = CFRunLoop::main().ok_or(Failure::NoAnswer)?;
        // SAFETY: the constant is a valid static provided by Core Foundation.
        main.add_source(Some(&source), unsafe { kCFRunLoopDefaultMode });
        Ok(Self {
            inner: observer,
            source,
            route,
        })
    }

    /// Asks to be told when `notification` happens to `element`.
    ///
    /// # Errors
    ///
    /// When the application does not answer or does not make this announcement.
    pub fn watch(&self, element: &Element, notification: &str) -> Result<(), Failure> {
        let name = CFString::from_str(notification);
        let refcon = ptr::from_ref(self.route).cast_mut().cast::<c_void>();
        // SAFETY: `refcon` points to a `Route` that is never freed, which is what `deliver`
        // reads it as.
        let error = unsafe { self.inner.add_notification(&element.0, &name, refcon) };
        if error == AXError::NotificationAlreadyRegistered {
            return Ok(());
        }
        check(error)
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        if let Some(main) = CFRunLoop::main() {
            // SAFETY: the constant is a valid static provided by Core Foundation.
            main.remove_source(Some(&self.source), unsafe { kCFRunLoopDefaultMode });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_a_function_does_not_exist_then_it_is_not_found() {
        assert!(lookup(c"UDSpaceNoSuchFunction").is_none());
    }

    #[test]
    fn when_an_element_is_made_by_number_then_nothing_breaks_whether_or_not_macos_can() {
        let pid = i32::try_from(std::process::id()).unwrap_or(-1);
        let element = Element::by_number(pid, 0);
        if !Element::can_find_by_number() {
            assert!(element.is_none());
        }
    }
}
