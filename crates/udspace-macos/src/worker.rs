//! One thread per application: the only thread that asks that application anything.
//!
//! An application that is busy or frozen answers late or never. Because every question to it is
//! asked from its own thread, only that thread waits; everything else carries on.

use std::collections::BTreeMap;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use udspace_core::engine::{WindowInfo, WindowKind, WindowState};
use udspace_core::layout::Rect;
use udspace_core::tree::WindowId;

use crate::apps::AppInfo;
use crate::ax::{Element, Failure, Notice, Observer, Route};
use crate::classify::{Attributes, Class, classify};
use crate::fullscreen_search::{self, Probe};
use crate::known::Known;
use crate::orders::{Order, Orders, Sight};
use crate::park_gate::{self, ParkGate};
use crate::parking;

/// How long one question to an application may take.
const CALL_TIMEOUT_SECONDS: f32 = 1.0;
/// An application that just started, or a window that just opened, may not answer every
/// question yet. For this long after such a moment the worker looks again by itself.
const SETTLING: Duration = Duration::from_secs(5);
/// How often it looks while settling.
const SETTLING_STEP: Duration = Duration::from_millis(50);
/// How long macOS gets to take a window into or out of its fullscreen.
const FULLSCREEN_WAIT: Duration = Duration::from_secs(4);
/// How often it tries to listen to an application that still does not accept it after that.
const LISTEN_RETRY: Duration = Duration::from_secs(2);

/// A window that just opened may be missing from the list of its application for this long
/// without counting as closed.
const NEW_WINDOW_GRACE: Duration = Duration::from_millis(500);

/// How long an ignored window is left before it is asked about itself again.
const IGNORED_RECHECK: Duration = Duration::from_secs(5);

/// How long a window must be missing from the list of its application before it counts as
/// closed. The news that another desktop came into view must arrive within this time.
const MISSING_FOR: Duration = Duration::from_millis(700);

/// The announcement that a window opened. Without it the application is not listened to.
const CREATED: &str = "AXWindowCreated";
/// More announcements listened to on the application itself; they cover all of its windows.
/// An application that does not make one of them is still listened to.
const APPLICATION_NOTICES: [&str; 10] = [
    "AXWindowMoved",
    "AXWindowResized",
    "AXWindowMiniaturized",
    "AXWindowDeminiaturized",
    "AXApplicationHidden",
    "AXApplicationShown",
    "AXFocusedWindowChanged",
    "AXMainWindowChanged",
    "AXApplicationActivated",
    "AXApplicationDeactivated",
];
/// The announcement that a window closed, listened to on each window.
const DESTROYED: &str = "AXUIElementDestroyed";

/// How many element numbers of an application are tried when looking for its windows in the
/// fullscreen of macOS, and for how long at most.
const ELEMENT_NUMBERS: u64 = 1000;
const ELEMENT_SEARCH: Duration = Duration::from_millis(250);

/// What a worker found out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// A window exists that was not known before.
    Appeared(WindowInfo),
    /// A window no longer exists.
    Gone(WindowId),
    /// A window is somewhere else.
    Moved {
        /// The window.
        window: WindowId,
        /// Its frame now.
        frame: Rect,
    },
    /// A window has another size.
    Resized {
        /// The window.
        window: WindowId,
        /// Its frame now.
        frame: Rect,
    },
    /// A window has the keyboard focus of the system.
    Focused(WindowId),
    /// A window was minimized, put in the fullscreen of the system, or that was undone.
    State {
        /// The window.
        window: WindowId,
        /// What is true about it now.
        state: WindowState,
    },
    /// The application was hidden (`true`) or is shown again (`false`).
    AppHidden(bool),
    /// The worker looked for the windows of its application for the first time.
    Looked,
}

enum Request {
    Notice(Notice),
    Scan,
    /// Orders are waiting.
    Orders,
    /// Bring this window to the front with the keyboard focus.
    Focus(WindowId),
    /// Answer with what the application says about its windows, as JSON.
    Dump(Sender<String>),
    /// Press the close button of this window.
    Close(WindowId),
    /// Move this window, which is in the fullscreen of macOS, to the monitor with this area.
    MoveFullscreen(WindowId, Rect),
    /// Show the application again after the system hid it.
    Unhide,
    /// Another desktop came into view.
    DesktopChanged,
    /// The screen went out of use (`true`) or is in use again (`false`).
    Away(bool),
    /// The monitors changed; these are their frames now.
    Monitors(Arc<[Rect]>),
    /// Bring every parked window back, then answer.
    BringBack(Sender<()>),
    Stop,
}

/// The handle of a worker thread.
pub struct Worker {
    requests: Sender<Request>,
    scan_queued: Arc<AtomicBool>,
    orders: Arc<Orders>,
}

impl Worker {
    /// Starts the worker of an application. It looks for the windows right away and reports
    /// through `report`, which is called on the worker thread.
    ///
    /// Returns `None` when the system refuses to start another thread.
    pub fn spawn(
        app: AppInfo,
        route: &'static Route,
        report: impl Fn(Report) + Send + 'static,
    ) -> Option<Self> {
        let (requests, inbox) = mpsc::channel();
        let scan_queued = Arc::new(AtomicBool::new(false));
        let queued = Arc::clone(&scan_queued);
        let orders = Arc::new(Orders::default());
        let waiting = Arc::clone(&orders);
        let name = format!("app-{}", app.pid);
        thread::Builder::new()
            .name(name)
            .spawn(move || {
                State {
                    element: Element::application(app.pid),
                    known: Known::new(app.pid, MISSING_FOR),
                    observer: None,
                    app,
                    route,
                    report: Box::new(report),
                    settling_until: Instant::now() + SETTLING,
                    park_gate: ParkGate::default(),
                    orders: waiting,
                    parked: BTreeMap::new(),
                    reported_focus: None,
                    ignored: Vec::new(),
                    states: BTreeMap::new(),
                    app_hidden: false,
                    away: false,
                    monitors: Arc::from(Vec::new()),
                }
                .run(&inbox, &queued);
            })
            .ok()?;
        Some(Self {
            requests,
            scan_queued,
            orders,
        })
    }

    /// Passes on an announcement of the application.
    pub fn notice(&self, notice: Notice) {
        let _ = self.requests.send(Request::Notice(notice));
    }

    /// Asks the worker to compare what it knows with the windows that exist. Asking again
    /// before it got to it changes nothing, so a frozen application does not pile up work.
    pub fn scan(&self) {
        if !self.scan_queued.swap(true, Ordering::AcqRel) {
            let _ = self.requests.send(Request::Scan);
        }
    }

    fn wake_for_orders(&self, was_empty: bool) {
        if was_empty {
            let _ = self.requests.send(Request::Orders);
        }
    }

    /// Orders a frame for a window. A newer order for the same window replaces this one when
    /// the worker has not got to it yet.
    pub fn set_frame(&self, window: WindowId, frame: Rect) {
        self.wake_for_orders(self.orders.frame(window, frame));
    }

    /// Orders a window out of sight. `monitors` are the frames of all monitors.
    pub fn park(&self, window: WindowId, monitors: Arc<[Rect]>) {
        self.wake_for_orders(self.orders.park(window, monitors));
    }

    /// Orders a window back into sight.
    pub fn bring_back(&self, window: WindowId) {
        self.wake_for_orders(self.orders.bring_back(window));
    }

    /// Orders a window to the front with the keyboard focus.
    pub fn focus(&self, window: WindowId) {
        let _ = self.requests.send(Request::Focus(window));
    }

    /// Tells the worker that the monitors changed: parked windows are parked again where no
    /// monitor shows them.
    pub fn monitors_changed(&self, monitors: Arc<[Rect]>) {
        let _ = self.requests.send(Request::Monitors(monitors));
    }

    /// Tells the worker that the screen went out of use, or is in use again. In between the
    /// worker does not look at the windows and moves none; orders wait.
    pub fn away(&self, away: bool) {
        let _ = self.requests.send(Request::Away(away));
    }

    /// Tells the worker that another desktop came into view: windows that drop off the list
    /// of the application now are not closed.
    pub fn desktop_changed(&self) {
        let _ = self.requests.send(Request::DesktopChanged);
    }

    /// Orders the application shown again after the system hid it.
    pub fn unhide(&self) {
        let _ = self.requests.send(Request::Unhide);
    }

    /// Orders a window in the fullscreen of macOS to the monitor with this area for windows.
    pub fn move_fullscreen(&self, window: WindowId, to: Rect) {
        let _ = self.requests.send(Request::MoveFullscreen(window, to));
    }

    /// Orders a window closed, the way its close button does.
    pub fn close(&self, window: WindowId) {
        let _ = self.requests.send(Request::Close(window));
    }

    /// Asks the worker what its application says about each of its windows. It answers on
    /// `answer` with JSON.
    pub fn dump(&self, answer: Sender<String>) {
        let _ = self.requests.send(Request::Dump(answer));
    }

    /// Asks the worker to bring every parked window back. It answers on `done`.
    pub fn bring_all_back(&self, done: Sender<()>) {
        let _ = self.requests.send(Request::BringBack(done));
    }

    /// Ends the worker once it finished what it is doing.
    pub fn stop(&self) {
        let _ = self.requests.send(Request::Stop);
    }
}

struct State {
    app: AppInfo,
    element: Element,
    known: Known<Element>,
    /// Present once the application accepted being listened to.
    observer: Option<Observer>,
    route: &'static Route,
    report: Box<dyn Fn(Report) + Send>,
    /// Until when the worker looks again by itself.
    settling_until: Instant,
    /// When parked windows that came back into sight are parked again.
    park_gate: ParkGate,
    orders: Arc<Orders>,
    /// The windows that are parked, each with the frame it returns to.
    parked: BTreeMap<WindowId, Rect>,
    /// The focused window as last reported, while the application is in front.
    reported_focus: Option<WindowId>,
    /// Elements that are left alone, each with the time it is asked about itself again.
    ignored: Vec<(Element, Instant)>,
    /// The windows the system minimized or put in its own fullscreen.
    states: BTreeMap<WindowId, WindowState>,
    /// Whether the system has hidden the application, as last reported.
    app_hidden: bool,
    /// The screen is not in use: nothing is looked at and nothing is moved.
    away: bool,
    /// The frames of the monitors, as last told.
    monitors: Arc<[Rect]>,
}

impl State {
    fn run(mut self, inbox: &Receiver<Request>, scan_queued: &AtomicBool) {
        let work = panic::catch_unwind(AssertUnwindSafe(|| self.work(inbox, scan_queued)));
        if work.is_err() {
            // A fault in UDSpace must not leave windows out of sight. UDSpace ends after it:
            // see `app`.
            self.bring_all_back();
        }
    }

    fn work(&mut self, inbox: &Receiver<Request>, scan_queued: &AtomicBool) {
        self.element.set_timeout(CALL_TIMEOUT_SECONDS);
        self.listen();
        self.scan();
        self.find_fullscreen_elsewhere();
        self.check_states();
        (self.report)(Report::Looked);
        loop {
            if self.owed_look().is_some_and(|at| at <= Instant::now()) {
                self.keep_parked();
                continue;
            }
            let request = match self.wait() {
                Some(wait) => inbox.recv_timeout(wait),
                None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match request {
                Ok(Request::Away(true)) => {
                    self.away = true;
                    // Windows that drop off the list of the application from now on are
                    // not closed, like those of a desktop that went out of view.
                    self.known.desktop_changed(Instant::now());
                }
                Ok(Request::Away(false)) => {
                    self.away = false;
                    // The announcement of a window closed in the meantime was not heard.
                    self.forget_destroyed();
                    self.listen();
                    self.scan();
                    self.check_states();
                    self.carry_out_orders();
                }
                Ok(Request::Scan) if self.away => scan_queued.store(false, Ordering::Release),
                // While the screen is not in use, what applications say about their windows
                // is not about the user, and orders wait.
                Ok(
                    Request::Notice(_)
                    | Request::Orders
                    | Request::Focus(_)
                    | Request::Monitors(_)
                    | Request::DesktopChanged
                    | Request::MoveFullscreen(..),
                )
                | Err(RecvTimeoutError::Timeout)
                    if self.away => {}
                Ok(Request::Notice(notice)) => self.notice(&notice),
                Ok(Request::Scan) => {
                    scan_queued.store(false, Ordering::Release);
                    self.scan();
                    // An announcement can be missed; this look is the safety net.
                    self.check_states();
                    // Orders an application was too busy for are asked again.
                    self.carry_out_orders();
                }
                Ok(Request::Monitors(monitors)) => {
                    // Orders that came with the change are carried out first.
                    self.carry_out_orders();
                    self.park_again(&monitors);
                }
                Ok(Request::DesktopChanged) => {
                    self.known.desktop_changed(Instant::now());
                    self.scan();
                    self.keep_parked();
                    // macOS may move the windows a moment after the desktop changed.
                    if !self.parked.is_empty() {
                        self.look_again_soon();
                    }
                }
                Ok(Request::Unhide) => {
                    let _ = self.element.set_flag("AXHidden", false);
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.listen();
                    self.scan();
                    self.keep_parked();
                }
                Ok(Request::Orders) => self.carry_out_orders(),
                Ok(Request::Close(window)) => self.close(&window),
                Ok(Request::MoveFullscreen(window, to)) => self.move_fullscreen(&window, to),
                Ok(Request::Dump(answer)) => {
                    let _ = answer.send(self.dump());
                }
                Ok(Request::Focus(window)) => {
                    // A window that is still parked must be back before it is raised.
                    self.carry_out_orders();
                    self.focus(&window);
                }
                Ok(Request::BringBack(done)) => {
                    // Orders that are still waiting may park more windows: they come first.
                    self.carry_out_orders();
                    self.bring_all_back();
                    let _ = done.send(());
                }
                Ok(Request::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// When a look at the parked windows that was asked for during the pause is owed.
    fn owed_look(&self) -> Option<Instant> {
        if self.away {
            None
        } else {
            self.park_gate.deadline()
        }
    }

    /// How long to wait for the next request, or `None` for as long as it takes.
    fn wait(&self) -> Option<Duration> {
        let now = Instant::now();
        let owed = self.owed_look().map(|at| at.saturating_duration_since(now));
        let wait = if now < self.settling_until {
            Some(SETTLING_STEP)
        } else if self.observer.is_none() {
            Some(LISTEN_RETRY)
        } else {
            None
        };
        match (wait, owed) {
            (Some(wait), Some(owed)) => Some(wait.min(owed)),
            (wait, owed) => wait.or(owed),
        }
    }

    /// Does everything that was ordered since the last time.
    fn carry_out_orders(&mut self) {
        let orders = self.orders.take();
        if orders.is_empty() {
            return;
        }
        // Applications that an assistive tool switched to this mode animate every move.
        let animated = self.element.flag("AXEnhancedUserInterface") == Ok(true);
        if animated {
            let _ = self.element.set_flag("AXEnhancedUserInterface", false);
        }
        for (id, order) in orders {
            // An application that is busy is asked again at the next scan; a newer order for
            // the window, if one came meanwhile, wins.
            if self.carry_out(&id, &order) == Err(Failure::NoAnswer) {
                self.orders.retry(id, order);
            }
        }
        if animated {
            let _ = self.element.set_flag("AXEnhancedUserInterface", true);
        }
    }

    /// Carries out the order for one window. Fails when the window could not be moved.
    fn carry_out(&mut self, id: &WindowId, order: &Order) -> Result<(), Failure> {
        let Some(window) = self.known.handle_of(id).cloned() else {
            return Ok(());
        };
        match &order.sight {
            Some(Sight::Out(monitors)) => {
                if let Some(back_to) = self.parked.get_mut(id) {
                    // Parked already: only where it returns to can change.
                    *back_to = order.frame.unwrap_or(*back_to);
                    return Ok(());
                }
                let now = window.frame()?;
                self.monitors = Arc::clone(monitors);
                let (x, y) = parking::spot(monitors, now);
                window.set_position(x, y)?;
                self.parked.insert(id.clone(), order.frame.unwrap_or(now));
            }
            Some(Sight::Back) => {
                // Still parked until it is back: a window that did not move is not forgotten.
                if let Some(frame) = order.frame.or_else(|| self.parked.get(id).copied()) {
                    self.put(id, &window, parking::on_a_monitor(&self.monitors, frame))?;
                }
                self.parked.remove(id);
            }
            None => {
                let Some(frame) = order.frame else {
                    return Ok(());
                };
                if let Some(back_to) = self.parked.get_mut(id) {
                    *back_to = frame;
                } else {
                    self.put(id, &window, frame)?;
                }
            }
        }
        Ok(())
    }

    /// Gives a window a frame and reports the frame it really took, when that is another one.
    /// Fails when the window could not be moved; a size it does not take is not a failure.
    fn put(&self, id: &WindowId, window: &Element, frame: Rect) -> Result<(), Failure> {
        // The size first, so that the window fits where it goes; then the position; then the
        // size again, because moving to another monitor can change what sizes are allowed.
        let _ = window.set_size(frame.width, frame.height);
        window.set_position(frame.x, frame.y)?;
        let _ = window.set_size(frame.width, frame.height);
        if let Ok(actual) = window.frame()
            && actual != frame
        {
            (self.report)(Report::Resized {
                window: id.clone(),
                frame: actual,
            });
        }
        Ok(())
    }

    /// Brings every parked window back to where it was.
    fn bring_all_back(&mut self) {
        for (id, frame) in std::mem::take(&mut self.parked) {
            if let Some(window) = self.known.handle_of(&id).cloned() {
                let _ = self.put(&id, &window, parking::on_a_monitor(&self.monitors, frame));
            }
        }
    }

    /// Parks every parked window again, for monitors that changed: the spot it was at may
    /// show on a monitor now.
    fn park_again(&mut self, monitors: &Arc<[Rect]>) {
        self.monitors = Arc::clone(monitors);
        for (id, back_to) in &self.parked {
            if let Some(window) = self.known.handle_of(id) {
                // The monitor the window returns to decides where it is parked.
                let (x, y) = parking::spot(monitors, parking::on_a_monitor(monitors, *back_to));
                let _ = window.set_position(x, y);
            }
        }
    }

    /// Parks the parked windows again that are in sight. macOS moves the windows of an
    /// application back onto the screen when a window of it in the fullscreen of the system
    /// comes to the front.
    fn keep_parked(&mut self) {
        let now = Instant::now();
        // macOS may refuse the spot; asking again at once would never end. A look during the
        // pause is made when it is over: see `ParkGate`.
        if !self.park_gate.ask(now) {
            return;
        }
        let parked: Vec<(WindowId, Rect, Element)> = self
            .parked
            .iter()
            .filter_map(|(id, back_to)| {
                let window = self.known.handle_of(id)?;
                Some((id.clone(), *back_to, window.clone()))
            })
            .collect();
        for (id, back_to, window) in &parked {
            // The state is asked now, not taken from what was last seen: the window may just
            // have left the fullscreen of the system or come back from the Dock, and the notice
            // that brought us here comes before any other look. A change is reported once.
            let state = self.check_state(id, window);
            let Ok(frame) = window.frame() else {
                continue;
            };
            let out_of_sight = parking::is_out_of_sight(&self.monitors, frame);
            if !park_gate::must_park_again(state, out_of_sight) {
                continue;
            }
            // The monitor the window returns to decides where it is parked.
            let home = parking::on_a_monitor(&self.monitors, *back_to);
            let (x, y) = parking::spot(&self.monitors, home);
            let _ = window.set_position(x, y);
            self.park_gate.parked(now);
        }
    }

    /// Starts listening to the application, when that has not worked yet.
    fn listen(&mut self) {
        if self.observer.is_some() {
            return;
        }
        let Ok(observer) = Observer::new(self.app.pid, self.route) else {
            return;
        };
        if observer.watch(&self.element, CREATED).is_ok() {
            for name in APPLICATION_NOTICES {
                let _ = observer.watch(&self.element, name);
            }
            for (_, window) in self.known.iter() {
                let _ = observer.watch(window, DESTROYED);
            }
            self.observer = Some(observer);
        }
    }

    /// Compares the known windows with the ones the application has now.
    fn scan(&mut self) {
        // No answer means nothing is known; keep what was known before.
        let Ok(windows) = self.element.windows() else {
            return;
        };
        self.ignored
            .retain(|(ignored, _)| windows.contains(ignored));
        for window in &windows {
            if self.known.id_of(window).is_none() {
                self.admit(window);
            }
        }
        // An application can close a window and keep it for later. Such a window still
        // answers, so the list of the application decides: a window that is not on it is
        // closed. It is remembered until it is destroyed, in case it is shown again.
        // A window in the fullscreen of macOS is on a desktop of its own, listed only while
        // that desktop is shown: being missing says nothing about it.
        let in_fullscreen: Vec<Element> = self
            .states
            .iter()
            .filter(|(_, state)| **state == WindowState::NativeFullscreen)
            .filter_map(|(id, _)| self.known.handle_of(id).cloned())
            .collect();
        let closed = self
            .known
            .put_away_where(Instant::now(), NEW_WINDOW_GRACE, |window| {
                !windows.contains(window) && !in_fullscreen.contains(window)
            });
        // Whether a missing window is closed is decided a moment later: look again then.
        if self.known.has_unexplained_missing() {
            self.look_again_soon();
        }
        for id in closed {
            self.parked.remove(&id);
            (self.report)(Report::Gone(id));
        }
        self.known
            .forget_put_away_where(|window| window.string("AXRole") == Err(Failure::Gone));
        self.report_focus(false);
    }

    /// Reports the windows in the fullscreen of macOS that are on a desktop not shown now. The
    /// list of windows of an application leaves them out, so its elements are tried by number.
    /// Other windows found this way are left alone: they are on another desktop. On a macOS
    /// that cannot make elements by number this does nothing, and the search never takes
    /// longer than its budget, so starting is as before when nothing is found.
    fn find_fullscreen_elsewhere(&mut self) {
        if !Element::can_find_by_number() {
            return;
        }
        let pid = self.app.pid;
        let known = &self.known;
        let started = Instant::now();
        let found = fullscreen_search::search(
            ELEMENT_NUMBERS,
            ELEMENT_SEARCH,
            || started.elapsed(),
            |number, left| {
                let Some(element) = Element::by_number(pid, number) else {
                    return Probe::Nothing;
                };
                if known.id_of(&element).is_some() {
                    return Probe::Other;
                }
                // No question may wait past the end of the budget.
                let deadline = Instant::now() + left;
                let wait = || {
                    deadline
                        .saturating_duration_since(Instant::now())
                        .as_secs_f32()
                        .max(0.001)
                };
                element.set_timeout(wait());
                match element.string("AXRole") {
                    Ok(role) if role == "AXWindow" => {}
                    Err(Failure::NoAnswer) => return Probe::NoAnswer,
                    _ => return Probe::Nothing,
                }
                element.set_timeout(wait());
                match element.flag("AXFullScreen") {
                    Ok(true) => Probe::Fullscreen(element),
                    Err(Failure::NoAnswer) => Probe::NoAnswer,
                    _ => Probe::Other,
                }
            },
        );
        for element in found {
            // From here on the window is asked like every other one.
            element.set_timeout(CALL_TIMEOUT_SECONDS);
            self.admit(&element);
        }
    }

    /// Reports as gone every known window that does not exist any more.
    fn forget_destroyed(&mut self) {
        let destroyed: Vec<Element> = self
            .known
            .iter()
            .filter(|(_, window)| window.string("AXRole") == Err(Failure::Gone))
            .map(|(_, window)| window.clone())
            .collect();
        for window in destroyed {
            if let Some(id) = self.known.forget(&window) {
                self.parked.remove(&id);
                (self.report)(Report::Gone(id));
            }
        }
    }

    /// Reports the focused window when this application is in front. `again` reports it also
    /// when it was reported before.
    fn report_focus(&mut self, again: bool) {
        if self.element.flag("AXFrontmost") != Ok(true) {
            self.reported_focus = None;
            return;
        }
        let focused = self
            .element
            .element("AXFocusedWindow")
            .ok()
            .and_then(|window| self.known.id_of(&window).cloned());
        let Some(focused) = focused else {
            return;
        };
        if again || self.reported_focus.as_ref() != Some(&focused) {
            self.reported_focus = Some(focused.clone());
            (self.report)(Report::Focused(focused));
        }
    }

    /// Reports a window that was minimized or put in the fullscreen of the system, or for
    /// which that was undone. Returns what is true about it now.
    fn check_state(&mut self, id: &WindowId, window: &Element) -> WindowState {
        let state = if window.flag("AXMinimized") == Ok(true) {
            WindowState::Minimized
        } else if window.flag("AXFullScreen") == Ok(true) {
            WindowState::NativeFullscreen
        } else {
            WindowState::Normal
        };
        let before = self.states.get(id).copied().unwrap_or_default();
        if state != before {
            if state == WindowState::Normal {
                self.states.remove(id);
            } else {
                self.states.insert(id.clone(), state);
            }
            (self.report)(Report::State {
                window: id.clone(),
                state,
            });
        }
        state
    }

    /// Looks at every window and at the application itself for what the system did to them.
    fn check_states(&mut self) {
        let windows: Vec<(WindowId, Element)> = self
            .known
            .iter()
            .map(|(id, window)| (id.clone(), window.clone()))
            .collect();
        for (id, window) in &windows {
            self.check_state(id, window);
        }
        self.states
            .retain(|id, _| windows.iter().any(|(known, _)| known == id));
        self.check_hidden();
    }

    /// Reports when the system hid the application or shows it again.
    fn check_hidden(&mut self) {
        let hidden = self.element.flag("AXHidden") == Ok(true);
        if hidden != self.app_hidden {
            self.app_hidden = hidden;
            (self.report)(Report::AppHidden(hidden));
        }
    }

    /// Moves a window in the fullscreen of macOS to another monitor. macOS keeps such a window
    /// on the monitor where it entered fullscreen, so it is taken out, moved and put back.
    /// Nothing is reported in between: for the layout the window never left fullscreen.
    fn move_fullscreen(&mut self, id: &WindowId, to: Rect) {
        let Some(window) = self.known.handle_of(id).cloned() else {
            return;
        };
        if window.flag("AXFullScreen") != Ok(true) {
            return;
        }
        // On that monitor already: nothing to do.
        if window.frame().is_ok_and(|frame| centre_is_in(frame, to)) {
            return;
        }
        if window.set_flag("AXFullScreen", false).is_err()
            || !settles(&window, false, FULLSCREEN_WAIT)
        {
            eprintln!("udspace: {id} did not leave fullscreen to move to another monitor");
            return;
        }
        if let Ok(frame) = window.frame() {
            let _ = window.set_size(frame.width.min(to.width), frame.height.min(to.height));
        }
        let _ = window.set_position(to.x, to.y);
        if window.set_flag("AXFullScreen", true).is_err()
            || !settles(&window, true, FULLSCREEN_WAIT)
        {
            eprintln!("udspace: {id} did not enter fullscreen again on the other monitor");
        }
        // What macOS announced meanwhile is told now, with the state the window ended in.
        self.check_state(id, &window);
    }

    /// Presses the close button of a window, so the application may ask about unsaved work.
    fn close(&self, id: &WindowId) {
        let Some(window) = self.known.handle_of(id) else {
            return;
        };
        match window.element("AXCloseButton") {
            Ok(button) => {
                if let Err(failure) = button.perform("AXPress") {
                    eprintln!(
                        "udspace: {} did not close its window: {failure:?}",
                        self.app.name
                    );
                }
            }
            Err(_) => eprintln!(
                "udspace: a window of {} has no close button and cannot be closed",
                self.app.name
            ),
        }
    }

    /// Brings a window to the front and gives it the keyboard focus.
    fn focus(&mut self, id: &WindowId) {
        let Some(window) = self.known.handle_of(id) else {
            return;
        };
        // The application first, so that the window is raised above those of other
        // applications too.
        let _ = self.element.set_flag("AXFrontmost", true);
        let _ = window.set_flag("AXMain", true);
        let _ = window.perform("AXRaise");
    }

    /// Reports a window that was not known, when it really is a window.
    fn admit(&mut self, window: &Element) {
        if self.known.id_of(window).is_some() {
            return;
        }
        let now = Instant::now();
        // An ignored window is asked again from time to time: applications sometimes describe
        // a window fully only after showing it.
        if let Some(place) = self
            .ignored
            .iter()
            .position(|(ignored, _)| ignored == window)
        {
            if now < self.ignored[place].1 {
                return;
            }
            self.ignored.swap_remove(place);
        }
        let (attributes, frame) = match self.attributes(window) {
            Ok(read) => read,
            // Gone again already.
            Err(Failure::Gone) => return,
            // A window that cannot say what or where it is yet is asked again shortly.
            Err(_) => return self.look_again_soon(),
        };
        let kind = match classify(&attributes) {
            Class::Tile => WindowKind::Normal,
            Class::Float => WindowKind::Dialog,
            Class::Ignore => {
                self.ignored.push((window.clone(), now + IGNORED_RECHECK));
                return;
            }
        };
        let title = attributes.title;
        let Some(id) = self.known.show(window.clone(), Instant::now()) else {
            return;
        };
        if let Some(observer) = &self.observer {
            let _ = observer.watch(window, DESTROYED);
        }
        (self.report)(Report::Appeared(WindowInfo {
            id: id.clone(),
            app_id: self.app.id.clone(),
            app_name: self.app.name.clone(),
            title,
            frame,
            kind,
        }));
        // A window can be found minimized or in fullscreen already.
        self.check_state(&id, window);
    }

    /// Reads what the application says about a window.
    fn attributes(&self, window: &Element) -> Result<(Attributes, Rect), Failure> {
        let role = window.string("AXRole")?;
        let frame = window.frame()?;
        let attributes = Attributes {
            app_id: self.app.id.clone(),
            role,
            subrole: window.string("AXSubrole").unwrap_or_default(),
            title: window.string("AXTitle").unwrap_or_default(),
            modal: window.flag("AXModal") == Ok(true),
            close_button: window.has("AXCloseButton"),
            fullscreen_button: window.has("AXFullScreenButton"),
            minimize_button: window.has("AXMinimizeButton"),
            zoom_button: window.has("AXZoomButton"),
            resizable: window.can_set("AXSize"),
            movable: window.can_set("AXPosition"),
            width: frame.width,
            height: frame.height,
            no_dock_icon: self.app.no_dock_icon,
        };
        Ok((attributes, frame))
    }

    /// What the application says about each of its windows and how UDSpace treats it, as JSON.
    fn dump(&self) -> String {
        let windows: Vec<serde_json::Value> = self
            .element
            .windows()
            .unwrap_or_default()
            .iter()
            .filter_map(|window| {
                let (attributes, _) = self.attributes(window).ok()?;
                Some(serde_json::json!({
                    "id": self.known.id_of(window).map(WindowId::as_str),
                    "class": classify(&attributes),
                    "attributes": attributes,
                }))
            })
            .collect();
        serde_json::to_string_pretty(&windows).unwrap_or_default()
    }

    /// Makes the worker scan again by itself for a while.
    fn look_again_soon(&mut self) {
        self.settling_until = Instant::now() + SETTLING;
    }

    fn notice(&mut self, notice: &Notice) {
        let window = &notice.element;
        match notice.name.as_str() {
            DESTROYED => {
                if let Some(id) = self.known.forget(window) {
                    self.parked.remove(&id);
                    (self.report)(Report::Gone(id));
                }
            }
            CREATED => self.admit(window),
            // Focus moves when a window opens or closes, also when the application says
            // nothing else about it.
            "AXFocusedWindowChanged" | "AXMainWindowChanged" => {
                self.admit(window);
                self.scan();
                self.report_focus(true);
            }
            "AXApplicationActivated" | "AXApplicationDeactivated" => {
                self.scan();
                self.report_focus(true);
                self.keep_parked();
            }
            name @ ("AXWindowMoved" | "AXWindowResized") => {
                let Some(id) = self.known.id_of(window).cloned() else {
                    self.admit(window);
                    return;
                };
                // Where a parked window is says nothing to the layout. It is moved by UDSpace
                // itself, or by macOS, which is then undone.
                if self.parked.contains_key(&id) {
                    self.keep_parked();
                    return;
                }
                // Entering and leaving the fullscreen of the system resizes the window; the
                // layout must hear about the state first and not about the size.
                if self.check_state(&id, window) != WindowState::Normal {
                    return;
                }
                let Ok(frame) = window.frame() else {
                    return;
                };
                (self.report)(if name == "AXWindowMoved" {
                    Report::Moved { window: id, frame }
                } else {
                    Report::Resized { window: id, frame }
                });
            }
            "AXWindowMiniaturized" | "AXWindowDeminiaturized" => {
                if let Some(id) = self.known.id_of(window).cloned() {
                    self.check_state(&id, window);
                }
            }
            "AXApplicationHidden" | "AXApplicationShown" => self.check_hidden(),
            _ => {}
        }
    }
}

/// Waits until a window is in the fullscreen of macOS, or out of it, and has stopped changing
/// its frame. Returns whether that happened in time.
fn settles(window: &Element, fullscreen: bool, wait: Duration) -> bool {
    const STEP: Duration = Duration::from_millis(100);
    let until = Instant::now() + wait;
    let mut before = None;
    while Instant::now() < until {
        std::thread::sleep(STEP);
        let frame = window.frame().ok();
        if window.flag("AXFullScreen") == Ok(fullscreen) && frame.is_some() && frame == before {
            return true;
        }
        before = frame;
    }
    false
}

/// Whether the centre of a frame is inside an area.
fn centre_is_in(frame: Rect, area: Rect) -> bool {
    let x = frame.x.saturating_add(frame.width / 2);
    let y = frame.y.saturating_add(frame.height / 2);
    x >= area.x && x < area.right() && y >= area.y && y < area.bottom()
}
