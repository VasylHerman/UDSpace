//! Scenarios for keeping the layout across a restart of UDSpace.

use udspace_core::engine::{Event, WindowState};
use udspace_core::sim::{Sim, monitor};
use udspace_core::tree::WindowId;

const CONFIG: &str = r#"
[mode.main.binding]
alt-h = "focus left"
"#;

fn same(id: &str) -> String {
    id.to_owned()
}

/// Five windows over three workspaces, with a nested container, a resized window and a
/// floating one.
fn busy() -> Sim {
    let mut sim = Sim::single(CONFIG);
    for name in ["a", "b", "c", "d", "e"] {
        sim.open(name);
    }
    sim.command("move-node-to-workspace 3");
    sim.click("d");
    sim.command("move-node-to-workspace 2");
    sim.click("c");
    sim.command("join-with left");
    sim.command("resize smart +100");
    sim.open_dialog("note");
    sim.click("a");
    sim
}

#[test]
fn when_udspace_starts_again_then_every_window_is_where_it_was() {
    let before = busy();
    let after = before.restart(CONFIG, Some(before.engine.saved()), same);
    assert_eq!(after.tree(), before.tree());
    assert_eq!(after.workspaces(), before.workspaces());
    assert_eq!(after.frames(), before.frames());
    assert_eq!(after.hidden(), before.hidden());
    assert_eq!(after.focused(), before.focused());
}

#[test]
fn when_windows_have_new_identifiers_then_they_are_found_by_application_and_title() {
    let before = busy();
    let after = before.restart(CONFIG, Some(before.engine.saved()), |id| {
        format!("new-{id}")
    });
    assert_eq!(after.tree().replace("new-", ""), before.tree());
    assert_eq!(after.frames().replace("new-", ""), before.frames());
}

#[test]
fn when_nothing_was_saved_then_windows_are_laid_out_as_on_a_first_start() {
    let before = busy();
    let after = before.restart(CONFIG, None, same);
    assert_ne!(after.tree(), before.tree());
    assert!(after.hidden().is_empty(), "{}", after.hidden());
}

#[test]
fn when_a_window_was_closed_in_between_then_the_others_keep_their_places() {
    let mut before = busy();
    let saved = before.engine.saved();
    before.close("b");
    let expected = before.tree();
    let after = before.restart(CONFIG, Some(saved), same);
    assert_eq!(after.tree(), expected);
}

#[test]
fn when_a_window_is_new_since_the_layout_was_saved_then_it_joins_the_focused_workspace() {
    let mut before = busy();
    let saved = before.engine.saved();
    before.click("a");
    before.open("f");
    let after = before.restart(CONFIG, Some(saved), same);
    let tree = after.tree();
    assert!(tree.contains('f'), "{tree}");
    // The windows of the other workspaces did not come along.
    assert!(after.hidden().contains('d'), "{}", after.hidden());
    assert!(after.hidden().contains('e'), "{}", after.hidden());
    assert!(!after.hidden().contains('f'), "{}", after.hidden());
}

#[test]
fn when_two_monitors_show_workspaces_then_each_shows_the_same_one_again() {
    let monitors = vec![
        monitor("main", 0, 1200, 900),
        monitor("side", 1200, 1200, 900),
    ];
    let mut before = Sim::new(CONFIG, monitors);
    for name in ["a", "b", "c"] {
        before.open(name);
    }
    before.command("move-node-to-monitor right");
    before.command("workspace 5");
    before.open("d");
    before.click("a");
    let after = before.restart(CONFIG, Some(before.engine.saved()), same);
    assert_eq!(after.workspaces(), before.workspaces());
    assert_eq!(after.tree(), before.tree());
    assert_eq!(after.frames(), before.frames());
}

#[test]
fn when_nothing_changes_then_what_is_saved_stays_the_same() {
    let mut sim = busy();
    let first = sim.engine.saved();
    sim.press("alt-h");
    sim.press("alt-h");
    assert_eq!(sim.engine.saved(), first);
    sim.command("move right");
    assert_ne!(sim.engine.saved(), first);
}

#[test]
fn when_the_layout_is_given_after_the_start_then_it_is_not_used() {
    let before = busy();
    let saved = before.engine.saved();
    let mut after = before.restart(CONFIG, None, same);
    let tree = after.tree();
    after.engine.restore(saved);
    after.scan();
    assert_eq!(after.tree(), tree);
}

#[test]
fn when_a_window_is_minimized_while_its_neighbours_are_resized_then_it_is_saved_with_its_share() {
    let mut before = Sim::single(CONFIG);
    for name in ["a", "b", "c"] {
        before.open(name);
    }
    before.send(Event::WindowState {
        window: WindowId::new("b"),
        state: WindowState::Minimized,
    });
    before.click("a");
    before.command("resize width +100");

    let after = before.restart(CONFIG, Some(before.engine.saved()), same);
    // b takes the third it had; a and c share the rest as they did.
    assert!(
        after.frames().contains("b 467,0 400x900\n"),
        "{}",
        after.frames()
    );
}
