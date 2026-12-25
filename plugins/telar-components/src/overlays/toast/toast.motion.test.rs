use telar::backend::set_surface_size;
use telar::testing::{Drawn, Scoped, drawn_text, play_motion, settle_motion};
use telar::{ComponentList, Size, relayout_if_dirty, use_theme_tokens};

use crate::{Toast, ToastPlacement, ToasterProps, Toasts, toaster};

/// A toaster stacking its notices at `placement` of an 800 × 600 surface.
fn mounted(placement: ToastPlacement) -> (Scoped<ComponentList>, Toasts) {
    crate::test_support::fresh_layout_runtime();
    telar::set_locale(telar::locale_tag!("en"));
    telar::focus::clear();
    set_surface_size(Size::new(800.0, 600.0));
    let queue = Toasts::new();
    let tree = telar::testing::scoped(|| {
        let item = toaster(
            ToasterProps::props()
                .toasts(queue)
                .placement(placement)
                .build(),
        )
        .unwrap();
        ComponentList::new(item)
    });
    relayout_if_dirty();
    (tree, queue)
}

fn saved(tree: &ComponentList) -> Option<Drawn> {
    for _ in 0..2 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
    drawn_text(tree, "Saved")
}

/// Where a notice posted to a stack at `placement` is drawn halfway through its arrival, and once it is in.
fn arriving(placement: ToastPlacement) -> (Drawn, Drawn) {
    let (tree, queue) = mounted(placement);
    queue.push(Toast::new("Saved").until_dismissed());
    saved(&tree);
    play_motion(use_theme_tokens().motion_medium() / 2);
    let midway = saved(&tree).expect("drawn as it arrives");
    settle_motion();
    (midway, saved(&tree).expect("drawn once in"))
}

/// A notice crosses in from the edge its stack stands against, fading in.
#[test]
fn a_posted_notice_crosses_in_from_its_stack_s_edge() {
    let (midway, rest) = arriving(ToastPlacement::BottomEnd);
    assert!(
        midway.rect.y > rest.rect.y,
        "up from the bottom: {midway:?} against {rest:?}"
    );
    assert!(midway.opacity > 0.0 && midway.opacity < 1.0);
    assert_eq!(rest.opacity, 1.0);

    let (midway, rest) = arriving(ToastPlacement::TopCenter);
    assert!(
        midway.rect.y < rest.rect.y,
        "down from the top: {midway:?} against {rest:?}"
    );
}

/// A notice taken down fades where it stands, unheard meanwhile, and is gone once it has faded.
#[test]
fn a_dismissed_notice_fades_where_it_stands() {
    let (tree, queue) = mounted(ToastPlacement::BottomEnd);
    let id = queue.push(Toast::new("Saved").until_dismissed());
    saved(&tree);
    settle_motion();
    let rest = saved(&tree).expect("posted");

    queue.dismiss(id);
    saved(&tree);
    play_motion(use_theme_tokens().motion_medium() / 2);
    let leaving = saved(&tree).expect("still drawn as it goes");
    assert_eq!(leaving.rect, rest.rect, "where it stood");
    assert!(leaving.opacity > 0.0 && leaving.opacity < 1.0);
    let heard = telar::inspect::snapshot(&tree.commands())
        .iter()
        .any(|node| node.name.contains("Saved"));
    assert!(!heard, "a reader no longer hears it");

    settle_motion();
    assert_eq!(saved(&tree), None, "gone once it has faded");
}
