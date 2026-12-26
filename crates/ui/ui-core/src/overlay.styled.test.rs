use layout_core::AvailableSpace;
use reactive_core::signal;

use super::*;
use crate::context::{compute_layout, relayout_if_dirty, set_surface_size, use_absolute_rect};
use crate::{Container, OwnedBuild};

const SURFACE: f32 = 400.0;

#[derive(Clone, Copy, Debug)]
enum Kind {
    Modal,
    ClickThrough,
    DismissableModal,
    DismissableModeless,
}

fn overlay(
    kind: Kind,
    style: LayoutStyle,
    content: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
) -> Overlay {
    match kind {
        Kind::Modal => Overlay::new(style, content),
        Kind::ClickThrough => Overlay::click_through(style, content),
        Kind::DismissableModal => Overlay::dismissable(
            style,
            |_: crate::CloseRequest| {},
            Modality::Modal,
            PressAway::DismissesOnRelease,
            content,
        ),
        Kind::DismissableModeless => Overlay::dismissable(
            style,
            |_: crate::CloseRequest| {},
            Modality::Modeless,
            PressAway::Holds,
            content,
        ),
    }
    .expect("the overlay builds")
}

/// Where the top of a panel held by a `kind` overlay padded off the surface's top by state is, as the state reads 16 and then 48: a sheet keeping clear of a notch it learns of only once it shows.
fn panel_tops(kind: Kind) -> (f32, f32) {
    set_surface_size(Size::new(SURFACE, SURFACE));
    let inset = signal(16.0f32);
    let ((page, panel), build) = OwnedBuild::run(|| {
        let panel = Container::new(LayoutStyle::new().width(100.0).height(40.0), Vec::new())
            .expect("the panel builds");
        let panel_node = panel.layout_node();
        let overlay = overlay(kind, LayoutStyle::new().pad_top(inset.peek()), || {
            Ok(vec![Box::new(panel) as Box<dyn LayoutItem>])
        })
        .styled_by(move || LayoutStyle::new().pad_top(inset.get()));
        let page = Container::new(
            LayoutStyle::new().width(SURFACE).height(SURFACE),
            vec![Box::new(overlay)],
        )
        .expect("the page builds");
        (page, panel_node)
    });
    compute_layout(
        page.layout_node(),
        AvailableSpace::Definite(SURFACE),
        AvailableSpace::Definite(SURFACE),
    )
    .unwrap();
    relayout_if_dirty();
    let top = || use_absolute_rect(panel).expect("the panel is laid out").y;
    let before = top();
    inset.set(48.0);
    relayout_if_dirty();
    let after = top();
    drop(page);
    drop(build);
    (before, after)
}

#[test]
fn an_overlay_s_own_layout_follows_the_state_it_reads() {
    for kind in [
        Kind::Modal,
        Kind::ClickThrough,
        Kind::DismissableModal,
        Kind::DismissableModeless,
    ] {
        assert_eq!(panel_tops(kind), (16.0, 48.0), "{kind:?}");
    }
}
