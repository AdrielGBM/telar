use std::collections::HashSet;

use telar::testing::{center, drawn_text, play_motion, settle_motion};
use telar::{DrawCommand, NamedKey, Point, Rect, Transform, use_theme_tokens};

use super::*;

fn play_share(share: u32) {
    play_motion(use_theme_tokens().motion_medium() / share);
}

/// Lays the tree out until what the last frame moved has settled.
fn look(tree: &Mounted) {
    for _ in 0..4 {
        relayout_if_dirty();
        let _ = tree.tree.commands();
    }
}

/// How far down the row a reader calls `name` stands.
fn top(tree: &Mounted, name: &str) -> f32 {
    look(tree);
    tree.row(name).rect.y
}

/// How tall a part of the label `label` is drawn: what is left uncut by every clip around it, as much as a resting row shows of its label when whole, to a hundredth of a pixel.
fn shown(tree: &Mounted, label: &str) -> f32 {
    look(tree);
    let mut matrices = vec![Transform::IDENTITY];
    let mut clips: Vec<Rect> = Vec::new();
    let place = |matrix: &Transform, rect: &Rect| {
        let from = matrix.apply(Point::new(rect.x, rect.y));
        let to = matrix.apply(Point::new(rect.x + rect.width, rect.y + rect.height));
        Rect::new(from.x, from.y, to.x - from.x, to.y - from.y)
    };
    for command in tree.tree.commands().iter() {
        let matrix = *matrices.last().expect("a matrix");
        match command {
            DrawCommand::PushMatrix { transform } => matrices.push(transform.then(matrix)),
            DrawCommand::PopMatrix => {
                matrices.pop();
            }
            DrawCommand::PushClip { rect, .. } => clips.push(place(&matrix, rect)),
            DrawCommand::PopClip => {
                clips.pop();
            }
            DrawCommand::Text { text, rect, .. } if &**text == label => {
                let whole = place(&matrix, rect);
                let seen = clips
                    .iter()
                    .try_fold(whole, |seen, clip| seen.intersect(*clip));
                return seen.map_or(0.0, |seen| (seen.height * 100.0).round() / 100.0);
            }
            _ => {}
        }
    }
    0.0
}

/// The catalog, shut, with the keyboard on "Inputs", which holds two rows.
fn on_inputs() -> Mounted {
    let mut tree = Mounted::focused(catalog(), |props| props);
    tree.key(NamedKey::Home);
    tree
}

/// Opening a branch, its rows take no room and show nothing at first, then open their height, the rows below moving down partway before they settle under them.
#[test]
fn opening_a_branch_grows_its_rows_from_nothing_moving_the_rows_below_along() {
    let mut tree = on_inputs();
    let shut = top(&tree, "Layout");

    tree.key(NamedKey::ArrowRight);
    assert_eq!(top(&tree, "Layout"), shut, "its rows take no room yet");
    assert_eq!(shown(&tree, "Button"), 0.0, "and show nothing");
    assert!(tree.names().contains(&"Button".to_string()));

    play_share(2);
    let opening = top(&tree, "Layout");
    assert!(shown(&tree, "Button") > 0.0, "its first row shows partway");
    settle_motion();
    let opened = top(&tree, "Layout");

    assert_eq!(opened, shut + 2.0 * row_height());
    assert!(
        opening > shut && opening < opened,
        "partway down: {opening} between {shut} and {opened}"
    );
    assert_eq!(shown(&tree, "Checkbox"), shown(&tree, "Layout"));
}

/// Shutting a branch, its rows stay drawn, out of a reader's and the pointer's reach, while their height closes and the rows below move up partway, and are gone once it has shut.
#[test]
fn shutting_a_branch_moves_the_rows_below_up_along_as_its_rows_go_out_of_reach() {
    let mut tree = on_inputs();
    tree.key(NamedKey::ArrowRight);
    settle_motion();
    let opened = top(&tree, "Layout");

    tree.key(NamedKey::ArrowLeft);
    assert_eq!(top(&tree, "Layout"), opened, "nothing moves at once");
    assert!(!tree.names().contains(&"Button".to_string()), "unheard");
    assert_eq!(
        shown(&tree, "Button"),
        shown(&tree, "Layout"),
        "but still drawn whole"
    );
    let (x, y) = center(drawn_text(&tree.tree, "Button").expect("drawn").rect);
    tree.send(press(x, y));
    tree.send(release(x, y));
    assert_ne!(
        tree.selected().as_deref(),
        Some("button"),
        "and not pressed"
    );

    play_share(2);
    let shutting = top(&tree, "Layout");
    settle_motion();
    let shut = top(&tree, "Layout");

    assert_eq!(shut, opened - 2.0 * row_height());
    assert!(
        shutting < opened && shutting > shut,
        "partway up: {shutting} between {opened} and {shut}"
    );
    assert_eq!(shown(&tree, "Button"), 0.0, "gone once it has shut");
}

/// A branch shut while it is still opening turns back from where it got to, with no jump.
#[test]
fn a_branch_shut_while_it_opens_turns_back_from_where_it_got_to() {
    let mut tree = on_inputs();
    let shut = top(&tree, "Layout");
    tree.key(NamedKey::ArrowRight);
    play_share(4);
    let opening = top(&tree, "Layout");
    assert!(opening > shut);

    tree.key(NamedKey::ArrowLeft);
    let turned = top(&tree, "Layout");
    assert!(
        (turned - opening).abs() < 0.5,
        "it turns back where it stood: {turned}, from {opening}"
    );
    play_share(8);
    let back = top(&tree, "Layout");
    assert!(back < opening && back > shut, "partway back: {back}");
    settle_motion();
    assert_eq!(top(&tree, "Layout"), shut);
}

/// The keyboard walks into a branch and type-ahead finds its rows while it is still opening.
#[test]
fn the_keyboard_walks_an_opening_branch_without_waiting_for_it() {
    let mut tree = on_inputs();
    let shut = top(&tree, "Layout");
    tree.key(NamedKey::ArrowRight);
    tree.key(NamedKey::ArrowRight);
    assert_eq!(pointed(&tree).as_deref(), Some("Button"));
    tree.type_char('c');
    assert_eq!(pointed(&tree).as_deref(), Some("Checkbox"));
    tree.key(NamedKey::Enter);
    assert_eq!(tree.selected().as_deref(), Some("checkbox"));
    assert!(
        top(&tree, "Layout") < shut + 2.0 * row_height(),
        "all while the branch is still opening"
    );
}

/// Opening and shutting a branch in a tree scrolled partway leaves the scroll where it was: the branch and the rows above it hold still.
#[test]
fn the_scroll_holds_while_a_branch_opens_and_shuts() {
    let items: Vec<Node> = (0..40)
        .map(|n| {
            node(format!("n{n}"), format!("Node {n}")).with_children([
                node(format!("n{n}/a"), format!("Leaf {n}a")),
                node(format!("n{n}/b"), format!("Leaf {n}b")),
            ])
        })
        .collect();
    let mut tree = Mounted::new(items, 400.0);
    tree.wheel(-10.0 * row_height());
    let (branch, above) = (top(&tree, "Node 15"), top(&tree, "Node 14"));

    tree.expanded.set(set(&["n15"]));
    play_share(2);
    assert_eq!(top(&tree, "Node 15"), branch);
    settle_motion();
    assert_eq!(top(&tree, "Node 16"), branch + 3.0 * row_height());
    tree.expanded.set(HashSet::new());
    play_share(2);
    assert_eq!(top(&tree, "Node 15"), branch);
    settle_motion();
    assert_eq!(
        (top(&tree, "Node 14"), top(&tree, "Node 15")),
        (above, branch)
    );
}

/// Under reduced motion a branch opens and shuts at once.
#[test]
fn with_reduced_motion_a_branch_opens_and_shuts_at_once() {
    telar::set_reduced_motion_override(Some(true));
    let mut tree = on_inputs();
    let shut = top(&tree, "Layout");
    tree.key(NamedKey::ArrowRight);
    let whole = shown(&tree, "Layout");
    let opened = (top(&tree, "Layout"), shown(&tree, "Checkbox"));
    tree.key(NamedKey::ArrowLeft);
    let closed = (top(&tree, "Layout"), shown(&tree, "Checkbox"));
    telar::set_reduced_motion_override(None);
    assert_eq!(opened, (shut + 2.0 * row_height(), whole));
    assert_eq!(closed, (shut, 0.0));
}

/// Opening a branch of more rows than the view shows, and shutting it again, happen at once: a motion over more than a screenful would fill the view in a fraction of its time.
#[test]
fn a_branch_taller_than_the_view_opens_and_shuts_at_once() {
    let items = vec![
        node("big", "Big")
            .with_children((0..40).map(|n| node(format!("big/{n}"), format!("Leaf {n}")))),
        node("after", "After"),
    ];
    let tree = Mounted::new(items, 400.0);
    let whole = shown(&tree, "Big");
    tree.expanded.set(set(&["big"]));
    assert_eq!(shown(&tree, "Leaf 0"), whole);
    assert_eq!(shown(&tree, "Leaf 3"), whole);
    tree.expanded.set(HashSet::new());
    assert_eq!(shown(&tree, "Leaf 0"), 0.0);
    assert_eq!(top(&tree, "After"), top(&tree, "Big") + row_height());
}

/// The children a branch loads the first time it opens open in as they arrive, moving the rows below along.
#[test]
fn children_loaded_as_a_branch_opens_open_in_as_they_arrive() {
    let mut loading = loading();
    let before = top(&loading.tree, "About");
    loading.tree.key(NamedKey::ArrowRight);
    loading.come_back();
    assert_eq!(top(&loading.tree, "About"), before, "they take no room yet");
    assert_eq!(shown(&loading.tree, "A"), 0.0);

    play_share(2);
    let arriving = top(&loading.tree, "About");
    settle_motion();
    let arrived = top(&loading.tree, "About");
    assert_eq!(arrived, before + 2.0 * row_height());
    assert!(
        arriving > before && arriving < arrived,
        "partway down: {arriving}"
    );
}
