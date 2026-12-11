//! The life of a session: the layout written down and built again after UDSpace or the shell
//! started again, and the start at login following the setting.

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

/// The extension connects on `connection` and sends a snapshot of `windows`, the first focused.
fn connect(session: &mut Session, connection: u64, windows: Vec<ShellWindow>) -> Vec<Output> {
    session.line(connection, &hello());
    let focused = windows.first().map(|window| window.id.clone());
    session.line(
        connection,
        &FromShell::Snapshot {
            monitors: vec![monitor()],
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

#[test]
fn when_the_shell_starts_again_then_its_windows_with_new_numbers_keep_their_places() {
    let mut session = session();
    connect(&mut session, 1, vec![window("1", "a"), window("2", "b")]);
    command(&mut session, "move-node-to-workspace 2");
    assert_eq!(
        workspaces(&mut session),
        expected(&[("a", "2"), ("b", "1")])
    );
    session.closed(1);

    let outputs = connect(&mut session, 2, vec![window("11", "b"), window("12", "a")]);
    assert_eq!(
        workspaces(&mut session),
        expected(&[("a", "2"), ("b", "1")])
    );
    // The window of the workspace that is not shown is hidden again.
    assert!(
        outputs.iter().any(|output| matches!(
            output,
            Output::Send(2, ToShell::Orders { orders })
                if orders.contains(&ToShell::Hide { window: "12".to_owned() })
        )),
        "{outputs:?}"
    );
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
fn when_the_extension_goes_away_then_the_layout_is_written_at_once() {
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
    let started = Instant::now();
    send(Input::Closed(1));
    let deadline = started + SAVE_AFTER;
    while count(&written) == 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(count(&written), 1, "written before the moment was over");
    send(Input::Stop);
    owner.join().expect("UDSpace ended");
}
