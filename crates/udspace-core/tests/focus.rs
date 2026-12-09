//! Behaviour of focus, written as "when X happens, then Y has focus".

use udspace_core::config::Layout;
use udspace_core::focus::{Focus, FocusEvent, Focused};
use udspace_core::tree::{NodeId, Orientation, Slot, Target, Tree, WindowId, WorkspaceId};

fn id(name: &str) -> WindowId {
    WindowId::new(name)
}

/// Workspaces `1` and `2`, with focus on `1`.
fn world() -> (Tree, Focus, WorkspaceId, WorkspaceId) {
    let mut tree = Tree::new();
    let first = tree.add_workspace("1", Layout::Tiles, Orientation::Horizontal);
    let second = tree.add_workspace("2", Layout::Tiles, Orientation::Horizontal);
    (tree, Focus::new(first), first, second)
}

fn add(tree: &mut Tree, workspace: WorkspaceId, name: &str) -> NodeId {
    let root = tree.root(workspace).expect("root");
    tree.insert_window(id(name), Target::end_of(root))
        .expect("a new window")
}

/// The name of the focused window, or `-` when the workspace itself is focused.
fn focused(focus: &Focus, tree: &Tree) -> String {
    focus
        .focused(tree)
        .window
        .map_or_else(|| "-".to_owned(), |window| window.to_string())
}

#[test]
fn when_a_workspace_is_empty_then_the_workspace_itself_is_focused() {
    let (tree, focus, first, _) = world();

    assert_eq!(
        focus.focused(&tree),
        Focused {
            workspace: first,
            window: None
        }
    );
}

#[test]
fn when_a_window_is_focused_then_it_and_its_workspace_are_focused() {
    let (mut tree, mut focus, _, second) = world();
    add(&mut tree, second, "a");

    assert!(focus.focus_window(&mut tree, &id("a")));

    assert_eq!(focus.workspace(), second);
    assert_eq!(focused(&focus, &tree), "a");
}

#[test]
fn when_no_window_was_ever_focused_then_the_tree_picks_the_newest() {
    let (mut tree, focus, first, _) = world();
    add(&mut tree, first, "a");
    add(&mut tree, first, "b");

    assert_eq!(focused(&focus, &tree), "b");
}

#[test]
fn when_the_focused_window_closes_then_the_one_focused_before_it_takes_over() {
    let (mut tree, mut focus, first, _) = world();
    for name in ["a", "b", "c"] {
        add(&mut tree, first, name);
    }
    for name in ["a", "c", "b"] {
        focus.focus_window(&mut tree, &id(name));
    }

    tree.remove_window(&id("b")).expect("b is in the tree");

    assert_eq!(focused(&focus, &tree), "c");
    tree.remove_window(&id("c")).expect("c is in the tree");
    assert_eq!(focused(&focus, &tree), "a");
    tree.remove_window(&id("a")).expect("a is in the tree");
    assert_eq!(focused(&focus, &tree), "-");
}

#[test]
fn when_the_focused_window_closes_then_focus_stays_on_its_workspace() {
    let (mut tree, mut focus, first, second) = world();
    add(&mut tree, first, "a");
    add(&mut tree, second, "z");
    focus.focus_window(&mut tree, &id("a"));
    focus.focus_window(&mut tree, &id("z"));

    tree.remove_window(&id("z")).expect("z is in the tree");

    assert_eq!(focus.workspace(), second);
    assert_eq!(focused(&focus, &tree), "-", "a is on another workspace");
}

#[test]
fn when_a_floating_window_was_focused_last_then_it_is_preferred_over_tiled_ones() {
    let (mut tree, mut focus, first, _) = world();
    add(&mut tree, first, "a");
    tree.insert_window(id("dialog"), Target::Slot(first, Slot::Floating))
        .expect("a new window");
    focus.focus_window(&mut tree, &id("a"));
    focus.focus_window(&mut tree, &id("dialog"));

    assert_eq!(focused(&focus, &tree), "dialog");
    tree.remove_window(&id("dialog")).expect("in the tree");
    assert_eq!(focused(&focus, &tree), "a");
}

#[test]
fn when_only_floating_windows_exist_then_one_of_them_is_focused() {
    let (mut tree, focus, first, _) = world();
    tree.insert_window(id("dialog"), Target::Slot(first, Slot::Floating))
        .expect("a new window");

    assert_eq!(focused(&focus, &tree), "dialog");
}

#[test]
fn when_a_window_is_minimized_then_it_cannot_take_or_keep_focus() {
    let (mut tree, mut focus, first, _) = world();
    add(&mut tree, first, "a");
    let b = add(&mut tree, first, "b");
    focus.focus_window(&mut tree, &id("a"));
    focus.focus_window(&mut tree, &id("b"));

    tree.move_node(b, Target::Slot(first, Slot::Minimized))
        .expect("a window can be minimized");

    assert_eq!(focused(&focus, &tree), "a");
    assert!(!focus.focus_window(&mut tree, &id("b")));
    assert_eq!(focused(&focus, &tree), "a");
}

#[test]
fn when_an_unknown_window_is_focused_then_nothing_changes() {
    let (mut tree, mut focus, first, _) = world();
    add(&mut tree, first, "a");
    let before = focus.clone();

    assert!(!focus.focus_window(&mut tree, &id("ghost")));
    assert_eq!(focus, before);
}

#[test]
fn when_the_focused_window_moves_to_another_workspace_then_focus_does_not_follow() {
    let (mut tree, mut focus, first, second) = world();
    add(&mut tree, first, "a");
    let b = add(&mut tree, first, "b");
    focus.focus_window(&mut tree, &id("a"));
    focus.focus_window(&mut tree, &id("b"));

    let target = Target::end_of(tree.root(second).expect("root"));
    tree.move_node(b, target).expect("a valid move");

    assert_eq!(focus.workspace(), first);
    assert_eq!(focused(&focus, &tree), "a");
    assert_eq!(
        focus.window_on(&tree, second),
        Some(b),
        "the moved window leads its new workspace"
    );
}

#[test]
fn when_a_workspace_is_focused_then_its_last_focused_window_returns() {
    let (mut tree, mut focus, first, second) = world();
    add(&mut tree, first, "a");
    add(&mut tree, first, "b");
    add(&mut tree, second, "z");
    focus.focus_window(&mut tree, &id("a"));
    focus.focus_window(&mut tree, &id("z"));

    focus.focus_workspace(first);

    assert_eq!(focused(&focus, &tree), "a");
}

#[test]
fn when_workspaces_are_switched_then_the_previous_one_is_remembered() {
    let (_, mut focus, first, second) = world();
    assert_eq!(focus.previous_workspace(), None);

    focus.focus_workspace(second);
    assert_eq!(focus.previous_workspace(), Some(first));

    focus.focus_workspace(second);
    assert_eq!(
        focus.previous_workspace(),
        Some(first),
        "focusing the active workspace again keeps the history"
    );

    focus.focus_workspace(first);
    assert_eq!(focus.previous_workspace(), Some(second));
}

#[test]
fn when_focusing_a_window_then_the_tree_order_follows() {
    let (mut tree, mut focus, first, _) = world();
    let a = add(&mut tree, first, "a");
    let b = add(&mut tree, first, "b");
    let root = tree.root(first).expect("root");

    focus.focus_window(&mut tree, &id("a"));

    assert_eq!(tree.recent(root), [a, b]);
}

#[test]
fn when_windows_are_listed_by_recency_then_focused_ones_come_first() {
    let (mut tree, mut focus, first, _) = world();
    let a = add(&mut tree, first, "a");
    let b = add(&mut tree, first, "b");
    let c = add(&mut tree, first, "c");
    focus.focus_window(&mut tree, &id("b"));

    assert_eq!(focus.windows_by_recency(&tree, first), [b, a, c]);
}

// Events.

#[test]
fn when_focus_moves_to_a_window_on_another_workspace_then_both_changes_are_reported() {
    let (mut tree, mut focus, first, second) = world();
    add(&mut tree, first, "a");
    add(&mut tree, second, "z");
    let before = focus.focused(&tree);

    focus.focus_window(&mut tree, &id("z"));

    assert_eq!(
        Focus::events(&before, &focus.focused(&tree)),
        [
            FocusEvent::WorkspaceChanged {
                previous: first,
                current: second
            },
            FocusEvent::WindowChanged {
                previous: Some(id("a")),
                current: Some(id("z"))
            },
        ]
    );
}

#[test]
fn when_the_focused_window_closes_then_a_window_change_is_reported() {
    let (mut tree, mut focus, first, _) = world();
    add(&mut tree, first, "a");
    focus.focus_window(&mut tree, &id("a"));
    let before = focus.focused(&tree);

    tree.remove_window(&id("a")).expect("a is in the tree");

    assert_eq!(
        Focus::events(&before, &focus.focused(&tree)),
        [FocusEvent::WindowChanged {
            previous: Some(id("a")),
            current: None
        }]
    );
}

#[test]
fn when_nothing_changes_then_no_event_is_reported() {
    let (mut tree, mut focus, first, _) = world();
    add(&mut tree, first, "a");
    focus.focus_window(&mut tree, &id("a"));
    let before = focus.focused(&tree);

    focus.focus_window(&mut tree, &id("a"));

    assert_eq!(Focus::events(&before, &focus.focused(&tree)), []);
}

#[test]
fn when_closed_windows_are_forgotten_then_focus_is_the_same() {
    let (mut tree, mut focus, first, _) = world();
    add(&mut tree, first, "a");
    add(&mut tree, first, "b");
    focus.focus_window(&mut tree, &id("a"));
    focus.focus_window(&mut tree, &id("b"));
    tree.remove_window(&id("b")).expect("b is in the tree");
    let before = focus.focused(&tree);

    focus.forget_closed_windows(&tree);

    assert_eq!(focus.focused(&tree), before);
    assert_eq!(focused(&focus, &tree), "a");
}
