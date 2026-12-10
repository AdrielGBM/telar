//! What the component inspector reads off what is mounted: the tree it lists, which way its details face, and how it writes the selected component's box.

use std::sync::Arc;

use telar::{Axis, Insets, Rect, RwSignal, Size};
use telar_components::TreeNode;

use super::number;
use super::tree_menu::with_any;
use crate::inspect::{InspectedNode, Inspection};
use crate::strings::{BORDER, DEPTH, GAP, MARGIN, PADDING, POSITION, SIZE};

const DETAILS_MIN_HEIGHT: f32 = 96.0;
const DETAILS_MIN_WIDTH: f32 = 200.0;

/// What one line of the details says of a component.
pub(crate) type Describe = fn(&InspectedNode) -> String;

/// The facts the details list under the selected component's name: the key of each one's label, and what it says.
pub(crate) const FACTS: [(&str, Describe); 7] = [
    (DEPTH, |node| format!("{} · #{}", node.depth, node.id)),
    (POSITION, |node| {
        format!("{}, {}", number(node.rect.x), number(node.rect.y))
    }),
    (SIZE, |node| {
        size(Size::new(node.rect.width, node.rect.height))
    }),
    (PADDING, |node| edges(node.padding)),
    (MARGIN, |node| edges(node.margin)),
    (BORDER, |node| edges(node.border)),
    (GAP, |node| size(node.gap)),
];

/// Beside the tree in a panel wider than it is tall, and under it in one that is not: the details are a short column, so put across a wide panel they leave most of it empty.
pub(crate) fn facing(panel: Rect) -> Axis {
    match panel.width > panel.height {
        true => Axis::Horizontal,
        false => Axis::Vertical,
    }
}

/// The details' size while they face `orientation`, kept apart for each, and the least they may take.
pub(crate) fn details_size(inspection: Inspection, orientation: Axis) -> (RwSignal<f32>, f32) {
    match orientation {
        Axis::Horizontal => (inspection.details_width, DETAILS_MIN_WIDTH),
        Axis::Vertical => (inspection.details_height, DETAILS_MIN_HEIGHT),
    }
}

/// Nests a pre-order walk by depth. Only what the tree shows goes in, so a walk whose rects moved and whose shape did not leaves the rows alone.
pub(crate) fn tree_items(nodes: &[InspectedNode]) -> Vec<TreeNode<Arc<str>>> {
    let mut at = 0;
    let mut roots = Vec::new();
    while at < nodes.len() {
        let depth = nodes[at].depth;
        roots.extend(level(nodes, &mut at, depth));
    }
    roots
}

fn level(nodes: &[InspectedNode], at: &mut usize, depth: usize) -> Vec<TreeNode<Arc<str>>> {
    let mut siblings = Vec::new();
    while let Some(node) = nodes.get(*at).filter(|node| node.depth == depth) {
        *at += 1;
        let children = match nodes.get(*at) {
            Some(next) if next.depth > depth => level(nodes, at, next.depth),
            _ => Vec::new(),
        };
        siblings.push(with_any(
            TreeNode::new(Arc::from(node.id.to_string()), node.name.clone()),
            children,
        ));
    }
    siblings
}

/// What `describe` says of the selected component, or nothing while none is.
pub(crate) fn selected(inspection: Inspection, describe: Describe) -> String {
    inspection
        .selected_node()
        .as_ref()
        .map(describe)
        .unwrap_or_default()
}

/// The selected component's name.
pub(crate) fn name(node: &InspectedNode) -> String {
    node.name.to_string()
}

pub(crate) fn size(size: Size) -> String {
    format!("{} × {}", number(size.width), number(size.height))
}

/// Edges in the order a stylesheet writes them, top, right, bottom, left, collapsed to one value when all four agree.
pub(crate) fn edges(insets: Insets) -> String {
    let Insets {
        top,
        right,
        bottom,
        left,
    } = insets;
    if top == right && right == bottom && bottom == left {
        return number(top);
    }
    [top, right, bottom, left].map(number).join(" ")
}
