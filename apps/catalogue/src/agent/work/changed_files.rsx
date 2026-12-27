[logic]
use std::collections::HashSet;

use super::samples::{CHANGED, Change, changed};

pub struct Props {}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Action {
    Open,
    CopyPath,
}

/// The lines added and removed, a sign and a number each, which keep their order in a page read right to left.
fn counts_left_to_right(counts: &str) -> String {
    format!("\u{2066}{counts}\u{2069}")
}

let expanded = signal(HashSet::from(["src"]));
let shown = signal(None::<&'static str>);
let asked = signal(None::<&'static str>);
let open = signal(false);
let nodes = move || {
    let files = CHANGED.iter().map(|file| {
        let name = file.path.rsplit('/').next().unwrap_or(file.path);
        TreeNode::new(file.path, name).with_detail(counts_left_to_right(file.counts))
    });
    vec![TreeNode::new("src", "src").with_children(files)]
};
let show = move |path: &'static str| {
    if changed(path).is_some() {
        shown.set(Some(path));
        open.set(true);
    }
};
let act = move |action: Action| {
    let Some(path) = asked.peek() else {
        return;
    };
    match action {
        Action::Open => show(path),
        Action::CopyPath => set_clipboard_text(path),
    }
};
let change = |path: &str| changed(path).map(|file| file.change);
let marks = |path: &str| {
    let file = changed(path);
    let lines = file.iter().flat_map(|file| {
        let added = file.added.iter().map(|line| (*line, LineMark::Added));
        added.chain(file.removed.iter().map(|line| (*line, LineMark::Removed)))
    });
    lines.collect::<Vec<_>>()
};
let code = |path: &str| changed(path).map_or("", |file| file.code);

[view]
col min_width:0
    context_menu on_activate:act size:small
        tree_view slot:"target" label:t!("files.label") items:(nodes()) expanded:expanded size:small on_activate:show
                on_context:(move |node: TreeNode<&'static str>| asked.set(Some(node.id)))
            row slot:"row" with:node gap:6 grow:1 min_width:0 align:center
                match change(node.id)
                    Some(Change::Added)
                        icon name:"lucide:file-plus" icon_size:14 color:$theme.success a11y_label:t!("files.added")
                    Some(Change::Edited)
                        icon name:"lucide:file-pen" icon_size:14 color:$theme.info a11y_label:t!("files.edited")
                    Some(Change::Removed)
                        icon name:"lucide:file-x" icon_size:14 color:$theme.error a11y_label:t!("files.removed")
                    None
                        icon name:"lucide:folder" icon_size:14 color:$theme.muted a11y:hidden
                text "{node.label}" grow:1 min_width:0 max_lines:1 ellipsis
                if let Some(counts) = node.detail.clone()
                    text "{counts}" color:$theme.muted font_size:12
        item key:Action::Open label:t!("files.open") disabled:($asked.and_then(changed).is_none())
        item key:Action::CopyPath label:t!("files.copy_path")
    drawer open:open title:($shown.unwrap_or_default().to_owned()) side:Side::End size:large
        if let Some(path) = $shown
            code_view label:t!("files.diff") code:(code(&$path)) language:CodeLanguage::Rust line_marks:(marks(&$path))
