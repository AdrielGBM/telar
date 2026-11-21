//! What a document says about each box to a screen reader: the name, the language and what is hidden, as the attributes a browser builds its accessibility tree from. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use renderer_core::HeadingLevel;
use std::sync::Arc;

use geometry_core::Rect;
use renderer_core::{
    Color, DrawCommand, Element, ElementId, RenderBackend, Role, Semantics, TextStyle, Toggle,
    Value,
};
use telar_renderer_dom::DomRenderer;
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

fn document() -> web_sys::Document {
    web_sys::window()
        .and_then(|window| window.document())
        .expect("a document")
}

fn open(id: u64, semantics: Semantics) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(Element::new(
            ElementId(id),
            semantics,
            "width:40px;height:20px",
            Rect::new(0.0, 0.0, 40.0, 20.0),
        )),
    }
}

fn text(content: &str) -> DrawCommand {
    DrawCommand::Text {
        text: Arc::from(content),
        spans: None,
        rect: Rect::new(0.0, 0.0, 10.0, 20.0),
        style: Arc::new(TextStyle::new(14.0, Color::BLACK)),
    }
}

/// Renders `commands` into a fresh host inside a root element, returning the root's single child: the box the frame opened first.
fn rendered(commands: &[DrawCommand]) -> web_sys::Element {
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    renderer
        .render_frame(commands, None)
        .expect("the frame reconciled");
    host.first_element_child().expect("the frame drew a box")
}

fn attribute(node: &web_sys::Element, name: &str) -> Option<String> {
    node.get_attribute(name)
}

/// Split letters: the row carries the word as its name and language, and each letter is kept from being read on its own.
#[wasm_bindgen_test]
fn split_letters_are_one_named_word_with_hidden_letters() {
    let row = rendered(&[
        open(
            1,
            Semantics::group()
                .with_label("Hi")
                .with_lang(platform_core::locale_tag!("en")),
        ),
        open(2, Semantics::group().hidden_from_readers()),
        text("H"),
        DrawCommand::PopElement,
        open(3, Semantics::group().hidden_from_readers()),
        text("i"),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]);
    assert_eq!(attribute(&row, "aria-label").as_deref(), Some("Hi"));
    assert_eq!(attribute(&row, "lang").as_deref(), Some("en"));
    assert_eq!(
        attribute(&row, "role").as_deref(),
        Some("group"),
        "a plain div may not carry a name, so the named box says it is a group"
    );
    assert_eq!(attribute(&row, "aria-hidden"), None);
    let letters = row.child_nodes();
    assert_eq!(letters.length(), 2);
    for i in 0..letters.length() {
        let letter: web_sys::Element = letters
            .item(i)
            .expect("a letter")
            .dyn_into()
            .expect("a letter is an element");
        assert_eq!(attribute(&letter, "aria-hidden").as_deref(), Some("true"));
    }
}

/// A picture nobody named is decoration; a named one is an image with that name.
#[wasm_bindgen_test]
fn a_picture_is_read_only_when_it_is_named() {
    let unnamed = rendered(&[open(10, Semantics::drawing()), DrawCommand::PopElement]);
    assert_eq!(attribute(&unnamed, "aria-hidden").as_deref(), Some("true"));
    assert_eq!(attribute(&unnamed, "aria-label"), None);

    let named = rendered(&[
        open(11, Semantics::drawing().with_label("Company logo")),
        DrawCommand::PopElement,
    ]);
    assert_eq!(named.tag_name().to_lowercase(), "svg");
    assert_eq!(attribute(&named, "role").as_deref(), Some("img"));
    assert_eq!(
        attribute(&named, "aria-label").as_deref(),
        Some("Company logo")
    );
    assert_eq!(attribute(&named, "aria-hidden"), None);
}

/// An element that is its role keeps it: a named heading is still an `<h1>`, and only gains the name.
#[wasm_bindgen_test]
fn a_named_heading_stays_a_heading() {
    let heading = rendered(&[
        open(
            20,
            Semantics::of(Role::Heading(HeadingLevel::One)).with_label("Welcome"),
        ),
        text("W"),
        DrawCommand::PopElement,
    ]);
    assert_eq!(heading.tag_name().to_lowercase(), "h1");
    assert_eq!(attribute(&heading, "role"), None);
    assert_eq!(
        attribute(&heading, "aria-label").as_deref(),
        Some("Welcome")
    );
}

/// Taking the annotation away takes the attribute with it, so a box that stops being hidden is read again.
#[wasm_bindgen_test]
fn an_annotation_withdrawn_is_an_attribute_removed() {
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    let frame = |semantics: Semantics| [open(30, semantics), text("x"), DrawCommand::PopElement];
    renderer
        .render_frame(
            &frame(
                Semantics::group()
                    .hidden_from_readers()
                    .with_lang(platform_core::locale_tag!("ja")),
            ),
            None,
        )
        .expect("the frame reconciled");
    let node = host.first_element_child().expect("a box");
    assert_eq!(attribute(&node, "aria-hidden").as_deref(), Some("true"));
    renderer
        .render_frame(&frame(Semantics::group()), None)
        .expect("the frame reconciled");
    let node = host.first_element_child().expect("a box");
    assert_eq!(attribute(&node, "aria-hidden"), None);
    assert_eq!(attribute(&node, "lang"), None);
}

/// A place on the page is an element with that `id`, so `#name` in the address is a fragment the browser knows.
#[wasm_bindgen_test]
fn an_anchor_is_the_elements_id() {
    let place = rendered(&[
        open(40, Semantics::group().with_anchor("simulacion")),
        DrawCommand::PopElement,
    ]);
    assert_eq!(attribute(&place, "id").as_deref(), Some("simulacion"));
    let plain = rendered(&[open(41, Semantics::group()), DrawCommand::PopElement]);
    assert_eq!(attribute(&plain, "id"), None);
}

/// A state is written in the attribute ARIA has for the box's role, and a box whose role changes takes the old attribute away: a switch that becomes a toggle button stops saying it is checked.
#[wasm_bindgen_test]
fn a_state_follows_the_role_it_belongs_to() {
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    let frame = |role: Role, on: bool| {
        [
            open(
                50,
                Semantics::of(role).in_state(false, Some(Toggle::from(on)), false),
            ),
            text("x"),
            DrawCommand::PopElement,
        ]
    };
    renderer
        .render_frame(&frame(Role::Switch, true), None)
        .expect("the frame reconciled");
    let node = host.first_element_child().expect("a box");
    assert_eq!(attribute(&node, "role").as_deref(), Some("switch"));
    assert_eq!(attribute(&node, "aria-checked").as_deref(), Some("true"));
    assert_eq!(attribute(&node, "aria-pressed"), None);

    renderer
        .render_frame(&frame(Role::Button, false), None)
        .expect("the frame reconciled");
    let node = host.first_element_child().expect("a box");
    assert_eq!(node.tag_name().to_lowercase(), "button");
    assert_eq!(attribute(&node, "aria-pressed").as_deref(), Some("false"));
    assert_eq!(attribute(&node, "aria-checked"), None);

    renderer
        .render_frame(&frame(Role::Tab, true), None)
        .expect("the frame reconciled");
    let node = host.first_element_child().expect("a box");
    assert_eq!(attribute(&node, "aria-selected").as_deref(), Some("true"));
    assert_eq!(attribute(&node, "aria-pressed"), None);
}

/// A role said from outside the widget that made a box, as a component call's `role:` says it, is the element the box becomes over a plain group, and a control keeps the element its own role is.
#[wasm_bindgen_test]
fn a_role_said_from_outside_is_the_element_a_group_becomes_and_never_a_controls() {
    use layout_core::LayoutStyle;
    use ui_core::{
        Accessible, ComponentList, Container, StyledContainer, Text, WindowRoot, box_item,
    };

    ui_core::open_surface_text_metrics(std::sync::Arc::new(telar_renderer_dom::CanvasTextMetrics));
    let capturing = ui_tree::set_element_capture(true);
    ui_core::reset_layout_runtime();
    ui_core::set_surface_size(geometry_core::Size::new(400.0, 200.0));
    let words = |content: &'static str| {
        Text::new(
            move || content.to_string(),
            LayoutStyle::new(),
            || TextStyle::new(14.0, Color::BLACK),
        )
        .expect("the text builds")
    };
    let places = Container::new(LayoutStyle::new(), vec![box_item(words("Home"))])
        .expect("the column builds")
        .a11y_role(Role::Navigation);
    let title = words("Recent").a11y_role(Role::Heading(HeadingLevel::Two));
    let save = StyledContainer::new(
        LayoutStyle::new(),
        |_| renderer_core::RectStyle::default(),
        vec![box_item(words("Save"))],
    )
    .expect("the button builds")
    .control(Role::Button)
    .on_press(|| {})
    .a11y_role(Role::Navigation);
    let column = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(places), box_item(title), box_item(save)],
    )
    .expect("the column builds");
    let tree = ComponentList::new(WindowRoot::new(box_item(column)));
    ui_core::relayout_if_dirty();
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    renderer
        .render_frame(&tree.commands(), None)
        .expect("the frame reconciled");
    ui_tree::set_element_capture(capturing);

    let tags = |selector: &str| {
        host.query_selector(selector)
            .expect("a valid selector")
            .map(|node| node.text_content().unwrap_or_default())
    };
    assert_eq!(tags("nav").as_deref(), Some("Home"));
    assert_eq!(tags("h2").as_deref(), Some("Recent"));
    assert_eq!(tags("button").as_deref(), Some("Save"));
    assert_eq!(
        host.query_selector_all("nav")
            .expect("a valid selector")
            .length(),
        1,
        "the button is not made a navigation"
    );
}

/// A box that comes to be read by its name says it in front of what it holds and skips the words it draws; one whose name is taken away is read by its words again, with nothing left of the name.
#[wasm_bindgen_test]
fn a_name_said_in_place_of_the_words_follows_the_annotation() {
    let host: web_sys::HtmlElement = document()
        .create_element("div")
        .expect("a host element")
        .dyn_into()
        .expect("a div is an HTML element");
    document()
        .body()
        .expect("a body")
        .append_child(host.as_ref())
        .expect("the host went into the page");
    let mut renderer = DomRenderer::new(host.clone()).expect("a renderer on the host");
    let counter = |semantics: Semantics| {
        [
            open(60, semantics),
            open(61, Semantics::group()),
            text("3"),
            DrawCommand::PopElement,
            DrawCommand::PopElement,
        ]
    };
    let named = Semantics::group().with_label("3 unread comments");
    renderer
        .render_frame(&counter(named.clone()), None)
        .expect("the frame reconciled");
    let node = host.first_element_child().expect("a box");
    let spoken = node.first_element_child().expect("the name");
    assert!(spoken.has_attribute("data-telar-spoken"));
    assert_eq!(spoken.text_content().as_deref(), Some("3 unread comments"));
    let digit = spoken.next_element_sibling().expect("the digit's box");
    assert_eq!(attribute(&digit, "aria-hidden").as_deref(), Some("true"));
    assert_eq!(attribute(&node, "aria-label"), None);

    renderer
        .render_frame(&counter(Semantics::group()), None)
        .expect("the frame reconciled");
    let node = host.first_element_child().expect("a box");
    assert!(
        node.query_selector("[data-telar-spoken]")
            .ok()
            .flatten()
            .is_none()
    );
    assert!(
        node.query_selector("[aria-hidden]")
            .ok()
            .flatten()
            .is_none()
    );
    assert_eq!(node.text_content().as_deref(), Some("3"));

    renderer
        .render_frame(&counter(named), None)
        .expect("the frame reconciled");
    let node = host.first_element_child().expect("a box");
    assert_eq!(node.text_content().as_deref(), Some("3 unread comments3"));
    assert_eq!(attribute(&node, "aria-label"), None);
}

/// A checkbox standing for a set some of which are ticked reaches the document as `aria-checked="mixed"`.
#[wasm_bindgen_test]
fn a_mixed_checkbox_is_checked_mixed() {
    let checkbox = rendered(&[
        open(
            1,
            Semantics::of(Role::CheckBox)
                .with_label("Select all")
                .in_state(false, Some(Toggle::Mixed), false),
        ),
        DrawCommand::PopElement,
    ]);
    assert_eq!(attribute(&checkbox, "role").as_deref(), Some("checkbox"));
    assert_eq!(
        attribute(&checkbox, "aria-checked").as_deref(),
        Some("mixed")
    );
}

/// A field's description, its validity and a slider's words for its value reach the document as the attributes a browser reads them from.
#[wasm_bindgen_test]
fn a_fields_description_validity_and_value_words_reach_the_document() {
    let field = rendered(&[
        open(
            1,
            Semantics {
                description: Some(Arc::from("At least 8 characters")),
                invalid: true,
                required: true,
                readonly: true,
                busy: true,
                ..Semantics::of(Role::TextInput).with_label("Password")
            },
        ),
        DrawCommand::PopElement,
    ]);
    assert_eq!(
        attribute(&field, "aria-description").as_deref(),
        Some("At least 8 characters")
    );
    assert_eq!(attribute(&field, "aria-invalid").as_deref(), Some("true"));
    assert_eq!(attribute(&field, "aria-required").as_deref(), Some("true"));
    assert_eq!(attribute(&field, "aria-readonly").as_deref(), Some("true"));

    let slider = rendered(&[
        open(
            2,
            Semantics {
                value: Some(Value::Number {
                    reading: platform_core::NumericValue::new(1.0..=3.0, 2.0)
                        .expect("a reading within its range"),
                    text: Some(Arc::from("Medium")),
                }),
                ..Semantics::of(Role::Slider).with_label("Quality")
            },
        ),
        DrawCommand::PopElement,
    ]);
    assert_eq!(
        attribute(&slider, "aria-valuetext").as_deref(),
        Some("Medium")
    );
}

/// An alert reaches the document as a live region that interrupts.
#[wasm_bindgen_test]
fn an_alert_is_an_assertive_live_region() {
    let alert = rendered(&[
        open(1, Semantics::of(Role::Alert)),
        text("Could not save"),
        DrawCommand::PopElement,
    ]);
    assert_eq!(attribute(&alert, "role").as_deref(), Some("alert"));
    assert_eq!(attribute(&alert, "aria-live").as_deref(), Some("assertive"));
}
