//! Scenarios for focus follows mouse.

use udspace_core::engine::Effect;
use udspace_core::layout::Rect;
use udspace_core::sim::{Sim, monitor};
use udspace_core::tree::WindowId;

const ON: &str = r#"
[focus-follows-mouse]
enabled = true

[mode.main.binding]
alt-h = "focus left"
alt-comma = "layout accordion horizontal"
"#;

const OFF: &str = r#"
[mode.main.binding]
alt-h = "focus left"
"#;

/// `a`, `b` and `c` side by side on one monitor of 1200 by 900, each 400 wide; `c` has focus.
fn three_windows(config: &str) -> Sim {
    let mut sim = Sim::single(config);
    for name in ["a", "b", "c"] {
        sim.open(name);
    }
    sim.take_effects();
    sim
}

fn focus_effects(sim: &mut Sim) -> Vec<String> {
    sim.take_effects()
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Focus(window) => Some(window.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn when_the_pointer_moves_onto_another_tiled_window_then_that_window_gets_focus() {
    let mut sim = three_windows(ON);

    sim.hover(200, 450);

    assert_eq!(sim.focused(), "a");
    assert_eq!(focus_effects(&mut sim), ["a"]);
}

#[test]
fn when_the_setting_is_off_then_the_pointer_changes_nothing() {
    let mut sim = three_windows(OFF);

    sim.hover(200, 450);
    sim.send(udspace_core::engine::Event::PointerOver(WindowId::new("a")));

    assert_eq!(sim.focused(), "c");
    assert_eq!(focus_effects(&mut sim), Vec::<String>::new());
}

#[test]
fn when_the_pointer_stays_on_the_focused_window_then_nothing_is_focused_again() {
    let mut sim = three_windows(ON);

    sim.hover(1000, 450);
    sim.hover(1100, 300);

    assert_eq!(focus_effects(&mut sim), Vec::<String>::new());
}

#[test]
fn when_the_pointer_is_over_no_window_then_focus_stays() {
    let monitors = vec![
        monitor("main", 0, 1200, 900),
        monitor("side", 1200, 1200, 900),
    ];
    let mut sim = Sim::new(ON, monitors);
    sim.open("a");
    sim.take_effects();

    sim.hover(1800, 450);

    assert_eq!(sim.focused(), "a");
    assert_eq!(sim.engine.window_under((1800, 450)), None);
}

#[test]
fn when_the_pointer_moves_to_a_window_on_another_monitor_then_that_window_gets_focus() {
    let monitors = vec![
        monitor("main", 0, 1200, 900),
        monitor("side", 1200, 1200, 900),
    ];
    let mut sim = Sim::new(ON, monitors);
    for name in ["a", "b"] {
        sim.open(name);
    }
    sim.command("move-node-to-monitor right");
    sim.click("a");
    sim.take_effects();

    sim.hover(1800, 450);

    assert_eq!(sim.focused(), "b");
}

#[test]
fn when_a_window_is_on_a_workspace_that_is_not_shown_then_the_pointer_does_not_find_it() {
    let mut sim = three_windows(ON);
    sim.command("move-node-to-workspace 2");
    sim.take_effects();
    // `a` and `b` share the monitor now and `b` has focus; `c` is out of sight.
    assert_eq!(sim.focused(), "b");
    assert_eq!(
        sim.engine.window_under((300, 450)),
        Some(WindowId::new("a"))
    );
    for x in [100, 500, 900, 1100] {
        assert_ne!(sim.engine.window_under((x, 450)), Some(WindowId::new("c")));
    }
}

#[test]
fn when_a_floating_window_is_above_a_tiled_one_then_the_floating_window_is_found() {
    let mut sim = three_windows(ON);
    sim.open_dialog("note");
    sim.drag("note", Rect::new(100, 100, 400, 300));
    sim.click("c");
    sim.take_effects();

    sim.hover(300, 200);

    assert_eq!(sim.focused(), "note");
}

#[test]
fn when_windows_overlap_in_an_accordion_then_the_focused_one_keeps_focus() {
    let mut sim = three_windows(ON);
    sim.press("alt-comma");
    sim.click("b");
    sim.take_effects();
    // Every window of the accordion covers the middle of the monitor.
    sim.hover(600, 450);

    assert_eq!(sim.focused(), "b");
    assert_eq!(focus_effects(&mut sim), Vec::<String>::new());
}

#[test]
fn when_the_user_holds_a_window_then_the_pointer_does_not_change_focus() {
    let mut sim = three_windows(ON);

    sim.grab("c");
    sim.drag("c", Rect::new(300, 50, 400, 900));
    sim.hover(200, 450);

    assert_eq!(sim.focused(), "c");
    assert_eq!(sim.engine.window_under((200, 450)), None);
}

#[test]
fn when_the_window_under_the_pointer_closed_then_nothing_happens() {
    let mut sim = three_windows(ON);

    sim.send(udspace_core::engine::Event::PointerOver(WindowId::new(
        "gone",
    )));

    assert_eq!(sim.focused(), "c");
}
