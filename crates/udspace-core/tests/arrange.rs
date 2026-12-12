//! Behaviour of `resize`, `balance-sizes`, `layout`, `fullscreen` and `flatten-workspace-tree`.

mod support;

use std::fmt::Write as _;

use support::{plant, render};
use udspace_core::arrange::{Arrange, Fullscreen};
use udspace_core::command::{LayoutName, ResizeAmount, ResizeDimension};
use udspace_core::config::Config;
use udspace_core::focus::Focus;
use udspace_core::layout::{LayoutInput, MonitorGaps, Rect, layout};
use udspace_core::tree::{Location, Slot, Target, Tree, WindowId, WorkspaceId};
use udspace_core::workspaces::Refusal;

use LayoutName::{Accordion, Floating, Horizontal, Tiles, Tiling, Vertical};
use ResizeAmount::{Add, Set, Subtract};
use ResizeDimension::{Height, Smart, Width};

struct World {
    tree: Tree,
    focus: Focus,
    fullscreen: Fullscreen,
    config: Config,
    workspace: WorkspaceId,
    input: LayoutInput,
}

impl World {
    fn with_config(config: &str, spec: &str, focused: &str) -> Self {
        let mut tree = Tree::new();
        let workspace = plant(&mut tree, "1", spec);
        let mut world = Self {
            tree,
            focus: Focus::new(workspace),
            fullscreen: Fullscreen::new(),
            config: Config::parse(config).expect("a valid config"),
            workspace,
            input: LayoutInput {
                area: Rect::new(0, 0, 1200, 900),
                gaps: MonitorGaps::default(),
                accordion_padding: 30,
                fullscreen: None,
            },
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

    fn run(&mut self) -> Arrange<'_> {
        Arrange {
            tree: &mut self.tree,
            focus: &mut self.focus,
            fullscreen: &mut self.fullscreen,
            config: &self.config,
        }
    }

    fn resize(&mut self, dimension: ResizeDimension, amount: ResizeAmount) -> Result<(), Refusal> {
        let input = self.input;
        self.run().resize(dimension, amount, &input)
    }

    fn show(&self) -> String {
        assert_eq!(self.tree.check(), [], "{}", self.tree);
        render(&self.tree, &self.focus, self.workspace)
    }

    /// The size of every tiled window: `a 400x900 b 400x900`.
    fn sizes(&self) -> String {
        let input = LayoutInput {
            fullscreen: self.fullscreen.on(&self.tree, self.workspace),
            ..self.input
        };
        let mut text = String::new();
        for placement in layout(&self.tree, self.workspace, &input) {
            let name = self.tree.window(placement.node).expect("a window");
            let Rect { width, height, .. } = placement.rect;
            write!(text, "{name} {width}x{height} ").expect("a string");
        }
        text.trim_end().to_owned()
    }

    fn float(&mut self, name: &str) {
        self.tree
            .insert_window(
                WindowId::new(name),
                Target::Slot(self.workspace, Slot::Floating),
            )
            .expect("a new window");
        self.look_at(name);
    }
}

// resize

#[test]
fn when_a_window_grows_then_its_neighbours_share_the_loss() {
    let mut world = World::new("h[a b c]", "a");
    assert_eq!(world.sizes(), "a 400x900 b 400x900 c 400x900");

    world
        .resize(Smart, Add(50))
        .expect("neighbours to take from");

    assert_eq!(world.sizes(), "a 450x900 b 375x900 c 375x900");
}

#[test]
fn when_a_window_grows_and_shrinks_by_the_same_amount_then_sizes_return() {
    let mut world = World::new("h[a b c]", "b");
    world.resize(Width, Set(300)).expect("neighbours");
    let start = world.sizes();
    assert_eq!(start, "a 450x900 b 300x900 c 450x900");

    world.resize(Smart, Add(50)).expect("neighbours");
    assert_ne!(world.sizes(), start);
    world.resize(Smart, Subtract(50)).expect("neighbours");

    assert_eq!(world.sizes(), start);
}

#[test]
fn when_neighbours_have_different_sizes_then_they_keep_their_proportion() {
    let mut world = World::new("h[a b c]", "c");
    world.resize(Width, Set(600)).expect("neighbours");
    assert_eq!(world.sizes(), "a 300x900 b 300x900 c 600x900");
    world.look_at("a");

    world.resize(Width, Set(600)).expect("neighbours");

    assert_eq!(world.sizes(), "a 600x900 b 200x900 c 400x900");
}

#[test]
fn when_smart_is_used_then_the_container_around_the_window_decides_the_direction() {
    let mut world = World::new("h[a v[b c]]", "b");

    world.resize(Smart, Add(100)).expect("a window below");

    assert_eq!(world.sizes(), "a 600x900 b 600x550 c 600x350");
}

#[test]
fn when_the_width_of_a_window_in_a_column_changes_then_the_whole_column_changes() {
    let mut world = World::new("h[a v[b c]]", "b");

    world
        .resize(Width, Add(100))
        .expect("a window beside the column");

    assert_eq!(world.sizes(), "a 500x900 b 700x450 c 700x450");
}

#[test]
fn when_there_are_gaps_then_pixels_are_counted_without_them() {
    let mut world = World::new("h[a b]", "a");
    world.input.gaps = MonitorGaps {
        inner_horizontal: 10,
        ..MonitorGaps::default()
    };
    assert_eq!(world.sizes(), "a 595x900 b 595x900");

    world.resize(Width, Add(55)).expect("a neighbour");

    assert_eq!(world.sizes(), "a 650x900 b 540x900");
}

#[test]
fn when_a_resize_asks_for_too_much_then_every_neighbour_keeps_a_pixel() {
    let mut world = World::new("h[a b c]", "a");

    world.resize(Width, Add(5000)).expect("neighbours");
    assert_eq!(world.sizes(), "a 1198x900 b 1x900 c 1x900");

    world.resize(Width, Set(0)).expect("neighbours");
    assert_eq!(world.sizes(), "a 1x900 b 600x900 c 599x900");
}

#[test]
fn when_no_neighbour_can_give_space_then_resize_is_refused() {
    let mut world = World::new("h[a b]", "a");
    assert_eq!(world.resize(Height, Add(50)), Err(Refusal::NothingToResize));

    let mut alone = World::new("h[a]", "a");
    assert_eq!(alone.resize(Smart, Add(50)), Err(Refusal::NothingToResize));

    let mut accordion = World::new("ha[a b]", "a");
    assert_eq!(
        accordion.resize(Smart, Add(50)),
        Err(Refusal::NothingToResize)
    );
    assert_eq!(accordion.sizes(), "a 1170x900 b 1170x900");
}

#[test]
fn when_a_window_in_an_accordion_is_resized_then_the_container_around_it_is_used() {
    let mut world = World::new("h[a va[b c]]", "b");

    world
        .resize(Smart, Add(100))
        .expect("a window beside the accordion");

    assert_eq!(world.sizes(), "a 500x900 b 700x870 c 700x870");
}

#[test]
fn when_the_focused_window_floats_then_resize_says_so() {
    let mut world = World::new("h[a b]", "a");
    world.float("f");

    assert_eq!(
        world.resize(Smart, Add(50)),
        Err(Refusal::Floating { command: "resize" })
    );
}

// balance-sizes

#[test]
fn when_sizes_are_balanced_then_every_container_divides_equally() {
    let mut world = World::new("h[a v[b c]]", "b");
    world.resize(Height, Add(200)).expect("a window below");
    world.resize(Width, Add(200)).expect("a window beside");
    assert_eq!(world.sizes(), "a 400x900 b 800x650 c 800x250");

    world.run().balance_sizes();

    assert_eq!(world.sizes(), "a 600x900 b 600x450 c 600x450");
}

// layout

#[test]
fn when_layout_lists_several_names_then_repeating_it_goes_through_them() {
    let mut world = World::new("h[a b]", "a");
    let toggle = [Tiles, Horizontal, Vertical];

    world.run().layout(&toggle, None).expect("a tiled window");
    assert_eq!(world.show(), "v[a* b]");
    world.run().layout(&toggle, None).expect("a tiled window");
    assert_eq!(world.show(), "h[a* b]");
}

#[test]
fn when_the_container_has_another_layout_then_the_first_name_is_applied() {
    let mut world = World::new("h[a b]", "a");

    world
        .run()
        .layout(&[Accordion], None)
        .expect("a tiled window");
    assert_eq!(world.show(), "ha[a* b]");
    world
        .run()
        .layout(&[Tiles, Horizontal, Vertical], None)
        .expect("a tiled window");
    assert_eq!(world.show(), "h[a* b]");

    world
        .run()
        .layout(&[Tiles, Accordion], None)
        .expect("a tiled window");
    assert_eq!(world.show(), "ha[a* b]");
    world
        .run()
        .layout(&[Tiles, Accordion], None)
        .expect("a tiled window");
    assert_eq!(world.show(), "h[a* b]");
}

#[test]
fn when_every_name_already_describes_the_window_then_nothing_changes() {
    let mut world = World::new("h[a b]", "a");

    world
        .run()
        .layout(&[Tiles, Horizontal, Tiling], None)
        .expect("nothing to do");

    assert_eq!(world.show(), "h[a* b]");
}

#[test]
fn when_layout_changes_only_the_container_around_the_window() {
    let mut world = World::new("h[a v[b c]]", "b");

    world
        .run()
        .layout(&[Accordion], None)
        .expect("a tiled window");

    assert_eq!(world.show(), "h[a va[b* c]]");
}

#[test]
fn when_a_window_toggles_floating_then_it_leaves_the_tree_and_returns() {
    let mut world = World::new("h[a b c]", "b");
    let b = world.tree.node_of(&WindowId::new("b")).expect("b");

    world
        .run()
        .layout(&[Floating, Tiling], None)
        .expect("a window");
    assert_eq!(world.show(), "h[a c]");
    assert_eq!(
        world.tree.location(b),
        Some(Location::Slot(world.workspace, Slot::Floating))
    );
    assert_eq!(world.focus.window(&world.tree), Some(b), "it keeps focus");

    world
        .run()
        .layout(&[Floating, Tiling], None)
        .expect("a window");
    assert_eq!(
        world.show(),
        "h[a c b*]",
        "it returns next to the window used last"
    );
}

#[test]
fn when_the_only_window_toggles_floating_then_it_returns_to_an_empty_root() {
    let mut world = World::new("v[a]", "a");

    world
        .run()
        .layout(&[Floating, Tiling], None)
        .expect("a window");
    assert_eq!(world.show(), "v[]");
    world
        .run()
        .layout(&[Floating, Tiling], None)
        .expect("a window");
    assert_eq!(world.show(), "v[a*]");
}

#[test]
fn when_a_container_layout_is_asked_for_a_floating_window_over_no_tile_then_it_is_refused() {
    let mut world = World::new("h[a b]", "a");
    world.float("f");

    assert_eq!(
        world.run().layout(&[Accordion], None),
        Err(Refusal::Floating { command: "layout" })
    );
}

#[test]
fn when_orientations_must_alternate_then_a_nested_container_cannot_turn() {
    let mut world = World::new("h[a v[b c]]", "b");

    assert_eq!(
        world.run().layout(&[Horizontal], None),
        Err(Refusal::OrientationFixed)
    );
    assert_eq!(world.show(), "h[a v[b* c]]");
    assert!(
        Refusal::OrientationFixed
            .to_string()
            .contains("enable-normalization-opposite-orientation-for-nested-containers")
    );

    let free = "enable-normalization-opposite-orientation-for-nested-containers = false";
    let mut world = World::with_config(free, "h[a v[b c]]", "b");
    world
        .run()
        .layout(&[Horizontal], None)
        .expect("orientation is free");
    assert_eq!(world.show(), "h[a h[b* c]]");
}

#[test]
fn when_the_root_turns_then_nested_containers_turn_too() {
    let mut world = World::new("h[a v[b c]]", "a");

    world
        .run()
        .layout(&[Vertical], None)
        .expect("the root can turn");

    assert_eq!(world.show(), "v[a* h[b c]]");
}

// fullscreen

#[test]
fn when_fullscreen_is_toggled_then_the_window_covers_the_area_and_returns() {
    let mut world = World::new("h[a b]", "a");

    world.run().fullscreen().expect("a window");
    assert_eq!(world.sizes(), "a 1200x900 b 600x900");

    world.run().fullscreen().expect("a window");
    assert_eq!(world.sizes(), "a 600x900 b 600x900");
}

#[test]
fn when_another_window_goes_fullscreen_then_it_replaces_the_first() {
    let mut world = World::new("h[a b]", "a");
    world.run().fullscreen().expect("a window");
    world.look_at("b");

    world.run().fullscreen().expect("a window");

    assert_eq!(world.sizes(), "a 600x900 b 1200x900");
}

#[test]
fn when_the_fullscreen_window_closes_or_leaves_then_nothing_is_fullscreen() {
    let mut world = World::new("h[a b]", "a");
    world.run().fullscreen().expect("a window");

    world.tree.remove_window(&WindowId::new("a")).expect("a");
    assert_eq!(world.fullscreen.on(&world.tree, world.workspace), None);
    world.fullscreen.forget_stale(&world.tree);
    assert_eq!(world.fullscreen, Fullscreen::new());

    world.look_at("b");
    world.run().fullscreen().expect("a window");
    let other = plant(&mut world.tree, "2", "h[]");
    let b = world.tree.node_of(&WindowId::new("b")).expect("b");
    let target = Target::end_of(world.tree.root(other).expect("root"));
    world.tree.move_node(b, target).expect("a valid move");
    assert_eq!(world.fullscreen.on(&world.tree, world.workspace), None);
    assert_eq!(world.fullscreen.on(&world.tree, other), None);
}

#[test]
fn when_a_floating_window_goes_fullscreen_then_it_covers_the_area() {
    let mut world = World::new("h[a]", "a");
    world.float("f");

    world.run().fullscreen().expect("a window");

    assert_eq!(world.sizes(), "a 1200x900 f 1200x900");
}

// flatten-workspace-tree

#[test]
fn when_the_workspace_tree_is_flattened_then_all_windows_sit_in_the_root() {
    let mut world = World::new("h[a v[b ha[c d]] e]", "c");
    world.resize(Width, Add(300)).expect("neighbours");

    world.run().flatten_workspace_tree();

    assert_eq!(world.show(), "h[a b c* d e]");
    assert_eq!(
        world.sizes(),
        "a 240x900 b 240x900 c 240x900 d 240x900 e 240x900"
    );
}

#[test]
fn when_no_window_is_focused_then_commands_that_need_one_are_refused() {
    let mut tree = Tree::new();
    let workspace = plant(&mut tree, "1", "h[]");
    let mut focus = Focus::new(workspace);
    let mut fullscreen = Fullscreen::new();
    let config = Config::parse("").expect("a valid config");
    let mut run = Arrange {
        tree: &mut tree,
        focus: &mut focus,
        fullscreen: &mut fullscreen,
        config: &config,
    };

    assert_eq!(run.fullscreen(), Err(Refusal::NoWindow));
    assert_eq!(run.layout(&[Floating], None), Err(Refusal::NoWindow));
    run.balance_sizes();
    run.flatten_workspace_tree();
}
