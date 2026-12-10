//! A window whose kind changes after it opened, as when an application gives an ordinary window
//! a parent: it is placed again by its new kind, unless a `layout` command placed it.

use udspace_core::engine::{Event, WindowInfo, WindowKind, WindowState};
use udspace_core::layout::Rect;
use udspace_core::sim::Sim;
use udspace_core::tree::WindowId;

const CONFIG: &str = "
[mode.main.binding]
alt-t = 'layout floating tiling'

[[on-window-detected]]
if.app-id = 'palette'
run = 'layout floating'
";

fn two_windows() -> Sim {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open("b");
    sim
}

const TWO_TILED: &str = "workspace 1\n  tiles horizontal\n    window a\n    window b\n";

#[test]
fn when_a_tiled_window_becomes_a_dialog_then_it_floats() {
    let mut sim = two_windows();

    sim.change_kind("b", WindowKind::Dialog);

    assert_eq!(
        sim.tree(),
        "workspace 1\n  tiles horizontal\n    window a\n  floating: b\n"
    );
    assert_eq!(sim.frames().lines().next(), Some("a 0,0 1200x900"));
}

#[test]
fn when_a_dialog_becomes_an_ordinary_window_then_it_is_tiled() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open_dialog("b");

    sim.change_kind("b", WindowKind::Normal);

    assert_eq!(sim.tree(), TWO_TILED);
    assert_eq!(sim.frames(), "a 0,0 600x900\nb 600,0 600x900\n");
}

#[test]
fn when_the_user_tiled_a_dialog_by_hand_then_its_kind_does_not_float_it_again() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open_dialog("b");
    sim.press("alt-t");
    assert_eq!(sim.tree(), TWO_TILED);

    sim.change_kind("b", WindowKind::Normal);
    sim.change_kind("b", WindowKind::Dialog);

    assert_eq!(sim.tree(), TWO_TILED);
}

#[test]
fn when_the_user_floated_a_window_by_hand_then_its_kind_does_not_tile_it_again() {
    let mut sim = two_windows();
    sim.press("alt-t");

    sim.change_kind("b", WindowKind::Dialog);
    sim.change_kind("b", WindowKind::Normal);

    assert_eq!(
        sim.tree(),
        "workspace 1\n  tiles horizontal\n    window a\n  floating: b\n"
    );
}

#[test]
fn when_a_window_rule_floated_a_window_then_its_kind_does_not_tile_it_again() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open_window("p", "palette", "Colours", WindowKind::Normal);
    assert_eq!(
        sim.tree(),
        "workspace 1\n  tiles horizontal\n    window a\n  floating: p\n"
    );

    sim.change_kind("p", WindowKind::Dialog);
    sim.change_kind("p", WindowKind::Normal);

    assert_eq!(
        sim.tree(),
        "workspace 1\n  tiles horizontal\n    window a\n  floating: p\n"
    );
}

#[test]
fn when_a_minimized_window_becomes_a_dialog_then_it_floats_when_it_comes_back() {
    let mut sim = two_windows();
    sim.set_state("b", WindowState::Minimized);

    sim.change_kind("b", WindowKind::Dialog);
    sim.set_state("b", WindowState::Normal);

    assert_eq!(
        sim.tree(),
        "workspace 1\n  tiles horizontal\n    window a\n  floating: b\n"
    );
}

#[test]
fn when_only_the_title_changes_then_the_window_stays_where_it_is() {
    let mut sim = two_windows();
    let frames = sim.frames();

    sim.send(Event::WindowChanged(WindowInfo {
        id: WindowId::new("b"),
        app_id: "b".to_owned(),
        app_name: "b".to_owned(),
        title: "new title".to_owned(),
        frame: Rect::new(1, 1, 1, 1),
        kind: WindowKind::Normal,
    }));

    assert_eq!(sim.tree(), TWO_TILED);
    assert_eq!(sim.frames(), frames);
}

#[test]
fn when_an_unknown_window_changes_then_nothing_happens() {
    let mut sim = two_windows();

    sim.send(Event::WindowChanged(WindowInfo {
        id: WindowId::new("z"),
        app_id: "z".to_owned(),
        app_name: "z".to_owned(),
        title: "z".to_owned(),
        frame: Rect::new(1, 1, 1, 1),
        kind: WindowKind::Normal,
    }));

    assert_eq!(sim.tree(), TWO_TILED);
}
