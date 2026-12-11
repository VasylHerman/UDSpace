//! The life of a session: the layout written down and built again after UDSpace started again,
//! and the start at login following the setting.

use std::collections::BTreeMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use udspace_core::config::Config;
use udspace_core::saved::Saved;
use udspace_linux::protocol::{
    Frame, FromShell, MenuEntry, PROTOCOL, ShellMonitor, ShellWindow, State, ToShell,
};
use udspace_linux::server::{self, Input};
use udspace_linux::session::{Output, SAVE_AFTER, Session};

fn config(text: &str) -> Config {
    Config::parse(text).expect("the config of the test is valid")
}

fn session_with(text: &'static str) -> Session {
    Session::new(config(text), Box::new(move || Ok(config(text))))
}

fn session() -> Session {
    session_with("")
}

fn hello() -> String {
    FromShell::Hello {
        protocol: PROTOCOL,
        shell: "50.1".to_owned(),
        extension: "1".to_owned(),
    }
    .encode()
}

fn monitor() -> ShellMonitor {
    ShellMonitor {
        id: "DP-1".to_owned(),
        name: "Monitor".to_owned(),
        frame: Frame {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        usable: Frame {
            x: 0,
            y: 32,
            width: 1920,
            height: 1048,
        },
        scale: 1.0,
        primary: true,
        built_in: false,
    }
}

fn window(id: &str, title: &str) -> ShellWindow {
    ShellWindow {
        id: id.to_owned(),
        app_id: Some("org.gnome.TextEditor".to_owned()),
        wm_class: None,
        app_name: "Text Editor".to_owned(),
        title: title.to_owned(),
        kind: "normal".to_owned(),
        transient_for: None,
        frame: Frame {
            x: 0,
            y: 32,
            width: 800,
            height: 600,
        },
        state: State::Normal,
    }
}

/// A second monitor, right of the first.
fn second_monitor() -> ShellMonitor {
    ShellMonitor {
        id: "HDMI-1".to_owned(),
        name: "Second".to_owned(),
        frame: Frame {
            x: 1920,
            y: 0,
            width: 1280,
            height: 1024,
        },
        usable: Frame {
            x: 1920,
            y: 32,
            width: 1280,
            height: 992,
        },
        scale: 1.0,
        primary: false,
        built_in: false,
    }
}

/// The extension connects on `connection` and sends a snapshot of `windows`, the first focused.
fn connect(session: &mut Session, connection: u64, windows: Vec<ShellWindow>) -> Vec<Output> {
    connect_to(session, connection, vec![monitor()], windows)
}

/// [`connect`], with the monitors given.
fn connect_to(
    session: &mut Session,
    connection: u64,
    monitors: Vec<ShellMonitor>,
    windows: Vec<ShellWindow>,
) -> Vec<Output> {
    session.line(connection, &hello());
    let focused = windows.first().map(|window| window.id.clone());
    session.line(
        connection,
        &FromShell::Snapshot {
            monitors,
            windows,
            focused,
        }
        .encode(),
    )
}

fn command(session: &mut Session, text: &str) {
    let words = text.split(' ').map(str::to_owned).collect::<Vec<_>>();
    let (answer, _) = session.command(&words);
    assert_eq!(answer.exit, 0, "{text}: {}", answer.stderr);
}

/// The workspace of each window by its title.
fn workspaces(session: &mut Session) -> BTreeMap<String, String> {
    let words = ["list-windows", "--json"].map(str::to_owned);
    let (answer, _) = session.command(&words);
    let windows: Vec<Value> = serde_json::from_str(&answer.stdout).expect("JSON");
    windows
        .iter()
        .map(|window| {
            (
                window["title"].as_str().unwrap_or_default().to_owned(),
                window["workspace"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

fn expected(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(title, workspace)| ((*title).to_owned(), (*workspace).to_owned()))
        .collect()
}

/// A session that writes the layout down to the returned place.
fn saving(session: Session) -> (Session, Arc<Mutex<Vec<Saved>>>) {
    let written = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&written);
    let session = session.with_save(Box::new(move |layout: &Saved| {
        into.lock().expect("not poisoned").push(layout.clone());
    }));
    (session, written)
}

fn count(written: &Arc<Mutex<Vec<Saved>>>) -> usize {
    written.lock().expect("not poisoned").len()
}

#[test]
fn when_no_snapshot_arrived_yet_then_the_layout_of_the_last_run_is_not_overwritten() {
    let (mut session, written) = saving(session());
    let now = Instant::now();
    assert_eq!(session.keep_layout(now, true), None);
    session.line(1, &hello());
    assert_eq!(session.keep_layout(now + SAVE_AFTER * 2, true), None);
    assert_eq!(count(&written), 0);
}

#[test]
fn when_the_layout_changes_then_it_is_written_a_moment_later_once() {
    let (mut session, written) = saving(session());
    connect(&mut session, 1, vec![window("1", "a"), window("2", "b")]);
    let now = Instant::now();
    assert_eq!(session.keep_layout(now, false), Some(now + SAVE_AFTER));
    command(&mut session, "move-node-to-workspace 2");
    // Changes within the moment are written together.
    assert_eq!(
        session.keep_layout(now + SAVE_AFTER / 2, false),
        Some(now + SAVE_AFTER)
    );
    assert_eq!(count(&written), 0);
    assert_eq!(session.keep_layout(now + SAVE_AFTER, false), None);
    assert_eq!(count(&written), 1);
    assert_eq!(session.keep_layout(now + SAVE_AFTER * 2, true), None);
    assert_eq!(count(&written), 1, "nothing changed since");
}

#[test]
fn when_udspace_starts_again_then_the_saved_layout_is_built_again() {
    let (mut first, written) = saving(session());
    connect(&mut first, 1, vec![window("1", "a"), window("2", "b")]);
    command(&mut first, "move-node-to-workspace 2");
    first.keep_layout(Instant::now(), true);
    let saved = written
        .lock()
        .expect("not poisoned")
        .pop()
        .expect("written");

    // The extension keeps the numbers of the windows; UDSpace finds them again.
    let mut second = session().with_layout(saved);
    connect(&mut second, 1, vec![window("2", "b"), window("1", "a")]);
    assert_eq!(workspaces(&mut second), expected(&[("a", "2"), ("b", "1")]));
}

/// A saved layout of two monitors: workspace 1 shown on the first with 2 behind it, workspace 5
/// shown on the second with 6 behind it, one window on each, workspace 5 focused.
fn two_monitors_saved() -> Saved {
    let workspace = |name: &str, monitor: &str, shown: bool, window: &str| {
        serde_json::json!({
            "name": name, "monitor": monitor, "shown": shown, "floating": [],
            "root": {"kind": "container", "layout": "tiles", "orientation": "horizontal",
                "weight": 1.0, "children": [{"kind": "window", "weight": 1.0,
                "window": {"id": window, "app": "org.gnome.TextEditor", "title": window}}]},
        })
    };
    let text = serde_json::json!({
        "version": 1,
        "focused": "5",
        "workspaces": [
            workspace("1", "DP-1", true, "a"),
            workspace("2", "DP-1", false, "b"),
            workspace("5", "HDMI-1", true, "c"),
            workspace("6", "HDMI-1", false, "d"),
        ],
    })
    .to_string();
    Saved::parse(&text).expect("a saved layout")
}

/// The monitor that shows a workspace.
fn shown_on(session: &mut Session, workspace: &str) -> Option<String> {
    let words = ["list-monitors", "--json"].map(str::to_owned);
    let monitors: Vec<Value> =
        serde_json::from_str(&session.command(&words).0.stdout).expect("JSON");
    monitors
        .iter()
        .find(|monitor| monitor["workspace"] == workspace)
        .and_then(|monitor| monitor["id"].as_str().map(str::to_owned))
}

/// Each workspace of a saved layout with its monitor and whether it is shown.
fn map(saved: &Saved) -> BTreeMap<String, (Option<String>, bool)> {
    saved
        .workspaces
        .iter()
        .map(|workspace| {
            (
                workspace.name.clone(),
                (workspace.monitor.clone(), workspace.shown),
            )
        })
        .collect()
}

#[test]
fn when_the_first_snapshot_after_a_login_has_no_window_then_the_monitors_keep_their_workspaces() {
    let saved = two_monitors_saved();
    let (session, written) = saving(session());
    let mut session = session.with_layout(saved.clone());
    connect_to(
        &mut session,
        1,
        vec![monitor(), second_monitor()],
        Vec::new(),
    );
    let words = ["list-monitors", "--json"].map(str::to_owned);
    let monitors: Vec<Value> =
        serde_json::from_str(&session.command(&words).0.stdout).expect("JSON");
    let shown: BTreeMap<_, _> = monitors
        .iter()
        .map(|monitor| {
            (
                monitor["id"].as_str().unwrap_or_default().to_owned(),
                monitor["workspace"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        BTreeMap::from([
            ("DP-1".to_owned(), "1".to_owned()),
            ("HDMI-1".to_owned(), "5".to_owned())
        ])
    );
    // A workspace behind another is shown on its own monitor, from either monitor.
    command(&mut session, "workspace 1");
    command(&mut session, "workspace 6");
    assert_eq!(shown_on(&mut session, "6"), Some("HDMI-1".to_owned()));
    command(&mut session, "workspace 5");
    command(&mut session, "workspace 2");
    assert_eq!(shown_on(&mut session, "2"), Some("DP-1".to_owned()));
    command(&mut session, "workspace 1");
    command(&mut session, "workspace 5");
    // The write after the first snapshot keeps every workspace on its monitor.
    let now = Instant::now();
    session.keep_layout(now, true);
    let file = written
        .lock()
        .expect("not poisoned")
        .pop()
        .expect("written");
    assert_eq!(map(&file), map(&saved));
    assert_eq!(file.focused, "5");
    assert!(file.windows().is_empty(), "no window to put back");
    // And so does every later write.
    command(&mut session, "workspace 1");
    session.keep_layout(now + SAVE_AFTER * 2, true);
    let file = written
        .lock()
        .expect("not poisoned")
        .pop()
        .expect("written");
    assert_eq!(map(&file), map(&saved));

    // The next login starts from that file and keeps it all again.
    let (next, written) = saving(session_with(""));
    let mut next = next.with_layout(file.clone());
    connect_to(&mut next, 1, vec![monitor(), second_monitor()], Vec::new());
    next.keep_layout(Instant::now(), true);
    let again = written
        .lock()
        .expect("not poisoned")
        .pop()
        .expect("written");
    assert_eq!(map(&again), map(&saved));
}

#[test]
fn when_the_extension_comes_back_with_the_same_windows_then_nothing_is_built_again() {
    let mut session = session();
    connect(&mut session, 1, vec![window("1", "a"), window("2", "b")]);
    command(&mut session, "move-node-to-workspace 2");
    session.closed(1);
    // A window opened while the extension was away is new, and the others keep their places.
    connect(
        &mut session,
        2,
        vec![window("1", "a"), window("2", "b"), window("3", "c")],
    );
    let places = workspaces(&mut session);
    assert_eq!(places.get("a").map(String::as_str), Some("2"));
    assert_eq!(places.get("b").map(String::as_str), Some("1"));
}

/// The lines of the menu the extension was last sent.
fn menu_lines(outputs: &[Output]) -> Vec<String> {
    outputs
        .iter()
        .rev()
        .find_map(|output| match output {
            Output::Send(_, ToShell::Status { menu, .. }) => Some(menu.clone()),
            _ => None,
        })
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| match entry {
            MenuEntry::Text { text } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn the_start_at_login_follows_the_setting_and_what_fails_is_in_the_menu() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&asked);
    let mut session =
        session_with("start-at-login = true").with_start_at_login(Box::new(move |start| {
            into.lock().expect("not poisoned").push(start);
            start.then(|| "cannot write the unit".to_owned())
        }));
    assert_eq!(*asked.lock().expect("not poisoned"), vec![true]);
    let outputs = connect(&mut session, 1, vec![window("1", "a")]);
    let lines = menu_lines(&outputs);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("cannot write the unit")),
        "{lines:?}"
    );
    // Applied once: nothing changed since.
    command(&mut session, "workspace 2");
    assert_eq!(*asked.lock().expect("not poisoned"), vec![true]);
}

#[test]
fn when_a_reloaded_config_turns_the_start_at_login_off_then_it_is_applied() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&asked);
    let mut session = Session::new(
        config("start-at-login = true"),
        Box::new(|| Ok(config("start-at-login = false"))),
    )
    .with_start_at_login(Box::new(move |start| {
        into.lock().expect("not poisoned").push(start);
        None
    }));
    command(&mut session, "reload-config");
    assert_eq!(*asked.lock().expect("not poisoned"), vec![true, false]);
}

#[test]
fn when_the_config_could_not_be_used_then_the_start_at_login_is_left_as_it_is() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&asked);
    let mut session = Session::new(
        Config::built_in(),
        Box::new(|| Ok(config("start-at-login = true"))),
    );
    session.config_not_loaded("line 1: a problem");
    let mut session = session.with_start_at_login(Box::new(move |start| {
        into.lock().expect("not poisoned").push(start);
        None
    }));
    connect(&mut session, 1, vec![window("1", "a")]);
    assert!(asked.lock().expect("not poisoned").is_empty());
    // Once the config loads, its setting counts.
    command(&mut session, "reload-config");
    assert_eq!(*asked.lock().expect("not poisoned"), vec![true]);
}

#[test]
fn when_the_extension_goes_away_then_the_layout_is_written() {
    let (session, written) = saving(session());
    let (inputs, received) = mpsc::channel();
    let owner = thread::spawn(move || server::run(session, &received));
    let (writer, _lines) = mpsc::channel();
    let send = |input| inputs.send(input).expect("UDSpace runs");
    send(Input::Opened {
        connection: 1,
        writer,
    });
    send(Input::Line(1, hello()));
    send(Input::Line(
        1,
        FromShell::Snapshot {
            monitors: vec![monitor()],
            windows: vec![window("1", "a")],
            focused: None,
        }
        .encode(),
    ));
    send(Input::Closed(1));
    let deadline = Instant::now() + Duration::from_secs(5);
    while count(&written) == 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let file = written.lock().expect("not poisoned").first().cloned();
    let windows = file.as_ref().map(|file| file.windows().len());
    assert_eq!(windows, Some(1), "the layout with its window is written");
    send(Input::Stop);
    owner.join().expect("UDSpace ended");
}
