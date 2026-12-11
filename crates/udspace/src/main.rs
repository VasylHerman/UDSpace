//! UDSpace command-line entry point.

use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use udspace_core::command::{self, Chain};
use udspace_core::config::Config;
use udspace_core::config_path;
use udspace_core::query;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use udspace_core::saved::{self, Saved};

// The preset changes settings of macOS; elsewhere only its plan is built and tested.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod preset;
// Streams such as `udspace subscribe` are served only on macOS so far.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod socket;
mod watch;

const HELP: &str = "\
UDSpace: a keyboard-driven tiling window manager

USAGE: udspace                    Start UDSpace
       udspace [OPTION]
       udspace <COMMAND>          Send a command to the running UDSpace
       udspace <COMMAND> --help
       udspace list-windows | list-workspaces | list-monitors | focused-app-id [--json]
       udspace subscribe [focus] [workspace] [mode]
       udspace preset [--undo]    Apply or undo the fast preset (macOS)

OPTIONS:
  --check-permission
                   Say whether UDSpace may control windows, and exit with 0 if so
  --config-path    Print the config file path UDSpace reads and exit
  --check-config [FILE]
                   Check a config file and print every problem with its line and
                   column. Without FILE, checks the config UDSpace reads
  --list-commands  Print every command with its arguments and exit
  -v, --version    Print the version and exit
  -h, --help       Print this help and exit

`udspace <COMMAND> --help` describes one command, for example `udspace resize --help`.

Start UDSpace with `open -a UDSpace`, so macOS asks for UDSpace and not for your
terminal. Stop it from its menu-bar icon or with `pkill -x udspace`.
Docs: https://vasylherman.github.io/UDSpace/";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => start(),
        ["--check-permission"] => check_permission(),
        ["-h" | "--help"] => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        ["-v" | "--version"] => {
            println!("udspace {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["--config-path"] => {
            if let Some(path) = default_config_path() {
                println!("{}", path.display());
                ExitCode::SUCCESS
            } else {
                no_config_directory()
            }
        }
        ["--check-config"] => match default_config_path() {
            Some(path) => check_config(&path, true),
            None => no_config_directory(),
        },
        ["--check-config", file] => check_config(Path::new(file), false),
        ["--list-commands"] => {
            for spec in command::COMMANDS {
                println!("{}", spec.usage);
            }
            ExitCode::SUCCESS
        }
        [SUBSCRIBE, rest @ ..] => subscribe(rest),
        [PRESET, rest @ ..] => run_preset(rest),
        [name, rest @ ..] if command::spec_of(name).is_some() || is_query(name) => {
            run_command(&args, rest)
        }
        other => {
            eprintln!(
                "udspace: unrecognized arguments: {}\n\n{HELP}",
                other.join(" ")
            );
            ExitCode::from(2)
        }
    }
}

/// Starts the window manager.
#[cfg(target_os = "macos")]
fn start() -> ExitCode {
    use socket::Reply;
    use std::time::Duration;
    use udspace_core::command::Command;
    use udspace_core::engine::Event;
    use udspace_core::ipc::Answer;
    use udspace_macos::events;

    /// How long a command waits for the window manager.
    const WAIT: Duration = Duration::from_secs(3);

    let path = socket::path();
    if socket::is_served(&path) {
        eprintln!("udspace: UDSpace is already running");
        return ExitCode::FAILURE;
    }
    udspace_macos::app::run(
        load_config(),
        default_config_path(),
        read_config,
        read_layout(),
        write_layout,
        move |handle| {
            let watching = handle.clone();
            let busy = || Answer::failed("UDSpace is starting or busy; try again".to_owned());
            let following = handle.clone();
            let answer = move |words: Vec<String>| match query::parse(&words) {
                _ if words.first().is_some_and(|word| word == DUMP_WINDOWS) => {
                    handle.dump_windows(WAIT).map_or_else(
                        || {
                            Answer::failed(
                                "no window has focus, or its application does not answer; \
                             click the window and try again"
                                    .to_owned(),
                            )
                        },
                        |json| Answer::ok(json + "\n"),
                    )
                }
                Some(Err(problem)) => Answer::usage(problem),
                Some(Ok((query, as_json))) => handle
                    .ask(WAIT, move |engine| {
                        (query::answer(engine, query, as_json), Vec::new())
                    })
                    .map_or_else(busy, Answer::ok),
                None => match Chain::parse(&words.join(" ")) {
                    Err(error) => Answer::usage(error.to_string()),
                    Ok(chain) => handle
                        .ask(WAIT, move |engine| run_from_command_line(engine, &chain))
                        .unwrap_or_else(busy),
                },
            };
            let serve = move |words: Vec<String>| match words.split_first() {
                Some((first, kinds)) if first == SUBSCRIBE => match events::parse(kinds) {
                    Err(problem) => Reply::Answer(Answer::usage(problem)),
                    Ok(kinds) => following
                        .subscribe(kinds, WAIT)
                        .map_or_else(|| Reply::Answer(busy()), Reply::Stream),
                },
                _ => Reply::Answer(answer(words)),
            };
            // An edit of the config file applies by itself, like the `reload-config` command.
            if let (Some(config), Ok(reload)) =
                (default_config_path(), Command::parse("reload-config"))
            {
                let handle = watching.clone();
                watch::start(config, move || {
                    handle.send(Event::Command(reload.clone()));
                });
            }
            if let Err(error) = socket::serve(&path, serve) {
                eprintln!(
                    "udspace: cannot listen on {}: {error}; the udspace command will not work",
                    path.display()
                );
            }
        },
    )
}

/// Runs a command text that came from the command line. What the window manager would tell the
/// user goes back to the command line instead: a problem is printed as an error, a confirmation
/// is the answer. The exit status is the result of the whole text, and a config that the text
/// reloaded and that cannot be used fails it too. Returns the effects that are left to carry out.
#[cfg(target_os = "macos")]
fn run_from_command_line(
    engine: &mut udspace_core::engine::Engine,
    chain: &Chain,
) -> (udspace_core::ipc::Answer, Vec<udspace_core::engine::Effect>) {
    use udspace_core::engine::{Effect, Event};
    use udspace_core::ipc::{Answer, EXIT_FAILED, EXIT_OK};
    use udspace_macos::announce::Announcement;

    let mut said = Vec::new();
    let mut answered = String::new();
    let mut effects = Vec::new();
    let mut reload = false;
    let (result, done) = engine.handle_chain(chain);
    let mut failed = result.is_err();
    for effect in done {
        match effect {
            Effect::ShowMessage(text) => said.push(text),
            Effect::ReloadConfig => reload = true,
            // Confirmed in the terminal instead of the message panel.
            Effect::WindowRulesApplied { changed } => {
                answered.push_str(&Announcement::WindowRulesApplied(changed).text());
                answered.push('\n');
            }
            other => effects.push(other),
        }
    }
    // The new config comes after everything else the command did, and a config that cannot be
    // used is reported to the command line too.
    if reload {
        match read_config() {
            Ok(config) => effects.extend(engine.handle(Event::ConfigChanged(Box::new(config)))),
            Err(problem) => {
                failed = true;
                said.push(format!(
                    "the config was not reloaded: {problem}; run `udspace --check-config` to see why"
                ));
            }
        }
    }
    // What the commands that ran confirmed is printed also when the text failed, and a failure
    // that did not decide the result, as before `;`, is printed also when it succeeded.
    let answer = Answer {
        exit: if failed { EXIT_FAILED } else { EXIT_OK },
        stderr: said.join("\n"),
        ..Answer::ok(answered)
    };
    (answer, effects)
}

/// The config UDSpace runs with: the file it reads, or the built-in one when there is no file
/// or the file has problems. Problems are printed.
#[cfg(target_os = "macos")]
fn load_config() -> Config {
    read_config().unwrap_or_else(|problem| {
        eprintln!("udspace: {problem}; using the built-in config");
        Config::built_in()
    })
}

/// Reads the config file; the built-in config when there is no file.
///
/// Prints every problem of a config that cannot be used and returns a summary of them, with
/// the first one.
#[cfg(target_os = "macos")]
fn read_config() -> Result<Config, udspace_macos::announce::NotLoaded> {
    read_config_file()
        .map_err(|(summary, first)| udspace_macos::announce::NotLoaded { summary, first })
}

/// Reads the config file; the built-in config when there is no file.
///
/// Prints every problem of a config that cannot be used and returns a sentence with the number
/// of problems and the first one.
#[cfg(target_os = "linux")]
fn read_config() -> Result<Config, String> {
    read_config_file().map_err(|(summary, first)| match first {
        Some(first) => format!("{summary}, the first at {first}"),
        None => summary,
    })
}

/// Reads the config file; the built-in config when there is no file.
///
/// Prints every problem of a config that cannot be used and returns a summary of them, and
/// the first one with its line.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn read_config_file() -> Result<Config, (String, Option<String>)> {
    let Some(path) = default_config_path() else {
        return Ok(Config::built_in());
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(Config::built_in());
    };
    Config::parse(&text).map_err(|errors| {
        for error in &errors {
            eprintln!(
                "{}:{}:{}: {}",
                path.display(),
                error.line,
                error.column,
                error.message
            );
        }
        (
            format!("{} has {} problem(s)", path.display(), errors.len()),
            errors
                .first()
                .map(|error| format!("line {}: {}", error.line, error.message)),
        )
    })
}

/// Starts the window manager: listens for the GNOME Shell extension and the command line. One
/// thread, this one, owns the state; the sockets and the config watcher reach it through one
/// channel.
#[cfg(target_os = "linux")]
fn start() -> ExitCode {
    use std::sync::mpsc;
    use std::time::Duration;
    use udspace_core::ipc::Answer;
    use udspace_linux::protocol;
    use udspace_linux::server::{self, Input};
    use udspace_linux::session::Session;

    /// How long a command waits for the window manager.
    const WAIT: Duration = Duration::from_secs(3);

    let path = socket::path();
    if socket::is_served(&path) {
        eprintln!("udspace: UDSpace is already running");
        return ExitCode::FAILURE;
    }
    let runtime_dir = env::var("XDG_RUNTIME_DIR").ok();
    let Some(shell_path) = protocol::shell_socket_path(runtime_dir.as_deref()) else {
        eprintln!(
            "udspace: XDG_RUNTIME_DIR is not an absolute path; UDSpace needs it to reach its \
             GNOME Shell extension"
        );
        return ExitCode::FAILURE;
    };
    let mut session = match read_config() {
        Ok(config) => Session::new(config, Box::new(read_config)),
        Err(problem) => {
            eprintln!("udspace: {problem}; using the built-in config");
            let mut session = Session::new(Config::built_in(), Box::new(read_config));
            session.config_not_loaded(&problem);
            session
        }
    };
    session = session
        .with_config_file(Box::new(config_file_to_edit))
        .with_save(Box::new(write_layout))
        .with_start_at_login(Box::new(start_at_login));
    if let Some(layout) = read_layout() {
        session = session.with_layout(layout);
    }
    let (inputs, received) = mpsc::channel();
    let listening = match server::listen(&shell_path, inputs.clone()) {
        Ok(listening) => listening,
        Err(error) => {
            eprintln!(
                "udspace: cannot listen on {}: {error}",
                shell_path.display()
            );
            return ExitCode::FAILURE;
        }
    };
    let commands = inputs.clone();
    let serve = move |words: Vec<String>| {
        let busy = || Answer::failed("UDSpace is starting or busy; try again".to_owned());
        let answer =
            if let Some(name @ (SUBSCRIBE | DUMP_WINDOWS)) = words.first().map(String::as_str) {
                Answer::usage(format!("`{name}` is not available on this system yet"))
            } else {
                let (reply, answered) = mpsc::channel();
                if commands.send(Input::Command { words, reply }).is_ok() {
                    answered.recv_timeout(WAIT).unwrap_or_else(|_| busy())
                } else {
                    busy()
                }
            };
        socket::Reply::Answer(answer)
    };
    if let Err(error) = socket::serve(&path, serve) {
        eprintln!(
            "udspace: cannot listen on {}: {error}; the udspace command will not work",
            path.display()
        );
    }
    // An edit of the config file applies by itself, like the `reload-config` command.
    if let Some(config) = default_config_path() {
        let changes = inputs.clone();
        watch::start(config, move || {
            let _ = changes.send(Input::ConfigFileChanged);
        });
    }
    drop(inputs);
    eprintln!(
        "udspace: waiting for the GNOME Shell extension on {}",
        shell_path.display()
    );
    let _ = server::run(session, &received);
    listening.stop();
    ExitCode::SUCCESS
}

/// Makes the systemd user service of UDSpace agree with the setting `start-at-login`, and asks
/// systemd to read it again when it changed. Returns a sentence for the user when it cannot.
#[cfg(target_os = "linux")]
fn start_at_login(start: bool) -> Option<String> {
    use udspace_linux::login::{self, Places};

    let xdg = env::var("XDG_CONFIG_HOME").ok();
    let home = env::var("HOME").ok();
    let Some(places) = Places::resolve(xdg.as_deref(), home.as_deref()) else {
        return start.then(|| {
            "UDSpace cannot be set to start at login: set HOME or XDG_CONFIG_HOME to an \
             absolute path"
                .to_owned()
        });
    };
    let program = match env::current_exe() {
        Ok(program) => login::program(&program),
        Err(error) if start => {
            return Some(format!(
                "UDSpace cannot be set to start at login: it cannot find its own program: {error}"
            ));
        }
        Err(_) => PathBuf::new(),
    };
    match login::apply(start, &places, &program) {
        Ok(true) => {
            login::reload_systemd();
            None
        }
        Ok(false) => None,
        Err(problem) => Some(problem),
    }
}

/// The config file to open from the menu of the top-bar icon. A file that does not exist yet is
/// first written with the built-in config, so that there is something to edit.
#[cfg(target_os = "linux")]
fn config_file_to_edit() -> Result<PathBuf, String> {
    let Some(path) = default_config_path() else {
        return Err(
            "UDSpace cannot find the config directory: set HOME or XDG_CONFIG_HOME to an \
             absolute path"
                .to_owned(),
        );
    };
    if !path.exists() {
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&path, Config::built_in_text()))
            .map_err(|error| format!("UDSpace cannot create {}: {error}", path.display()))?;
    }
    Ok(path)
}

/// Starts the window manager.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn start() -> ExitCode {
    eprintln!("udspace: this system is not supported yet; see `udspace --help`");
    ExitCode::from(2)
}

/// Prints whether UDSpace may control the windows of other applications.
#[cfg(target_os = "macos")]
fn check_permission() -> ExitCode {
    if udspace_macos::permission::is_granted() {
        println!("accessibility: granted");
        ExitCode::SUCCESS
    } else {
        println!(
            "accessibility: not granted\nStart UDSpace with `open -a UDSpace` and follow the dialog."
        );
        ExitCode::FAILURE
    }
}

/// Prints whether UDSpace may control the windows of other applications.
#[cfg(not(target_os = "macos"))]
fn check_permission() -> ExitCode {
    println!("accessibility: no permission is needed on this system");
    ExitCode::SUCCESS
}

/// The config file UDSpace reads, when the environment says where the config directory is.
/// Where the layout is kept across a restart.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn layout_path() -> Option<PathBuf> {
    let xdg = env::var("XDG_STATE_HOME").ok();
    let home = env::var("HOME").ok();
    saved::path(xdg.as_deref(), home.as_deref())
}

/// Reads the layout of the last run. A file that cannot be used is left out, with a line
/// that says why.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn read_layout() -> Option<Saved> {
    let path = layout_path()?;
    let text = fs::read_to_string(&path).ok()?;
    match Saved::parse(&text) {
        Ok(layout) => Some(layout),
        Err(problem) => {
            eprintln!(
                "udspace: the saved layout in {} is not used: {problem}",
                path.display()
            );
            None
        }
    }
}

/// Writes the layout down for the next run. The file is replaced in one step, so that it is
/// never half written.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn write_layout(layout: &Saved) {
    let Some(path) = layout_path() else {
        return;
    };
    let draft = path.with_extension("json.new");
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&draft, layout.to_text()))
        .and_then(|()| fs::rename(&draft, &path));
    if let Err(error) = written {
        eprintln!(
            "udspace: cannot save the layout to {}: {error}",
            path.display()
        );
    }
}

fn default_config_path() -> Option<PathBuf> {
    let xdg = env::var("XDG_CONFIG_HOME").ok();
    let home = env::var("HOME").ok();
    config_path::resolve(xdg.as_deref(), home.as_deref())
}

fn no_config_directory() -> ExitCode {
    eprintln!(
        "udspace: cannot find the config directory: set HOME or XDG_CONFIG_HOME to an absolute path"
    );
    ExitCode::from(2)
}

/// Checks a config file and prints a summary, or every problem as `file:line:column: message`.
///
/// A missing file is fine only for the default path: UDSpace then uses its built-in config.
fn check_config(path: &Path, is_default_path: bool) -> ExitCode {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if is_default_path && error.kind() == ErrorKind::NotFound => {
            println!(
                "{}: no config file; UDSpace uses its built-in config",
                path.display()
            );
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("udspace: cannot read {}: {error}", path.display());
            return ExitCode::from(2);
        }
    };
    match Config::parse(&text) {
        Ok(config) => {
            let bindings: usize = config.modes.iter().map(|mode| mode.bindings.len()).sum();
            println!(
                "{}: ok ({} modes, {bindings} bindings, {} window rules, {} persistent workspaces)",
                path.display(),
                config.modes.len(),
                config.window_rules.len(),
                config.persistent_workspaces.len()
            );
            ExitCode::SUCCESS
        }
        Err(errors) => {
            for error in &errors {
                eprintln!(
                    "{}:{}:{}: {}",
                    path.display(),
                    error.line,
                    error.column,
                    error.message
                );
            }
            eprintln!("udspace: {} problem(s) in the config", errors.len());
            ExitCode::FAILURE
        }
    }
}

/// The command that prints the events UDSpace sends as it changes.
const SUBSCRIBE: &str = "subscribe";

/// Exit code of `udspace subscribe` when the stream ended without UDSpace ending: the
/// subscriber fell too far behind, or UDSpace stopped by a fault.
#[cfg(target_os = "macos")]
const EXIT_CUT: u8 = 3;

/// What `udspace subscribe` says when the stream ended without UDSpace ending.
#[cfg(target_os = "macos")]
const CUT: &str = "the event stream ended without UDSpace ending: this subscriber fell too far \
                   behind, or UDSpace stopped by a fault; run `udspace subscribe` again";

/// Whether a stream was cut: it ended, and not after the line that says UDSpace ends.
#[cfg(target_os = "macos")]
fn was_cut(stop: socket::Stop, saw_end: bool) -> bool {
    stop == socket::Stop::Ended && !saw_end
}

/// Handles `udspace subscribe [kind...]`: prints one line of JSON per event until UDSpace ends
/// or the reader of the output closes it.
#[cfg(target_os = "macos")]
fn subscribe(kinds: &[&str]) -> ExitCode {
    use std::io::{self, Write};
    use udspace_core::ipc;
    use udspace_macos::{events, output};

    if kinds.iter().any(|word| matches!(*word, "-h" | "--help")) {
        println!(
            "udspace {SUBSCRIBE} [focus] [workspace] [mode]\n\nKeep running and print one line \
             of JSON for each change of the kinds named, every kind without a name. The first \
             line of each kind is the state now. Ends with 0 when UDSpace ends or the reader of \
             the output closes it, and with {EXIT_CUT} when the stream was cut because this \
             subscriber fell too far behind or UDSpace stopped by a fault."
        );
        return ExitCode::SUCCESS;
    }
    if let Err(problem) = events::parse(kinds) {
        eprintln!("udspace: {problem}");
        return ExitCode::from(2);
    }
    let mut words = vec![SUBSCRIBE.to_owned()];
    words.extend(kinds.iter().map(|kind| (*kind).to_owned()));
    let stdout = io::stdout();
    let mut saw_end = false;
    let followed = socket::follow(
        &socket::path(),
        words,
        |line| {
            if line == events::END {
                saw_end = true;
                return false;
            }
            let mut out = stdout.lock();
            writeln!(out, "{line}").and_then(|()| out.flush()).is_ok()
        },
        || !output::is_closed(&io::stdout()),
    );
    match followed {
        Ok((answer, _)) if answer.exit != ipc::EXIT_OK => {
            eprintln!("udspace: {}", answer.stderr);
            ExitCode::from(u8::try_from(answer.exit).unwrap_or(1))
        }
        Ok((_, stop)) if was_cut(stop, saw_end) => {
            eprintln!("udspace: {CUT}");
            ExitCode::from(EXIT_CUT)
        }
        Ok(_) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("udspace: {problem}");
            ExitCode::from(2)
        }
    }
}

/// Handles `udspace subscribe`.
#[cfg(not(target_os = "macos"))]
fn subscribe(_kinds: &[&str]) -> ExitCode {
    eprintln!("udspace: this system is not supported yet; see `udspace --help`");
    ExitCode::from(2)
}

/// The command that applies and undoes the fast preset.
const PRESET: &str = "preset";

/// What `udspace preset --help` prints.
const PRESET_HELP: &str = "\
udspace preset [--undo]

Apply the fast preset for macOS: Reduce motion, windows grouped by application in Mission
Control, and a hidden, small Dock, then the config of the preset. A config you have is moved to
udspace.toml.before-preset first, and what every setting held is saved, so that
`udspace preset --undo` puts it all back. Each step prints one line; the exit code is 1 when
a step failed.
Docs: https://vasylherman.github.io/UDSpace/preset/";

/// Handles `udspace preset [--undo]`.
fn run_preset(rest: &[&str]) -> ExitCode {
    let undo = match rest {
        [] => false,
        ["--undo"] => true,
        ["-h" | "--help"] => {
            println!("{PRESET_HELP}");
            return ExitCode::SUCCESS;
        }
        other => {
            eprintln!(
                "udspace: unrecognized arguments: {}\n\n{PRESET_HELP}",
                other.join(" ")
            );
            return ExitCode::from(2);
        }
    };
    apply_preset(undo)
}

/// Applies or undoes the preset on this Mac.
#[cfg(target_os = "macos")]
fn apply_preset(undo: bool) -> ExitCode {
    use preset::system::{self, MacOs, Paths};

    let (Some(config), Some(layout)) = (default_config_path(), layout_path()) else {
        return no_config_directory();
    };
    let paths = Paths {
        config,
        state: layout.with_file_name(preset::STATE_FILE),
    };
    let report = if undo {
        system::undo(&mut MacOs, &paths)
    } else {
        system::apply(&mut MacOs, &paths)
    };
    for line in &report.lines {
        if line.problem {
            eprintln!("udspace: {}", line.text);
        } else {
            println!("{}", line.text);
        }
    }
    if report.failed() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Says that the preset is for macOS.
#[cfg(not(target_os = "macos"))]
fn apply_preset(_undo: bool) -> ExitCode {
    eprintln!("udspace: the preset is for macOS; on this system it changes nothing");
    ExitCode::from(2)
}

/// The query that prints what the application in front says about its windows.
const DUMP_WINDOWS: &str = "dump-windows";

fn is_query(name: &str) -> bool {
    name == DUMP_WINDOWS || query::QUERIES.iter().any(|spec| spec.name == name)
}

/// Handles `udspace <command> ...`: prints the command's help, or sends the command to the
/// running UDSpace and prints its answer.
fn run_command(words: &[String], rest: &[&str]) -> ExitCode {
    if rest.iter().any(|word| matches!(*word, "-h" | "--help")) {
        if let Some(spec) = command::spec_of(&words[0]) {
            println!("{}", spec.help());
        } else if let Some(spec) = query::QUERIES.iter().find(|spec| spec.name == words[0]) {
            println!("udspace {}\n\n{}", spec.usage, spec.summary);
        } else {
            println!(
                "udspace {DUMP_WINDOWS}\n\nPrint what the application in front says about each \
                 of its windows and how UDSpace treats it. Attach the output to a bug report \
                 about a window that is tiled, floated or ignored wrongly."
            );
        }
        return ExitCode::SUCCESS;
    }
    // Mistakes are reported here, without needing a running UDSpace.
    let problem = match query::parse(words) {
        _ if words[0] == DUMP_WINDOWS => {
            (words.len() > 1).then(|| format!("{DUMP_WINDOWS} takes no arguments"))
        }
        Some(parsed) => parsed.err(),
        None => Chain::parse(&words.join(" "))
            .err()
            .map(|error| error.to_string()),
    };
    if let Some(problem) = problem {
        eprintln!("udspace: {problem}");
        return ExitCode::from(2);
    }
    match socket::send(&socket::path(), words.to_vec()) {
        Ok(answer) => {
            print!("{}", answer.stdout);
            if !answer.stderr.is_empty() {
                eprintln!("udspace: {}", answer.stderr);
            }
            ExitCode::from(u8::try_from(answer.exit).unwrap_or(1))
        }
        Err(problem) => {
            eprintln!("udspace: {problem}");
            ExitCode::from(2)
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn when_the_stream_ends_after_udspace_said_it_ends_then_it_was_not_cut() {
        assert!(!was_cut(socket::Stop::Ended, true));
    }

    #[test]
    fn when_the_stream_ends_without_udspace_saying_so_then_it_was_cut() {
        assert!(was_cut(socket::Stop::Ended, false));
    }

    #[test]
    fn when_the_follower_stopped_by_itself_then_it_was_not_cut() {
        assert!(!was_cut(socket::Stop::Asked, false));
        assert!(!was_cut(socket::Stop::Asked, true));
    }
}
