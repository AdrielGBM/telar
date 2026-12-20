use telar::memo;

use super::*;

fn tree() -> Vec<TreeNode<Arc<str>>> {
    vec![
        TreeNode::new(Arc::from("page"), "Page").with_children([
            TreeNode::new(Arc::from("form"), "Form")
                .with_children([TreeNode::new(Arc::from("save"), "Save")]),
            TreeNode::new(Arc::from("note"), "Note"),
        ]),
        TreeNode::new(Arc::from("footer"), "Footer")
            .with_children([TreeNode::new(Arc::from("link"), "Link")]),
    ]
}

fn open(expanded: RwSignal<HashSet<Arc<str>>>) -> Vec<String> {
    let mut ids: Vec<String> = expanded.with(|open| open.iter().map(|id| id.to_string()).collect());
    ids.sort();
    ids
}

#[test]
fn a_branch_offers_its_own_commands_before_the_whole_tree_s() {
    let nodes = tree();
    assert_eq!(
        commands(Some(&nodes[0])),
        [
            Some(Command::Expand(Arc::from("page"))),
            Some(Command::Collapse(Arc::from("page"))),
            None,
            Some(Command::ExpandAll),
            Some(Command::CollapseAll)
        ]
    );
    let leaf = &nodes[0].child_nodes()[1];
    assert_eq!(
        commands(Some(leaf)),
        [Some(Command::ExpandAll), Some(Command::CollapseAll)]
    );
    assert_eq!(
        commands(None),
        [Some(Command::ExpandAll), Some(Command::CollapseAll)],
        "the space under the rows"
    );
}

#[test]
fn a_branch_opens_and_shuts_with_everything_under_it_and_the_tree_all_at_once() {
    let items = memo(tree);
    let expanded = signal(HashSet::new());
    let menu = TreeMenu::new(items, expanded);

    menu.run(Command::Expand(Arc::from("page")));
    assert_eq!(open(expanded), ["form", "page"]);

    menu.run(Command::ExpandAll);
    assert_eq!(open(expanded), ["footer", "form", "page"]);

    menu.run(Command::Collapse(Arc::from("page")));
    assert_eq!(open(expanded), ["footer"], "the other branch stays open");

    menu.run(Command::CollapseAll);
    assert!(open(expanded).is_empty());

    menu.run(Command::Expand(Arc::from("form")));
    assert_eq!(open(expanded), ["form"], "a branch found under another");

    menu.run(Command::Expand(Arc::from("gone")));
    assert_eq!(
        open(expanded),
        ["form"],
        "a branch the tree no longer holds opens nothing"
    );
}
