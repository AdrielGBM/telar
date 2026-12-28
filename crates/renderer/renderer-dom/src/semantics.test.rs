//! What a document says about each box to a screen reader: the name, the language and what is hidden, as the attributes a browser builds its accessibility tree from. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use renderer_core::HeadingLevel;
use std::sync::Arc;

use geometry_core::Rect;
use renderer_core::{
    Color, DrawCommand, Element, ElementId, RenderBackend, Role, Semantics, TextStyle, Toggled,
    Utterance, Value,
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

/// A box that reads left to right inside a right-to-left page says so as `dir`, and the browser lays out and reads everything under it that way.
#[wasm_bindgen_test]
fn a_box_with_its_own_direction_is_read_in_it() {
    let island = rendered(&[
        open(
            1,
            Semantics {
                direction: Some(platform_core::Direction::Ltr),
                ..Semantics::group()
            },
        ),
        open(2, Semantics::group()),
        text("+56 9 1234 5678"),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]);
    assert_eq!(attribute(&island, "dir").as_deref(), Some("ltr"));
    let inner = island.first_element_child().expect("the inner box");
    assert_eq!(attribute(&inner, "dir"), None);
    let direction = web_sys::window()
        .and_then(|window| window.get_computed_style(&inner).ok().flatten())
        .and_then(|style| style.get_property_value("direction").ok());
    assert_eq!(direction.as_deref(), Some("ltr"));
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
        open(40, Semantics::group().with_page_anchor("simulacion")),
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
                Semantics::of(role).in_state(false, Some(Toggled::from(on)), false),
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

    ui_core::init_surface_text_metrics(std::sync::Arc::new(telar_renderer_dom::CanvasTextMetrics));
    let capturing = ui_tree::set_element_capture(true);
    ui_core::reset_layout_runtime();
    ui_core::set_surface_size(geometry_core::Size::new(400.0, 200.0));
    let (tree, _built) = ui_core::OwnedBuild::run(|| {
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
        .stop(Role::Button)
        .on_press(|_| {})
        .a11y_role(Role::Navigation);
        let column = Container::new(
            LayoutStyle::new().flex_column(),
            vec![box_item(places), box_item(title), box_item(save)],
        )
        .expect("the column builds");
        ComponentList::new(WindowRoot::new(box_item(column)))
    });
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
                .in_state(false, Some(Toggled::Mixed), false),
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

/// A reader announces what changes in a live region's text and not in its `aria-label`, so a named status that draws nothing says its name as its text; one that draws words keeps its name as a name.
#[wasm_bindgen_test]
fn a_status_drawing_nothing_says_its_name_as_its_text() {
    let quiet = rendered(&[
        open(1, Semantics::of(Role::Status).with_label("Position 2 of 4")),
        DrawCommand::PopElement,
    ]);
    assert_eq!(attribute(&quiet, "role").as_deref(), Some("status"));
    assert_eq!(attribute(&quiet, "aria-label"), None);
    assert_eq!(quiet.text_content().as_deref(), Some("Position 2 of 4"));

    let drawn = rendered(&[
        open(2, Semantics::of(Role::Status).with_label("Notifications")),
        text("Saved"),
        DrawCommand::PopElement,
    ]);
    assert_eq!(
        attribute(&drawn, "aria-label").as_deref(),
        Some("Notifications")
    );
}

/// The name a document gives `node` from what it holds, by the steps a browser was seen to take over the elements a frame writes: an element hidden from readers says nothing, a range with a reading says it, one given an `aria-label` says that in place of what it holds, one a browser does not look into while naming from content says nothing more, and a text says its words, each piece joined by a space.
fn named_from_content(node: &web_sys::Node, name: &mut String) {
    if let Some(element) = node.dyn_ref::<web_sys::Element>() {
        if attribute(element, "aria-hidden").as_deref() == Some("true") {
            return;
        }
        if let Some(reading) = range_reading(element) {
            push_words(name, &reading);
            return;
        }
        if let Some(label) = attribute(element, "aria-label") {
            push_words(name, &label);
            return;
        }
        if !looked_into(element) {
            return;
        }
    }
    if node.node_type() == web_sys::Node::TEXT_NODE {
        push_words(name, &node.text_content().unwrap_or_default());
        return;
    }
    let children = node.child_nodes();
    for i in 0..children.length() {
        if let Some(child) = children.item(i) {
            named_from_content(&child, name);
        }
    }
}

fn range_reading(element: &web_sys::Element) -> Option<String> {
    let role = attribute(element, "role")?;
    if !matches!(
        role.as_str(),
        "progressbar" | "meter" | "slider" | "spinbutton" | "separator"
    ) {
        return None;
    }
    attribute(element, "aria-valuetext").or_else(|| attribute(element, "aria-valuenow"))
}

/// Whether a browser looks inside `element` while naming a box from what it holds: not inside a landmark, a form, an article, a group, a structure a person steps into, a row, a live region or a progress bar, but inside a `<footer>`, a `<section>` with no name and a list.
fn looked_into(element: &web_sys::Element) -> bool {
    let tag = element.tag_name().to_ascii_lowercase();
    if matches!(
        tag.as_str(),
        "header" | "nav" | "main" | "aside" | "search" | "article" | "form"
    ) {
        return false;
    }
    !attribute(element, "role").is_some_and(|role| {
        matches!(
            role.as_str(),
            "group"
                | "dialog"
                | "alertdialog"
                | "tablist"
                | "tabpanel"
                | "radiogroup"
                | "menu"
                | "listbox"
                | "tree"
                | "grid"
                | "row"
                | "toolbar"
                | "menubar"
                | "status"
                | "log"
                | "alert"
                | "progressbar"
                | "meter"
                | "separator"
        )
    })
}

fn push_words(name: &mut String, words: &str) {
    let words = words.trim();
    if words.is_empty() {
        return;
    }
    if !name.is_empty() {
        name.push(' ');
    }
    name.push_str(words);
}

fn content_name(node: &web_sys::Element) -> String {
    let mut name = String::new();
    let children = node.child_nodes();
    for i in 0..children.length() {
        if let Some(child) = children.item(i) {
            named_from_content(&child, &mut name);
        }
    }
    name
}

fn words(content: &'static str) -> ui_core::Text {
    ui_core::Text::new(
        move || content.to_string(),
        layout_core::LayoutStyle::new(),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .expect("the text builds")
}

fn button(caption: &'static str) -> ui_core::StyledContainer {
    ui_core::StyledContainer::new(
        layout_core::LayoutStyle::new(),
        |_| renderer_core::RectStyle::default(),
        vec![ui_core::box_item(words(caption))],
    )
    .expect("the button builds")
    .stop(Role::Button)
    .on_press(|_| {})
}

fn boxed(role: Role, held: Vec<Box<dyn ui_core::LayoutItem>>) -> ui_core::Container {
    ui_core::Container::new(layout_core::LayoutStyle::new().flex_row(), held)
        .expect("the box builds")
        .role(role)
}

/// A column of what `build` makes, rendered into a document and read as a snapshot from the same frame: the element the document holds it in, and the snapshot's nodes.
fn rendered_and_read(
    build: impl FnOnce() -> Vec<Box<dyn ui_core::LayoutItem>>,
) -> (
    web_sys::HtmlElement,
    Vec<platform_core::accessibility::AccessNode>,
) {
    use ui_core::{ComponentList, Container, WindowRoot, box_item};

    ui_core::init_surface_text_metrics(std::sync::Arc::new(telar_renderer_dom::CanvasTextMetrics));
    let capturing = ui_tree::set_element_capture(true);
    ui_core::reset_layout_runtime();
    ui_core::focus::clear();
    ui_core::set_surface_size(geometry_core::Size::new(400.0, 300.0));
    let (mut tree, _built) = ui_core::OwnedBuild::run(|| {
        let column = Container::new(layout_core::LayoutStyle::new().flex_column(), build())
            .expect("the column builds");
        ComponentList::new(WindowRoot::new(box_item(column)))
    });
    tree.on_event(&platform_core::Event::WindowResized {
        width: 400,
        height: 300,
    });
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
    let commands = tree.commands();
    renderer
        .render_frame(&commands, None)
        .expect("the frame reconciled");
    let nodes = ui_core::accessibility::snapshot(&commands);
    ui_tree::set_element_capture(capturing);
    (host, nodes)
}

fn named(nodes: &[platform_core::accessibility::AccessNode], role: fn(&Role) -> bool) -> Vec<&str> {
    nodes
        .iter()
        .filter(|node| role(&node.role))
        .map(|node| node.name.as_str())
        .collect()
}

fn in_document(host: &web_sys::HtmlElement, selector: &str) -> Vec<web_sys::Element> {
    let found = host.query_selector_all(selector).expect("a valid selector");
    (0..found.length())
        .filter_map(|i| found.item(i))
        .map(|node| node.dyn_into().expect("an element"))
        .collect()
}

fn is_heading(role: &Role) -> bool {
    matches!(role, Role::Heading(_))
}

/// A heading holding a control comes out of the document named as every other target names it: by the control's name, its words or the name it was given, among the heading's own words. The heading carries no name of its own for it, nothing in it is hidden, and the control is still an element of its own inside it, under its own name.
#[wasm_bindgen_test]
fn a_heading_holding_a_control_is_named_in_the_document_as_on_every_target() {
    use ui_core::{Accessible, box_item};

    let (host, nodes) = rendered_and_read(|| {
        vec![
            box_item(boxed(
                Role::Heading(HeadingLevel::Three),
                vec![box_item(button("Shipping"))],
            )),
            box_item(boxed(
                Role::Heading(HeadingLevel::Three),
                vec![box_item(button("Billing").a11y_label(|| "Billing address"))],
            )),
            box_item(boxed(
                Role::Heading(HeadingLevel::Two),
                vec![box_item(words("Orders")), box_item(button("Edit"))],
            )),
        ]
    });

    let headings = in_document(&host, "h2, h3");
    let buttons = in_document(&host, "h2 button, h3 button");
    let own_name = |node: &web_sys::Element| {
        attribute(node, "aria-label").unwrap_or_else(|| content_name(node))
    };

    let heading_names = named(&nodes, is_heading);
    assert_eq!(
        heading_names,
        ["Shipping", "Billing address", "Orders Edit"]
    );
    assert!(
        headings
            .iter()
            .all(|heading| attribute(heading, "aria-label").is_none()),
        "a heading is named by what it holds, not by a name of its own"
    );
    assert_eq!(
        headings.iter().map(content_name).collect::<Vec<_>>(),
        heading_names
    );
    let button_names = named(&nodes, |role| *role == Role::Button);
    assert_eq!(button_names, ["Shipping", "Billing address", "Edit"]);
    assert_eq!(
        buttons.iter().map(own_name).collect::<Vec<_>>(),
        button_names
    );
}

/// A heading comes out of the document named as every other target names it past the boxes inside it: a named box read as its name in place of its words still lets its controls through, one that draws no words is its name alone, a toolbar, a landmark or a group of controls adds nothing of what it holds, a section and a list are looked into, a progress bar says its reading, and a heading inside another is part of its name.
#[wasm_bindgen_test]
fn a_heading_holding_named_boxes_and_toolbars_is_named_in_the_document_as_on_every_target() {
    use ui_core::{Accessible, box_item};

    let bar = |filled: f64| {
        ui_core::StyledContainer::new(
            layout_core::LayoutStyle::new().width(40.0).height(8.0),
            |_| renderer_core::RectStyle::default(),
            vec![],
        )
        .expect("the bar builds")
        .role(Role::ProgressBar)
        .valued(move || platform_core::NumericValue::new(0.0..=100.0, filled).ok())
    };
    let (host, nodes) = rendered_and_read(|| {
        vec![
            box_item(boxed(
                Role::Heading(HeadingLevel::Two),
                vec![
                    box_item(words("Inbox")),
                    box_item(
                        boxed(
                            Role::Group,
                            vec![box_item(words("3")), box_item(button("Open"))],
                        )
                        .a11y_label(|| "3 unread"),
                    ),
                    box_item(words("today")),
                ],
            )),
            box_item(boxed(
                Role::Heading(HeadingLevel::Two),
                vec![
                    box_item(words("Orders")),
                    box_item(
                        boxed(
                            Role::Group,
                            vec![box_item(button("Edit")), box_item(button("Delete"))],
                        )
                        .a11y_label(|| "Actions"),
                    ),
                ],
            )),
            box_item(boxed(
                Role::Heading(HeadingLevel::Two),
                vec![
                    box_item(words("Orders")),
                    box_item(boxed(Role::Toolbar, vec![box_item(button("Edit"))])),
                    box_item(boxed(Role::Navigation, vec![box_item(words("Places"))])),
                    box_item(boxed(Role::NamedGroup, vec![box_item(button("Pick"))])),
                    box_item(boxed(Role::Section, vec![box_item(words("this"))])),
                    box_item(boxed(Role::List, vec![box_item(words("week"))])),
                ],
            )),
            box_item(boxed(
                Role::Heading(HeadingLevel::Two),
                vec![
                    box_item(words("Upload")),
                    box_item(bar(40.0)),
                    box_item(bar(70.0).a11y_label(|| "Sync")),
                ],
            )),
            box_item(boxed(
                Role::Heading(HeadingLevel::Two),
                vec![
                    box_item(words("Release")),
                    box_item(boxed(
                        Role::Heading(HeadingLevel::Three),
                        vec![box_item(words("notes"))],
                    )),
                ],
            )),
        ]
    });

    let heading_names = named(&nodes, is_heading);
    assert_eq!(
        heading_names,
        [
            "Inbox 3 unread Open today",
            "Orders Actions",
            "Orders this week",
            "Upload 40 70",
            "Release notes",
            "notes"
        ]
    );
    assert_eq!(
        in_document(&host, "h2, h3")
            .iter()
            .map(content_name)
            .collect::<Vec<_>>(),
        heading_names
    );
}

/// A reader is told of words added to a live region, so a status saying its words again holds them in a new element in place of the one it had, and a frame drawn again at the same saying keeps it.
#[wasm_bindgen_test]
fn a_status_saying_its_words_again_holds_them_in_a_new_element() {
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
    let mut said = |count: u32| {
        let mut status = Semantics::of(Role::Status).with_label("Position 4 of 4");
        status.utterance = Some(Utterance::from_count(count));
        renderer
            .render_frame(&[open(1, status), DrawCommand::PopElement], None)
            .expect("the frame reconciled");
        let status = host
            .first_element_child()
            .expect("the status has an element");
        let words = status
            .first_element_child()
            .expect("the status holds its words");
        (status, words)
    };

    let (status, first) = said(0);
    let (_, drawn_again) = said(0);
    let (_, again) = said(1);

    assert!(drawn_again.is_same_node(Some(&first)));
    assert!(!again.is_same_node(Some(&first)));
    assert_eq!(again.text_content().as_deref(), Some("Position 4 of 4"));
    assert_eq!(status.text_content().as_deref(), Some("Position 4 of 4"));
    assert_eq!(status.child_element_count(), 1);
    host.remove();
}

/// A dialog in a modeless layer comes out of the document as a dialog that does not say it is modal, and nothing of the page beside it is made inert: a reader and the keyboard still reach the page.
#[wasm_bindgen_test]
fn a_dialog_in_a_modeless_layer_is_not_modal_and_leaves_the_page_reachable() {
    use ui_core::{Accessible, Modality, Overlay, PressAway, box_item};

    let (host, nodes) = rendered_and_read(|| {
        let panel = ui_core::StyledContainer::new(
            layout_core::LayoutStyle::new().flex_column(),
            |_| renderer_core::RectStyle::default(),
            vec![box_item(button("Apply"))],
        )
        .expect("the panel builds")
        .role(Role::Dialog)
        .a11y_label(|| "Filters");
        let layer = Overlay::dismissable(
            layout_core::LayoutStyle::new(),
            |_: ui_core::CloseRequest| {},
            Modality::Modeless,
            PressAway::Holds,
            || Ok(vec![box_item(panel)]),
        )
        .expect("the layer builds");
        vec![box_item(button("Search")), box_item(layer)]
    });

    let dialogs = in_document(&host, "[role=\"dialog\"]");
    let [dialog] = &dialogs[..] else {
        panic!("one dialog in the document");
    };
    assert_eq!(attribute(dialog, "aria-label").as_deref(), Some("Filters"));
    assert_eq!(attribute(dialog, "aria-modal"), None);
    assert!(
        in_document(&host, "[inert]").is_empty(),
        "nothing is shut out"
    );
    let mut heard = named(&nodes, |role| *role == Role::Button);
    heard.sort_unstable();
    assert_eq!(
        heard,
        ["Apply", "Search"],
        "the page is heard beside the layer"
    );
    host.remove();
}
