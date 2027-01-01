use renderer_core::HeadingLevel;
use std::sync::Arc;

use geometry_core::Rect;
use platform_core::Location;
use renderer_core::{
    Color, Declared, Destination, DrawCommand, Element, ElementId, ImageData, Link, Picture,
    PictureFit, Raster, RectStyle, Role, Semantics, Span, TextStyle,
};

use super::*;
use crate::document::CAUGHT_ATTRIBUTE;

/// The size every page here is written at.
const PAGE_SIZE: Size = Size {
    width: 800.0,
    height: 600.0,
};

fn open(id: u64, semantics: Semantics, layout: &str, rect: Rect) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(Element::new(ElementId(id), semantics, layout, rect)),
    }
}

fn text(content: &str, rect: Rect) -> DrawCommand {
    DrawCommand::Text {
        text: Arc::from(content),
        spans: None,
        rect,
        style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
    }
}

fn page() -> Vec<DrawCommand> {
    vec![
        open(
            7,
            Semantics::of(Role::Main),
            "display:flex;flex-direction:column;",
            Rect::new(0.0, 0.0, 800.0, 600.0),
        ),
        open(
            8,
            Semantics::of(Role::Heading(HeadingLevel::One)),
            "",
            Rect::new(0.0, 0.0, 800.0, 40.0),
        ),
        text("Tom & <Jerry>", Rect::new(0.0, 0.0, 800.0, 40.0)),
        DrawCommand::PopElement,
        open(
            9,
            Semantics::of(Role::Link(Link::to(Destination::Route(
                Location::root().segment("projects"),
            )))),
            "",
            Rect::new(0.0, 40.0, 100.0, 20.0),
        ),
        text("Projects", Rect::new(0.0, 40.0, 100.0, 20.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]
}

#[test]
fn a_button_is_written_as_one_that_submits_no_form() {
    let held = Rect::new(0.0, 0.0, 100.0, 40.0);
    let written = prerender(
        PAGE_SIZE,
        &[
            open(1, Semantics::of(Role::Form), "", held),
            open(2, Semantics::of(Role::Button), "", held),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
    );
    let (form, button) = written.markup.split_once("<button").expect("a button");
    assert!(
        button
            .split_once('>')
            .expect("its tag closes")
            .0
            .contains(" type=\"button\""),
        "{}",
        written.markup
    );
    assert!(!form.contains("type="), "{}", written.markup);
}

#[test]
fn every_box_is_the_element_its_role_is_and_names_the_box_it_stands_for() {
    let written = prerender(PAGE_SIZE, &page(), None);
    assert!(
        written
            .markup
            .starts_with("<main data-telar-id=\"7\" style=\""),
        "{}",
        written.markup
    );
    assert!(
        written
            .markup
            .contains("<h1 data-telar-id=\"8\" style=\"font-size:1rem;"),
        "{}",
        written.markup
    );
    assert!(
        written
            .markup
            .contains("<a data-telar-id=\"9\" href=\"/projects\" tabindex=\"-1\" style="),
        "a link is an `<a href>` before any code runs: {}",
        written.markup
    );
    assert!(
        written.markup.ends_with("</a></main>"),
        "{}",
        written.markup
    );
}

#[test]
fn every_heading_is_the_element_of_its_own_level() {
    for level in HeadingLevel::ALL {
        let written = prerender(
            PAGE_SIZE,
            &[
                open(
                    1,
                    Semantics::of(Role::Heading(level)),
                    "",
                    Rect::new(0.0, 0.0, 800.0, 40.0),
                ),
                text("Title", Rect::new(0.0, 0.0, 800.0, 40.0)),
                DrawCommand::PopElement,
            ],
            None,
        );
        let tag = format!("h{}", level.get());
        assert!(
            written.markup.starts_with(&format!("<{tag} "))
                && written.markup.ends_with(&format!("</{tag}>")),
            "{level:?}: {}",
            written.markup
        );
    }
}

#[test]
fn text_is_escaped_as_text() {
    let written = prerender(PAGE_SIZE, &page(), None);
    assert!(
        written.markup.contains(">Tom &amp; &lt;Jerry&gt;</h1>"),
        "{}",
        written.markup
    );
}

/// A page served before the app runs, or read with scripts off, is opened in a window of any size: what fills the one it was written at fills that one.
#[test]
fn a_layout_root_that_fills_the_surface_fills_the_host() {
    let style = root_style(PAGE_SIZE);
    assert_eq!(
        style,
        "display:flex;flex-direction:column;position:absolute;left:0px;top:0px;width:100%;height:100%;"
    );
}

#[test]
fn a_layout_root_short_of_the_surface_keeps_its_computed_size() {
    let style = root_style(Size::new(800.0, 900.0));
    assert_eq!(
        style,
        "display:flex;flex-direction:column;position:absolute;left:0px;top:0px;width:100%;height:600px;"
    );
}

/// The style of the box [`page`] stands on, 800 by 600, in a page written at `size`.
fn root_style(size: Size) -> String {
    let written = prerender(size, &page(), None);
    written
        .markup
        .split("style=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_default()
        .to_string()
}

#[test]
fn the_host_is_marked_as_the_apps_and_carries_the_surface_color() {
    let written = prerender(PAGE_SIZE, &page(), Some(Color::rgb(0.0, 0.0, 0.0)));
    assert_eq!(
        written.host_attributes,
        vec![
            ("data-telar".to_string(), String::new()),
            (
                "style".to_string(),
                "position:relative;anchor-name:--telar-host;background-color:#000000;color-scheme:dark;".to_string()
            ),
        ]
    );
    assert_eq!(
        written.host_attributes_html(),
        " data-telar=\"\" style=\"position:relative;anchor-name:--telar-host;background-color:#000000;color-scheme:dark;\""
    );
}

#[test]
fn a_transparent_surface_names_no_color() {
    let written = prerender(PAGE_SIZE, &page(), Some(Color::rgba(1.0, 1.0, 1.0, 0.0)));
    assert_eq!(
        written.host_attributes[1].1,
        "position:relative;anchor-name:--telar-host;"
    );
}

#[test]
fn the_primary_scroll_is_the_documents_own_and_grows_with_its_content() {
    let root = Element::new(
        ElementId(3),
        Semantics::of(Role::ScrollArea),
        "",
        Rect::new(0.0, 0.0, 400.0, 300.0),
    )
    .as_primary_scroll(true);
    let commands = [
        DrawCommand::PushElement {
            element: Arc::new(root),
        },
        DrawCommand::PopElement,
        DrawCommand::Rect {
            rect: Rect::new(10.0, 20.0, 30.0, 40.0),
            style: Arc::new(RectStyle::filled(Color::BLACK, 0.0)),
        },
    ];
    let written = prerender(PAGE_SIZE, &commands, None);
    assert_eq!(
        written.host_attributes[1],
        ("data-telar-document-scroll".to_string(), String::new())
    );
    assert!(
        written.host_attributes[2]
            .1
            .contains("height:auto;touch-action:pan-x pan-y;overflow-x:clip;"),
        "{:?}",
        written.host_attributes
    );
    assert!(
        written
            .markup
            .starts_with("<div data-telar-id=\"3\" style=\"min-height:300px;\"></div>"),
        "{}",
        written.markup
    );
    assert!(
        written
            .markup
            .contains("<div style=\"position:fixed;left:10px;top:20px;width:30px;height:40px;"),
        "paint over a scrolling page stays put as it scrolls: {}",
        written.markup
    );
}

fn scroll_area(id: u64, primary: bool, margin: geometry_core::Insets) -> DrawCommand {
    let element = Element::new(
        ElementId(id),
        Semantics::of(Role::ScrollArea),
        "",
        Rect::new(0.0, 0.0, 400.0, 300.0),
    )
    .as_primary_scroll(primary)
    .arriving_within(margin);
    DrawCommand::PushElement {
        element: Arc::new(element),
    }
}

#[test]
fn the_primary_scroll_s_arrival_margin_pads_the_document_scroller_from_the_head() {
    let margin = geometry_core::Insets::new(48.0, 0.0, 40.0, 0.0);
    let written = prerender(
        PAGE_SIZE,
        &[scroll_area(3, true, margin), DrawCommand::PopElement],
        None,
    );
    assert_eq!(
        written.head,
        "<style id=\"telar-arrival\">:root{scroll-padding:48px 0px 40px 0px}</style>"
    );
    assert!(
        !written.markup.contains("scroll-padding"),
        "{}",
        written.markup
    );

    let none = prerender(
        PAGE_SIZE,
        &[
            scroll_area(3, true, geometry_core::Insets::default()),
            DrawCommand::PopElement,
        ],
        None,
    );
    assert_eq!(
        none.head, "",
        "a page with no margin needs nothing in its head"
    );
}

#[test]
fn a_scroll_inside_the_page_takes_its_arrival_margin_as_its_own_scroll_padding() {
    let margin = geometry_core::Insets::new(40.0, 0.0, 0.0, 0.0);
    let written = prerender(
        PAGE_SIZE,
        &[scroll_area(5, false, margin), DrawCommand::PopElement],
        None,
    );
    assert_eq!(written.head, "");
    assert!(
        written.markup.contains("scroll-padding:40px 0px 0px 0px;"),
        "{}",
        written.markup
    );
}

/// The element a box of `id` laid out at `x` across is, inside a scroll's content.
fn snap_item(id: u64, x: f32) -> DrawCommand {
    open(id, Semantics::group(), "", Rect::new(x, 0.0, 120.0, 40.0))
}

/// A scroll across holding a row of three boxes, the first two of which it comes to rest at as `snap` says.
fn snapping_row(always: bool, one_at_a_time: bool) -> Vec<DrawCommand> {
    let element = Element::new(
        ElementId(5),
        Semantics::of(Role::ScrollArea),
        "",
        Rect::new(0.0, 0.0, 300.0, 200.0),
    )
    .snapping(Some(renderer_core::ScrollSnap {
        axis: geometry_core::Axis::Horizontal,
        align: geometry_core::Align::Center,
        always,
        one_at_a_time,
        items: Arc::from([ElementId(7), ElementId(8)]),
    }));
    vec![
        DrawCommand::PushElement {
            element: Arc::new(element),
        },
        open(
            6,
            Semantics::group(),
            "display:flex;",
            Rect::new(0.0, 0.0, 360.0, 40.0),
        ),
        snap_item(7, 0.0),
        DrawCommand::PopElement,
        snap_item(8, 120.0),
        DrawCommand::PopElement,
        snap_item(9, 240.0),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]
}

#[test]
fn a_scroll_that_comes_to_rest_at_its_items_snaps_to_them_in_the_document() {
    let written = prerender(PAGE_SIZE, &snapping_row(true, true), None);
    let markup = &written.markup;
    assert!(markup.contains("scroll-snap-type:x mandatory;"), "{markup}");
    assert_eq!(
        markup.matches("scroll-snap-align:center;").count(),
        2,
        "the two items it rests at, and not the third: {markup}"
    );
    assert_eq!(
        markup.matches("scroll-snap-stop:always;").count(),
        2,
        "a fling stops at each: {markup}"
    );

    let loose = prerender(PAGE_SIZE, &snapping_row(false, false), None).markup;
    assert!(loose.contains("scroll-snap-type:x proximity;"), "{loose}");
    assert!(!loose.contains("scroll-snap-stop"), "{loose}");
}

/// A scroll of 300 by 200 that fades as `fade` says.
fn fading_scroll(fade: renderer_core::EdgeFade) -> Vec<DrawCommand> {
    let element = Element::new(
        ElementId(5),
        Semantics::of(Role::ScrollArea),
        "",
        Rect::new(0.0, 0.0, 300.0, 200.0),
    )
    .fading(Some(fade));
    vec![
        DrawCommand::PushElement {
            element: Arc::new(element),
        },
        DrawCommand::PopElement,
    ]
}

#[test]
fn a_scroll_that_fades_its_edges_masks_its_own_box_in_the_document() {
    let across = prerender(
        PAGE_SIZE,
        &fading_scroll(renderer_core::EdgeFade {
            depth: geometry_core::Insets::new(0.0, 24.0, 0.0, 12.0),
            whole: Arc::from([]),
        }),
        None,
    )
    .markup;
    assert!(
        across.contains(
            "mask-image:linear-gradient(90deg,transparent 0px,#000 12px,#000 276px,transparent 300px);"
        ),
        "a ramp across, as deep as each side says: {across}"
    );
    assert!(across.contains("mask-composite:add;"), "{across}");

    let both = prerender(
        PAGE_SIZE,
        &fading_scroll(renderer_core::EdgeFade {
            depth: geometry_core::Insets::new(24.0, 24.0, 0.0, 0.0),
            whole: Arc::from([(Rect::new(292.0, 40.0, 6.0, 80.0), 0.5)]),
        }),
        None,
    )
    .markup;
    assert!(
        both.contains(
            "mask-image:linear-gradient(rgba(0,0,0,0.5),rgba(0,0,0,0.5)),linear-gradient(90deg,"
        ),
        "the bar's layer first, over the ramps: {both}"
    );
    assert!(
        both.contains("mask-composite:add,intersect,add;"),
        "the ramps crossed, the bar added over them: {both}"
    );
    assert!(
        both.contains("mask-size:6px 80px,100% 100%,100% 100%;"),
        "{both}"
    );
    assert!(both.contains("mask-position:292px 40px,0 0,0 0;"), "{both}");
}

#[test]
fn paint_inside_a_box_is_a_positioned_piece_out_of_the_accessibility_tree() {
    let commands = [
        open(1, Semantics::group(), "", Rect::new(0.0, 0.0, 200.0, 200.0)),
        open(2, Semantics::group(), "", Rect::new(0.0, 0.0, 100.0, 100.0)),
        DrawCommand::Rect {
            rect: Rect::new(5.0, 5.0, 2.0, 10.0),
            style: Arc::new(RectStyle::filled(Color::BLACK, 0.0)),
        },
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ];
    let written = prerender(PAGE_SIZE, &commands, None);
    assert!(
        written.markup.contains(
            "<div data-telar-id=\"2\" style=\"position:relative;\"><div role=\"presentation\" style=\"position:absolute;left:5px;top:5px;width:2px;height:10px;"
        ),
        "the piece is placed against the box it was painted in: {}",
        written.markup
    );
}

#[test]
fn a_linked_span_is_an_anchor_naming_its_box_and_its_run() {
    let commands = [
        open(4, Semantics::group(), "", Rect::new(0.0, 0.0, 200.0, 20.0)),
        DrawCommand::Text {
            text: Arc::from("Read the docs"),
            spans: Some(Arc::from(vec![
                Span::new(9..13, Declared::default())
                    .linking_to(Destination::external("https://example.com").unwrap()),
            ])),
            rect: Rect::new(0.0, 0.0, 200.0, 20.0),
            style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
        },
        DrawCommand::PopElement,
    ];
    let written = prerender(PAGE_SIZE, &commands, None);
    assert!(
        written.markup.contains(
            ">Read the <a href=\"https://example.com\" target=\"_blank\" rel=\"noopener\" data-telar-run-box=\"4\" data-telar-run=\"0\">docs</a></div>"
        ),
        "{}",
        written.markup
    );
}

#[test]
fn a_named_box_that_has_no_element_of_its_own_says_it_is_a_group() {
    let commands = [
        open(
            2,
            Semantics::group().with_label("Card \"one\""),
            "",
            Rect::new(0.0, 0.0, 10.0, 10.0),
        ),
        DrawCommand::PopElement,
    ];
    let written = prerender(PAGE_SIZE, &commands, None);
    assert!(
        written.markup.starts_with(
            "<div data-telar-id=\"2\" role=\"group\" aria-label=\"Card &quot;one&quot;\""
        ),
        "{}",
        written.markup
    );
}

#[test]
fn the_reset_is_the_stylesheet_the_running_app_would_install() {
    let sheet = reset_stylesheet();
    assert!(sheet.starts_with("<style id=\"telar-reset\">[data-telar]{"));
    assert!(sheet.ends_with("</style>"));
}

/// The page as written ahead of time keeps a nested surface's own paint where the surface drew it among its roots, as the running app does.
#[test]
fn a_nested_surfaces_own_paint_is_written_among_its_roots_in_draw_order() {
    let commands = [
        open(1, Semantics::group(), "", Rect::new(0.0, 0.0, 200.0, 100.0)),
        DrawCommand::PushSurface {
            surface: renderer_core::SurfaceKey(std::num::NonZeroU64::new(7).unwrap()),
            links: renderer_core::SurfaceLinks::Out,
        },
        open(1, Semantics::group(), "", Rect::new(0.0, 0.0, 200.0, 100.0)),
        DrawCommand::PopElement,
        DrawCommand::Rect {
            rect: Rect::new(0.0, 0.0, 200.0, 100.0),
            style: Arc::new(RectStyle::filled(Color::BLACK, 0.0)),
        },
        open(
            2,
            Semantics::group(),
            "",
            Rect::new(50.0, 20.0, 100.0, 60.0),
        ),
        DrawCommand::PopElement,
        DrawCommand::PopSurface,
        DrawCommand::PopElement,
    ];
    let markup = prerender(PAGE_SIZE, &commands, None).markup;
    let at = |needle: &str| {
        markup
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} in {markup}"))
    };
    let (page, scrim, dialog) = (
        at("data-telar-id=\"7-1\""),
        at("role=\"presentation\""),
        at("data-telar-id=\"7-2\""),
    );
    assert!(page < scrim && scrim < dialog, "{markup}");
}

#[test]
fn a_control_that_scrolls_is_one_element_that_scrolls_and_takes_the_tab_stop() {
    let tree = Element::new(
        ElementId(8),
        Semantics::of(Role::Tree).focusable(renderer_core::Focusable {
            tab_stop: true,
            consumes: Role::Tree.consumed_keys(),
        }),
        "height:100px;",
        Rect::new(0.0, 0.0, 200.0, 100.0),
    )
    .scrolling();
    let commands = [
        DrawCommand::PushElement {
            element: Arc::new(tree),
        },
        DrawCommand::PushClip {
            rect: Rect::new(0.0, 0.0, 200.0, 100.0),
            radius: renderer_core::BorderRadius::default(),
        },
        DrawCommand::PopClip,
        DrawCommand::PopElement,
    ];
    let written = prerender(PAGE_SIZE, &commands, None);
    let tag = written
        .markup
        .split('>')
        .next()
        .expect("an opening tag")
        .to_string();
    assert!(tag.contains("role=\"tree\""), "{tag}");
    assert!(tag.contains("tabindex=\"0\""), "{tag}");
    assert!(tag.contains("overflow:auto"), "{tag}");
}

#[test]
fn a_document_writes_an_href_only_for_a_uri() {
    let refused = [
        "javascript:alert(document.cookie)",
        "data:text/html,<script>alert(1)</script>",
        "file:///etc/passwd",
        "C:\\x.exe",
    ];
    let mut commands = Vec::new();
    for (id, uri) in refused
        .into_iter()
        .chain(["telar-dom-test://settings"])
        .enumerate()
    {
        let semantics = Semantics::of(Role::Link(Link {
            destination: Destination::external(uri).ok(),
        }));
        commands.push(open(
            id as u64 + 1,
            semantics,
            "",
            Rect::new(0.0, 0.0, 10.0, 10.0),
        ));
        commands.push(DrawCommand::PopElement);
    }
    let written = prerender(PAGE_SIZE, &commands, None);
    for uri in refused {
        let scheme = uri.split_once(':').unwrap().0;
        assert!(
            !written.markup.contains(&format!("href=\"{scheme}:")),
            "{uri}: {}",
            written.markup
        );
    }
    assert!(
        written
            .markup
            .contains("href=\"telar-dom-test://settings\""),
        "{}",
        written.markup
    );
}

/// A box read by its name in place of its words is written with the name as text a reader finds, before its words, which are skipped.
#[test]
fn a_box_read_as_its_name_is_written_with_the_name_before_its_skipped_words() {
    let commands = [
        open(
            2,
            Semantics::group().with_label("3 unread comments"),
            "",
            Rect::new(0.0, 0.0, 10.0, 10.0),
        ),
        text("3", Rect::new(0.0, 0.0, 10.0, 10.0)),
        DrawCommand::PopElement,
    ];
    let written = prerender(PAGE_SIZE, &commands, None);
    assert!(
        written.markup.ends_with(
            "><span data-telar-spoken=\"\">3 unread comments</span><span aria-hidden=\"true\">3</span></div>"
        ),
        "{}",
        written.markup
    );
    assert!(!written.markup.contains("aria-label"), "{}", written.markup);
    assert!(!written.markup.contains("role="), "{}", written.markup);
}

/// Keys shown as a hint are a `<kbd>` that says its name in place, as text a reader reads, and keeps the keys it draws one by one from being read again.
#[test]
fn keyboard_input_is_a_kbd_that_says_its_name_in_place() {
    let rect = Rect::new(0.0, 0.0, 80.0, 20.0);
    let written = prerender(
        PAGE_SIZE,
        &[
            open(
                3,
                Semantics::of(Role::KeyboardInput).with_label("Ctrl+K, then S"),
                "",
                rect,
            ),
            text("Ctrl", rect),
            text("K", rect),
            text("S", rect),
            DrawCommand::PopElement,
        ],
        None,
    );
    let markup = &written.markup;
    assert!(markup.starts_with("<kbd data-telar-id=\"3\""), "{markup}");
    assert!(markup.contains("Ctrl+K, then S"), "{markup}");
    let opening = &markup[..markup.find('>').unwrap_or(markup.len())];
    assert!(!opening.contains("aria-label"), "{markup}");
    assert!(!opening.contains("role="), "{markup}");
}

fn surface_with_links(id: u64, links: renderer_core::SurfaceLinks) -> Vec<DrawCommand> {
    vec![
        DrawCommand::PushSurface {
            surface: renderer_core::SurfaceKey(std::num::NonZeroU64::new(id).unwrap()),
            links,
        },
        open(
            1,
            Semantics::of(Role::Link(Link::to(Destination::Route(
                Location::root().segment("inside"),
            )))),
            "",
            Rect::new(0.0, 0.0, 100.0, 20.0),
        ),
        DrawCommand::PopElement,
        open(2, Semantics::group(), "", Rect::new(0.0, 20.0, 200.0, 20.0)),
        DrawCommand::Text {
            text: Arc::from("Read the docs"),
            spans: Some(Arc::from(vec![
                Span::new(9..13, Declared::default())
                    .linking_to(Destination::external("https://example.com").unwrap()),
            ])),
            rect: Rect::new(0.0, 20.0, 200.0, 20.0),
            style: Arc::new(TextStyle::new(16.0, Color::BLACK)),
        },
        DrawCommand::PopElement,
        DrawCommand::PopSurface,
    ]
}

#[test]
fn the_links_of_a_surface_that_keeps_them_are_marked_and_no_others_are() {
    let mut commands = vec![open(
        10,
        Semantics::group(),
        "",
        Rect::new(0.0, 0.0, 400.0, 200.0),
    )];
    commands.extend(surface_with_links(5, renderer_core::SurfaceLinks::Caught));
    commands.extend(surface_with_links(6, renderer_core::SurfaceLinks::Out));
    commands.push(open(
        11,
        Semantics::of(Role::Link(Link::to(Destination::Route(
            Location::root().segment("window"),
        )))),
        "",
        Rect::new(0.0, 100.0, 100.0, 20.0),
    ));
    commands.push(DrawCommand::PopElement);
    commands.push(DrawCommand::PopElement);
    let markup = prerender(PAGE_SIZE, &commands, None).markup;
    let tag_of = |needle: &str| {
        let at = markup
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} in {markup}"));
        let start = markup[..at].rfind('<').unwrap();
        let end = at + markup[at..].find('>').unwrap();
        markup[start..=end].to_string()
    };
    assert!(tag_of("data-telar-id=\"5-1\"").contains(CAUGHT_ATTRIBUTE));
    assert!(tag_of("data-telar-run-box=\"5-2\"").contains(CAUGHT_ATTRIBUTE));
    assert!(!tag_of("data-telar-id=\"6-1\"").contains(CAUGHT_ATTRIBUTE));
    assert!(!tag_of("data-telar-run-box=\"6-2\"").contains(CAUGHT_ATTRIBUTE));
    assert!(!tag_of("data-telar-id=\"11\"").contains(CAUGHT_ATTRIBUTE));
}

#[test]
fn a_picture_the_browser_fetches_is_sampled_as_it_says() {
    let markup = |raster| {
        let pixel_art = ImageData::linked("dot.png", 8, 8, &[]);
        let picture = Picture {
            source: pixel_art.linked_source().expect("a linked picture").clone(),
            width: 8,
            height: 8,
            fit: PictureFit::Contain,
            raster,
            priority: false,
        };
        let rect = Rect::new(0.0, 0.0, 96.0, 96.0);
        let element = Element::new(ElementId(1), Semantics::drawing(), "", rect).showing(picture);
        let page = [
            DrawCommand::PushElement {
                element: Arc::new(element),
            },
            DrawCommand::PopElement,
        ];
        prerender(PAGE_SIZE, &page, None).markup
    };
    let pixels = markup(Raster::Pixel);
    assert!(pixels.contains("image-rendering:pixelated;"), "{pixels}");
    let smooth = markup(Raster::Smooth);
    assert!(!smooth.contains("image-rendering"), "{smooth}");
}
