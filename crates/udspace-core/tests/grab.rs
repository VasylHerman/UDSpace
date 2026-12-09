//! Scenarios for dragging and resizing tiled windows with the pointer.

use udspace_core::engine::Effect;
use udspace_core::layout::Rect;
use udspace_core::sim::{Sim, monitor};
use udspace_core::tree::WindowId;

const CONFIG: &str = r#"
[mode.main.binding]
alt-h = "focus left"
"#;

/// `a`, `b` and `c` side by side on one monitor of 1200 by 900, each 400 wide.
fn three_windows() -> Sim {
    let mut sim = Sim::single(CONFIG);
    for name in ["a", "b", "c"] {
        sim.open(name);
    }
    sim
}

fn frames_set_for(effects: &[Effect], name: &str) -> usize {
    effects
        .iter()
        .filter(|effect| {
            matches!(effect, Effect::SetFrame { window, .. } if *window == WindowId::new(name))
        })
        .count()
}

#[test]
fn when_a_window_is_held_then_nothing_puts_it_back() {
    let mut sim = three_windows();
    sim.take_effects();

    sim.grab("b");
    for step in 1..=20 {
        sim.drag("b", Rect::new(400 + step * 10, step * 5, 400, 900));
    }

    assert_eq!(frames_set_for(&sim.take_effects(), "b"), 0);
    assert!(
        sim.frames().contains("b 600,100 400x900"),
        "{}",
        sim.frames()
    );
}

#[test]
fn when_a_window_is_dropped_on_another_then_they_change_places() {
    let mut sim = three_windows();

    sim.click("a");
    sim.grab("a");
    sim.drag("a", Rect::new(700, 40, 400, 900));
    sim.release("a", 1000, 450);

    assert_eq!(
        sim.frames(),
        "a 800,0 400x900\nb 400,0 400x900\nc 0,0 400x900\n"
    );
    assert_eq!(sim.focused(), "a");
}

#[test]
fn when_a_window_is_dropped_where_it_came_from_then_it_goes_back() {
    let mut sim = three_windows();

    sim.grab("b");
    sim.drag("b", Rect::new(430, 60, 400, 900));
    sim.release("b", 600, 500);

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_the_right_edge_is_pulled_then_the_neighbour_on_the_right_gives_room() {
    let mut sim = three_windows();

    sim.grab("a");
    sim.drag("a", Rect::new(0, 0, 500, 900));
    sim.release("a", 500, 450);

    assert_eq!(
        sim.frames(),
        "a 0,0 500x900\nb 500,0 300x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_the_left_edge_is_pulled_then_the_neighbour_on_the_left_gives_room() {
    let mut sim = three_windows();

    sim.grab("c");
    sim.drag("c", Rect::new(700, 0, 500, 900));
    sim.release("c", 700, 450);

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 300x900\nc 700,0 500x900\n"
    );
}

#[test]
fn when_an_edge_is_pushed_in_then_the_neighbour_grows() {
    let mut sim = three_windows();

    sim.grab("b");
    sim.drag("b", Rect::new(400, 0, 250, 900));
    sim.release("b", 650, 450);

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 250x900\nc 650,0 550x900\n"
    );
}

#[test]
fn when_an_edge_at_the_border_of_the_monitor_is_pulled_then_the_window_goes_back() {
    let mut sim = three_windows();

    sim.grab("c");
    sim.drag("c", Rect::new(800, 0, 300, 900));
    sim.release("c", 1100, 450);

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_an_edge_is_pulled_over_the_whole_neighbour_then_the_neighbour_keeps_some_room() {
    let mut sim = three_windows();

    sim.grab("a");
    sim.drag("a", Rect::new(0, 0, 900, 900));
    sim.release("a", 900, 450);

    assert_eq!(
        sim.frames(),
        "a 0,0 740x900\nb 740,0 60x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_the_lower_edge_is_pulled_in_a_column_then_the_window_below_gives_room() {
    let mut sim = three_windows();
    sim.click("c");
    sim.command("join-with left");
    assert_eq!(
        sim.frames(),
        "a 0,0 600x900\nb 600,0 600x450\nc 600,450 600x450\n"
    );

    sim.grab("b");
    sim.drag("b", Rect::new(600, 0, 600, 600));
    sim.release("b", 900, 600);

    assert_eq!(
        sim.frames(),
        "a 0,0 600x900\nb 600,0 600x600\nc 600,600 600x300\n"
    );
}

#[test]
fn when_the_left_edge_of_a_column_is_pulled_then_the_window_beside_the_column_gives_room() {
    let mut sim = three_windows();
    sim.click("c");
    sim.command("join-with left");

    sim.grab("c");
    sim.drag("c", Rect::new(500, 450, 700, 450));
    sim.release("c", 500, 600);

    assert_eq!(
        sim.frames(),
        "a 0,0 500x900\nb 500,0 700x450\nc 500,450 700x450\n"
    );
}

#[test]
fn when_a_small_change_of_size_comes_with_a_drag_then_it_is_a_drag() {
    let mut sim = three_windows();

    sim.grab("a");
    sim.drag("a", Rect::new(650, 30, 397, 900));
    sim.release("a", 1000, 450);

    assert_eq!(
        sim.frames(),
        "a 800,0 400x900\nb 400,0 400x900\nc 0,0 400x900\n"
    );
}

#[test]
fn when_a_window_is_dropped_on_an_empty_monitor_then_it_moves_to_the_workspace_there() {
    let monitors = vec![
        monitor("main", 0, 1200, 900),
        monitor("side", 1200, 1200, 900),
    ];
    let mut sim = Sim::new(CONFIG, monitors);
    for name in ["a", "b"] {
        sim.open(name);
    }

    sim.grab("b");
    sim.drag("b", Rect::new(1500, 100, 600, 900));
    sim.release("b", 1800, 450);

    assert_eq!(sim.frames(), "a 0,0 1200x900\nb 1200,0 1200x900\n");
    assert_eq!(sim.focused(), "b");
}

#[test]
fn when_a_window_is_dropped_on_a_window_of_another_monitor_then_they_change_places() {
    let monitors = vec![
        monitor("main", 0, 1200, 900),
        monitor("side", 1200, 1200, 900),
    ];
    let mut sim = Sim::new(CONFIG, monitors);
    for name in ["a", "b", "c"] {
        sim.open(name);
    }
    sim.command("move-node-to-monitor right");
    assert_eq!(
        sim.frames(),
        "a 0,0 600x900\nb 600,0 600x900\nc 1200,0 1200x900\n"
    );

    sim.grab("a");
    sim.drag("a", Rect::new(1300, 50, 600, 900));
    sim.release("a", 1700, 400);

    assert_eq!(
        sim.frames(),
        "a 1200,0 1200x900\nb 600,0 600x900\nc 0,0 600x900\n"
    );
}

#[test]
fn when_a_floating_window_is_dragged_then_it_stays_where_it_was_left() {
    let mut sim = three_windows();
    sim.open_dialog("note");
    sim.take_effects();

    sim.grab("note");
    sim.drag("note", Rect::new(300, 200, 400, 300));
    sim.release("note", 500, 220);

    assert_eq!(frames_set_for(&sim.take_effects(), "note"), 0);
    assert!(sim.frames().contains("a 0,0 400x900"), "{}", sim.frames());
}

#[test]
fn when_a_held_window_closes_then_the_next_one_can_be_held() {
    let mut sim = three_windows();

    sim.grab("b");
    sim.close("b");
    sim.release("b", 10, 10);
    sim.grab("a");
    sim.drag("a", Rect::new(500, 20, 600, 900));
    sim.release("a", 900, 450);

    assert_eq!(sim.frames(), "a 600,0 600x900\nc 0,0 600x900\n");
}

#[test]
fn when_a_window_is_let_go_that_was_never_held_then_nothing_changes() {
    let mut sim = three_windows();

    sim.release("b", 100, 100);

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}
