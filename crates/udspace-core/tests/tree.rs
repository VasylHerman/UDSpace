//! Behaviour of the window tree, written as "when X happens, then the tree looks like Y".

use udspace_core::config::Layout;
use udspace_core::tree::{
    Location, NodeId, Normalization, Orientation, Slot, Target, Tree, TreeError, WindowId,
    WorkspaceId,
};

const ALL_RULES: Normalization = Normalization {
    flatten_containers: true,
    opposite_orientation: true,
};
const NO_RULES: Normalization = Normalization {
    flatten_containers: false,
    opposite_orientation: false,
};

fn id(name: &str) -> WindowId {
    WindowId::new(name)
}

/// A tree with one workspace `1` whose root tiles horizontally.
fn tree() -> (Tree, WorkspaceId, NodeId) {
    let mut tree = Tree::new();
    let workspace = tree.add_workspace("1", Layout::Tiles, Orientation::Horizontal);
    let root = tree.root(workspace).expect("a new workspace has a root");
    (tree, workspace, root)
}

fn add(tree: &mut Tree, parent: NodeId, name: &str) -> NodeId {
    tree.insert_window(id(name), Target::end_of(parent))
        .expect("the window is new and the parent is a container")
}

fn wrap(tree: &mut Tree, node: NodeId, orientation: Orientation) -> NodeId {
    tree.wrap(node, Layout::Tiles, orientation)
        .expect("the node is tiled")
}

fn assert_sound(tree: &Tree) {
    let violations = tree.check();
    assert!(violations.is_empty(), "{violations:#?}\n{tree}");
}

// Building.

#[test]
fn when_a_workspace_is_added_then_it_has_an_empty_root() {
    let (tree, workspace, root) = tree();

    assert_eq!(tree.to_string(), "workspace 1\n  tiles horizontal\n");
    assert_eq!(tree.location(root), Some(Location::Root(workspace)));
    assert_eq!(tree.workspace("1"), Some(workspace));
    assert_eq!(tree.workspace_name(workspace), Some("1"));
    assert_sound(&tree);
}

#[test]
fn when_a_workspace_is_added_twice_then_the_first_one_is_returned() {
    let (mut tree, workspace, _) = tree();

    let again = tree.add_workspace("1", Layout::Accordion, Orientation::Vertical);

    assert_eq!(again, workspace);
    assert_eq!(tree.workspaces().count(), 1);
}

#[test]
fn when_windows_are_added_then_they_are_listed_in_order() {
    let (mut tree, _, root) = tree();
    add(&mut tree, root, "a");
    add(&mut tree, root, "b");
    tree.insert_window(
        id("c"),
        Target::Container {
            parent: root,
            index: 1,
        },
    )
    .expect("a new window");

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    window a\n    window c\n    window b\n"
    );
    assert_sound(&tree);
}

#[test]
fn when_a_window_is_added_to_a_non_tiled_set_then_it_is_listed_there() {
    let (mut tree, workspace, root) = tree();
    add(&mut tree, root, "a");
    let dialog = tree
        .insert_window(id("dialog"), Target::Slot(workspace, Slot::Floating))
        .expect("a new window");

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    window a\n  floating: dialog\n"
    );
    assert_eq!(tree.slot(workspace, Slot::Floating), [dialog]);
    assert_eq!(tree.workspace_of(dialog), Some(workspace));
    assert_sound(&tree);
}

#[test]
fn when_a_window_is_added_twice_then_the_second_is_refused() {
    let (mut tree, _, root) = tree();
    add(&mut tree, root, "a");

    let result = tree.insert_window(id("a"), Target::end_of(root));

    assert_eq!(result, Err(TreeError::DuplicateWindow(id("a"))));
    assert_eq!(tree.children(root).len(), 1);
}

#[test]
fn when_a_window_is_added_into_a_window_then_it_is_refused() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");

    let result = tree.insert_window(id("b"), Target::end_of(a));

    assert_eq!(result, Err(TreeError::NotAContainer));
    assert_eq!(tree.node_of(&id("b")), None);
    assert_sound(&tree);
}

// Removing.

#[test]
fn when_a_window_is_removed_then_its_handle_is_dead() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    add(&mut tree, root, "b");

    tree.remove_window(&id("a")).expect("a is in the tree");

    assert!(!tree.contains(a));
    assert_eq!(tree.node_of(&id("a")), None);
    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    window b\n"
    );
    assert_sound(&tree);
}

#[test]
fn when_a_slot_of_the_arena_is_reused_then_the_old_handle_stays_dead() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    tree.remove_window(&id("a")).expect("a is in the tree");

    let b = add(&mut tree, root, "b");

    assert_ne!(a, b);
    assert!(!tree.contains(a));
    assert_eq!(tree.window(a), None);
    assert_eq!(tree.touch(a), Err(TreeError::UnknownNode));
}

#[test]
fn when_an_unknown_window_is_removed_then_it_is_refused() {
    let (mut tree, _, _) = tree();

    assert_eq!(
        tree.remove_window(&id("ghost")),
        Err(TreeError::UnknownWindow(id("ghost")))
    );
}

// Moving and wrapping.

#[test]
fn when_a_node_is_wrapped_then_a_container_takes_its_place_and_weight() {
    let (mut tree, _, root) = tree();
    add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    tree.set_weight(b, 3.0).expect("a valid weight");

    let wrapper = wrap(&mut tree, b, Orientation::Vertical);

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    window a\n    tiles vertical\n      window b\n"
    );
    assert_eq!(tree.weight(wrapper), Some(3.0));
    assert_eq!(tree.weight(b), Some(1.0));
    assert_sound(&tree);
}

#[test]
fn when_a_window_moves_into_another_container_then_it_leaves_the_first() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    let column = wrap(&mut tree, b, Orientation::Vertical);

    tree.move_node(a, Target::end_of(column))
        .expect("a valid move");

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    tiles vertical\n      window b\n      window a\n"
    );
    assert_sound(&tree);
}

#[test]
fn when_a_window_moves_right_inside_its_container_then_the_index_means_the_old_order() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    add(&mut tree, root, "b");
    add(&mut tree, root, "c");

    tree.move_node(
        a,
        Target::Container {
            parent: root,
            index: 2,
        },
    )
    .expect("a valid move");

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    window b\n    window a\n    window c\n"
    );
}

#[test]
fn when_a_tiled_window_moves_to_floating_and_back_then_it_is_in_one_place() {
    let (mut tree, workspace, root) = tree();
    let a = add(&mut tree, root, "a");

    tree.move_node(a, Target::Slot(workspace, Slot::Floating))
        .expect("a window can float");
    assert_eq!(tree.children(root), []);
    assert_eq!(tree.slot(workspace, Slot::Floating), [a]);

    tree.move_node(a, Target::end_of(root))
        .expect("back to tiling");
    assert_eq!(tree.children(root), [a]);
    assert_eq!(tree.slot(workspace, Slot::Floating), []);
    assert_sound(&tree);
}

#[test]
fn when_a_container_moves_to_another_workspace_then_its_windows_follow() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    let column = wrap(&mut tree, a, Orientation::Vertical);
    add(&mut tree, column, "b");
    let second = tree.add_workspace("2", Layout::Tiles, Orientation::Horizontal);
    let second_root = tree.root(second).expect("root");

    tree.move_node(column, Target::end_of(second_root))
        .expect("a valid move");

    assert_eq!(tree.workspace_of(a), Some(second));
    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\nworkspace 2\n  tiles horizontal\n    tiles vertical\n      \
         window a\n      window b\n"
    );
    assert_sound(&tree);
}

#[test]
fn when_a_move_is_not_allowed_then_the_tree_is_unchanged() {
    let (mut tree, workspace, root) = tree();
    let a = add(&mut tree, root, "a");
    let column = wrap(&mut tree, a, Orientation::Vertical);
    let inner = wrap(&mut tree, a, Orientation::Horizontal);
    let before = tree.clone();

    assert_eq!(
        tree.move_node(column, Target::end_of(inner)),
        Err(TreeError::IntoItself)
    );
    assert_eq!(
        tree.move_node(column, Target::end_of(column)),
        Err(TreeError::IntoItself)
    );
    assert_eq!(
        tree.move_node(root, Target::end_of(column)),
        Err(TreeError::IsRoot)
    );
    assert_eq!(
        tree.move_node(column, Target::Slot(workspace, Slot::Floating)),
        Err(TreeError::NotAWindow)
    );
    assert_eq!(
        tree.move_node(a, Target::end_of(a)),
        Err(TreeError::NotAContainer)
    );
    assert_eq!(
        tree.wrap(root, Layout::Tiles, Orientation::Vertical),
        Err(TreeError::IsRoot)
    );
    assert_eq!(tree.set_weight(a, 0.0), Err(TreeError::BadWeight));
    assert_eq!(tree.set_weight(a, f64::NAN), Err(TreeError::BadWeight));
    assert_eq!(tree, before);
}

#[test]
fn when_a_window_joins_a_container_then_it_takes_an_equal_share() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    tree.set_weight(a, 2.0).expect("a valid weight");
    tree.set_weight(b, 4.0).expect("a valid weight");

    let c = add(&mut tree, root, "c");

    assert_eq!(tree.weight(c), Some(3.0));
}

// Most recently used.

#[test]
fn when_a_window_is_added_then_it_is_the_most_recently_used() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");

    assert_eq!(tree.recent(root), [b, a]);
    assert_eq!(tree.most_recent_window(root), Some(b));
}

#[test]
fn when_a_window_is_touched_then_it_leads_every_container_above_it() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    let column = wrap(&mut tree, a, Orientation::Vertical);
    let c = add(&mut tree, column, "c");
    tree.touch(b).expect("b exists");
    assert_eq!(tree.most_recent_window(root), Some(b));

    tree.touch(a).expect("a exists");

    assert_eq!(tree.recent(column), [a, c]);
    assert_eq!(tree.recent(root), [column, b]);
    assert_eq!(tree.most_recent_window(root), Some(a));
    assert_eq!(
        tree.children(root),
        [column, b],
        "layout order is unchanged"
    );
}

#[test]
fn when_the_most_recent_window_closes_then_the_one_before_it_leads() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    add(&mut tree, root, "b");

    tree.remove_window(&id("b")).expect("b is in the tree");

    assert_eq!(tree.most_recent_window(root), Some(a));
}

#[test]
fn when_a_workspace_has_no_tiled_windows_then_there_is_no_most_recent_window() {
    let (tree, _, root) = tree();

    assert_eq!(tree.most_recent_window(root), None);
}

// Normalization.

#[test]
fn when_a_container_is_empty_then_it_is_removed() {
    let (mut tree, _, root) = tree();
    add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    wrap(&mut tree, b, Orientation::Vertical);
    tree.remove_window(&id("b")).expect("b is in the tree");

    tree.normalize(NO_RULES);

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    window a\n"
    );
    assert_sound(&tree);
}

#[test]
fn when_a_container_has_one_child_then_the_child_takes_its_place_and_weight() {
    let (mut tree, _, root) = tree();
    add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    let column = wrap(&mut tree, b, Orientation::Vertical);
    tree.set_weight(column, 5.0).expect("a valid weight");
    let c = add(&mut tree, column, "c");
    tree.remove_window(&id("b")).expect("b is in the tree");

    tree.normalize(ALL_RULES);

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    window a\n    window c\n"
    );
    assert_eq!(tree.weight(c), Some(5.0));
    assert_eq!(tree.location(c), Some(Location::Container(root)));
    assert_sound(&tree);
}

#[test]
fn when_flattening_is_off_then_a_single_child_container_stays() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    add(&mut tree, root, "b");
    wrap(&mut tree, a, Orientation::Vertical);

    tree.normalize(NO_RULES);

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    tiles vertical\n      window a\n    window b\n"
    );
}

#[test]
fn when_a_root_holds_only_a_container_then_the_root_takes_over_its_children_and_layout() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    let column = tree
        .wrap(a, Layout::Accordion, Orientation::Vertical)
        .expect("a is tiled");
    add(&mut tree, column, "b");

    tree.normalize(ALL_RULES);

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  accordion vertical\n    window a\n    window b\n"
    );
    assert_eq!(
        tree.root(tree.workspace("1").expect("workspace")),
        Some(root)
    );
    assert_sound(&tree);
}

#[test]
fn when_nested_containers_share_an_orientation_then_the_inner_one_is_turned() {
    let (mut tree, _, root) = tree();
    add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    let inner = wrap(&mut tree, b, Orientation::Horizontal);
    let c = add(&mut tree, inner, "c");
    let innermost = wrap(&mut tree, c, Orientation::Horizontal);
    add(&mut tree, innermost, "d");

    tree.normalize(ALL_RULES);

    assert_eq!(
        tree.to_string(),
        "workspace 1\n  tiles horizontal\n    window a\n    tiles vertical\n      window b\n      \
         tiles horizontal\n        window c\n        window d\n"
    );
}

#[test]
fn when_alternation_is_off_then_nested_containers_keep_their_orientation() {
    let (mut tree, _, root) = tree();
    add(&mut tree, root, "a");
    let b = add(&mut tree, root, "b");
    let inner = wrap(&mut tree, b, Orientation::Horizontal);
    add(&mut tree, inner, "c");

    tree.normalize(Normalization {
        flatten_containers: true,
        opposite_orientation: false,
    });

    assert_eq!(
        tree.layout(inner),
        Some((Layout::Tiles, Orientation::Horizontal))
    );
}

#[test]
fn when_nested_empty_containers_are_tidied_then_none_remain() {
    let (mut tree, _, root) = tree();
    let a = add(&mut tree, root, "a");
    let outer = wrap(&mut tree, a, Orientation::Vertical);
    wrap(&mut tree, a, Orientation::Horizontal);
    let _ = outer;
    tree.remove_window(&id("a")).expect("a is in the tree");

    tree.normalize(NO_RULES);

    assert_eq!(tree.to_string(), "workspace 1\n  tiles horizontal\n");
    assert_sound(&tree);
}

// Random sequences of operations.

/// A small deterministic generator, so a failing run can be repeated from its seed.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        let bound = u64::try_from(bound.max(1)).unwrap_or(1);
        usize::try_from(self.next() % bound).unwrap_or(0)
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        (!items.is_empty()).then(|| items[self.below(items.len())])
    }
}

/// Every node that can be found from the workspaces: roots, containers, windows.
fn all_nodes(tree: &Tree) -> (Vec<NodeId>, Vec<NodeId>) {
    let mut containers = Vec::new();
    let mut everything = Vec::new();
    for workspace in tree.workspaces() {
        let mut stack = vec![tree.root(workspace).expect("root")];
        while let Some(node) = stack.pop() {
            everything.push(node);
            if tree.is_container(node) {
                containers.push(node);
                stack.extend(tree.children(node));
            }
        }
        for slot in Slot::ALL {
            everything.extend(tree.slot(workspace, slot));
        }
    }
    (containers, everything)
}

fn random_target(random: &mut Random, tree: &Tree, containers: &[NodeId]) -> Target {
    if random.below(5) == 0 {
        let workspaces: Vec<WorkspaceId> = tree.workspaces().collect();
        let workspace = random.pick(&workspaces).expect("there are workspaces");
        Target::Slot(workspace, Slot::ALL[random.below(Slot::ALL.len())])
    } else {
        let parent = random.pick(containers).expect("there are roots");
        Target::Container {
            parent,
            index: random.below(tree.children(parent).len() + 2),
        }
    }
}

/// Applies one random operation and returns its description for a failure report.
fn random_step(random: &mut Random, tree: &mut Tree, next_window: &mut u32) -> String {
    let (containers, everything) = all_nodes(tree);
    let node = random.pick(&everything).expect("there are roots");
    let orientation = if random.below(2) == 0 {
        Orientation::Horizontal
    } else {
        Orientation::Vertical
    };
    let layout = if random.below(2) == 0 {
        Layout::Tiles
    } else {
        Layout::Accordion
    };
    match random.below(10) {
        0..=2 => {
            *next_window += 1;
            let target = random_target(random, tree, &containers);
            let result = tree.insert_window(id(&format!("w{next_window}")), target);
            format!("insert w{next_window} at {target:?}: {result:?}")
        }
        3 => {
            let windows: Vec<NodeId> = everything
                .iter()
                .copied()
                .filter(|node| tree.window(*node).is_some())
                .collect();
            let Some(window) = random
                .pick(&windows)
                .and_then(|node| tree.window(node).cloned())
            else {
                return "nothing to remove".to_owned();
            };
            format!("remove {window}: {:?}", tree.remove_window(&window))
        }
        4 | 5 => {
            let target = random_target(random, tree, &containers);
            format!(
                "move {node:?} to {target:?}: {:?}",
                tree.move_node(node, target)
            )
        }
        6 => format!("wrap {node:?}: {:?}", tree.wrap(node, layout, orientation)),
        7 => format!("touch {node:?}: {:?}", tree.touch(node)),
        8 => format!(
            "set layout of {node:?}: {:?}",
            tree.set_layout(node, layout, orientation)
        ),
        _ => {
            let rules = Normalization {
                flatten_containers: random.below(2) == 0,
                opposite_orientation: random.below(2) == 0,
            };
            tree.normalize(rules);
            format!("normalize {rules:?}")
        }
    }
}

fn assert_normalized(tree: &Tree, rules: Normalization, history: &[String]) {
    let (containers, _) = all_nodes(tree);
    for container in containers {
        let children = tree.children(container);
        let is_root = matches!(tree.location(container), Some(Location::Root(_)));
        let context = || format!("{tree}\nhistory:\n{}", history.join("\n"));
        if !is_root {
            assert!(
                !children.is_empty(),
                "an empty container remains\n{}",
                context()
            );
            if rules.flatten_containers {
                assert!(
                    children.len() > 1,
                    "a single-child container remains\n{}",
                    context()
                );
            }
        }
        if rules.opposite_orientation {
            for child in children {
                if let (Some((_, outer)), Some((_, inner))) =
                    (tree.layout(container), tree.layout(*child))
                {
                    assert_ne!(outer, inner, "orientations do not alternate\n{}", context());
                }
            }
        }
    }
}

#[test]
fn when_random_operations_are_applied_then_the_tree_stays_sound() {
    for seed in 1..=300u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut tree = Tree::new();
        tree.add_workspace("1", Layout::Tiles, Orientation::Horizontal);
        tree.add_workspace("2", Layout::Accordion, Orientation::Vertical);
        let mut next_window = 0;
        let mut history = Vec::new();

        for _ in 0..200 {
            history.push(random_step(&mut random, &mut tree, &mut next_window));
            let violations = tree.check();
            assert!(
                violations.is_empty(),
                "seed {seed}: {violations:#?}\n{tree}\nhistory:\n{}",
                history.join("\n")
            );
        }
    }
}

#[test]
fn when_a_random_tree_is_normalized_then_normalizing_again_changes_nothing() {
    for seed in 1..=300u64 {
        let mut random = Random(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
        let mut tree = Tree::new();
        tree.add_workspace("1", Layout::Tiles, Orientation::Horizontal);
        tree.add_workspace("2", Layout::Tiles, Orientation::Vertical);
        let mut next_window = 0;
        let mut history = Vec::new();
        for _ in 0..80 {
            history.push(random_step(&mut random, &mut tree, &mut next_window));
        }
        let rules = Normalization {
            flatten_containers: seed % 2 == 0,
            opposite_orientation: seed % 3 != 0,
        };
        let windows_before = all_nodes(&tree)
            .1
            .iter()
            .filter_map(|n| tree.window(*n))
            .count();

        tree.normalize(rules);
        let once = tree.clone();
        tree.normalize(rules);

        assert_eq!(tree, once, "seed {seed}: a second pass changed the tree");
        assert_normalized(&tree, rules, &history);
        let windows_after = all_nodes(&tree)
            .1
            .iter()
            .filter_map(|n| tree.window(*n))
            .count();
        assert_eq!(
            windows_before, windows_after,
            "seed {seed}: a window was lost"
        );
        assert_sound(&tree);
    }
}
