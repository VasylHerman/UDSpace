//! Scenarios for windows that do not take the frame they are given: a smallest size larger than
//! their place, or a size in steps.

use udspace_core::engine::{Effect, Event};
use udspace_core::layout::Rect;
use udspace_core::query;
use udspace_core::sim::Sim;
use udspace_core::tree::WindowId;

const CONFIG: &str = r#"
[mode.main.binding]
alt-h = "focus left"
"#;

/// The frames the engine believes the windows have, as `Sim::frames` writes the real ones.
fn believed(sim: &Sim) -> String {
    let (query, _) = query::parse(&["list-windows", "--json"])
        .expect("a query")
        .expect("a valid query");
    let windows: serde_json::Value =
        serde_json::from_str(&query::answer(&sim.engine, query, true)).expect("json");
    let mut lines: Vec<String> = windows
        .as_array()
        .expect("a list")
        .iter()
        .map(|window| {
            let frame = &window["frame"];
            format!(
                "{} {},{} {}x{}",
                window["id"].as_str().unwrap_or_default(),
                frame["x"],
                frame["y"],
                frame["width"],
                frame["height"]
            )
        })
        .collect();
    lines.sort();
    lines
        .iter()
        .fold(String::new(), |all, line| all + line + "\n")
}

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

#[test]
fn when_two_smallest_sizes_do_not_fit_together_then_the_windows_come_to_rest() {
    let mut sim = Sim::single(CONFIG);
    sim.open_with_min_size("a", 800, 100);
    // `send` panics when the engine and the windows do not come to rest.
    sim.open_with_min_size("b", 800, 100);

    // Neither gives room below its own smallest size: the last one covers part of the first.
    let frames = sim.frames();
    assert_eq!(frames, "a 0,0 800x900\nb 400,0 800x900\n");
    assert_eq!(believed(&sim), frames);
    sim.take_effects();
    sim.send(Event::WindowFocused(WindowId::new("a")));
    assert_eq!(frames_set(&sim.take_effects()), Vec::<String>::new());
}

#[test]
fn when_a_window_answers_something_else_every_time_then_the_layout_still_comes_to_rest() {
    let mut sim = Sim::single(CONFIG);
    sim.open_hostile("a");
    sim.open("b");
    sim.open("c");
    sim.open("d");
    sim.close("c");

    // It is believed twice, then left as it answers: it covers part of its neighbour.
    assert_eq!(
        sim.frames(),
        "a 0,0 540x900\nb 420,0 380x900\nd 800,0 400x900\n"
    );
    sim.take_effects();
    sim.send(Event::WindowFocused(WindowId::new("b")));
    assert_eq!(frames_set(&sim.take_effects()), Vec::<String>::new());
    assert_eq!(believed(&sim), sim.frames());
}

#[test]
fn when_a_late_report_repeats_a_frame_asked_earlier_then_it_is_only_asked_again() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open("b");
    sim.open("c");
    sim.take_effects();

    // The report of the frame `a` had while two windows were open arrives after the third.
    sim.send(Event::WindowMoved {
        window: WindowId::new("a"),
        frame: Rect::new(0, 0, 600, 900),
    });

    let effects = sim.take_effects();
    assert_eq!(frames_set(&effects), vec!["a".to_owned()], "{effects:?}");
    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
    assert_eq!(believed(&sim), sim.frames());
}

#[test]
fn when_the_window_answers_a_frame_asked_earlier_again_after_being_asked_then_it_is_believed() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open("b");
    sim.open("c");

    // `a` really keeps 600: once after the third window opened, once more after it was asked
    // again.
    for _ in 0..2 {
        sim.send(Event::WindowMoved {
            window: WindowId::new("a"),
            frame: Rect::new(0, 0, 600, 900),
        });
    }

    let believed = believed(&sim);
    assert!(believed.contains("a 0,0 600x900"), "{believed}");
    assert!(believed.contains("b 600,0 200x900"), "{believed}");
}
