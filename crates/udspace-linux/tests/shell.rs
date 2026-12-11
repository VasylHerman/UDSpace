//! A recorded session of the shell extension, replayed against the backend, and either side
//! ending and starting again.
//!
//! A stand-in plays the part of the extension: [`FakeShell`] keeps what the shell would show,
//! changes it the way the extension carries out messages, and, when the connection ends, shows
//! every window it hid, as the extension does. After each session the windows the shell shows
//! must be the ones the core says are visible, where the core put them.

use std::collections::VecDeque;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::io::{BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::Value;
use udspace_core::config::Config;
use udspace_core::ipc::Answer;
use udspace_linux::protocol::{
    FromShell, MenuAction, PROTOCOL, ShellMonitor, ShellWindow, State, ToShell,
};
use udspace_linux::server::{self, Input, Listening};
use udspace_linux::session::{Output, Session};
use udspace_linux::translate;

/// The config the recorded session is replayed with.
const CONFIG: &str = "
[mode.main.binding]
alt-1 = 'workspace 1'
alt-3 = 'workspace 3'
alt-shift-3 = 'move-node-to-workspace 3'
";

/// Recorded from the extension on GNOME Shell 46 in a session with two monitors, with a test
/// application on Wayland (Notes) and one on X11 (Sketch). Each opens a dialog, a popup menu
/// and a utility window and closes them, is maximized, in full screen and normal again, and
/// is resized. Notes ends minimized; Sketch ends with its utility window open. Then the second
/// monitor is turned off. UDSpace was not running: the frames are the ones the shell chose.
const RECORDED: &str = include_str!("sessions/two-monitors.jsonl");

/// The window of Notes, the test application on Wayland.
const NOTES: &str = "2700537403";
/// The window of Sketch, the test application on X11.
const SKETCH: &str = "2700537404";
/// The utility window Sketch leaves open.
const COLOURS: &str = "2700537411";

/// How long anything over a socket may take.
const PATIENCE: Duration = Duration::from_secs(5);

fn config() -> Config {
    Config::parse(CONFIG).expect("the config of the test is valid")
}

fn session() -> Session {
    Session::new(config(), Box::new(|| Ok(config())))
}

fn recorded() -> Vec<FromShell> {
    RECORDED
        .lines()
        .map(|line| FromShell::decode(line).expect("a line of the recording is a message"))
        .collect()
}

/// A window as the shell has it.
#[derive(Debug, Clone)]
struct FakeWindow {
    window: ShellWindow,
    /// Minimized by the extension because its workspace is not shown.
    hidden: bool,
}

/// What the shell shows, as the extension would keep it.
#[derive(Debug, Clone, Default)]
struct FakeShell {
    monitors: Vec<ShellMonitor>,
    windows: BTreeMap<String, FakeWindow>,
    focused: Option<String>,
    keys: Vec<String>,
    messages: Vec<String>,
    refused: Option<String>,
    /// The text of the top-bar icon, with `⏸ ` before it while paused.
    status: String,
}

impl FakeShell {
    /// What the extension reports is what is true in the shell.
    fn sent(&mut self, message: &FromShell) {
        match message {
            FromShell::Hello { .. }
            | FromShell::KeyPressed { .. }
            | FromShell::WindowGrabbed { .. }
            | FromShell::PointerRested { .. }
            | FromShell::MenuOpened {}
            | FromShell::MenuChosen { .. } => {}
            FromShell::Snapshot {
                monitors,
                windows,
                focused,
            } => {
                self.monitors.clone_from(monitors);
                self.windows = windows
                    .iter()
                    .map(|window| {
                        let hidden = self
                            .windows
                            .get(&window.id)
                            .is_some_and(|known| known.hidden);
                        (
                            window.id.clone(),
                            FakeWindow {
                                window: window.clone(),
                                hidden,
                            },
                        )
                    })
                    .collect();
                self.focused.clone_from(focused);
            }
            FromShell::WindowOpened { window } => {
                self.windows.insert(
                    window.id.clone(),
                    FakeWindow {
                        window: window.clone(),
                        hidden: false,
                    },
                );
            }
            FromShell::WindowChanged { window } => {
                if let Some(known) = self.windows.get_mut(&window.id) {
                    known.window = ShellWindow {
                        frame: known.window.frame,
                        state: known.window.state,
                        ..window.clone()
                    };
                }
            }
            FromShell::WindowClosed { window } => {
                self.windows.remove(window);
            }
            FromShell::WindowFrame { window, frame }
            | FromShell::WindowReleased { window, frame, .. } => {
                if let Some(known) = self.windows.get_mut(window) {
                    known.window.frame = *frame;
                }
            }
            FromShell::WindowState { window, state } => {
                if let Some(known) = self.windows.get_mut(window) {
                    known.window.state = *state;
                }
            }
            FromShell::WindowFocused { window } => self.focused = Some(window.clone()),
            FromShell::MonitorsChanged { monitors } => self.monitors.clone_from(monitors),
        }
    }

    /// Carries out a message and returns what the extension reports about it.
    fn received(&mut self, message: &ToShell) -> Vec<FromShell> {
        match message {
            ToShell::SetFrame { window, frame } => {
                if let Some(known) = self.windows.get_mut(window) {
                    known.window.frame = *frame;
                    return vec![FromShell::WindowFrame {
                        window: window.clone(),
                        frame: *frame,
                    }];
                }
            }
            ToShell::Focus { window } => {
                if self.windows.contains_key(window) {
                    self.focused = Some(window.clone());
                }
            }
            ToShell::Orders { orders } => return self.batch(orders),
            ToShell::Hide { window } | ToShell::Show { window } => {
                let hide = matches!(message, ToShell::Hide { .. });
                if let Some(known) = self.windows.get_mut(window) {
                    known.hidden = hide;
                }
                // Minimizing the window with focus makes GNOME give focus to the topmost window
                // of its workspace, on any monitor.
                if hide && self.focused.as_ref() == Some(window) {
                    self.focused = self
                        .windows
                        .values()
                        .rev()
                        .find(|other| {
                            other.window.id != *window
                                && !other.hidden
                                && other.window.state != State::Minimized
                        })
                        .map(|other| other.window.id.clone());
                }
            }
            ToShell::Close { window } => {
                if self.windows.remove(window).is_some() {
                    return vec![FromShell::WindowClosed {
                        window: window.clone(),
                    }];
                }
            }
            ToShell::BindKeys { keys } => self.keys.clone_from(keys),
            ToShell::Message { text } => self.messages.push(text.clone()),
            ToShell::Refuse { reason } => self.refused = Some(reason.clone()),
            ToShell::Status { text, paused, .. } => {
                self.status = if *paused {
                    format!("⏸ {text}")
                } else {
                    text.clone()
                };
            }
            ToShell::Hello { .. }
            | ToShell::OpenFile { .. }
            | ToShell::OpenUrl { .. }
            | ToShell::SendSnapshot {}
            | ToShell::FollowPointer { .. }
            | ToShell::MovePointer { .. }
            | ToShell::MoveFullscreen { .. } => {}
        }
        Vec::new()
    }

    /// Carries out the orders of one step as the extension does: frames and shows, then the
    /// focus asked for, then the hides, with focus reports held back. When the window with focus
    /// is hidden and no focus was asked for, focus is taken away first. Afterwards the focus is
    /// reported only when the batch did not cause it.
    fn batch(&mut self, orders: &[ToShell]) -> Vec<FromShell> {
        let rank = |order: &ToShell| match order {
            ToShell::SetFrame { .. } => 0,
            ToShell::Show { .. } => 1,
            ToShell::Focus { .. } => 3,
            ToShell::Hide { .. } => 4,
            _ => 2,
        };
        let mut sequence: Vec<&ToShell> = orders.iter().collect();
        sequence.sort_by_key(|order| rank(order));
        let asked = orders
            .iter()
            .filter_map(|order| match order {
                ToShell::Focus { window } => Some(window.clone()),
                _ => None,
            })
            .next_back();
        let before = self.focused.clone();
        let mut hid_focused = false;
        let mut reports = Vec::new();
        for order in sequence {
            if let ToShell::Hide { window } = order {
                if asked.is_none() && self.focused.as_ref() == Some(window) {
                    self.focused = None;
                }
                hid_focused |= self.focused.as_ref() == Some(window);
            }
            reports.extend(self.received(order));
        }
        let now = self.focused.clone();
        if now != asked && now.is_some() {
            if !hid_focused && now != before {
                reports.push(FromShell::WindowFocused {
                    window: now.unwrap_or_default(),
                });
            } else if hid_focused && asked.is_none() {
                self.focused = None;
            }
        }
        reports
    }

    /// What the extension does when the connection ends: it shows every window it hid and
    /// gives back every key.
    fn disconnected(&mut self) {
        for window in self.windows.values_mut() {
            window.hidden = false;
        }
        self.keys.clear();
    }

    fn snapshot(&self) -> FromShell {
        FromShell::Snapshot {
            monitors: self.monitors.clone(),
            windows: self
                .windows
                .values()
                .map(|window| window.window.clone())
                .collect(),
            focused: self.focused.clone(),
        }
    }

    fn open(&mut self, id: &str, app_id: &str) {
        let mut window = self
            .windows
            .values()
            .next()
            .expect("a window to copy")
            .window
            .clone();
        id.clone_into(&mut window.id);
        window.app_id = Some(app_id.to_owned());
        "normal".clone_into(&mut window.kind);
        window.transient_for = None;
        window.state = State::Normal;
        self.sent(&FromShell::WindowOpened { window });
    }
}

/// What is wrong between what the core says (the answer of `list-windows --json`) and what
/// the shell shows. Empty when they agree.
fn disagreements(listed: &str, shell: &FakeShell) -> Vec<String> {
    let listed: Vec<Value> = serde_json::from_str(listed).expect("list-windows --json is JSON");
    let mut problems = Vec::new();
    let managed: BTreeSet<&str> = shell
        .windows
        .values()
        .filter(|window| translate::classify(&window.window).is_some())
        .map(|window| window.window.id.as_str())
        .collect();
    let known: BTreeSet<&str> = listed
        .iter()
        .filter_map(|window| window["id"].as_str())
        .collect();
    if managed != known {
        problems.push(format!("the shell manages {managed:?}, the core {known:?}"));
    }
    let mut tiled = Vec::new();
    for window in &listed {
        let id = window["id"].as_str().unwrap_or_default();
        let Some(shown) = shell.windows.get(id) else {
            continue;
        };
        // A window the user minimized is out of sight already: the core leaves it alone.
        if shown.window.state == State::Minimized {
            continue;
        }
        let visible = window["visible"].as_bool() == Some(true);
        if shown.hidden == visible {
            problems.push(format!(
                "window {id}: the core says visible {visible}, the shell hides it {}",
                shown.hidden
            ));
        }
        if !visible || shown.window.state == State::Fullscreen {
            continue;
        }
        let frame = &window["frame"];
        let wanted = (
            frame["x"].as_i64(),
            frame["y"].as_i64(),
            frame["width"].as_i64(),
            frame["height"].as_i64(),
        );
        let has = shown.window.frame;
        let has_tuple = (
            Some(i64::from(has.x)),
            Some(i64::from(has.y)),
            Some(i64::from(has.width)),
            Some(i64::from(has.height)),
        );
        if wanted != has_tuple {
            problems.push(format!(
                "window {id}: the core put it at {wanted:?}, the shell has {has:?}"
            ));
        }
        if window["floating"].as_bool() == Some(false) {
            tiled.push((id, has));
        }
    }
    for (id, frame) in &tiled {
        let inside = shell.monitors.iter().any(|monitor| {
            let usable = monitor.usable;
            frame.x >= usable.x
                && frame.y >= usable.y
                && frame.x + frame.width <= usable.x + usable.width
                && frame.y + frame.height <= usable.y + usable.height
        });
        if !inside {
            problems.push(format!("window {id} at {frame:?} is not inside a monitor"));
        }
    }
    for (index, (first, a)) in tiled.iter().enumerate() {
        for (second, b) in &tiled[index + 1..] {
            let overlap = a.x < b.x + b.width
                && b.x < a.x + a.width
                && a.y < b.y + b.height
                && b.y < a.y + a.height;
            if overlap {
                problems.push(format!("windows {first} and {second} overlap"));
            }
        }
    }
    problems
}

/// The windows of each workspace, from `list-windows --json`.
fn workspaces(listed: &str) -> BTreeMap<String, String> {
    let listed: Vec<Value> = serde_json::from_str(listed).expect("list-windows --json is JSON");
    listed
        .iter()
        .map(|window| {
            (
                window["id"].as_str().unwrap_or_default().to_owned(),
                window["workspace"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

fn list_windows() -> Vec<String> {
    vec!["list-windows".to_owned(), "--json".to_owned()]
}

// The recorded session against the session itself: no sockets, nothing to wait for.

/// Sends a message of the extension to the session, and carries out everything that comes
/// back, with what the extension reports about it, until nothing is left.
fn play(session: &mut Session, shell: &mut FakeShell, message: &FromShell) -> Vec<ToShell> {
    shell.sent(message);
    let outputs = session.line(1, &message.encode());
    carry_out(session, shell, outputs)
}

/// Carries out what the session sent, with what the extension reports about it, until nothing
/// is left. Returns every message the extension got.
fn carry_out(session: &mut Session, shell: &mut FakeShell, outputs: Vec<Output>) -> Vec<ToShell> {
    let mut outputs: VecDeque<Output> = outputs.into();
    let mut got = Vec::new();
    while let Some(output) = outputs.pop_front() {
        match output {
            Output::Send(1, message) => {
                for report in shell.received(&message) {
                    shell.sent(&report);
                    outputs.extend(session.line(1, &report.encode()));
                }
                match message {
                    ToShell::Orders { orders } => got.extend(orders),
                    message => got.push(message),
                }
            }
            other => panic!("unexpected: {other:?}"),
        }
    }
    got
}

/// Runs a command of the command line and carries out what it sends.
fn run(session: &mut Session, shell: &mut FakeShell, command: &str) -> Vec<ToShell> {
    let words: Vec<String> = command.split(' ').map(str::to_owned).collect();
    let (answer, outputs) = session.command(&words);
    assert_eq!(answer.exit, 0, "{command}: {answer:?}");
    carry_out(session, shell, outputs)
}

/// The window a message is about, if it is about one.
fn window_of(message: &ToShell) -> Option<&str> {
    match message {
        ToShell::SetFrame { window, .. }
        | ToShell::Focus { window }
        | ToShell::Hide { window }
        | ToShell::Show { window }
        | ToShell::Close { window }
        | ToShell::MoveFullscreen { window, .. } => Some(window),
        _ => None,
    }
}

/// Two monitors with Notes focused on the first and Sketch on the second, each on its own
/// workspace. Returns the workspace of each window.
fn two_monitors() -> (Session, FakeShell, BTreeMap<String, String>) {
    let mut session = session();
    let mut shell = FakeShell::default();
    let recorded = recorded();
    // The hello and the snapshot of two monitors, with Notes on the first.
    for message in &recorded[..2] {
        play(&mut session, &mut shell, message);
    }
    // Sketch opens and is sent to the second monitor.
    let mut sketch = shell.windows[NOTES].window.clone();
    SKETCH.clone_into(&mut sketch.id);
    play(
        &mut session,
        &mut shell,
        &FromShell::WindowOpened { window: sketch },
    );
    let focus = |window: &str| FromShell::WindowFocused {
        window: window.to_owned(),
    };
    play(&mut session, &mut shell, &focus(SKETCH));
    run(&mut session, &mut shell, "move-node-to-monitor right");
    play(&mut session, &mut shell, &focus(NOTES));
    let (listed, _) = session.command(&list_windows());
    let before = workspaces(&listed.stdout);
    assert_ne!(
        before[NOTES], before[SKETCH],
        "one window on each monitor: {before:?}"
    );
    (session, shell, before)
}

/// The monitor the core has focused, from `list-monitors --json`.
fn focused_monitor(session: &mut Session) -> String {
    let (listed, _) = session.command(&["list-monitors".to_owned(), "--json".to_owned()]);
    let monitors: Vec<Value> = serde_json::from_str(&listed.stdout).expect("JSON");
    monitors
        .iter()
        .find(|monitor| monitor["focused"] == true)
        .and_then(|monitor| monitor["id"].as_str())
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn when_one_monitor_shows_an_empty_workspace_then_focus_stays_on_that_monitor() {
    let (mut session, mut shell, before) = two_monitors();
    let first = focused_monitor(&mut session);
    let sent = run(&mut session, &mut shell, "workspace 3");
    assert!(shell.windows[NOTES].hidden);
    // GNOME would have given focus to Sketch on the other monitor; the extension took it away.
    assert_eq!(shell.focused, None);
    assert!(
        !sent
            .iter()
            .any(|message| window_of(message) == Some(SKETCH)),
        "{sent:?}"
    );
    assert_eq!(focused_monitor(&mut session), first);
    // A new window opens on the monitor the user is on.
    shell.open("2700537500", "org.udspace.Notes");
    let opened = FromShell::WindowOpened {
        window: shell.windows["2700537500"].window.clone(),
    };
    play(&mut session, &mut shell, &opened);
    let (listed, _) = session.command(&list_windows());
    let now = workspaces(&listed.stdout);
    assert_eq!(now["2700537500"], "3");
    assert_eq!(now[SKETCH], before[SKETCH]);
    assert_eq!(focused_monitor(&mut session), first);
    assert_eq!(disagreements(&listed.stdout, &shell), Vec::<String>::new());
}

#[test]
fn when_a_workspace_is_switched_on_one_monitor_then_the_other_monitor_is_left_alone() {
    let (mut session, mut shell, before) = two_monitors();
    let sketch_frame = shell.windows[SKETCH].window.frame;

    // A workspace of its own for a new window on the first monitor.
    let sent = run(&mut session, &mut shell, "workspace 3");
    assert!(shell.windows[NOTES].hidden);
    shell.open("2700537500", "org.udspace.Notes");
    let opened = FromShell::WindowOpened {
        window: shell.windows["2700537500"].window.clone(),
    };
    play(&mut session, &mut shell, &opened);
    let mut sent_all = sent;
    sent_all.extend(run(
        &mut session,
        &mut shell,
        &format!("workspace {}", before[NOTES]),
    ));
    assert!(shell.windows["2700537500"].hidden);
    assert!(!shell.windows[NOTES].hidden);

    // The user picks the hidden window in the window switcher: the shell shows and focuses it.
    if let Some(window) = shell.windows.get_mut("2700537500") {
        window.hidden = false;
    }
    sent_all.extend(play(
        &mut session,
        &mut shell,
        &FromShell::WindowFocused {
            window: "2700537500".to_owned(),
        },
    ));
    let (listed, _) = session.command(&list_windows());
    assert_eq!(disagreements(&listed.stdout, &shell), Vec::<String>::new());
    assert!(shell.windows[NOTES].hidden, "its workspace is hidden again");

    let touched: Vec<&ToShell> = sent_all
        .iter()
        .filter(|message| window_of(message) == Some(SKETCH))
        .collect();
    assert_eq!(
        touched,
        Vec::<&ToShell>::new(),
        "the second monitor was left alone"
    );
    assert!(!shell.windows[SKETCH].hidden);
    assert_eq!(shell.windows[SKETCH].window.frame, sketch_frame);
    assert_eq!(workspaces(&listed.stdout)[SKETCH], before[SKETCH]);
}

#[test]
fn when_a_window_is_dragged_to_the_other_monitor_then_it_moves_to_the_workspace_there() {
    let (mut session, mut shell, before) = two_monitors();
    let target = shell
        .monitors
        .iter()
        .find(|monitor| {
            let at = shell.windows[SKETCH].window.frame;
            monitor.frame.x <= at.x && at.x < monitor.frame.x + monitor.frame.width
        })
        .expect("the monitor of Sketch")
        .frame;
    let grabbed = FromShell::WindowGrabbed {
        window: NOTES.to_owned(),
    };
    play(&mut session, &mut shell, &grabbed);
    let mut frame = shell.windows[NOTES].window.frame;
    frame.x = target.x + 40;
    frame.y = target.y + 40;
    let (x, y) = (target.x + 60, target.y + 60);
    play(
        &mut session,
        &mut shell,
        &FromShell::WindowReleased {
            window: NOTES.to_owned(),
            frame,
            x,
            y,
        },
    );
    let (listed, _) = session.command(&list_windows());
    assert_eq!(workspaces(&listed.stdout)[NOTES], before[SKETCH]);
    assert_eq!(disagreements(&listed.stdout, &shell), Vec::<String>::new());
}

#[test]
fn when_a_workspace_is_switched_then_the_top_bar_shows_it_with_the_same_step() {
    let (mut session, mut shell, before) = two_monitors();
    let other = if before[NOTES] == "1" { "2" } else { "1" };
    assert!(
        shell.status.contains(&format!("*{}", before[NOTES])),
        "{}",
        shell.status
    );
    let (answer, outputs) = session.command(&["workspace".to_owned(), "3".to_owned()]);
    assert_eq!(answer.exit, 0, "{answer:?}");
    // The status comes in the same step as the orders that switch, after them.
    let last = outputs.last();
    assert!(
        matches!(last, Some(Output::Send(1, ToShell::Status { text, .. })) if text.contains("*3")),
        "{outputs:?}"
    );
    carry_out(&mut session, &mut shell, outputs);
    assert!(shell.status.contains("*3"), "{}", shell.status);
    assert!(
        !shell.status.contains(&format!("*{other}")),
        "{}",
        shell.status
    );
}

/// Chooses a line of the menu of the top-bar icon.
fn choose(session: &mut Session, shell: &mut FakeShell, action: MenuAction) -> Vec<ToShell> {
    play(session, shell, &FromShell::MenuChosen { action })
}

#[test]
fn when_udspace_is_paused_from_the_menu_then_every_window_shows_and_resumed_the_layout_is_back() {
    let (mut session, mut shell, _) = two_monitors();
    run(&mut session, &mut shell, "workspace 3");
    assert!(shell.windows[NOTES].hidden);
    assert_ne!(shell.keys, Vec::<String>::new());

    choose(
        &mut session,
        &mut shell,
        MenuAction::SetEnabled { enabled: false },
    );
    assert!(!session.is_enabled());
    assert!(shell.windows.values().all(|window| !window.hidden));
    assert_eq!(shell.keys, Vec::<String>::new());
    assert_eq!(shell.status, "⏸ ");
    assert_eq!(shell.messages.last().map(String::as_str), Some("Paused"));
    // While paused, a command changes the layout of the core and nothing in the shell.
    let sent = run(&mut session, &mut shell, "workspace 1");
    assert!(
        sent.iter().all(|message| window_of(message).is_none()),
        "{sent:?}"
    );

    choose(
        &mut session,
        &mut shell,
        MenuAction::SetEnabled { enabled: true },
    );
    assert!(session.is_enabled());
    assert_ne!(shell.keys, Vec::<String>::new());
    assert!(!shell.status.starts_with('⏸'), "{}", shell.status);
    let (listed, _) = session.command(&list_windows());
    assert_eq!(disagreements(&listed.stdout, &shell), Vec::<String>::new());
}

#[test]
fn when_a_workspace_or_a_window_is_chosen_in_the_menu_then_it_is_shown() {
    let (mut session, mut shell, before) = two_monitors();
    choose(
        &mut session,
        &mut shell,
        MenuAction::Workspace {
            name: "3".to_owned(),
        },
    );
    assert!(shell.windows[NOTES].hidden);
    assert!(shell.status.contains("*3"), "{}", shell.status);
    choose(
        &mut session,
        &mut shell,
        MenuAction::FocusWindow {
            window: NOTES.to_owned(),
        },
    );
    assert!(!shell.windows[NOTES].hidden);
    assert_eq!(shell.focused.as_deref(), Some(NOTES));
    assert!(
        shell.status.contains(&format!("*{}", before[NOTES])),
        "{}",
        shell.status
    );
}

#[test]
fn when_a_recorded_session_is_replayed_then_the_shell_shows_what_the_core_decided() {
    let mut session = session();
    let mut shell = FakeShell::default();
    for message in recorded() {
        play(&mut session, &mut shell, &message);
        let (listed, _) = session.command(&list_windows());
        assert_eq!(
            disagreements(&listed.stdout, &shell),
            Vec::<String>::new(),
            "after {message:?}"
        );
    }
    assert!(session.is_ready());
    assert_eq!(shell.refused, None);
    assert_eq!(shell.keys, ["alt-1", "alt-3", "alt-shift-3"]);
    assert_eq!(shell.monitors.len(), 1, "the second monitor was turned off");
    let (listed, _) = session.command(&list_windows());
    let windows: Vec<Value> = serde_json::from_str(&listed.stdout).expect("JSON");
    let window = |id: &str| {
        windows
            .iter()
            .find(|window| window["id"] == id)
            .unwrap_or_else(|| panic!("the core manages {id}"))
            .clone()
    };
    // The dialogs, menus and utility windows that closed are gone, and the menus were never
    // managed.
    assert_eq!(windows.len(), 3, "{windows:#?}");
    // A window of an X11 application has its window class for an application identifier.
    assert_eq!(window(SKETCH)["app-id"], "Sketch");
    assert_eq!(window(NOTES)["app-id"], "org.udspace.Notes");
    assert_eq!(window(NOTES)["title"], "Notes - draft");
    // The utility window floats, the main window of the X11 application is tiled.
    assert_eq!(window(COLOURS)["floating"], true);
    assert_eq!(window(SKETCH)["floating"], false);
    assert_eq!(shell.windows[NOTES].window.state, State::Minimized);
}

#[test]
fn when_dialogs_utility_windows_and_menus_open_then_none_of_them_is_tiled() {
    let mut session = session();
    let mut shell = FakeShell::default();
    for message in recorded() {
        play(&mut session, &mut shell, &message);
        let (listed, _) = session.command(&list_windows());
        let windows: Vec<Value> = serde_json::from_str(&listed.stdout).expect("JSON");
        for window in &windows {
            let id = window["id"].as_str().unwrap_or_default();
            let kind = &shell.windows[id].window.kind;
            if id != NOTES && id != SKETCH {
                assert_eq!(window["floating"], true, "{kind} {id} floats");
            }
        }
        if let FromShell::WindowOpened { window } = &message {
            let listed = windows
                .iter()
                .any(|known| known["id"] == window.id.as_str());
            let menu = window.kind.ends_with("_menu");
            assert_eq!(listed, !menu, "a {} is managed: {listed}", window.kind);
        }
    }
}

// Over the socket, with either side ending and starting again.

/// A UDSpace that serves the socket at a path.
struct Udspace {
    inputs: Sender<Input>,
    listening: Listening,
    owner: JoinHandle<Session>,
}

impl Udspace {
    fn start(path: &Path) -> Self {
        let (inputs, received) = mpsc::channel();
        let listening = server::listen(path, inputs.clone()).expect("listening");
        let owner = thread::spawn(move || server::run(session(), &received));
        Self {
            inputs,
            listening,
            owner,
        }
    }

    fn ask(&self, words: Vec<String>) -> Answer {
        let (reply, answer) = mpsc::channel();
        self.inputs
            .send(Input::Command { words, reply })
            .expect("UDSpace runs");
        answer.recv_timeout(PATIENCE).expect("UDSpace answers")
    }

    /// Ends UDSpace the way a killed process ends: every connection closes.
    fn stop(self) {
        let _ = self.inputs.send(Input::Stop);
        let _ = self.owner.join();
        self.listening.stop();
    }
}

/// The extension, played by a test.
struct StandIn {
    stream: UnixStream,
    received: Receiver<ToShell>,
    shell: FakeShell,
}

impl StandIn {
    /// Connects, trying again for a while as the extension does.
    fn connect(path: &Path, shell: FakeShell) -> Self {
        let until = Instant::now() + PATIENCE;
        let stream = loop {
            match UnixStream::connect(path) {
                Ok(stream) => break stream,
                Err(error) if Instant::now() > until => panic!("cannot connect: {error}"),
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
        };
        let reading = stream.try_clone().expect("a second handle");
        let (sender, received) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(reading).lines() {
                let Ok(line) = line else { break };
                let message = ToShell::decode(&line).expect("UDSpace sends messages");
                if sender.send(message).is_err() {
                    break;
                }
            }
        });
        Self {
            stream,
            received,
            shell,
        }
    }

    fn send(&mut self, message: &FromShell) {
        self.shell.sent(message);
        // UDSpace may have ended the connection; what it missed is in the next snapshot.
        let _ = writeln!(self.stream, "{}", message.encode());
    }

    /// Carries out what arrived. `false` once UDSpace ended the connection.
    fn pump(&mut self) -> bool {
        loop {
            match self.received.try_recv() {
                Ok(message) => {
                    for report in self.shell.received(&message) {
                        self.send(&report);
                    }
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    /// Waits for a message that matches, carrying out the others.
    fn wait_for(&mut self, wanted: impl Fn(&ToShell) -> bool) -> ToShell {
        loop {
            let message = self
                .received
                .recv_timeout(PATIENCE)
                .expect("UDSpace sends the message");
            for report in self.shell.received(&message) {
                self.send(&report);
            }
            if wanted(&message) {
                return message;
            }
        }
    }

    /// Says hello, answers the request for a snapshot with what the shell shows, and carries
    /// out what UDSpace sends after it, which ends with the status of the top-bar icon.
    fn greet(&mut self) {
        self.send(&recorded()[0]);
        self.wait_for(|message| matches!(message, ToShell::SendSnapshot {}));
        let snapshot = self.shell.snapshot();
        self.send(&snapshot);
        self.wait_for(|message| matches!(message, ToShell::Status { .. }));
    }

    /// Plays the recorded session: the hello, the snapshot once it is asked for, the rest.
    fn play_recorded(&mut self) {
        let recorded = recorded();
        self.send(&recorded[0]);
        self.wait_for(|message| matches!(message, ToShell::SendSnapshot {}));
        for message in &recorded[1..] {
            self.send(message);
            self.pump();
        }
    }

    /// The extension ends: it shows what it hid.
    fn end(mut self) -> FakeShell {
        let _ = self.stream.shutdown(Shutdown::Both);
        self.shell.disconnected();
        self.shell
    }

    /// UDSpace ended the connection: the extension shows what it hid.
    fn ended(mut self) -> FakeShell {
        let until = Instant::now() + PATIENCE;
        while self.pump() {
            assert!(Instant::now() < until, "UDSpace did not end the connection");
            thread::sleep(Duration::from_millis(10));
        }
        self.shell.disconnected();
        self.shell
    }
}

/// Waits until the shell shows what the core decided.
fn settle(udspace: &Udspace, stand_in: &mut StandIn) -> String {
    let until = Instant::now() + PATIENCE;
    loop {
        stand_in.pump();
        let listed = udspace.ask(list_windows()).stdout;
        let problems = disagreements(&listed, &stand_in.shell);
        if problems.is_empty() {
            return listed;
        }
        assert!(Instant::now() < until, "never consistent: {problems:#?}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn socket(name: &str) -> PathBuf {
    env::temp_dir()
        .join(format!("udspace-linux-test-{}-{name}", std::process::id()))
        .join("shell.sock")
}

#[test]
fn when_the_extension_ends_and_connects_again_then_the_layout_is_kept_and_consistent() {
    let path = socket("extension-restarts");
    let udspace = Udspace::start(&path);
    let mut stand_in = StandIn::connect(&path, FakeShell::default());
    stand_in.play_recorded();
    // Sketch goes to workspace 3, which is not shown.
    stand_in.shell.focused = Some(SKETCH.to_owned());
    stand_in.send(&FromShell::WindowFocused {
        window: SKETCH.to_owned(),
    });
    settle(&udspace, &mut stand_in);
    udspace.ask(vec!["move-node-to-workspace".to_owned(), "3".to_owned()]);
    let before = workspaces(&settle(&udspace, &mut stand_in));
    assert_eq!(before[SKETCH], "3");
    assert!(stand_in.shell.windows[SKETCH].hidden);
    let keys = stand_in.shell.keys.clone();

    let mut shell = stand_in.end();
    assert!(shell.windows.values().all(|window| !window.hidden));
    // While the extension was away a window closed and another opened.
    shell.sent(&FromShell::WindowClosed {
        window: COLOURS.to_owned(),
    });
    shell.open("108", "org.gnome.TextEditor");

    let mut stand_in = StandIn::connect(&path, shell);
    stand_in.greet();
    let after = workspaces(&settle(&udspace, &mut stand_in));
    assert_eq!(stand_in.shell.keys, keys);
    assert!(stand_in.shell.windows[SKETCH].hidden);
    assert_eq!(
        after[SKETCH], before[SKETCH],
        "the workspace of a window is kept"
    );
    assert!(!after.contains_key(COLOURS));
    assert!(after.contains_key("108"));
    udspace.stop();
}

#[test]
fn when_udspace_ends_and_starts_again_then_the_layout_is_consistent() {
    let path = socket("udspace-restarts");
    let udspace = Udspace::start(&path);
    let mut stand_in = StandIn::connect(&path, FakeShell::default());
    stand_in.play_recorded();
    settle(&udspace, &mut stand_in);

    udspace.stop();
    let shell = stand_in.ended();
    assert!(shell.windows.values().all(|window| !window.hidden));
    assert_eq!(shell.keys, Vec::<String>::new());

    let udspace = Udspace::start(&path);
    let mut stand_in = StandIn::connect(&path, shell);
    stand_in.greet();
    let listed = settle(&udspace, &mut stand_in);
    assert_eq!(workspaces(&listed).len(), 3);
    assert_eq!(stand_in.shell.keys, ["alt-1", "alt-3", "alt-shift-3"]);
    udspace.stop();
}

#[test]
fn when_the_extension_speaks_another_protocol_then_it_reads_why_and_the_connection_ends() {
    let path = socket("refused");
    let udspace = Udspace::start(&path);
    let mut stand_in = StandIn::connect(&path, FakeShell::default());
    stand_in.send(&FromShell::Hello {
        protocol: PROTOCOL + 1,
        shell: "51".to_owned(),
        extension: "2".to_owned(),
    });
    let shell = stand_in.ended();
    let reason = shell.refused.expect("UDSpace said why");
    assert!(reason.contains("protocol"), "{reason}");
    udspace.stop();
}
