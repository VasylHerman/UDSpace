//! The list queries of the `udspace` command, against the simulated backend.

use serde_json::Value;
use udspace_core::query::{self, Query};
use udspace_core::sim::{Sim, monitor};

fn json(sim: &Sim, query: Query) -> Vec<Value> {
    let text = query::answer(&sim.engine, query, true);
    serde_json::from_str::<Value>(&text)
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn when_the_first_word_is_not_a_query_then_it_is_left_for_the_commands() {
    assert_eq!(query::parse(&["focus", "left"]), None);
    assert_eq!(query::parse::<&str>(&[]), None);
}

#[test]
fn when_a_query_is_asked_as_json_then_the_flag_is_read() {
    assert_eq!(
        query::parse(&["list-windows"]),
        Some(Ok((Query::Windows, false)))
    );
    assert_eq!(
        query::parse(&["list-monitors", "--json"]),
        Some(Ok((Query::Monitors, true)))
    );
}

#[test]
fn when_a_query_has_an_unknown_argument_then_the_error_names_it() {
    let error = query::parse(&["list-workspaces", "--all"])
        .unwrap()
        .unwrap_err();
    assert!(error.contains("'--all'"), "{error}");
    assert!(error.contains("--json"), "{error}");
}

#[test]
fn when_windows_are_listed_then_each_has_its_workspace_and_the_focused_one_is_marked() {
    let mut sim = Sim::single("");
    sim.open("editor");
    sim.open("browser");
    sim.command("move-node-to-workspace 2");

    let windows = json(&sim, Query::Windows);
    assert_eq!(windows.len(), 2);
    let browser = windows
        .iter()
        .find(|window| window["title"] == "browser")
        .unwrap();
    let editor = windows
        .iter()
        .find(|window| window["title"] == "editor")
        .unwrap();
    assert_eq!(browser["workspace"], "2");
    assert_eq!(browser["visible"], false);
    assert_eq!(editor["workspace"], "1");
    assert_eq!(editor["visible"], true);
    assert_eq!(editor["focused"], true);
    assert_eq!(editor["floating"], false);
    assert!(editor["frame"]["width"].as_i64().unwrap() > 0);
}

#[test]
fn when_windows_are_listed_as_text_then_there_is_one_line_per_window() {
    let mut sim = Sim::single("");
    sim.open("editor");
    sim.open("browser");
    let text = query::answer(&sim.engine, Query::Windows, false);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines.iter().filter(|line| line.starts_with('*')).count(), 1);
    assert!(
        lines.iter().all(|line| line.split('\t').count() == 5),
        "{text}"
    );
}

#[test]
fn when_nothing_is_open_then_the_text_is_empty_and_the_json_is_an_empty_list() {
    let sim = Sim::single("");
    assert_eq!(query::answer(&sim.engine, Query::Windows, false), "");
    assert_eq!(json(&sim, Query::Windows), Vec::<Value>::new());
}

#[test]
fn when_workspaces_are_listed_then_the_shown_one_names_its_monitor_and_counts_its_windows() {
    let mut sim = Sim::single("");
    sim.open("editor");
    sim.open("browser");
    sim.command("move-node-to-workspace 2");

    let workspaces = json(&sim, Query::Workspaces);
    let one = workspaces
        .iter()
        .find(|workspace| workspace["name"] == "1")
        .unwrap();
    let two = workspaces
        .iter()
        .find(|workspace| workspace["name"] == "2")
        .unwrap();
    assert_eq!(one["focused"], true);
    assert_eq!(one["visible"], true);
    assert_eq!(one["monitor"], "main");
    assert_eq!(one["windows"], 1);
    assert_eq!(two["visible"], false);
    assert_eq!(two["monitor"], Value::Null);
    assert_eq!(two["windows"], 1);
}

#[test]
fn when_monitors_are_listed_then_each_names_the_workspace_it_shows() {
    let sim = Sim::new(
        "",
        vec![
            monitor("left", 0, 1200, 900),
            monitor("right", 1200, 1200, 900),
        ],
    );
    let monitors = json(&sim, Query::Monitors);
    assert_eq!(monitors.len(), 2);
    assert_eq!(
        monitors
            .iter()
            .filter(|monitor| monitor["focused"] == true)
            .count(),
        1
    );
    for monitor in &monitors {
        assert_ne!(monitor["workspace"], "");
        assert_eq!(monitor["frame"]["width"], 1200);
    }
    assert_ne!(monitors[0]["workspace"], monitors[1]["workspace"]);
}

#[test]
fn when_the_focused_app_id_is_asked_then_only_the_identifier_is_printed() {
    let mut sim = Sim::single("");
    sim.open("org.gnome.Nautilus");
    sim.open("org.gnome.Evolution");
    assert_eq!(
        query::parse(&["focused-app-id"]),
        Some(Ok((Query::FocusedAppId, false)))
    );
    let focused = sim.focused().to_owned();
    assert_eq!(
        query::answer(&sim.engine, Query::FocusedAppId, false),
        format!("{focused}\n")
    );
    let items = json(&sim, Query::FocusedAppId);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["app-id"], focused.as_str());
}

#[test]
fn when_no_window_has_focus_then_the_focused_app_id_is_empty() {
    let sim = Sim::single("");
    assert_eq!(query::answer(&sim.engine, Query::FocusedAppId, false), "");
    assert_eq!(json(&sim, Query::FocusedAppId), Vec::<Value>::new());
}
