//! Behaviour of the layout engine: the rectangles windows get, as text.

use std::fmt::Write as _;

use udspace_core::config::{Config, Layout, MonitorPattern};
use udspace_core::layout::{LayoutInput, MonitorGaps, Placement, Rect, layout};
use udspace_core::tree::{NodeId, Orientation, Slot, Target, Tree, WindowId, WorkspaceId};

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: 1200,
    height: 900,
};

fn input() -> LayoutInput {
    LayoutInput {
        area: SCREEN,
        gaps: MonitorGaps::default(),
        accordion_padding: 30,
        fullscreen: None,
    }
}

fn tree(kind: Layout, orientation: Orientation) -> (Tree, WorkspaceId, NodeId) {
    let mut tree = Tree::new();
    let workspace = tree.add_workspace("1", kind, orientation);
    let root = tree.root(workspace).expect("root");
    (tree, workspace, root)
}

fn add(tree: &mut Tree, parent: NodeId, name: &str) -> NodeId {
    tree.insert_window(WindowId::new(name), Target::end_of(parent))
        .expect("a new window")
}

/// One line per window: `name x,y widthxheight`.
fn show(tree: &Tree, placements: &[Placement]) -> String {
    let mut text = String::new();
    for placement in placements {
        let Rect {
            x,
            y,
            width,
            height,
        } = placement.rect;
        let name = tree.window(placement.node).expect("a window");
        writeln!(text, "{name} {x},{y} {width}x{height}").expect("writing to a string");
    }
    text
}

fn arrange(tree: &Tree, workspace: WorkspaceId, input: &LayoutInput) -> String {
    show(tree, &layout(tree, workspace, input))
}

/// Fills the root with `count` windows named a, b, c, ...
fn windows(tree: &mut Tree, root: NodeId, count: usize) {
    for name in ["a", "b", "c", "d", "e"].iter().take(count) {
        add(tree, root, name);
    }
}

// Tiles.

#[test]
fn when_a_workspace_is_empty_then_nothing_is_placed() {
    let (tree, workspace, _) = tree(Layout::Tiles, Orientation::Horizontal);

    assert_eq!(arrange(&tree, workspace, &input()), "");
}

#[test]
fn when_tiles_hold_one_window_then_it_fills_the_area() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    windows(&mut tree, root, 1);

    assert_eq!(arrange(&tree, workspace, &input()), "a 0,0 1200x900\n");
}

#[test]
fn when_horizontal_tiles_hold_two_windows_then_they_share_the_width() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    windows(&mut tree, root, 2);

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 600x900\nb 600,0 600x900\n"
    );
}

#[test]
fn when_horizontal_tiles_hold_three_windows_then_they_share_the_width() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    windows(&mut tree, root, 3);

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 400x900\nb 400,0 400x900\nc 800,0 400x900\n"
    );
}

#[test]
fn when_vertical_tiles_hold_three_windows_then_they_share_the_height() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Vertical);
    windows(&mut tree, root, 3);

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 1200x300\nb 0,300 1200x300\nc 0,600 1200x300\n"
    );
}

#[test]
fn when_windows_have_weights_then_sizes_follow_them() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    let a = add(&mut tree, root, "a");
    add(&mut tree, root, "b");
    tree.set_weight(a, 3.0).expect("a valid weight");

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 900x900\nb 900,0 300x900\n"
    );
}

#[test]
fn when_a_container_is_nested_then_it_divides_its_own_share() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    let column = tree
        .wrap(b, Layout::Tiles, Orientation::Vertical)
        .expect("b is tiled");
    add(&mut tree, column, "c");
    add(&mut tree, column, "d");

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 600x900\nb 600,0 600x300\nc 600,300 600x300\nd 600,600 600x300\n"
    );
}

#[test]
fn when_the_width_does_not_divide_evenly_then_no_pixel_is_lost_or_shared() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    windows(&mut tree, root, 3);
    let input = LayoutInput {
        area: Rect::new(0, 0, 1000, 500),
        ..input()
    };

    assert_eq!(
        arrange(&tree, workspace, &input),
        "a 0,0 333x500\nb 333,0 334x500\nc 667,0 333x500\n"
    );
}

// Gaps.

#[test]
fn when_gaps_are_set_then_windows_keep_their_distance() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    let column = tree
        .wrap(b, Layout::Tiles, Orientation::Vertical)
        .expect("b is tiled");
    add(&mut tree, column, "c");
    let input = LayoutInput {
        gaps: MonitorGaps {
            inner_horizontal: 10,
            inner_vertical: 20,
            outer_left: 1,
            outer_bottom: 2,
            outer_top: 3,
            outer_right: 4,
        },
        ..input()
    };

    // Inside the outer gaps: x 1..1196, y 3..898. Width 1195 - 10 = 1185; height 895 - 20 = 875.
    assert_eq!(
        arrange(&tree, workspace, &input),
        "a 1,3 593x895\nb 604,3 592x438\nc 604,461 592x437\n"
    );
}

#[test]
fn when_the_area_is_smaller_than_the_gaps_then_the_gaps_are_dropped() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    windows(&mut tree, root, 3);
    let input = LayoutInput {
        area: Rect::new(0, 0, 30, 100),
        gaps: MonitorGaps {
            inner_horizontal: 50,
            ..MonitorGaps::default()
        },
        ..input()
    };

    assert_eq!(
        arrange(&tree, workspace, &input),
        "a 0,0 10x100\nb 10,0 10x100\nc 20,0 10x100\n"
    );
}

#[test]
fn when_the_area_does_not_start_at_zero_then_windows_stay_inside_it() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    windows(&mut tree, root, 2);
    let input = LayoutInput {
        area: Rect::new(-1920, 25, 1920, 1055),
        ..input()
    };

    assert_eq!(
        arrange(&tree, workspace, &input),
        "a -1920,25 960x1055\nb -960,25 960x1055\n"
    );
}

#[test]
fn when_a_gap_has_per_monitor_values_then_the_first_matching_monitor_wins() {
    let config = Config::parse(
        "[gaps]\n\
         inner.horizontal = 5\n\
         outer.top = [{ monitor.built-in = 3 }, { monitor.main = 8 }, 12]\n",
    )
    .expect("a valid config");

    let built_in_and_main = config
        .gaps
        .for_monitor(|pattern| matches!(pattern, MonitorPattern::BuiltIn | MonitorPattern::Main));
    let main_only = config
        .gaps
        .for_monitor(|pattern| *pattern == MonitorPattern::Main);
    let other = config.gaps.for_monitor(|_| false);

    assert_eq!(built_in_and_main.outer_top, 3);
    assert_eq!(main_only.outer_top, 8);
    assert_eq!(other.outer_top, 12);
    assert_eq!(other.inner_horizontal, 5);
    assert_eq!(other.outer_left, 0);
}

// Accordion.

#[test]
fn when_an_accordion_holds_one_window_then_it_fills_the_area() {
    let (mut tree, workspace, root) = tree(Layout::Accordion, Orientation::Horizontal);
    windows(&mut tree, root, 1);

    assert_eq!(arrange(&tree, workspace, &input()), "a 0,0 1200x900\n");
}

#[test]
fn when_a_horizontal_accordion_holds_two_windows_then_each_leaves_room_for_the_other() {
    let (mut tree, workspace, root) = tree(Layout::Accordion, Orientation::Horizontal);
    windows(&mut tree, root, 2);

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 1170x900\nb 30,0 1170x900\n"
    );
}

#[test]
fn when_a_horizontal_accordion_holds_three_windows_then_the_middle_one_is_padded_twice() {
    let (mut tree, workspace, root) = tree(Layout::Accordion, Orientation::Horizontal);
    windows(&mut tree, root, 3);

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 1170x900\nb 30,0 1140x900\nc 30,0 1170x900\n"
    );
}

#[test]
fn when_a_vertical_accordion_holds_three_windows_then_the_padding_is_vertical() {
    let (mut tree, workspace, root) = tree(Layout::Accordion, Orientation::Vertical);
    windows(&mut tree, root, 3);

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 1200x870\nb 0,30 1200x840\nc 0,30 1200x870\n"
    );
}

#[test]
fn when_an_accordion_is_nested_in_tiles_then_it_pads_inside_its_share() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    let stack = tree
        .wrap(b, Layout::Accordion, Orientation::Vertical)
        .expect("b is tiled");
    add(&mut tree, stack, "c");

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 600x900\nb 600,0 600x870\nc 600,30 600x870\n"
    );
}

#[test]
fn when_the_accordion_padding_is_huge_then_windows_keep_a_third_of_the_area() {
    let (mut tree, workspace, root) = tree(Layout::Accordion, Orientation::Horizontal);
    windows(&mut tree, root, 3);
    let input = LayoutInput {
        accordion_padding: 5000,
        ..input()
    };

    assert_eq!(
        arrange(&tree, workspace, &input),
        "a 0,0 800x900\nb 400,0 400x900\nc 400,0 800x900\n"
    );
}

// Fullscreen and windows that are not tiled.

#[test]
fn when_a_window_is_fullscreen_then_it_covers_the_area_without_outer_gaps() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    let input = LayoutInput {
        gaps: MonitorGaps::uniform(10),
        fullscreen: Some(b),
        ..input()
    };

    assert_eq!(
        arrange(&tree, workspace, &input),
        "a 10,10 585x880\nb 0,0 1200x900\n"
    );
}

#[test]
fn when_a_floating_window_is_fullscreen_then_it_is_the_only_floating_window_placed() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    add(&mut tree, root, "a");
    let floating = tree
        .insert_window(WindowId::new("f"), Target::Slot(workspace, Slot::Floating))
        .expect("a new window");
    tree.insert_window(WindowId::new("g"), Target::Slot(workspace, Slot::Floating))
        .expect("a new window");

    assert_eq!(arrange(&tree, workspace, &input()), "a 0,0 1200x900\n");
    let input = LayoutInput {
        fullscreen: Some(floating),
        ..input()
    };
    assert_eq!(
        arrange(&tree, workspace, &input),
        "a 0,0 1200x900\nf 0,0 1200x900\n"
    );
}

#[test]
fn when_the_fullscreen_window_is_on_another_workspace_then_it_is_ignored() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    add(&mut tree, root, "a");
    let other = tree.add_workspace("2", Layout::Tiles, Orientation::Horizontal);
    let other_root = tree.root(other).expect("root");
    let elsewhere = add(&mut tree, other_root, "z");
    let input = LayoutInput {
        fullscreen: Some(elsewhere),
        ..input()
    };

    assert_eq!(arrange(&tree, workspace, &input), "a 0,0 1200x900\n");
}

#[test]
fn when_a_weight_is_tiny_then_its_window_still_gets_a_point() {
    let (mut tree, workspace, root) = tree(Layout::Tiles, Orientation::Horizontal);
    let a = add(&mut tree, root, "a");
    add(&mut tree, root, "b");
    tree.set_weight(a, 0.000_001).expect("a valid weight");

    assert_eq!(
        arrange(&tree, workspace, &input()),
        "a 0,0 1x900\nb 1,0 1199x900\n"
    );
}

// Exactness, for many sizes and weights.

/// A small deterministic generator, so a failing case can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: u32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        i32::try_from(self.0 % u64::from(bound.max(1))).unwrap_or(0)
    }
}

#[test]
fn when_tiles_are_laid_out_then_sizes_and_gaps_add_up_to_the_container_exactly() {
    let mut random = Random(0x1234_5678_9ABC_DEF1);
    for case in 0..2000 {
        let orientation = if case % 2 == 0 {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        };
        let (mut tree, workspace, root) = tree(Layout::Tiles, orientation);
        let count = 1 + random.below(7);
        for index in 0..count {
            let node = add(&mut tree, root, &format!("w{index}"));
            let weight = f64::from(1 + random.below(1000)) / 37.0;
            tree.set_weight(node, weight).expect("a valid weight");
        }
        let gap = random.below(25);
        let area = Rect::new(
            random.below(500) - 250,
            random.below(500) - 250,
            300 + random.below(3000),
            300 + random.below(2000),
        );
        let input = LayoutInput {
            area,
            gaps: MonitorGaps {
                inner_horizontal: gap,
                inner_vertical: gap,
                ..MonitorGaps::default()
            },
            ..input()
        };

        let placements = layout(&tree, workspace, &input);

        assert_eq!(
            placements.len(),
            usize::try_from(count).expect("a small count")
        );
        let along = |rect: Rect| match orientation {
            Orientation::Horizontal => (rect.x, rect.width, rect.y, rect.height),
            Orientation::Vertical => (rect.y, rect.height, rect.x, rect.width),
        };
        let (start, length, cross_start, cross_length) = along(area);
        let mut expected_start = start;
        for placement in &placements {
            let (child_start, child_length, child_cross, child_cross_length) =
                along(placement.rect);
            assert_eq!(
                child_start, expected_start,
                "case {case}: a gap or an overlap"
            );
            assert!(child_length > 0, "case {case}: a window has no size");
            assert_eq!(
                (child_cross, child_cross_length),
                (cross_start, cross_length)
            );
            expected_start = child_start + child_length + gap;
        }
        assert_eq!(
            expected_start - gap,
            start + length,
            "case {case}: the sizes do not add up to the container"
        );
    }
}
