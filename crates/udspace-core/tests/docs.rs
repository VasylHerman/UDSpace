//! The docs list exactly the commands and key names that the parsers accept.
//!
//! When a test here fails, it prints the line the docs page must contain. Run with
//! `UDSPACE_PRINT_DOCS=1 cargo test --test docs -- --nocapture` to print every line.

use std::fs;
use std::path::PathBuf;

use udspace_core::command::COMMANDS;
use udspace_core::keys::{KEY_GROUPS, MODIFIER_NAMES};

fn page(path: &str) -> String {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/src/content/docs")
        .join(path);
    fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()))
}

/// A usage as written in a table cell, where `|` must be escaped.
fn usage_cell(usage: &str) -> String {
    format!("`{}`", usage.replace('|', "\\|"))
}

fn names_cell(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn print(line: &str) {
    if std::env::var_os("UDSPACE_PRINT_DOCS").is_some() {
        println!("{line}");
    }
}

#[test]
fn the_commands_page_lists_every_command_with_its_usage_summary_and_failures() {
    let english = page("commands.md");
    for spec in COMMANDS {
        let row = format!(
            "| {} | {} | {} |",
            usage_cell(spec.usage),
            spec.summary,
            spec.fails
        );
        print(&row);
        assert!(english.contains(&row), "commands.md needs the row:\n{row}");
    }
}

#[test]
fn the_translated_commands_page_lists_every_usage() {
    let ukrainian = page("uk/commands.md");
    for spec in COMMANDS {
        let cell = format!("| {} |", usage_cell(spec.usage));
        assert!(
            ukrainian.contains(&cell),
            "uk/commands.md needs a row starting with:\n{cell}"
        );
    }
}

#[test]
fn the_commands_pages_list_no_command_that_does_not_exist() {
    for path in ["commands.md", "uk/commands.md"] {
        let rows = page(path)
            .lines()
            .filter(|line| line.starts_with("| `"))
            .count();
        assert_eq!(rows, COMMANDS.len(), "{path}");
    }
}

#[test]
fn the_configuration_pages_list_every_key_name() {
    for path in ["configuration.md", "uk/configuration.md"] {
        let text = page(path);
        for (group, names) in KEY_GROUPS {
            let cell = format!("| {} |", names_cell(names));
            print(&format!("| {group} {cell}"));
            assert!(
                text.contains(&cell),
                "{path} needs a key-names row for {group} ending with:\n{cell}"
            );
        }
        let modifiers = names_cell(&MODIFIER_NAMES);
        assert!(text.contains(&modifiers), "{path} needs:\n{modifiers}");
    }
}
