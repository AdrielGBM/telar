//! A link on the last line of what a component scrolls keeps its whole underline, which a face may draw past the line's own box.

use telar::testing::{mount, settle_motion};
use telar::{
    Children, ComponentList, Container, DrawCommand, LayoutError, LayoutItem, LayoutStyle, Point,
    Rect, Transform, relayout_if_dirty, signal,
};

use crate::drawer_swipe_test::wheel;
use crate::test_support::{fresh_layout_runtime, tall_body, text_body};
use crate::{
    AttachmentGroupProps, CarouselItemProps, CarouselProps, DialogProps, DrawerProps,
    HoverCardProps, LinkProps, PopoverProps, SidebarProps, attachment_group, carousel,
    carousel_item, dialog, drawer, hover_card, link, popover, sidebar,
};

const LAST: &str = "Read more";

type Build = fn() -> Result<Box<dyn LayoutItem>, LayoutError>;

fn last_link() -> Children {
    Children::one(|| {
        link(
            LinkProps::props()
                .label(LAST)
                .to(crate::test_support::docs())
                .build(),
        )
    })
}

/// Enough lines to scroll, over the link.
fn long_body() -> Children {
    Children::new(|| {
        let mut body = tall_body(60).build()?;
        body.extend(last_link().build()?);
        Ok(body)
    })
}

const SCROLLERS: [(&str, Build); 7] = [
    ("dialog", || {
        dialog(
            DialogProps::props()
                .open(signal(true))
                .title("Notes")
                .children(last_link())
                .build(),
        )
    }),
    ("drawer", || {
        drawer(
            DrawerProps::props()
                .open(signal(true))
                .title("Notes")
                .side(telar::Side::Below)
                .children(last_link())
                .build(),
        )
    }),
    ("popover", || {
        popover(
            PopoverProps::props()
                .open(signal(true))
                .label("Notes")
                .trigger(text_body("Notes"))
                .children(last_link())
                .build(),
        )
    }),
    ("hover_card", || {
        hover_card(
            HoverCardProps::props()
                .label("Notes")
                .held_open(signal(true))
                .trigger(text_body("Notes"))
                .children(last_link())
                .build(),
        )
    }),
    ("sidebar", || {
        sidebar(
            SidebarProps::props()
                .label("Notes")
                .page(text_body("Page"))
                .children(long_body())
                .build(),
        )
    }),
    ("carousel", || {
        carousel(
            CarouselProps::props()
                .label("Notes")
                .children(Children::one(|| {
                    carousel_item(CarouselItemProps::props().children(last_link()).build())
                }))
                .build(),
        )
    }),
    ("attachment_group", || {
        attachment_group(
            AttachmentGroupProps::props()
                .label("Notes")
                .children(last_link())
                .build(),
        )
    }),
];

fn on_a_page(build: Build) -> Container {
    let page = LayoutStyle::new().flex_column().width(800.0).height(600.0);
    build()
        .and_then(|item| Container::new(page, vec![item]))
        .expect("it builds")
}

/// How far under the line of the link its innermost clip still shows what is drawn.
fn shown_under_the_last_line(tree: &ComponentList) -> Option<f32> {
    let bottom =
        |matrix: &Transform, rect: Rect| matrix.apply(Point::new(rect.x, rect.y + rect.height)).y;
    let mut matrices = vec![Transform::IDENTITY];
    let mut clips = vec![f32::INFINITY];
    for command in tree.commands().iter() {
        let matrix = *matrices.last()?;
        match command {
            DrawCommand::PushMatrix { transform } => matrices.push(transform.then(matrix)),
            DrawCommand::PopMatrix => {
                matrices.pop();
            }
            DrawCommand::PushClip { rect, .. } => {
                clips.push(clips.last()?.min(bottom(&matrix, *rect)));
            }
            DrawCommand::PopClip => {
                clips.pop();
            }
            DrawCommand::Text { rect, text, .. } if text.contains(LAST) => {
                return Some(clips.last()? - bottom(&matrix, *rect));
            }
            _ => {}
        }
    }
    None
}

#[test]
fn a_link_that_ends_what_a_component_scrolls_keeps_its_underline() {
    telar::testing::install_test_face();
    let mut cut = Vec::new();
    for (name, build) in SCROLLERS {
        fresh_layout_runtime();
        let mut tree = mount(|| on_a_page(build), 800, 600);
        settle_motion();
        for _ in 0..3 {
            relayout_if_dirty();
            let _ = tree.commands();
        }
        wheel(&mut tree, (60.0, 300.0), 5000.0);
        relayout_if_dirty();
        let under = shown_under_the_last_line(&tree)
            .unwrap_or_else(|| panic!("the link of the {name} is drawn"));
        if under < 1.0 {
            cut.push((name, under));
        }
    }
    assert!(cut.is_empty(), "the clip ends at the line: {cut:?}");
}
