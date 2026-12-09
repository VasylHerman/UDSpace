//! UDSpace command-line entry point.

use std::env;
use std::process::ExitCode;

use udspace_core::config_path;

const HELP: &str = "\
UDSpace: a keyboard-driven tiling window manager

USAGE: udspace [OPTION]

OPTIONS:
  --config-path    Print the config file path UDSpace reads and exit
  -v, --version    Print the version and exit
  -h, --help       Print this help and exit

UDSpace is in early development: the window manager itself is not implemented yet.
Docs: https://vasylherman.github.io/UDSpace/";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["-h" | "--help"] => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        ["-v" | "--version"] => {
            println!("udspace {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["--config-path"] => {
            let xdg = env::var("XDG_CONFIG_HOME").ok();
            let home = env::var("HOME").ok();
            if let Some(path) = config_path::resolve(xdg.as_deref(), home.as_deref()) {
                println!("{}", path.display());
                ExitCode::SUCCESS
            } else {
                eprintln!(
                    "udspace: cannot find the config directory: set HOME or XDG_CONFIG_HOME to an absolute path"
                );
                ExitCode::from(2)
            }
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
