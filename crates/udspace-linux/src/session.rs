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

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use udspace_core::command::{Chain, Command};
use udspace_core::config::Config;
use udspace_core::engine::{Capabilities, Effect, Engine, Event, WindowState};
use udspace_core::ipc::{Answer, EXIT_FAILED, EXIT_OK};
use udspace_core::keys::KeyCombo;
use udspace_core::menu::{self, DOCS, RELEASE_NOTES, Status};
use udspace_core::query;
use udspace_core::report::{self, System};
use udspace_core::saved::{self, Saved};
use udspace_core::tree::WindowId;

use crate::protocol::{self, FromShell, Greeting, MenuAction, PROTOCOL, ShellWindow, ToShell};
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
    /// End UDSpace: the user chose to quit.
    Stop,
}

/// Reads the config file again. Returns a sentence for the user when the file cannot be used.
pub type ReadConfig = Box<dyn FnMut() -> Result<Config, String> + Send>;

/// Makes sure the config file is there to be edited, writing the built-in config into a new
/// one, and returns its path. Returns a sentence for the user when it cannot.
pub type ConfigFile = Box<dyn FnMut() -> Result<PathBuf, String> + Send>;

/// Writes the layout down, to keep it across a restart.
pub type SaveLayout = Box<dyn FnMut(&Saved) + Send>;

/// Makes the start at login agree with the setting `start-at-login`. Returns a sentence for the
/// user when it cannot.
pub type StartAtLogin = Box<dyn FnMut(bool) -> Option<String> + Send>;

/// What the user is told while a config file cannot be used.
const CONFIG_PROBLEM: &str = "config";
/// What the user is told while UDSpace cannot be set to start at login as the config says.
const LOGIN_PROBLEM: &str = "login";

/// How long after a change the layout is written down. Changes in that time, as the steps of
/// one command or a burst of reports, are written together. UDSpace does not catch the signal
/// that stops it, so this is also about the most it can lose when it is stopped: short.
pub const SAVE_AFTER: Duration = Duration::from_millis(300);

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
    /// Whether the extension was told to report where the pointer comes to rest, or `None`
    /// when it was not told yet on this connection.
    following: Option<bool>,
    /// The window the user holds with the pointer, by the reports of the extension.
    held: Option<WindowId>,
    /// Whether UDSpace arranges windows; the user can pause it from the menu.
    enabled: bool,
    /// What the user should know about, by kind, shown in the menu.
    problems: BTreeMap<&'static str, String>,
    /// The problems that were in the menu when the user last opened it.
    seen: Vec<String>,
    /// The status last sent on this connection of the extension.
    shown: Option<ToShell>,
    /// Gives the config file to open from the menu.
    config_file: ConfigFile,
    /// Whether a snapshot was taken in: before it the core knows no window, and the layout is
    /// not written down, so that the saved one is not lost.
    scanned: bool,
    /// The names of the workspaces of the layout UDSpace started with. The core leaves an empty
    /// workspace that is not shown out of the layout it saves; one of these is kept in the file
    /// with its monitor, so that a login, which starts without windows, does not lose it.
    restored: Vec<String>,
    /// Writes the layout down.
    save: SaveLayout,
    /// The layout as last looked at.
    kept: Option<Saved>,
    /// When to write the layout down, if it changed since it was written.
    save_at: Option<Instant>,
    /// Makes the start at login agree with the setting.
    start_at_login: StartAtLogin,
    /// The setting `start-at-login` as last applied.
    login_applied: Option<bool>,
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
            following: None,
            held: None,
            enabled: true,
            problems: BTreeMap::new(),
            seen: Vec::new(),
            shown: None,
            config_file: Box::new(|| {
                Err(
                    "UDSpace cannot find the config directory: set HOME or XDG_CONFIG_HOME to \
                     an absolute path"
                        .to_owned(),
                )
            }),
            scanned: false,
            restored: Vec::new(),
            save: Box::new(|_| {}),
            kept: None,
            save_at: None,
            start_at_login: Box::new(|_| None),
            login_applied: None,
        }
    }

    /// Builds `saved`, the layout of the last run, out of the windows of the first snapshot.
    #[must_use]
    pub fn with_layout(mut self, saved: Saved) -> Self {
        self.restored = saved
            .workspaces
            .iter()
            .map(|workspace| workspace.name.clone())
            .collect();
        self.engine.restore(saved);
        self
    }

    /// Writes the layout down with `save`, a moment after it changed: see
    /// [`Session::keep_layout`].
    #[must_use]
    pub fn with_save(mut self, save: SaveLayout) -> Self {
        self.save = save;
        self
    }

    /// Makes the start at login agree with the setting `start-at-login` with `start_at_login`:
    /// now, and whenever a reloaded config changes the setting. What it cannot do is shown in
    /// the menu.
    #[must_use]
    pub fn with_start_at_login(mut self, start_at_login: StartAtLogin) -> Self {
        self.start_at_login = start_at_login;
        self.login_applied = None;
        self.apply_start_at_login();
        self
    }

    /// Writes the layout down [`SAVE_AFTER`] after it changed, or `at_once`; `now` is the time.
    /// Nothing is written before the first snapshot, so that the layout of the last run stays.
    /// Returns when to call again, while a change waits to be written.
    pub fn keep_layout(&mut self, now: Instant, at_once: bool) -> Option<Instant> {
        if !self.scanned {
            return None;
        }
        let layout = self.layout();
        if self.kept.as_ref() != Some(&layout) {
            self.kept = Some(layout);
            self.save_at.get_or_insert(now + SAVE_AFTER);
        }
        if self.save_at.is_some_and(|at| at_once || now >= at) {
            self.save_at = None;
            if let Some(layout) = &self.kept {
                (self.save)(layout);
            }
        }
        self.save_at
    }

    /// The layout to write down: the one of the core, and each workspace UDSpace started with
    /// that the core left out because it is empty and not shown, with the monitor it belongs to
    /// now.
    fn layout(&self) -> Saved {
        let mut layout = self.engine.saved();
        for name in &self.restored {
            if layout.workspaces.iter().any(|kept| &kept.name == name) {
                continue;
            }
            let Some(workspace) = self.engine.tree().workspace(name) else {
                continue;
            };
            let Some(monitor) = self.engine.monitors().home_of(workspace) else {
                continue;
            };
            layout.workspaces.push(saved::Workspace {
                name: name.clone(),
                monitor: Some(monitor.as_str().to_owned()),
                shown: false,
                root: saved::Node::Container {
                    layout: "tiles".to_owned(),
                    orientation: "horizontal".to_owned(),
                    weight: 1.0,
                    children: Vec::new(),
                },
                floating: Vec::new(),
            });
        }
        layout
    }

    /// Makes the start at login agree with the setting, when it changed since it was applied.
    /// Not while the config file could not be used: the setting of the built-in config is not
    /// the user's.
    fn apply_start_at_login(&mut self) {
        let start = self.engine.config().start_at_login;
        if self.login_applied == Some(start) || self.problems.contains_key(CONFIG_PROBLEM) {
            return;
        }
        self.login_applied = Some(start);
        match (self.start_at_login)(start) {
            Some(problem) => {
                log(&problem);
                self.problems.insert(LOGIN_PROBLEM, problem);
            }
            None => {
                self.problems.remove(LOGIN_PROBLEM);
            }
        }
    }

    /// Opens `config_file` when the user chooses to open the config from the menu.
    #[must_use]
    pub fn with_config_file(mut self, config_file: ConfigFile) -> Self {
        self.config_file = config_file;
        self
    }

    /// The config file could not be used when UDSpace started: the menu says so until a
    /// config is loaded.
    pub fn config_not_loaded(&mut self, problem: &str) {
        self.problems.insert(
            CONFIG_PROBLEM,
            format!(
                "The config was not loaded: {problem}. UDSpace uses its built-in config; run \
                 `udspace --check-config` in a terminal to see why."
            ),
        );
    }

    /// Whether UDSpace arranges windows, or the user paused it.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.enabled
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
        let outputs = match self.shell {
            Some(shell) if shell.connection == connection => self.report(line),
            _ => self.greet(connection, line),
        };
        self.with_status(outputs)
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
        let (answer, outputs) = self.run_command(words);
        (answer, self.with_status(outputs))
    }

    fn run_command(&mut self, words: &[String]) -> (Answer, Vec<Output>) {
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
        let outputs = self.reload();
        self.with_status(outputs)
    }

    /// Runs the `reload-config` command.
    fn reload(&mut self) -> Vec<Output> {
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
                self.following = None;
                self.shown = None;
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
            FromShell::MenuOpened {} => {
                self.seen = self.problems.values().cloned().collect();
                return Vec::new();
            }
            FromShell::MenuChosen { action } => return self.chosen(action),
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
            message @ (FromShell::WindowGrabbed { .. }
            | FromShell::WindowReleased { .. }
            | FromShell::PointerRested { .. }) => self.pointer(message),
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

    /// The events of what the user did with the pointer.
    fn pointer(&mut self, message: FromShell) -> Vec<Event> {
        match message {
            // A window the core does not manage leaves the record of the held one alone.
            FromShell::WindowGrabbed { window } => {
                let Some(window) = self.known(window) else {
                    return Vec::new();
                };
                self.held = Some(window.clone());
                vec![Event::WindowGrabbed(window)]
            }
            // The frame the window was left at comes first: what the drag means is read from it.
            FromShell::WindowReleased {
                window,
                frame,
                x,
                y,
            } => {
                let Some(window) = self.known(window) else {
                    return Vec::new();
                };
                if self.held.as_ref() == Some(&window) {
                    self.held = None;
                }
                vec![
                    Event::WindowMoved {
                        window: window.clone(),
                        frame: frame.into(),
                    },
                    Event::WindowReleased {
                        window,
                        pointer: (x, y),
                    },
                ]
            }
            // The window the core names gets focus only when it is the one in front there.
            FromShell::PointerRested { x, y, window } => self
                .engine
                .window_under((x, y))
                .filter(|under| window.as_deref() == Some(under.as_str()))
                .map(Event::PointerOver)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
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
        self.scanned = true;
        let mut effects = Vec::new();
        // A window held when the last extension went away is never reported as let go: it is let
        // go now, with the pointer nowhere, so it changes nothing unless an edge was pulled.
        if let Some(window) = self.held.take() {
            effects.extend(self.engine.handle(Event::WindowReleased {
                window,
                pointer: (i32::MIN, i32::MIN),
            }));
        }
        let infos: Vec<_> = windows.iter().filter_map(translate::window_info).collect();
        self.managed = infos.iter().map(|info| info.id.clone()).collect();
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
                    self.problems.remove(CONFIG_PROBLEM);
                    let effects = self.engine.handle(Event::ConfigChanged(Box::new(config)));
                    outputs.extend(self.carry_out(effects));
                }
                Err(problem) => {
                    self.not_reloaded(&problem);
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
                            self.problems.remove(CONFIG_PROBLEM);
                            queue
                                .extend(self.engine.handle(Event::ConfigChanged(Box::new(config))));
                            "Config reloaded".to_owned()
                        }
                        Err(problem) => {
                            self.not_reloaded(&problem);
                            format!("Config has problems: {problem}")
                        }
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
        // While paused, UDSpace keeps track of everything and touches nothing.
        if !self.enabled {
            orders.clear();
            messages.retain(|message| matches!(message, ToShell::Message { .. }));
        }
        if !orders.is_empty() {
            messages.push(ToShell::Orders { orders });
        }
        self.send(messages)
    }

    /// Sends messages to the extension, after whether to follow the pointer when that changed.
    /// Without an extension that is ready nothing is sent.
    fn send(&mut self, messages: Vec<ToShell>) -> Vec<Output> {
        match self.shell.filter(|shell| shell.ready) {
            Some(shell) => self
                .follow_pointer()
                .into_iter()
                .chain(messages)
                .map(|message| Output::Send(shell.connection, message))
                .collect(),
            None => Vec::new(),
        }
    }

    /// The config was read again and cannot be used: the menu says so until a config loads.
    fn not_reloaded(&mut self, problem: &str) {
        self.problems.insert(
            CONFIG_PROBLEM,
            format!(
                "The config was not reloaded: {problem}. Run `udspace --check-config` in a \
                 terminal to see why."
            ),
        );
    }

    /// `outputs`, followed by what the top-bar icon shows when that changed.
    fn with_status(&mut self, mut outputs: Vec<Output>) -> Vec<Output> {
        // A reloaded config can change the setting.
        self.apply_start_at_login();
        let problems = self.problems.values().cloned().collect();
        let status = Status::of(&self.engine, self.enabled, problems);
        // Also while no extension is there: a message that is over and comes back is unread.
        status.forget_seen_that_are_over(&mut self.seen);
        let Some(shell) = self.shell.filter(|shell| shell.ready) else {
            return outputs;
        };
        if outputs.contains(&Output::Stop) {
            return outputs;
        }
        let status = translate::status(&status, &self.seen);
        if self.shown.as_ref() != Some(&status) {
            self.shown = Some(status.clone());
            outputs.push(Output::Send(shell.connection, status));
        }
        outputs
    }

    // The menu of the top-bar icon.

    /// Does what the line of the menu the user chose stands for.
    fn chosen(&mut self, action: MenuAction) -> Vec<Output> {
        match action {
            MenuAction::Workspace { name } => {
                let effects = self.engine.handle(Event::Command(Command::Workspace(name)));
                self.carry_out(effects)
            }
            MenuAction::FocusWindow { window } => {
                let window = WindowId::new(window);
                let effects = menu::focus_window(&mut self.engine, &window);
                self.carry_out(effects)
            }
            MenuAction::SetEnabled { enabled } => self.set_enabled(enabled),
            MenuAction::ReloadConfig {} => self.reload(),
            MenuAction::OpenConfig {} => {
                let message = match (self.config_file)() {
                    Ok(path) => ToShell::OpenFile {
                        path: path.display().to_string(),
                    },
                    Err(problem) => {
                        log(&problem);
                        ToShell::Message { text: problem }
                    }
                };
                self.send(vec![message])
            }
            MenuAction::OpenDocs {} => self.send(vec![ToShell::OpenUrl {
                url: DOCS.to_owned(),
            }]),
            MenuAction::OpenReleaseNotes {} => self.send(vec![ToShell::OpenUrl {
                url: RELEASE_NOTES.to_owned(),
            }]),
            MenuAction::ReportProblem {} => {
                let messages: Vec<String> = self.problems.values().cloned().collect();
                let url = report::issue_url(&self.engine, &messages, &linux_system());
                self.send(vec![ToShell::OpenUrl { url }])
            }
            MenuAction::Quit {} => {
                log("the user chose to quit");
                vec![Output::Stop]
            }
        }
    }

    /// Pauses or resumes arranging windows. Paused, the extension shows every window it hid,
    /// gives back every key combination and stops reading the pointer, and UDSpace keeps track
    /// of the windows without touching them. Resumed, everything is said again.
    fn set_enabled(&mut self, enabled: bool) -> Vec<Output> {
        if enabled == self.enabled {
            return Vec::new();
        }
        self.enabled = enabled;
        log(if enabled { "resumed" } else { "paused" });
        if enabled {
            let mut effects = vec![Effect::ShowMessage("Resumed".to_owned())];
            effects.extend(self.engine.resync());
            return self.carry_out(effects);
        }
        let shows = self
            .managed
            .iter()
            .map(|window| ToShell::Show {
                window: window.as_str().to_owned(),
            })
            .collect::<Vec<_>>();
        let mut messages = vec![
            ToShell::Message {
                text: "Paused".to_owned(),
            },
            ToShell::BindKeys { keys: Vec::new() },
        ];
        if !shows.is_empty() {
            messages.push(ToShell::Orders { orders: shows });
        }
        self.send(messages)
    }

    /// The message that tells the extension whether to report where the pointer comes to rest,
    /// when that is not what it was told last: with `focus-follows-mouse` on and UDSpace not
    /// paused.
    fn follow_pointer(&mut self) -> Option<ToShell> {
        let enabled = self.engine.config().focus_follows_mouse && self.enabled;
        if self.following == Some(enabled) {
            return None;
        }
        self.following = Some(enabled);
        Some(ToShell::FollowPointer { enabled })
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

/// The system, for a report of a problem: the name of the distribution from
/// `/etc/os-release`, and the home folder.
fn linux_system() -> System {
    let name = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("PRETTY_NAME="))
                .map(|name| name.trim_matches('"').to_owned())
        })
        .unwrap_or_else(|| "Linux".to_owned());
    System {
        name,
        home: std::env::var("HOME").ok(),
    }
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

    /// A session with windows 1 and 2 side by side on a monitor of 1920 by 1048 usable points,
    /// and the config `config`.
    fn two_windows(config: &str) -> Session {
        let config = Config::parse(config).expect("the config of the test is valid");
        let reread = config.clone();
        let mut session = Session::new(config, Box::new(move || Ok(reread.clone())));
        session.line(1, &hello(PROTOCOL));
        let snapshot = FromShell::Snapshot {
            monitors: vec![protocol::ShellMonitor {
                id: "DP-1".to_owned(),
                name: "Monitor".to_owned(),
                frame: frame(0, 0, 1920, 1080),
                usable: frame(0, 32, 1920, 1048),
                scale: 1.0,
                primary: true,
                built_in: false,
            }],
            windows: vec![
                shell_window("1", "normal", "One"),
                shell_window("2", "normal", "Two"),
            ],
            focused: Some("1".to_owned()),
        };
        session.line(1, &snapshot.encode());
        assert!(session.is_ready());
        session
    }

    fn frame(x: i32, y: i32, width: i32, height: i32) -> protocol::Frame {
        protocol::Frame {
            x,
            y,
            width,
            height,
        }
    }

    /// The frames the outputs ask for, by window.
    fn frames(outputs: &[Output]) -> std::collections::BTreeMap<String, protocol::Frame> {
        outputs
            .iter()
            .filter_map(|output| match output {
                Output::Send(_, ToShell::Orders { orders }) => Some(orders),
                _ => None,
            })
            .flatten()
            .filter_map(|order| match order {
                ToShell::SetFrame { window, frame } => Some((window.clone(), *frame)),
                _ => None,
            })
            .collect()
    }

    fn grab(session: &mut Session, window: &str) -> Vec<Output> {
        session.line(
            1,
            &FromShell::WindowGrabbed {
                window: window.to_owned(),
            }
            .encode(),
        )
    }

    fn release(
        session: &mut Session,
        window: &str,
        frame: protocol::Frame,
        (x, y): (i32, i32),
    ) -> Vec<Output> {
        session.line(
            1,
            &FromShell::WindowReleased {
                window: window.to_owned(),
                frame,
                x,
                y,
            }
            .encode(),
        )
    }

    #[test]
    fn when_a_tiled_window_is_dropped_on_another_then_the_two_change_places() {
        let mut session = two_windows("");
        assert_eq!(grab(&mut session, "1"), Vec::new());
        // While it is held, a new frame of the window is left alone.
        let moved = session.line(
            1,
            &FromShell::WindowFrame {
                window: "1".to_owned(),
                frame: frame(700, 100, 960, 1048),
            }
            .encode(),
        );
        assert!(!frames(&moved).contains_key("1"), "{moved:?}");
        let outputs = release(&mut session, "1", frame(900, 100, 960, 1048), (1500, 500));
        let frames = frames(&outputs);
        assert_eq!(
            frames.get("1"),
            Some(&frame(960, 32, 960, 1048)),
            "{outputs:?}"
        );
        assert_eq!(
            frames.get("2"),
            Some(&frame(0, 32, 960, 1048)),
            "{outputs:?}"
        );
    }

    #[test]
    fn when_the_edge_of_a_tiled_window_is_pulled_then_its_neighbour_gives_the_room() {
        let mut session = two_windows("");
        grab(&mut session, "1");
        let outputs = release(&mut session, "1", frame(0, 32, 1160, 1048), (1160, 500));
        let frames = frames(&outputs);
        // The window keeps the frame it was left at; its neighbour gives the room.
        assert_eq!(
            frames.get("2"),
            Some(&frame(1160, 32, 760, 1048)),
            "{outputs:?}"
        );
        assert_eq!(frames.get("1"), None, "{outputs:?}");
    }

    #[test]
    fn when_the_extension_goes_away_while_a_window_is_held_then_it_is_let_go_at_the_snapshot() {
        let mut session = two_windows("");
        grab(&mut session, "1");
        // A window the core does not manage, taken meanwhile, does not make it forget.
        assert_eq!(grab(&mut session, "9"), Vec::new());
        session.closed(1);
        session.line(1, &hello(PROTOCOL));
        let mut moved = shell_window("1", "normal", "One");
        moved.frame = frame(700, 100, 960, 1048);
        let snapshot = FromShell::Snapshot {
            monitors: vec![protocol::ShellMonitor {
                id: "DP-1".to_owned(),
                name: "Monitor".to_owned(),
                frame: frame(0, 0, 1920, 1080),
                usable: frame(0, 32, 1920, 1048),
                scale: 1.0,
                primary: true,
                built_in: false,
            }],
            windows: vec![moved, shell_window("2", "normal", "Two")],
            focused: Some("1".to_owned()),
        };
        let outputs = session.line(1, &snapshot.encode());
        // It goes back into its place, and the next grab is taken.
        assert_eq!(
            frames(&outputs).get("1"),
            Some(&frame(0, 32, 960, 1048)),
            "{outputs:?}"
        );
        grab(&mut session, "1");
        let outputs = release(&mut session, "1", frame(900, 100, 960, 1048), (1500, 500));
        assert_eq!(
            frames(&outputs).get("1"),
            Some(&frame(960, 32, 960, 1048)),
            "{outputs:?}"
        );
    }

    #[test]
    fn when_a_window_that_was_not_grabbed_is_released_then_it_goes_back() {
        let mut session = two_windows("");
        let outputs = release(&mut session, "1", frame(900, 100, 960, 1048), (1500, 500));
        assert_eq!(frames(&outputs).get("2"), None, "{outputs:?}");
        assert_eq!(
            release(&mut session, "9", frame(0, 0, 1, 1), (0, 0)),
            Vec::new()
        );
    }

    fn rested(session: &mut Session, (x, y): (i32, i32), window: Option<&str>) -> Vec<Output> {
        session.line(
            1,
            &FromShell::PointerRested {
                x,
                y,
                window: window.map(str::to_owned),
            }
            .encode(),
        )
    }

    fn focused(outputs: &[Output]) -> Option<&str> {
        outputs
            .iter()
            .filter_map(|output| match output {
                Output::Send(_, ToShell::Orders { orders }) => Some(orders),
                _ => None,
            })
            .flatten()
            .find_map(|order| match order {
                ToShell::Focus { window } => Some(window.as_str()),
                _ => None,
            })
    }

    const FOLLOW: &str = "[focus-follows-mouse]\nenabled = true\n";

    #[test]
    fn when_the_pointer_rests_on_a_window_with_focus_follows_mouse_then_it_gets_focus() {
        let mut session = two_windows(FOLLOW);
        let outputs = rested(&mut session, (1500, 500), Some("2"));
        assert_eq!(focused(&outputs), Some("2"), "{outputs:?}");
    }

    #[test]
    fn when_another_window_is_in_front_where_the_pointer_rests_then_focus_stays() {
        let mut session = two_windows(FOLLOW);
        assert_eq!(rested(&mut session, (1500, 500), Some("7")), Vec::new());
        assert_eq!(rested(&mut session, (1500, 500), None), Vec::new());
        // Over the window that has focus already, nothing changes.
        assert_eq!(rested(&mut session, (100, 500), Some("1")), Vec::new());
    }

    #[test]
    fn when_focus_follows_mouse_is_off_then_a_resting_pointer_changes_nothing() {
        let mut session = two_windows("");
        assert_eq!(rested(&mut session, (1500, 500), Some("2")), Vec::new());
    }

    #[test]
    fn when_a_window_is_held_then_a_resting_pointer_changes_nothing() {
        let mut session = two_windows(FOLLOW);
        grab(&mut session, "1");
        assert_eq!(rested(&mut session, (1500, 500), Some("2")), Vec::new());
    }

    #[test]
    fn when_the_extension_is_ready_then_it_is_told_whether_to_follow_the_pointer() {
        let follow = |outputs: &[Output]| {
            outputs
                .iter()
                .filter_map(|output| match output {
                    Output::Send(_, ToShell::FollowPointer { enabled }) => Some(*enabled),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut session = session();
        session.line(1, &hello(PROTOCOL));
        let snapshot = FromShell::Snapshot {
            monitors: Vec::new(),
            windows: Vec::new(),
            focused: None,
        };
        assert_eq!(follow(&session.line(1, &snapshot.encode())), vec![false]);
        // Said once on a connection, and again on the next one.
        assert_eq!(follow(&session.config_file_changed()), Vec::<bool>::new());
        session.line(2, &hello(PROTOCOL));
        assert_eq!(follow(&session.line(2, &snapshot.encode())), vec![false]);

        // The config turns it on.
        let mut session = Session::new(
            Config::built_in(),
            Box::new(|| Config::parse(FOLLOW).map_err(|error| format!("{error:?}"))),
        );
        session.line(1, &hello(PROTOCOL));
        session.line(1, &snapshot.encode());
        assert_eq!(follow(&session.config_file_changed()), vec![true]);
    }

    /// The last status the outputs send.
    fn status(outputs: &[Output]) -> Option<(String, bool, Vec<protocol::MenuEntry>)> {
        outputs.iter().rev().find_map(|output| match output {
            Output::Send(_, ToShell::Status { text, paused, menu }) => {
                Some((text.clone(), *paused, menu.clone()))
            }
            _ => None,
        })
    }

    fn choose(session: &mut Session, action: MenuAction) -> Vec<Output> {
        session.line(1, &FromShell::MenuChosen { action }.encode())
    }

    #[test]
    fn when_the_snapshot_arrives_then_the_top_bar_gets_the_status_once() {
        let mut session = session();
        session.line(1, &hello(PROTOCOL));
        let snapshot = FromShell::Snapshot {
            monitors: Vec::new(),
            windows: Vec::new(),
            focused: None,
        };
        let outputs = session.line(1, &snapshot.encode());
        let (text, paused, menu) = status(&outputs).expect("a status");
        assert_eq!(text, "1");
        assert!(!paused);
        assert_eq!(
            menu.first(),
            Some(&protocol::MenuEntry::Item {
                title: format!("UDSpace {} · arranging", env!("CARGO_PKG_VERSION")),
                action: protocol::MenuAction::OpenReleaseNotes {},
                checked: false,
            })
        );
        // The status did not change: it is not sent again.
        assert_eq!(status(&session.config_file_changed()), None);
    }

    #[test]
    fn when_the_config_cannot_be_reloaded_then_the_menu_says_so_until_it_is_read() {
        let broken = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let reading = std::sync::Arc::clone(&broken);
        let mut session = Session::new(
            Config::built_in(),
            Box::new(move || {
                if reading.load(std::sync::atomic::Ordering::SeqCst) {
                    Err("line 1: broken".to_owned())
                } else {
                    Ok(Config::built_in())
                }
            }),
        );
        session.line(1, &hello(PROTOCOL));
        let snapshot = FromShell::Snapshot {
            monitors: Vec::new(),
            windows: Vec::new(),
            focused: None,
        };
        session.line(1, &snapshot.encode());
        let (text, _, menu) = status(&session.config_file_changed()).expect("a status");
        assert_eq!(text, "1 !");
        assert!(
            menu.iter().any(|entry| matches!(entry,
                protocol::MenuEntry::Text { text } if text.contains("line 1: broken"))),
            "{menu:?}"
        );
        // Opening the menu reads the message; it stays in the menu.
        let (text, _, menu) = status(&session.line(1, r#"{"menu_opened":{}}"#)).expect("a status");
        assert_eq!(text, "1");
        assert!(
            menu.iter()
                .any(|entry| matches!(entry, protocol::MenuEntry::Text { text } if text.contains("broken"))),
            "{menu:?}"
        );
        broken.store(false, std::sync::atomic::Ordering::SeqCst);
        let (_, _, menu) =
            status(&choose(&mut session, MenuAction::ReloadConfig {})).expect("a status");
        assert!(
            !menu.iter().any(|entry| matches!(entry,
                protocol::MenuEntry::Text { text } if text.contains("broken"))),
            "{menu:?}"
        );
    }

    #[test]
    fn when_the_same_config_problem_comes_back_after_it_was_read_then_it_is_marked_again() {
        let broken = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let reading = std::sync::Arc::clone(&broken);
        let mut session = Session::new(
            Config::built_in(),
            Box::new(move || {
                if reading.load(std::sync::atomic::Ordering::SeqCst) {
                    Err("line 1: broken".to_owned())
                } else {
                    Ok(Config::built_in())
                }
            }),
        );
        session.line(1, &hello(PROTOCOL));
        let snapshot = FromShell::Snapshot {
            monitors: Vec::new(),
            windows: Vec::new(),
            focused: None,
        };
        session.line(1, &snapshot.encode());
        let text = |outputs: &[Output]| status(outputs).map(|(text, _, _)| text);
        assert_eq!(text(&session.config_file_changed()).as_deref(), Some("1 !"));
        assert_eq!(
            text(&session.line(1, r#"{"menu_opened":{}}"#)).as_deref(),
            Some("1")
        );
        broken.store(false, std::sync::atomic::Ordering::SeqCst);
        session.config_file_changed();
        broken.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(text(&session.config_file_changed()).as_deref(), Some("1 !"));
    }

    #[test]
    fn when_the_config_was_not_loaded_at_the_start_then_the_menu_says_so() {
        let mut session = session();
        session.config_not_loaded("line 2: unknown key");
        session.line(1, &hello(PROTOCOL));
        let snapshot = FromShell::Snapshot {
            monitors: Vec::new(),
            windows: Vec::new(),
            focused: None,
        };
        let (text, _, menu) = status(&session.line(1, &snapshot.encode())).expect("a status");
        assert_eq!(text, "1 !");
        assert!(
            menu.iter().any(|entry| matches!(entry,
                protocol::MenuEntry::Text { text } if text.contains("line 2: unknown key")
                    && text.contains("built-in config"))),
            "{menu:?}"
        );
    }

    #[test]
    fn when_the_config_the_docs_or_the_release_notes_are_chosen_then_the_extension_opens_them() {
        let mut session = ready_session().with_config_file(Box::new(|| {
            Ok(std::path::PathBuf::from(
                "/home/u/.config/udspace/udspace.toml",
            ))
        }));
        assert_eq!(
            choose(&mut session, MenuAction::OpenConfig {}),
            vec![Output::Send(
                1,
                ToShell::OpenFile {
                    path: "/home/u/.config/udspace/udspace.toml".to_owned()
                }
            )]
        );
        assert_eq!(
            choose(&mut session, MenuAction::OpenDocs {}),
            vec![Output::Send(
                1,
                ToShell::OpenUrl {
                    url: DOCS.to_owned()
                }
            )]
        );
        assert_eq!(
            choose(&mut session, MenuAction::OpenReleaseNotes {}),
            vec![Output::Send(
                1,
                ToShell::OpenUrl {
                    url: RELEASE_NOTES.to_owned()
                }
            )]
        );
        let report = choose(&mut session, MenuAction::ReportProblem {});
        assert!(
            matches!(
                report.as_slice(),
                [Output::Send(1, ToShell::OpenUrl { url })] if url.contains("/issues/new?body=")
            ),
            "{report:?}"
        );
        let mut session =
            ready_session().with_config_file(Box::new(|| Err("cannot create the file".to_owned())));
        assert_eq!(
            choose(&mut session, MenuAction::OpenConfig {}),
            vec![Output::Send(
                1,
                ToShell::Message {
                    text: "cannot create the file".to_owned()
                }
            )]
        );
    }

    #[test]
    fn when_quit_is_chosen_then_udspace_stops() {
        let mut session = ready_session();
        assert_eq!(
            choose(&mut session, MenuAction::Quit {}),
            vec![Output::Stop]
        );
    }

    #[test]
    fn when_udspace_is_paused_then_the_pointer_is_not_followed_and_resumed_it_is_again() {
        let mut session = two_windows(FOLLOW);
        let follow = |outputs: &[Output]| {
            outputs.iter().find_map(|output| match output {
                Output::Send(_, ToShell::FollowPointer { enabled }) => Some(*enabled),
                _ => None,
            })
        };
        let paused = choose(&mut session, MenuAction::SetEnabled { enabled: false });
        assert_eq!(follow(&paused), Some(false), "{paused:?}");
        assert_eq!(status(&paused).map(|(_, paused, _)| paused), Some(true));
        assert_eq!(
            choose(&mut session, MenuAction::SetEnabled { enabled: false }),
            Vec::new(),
            "paused twice is paused once"
        );
        let resumed = choose(&mut session, MenuAction::SetEnabled { enabled: true });
        assert_eq!(follow(&resumed), Some(true), "{resumed:?}");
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
