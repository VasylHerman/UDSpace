//! The menu-bar icon: draws what [`udspace_core::menu`] describes and passes on what the user chose.
//!
//! Everything here happens on the main thread.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::process::Command as Process;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSCellImagePosition, NSControlStateValueOff, NSControlStateValueOn, NSFont,
    NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar, NSStatusBarButton, NSStatusItem,
    NSVariableStatusItemLength,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSOperationQueue, NSString};
use udspace_core::command::Command;
use udspace_core::config::Config;
use udspace_core::engine::Event;
use udspace_core::menu::{self, Action, DOCS, Entry, RELEASE_NOTES, Status, Title};
use udspace_core::report::{self, System};
use udspace_core::tree::WindowId;

use crate::manager::Handle;

/// The symbol of the system that stands for paused.
const PAUSE_SYMBOL: &str = "pause.fill";

define_class!(
    // SAFETY: `NSObject` has no subclassing requirements, and `Target` does not implement
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UDSpaceMenuTarget"]
    struct Target;

    impl Target {
        /// Called by AppKit when a line of the menu is chosen.
        #[unsafe(method(pick:))]
        fn pick(&self, sender: &NSMenuItem) {
            chosen(sender.tag(), self.mtm());
        }
    }

    unsafe impl NSObjectProtocol for Target {}

    // SAFETY: `menuWillOpen:` has the signature the protocol declares.
    unsafe impl NSMenuDelegate for Target {
        /// Called by AppKit when the menu opens: what it shows now has been read.
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, _menu: &NSMenu) {
            opened(self.mtm());
        }
    }
);

struct Bar {
    item: Retained<NSStatusItem>,
    target: Retained<Target>,
    /// What each line of the menu does; the tag of a line is its place here.
    actions: Vec<Action>,
    /// Where choices are sent; known once the window manager runs.
    handle: Option<Handle>,
    config_path: Option<PathBuf>,
    shown: Option<Status>,
    /// The messages the user has seen in the open menu; the title marks any other.
    seen: Vec<String>,
}

thread_local! {
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
}

/// Puts the icon in the menu bar. `config_path` is the file "Open config" opens.
pub fn install(mtm: MainThreadMarker, config_path: Option<PathBuf>) {
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = item.button(mtm) {
        // Every character is equally wide, so the text and the icons beside it stay in place
        // when one workspace name replaces another. Weight 0 is the regular weight.
        let size = NSFont::menuBarFontOfSize(0.0).pointSize();
        button.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(size, 0.0)));
        button.setTitle(&NSString::from_str("UDSpace"));
    }
    let target = mtm.alloc::<Target>().set_ivars(());
    // SAFETY: `init` of `NSObject` takes no arguments and returns the initialized object.
    let target: Retained<Target> = unsafe { msg_send![super(target), init] };
    BAR.with_borrow_mut(|bar| {
        *bar = Some(Bar {
            item,
            target,
            actions: Vec::new(),
            handle: None,
            config_path,
            shown: None,
            seen: Vec::new(),
        });
    });
}

/// Shows this status. May be called from any thread; the icon changes on the main thread
/// shortly after.
pub fn show(status: Status, handle: Handle) {
    let block = RcBlock::new(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            draw(&status, &handle, mtm);
        }
    });
    // SAFETY: the block captures only values that may be sent to another thread.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

fn draw(status: &Status, handle: &Handle, mtm: MainThreadMarker) {
    BAR.with_borrow_mut(|bar| {
        let Some(bar) = bar else {
            return;
        };
        bar.handle.get_or_insert_with(|| handle.clone());
        if bar.shown.as_ref() == Some(status) {
            return;
        }
        bar.shown = Some(status.clone());
        // Messages that are over are forgotten, so that one coming back is new again.
        status.forget_seen_that_are_over(&mut bar.seen);
        if let Some(button) = bar.item.button(mtm) {
            set_title(&button, &status.title(&bar.seen));
        }
        bar.actions.clear();
        let menu = build_menu(mtm, &status.entries(), &bar.target, &mut bar.actions);
        // The rows of the workspaces are columns of text: every character is equally wide.
        let size = NSFont::menuFontOfSize(0.0).pointSize();
        let font = NSFont::monospacedSystemFontOfSize_weight(size, 0.0);
        // SAFETY: the font is a valid font object, retained by the menu.
        unsafe { menu.setFont(Some(&font)) };
        menu.setDelegate(Some(ProtocolObject::from_ref(&*bar.target)));
        bar.item.setMenu(Some(&menu));
    });
}

/// Makes a menu of these lines. What a line that can be chosen does is added to `actions`,
/// and its tag is its place there.
fn build_menu(
    mtm: MainThreadMarker,
    entries: &[Entry],
    target: &Retained<Target>,
    actions: &mut Vec<Action>,
) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    // Lines are enabled or not as this code says, not by looking for a responder.
    menu.setAutoenablesItems(false);
    for entry in entries {
        let line = match entry {
            Entry::Separator => NSMenuItem::separatorItem(mtm),
            Entry::Text(text) => {
                let line = new_line(mtm, text, false);
                line.setEnabled(false);
                line
            }
            Entry::Item {
                title,
                action,
                checked,
            } => {
                let line = new_line(mtm, title, true);
                // SAFETY: the target outlives the menu: both are kept in `BAR`.
                unsafe { line.setTarget(Some(target)) };
                line.setTag(isize::try_from(actions.len()).unwrap_or(isize::MAX));
                set_checked(&line, *checked);
                actions.push(action.clone());
                line
            }
            Entry::Submenu {
                title,
                action,
                checked,
                entries,
            } => {
                // A click on the line itself sends its action; resting on it opens the submenu.
                let line = new_line(mtm, title, true);
                // SAFETY: the target outlives the menu: both are kept in `BAR`.
                unsafe { line.setTarget(Some(target)) };
                line.setTag(isize::try_from(actions.len()).unwrap_or(isize::MAX));
                actions.push(action.clone());
                set_checked(&line, *checked);
                line.setSubmenu(Some(&build_menu(mtm, entries, target, actions)));
                line
            }
        };
        menu.addItem(&line);
    }
    menu
}

fn set_checked(line: &NSMenuItem, checked: bool) {
    line.setState(if checked {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
}

/// The menu opened: every message in it counts as read and the title loses its mark.
fn opened(mtm: MainThreadMarker) {
    BAR.with_borrow_mut(|bar| {
        let Some(bar) = bar else {
            return;
        };
        let Some(status) = &bar.shown else {
            return;
        };
        if !status.has_unread(&bar.seen) {
            return;
        }
        bar.seen.clone_from(&status.problems);
        if let Some(button) = bar.item.button(mtm) {
            set_title(&button, &status.title(&bar.seen));
        }
    });
}

/// Shows the title on the button of the item. The pause symbol is a template image: macOS
/// draws it in the colour of the menu bar, light or dark.
fn set_title(button: &NSStatusBarButton, title: &Title) {
    let symbol = if title.paused {
        NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(PAUSE_SYMBOL),
            Some(&NSString::from_str("UDSpace paused")),
        )
    } else {
        None
    };
    if let Some(symbol) = &symbol {
        symbol.setTemplate(true);
    }
    // Without the symbol, a paused title falls back to words.
    let text = match (title.paused, symbol.is_some()) {
        (true, false) => title.plain(),
        _ => title.text.clone(),
    };
    button.setImage(symbol.as_deref());
    button.setImagePosition(match (&symbol, text.is_empty()) {
        (None, _) => NSCellImagePosition::NoImage,
        (Some(_), true) => NSCellImagePosition::ImageOnly,
        (Some(_), false) => NSCellImagePosition::ImageLeading,
    });
    button.setTitle(&NSString::from_str(&text));
}

fn new_line(mtm: MainThreadMarker, title: &str, can_be_chosen: bool) -> Retained<NSMenuItem> {
    let action = can_be_chosen.then_some(sel!(pick:));
    // SAFETY: `pick:` is a method of `Target`, which every line that can be chosen gets as
    // its target; it takes the chosen line as its one argument.
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc(),
            &NSString::from_str(title),
            action,
            &NSString::new(),
        )
    }
}

/// Does what the chosen line of the menu stands for.
fn chosen(tag: isize, mtm: MainThreadMarker) {
    let picked = BAR.with_borrow(|bar| {
        let bar = bar.as_ref()?;
        let action = bar.actions.get(usize::try_from(tag).ok()?)?.clone();
        let messages = bar
            .shown
            .as_ref()
            .map_or_default(|status| status.problems.clone());
        Some((
            action,
            bar.handle.clone(),
            bar.config_path.clone(),
            messages,
        ))
    });
    let Some((action, handle, config_path, messages)) = picked else {
        return;
    };
    let command = |text: &str| {
        if let (Some(handle), Ok(command)) = (&handle, Command::parse(text)) {
            handle.send(Event::Command(command));
        }
    };
    match action {
        Action::Workspace(name) => command(&format!("workspace {name}")),
        Action::FocusWindow(id) => {
            if let Some(handle) = &handle {
                focus_window(handle, WindowId::new(id));
            }
        }
        Action::ReloadConfig => command("reload-config"),
        Action::SetEnabled(enabled) => {
            if let Some(handle) = &handle {
                handle.set_enabled(enabled);
            }
        }
        Action::OpenConfig => {
            if let Some(path) = config_path {
                open_config(&path);
            }
        }
        Action::OpenDocs => {
            let _ = Process::new("open").arg(DOCS).spawn();
        }
        Action::OpenReleaseNotes => {
            let _ = Process::new("open").arg(RELEASE_NOTES).spawn();
        }
        Action::ReportProblem => {
            if let Some(handle) = &handle {
                report_problem(handle, messages);
            }
        }
        // Windows that are out of sight come back before UDSpace ends: see `app`.
        Action::Quit => NSApplication::sharedApplication(mtm).terminate(None::<&AnyObject>),
    }
}

/// Focuses a window chosen in the menu. Nothing waits for the answer: the main thread must
/// not stop while the window manager works.
fn focus_window(handle: &Handle, window: WindowId) {
    let _ = handle.ask(Duration::ZERO, move |engine| {
        ((), menu::focus_window(engine, &window))
    });
}

/// Opens a new issue in the browser, filled in by [`report::issue_url`] with the `messages` of
/// the menu. The version of macOS is read on a thread of its own and nothing waits for the
/// window manager: the main thread must not stop.
fn report_problem(handle: &Handle, messages: Vec<String>) {
    let handle = handle.clone();
    let _ = std::thread::Builder::new()
        .name("udspace-report".to_owned())
        .spawn(move || {
            let system = System {
                name: macos_version(),
                home: std::env::var("HOME").ok(),
            };
            let _ = handle.ask(Duration::ZERO, move |engine| {
                let url = report::issue_url(engine, &messages, &system);
                let _ = Process::new("open").arg(url).spawn();
                ((), Vec::new())
            });
        });
}

/// The version of macOS, such as `macOS 15.1`.
fn macos_version() -> String {
    Process::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map_or_else(
            || "macOS".to_owned(),
            |version| format!("macOS {}", version.trim()),
        )
}

/// Opens the config file in the text editor of the user. A file that does not exist yet is
/// first written with the built-in config, so that there is something to edit.
fn open_config(path: &PathBuf) {
    if !path.exists() {
        if let Some(directory) = path.parent() {
            let _ = fs::create_dir_all(directory);
        }
        if let Err(error) = fs::write(path, Config::built_in_text()) {
            eprintln!("udspace: cannot create {}: {error}", path.display());
            return;
        }
    }
    let _ = Process::new("open").arg("-t").arg(path).spawn();
}
