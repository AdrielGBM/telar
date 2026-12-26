use telar::{AccessNode, ComponentList, Role};

pub fn center(node: &AccessNode) -> (f64, f64) {
    (
        f64::from(node.rect.x + node.rect.width / 2.0),
        f64::from(node.rect.y + node.rect.height / 2.0),
    )
}

pub fn has_ancestor_with_role(nodes: &[AccessNode], mut at: Option<usize>, role: Role) -> bool {
    while let Some(index) = at {
        if nodes[index].role == role {
            return true;
        }
        at = nodes[index].parent;
    }
    false
}

/// The link to the section titled `title` in the contents, as a reader finds it.
pub fn section_link<'a>(nodes: &'a [AccessNode], title: &str) -> Option<&'a AccessNode> {
    nodes.iter().find(|node| {
        node.role.link().is_some()
            && node.name == title
            && has_ancestor_with_role(nodes, node.parent, Role::Navigation)
    })
}

/// The center of the section titled `title` in the contents, in window coordinates, read from the access snapshot so a press lands wherever layout puts it.
pub fn section_center(tree: &ComponentList, title: &str) -> (f64, f64) {
    let nodes = telar::inspect::snapshot(&tree.commands());
    let link = section_link(&nodes, title)
        .unwrap_or_else(|| panic!("no section titled {title:?} in the contents"));
    center(link)
}
