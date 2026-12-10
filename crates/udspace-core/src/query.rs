//! Questions the `udspace` command can ask the running UDSpace.
//!
//! A query changes nothing. Its plain output is one line per item with tab-separated columns;
//! with `--json` it is a JSON array whose fields are part of the documented interface.

use serde_json::{Value, json};

use crate::engine::{Engine, WindowKind, WindowState};
use crate::layout::Rect;
use crate::tree::Slot;

/// A query, as shown in help and docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuerySpec {
    /// First word of the query.
    pub name: &'static str,
    /// The query with its arguments.
    pub usage: &'static str,
    /// One sentence saying what it prints.
    pub summary: &'static str,
}

/// Every query, in the order they are documented.
pub const QUERIES: &[QuerySpec] = &[
    QuerySpec {
        name: "list-windows",
        usage: "list-windows [--json]",
        summary: "Print every window UDSpace manages.",
    },
    QuerySpec {
        name: "list-workspaces",
        usage: "list-workspaces [--json]",
        summary: "Print every workspace.",
    },
    QuerySpec {
        name: "list-monitors",
        usage: "list-monitors [--json]",
        summary: "Print every monitor.",
    },
    QuerySpec {
        name: "focused-app-id",
        usage: "focused-app-id [--json]",
        summary: "Print the application identifier of the focused window, as `if.app-id` of a \
                  window rule matches it.",
    },
];

/// What to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query {
    /// The managed windows.
    Windows,
    /// The workspaces.
    Workspaces,
    /// The monitors.
    Monitors,
    /// The application of the focused window.
    FocusedAppId,
}

/// Reads a query from the words of a command line.
///
/// Returns `None` when the first word is not a query, so that the words can be read as a
/// command instead.
///
/// # Errors
///
/// Returns a sentence for the user when a query has an argument it does not know.
pub fn parse<S: AsRef<str>>(words: &[S]) -> Option<Result<(Query, bool), String>> {
    let (name, rest) = words.split_first()?;
    let query = match name.as_ref() {
        "list-windows" => Query::Windows,
        "list-workspaces" => Query::Workspaces,
        "list-monitors" => Query::Monitors,
        "focused-app-id" => Query::FocusedAppId,
        _ => return None,
    };
    let mut as_json = false;
    for word in rest {
        match word.as_ref() {
            "--json" => as_json = true,
            other => {
                return Some(Err(format!(
                    "{}: unknown argument '{other}'; the only argument is --json",
                    name.as_ref()
                )));
            }
        }
    }
    Some(Ok((query, as_json)))
}

/// Answers a query from the state of the window manager. The text ends with a line break
/// unless it is empty.
#[must_use]
pub fn answer(engine: &Engine, query: Query, as_json: bool) -> String {
    let (items, lines) = match query {
        Query::Windows => windows(engine),
        Query::Workspaces => workspaces(engine),
        Query::Monitors => monitors(engine),
        Query::FocusedAppId => focused_app_id(engine),
    };
    if as_json {
        let mut text = serde_json::to_string_pretty(&Value::Array(items)).unwrap_or_default();
        text.push('\n');
        text
    } else {
        lines.into_iter().map(|line| line + "\n").collect()
    }
}

fn frame(rect: Rect) -> Value {
    json!({ "x": rect.x, "y": rect.y, "width": rect.width, "height": rect.height })
}

/// `*` for the focused item, a space otherwise.
fn mark(focused: bool) -> &'static str {
    if focused { "*" } else { " " }
}

fn windows(engine: &Engine) -> (Vec<Value>, Vec<String>) {
    let tree = engine.tree();
    let focused = engine.focus().focused(tree).window;
    let mut items = Vec::new();
    let mut lines = Vec::new();
    for window in engine.windows() {
        let node = tree.node_of(&window.id);
        let workspace = node.and_then(|node| tree.workspace_of(node));
        let workspace_name = workspace
            .and_then(|workspace| tree.workspace_name(workspace))
            .unwrap_or_default();
        let floating = match (node, workspace) {
            (Some(node), Some(workspace)) => tree.slot(workspace, Slot::Floating).contains(&node),
            _ => false,
        };
        let visible =
            workspace.is_some_and(|workspace| engine.monitors().showing(workspace).is_some());
        let is_focused = focused.as_ref() == Some(&window.id);
        let native_fullscreen = engine.window_state(&window.id) == WindowState::NativeFullscreen;
        items.push(json!({
            "id": window.id.as_str(),
            "app-id": window.app_id,
            "app-name": window.app_name,
            "title": window.title,
            "workspace": workspace_name,
            "focused": is_focused,
            "floating": floating,
            "visible": visible,
            "dialog": window.kind == WindowKind::Dialog,
            "native-fullscreen": native_fullscreen,
            "frame": frame(window.frame),
        }));
        let mut line = format!(
            "{}\t{}\t{}\t{}\t{}",
            mark(is_focused),
            window.id.as_str(),
            workspace_name,
            window.app_name,
            window.title
        );
        // A window in the fullscreen of the system is marked in a column of its own, last, so
        // that the columns before it stay where they are.
        if native_fullscreen {
            line.push_str("\tnative-fullscreen");
        }
        lines.push(line);
    }
    (items, lines)
}

/// The application of the focused window: one item, or none when no window has focus.
fn focused_app_id(engine: &Engine) -> (Vec<Value>, Vec<String>) {
    let focused = engine.focus().focused(engine.tree()).window;
    let Some(window) = engine
        .windows()
        .find(|window| focused.as_ref() == Some(&window.id))
    else {
        return (Vec::new(), Vec::new());
    };
    (
        vec![json!({
            "id": window.id.as_str(),
            "app-id": window.app_id,
            "app-name": window.app_name,
        })],
        vec![window.app_id.clone()],
    )
}

fn workspaces(engine: &Engine) -> (Vec<Value>, Vec<String>) {
    let tree = engine.tree();
    let focused = engine.focus().workspace();
    let mut items = Vec::new();
    let mut lines = Vec::new();
    for workspace in tree.workspaces() {
        let name = tree.workspace_name(workspace).unwrap_or_default();
        let monitor = engine.monitors().showing(workspace);
        let tiled = tree
            .root(workspace)
            .map_or(0, |root| tree.windows_in(root).len());
        let count = tiled + tree.slot(workspace, Slot::Floating).len();
        let is_focused = workspace == focused;
        items.push(json!({
            "name": name,
            "focused": is_focused,
            "visible": monitor.is_some(),
            "monitor": monitor.map(|monitor| monitor.name.as_str()),
            "windows": count,
        }));
        lines.push(format!(
            "{}\t{}\t{}\t{}",
            mark(is_focused),
            name,
            monitor.map_or("-", |monitor| monitor.name.as_str()),
            count
        ));
    }
    (items, lines)
}

fn monitors(engine: &Engine) -> (Vec<Value>, Vec<String>) {
    let tree = engine.tree();
    let focused = engine.focus().workspace();
    let mut items = Vec::new();
    let mut lines = Vec::new();
    for monitor in engine.monitors().list() {
        let shown = engine.monitors().shown_on(&monitor.id);
        let workspace = shown
            .and_then(|workspace| tree.workspace_name(workspace))
            .unwrap_or_default();
        let is_focused = shown == Some(focused);
        items.push(json!({
            "id": monitor.id.as_str(),
            "name": monitor.name,
            "main": monitor.is_main,
            "built-in": monitor.is_built_in,
            "focused": is_focused,
            "workspace": workspace,
            "frame": frame(monitor.frame),
            "usable": frame(monitor.visible),
        }));
        lines.push(format!(
            "{}\t{}\t{}\t{}x{}",
            mark(is_focused),
            monitor.name,
            workspace,
            monitor.frame.width,
            monitor.frame.height
        ));
    }
    (items, lines)
}
