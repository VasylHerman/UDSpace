//! Windows in the fullscreen of the system: they stay on their workspace, switching to it
//! shows them and switching away shows the desktop, also after a restart.

use udspace_core::engine::{Effect, WindowKind, WindowState};
use udspace_core::query::{self, Query};
use udspace_core::sim::{Sim, monitor};
use udspace_core::tree::WindowId;

const CONFIG: &str = "
[[on-window-detected]]
if.app-id = 'mail'
run = 'move-node-to-workspace 2'
";

/// The name of the workspace a window is on, or `-`.
fn workspace_of(sim: &Sim, window: &str) -> String {
    let tree = sim.engine.tree();
    tree.node_of(&WindowId::new(window))
        .and_then(|node| tree.workspace_of(node))
        .and_then(|workspace| tree.workspace_name(workspace))
        .unwrap_or("-")
        .to_owned()
}

/// Whether an effect moves, hides or shows this window.
fn touches(effects: &[Effect], window: &str) -> bool {
    effects.iter().any(|effect| match effect {
        Effect::SetFrame { window: id, .. } | Effect::Hide(id) | Effect::Show(id) => {
            id.as_str() == window
        }
        _ => false,
    })
}

/// A session with `a` on workspace 1 and the mail window, put in the fullscreen of the system,
/// on workspace 2, which is shown.
fn mail_in_fullscreen() -> Sim {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open_window("mail", "mail", "Inbox", WindowKind::Normal);
    sim.command("workspace 2");
    assert_eq!(sim.focused(), "mail");
    sim.set_state("mail", WindowState::NativeFullscreen);
    sim
}

#[test]
fn when_a_window_enters_the_fullscreen_of_the_system_then_it_stays_on_its_workspace() {
    let sim = mail_in_fullscreen();

    assert_eq!(sim.screen(), "fullscreen mail");
    assert_eq!(workspace_of(&sim, "mail"), "2");
    assert_eq!(
        sim.engine.window_state(&WindowId::new("mail")),
        WindowState::NativeFullscreen
    );
    assert!(sim.tree().contains("native-fullscreen"), "{}", sim.tree());
}

#[test]
fn when_switching_away_and_back_then_the_fullscreen_window_is_left_and_shown_again() {
    let mut sim = mail_in_fullscreen();

    sim.command("workspace 1");
    assert_eq!(sim.screen(), "desktop");
    assert_eq!(sim.focused(), "a");

    sim.command("workspace 2");
    assert_eq!(sim.screen(), "fullscreen mail");
    assert_eq!(sim.focused(), "mail");
}

#[test]
fn when_switching_to_an_empty_workspace_then_the_desktop_is_shown() {
    let mut sim = mail_in_fullscreen();
    sim.take_effects();

    sim.command("workspace 3");
    assert_eq!(sim.screen(), "desktop");
    assert!(sim.take_effects().contains(&Effect::ShowDesktop));

    sim.command("workspace 2");
    assert_eq!(sim.screen(), "fullscreen mail");
}

#[test]
fn when_an_empty_workspace_is_focused_without_fullscreen_then_the_desktop_is_not_asked_for() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.take_effects();

    sim.command("workspace 3");
    assert!(!sim.take_effects().contains(&Effect::ShowDesktop));
}

#[test]
fn when_the_fullscreen_window_leaves_it_then_it_returns_to_its_place() {
    let mut sim = Sim::single(CONFIG);
    for name in ["a", "b", "c"] {
        sim.open(name);
    }
    let before = sim.frames();
    sim.set_state("b", WindowState::NativeFullscreen);
    sim.command("workspace 3");
    sim.command("workspace 1");

    sim.set_state("b", WindowState::Normal);
    assert_eq!(sim.frames(), before);
    assert_eq!(sim.screen(), "desktop");
}

#[test]
fn when_udspace_restarts_with_a_window_in_fullscreen_then_the_rules_place_it() {
    let mut sim = mail_in_fullscreen();
    sim.command("workspace 1");

    let mut sim = sim.restart(CONFIG, None, |id| format!("{id}-new"));
    let effects = sim.take_effects();
    assert!(!touches(&effects, "mail-new"), "{effects:?}");
    assert_eq!(workspace_of(&sim, "mail-new"), "2");
    assert_eq!(sim.hidden(), "");
    assert!(sim.tree().contains("native-fullscreen"), "{}", sim.tree());

    sim.command("workspace 2");
    assert_eq!(sim.screen(), "fullscreen mail-new");
    sim.command("workspace 3");
    assert_eq!(sim.screen(), "desktop");
    sim.command("workspace 1");
    sim.command("workspace 2");
    assert_eq!(sim.screen(), "fullscreen mail-new");
}

#[test]
fn when_udspace_restarts_with_a_saved_layout_then_a_fullscreen_window_returns_to_its_place() {
    let mut sim = Sim::single(CONFIG);
    for name in ["a", "b", "c"] {
        sim.open(name);
    }
    let before = sim.frames();
    sim.set_state("b", WindowState::NativeFullscreen);
    let saved = sim.engine.saved();

    let mut sim = sim.restart(CONFIG, Some(saved), str::to_owned);
    assert!(!touches(&sim.take_effects(), "b"));
    assert_eq!(sim.screen(), "fullscreen b");
    assert_eq!(sim.focused(), "b");

    sim.set_state("b", WindowState::Normal);
    assert_eq!(sim.frames(), before);
}

#[test]
fn when_another_monitor_gets_focus_then_the_fullscreen_window_on_this_one_stays() {
    let two = vec![
        monitor("main", 0, 1200, 900),
        monitor("side", 1200, 1000, 800),
    ];
    let mut sim = Sim::new(CONFIG, two);
    sim.open_window("mail", "mail", "Inbox", WindowKind::Normal);
    assert_eq!(sim.workspaces(), "main:1 side:2");
    sim.click("mail");
    sim.set_state("mail", WindowState::NativeFullscreen);
    sim.take_effects();

    // Workspace 1 on the main monitor is empty; workspace 2 is still shown on the side one.
    sim.command("focus-monitor left");
    assert!(!sim.take_effects().contains(&Effect::ShowDesktop));
    assert_eq!(workspace_of(&sim, "mail"), "2");
}

#[test]
fn when_windows_are_listed_then_one_in_fullscreen_is_marked() {
    let sim = mail_in_fullscreen();

    let lines = query::answer(&sim.engine, Query::Windows, false);
    assert!(
        lines.contains("\tmail\tInbox\tnative-fullscreen\n"),
        "{lines}"
    );
    assert!(lines.contains("\ta\ta\n"), "{lines}");

    let json = query::answer(&sim.engine, Query::Windows, true);
    let items: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
    let flags: Vec<(&str, bool)> = items
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| {
            (
                item["id"].as_str().unwrap_or_default(),
                item["native-fullscreen"].as_bool().unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(flags, vec![("a", false), ("mail", true)]);
}

#[test]
fn when_udspace_starts_with_a_fullscreen_window_on_the_second_monitor_then_it_goes_there() {
    let two = vec![
        monitor("main", 0, 1200, 900),
        monitor("side", 1200, 1000, 800),
    ];
    let mut sim = Sim::new(CONFIG, two);
    sim.open("a");
    sim.open("doc");
    sim.command("move-node-to-monitor right");
    assert_eq!(workspace_of(&sim, "doc"), "2");
    sim.set_state("doc", WindowState::NativeFullscreen);
    sim.click("a");

    let sim = sim.restart(CONFIG, None, |id| format!("{id}-new"));
    assert_eq!(sim.workspaces(), "main:1 side:2");
    assert_eq!(workspace_of(&sim, "doc-new"), "2");
    assert_eq!(workspace_of(&sim, "a-new"), "1");
    assert_eq!(sim.focused(), "a-new");
    assert_eq!(sim.hidden(), "");
}

#[test]
fn when_two_windows_of_one_application_are_found_in_another_order_then_each_keeps_its_workspace() {
    let mut sim = Sim::single("");
    sim.command("workspace 7");
    sim.open_window("web.1", "web", "Start", WindowKind::Normal);
    sim.set_state("web.1", WindowState::NativeFullscreen);
    sim.command("workspace 3");
    sim.open_window("web.2", "web", "Start", WindowKind::Normal);
    let saved = sim.engine.saved();

    // After the restart the windows are numbered the other way round.
    let sim = sim.restart("", Some(saved), |id| {
        if id == "web.1" { "web.2" } else { "web.1" }.to_owned()
    });

    assert_eq!(workspace_of(&sim, "web.2"), "7", "{}", sim.tree());
    assert_eq!(workspace_of(&sim, "web.1"), "3", "{}", sim.tree());
    assert_eq!(
        sim.engine.window_state(&WindowId::new("web.2")),
        WindowState::NativeFullscreen
    );
}
