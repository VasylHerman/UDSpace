//! Behaviour of workspaces on one and two monitors: switch, move, unplug, replug.

use std::fmt::Write as _;

use udspace_core::command::{Cycle, Direction, MonitorTarget};
use udspace_core::config::Config;
use udspace_core::focus::Focus;
use udspace_core::layout::Rect;
use udspace_core::monitors::{Monitor, MonitorId, Monitors};
use udspace_core::tree::{Target, Tree, WindowId};
use udspace_core::workspaces::{Refusal, Workspaces};

struct World {
    tree: Tree,
    focus: Focus,
    monitors: Monitors,
    config: Config,
}

fn monitor(id: &str, x: i32, is_main: bool) -> Monitor {
    let frame = Rect::new(x, 0, 1920, 1080);
    Monitor {
        id: MonitorId::new(id),
        name: format!("Display {id}"),
        frame,
        visible: frame,
        is_main,
        is_built_in: is_main,
    }
}

fn left() -> Monitor {
    monitor("L", 0, true)
}

fn right() -> Monitor {
    monitor("R", 1920, false)
}

impl World {
    /// Starts with the given monitors; the main monitor's workspace is focused.
    fn new(config: &str, monitors: Vec<Monitor>) -> Self {
        let config = Config::parse(config).expect("a valid config");
        let mut tree = Tree::new();
        let mut state = Monitors::new();
        state.update(monitors);
        state.settle(&mut tree, &config, None);
        let first = state
            .main()
            .and_then(|main| state.shown_on(&main.id))
            .expect("a monitor that shows a workspace");
        Self {
            tree,
            focus: Focus::new(first),
            monitors: state,
            config,
        }
    }

    fn two(config: &str) -> Self {
        Self::new(config, vec![left(), right()])
    }

    fn run(&mut self) -> Workspaces<'_> {
        Workspaces {
            tree: &mut self.tree,
            focus: &mut self.focus,
            monitors: &mut self.monitors,
            config: &self.config,
        }
    }

    fn connect(&mut self, monitors: Vec<Monitor>) {
        self.monitors.update(monitors);
        self.run().settle();
    }

    /// Opens a window on the focused workspace and focuses it.
    fn open(&mut self, name: &str) {
        let root = self.tree.root(self.focus.workspace()).expect("root");
        self.tree
            .insert_window(WindowId::new(name), Target::end_of(root))
            .expect("a new window");
        self.focus
            .focus_window(&mut self.tree, &WindowId::new(name));
    }

    /// Each monitor with its workspace and windows; `*` marks the focused workspace.
    fn show(&self) -> String {
        let mut text = String::new();
        let mut seen = Vec::new();
        for monitor in self.monitors.list() {
            let workspace = self.monitors.shown_on(&monitor.id).expect("a workspace");
            assert!(!seen.contains(&workspace), "a workspace is shown twice");
            seen.push(workspace);
            let name = self.tree.workspace_name(workspace).expect("a name");
            let mark = if workspace == self.focus.workspace() {
                "*"
            } else {
                ""
            };
            write!(text, "{}: {name}{mark}", monitor.id.as_str()).expect("a string");
            let root = self.tree.root(workspace).expect("root");
            for node in self.tree.windows_in(root) {
                write!(text, " {}", self.tree.window(node).expect("a window")).expect("a string");
            }
            text.push('\n');
        }
        text
    }

    fn workspace_of(&self, window: &str) -> &str {
        let node = self.tree.node_of(&WindowId::new(window)).expect("a window");
        let workspace = self.tree.workspace_of(node).expect("a workspace");
        self.tree.workspace_name(workspace).expect("a name")
    }
}

const NEXT: MonitorTarget = MonitorTarget::Cycle(Cycle::Next);
const PINS: &str = "[workspace-to-monitor-force-assignment]\n1 = 'main'\n2 = 'secondary'\n";

// Start.

#[test]
fn when_udspace_starts_then_every_monitor_shows_its_own_workspace() {
    let world = World::two("");

    assert_eq!(world.show(), "L: 1*\nR: 2\n");
}

#[test]
fn when_persistent_workspaces_are_set_then_monitors_take_them_in_order() {
    let world = World::two("persistent-workspaces = ['web', 'code', 'chat']");

    assert_eq!(world.show(), "L: web*\nR: code\n");
    let (tree, config) = (&world.tree, &world.config);
    let chat = tree.workspace("chat").expect("persistent workspaces exist");
    assert!(world.monitors.exists(tree, config, chat));
}

#[test]
fn when_a_workspace_is_pinned_then_its_monitor_starts_with_it() {
    let world = World::two(
        "persistent-workspaces = ['1', '2', '3']\n\
         [workspace-to-monitor-force-assignment]\n3 = 'secondary'\n",
    );

    assert_eq!(world.show(), "L: 1*\nR: 3\n");
}

// Switching.

#[test]
fn when_a_new_workspace_is_opened_then_it_replaces_the_one_on_the_focused_monitor() {
    let mut world = World::two("");
    world.open("a");

    world.run().switch_to("5");

    assert_eq!(world.show(), "L: 5*\nR: 2\n");
    assert_eq!(world.workspace_of("a"), "1");
}

#[test]
fn when_switching_to_a_workspace_of_another_monitor_then_it_stays_on_that_monitor() {
    let mut world = World::two("");

    world.run().switch_to("2");

    assert_eq!(world.show(), "L: 1\nR: 2*\n");
}

#[test]
fn when_a_hidden_workspace_is_opened_then_it_returns_to_the_monitor_it_was_on() {
    let mut world = World::two("");
    world.run().switch_to("5");
    world.run().switch_to("1");
    world.run().switch_to("2");

    world.run().switch_to("5");

    assert_eq!(world.show(), "L: 5*\nR: 2\n");
}

#[test]
fn when_going_back_and_forth_then_the_two_last_workspaces_alternate() {
    let mut world = World::two("");
    assert_eq!(
        world.run().back_and_forth(),
        Err(Refusal::NoPreviousWorkspace)
    );
    world.run().switch_to("5");

    world.run().back_and_forth().expect("a previous workspace");
    assert_eq!(world.show(), "L: 1*\nR: 2\n");
    world.run().back_and_forth().expect("a previous workspace");
    assert_eq!(world.show(), "L: 5*\nR: 2\n");
}

#[test]
fn when_an_empty_workspace_is_left_then_it_stops_existing_unless_persistent() {
    let mut world = World::two("persistent-workspaces = ['1', '2']");
    world.run().switch_to("5");
    world.run().switch_to("1");

    let (tree, config) = (&world.tree, &world.config);
    let exists = |name: &str| {
        let workspace = tree.workspace(name).expect("known to the tree");
        world.monitors.exists(tree, config, workspace)
    };
    assert!(exists("1"));
    assert!(exists("2"));
    assert!(!exists("5"));
}

#[test]
fn when_a_monitor_is_focused_then_its_workspace_is_focused() {
    let mut world = World::two("");

    world
        .run()
        .focus_monitor(MonitorTarget::Direction(Direction::Right))
        .expect("a monitor on the right");
    assert_eq!(world.show(), "L: 1\nR: 2*\n");

    assert_eq!(
        world
            .run()
            .focus_monitor(MonitorTarget::Direction(Direction::Right)),
        Err(Refusal::NoSuchMonitor)
    );
    assert_eq!(world.run().focus_monitor(NEXT), Err(Refusal::NoSuchMonitor));
    world
        .run()
        .focus_monitor(MonitorTarget::Cycle(Cycle::Prev))
        .expect("a previous monitor");
    assert_eq!(world.show(), "L: 1*\nR: 2\n");
}

// Moving windows.

#[test]
fn when_a_window_is_sent_to_a_workspace_then_focus_stays_behind() {
    let mut world = World::two("");
    world.open("a");
    world.open("b");

    world
        .run()
        .move_window_to_workspace("2")
        .expect("a focused window");

    assert_eq!(world.show(), "L: 1* a\nR: 2 b\n");
    assert_eq!(
        world.focus.focused(&world.tree).window,
        Some(WindowId::new("a"))
    );
}

#[test]
fn when_a_window_is_sent_to_a_monitor_then_it_joins_the_workspace_shown_there() {
    let mut world = World::two("");
    world.open("a");

    world
        .run()
        .move_window_to_monitor(MonitorTarget::Direction(Direction::Right), false)
        .expect("a monitor on the right");

    assert_eq!(world.show(), "L: 1*\nR: 2 a\n");
    assert_eq!(
        world.run().move_window_to_workspace("3"),
        Err(Refusal::NoWindow)
    );
}

#[test]
fn when_a_window_is_sent_past_the_last_monitor_then_only_wrap_around_allows_it() {
    let mut world = World::two("");
    world.run().switch_to("2");
    world.open("a");

    assert_eq!(
        world.run().move_window_to_monitor(NEXT, false),
        Err(Refusal::NoSuchMonitor)
    );
    world
        .run()
        .move_window_to_monitor(NEXT, true)
        .expect("wrapping around");

    assert_eq!(world.show(), "L: 1 a\nR: 2*\n");
}

// Moving workspaces.

#[test]
fn when_a_workspace_moves_to_another_monitor_then_the_old_monitor_shows_another_one() {
    let mut world = World::two("");
    world.open("a");

    world
        .run()
        .move_workspace_to_monitor(Cycle::Next, false)
        .expect("a next monitor");

    assert_eq!(world.show(), "L: 3\nR: 1* a\n");
}

#[test]
fn when_a_moved_workspace_is_opened_later_then_it_appears_on_its_new_monitor() {
    let mut world = World::two("");
    world
        .run()
        .move_workspace_to_monitor(Cycle::Next, false)
        .expect("a next monitor");
    world.run().switch_to("2");

    world.run().switch_to("1");

    assert_eq!(world.show(), "L: 3\nR: 1*\n");
}

#[test]
fn when_a_workspace_moves_past_the_last_monitor_then_only_wrap_around_allows_it() {
    let mut world = World::two("");
    world.run().switch_to("2");

    assert_eq!(
        world.run().move_workspace_to_monitor(Cycle::Next, false),
        Err(Refusal::NoSuchMonitor)
    );
    world
        .run()
        .move_workspace_to_monitor(Cycle::Next, true)
        .expect("wrapping around");

    assert_eq!(world.show(), "L: 2*\nR: 3\n");
}

#[test]
fn when_a_workspace_is_summoned_then_it_comes_to_the_focused_monitor() {
    let mut world = World::two("");

    world.run().summon("2").expect("a free workspace");

    assert_eq!(world.show(), "L: 2*\nR: 3\n");
}

#[test]
fn when_there_is_one_monitor_then_a_workspace_cannot_move() {
    let mut world = World::new("", vec![left()]);

    assert_eq!(
        world.run().move_workspace_to_monitor(Cycle::Next, true),
        Err(Refusal::NoSuchMonitor)
    );
    assert_eq!(world.show(), "L: 1*\n");
}

// Pinned workspaces.

#[test]
fn when_a_pinned_workspace_is_opened_then_it_appears_on_its_monitor() {
    let mut world = World::two("[workspace-to-monitor-force-assignment]\n9 = 'secondary'\n");

    world.run().switch_to("9");

    assert_eq!(world.show(), "L: 1\nR: 9*\n");
}

#[test]
fn when_a_pinned_workspace_is_moved_or_summoned_then_it_is_refused() {
    let mut world = World::two(PINS);
    let pinned = |workspace: &str, monitor: &str| {
        Err(Refusal::Pinned {
            workspace: workspace.to_owned(),
            monitor: monitor.to_owned(),
        })
    };

    assert_eq!(
        world.run().move_workspace_to_monitor(Cycle::Next, false),
        pinned("1", "Display L")
    );
    assert_eq!(world.run().summon("2"), pinned("2", "Display R"));
    assert_eq!(world.show(), "L: 1*\nR: 2\n");
}

#[test]
fn when_a_pin_lists_several_monitors_then_the_first_connected_one_is_used() {
    let config = "[workspace-to-monitor-force-assignment]\n9 = ['^HDMI', 'Display R', 'main']\n";
    let mut world = World::two(config);
    world.run().switch_to("9");
    assert_eq!(world.show(), "L: 1\nR: 9*\n");

    world.connect(vec![left()]);

    assert_eq!(world.show(), "L: 9*\n");
}

#[test]
fn when_the_config_is_reloaded_with_a_new_pin_then_the_workspace_moves_to_its_monitor() {
    let mut world = World::two("");
    world.open("a");

    world.config = Config::parse("[workspace-to-monitor-force-assignment]\n1 = 'secondary'\n")
        .expect("a valid config");
    world.run().settle();

    assert_eq!(world.show(), "L: 3\nR: 1* a\n");
}

// Unplugging and plugging in.

#[test]
fn when_a_monitor_is_unplugged_then_its_workspace_keeps_its_windows_and_can_be_opened() {
    let mut world = World::two("");
    world.run().switch_to("2");
    world.open("b");
    world.run().switch_to("1");

    world.connect(vec![left()]);

    assert_eq!(world.show(), "L: 1*\n");
    assert_eq!(world.workspace_of("b"), "2");
    world.run().switch_to("2");
    assert_eq!(world.show(), "L: 2* b\n");
}

#[test]
fn when_the_monitor_in_use_is_unplugged_then_its_workspace_moves_to_the_remaining_one() {
    let mut world = World::two("");
    world.run().switch_to("2");
    world.open("b");

    world.connect(vec![left()]);

    assert_eq!(world.show(), "L: 2* b\n");
}

#[test]
fn when_a_monitor_is_plugged_in_again_then_its_workspaces_return() {
    let mut world = World::two("");
    world.open("a");
    world.run().switch_to("2");
    world.open("b");
    world.connect(vec![left()]);
    assert_eq!(world.show(), "L: 2* b\n");

    world.connect(vec![left(), right()]);

    assert_eq!(world.show(), "L: 1 a\nR: 2* b\n");
}

#[test]
fn when_a_monitor_returns_while_another_workspace_is_in_view_then_it_shows_what_it_showed() {
    let mut world = World::two("");
    world.run().switch_to("2");
    world.open("b");
    world.run().switch_to("1");
    world.connect(vec![left()]);

    world.connect(vec![left(), right()]);

    assert_eq!(world.show(), "L: 1*\nR: 2 b\n");
}

#[test]
fn when_a_pinned_monitor_is_unplugged_and_returns_then_the_pin_holds_again() {
    let mut world = World::two(PINS);
    world.run().switch_to("2");
    world.open("b");

    world.connect(vec![left()]);
    assert_eq!(
        world.show(),
        "L: 2* b\n",
        "with one monitor nothing is secondary"
    );

    world.connect(vec![left(), right()]);
    assert_eq!(world.show(), "L: 1\nR: 2* b\n");
}

#[test]
fn when_monitors_are_rearranged_then_workspaces_stay_with_their_monitors() {
    let mut world = World::two("");
    world.open("a");

    world.connect(vec![monitor("L", 1920, true), monitor("R", 0, false)]);

    assert_eq!(world.show(), "R: 2\nL: 1* a\n");
}

#[test]
fn when_a_third_monitor_is_added_then_it_gets_an_empty_workspace() {
    let mut world = World::two("");
    world.open("a");

    world.connect(vec![left(), right(), monitor("X", 3840, false)]);

    assert_eq!(world.show(), "L: 1* a\nR: 2\nX: 3\n");
}

#[test]
fn when_all_monitors_are_gone_and_one_returns_then_the_focused_workspace_is_shown() {
    let mut world = World::two("");
    world.run().switch_to("2");
    world.open("b");

    world.connect(Vec::new());
    assert_eq!(world.show(), "");
    world.run().switch_to("7");
    world.connect(vec![left()]);

    assert_eq!(world.show(), "L: 7*\n");
    assert_eq!(world.workspace_of("b"), "2");
}

// Descriptions of monitors.

#[test]
fn when_monitors_are_described_then_each_description_selects_the_right_one() {
    use udspace_core::config::MonitorPattern as P;
    let world = World::two("");
    let (l, r) = (left(), right());
    let m = &world.monitors;

    assert!(m.matches(&P::Main, &l) && !m.matches(&P::Main, &r));
    assert!(m.matches(&P::Secondary, &r) && !m.matches(&P::Secondary, &l));
    assert!(m.matches(&P::BuiltIn, &l) && !m.matches(&P::BuiltIn, &r));
    assert!(m.matches(&P::Index(2), &r) && !m.matches(&P::Index(2), &l));
    assert!(!m.matches(&P::Index(0), &l) && !m.matches(&P::Index(3), &r));
    assert!(m.matches(&P::Name("display r".to_owned()), &r));
    assert!(!m.matches(&P::Name("^r".to_owned()), &r));
}
