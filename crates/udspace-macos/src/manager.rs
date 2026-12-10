//! Knows every window on the machine, keeps knowing it, and does to the windows what the
//! window manager decides.
//!
//! Three kinds of threads take part:
//!
//! - the main thread receives what macOS announces and only passes it on;
//! - one worker per application asks that application about its windows and moves them
//!   ([`crate::worker`]);
//! - one manager thread owns the window manager itself, the [`Engine`], and the list of
//!   applications and windows. It gives every change to the engine as an [`Event`], in order,
//!   and carries out the [`Effect`]s the engine answers.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{self, AssertUnwindSafe};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidLaunchApplicationNotification,
    NSWorkspaceDidTerminateApplicationNotification, NSWorkspaceDidWakeNotification,
    NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
    NSWorkspaceSessionDidBecomeActiveNotification, NSWorkspaceSessionDidResignActiveNotification,
    NSWorkspaceWillLaunchApplicationNotification, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSOperationQueue,
    NSString,
};
use udspace_core::config::Config;
use udspace_core::engine::{Effect, Engine, Event, WindowInfo};
use udspace_core::layout::Rect;
use udspace_core::monitors::Monitor;
use udspace_core::saved::Saved;
use udspace_core::tree::WindowId;

use crate::announce::{Announcement, NotLoaded};
use crate::apps::{self, AppInfo};
use crate::away::{Away, Change, Reason};
use crate::ax::{Notice, Route};
use crate::events::{Kind, Line, Snapshot, Subscribers};
use crate::focus_gate::FocusGate;
use crate::menu::Status;
use crate::worker::{Report, Worker};
use crate::{hotkeys, login_item, menu_bar, on_top, panel, pointer, screens};

/// The application that shows the desktop.
const FINDER: &str = "com.apple.finder";

/// How often everything is compared with reality, to correct whatever an announcement missed.
const RESCAN_EVERY: Duration = Duration::from_secs(5);

/// How often the pointer is looked at for `focus-follows-mouse`. A pointer that is at the
/// same place twice in a row has come to rest.
const POINTER_STEP: Duration = Duration::from_millis(40);

/// How often the button is looked at while the user holds a window.
const HELD_STEP: Duration = Duration::from_millis(30);

/// How long after the button is up the last news about the window may still arrive.
const AFTER_RELEASE: Duration = Duration::from_millis(80);

/// How long after a change the layout is written down. Changes in that time are written
/// together.
const SAVE_AFTER: Duration = Duration::from_secs(3);

/// How long the displays get to come back, after the screen was out of use, before the
/// windows are looked at again.
const SETTLE_AFTER_AWAY: Duration = Duration::from_secs(2);

/// How long applications get to take their windows back after a fault in UDSpace.
const AFTER_A_FAULT: Duration = Duration::from_millis(1500);
/// How long the first look at all applications may take before the window manager starts with
/// what is known. An application that does not answer must not hold up the others.
const FIRST_LOOK: Duration = Duration::from_millis(1500);

enum Message {
    /// An application started or quit.
    AppsChanged,
    /// An application announced something.
    Notice(Notice),
    /// A worker found something out.
    Report { pid: i32, report: Report },
    /// Something happened outside the backend, such as a command.
    Event(Event),
    /// Bring every parked window back, then answer.
    BringBack(Sender<()>),
    /// Something to do with the window manager on its own thread.
    Call(Call),
    /// Answer with what the application in front says about its windows.
    Dump(Sender<String>),
    /// Another desktop came into view.
    DesktopChanged,
    /// A reason for the screen not being in use started (`true`) or ended (`false`).
    Away(Reason, bool),
    /// Something the user should know about started (`Some`) or is over (`None`).
    Problem(&'static str, Option<String>),
    /// Start or stop arranging windows, from the menu.
    SetEnabled(bool),
    /// The monitors may have changed; these are the ones connected now.
    Monitors(Vec<Monitor>),
    /// Someone follows these kinds of event; answer where the lines arrive.
    Subscribe(Vec<Kind>, Sender<Receiver<Line>>),
}

type Call = Box<dyn FnOnce(&mut Engine) -> Vec<Effect> + Send>;

/// A way to reach the manager from any thread.
#[derive(Clone)]
pub struct Handle {
    inbox: Sender<Message>,
}

impl Handle {
    /// Gives the window manager an event that did not come from a window, such as a command.
    pub fn send(&self, event: Event) {
        let _ = self.inbox.send(Message::Event(event));
    }

    /// Runs `work` with the window manager on its own thread and returns what it returns. The
    /// effects `work` returns are carried out.
    ///
    /// Returns `None` when the window manager has not started yet or did not get to it within
    /// `wait`.
    pub fn ask<R: Send + 'static>(
        &self,
        wait: Duration,
        work: impl FnOnce(&mut Engine) -> (R, Vec<Effect>) + Send + 'static,
    ) -> Option<R> {
        let (answer, answered) = mpsc::channel();
        let call: Call = Box::new(move |engine| {
            let (result, effects) = work(engine);
            let _ = answer.send(result);
            effects
        });
        self.inbox.send(Message::Call(call)).ok()?;
        answered.recv_timeout(wait).ok()
    }

    /// Reports something the user should know about, or with `None` that it is over. A new
    /// report of the same `kind` replaces the one before.
    pub fn problem(&self, kind: &'static str, text: Option<String>) {
        let _ = self.inbox.send(Message::Problem(kind, text));
    }

    /// Starts or stops arranging windows. When stopped, every window comes back into sight,
    /// key bindings are off and windows are left where the user puts them.
    pub fn set_enabled(&self, enabled: bool) {
        let _ = self.inbox.send(Message::SetEnabled(enabled));
    }

    /// What the application in front says about each of its windows and how UDSpace treats
    /// it, as JSON. `None` when no window has focus or the application does not answer within
    /// `wait`.
    #[must_use]
    pub fn dump_windows(&self, wait: Duration) -> Option<String> {
        let (answer, answered) = mpsc::channel();
        self.inbox.send(Message::Dump(answer)).ok()?;
        answered.recv_timeout(wait).ok()
    }

    /// Follows the events of `kinds`: the lines arrive on the receiver, the state now first,
    /// then one line per change. When UDSpace ends on purpose the last line is
    /// [`crate::events::END`]; the receiver also sees the end, without that line, when it fell
    /// too far behind. See [`crate::events`].
    ///
    /// Returns `None` when the window manager did not answer within `wait`.
    #[must_use]
    pub fn subscribe(&self, kinds: Vec<Kind>, wait: Duration) -> Option<Receiver<Line>> {
        let (answer, answered) = mpsc::channel();
        self.inbox.send(Message::Subscribe(kinds, answer)).ok()?;
        answered.recv_timeout(wait).ok()
    }

    /// Brings every window that is out of sight back to where it was, and waits for that for
    /// at most `wait`. Call it before UDSpace ends, or those windows stay out of sight.
    pub fn bring_windows_back(&self, wait: Duration) {
        let (done, finished) = mpsc::channel();
        if self.inbox.send(Message::BringBack(done)).is_ok() {
            let _ = finished.recv_timeout(wait);
        }
    }
}

/// The running manager. Dropping it stops listening for applications that start or quit.
pub struct Running {
    handle: Handle,
    workspace_observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

impl Running {
    /// A way to reach the manager from any thread.
    #[must_use]
    pub fn handle(&self) -> Handle {
        self.handle.clone()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        for observer in &self.workspace_observers {
            // SAFETY: each observer is the token the same notification centre returned.
            unsafe { center.removeObserver(ProtocolObject::as_ref(observer)) };
        }
    }
}

/// Starts the manager.
///
/// `engine` receives every event, in order, on the manager thread. `read_config` reads the
/// config file when a command asks for it. `save` writes the layout down, a moment after every
/// change and when UDSpace ends. The first event is a
/// [`Event::Scan`] with the monitors and the windows that exist already. The main thread must
/// keep running its run loop for anything to arrive.
#[must_use]
pub fn start(
    mtm: MainThreadMarker,
    engine: Engine,
    read_config: impl Fn() -> Result<Config, NotLoaded> + Send + 'static,
    save: impl Fn(&Saved) + Send + 'static,
) -> Option<Running> {
    let (to_manager, inbox) = mpsc::channel();

    let from_main = to_manager.clone();
    let route = Route::leak(move |notice| {
        let _ = from_main.send(Message::Notice(notice));
    });

    let monitors = screens::monitors(mtm);
    let manager = Manager {
        inbox: to_manager.clone(),
        route,
        engine,
        read_config: Box::new(read_config),
        save: Box::new(save),
        saved: None,
        save_at: None,
        keyboard_locked: false,
        enabled: true,
        problems: BTreeMap::new(),
        shown_status: None,
        subscribers: Subscribers::default(),
        away: Away::new(SETTLE_AFTER_AWAY),
        held: None,
        pointer_was: None,
        pointer_to_check: false,
        late_monitors: None,
        start_at_login: None,
        focus_gate: FocusGate::default(),
        system_focus: None,
        monitor_frames: monitors.iter().map(|monitor| monitor.frame).collect(),
        monitors: monitors.clone(),
        apps: BTreeMap::new(),
        workers: BTreeMap::new(),
        windows: BTreeMap::new(),
        first_look: Some(FirstLook {
            until: Instant::now() + FIRST_LOOK,
            monitors,
            waiting_for: None,
            windows: Vec::new(),
            later: Vec::new(),
        }),
    };
    thread::Builder::new()
        .name("manager".to_owned())
        .spawn(move || manager.run(&inbox))
        .ok()?;

    let workspace_observers = observe(&to_manager);
    let _ = to_manager.send(Message::AppsChanged);
    Some(Running {
        handle: Handle { inbox: to_manager },
        workspace_observers,
    })
}

/// Asks macOS to announce what the manager must know: applications that start and end, another
/// desktop coming into view, the monitors changing, and the screen going out of use.
fn observe(to_manager: &Sender<Message>) -> Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>> {
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let queue = NSOperationQueue::mainQueue();
    // SAFETY: the names are valid statics provided by AppKit.
    let names = unsafe {
        [
            NSWorkspaceWillLaunchApplicationNotification,
            NSWorkspaceDidLaunchApplicationNotification,
            NSWorkspaceDidTerminateApplicationNotification,
        ]
    };
    // SAFETY: the name is a valid static provided by AppKit.
    let desktop_changed = unsafe { NSWorkspaceActiveSpaceDidChangeNotification };
    // SAFETY: the names are valid statics provided by AppKit.
    let away = unsafe {
        [
            (
                NSWorkspaceScreensDidSleepNotification,
                Reason::DisplaysAsleep,
                true,
            ),
            (
                NSWorkspaceScreensDidWakeNotification,
                Reason::DisplaysAsleep,
                false,
            ),
            (
                NSWorkspaceWillSleepNotification,
                Reason::ComputerAsleep,
                true,
            ),
            (
                NSWorkspaceDidWakeNotification,
                Reason::ComputerAsleep,
                false,
            ),
            (
                NSWorkspaceSessionDidResignActiveNotification,
                Reason::OtherUser,
                true,
            ),
            (
                NSWorkspaceSessionDidBecomeActiveNotification,
                Reason::OtherUser,
                false,
            ),
        ]
    };
    let news = names
        .into_iter()
        .map(|name| (name, News::Apps))
        .chain([(desktop_changed, News::Desktop)])
        .chain(
            away.into_iter()
                .map(|(name, reason, started)| (name, News::Away(reason, started))),
        );
    let workspace_observers = news
        .map(|(name, news)| {
            let to_manager = to_manager.clone();
            let block = RcBlock::new(move |_: NonNull<NSNotification>| {
                let _ = to_manager.send(news.message());
            });
            // SAFETY: no object filter is given; the block runs on the main queue and only
            // sends on a channel, which is safe from any thread.
            unsafe {
                center.addObserverForName_object_queue_usingBlock(
                    Some(name),
                    None,
                    Some(&queue),
                    &block,
                )
            }
        })
        .collect::<Vec<_>>();

    // macOS announces every change of the monitors, their arrangement or their resolution.
    let on_monitors = to_manager.clone();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| {
        if let Some(mtm) = MainThreadMarker::new() {
            let _ = on_monitors.send(Message::Monitors(screens::monitors(mtm)));
        }
    });
    // SAFETY: the name is a valid static provided by AppKit; the block runs on the main
    // queue, where the screens may be read, and sends on a channel.
    let monitors_observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidChangeScreenParametersNotification),
            None,
            Some(&queue),
            &block,
        )
    };
    let lock_observers = observe_lock(to_manager, &queue);
    workspace_observers
        .into_iter()
        .chain([monitors_observer])
        .chain(lock_observers)
        .collect()
}

/// Asks macOS to announce when the screen is locked and unlocked. That is announced to every
/// application, under these names.
fn observe_lock(
    to_manager: &Sender<Message>,
    queue: &NSOperationQueue,
) -> [Retained<ProtocolObject<dyn NSObjectProtocol>>; 2] {
    [
        ("com.apple.screenIsLocked", true),
        ("com.apple.screenIsUnlocked", false),
    ]
    .map(|(name, started)| {
        let to_manager = to_manager.clone();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            let _ = to_manager.send(Message::Away(Reason::Locked, started));
        });
        // SAFETY: no object filter is given; the block runs on the main queue and only
        // sends on a channel.
        unsafe {
            NSDistributedNotificationCenter::defaultCenter()
                .addObserverForName_object_queue_usingBlock(
                    Some(&NSString::from_str(name)),
                    None,
                    Some(queue),
                    &block,
                )
        }
    })
}

/// What a notification of macOS means for the manager.
#[derive(Clone, Copy)]
enum News {
    Apps,
    Desktop,
    Away(Reason, bool),
}

impl News {
    fn message(self) -> Message {
        match self {
            Self::Apps => Message::AppsChanged,
            Self::Desktop => Message::DesktopChanged,
            Self::Away(reason, started) => Message::Away(reason, started),
        }
    }
}

/// The time before the window manager starts, while the windows that exist are collected.
struct FirstLook {
    until: Instant,
    monitors: Vec<Monitor>,
    /// The applications that have not looked yet; `None` until the applications are known.
    waiting_for: Option<BTreeSet<i32>>,
    windows: Vec<WindowInfo>,
    /// What the system did to windows and applications, to send around the first scan.
    later: Vec<Event>,
}

struct Manager {
    /// Where workers send what they find.
    inbox: Sender<Message>,
    route: &'static Route,
    engine: Engine,
    /// Reads the config file again, or says why it cannot be used.
    read_config: Box<dyn Fn() -> Result<Config, NotLoaded> + Send>,
    /// Writes the layout down, to keep it across a restart.
    save: Box<dyn Fn(&Saved) + Send>,
    /// The layout as last looked at.
    saved: Option<Saved>,
    /// When to write the layout down, if it changed since it was written.
    save_at: Option<Instant>,
    /// Whether an application had locked keyboard input at the last check.
    keyboard_locked: bool,
    /// Whether UDSpace arranges windows; the user can switch that off.
    enabled: bool,
    /// What the user should know about, by kind.
    problems: BTreeMap<&'static str, String>,
    /// The status last given to the menu bar.
    shown_status: Option<Status>,
    /// Those who follow the events of `udspace subscribe`.
    subscribers: Subscribers,
    /// Where the pointer was when it was last looked at, for `focus-follows-mouse`.
    pointer_was: Option<(i32, i32)>,
    /// The pointer moved and what is under it was not looked at yet.
    pointer_to_check: bool,
    /// The window the user holds with the pointer, and since when the button is up again.
    held: Option<(WindowId, Option<Instant>)>,
    /// Whether the screen is in use.
    away: Away,
    /// The monitors as last announced while the screen was not in use.
    late_monitors: Option<Vec<Monitor>>,
    /// The `start-at-login` setting as last given to macOS.
    start_at_login: Option<bool>,
    /// Holds back focus reports that would undo a focus order.
    focus_gate: FocusGate,
    /// The window macOS last reported as focused.
    system_focus: Option<WindowId>,
    /// The frames of all monitors, for choosing where to park a window.
    monitor_frames: Arc<[Rect]>,
    /// The monitors as last told to the window manager.
    monitors: Vec<Monitor>,
    apps: BTreeMap<i32, AppInfo>,
    workers: BTreeMap<i32, Worker>,
    /// Every known window and the application it belongs to.
    windows: BTreeMap<WindowId, i32>,
    /// Present until the window manager has started.
    first_look: Option<FirstLook>,
}

impl Manager {
    fn run(mut self, inbox: &Receiver<Message>) {
        let work = panic::catch_unwind(AssertUnwindSafe(|| self.work(inbox)));
        if work.is_err() {
            // A fault in UDSpace must not leave windows out of sight. UDSpace ends after it:
            // see `app`.
            let (finished, all) = mpsc::channel();
            for worker in self.workers.values() {
                worker.bring_all_back(finished.clone());
            }
            drop(finished);
            let until = Instant::now() + AFTER_A_FAULT;
            for _ in 0..self.workers.len() {
                let left = until.saturating_duration_since(Instant::now());
                if all.recv_timeout(left).is_err() {
                    break;
                }
            }
        }
    }

    fn work(&mut self, inbox: &Receiver<Message>) {
        let mut next_rescan = Instant::now() + RESCAN_EVERY;
        loop {
            let next = self
                .first_look
                .as_ref()
                .map_or(next_rescan, |look| look.until.min(next_rescan));
            let next = self
                .focus_gate
                .deadline()
                .map_or(next, |deadline| deadline.min(next));
            let next = self
                .away
                .deadline()
                .map_or(next, |deadline| deadline.min(next));
            let next = self.save_at.map_or(next, |at| at.min(next));
            let next = if self.engine.config().focus_follows_mouse && !self.away.is_away() {
                next.min(Instant::now() + POINTER_STEP)
            } else {
                next
            };
            let next = if self.held.is_some() {
                next.min(Instant::now() + HELD_STEP)
            } else {
                next
            };
            match inbox.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Message::AppsChanged) => self.sync_apps(),
                // While the screen is not in use, displays come and go; only what is there
                // afterwards counts.
                Ok(Message::Monitors(monitors)) if self.away.is_away() => {
                    self.late_monitors = Some(monitors);
                }
                Ok(Message::Monitors(monitors)) => self.monitors_changed(monitors),
                Ok(Message::Away(reason, started)) => {
                    if self.away.set(reason, started, Instant::now()) == Change::Left {
                        for worker in self.workers.values() {
                            worker.away(true);
                        }
                    }
                }
                Ok(Message::Problem(kind, text)) => self.note(kind, text),
                Ok(Message::SetEnabled(enabled)) => self.set_enabled(enabled),
                Ok(Message::Subscribe(kinds, answer)) => {
                    let _ = answer.send(self.subscribers.add(kinds));
                }
                Ok(Message::DesktopChanged) => {
                    for worker in self.workers.values() {
                        worker.desktop_changed();
                    }
                }
                Ok(Message::Notice(notice)) => {
                    if let Some(worker) = self.workers.get(&notice.pid) {
                        worker.notice(notice);
                    }
                }
                Ok(Message::Report { pid, report }) => self.apply(pid, report),
                Ok(Message::Event(event)) => self.tell(event),
                Ok(Message::BringBack(done)) => {
                    // UDSpace is about to end: write the layout down as it is now, and tell
                    // those who follow the events.
                    self.keep_layout(true);
                    let told = self.subscribers.end();
                    self.bring_windows_back(&done, told);
                }
                Ok(Message::Dump(answer)) => self.dump(answer),
                // Before the window manager has started the call is dropped, which tells the
                // caller that there is no answer.
                Ok(Message::Call(call)) => {
                    if self.first_look.is_none() {
                        for effect in call(&mut self.engine) {
                            self.carry_out(effect);
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.start_when_ready();
            if let Some(window) = self.focus_gate.expire(Instant::now()) {
                self.tell(Event::WindowFocused(window));
            }
            self.check_held();
            self.follow_pointer();
            self.show_status();
            self.publish();
            self.keep_layout(false);
            if self.away.returned(Instant::now()) {
                self.look_again();
                next_rescan = Instant::now() + RESCAN_EVERY;
            }
            if self.away.is_away() {
                continue;
            }
            if Instant::now() >= next_rescan {
                self.sync_apps();
                for worker in self.workers.values() {
                    worker.scan();
                }
                self.notice_keyboard_lock();
                next_rescan = Instant::now() + RESCAN_EVERY;
            }
        }
    }

    /// Starts the window manager once every application looked for its windows, or the time
    /// for that is over.
    fn start_when_ready(&mut self) {
        let ready = self.first_look.as_ref().is_some_and(|look| {
            Instant::now() >= look.until
                || look.waiting_for.as_ref().is_some_and(BTreeSet::is_empty)
        });
        if ready && let Some(look) = self.first_look.take() {
            // The state of a window comes first, so that a window found minimized or in the
            // fullscreen of macOS is never tiled or parked.
            let (states, later): (Vec<Event>, Vec<Event>) = look
                .later
                .into_iter()
                .partition(|event| matches!(event, Event::WindowState { .. }));
            for event in states {
                self.tell(event);
            }
            self.tell(Event::Scan {
                monitors: look.monitors,
                windows: look.windows,
                focused: self.system_focus.clone(),
            });
            for event in later {
                self.tell(event);
            }
        }
    }

    /// Picks up after a time in which the screen was not in use: takes the monitors as they
    /// are now, lets every application look at its windows, and says again where every
    /// window belongs.
    fn look_again(&mut self) {
        if let Some(monitors) = self.late_monitors.take() {
            self.monitors_changed(monitors);
        }
        self.sync_apps();
        for worker in self.workers.values() {
            worker.away(false);
        }
        if self.enabled && self.first_look.is_none() {
            for effect in self.engine.resync() {
                self.carry_out(effect);
            }
        }
    }

    /// With `focus-follows-mouse`: when the pointer moved, came to rest and is over a window
    /// that the user sees there, tells the engine.
    fn follow_pointer(&mut self) {
        if !self.engine.config().focus_follows_mouse
            || !self.enabled
            || self.first_look.is_some()
            || self.away.is_away()
        {
            return;
        }
        let Some(now) = pointer::position() else {
            return;
        };
        let moved = self.pointer_was != Some(now);
        self.pointer_was = Some(now);
        if moved {
            // Still moving: wait until it rests.
            self.pointer_to_check = true;
            return;
        }
        if !std::mem::take(&mut self.pointer_to_check) || pointer::button_is_down() {
            return;
        }
        let Some(window) = self.engine.window_under(now) else {
            return;
        };
        let Some(pid) = self.windows.get(&window).copied() else {
            return;
        };
        if on_top::is_ordinary_window_of(&on_top::covering(now), pid) {
            self.tell(Event::PointerOver(window));
        }
    }

    /// Takes note when the user takes a window with the pointer: a window that moves or
    /// changes size while the button is down.
    fn notice_grab(&mut self, window: &WindowId) {
        if self.held.is_none() && pointer::button_is_down() {
            self.held = Some((window.clone(), None));
            self.tell(Event::WindowGrabbed(window.clone()));
        }
    }

    /// Tells the engine when the user let go of the window. The last news about where the
    /// window is can arrive a moment after the button is up, so that moment is waited for.
    fn check_held(&mut self) {
        let Some((window, up_since)) = &mut self.held else {
            return;
        };
        let now = Instant::now();
        if pointer::button_is_down() {
            *up_since = None;
            return;
        }
        let since = *up_since.get_or_insert(now);
        if now.saturating_duration_since(since) < AFTER_RELEASE {
            return;
        }
        let window = window.clone();
        self.held = None;
        if let Some(pointer) = pointer::position() {
            self.tell(Event::WindowReleased { window, pointer });
        }
    }

    /// Writes the layout down a moment after it changed, or `at_once`.
    fn keep_layout(&mut self, at_once: bool) {
        if self.first_look.is_some() {
            return;
        }
        let layout = self.engine.saved();
        if self.saved.as_ref() != Some(&layout) {
            self.saved = Some(layout);
            self.save_at.get_or_insert(Instant::now() + SAVE_AFTER);
        }
        if self
            .save_at
            .is_some_and(|at| at_once || Instant::now() >= at)
        {
            self.save_at = None;
            if let Some(layout) = &self.saved {
                (self.save)(layout);
            }
        }
    }

    /// Remembers something the user should know about, or forgets it.
    fn note(&mut self, kind: &'static str, text: Option<String>) {
        match text {
            Some(text) => self.problems.insert(kind, text),
            None => self.problems.remove(kind),
        };
    }

    /// Shows the state in the menu bar when it differs from what is shown.
    fn show_status(&mut self) {
        if self.first_look.is_some() {
            return;
        }
        // The setting can change with every reload of the config.
        let start_at_login = self.engine.config().start_at_login;
        if self.start_at_login != Some(start_at_login) {
            self.start_at_login = Some(start_at_login);
            let problem = login_item::apply(start_at_login);
            self.note("login", problem);
        }
        let problems = self.problems.values().cloned().collect();
        let status = Status::of(&self.engine, self.enabled, problems);
        if self.shown_status.as_ref() != Some(&status) {
            self.shown_status = Some(status.clone());
            menu_bar::show(
                status,
                Handle {
                    inbox: self.inbox.clone(),
                },
            );
        }
    }

    /// Asks the worker of the focused window for what its application says about its windows.
    /// The worker answers by itself; without one the caller gets no answer.
    fn dump(&self, answer: Sender<String>) {
        let worker = self
            .system_focus
            .as_ref()
            .and_then(|window| self.windows.get(window))
            .and_then(|pid| self.workers.get(pid));
        if let Some(worker) = worker {
            worker.dump(answer);
        }
    }

    /// Tells those who follow the events what changed. Before the window manager has started
    /// there is nothing to tell yet.
    fn publish(&mut self) {
        if self.first_look.is_none() && !self.subscribers.is_empty() {
            self.subscribers.publish(Snapshot::of(&self.engine));
        }
    }

    /// Starts or stops arranging windows.
    fn set_enabled(&mut self, enabled: bool) {
        if enabled == self.enabled {
            return;
        }
        self.enabled = enabled;
        self.announce(
            &Announcement::of_enabled(enabled),
            self.engine.config().show_message_panel,
        );
        if enabled {
            // Everything is said again: which windows are out of sight, the frames, the
            // focus and the key bindings.
            for effect in self.engine.resync() {
                self.carry_out(effect);
            }
        } else {
            for worker in self.workers.values() {
                let (done, _) = mpsc::channel();
                worker.bring_all_back(done);
            }
            hotkeys::register(
                Vec::new(),
                Handle {
                    inbox: self.inbox.clone(),
                },
            );
        }
    }

    /// Takes a new list of monitors. macOS announces a change several times; a list equal to
    /// the one before changes nothing.
    fn monitors_changed(&mut self, monitors: Vec<Monitor>) {
        if monitors == self.monitors || monitors.is_empty() {
            return;
        }
        self.monitors.clone_from(&monitors);
        self.monitor_frames = monitors.iter().map(|monitor| monitor.frame).collect();
        if let Some(look) = &mut self.first_look {
            look.monitors = monitors;
            return;
        }
        self.tell(Event::MonitorsChanged(monitors));
        // After the orders the change caused, so that each worker parks what is still parked.
        for worker in self.workers.values() {
            worker.monitors_changed(Arc::clone(&self.monitor_frames));
        }
    }

    /// Says so once when an application locks keyboard input, and once when it lets go.
    fn notice_keyboard_lock(&mut self) {
        let locked = hotkeys::keyboard_is_locked();
        if locked != self.keyboard_locked {
            self.keyboard_locked = locked;
            self.note(
                "keyboard",
                locked.then(|| {
                    "An application has locked keyboard input; key bindings do not work until \
                     it lets go."
                        .to_owned()
                }),
            );
            if locked {
                eprintln!(
                    "udspace: an application has locked keyboard input, as password fields do; \
                     key bindings do not work until it lets go"
                );
            } else {
                eprintln!("udspace: keyboard input is no longer locked; key bindings work again");
            }
        }
    }

    /// Gives an event to the engine and carries out what it answers. Before the window manager
    /// has started, events about single windows are kept for its first scan.
    fn tell(&mut self, event: Event) {
        if let Some(look) = &mut self.first_look {
            match event {
                Event::WindowAppeared(info) => look.windows.push(info),
                Event::WindowGone(id) => look.windows.retain(|info| info.id != id),
                Event::WindowMoved { window, frame } | Event::WindowResized { window, frame } => {
                    if let Some(info) = look.windows.iter_mut().find(|info| info.id == window) {
                        info.frame = frame;
                    }
                }
                // What the system did to a window or an application is told after the scan.
                event @ (Event::WindowState { .. } | Event::AppHidden { .. }) => {
                    look.later.push(event);
                }
                _ => {}
            }
            return;
        }
        for effect in self.engine.handle(event) {
            self.carry_out(effect);
        }
    }

    fn carry_out(&mut self, effect: Effect) {
        // While switched off, UDSpace keeps track of everything and touches nothing.
        if !self.enabled && !matches!(effect, Effect::ReloadConfig | Effect::ShowMessage(_)) {
            return;
        }
        let worker_of = |window: &WindowId| {
            self.windows
                .get(window)
                .and_then(|pid| self.workers.get(pid))
        };
        match effect {
            Effect::SetFrame { window, frame } => {
                if let Some(worker) = worker_of(&window) {
                    worker.set_frame(window, frame);
                }
            }
            Effect::Hide(window) => {
                if let Some(worker) = worker_of(&window) {
                    worker.park(window, Arc::clone(&self.monitor_frames));
                }
            }
            Effect::Show(window) => {
                if let Some(worker) = worker_of(&window) {
                    worker.bring_back(window);
                }
            }
            Effect::ShowMessage(text) => {
                eprintln!("udspace: {text}");
                self.note("message", Some(text));
            }
            Effect::RegisterHotkeys(combos) => {
                let handle = Handle {
                    inbox: self.inbox.clone(),
                };
                hotkeys::register(combos, handle);
            }
            Effect::Focus(window) => {
                let ordered = worker_of(&window).map(|worker| worker.focus(window.clone()));
                if ordered.is_some() {
                    self.focus_gate.order(window, Instant::now());
                }
            }
            Effect::Close(window) => {
                if let Some(worker) = worker_of(&window) {
                    worker.close(window);
                }
            }
            Effect::ShowDesktop => {
                // The Finder shows the desktop: bringing it to the front leaves the fullscreen
                // of macOS. A window of its own that it focuses on the way is not followed.
                let finder = self
                    .apps
                    .iter()
                    .find(|(_, app)| app.id == FINDER)
                    .and_then(|(pid, _)| self.workers.get(pid));
                if let Some(finder) = finder {
                    self.focus_gate.order_desktop(Instant::now());
                    finder.bring_to_front();
                }
            }
            Effect::MovePointer {
                x,
                y,
                unless_within,
            } => pointer::move_to(x, y, unless_within),
            Effect::ReloadConfig => {
                let outcome = (self.read_config)();
                // The new config decides whether its own reload is announced.
                let panel_on = outcome
                    .as_ref()
                    .map_or(self.engine.config().show_message_panel, |config| {
                        config.show_message_panel
                    });
                self.announce(&Announcement::of_reload(&outcome), panel_on);
                self.reloaded(outcome);
            }
            Effect::WindowRulesApplied { changed } => {
                self.announce(
                    &Announcement::WindowRulesApplied(changed),
                    self.engine.config().show_message_panel,
                );
            }
        }
    }

    /// Takes the outcome of reading the config again.
    fn reloaded(&mut self, outcome: Result<Config, NotLoaded>) {
        match outcome {
            // The new config arrives as an event of its own, after the effects of the
            // command that asked for it.
            Ok(config) => {
                self.note("config", None);
                self.note("message", None);
                let _ = self
                    .inbox
                    .send(Message::Event(Event::ConfigChanged(Box::new(config))));
            }
            Err(problem) => {
                eprintln!("udspace: the config was not reloaded: {problem}");
                self.note(
                    "config",
                    Some(format!(
                        "The config was not reloaded: {problem}. Run `udspace \
                         --check-config` in a terminal to see why."
                    )),
                );
            }
        }
    }

    /// Shows the announcement in the message panel on the monitor that has focus, unless the
    /// config switched the panel off.
    fn announce(&self, announcement: &Announcement, panel_on: bool) {
        let Some(text) = announcement.to_show(panel_on) else {
            return;
        };
        let monitors = self.engine.monitors();
        let focused = monitors
            .showing(self.engine.focus().workspace())
            .or_else(|| monitors.main())
            .map(|monitor| monitor.visible)
            .or_else(|| self.monitors.first().map(|monitor| monitor.visible));
        if let Some(visible) = focused {
            panel::show(text, visible);
        }
    }

    /// Asks every worker to bring its parked windows back and answers when all have, and every
    /// subscriber was `told` that UDSpace ends, or when the caller stops waiting.
    fn bring_windows_back(&self, done: &Sender<()>, told: Receiver<()>) {
        let (finished, all) = mpsc::channel();
        for worker in self.workers.values() {
            worker.bring_all_back(finished.clone());
        }
        drop(finished);
        let done = done.clone();
        let count = self.workers.len();
        // Waiting happens on its own thread: a frozen application must not stop the manager.
        let _ = thread::Builder::new()
            .name("bring-back".to_owned())
            .spawn(move || {
                for _ in 0..count {
                    if all.recv().is_err() {
                        break;
                    }
                }
                // Every subscriber wrote its last line or is gone.
                while told.recv().is_ok() {}
                let _ = done.send(());
            });
    }

    /// Starts a worker for every application that started and forgets the ones that quit.
    fn sync_apps(&mut self) {
        let changes = apps::changes(&self.apps, &apps::running());
        for app in changes.quit {
            self.apps.remove(&app.pid);
            if let Some(worker) = self.workers.remove(&app.pid) {
                worker.stop();
            }
            if let Some(waiting) = self
                .first_look
                .as_mut()
                .and_then(|look| look.waiting_for.as_mut())
            {
                waiting.remove(&app.pid);
            }
            let closed: Vec<WindowId> = self
                .windows
                .iter()
                .filter(|(_, pid)| **pid == app.pid)
                .map(|(id, _)| id.clone())
                .collect();
            for id in closed {
                self.windows.remove(&id);
                self.tell(Event::WindowGone(id));
            }
            if !self.is_running(&app.id) {
                self.tell(Event::AppQuit { app_id: app.id });
            }
        }
        let mut started = BTreeSet::new();
        for app in changes.launched {
            if !self.is_running(&app.id) {
                self.tell(Event::AppLaunched {
                    app_id: app.id.clone(),
                });
            }
            let pid = app.pid;
            let inbox = self.inbox.clone();
            let worker = Worker::spawn(app.clone(), self.route, move |report| {
                let _ = inbox.send(Message::Report { pid, report });
            });
            // Without a worker the application is tried again at the next rescan.
            if let Some(worker) = worker {
                self.apps.insert(pid, app);
                self.workers.insert(pid, worker);
                started.insert(pid);
            }
        }
        // The applications running at the first look are the ones to wait for.
        if let Some(look) = &mut self.first_look
            && look.waiting_for.is_none()
        {
            look.waiting_for = Some(started);
        }
    }

    /// Whether any running copy of an application is known.
    fn is_running(&self, app_id: &str) -> bool {
        self.apps.values().any(|app| app.id == app_id)
    }

    fn apply(&mut self, pid: i32, report: Report) {
        // A report can arrive after its application quit; its windows are gone already.
        if !self.workers.contains_key(&pid) {
            return;
        }
        let event = match report {
            Report::Appeared(info) => {
                self.windows.insert(info.id.clone(), pid);
                Event::WindowAppeared(info)
            }
            Report::Gone(id) => {
                if self.windows.remove(&id).is_none() {
                    return;
                }
                Event::WindowGone(id)
            }
            Report::Moved { window, frame } => {
                self.notice_grab(&window);
                Event::WindowMoved { window, frame }
            }
            Report::Resized { window, frame } => {
                self.notice_grab(&window);
                Event::WindowResized { window, frame }
            }
            Report::State { window, state } => Event::WindowState { window, state },
            Report::AppHidden(hidden) => {
                if hidden && self.engine.config().automatically_unhide_macos_hidden_apps {
                    if let Some(worker) = self.workers.get(&pid) {
                        worker.unhide();
                    }
                    return;
                }
                let Some(app) = self.apps.get(&pid) else {
                    return;
                };
                Event::AppHidden {
                    app_id: app.id.clone(),
                    hidden,
                }
            }
            Report::Focused(window) => {
                self.system_focus = Some(window.clone());
                // Before the window manager has started, the first scan carries the focus.
                if self.first_look.is_some() {
                    return;
                }
                let from_finder = self.apps.get(&pid).is_some_and(|app| app.id == FINDER);
                let now = Instant::now();
                let passed = if from_finder {
                    self.focus_gate.report_from_desktop_app(window, now)
                } else {
                    self.focus_gate.report(window, now)
                };
                let Some(window) = passed else {
                    return;
                };
                Event::WindowFocused(window)
            }
            Report::Looked => {
                if let Some(waiting) = self
                    .first_look
                    .as_mut()
                    .and_then(|look| look.waiting_for.as_mut())
                {
                    waiting.remove(&pid);
                }
                return;
            }
        };
        self.tell(event);
    }
}
