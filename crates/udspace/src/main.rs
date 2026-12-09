//! UDSpace command-line entry point.

use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use udspace_core::command::{self, Command};
use udspace_core::config::Config;
use udspace_core::config_path;

const HELP: &str = "\
UDSpace: a keyboard-driven tiling window manager

USAGE: udspace                    Start UDSpace
       udspace [OPTION]
       udspace <COMMAND> --help

OPTIONS:
  --check-permission
                   Say whether UDSpace may control windows, and exit with 0 if so
  --config-path    Print the config file path UDSpace reads and exit
  --check-config [FILE]
                   Check a config file and print every problem with its line and
                   column. Without FILE, checks the config UDSpace reads
  --list-commands  Print every command with its arguments and exit
  --watch-windows  Print every window UDSpace sees, then every change as it
                   happens, until interrupted. For finding out why a window is
                   handled the way it is
  -v, --version    Print the version and exit
  -h, --help       Print this help and exit

`udspace <COMMAND> --help` describes one command, for example `udspace resize --help`.

UDSpace is in early development: it tiles your windows, but has no keyboard
shortcuts yet. Start it with `open -a UDSpace`, so macOS asks for UDSpace and
not for your terminal. Stop it with `pkill -x udspace`.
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
        ["--watch-windows"] => watch_windows(),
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
        [name, rest @ ..] if command::spec_of(name).is_some() => run_command(&args, rest),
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
    udspace_macos::app::run(load_config())
}

/// The config UDSpace runs with: the file it reads, or the built-in one when there is no file
/// or the file has problems. Problems are printed.
#[cfg(target_os = "macos")]
fn load_config() -> Config {
    let Some(path) = default_config_path() else {
        return Config::built_in();
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return Config::built_in();
    };
    Config::parse(&text).unwrap_or_else(|errors| {
        for error in &errors {
            eprintln!(
                "{}:{}:{}: {}",
                path.display(),
                error.line,
                error.column,
                error.message
            );
        }
        eprintln!("udspace: the config has problems; using the built-in config");
        Config::built_in()
    })
}

/// Starts the window manager.
#[cfg(not(target_os = "macos"))]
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

/// Prints every window, then every change, each with the time since the start.
#[cfg(target_os = "macos")]
fn watch_windows() -> ExitCode {
    use std::time::Instant;
    use udspace_core::engine::Event;

    let started = Instant::now();
    udspace_macos::manager::watch(move |event| {
        let describe = |window: &udspace_core::engine::WindowInfo| {
            format!(
                "window appeared  {}  {} ({})  {:?}  {},{} {}x{}  {:?}",
                window.id.as_str(),
                window.app_name,
                window.app_id,
                window.title,
                window.frame.x,
                window.frame.y,
                window.frame.width,
                window.frame.height,
                window.kind
            )
        };
        let now = started.elapsed().as_secs_f64();
        let text = match event {
            Event::Scan { windows, .. } => {
                for window in &windows {
                    println!("{now:>9.3}  {}", describe(window));
                }
                return;
            }
            Event::WindowAppeared(window) => describe(&window),
            Event::WindowGone(window) => format!("window gone      {}", window.as_str()),
            Event::WindowMoved { window, frame } => format!(
                "window moved     {}  {},{} {}x{}",
                window.as_str(),
                frame.x,
                frame.y,
                frame.width,
                frame.height
            ),
            Event::WindowResized { window, frame } => format!(
                "window resized   {}  {},{} {}x{}",
                window.as_str(),
                frame.x,
                frame.y,
                frame.width,
                frame.height
            ),
            Event::AppLaunched { app_id } => format!("app launched     {app_id}"),
            Event::AppQuit { app_id } => format!("app quit         {app_id}"),
            _ => return,
        };
        println!("{now:>9.3}  {text}");
    })
}

/// Prints every window, then every change, each with the time since the start.
#[cfg(not(target_os = "macos"))]
fn watch_windows() -> ExitCode {
    eprintln!("udspace: this system is not supported yet; see `udspace --help`");
    ExitCode::from(2)
}

/// The config file UDSpace reads, when the environment says where the config directory is.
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

/// Handles `udspace <command> ...`: prints the command's help, or checks the command.
///
/// Sending a command needs the running window manager, which does not exist yet.
fn run_command(words: &[String], rest: &[&str]) -> ExitCode {
    if rest.iter().any(|word| matches!(*word, "-h" | "--help")) {
        if let Some(spec) = command::spec_of(&words[0]) {
            println!("{}", spec.help());
        }
        return ExitCode::SUCCESS;
    }
    match Command::parse(&words.join(" ")) {
        Ok(command) => {
            eprintln!(
                "udspace: `{command}` is a valid command, but the window manager is not implemented yet, so it cannot run"
            );
            ExitCode::from(2)
        }
        Err(error) => {
            eprintln!("udspace: {error}");
            ExitCode::from(2)
        }
    }
}
