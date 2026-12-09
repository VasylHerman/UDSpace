//! Behaviour of `focus`, `move`, `swap`, `join-with` and `split`.
//!
//! Trees are written on one line: `h[a v[b c]]` is a horizontal container with window `a` and a
//! vertical container. `ha[` and `va[` are accordions. `*` marks the focused window.

use udspace_core::command::{Direction, SplitOrientation};
use udspace_core::config::{Config, Layout};
use udspace_core::directional::Directional;
use udspace_core::focus::Focus;
use udspace_core::layout::Rect;
use udspace_core::monitors::{Monitor, MonitorId, Monitors};
use udspace_core::tree::{NodeId, Orientation, Slot, Target, Tree, WindowId, WorkspaceId};
use udspace_core::workspaces::Refusal;

use Direction::{Down, Left, Right, Up};

struct World {
    tree: Tree,
    focus: Focus,
    monitors: Monitors,
    config: Config,
    workspace: WorkspaceId,
}

fn kind(word: &str) -> (Layout, Orientation) {
    match word {
        "h[" => (Layout::Tiles, Orientation::Horizontal),
        "v[" => (Layout::Tiles, Orientation::Vertical),
        "ha[" => (Layout::Accordion, Orientation::Horizontal),
        "va[" => (Layout::Accordion, Orientation::Vertical),
        other => panic!("'{other}' does not open a container"),
    }
}

/// Splits `h[a v[b c]]` into `h[`, `a`, `v[`, `b`, `c`, `]`, `]`.
fn words(spec: &str) -> Vec<String> {
    spec.replace('[', "[ ")
        .replace(']', " ] ")
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// Adds the children listed after an opening word to `parent`, up to its closing bracket.
fn fill(tree: &mut Tree, parent: NodeId, words: &mut std::slice::Iter<'_, String>) {
    while let Some(word) = words.next() {
        match word.as_str() {
            "]" => return,
            open if open.ends_with('[') => {
                let (layout, orientation) = kind(open);
                // A container starts around a seed window, which is removed once it is filled.
                let seed_name = WindowId::new(format!("~{}", words.len()));
                let seed = tree
                    .insert_window(seed_name.clone(), Target::end_of(parent))
                    .expect("a seed window");
                let container = tree.wrap(seed, layout, orientation).expect("a container");
                fill(tree, container, words);
                tree.remove_window(&seed_name).expect("the seed");
            }
            name => {
                tree.insert_window(WindowId::new(name), Target::end_of(parent))
                    .expect("a new window");
            }
        }
    }
}

fn plant(tree: &mut Tree, name: &str, spec: &str) -> WorkspaceId {
    let words = words(spec);
    let mut words = words.iter();
    let (layout, orientation) = kind(words.next().expect("a root"));
    let workspace = tree.add_workspace(name, layout, orientation);
    let root = tree.root(workspace).expect("root");
    fill(tree, root, &mut words);
    workspace
}

impl World {
    fn with_config(config: &str, spec: &str, focused: &str) -> Self {
        let mut tree = Tree::new();
        let workspace = plant(&mut tree, "1", spec);
        assert_eq!(tree.check(), []);
        let mut world = Self {
            tree,
            focus: Focus::new(workspace),
            monitors: Monitors::new(),
            config: Config::parse(config).expect("a valid config"),
            workspace,
        };
        world.look_at(focused);
        world
    }

    fn new(spec: &str, focused: &str) -> Self {
        Self::with_config("", spec, focused)
    }

    fn look_at(&mut self, window: &str) {
        assert!(
            self.focus
                .focus_window(&mut self.tree, &WindowId::new(window))
        );
    }

    fn run(&mut self) -> Directional<'_> {
        Directional {
            tree: &mut self.tree,
            focus: &mut self.focus,
            monitors: &self.monitors,
            config: &self.config,
        }
    }

    fn write(&self, node: NodeId, text: &mut String) {
        if let Some(window) = self.tree.window(node) {
            text.push_str(window.as_str());
            if self.focus.window(&self.tree) == Some(node) {
                text.push('*');
            }
            return;
        }
        text.push_str(match self.tree.layout(node).expect("a container") {
            (Layout::Tiles, Orientation::Horizontal) => "h[",
            (Layout::Tiles, Orientation::Vertical) => "v[",
            (Layout::Accordion, Orientation::Horizontal) => "ha[",
            (Layout::Accordion, Orientation::Vertical) => "va[",
        });
        for (index, child) in self.tree.children(node).iter().enumerate() {
            if index > 0 {
                text.push(' ');
            }
            self.write(*child, text);
        }
        text.push(']');
    }

    /// The tree of a workspace on one line, after checking that it is sound.
    fn show_workspace(&self, workspace: WorkspaceId) -> String {
        assert_eq!(self.tree.check(), [], "{}", self.tree);
        let mut text = String::new();
        self.write(self.tree.root(workspace).expect("root"), &mut text);
        text
    }

    fn show(&self) -> String {
        self.show_workspace(self.workspace)
    }
}

const NO_FLATTEN: &str = "enable-normalization-flatten-containers = false";

// focus

#[test]
fn when_focus_moves_in_a_row_then_the_neighbour_is_focused() {
    let mut world = World::new("h[a b c]", "b");

    world.run().focus(Left).expect("a window on the left");
    assert_eq!(world.show(), "h[a* b c]");
    world.run().focus(Right).expect("a window on the right");
    world.run().focus(Right).expect("a window on the right");
    assert_eq!(world.show(), "h[a b c*]");
}

#[test]
fn when_nothing_is_in_that_direction_then_focus_is_refused_and_stays() {
    let mut world = World::new("h[a b c]", "c");

    assert_eq!(world.run().focus(Right), Err(Refusal::NothingThere));
    assert_eq!(world.run().focus(Up), Err(Refusal::NothingThere));
    assert_eq!(world.show(), "h[a b c*]");
}

#[test]
fn when_focus_enters_a_container_across_its_orientation_then_its_last_used_window_is_focused() {
    let mut world = World::new("h[a v[b c d]]", "c");
    world.look_at("a");

    world.run().focus(Right).expect("a container on the right");

    assert_eq!(world.show(), "h[a v[b c* d]]");
}

#[test]
fn when_focus_leaves_a_nested_container_then_it_reaches_the_window_outside() {
    let mut world = World::new("h[a v[b c]]", "c");

    world.run().focus(Left).expect("a window on the left");
    assert_eq!(world.show(), "h[a* v[b c]]");
}

#[test]
fn when_focus_moves_inside_a_nested_container_then_it_stays_inside() {
    let mut world = World::new("h[a v[b c]]", "b");

    world.run().focus(Down).expect("a window below");
    assert_eq!(world.show(), "h[a v[b c*]]");
    assert_eq!(world.run().focus(Down), Err(Refusal::NothingThere));
}

#[test]
fn when_focus_enters_a_container_along_its_orientation_then_the_nearest_window_is_focused() {
    let mut world = World::new("h[a v[h[b c] d]]", "c");
    world.look_at("a");

    world.run().focus(Right).expect("a container on the right");

    assert_eq!(world.show(), "h[a v[h[b* c] d]]", "b is nearer to a than c");
}

#[test]
fn when_focus_moves_in_an_accordion_then_the_neighbour_is_focused() {
    let mut world = World::new("va[a b c]", "b");

    world.run().focus(Up).expect("a window above");
    assert_eq!(world.show(), "va[a* b c]");
    assert_eq!(world.run().focus(Left), Err(Refusal::NothingThere));
}

#[test]
fn when_the_focused_window_floats_then_directional_commands_say_so() {
    let mut world = World::new("h[a b]", "a");
    world
        .tree
        .insert_window(
            WindowId::new("f"),
            Target::Slot(world.workspace, Slot::Floating),
        )
        .expect("a new window");
    world.look_at("f");
    let floating = |command| Err(Refusal::Floating { command });

    assert_eq!(world.run().focus(Left), floating("focus"));
    assert_eq!(world.run().move_window(Left), floating("move"));
    assert_eq!(world.run().swap(Left), floating("swap"));
    assert_eq!(world.run().join_with(Left), floating("join-with"));
    assert_eq!(
        world.run().split(SplitOrientation::Vertical),
        floating("split")
    );
    assert_eq!(
        Refusal::Floating { command: "move" }.to_string(),
        "'move' works on tiled windows, and the focused window is floating"
    );
}

#[test]
fn when_no_window_is_focused_then_commands_that_need_one_are_refused() {
    let mut tree = Tree::new();
    let workspace = plant(&mut tree, "1", "h[]");
    let mut world = World {
        tree,
        focus: Focus::new(workspace),
        monitors: Monitors::new(),
        config: Config::parse("").expect("a valid config"),
        workspace,
    };

    assert_eq!(world.run().move_window(Left), Err(Refusal::NoWindow));
    assert_eq!(world.run().focus(Left), Err(Refusal::NothingThere));
}

// focus across monitors

fn two_monitors(left: &str, right: &str, focused: &str) -> (World, WorkspaceId) {
    let mut world = World::new(left, focused);
    let other = plant(&mut world.tree, "2", right);
    let monitor = |id: &str, x: i32| {
        let frame = Rect::new(x, 0, 1920, 1080);
        Monitor {
            id: MonitorId::new(id),
            name: id.to_owned(),
            frame,
            visible: frame,
            is_main: x == 0,
            is_built_in: false,
        }
    };
    world
        .monitors
        .update(vec![monitor("L", 0), monitor("R", 1920)]);
    world.monitors.place(world.workspace, &MonitorId::new("L"));
    world.monitors.place(other, &MonitorId::new("R"));
    (world, other)
}

#[test]
fn when_focus_passes_the_edge_of_a_workspace_then_it_enters_the_next_monitor() {
    let (mut world, other) = two_monitors("h[a b]", "h[c d]", "b");

    world.run().focus(Right).expect("a monitor on the right");

    assert_eq!(world.focus.workspace(), other);
    assert_eq!(world.show_workspace(other), "h[c* d]");
    world.run().focus(Left).expect("a monitor on the left");
    assert_eq!(world.show(), "h[a b*]");
}

#[test]
fn when_the_next_monitor_shows_an_empty_workspace_then_the_workspace_is_focused() {
    let (mut world, other) = two_monitors("h[a]", "h[]", "a");

    world.run().focus(Right).expect("a monitor on the right");

    assert_eq!(world.focus.workspace(), other);
    assert_eq!(world.focus.focused(&world.tree).window, None);
    assert_eq!(world.run().focus(Up), Err(Refusal::NothingThere));
    world.run().focus(Left).expect("a monitor on the left");
    assert_eq!(world.show(), "h[a*]");
}

// move

#[test]
fn when_a_window_moves_in_a_row_then_it_passes_its_neighbour() {
    let mut world = World::new("h[a b c]", "b");

    world.run().move_window(Left).expect("room on the left");
    assert_eq!(world.show(), "h[b* a c]");
    world.run().move_window(Right).expect("room on the right");
    world.run().move_window(Right).expect("room on the right");
    assert_eq!(world.show(), "h[a c b*]");
}

#[test]
fn when_a_window_is_at_the_edge_of_the_workspace_then_the_move_is_refused() {
    let mut world = World::new("h[a b c]", "c");

    assert_eq!(world.run().move_window(Right), Err(Refusal::Edge));
    assert_eq!(world.show(), "h[a b c*]");

    let mut alone = World::new("h[a]", "a");
    assert_eq!(alone.run().move_window(Up), Err(Refusal::Edge));
    assert_eq!(alone.show(), "h[a*]");
}

#[test]
fn when_a_window_passes_its_neighbour_then_sizes_stay_with_the_places() {
    let mut world = World::new("h[a b]", "a");
    let node =
        |world: &World, name: &str| world.tree.node_of(&WindowId::new(name)).expect("a window");
    let a = node(&world, "a");
    world.tree.set_weight(a, 3.0).expect("a valid weight");

    world.run().move_window(Right).expect("room on the right");

    assert_eq!(world.show(), "h[b a*]");
    assert_eq!(world.tree.weight(node(&world, "b")), Some(3.0));
    assert_eq!(world.tree.weight(a), Some(1.0));
}

#[test]
fn when_a_window_moves_towards_a_container_then_it_goes_in_next_to_the_last_used_window() {
    let mut world = World::new("h[a v[b c d] e]", "b");
    world.look_at("a");

    world
        .run()
        .move_window(Right)
        .expect("a container on the right");

    assert_eq!(world.show(), "h[v[b a* c d] e]");
}

#[test]
fn when_a_window_moves_across_its_container_then_it_leaves_on_that_side() {
    let mut world = World::new("h[a v[b c d]]", "c");

    world.run().move_window(Left).expect("room outside");
    assert_eq!(world.show(), "h[a c* v[b d]]");

    let mut world = World::new("h[a v[b c d]]", "c");
    world.run().move_window(Right).expect("room outside");
    assert_eq!(world.show(), "h[a v[b d] c*]");
}

#[test]
fn when_a_window_leaves_a_container_of_two_then_the_container_is_dissolved() {
    let mut world = World::new("h[a v[b c]]", "b");

    world.run().move_window(Left).expect("room outside");

    assert_eq!(world.show(), "h[a b* c]");
}

#[test]
fn when_a_window_moves_past_the_end_of_a_nested_container_then_a_new_root_is_made() {
    let mut world = World::new("h[a v[b c]]", "c");

    world.run().move_window(Down).expect("a new root");

    assert_eq!(world.show(), "v[h[a b] c*]");
}

#[test]
fn when_a_window_moves_across_the_root_then_it_gets_a_side_of_the_workspace() {
    let mut world = World::new("h[a b c]", "b");

    world.run().move_window(Up).expect("a new root");
    assert_eq!(world.show(), "v[b* h[a c]]");

    world.run().move_window(Down).expect("a container below");
    assert_eq!(
        world.show(),
        "h[a c b*]",
        "it joins the row next to the last used window"
    );
}

#[test]
fn when_a_window_moves_in_an_accordion_then_it_passes_its_neighbour() {
    let mut world = World::new("ha[a b c]", "b");

    world.run().move_window(Left).expect("room on the left");

    assert_eq!(world.show(), "ha[b* a c]");
}

// swap

#[test]
fn when_windows_are_swapped_in_a_row_then_they_exchange_places() {
    let mut world = World::new("h[a b c]", "b");

    world.run().swap(Right).expect("a window on the right");

    assert_eq!(world.show(), "h[a c b*]");
    assert_eq!(world.run().swap(Right), Err(Refusal::NothingThere));
}

#[test]
fn when_a_window_is_swapped_with_one_in_a_container_then_they_exchange_places() {
    let mut world = World::new("h[a v[b c]]", "b");
    world.look_at("a");

    world.run().swap(Right).expect("a container on the right");

    assert_eq!(world.show(), "h[b v[a* c]]");
}

#[test]
fn when_windows_are_swapped_in_an_accordion_then_they_exchange_places() {
    let mut world = World::new("va[a b]", "a");

    world.run().swap(Down).expect("a window below");

    assert_eq!(world.show(), "va[b a*]");
}

// join-with

#[test]
fn when_a_window_joins_a_window_then_a_container_across_the_direction_holds_both() {
    let mut world = World::new("h[a b c]", "b");

    world.run().join_with(Left).expect("a window on the left");

    assert_eq!(world.show(), "h[v[a b*] c]");
}

#[test]
fn when_a_window_joins_its_only_neighbour_then_the_workspace_turns() {
    let mut world = World::new("v[a b]", "b");

    world.run().join_with(Up).expect("a window above");

    assert_eq!(world.show(), "h[a b*]");
}

#[test]
fn when_a_window_joins_a_container_then_it_goes_in() {
    let mut world = World::new("h[a v[b c] d]", "c");
    world.look_at("d");

    world
        .run()
        .join_with(Left)
        .expect("a container on the left");

    assert_eq!(world.show(), "h[a v[b c d*]]");
}

#[test]
fn when_a_window_in_a_nested_container_joins_then_the_neighbour_outside_is_used() {
    let mut world = World::new("h[a v[b c]]", "b");

    world.run().join_with(Left).expect("a window on the left");

    assert_eq!(world.show(), "h[v[a b*] c]");
}

#[test]
fn when_there_is_nothing_to_join_then_it_is_refused() {
    let mut world = World::new("h[a b]", "a");

    assert_eq!(world.run().join_with(Left), Err(Refusal::NothingThere));
    assert_eq!(world.run().join_with(Up), Err(Refusal::NothingThere));
    assert_eq!(world.show(), "h[a* b]");
}

#[test]
fn when_a_window_joins_one_in_an_accordion_then_a_tiles_container_holds_both() {
    let mut world = World::new("ha[a b]", "b");

    world.run().join_with(Left).expect("a window on the left");

    assert_eq!(world.show(), "v[a b*]");
}

// split

#[test]
fn when_containers_are_flattened_then_split_is_refused_with_advice() {
    let mut world = World::new("h[a b]", "b");

    let refusal = world.run().split(SplitOrientation::Vertical);

    assert_eq!(refusal, Err(Refusal::SplitFlattens));
    assert!(Refusal::SplitFlattens.to_string().contains("join-with"));
    assert_eq!(world.show(), "h[a b*]");
}

#[test]
fn when_a_window_is_split_then_it_gets_a_container_of_its_own() {
    let mut world = World::with_config(NO_FLATTEN, "h[a b]", "b");

    world
        .run()
        .split(SplitOrientation::Vertical)
        .expect("flattening is off");
    assert_eq!(world.show(), "h[a v[b*]]");

    let mut world = World::with_config(NO_FLATTEN, "v[a b]", "a");
    world
        .run()
        .split(SplitOrientation::Opposite)
        .expect("flattening is off");
    assert_eq!(world.show(), "v[h[a*] b]");
}

#[test]
fn when_a_window_alone_in_its_container_is_split_then_the_container_turns() {
    let mut world = World::with_config(NO_FLATTEN, "h[a]", "a");

    world
        .run()
        .split(SplitOrientation::Vertical)
        .expect("flattening is off");

    assert_eq!(world.show(), "v[a*]");
}

#[test]
fn when_a_window_in_an_accordion_is_split_then_the_new_container_is_tiles() {
    let mut world = World::with_config(NO_FLATTEN, "ha[a b]", "b");

    world
        .run()
        .split(SplitOrientation::Vertical)
        .expect("flattening is off");

    assert_eq!(world.show(), "ha[a v[b*]]");
}

// Any sequence of commands keeps the tree sound and loses no window.

struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % (bound.max(1) as u64)).unwrap_or(0)
    }
}

#[test]
fn when_random_commands_run_then_the_tree_stays_sound_and_keeps_every_window() {
    let names = ["a", "b", "c", "d", "e", "f"];
    let directions = [Left, Down, Up, Right];
    for seed in 1..=200u64 {
        let config = if seed % 2 == 0 { "" } else { NO_FLATTEN };
        let mut world = World::with_config(config, "h[a v[b c] d ha[e f]]", "a");
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut log = Vec::new();
        for _ in 0..120 {
            let direction = directions[random.below(4)];
            let step = random.below(6);
            log.push((step, direction));
            let mut run = world.run();
            let _ = match step {
                0 => run.focus(direction),
                1 => run.move_window(direction),
                2 => run.swap(direction),
                3 => run.join_with(direction),
                4 => run.split(SplitOrientation::Opposite),
                _ => {
                    let name = names[random.below(names.len())];
                    world.look_at(name);
                    Ok(())
                }
            };
            assert_eq!(
                world.tree.check(),
                [],
                "seed {seed}: {log:?}\n{}",
                world.tree
            );
            let root = world.tree.root(world.workspace).expect("root");
            assert_eq!(
                world.tree.windows_in(root).len(),
                names.len(),
                "seed {seed}: {log:?}"
            );
            assert!(
                world.focus.window(&world.tree).is_some(),
                "seed {seed}: {log:?}"
            );
        }
    }
}
