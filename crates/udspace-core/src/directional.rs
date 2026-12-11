//! The commands that work in a direction on the tiling tree: `focus`, `move`, `swap`,
//! `join-with`, and `split`.
//!
//! A direction has an orientation (left and right are horizontal) and a way along it. All of
//! these commands look for the nearest container with that orientation above the focused
//! window: that is the container in which "left" or "down" means something.

use crate::command::{Direction, MonitorTarget, SplitOrientation};
use crate::config::{Config, Layout};
use crate::focus::Focus;
use crate::monitors::Monitors;
use crate::tree::{Location, NodeId, Normalization, Orientation, Slot, Target, Tree};
use crate::workspaces::Refusal;

/// The state the directional commands work on, borrowed for one command.
#[derive(Debug)]
pub struct Directional<'a> {
    /// The window tree.
    pub tree: &'a mut Tree,
    /// What is focused.
    pub focus: &'a mut Focus,
    /// The monitors and what they show.
    pub monitors: &'a Monitors,
    /// The loaded config.
    pub config: &'a Config,
}

/// The orientation of a direction, and whether it points towards the end of a container.
fn axis(direction: Direction) -> (Orientation, bool) {
    match direction {
        Direction::Left => (Orientation::Horizontal, false),
        Direction::Right => (Orientation::Horizontal, true),
        Direction::Up => (Orientation::Vertical, false),
        Direction::Down => (Orientation::Vertical, true),
    }
}

fn orientation_of(tree: &Tree, container: NodeId) -> Option<Orientation> {
    tree.layout(container).map(|(_, orientation)| orientation)
}

fn index_in(tree: &Tree, parent: NodeId, child: NodeId) -> Option<usize> {
    tree.children(parent).iter().position(|c| *c == child)
}

/// A place found by climbing from a node: a container with the wanted orientation, and its
/// child that the node is, or is inside of.
#[derive(Debug, Clone, Copy)]
struct Step {
    container: NodeId,
    child: NodeId,
}

/// The containers above `node` that have this orientation, nearest first.
fn steps(tree: &Tree, node: NodeId, orientation: Orientation) -> Vec<Step> {
    let mut found = Vec::new();
    let mut child = node;
    for _ in 0..=tree.node_limit() {
        let Some(container) = tree.parent(child) else {
            break;
        };
        if orientation_of(tree, container) == Some(orientation) {
            found.push(Step { container, child });
        }
        child = container;
    }
    found
}

/// The neighbour of a step's child in its container, on the side the direction points to.
fn beside(tree: &Tree, step: Step, forward: bool) -> Option<NodeId> {
    let index = index_in(tree, step.container, step.child)?;
    let next = if forward {
        index.checked_add(1)?
    } else {
        index.checked_sub(1)?
    };
    tree.children(step.container).get(next).copied()
}

/// The nearest node in a direction: a sibling of the node or of one of the containers around it.
fn neighbour(tree: &Tree, node: NodeId, direction: Direction) -> Option<NodeId> {
    let (orientation, forward) = axis(direction);
    steps(tree, node, orientation)
        .into_iter()
        .find_map(|step| beside(tree, step, forward))
}

/// The window reached by entering a node while going in a direction: along the direction the
/// nearest child, across it the most recently used one.
fn enter(tree: &Tree, node: NodeId, direction: Direction) -> Option<NodeId> {
    let (orientation, forward) = axis(direction);
    let mut current = node;
    for _ in 0..=tree.node_limit() {
        if tree.window(current).is_some() {
            return Some(current);
        }
        let children = tree.children(current);
        current = if orientation_of(tree, current) == Some(orientation) {
            *(if forward {
                children.first()
            } else {
                children.last()
            })?
        } else {
            *tree.recent(current).first()?
        };
    }
    None
}

/// Where a node joins a container it enters from outside: next to the most recently used child.
fn inside(tree: &Tree, container: NodeId) -> Target {
    let index = tree
        .recent(container)
        .first()
        .and_then(|recent| index_in(tree, container, *recent))
        .map_or(usize::MAX, |index| index + 1);
    Target::Container {
        parent: container,
        index,
    }
}

impl Directional<'_> {
    /// The focused window if it is tiled.
    fn tiled(&self, command: &'static str) -> Result<NodeId, Refusal> {
        let node = self.focus.window(self.tree).ok_or(Refusal::NoWindow)?;
        match self.tree.location(node) {
            Some(Location::Container(_)) => Ok(node),
            _ => Err(Refusal::Floating { command }),
        }
    }

    fn normalize(&mut self) {
        self.tree.normalize(Normalization::from_config(self.config));
    }

    fn focus_node(&mut self, node: NodeId) {
        if let Some(window) = self.tree.window(node).cloned() {
            self.focus.focus_window(self.tree, &window);
        }
    }

    /// `focus`: focuses the nearest window in a direction. At the edge of the workspace it goes
    /// on to the monitor in that direction.
    ///
    /// # Errors
    ///
    /// Refuses when the focused window floats or is in the system's own fullscreen, or nothing
    /// is in that direction.
    pub fn focus(&mut self, direction: Direction) -> Result<(), Refusal> {
        let found = match self.focus.window(self.tree) {
            Some(node) if self.tree.parent(node).is_some() => neighbour(self.tree, node, direction),
            Some(node) => {
                let command = "focus";
                return Err(match self.tree.location(node) {
                    Some(Location::Slot(_, Slot::NativeFullscreen)) => {
                        Refusal::SystemFullscreen { command }
                    }
                    _ => Refusal::Floating { command },
                });
            }
            None => None,
        };
        if let Some(window) = found.and_then(|node| enter(self.tree, node, direction)) {
            self.focus_node(window);
            return Ok(());
        }
        self.focus_beyond(direction)
    }

    /// `focus` from a floating window, as if it stood at the place of `start`: the tiled window
    /// under its centre, or the nearest one. Focus goes to the neighbour of `start` in the
    /// direction, or to `start` itself when it has none. Without `start`, because the workspace
    /// has no tiled window, it goes on as from an empty workspace.
    ///
    /// # Errors
    ///
    /// Refuses when there is no `start` and nothing is in that direction.
    pub fn focus_from(
        &mut self,
        start: Option<NodeId>,
        direction: Direction,
    ) -> Result<(), Refusal> {
        let Some(start) = start else {
            return self.focus_beyond(direction);
        };
        let window = neighbour(self.tree, start, direction)
            .and_then(|node| enter(self.tree, node, direction))
            .unwrap_or(start);
        self.focus_node(window);
        Ok(())
    }

    /// The edge of the workspace: `focus` continues on the monitor in that direction.
    fn focus_beyond(&mut self, direction: Direction) -> Result<(), Refusal> {
        let workspace = self
            .monitors
            .showing(self.focus.workspace())
            .and_then(|from| {
                self.monitors
                    .neighbour(&from.id, MonitorTarget::Direction(direction), false)
            })
            .and_then(|monitor| self.monitors.shown_on(&monitor.id))
            .ok_or(Refusal::NothingThere)?;
        let window = self
            .tree
            .root(workspace)
            .and_then(|root| enter(self.tree, root, direction));
        match window {
            Some(window) => self.focus_node(window),
            None => self.focus.focus_workspace(workspace),
        }
        Ok(())
    }

    /// `swap`: exchanges the focused window with the nearest window in a direction.
    ///
    /// # Errors
    ///
    /// Refuses when the focused window floats, or nothing is in that direction.
    pub fn swap(&mut self, direction: Direction) -> Result<(), Refusal> {
        let node = self.tiled("swap")?;
        let other = neighbour(self.tree, node, direction)
            .and_then(|found| enter(self.tree, found, direction))
            .ok_or(Refusal::NothingThere)?;
        self.tree
            .swap(node, other)
            .map_err(|_| Refusal::NothingThere)?;
        self.focus_node(node);
        self.normalize();
        Ok(())
    }

    /// `move`: moves the focused window one step in a direction.
    ///
    /// - Next to a window: the two exchange places.
    /// - Next to a container: the window goes into it.
    /// - At the end of its container: it leaves for the container around it.
    /// - When no container around it has the orientation of the direction: the whole workspace
    ///   is put in a new container and the window goes beside it.
    ///
    /// # Errors
    ///
    /// Refuses when the focused window floats or is at the edge of its workspace.
    pub fn move_window(&mut self, direction: Direction) -> Result<(), Refusal> {
        let node = self.tiled("move")?;
        let (orientation, forward) = axis(direction);
        let parent = self.tree.parent(node).ok_or(Refusal::NoWindow)?;
        let mut steps = steps(self.tree, node, orientation).into_iter();
        let mut step = steps.next();

        // Inside its own container the window first passes its neighbour.
        if let Some(own) = step.filter(|own| own.container == parent) {
            if let Some(next) = beside(self.tree, own, forward) {
                if self.tree.is_container(next) {
                    let target = if orientation_of(self.tree, next) == Some(orientation) {
                        let index = if forward { 0 } else { usize::MAX };
                        Target::Container {
                            parent: next,
                            index,
                        }
                    } else {
                        inside(self.tree, next)
                    };
                    self.relocate(node, target)?;
                } else {
                    self.tree.swap(node, next).map_err(|_| Refusal::Edge)?;
                }
                self.normalize();
                return Ok(());
            }
            step = steps.next();
        }

        match step {
            // Leave for the nearest container with this orientation, beside the branch it left.
            Some(outer) => {
                let index = index_in(self.tree, outer.container, outer.child)
                    .map_or(usize::MAX, |index| index + usize::from(forward));
                self.relocate(
                    node,
                    Target::Container {
                        parent: outer.container,
                        index,
                    },
                )?;
            }
            None => self.move_to_new_root(node, orientation, forward)?,
        }
        self.normalize();
        Ok(())
    }

    fn relocate(&mut self, node: NodeId, target: Target) -> Result<(), Refusal> {
        self.tree
            .move_node(node, target)
            .map_err(|_| Refusal::Edge)?;
        self.focus_node(node);
        Ok(())
    }

    /// Puts everything else on the workspace in one container and the window beside it.
    fn move_to_new_root(
        &mut self,
        node: NodeId,
        orientation: Orientation,
        forward: bool,
    ) -> Result<(), Refusal> {
        let root = self
            .tree
            .workspace_of(node)
            .and_then(|workspace| self.tree.root(workspace))
            .ok_or(Refusal::Edge)?;
        let (layout, old_orientation) = self.tree.layout(root).ok_or(Refusal::Edge)?;
        let others: Vec<(NodeId, f64)> = self
            .tree
            .children(root)
            .iter()
            .filter(|child| **child != node)
            .map(|child| (*child, self.tree.weight(*child).unwrap_or(1.0)))
            .collect();
        let Some(((first, _), rest)) = others.split_first() else {
            return Err(Refusal::Edge);
        };
        if old_orientation == orientation {
            return Err(Refusal::Edge);
        }
        let inner = self
            .tree
            .wrap(*first, layout, old_orientation)
            .map_err(|_| Refusal::Edge)?;
        for (child, _) in rest {
            self.tree
                .move_node(*child, Target::end_of(inner))
                .map_err(|_| Refusal::Edge)?;
        }
        for (child, weight) in &others {
            let _ = self.tree.set_weight(*child, *weight);
        }
        let _ = self.tree.set_layout(root, Layout::Tiles, orientation);
        let index = if forward { usize::MAX } else { 0 };
        self.relocate(
            node,
            Target::Container {
                parent: root,
                index,
            },
        )?;
        let _ = self.tree.set_weight(inner, 1.0);
        let _ = self.tree.set_weight(node, 1.0);
        Ok(())
    }

    /// `join-with`: puts the focused window together with its neighbour in a direction. A
    /// neighbouring window gets a new container around both; a neighbouring container takes the
    /// window in.
    ///
    /// # Errors
    ///
    /// Refuses when the focused window floats, or nothing is in that direction.
    pub fn join_with(&mut self, direction: Direction) -> Result<(), Refusal> {
        let node = self.tiled("join-with")?;
        let (orientation, _) = axis(direction);
        let other = neighbour(self.tree, node, direction).ok_or(Refusal::NothingThere)?;
        let target = if self.tree.is_container(other) {
            inside(self.tree, other)
        } else {
            let container = self
                .tree
                .wrap(other, Layout::Tiles, orientation.opposite())
                .map_err(|_| Refusal::NothingThere)?;
            Target::end_of(container)
        };
        self.relocate(node, target)
            .map_err(|_| Refusal::NothingThere)?;
        self.normalize();
        Ok(())
    }

    /// `split`: puts the focused window in a new container of its own, so the next window
    /// joined to it is arranged in that orientation. A window alone in its container changes
    /// the orientation of that container instead.
    ///
    /// # Errors
    ///
    /// Refuses when the focused window floats, or when single-child containers are flattened,
    /// because the new container would be removed at once.
    pub fn split(&mut self, split: SplitOrientation) -> Result<(), Refusal> {
        let node = self.tiled("split")?;
        if self.config.flatten_containers {
            return Err(Refusal::SplitFlattens);
        }
        let parent = self.tree.parent(node).ok_or(Refusal::NoWindow)?;
        let (layout, current) = self.tree.layout(parent).ok_or(Refusal::NoWindow)?;
        let orientation = match split {
            SplitOrientation::Horizontal => Orientation::Horizontal,
            SplitOrientation::Vertical => Orientation::Vertical,
            SplitOrientation::Opposite => current.opposite(),
        };
        if self.tree.children(parent).len() == 1 {
            let _ = self.tree.set_layout(parent, layout, orientation);
        } else {
            let _ = self.tree.wrap(node, Layout::Tiles, orientation);
        }
        self.normalize();
        Ok(())
    }
}
