use super::*;
use telar::testing::{install_test_face, mount};
use telar::{Delivery, Event, ScrollDelta, rasterize, reset_layout_runtime};

const SURFACE: (u32, u32) = (320, 280);

/// The pixels of what `drawn` shows, once the wheel has turned over it, which moves only what stands in a scroll.
fn pixels(drawn: &Drawn) -> Vec<u8> {
    let picture = {
        let mut tree = mount(
            || (drawn.build)().unwrap_or_else(|error| panic!("{error}\n{}", drawn.source)),
            SURFACE.0,
            SURFACE.1,
        );
        tree.on_event(&Event::Scrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -60.0 },
            x: 195.0,
            y: 110.0,
            delivery: Delivery::Direct,
        });
        telar::relayout_if_dirty();
        let commands = tree.commands().clone();
        rasterize(&commands, SURFACE.0, SURFACE.1, 1.0, Some(Color::WHITE)).expect("a picture")
    };
    reset_layout_runtime();
    picture
}

#[test]
fn every_layout_attribute_a_tag_takes_changes_what_it_draws() {
    install_test_face();
    let idle: Vec<String> = ATTRIBUTES
        .iter()
        .filter(|attribute| {
            let without = pixels(&attribute.without);
            attribute.with.iter().all(|with| pixels(with) == without)
        })
        .map(|attribute| {
            let Attribute { tag, key, with, .. } = attribute;
            format!("`{key}:` on `{tag}`, as in\n{}", with[0].source)
        })
        .collect();
    assert!(
        idle.is_empty(),
        "these are taken and do nothing: say in the registry that the tag has no such part, or make it lay out by it\n{}",
        idle.join("\n")
    );
}
