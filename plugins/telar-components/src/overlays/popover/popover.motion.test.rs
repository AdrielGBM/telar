use std::time::Duration;

use telar::testing::{Drawn, drawn_text, play_motion, settle_motion};
use telar::{
    AvailableSpace, ComponentList, JustifyContent, LayoutStyle, RwSignal, compute_layout,
    new_container, relayout_if_dirty, signal, use_theme_tokens,
};

use crate::test_support::text_body;
use crate::{PopoverProps, popover};

/// A popover whose trigger stands at the top of a window 400 px tall, wide enough for it to open beside its trigger, or at its bottom where `low`, so its panel opens under it or flips over it.
fn mounted(open: RwSignal<bool>, low: bool) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_surface_size(telar::Size::new(800.0, 400.0));
    let item = popover(
        PopoverProps::props()
            .open(open)
            .label("Filters")
            .trigger(text_body("Filters"))
            .children(text_body("Body"))
            .build(),
    )
    .unwrap();
    let justify = match low {
        true => JustifyContent::END,
        false => JustifyContent::START,
    };
    let root = new_container(
        LayoutStyle::new()
            .flex_column()
            .justify_content(justify)
            .width(800.0)
            .height(400.0),
        &[item.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(800.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    ComponentList::new(item)
}

fn body(tree: &ComponentList) -> Option<Drawn> {
    relayout_if_dirty();
    drawn_text(tree, "Body")
}

fn halfway() -> Duration {
    use_theme_tokens().motion_short() / 2
}

fn heard(tree: &ComponentList) -> bool {
    telar::inspect::snapshot(&tree.commands())
        .iter()
        .any(|node| node.role == telar::Role::Dialog)
}

/// Halfway through its entrance the panel is drawn partly faded and a little toward the trigger it opens under, travelling no further than the theme's shift; at rest it is whole where it stands.
#[test]
fn an_opening_popover_emerges_out_of_its_trigger() {
    let open = signal(false);
    let tree = mounted(open, false);
    open.set(true);
    relayout_if_dirty();
    play_motion(halfway());
    let midway = body(&tree).expect("drawn as it enters");
    settle_motion();
    let rest = body(&tree).expect("drawn once in");

    assert!(midway.opacity > 0.0 && midway.opacity < 1.0, "{midway:?}");
    let travel = rest.rect.y - midway.rect.y;
    assert!(
        travel > 0.0 && travel < use_theme_tokens().motion_shift(),
        "nearer the trigger above it, by {travel}"
    );
    assert_eq!(rest.opacity, 1.0);
}

/// A panel flipped over its trigger emerges downward out of it instead.
#[test]
fn a_flipped_popover_emerges_from_the_other_side() {
    let open = signal(false);
    let tree = mounted(open, true);
    open.set(true);
    relayout_if_dirty();
    play_motion(halfway());
    let midway = body(&tree).expect("drawn as it enters");
    settle_motion();
    let rest = body(&tree).expect("drawn once in");
    assert!(
        midway.rect.y > rest.rect.y,
        "nearer the trigger under it: {midway:?} against {rest:?}"
    );
}

/// Closed, the panel stays drawn going back into its trigger, unheard meanwhile, and is gone once its exit has played.
#[test]
fn a_closing_popover_goes_back_into_its_trigger_unheard() {
    let open = signal(false);
    let tree = mounted(open, false);
    open.set(true);
    relayout_if_dirty();
    settle_motion();
    let rest = body(&tree).expect("open");

    open.set(false);
    relayout_if_dirty();
    play_motion(halfway());
    let leaving = body(&tree).expect("still drawn as it leaves");
    assert!(leaving.opacity > 0.0 && leaving.opacity < 1.0);
    assert!(
        leaving.rect.y < rest.rect.y,
        "on its way back into the trigger"
    );
    assert!(!heard(&tree), "a reader no longer hears it");

    settle_motion();
    assert_eq!(body(&tree), None, "gone once its exit has played");
}

/// Under reduced motion the panel is drawn whole the moment it opens and is gone the moment it closes.
#[test]
fn with_reduced_motion_a_popover_comes_and_goes_at_once() {
    telar::set_reduced_motion_override(Some(true));
    let open = signal(false);
    let tree = mounted(open, false);
    open.set(true);
    let opened = body(&tree);
    open.set(false);
    let closed = body(&tree);
    telar::set_reduced_motion_override(None);

    assert_eq!(opened.map(|drawn| drawn.opacity), Some(1.0));
    assert_eq!(closed, None);
}
