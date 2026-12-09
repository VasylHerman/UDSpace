//! Writing the layout down and building it again after a restart.

use std::collections::BTreeMap;

use super::{Engine, WindowInfo};
use crate::config::Layout;
use crate::monitors::MonitorId;
use crate::saved::{self, Saved};
use crate::tree::{NodeId, Orientation, Slot, Target, WindowId, WorkspaceId};

fn layout_name(layout: Layout) -> &'static str {
    match layout {
        Layout::Tiles => "tiles",
        Layout::Accordion => "accordion",
    }
}

fn layout_named(name: &str) -> Layout {
    if name == "accordion" {
        Layout::Accordion
    } else {
        Layout::Tiles
    }
}

fn orientation_name(orientation: Orientation) -> &'static str {
    match orientation {
        Orientation::Horizontal => "horizontal",
        Orientation::Vertical => "vertical",
    }
}

fn orientation_named(name: &str) -> Orientation {
    if name == "vertical" {
        Orientation::Vertical
    } else {
        Orientation::Horizontal
    }
}

impl Engine {
    /// The layout as it is now, to keep across a restart.
    #[must_use]
    pub fn saved(&self) -> Saved {
        let focused = self.focus.workspace();
        let mut workspaces = Vec::new();
        for workspace in self.tree.workspaces() {
            let (Some(name), Some(root)) = (
                self.tree.workspace_name(workspace),
                self.tree.root(workspace),
            ) else {
                continue;
            };
            let mut tiled = self.saved_node(root);
            // A window that is minimized, in the fullscreen of the system or of a hidden
            // application comes back as a tiled window of its workspace.
            if let saved::Node::Container { children, .. } = &mut tiled {
                for slot in [Slot::NativeFullscreen, Slot::Minimized, Slot::HiddenApp] {
                    for node in self.tree.slot(workspace, slot) {
                        if let Some(window) = self.saved_window(*node) {
                            children.push(saved::Node::Window {
                                weight: 1.0,
                                window,
                            });
                        }
                    }
                }
            }
            let floating: Vec<saved::Window> = self
                .tree
                .slot(workspace, Slot::Floating)
                .iter()
                .filter_map(|node| self.saved_window(*node))
                .collect();
            let shown = self.monitors.showing(workspace).is_some();
            let empty = floating.is_empty()
                && matches!(&tiled, saved::Node::Container { children, .. } if children.is_empty());
            if empty && !shown && workspace != focused {
                continue;
            }
            workspaces.push(saved::Workspace {
                name: name.to_owned(),
                monitor: self
                    .monitors
                    .home_of(workspace)
                    .map(|monitor| monitor.as_str().to_owned()),
                shown,
                root: tiled,
                floating,
            });
        }
        Saved {
            version: saved::VERSION,
            focused: self
                .tree
                .workspace_name(focused)
                .unwrap_or_default()
                .to_owned(),
            workspaces,
        }
    }

    fn saved_window(&self, node: NodeId) -> Option<saved::Window> {
        let id = self.tree.window(node)?;
        let info = self.windows.get(id)?;
        Some(saved::Window {
            id: id.as_str().to_owned(),
            app: info.app_id.clone(),
            title: info.title.clone(),
        })
    }

    fn saved_node(&self, node: NodeId) -> saved::Node {
        let weight = self.tree.weight(node).unwrap_or(1.0);
        if let Some(window) = self.saved_window(node) {
            return saved::Node::Window { weight, window };
        }
        let (layout, orientation) = self
            .tree
            .layout(node)
            .unwrap_or((Layout::Tiles, Orientation::Horizontal));
        saved::Node::Container {
            layout: layout_name(layout).to_owned(),
            orientation: orientation_name(orientation).to_owned(),
            weight,
            children: self
                .tree
                .children(node)
                .iter()
                .filter(|child| {
                    self.tree.is_container(**child) || self.tree.window(**child).is_some()
                })
                .map(|child| self.saved_node(*child))
                .collect(),
        }
    }

    /// Gives the engine a layout to build when it starts. Windows are matched with the saved
    /// ones at the first [`super::Event::Scan`]; later this does nothing.
    pub fn restore(&mut self, saved: Saved) {
        if !self.started {
            self.to_restore = Some(saved);
        }
    }

    /// Builds the saved layout out of the windows that exist. Windows that take the place of
    /// a saved window are in the tree afterwards; the others are not touched.
    pub(super) fn build_saved(&mut self, windows: &[WindowInfo]) {
        let Some(saved) = self.to_restore.take() else {
            return;
        };
        let now: Vec<saved::Window> = windows
            .iter()
            .map(|info| saved::Window {
                id: info.id.as_str().to_owned(),
                app: info.app_id.clone(),
                title: info.title.clone(),
            })
            .collect();
        let pairs = saved::pair(&saved.windows(), &now);
        for workspace in &saved.workspaces {
            let saved::Node::Container {
                layout,
                orientation,
                children,
                ..
            } = &workspace.root
            else {
                continue;
            };
            let id = self.tree.add_workspace(
                &workspace.name,
                layout_named(layout),
                orientation_named(orientation),
            );
            if let Some(root) = self.tree.root(id) {
                let _ = self.tree.set_layout(
                    root,
                    layout_named(layout),
                    orientation_named(orientation),
                );
                for child in children {
                    self.build_node(child, root, &pairs);
                }
            }
            for window in &workspace.floating {
                if let Some(now) = pairs.get(&window.id) {
                    let target = Target::Slot(id, Slot::Floating);
                    let _ = self.tree.insert_window(WindowId::new(now.clone()), target);
                }
            }
            self.put_on_monitor(id, workspace);
        }
        if let Some(focused) = self.tree.workspace(&saved.focused) {
            self.focus.focus_workspace(focused);
        }
        self.workspaces().settle();
        self.normalize();
    }

    fn put_on_monitor(&mut self, id: WorkspaceId, workspace: &saved::Workspace) {
        let Some(monitor) = workspace.monitor.as_deref().map(MonitorId::new) else {
            return;
        };
        if self.monitors.get(&monitor).is_none() {
            return;
        }
        if workspace.shown {
            self.monitors.place(id, &monitor);
        } else {
            self.monitors.set_home(id, &monitor);
        }
    }

    /// Builds a saved node as the last child of `parent`. Returns the node, or `None` when no
    /// window of now belongs in it.
    fn build_node(
        &mut self,
        node: &saved::Node,
        parent: NodeId,
        pairs: &BTreeMap<String, String>,
    ) -> Option<NodeId> {
        match node {
            saved::Node::Window { weight, window } => {
                let now = pairs.get(&window.id)?;
                let built = self
                    .tree
                    .insert_window(WindowId::new(now.clone()), Target::end_of(parent))
                    .ok()?;
                let _ = self.tree.set_weight(built, *weight);
                Some(built)
            }
            saved::Node::Container {
                layout,
                orientation,
                weight,
                children,
            } => {
                // A container exists only around something: the first child that can be
                // built goes into the parent and is then wrapped.
                let mut rest = children.iter();
                let (first, first_weight) = rest.by_ref().find_map(|child| {
                    let built = self.build_node(child, parent, pairs)?;
                    Some((built, self.tree.weight(built)))
                })?;
                let container = self
                    .tree
                    .wrap(first, layout_named(layout), orientation_named(orientation))
                    .ok()?;
                let _ = self.tree.set_weight(container, *weight);
                if let Some(first_weight) = first_weight {
                    let _ = self.tree.set_weight(first, first_weight);
                }
                for child in rest {
                    self.build_node(child, container, pairs);
                }
                Some(container)
            }
        }
    }
}
