use geometry_core::Transform;
use renderer_core::HeadingLevel;
use std::num::NonZeroU32;
use std::sync::Arc;

use geometry_core::Rect;
use renderer_core::{Color, DrawCommand, Element, ElementId, Semantics, TextStyle};

use super::*;

struct Fixed;

impl Surface for Fixed {
    fn size(&mut self) -> Option<Size> {
        None
    }

    fn hold_document_scroll(&mut self, _id: ElementId) {}

    fn fixed_origin(&mut self) -> Option<(f32, f32)> {
        None
    }

    fn host_origin(&mut self) -> (f32, f32) {
        (0.0, 0.0)
    }

    fn viewport(&mut self) -> Option<Size> {
        None
    }

    fn image_href(&mut self, _data: &ImageData) -> Option<Rc<str>> {
        None
    }

    fn baseline(&mut self, style: &TextStyle) -> f32 {
        style.font_size
    }

    fn root_font_size(&mut self) -> f32 {
        DEFAULT_ROOT_FONT_SIZE
    }

    fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
        text.chars().count() as f32 * style.font_size
    }
}

fn open(id: u64, semantics: Semantics) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(Element::new(
            ElementId(id),
            semantics,
            "",
            Rect::new(0.0, 0.0, 50.0, 20.0),
        )),
    }
}

fn text(content: &str) -> DrawCommand {
    DrawCommand::Text {
        text: Arc::from(content),
        spans: None,
        rect: Rect::new(0.0, 0.0, 50.0, 20.0),
        style: Arc::new(TextStyle::new(14.0, Color::BLACK)),
    }
}

fn only_box(frame: &Frame) -> &BoxNode {
    match frame.children.as_slice() {
        [Node::Box(node)] => node,
        _ => panic!("one box at the top"),
    }
}

#[test]
fn a_single_run_of_text_is_the_elements_own_text() {
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            text("Hello"),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert!(matches!(&node.content, Content::Text { text, runs: None, .. } if text == "Hello"));
    assert!(node.style.contains("font-size:0.875rem;"), "{}", node.style);
}

#[test]
fn a_line_drawn_inside_its_box_is_set_in_from_the_edges_it_was_drawn_away_from() {
    let line = DrawCommand::Text {
        text: Arc::from("Workshop"),
        spans: None,
        rect: Rect::new(0.0, 11.0, 50.0, 17.0),
        style: Arc::new(TextStyle::new(14.0, Color::BLACK)),
    };
    let stretched = DrawCommand::PushElement {
        element: Arc::new(Element::new(
            ElementId(1),
            Semantics::group(),
            "padding:4px;",
            Rect::new(12.0, 0.0, 50.0, 40.0),
        )),
    };
    let frame = describe_frame(
        &[stretched, line, DrawCommand::PopElement],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert!(matches!(&node.content, Content::Text { text, .. } if text == "Workshop"));
    assert!(
        node.style.ends_with("padding:11px 0px 12px 0px;"),
        "the line's own rect is the content box, over whatever padding layout asked for: {}",
        node.style
    );

    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            text("Hello"),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    assert!(
        !only_box(&frame).style.contains("padding"),
        "a line that fills its box needs no padding: {}",
        only_box(&frame).style
    );
}

#[test]
fn two_runs_of_text_are_pieces_placed_inside_their_box() {
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            text("one"),
            text("two"),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    let Content::Children { children, pieces } = &node.content else {
        panic!("the box holds pieces");
    };
    assert!(children.is_empty());
    assert_eq!(pieces.len(), 2);
    assert!(pieces[0].style.starts_with("position:absolute;"));
    assert!(
        node.style.contains("position:absolute;"),
        "a layout root is positioned already: {}",
        node.style
    );
    assert!(!node.style.contains("position:relative;"));
}

#[test]
fn boxes_keep_the_order_they_were_drawn_in() {
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            open(2, Semantics::group()),
            DrawCommand::PopElement,
            open(3, Semantics::group()),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let ids: Vec<u64> = children(only_box(&frame))
        .iter()
        .map(|node| node.key.id)
        .collect();
    assert_eq!(ids, [2, 3]);
}

#[test]
fn a_box_inside_a_drawing_is_part_of_its_picture() {
    let frame = describe_frame(
        &[
            open(1, Semantics::drawing().with_label("chart")),
            open(2, Semantics::group()),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert_eq!(node.tag, "svg");
    assert_eq!(node.described.role, Some("img"));
    assert!(matches!(&node.content, Content::Drawing(markup) if markup.contains("<g transform")));
}

#[test]
fn every_attribute_is_named_in_the_order_it_is_written() {
    let described = Described {
        role: Some("group"),
        label: Some("Card".to_string()),
        ..Described::default()
    };
    let names: Vec<&str> = described
        .attributes(BoxKey::from(5))
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        names,
        [
            "role",
            "type",
            "aria-label",
            "aria-labelledby",
            "aria-description",
            "href",
            "target",
            "rel",
            "data-telar-caught",
            "data-telar-menu",
            "data-telar-select",
            "data-telar-drags",
            "data-telar-sideways-wheel",
            "data-telar-reach",
            "lang",
            "dir",
            "id",
            "aria-hidden",
            "inert",
            "aria-modal",
            "aria-live",
            "aria-checked",
            "aria-pressed",
            "aria-selected",
            "aria-expanded",
            "aria-haspopup",
            "aria-current",
            "aria-keyshortcuts",
            "aria-roledescription",
            "aria-sort",
            "aria-multiselectable",
            "aria-controls",
            "aria-activedescendant",
            "aria-valuenow",
            "aria-valuemin",
            "aria-valuemax",
            "aria-valuetext",
            "aria-orientation",
            "aria-level",
            "aria-posinset",
            "aria-setsize",
            "aria-rowindex",
            "aria-rowcount",
            "aria-disabled",
            "aria-invalid",
            "aria-required",
            "aria-readonly",
            "aria-busy",
            "tabindex",
            CONSUMED_KEYS_ATTRIBUTE,
            FOCUS_BOX_ATTRIBUTE,
        ]
    );
}

/// The document keeps its own selection off text everywhere but inside a block marked selectable, which lets it back in.
#[test]
fn only_a_selectable_block_lets_the_documents_selection_in() {
    let block = Element::new(
        ElementId(1),
        Semantics::group(),
        "",
        Rect::new(0.0, 0.0, 50.0, 20.0),
    )
    .with_selecting(renderer_core::Selecting::Text);
    let frame = describe_frame(
        &[
            DrawCommand::PushElement {
                element: Arc::new(block),
            },
            text("Copy me"),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let attributes = only_box(&frame).described.attributes(BoxKey::from(1));
    assert!(attributes.contains(&(SELECT_ATTRIBUTE, Some(String::new()))));
    let plain = Described::default().attributes(BoxKey::from(5));
    assert!(plain.contains(&(SELECT_ATTRIBUTE, None)));
    assert!(RESET.contains(
        "[data-telar]{font:400 16px sans-serif;font-synthesis:style;color-scheme:light dark;color:CanvasText;\
-webkit-user-select:none;user-select:none}"
    ));
    assert!(
        RESET.contains(
            "[data-telar] [data-telar-select]{-webkit-user-select:text;user-select:text}"
        )
    );
}

/// A box that said a direction of its own carries it as `dir`, where a reader and the browser both find it; a box that said none leaves it to the one around it.
#[test]
fn a_box_with_its_own_direction_carries_it_as_dir() {
    let island = Described {
        direction: Some(Direction::Ltr),
        ..Described::default()
    };
    assert!(
        island
            .attributes(BoxKey::from(5))
            .contains(&("dir", Some("ltr".to_string())))
    );
    let plain = Described::default().attributes(BoxKey::from(5));
    assert!(plain.contains(&("dir", None)));
}

#[test]
fn a_busy_control_says_so_in_the_document() {
    let described = Described {
        busy: true,
        ..Described::default()
    };
    let attributes = described.attributes(BoxKey::from(5));
    assert!(attributes.contains(&("aria-busy", Some("true".to_string()))));
}

#[test]
fn a_picture_is_named_by_its_alt_even_when_nobody_named_it() {
    let described = Described {
        picture: true,
        ..Described::default()
    };
    let attributes = described.attributes(BoxKey::from(5));
    assert!(attributes.contains(&("alt", Some(String::new()))));
    assert!(!attributes.iter().any(|(name, _)| *name == "aria-label"));
}

/// The attributes a box with `toggled` set ends up with, by role, leaving out the ones that are absent.
fn state_attributes(role: Role, on: bool) -> (&'static str, Vec<(&'static str, String)>) {
    let frame = describe_frame(
        &[
            open(
                1,
                Semantics::of(role).in_state(false, Some(Toggled::from(on)), false),
            ),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    let states = node
        .described
        .attributes(node.key)
        .into_iter()
        .filter(|(name, _)| {
            matches!(
                *name,
                "aria-checked" | "aria-pressed" | "aria-selected" | "aria-expanded"
            )
        })
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
    (node.tag, states)
}

/// One flag, written as the attribute ARIA has for the role: a switch is checked, a toggle button pressed, a tab selected, a disclosure expanded.
#[test]
fn a_state_is_the_attribute_its_role_carries_it_in() {
    let on = |name: &'static str| vec![(name, "true".to_string())];
    assert_eq!(
        state_attributes(Role::Switch, true),
        ("div", on("aria-checked"))
    );
    assert_eq!(
        state_attributes(Role::Button, false),
        ("button", vec![("aria-pressed", "false".to_string())])
    );
    assert_eq!(
        state_attributes(Role::Tab, true),
        ("div", on("aria-selected"))
    );
    assert_eq!(
        state_attributes(Role::Disclosure, true),
        ("div", on("aria-expanded"))
    );
    assert_eq!(
        state_attributes(Role::MenuItemCheckBox, true),
        ("div", on("aria-checked"))
    );
    assert_eq!(
        state_attributes(Role::MenuItemRadio, false),
        ("div", vec![("aria-checked", "false".to_string())])
    );
    assert_eq!(
        state_attributes(Role::Slider, true),
        ("div", vec![]),
        "a role with no on/off state carries none"
    );
}

/// A tree row writes its selection, whether it is open and where it sits; a leaf writes no `aria-expanded` at all, which is how a reader knows there is nothing to open.
#[test]
fn a_tree_row_writes_its_selection_its_openness_and_its_place() {
    let attributes_of = |semantics: Semantics| {
        let frame = describe_frame(
            &[open(1, semantics), DrawCommand::PopElement],
            None,
            &mut Fixed,
            false,
        );
        let node = only_box(&frame);
        node.described
            .attributes(node.key)
            .into_iter()
            .filter(|(name, _)| name.starts_with("aria-") || *name == "role")
            .filter_map(|(name, value)| Some((name, value?)))
            .collect::<Vec<_>>()
    };
    let branch = Semantics {
        expanded: Some(false),
        position: Some(platform_core::SetPosition {
            level: NonZeroU32::MIN,
            position: NonZeroU32::new(2).unwrap(),
            size: NonZeroU32::new(4),
        }),
        ..Semantics::of(Role::TreeItem).in_state(false, Some(Toggled::On), false)
    };
    assert_eq!(
        attributes_of(branch),
        [
            ("role", "treeitem".to_string()),
            ("aria-selected", "true".to_string()),
            ("aria-expanded", "false".to_string()),
            ("aria-level", "1".to_string()),
            ("aria-posinset", "2".to_string()),
            ("aria-setsize", "4".to_string()),
        ]
    );
    let leaf = Semantics::of(Role::TreeItem).in_state(false, Some(Toggled::Off), false);
    assert_eq!(
        attributes_of(leaf),
        [
            ("role", "treeitem".to_string()),
            ("aria-selected", "false".to_string()),
        ]
    );
}

/// The `aria-current` a link marked current ends up with, `None` when it carries none.
fn current_attribute(semantics: Semantics) -> Option<String> {
    let frame = describe_frame(
        &[open(1, semantics), DrawCommand::PopElement],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    node.described
        .attributes(node.key)
        .into_iter()
        .find(|(name, _)| *name == "aria-current")
        .and_then(|(_, value)| value)
}

/// A route is the current page, an anchor the current location on it, and a language or an outside address just the current one; a link not marked, or one that goes nowhere, says nothing.
#[test]
fn a_current_link_says_what_it_is_the_current_one_of() {
    let link = |destination: Destination, current: bool| Semantics {
        current,
        ..Semantics::of(Role::Link(renderer_core::Link::to(destination)))
    };
    let route = Destination::Route(platform_core::Location::root().segment("about"));
    assert_eq!(
        current_attribute(link(route, true)).as_deref(),
        Some("page")
    );
    assert_eq!(
        current_attribute(link(Destination::page_anchor("web"), true)).as_deref(),
        Some("location")
    );
    assert_eq!(
        current_attribute(link(
            Destination::Locale(platform_core::locale_tag!("en")),
            true
        ))
        .as_deref(),
        Some("true")
    );
    assert_eq!(
        current_attribute(link(Destination::page_anchor("web"), false)),
        None
    );
    assert_eq!(
        current_attribute(link(Destination::page_anchor("web"), true).in_state(false, None, true)),
        None,
        "a disabled link is no `<a href>`, so it is the current one of nothing"
    );
}

/// A box that is no link, marked current, is plainly the current one of its set: the chosen one of buttons that each open the same menu.
#[test]
fn a_button_marked_current_is_the_current_one_of_its_set() {
    let button = |current: bool| Semantics {
        current,
        ..Semantics::of(Role::Button)
    };
    assert_eq!(current_attribute(button(true)).as_deref(), Some("true"));
    assert_eq!(current_attribute(button(false)), None);
}

fn layer(id: u64, place: u64) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(
            Element::new(
                ElementId(id),
                Semantics::group(),
                "display:flex;",
                Rect::new(0.0, 0.0, 800.0, 600.0),
            )
            .fixed_at(FixedAt::InPlaceOf(ElementId(place))),
        ),
    }
}

/// A page holding a layer's place (2) before a sticky stage (3), with the layer (10) and its bar (11) composed after the page, as a raster target draws them.
fn page_with_layer() -> Vec<DrawCommand> {
    vec![
        open(1, Semantics::group()),
        open(2, Semantics::group()),
        DrawCommand::PopElement,
        open(3, Semantics::group()),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        layer(10, 2),
        open(11, Semantics::group()),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]
}

/// Tab walks a document in the order of its elements, and so does a reader, so the layer goes where it was declared rather than after the page it is drawn over.
#[test]
fn a_layer_takes_the_place_it_was_declared_in() {
    let frame = describe_frame(&page_with_layer(), None, &mut Fixed, false);
    let page = only_box(&frame);
    let ids: Vec<u64> = children(page).iter().map(|node| node.key.id).collect();
    assert_eq!(ids, [10, 3], "the layer stands in for its place");
}

#[test]
fn a_layer_is_fixed_over_the_page_and_takes_the_pointer_only_over_its_boxes() {
    let frame = describe_frame(&page_with_layer(), None, &mut Fixed, false);
    let page = only_box(&frame);
    let layer = children(page)[0];
    for declaration in [
        "position:fixed;",
        "left:0px;",
        "top:0px;",
        "width:800px;",
        "height:600px;",
        "pointer-events:none;",
        "z-index:10000;",
    ] {
        assert!(
            layer.style.contains(declaration),
            "{declaration} in {}",
            layer.style
        );
    }
    let bar = children(layer);
    assert!(
        bar[0].style.contains("pointer-events:auto;"),
        "{}",
        bar[0].style
    );
    assert!(
        page.style.contains("isolation:isolate;"),
        "the lift stays inside the root it is declared in, under what is placed after it: {}",
        page.style
    );
}

/// A frame of boxes each inside the one before it, the first in a layer over the page, doing `reaches` with the pointer.
fn nested_in_a_layer(reaches: &[PointerReach]) -> Vec<DrawCommand> {
    let mut frame = vec![
        open(1, Semantics::group()),
        open(2, Semantics::group()),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        layer(10, 2),
    ];
    for (at, &pointer) in reaches.iter().enumerate() {
        let said = Semantics {
            pointer,
            ..Semantics::group()
        };
        frame.push(open(11 + at as u64, said));
    }
    frame.extend((0..=reaches.len()).map(|_| DrawCommand::PopElement));
    frame
}

/// What the browser is told of the pointer at each box of `nested_in_a_layer`, one that is told nothing doing as the box around it.
fn found_by_the_pointer(reaches: &[PointerReach]) -> Vec<bool> {
    let frame = describe_frame(&nested_in_a_layer(reaches), None, &mut Fixed, false);
    let mut at = children(only_box(&frame))[0];
    let mut is_found = false;
    reaches
        .iter()
        .map(|_| {
            at = children(at)[0];
            is_found = match (
                at.style.contains("pointer-events:auto;"),
                at.style.contains("pointer-events:none;"),
            ) {
                (true, false) => true,
                (false, true) => false,
                (false, false) => is_found,
                (true, true) => panic!("told both: {}", at.style),
            };
            is_found
        })
        .collect()
}

#[test]
fn a_box_that_takes_the_pointer_is_found_inside_one_that_lets_it_through() {
    use PointerReach::{Closed, Inherited, Passed, Taken};

    assert_eq!(
        found_by_the_pointer(&[Passed, Inherited, Taken, Inherited]),
        [false, false, true, true],
        "a press on a menu is the menu's, and one beside it reaches the page"
    );
    assert_eq!(
        found_by_the_pointer(&[Inherited, Passed, Taken]),
        [true, false, true]
    );
    assert_eq!(
        found_by_the_pointer(&[Passed, Closed, Taken]),
        [false, false, false],
        "nothing in a box the pointer is kept out of is found"
    );
}

#[test]
fn a_layer_whose_place_is_missing_still_stands_over_the_surface() {
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            DrawCommand::PopElement,
            layer(10, 99),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let ids: Vec<u64> = frame
        .children
        .iter()
        .map(|node| match node {
            Node::Box(node) => node.key.id,
            Node::Held(_) | Node::Paint(_) | Node::Words(_) => 0,
        })
        .collect();
    assert_eq!(ids, [1, 10]);
}

fn disclosed(id: u64, control: u64) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(
            Element::new(
                ElementId(id),
                Semantics::group(),
                "display:flex;",
                Rect::new(0.0, 0.0, 800.0, 600.0),
            )
            .fixed_at(FixedAt::After(ElementId(control))),
        ),
    }
}

fn button(id: u64) -> [DrawCommand; 2] {
    [
        open(id, Semantics::of(Role::Button)),
        DrawCommand::PopElement,
    ]
}

/// A bar (2) of two items (3 and 5), each holding its button (4 and 6), and the panel (10) the first one discloses, holding its link (11), composed after the page with, when `nested`, a panel (20) the link discloses, holding a button of its own (21).
fn bar_with_panel(nested: bool) -> Vec<DrawCommand> {
    let mut commands = vec![
        open(1, Semantics::group()),
        open(2, Semantics::group()),
        open(3, Semantics::group()),
    ];
    commands.extend(button(4));
    commands.extend([DrawCommand::PopElement, open(5, Semantics::group())]);
    commands.extend(button(6));
    commands.extend([
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        disclosed(10, 4),
    ]);
    commands.extend(button(11));
    commands.push(DrawCommand::PopElement);
    if nested {
        commands.push(disclosed(20, 11));
        commands.extend(button(21));
        commands.push(DrawCommand::PopElement);
    }
    commands
}

/// The order of every box of `node` and below it, as Tab walks a document and a reader reads it.
fn in_document_order(node: &BoxNode, ids: &mut Vec<u64>) {
    ids.push(node.key.id);
    if let Content::Children { children, .. } = &node.content {
        for child in children.iter().filter_map(Node::as_box) {
            in_document_order(child, ids);
        }
    }
}

/// What a control discloses is walked by Tab and read right after that control, before whatever follows it, and stands over the page as a fixed layer does.
#[test]
fn a_disclosed_panel_is_read_right_after_the_control_it_belongs_to() {
    let frame = describe_frame(&bar_with_panel(false), None, &mut Fixed, false);
    let page = only_box(&frame);
    let mut ids = Vec::new();
    in_document_order(page, &mut ids);
    assert_eq!(ids, [1, 2, 3, 4, 10, 11, 5, 6]);
    let item = children(children(page)[0])[0];
    let panel = children(item)[1];
    for declaration in ["position:fixed;", "pointer-events:none;", "z-index:10000;"] {
        assert!(
            panel.style.contains(declaration),
            "{declaration} in {}",
            panel.style
        );
    }
    assert!(page.style.contains("isolation:isolate;"), "{}", page.style);
}

/// A panel disclosed from a control inside another panel is read right after that control, once the outer panel has found its own place.
#[test]
fn a_panel_disclosed_inside_another_is_read_right_after_its_control_there() {
    let frame = describe_frame(&bar_with_panel(true), None, &mut Fixed, false);
    let mut ids = Vec::new();
    in_document_order(only_box(&frame), &mut ids);
    assert_eq!(ids, [1, 2, 3, 4, 10, 11, 20, 21, 5, 6]);
}

fn open_at(id: u64, semantics: Semantics, rect: Rect) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(Element::new(ElementId(id), semantics, "", rect)),
    }
}

fn filled(rect: Rect) -> DrawCommand {
    DrawCommand::Rect {
        rect,
        style: Arc::new(renderer_core::RectStyle::filled(Color::WHITE, 0.0)),
    }
}

fn drawn(commands: &[DrawCommand]) -> String {
    let frame = describe_frame(commands, None, &mut Fixed, false);
    match &only_box(&frame).content {
        Content::Drawing(markup) => markup.clone(),
        _ => panic!("the box is a drawing"),
    }
}

/// A box scaled 1.5x from its start, 128px down a drawing that is itself 300px down the page: the scale is about (56, 468) on the surface, which is (0, 40) in the box.
#[test]
fn a_box_inside_a_drawing_transforms_and_cuts_itself_where_it_stands() {
    let at = Rect::new(56.0, 428.0, 200.0, 80.0);
    let markup = drawn(&[
        open_at(1, Semantics::drawing(), Rect::new(0.0, 300.0, 400.0, 200.0)),
        open_at(2, Semantics::group(), at),
        DrawCommand::PushClip {
            rect: at,
            radius: renderer_core::BorderRadius::zero(),
        },
        DrawCommand::PushMatrix {
            transform: Transform {
                a: 1.5,
                b: 0.0,
                c: 0.0,
                d: 1.5,
                e: -28.0,
                f: -234.0,
            },
        },
        filled(at),
        DrawCommand::PopMatrix,
        DrawCommand::PopClip,
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]);
    assert!(
        markup.contains("<g transform=\"translate(56,128)\">"),
        "{markup}"
    );
    assert!(
        markup.contains("<rect x=\"0\" y=\"0\" width=\"200\" height=\"80\"/></clipPath>"),
        "{markup}"
    );
    assert!(
        markup.contains("<g transform=\"matrix(1.5,0,0,1.5,0,-20)\">"),
        "{markup}"
    );
    assert!(
        markup.contains("<rect x=\"0\" y=\"0\" width=\"200\" height=\"80\" fill=\"#ffffff\"/>"),
        "{markup}"
    );
}

/// What a canvas draws starts at its own corner, transforms included, wherever the canvas is on the page.
#[test]
fn artwork_inside_a_drawing_keeps_its_own_coordinates() {
    let markup = drawn(&[
        open_at(
            1,
            Semantics::drawing(),
            Rect::new(40.0, 300.0, 100.0, 100.0),
        ),
        DrawCommand::PushMatrix {
            transform: Transform {
                a: 2.0,
                b: 0.0,
                c: 0.0,
                d: 2.0,
                e: 0.0,
                f: 0.0,
            },
        },
        filled(Rect::new(10.0, 10.0, 20.0, 20.0)),
        DrawCommand::PopMatrix,
        DrawCommand::PushMatrix {
            transform: Transform {
                a: 2.0,
                b: 0.0,
                c: 0.0,
                d: 2.0,
                e: 0.0,
                f: 0.0,
            },
        },
        filled(Rect::new(0.0, 0.0, 100.0, 100.0)),
        DrawCommand::PopMatrix,
        DrawCommand::PopElement,
    ]);
    assert_eq!(
        markup,
        "<g transform=\"matrix(2,0,0,2,0,0)\"><rect x=\"10\" y=\"10\" width=\"20\" height=\"20\" fill=\"#ffffff\"/></g>\
<g transform=\"matrix(2,0,0,2,0,0)\"><rect x=\"0\" y=\"0\" width=\"100\" height=\"100\" fill=\"#ffffff\"/></g>"
    );
}

/// A frame drawn at the box's own corner says its matrix is in the box's coordinates too, so there is nothing to rebase.
#[test]
fn a_matrix_around_a_frame_at_the_corner_is_already_the_boxs_own() {
    let frame = describe_frame(
        &[
            open_at(1, Semantics::group(), Rect::new(200.0, 100.0, 100.0, 50.0)),
            DrawCommand::PushMatrix {
                transform: Transform {
                    a: 1.5,
                    b: 0.0,
                    c: 0.0,
                    d: 1.5,
                    e: 0.0,
                    f: -12.5,
                },
            },
            filled(Rect::new(0.0, 0.0, 100.0, 50.0)),
            DrawCommand::PopMatrix,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert!(
        node.style
            .contains("transform:matrix(1.5,0,0,1.5,0,-12.5);"),
        "{}",
        node.style
    );
}

/// `status` and `log` are live regions by their own definition, so the role alone makes a reader announce what changes in them.
#[test]
fn the_workbench_roles_are_the_aria_roles_of_the_same_name() {
    for (role, aria) in [
        (Role::TabList, "tablist"),
        (Role::Tree, "tree"),
        (Role::TreeItem, "treeitem"),
        (Role::Toolbar, "toolbar"),
        (Role::Splitter, "separator"),
        (Role::Status, "status"),
        (Role::Log, "log"),
        (Role::Menu, "menu"),
        (Role::MenuItem, "menuitem"),
        (Role::MenuItemCheckBox, "menuitemcheckbox"),
        (Role::MenuItemRadio, "menuitemradio"),
        (Role::ListBox, "listbox"),
        (Role::Option, "option"),
    ] {
        assert_eq!(aria_role(&role), Some(aria), "{role:?}");
        assert_eq!(tag_of(&role), "div", "{role:?}");
    }
}

#[test]
fn a_splitter_writes_its_value_and_its_orientation() {
    let semantics = Semantics {
        value: Some(Value::from(
            platform_core::NumericValue::new(180.0..=400.0, 240.0)
                .expect("a reading within its range"),
        )),
        orientation: Some(platform_core::Axis::Vertical),
        ..Semantics::of(Role::Splitter)
    };
    let frame = describe_frame(
        &[open(1, semantics), DrawCommand::PopElement],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    let written: Vec<_> = node
        .described
        .attributes(node.key)
        .into_iter()
        .filter(|(name, _)| name.starts_with("aria-value") || *name == "aria-orientation")
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
    assert_eq!(
        written,
        vec![
            ("aria-valuenow", "240".to_string()),
            ("aria-valuemin", "180".to_string()),
            ("aria-valuemax", "400".to_string()),
            ("aria-orientation", "vertical".to_string()),
        ]
    );
}

/// A menu button, a select's combobox and a grid cell write the kind of popup they open, beside whether it is open; a control that opens nothing writes no `aria-haspopup` at all.
#[test]
fn a_control_writes_what_it_opens() {
    let popup_of = |semantics: Semantics| {
        let frame = describe_frame(
            &[open(1, semantics), DrawCommand::PopElement],
            None,
            &mut Fixed,
            false,
        );
        let node = only_box(&frame);
        (
            attribute(node, "aria-haspopup"),
            attribute(node, "aria-expanded"),
        )
    };
    let opening = |role: Role, popup: HasPopup, open: bool| Semantics {
        has_popup: Some(popup),
        expanded: Some(open),
        ..Semantics::of(role)
    };
    assert_eq!(
        popup_of(opening(Role::Button, HasPopup::Menu, false)),
        (Some("menu".to_string()), Some("false".to_string()))
    );
    assert_eq!(
        popup_of(opening(Role::ComboBox, HasPopup::ListBox, true)),
        (Some("listbox".to_string()), Some("true".to_string()))
    );
    assert_eq!(
        popup_of(opening(Role::GridCell, HasPopup::Menu, true)),
        (Some("menu".to_string()), Some("true".to_string())),
        "the cell a grid's row is chosen from opens what the trigger it stands in opens"
    );
    assert_eq!(popup_of(Semantics::of(Role::Button)), (None, None));
}

/// A grid's parts are `div`s that say what they are, its chosen row says so, and only the header of the column the rows are sorted by writes `aria-sort`.
#[test]
fn a_grid_writes_its_roles_and_the_header_it_is_sorted_by() {
    let written = |semantics: Semantics| {
        let frame = describe_frame(
            &[open(1, semantics), DrawCommand::PopElement],
            None,
            &mut Fixed,
            false,
        );
        let node = only_box(&frame);
        (
            attribute(node, "role"),
            attribute(node, "aria-sort"),
            attribute(node, "aria-selected"),
        )
    };
    let header = |sort: Option<SortDirection>| Semantics {
        sort,
        ..Semantics::of(Role::ColumnHeader)
    };
    assert_eq!(
        written(header(Some(SortDirection::Ascending))),
        (
            Some("columnheader".to_string()),
            Some("ascending".to_string()),
            None
        )
    );
    assert_eq!(
        written(header(None)),
        (Some("columnheader".to_string()), None, None)
    );
    let row = Semantics {
        toggled: Some(Toggled::On),
        ..Semantics::of(Role::Row)
    };
    assert_eq!(
        written(row),
        (Some("row".to_string()), None, Some("true".to_string()))
    );
    assert_eq!(
        written(Semantics::of(Role::Grid)).0.as_deref(),
        Some("grid")
    );
    assert_eq!(
        written(Semantics::of(Role::GridCell)).0.as_deref(),
        Some("gridcell")
    );
    assert_eq!(tag_of(&Role::Grid), "div");
}

/// A group of a grid's rows is a `rowgroup` named by its heading, and a row inside it still gives the grid the count of rows it says it is one of.
#[test]
fn a_group_of_a_grid_s_rows_is_a_named_rowgroup_inside_the_grid_s_count() {
    let frame = describe_frame(
        &[
            open(1, Semantics::of(Role::Grid)),
            open(2, Semantics::of(Role::RowGroup).with_label("Brushes")),
            open(
                3,
                Semantics {
                    position: Some(SetPosition {
                        level: NonZeroU32::MIN,
                        position: NonZeroU32::new(2).unwrap(),
                        size: NonZeroU32::new(4),
                    }),
                    ..Semantics::of(Role::Row)
                },
            ),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let grid = only_box(&frame);
    assert_eq!(attribute(grid, "aria-rowcount").as_deref(), Some("4"));
    let group = children(grid)[0];
    assert_eq!(attribute(group, "role").as_deref(), Some("rowgroup"));
    assert_eq!(attribute(group, "aria-label").as_deref(), Some("Brushes"));
    assert_eq!(
        attribute(children(group)[0], "aria-rowindex").as_deref(),
        Some("2")
    );
}

/// A tree grid is a `div` that says it is one, and its rows are `row`s that say whether they are open and chosen beside their level and place, as a tree's rows do.
#[test]
fn a_tree_grid_writes_its_role_and_rows_that_open() {
    let frame = describe_frame(
        &[
            open(1, Semantics::of(Role::TreeGrid)),
            open(
                2,
                Semantics {
                    expanded: Some(true),
                    toggled: Some(Toggled::On),
                    position: Some(SetPosition {
                        level: NonZeroU32::new(2).unwrap(),
                        position: NonZeroU32::MIN,
                        size: NonZeroU32::new(3),
                    }),
                    ..Semantics::of(Role::TreeRow)
                },
            ),
            open(3, Semantics::of(Role::GridCell)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let grid = only_box(&frame);
    assert_eq!(tag_of(&Role::TreeGrid), "div");
    assert_eq!(attribute(grid, "role").as_deref(), Some("treegrid"));
    let row = children(grid)[0];
    let said = |name| attribute(row, name);
    assert_eq!(said("role").as_deref(), Some("row"));
    assert_eq!(said("aria-expanded").as_deref(), Some("true"));
    assert_eq!(said("aria-selected").as_deref(), Some("true"));
    assert_eq!(said("aria-level").as_deref(), Some("2"));
    assert_eq!(said("aria-posinset").as_deref(), Some("1"));
    assert_eq!(said("aria-setsize").as_deref(), Some("3"));
    assert_eq!(said("aria-rowindex"), None);
    assert_eq!(attribute(grid, "aria-rowcount"), None);
    assert_eq!(
        attribute(children(row)[0], "role").as_deref(),
        Some("gridcell")
    );
}

/// A list box that lets several of its options be chosen writes `aria-multiselectable`, and one that lets one be chosen writes nothing in its place.
#[test]
fn a_list_of_several_choices_writes_that_it_is_multiselectable() {
    let written = |multiselectable: bool| {
        let semantics = Semantics {
            multiselectable,
            ..Semantics::of(Role::ListBox)
        };
        let frame = describe_frame(
            &[open(1, semantics), DrawCommand::PopElement],
            None,
            &mut Fixed,
            false,
        );
        attribute(only_box(&frame), "aria-multiselectable")
    };
    assert_eq!(written(true).as_deref(), Some("true"));
    assert_eq!(written(false), None);
}

fn attribute(node: &BoxNode, name: &str) -> Option<String> {
    node.described
        .attributes(node.key)
        .into_iter()
        .find(|(written, _)| *written == name)
        .and_then(|(_, value)| value)
}

fn children(node: &BoxNode) -> Vec<&BoxNode> {
    match &node.content {
        Content::Children { children, .. } => children.iter().filter_map(Node::as_box).collect(),
        _ => panic!("a box with boxes inside"),
    }
}

/// A tree keeps focus while its cursor walks the rows: it points at the row the cursor is on by that row's `id`, which is named after the box when no anchor names it, and only that row is given one.
#[test]
fn a_container_points_at_the_row_its_cursor_rests_on() {
    let tree = |cursor: u64, anchored: Option<&str>| {
        let mut row = Semantics::of(Role::TreeItem);
        row.page_anchor = anchored.map(Into::into);
        describe_frame(
            &[
                open(
                    1,
                    Semantics {
                        active_descendant: Some(ElementId(cursor)),
                        ..Semantics::of(Role::Tree)
                    },
                ),
                open(2, Semantics::of(Role::TreeItem)),
                DrawCommand::PopElement,
                open(3, Semantics::group()),
                open(4, row),
                DrawCommand::PopElement,
                DrawCommand::PopElement,
                DrawCommand::PopElement,
            ],
            None,
            &mut Fixed,
            false,
        )
    };

    let frame = tree(4, None);
    let root = only_box(&frame);
    let first = children(root)[0];
    let nested = children(children(root)[1])[0];
    assert_eq!(
        attribute(root, "aria-activedescendant").as_deref(),
        Some("telar-box-4")
    );
    assert_eq!(attribute(nested, "id").as_deref(), Some("telar-box-4"));
    assert_eq!(
        attribute(first, "id"),
        None,
        "a row the cursor is not on has no id"
    );

    let frame = tree(4, Some("docs"));
    let root = only_box(&frame);
    assert_eq!(
        attribute(root, "aria-activedescendant").as_deref(),
        Some("docs"),
        "a row an anchor names is pointed at by that name"
    );

    let frame = tree(9, None);
    assert_eq!(
        attribute(only_box(&frame), "aria-activedescendant"),
        None,
        "a cursor on a row the frame did not draw points at nothing"
    );
}

fn named(semantics: Semantics, label: &str) -> Semantics {
    Semantics {
        label: Some(label.into()),
        ..semantics
    }
}

/// A combobox, a spin button or a slider nothing named is named by the text drawn inside it, as every other target names it, where a browser would take that text for its value and leave the control nameless. A button is named by its content by the browser itself.
#[test]
fn a_control_a_browser_would_not_name_by_its_content_is_named_by_what_it_draws() {
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            open(2, Semantics::of(Role::ComboBox)),
            open(3, Semantics::group()),
            text("Small"),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            open(4, Semantics::of(Role::SpinButton)),
            open(5, Semantics::group()),
            text("Width"),
            DrawCommand::PopElement,
            open(6, Semantics::group()),
            text(" 13 "),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            open(7, Semantics::of(Role::Button)),
            text("Save"),
            DrawCommand::PopElement,
            open(8, Semantics::of(Role::Slider)),
            text("40"),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let [combobox, spin_button, button, slider] = children(only_box(&frame))[..] else {
        panic!("four boxes inside the root");
    };
    assert_eq!(attribute(combobox, "aria-label").as_deref(), Some("Small"));
    assert_eq!(
        attribute(spin_button, "aria-label").as_deref(),
        Some("Width 13")
    );
    assert_eq!(attribute(button, "aria-label"), None);
    assert_eq!(attribute(slider, "aria-label").as_deref(), Some("40"));
}

/// A field draws what was typed into it, which is its value: a field nothing named stays unnamed rather than being called by what it holds, and one the app named goes by that name alone.
#[test]
fn a_field_is_never_named_by_what_was_typed_into_it() {
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            open(2, Semantics::of(Role::TextInput)),
            text("hunter2"),
            DrawCommand::PopElement,
            open(3, Semantics::of(Role::MultilineTextInput)),
            text("Dear reader"),
            DrawCommand::PopElement,
            open(4, named(Semantics::of(Role::TextInput), "Name")),
            text("Ada"),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let [line, lines, named] = children(only_box(&frame))[..] else {
        panic!("three fields inside the root");
    };
    assert_eq!(attribute(line, "aria-label"), None);
    assert_eq!(attribute(lines, "aria-label"), None);
    assert_eq!(attribute(named, "aria-label").as_deref(), Some("Name"));
}

/// A named box names itself and never a control inside it, whether it has a role of its own, as a tab list does, words beside its control, or nothing but one control: each is read by its name, and its control keeps its own.
#[test]
fn a_named_box_names_itself_and_never_the_control_inside_it() {
    let list = describe_frame(
        &[
            open(1, named(Semantics::of(Role::TabList), "Sections")),
            open(2, Semantics::of(Role::Tab)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let list = only_box(&list);
    assert_eq!(attribute(list, "aria-label").as_deref(), Some("Sections"));
    assert_eq!(attribute(children(list)[0], "aria-label"), None);

    let bar = describe_frame(
        &[
            open(1, named(Semantics::group(), "Fixed bar")),
            text("Fixed layer"),
            open(2, Semantics::of(Role::Button)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let bar = only_box(&bar);
    assert_eq!(bar.spoken.as_deref(), Some("Fixed bar"));
    assert_eq!(attribute(bar, "aria-label"), None);
    assert_eq!(attribute(children(bar)[0], "aria-label"), None);

    let speed = describe_frame(
        &[
            open(1, named(Semantics::group(), "Speed")),
            open(2, Semantics::of(Role::SpinButton)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let speed = only_box(&speed);
    assert_eq!(attribute(speed, "aria-label").as_deref(), Some("Speed"));
    assert_eq!(attribute(speed, "role").as_deref(), Some("group"));
    assert_eq!(attribute(children(speed)[0], "aria-label"), None);
}

/// A bound that is not a number is no bound: `-inf` is not a value `aria-valuemin` can take, and a field with no limit has none to state.
#[test]
fn an_unbounded_value_writes_no_bounds() {
    let semantics = Semantics {
        value: Some(Value::from(
            platform_core::NumericValue::new(f64::NEG_INFINITY..=f64::INFINITY, 3.0)
                .expect("a reading within its range"),
        )),
        ..Semantics::of(Role::SpinButton)
    };
    let frame = describe_frame(
        &[open(1, semantics), DrawCommand::PopElement],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert_eq!(attribute(node, "aria-valuenow").as_deref(), Some("3"));
    assert_eq!(attribute(node, "aria-valuemin"), None);
    assert_eq!(attribute(node, "aria-valuemax"), None);
}

fn described_alone(semantics: Semantics) -> BoxNode {
    let frame = describe_frame(
        &[open(1, semantics), DrawCommand::PopElement],
        None,
        &mut Fixed,
        false,
    );
    match frame.children.into_iter().next() {
        Some(Node::Box(node)) => *node,
        _ => panic!("one box at the top"),
    }
}

/// A checkbox standing for a set some of which are ticked, and a toggle button partly pressed, say `mixed`; a selection is there or not, so a mixed one is written as not selected.
#[test]
fn a_mixed_state_is_written_as_mixed_where_its_role_can_say_it() {
    let mixed = |role: Role| {
        described_alone(Semantics::of(role).in_state(false, Some(Toggled::Mixed), false))
    };
    assert_eq!(
        attribute(&mixed(Role::CheckBox), "aria-checked").as_deref(),
        Some("mixed")
    );
    assert_eq!(
        attribute(&mixed(Role::Button), "aria-pressed").as_deref(),
        Some("mixed")
    );
    assert_eq!(
        attribute(&mixed(Role::Tab), "aria-selected").as_deref(),
        Some("false")
    );
}

/// A tree row that is selected and partly ticked writes both: its selection in `aria-selected` and its check, mixed, in `aria-checked`; a row without a check writes no `aria-checked`.
#[test]
fn a_selected_tree_row_writes_its_check_beside_its_selection() {
    let row = described_alone(Semantics {
        checked: Some(Toggled::Mixed),
        ..Semantics::of(Role::TreeItem).in_state(false, Some(Toggled::On), false)
    });
    assert_eq!(attribute(&row, "aria-selected").as_deref(), Some("true"));
    assert_eq!(attribute(&row, "aria-checked").as_deref(), Some("mixed"));

    let unticked = described_alone(Semantics {
        checked: Some(Toggled::Off),
        ..Semantics::of(Role::Option).in_state(false, Some(Toggled::Off), false)
    });
    assert_eq!(
        attribute(&unticked, "aria-selected").as_deref(),
        Some("false")
    );
    assert_eq!(
        attribute(&unticked, "aria-checked").as_deref(),
        Some("false")
    );

    let plain =
        described_alone(Semantics::of(Role::TreeItem).in_state(false, Some(Toggled::Off), false));
    assert_eq!(attribute(&plain, "aria-checked"), None);
}

/// A role whose own state is the check writes only that one, and a role that takes no check apart writes none.
#[test]
fn a_check_apart_is_written_only_on_a_role_that_takes_one() {
    let switch = described_alone(Semantics {
        checked: Some(Toggled::Off),
        ..Semantics::of(Role::Switch).in_state(false, Some(Toggled::On), false)
    });
    assert_eq!(attribute(&switch, "aria-checked").as_deref(), Some("true"));
    let tab = described_alone(Semantics {
        checked: Some(Toggled::On),
        ..Semantics::of(Role::Tab).in_state(false, Some(Toggled::On), false)
    });
    assert_eq!(attribute(&tab, "aria-checked"), None);
}

/// A range writes the words it is read as beside its number, and a field's text value writes no `aria-valuetext`: the text the element holds is what a document reads as its value.
#[test]
fn a_value_writes_its_words_only_on_a_range() {
    let slider = described_alone(Semantics {
        value: Some(Value::Number {
            reading: platform_core::NumericValue::new(1.0..=3.0, 2.0)
                .expect("a reading within its range"),
            text: Some(Arc::from("Medium")),
        }),
        ..Semantics::of(Role::Slider)
    });
    assert_eq!(attribute(&slider, "aria-valuenow").as_deref(), Some("2"));
    assert_eq!(
        attribute(&slider, "aria-valuetext").as_deref(),
        Some("Medium")
    );
    let progress = described_alone(Semantics {
        value: Some(Value::Text(Arc::from("Loading"))),
        ..Semantics::of(Role::ProgressBar)
    });
    assert_eq!(attribute(&progress, "aria-valuenow"), None);
    assert_eq!(
        attribute(&progress, "aria-valuetext").as_deref(),
        Some("Loading")
    );
    let field = described_alone(Semantics {
        value: Some(Value::Text(Arc::from("ada@example.com"))),
        ..Semantics::of(Role::TextInput)
    });
    assert_eq!(attribute(&field, "aria-valuetext"), None);
    assert_eq!(attribute(&field, "aria-valuenow"), None);
}

/// A field writes its description, whether it must be filled in, whether what it holds is wrong and whether it can be changed; a plain field writes none of them.
#[test]
fn a_field_writes_its_description_and_its_validity() {
    let field = described_alone(Semantics {
        description: Some(Arc::from("At least 8 characters")),
        invalid: true,
        required: true,
        readonly: true,
        busy: true,
        ..Semantics::of(Role::TextInput)
    });
    assert_eq!(
        attribute(&field, "aria-description").as_deref(),
        Some("At least 8 characters")
    );
    assert_eq!(attribute(&field, "aria-invalid").as_deref(), Some("true"));
    assert_eq!(attribute(&field, "aria-required").as_deref(), Some("true"));
    assert_eq!(attribute(&field, "aria-readonly").as_deref(), Some("true"));
    let plain = described_alone(Semantics::of(Role::TextInput));
    for name in [
        "aria-description",
        "aria-invalid",
        "aria-required",
        "aria-readonly",
    ] {
        assert_eq!(attribute(&plain, name), None, "{name}");
    }
}

/// An alert interrupts and a status waits its turn, each written with the `aria-live` its role carries; a box that is no live region writes none.
#[test]
fn a_live_region_writes_how_urgently_it_is_announced() {
    let live = |role: Role| attribute(&described_alone(Semantics::of(role)), "aria-live");
    assert_eq!(live(Role::Alert).as_deref(), Some("assertive"));
    assert_eq!(live(Role::Status).as_deref(), Some("polite"));
    assert_eq!(live(Role::Log).as_deref(), Some("polite"));
    assert_eq!(live(Role::Button), None);
    assert_eq!(
        attribute(&described_alone(Semantics::of(Role::Alert)), "role").as_deref(),
        Some("alert")
    );
}

/// A host away from the viewport's corner, so a box placed against the viewport and one placed inside a box are told apart.
struct Offset;

impl Surface for Offset {
    fn size(&mut self) -> Option<Size> {
        None
    }

    fn hold_document_scroll(&mut self, _id: ElementId) {}

    fn fixed_origin(&mut self) -> Option<(f32, f32)> {
        None
    }

    fn host_origin(&mut self) -> (f32, f32) {
        (100.0, 200.0)
    }

    fn viewport(&mut self) -> Option<Size> {
        None
    }

    fn image_href(&mut self, _data: &ImageData) -> Option<Rc<str>> {
        None
    }

    fn baseline(&mut self, style: &TextStyle) -> f32 {
        style.font_size
    }

    fn root_font_size(&mut self) -> f32 {
        DEFAULT_ROOT_FONT_SIZE
    }

    fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
        text.chars().count() as f32 * style.font_size
    }
}

const NESTED: SurfaceKey = SurfaceKey(std::num::NonZeroU64::new(7).unwrap());

/// `content`, the frame of surface [`NESTED`], drawn in the window's box 1.
fn framed(content: Vec<DrawCommand>) -> Vec<DrawCommand> {
    let mut commands = vec![
        open_at(1, Semantics::group(), Rect::new(30.0, 40.0, 200.0, 100.0)),
        DrawCommand::PushSurface {
            surface: NESTED,
            links: SurfaceLinks::Out,
        },
    ];
    commands.extend(content);
    commands.extend([DrawCommand::PopSurface, DrawCommand::PopElement]);
    commands
}

fn in_nested(id: u64) -> BoxKey {
    BoxKey::new(Some(NESTED), id)
}

/// Each surface numbers its boxes from its own counter, so the window's box and a box of the surface drawn in it can share an id and still be two elements.
#[test]
fn a_nested_surfaces_boxes_are_named_by_the_surface_that_numbered_them() {
    let focusable = Semantics::of(Role::Button).focusable(renderer_core::Focusable {
        tab_stop: true,
        consumes: Role::Button.consumed_keys(),
    });
    let frame = describe_frame(
        &framed(vec![
            open_at(1, Semantics::group(), Rect::new(0.0, 0.0, 200.0, 100.0)),
            open_at(2, focusable, Rect::new(10.0, 10.0, 50.0, 20.0)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ]),
        None,
        &mut Fixed,
        false,
    );
    let window_box = only_box(&frame);
    assert_eq!(window_box.key, BoxKey::from(1));
    let root = children(window_box)[0];
    assert_eq!(root.key, in_nested(1));
    let button = children(root)[0];
    assert_eq!(button.key, in_nested(2));
    assert_eq!(
        attribute(button, platform_core::consumed_keys::FOCUS_BOX_ATTRIBUTE).as_deref(),
        Some("7-2"),
        "a focus the document moves onto it names the surface too"
    );
}

/// The surface computed and placed its own roots, as the window did its own: nothing in the box it is drawn in says where they go, so each is placed at its rect inside that box, which contains them.
#[test]
fn a_nested_surfaces_layout_roots_are_placed_in_the_box_it_is_drawn_in() {
    let frame = describe_frame(
        &framed(vec![
            open_at(1, Semantics::group(), Rect::new(0.0, 0.0, 200.0, 100.0)),
            DrawCommand::PopElement,
            open_at(2, Semantics::group(), Rect::new(20.0, 30.0, 60.0, 40.0)),
            DrawCommand::PopElement,
        ]),
        None,
        &mut Offset,
        false,
    );
    let window_box = only_box(&frame);
    assert!(
        window_box.style.contains("contain:layout;"),
        "{}",
        window_box.style
    );
    let roots = children(window_box);
    let keys: Vec<BoxKey> = roots.iter().map(|root| root.key).collect();
    assert_eq!(keys, [in_nested(1), in_nested(2)]);
    for declaration in [
        "position:absolute;",
        "left:20px;",
        "top:30px;",
        "width:60px;",
        "height:40px;",
    ] {
        assert!(
            roots[1].style.contains(declaration),
            "{declaration} in {}",
            roots[1].style
        );
    }
}

#[test]
fn a_nested_surfaces_layer_is_fixed_over_that_surface_and_lifted_inside_its_root() {
    let frame = describe_frame(&framed(page_with_layer()), None, &mut Offset, false);
    let window_box = only_box(&frame);
    let page = children(window_box)[0];
    assert_eq!(page.key, in_nested(1));
    let layer = children(page)[0];
    assert_eq!(
        layer.key,
        in_nested(10),
        "the layer stands in for its place"
    );
    for declaration in ["position:fixed;", "left:0px;", "top:0px;", "z-index:10000;"] {
        assert!(
            layer.style.contains(declaration),
            "{declaration} in {}",
            layer.style
        );
    }
    assert!(
        page.style.contains("isolation:isolate;"),
        "the lift stays inside the surface's own root: {}",
        page.style
    );
    assert!(
        !window_box.style.contains("isolation:"),
        "and not the window's: {}",
        window_box.style
    );
}

#[test]
fn a_layer_of_the_window_takes_no_place_a_nested_surface_numbered() {
    let mut commands = framed(vec![
        open_at(2, Semantics::group(), Rect::new(0.0, 0.0, 200.0, 100.0)),
        DrawCommand::PopElement,
    ]);
    commands.extend([layer(10, 2), DrawCommand::PopElement]);
    let frame = describe_frame(&commands, None, &mut Fixed, false);
    let keys: Vec<BoxKey> = frame
        .children
        .iter()
        .filter_map(|node| match node {
            Node::Box(node) => Some(node.key),
            Node::Held(_) | Node::Paint(_) | Node::Words(_) => None,
        })
        .collect();
    assert_eq!(keys, [BoxKey::from(1), BoxKey::from(10)]);
    assert_eq!(children(only_box_of(&frame, 1))[0].key, in_nested(2));
}

fn only_box_of(frame: &Frame, id: u64) -> &BoxNode {
    frame
        .children
        .iter()
        .find_map(|node| match node {
            Node::Box(node) if node.key == BoxKey::from(id) => Some(&**node),
            _ => None,
        })
        .expect("the box is a root")
}

#[test]
fn a_cursor_points_only_at_a_row_of_its_own_surface() {
    let tree = Semantics {
        active_descendant: Some(ElementId(2)),
        ..Semantics::of(Role::Tree)
    };
    let frame = describe_frame(
        &[
            open(1, tree),
            DrawCommand::PushSurface {
                surface: NESTED,
                links: SurfaceLinks::Out,
            },
            open(2, Semantics::of(Role::TreeItem)),
            DrawCommand::PopElement,
            DrawCommand::PopSurface,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let root = only_box(&frame);
    assert_eq!(attribute(root, "aria-activedescendant"), None);
    assert_eq!(attribute(children(root)[0], "id"), None);
}

#[test]
fn a_nested_surface_never_takes_the_document_scroll() {
    let frame = describe_frame(
        &[
            DrawCommand::PushSurface {
                surface: NESTED,
                links: SurfaceLinks::Out,
            },
            DrawCommand::PushElement {
                element: Arc::new(
                    Element::new(
                        ElementId(1),
                        Semantics::of(Role::ScrollArea),
                        "",
                        Rect::new(0.0, 0.0, 200.0, 100.0),
                    )
                    .as_primary_scroll(true),
                ),
            },
            DrawCommand::PopElement,
            DrawCommand::PopSurface,
        ],
        None,
        &mut Fixed,
        false,
    );
    assert_eq!(frame.primary, None);
    let root = only_box(&frame);
    assert_eq!(root.key, in_nested(1));
    assert!(root.scrolls, "it scrolls as a box of its own");
}

#[test]
fn a_drawing_in_a_nested_surface_names_its_definitions_apart_from_the_windows() {
    let drawing = |surface: Option<SurfaceKey>| {
        let gradient = renderer_core::ShapeStyle::with_fill(
            renderer_core::RectStyle::default(),
            renderer_core::Paint::Gradient(renderer_core::Gradient::linear(
                geometry_core::Point::new(0.0, 0.0),
                geometry_core::Point::new(20.0, 0.0),
                &[(0.0, Color::BLACK), (1.0, Color::WHITE)],
            )),
        );
        let mut commands = vec![
            open_at(
                4,
                Semantics::of(Role::Drawing),
                Rect::new(0.0, 0.0, 20.0, 20.0),
            ),
            DrawCommand::Rect {
                rect: Rect::new(0.0, 0.0, 20.0, 20.0),
                style: Arc::new(gradient),
            },
            DrawCommand::PopElement,
        ];
        if let Some(surface) = surface {
            commands.insert(
                0,
                DrawCommand::PushSurface {
                    surface,
                    links: SurfaceLinks::Out,
                },
            );
            commands.push(DrawCommand::PopSurface);
        }
        match &only_box(&describe_frame(&commands, None, &mut Fixed, false)).content {
            Content::Drawing(markup) => markup.clone(),
            _ => panic!("a drawing"),
        }
    };
    assert!(drawing(None).contains("id=\"t4-1\""), "{}", drawing(None));
    assert!(
        drawing(Some(NESTED)).contains("id=\"t7-4-1\""),
        "{}",
        drawing(Some(NESTED))
    );
}

/// A modal inside a frame dims the page under it and not itself: the scrim the surface paints at its own level, between its page and its dialog, stays between them.
fn framed_page_scrim_dialog() -> Vec<DrawCommand> {
    framed(vec![
        open_at(1, Semantics::group(), Rect::new(0.0, 0.0, 200.0, 100.0)),
        DrawCommand::PopElement,
        filled(Rect::new(0.0, 0.0, 200.0, 100.0)),
        open_at(2, Semantics::group(), Rect::new(50.0, 20.0, 100.0, 60.0)),
        DrawCommand::PopElement,
    ])
}

#[test]
fn paint_a_nested_surface_carries_at_its_own_level_keeps_its_place_among_its_roots() {
    let frame = describe_frame(&framed_page_scrim_dialog(), None, &mut Offset, false);
    let window_box = only_box(&frame);
    let Content::Children { children, pieces } = &window_box.content else {
        panic!("the box the surface is drawn in holds its top level");
    };
    assert!(pieces.is_empty(), "the scrim is no piece after the roots");
    let order: Vec<Option<BoxKey>> = children
        .iter()
        .map(|child| child.as_box().map(|node| node.key))
        .collect();
    assert_eq!(order, [Some(in_nested(1)), None, Some(in_nested(2))]);
    let Node::Paint(scrim) = &children[1] else {
        panic!("the scrim is paint");
    };
    for declaration in [
        "position:absolute;",
        "left:0px;",
        "top:0px;",
        "width:200px;",
        "height:100px;",
        "pointer-events:none;",
    ] {
        assert!(
            scrim.style.contains(declaration),
            "{declaration} in {}",
            scrim.style
        );
    }
    assert!(
        !window_box.style.contains("background"),
        "a surface's own paint the size of the box is not the box's background: {}",
        window_box.style
    );
}

#[test]
fn what_the_box_paints_before_the_surface_is_still_its_own() {
    let commands = [
        open_at(1, Semantics::group(), Rect::new(30.0, 40.0, 200.0, 100.0)),
        filled(Rect::new(30.0, 40.0, 200.0, 100.0)),
        DrawCommand::PushSurface {
            surface: NESTED,
            links: SurfaceLinks::Out,
        },
        open_at(1, Semantics::group(), Rect::new(0.0, 0.0, 200.0, 100.0)),
        DrawCommand::PopElement,
        DrawCommand::PopSurface,
        DrawCommand::PopElement,
    ];
    let frame = describe_frame(&commands, None, &mut Fixed, false);
    let window_box = only_box(&frame);
    assert!(
        window_box.style.contains("background"),
        "{}",
        window_box.style
    );
    assert_eq!(children(window_box)[0].key, in_nested(1));
}

fn roots(frame: &Frame) -> Vec<&BoxNode> {
    frame.children.iter().filter_map(Node::as_box).collect()
}

/// The chosen tab names the panel it shows by the panel's `id`, and the panel is a `tabpanel` called by its tab's name; the radios of a set sit in a `radiogroup`.
#[test]
fn a_tab_names_the_panel_it_controls_and_radios_sit_in_their_group() {
    let tab = Semantics {
        controls: Some(ElementId(4)),
        ..Semantics::of(Role::Tab).in_state(false, Some(Toggled::On), false)
    };
    let mut panel = Semantics::of(Role::TabPanel);
    panel.label = Some("Pricing".into());
    let frame = describe_frame(
        &[
            open(1, Semantics::of(Role::TabList)),
            open(2, tab),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            open(4, panel),
            open(5, Semantics::of(Role::RadioGroup)),
            open(
                6,
                Semantics::of(Role::Radio).in_state(false, Some(Toggled::On), false),
            ),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let roots = roots(&frame);
    let tab = children(roots[0])[0];
    let panel = roots[1];
    assert_eq!(
        attribute(tab, "aria-controls").as_deref(),
        Some("telar-box-4")
    );
    assert_eq!(attribute(panel, "id").as_deref(), Some("telar-box-4"));
    assert_eq!(attribute(panel, "role").as_deref(), Some("tabpanel"));
    assert_eq!(attribute(panel, "aria-label").as_deref(), Some("Pricing"));
    let group = children(panel)[0];
    assert_eq!(attribute(group, "role").as_deref(), Some("radiogroup"));
    assert_eq!(
        attribute(children(group)[0], "role").as_deref(),
        Some("radio")
    );
}

/// An open combobox keeps focus on itself and names the list it opened, which is laid over the page far from it: the list gets an `id` to be named by, wherever it is in the frame, and the combobox's cursor is looked for inside that list.
#[test]
fn a_combobox_names_the_list_it_controls_and_points_into_it() {
    let combobox = Semantics {
        controls: Some(ElementId(3)),
        active_descendant: Some(ElementId(5)),
        ..Semantics::of(Role::ComboBox)
    };
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            open(2, combobox),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            open(3, Semantics::of(Role::ListBox)),
            open(
                4,
                Semantics::of(Role::Option).in_state(false, Some(Toggled::On), false),
            ),
            DrawCommand::PopElement,
            open(
                5,
                Semantics::of(Role::Option).in_state(false, Some(Toggled::Off), false),
            ),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let roots = roots(&frame);
    let combobox = children(roots[0])[0];
    let list = roots[1];
    assert_eq!(attribute(list, "role").as_deref(), Some("listbox"));
    let options = children(list);
    assert_eq!(attribute(options[0], "role").as_deref(), Some("option"));
    assert_eq!(
        attribute(options[0], "aria-selected").as_deref(),
        Some("true")
    );
    assert_eq!(
        attribute(options[1], "aria-selected").as_deref(),
        Some("false"),
        "an option says it is not the chosen one rather than nothing"
    );
    assert_eq!(
        attribute(combobox, "aria-controls").as_deref(),
        Some("telar-box-3")
    );
    assert_eq!(attribute(list, "id").as_deref(), Some("telar-box-3"));
    assert_eq!(
        attribute(list, "aria-labelledby").as_deref(),
        Some("telar-box-2"),
        "a list with no name of its own is called what its combobox is"
    );
    assert_eq!(attribute(combobox, "id").as_deref(), Some("telar-box-2"));
    assert_eq!(
        attribute(combobox, "aria-activedescendant").as_deref(),
        Some("telar-box-5")
    );
    let rows = children(list);
    assert_eq!(attribute(rows[1], "id").as_deref(), Some("telar-box-5"));
    assert_eq!(attribute(rows[0], "id"), None);
}

/// The list is named the same way when it comes first in the frame, and named by its anchor when it has one.
#[test]
fn a_controlled_box_before_its_control_or_with_an_anchor_is_named_too() {
    let mut list = Semantics::of(Role::Menu);
    list.page_anchor = Some("choices".into());
    let frame = describe_frame(
        &[
            open(3, list),
            DrawCommand::PopElement,
            open(
                2,
                Semantics {
                    controls: Some(ElementId(3)),
                    ..Semantics::of(Role::Button)
                },
            ),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let roots = roots(&frame);
    assert_eq!(
        attribute(roots[1], "aria-controls").as_deref(),
        Some("choices")
    );
    assert_eq!(
        attribute(roots[0], "aria-labelledby"),
        None,
        "a button names nothing it controls"
    );
}

/// A button that opens a menu names the menu it controls, as the menu button pattern labels its menu by its button.
#[test]
fn a_menu_with_no_name_of_its_own_is_called_what_its_menu_button_is() {
    let frame = describe_frame(
        &[
            open(
                2,
                Semantics {
                    controls: Some(ElementId(3)),
                    has_popup: Some(HasPopup::Menu),
                    ..Semantics::of(Role::Button)
                },
            ),
            DrawCommand::PopElement,
            open(3, Semantics::of(Role::Menu)),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let roots = roots(&frame);
    assert_eq!(attribute(roots[0], "id").as_deref(), Some("telar-box-2"));
    assert_eq!(
        attribute(roots[1], "aria-labelledby").as_deref(),
        Some("telar-box-2")
    );
}

/// A box that controls one the frame did not draw names nothing, and a cursor it names outside both itself and what it controls points at nothing.
#[test]
fn a_control_naming_a_box_the_frame_did_not_draw_names_nothing() {
    let frame = describe_frame(
        &[
            open(
                2,
                Semantics {
                    controls: Some(ElementId(9)),
                    active_descendant: Some(ElementId(4)),
                    ..Semantics::of(Role::ComboBox)
                },
            ),
            DrawCommand::PopElement,
            open(4, Semantics::of(Role::MenuItem)),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let roots = roots(&frame);
    assert_eq!(attribute(roots[0], "aria-controls"), None);
    assert_eq!(attribute(roots[0], "aria-activedescendant"), None);
    assert_eq!(attribute(roots[1], "id"), None);
}

/// A box of a nested surface names only a box of its own surface, which numbers its boxes from its own counter.
#[test]
fn a_control_names_only_a_box_of_its_own_surface() {
    let frame = describe_frame(
        &[
            open(
                1,
                Semantics {
                    controls: Some(ElementId(2)),
                    ..Semantics::of(Role::ComboBox)
                },
            ),
            DrawCommand::PushSurface {
                surface: NESTED,
                links: SurfaceLinks::Out,
            },
            open(2, Semantics::of(Role::Menu)),
            DrawCommand::PopElement,
            DrawCommand::PopSurface,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let root = only_box(&frame);
    assert_eq!(attribute(root, "aria-controls"), None);
    assert_eq!(attribute(children(root)[0], "id"), None);
}

/// A control that runs the same command as a key writes it as `aria-keyshortcuts`; one with no such key writes none.
#[test]
fn a_control_writes_the_keys_that_run_its_command() {
    let keys_of = |semantics: Semantics| {
        let frame = describe_frame(
            &[open(1, semantics), DrawCommand::PopElement],
            None,
            &mut Fixed,
            false,
        );
        attribute(only_box(&frame), "aria-keyshortcuts")
    };
    let bound = Semantics {
        keyboard_shortcut: Some("Control+Shift+Z".into()),
        ..Semantics::of(Role::MenuItem)
    };
    assert_eq!(keys_of(bound), Some("Control+Shift+Z".to_string()));
    assert_eq!(keys_of(Semantics::of(Role::MenuItem)), None);
}

/// A box the application said a reader calls by a word of its own writes it as `aria-roledescription`; one that said none writes none.
#[test]
fn a_box_writes_the_word_a_reader_calls_its_kind_by() {
    let described = |semantics: Semantics| {
        let frame = describe_frame(
            &[open(1, semantics), DrawCommand::PopElement],
            None,
            &mut Fixed,
            false,
        );
        attribute(only_box(&frame), "aria-roledescription")
    };
    let carousel = Semantics {
        role_description: Some("carousel".into()),
        ..Semantics::of(Role::Section)
    };
    assert_eq!(described(carousel), Some("carousel".to_string()));
    assert_eq!(described(Semantics::of(Role::Section)), None);
}

/// The numbers an item says about where it sits, written for a box of `role` that says `position`, leaving out the ones that are absent.
fn placed_attributes(role: Role, position: SetPosition) -> Vec<(&'static str, String)> {
    let frame = describe_frame(
        &[
            open(
                1,
                Semantics {
                    position: Some(position),
                    ..Semantics::of(role)
                },
            ),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    node.described
        .attributes(node.key)
        .into_iter()
        .filter(|(name, _)| {
            matches!(
                *name,
                "aria-level" | "aria-posinset" | "aria-setsize" | "aria-rowindex" | "aria-rowcount"
            )
        })
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
}

/// Each role says only the numbers ARIA lets it: a tree's row, a tree grid's included, its level and place, an option or a menu's row its place and no level, a grid's row its index, and a role that is no item of a set none of them.
#[test]
fn an_item_writes_only_the_numbers_its_role_takes() {
    let third_of_forty = SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::new(3).unwrap(),
        size: NonZeroU32::new(40),
    };
    let place = |level: Option<&str>| {
        level
            .map(|level| ("aria-level", level.to_string()))
            .into_iter()
            .chain([
                ("aria-posinset", "3".to_string()),
                ("aria-setsize", "40".to_string()),
            ])
            .collect::<Vec<_>>()
    };
    assert_eq!(
        placed_attributes(Role::TreeItem, third_of_forty),
        place(Some("1"))
    );
    assert_eq!(
        placed_attributes(Role::TreeRow, third_of_forty),
        place(Some("1"))
    );
    assert_eq!(
        placed_attributes(Role::ListItem, third_of_forty),
        place(Some("1"))
    );
    for role in [
        Role::Option,
        Role::MenuItem,
        Role::MenuItemRadio,
        Role::Tab,
        Role::Radio,
    ] {
        assert_eq!(
            placed_attributes(role.clone(), third_of_forty),
            place(None),
            "{role:?}"
        );
    }
    assert_eq!(
        placed_attributes(Role::Row, third_of_forty),
        [("aria-rowindex", "3".to_string())]
    );
    for role in [
        Role::Button,
        Role::Heading(HeadingLevel::Two),
        Role::GridCell,
    ] {
        assert_eq!(
            placed_attributes(role.clone(), third_of_forty),
            [],
            "{role:?}"
        );
    }
}

/// How many there are of what nobody counted is written as a document says it does not know, which a reader is told as a number of rows, or of items, that is not known.
#[test]
fn a_count_nobody_knows_is_written_as_unknown() {
    let unknown = SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::new(42).unwrap(),
        size: None,
    };
    assert!(placed_attributes(Role::Option, unknown).contains(&("aria-setsize", "-1".into())));
    let row = Semantics {
        position: Some(unknown),
        ..Semantics::of(Role::Row)
    };
    let frame = describe_frame(
        &[
            open(1, Semantics::of(Role::Grid)),
            open(2, row),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let grid = only_box(&frame);
    assert_eq!(attribute(grid, "aria-rowcount").as_deref(), Some("-1"));
    let row = children(grid)[0];
    assert_eq!(attribute(row, "aria-rowindex").as_deref(), Some("42"));
}

/// A grid that builds only the rows on screen is told how many it has by the rows it holds, so a reader counts the ones it never built.
#[test]
fn a_grid_counts_the_rows_its_built_rows_say_it_has() {
    let row = |id: u64, position: u32| {
        open(
            id,
            Semantics {
                position: Some(SetPosition {
                    level: NonZeroU32::MIN,
                    position: NonZeroU32::new(position).unwrap(),
                    size: NonZeroU32::new(41),
                }),
                ..Semantics::of(Role::Row)
            },
        )
    };
    let frame = describe_frame(
        &[
            open(1, Semantics::of(Role::Grid)),
            open(2, Semantics::group()),
            row(3, 7),
            DrawCommand::PopElement,
            row(4, 8),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let grid = only_box(&frame);
    assert_eq!(attribute(grid, "aria-rowcount").as_deref(), Some("41"));
    let rows = children(children(grid)[0]);
    assert_eq!(attribute(rows[0], "aria-rowindex").as_deref(), Some("7"));
    assert_eq!(attribute(rows[1], "aria-rowindex").as_deref(), Some("8"));
    assert_eq!(attribute(rows[0], "aria-rowcount"), None);

    let unplaced = describe_frame(
        &[
            open(1, Semantics::of(Role::Grid)),
            open(2, Semantics::of(Role::Row)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    assert_eq!(
        attribute(only_box(&unplaced), "aria-rowcount"),
        None,
        "a grid that builds every row leaves the counting to the reader"
    );
}

fn modal_layer(layer: u64, opened_from: Option<u64>) -> Semantics {
    Semantics {
        layer: Some(LayerMark::Modal(Modal {
            layer: ElementId(layer),
            opened_from: opened_from.map(ElementId),
        })),
        ..Semantics::group()
    }
}

fn inert(node: &BoxNode) -> bool {
    attribute(node, "inert").is_some()
}

/// A page, and a layer holding a dialog over it, as a modal draws them.
fn page_under(layer_semantics: Semantics, dialog: Role) -> Vec<DrawCommand> {
    vec![
        open(1, Semantics::group()),
        open(2, Semantics::of(Role::Button)),
        DrawCommand::PopElement,
        open(3, Semantics::of(Role::ScrollArea)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        open(10, layer_semantics),
        open(11, Semantics::of(dialog)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]
}

/// While a modal layer is up the page under it is inert, written once on its outermost box; the layer is not, and the dialog in it says it is modal.
#[test]
fn a_modal_layer_makes_the_page_under_it_inert() {
    let frame = describe_frame(
        &page_under(modal_layer(10, None), Role::Dialog),
        None,
        &mut Fixed,
        false,
    );
    let [page, layer] = roots(&frame)[..] else {
        panic!("the page and the layer");
    };
    assert_eq!(attribute(page, "inert").as_deref(), Some(""));
    assert!(
        children(page).iter().all(|inside| !inert(inside)),
        "inert reaches the boxes inside by itself"
    );
    assert!(!inert(layer));
    let dialog = children(layer)[0];
    assert!(!inert(dialog));
    assert_eq!(attribute(dialog, "aria-modal").as_deref(), Some("true"));
}

/// The control a layer was opened from keeps every box it is in out of `inert`, the scroll around it too, which nobody can scroll while the layer covers it.
#[test]
fn a_scroll_around_what_opened_a_modal_layer_holds_still_until_it_closes() {
    let page = |layer: Option<Semantics>| {
        let mut scroll = Element::new(
            ElementId(1),
            Semantics::of(Role::ScrollArea),
            "",
            Rect::new(0.0, 0.0, 200.0, 100.0),
        );
        scroll.scrolls = true;
        let mut commands = vec![
            DrawCommand::PushElement {
                element: Arc::new(scroll),
            },
            DrawCommand::PushClip {
                rect: Rect::new(0.0, 0.0, 200.0, 100.0),
                radius: renderer_core::BorderRadius::zero(),
            },
            open(2, Semantics::of(Role::Button)),
            DrawCommand::PopElement,
            DrawCommand::PopClip,
            DrawCommand::PopElement,
        ];
        if let Some(layer) = layer {
            commands.extend([open(10, layer), DrawCommand::PopElement]);
        }
        let frame = describe_frame(&commands, None, &mut Fixed, false);
        roots(&frame)[0].style.clone()
    };
    assert!(page(None).ends_with("overflow:auto;"), "{}", page(None));
    let shut_out = page(Some(modal_layer(10, Some(2))));
    assert!(shut_out.ends_with("overflow:hidden;"), "{shut_out}");
}

/// A dialog that asks for an answer is said to be one, and to be modal as any dialog in a modal layer is.
#[test]
fn an_alert_dialog_in_a_modal_layer_says_what_it_is_and_that_it_is_modal() {
    let frame = describe_frame(
        &page_under(modal_layer(10, None), Role::AlertDialog),
        None,
        &mut Fixed,
        false,
    );
    let layer = roots(&frame)[1];
    let dialog = children(layer)[0];
    assert_eq!(attribute(dialog, "role").as_deref(), Some("alertdialog"));
    assert_eq!(attribute(dialog, "aria-modal").as_deref(), Some("true"));
}

/// A layer that is no modal one, and a page with no layer up, shut nothing out.
#[test]
fn without_a_modal_layer_up_nothing_is_inert() {
    for commands in [
        page_under(Semantics::group(), Role::Dialog),
        page_under(Semantics::group(), Role::Dialog)[..6].to_vec(),
    ] {
        let frame = describe_frame(&commands, None, &mut Fixed, false);
        for root in roots(&frame) {
            assert!(!inert(root));
            assert!(children(root).iter().all(|inside| !inert(inside)));
        }
    }
    let frame = describe_frame(
        &page_under(Semantics::group(), Role::Dialog),
        None,
        &mut Fixed,
        false,
    );
    assert_eq!(attribute(children(roots(&frame)[1])[0], "aria-modal"), None);
}

/// The control a layer was opened from stays within reach, a select's combobox keeping the keyboard while its list is open: what holds it stays too, and only what sits beside them goes inert.
#[test]
fn the_control_a_layer_was_opened_from_stays_within_reach() {
    let commands = [
        open(1, Semantics::group()),
        open(2, Semantics::of(Role::Toolbar)),
        open(3, Semantics::of(Role::ComboBox)),
        open(4, Semantics::group()),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        open(5, Semantics::of(Role::Button)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        open(6, Semantics::of(Role::ScrollArea)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        open(10, modal_layer(10, Some(3))),
        DrawCommand::PopElement,
    ];
    let frame = describe_frame(&commands, None, &mut Fixed, false);
    let [page, list] = roots(&frame)[..] else {
        panic!("the page and the list");
    };
    assert!(!inert(page) && !inert(list));
    let [toolbar, scroller] = children(page)[..] else {
        panic!("a toolbar and a scroll area");
    };
    assert!(!inert(toolbar));
    assert!(inert(scroller));
    let [combobox, beside] = children(toolbar)[..] else {
        panic!("the combobox and a button beside it");
    };
    assert!(!inert(combobox));
    assert!(children(combobox).iter().all(|inside| !inert(inside)));
    assert!(inert(beside));
}

/// Only the topmost layer holds the keyboard: a list opened from a field inside a dialog shuts the dialog out with the page, and every box of the topmost layer stays.
#[test]
fn the_topmost_modal_layer_shuts_out_the_one_under_it() {
    let commands = [
        open(1, Semantics::group()),
        DrawCommand::PopElement,
        open(10, modal_layer(10, None)),
        open(11, Semantics::of(Role::Dialog)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        open(20, modal_layer(20, None)),
        DrawCommand::PopElement,
        open(21, modal_layer(20, None)),
        DrawCommand::PopElement,
    ];
    let frame = describe_frame(&commands, None, &mut Fixed, false);
    let shut: Vec<bool> = roots(&frame).into_iter().map(inert).collect();
    assert_eq!(shut, [true, true, false, false]);
    assert_eq!(
        attribute(children(roots(&frame)[1])[0], "aria-modal"),
        None,
        "the dialog under the topmost layer is not the modal one"
    );
}

/// A modal layer of a surface drawn in the window's frame shuts out that surface's other boxes and nothing of the window's: the keyboard is held per surface.
#[test]
fn a_modal_layer_in_a_nested_surface_shuts_out_only_that_surface() {
    let mut commands = vec![open(5, Semantics::group()), DrawCommand::PopElement];
    commands.extend(framed(vec![
        open(1, Semantics::group()),
        DrawCommand::PopElement,
        open(2, modal_layer(2, None)),
        DrawCommand::PopElement,
    ]));
    let frame = describe_frame(&commands, None, &mut Fixed, false);
    let [beside, window_box] = roots(&frame)[..] else {
        panic!("a box of the window, and the one the surface is drawn in");
    };
    assert!(!inert(beside) && !inert(window_box));
    let nested = children(window_box);
    assert_eq!(nested[0].key, in_nested(1));
    assert!(inert(nested[0]));
    assert!(!inert(nested[1]));
}

/// What is drawn over the window from a surface of its own, as a tool's overlay is, stays in reach while a dialog of the window is up, and a layer of its own shuts out nothing of the window's.
#[test]
fn a_modal_layer_shuts_out_nothing_of_a_surface_drawn_beside_its_own() {
    let over = |own: Semantics| {
        let mut commands = page_under(modal_layer(10, None), Role::Dialog);
        let surface = framed(vec![
            open(1, Semantics::group()),
            DrawCommand::PopElement,
            open(2, own),
            DrawCommand::PopElement,
        ]);
        // At the window's own level, and not in the box a canvas is drawn in.
        commands.extend_from_slice(&surface[1..surface.len() - 1]);
        let frame = describe_frame(&commands, None, &mut Fixed, false);
        roots(&frame).into_iter().map(inert).collect::<Vec<_>>()
    };
    assert_eq!(over(Semantics::group()), [true, false, false, false]);
    assert_eq!(over(modal_layer(2, None)), [true, false, true, false]);
}

/// A live region is announced whatever modal layer is up, so a notice arriving behind a dialog is still heard; the buttons on it go inert with the rest of the page.
#[test]
fn a_live_region_behind_a_modal_layer_is_still_announced() {
    for live in [Role::Status, Role::Alert] {
        let commands = [
            open(1, Semantics::group()),
            open(2, Semantics::of(Role::Button)),
            DrawCommand::PopElement,
            open(3, Semantics::of(live.clone())),
            open(4, Semantics::group()),
            DrawCommand::PopElement,
            open(5, Semantics::of(Role::Button)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            open(10, modal_layer(10, None)),
            DrawCommand::PopElement,
        ];
        let frame = describe_frame(&commands, None, &mut Fixed, false);
        let page = roots(&frame)[0];
        assert!(!inert(page), "{live:?}");
        let [beside, region] = children(page)[..] else {
            panic!("a button and the live region");
        };
        assert!(inert(beside));
        assert!(!inert(region));
        assert!(attribute(region, "aria-live").is_some());
        let [words, button] = children(region)[..] else {
            panic!("what the region says and a button on it");
        };
        assert!(!inert(words));
        assert!(inert(button));
    }
}

fn pieces(node: &BoxNode) -> &[PaintNode] {
    match &node.content {
        Content::Children { pieces, .. } => pieces,
        _ => panic!("a box with boxes inside"),
    }
}

/// A counter is read as the name its author gave it: the name is text inside it, and the digit it shows is skipped, with no `group` left to announce.
#[test]
fn a_named_box_with_no_role_is_read_as_its_name_in_place_of_its_words() {
    let frame = describe_frame(
        &[
            open(1, named(Semantics::group(), "3 unread comments")),
            open(2, Semantics::group()),
            text("3"),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let counter = only_box(&frame);
    assert_eq!(counter.spoken.as_deref(), Some("3 unread comments"));
    assert_eq!(attribute(counter, "aria-label"), None);
    assert_eq!(attribute(counter, "role"), None);
    let digit = children(counter)[0];
    assert_eq!(attribute(digit, "aria-hidden").as_deref(), Some("true"));
}

/// Its own text is skipped where it stands, after the name, since hiding the element would hide the name with it.
#[test]
fn a_named_box_s_own_text_is_skipped_inside_it() {
    let frame = describe_frame(
        &[
            open(1, named(Semantics::group(), "Command K")),
            text("⌘K"),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let chord = only_box(&frame);
    assert_eq!(chord.spoken.as_deref(), Some("Command K"));
    assert_eq!(attribute(chord, "aria-hidden"), None);
    assert!(matches!(&chord.content, Content::Text { muted: true, .. }));
}

/// A control inside the named box is not hidden with the words beside it: it is still reached, by its own name, and the box around it stays.
#[test]
fn a_control_inside_a_box_read_as_its_name_keeps_its_own() {
    let frame = describe_frame(
        &[
            open(1, named(Semantics::group(), "Logo layer")),
            text("Logo"),
            open(2, Semantics::group()),
            open(3, Semantics::of(Role::Button)),
            text("Remove"),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let item = only_box(&frame);
    assert_eq!(item.spoken.as_deref(), Some("Logo layer"));
    assert!(pieces(item).iter().all(|piece| piece.muted));
    let slot = children(item)[0];
    assert_eq!(attribute(slot, "aria-hidden"), None);
    let button = &children(slot)[0];
    assert_eq!(attribute(button, "aria-hidden"), None);
    assert!(
        matches!(&button.content, Content::Text { muted: false, text, .. } if text == "Remove")
    );
}

/// A box with a role holds what it draws under its name, and a box that draws no words has none to replace: both keep the `aria-label`.
#[test]
fn a_name_replaces_words_only_on_a_box_with_no_role_that_draws_some() {
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            open(2, named(Semantics::of(Role::Navigation), "Primary")),
            text("Home"),
            DrawCommand::PopElement,
            open(3, named(Semantics::group(), "Size")),
            open(4, Semantics::of(Role::Radio)),
            DrawCommand::PopElement,
            open(5, Semantics::of(Role::Radio)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let [navigation, sizes] = children(only_box(&frame))[..] else {
        panic!("two boxes inside the root");
    };
    assert_eq!(navigation.spoken, None);
    assert_eq!(
        attribute(navigation, "aria-label").as_deref(),
        Some("Primary")
    );
    assert!(matches!(
        &navigation.content,
        Content::Text { muted: false, .. }
    ));
    assert_eq!(sizes.spoken, None);
    assert_eq!(attribute(sizes, "aria-label").as_deref(), Some("Size"));
    assert_eq!(attribute(sizes, "role").as_deref(), Some("group"));
}

/// A scroll area the keyboard stops at keeps what it holds inside a named box, as a control does: the words in it are content a reader lands on it to read.
#[test]
fn a_stop_inside_a_box_read_as_its_name_keeps_its_words() {
    let stop = Semantics::of(Role::ScrollArea).focusable(renderer_core::Focusable {
        tab_stop: true,
        consumes: renderer_core::ConsumedKeys::default(),
    });
    let frame = describe_frame(
        &[
            open(1, named(Semantics::group(), "Snippet")),
            text("Rust"),
            open(2, stop),
            open(3, Semantics::group()),
            text("let x = 1;"),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let block = only_box(&frame);
    assert_eq!(block.spoken.as_deref(), Some("Snippet"));
    assert!(pieces(block).iter().all(|piece| piece.muted));
    let scroll = children(block)[0];
    assert_eq!(attribute(scroll, "aria-hidden"), None);
    let line = children(scroll)[0];
    assert_eq!(attribute(line, "aria-hidden"), None);
    assert!(matches!(&line.content, Content::Text { muted: false, .. }));
}

/// A focused control's ring is its own frame and, inside it, a hairline of a second color: the frame is the box's own paint, and the hairline drawn after it is paint inside the box, kept as every other target keeps it.
#[test]
fn a_frame_drawn_inside_a_box_after_the_box_s_own_paint_is_kept_inside_it() {
    use renderer_core::{Border, RectStyle};

    let at = Rect::new(0.0, 0.0, 50.0, 20.0);
    let framed = |color: Color, rect: Rect| DrawCommand::Rect {
        rect,
        style: Arc::new(RectStyle::default().with_border(Border::uniform(color, 1.0))),
    };
    let frame = describe_frame(
        &[
            open_at(1, Semantics::group(), at),
            framed(Color::BLACK, at),
            framed(Color::WHITE, Rect::new(2.0, 2.0, 46.0, 16.0)),
            framed(Color::BLACK, at),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert!(node.style.contains("#000000"), "{}", node.style);
    let Content::Children { pieces, .. } = &node.content else {
        panic!("the box holds pieces");
    };
    assert_eq!(pieces.len(), 1, "a box painted twice keeps the first");
    assert!(pieces[0].style.contains("#ffffff"), "{}", pieces[0].style);
}

fn framed_without_paint(id: u64, rect: Rect, widths: [f32; 4]) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(
            Element::new(ElementId(id), Semantics::group(), "", rect).with_unpainted_frame(Some(
                renderer_core::UnpaintedFrame {
                    widths,
                    kind: renderer_core::BorderKind::Frame,
                    radius: renderer_core::BorderRadius::all(6.0),
                },
            )),
        ),
    }
}

/// Nothing draws a frame its box paints in no color, yet a reader's forced colors still repaint it: the element declares the line, in no color, on the corners the box has.
#[test]
fn a_box_that_paints_nothing_still_declares_its_frame_for_forced_colors() {
    let frame = describe_frame(
        &[
            framed_without_paint(1, Rect::new(10.0, 10.0, 80.0, 32.0), [1.5; 4]),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert!(
        node.style
            .contains("border-radius:6px;outline:1.5px solid rgba(0,0,0,0);outline-offset:-1.5px;"),
        "{}",
        node.style
    );
    assert!(!node.style.contains("background"), "{}", node.style);
}

/// An uneven frame takes room from no content box, so it is laid over the box as a piece of its own, as it is for a box whose fill shows.
#[test]
fn an_uneven_frame_a_box_does_not_paint_is_laid_over_it() {
    let frame = describe_frame(
        &[
            framed_without_paint(1, Rect::new(10.0, 10.0, 80.0, 32.0), [0.0, 0.0, 1.0, 0.0]),
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    let Content::Children { pieces, .. } = &node.content else {
        panic!("the box holds pieces");
    };
    assert!(
        matches!(pieces.as_slice(), [piece] if piece.style.contains("border-width:0px 0px 1px 0px;")),
        "{:?}",
        pieces.iter().map(|piece| &piece.style).collect::<Vec<_>>()
    );
}

/// A box that paints nothing of its own leaves no frame to say its matrix is its own: the boxes and the paint inside it are each moved by it instead, which puts them where moving the box would.
#[test]
fn a_matrix_around_a_box_that_paints_nothing_moves_what_is_inside_it() {
    let at = Rect::new(100.0, 40.0, 80.0, 40.0);
    let spin = Transform {
        a: 0.0,
        b: 1.0,
        c: -1.0,
        d: 0.0,
        e: 200.0,
        f: -80.0,
    };
    let frame = describe_frame(
        &[
            open_at(1, Semantics::group(), at),
            DrawCommand::PushMatrix { transform: spin },
            filled(Rect::new(104.0, 44.0, 72.0, 32.0)),
            open_at(2, Semantics::group(), Rect::new(120.0, 50.0, 20.0, 20.0)),
            DrawCommand::PopElement,
            DrawCommand::PopMatrix,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert!(!node.style.contains("transform:"), "{}", node.style);
    let Content::Children { children, pieces } = &node.content else {
        panic!("the box holds a box and a piece");
    };
    let inner = match children.as_slice() {
        [Node::Box(inner)] => inner,
        _ => panic!("one box inside"),
    };
    let moved = |x: f32, y: f32| format!("transform:{};", paint::matrix(spin, x, y));
    assert!(inner.style.contains(&moved(120.0, 50.0)), "{}", inner.style);
    assert!(
        matches!(pieces.as_slice(), [piece] if piece.style.contains(&moved(104.0, 44.0))),
        "{:?}",
        pieces.iter().map(|piece| &piece.style).collect::<Vec<_>>()
    );
}

/// Inside a drawing, a matrix around the boxes inside a box is on the surface, as the boxes are, whether or not the box paints a frame of its own.
#[test]
fn a_box_inside_a_drawing_that_paints_nothing_still_transforms_where_it_stands() {
    let at = Rect::new(56.0, 428.0, 200.0, 80.0);
    let markup = drawn(&[
        open_at(1, Semantics::drawing(), Rect::new(0.0, 300.0, 400.0, 200.0)),
        open_at(2, Semantics::group(), at),
        DrawCommand::PushMatrix {
            transform: Transform {
                a: 1.5,
                b: 0.0,
                c: 0.0,
                d: 1.5,
                e: -28.0,
                f: -234.0,
            },
        },
        open_at(3, Semantics::group(), at),
        filled(at),
        DrawCommand::PopElement,
        DrawCommand::PopMatrix,
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]);
    assert!(
        markup.contains("<g transform=\"matrix(1.5,0,0,1.5,0,-20)\">"),
        "{markup}"
    );
}

fn frosted(area: Rect) -> Vec<DrawCommand> {
    vec![
        open(1, Semantics::group()),
        DrawCommand::PushLayer {
            opacity: 1.0,
            backdrop_blur: Some(renderer_core::BackdropBlur { radius: 20.0, area }),
            blend: renderer_core::BlendMode::Normal,
            mask: renderer_core::LayerMask::None,
        },
        DrawCommand::PopLayer,
        DrawCommand::PopElement,
    ]
}

#[test]
fn a_box_that_paints_nothing_blurs_what_is_behind_its_own_area() {
    let frame = describe_frame(
        &frosted(Rect::new(0.0, 0.0, 50.0, 20.0)),
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert!(
        node.style.contains("backdrop-filter:blur(10px);"),
        "{}",
        node.style
    );
}

#[test]
fn a_blur_over_an_area_other_than_the_box_is_a_piece_over_that_area() {
    let frame = describe_frame(
        &frosted(Rect::new(10.0, 4.0, 20.0, 8.0)),
        None,
        &mut Fixed,
        false,
    );
    let node = only_box(&frame);
    assert!(!node.style.contains("backdrop-filter"), "{}", node.style);
    let Content::Children { pieces, .. } = &node.content else {
        panic!("the box holds the blurred piece");
    };
    let [piece] = pieces.as_slice() else {
        panic!("one piece, not {}", pieces.len());
    };
    assert!(
        piece
            .style
            .starts_with("position:absolute;left:10px;top:4px;width:20px;height:8px;"),
        "{}",
        piece.style
    );
    assert!(
        piece.style.contains("backdrop-filter:blur(10px);"),
        "{}",
        piece.style
    );
}

/// A set of controls under one name is a `group` named by its label, which keeps the words it draws, such as its legend's, and is described and invalid as it says, whatever it holds.
#[test]
fn a_field_group_is_a_named_group_that_says_what_describes_it() {
    let group = Semantics {
        label: Some("Show on canvas".into()),
        description: Some("Drawn over the canvas".into()),
        invalid: true,
        ..Semantics::of(Role::NamedGroup)
    };
    let frame = describe_frame(
        &[
            open(1, group),
            text("Show on canvas"),
            open(2, Semantics::of(Role::CheckBox)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let group = only_box(&frame);
    assert_eq!(attribute(group, "role").as_deref(), Some("group"));
    assert_eq!(
        attribute(group, "aria-label").as_deref(),
        Some("Show on canvas")
    );
    assert_eq!(
        attribute(group, "aria-description").as_deref(),
        Some("Drawn over the canvas")
    );
    assert_eq!(attribute(group, "aria-invalid").as_deref(), Some("true"));
    assert_eq!(attribute(group, "aria-required"), None);
    assert_eq!(group.spoken, None);
}

/// The rows of a list box's group are held in a `group` named by its heading, each saying its place among the group's rows alone: a reader steps into the group to reach them.
#[test]
fn a_group_of_options_is_a_named_group_holding_them() {
    let option = |position: u32| Semantics {
        position: Some(SetPosition {
            level: NonZeroU32::MIN,
            position: NonZeroU32::new(position).unwrap(),
            size: NonZeroU32::new(2),
        }),
        ..Semantics::of(Role::Option)
    };
    let group = Semantics {
        label: Some("Darken".into()),
        ..Semantics::of(Role::NamedGroup)
    };
    let frame = describe_frame(
        &[
            open(1, Semantics::of(Role::ListBox)),
            open(2, group),
            open(3, Semantics::group()),
            open(4, option(1)),
            DrawCommand::PopElement,
            open(5, option(2)),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let group = children(only_box(&frame))[0];
    assert_eq!(attribute(group, "role").as_deref(), Some("group"));
    assert_eq!(attribute(group, "aria-label").as_deref(), Some("Darken"));
    let places: Vec<(Option<String>, Option<String>, Option<String>)> =
        children(children(group)[0])
            .into_iter()
            .map(|option| {
                (
                    attribute(option, "role"),
                    attribute(option, "aria-posinset"),
                    attribute(option, "aria-setsize"),
                )
            })
            .collect();
    let option = |at: &str| {
        (
            Some("option".to_string()),
            Some(at.to_string()),
            Some("2".to_string()),
        )
    };
    assert_eq!(places, [option("1"), option("2")]);
}

/// A rule is a `separator` to a document, saying which way it runs.
#[test]
fn a_rule_is_a_separator_that_says_which_way_it_runs() {
    let rule = Semantics {
        orientation: Some(platform_core::Axis::Vertical),
        ..Semantics::of(Role::Separator)
    };
    let frame = describe_frame(
        &[open(1, rule), DrawCommand::PopElement],
        None,
        &mut Fixed,
        false,
    );
    let rule = only_box(&frame);
    assert_eq!(attribute(rule, "role").as_deref(), Some("separator"));
    assert_eq!(
        attribute(rule, "aria-orientation").as_deref(),
        Some("vertical")
    );
}

/// A field described by a note drawn beside its label says the note after its own description, in the one attribute that carries it: `aria-describedby` would take the place of what the field says of itself.
#[test]
fn a_box_described_by_another_says_its_words_after_its_own() {
    let field = Semantics {
        description: Some("Called on every save".into()),
        described_by: Some(ElementId(2)),
        ..Semantics::of(Role::ComboBox)
    };
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            open(2, Semantics::group()),
            text("Recommended"),
            DrawCommand::PopElement,
            open(3, field),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let roots = roots(&frame);
    let field = children(roots[0])[1];
    assert_eq!(
        attribute(field, "aria-description").as_deref(),
        Some("Called on every save Recommended")
    );
    assert_eq!(attribute(field, "aria-describedby"), None);
}

/// A paragraph holding a box among its words is the words before it, the box, then the words after it, in that order inside the paragraph's element, as a document sets an inline element among a paragraph's text.
#[test]
fn a_box_among_a_paragraphs_words_stands_between_them_in_its_element() {
    let content = format!("Press {} now", renderer_core::OBJECT_REPLACEMENT);
    let held = "Press ".len() as u32
        ..("Press ".len() + renderer_core::OBJECT_REPLACEMENT.len_utf8()) as u32;
    let spans = vec![
        renderer_core::Span::new(0..held.start, renderer_core::Declared::default()),
        renderer_core::Span::new(held.clone(), renderer_core::Declared::default())
            .holding(renderer_core::InlineBox::new(30.0, 20.0, 14.0)),
        renderer_core::Span::new(
            held.end..content.len() as u32,
            renderer_core::Declared::default(),
        ),
    ];
    let frame = describe_frame(
        &[
            open(1, Semantics::group()),
            DrawCommand::Text {
                text: Arc::from(content.as_str()),
                spans: Some(Arc::from(spans)),
                rect: Rect::new(0.0, 0.0, 200.0, 20.0),
                style: Arc::new(TextStyle::new(14.0, Color::BLACK)),
            },
            open(2, Semantics::group()),
            text("Ctrl K"),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ],
        None,
        &mut Fixed,
        false,
    );
    let Content::Children { children, .. } = &only_box(&frame).content else {
        panic!("the paragraph holds its words and the box");
    };
    let order: Vec<String> = children
        .iter()
        .map(|node| match node {
            Node::Words(words) => words.text.clone(),
            Node::Held(held) => format!("box {}", held.node.key.id),
            Node::Box(_) | Node::Paint(_) => "no word of the paragraph".to_string(),
        })
        .collect();
    assert_eq!(order, ["Press ", "box 2", " now"]);
}

/// A box that keeps its changes from being announced says so over the live region around it, and over the role it has.
#[test]
fn a_silent_box_turns_its_announcements_off() {
    let live = |role: Role| {
        let silent = Semantics {
            silent: true,
            ..Semantics::of(role)
        };
        attribute(&described_alone(silent), "aria-live")
    };
    assert_eq!(live(Role::Group).as_deref(), Some("off"));
    assert_eq!(live(Role::Log).as_deref(), Some("off"));
}

/// The ARIA roles each attribute may stand on, as the specification lists them, kept apart from the table the document is written by so one checks the other.
const ALLOWED_ON: [(&str, &[&str]); 9] = [
    (
        "aria-orientation",
        &[
            "combobox",
            "listbox",
            "menu",
            "menubar",
            "radiogroup",
            "scrollbar",
            "separator",
            "slider",
            "tablist",
            "toolbar",
            "tree",
            "treegrid",
        ],
    ),
    (
        "aria-expanded",
        &[
            "button",
            "checkbox",
            "columnheader",
            "combobox",
            "gridcell",
            "link",
            "listbox",
            "menuitem",
            "menuitemcheckbox",
            "menuitemradio",
            "row",
            "rowheader",
            "switch",
            "tab",
            "treeitem",
        ],
    ),
    (
        "aria-multiselectable",
        &["grid", "listbox", "tablist", "tree", "treegrid"],
    ),
    ("aria-sort", &["columnheader"]),
    (
        "aria-required",
        &[
            "checkbox",
            "combobox",
            "gridcell",
            "listbox",
            "radiogroup",
            "spinbutton",
            "switch",
            "textbox",
            "tree",
            "treegrid",
        ],
    ),
    (
        "aria-readonly",
        &[
            "checkbox",
            "combobox",
            "grid",
            "gridcell",
            "listbox",
            "menuitemcheckbox",
            "menuitemradio",
            "radiogroup",
            "slider",
            "spinbutton",
            "switch",
            "textbox",
            "treegrid",
        ],
    ),
    (
        "aria-activedescendant",
        &[
            "combobox",
            "grid",
            "group",
            "listbox",
            "menu",
            "menubar",
            "radiogroup",
            "row",
            "spinbutton",
            "tablist",
            "textbox",
            "toolbar",
            "tree",
            "treegrid",
        ],
    ),
    (
        "aria-valuenow",
        &["meter", "progressbar", "separator", "slider", "spinbutton"],
    ),
    (
        "aria-valuetext",
        &["meter", "progressbar", "separator", "slider", "spinbutton"],
    ),
];

/// The ARIA role a browser gives an element of a tag that carries no `role`, for the tags a role is written as.
fn role_of_tag(tag: &str) -> &'static str {
    match tag {
        "button" => "button",
        "a" => "link",
        "header" => "banner",
        "nav" => "navigation",
        "main" => "main",
        "aside" => "complementary",
        "footer" => "contentinfo",
        "article" => "article",
        "section" => "region",
        "form" => "form",
        "search" => "search",
        "img" => "img",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        _ => "generic",
    }
}

#[test]
fn a_box_told_everything_writes_only_what_its_role_may_carry() {
    let everything = |role: Role| Semantics {
        orientation: Some(Axis::Vertical),
        expanded: Some(true),
        multiselectable: true,
        sort: Some(SortDirection::Ascending),
        required: true,
        readonly: true,
        active_descendant: Some(ElementId(9)),
        value: Some(Value::from(NumericValue::new(0.0..=2.0, 1.0).unwrap())),
        label: Some("Named".into()),
        ..Semantics::of(role)
    };
    let names = [
        "group",
        "banner",
        "navigation",
        "main",
        "complementary",
        "contentinfo",
        "article",
        "section",
        "form",
        "search",
        "namedgroup",
        "h2",
        "list",
        "listitem",
        "scrollarea",
        "drawing",
        "dialog",
        "alertdialog",
        "button",
        "link",
        "checkbox",
        "radiogroup",
        "radio",
        "switch",
        "tablist",
        "tab",
        "tabpanel",
        "menu",
        "menubar",
        "menuitem",
        "menuitemcheckbox",
        "menuitemradio",
        "listbox",
        "option",
        "slider",
        "spinbutton",
        "textbox",
        "multilinetextbox",
        "combobox",
        "disclosure",
        "progressbar",
        "meter",
        "tree",
        "treeitem",
        "treegrid",
        "grid",
        "table",
        "row",
        "rowgroup",
        "gridcell",
        "cell",
        "columnheader",
        "rowheader",
        "toolbar",
        "splitter",
        "status",
        "log",
        "alert",
        "separator",
        "label",
        "keyboardinput",
    ];
    let roles = names
        .into_iter()
        .map(|name| Role::parse(name).unwrap())
        .chain([Role::EditableComboBox, Role::TreeRow]);
    for role in roles {
        let frame = describe_frame(
            &[open(1, everything(role.clone())), DrawCommand::PopElement],
            None,
            &mut Fixed,
            false,
        );
        let node = only_box(&frame);
        let written = node.described.attributes(node.key);
        let carried = |name: &str| {
            written
                .iter()
                .find(|(written, _)| *written == name)
                .and_then(|(_, value)| value.as_deref())
        };
        let aria = carried("role").unwrap_or(role_of_tag(node.tag));
        for (attribute, allowed) in ALLOWED_ON {
            assert!(
                carried(attribute).is_none() || allowed.contains(&aria),
                "{role:?} is written as `{aria}`, which may not carry `{attribute}`"
            );
        }
    }
}

#[test]
fn the_main_region_of_a_surface_drawn_in_another_is_a_section_there() {
    let screen = vec![open(1, Semantics::of(Role::Main)), DrawCommand::PopElement];
    let alone = describe_frame(&screen, None, &mut Fixed, false);
    assert_eq!(only_box(&alone).tag, "main");
    let inside = describe_frame(&framed(screen), None, &mut Fixed, false);
    let holder = only_box(&inside);
    assert_eq!(children(holder)[0].tag, "section");
}

/// A box laid out as `layout` says, holding `held`.
fn laid_out(id: u64, layout: &str, raised: bool, held: Vec<DrawCommand>) -> Vec<DrawCommand> {
    let place = Rect::new(0.0, 0.0, 50.0, 20.0);
    let element = Element::new(ElementId(id), Semantics::group(), layout, place);
    let mut commands = vec![DrawCommand::PushElement {
        element: Arc::new(element.with_raised(raised)),
    }];
    commands.extend(held);
    commands.push(DrawCommand::PopElement);
    commands
}

/// A page (1) of a sticky header (2) over a row (3), which holds a sticky cell (4) and the plain one (5) passing under it, and of a paragraph (6) after both.
fn table_with_a_pinned_cell() -> Vec<DrawCommand> {
    let mut row = laid_out(4, "position:sticky;", false, vec![]);
    row.extend(laid_out(5, "position:relative;", false, vec![]));
    let mut table = laid_out(2, "position:sticky;", false, vec![]);
    table.extend(laid_out(3, "position:relative;", false, row));
    let mut page = laid_out(20, "", false, table);
    page.extend(laid_out(6, "position:relative;", false, vec![]));
    laid_out(1, "", false, page)
}

fn declared(node: &BoxNode, property: &str) -> Option<String> {
    let start = format!("{property}:");
    let value = node
        .style
        .split(';')
        .find_map(|part| part.strip_prefix(&start));
    value.map(str::to_string)
}

fn lift_of(node: &BoxNode) -> usize {
    declared(node, "z-index").map_or(0, |lift| lift.parse().expect("a number"))
}

#[test]
fn what_sticks_is_lifted_over_the_boxes_beside_it_and_no_further_than_its_parent() {
    let frame = describe_frame(&table_with_a_pinned_cell(), None, &mut Fixed, false);
    let page = only_box(&frame);
    let [table, paragraph] = children(page)[..] else {
        panic!("a table and a paragraph");
    };
    let [header, row] = children(table)[..] else {
        panic!("a header and a row");
    };
    let [pinned, plain] = children(row)[..] else {
        panic!("two cells");
    };
    assert!(lift_of(header) > lift_of(row));
    assert!(lift_of(pinned) > lift_of(plain));
    assert_eq!(lift_of(paragraph), 0);
    for parent in [table, row] {
        assert_eq!(declared(parent, "isolation").as_deref(), Some("isolate"));
    }
    assert_eq!(declared(plain, "isolation"), None);
}

/// A stacking context around the layer would keep it under the paragraph written after the table.
#[test]
fn a_layer_read_beside_boxes_that_stick_is_kept_in_no_stacking_context_of_theirs() {
    let mut commands = table_with_a_pinned_cell();
    commands.push(disclosed(10, 5));
    commands.push(DrawCommand::PopElement);
    let frame = describe_frame(&commands, None, &mut Fixed, false);
    let table = children(only_box(&frame))[0];
    let [header, row] = children(table)[..] else {
        panic!("a header and a row");
    };
    let [pinned, _, layer] = children(row)[..] else {
        panic!("two cells and the layer the second one discloses");
    };
    for around in [table, row] {
        assert_eq!(declared(around, "isolation"), None);
    }
    assert!(lift_of(layer) > lift_of(header));
    assert!(
        lift_of(header) > lift_of(pinned),
        "a cell sticking in a row still passes under the header"
    );
}

#[test]
fn a_raised_box_is_drawn_over_one_that_sticks_beside_it() {
    let mut held = laid_out(3, "position:relative;", true, vec![]);
    held.extend(laid_out(2, "position:sticky;", false, vec![]));
    let frame = describe_frame(&laid_out(1, "", false, held), None, &mut Fixed, false);
    let group = only_box(&frame);
    let [raised, stuck] = children(group)[..] else {
        panic!("two boxes");
    };
    assert!(lift_of(raised) > lift_of(stuck));
    assert_eq!(declared(group, "isolation").as_deref(), Some("isolate"));
}

/// A scroll area's bars are drawn over what it scrolls, a header stuck to its edge included.
#[test]
fn what_a_box_paints_over_its_boxes_stays_over_those_that_stick() {
    let bar = DrawCommand::Rect {
        rect: Rect::new(44.0, 0.0, 6.0, 20.0),
        style: Arc::new(renderer_core::RectStyle::filled(Color::BLACK, 3.0)),
    };
    let mut held = laid_out(2, "position:sticky;", false, vec![]);
    held.push(bar);
    let frame = describe_frame(&laid_out(1, "", false, held), None, &mut Fixed, false);
    let area = only_box(&frame);
    let Content::Children { pieces, .. } = &area.content else {
        panic!("a box with boxes inside");
    };
    let over = pieces[0]
        .style
        .split(';')
        .find_map(|part| part.strip_prefix("z-index:"));
    let over: usize = over.expect("the bar is lifted").parse().unwrap();
    assert!(over > lift_of(children(area)[0]));
}
