use std::cell::RefCell;
use std::rc::Rc;

use geometry_core::{BorderRadius, Color};
use layout_core::{AvailableSpace, LayoutStyle};
use reactive_core::{dispose_owner, owner_scope};
use renderer_core::{DrawCommand, RectStyle, ShapeStyle};
use ui_tree::ComponentList;

use super::*;
use crate::container::Container;
use crate::context::{compute_layout, live_node_count, reset_layout_runtime};
use crate::layout_item::{Clip, ClippedItem, box_item};
use crate::rect::Rectangle;
use crate::styled_container::StyledContainer;

#[derive(Clone)]
struct Menu(&'static str);

impl Provided for Menu {
    type Kind = AsContext;
}

/// A child records what it could see of its parent while it was being built.
fn spy(seen: Rc<RefCell<Vec<Option<&'static str>>>>) -> Children {
    Children::new(move || {
        seen.borrow_mut().push(use_context::<Menu>().map(|m| m.0));
        Ok(vec![box_item(Container::new(LayoutStyle::new(), vec![])?)])
    })
}

/// The inversion the whole type exists for. A child is an argument, so it is normally constructed before its parent — build it from a recipe instead and the parent gets to exist first.
#[test]
fn a_child_built_from_the_recipe_can_see_the_parent_making_it() {
    reset_layout_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let children = spy(seen.clone());

    let built = children.build_with(Menu("edit")).unwrap();
    assert_eq!(*seen.borrow(), vec![Some("edit")]);
    assert_eq!(built.len(), 1, "and it is still a child, not just a reader");
}

/// A piece used on its own gets `None` rather than a panic: the mistake was made in markup, and a component that dies on it reports it as a crash in Rust nobody wrote.
#[test]
fn a_child_outside_any_parent_sees_nothing() {
    reset_layout_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    spy(seen.clone()).build().unwrap();
    assert_eq!(*seen.borrow(), vec![None]);
}

/// A recipe goes with the owner it was made under, as whatever it captured does.
#[test]
#[should_panic(expected = "children built after its owner was disposed")]
fn children_built_once_the_owner_they_go_with_is_gone_panic() {
    reset_layout_runtime();
    let scope = owner_scope();
    let children = spy(Rc::default());
    dispose_owner(scope.id());
    drop(scope);
    let _ = children.build();
}

#[test]
#[should_panic(expected = "built after its owner was disposed")]
fn a_template_built_once_the_owner_it_goes_with_is_gone_panics() {
    reset_layout_runtime();
    let scope = owner_scope();
    let template = Template::new(|_: u32| Ok(Vec::new()));
    dispose_owner(scope.id());
    drop(scope);
    let _ = template.build(1);
}

#[test]
fn a_kept_template_is_built_after_the_owner_it_went_with_is_gone() {
    reset_layout_runtime();
    let scope = owner_scope();
    let template = Template::one(|width: f32| {
        Ok(box_item(Container::new(
            LayoutStyle::new().width(width),
            vec![],
        )?))
    });
    let kept = template.keep();
    dispose_owner(scope.id());
    drop(scope);
    assert_eq!(kept.build(10.0).unwrap().len(), 1);
}

#[test]
fn kept_children_are_built_after_the_owner_they_went_with_is_gone() {
    reset_layout_runtime();
    let scope = owner_scope();
    let children = Children::one(|| Ok(box_item(Container::new(LayoutStyle::new(), vec![])?)));
    let kept = children.keep();
    dispose_owner(scope.id());
    drop(scope);
    assert_eq!(kept.build().unwrap().len(), 1);
}

/// The context closes with the build. A widget made afterwards is not inside that menu, and must not find it lying around.
#[test]
fn the_context_does_not_outlive_the_build_that_opened_it() {
    reset_layout_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let children = spy(seen.clone());
    children.build_with(Menu("edit")).unwrap();
    assert_eq!(use_context::<Menu>().map(|m| m.0), None);
}

/// Nesting is what a submenu is, and the inner one has to win inside itself without disturbing the outer.
#[test]
fn a_nested_parent_shadows_the_one_it_sits_in() {
    reset_layout_runtime();
    let inner_seen = Rc::new(RefCell::new(Vec::new()));
    let inner = spy(inner_seen.clone());
    let outer_seen = Rc::new(RefCell::new(Vec::new()));
    let outer = {
        let outer_seen = outer_seen.clone();
        Children::new(move || {
            outer_seen
                .borrow_mut()
                .push(use_context::<Menu>().map(|m| m.0));
            inner.build_with(Menu("submenu"))?;
            outer_seen
                .borrow_mut()
                .push(use_context::<Menu>().map(|m| m.0));
            Ok(Vec::new())
        })
    };

    outer.build_with(Menu("edit")).unwrap();
    assert_eq!(*inner_seen.borrow(), vec![Some("submenu")]);
    assert_eq!(*outer_seen.borrow(), vec![Some("edit"), Some("edit")]);
}

/// The reason the recipe is `Fn` and not `FnOnce`: a dropdown throws its rows away and remakes them every time the panel opens, so children that could only be built once would come back empty on the second open.
#[test]
fn the_recipe_can_be_run_more_than_once() {
    reset_layout_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let children = spy(seen.clone());

    for _ in 0..3 {
        assert_eq!(children.build_with(Menu("edit")).unwrap().len(), 1);
    }
    assert_eq!(seen.borrow().len(), 3, "a fresh set of rows each time");
}

/// Children built where they are placed see what the owner around the placement provides, which is what a `theme:` or a context on the node holding a `children` placeholder relies on.
#[test]
fn children_see_what_is_provided_where_they_are_placed() {
    reset_layout_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let children = spy(seen.clone());
    let placement = Children::new(move || children.build());
    placement.build_with(Menu("placed")).unwrap();
    children.build().unwrap();
    assert_eq!(*seen.borrow(), vec![Some("placed"), None]);
}

const RED: Color = Color::rgba(1.0, 0.0, 0.0, 1.0);

#[derive(Clone)]
struct Shade(Color);

impl Provided for Shade {
    type Kind = AsContext;
}

/// The context is read when the children draw, long after the build that provided it returned, not only while they were being made.
#[test]
fn a_context_stays_in_force_when_its_children_draw() {
    reset_layout_runtime();
    let children = Children::new(|| {
        let swatch = Rectangle::new(LayoutStyle::new().width(10.0).height(10.0), || {
            RectStyle::default().with_fill(use_context::<Shade>().map_or(Color::BLACK, |s| s.0))
        })?;
        Ok(vec![box_item(swatch)])
    });
    let row = Container::new(
        LayoutStyle::new().width(100.0).height(20.0),
        children.build_with(Shade(RED)).unwrap(),
    )
    .unwrap();
    compute_layout(
        row.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();
    let tree = ComponentList::new(row);
    let fills: Vec<Color> = tree
        .commands()
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Rect { style, .. } => style.fill.as_ref().map(|p| p.solid_color()),
            _ => None,
        })
        .collect();
    assert_eq!(fills, vec![RED]);
}

/// A component whose caller handed it no children holds the default recipe, which builds nothing.
#[test]
fn the_default_children_build_nothing() {
    reset_layout_runtime();
    let before = live_node_count();
    assert!(Children::default().build().unwrap().is_empty());
    assert!(
        Children::default()
            .build_with(Menu("edit"))
            .unwrap()
            .is_empty()
    );
    assert_eq!(live_node_count(), before);
}

/// A recipe for one item builds exactly one item, and again on every build.
#[test]
fn one_builds_a_single_item_each_time_it_is_asked() {
    reset_layout_runtime();
    let children = Children::one(|| Ok(box_item(Container::new(LayoutStyle::new(), vec![])?)));
    assert_eq!(children.build().unwrap().len(), 1);
    assert_eq!(children.build().unwrap().len(), 1);
}

/// What a call handed is told apart from what it did not, without building either: a recipe that builds nothing was still handed.
#[test]
fn children_handed_are_told_apart_from_none() {
    assert!(!Children::default().is_handed());
    assert!(Children::new(|| Ok(Vec::new())).is_handed());
    assert!(Children::default().build().unwrap().is_empty());
}

/// A clip around a child cuts along the corner the child paints, which it resolves from the context its owner provided.
#[test]
fn a_clip_around_a_child_in_context_cuts_along_the_corner_it_paints_there() {
    reset_layout_runtime();
    let children = Children::one(|| {
        Ok(box_item(StyledContainer::new(
            LayoutStyle::new().width(40.0).height(20.0),
            |_| {
                let corner = use_context::<Menu>().map_or(0.0, |menu| menu.0.len() as f32);
                RectStyle::default().with_radius(BorderRadius::all(corner))
            },
            vec![],
        )?))
    });
    let mounted = children.build_with(Menu("edit")).unwrap().remove(0);
    let clipped = ClippedItem::new(mounted, Clip::both());
    compute_layout(
        clipped.layout_node(),
        AvailableSpace::Definite(40.0),
        AvailableSpace::Definite(20.0),
    )
    .unwrap();

    let tree = ComponentList::new(clipped);
    let cut = tree.commands().iter().find_map(|command| match command {
        DrawCommand::PushClip { radius, .. } => Some(*radius),
        _ => None,
    });
    assert_eq!(cut, Some(BorderRadius::all(4.0)));
}

#[derive(Clone)]
struct Toolbar(&'static str);

impl Provided for Toolbar {
    type Kind = AsMembership;
}

#[derive(Clone)]
struct Joined(&'static str);

impl Provided for Joined {
    type Kind = AsMembership;
}

#[test]
fn a_membership_reaches_what_its_group_builds_and_a_nested_group_shadows_only_its_own_type() {
    reset_layout_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let inner = {
        let seen = seen.clone();
        Children::new(move || {
            seen.borrow_mut().push((
                use_membership::<Toolbar>().map(|m| m.0),
                use_membership::<Joined>().map(|m| m.0),
            ));
            Ok(vec![box_item(Container::new(LayoutStyle::new(), vec![])?)])
        })
    };
    let joined = Children::new(move || inner.build_with_membership(Joined("pair")));
    let toolbar = Children::new(move || {
        let mut built = joined.build()?;
        built.extend(joined.build_with_membership(Toolbar("inner"))?);
        Ok(built)
    });

    toolbar.build_with_membership(Toolbar("outer")).unwrap();

    assert_eq!(
        *seen.borrow(),
        vec![(Some("outer"), Some("pair")), (Some("inner"), Some("pair"))]
    );
    assert_eq!(
        use_membership::<Toolbar>().map(|m| m.0),
        None,
        "and closes with the build"
    );
}

/// What a member holds in a slot of its own leaves the group it joined, while every other membership and context still reaches it.
#[test]
fn a_recipe_without_a_membership_leaves_only_that_group() {
    reset_layout_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let slot = {
        let seen = seen.clone();
        Children::new(move || {
            seen.borrow_mut().push((
                use_membership::<Toolbar>().map(|m| m.0),
                use_membership::<Joined>().map(|m| m.0),
                use_context::<Menu>().map(|m| m.0),
            ));
            Ok(vec![box_item(Container::new(LayoutStyle::new(), vec![])?)])
        })
    };
    let held = slot.without_membership::<Toolbar>();
    assert!(held.is_handed());
    assert!(
        !Children::default()
            .without_membership::<Toolbar>()
            .is_handed()
    );
    let joined = Children::new(move || held.build_with_membership(Joined("pair")));
    let member = Children::new(move || joined.build_with(Menu("edit")));

    member.build_with_membership(Toolbar("bar")).unwrap();
    member.build().unwrap();

    assert_eq!(
        *seen.borrow(),
        vec![
            (None, Some("pair"), Some("edit")),
            (None, Some("pair"), Some("edit")),
        ]
    );
}

/// A template is built once for each value it is handed, each build seeing its own value and the context in force where it runs.
#[test]
fn a_template_builds_what_it_makes_of_each_value_it_is_handed() {
    reset_layout_runtime();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let template = {
        let seen = seen.clone();
        Template::one(move |title: &'static str| {
            seen.borrow_mut()
                .push((title, use_context::<Menu>().map(|m| m.0)));
            Ok(box_item(Container::new(LayoutStyle::new(), vec![])?))
        })
    };
    assert!(template.is_handed());
    assert_eq!(template.build("Logo").unwrap().len(), 1);
    assert_eq!(
        template.build_with("Header", Menu("layers")).unwrap().len(),
        1
    );
    assert_eq!(
        *seen.borrow(),
        vec![("Logo", None), ("Header", Some("layers"))]
    );
}

/// A template the call never handed builds nothing, and says so before it is asked to.
#[test]
fn a_template_not_handed_builds_nothing() {
    reset_layout_runtime();
    let template = Template::<&'static str>::default();
    assert!(!template.is_handed());
    assert!(template.build("Logo").unwrap().is_empty());
}
