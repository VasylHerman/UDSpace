//! Layout: from the tree and the area of a monitor to a rectangle for every tiled window.
//!
//! This is a pure function. It never changes the tree and never rounds a weight back into it, so
//! laying out twice, or on another monitor, always starts from the same proportions.

use crate::config::{Gaps, Layout, MonitorPattern};
use crate::tree::{NodeId, Orientation, Tree, WorkspaceId};

/// A rectangle in logical points. The origin is the top-left corner and `y` grows downwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width, never negative.
    pub width: i32,
    /// Height, never negative.
    pub height: i32,
}

impl Rect {
    /// A rectangle from its top-left corner and size. A negative size becomes zero.
    #[must_use]
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width: width.max(0),
            height: height.max(0),
        }
    }

    /// The x coordinate just past the right edge.
    #[must_use]
    pub fn right(self) -> i32 {
        self.x.saturating_add(self.width)
    }

    /// The y coordinate just past the bottom edge.
    #[must_use]
    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.height)
    }

    /// Start and length along an orientation.
    #[must_use]
    pub fn span(self, orientation: Orientation) -> (i32, i32) {
        match orientation {
            Orientation::Horizontal => (self.x, self.width),
            Orientation::Vertical => (self.y, self.height),
        }
    }

    /// This rectangle with its start and length along an orientation replaced.
    fn with_span(self, orientation: Orientation, start: i32, length: i32) -> Self {
        match orientation {
            Orientation::Horizontal => Self::new(start, self.y, length, self.height),
            Orientation::Vertical => Self::new(self.x, start, self.width, length),
        }
    }
}

/// The gaps of one monitor, in logical points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MonitorGaps {
    /// Between windows that sit side by side.
    pub inner_horizontal: i32,
    /// Between windows that sit one above the other.
    pub inner_vertical: i32,
    /// Between windows and the left edge of the monitor.
    pub outer_left: i32,
    /// Between windows and the bottom edge of the monitor.
    pub outer_bottom: i32,
    /// Between windows and the top edge of the monitor.
    pub outer_top: i32,
    /// Between windows and the right edge of the monitor.
    pub outer_right: i32,
}

impl MonitorGaps {
    /// The same gap everywhere.
    #[must_use]
    pub fn uniform(size: i32) -> Self {
        Self {
            inner_horizontal: size,
            inner_vertical: size,
            outer_left: size,
            outer_bottom: size,
            outer_top: size,
            outer_right: size,
        }
    }

    /// The gap between neighbours along an orientation, never negative.
    #[must_use]
    pub fn inner(self, orientation: Orientation) -> i32 {
        match orientation {
            Orientation::Horizontal => self.inner_horizontal,
            Orientation::Vertical => self.inner_vertical,
        }
        .max(0)
    }
}

impl Gaps {
    /// The gaps for one monitor. `is_monitor` says whether a description selects that monitor;
    /// for each gap the first matching entry wins, then the default.
    #[must_use]
    pub fn for_monitor(&self, is_monitor: impl Fn(&MonitorPattern) -> bool) -> MonitorGaps {
        let pick = |gap: &crate::config::Gap| {
            let size = gap
                .per_monitor
                .iter()
                .find(|(pattern, _)| is_monitor(pattern))
                .map_or(gap.default, |(_, size)| *size);
            i32::try_from(size).unwrap_or(i32::MAX)
        };
        MonitorGaps {
            inner_horizontal: pick(&self.inner_horizontal),
            inner_vertical: pick(&self.inner_vertical),
            outer_left: pick(&self.outer_left),
            outer_bottom: pick(&self.outer_bottom),
            outer_top: pick(&self.outer_top),
            outer_right: pick(&self.outer_right),
        }
    }
}

/// Everything the layout of one workspace depends on, apart from the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutInput {
    /// The part of the monitor windows may use.
    pub area: Rect,
    /// The gaps of that monitor.
    pub gaps: MonitorGaps,
    /// How far the neighbours peek out in an accordion.
    pub accordion_padding: i32,
    /// A window shown fullscreen: it covers the whole area, without outer gaps.
    pub fullscreen: Option<NodeId>,
}

/// The rectangle of one tiled window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// The window node.
    pub node: NodeId,
    /// Where the window goes.
    pub rect: Rect,
}

/// Lays out the tiled windows of a workspace, in layout order.
///
/// Windows in the non-tiled sets keep the frames they have and are not listed, except a floating
/// window that is `fullscreen`.
#[must_use]
pub fn layout(tree: &Tree, workspace: WorkspaceId, input: &LayoutInput) -> Vec<Placement> {
    let area = input.area;
    let mut placements: Vec<Placement> = tiled_rects(tree, workspace, input)
        .into_iter()
        .filter(|placement| tree.window(placement.node).is_some())
        .collect();
    if let Some(fullscreen) = input.fullscreen
        && tree.window(fullscreen).is_some()
        && tree.workspace_of(fullscreen) == Some(workspace)
    {
        if let Some(placement) = placements.iter_mut().find(|p| p.node == fullscreen) {
            placement.rect = area;
        } else {
            placements.push(Placement {
                node: fullscreen,
                rect: area,
            });
        }
    }
    placements
}

/// The rectangle of every tiled node of a workspace, containers included, parents first.
/// Fullscreen is not applied.
#[must_use]
pub fn tiled_rects(tree: &Tree, workspace: WorkspaceId, input: &LayoutInput) -> Vec<Placement> {
    let Some(root) = tree.root(workspace) else {
        return Vec::new();
    };
    let gaps = input.gaps;
    let area = input.area;
    let (x, width) = inset(area.x, area.width, gaps.outer_left, gaps.outer_right);
    let (y, height) = inset(area.y, area.height, gaps.outer_top, gaps.outer_bottom);
    let inside = Rect::new(x, y, width, height);
    let mut placements = Vec::new();
    // The stack replaces recursion; the budget stops a damaged tree from looping.
    let mut stack = vec![(root, inside)];
    let mut budget = tree.node_limit() + 1;
    while let Some((node, rect)) = stack.pop() {
        if budget == 0 {
            break;
        }
        budget -= 1;
        placements.push(Placement { node, rect });
        let Some((kind, orientation)) = tree.layout(node) else {
            continue;
        };
        let children = tree.children(node);
        let rects = match kind {
            Layout::Tiles => tiles(tree, children, rect, orientation, gaps.inner(orientation)),
            Layout::Accordion => accordion(children.len(), rect, orientation, input),
        };
        stack.extend(children.iter().copied().zip(rects).rev());
    }
    placements
}

/// Splits `rect` along `orientation` by the weights of the children, with `gap` between them.
///
/// Every boundary is rounded from the running total, never from a single size, so the sizes and
/// gaps add up to the container exactly.
fn tiles(
    tree: &Tree,
    children: &[NodeId],
    rect: Rect,
    orientation: Orientation,
    gap: i32,
) -> Vec<Rect> {
    let count = i32::try_from(children.len()).unwrap_or(i32::MAX);
    if count == 0 {
        return Vec::new();
    }
    let (start, length) = rect.span(orientation);
    // When the container is too small for the gaps, the gaps go first.
    let gap = if gap.saturating_mul(count - 1) < length {
        gap
    } else {
        0
    };
    let usable = f64::from(length - gap * (count - 1));
    let mut weights: Vec<f64> = children
        .iter()
        .map(|child| tree.weight(*child).unwrap_or(1.0))
        .collect();
    let total: f64 = weights.iter().sum();
    if !(total.is_finite() && total > 0.0 && weights.iter().all(|w| w.is_finite() && *w > 0.0)) {
        weights.fill(1.0);
    }
    let total: f64 = weights.iter().sum();

    let mut sizes = Vec::with_capacity(children.len());
    let mut running = 0.0;
    let mut used = 0;
    for weight in weights {
        running += weight;
        let boundary = round(usable * running / total);
        sizes.push(boundary - used);
        used = boundary;
    }
    keep_every_child_visible(&mut sizes);

    let mut offset = start;
    sizes
        .into_iter()
        .map(|size| {
            let child = rect.with_span(orientation, offset, size);
            offset = offset.saturating_add(size).saturating_add(gap);
            child
        })
        .collect()
}

/// A very small weight can round to nothing. While there is room, such a child takes one point
/// from the largest child, so no window disappears. The total is unchanged.
fn keep_every_child_visible(sizes: &mut [i32]) {
    for index in 0..sizes.len() {
        if sizes[index] > 0 {
            continue;
        }
        let Some(largest) = (0..sizes.len()).max_by_key(|other| sizes[*other]) else {
            return;
        };
        if sizes[largest] < 2 {
            return;
        }
        sizes[largest] -= 1;
        sizes[index] += 1;
    }
}

/// Gives every child the whole container, pulled in by the padding on each side that has a
/// neighbour, so the neighbours of the window on top stay visible.
fn accordion(count: usize, rect: Rect, orientation: Orientation, input: &LayoutInput) -> Vec<Rect> {
    let (start, length) = rect.span(orientation);
    // Padding may take at most a third of the container on each side.
    let padding = input.accordion_padding.clamp(0, length / 3);
    (0..count)
        .map(|index| {
            let before = if index > 0 { padding } else { 0 };
            let after = if index + 1 < count { padding } else { 0 };
            rect.with_span(orientation, start + before, length - before - after)
        })
        .collect()
}

/// A span pulled in by a gap on each side. When the span is too small for the gaps, the gaps
/// go first, as between tiles.
fn inset(start: i32, length: i32, before: i32, after: i32) -> (i32, i32) {
    let (before, after) = (before.max(0), after.max(0));
    match length
        .checked_sub(before)
        .and_then(|rest| rest.checked_sub(after))
    {
        Some(rest) if rest > 0 => (start.saturating_add(before), rest),
        _ => (start, length.max(0)),
    }
}

/// Rounds to the nearest whole point.
fn round(value: f64) -> i32 {
    let clamped = value
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the value is rounded and clamped to the range of i32"
    )]
    let whole = clamped as i32;
    whole
}
