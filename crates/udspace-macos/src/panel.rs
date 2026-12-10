//! The message panel: a small rounded panel at the top centre of a monitor that shows one line
//! of text for a moment and fades. [`crate::announce`] decides what it says and where.
//!
//! It is the one window UDSpace draws itself. It never takes focus or clicks, and it is never
//! arranged: UDSpace leaves its own process out of the applications it manages
//! ([`crate::apps::running`]). Everything here happens on the main thread.

use std::cell::RefCell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSBackingStoreType, NSBox, NSBoxType,
    NSColor, NSFont, NSFontWeightMedium, NSModalPanelWindowLevel, NSPanel, NSScreen, NSTextField,
    NSTitlePosition, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{
    NSOperationQueue, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer,
};
use udspace_core::layout::Rect;

use crate::announce;

/// How long a message stays before it fades, in seconds.
const SHOW_FOR: f64 = 2.0;

/// How long the fade takes, in seconds.
const FADE_FOR: f64 = 0.3;

/// Space between the text and the edge of the panel, in points.
const PADDING: NSSize = NSSize::new(16.0, 8.0);

/// How round the corners are, in points.
const CORNER_RADIUS: f64 = 10.0;

/// Size of the text, in points.
const TEXT_SIZE: f64 = 13.0;

struct Panel {
    window: Retained<NSPanel>,
    card: Retained<NSBox>,
    label: Retained<NSTextField>,
    /// Counts the messages shown; a timer of a message that was replaced does nothing.
    shown: u64,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

/// Shows `text` on the monitor whose usable part is `visible`, measured from the top-left
/// corner of the main monitor, downwards. A message that is showing is replaced. May be
/// called from any thread; the panel shows on the main thread shortly after.
pub fn show(text: String, visible: Rect) {
    let block = RcBlock::new(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            draw(&text, visible, mtm);
        }
    });
    // SAFETY: the block captures only values that may be sent to another thread.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

fn draw(text: &str, visible: Rect, mtm: MainThreadMarker) {
    let Some(main_height) = NSScreen::screens(mtm)
        .iter()
        .next()
        .map(|screen| screen.frame().size.height)
    else {
        return;
    };
    let (shown, window) = PANEL.with_borrow_mut(|panel| {
        let panel = panel.get_or_insert_with(|| new_panel(mtm));
        panel.shown += 1;
        panel.label.setStringValue(&NSString::from_str(text));
        panel.label.sizeToFit();
        let text_size = panel.label.frame().size;
        let size = NSSize::new(
            (text_size.width + 2.0 * PADDING.width).ceil(),
            (text_size.height + 2.0 * PADDING.height).ceil(),
        );
        // Whole points, so the panel lands on pixels; a monitor is far smaller than `i32`.
        #[expect(clippy::cast_possible_truncation, reason = "a width in points fits")]
        let (left, top) = announce::place(visible, size.width as i32);
        // macOS measures from the bottom-left corner of the main monitor, upwards.
        let origin = NSPoint::new(f64::from(left), main_height - f64::from(top) - size.height);
        panel
            .window
            .setFrame_display(NSRect::new(origin, size), true);
        panel
            .card
            .setFrame(NSRect::new(NSPoint::new(0.0, 0.0), size));
        panel
            .label
            .setFrameOrigin(NSPoint::new(PADDING.width, PADDING.height));
        panel.window.orderFrontRegardless();
        (panel.shown, panel.window.clone())
    });
    // A fade of the message before may still run. Setting the alpha directly would not stop
    // it; an animation of no duration through the animator replaces it, so the new message
    // shows at full strength.
    let opaque = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit passes the context of the animation group, valid during the call.
        unsafe { context.as_ref() }.setDuration(0.0);
        window.animator().setAlphaValue(1.0);
    });
    NSAnimationContext::runAnimationGroup(&opaque);
    after(SHOW_FOR, move || fade(shown));
}

/// Fades the panel out, unless another message came since message `shown`.
fn fade(shown: u64) {
    let Some(window) = current(shown) else {
        return;
    };
    let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit passes the context of the animation group, valid during the call.
        unsafe { context.as_ref() }.setDuration(FADE_FOR);
        window.animator().setAlphaValue(0.0);
    });
    let done = RcBlock::new(move || {
        if let Some(window) = current(shown) {
            window.orderOut(None);
        }
    });
    NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&done));
}

/// The window of the panel, while message `shown` is the last one shown.
fn current(shown: u64) -> Option<Retained<NSPanel>> {
    PANEL.with_borrow(|panel| {
        panel
            .as_ref()
            .filter(|panel| panel.shown == shown)
            .map(|panel| panel.window.clone())
    })
}

/// Runs `work` on the main thread after `seconds`.
fn after(seconds: f64, work: impl Fn() + 'static) {
    let block = RcBlock::new(move |_: NonNull<NSTimer>| work());
    // SAFETY: the timer keeps the block until it fires once.
    let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(seconds, false, &block) };
    // In the common modes the timer also fires while a menu is open, such as the menu of
    // the menu-bar item, which runs the run loop in another mode.
    // SAFETY: called on the main thread, whose run loop runs the timer; the mode is a valid
    // static provided by Foundation.
    unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
}

fn new_panel(mtm: MainThreadMarker) -> Panel {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 30.0));
    // A borderless panel that does not activate UDSpace cannot become the key window.
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let window = NSPanel::initWithContentRect_styleMask_backing_defer(
        mtm.alloc(),
        frame,
        style,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: the panel is kept in `PANEL` and never closed, so it is never released early.
    unsafe { window.setReleasedWhenClosed(false) };
    // Clicks go through to whatever is under it.
    window.setIgnoresMouseEvents(true);
    window.setBecomesKeyOnlyIfNeeded(true);
    window.setHidesOnDeactivate(false);
    // Above ordinary windows, and on a layer that focus-follows-mouse looks through
    // (`crate::on_top`).
    window.setLevel(NSModalPanelWindowLevel);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle
            | NSWindowCollectionBehavior::Transient,
    );
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setHasShadow(true);

    // The card follows the light and the dark appearance by its system colours.
    let card = NSBox::new(mtm);
    card.setBoxType(NSBoxType::Custom);
    card.setTitlePosition(NSTitlePosition::NoTitle);
    card.setBorderWidth(0.0);
    card.setCornerRadius(CORNER_RADIUS);
    card.setFillColor(&NSColor::windowBackgroundColor());
    card.setContentViewMargins(NSSize::new(0.0, 0.0));

    let label = NSTextField::labelWithString(&NSString::new(), mtm);
    // SAFETY: the weight is a valid static provided by AppKit.
    let weight = unsafe { NSFontWeightMedium };
    label.setFont(Some(&NSFont::systemFontOfSize_weight(TEXT_SIZE, weight)));
    label.setTextColor(Some(&NSColor::labelColor()));

    if let Some(content) = card.contentView() {
        content.addSubview(&label);
    }
    window.setContentView(Some(&card));
    Panel {
        window,
        card,
        label,
        shown: 0,
    }
}
