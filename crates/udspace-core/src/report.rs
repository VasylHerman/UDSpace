//! The address of a new issue that reports a problem, filled in with what is needed to
//! reproduce it, for "Report a problem…" in the menu.
//!
//! The body holds no window titles and no other text a window shows: they hold file names,
//! chat names and other private text. Nothing is sent: the user reads the issue in the browser
//! and submits it, or not.

use std::fmt::Write as _;

use crate::engine::{Engine, WindowKind};
use crate::tree::{Slot, WorkspaceId};

/// The version of UDSpace.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where new issues of UDSpace are opened.
const NEW_ISSUE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");

/// The longest address made: what browsers and GitHub accept, with room to spare.
const MAX_URL: usize = 8000;

/// The most characters of a message in the menu that are kept.
const MAX_MESSAGE: usize = 300;

/// What a row of the windows table says about a yes-or-no property.
fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// What the backend knows that the window manager does not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct System {
    /// The operating system and its version, such as `macOS 15.1`.
    pub name: String,
    /// The home folder of the user, written as `~` in the messages so that the user name stays
    /// out of the issue.
    pub home: Option<String>,
}

/// The address of a new issue of UDSpace, filled in with the version, the system, the
/// monitors, the `messages` of the menu and the windows of the shown workspaces. When the
/// windows do not fit in an address browsers accept, the list is cut and says so.
#[must_use]
pub fn issue_url(engine: &Engine, messages: &[String], system: &System) -> String {
    let head = head(engine, messages, system);
    let rows = window_rows(engine);
    let mut kept = rows.len();
    loop {
        let url = address(&body(&head, &rows[..kept], rows.len() - kept));
        if url.len() <= MAX_URL || kept == 0 {
            return url;
        }
        kept -= 1;
    }
}

/// Everything in the body before the windows.
fn head(engine: &Engine, messages: &[String], system: &System) -> String {
    let tree = engine.tree();
    let monitors = engine.monitors();
    let mut text = String::from(
        "<!-- Say what happened under Steps, Expected and Actual. The rest was filled in by \
         UDSpace: it holds no window titles. -->\n\n\
         ### Steps\n\n\n\n### Expected\n\n\n\n### Actual\n\n\n\n",
    );
    let _ = write!(
        text,
        "### System\n\n- UDSpace {VERSION}\n- {}\n\n",
        if system.name.is_empty() {
            "unknown system"
        } else {
            &system.name
        }
    );
    text.push_str("### Monitors\n\n| Monitor | Size | Workspace |\n|---|---|---|\n");
    for monitor in monitors.list() {
        let workspace = monitors
            .shown_on(&monitor.id)
            .and_then(|workspace| tree.workspace_name(workspace))
            .unwrap_or("");
        let _ = writeln!(
            text,
            "| {} | {}×{} | {} |",
            cell(&monitor.name),
            monitor.frame.width,
            monitor.frame.height,
            cell(workspace)
        );
    }
    text.push_str("\n### Messages in the menu\n\n");
    if messages.is_empty() {
        text.push_str("None.\n");
    }
    for message in messages {
        let message = match system.home.as_deref() {
            Some(home) if !home.is_empty() => message.replace(home, "~"),
            _ => message.clone(),
        };
        let message: String = message.chars().take(MAX_MESSAGE).collect();
        let _ = writeln!(text, "- {}", message.replace('\n', " "));
    }
    text
}

/// A row of the windows table for each window of the shown workspaces: the tiled ones in the
/// order of the layout, then the floating ones, then those in the full screen of the system.
fn window_rows(engine: &Engine) -> Vec<String> {
    let tree = engine.tree();
    let monitors = engine.monitors();
    let shown: Vec<WorkspaceId> = monitors
        .list()
        .iter()
        .filter_map(|monitor| monitors.shown_on(&monitor.id))
        .collect();
    let mut rows = Vec::new();
    for workspace in shown {
        let name = tree.workspace_name(workspace).unwrap_or("");
        let tiled = tree
            .root(workspace)
            .map_or_else(Vec::new, |root| tree.windows_in(root));
        let nodes = tiled
            .into_iter()
            .map(|node| (node, false, false))
            .chain(
                tree.slot(workspace, Slot::Floating)
                    .iter()
                    .map(|&node| (node, true, false)),
            )
            .chain(
                tree.slot(workspace, Slot::NativeFullscreen)
                    .iter()
                    .map(|&node| (node, false, true)),
            );
        for (node, floating, fullscreen) in nodes {
            let Some(id) = tree.window(node) else {
                continue;
            };
            let Some(info) = engine.windows().find(|info| &info.id == id) else {
                continue;
            };
            let frame = info.frame;
            rows.push(format!(
                "| {} | {} | {} | {} | {} | {},{} {}×{} |",
                cell(&info.app_id),
                cell(name),
                yes_no(info.kind == WindowKind::Dialog),
                yes_no(floating),
                yes_no(fullscreen),
                frame.x,
                frame.y,
                frame.width,
                frame.height
            ));
        }
    }
    rows
}

/// The whole body: the head, then the `rows` of the windows kept and a line for the `left` out.
fn body(head: &str, rows: &[String], left: usize) -> String {
    let mut text = format!("{head}\n### Windows of the shown workspaces\n\n");
    if rows.is_empty() && left == 0 {
        text.push_str("None.\n");
        return text;
    }
    text.push_str(
        "| App | Workspace | Dialog | Floating | Full screen | Frame |\n|---|---|---|---|---|---|\n",
    );
    for row in rows {
        text.push_str(row);
        text.push('\n');
    }
    if left > 0 {
        let _ = write!(
            text,
            "\n{left} more {} not listed: the address would be too long.\n",
            if left == 1 { "window" } else { "windows" }
        );
    }
    text
}

/// The address of a new issue with this body.
fn address(body: &str) -> String {
    format!("{NEW_ISSUE}?body={}", encode(body))
}

/// Text that is safe in a cell of a Markdown table.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// `text` as a value in the query of an address: every byte but letters, digits and `-._~` is
/// written as `%` and two hex digits.
fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use crate::engine::WindowState;
    use crate::sim::{Sim, monitor};

    use super::*;

    /// `text` with every `%` and two hex digits turned back into its byte.
    fn decode(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] == b'%' {
                let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).expect("hex");
                out.push(u8::from_str_radix(hex, 16).expect("hex"));
                at += 3;
            } else {
                out.push(bytes[at]);
                at += 1;
            }
        }
        String::from_utf8(out).expect("utf-8")
    }

    /// The body of the issue the address opens.
    fn body_of(url: &str) -> String {
        let (start, query) = url.split_once("?body=").expect("a body");
        assert_eq!(start, NEW_ISSUE);
        decode(query)
    }

    fn system() -> System {
        System {
            name: "macOS 15.1".to_owned(),
            home: Some("/Users/someone".to_owned()),
        }
    }

    #[test]
    fn when_a_problem_is_reported_then_the_issue_has_the_version_system_monitors_and_headings() {
        let sim = Sim::new(
            "",
            vec![
                monitor("left", 0, 1200, 900),
                monitor("right", 1200, 1600, 1000),
            ],
        );
        let body = body_of(&issue_url(&sim.engine, &[], &system()));
        for expected in [
            "### Steps",
            "### Expected",
            "### Actual",
            &format!("- UDSpace {VERSION}"),
            "- macOS 15.1",
            "| left | 1200×900 | 1 |",
            "| right | 1600×1000 | 2 |",
            "### Messages in the menu\n\nNone.",
        ] {
            assert!(
                body.contains(expected),
                "{expected:?} is missing from\n{body}"
            );
        }
    }

    #[test]
    fn when_a_problem_is_reported_then_no_window_title_is_in_the_issue() {
        let mut sim = Sim::single("");
        sim.open_window(
            "a",
            "com.apple.Safari",
            "Secret plans.pdf",
            WindowKind::Normal,
        );
        sim.open_window(
            "b",
            "com.tinyspeck.slack",
            "DM with Alice",
            WindowKind::Dialog,
        );
        sim.open_window("c", "com.jetbrains.idea", "payroll.rs", WindowKind::Normal);
        sim.set_state("c", WindowState::NativeFullscreen);

        let url = issue_url(&sim.engine, &[], &system());
        let body = body_of(&url);

        for title in ["Secret", "plans", "Alice", "payroll"] {
            assert!(!body.contains(title), "{title:?} is in\n{body}");
        }
        assert!(
            body.contains("| com.apple.Safari | 1 | no | no | no |"),
            "{body}"
        );
        assert!(
            body.contains("| com.tinyspeck.slack | 1 | yes | yes | no |"),
            "{body}"
        );
        assert!(
            body.contains("| com.jetbrains.idea | 1 | no | no | yes |"),
            "{body}"
        );
    }

    #[test]
    fn when_a_window_is_on_a_workspace_that_is_not_shown_then_it_is_not_listed() {
        let mut sim = Sim::single("");
        sim.open_window("a", "hidden.app", "a", WindowKind::Normal);
        sim.command("workspace 2");
        sim.open_window("b", "shown.app", "b", WindowKind::Normal);

        let body = body_of(&issue_url(&sim.engine, &[], &system()));

        assert!(body.contains("| shown.app | 2 |"), "{body}");
        assert!(!body.contains("hidden.app"), "{body}");
    }

    #[test]
    fn when_the_menu_has_messages_then_they_are_listed_without_the_home_folder() {
        let sim = Sim::single("");
        let messages =
            ["/Users/someone/.config/udspace/udspace.toml, line 3: unknown command".to_owned()];

        let body = body_of(&issue_url(&sim.engine, &messages, &system()));

        assert!(
            body.contains("- ~/.config/udspace/udspace.toml, line 3: unknown command"),
            "{body}"
        );
        assert!(!body.contains("someone"), "{body}");
    }

    #[test]
    fn when_the_windows_do_not_fit_then_the_list_is_cut_and_says_so() {
        let mut sim = Sim::single("");
        for n in 0..300 {
            sim.open_window(
                &format!("w{n}"),
                &format!("com.example.application-number-{n}"),
                "x",
                WindowKind::Dialog,
            );
        }

        let url = issue_url(&sim.engine, &[], &system());
        let body = body_of(&url);

        assert!(url.len() <= MAX_URL, "{}", url.len());
        assert!(body.contains("com.example.application-number-0 "), "{body}");
        assert!(
            body.contains("more windows not listed: the address would be too long."),
            "{body}"
        );
    }

    #[test]
    fn when_text_is_put_in_an_address_then_only_safe_characters_stay_as_they_are() {
        assert_eq!(encode("a-b_c.d~e"), "a-b_c.d~e");
        assert_eq!(encode("a b&c=d#×"), "a%20b%26c%3Dd%23%C3%97");
        assert_eq!(
            decode(&encode("### Steps\n| a | b |")),
            "### Steps\n| a | b |"
        );
    }
}
