//! Trees written on one line, shared by the command tests.
//!
//! `h[a v[b c]]` is a horizontal container with window `a` and a vertical container. `ha[` and
//! `va[` are accordions. In output, `*` marks the focused window.

use udspace_core::config::Layout;
use udspace_core::focus::Focus;
use udspace_core::tree::{NodeId, Orientation, Target, Tree, WindowId, WorkspaceId};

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

/// Builds a workspace from a one-line tree such as `h[a v[b c]]`.
pub fn plant(tree: &mut Tree, name: &str, spec: &str) -> WorkspaceId {
    let words = words(spec);
    let mut words = words.iter();
    let (layout, orientation) = kind(words.next().expect("a root"));
    let workspace = tree.add_workspace(name, layout, orientation);
    let root = tree.root(workspace).expect("root");
    fill(tree, root, &mut words);
    workspace
}

fn write(tree: &Tree, focus: &Focus, node: NodeId, text: &mut String) {
    if let Some(window) = tree.window(node) {
        text.push_str(window.as_str());
        if focus.window(tree) == Some(node) {
            text.push('*');
        }
        return;
    }
    text.push_str(match tree.layout(node).expect("a container") {
        (Layout::Tiles, Orientation::Horizontal) => "h[",
        (Layout::Tiles, Orientation::Vertical) => "v[",
        (Layout::Accordion, Orientation::Horizontal) => "ha[",
        (Layout::Accordion, Orientation::Vertical) => "va[",
    });
    for (index, child) in tree.children(node).iter().enumerate() {
        if index > 0 {
            text.push(' ');
        }
        write(tree, focus, *child, text);
    }
    text.push(']');
}

/// The tiled tree of a workspace on one line.
pub fn render(tree: &Tree, focus: &Focus, workspace: WorkspaceId) -> String {
    let mut text = String::new();
    write(tree, focus, tree.root(workspace).expect("root"), &mut text);
    text
}
