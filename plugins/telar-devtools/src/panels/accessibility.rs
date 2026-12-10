//! What the accessibility panel reads off an audit: what the checks found, and what a reader is told, as the tree a reader steps through.

use std::sync::Arc;

use telar::{AccessAudit, AccessNode, AccessSeverity};
use telar_components::TreeNode;

use super::tree_menu::with_any;
use crate::inspect::Inspection;
use crate::strings::{
    self, AUDIT_CLEAN, AUDIT_UNAVAILABLE, ERRORS, FOCUSED, PROBLEMS, READER, UNNAMED, WARNINGS,
};

pub(crate) const VIOLATIONS_ROW: &str = "violations";
pub(crate) const READER_ROW: &str = "reader";

/// What the panel says over its rows: how many errors and warnings the checks found, or that there is no audit to read yet.
pub(crate) fn summary(inspection: Inspection) -> String {
    match inspection.audit.get() {
        None => strings::text(AUDIT_UNAVAILABLE),
        Some(audit) => counts(&audit),
    }
}

/// The panel's rows, or none while there is no audit to read.
pub(crate) fn rows(inspection: Inspection) -> Vec<TreeNode<Arc<str>>> {
    inspection
        .audit
        .get()
        .map(|audit| audit_rows(&audit))
        .unwrap_or_default()
}

fn counts(audit: &AccessAudit) -> String {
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
