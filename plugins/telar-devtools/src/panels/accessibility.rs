//! The accessibility panel: what the checks found, and what a reader is told, as the tree a reader steps through.

use std::sync::Arc;
use telar::{
    AccessAudit, AccessNode, AccessSeverity, AlignItems, Container, LayoutError, LayoutItem,
    LayoutStyle, Reactive, Text, box_item, children, memo,
};

use telar_components::{Selection, TreeNode, TreeViewProps, tree_view};

use super::count_mounted;
use super::tree_menu::{TreeMenu, with_any};
use crate::inspect::Inspection;
use crate::strings::{
    self, ACCESSIBILITY, AUDIT_CLEAN, AUDIT_UNAVAILABLE, ERRORS, FOCUSED, PROBLEMS, READER,
    UNNAMED, WARNINGS,
};
use crate::workbench::{WORKBENCH_GRID, workbench_fill, workbench_muted};

pub(crate) const VIOLATIONS_ROW: &str = "violations";
pub(crate) const READER_ROW: &str = "reader";

/// What the accessibility checks found in what `inspection` reads, over everything a reader is told about it, in reading order. Choosing a row marks where it is.
///
/// While one is mounted the inspection reads the audit; with none, nothing pays for it.
pub fn accessibility_panel(inspection: Inspection) -> Result<Box<dyn LayoutItem>, LayoutError> {
    count_mounted(inspection.auditing);
    let summary = Text::declaring(
        move || match inspection.audit.get() {
            None => strings::text(AUDIT_UNAVAILABLE),
            Some(audit) => summary(&audit),
        },
        LayoutStyle::new(),
        workbench_muted,
    )?;
    let header = Container::new(
        LayoutStyle::row()
            .flex_shrink(0.0)
            .align_items(AlignItems::CENTER)
            .padding_horizontal(WORKBENCH_GRID * 1.5)
            .padding_vertical(WORKBENCH_GRID / 2.0),
        children![summary],
    )?;
    let items = memo(move || {
        inspection
            .audit
            .get()
            .map(|audit| audit_rows(&audit))
            .unwrap_or_default()
    });
    let menu = TreeMenu::new(items, inspection.access_expanded);
    let tree = move || {
        tree_view(
            TreeViewProps::props()
                .items(items)
                .selection(Selection::One(inspection.access_selected))
                .expanded(inspection.access_expanded)
                .on_context(menu.on_context())
                .label(Reactive::of(|| strings::text(ACCESSIBILITY)))
                .build(),
        )
    };
    Ok(box_item(Container::new(
        workbench_fill(),
        vec![box_item(header), menu.around(tree)?],
    )?))
}

fn summary(audit: &AccessAudit) -> String {
    let count = |severity| {
        audit
            .violations
            .iter()
            .filter(|violation| violation.severity == severity)
            .count()
    };
    let (errors, warnings) = (count(AccessSeverity::Error), count(AccessSeverity::Warning));
    if errors + warnings == 0 {
        return strings::text(AUDIT_CLEAN);
    }
    format!(
        "{} · {}",
        strings::text_with(ERRORS, &errors.to_string()),
        strings::text_with(WARNINGS, &warnings.to_string())
    )
}

/// The panel's rows: the violations under one branch and the reader's nodes under another, nested as the reader nests them, each named by its place, which [`chosen_rect`] reads back.
pub(crate) fn audit_rows(audit: &AccessAudit) -> Vec<TreeNode<Arc<str>>> {
    let violations = audit
        .violations
        .iter()
        .enumerate()
        .map(|(index, violation)| {
            TreeNode::new(Arc::from(violation_row(index)), violation.message.clone()).with_detail(
                format!("{} · {}", violation.severity.as_str(), violation.rule.id()),
            )
        });
    let nodes = reader_rows(&audit.nodes);
    vec![
        with_any(
            TreeNode::new(Arc::from(VIOLATIONS_ROW), strings::text(PROBLEMS))
                .with_detail(audit.violations.len().to_string()),
            violations.collect(),
        ),
        with_any(
            TreeNode::new(Arc::from(READER_ROW), strings::text(READER))
                .with_detail(audit.nodes.len().to_string()),
            nodes,
        ),
    ]
}

/// The reader's nodes as the tree a reader steps through, each row under the row of the node it sits in.
fn reader_rows(nodes: &[AccessNode]) -> Vec<TreeNode<Arc<str>>> {
    let mut held: Vec<Vec<TreeNode<Arc<str>>>> = nodes.iter().map(|_| Vec::new()).collect();
    let mut top = Vec::new();
    for (index, node) in nodes.iter().enumerate().rev() {
        let mut inside = std::mem::take(&mut held[index]);
        inside.reverse();
        let row = with_any(
            TreeNode::new(Arc::from(node_row(index)), name_of(node)).with_detail(detail_of(node)),
            inside,
        );
        match node.parent.filter(|&parent| parent < index) {
            Some(parent) => held[parent].push(row),
            None => top.push(row),
        }
    }
    top.reverse();
    top
}

fn violation_row(index: usize) -> String {
    format!("{VIOLATIONS_ROW}/{index}")
}

fn node_row(index: usize) -> String {
    format!("{READER_ROW}/{index}")
}

fn name_of(node: &AccessNode) -> String {
    match node.name.trim() {
        "" => strings::text(UNNAMED),
        name => name.to_owned(),
    }
}

fn detail_of(node: &AccessNode) -> String {
    let mut detail = node.role.as_str().to_owned();
    if node.focused {
        detail.push_str(" · ");
        detail.push_str(&strings::text(FOCUSED));
    }
    detail
}

/// Where the row `chosen` stands for, in the audit's coordinates: the violation's rect, or the node's.
pub(crate) fn chosen_rect(audit: &AccessAudit, chosen: &str) -> Option<telar::Rect> {
    let (branch, index) = chosen.split_once('/')?;
    let index: usize = index.parse().ok()?;
    match branch {
        VIOLATIONS_ROW => audit.violations.get(index)?.rect,
        READER_ROW => audit.nodes.get(index).map(|node| node.rect),
        _ => None,
    }
}
