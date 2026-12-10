//! Scenarios for windows that do not take the frame they are given: a smallest size larger than
//! their place, or a size in steps.

use udspace_core::engine::{Effect, Event};
use udspace_core::layout::Rect;
use udspace_core::sim::Sim;
use udspace_core::tree::WindowId;

const CONFIG: &str = r#"
[mode.main.binding]
alt-h = "focus left"
"#;

fn frames_set(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::SetFrame { window, .. } => Some(window.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn when_a_window_needs_more_room_than_its_place_then_the_neighbour_after_it_gives_room() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open_with_min_size("b", 500, 100);
    sim.open("c");

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 500x900\nc 900,0 300x900\n"
    );
}

#[test]
fn when_the_last_window_needs_more_room_then_the_neighbour_before_it_gives_room() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open("b");
    sim.open_with_min_size("c", 500, 100);

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 300x900\nc 700,0 500x900\n"
    );
}

#[test]
fn when_a_window_needs_more_height_then_the_window_below_gives_room() {
    let mut sim = Sim::single(CONFIG);
    sim.open_with_min_size("a", 100, 600);
    sim.open("b");
    sim.command("layout vertical");

    assert_eq!(sim.frames(), "a 0,0 1200x600\nb 0,600 1200x300\n");
}

#[test]
fn when_a_window_needs_more_room_than_there_is_then_its_neighbour_keeps_a_little() {
    let mut sim = Sim::single(CONFIG);
    sim.open_with_min_size("a", 1180, 100);
    sim.open("b");

    // The neighbour keeps 60 points; the window is asked into its place a few times at most,
    // then left as it is, and nothing goes on asking.
    let frames = sim.frames();
    assert!(frames.contains("b 1140,0 60x900"), "{frames}");
    sim.take_effects();
    sim.send(Event::WindowFocused(WindowId::new("b")));
    assert_eq!(frames_set(&sim.take_effects()), Vec::<String>::new());
}

#[test]
fn when_a_window_takes_a_little_less_than_its_place_then_nothing_changes() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open("b");
    sim.take_effects();

    // A terminal sizes in steps of a character: it took 597 by 891 of 600 by 900.
    sim.send(Event::WindowResized {
        window: WindowId::new("a"),
        frame: Rect::new(0, 0, 597, 891),
    });

    let effects = sim.take_effects();
    assert!(
        !frames_set(&effects).contains(&"b".to_owned()),
        "{effects:?}"
    );
}

#[test]
fn when_a_floating_window_takes_another_size_then_no_tiled_window_moves() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open_dialog("d");
    sim.take_effects();

    sim.send(Event::WindowResized {
        window: WindowId::new("d"),
        frame: Rect::new(100, 100, 900, 700),
    });

    assert!(!frames_set(&sim.take_effects()).contains(&"a".to_owned()));
}

#[test]
fn when_a_larger_frame_is_somewhere_else_then_it_is_not_a_smallest_size() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open("b");
    sim.take_effects();

    // A report from before the window was placed: still maximized on another monitor.
    sim.send(Event::WindowMoved {
        window: WindowId::new("b"),
        frame: Rect::new(1920, 0, 1280, 1024),
    });

    let frames = sim.frames();
    assert!(frames.contains("a 0,0 600x900"), "{frames}");
    assert!(!frames_set(&sim.take_effects()).contains(&"a".to_owned()));
}
