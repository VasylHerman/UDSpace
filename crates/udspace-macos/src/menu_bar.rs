//! The menu-bar icon: draws what [`crate::menu`] describes and passes on what the user chose.
//!
//! Everything here happens on the main thread.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::process::Command as Process;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSFont, NSMenu, NSMenuItem,
    NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSOperationQueue, NSString};
use udspace_core::command::Command;
use udspace_core::config::Config;
use udspace_core::engine::Event;

use crate::manager::Handle;
use crate::menu::{Action, Entry, Status};

/// Where the documentation is.
const DOCS: &str = "https://vasylherman.github.io/UDSpace/";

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
        if let Some(button) = bar.item.button(mtm) {
            button.setTitle(&NSString::from_str(&status.title()));
        }
        let menu = NSMenu::new(mtm);
        // Lines are enabled or not as this code says, not by looking for a responder.
        menu.setAutoenablesItems(false);
        bar.actions.clear();
        for entry in status.entries() {
            let line = match entry {
                Entry::Separator => NSMenuItem::separatorItem(mtm),
                Entry::Text(text) => {
                    let line = new_line(mtm, &text, false);
                    line.setEnabled(false);
                    line
                }
                Entry::Item {
                    title,
                    action,
                    checked,
                } => {
                    let line = new_line(mtm, &title, true);
                    // SAFETY: the target outlives the menu: both are kept in `BAR`.
                    unsafe { line.setTarget(Some(&bar.target)) };
                    line.setTag(isize::try_from(bar.actions.len()).unwrap_or(isize::MAX));
                    line.setState(if checked {
                        NSControlStateValueOn
                    } else {
                        NSControlStateValueOff
                    });
                    bar.actions.push(action);
                    line
                }
            };
            menu.addItem(&line);
        }
        bar.item.setMenu(Some(&menu));
    });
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
        Some((action, bar.handle.clone(), bar.config_path.clone()))
    });
    let Some((action, handle, config_path)) = picked else {
        return;
    };
    let command = |text: &str| {
        if let (Some(handle), Ok(command)) = (&handle, Command::parse(text)) {
            handle.send(Event::Command(command));
        }
    };
    match action {
        Action::Workspace(name) => command(&format!("workspace {name}")),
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
        // Windows that are out of sight come back before UDSpace ends: see `app`.
        Action::Quit => NSApplication::sharedApplication(mtm).terminate(None::<&AnyObject>),
    }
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
