//! Finding and repairing damage to the tree.
//!
//! The operations of the tree keep it sound. These functions exist for the day a bug breaks that
//! promise: the window manager then repairs the tree and reports what it found, and keeps running.

use std::collections::BTreeSet;
use std::collections::btree_map::Entry;
use std::fmt;

use super::{DEFAULT_WEIGHT, Kind, Location, NodeId, Orientation, Slot, Target, Tree, WorkspaceId};
use crate::config::Layout;

/// What kind of damage was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViolationKind {
    /// A workspace root is missing or is not a container.
    BadRoot,
    /// A container lists a child that does not exist.
    MissingChild,
    /// A node is listed in more than one place, or twice in one place.
    ListedTwice,
    /// A node does not record the place where it is actually listed.
    WrongLocation,
    /// A non-tiled set holds something that is not a window.
    NotAWindowInSlot,
    /// The most-recently-used order of a container does not hold exactly its children.
    RecentOrderMismatch,
    /// A weight is not a finite number above zero.
    BadWeight,
    /// A node exists but nothing lists it.
    Orphan,
    /// The index of windows does not match the window nodes.
    WindowIndexMismatch,
}

/// One piece of damage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// What kind of damage.
    pub kind: ViolationKind,
    /// A description for the log.
    pub detail: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

fn violation(kind: ViolationKind, detail: String) -> Violation {
    Violation { kind, detail }
}

fn describe(id: NodeId) -> String {
    format!("node {}.{}", id.index, id.generation)
}

/// Walks the tree the way it is listed and records what is wrong.
struct Walk<'t> {
    tree: &'t Tree,
    seen: BTreeSet<NodeId>,
    found: Vec<Violation>,
}

impl Walk<'_> {
    fn report(&mut self, kind: ViolationKind, detail: String) {
        self.found.push(violation(kind, detail));
    }

    /// Records a listing of `id` at `expected`. Says whether the node should be walked into.
    fn visit(&mut self, id: NodeId, expected: Location) -> bool {
        let Some(node) = self.tree.node(id) else {
            self.report(
                ViolationKind::MissingChild,
                format!("{} is listed but does not exist", describe(id)),
            );
            return false;
        };
        if !self.seen.insert(id) {
            self.report(
                ViolationKind::ListedTwice,
                format!("{} is listed more than once", describe(id)),
            );
            return false;
        }
        if node.location != expected {
            self.report(
                ViolationKind::WrongLocation,
                format!("{} does not record where it is listed", describe(id)),
            );
        }
        if !(node.weight.is_finite() && node.weight > 0.0) {
            self.report(
                ViolationKind::BadWeight,
                format!("{} has the weight {}", describe(id), node.weight),
            );
        }
        true
    }

    fn container(&mut self, id: NodeId) {
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            let Some(container) = self.tree.container_of(current) else {
                continue;
            };
            let mut children = container.children.clone();
            let mut recent = container.recent.clone();
            children.sort_unstable();
            recent.sort_unstable();
            if children != recent {
                self.report(
                    ViolationKind::RecentOrderMismatch,
                    format!(
                        "the recent order of {} does not match its children",
                        describe(current)
                    ),
                );
            }
            for child in &container.children {
                if self.visit(*child, Location::Container(current)) {
                    stack.push(*child);
                }
            }
        }
    }
}

impl Tree {
    /// Looks for damage. A sound tree gives an empty list.
    #[must_use]
    pub fn check(&self) -> Vec<Violation> {
        let mut walk = Walk {
            tree: self,
            seen: BTreeSet::new(),
            found: Vec::new(),
        };
        for (number, workspace) in (0u32..).zip(&self.workspaces) {
            let id = WorkspaceId(number);
            if self.is_container(workspace.root) {
                if walk.visit(workspace.root, Location::Root(id)) {
                    walk.container(workspace.root);
                }
            } else {
                walk.report(
                    ViolationKind::BadRoot,
                    format!("workspace {} has no root container", workspace.name),
                );
            }
            for slot in Slot::ALL {
                for member in &workspace.slots[slot.index()] {
                    if walk.visit(*member, Location::Slot(id, slot)) && self.is_container(*member) {
                        walk.report(
                            ViolationKind::NotAWindowInSlot,
                            format!("{} is a container in a non-tiled set", describe(*member)),
                        );
                    }
                }
            }
        }
        let Walk {
            seen, mut found, ..
        } = walk;
        for id in self.live() {
            if !seen.contains(&id) {
                found.push(violation(
                    ViolationKind::Orphan,
                    format!("{} is not listed anywhere", describe(id)),
                ));
            }
        }
        let expected: Vec<(&super::WindowId, NodeId)> = {
            let mut pairs: Vec<_> = seen
                .iter()
                .filter_map(|id| self.window(*id).map(|window| (window, *id)))
                .collect();
            pairs.sort();
            pairs
        };
        let indexed: Vec<(&super::WindowId, NodeId)> = self
            .windows
            .iter()
            .map(|(window, id)| (window, *id))
            .collect();
        if expected != indexed {
            found.push(violation(
                ViolationKind::WindowIndexMismatch,
                "the index of windows does not match the windows in the tree".to_owned(),
            ));
        }
        found
    }

    /// Repairs any damage and returns what was found. A sound tree is left untouched.
    ///
    /// Nothing the tree still knows about is thrown away when it can be kept: a window that
    /// nothing lists is put back into its workspace, or the first workspace.
    pub fn repair(&mut self) -> Vec<Violation> {
        let found = self.check();
        if found.is_empty() {
            return found;
        }
        let mut seen = BTreeSet::new();
        for number in 0..self.workspaces.len() {
            let id = WorkspaceId(u32::try_from(number).unwrap_or(u32::MAX));
            self.repair_root(number, id, &mut seen);
            self.repair_slots(number, id, &mut seen);
        }
        self.rehome_orphans(&mut seen);
        self.rebuild_window_index(&seen);
        found
    }

    fn repair_root(&mut self, number: usize, id: WorkspaceId, seen: &mut BTreeSet<NodeId>) {
        let mut root = self.workspaces[number].root;
        if !self.is_container(root) || seen.contains(&root) {
            root = self.new_container(Location::Root(id), Layout::Tiles, Orientation::Horizontal);
            self.workspaces[number].root = root;
        }
        seen.insert(root);
        if let Some(node) = self.node_mut(root) {
            node.location = Location::Root(id);
            node.weight = DEFAULT_WEIGHT;
        }
        let mut stack = vec![root];
        while let Some(current) = stack.pop() {
            let listed = self.children(current).to_vec();
            let mut children = Vec::with_capacity(listed.len());
            for child in listed {
                if self.contains(child) && seen.insert(child) {
                    children.push(child);
                }
            }
            for child in &children {
                if let Some(node) = self.node_mut(*child) {
                    node.location = Location::Container(current);
                    if !(node.weight.is_finite() && node.weight > 0.0) {
                        node.weight = DEFAULT_WEIGHT;
                    }
                }
                if self.is_container(*child) {
                    stack.push(*child);
                }
            }
            if let Some(container) = self.container_mut(current) {
                let mut recent: Vec<NodeId> = Vec::with_capacity(children.len());
                for id in container.recent.iter().chain(&children) {
                    if children.contains(id) && !recent.contains(id) {
                        recent.push(*id);
                    }
                }
                container.recent = recent;
                container.children = children;
            }
        }
    }

    fn repair_slots(&mut self, number: usize, id: WorkspaceId, seen: &mut BTreeSet<NodeId>) {
        for slot in Slot::ALL {
            let listed = std::mem::take(&mut self.workspaces[number].slots[slot.index()]);
            let mut members = Vec::with_capacity(listed.len());
            for member in listed {
                if self.window(member).is_some() && seen.insert(member) {
                    if let Some(node) = self.node_mut(member) {
                        node.location = Location::Slot(id, slot);
                        node.weight = DEFAULT_WEIGHT;
                    }
                    members.push(member);
                }
            }
            self.workspaces[number].slots[slot.index()] = members;
        }
    }

    /// Puts windows that nothing lists back into a workspace and frees unlisted containers.
    fn rehome_orphans(&mut self, seen: &mut BTreeSet<NodeId>) {
        let orphans: Vec<NodeId> = self
            .live()
            .into_iter()
            .filter(|id| !seen.contains(id))
            .collect();
        for id in &orphans {
            if self.window(*id).is_none() {
                continue;
            }
            let home = self
                .workspace_of(*id)
                .filter(|workspace| self.workspace_ref(*workspace).is_some())
                .or_else(|| self.workspaces().next());
            if let Some(root) = home.and_then(|workspace| self.root(workspace)) {
                self.link(*id, Target::end_of(root));
                seen.insert(*id);
            }
        }
        for id in orphans {
            if !seen.contains(&id)
                && let Some(entry) = self.entries.get_mut(id.index as usize)
                && entry.node.take().is_some()
            {
                entry.generation = entry.generation.wrapping_add(1);
                self.free.push(id.index);
            }
        }
    }

    /// Rebuilds the index of windows. Of two nodes holding the same window, the first is kept.
    fn rebuild_window_index(&mut self, seen: &BTreeSet<NodeId>) {
        self.windows.clear();
        let mut duplicates = Vec::new();
        for id in seen {
            let Some(Kind::Window(window)) = self.node(*id).map(|node| node.kind.clone()) else {
                continue;
            };
            match self.windows.entry(window) {
                Entry::Vacant(vacant) => {
                    vacant.insert(*id);
                }
                Entry::Occupied(_) => duplicates.push(*id),
            }
        }
        for id in duplicates {
            self.unlink(id);
            self.release(id);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Damage is made by hand here, because the public operations cannot produce it.

    use super::super::{Kind, Location, NodeId, Orientation, Slot, Target, Tree, WindowId};
    use super::ViolationKind;
    use crate::config::Layout;

    /// Workspace `1` with a horizontal root holding `a`, a vertical column of `b` and `c`, and a
    /// floating window `f`.
    fn tree() -> (Tree, NodeId, NodeId, [NodeId; 4]) {
        let mut tree = Tree::new();
        let workspace = tree.add_workspace("1", Layout::Tiles, Orientation::Horizontal);
        let root = tree.root(workspace).expect("root");
        let add = |tree: &mut Tree, name: &str, target| {
            tree.insert_window(WindowId::new(name), target)
                .expect("a new window")
        };
        let a = add(&mut tree, "a", Target::end_of(root));
        let b = add(&mut tree, "b", Target::end_of(root));
        let column = tree
            .wrap(b, Layout::Tiles, Orientation::Vertical)
            .expect("b is tiled");
        let c = add(&mut tree, "c", Target::end_of(column));
        let f = add(&mut tree, "f", Target::Slot(workspace, Slot::Floating));
        assert_eq!(tree.check(), []);
        (tree, root, column, [a, b, c, f])
    }

    fn kinds(tree: &Tree) -> Vec<ViolationKind> {
        tree.check()
            .iter()
            .map(|violation| violation.kind)
            .collect()
    }

    /// Repairs the tree and checks that it reports the damage, ends sound, and stays that way.
    fn repair(tree: &mut Tree, expected: ViolationKind) {
        let found: Vec<ViolationKind> = tree.repair().iter().map(|v| v.kind).collect();
        assert!(found.contains(&expected), "{found:?} lacks {expected:?}");
        assert_eq!(tree.check(), [], "{tree}");
        assert_eq!(tree.repair(), [], "a second repair found more");
    }

    fn window_names(tree: &Tree) -> Vec<String> {
        tree.windows.keys().map(ToString::to_string).collect()
    }

    #[test]
    fn when_the_tree_is_sound_then_repair_changes_nothing() {
        let (mut tree, ..) = tree();
        let before = tree.clone();

        assert_eq!(tree.repair(), []);
        assert_eq!(tree, before);
    }

    #[test]
    fn when_a_container_lists_a_dead_child_then_the_listing_is_dropped() {
        let (mut tree, root, _, [a, ..]) = tree();
        tree.entries[a.index as usize].node = None;

        assert!(kinds(&tree).contains(&ViolationKind::MissingChild));
        repair(&mut tree, ViolationKind::MissingChild);

        assert_eq!(tree.children(root).len(), 1);
        assert_eq!(window_names(&tree), ["b", "c", "f"]);
    }

    #[test]
    fn when_a_child_is_listed_twice_then_one_listing_is_kept() {
        let (mut tree, root, _, [a, ..]) = tree();
        tree.container_mut(root).expect("root").children.push(a);

        repair(&mut tree, ViolationKind::ListedTwice);

        assert_eq!(tree.children(root).iter().filter(|c| **c == a).count(), 1);
    }

    #[test]
    fn when_a_window_is_listed_in_two_containers_then_it_stays_in_the_first() {
        let (mut tree, root, column, [a, ..]) = tree();
        tree.container_mut(column).expect("column").children.push(a);

        repair(&mut tree, ViolationKind::ListedTwice);

        assert_eq!(tree.location(a), Some(Location::Container(root)));
        assert!(!tree.children(column).contains(&a));
    }

    #[test]
    fn when_a_container_lists_itself_then_the_loop_is_cut() {
        let (mut tree, _, column, _) = tree();
        tree.container_mut(column)
            .expect("column")
            .children
            .push(column);

        repair(&mut tree, ViolationKind::ListedTwice);

        assert!(!tree.children(column).contains(&column));
        assert_eq!(window_names(&tree), ["a", "b", "c", "f"]);
    }

    #[test]
    fn when_a_node_records_the_wrong_place_then_the_record_is_corrected() {
        let (mut tree, root, column, [a, ..]) = tree();
        tree.node_mut(a).expect("a").location = Location::Container(column);

        repair(&mut tree, ViolationKind::WrongLocation);

        assert_eq!(tree.location(a), Some(Location::Container(root)));
    }

    #[test]
    fn when_the_recent_order_is_wrong_then_it_is_rebuilt_from_the_children() {
        let (mut tree, root, _, [a, ..]) = tree();
        tree.container_mut(root).expect("root").recent.clear();
        tree.container_mut(root).expect("root").recent.push(a);

        repair(&mut tree, ViolationKind::RecentOrderMismatch);

        assert_eq!(tree.recent(root).len(), 2);
        assert_eq!(
            tree.recent(root)[0],
            a,
            "what was known of the order is kept"
        );
    }

    #[test]
    fn when_a_weight_is_not_a_positive_number_then_it_is_reset() {
        let (mut tree, _, _, [a, b, ..]) = tree();
        tree.node_mut(a).expect("a").weight = f64::NAN;
        tree.node_mut(b).expect("b").weight = -2.0;

        repair(&mut tree, ViolationKind::BadWeight);

        assert_eq!(tree.weight(a), Some(1.0));
        assert_eq!(tree.weight(b), Some(1.0));
    }

    #[test]
    fn when_nothing_lists_a_window_then_it_returns_to_its_workspace() {
        let (mut tree, root, column, [_, _, c, _]) = tree();
        let listed = tree.container_mut(column).expect("column");
        listed.children.retain(|child| *child != c);
        listed.recent.retain(|child| *child != c);

        repair(&mut tree, ViolationKind::Orphan);

        assert_eq!(tree.location(c), Some(Location::Container(root)));
        assert_eq!(window_names(&tree), ["a", "b", "c", "f"]);
    }

    #[test]
    fn when_nothing_lists_a_container_then_its_windows_are_kept_and_it_is_freed() {
        let (mut tree, root, column, [_, b, c, _]) = tree();
        let listed = tree.container_mut(root).expect("root");
        listed.children.retain(|child| *child != column);
        listed.recent.retain(|child| *child != column);

        repair(&mut tree, ViolationKind::Orphan);

        assert!(!tree.contains(column));
        assert_eq!(tree.location(b), Some(Location::Container(root)));
        assert_eq!(tree.location(c), Some(Location::Container(root)));
    }

    #[test]
    fn when_a_root_is_missing_then_a_new_one_is_made_and_windows_are_kept() {
        let (mut tree, root, _, [a, ..]) = tree();
        tree.entries[root.index as usize].node = None;

        assert!(kinds(&tree).contains(&ViolationKind::BadRoot));
        repair(&mut tree, ViolationKind::BadRoot);

        let workspace = tree.workspace("1").expect("workspace");
        let new_root = tree.root(workspace).expect("a new root");
        assert!(tree.is_container(new_root));
        assert_eq!(tree.location(a), Some(Location::Container(new_root)));
        assert_eq!(window_names(&tree), ["a", "b", "c", "f"]);
    }

    #[test]
    fn when_a_non_tiled_set_holds_a_container_then_its_windows_are_tiled_again() {
        let (mut tree, root, column, [_, b, ..]) = tree();
        let listed = tree.container_mut(root).expect("root");
        listed.children.retain(|child| *child != column);
        listed.recent.retain(|child| *child != column);
        tree.workspaces[0].slots[Slot::Floating.index()].push(column);

        repair(&mut tree, ViolationKind::NotAWindowInSlot);

        assert_eq!(tree.location(b), Some(Location::Container(root)));
        assert_eq!(window_names(&tree), ["a", "b", "c", "f"]);
    }

    #[test]
    fn when_the_window_index_is_wrong_then_it_is_rebuilt() {
        let (mut tree, _, _, [a, ..]) = tree();
        tree.windows.remove(&WindowId::new("a"));
        tree.windows.insert(WindowId::new("ghost"), a);

        repair(&mut tree, ViolationKind::WindowIndexMismatch);

        assert_eq!(window_names(&tree), ["a", "b", "c", "f"]);
        assert_eq!(tree.node_of(&WindowId::new("a")), Some(a));
    }

    #[test]
    fn when_two_nodes_hold_the_same_window_then_one_is_kept() {
        let (mut tree, _, _, [a, b, ..]) = tree();
        tree.node_mut(b).expect("b").kind = Kind::Window(WindowId::new("a"));

        repair(&mut tree, ViolationKind::WindowIndexMismatch);

        assert_eq!(window_names(&tree), ["a", "c", "f"]);
        assert_eq!(tree.node_of(&WindowId::new("a")), Some(a));
    }

    #[test]
    fn when_a_damaged_tree_is_shown_or_searched_then_nothing_hangs() {
        let (mut tree, root, column, [a, ..]) = tree();
        tree.container_mut(column)
            .expect("column")
            .children
            .push(root);
        tree.node_mut(root).expect("root").location = Location::Container(column);

        assert_ne!(tree.to_string(), "");
        assert_eq!(tree.workspace_of(a), None);
        let _ = tree.windows_in(root);
        let _ = tree.most_recent_window(root);
        tree.normalize(super::super::Normalization {
            flatten_containers: true,
            opposite_orientation: true,
        });
        tree.repair();
        assert_eq!(tree.check(), []);
    }
}
