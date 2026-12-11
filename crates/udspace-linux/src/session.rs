//! The window manager as the extension sees it: lines in, lines out.
//!
//! [`Session`] owns the engine of the core and knows which connection is the extension. It
//! does no I/O: [`crate::server`] gives it what arrives and carries out the [`Output`]s it
//! returns, and a test can do the same with a recorded session.
//!
//! The extension can end at any time, and UDSpace can end and start again while the extension
//! runs. Either way the extension connects again, and the session asks it for a snapshot of
//! every monitor and window. The snapshot is a scan for the core, after which everything the
//! core wants is said again, so both sides agree whatever was missed.

use std::collections::BTreeSet;

use udspace_core::command::{Chain, Command};
use udspace_core::config::Config;
use udspace_core::engine::{Capabilities, Effect, Engine, Event, WindowState};
use udspace_core::ipc::{Answer, EXIT_FAILED, EXIT_OK};
use udspace_core::keys::KeyCombo;
use udspace_core::query;
use udspace_core::tree::WindowId;

use crate::protocol::{self, FromShell, Greeting, PROTOCOL, ShellWindow, ToShell};
use crate::translate;

/// Identifies one connection to the socket of the extension.
pub type Connection = u64;

/// Something the server must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// Send a message on a connection.
    Send(Connection, ToShell),
    /// End a connection, after what was sent on it before.
    Close(Connection),
}

/// Reads the config file again. Returns a sentence for the user when the file cannot be used.
pub type ReadConfig = Box<dyn FnMut() -> Result<Config, String> + Send>;

/// The connection that said hello.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shell {
    connection: Connection,
    /// Whether its snapshot arrived. Until then its reports are older than the snapshot and
    /// are not used, and effects are not sent: the snapshot is followed by all of them.
    ready: bool,
}

/// The UDSpace side of the extension.
pub struct Session {
    engine: Engine,
    read_config: ReadConfig,
    shell: Option<Shell>,
    /// The windows the core manages, by the reports of the extension.
    managed: BTreeSet<WindowId>,
}

impl Session {
    /// A session with no extension yet. `read_config` reads the config file again when a
    /// command or a change of the file asks for it.
    #[must_use]
    pub fn new(config: Config, read_config: ReadConfig) -> Self {
        Self {
            engine: Engine::new(config, Capabilities::default()),
            read_config,
            shell: None,
            managed: BTreeSet::new(),
        }
    }

    /// The window manager.
    #[must_use]
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Whether an extension is connected and its snapshot arrived.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.shell.is_some_and(|shell| shell.ready)
    }

    /// Takes in one line that arrived on a connection, without its line break.
    pub fn line(&mut self, connection: Connection, line: &str) -> Vec<Output> {
        match self.shell {
            Some(shell) if shell.connection == connection => self.report(line),
            _ => self.greet(connection, line),
        }
    }

    /// A connection ended.
    pub fn closed(&mut self, connection: Connection) -> Vec<Output> {
        if self
            .shell
            .is_some_and(|shell| shell.connection == connection)
        {
            self.shell = None;
            log("the shell extension disconnected; waiting for it to connect again");
        }
        Vec::new()
    }

    /// Runs the words of a command line, such as `workspace 2` or `list-windows --json`, and
    /// returns the answer for the command line.
    pub fn command(&mut self, words: &[String]) -> (Answer, Vec<Output>) {
        match query::parse(words) {
            Some(Err(problem)) => (Answer::usage(problem), Vec::new()),
            Some(Ok((query, as_json))) => (
                Answer::ok(query::answer(&self.engine, query, as_json)),
                Vec::new(),
            ),
            None => match Chain::parse(&words.join(" ")) {
                Err(error) => (Answer::usage(error.to_string()), Vec::new()),
                Ok(chain) => self.chain(&chain),
            },
        }
    }

    /// The config file changed: it is read again as with the `reload-config` command.
    pub fn config_file_changed(&mut self) -> Vec<Output> {
        match Command::parse("reload-config") {
            Ok(reload) => {
                let effects = self.engine.handle(Event::Command(reload));
                self.carry_out(effects)
            }
            Err(_) => Vec::new(),
        }
    }

    // The first line of a connection.

    fn greet(&mut self, connection: Connection, line: &str) -> Vec<Output> {
        let refuse = |reason: String| {
            log(&format!(
                "refused a connection of the shell extension: {reason}"
            ));
            vec![
                Output::Send(connection, ToShell::Refuse { reason }),
                Output::Close(connection),
            ]
        };
        match protocol::greeting(line) {
            Greeting::NotHello => refuse(
                "The extension did not start with a hello; UDSpace ended the connection."
                    .to_owned(),
            ),
            Greeting::Hello(number) if number != PROTOCOL => refuse(format!(
                "This version of the UDSpace extension speaks protocol {number}, and UDSpace {} \
                 speaks protocol {PROTOCOL}. Install the extension of the same release as UDSpace.",
                env!("CARGO_PKG_VERSION")
            )),
            Greeting::Hello(_) => {
                let mut outputs = Vec::new();
                // The extension was disabled and enabled again, and the end of its old
                // connection has not arrived yet: the new connection is the extension now.
                if let Some(old) = self.shell.take() {
                    log("the shell extension connected again; its old connection is ended");
                    outputs.push(Output::Close(old.connection));
                } else {
                    log("the shell extension connected");
                }
                self.shell = Some(Shell {
                    connection,
                    ready: false,
                });
                outputs.extend([
                    Output::Send(
                        connection,
                        ToShell::Hello {
                            protocol: PROTOCOL,
                            udspace: env!("CARGO_PKG_VERSION").to_owned(),
                        },
                    ),
                    Output::Send(connection, ToShell::SendSnapshot {}),
                ]);
                outputs
            }
        }
    }

    // Reports of the extension.

    fn report(&mut self, line: &str) -> Vec<Output> {
        let message = match FromShell::decode(line) {
            Ok(message) => message,
            Err(problem) => {
                log(&format!(
                    "a line of the shell extension is not used: {problem}"
                ));
                return Vec::new();
            }
        };
        let events = match message {
            FromShell::Snapshot {
                monitors,
                windows,
                focused,
            } => return self.snapshot(&monitors, &windows, focused),
            _ if !self.is_ready() => return Vec::new(),
            FromShell::Hello { .. } => {
                log("the shell extension said hello twice; the second one is not used");
                return Vec::new();
            }
            FromShell::WindowOpened { window } => self.opened(&window),
            FromShell::WindowChanged { window } => self.changed(&window),
            FromShell::WindowClosed { window } => {
                let window = WindowId::new(window);
                if self.managed.remove(&window) {
                    vec![Event::WindowGone(window)]
                } else {
                    Vec::new()
                }
            }
            FromShell::WindowFrame { window, frame } => self
                .known(window)
                .map(|window| Event::WindowMoved {
                    window,
                    frame: frame.into(),
                })
                .into_iter()
                .collect(),
            FromShell::WindowState { window, state } => self
                .known(window)
                .map(|window| Event::WindowState {
                    window,
                    state: translate::window_state(state),
                })
                .into_iter()
                .collect(),
            FromShell::WindowFocused { window } => self
                .known(window)
                .map(Event::WindowFocused)
                .into_iter()
                .collect(),
            FromShell::MonitorsChanged { monitors } => vec![Event::MonitorsChanged(
                monitors.iter().map(translate::monitor).collect(),
            )],
            FromShell::KeyPressed { keys } => match KeyCombo::parse(&keys) {
                Ok(combo) => vec![Event::HotkeyPressed(combo)],
                Err(problem) => {
                    log(&format!(
                        "the shell extension reported the keys `{keys}`: {problem}"
                    ));
                    Vec::new()
                }
            },
        };
        let mut outputs = Vec::new();
        for event in events {
            let effects = self.engine.handle(event);
            outputs.extend(self.carry_out(effects));
        }
        outputs
    }

    /// A window the core manages, by its number.
    fn known(&self, window: String) -> Option<WindowId> {
        let window = WindowId::new(window);
        self.managed.contains(&window).then_some(window)
    }

    /// The events of a window that opened: what the system did to it comes first, so that a
    /// window that opens in full screen is never tiled.
    fn opened(&mut self, window: &ShellWindow) -> Vec<Event> {
        let Some(info) = translate::window_info(window) else {
            return Vec::new();
        };
        self.managed.insert(info.id.clone());
        let state = translate::window_state(window.state);
        let mut events = Vec::new();
        if state != WindowState::Normal {
            events.push(Event::WindowState {
                window: info.id.clone(),
                state,
            });
        }
        events.push(Event::WindowAppeared(info));
        events
    }

    /// The events of a window whose title, application, kind or parent changed. A window that
    /// became one the core manages, as when an X11 application sets its kind after it opened,
    /// is new to the core; one that stopped being one is gone. The core takes the rest: a
    /// window that became a dialog or got a parent floats, one that became ordinary is tiled.
    fn changed(&mut self, window: &ShellWindow) -> Vec<Event> {
        let id = WindowId::new(window.id.as_str());
        let was_managed = self.managed.contains(&id);
        match translate::window_info(window) {
            Some(info) if was_managed => vec![Event::WindowChanged(info)],
            Some(_) => self.opened(window),
            None if was_managed => {
                self.managed.remove(&id);
                vec![Event::WindowGone(id)]
            }
            None => Vec::new(),
        }
    }

    /// Everything the shell shows: a scan for the core, then everything the core wants, said
    /// again, because the extension may be new and know nothing.
    fn snapshot(
        &mut self,
        monitors: &[protocol::ShellMonitor],
        windows: &[ShellWindow],
        focused: Option<String>,
    ) -> Vec<Output> {
        let Some(shell) = self.shell.as_mut() else {
            return Vec::new();
        };
        shell.ready = true;
        let infos: Vec<_> = windows.iter().filter_map(translate::window_info).collect();
        self.managed = infos.iter().map(|info| info.id.clone()).collect();
        let mut effects = Vec::new();
        // What the system did to each window comes before the scan; a window that is normal
        // again is said to be, in case it was not while the extension was away.
        for window in windows {
            let id = WindowId::new(window.id.as_str());
            if self.managed.contains(&id) {
                effects.extend(self.engine.handle(Event::WindowState {
                    window: id,
                    state: translate::window_state(window.state),
                }));
            }
        }
        let focused = focused
            .map(WindowId::new)
            .filter(|window| self.managed.contains(window));
        effects.extend(self.engine.handle(Event::Scan {
            monitors: monitors.iter().map(translate::monitor).collect(),
            windows: infos,
            focused,
        }));
        effects.extend(self.engine.resync());
        // Each effect says what must be true, so one that comes again later is said once,
        // where it comes last.
        let mut kept = Vec::with_capacity(effects.len());
        for (index, effect) in effects.iter().enumerate() {
            if !effects[index + 1..].contains(effect) {
                kept.push(effect.clone());
            }
        }
        self.carry_out(kept)
    }

    // Commands.

    /// Runs a command text from the command line. What the window manager would tell the user
    /// goes back to the command line instead: a problem as an error, a confirmation as the
    /// answer. A config that the text reloaded and that cannot be used fails it too.
    fn chain(&mut self, chain: &Chain) -> (Answer, Vec<Output>) {
        let (result, done) = self.engine.handle_chain(chain);
        let mut failed = result.is_err();
        let mut said = Vec::new();
        let mut answered = String::new();
        let mut effects = Vec::new();
        let mut reload = false;
        for effect in done {
            match effect {
                Effect::ShowMessage(text) => said.push(text),
                Effect::ReloadConfig => reload = true,
                Effect::WindowRulesApplied { changed } => {
                    answered.push_str(&rules_applied(changed));
                    answered.push('\n');
                }
                other => effects.push(other),
            }
        }
        let mut outputs = self.carry_out(effects);
        if reload {
            match (self.read_config)() {
                Ok(config) => {
                    let effects = self.engine.handle(Event::ConfigChanged(Box::new(config)));
                    outputs.extend(self.carry_out(effects));
                }
                Err(problem) => {
                    failed = true;
                    said.push(format!(
                        "the config was not reloaded: {problem}; run `udspace --check-config` \
                         to see why"
                    ));
                }
            }
        }
        let answer = Answer {
            exit: if failed { EXIT_FAILED } else { EXIT_OK },
            stderr: said.join("\n"),
            ..Answer::ok(answered)
        };
        (answer, outputs)
    }

    // Effects.

    /// The messages that carry out effects. The ones for the process itself are done here.
    /// Without an extension that is ready nothing is sent: when one is, it hears everything.
    ///
    /// The orders that act on windows go in one [`ToShell::Orders`] after the other messages,
    /// so that the extension carries them out as one step and knows which focus it caused.
    fn carry_out(&mut self, effects: Vec<Effect>) -> Vec<Output> {
        let mut messages = Vec::new();
        let mut orders = Vec::new();
        let mut queue = std::collections::VecDeque::from(effects);
        while let Some(effect) = queue.pop_front() {
            let message = match effect {
                Effect::ReloadConfig => {
                    let text = match (self.read_config)() {
                        Ok(config) => {
                            queue
                                .extend(self.engine.handle(Event::ConfigChanged(Box::new(config))));
                            "Config reloaded".to_owned()
                        }
                        Err(problem) => format!("Config has problems: {problem}"),
                    };
                    ToShell::Message { text }
                }
                Effect::WindowRulesApplied { changed } => ToShell::Message {
                    text: rules_applied(changed),
                },
                other => match translate::message(&other) {
                    Some(message) => message,
                    None => continue,
                },
            };
            if let ToShell::Message { text } = &message {
                log(text);
            }
            if message.is_order() {
                orders.push(message);
            } else {
                messages.push(message);
            }
        }
        if !orders.is_empty() {
            messages.push(ToShell::Orders { orders });
        }
        match self.shell.filter(|shell| shell.ready) {
            Some(shell) => messages
                .into_iter()
                .map(|message| Output::Send(shell.connection, message))
                .collect(),
            None => Vec::new(),
        }
    }
}

/// What `run-callback on-window-detected` confirms.
fn rules_applied(changed: usize) -> String {
    match changed {
        0 => "Window rules applied: nothing to change".to_owned(),
        1 => "Window rules applied: 1 window changed".to_owned(),
        changed => format!("Window rules applied: {changed} windows changed"),
    }
}

fn log(text: &str) {
    eprintln!("udspace: {text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session::new(Config::built_in(), Box::new(|| Ok(Config::built_in())))
    }

    fn hello(protocol: u32) -> String {
        FromShell::Hello {
            protocol,
            shell: "50.1".to_owned(),
            extension: "1".to_owned(),
        }
        .encode()
    }

    #[test]
    fn when_the_extension_says_hello_then_udspace_answers_and_asks_for_a_snapshot() {
        let mut session = session();
        let outputs = session.line(1, &hello(PROTOCOL));
        assert_eq!(
            outputs,
            vec![
                Output::Send(
                    1,
                    ToShell::Hello {
                        protocol: PROTOCOL,
                        udspace: env!("CARGO_PKG_VERSION").to_owned()
                    }
                ),
                Output::Send(1, ToShell::SendSnapshot {}),
            ]
        );
        assert!(!session.is_ready());
    }

    #[test]
    fn when_the_protocol_is_unknown_then_the_extension_is_told_why_and_disconnected() {
        let mut session = session();
        let outputs = session.line(1, &hello(PROTOCOL + 1));
        let [
            Output::Send(1, ToShell::Refuse { reason }),
            Output::Close(1),
        ] = outputs.as_slice()
        else {
            panic!("refused: {outputs:?}");
        };
        assert!(
            reason.contains(&format!("protocol {}", PROTOCOL + 1)),
            "{reason}"
        );
        assert!(session.shell.is_none());
    }

    #[test]
    fn when_the_first_line_is_not_a_hello_then_the_connection_is_refused() {
        let mut session = session();
        let outputs = session.line(1, r#"{"window_closed":{"window":"1"}}"#);
        assert!(matches!(
            outputs.as_slice(),
            [Output::Send(1, ToShell::Refuse { .. }), Output::Close(1)]
        ));
    }

    #[test]
    fn when_a_new_hello_arrives_before_the_old_connection_ended_then_the_new_one_replaces_it() {
        let mut session = session();
        session.line(1, &hello(PROTOCOL));
        let outputs = session.line(2, &hello(PROTOCOL));
        assert!(matches!(
            outputs.as_slice(),
            [
                Output::Close(1),
                Output::Send(2, ToShell::Hello { .. }),
                Output::Send(2, ToShell::SendSnapshot {})
            ]
        ));
        assert_eq!(session.shell.map(|shell| shell.connection), Some(2));
        // The end of the old connection arrives late and changes nothing.
        session.closed(1);
        assert_eq!(session.shell.map(|shell| shell.connection), Some(2));
    }

    #[test]
    fn when_the_extension_goes_away_then_another_may_connect() {
        let mut session = session();
        session.line(1, &hello(PROTOCOL));
        session.closed(1);
        let outputs = session.line(2, &hello(PROTOCOL));
        assert!(matches!(
            outputs.as_slice(),
            [
                Output::Send(2, ToShell::Hello { .. }),
                Output::Send(2, ToShell::SendSnapshot {})
            ]
        ));
    }

    #[test]
    fn when_a_line_is_not_a_message_then_it_is_left_out_and_the_connection_stays() {
        let mut session = session();
        session.line(1, &hello(PROTOCOL));
        assert_eq!(session.line(1, "{\"something_new\":{}}"), Vec::new());
        assert_eq!(session.line(1, "garbage"), Vec::new());
        assert!(session.shell.is_some());
    }

    fn shell_window(id: &str, kind: &str, title: &str) -> ShellWindow {
        ShellWindow {
            id: id.to_owned(),
            app_id: Some("org.gnome.Nautilus".to_owned()),
            wm_class: None,
            app_name: "Files".to_owned(),
            title: title.to_owned(),
            kind: kind.to_owned(),
            transient_for: None,
            frame: protocol::Frame {
                x: 0,
                y: 32,
                width: 800,
                height: 600,
            },
            state: protocol::State::Normal,
        }
    }

    fn ready_session() -> Session {
        let mut session = session();
        session.line(1, &hello(PROTOCOL));
        let snapshot = FromShell::Snapshot {
            monitors: vec![protocol::ShellMonitor {
                id: "DP-1".to_owned(),
                name: "Monitor".to_owned(),
                frame: protocol::Frame {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                usable: protocol::Frame {
                    x: 0,
                    y: 32,
                    width: 1920,
                    height: 1048,
                },
                scale: 1.0,
                primary: true,
                built_in: false,
            }],
            windows: vec![shell_window("1", "normal", "Home")],
            focused: Some("1".to_owned()),
        };
        session.line(1, &snapshot.encode());
        assert!(session.is_ready());
        session
    }

    fn info<'a>(session: &'a Session, id: &str) -> Option<&'a udspace_core::engine::WindowInfo> {
        session
            .engine()
            .windows()
            .find(|info| info.id.as_str() == id)
    }

    fn list_windows(session: &Session) -> String {
        query::answer(
            session.engine(),
            query::parse(&["list-windows".to_owned(), "--json".to_owned()])
                .and_then(Result::ok)
                .map(|(query, _)| query)
                .expect("a query"),
            true,
        )
    }

    fn changed(session: &mut Session, window: ShellWindow) {
        session.line(1, &FromShell::WindowChanged { window }.encode());
    }

    #[test]
    fn when_the_title_of_a_window_changes_then_the_core_knows_the_new_one() {
        let mut session = ready_session();
        changed(&mut session, shell_window("1", "normal", "Documents"));
        let info = info(&session, "1");
        assert_eq!(info.map(|info| info.title.as_str()), Some("Documents"));
    }

    #[test]
    fn when_a_window_changes_then_its_frame_is_the_one_the_core_knows() {
        let mut session = ready_session();
        let before = info(&session, "1").map(|info| info.frame);
        let mut window = shell_window("1", "normal", "Documents");
        window.frame.width = 1;
        changed(&mut session, window);
        assert_eq!(info(&session, "1").map(|info| info.frame), before);
    }

    #[test]
    fn when_a_window_gets_a_parent_then_it_floats_and_when_it_loses_it_it_is_tiled() {
        let mut session = ready_session();
        let floating = |session: &Session| {
            let windows: serde_json::Value =
                serde_json::from_str(&list_windows(session)).expect("JSON");
            windows[0]["floating"] == true
        };
        let mut window = shell_window("1", "normal", "Home");
        window.transient_for = Some("9".to_owned());
        changed(&mut session, window.clone());
        assert!(floating(&session));
        window.transient_for = None;
        changed(&mut session, window);
        assert!(!floating(&session));
    }

    #[test]
    fn when_a_window_becomes_a_menu_then_it_is_gone_and_when_it_becomes_ordinary_it_is_new() {
        let mut session = ready_session();
        changed(&mut session, shell_window("1", "popup_menu", "Home"));
        assert!(info(&session, "1").is_none());
        changed(&mut session, shell_window("1", "normal", "Home"));
        assert!(info(&session, "1").is_some());
    }

    #[test]
    fn when_a_window_is_maximized_then_it_stays_in_the_layout() {
        let mut session = ready_session();
        let line = FromShell::WindowState {
            window: "1".to_owned(),
            state: protocol::State::Maximized,
        }
        .encode();
        session.line(1, &line);
        assert_eq!(
            line,
            r#"{"window_state":{"window":"1","state":"maximized"}}"#
        );
        assert!(info(&session, "1").is_some());
    }

    #[test]
    fn when_a_step_has_orders_then_they_go_together_after_the_other_messages() {
        let mut session = ready_session();
        let window = |id: &str| WindowId::new(id);
        let outputs = session.carry_out(vec![
            Effect::Hide(window("2")),
            Effect::ShowMessage("hello".to_owned()),
            Effect::Show(window("1")),
            Effect::Focus(window("1")),
        ]);
        let id = |id: &str| id.to_owned();
        assert_eq!(
            outputs,
            vec![
                Output::Send(1, ToShell::Message { text: id("hello") }),
                Output::Send(
                    1,
                    ToShell::Orders {
                        orders: vec![
                            ToShell::Hide { window: id("2") },
                            ToShell::Show { window: id("1") },
                            ToShell::Focus { window: id("1") },
                        ]
                    }
                ),
            ]
        );
        assert_eq!(session.carry_out(Vec::new()), Vec::new(), "no empty batch");
    }

    #[test]
    fn when_a_monitor_does_not_say_its_scale_then_it_is_one() {
        let line = r#"{"monitors_changed":{"monitors":[{"id":"DP-1","name":"","frame":{"x":0,"y":0,"width":1,"height":1},"usable":{"x":0,"y":0,"width":1,"height":1},"primary":true,"built_in":false}]}}"#;
        let Ok(FromShell::MonitorsChanged { monitors }) = FromShell::decode(line) else {
            panic!("the line decodes");
        };
        assert!((monitors[0].scale - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn when_a_bound_key_is_pressed_then_its_command_runs_and_a_new_mode_binds_its_own_keys() {
        let mut session = ready_session();
        let press = |session: &mut Session, keys: &str| {
            session.line(
                1,
                &FromShell::KeyPressed {
                    keys: keys.to_owned(),
                }
                .encode(),
            )
        };
        let outputs = press(&mut session, "alt-shift-semicolon");
        let bound: Vec<_> = outputs
            .iter()
            .filter_map(|output| match output {
                Output::Send(1, ToShell::BindKeys { keys }) => Some(keys),
                _ => None,
            })
            .collect();
        let [keys] = bound.as_slice() else {
            panic!("the keys of the service mode are bound: {outputs:?}");
        };
        assert!(keys.contains(&"esc".to_owned()), "{keys:?}");
        assert!(!keys.contains(&"alt-h".to_owned()), "{keys:?}");

        press(&mut session, "esc");
        let outputs = press(&mut session, "alt-2");
        assert!(
            outputs.iter().any(|output| matches!(
                output,
                Output::Send(1, ToShell::Orders { orders })
                    if orders.contains(&ToShell::Hide { window: "1".to_owned() })
            )),
            "workspace 2 hides the window of workspace 1: {outputs:?}"
        );
        assert_eq!(press(&mut session, "alt-nothing"), Vec::new());
    }

    #[test]
    fn when_a_command_runs_without_an_extension_then_it_answers_and_sends_nothing() {
        let mut session = session();
        let (answer, outputs) = session.command(&["workspace".to_owned(), "2".to_owned()]);
        assert_eq!(answer.exit, EXIT_OK, "{answer:?}");
        assert_eq!(outputs, Vec::new());
        let (answer, _) = session.command(&["list-workspaces".to_owned()]);
        assert!(answer.stdout.contains('2'), "{answer:?}");
    }

    #[test]
    fn when_the_config_cannot_be_reloaded_from_the_command_line_then_the_command_fails() {
        let mut session = Session::new(
            Config::built_in(),
            Box::new(|| Err("line 1: broken".to_owned())),
        );
        let (answer, _) = session.command(&["reload-config".to_owned()]);
        assert_eq!(answer.exit, EXIT_FAILED);
        assert!(answer.stderr.contains("line 1: broken"), "{answer:?}");
    }
}
