//! The desk: a window of UDSpace on the desktop that nobody sees. macOS follows an application
//! to another desktop only when the application has a window there. To leave the desktop of a
//! window in the fullscreen of macOS for an empty workspace, UDSpace therefore brings itself
//! to the front with this window.
//!
//! The window is never arranged or listed: UDSpace leaves its own process out of the
//! applications it manages ([`crate::apps::running`]). Everything here happens on the main
//! thread.

use std::cell::RefCell;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSColor, NSPanel, NSScreen, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_foundation::{NSOperationQueue, NSPoint, NSRect, NSSize};
use udspace_core::layout::Rect;

thread_local! {
    static DESK: RefCell<Option<Retained<NSPanel>>> = const { RefCell::new(None) };
}

/// Shows the desktop of the monitor whose usable part is `visible`, measured from the top-left
/// corner of the main monitor, downwards. May be called from any thread; it happens on the
/// main thread shortly after.
pub fn show(visible: Rect) {
    let block = RcBlock::new(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            bring(visible, mtm);
        }
    });
    // SAFETY: the block captures only values that may be sent to another thread.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

fn bring(visible: Rect, mtm: MainThreadMarker) {
    let Some(main_height) = NSScreen::screens(mtm)
        .iter()
        .next()
        .map(|screen| screen.frame().size.height)
    else {
        return;
    };
    let window = DESK.with_borrow_mut(|desk| desk.get_or_insert_with(|| new_desk(mtm)).clone());
    // One point in the top-left corner of the usable part. macOS measures from the bottom-left
    // corner of the main monitor, upwards.
    let origin = NSPoint::new(
        f64::from(visible.x),
        main_height - f64::from(visible.y) - 1.0,
    );
    window.setFrame_display(NSRect::new(origin, NSSize::new(1.0, 1.0)), false);
    window.orderFrontRegardless();
    // Ordering alone moves nothing: macOS changes the desktop for the application in front.
    #[expect(
        deprecated,
        reason = "the newer call only asks; the desktop must change now"
    )]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
}

fn new_desk(mtm: MainThreadMarker) -> Retained<NSPanel> {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
    let window = NSPanel::initWithContentRect_styleMask_backing_defer(
        mtm.alloc(),
        frame,
        NSWindowStyleMask::Borderless,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: the window is kept in `DESK` and never closed, so it is never released early.
    unsafe { window.setReleasedWhenClosed(false) };
    // Nothing to see and nothing to click.
    window.setIgnoresMouseEvents(true);
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setHasShadow(false);
    window.setHidesOnDeactivate(false);
    // An ordinary window of one desktop, which is what makes macOS go there. It stays out of
    // the window cycle.
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::Managed
            | NSWindowCollectionBehavior::IgnoresCycle
            // It cannot go into the fullscreen of the system itself. What keeps it off the
            // desktop of a fullscreen window, where it would take macOS nowhere, is that
            // `FullScreenAuxiliary` is not set: never add it.
            | NSWindowCollectionBehavior::FullScreenNone,
    );
    window
}
