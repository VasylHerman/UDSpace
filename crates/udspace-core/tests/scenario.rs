//! Whole sessions against the simulated backend: what the user does, then what is on screen.

use udspace_core::config::Config;
use udspace_core::engine::{
    Capabilities, Effect, Engine, Event, WindowInfo, WindowKind, WindowState,
};
use udspace_core::layout::Rect;
use udspace_core::monitors::Monitor;
use udspace_core::sim::{Sim, monitor};
use udspace_core::tree::WindowId;
use udspace_core::workspaces::Refusal;

const CONFIG: &str = "
[mode.main.binding]
alt-h = 'focus left'
alt-l = 'focus right'
alt-j = 'focus down'
alt-k = 'focus up'
alt-shift-h = 'move left'
alt-f = 'fullscreen'
alt-1 = 'workspace 1'
alt-2 = 'workspace 2'
alt-shift-2 = 'move-node-to-workspace 2'
alt-q = 'close'
alt-o = 'close-all-windows-but-current'
alt-s = 'split vertical'
alt-m = 'move-mouse window-lazy-center'
alt-r = 'mode resize'
alt-shift-r = ['reload-config', 'mode main']

[mode.resize.binding]
h = 'resize width -100'
esc = 'mode main'

[[on-window-detected]]
if.app-id = 'mail'
run = 'move-node-to-workspace M'

[[on-window-detected]]
if.app-id = 'old'
if.during-startup = true
run = 'move-node-to-workspace S'
";

fn three_windows() -> Sim {
    let mut sim = Sim::single(CONFIG);
    for name in ["a", "b", "c"] {
        sim.open(name);
    }
    sim
}

#[test]
fn when_three_windows_open_and_one_is_moved_then_frames_follow() {
    let mut sim = three_windows();
    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
    assert_eq!(sim.focused(), "c");

    sim.press("alt-shift-h");

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 800,0 400x900\nc 400,0 400x900\n"
    );
    assert_eq!(
        sim.tree(),
        "workspace 1\n  tiles horizontal\n    window a\n    window c\n    window b\n"
    );
}

#[test]
fn when_focus_moves_by_key_then_the_system_is_told_once() {
    let mut sim = three_windows();
    sim.take_effects();

    sim.press("alt-h");

    assert_eq!(sim.focused(), "b");
    assert_eq!(sim.take_effects(), [Effect::Focus(WindowId::new("b"))]);
}

#[test]
fn when_a_key_changes_nothing_then_nothing_is_emitted_or_shown() {
    let mut sim = three_windows();
    sim.take_effects();

    sim.press("alt-l");

    assert_eq!(sim.take_effects(), []);
    assert_eq!(sim.messages(), [""; 0]);
}

#[test]
fn when_a_window_opens_then_it_goes_next_to_the_focused_one() {
    let mut sim = three_windows();
    sim.click("a");

    sim.open("d");

    assert_eq!(
        sim.frames(),
        "a 0,0 300x900\nb 600,0 300x900\nc 900,0 300x900\nd 300,0 300x900\n"
    );
    assert_eq!(sim.focused(), "d");
}

#[test]
fn when_the_focused_window_is_closed_by_key_then_the_rest_fill_the_space() {
    let mut sim = three_windows();

    sim.press("alt-q");

    assert_eq!(sim.frames(), "a 0,0 600x900\nb 600,0 600x900\n");
    assert_eq!(sim.focused(), "b");
}

#[test]
fn when_the_user_closes_a_window_then_focus_returns_to_the_one_used_before() {
    let mut sim = three_windows();
    sim.click("a");

    sim.close("a");

    assert_eq!(sim.frames(), "b 0,0 600x900\nc 600,0 600x900\n");
    assert_eq!(sim.focused(), "c");
}

#[test]
fn when_all_other_windows_are_closed_then_one_remains() {
    let mut sim = three_windows();
    sim.open_dialog("note");
    sim.click("b");

    sim.press("alt-o");

    assert_eq!(sim.frames(), "b 0,0 1200x900\n");
}

#[test]
fn when_the_workspace_changes_then_its_windows_are_hidden_and_shown() {
    let mut sim = three_windows();

    sim.press("alt-2");
    assert_eq!(sim.frames(), "");
    assert_eq!(sim.hidden(), "a b c");
    assert_eq!(sim.workspaces(), "main:2");

    sim.open("d");
    assert_eq!(sim.frames(), "d 0,0 1200x900\n");

    sim.press("alt-1");
    assert_eq!(sim.hidden(), "d");
    assert_eq!(sim.focused(), "c");
    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_a_window_is_sent_to_another_workspace_then_it_is_hidden_and_focus_stays() {
    let mut sim = three_windows();

    sim.press("alt-shift-2");

    assert_eq!(sim.hidden(), "c");
    assert_eq!(sim.frames(), "a 0,0 600x900\nb 600,0 600x900\n");
    assert_eq!(sim.focused(), "b");
    assert_eq!(sim.workspaces(), "main:1");
}

#[test]
fn when_a_hidden_window_gets_focus_from_the_system_then_its_workspace_is_shown() {
    let mut sim = three_windows();
    sim.press("alt-shift-2");

    sim.send(Event::WindowFocused(WindowId::new("c")));

    assert_eq!(sim.workspaces(), "main:2");
    assert_eq!(sim.frames(), "c 0,0 1200x900\n");
    assert_eq!(sim.hidden(), "a b");
}

#[test]
fn when_a_rule_matches_a_new_window_then_it_goes_to_its_workspace_unseen() {
    let mut sim = three_windows();

    sim.open("mail");

    assert_eq!(sim.hidden(), "mail");
    assert_eq!(sim.focused(), "c");
    assert_eq!(sim.workspaces(), "main:1");
    sim.command("workspace M");
    assert_eq!(sim.frames(), "mail 0,0 1200x900\n");
    assert_eq!(sim.focused(), "mail");
}

#[test]
fn when_rules_are_run_again_for_every_window_then_focus_is_kept() {
    let mut sim = Sim::single("[mode.main.binding]\nalt-x = 'focus left'\n");
    sim.open("a");
    sim.open("mail");
    sim.load_config(CONFIG);
    assert_eq!(
        sim.hidden(),
        "",
        "a new config does not run rules by itself"
    );
    sim.click("a");

    sim.command("run-callback --for-every-window on-window-detected");

    assert_eq!(sim.hidden(), "mail");
    assert_eq!(sim.focused(), "a");
    assert_eq!(sim.workspaces(), "main:1");
}

/// How many windows the last `run-callback` said a rule changed.
fn rules_applied(sim: &mut Sim) -> Vec<usize> {
    sim.take_effects()
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::WindowRulesApplied { changed } => Some(changed),
            _ => None,
        })
        .collect()
}

#[test]
fn when_rules_are_run_again_then_the_windows_a_rule_moved_are_counted() {
    let mut sim = Sim::single("");
    sim.open("a");
    sim.open("mail");
    sim.open("mail2");
    sim.load_config(&format!(
        "{CONFIG}\n[[on-window-detected]]\nif.app-id = 'mail2'\nrun = 'move-node-to-workspace M'\n"
    ));
    sim.click("a");
    sim.take_effects();

    sim.command("run-callback --for-every-window on-window-detected");

    assert_eq!(rules_applied(&mut sim), [2]);
    assert_eq!(sim.hidden(), "mail mail2");
}

#[test]
fn when_rules_are_run_again_and_every_window_is_in_place_then_nothing_is_counted() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open("mail");
    sim.click("a");
    sim.take_effects();

    sim.command("run-callback --for-every-window on-window-detected");

    assert_eq!(
        rules_applied(&mut sim),
        [0],
        "focusing a window to run its rules is no change"
    );
    assert_eq!(sim.focused(), "a");
}

#[test]
fn when_rules_are_run_again_for_the_focused_window_then_only_it_is_counted() {
    let mut sim = Sim::single("");
    sim.open("a");
    sim.open("mail");
    sim.load_config(CONFIG);
    sim.click("a");
    sim.take_effects();

    sim.command("run-callback on-window-detected");
    assert_eq!(rules_applied(&mut sim), [0], "no rule matches a");

    sim.click("mail");
    sim.take_effects();
    sim.command("run-callback on-window-detected");
    assert_eq!(rules_applied(&mut sim), [1]);
}

fn info(name: &str, frame: Rect) -> WindowInfo {
    WindowInfo {
        id: WindowId::new(name),
        app_id: name.to_owned(),
        app_name: name.to_owned(),
        title: name.to_owned(),
        frame,
        kind: WindowKind::Normal,
    }
}

fn one_monitor() -> Vec<Monitor> {
    vec![monitor("main", 0, 1200, 900)]
}

#[test]
fn when_udspace_starts_with_windows_open_then_they_are_tiled_and_startup_rules_run() {
    let config = Config::parse(CONFIG).expect("a valid config");
    let mut engine = Engine::new(config, Capabilities::default());
    let frame = Rect::new(10, 10, 300, 200);

    let effects = engine.handle(Event::Scan {
        monitors: one_monitor(),
        windows: vec![info("a", frame), info("old", frame)],
        focused: Some(WindowId::new("a")),
    });

    let hotkeys = |effect: &&Effect| matches!(effect, Effect::RegisterHotkeys(_));
    assert_eq!(effects.iter().filter(hotkeys).count(), 1);
    let rest: Vec<&Effect> = effects.iter().filter(|e| !hotkeys(e)).collect();
    assert_eq!(
        rest,
        [
            &Effect::Hide(WindowId::new("old")),
            &Effect::SetFrame {
                window: WindowId::new("a"),
                frame: Rect::new(0, 0, 1200, 900)
            },
        ],
        "'old' goes to its workspace, and 'a' has focus already"
    );
}

#[test]
fn when_a_window_opens_after_startup_then_startup_rules_do_not_apply() {
    let mut sim = Sim::single(CONFIG);

    sim.open("old");

    assert_eq!(sim.frames(), "old 0,0 1200x900\n");
}

#[test]
fn when_no_monitor_is_connected_then_windows_wait_for_one() {
    let mut sim = Sim::new(CONFIG, Vec::new());
    sim.take_effects();

    sim.open("a");
    sim.open("b");
    assert_eq!(sim.take_effects(), []);

    sim.connect(one_monitor());
    assert_eq!(sim.frames(), "a 0,0 600x900\nb 600,0 600x900\n");
}

#[test]
fn when_a_scan_no_longer_lists_a_window_then_it_is_dropped() {
    let mut sim = three_windows();

    let effects = sim.engine.handle(Event::Scan {
        monitors: one_monitor(),
        windows: vec![
            info("a", Rect::new(0, 0, 400, 900)),
            info("c", Rect::new(800, 0, 400, 900)),
        ],
        focused: Some(WindowId::new("c")),
    });

    assert_eq!(
        effects,
        [
            Effect::SetFrame {
                window: WindowId::new("a"),
                frame: Rect::new(0, 0, 600, 900)
            },
            Effect::SetFrame {
                window: WindowId::new("c"),
                frame: Rect::new(600, 0, 600, 900)
            },
        ]
    );
}

#[test]
fn when_the_backend_cannot_report_closed_windows_then_scans_are_wanted() {
    let config = || Config::parse(CONFIG).expect("a valid config");
    let blind = Capabilities {
        reports_closed_windows: false,
    };

    assert!(Engine::new(config(), blind).wants_periodic_scans());
    assert!(!Engine::new(config(), Capabilities::default()).wants_periodic_scans());
}

#[test]
fn when_the_user_drags_a_tiled_window_then_it_is_put_back() {
    let mut sim = three_windows();

    sim.drag("b", Rect::new(50, 50, 300, 300));

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_a_window_keeps_refusing_its_frame_then_the_engine_stops_insisting() {
    let mut sim = three_windows();
    // It keeps its size and refuses the position; a window that takes more room than its place
    // is given the room instead (see the scenarios of `min_size.rs`).
    let stubborn = Rect::new(430, 20, 400, 900);

    sim.drag("b", stubborn);
    sim.drag("b", stubborn);
    sim.take_effects();
    sim.drag("b", stubborn);

    assert_eq!(sim.take_effects(), []);
    assert!(sim.frames().contains("b 430,20 400x900"));

    sim.press("alt-q");
    assert_eq!(
        sim.frames(),
        "a 0,0 600x900\nb 600,0 600x900\n",
        "a new layout is asked for again"
    );
}

#[test]
fn when_a_dialog_opens_then_it_floats_and_keeps_its_frame() {
    let mut sim = three_windows();

    sim.open_dialog("save");

    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\nsave 100,100 400x300\n"
    );
    assert_eq!(sim.focused(), "save");
    sim.drag("save", Rect::new(5, 5, 200, 200));
    assert!(sim.frames().contains("save 5,5 200x200"));
}

/// Where a hidden window of 230 by 408 points is kept on a monitor of 1496 by 967 points, as
/// reported in issue 174: one point of it is left on the monitor.
const HIDING_SPOT: Rect = Rect {
    x: 1495,
    y: 914,
    width: 230,
    height: 408,
};

#[test]
fn when_a_floating_window_appears_out_of_sight_then_it_is_centred_on_its_monitor() {
    let mut sim = Sim::new(CONFIG, vec![monitor("built-in", 0, 1496, 967)]);
    sim.open("code");

    sim.open_dialog_at("calculator", HIDING_SPOT);

    assert_eq!(
        sim.frames(),
        "calculator 633,279 230x408\ncode 0,0 1496x967\n"
    );
    assert_eq!(sim.focused(), "calculator");
}

#[test]
fn when_a_floating_window_appears_partly_in_sight_then_it_keeps_its_frame() {
    let mut sim = Sim::new(CONFIG, vec![monitor("built-in", 0, 1496, 967)]);

    sim.open_dialog_at("calculator", Rect::new(1400, 900, 230, 408));

    assert_eq!(sim.frames(), "calculator 1400,900 230x408\n");
}

#[test]
fn when_a_floating_window_opens_on_another_monitor_than_its_workspace_then_it_is_centred_on_its_own()
 {
    let mut sim = Sim::new(
        CONFIG,
        vec![
            monitor("built-in", 0, 1496, 967),
            monitor("external", 1496, 1920, 1080),
        ],
    );
    sim.open("code");
    sim.command("focus-monitor right");
    // The application opens it where it was last: on the built-in monitor.
    sim.open_dialog_at("calculator", Rect::new(693, 248, 230, 408));

    assert_eq!(
        sim.frames(),
        "calculator 2341,336 230x408\ncode 0,0 1496x967\n"
    );
    assert_eq!(sim.focused(), "calculator");
}

#[test]
fn when_a_floating_window_out_of_sight_is_shown_again_then_it_is_centred_on_its_monitor() {
    let mut sim = Sim::new(CONFIG, vec![monitor("built-in", 0, 1496, 967)]);
    sim.open("code");
    // A window rule sends it to workspace M, which is not shown.
    sim.open_dialog_at("mail", HIDING_SPOT);
    assert_eq!(sim.hidden(), "mail");

    sim.command("workspace M");

    assert_eq!(sim.frames(), "mail 633,279 230x408\n");
}

/// Presses each key in turn and lists the window focused after each.
fn walk(sim: &mut Sim, keys: &[&str]) -> Vec<String> {
    keys.iter()
        .map(|key| {
            sim.press(key);
            sim.focused().to_owned()
        })
        .collect()
}

#[test]
fn when_a_floating_window_is_over_the_right_half_of_a_tile_then_focus_counts_it_after_that_tile() {
    let mut sim = three_windows();
    // Its centre, 650,450, is in the right half of b.
    sim.open_dialog_at("calculator", Rect::new(500, 300, 300, 300));
    assert_eq!(sim.focused(), "calculator");

    assert_eq!(walk(&mut sim, &["alt-l"]), ["c"]);
    assert_eq!(
        walk(&mut sim, &["alt-h", "alt-h", "alt-h"]),
        ["calculator", "b", "a"]
    );
    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-l", "alt-l"]),
        ["b", "calculator", "c"]
    );
}

#[test]
fn when_a_floating_window_is_over_the_left_half_of_a_tile_then_focus_counts_it_before_that_tile() {
    let mut sim = three_windows();
    // Its centre, 550,450, is in the left half of b.
    sim.open_dialog_at("calculator", Rect::new(400, 300, 300, 300));

    assert_eq!(walk(&mut sim, &["alt-h"]), ["a"]);
    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-l", "alt-l"]),
        ["calculator", "b", "c"]
    );
}

#[test]
fn when_focus_moves_past_a_floating_window_then_the_layout_stays_as_it_was() {
    let mut sim = three_windows();
    let frames = sim.frames();
    sim.open_dialog_at("calculator", Rect::new(500, 300, 300, 300));
    sim.click("a");

    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-l", "alt-l", "alt-l"]),
        ["b", "calculator", "c", "c"]
    );

    assert_eq!(
        sim.frames(),
        format!("{frames}calculator 500,300 300x300\n")
    );
    assert_eq!(
        sim.tree(),
        "workspace 1\n  tiles horizontal\n    window a\n    window b\n    window c\n  \
         floating: calculator\n"
    );
}

/// Three windows in a horizontal accordion, c on top, with Calculator over it.
fn accordion_with_calculator(frame: Rect) -> Sim {
    let mut sim = three_windows();
    sim.command("layout accordion horizontal");
    assert_eq!(
        sim.frames(),
        "a 0,0 1170x900\nb 30,0 1140x900\nc 30,0 1170x900\n"
    );
    sim.open_dialog_at("calculator", frame);
    assert_eq!(sim.focused(), "calculator");
    sim
}

#[test]
fn when_a_floating_window_is_over_an_accordion_then_focus_along_it_passes_the_window_once() {
    // Its centre, 550,450, is in the left half of c: the start of the accordion.
    let mut sim = accordion_with_calculator(Rect::new(400, 300, 300, 300));
    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-l", "alt-l", "alt-l"]),
        ["a", "b", "c", "c"]
    );
    assert_eq!(
        walk(&mut sim, &["alt-h", "alt-h", "alt-h", "alt-h"]),
        ["b", "a", "calculator", "calculator"]
    );

    // Its centre, 950,450, is in the right half of c: the end of the accordion.
    let mut sim = accordion_with_calculator(Rect::new(800, 300, 300, 300));
    assert_eq!(
        walk(&mut sim, &["alt-h", "alt-h", "alt-h", "alt-h"]),
        ["c", "b", "a", "a"]
    );
    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-l", "alt-l"]),
        ["b", "c", "calculator"]
    );
}

#[test]
fn when_a_floating_window_is_near_the_middle_of_an_accordion_then_its_place_does_not_follow_the_window_shown()
 {
    // The middle of a is 585, of c 615, of the whole accordion 600. Its centre, 600,450, is in
    // the right half of a and the left half of c, and in the right half of the accordion.
    let mut sim = accordion_with_calculator(Rect::new(450, 300, 300, 300));
    assert_eq!(
        walk(&mut sim, &["alt-h", "alt-h", "alt-h", "alt-h"]),
        ["c", "b", "a", "a"]
    );
    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-l", "alt-l", "alt-l"]),
        ["b", "c", "calculator", "calculator"]
    );
}

#[test]
fn when_a_floating_window_is_over_an_accordion_then_focus_across_it_reaches_the_window_from_the_one_shown()
 {
    // Its centre, 950,700, is in the lower half of c.
    let mut sim = accordion_with_calculator(Rect::new(800, 600, 300, 200));
    assert_eq!(walk(&mut sim, &["alt-k", "alt-j"]), ["c", "calculator"]);
    assert_eq!(walk(&mut sim, &["alt-h", "alt-j"]), ["c", "calculator"]);
    sim.click("b");
    assert_eq!(walk(&mut sim, &["alt-j", "alt-k"]), ["calculator", "b"]);
}

#[test]
fn when_a_floating_window_is_over_a_window_in_a_column_then_left_and_right_reach_it() {
    let mut sim = Sim::single(CONFIG);
    sim.open("a");
    sim.open("b");
    sim.command("layout tiles vertical");
    assert_eq!(sim.frames(), "a 0,0 1200x450\nb 0,450 1200x450\n");
    // Its centre, 850,175, is in the right half and the upper half of a.
    sim.open_dialog_at("calculator", Rect::new(700, 100, 300, 150));
    sim.click("a");

    assert_eq!(walk(&mut sim, &["alt-l", "alt-h"]), ["calculator", "a"]);
    assert_eq!(walk(&mut sim, &["alt-h"]), ["a"]);
    assert_eq!(walk(&mut sim, &["alt-k", "alt-j"]), ["calculator", "a"]);
    assert_eq!(walk(&mut sim, &["alt-j"]), ["b"]);
    // From the floating window, the direction pressed goes on as from a.
    assert_eq!(
        walk(&mut sim, &["alt-k", "alt-k", "alt-j"]),
        ["a", "calculator", "a"]
    );
    // Calculator is above a, so down from it is a, then b.
    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-j", "alt-j"]),
        ["calculator", "a", "b"]
    );
}

#[test]
fn when_a_floating_window_is_over_a_window_in_a_row_then_up_and_down_reach_it() {
    let mut sim = three_windows();
    // Its centre, 650,700, is in the lower half of b.
    sim.open_dialog_at("calculator", Rect::new(500, 600, 300, 200));
    sim.click("b");

    assert_eq!(walk(&mut sim, &["alt-j", "alt-k"]), ["calculator", "b"]);
    assert_eq!(walk(&mut sim, &["alt-l"]), ["calculator"]);
}

#[test]
fn when_a_floating_window_is_focused_then_layout_changes_the_container_of_the_tile_under_it() {
    let mut sim = three_windows();
    sim.open_dialog_at("calculator", Rect::new(500, 300, 300, 300));
    assert_eq!(sim.focused(), "calculator");

    sim.command("layout accordion");
    assert_eq!(
        sim.frames(),
        "a 0,0 1170x900\nb 30,0 1140x900\nc 30,0 1170x900\ncalculator 500,300 300x300\n"
    );
    sim.command("layout tiles horizontal vertical");
    sim.command("layout tiles horizontal vertical");
    assert_eq!(
        sim.tree(),
        "workspace 1\n  tiles vertical\n    window a\n    window b\n    window c\n  \
         floating: calculator\n"
    );
    assert_eq!(sim.focused(), "calculator");
}

#[test]
fn when_a_floating_window_is_off_the_tiles_then_focus_counts_it_beside_the_nearest_tile() {
    let mut sim = three_windows();
    // Its centre, 1300,450, is right of the monitor, nearest to c and beyond it.
    sim.open_dialog_at("calculator", Rect::new(1100, 300, 400, 300));
    assert_eq!(sim.focused(), "calculator");

    assert_eq!(sim.command_line("focus right"), Err(Refusal::NothingThere));
    assert_eq!(walk(&mut sim, &["alt-h", "alt-l"]), ["c", "calculator"]);
}

/// Two windows with a gap of 10 between them and of 20 at the left edge.
fn two_windows_with_gaps() -> Sim {
    let mut sim = Sim::single(&format!(
        "[gaps]\ninner.horizontal = 10\nouter.left = 20\n{CONFIG}"
    ));
    sim.open("a");
    sim.open("b");
    assert_eq!(sim.frames(), "a 20,0 585x900\nb 615,0 585x900\n");
    sim
}

#[test]
fn when_the_centre_of_a_floating_window_is_in_the_gap_between_tiles_then_the_nearest_tile_counts() {
    let mut sim = two_windows_with_gaps();
    // Its centre, 610,450, is in the gap, nearer to b: before b.
    sim.open_dialog_at("calculator", Rect::new(460, 300, 300, 300));

    assert_eq!(
        walk(&mut sim, &["alt-h", "alt-l", "alt-l"]),
        ["a", "calculator", "b"]
    );
    assert_eq!(walk(&mut sim, &["alt-h", "alt-h"]), ["calculator", "a"]);
}

#[test]
fn when_the_centre_of_a_floating_window_is_in_the_outer_gap_then_the_nearest_tile_counts() {
    let mut sim = two_windows_with_gaps();
    // Its centre, 10,450, is in the gap at the left edge, before a.
    sim.open_dialog_at("calculator", Rect::new(-140, 300, 300, 300));

    assert_eq!(walk(&mut sim, &["alt-l", "alt-l"]), ["a", "b"]);
    assert_eq!(walk(&mut sim, &["alt-h", "alt-h"]), ["a", "calculator"]);
}

#[test]
fn when_several_floating_windows_are_over_one_tile_then_focus_counts_them_in_the_order_of_their_centres()
 {
    let mut sim = three_windows();
    // Centres 450, 650 and 750: one in the left half of b, two in the right half.
    sim.open_dialog_at("notes", Rect::new(650, 300, 200, 300));
    sim.open_dialog_at("calculator", Rect::new(550, 300, 200, 300));
    sim.open_dialog_at("clock", Rect::new(350, 300, 200, 300));
    sim.click("a");

    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-l", "alt-l", "alt-l", "alt-l"]),
        ["clock", "b", "calculator", "notes", "c"]
    );
}

#[test]
fn when_a_floating_window_is_alone_on_its_workspace_then_focus_says_there_is_nothing_there() {
    let mut sim = Sim::single(CONFIG);
    sim.open_dialog("calculator");

    assert_eq!(sim.command_line("focus right"), Err(Refusal::NothingThere));
    assert_eq!(sim.focused(), "calculator");
}

#[test]
fn when_a_floating_window_leaves_fullscreen_then_it_returns_to_its_frame() {
    let mut sim = three_windows();
    sim.open_dialog("save");

    sim.press("alt-f");
    assert!(sim.frames().contains("save 0,0 1200x900"));

    sim.press("alt-f");
    assert!(sim.frames().contains("save 100,100 400x300"));
}

#[test]
fn when_a_tiled_window_goes_fullscreen_then_only_it_changes() {
    let mut sim = three_windows();

    sim.press("alt-f");
    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 0,0 1200x900\n"
    );
    sim.press("alt-f");
    assert!(sim.frames().contains("c 800,0 400x900"));
}

#[test]
fn when_the_mode_changes_then_exactly_its_bindings_are_registered() {
    let mut sim = three_windows();
    let main = sim.hotkeys();
    assert_eq!(main.len(), 15);

    sim.press("alt-r");
    assert_eq!(sim.engine.mode(), "resize");
    assert_eq!(sim.hotkeys(), ["esc", "h"]);

    sim.press("h");
    assert_eq!(
        sim.frames(),
        "a 0,0 450x900\nb 450,0 450x900\nc 900,0 300x900\n"
    );

    sim.press("esc");
    assert_eq!(sim.hotkeys(), main);
}

#[test]
fn when_a_command_cannot_work_as_configured_then_the_user_is_told() {
    let mut sim = three_windows();

    sim.press("alt-s");

    assert_eq!(sim.messages().len(), 1);
    assert!(sim.messages()[0].starts_with("split vertical: 'split' has no effect"));
}

#[test]
fn when_a_command_from_outside_is_refused_then_the_reason_is_always_given() {
    let mut sim = three_windows();

    sim.command("focus right");
    sim.command("mode nowhere");

    assert_eq!(
        sim.messages(),
        [
            "focus right: there is no window in that direction",
            "mode nowhere: there is no mode named 'nowhere'"
        ]
    );
}

#[test]
fn when_the_config_is_reloaded_then_the_new_bindings_and_layout_apply() {
    let mut sim = three_windows();
    sim.press("alt-r");

    sim.press("esc");
    sim.press("alt-shift-r");
    assert_eq!(sim.reloads(), 1);

    sim.press("alt-r");
    sim.load_config("[gaps]\ninner.horizontal = 30\n[mode.main.binding]\nalt-x = 'close'\n");

    assert_eq!(sim.engine.mode(), "main", "the resize mode is gone");
    assert_eq!(sim.hotkeys(), ["alt-x"]);
    assert_eq!(
        sim.frames(),
        "a 0,0 380x900\nb 410,0 380x900\nc 820,0 380x900\n"
    );
}

#[test]
fn when_the_pointer_is_asked_to_a_window_then_it_moves_unless_it_is_there() {
    let mut sim = three_windows();

    sim.press("alt-m");
    assert_eq!(sim.pointer(), (1000, 450));

    sim.command("move-mouse monitor-lazy-center");
    assert_eq!(sim.pointer(), (1000, 450), "it is on the monitor already");
    sim.command("move-mouse monitor-force-center");
    assert_eq!(sim.pointer(), (600, 450));
}

#[test]
fn when_an_application_is_hidden_then_its_windows_leave_the_layout_until_it_returns() {
    let mut sim = three_windows();

    sim.send(Event::AppHidden {
        app_id: "b".to_owned(),
        hidden: true,
    });
    assert!(sim.frames().contains("a 0,0 600x900\n"));
    assert!(sim.frames().contains("c 600,0 600x900\n"));

    sim.send(Event::AppHidden {
        app_id: "b".to_owned(),
        hidden: false,
    });
    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

fn state(window: &str, state: WindowState) -> Event {
    Event::WindowState {
        window: WindowId::new(window),
        state,
    }
}

#[test]
fn when_a_window_is_minimized_and_restored_then_it_returns_to_its_place() {
    let mut sim = three_windows();

    sim.send(state("b", WindowState::Minimized));
    assert!(sim.frames().contains("a 0,0 600x900\n"), "{}", sim.frames());
    assert!(
        sim.frames().contains("c 600,0 600x900\n"),
        "{}",
        sim.frames()
    );

    sim.send(state("b", WindowState::Normal));
    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_a_resized_window_is_minimized_and_restored_then_it_has_its_share_again() {
    let mut sim = three_windows();
    sim.command("focus left");
    sim.command("resize width +100");
    let before = sim.frames();

    sim.send(state("b", WindowState::Minimized));
    sim.send(state("b", WindowState::Normal));
    assert_eq!(sim.frames(), before);
}

#[test]
fn when_the_focused_window_is_minimized_then_focus_moves_to_another_window() {
    let mut sim = three_windows();
    assert_eq!(sim.focused(), "c");

    sim.send(state("c", WindowState::Minimized));
    assert_ne!(sim.focused(), "c");
    sim.take_effects();

    // A command acts on the window that has focus now, not on the minimized one.
    sim.command("close");
    assert!(
        !sim.take_effects()
            .contains(&Effect::Close(WindowId::new("c"))),
        "the minimized window was closed"
    );
}

#[test]
fn when_a_window_enters_the_fullscreen_of_the_system_then_it_is_left_alone_until_it_returns() {
    let mut sim = three_windows();
    sim.take_effects();

    sim.send(state("b", WindowState::NativeFullscreen));
    let effects = sim.take_effects();
    let touched_b = effects.iter().any(|effect| match effect {
        Effect::SetFrame { window, .. } | Effect::Hide(window) | Effect::Show(window) => {
            *window == WindowId::new("b")
        }
        _ => false,
    });
    assert!(!touched_b, "{effects:?}");
    assert!(sim.frames().contains("a 0,0 600x900\n"), "{}", sim.frames());
    assert!(
        sim.frames().contains("c 600,0 600x900\n"),
        "{}",
        sim.frames()
    );

    sim.send(state("b", WindowState::Normal));
    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_the_place_of_a_minimized_window_is_gone_then_it_returns_to_the_end() {
    let mut sim = three_windows();
    // Put b and c in a container of their own, then minimize c: the container holds one
    // window and is dissolved.
    sim.command("join-with left");
    sim.send(state("c", WindowState::Minimized));
    assert!(sim.frames().contains("a 0,0 600x900\n"), "{}", sim.frames());
    assert!(
        sim.frames().contains("b 600,0 600x900\n"),
        "{}",
        sim.frames()
    );

    sim.send(state("c", WindowState::Normal));
    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_a_minimized_window_of_a_hidden_application_is_shown_then_it_stays_minimized() {
    let mut sim = three_windows();
    sim.send(state("b", WindowState::Minimized));
    sim.send(Event::AppHidden {
        app_id: "b".to_owned(),
        hidden: true,
    });
    sim.send(Event::AppHidden {
        app_id: "b".to_owned(),
        hidden: false,
    });
    assert!(sim.frames().contains("a 0,0 600x900\n"), "{}", sim.frames());
    assert!(
        sim.frames().contains("c 600,0 600x900\n"),
        "{}",
        sim.frames()
    );

    sim.send(state("b", WindowState::Normal));
    assert_eq!(
        sim.frames(),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_the_backend_is_told_everything_again_then_hidden_windows_are_hidden_again() {
    let mut sim = three_windows();
    sim.command("move-node-to-workspace 2");
    sim.take_effects();

    let effects = sim.engine.resync();
    assert!(
        effects.contains(&Effect::Hide(WindowId::new("c"))),
        "{effects:?}"
    );
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::RegisterHotkeys(combos) if !combos.is_empty())),
        "{effects:?}"
    );
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Focus(_))),
        "{effects:?}"
    );
    // Windows that are where they belong are not moved again.
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::SetFrame { .. })),
        "{effects:?}"
    );
}

#[test]
fn when_an_application_quits_then_its_windows_are_gone() {
    let mut sim = three_windows();

    sim.send(Event::AppQuit {
        app_id: "b".to_owned(),
    });

    assert_eq!(
        sim.tree(),
        "workspace 1\n  tiles horizontal\n    window a\n    window c\n"
    );
}

#[test]
fn when_a_second_monitor_is_used_then_each_shows_its_own_workspace() {
    let two = || {
        vec![
            monitor("main", 0, 1200, 900),
            monitor("side", 1200, 1000, 800),
        ]
    };
    let mut sim = Sim::new(CONFIG, two());
    sim.open("a");
    sim.open("b");
    assert_eq!(sim.workspaces(), "main:1 side:2");

    sim.command("move-node-to-monitor right");
    assert_eq!(sim.frames(), "a 0,0 1200x900\nb 1200,0 1000x800\n");
    assert_eq!(sim.hidden(), "");

    sim.command("focus right");
    assert_eq!(sim.focused(), "b");

    sim.connect(vec![monitor("main", 0, 1200, 900)]);
    assert_eq!(sim.workspaces(), "main:2");
    assert_eq!(sim.frames(), "b 0,0 1200x900\n");
    assert_eq!(sim.hidden(), "a");

    sim.connect(two());
    assert_eq!(sim.workspaces(), "main:1 side:2");
    assert_eq!(sim.frames(), "a 0,0 1200x900\nb 1200,0 1000x800\n");
}

// Modes and callbacks.

const MODES: &str = "
[mode.main.binding]
alt-s = 'mode service'
alt-h = 'focus left'

[mode.service.binding]
esc = 'mode main'
r = ['flatten-workspace-tree', 'mode main']
s = 'mode service'
";

fn pointer_moves(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|effect| matches!(effect, Effect::MovePointer { .. }))
        .count()
}

fn registrations(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|effect| matches!(effect, Effect::RegisterHotkeys(_)))
        .count()
}

#[test]
fn when_switching_to_a_mode_and_back_then_exactly_its_bindings_are_registered() {
    let mut sim = Sim::single(MODES);
    assert_eq!(sim.engine.mode(), "main");
    assert_eq!(sim.hotkeys(), ["alt-h", "alt-s"]);

    sim.press("alt-s");
    assert_eq!(sim.hotkeys(), ["esc", "r", "s"]);

    sim.press("r");
    assert_eq!(sim.engine.mode(), "main");
    assert_eq!(sim.hotkeys(), ["alt-h", "alt-s"]);
}

#[test]
fn when_the_active_mode_is_chosen_again_then_nothing_is_registered() {
    let mut sim = Sim::single(MODES);
    sim.press("alt-s");
    sim.take_effects();

    sim.press("s");

    assert_eq!(sim.take_effects(), []);
}

#[test]
fn when_the_mode_changes_then_its_callback_runs_once_per_change() {
    let config = format!("on-mode-changed = ['move-mouse monitor-force-center']\n{MODES}");
    let mut sim = Sim::single(&config);
    sim.take_effects();

    sim.press("alt-s");
    let effects = sim.take_effects();
    assert_eq!((registrations(&effects), pointer_moves(&effects)), (1, 1));

    sim.press("s");
    assert_eq!(sim.take_effects(), []);

    sim.press("esc");
    let effects = sim.take_effects();
    assert_eq!((registrations(&effects), pointer_moves(&effects)), (1, 1));
}

#[test]
fn when_the_mode_callback_changes_the_mode_then_it_does_not_run_for_ever() {
    let config = format!("on-mode-changed = ['mode service', 'mode main']\n{MODES}");
    let mut sim = Sim::single(&config);

    sim.press("alt-s");

    assert_eq!(sim.engine.mode(), "main");
    assert_eq!(sim.hotkeys(), ["alt-h", "alt-s"]);
    assert_eq!(
        sim.messages(),
        ["on-mode-changed changed the mode to 'main'; it was not run again for that change"]
    );
}

#[test]
fn when_focus_moves_to_another_monitor_then_the_callback_runs_once_per_change() {
    let config =
        format!("on-focused-monitor-changed = ['move-mouse monitor-lazy-center']\n{MODES}");
    let two = vec![
        monitor("main", 0, 1200, 900),
        monitor("side", 1200, 1000, 800),
    ];
    let mut sim = Sim::new(&config, two);
    sim.open("a");
    sim.open("b");
    assert_eq!(
        pointer_moves(&sim.take_effects()),
        0,
        "starting is not a change"
    );

    sim.press("alt-h");
    assert_eq!(pointer_moves(&sim.take_effects()), 0, "the same monitor");

    sim.command("focus-monitor right");
    assert_eq!(pointer_moves(&sim.take_effects()), 1);
    assert_eq!(sim.pointer(), (1700, 400));

    sim.command("workspace 9");
    assert_eq!(
        pointer_moves(&sim.take_effects()),
        0,
        "another workspace, the same monitor"
    );

    sim.command("workspace 1");
    assert_eq!(pointer_moves(&sim.take_effects()), 1);
    assert_eq!(sim.pointer(), (600, 450));
}

#[test]
fn when_the_monitor_callback_moves_focus_then_it_does_not_run_for_ever() {
    let config = format!("on-focused-monitor-changed = ['focus-monitor prev']\n{MODES}");
    let two = vec![
        monitor("main", 0, 1200, 900),
        monitor("side", 1200, 1000, 800),
    ];
    let mut sim = Sim::new(&config, two);
    let focused_workspace = |sim: &Sim| {
        let engine = &sim.engine;
        engine
            .tree()
            .workspace_name(engine.focus().workspace())
            .map(str::to_owned)
    };

    sim.command("focus-monitor right");

    assert_eq!(
        focused_workspace(&sim).as_deref(),
        Some("1"),
        "the callback sent focus back once and was not run for its own change"
    );
    assert_eq!(sim.messages(), [""; 0]);
}

#[test]
fn when_udspace_has_started_then_the_startup_commands_run_once() {
    let config = format!("after-startup-command = ['workspace 5', 'mode service']\n{MODES}");
    let mut sim = Sim::single(&config);

    assert_eq!(sim.workspaces(), "main:5");
    assert_eq!(sim.engine.mode(), "service");
    assert_eq!(sim.hotkeys(), ["esc", "r", "s"]);

    sim.press("esc");
    sim.command("workspace 1");
    sim.scan();
    assert_eq!(
        sim.workspaces(),
        "main:1",
        "a later scan does not start again"
    );
    assert_eq!(sim.engine.mode(), "main");
}

// Command chains.

const CHAINS: &str = "
[mode.main.binding]
alt-l = 'focus right || workspace 2'
alt-h = 'focus left && close'
alt-k = ['focus right', 'close']
alt-s = 'split vertical || close'

[[on-window-detected]]
if.app-id = 'mail'
run = 'move-node-to-workspace M && workspace M'
";

fn three_windows_with(config: &str) -> Sim {
    let mut sim = Sim::single(config);
    for name in ["a", "b", "c"] {
        sim.open(name);
    }
    sim
}

#[test]
fn when_a_binding_falls_back_with_or_then_the_second_command_runs_only_if_the_first_failed() {
    let mut sim = three_windows_with(CHAINS);
    sim.click("b");

    sim.press("alt-l");
    assert_eq!(sim.focused(), "c");
    assert_eq!(sim.workspaces(), "main:1");

    sim.press("alt-l");
    assert_eq!(sim.workspaces(), "main:2");
    assert_eq!(sim.messages(), [""; 0]);
}

#[test]
fn when_a_binding_joins_with_and_then_the_second_command_runs_only_if_the_first_worked() {
    let mut sim = three_windows_with(CHAINS);
    sim.click("a");

    sim.press("alt-h");
    assert_eq!(sim.hidden(), "");
    assert_eq!(sim.frames().lines().count(), 3);

    sim.click("b");
    sim.press("alt-h");
    assert_eq!(sim.frames(), "b 0,0 600x900\nc 600,0 600x900\n");
}

#[test]
fn when_a_binding_has_a_list_then_every_item_runs_whatever_happened() {
    let mut sim = three_windows_with(CHAINS);

    sim.press("alt-k");

    assert_eq!(sim.frames(), "a 0,0 600x900\nb 600,0 600x900\n");
}

#[test]
fn when_a_failure_worth_telling_is_handled_by_or_then_nothing_is_shown() {
    let mut sim = three_windows_with(CHAINS);

    sim.press("alt-s");

    assert_eq!(sim.messages(), [""; 0]);
    assert_eq!(sim.frames(), "a 0,0 600x900\nb 600,0 600x900\n");
}

#[test]
fn when_a_window_rule_chains_commands_then_they_run_in_order() {
    let mut sim = three_windows_with(CHAINS);

    sim.open("mail");

    assert_eq!(sim.workspaces(), "main:M");
    assert_eq!(sim.frames(), "mail 0,0 1200x900\n");
}

#[test]
fn when_a_command_text_runs_from_outside_then_its_result_is_that_of_the_whole_text() {
    let mut sim = three_windows_with(CHAINS);

    assert_eq!(sim.command_line("focus right || workspace 2"), Ok(()));
    assert_eq!(sim.messages(), [""; 0]);
    assert_eq!(sim.workspaces(), "main:2");

    assert_eq!(
        sim.command_line("workspace-back-and-forth && focus right"),
        Err(Refusal::NothingThere)
    );
    assert_eq!(sim.workspaces(), "main:1");
    assert_eq!(
        sim.messages(),
        ["focus right: there is no window in that direction"]
    );

    assert_eq!(sim.command_line("focus right ; focus left"), Ok(()));
    assert_eq!(sim.messages().len(), 2);
}

#[test]
fn when_focus_enters_a_column_with_a_floating_window_then_it_reaches_the_tile_used_last() {
    let mut sim = three_windows();
    sim.command("join-with left");
    assert_eq!(
        sim.frames(),
        "a 0,0 600x900\nb 600,0 600x450\nc 600,450 600x450\n"
    );
    // Its centre, 900,825, is in the lower half of c: after c in its column.
    sim.open_dialog_at("calculator", Rect::new(750, 750, 300, 150));
    sim.click("c");
    sim.click("a");

    assert_eq!(walk(&mut sim, &["alt-l"]), ["c"]);
}

#[test]
fn when_a_window_rule_runs_the_rules_again_then_they_are_not_run_from_inside_themselves() {
    let mut sim = Sim::single("[[on-window-detected]]\nrun = 'run-callback on-window-detected'\n");
    sim.open("a");

    assert_eq!(sim.frames(), "a 0,0 1200x900\n");
    assert!(
        sim.messages().iter().any(|m| m.contains("not run again")),
        "{:?}",
        sim.messages()
    );
    // From a key press, the rules run once more, and stop there again.
    sim.command("run-callback on-window-detected");
    assert_eq!(sim.focused(), "a");
}

#[test]
fn when_the_neighbours_are_resized_while_a_window_is_minimized_then_it_returns_with_its_share() {
    let mut sim = three_windows();
    sim.send(state("b", WindowState::Minimized));
    sim.click("a");
    sim.command("resize width +100");
    assert_eq!(
        sim.frames(),
        "a 0,0 700x900\nb 400,0 400x900\nc 700,0 500x900\n"
    );

    sim.send(state("b", WindowState::Normal));
    // b takes the third it had; a and c share the rest as they did.
    assert!(
        sim.frames().contains("b 467,0 400x900\n"),
        "{}",
        sim.frames()
    );
}

#[test]
fn when_the_outer_gaps_do_not_fit_on_the_monitor_then_they_are_left_out() {
    let mut sim = Sim::single(&format!(
        "[gaps]\nouter.left = 2000000000\nouter.right = 2000000000\nouter.top = 10\n{CONFIG}"
    ));
    sim.open("a");
    assert_eq!(sim.frames(), "a 0,10 1200x890\n");
}

#[test]
fn when_a_floating_window_is_at_the_far_end_of_the_coordinates_then_focus_still_works() {
    let mut sim = three_windows();
    sim.open_dialog_at("calculator", Rect::new(500, 300, 300, 300));
    sim.drag("calculator", Rect::new(i32::MIN, i32::MIN, 0, 0));
    sim.click("calculator");
    // Every tile is as far as can be counted; the one used last wins.
    assert_eq!(walk(&mut sim, &["alt-l"]), ["c"]);
}

#[test]
fn when_a_floating_window_is_over_an_accordion_inside_an_accordion_then_focus_reaches_it_and_returns()
 {
    let mut sim = three_windows();
    sim.click("b");
    sim.command("join-with right");
    sim.command("layout accordion vertical");
    sim.click("a");
    sim.command("layout accordion horizontal");
    // Its centre, 600,450, is in the right half of the outer accordion.
    sim.open_dialog_at("calculator", Rect::new(450, 300, 300, 300));
    sim.click("a");

    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-l", "alt-l"]),
        ["b", "calculator", "calculator"]
    );
    assert_eq!(
        walk(&mut sim, &["alt-h", "alt-h", "alt-h"]),
        ["b", "a", "a"]
    );
}

#[test]
fn when_focus_crosses_to_another_monitor_then_it_reaches_a_floating_window_at_its_edge() {
    let mut sim = Sim::new(
        CONFIG,
        vec![monitor("L", 0, 1200, 900), monitor("R", 1200, 1200, 900)],
    );
    sim.open("a");
    sim.command("focus-monitor right");
    sim.open("b");
    // Its centre, 1250,400, is in the left half of b.
    sim.open_dialog_at("calculator", Rect::new(1150, 300, 200, 200));
    sim.click("a");

    assert_eq!(
        walk(&mut sim, &["alt-l", "alt-l", "alt-h", "alt-h"]),
        ["calculator", "b", "calculator", "a"]
    );
}

#[test]
fn when_a_tile_is_fullscreen_then_left_retraces_right_past_a_floating_window() {
    let mut sim = three_windows();
    // Its centre, 1000,400, is in the right half of c.
    sim.open_dialog_at("calculator", Rect::new(900, 300, 200, 200));
    sim.click("b");
    sim.press("alt-f");

    assert_eq!(walk(&mut sim, &["alt-l", "alt-l"]), ["c", "calculator"]);
    assert_eq!(
        walk(&mut sim, &["alt-h", "alt-h", "alt-h"]),
        ["c", "b", "a"]
    );
}
