//! Tidying the tree after a change.

use super::{Kind, Location, NodeId, Tree};
use crate::config::Config;

/// Which tidying rules are on. Empty containers are always removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Normalization {
    /// Replace a container that has one child by that child.
    pub flatten_containers: bool,
    /// Give a nested container the opposite orientation of its parent.
    pub opposite_orientation: bool,
}

impl Normalization {
    /// The rules a config asks for.
    #[must_use]
    pub fn from_config(config: &Config) -> Self {
        Self {
            flatten_containers: config.flatten_containers,
            opposite_orientation: config.opposite_orientation_for_nested_containers,
        }
    }
}

impl Tree {
    /// Tidies the tree. Running it again changes nothing.
    ///
    /// - A container without children is removed, except a workspace root.
    /// - With `flatten_containers`, a container with one child is replaced by that child, and a
    ///   root whose only child is a container takes over that container's children and layout.
    /// - With `opposite_orientation`, a container with the orientation of its parent is turned.
    pub fn normalize(&mut self, rules: Normalization) {
        // Each pass removes at least one container, so the passes are bounded by the node count.
        for _ in 0..=self.entries.len() {
            if !self.tidy_once(rules) {
                break;
            }
        }
        if rules.opposite_orientation {
            self.alternate_orientations();
        }
    }

    /// One pass over every container. Says whether anything changed.
    fn tidy_once(&mut self, rules: Normalization) -> bool {
        let mut changed = false;
        for id in self.live() {
            let Some(container) = self.container_of(id) else {
                continue;
            };
            let children = container.children.len();
            let only_child = container.children.first().copied();
            match self.location(id) {
                Some(Location::Container(parent)) => {
                    if children == 0 {
                        self.unlink(id);
                        self.release(id);
                        changed = true;
                    } else if rules.flatten_containers
                        && children == 1
                        && let Some(child) = only_child
                    {
                        self.replace_by_child(id, parent, child);
                        changed = true;
                    }
                }
                Some(Location::Root(_)) => {
                    if rules.flatten_containers
                        && children == 1
                        && let Some(child) = only_child
                        && self.is_container(child)
                    {
                        self.absorb_child(id, child);
                        changed = true;
                    }
                }
                Some(Location::Slot(..)) | None => {}
            }
        }
        changed
    }

    /// Puts `child` in the place of its parent `container`, which is then removed.
    fn replace_by_child(&mut self, container: NodeId, parent: NodeId, child: NodeId) {
        let weight = self.weight(container);
        if let Some(parent) = self.container_mut(parent) {
            for list in [&mut parent.children, &mut parent.recent] {
                for slot in list.iter_mut().filter(|slot| **slot == container) {
                    *slot = child;
                }
            }
        }
        if let Some(node) = self.node_mut(child) {
            node.location = Location::Container(parent);
            if let Some(weight) = weight {
                node.weight = weight;
            }
        }
        // The container is already unlinked: its place now holds the child.
        if let Some(emptied) = self.container_mut(container) {
            emptied.children.clear();
            emptied.recent.clear();
        }
        self.release(container);
    }

    /// Moves the children and layout of `child` into the root `root`, and removes `child`.
    fn absorb_child(&mut self, root: NodeId, child: NodeId) {
        let Some(taken) = self.container_mut(child).map(|container| {
            (
                container.layout,
                container.orientation,
                std::mem::take(&mut container.children),
                std::mem::take(&mut container.recent),
            )
        }) else {
            return;
        };
        let (layout, orientation, children, recent) = taken;
        for grandchild in &children {
            if let Some(node) = self.node_mut(*grandchild) {
                node.location = Location::Container(root);
            }
        }
        if let Some(container) = self.container_mut(root) {
            container.layout = layout;
            container.orientation = orientation;
            container.children = children;
            container.recent = recent;
        }
        self.release(child);
    }

    /// Walks every workspace from its root and turns each container that has the orientation of
    /// its parent. Going top-down makes one walk enough.
    fn alternate_orientations(&mut self) {
        let mut stack: Vec<NodeId> = self.workspaces.iter().map(|ws| ws.root).collect();
        let mut budget = self.entries.len();
        while let Some(id) = stack.pop() {
            let Some((_, orientation)) = self.layout(id) else {
                continue;
            };
            if budget == 0 {
                break;
            }
            budget -= 1;
            for child in self.children(id).to_vec() {
                if let Some(Kind::Container(container)) =
                    self.node_mut(child).map(|node| &mut node.kind)
                {
                    if container.orientation == orientation {
                        container.orientation = orientation.opposite();
                    }
                    stack.push(child);
                }
            }
        }
    }
}
