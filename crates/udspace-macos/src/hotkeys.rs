//! Key combinations that work in every application.
//!
//! macOS has a service for this: an application registers a combination and is told when it is
//! pressed, and the key press does not reach the application in front. No permission is needed
//! and nothing is read while the user types. The service is part of the Carbon framework, for
//! which there are no generated bindings, so the few functions used are declared here.
//!
//! Everything in this module happens on the main thread.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;

use block2::RcBlock;
use objc2_foundation::NSOperationQueue;
use udspace_core::engine::Event;
use udspace_core::keys::KeyCombo;

use crate::keycodes;
use crate::manager::Handle;

/// The four characters `keyb`: the class of keyboard events.
const CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
/// The kind of event sent when a registered combination is pressed.
const KIND_HOTKEY_PRESSED: u32 = 5;
/// The four characters `----`: the parameter that holds what the event is about.
const PARAM_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
/// The four characters `hkid`: the type of a hotkey identifier.
const TYPE_HOTKEY_ID: u32 = u32::from_be_bytes(*b"hkid");
/// The four characters `UDSp`: marks the combinations as registered by UDSpace.
const SIGNATURE: u32 = u32::from_be_bytes(*b"UDSp");
/// What a handler returns to say the event was not for it.
const EVENT_NOT_HANDLED: i32 = -9874;

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        type_count: usize,
        types: *const EventTypeSpec,
        user_data: *mut c_void,
        handler_ref: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        id: HotKeyId,
        target: *mut c_void,
        options: u32,
        hot_key_ref: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(hot_key_ref: *mut c_void) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        wanted_type: u32,
        actual_type: *mut u32,
        buffer_size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> i32;
    fn IsSecureEventInputEnabled() -> u8;
}

/// What is registered right now.
#[derive(Default)]
struct Registered {
    /// Where presses are sent; set once.
    handle: Option<Handle>,
    handler_installed: bool,
    /// Each combination with the reference macOS gave for it; its index is its identifier.
    combos: Vec<(KeyCombo, *mut c_void)>,
}

thread_local! {
    static REGISTERED: RefCell<Registered> = RefCell::new(Registered::default());
}

/// Called by macOS on the main thread when a registered combination is pressed.
extern "C" fn pressed(_call: *mut c_void, event: *mut c_void, _data: *mut c_void) -> i32 {
    let mut id = HotKeyId::default();
    // SAFETY: `event` is the valid event macOS passes; the buffer is a `HotKeyId`, which is
    // the type asked for, and its size is given.
    let status = unsafe {
        GetEventParameter(
            event,
            PARAM_DIRECT_OBJECT,
            TYPE_HOTKEY_ID,
            ptr::null_mut(),
            size_of::<HotKeyId>(),
            ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status != 0 || id.signature != SIGNATURE {
        return EVENT_NOT_HANDLED;
    }
    REGISTERED.with_borrow(|registered| {
        let combo = registered
            .combos
            .get(id.id as usize)
            .map(|(combo, _)| *combo);
        if let (Some(combo), Some(handle)) = (combo, &registered.handle) {
            handle.send(Event::HotkeyPressed(combo));
        }
    });
    0
}

/// Makes exactly these combinations work system-wide, replacing the ones before. May be called
/// from any thread; the work is done on the main thread shortly after.
pub fn register(combos: Vec<KeyCombo>, handle: Handle) {
    let block = RcBlock::new(move || register_on_main(&combos, &handle));
    // SAFETY: the block captures only values that may be sent to another thread.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

fn register_on_main(combos: &[KeyCombo], handle: &Handle) {
    let mut refused = Vec::new();
    REGISTERED.with_borrow_mut(|registered| {
        registered.handle.get_or_insert_with(|| handle.clone());
        // SAFETY: plain call; the target lives as long as the application.
        let target = unsafe { GetApplicationEventTarget() };
        if !registered.handler_installed {
            let types = [EventTypeSpec {
                class: CLASS_KEYBOARD,
                kind: KIND_HOTKEY_PRESSED,
            }];
            // SAFETY: `types` is valid for the call and holds one entry; `pressed` has the
            // signature of an event handler and is never removed.
            let status = unsafe {
                InstallEventHandler(
                    target,
                    pressed,
                    types.len(),
                    types.as_ptr(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            registered.handler_installed = status == 0;
        }
        for (_, reference) in registered.combos.drain(..) {
            // SAFETY: each reference came from `RegisterEventHotKey` and is released once.
            unsafe { UnregisterEventHotKey(reference) };
        }
        for combo in combos {
            let Some((code, modifiers)) = keycodes::of(*combo) else {
                refused.push(*combo);
                continue;
            };
            let id = HotKeyId {
                signature: SIGNATURE,
                id: u32::try_from(registered.combos.len()).unwrap_or(u32::MAX),
            };
            let mut reference = ptr::null_mut();
            // SAFETY: `reference` is a valid place for the result; `target` is valid.
            let status =
                unsafe { RegisterEventHotKey(code, modifiers, id, target, 0, &raw mut reference) };
            if status == 0 && !reference.is_null() {
                registered.combos.push((*combo, reference));
            } else {
                refused.push(*combo);
            }
        }
    });
    let problem = (!refused.is_empty()).then(|| {
        let names: Vec<String> = refused.iter().map(ToString::to_string).collect();
        format!(
            "macOS refused these key bindings, usually because another application holds \
             them: {}",
            names.join(", ")
        )
    });
    if let Some(problem) = &problem {
        eprintln!("udspace: {problem}");
    }
    handle.problem("bindings", problem);
}

/// Whether an application has locked keyboard input, as password fields do. While that lasts,
/// macOS delivers no key combination to anyone else, so bindings do not work.
#[must_use]
pub fn keyboard_is_locked() -> bool {
    // SAFETY: plain call without arguments.
    unsafe { IsSecureEventInputEnabled() != 0 }
}
