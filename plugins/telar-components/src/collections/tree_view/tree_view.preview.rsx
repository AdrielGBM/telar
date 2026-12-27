[logic]
use std::collections::HashSet;
use std::rc::Rc;

use crate::previews::sample::expect_names;
use crate::shared::{IconContentProps, icon_content};
use telar::preview::{Play, PlayResult, Query, by_role};
use telar::{ConsumedKeys, DragSession, Key, NamedKey, Role, RowAlign, Toggled};

/// The layers of the file open in the editor, a frame's groups holding what is drawn in them.
fn layers() -> Vec<TreeNode<&'static str>> {
    vec![
        TreeNode::new("frame-1", "Frame 1").with_children([
            TreeNode::new("header", "Header").with_children([
                TreeNode::new("logo", "Logo").with_detail("Locked"),
                TreeNode::new("navigation", "Navigation"),
            ]),
            TreeNode::new("hero", "Hero image"),
            TreeNode::new("title", "Title").with_detail("Hidden"),
        ]),
        TreeNode::new("frame-2", "Frame 2").with_children([
            TreeNode::new("card", "Card").with_children([TreeNode::new("price", "Price")])
        ]),
        TreeNode::new("background", "Background"),
    ]
}

/// What the button beside the tree goes to its layers with.
fn going() -> RowsHandle<&'static str> {
    RowsHandle::new()
}

/// The layers whose names run longer than a row is wide.
fn long_layers() -> Vec<TreeNode<&'static str>> {
    vec![
        TreeNode::new("landing", "Landing page, desktop width").with_children([
            TreeNode::new(
                "hero",
                "Hero image, cropped to the frame and masked by a rounded rectangle",
            ),
            TreeNode::new("headline", "Headline").with_detail("Text"),
            TreeNode::new(
                "signup",
                "Sign-up form with its email field, its button and the note under them",
            ),
        ]),
        TreeNode::new("footer", "Footer")
            .with_children([TreeNode::new("legal", "Legal notice")]),
    ]
}

/// The open set holding `ids`.
fn open(ids: &[&'static str]) -> RwSignal<HashSet<&'static str>> {
    signal(ids.iter().copied().collect())
}

/// The file's assets: its own components, and two libraries fetched the first time they are opened.
fn assets() -> Vec<TreeNode<&'static str>> {
    vec![
        TreeNode::new("local", "Local components").with_children([
            TreeNode::new("button", "Button"),
            TreeNode::new("card", "Card"),
        ]),
        TreeNode::new("team", "Team library").unloaded(),
        TreeNode::new("archive", "Archived library").unloaded(),
    ]
}

/// What a library holds, fetched as a server answers: the team's, or no answer for the archive, which is offline.
fn library(id: &str) -> Result<Vec<TreeNode<&'static str>>, String> {
    match id {
        "team" => Ok(vec![
            TreeNode::new("colors", "Colors").with_detail("12"),
            TreeNode::new("type", "Text styles").with_detail("6"),
            TreeNode::new("icons", "Icons").with_detail("48"),
        ]),
        _ => Err(String::from("The archive is offline.")),
    }
}

/// Fetches a library the first time it opens, and puts what came back into `items`.
fn libraries(items: RwSignal<Vec<TreeNode<&'static str>>>) -> TreeLoader<&'static str> {
    TreeLoader::new(
        |node: &TreeNode<&'static str>| {
            let id = node.id;
            async move { library(id) }
        },
        move |id, fetched: Result<Vec<TreeNode<&'static str>>, String>| {
            if let Ok(children) = fetched {
                items.update(|items| *items = TreeNode::fill(items, &id, children));
            }
        },
    )
}

/// What the editor names a layer by: a group that holds others, or a shape drawn in one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Layer {
    Group(&'static str),
    Shape(&'static str),
}

fn arranged() -> Vec<TreeNode<Layer>> {
    let shape = |name| TreeNode::new(Layer::Shape(name), name);
    vec![
        TreeNode::new(Layer::Group("Header"), "Header")
            .with_children([shape("Logo"), shape("Title")]),
        TreeNode::new(Layer::Group("Footer"), "Footer").with_children([]),
        shape("Background"),
    ]
}

/// `nodes` with the node `id` taken out of wherever it is, and that node.
fn take_out(
    nodes: &[TreeNode<Layer>],
    id: Layer,
) -> (Vec<TreeNode<Layer>>, Option<TreeNode<Layer>>) {
    let mut taken = None;
    let kept = nodes
        .iter()
        .filter_map(|node| {
            if node.id == id {
                taken = Some(node.clone());
                return None;
            }
            let mut node = node.clone();
            if let TreeChildren::Loaded(children) = &node.children {
                let (children, found) = take_out(children, id);
                taken = taken.take().or(found);
                node.children = TreeChildren::Loaded(children.into());
            }
            Some(node)
        })
        .collect();
    (kept, taken)
}

/// `nodes` with `moving` put where `target` says, among the nodes under `under` (`None` for the top level).
fn put(
    nodes: Vec<TreeNode<Layer>>,
    under: Option<Layer>,
    moving: &TreeNode<Layer>,
    target: &TreeTarget<Layer>,
) -> Vec<TreeNode<Layer>> {
    let lands_here = match target {
        TreeTarget::Inside(into) => under == Some(*into),
        TreeTarget::Between { parent, .. } => under == *parent,
    };
    let mut nodes: Vec<TreeNode<Layer>> = nodes
        .into_iter()
        .map(|mut node| {
            if let TreeChildren::Loaded(children) = &node.children {
                node.children = TreeChildren::Loaded(
                    put(children.to_vec(), Some(node.id), moving, target).into(),
                );
            }
            node
        })
        .collect();
    if lands_here {
        let at = match target {
            TreeTarget::Between {
                before: Some(before),
                ..
            } => nodes.iter().position(|node| node.id == *before),
            _ => None,
        };
        nodes.insert(at.unwrap_or(nodes.len()), moving.clone());
    }
    nodes
}

/// Rows carried between their siblings and shapes dropped into groups, each move written into `layers`.
fn rearranging(layers: RwSignal<Vec<TreeNode<Layer>>>) -> TreeDrag<Layer> {
    let session = DragSession::<Layer>::new();
    TreeDrag::new(
        &session,
        |node: &TreeNode<Layer>| Some(node.id),
        |carried: &Layer, target: &TreeTarget<Layer>| {
            matches!(
                (carried, target),
                (_, TreeTarget::Between { .. }) | (_, TreeTarget::Inside(Layer::Group(_)))
            )
        },
        move |carried: Layer, target| {
            layers.update(|nodes| {
                let (kept, taken) = take_out(nodes, carried);
                if let Some(moving) = taken {
                    *nodes = put(kept, None, &moving, &target);
                }
            })
        },
    )
}

/// Delete takes the layer the keyboard is on out of `layers`.
fn deleting(layers: RwSignal<Vec<TreeNode<Layer>>>) -> Handler<fn(TreeKey<Layer>) -> bool> {
    Handler::from(move |asked: TreeKey<Layer>| {
        let (Key::Named(NamedKey::Delete), Some(node)) = (asked.key, asked.node) else {
            return false;
        };
        let id = node.id;
        layers.update(|nodes| *nodes = take_out(nodes, id).0);
        true
    })
}

/// Carries the row `from` finds onto the row `to` finds, `down` of the way down it.
fn drag_row(canvas: &mut Play, from: Query, to: Query, down: f32) -> PlayResult {
    let start = canvas.find(&from)?.rect;
    let end = canvas.find(&to)?.rect;
    let dy = end.y + end.height * down - (start.y + start.height / 2.0);
    canvas.drag(from, 0.0, dy)
}

[previews "Collections/Tree view" layout:centered props:(TreeViewProps<&'static str>)]
A hierarchy of rows given as data, walked from the keyboard and opened and shut a branch at a time, with only the rows on screen built. A row draws its indent, a faint guide under each open branch above it, a chevron on a branch, a checkbox while the tree is handed a checked set, then its label and its detail, or what a `row` template builds of its node. It chooses one row or, bound to a selection of many, several, with Ctrl or Command, Shift and Shift with the arrows, and Enter or a double press activates the row. A branch can fetch its children the first time it opens, a spinner standing in its chevron meanwhile. A reader hears each row by its label, told its detail as a description, selected, open and checked or not. With no nodes, the tree says so.

[preview "Default" tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
tree_view items:(layers()) selection:(signal(Some("logo"))) expanded:(open(&["frame-1", "header"])) label:"Tree view" size:regular select_branches:true wrap:false on_activate:(|_| {}) on_change:(|_| {}) on_expanded_change:(|_| {}) width:260 height:300

[play]
let logo = by_role(Role::TreeItem).named("Logo");
let title = by_role(Role::TreeItem).named("Title");
let frame_2 = by_role(Role::TreeItem).named("Frame 2");
let background = by_role(Role::TreeItem).named("Background");
let (expand, collapse) = canvas.line_arrows();
canvas.expect(by_role(Role::Tree).named("Tree view"))?;
canvas.expect_toggled(logo.clone(), true)?;
canvas.expect_described(logo.clone(), "Locked")?;
canvas.expect_expanded(by_role(Role::TreeItem).named("Header"), true)?;
canvas.click(title.clone())?;
canvas.expect_toggled(title.clone(), true)?;
canvas.expect_toggled(logo, false)?;
canvas.expect_action("on_change", 1)?;
canvas.expect_action("on_activate", 0)?;
canvas.double_click(title.clone())?;
canvas.expect_action("on_activate", 1)?;
canvas.expect_action("on_change", 1)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(frame_2.clone())?;
canvas.press(Key::Named(expand))?;
canvas.expect_expanded(frame_2.clone(), true)?;
canvas.expect_action("on_expanded_change", 1)?;
canvas.expect(by_role(Role::TreeItem).named("Card"))?;
canvas.press(Key::Named(collapse))?;
canvas.expect_expanded(frame_2, false)?;
canvas.expect_action("on_expanded_change", 2)?;
canvas.expect_absent(by_role(Role::TreeItem).named("Card"))?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.expect_cursor(by_role(Role::TreeItem).named("Frame 1"))?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.expect_cursor(background.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_toggled(background, true)?;
canvas.expect_toggled(title, false)?;
canvas.expect_action("on_activate", 2)?;
canvas.expect_action("on_change", 2)?;
canvas.expect_accessible()?;

[preview "Multiple selection" matrix:themes]
tree_view items:(layers()) selection:(signal(vec!["logo"])) expanded:(open(&["frame-1", "header"])) label:"Layers" width:260 height:300

[play]
let row = |name| by_role(Role::TreeItem).named(name);
canvas.expect(by_role(Role::Tree).named("Layers"))?;
canvas.click(row("Hero image"))?;
canvas.expect_toggled(row("Hero image"), true)?;
canvas.expect_toggled(row("Logo"), false)?;
canvas.press_with(Key::Char('a'), "Mod")?;
canvas.expect_toggled(row("Frame 2"), true)?;
canvas.press_with(Key::Char('a'), "Mod")?;
canvas.expect_toggled(row("Hero image"), false)?;
canvas.click(row("Hero image"))?;
canvas.click_with(row("Title"), "Mod")?;
canvas.expect_toggled(row("Hero image"), true)?;
canvas.expect_toggled(row("Title"), true)?;
canvas.click_with(row("Navigation"), "Shift")?;
canvas.expect_toggled(row("Navigation"), true)?;
canvas.expect_toggled(row("Hero image"), true)?;
canvas.expect_toggled(row("Logo"), false)?;
canvas.press_with(Key::Named(NamedKey::ArrowUp), "Shift")?;
canvas.expect_toggled(row("Logo"), true)?;
canvas.expect_toggled(row("Title"), true)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(row("Navigation"), false)?;
canvas.expect_toggled(row("Logo"), true)?;
canvas.expect_toggled(row("Header"), false)?;
canvas.expect_accessible()?;

[preview "Checkboxes" matrix:themes]
tree_view items:(layers()) checked:(signal(HashSet::from(["logo"]))) on_checked_change:(|_| {}) expanded:(open(&["frame-1", "header"])) label:"Export" width:260 height:300

[play]
let row = |name| by_role(Role::TreeItem).named(name);
canvas.expect_checked(row("Logo"), true)?;
canvas.expect_checked(row("Navigation"), false)?;
canvas.expect_checked(row("Header"), Toggled::Mixed)?;
canvas.expect_checked(row("Frame 1"), Toggled::Mixed)?;
canvas.expect_checked(row("Background"), false)?;
canvas.click(row("Navigation"))?;
canvas.expect_checked(row("Navigation"), false)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_checked(row("Navigation"), true)?;
canvas.expect_checked(row("Header"), true)?;
canvas.expect_checked(row("Frame 1"), Toggled::Mixed)?;
canvas.expect_action("on_checked_change", 1)?;
canvas.press(Key::Named(NamedKey::Home))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_checked(row("Frame 1"), true)?;
canvas.expect_checked(row("Hero image"), true)?;
canvas.expect_checked(row("Title"), true)?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_checked(row("Frame 1"), false)?;
canvas.expect_checked(row("Logo"), false)?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(row("Logo"))?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_checked(row("Logo"), true)?;
canvas.expect_checked(row("Header"), Toggled::Mixed)?;
canvas.expect_checked(row("Frame 1"), Toggled::Mixed)?;
canvas.expect_action("on_checked_change", 4)?;
canvas.expect_accessible()?;

[preview "Loaded on open" args(items:signal(assets())) matrix:themes]
tree_view items:items load:(libraries(items)) label:"Assets" width:260 height:300

[play]
let (onward, _) = canvas.line_arrows();
let team = by_role(Role::TreeItem).named("Team library");
let archive = by_role(Role::TreeItem).named("Archived library");
canvas.click(archive.clone())?;
canvas.press(Key::Named(onward.clone()))?;
canvas.expect_expanded(archive.clone(), true)?;
canvas.expect_busy(archive.clone(), true)?;
canvas.finish_tasks()?;
canvas.expect_busy(archive.clone(), false)?;
canvas.expect_expanded(archive, false)?;
canvas.click(team.clone())?;
canvas.press(Key::Named(onward.clone()))?;
canvas.expect_expanded(team.clone(), true)?;
canvas.expect_busy(team.clone(), true)?;
canvas.expect_absent(by_role(Role::TreeItem).named("Colors"))?;
canvas.finish_tasks()?;
canvas.expect_busy(team.clone(), false)?;
canvas.expect_expanded(team, true)?;
canvas.expect(by_role(Role::TreeItem).named("Colors"))?;
canvas.expect_described(by_role(Role::TreeItem).named("Icons"), "48")?;
canvas.expect_accessible()?;

[preview "Go to a node" args(layer:going()) matrix:themes]
col gap:8 align:start
    button label:"Show the logo" size:small variant:outline on_press:(move |_| layer.go_to(&"logo", RowAlign::Center, 0.0))
    tree_view items:(layers()) handle:layer label:"Layers" width:260 height:120

[play]
let logo = by_role(Role::TreeItem).named("Logo");
let show = by_role(Role::Button).named("Show the logo");
canvas.expect_absent(logo.clone())?;
canvas.click(show.clone())?;
canvas.expect(logo.clone())?;
canvas.expect_expanded(by_role(Role::TreeItem).named("Header"), true)?;
canvas.expect_toggled(logo, false)?;
canvas.expect_focused(show)?;
canvas.expect_accessible()?;

[preview "Row template" matrix:themes]
tree_view items:(layers()) selection:(signal(Some("logo"))) expanded:(open(&["frame-1", "header"])) label:"Layers" width:260 height:300
    row slot:"row" with:node gap:6 grow:1 min_width:0 align:center
        if node.is_branch()
            icon_content icon:"lucide:layout-grid"
        else
            icon_content icon:"lucide:square"
        text "{node.label}" grow:1
        if let Some(kind) = node.detail.clone()
            tag label:(kind.to_string()) size:small

[play]
let logo = by_role(Role::TreeItem).named("Logo");
canvas.expect_toggled(logo.clone(), true)?;
canvas.expect_described(logo.clone(), "Locked")?;
canvas.expect_described(by_role(Role::TreeItem).named("Title"), "Hidden")?;
canvas.click(by_role(Role::TreeItem).named("Hero image"))?;
canvas.expect_toggled(by_role(Role::TreeItem).named("Hero image"), true)?;
canvas.expect_toggled(logo, false)?;
canvas.expect_accessible()?;

[preview "With an action" matrix:themes]
tree_view items:(layers()) expanded:(open(&["frame-1"])) label:"Layers" on_change:(|_| {}) width:280 height:300
    button slot:"action" with:node label:(format!("Delete {}", node.label)) icon:"lucide:trash" variant:ghost tone:ink size:small on_press:(move |_| actions.log("delete", Vec::new()))

[play]
let (onward, back) = canvas.line_arrows();
let layer = |name| by_role(Role::TreeRow).named(name);
let node = |name| by_role(Role::GridCell).named(name);
let delete = |name| by_role(Role::Button).named(name);
let layers = by_role(Role::TreeGrid).named("Layers");
canvas.tab()?;
canvas.expect_focused(layers.clone())?;
canvas.expect_cursor(node("Frame 1"))?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_cursor(node("Header"))?;
canvas.press(Key::Named(onward.clone()))?;
canvas.expect_expanded(layer("Header"), true)?;
canvas.expect_cursor(node("Header"))?;
canvas.press(Key::Named(onward.clone()))?;
canvas.expect_cursor(delete("Delete Header"))?;
canvas.expect_text("Delete Header")?;
canvas.expect_inside(delete("Delete Header"), node("Delete Header"))?;
canvas.expect_inside(node("Delete Header"), layer("Header"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("delete", 1)?;
canvas.press(Key::Named(back.clone()))?;
canvas.expect_cursor(node("Header"))?;
canvas.press(Key::Named(back.clone()))?;
canvas.expect_expanded(layer("Header"), false)?;
canvas.expect_focused(layers)?;
canvas.click(delete("Delete Hero image"))?;
canvas.expect_action("delete", 2)?;
canvas.expect_toggled(layer("Hero image"), false)?;
canvas.expect_action("on_change", 0)?;
canvas.expect_accessible()?;

[preview "Wrapped labels" matrix:themes]
tree_view items:(long_layers()) expanded:(open(&["landing"])) label:"Layers" wrap:true width:260 height:320

[play]
let (onward, _) = canvas.line_arrows();
let signup = by_role(Role::TreeItem)
    .named("Sign-up form with its email field, its button and the note under them");
canvas.click(signup.clone())?;
canvas.expect_toggled(signup.clone(), true)?;
canvas.expect_described(by_role(Role::TreeItem).named("Headline"), "Text")?;
canvas.press(Key::Named(NamedKey::End))?;
canvas.press(Key::Named(onward))?;
canvas.expect_expanded(by_role(Role::TreeItem).named("Footer"), true)?;
canvas.expect(by_role(Role::TreeItem).named("Legal notice"))?;
canvas.expect_toggled(signup, true)?;
canvas.expect_accessible()?;

[preview "Drag" args(layers:signal(arranged())) props:(TreeViewProps<Layer>) matrix:themes]
tree_view items:layers expanded:(signal(HashSet::from([Layer::Group("Header")]))) drag:(rearranging(layers)) on_key:(deleting(layers)) consumes_keys:(ConsumedKeys::DELETE) label:"Layers" width:260 height:300

[play]
let (onward, back) = canvas.line_arrows();
let row = |name| by_role(Role::TreeItem).named(name);
drag_row(canvas, row("Background"), row("Footer"), 0.5)?;
drag_row(canvas, row("Title"), row("Logo"), 0.1)?;
canvas.click(row("Logo"))?;
canvas.press(Key::Named(NamedKey::Delete))?;
canvas.click(row("Footer"))?;
canvas.press(Key::Named(onward.clone()))?;
canvas.expect_expanded(row("Footer"), true)?;
drag_row(canvas, row("Footer"), row("Header"), 0.5)?;
canvas.click(row("Header"))?;
canvas.press(Key::Named(back))?;
canvas.expect_absent(row("Footer"))?;
canvas.press(Key::Named(onward.clone()))?;
canvas.expect_expanded(row("Header"), true)?;
canvas.click(row("Footer"))?;
canvas.press(Key::Named(onward.clone()))?;
expect_names(
    canvas,
    &by_role(Role::TreeItem),
    &["Header", "Title", "Footer", "Background"],
)?;
canvas.expect_accessible()?;

[preview "Empty" matrix:themes]
tree_view items:(Vec::<TreeNode<&'static str>>::new()) label:"Layers" width:260 height:300
    empty_state slot:"empty" title:"No layers yet"

[play]
canvas.expect(by_role(Role::Tree).named("Layers"))?;
canvas.expect_text("No layers yet")?;
canvas.expect_absent(by_role(Role::TreeItem))?;
canvas.expect_accessible()?;
