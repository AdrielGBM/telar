use geometry_core::Transform;
use renderer_core::HeadingLevel;
use std::num::NonZeroU32;
use std::sync::Arc;

use layout_core::NodeId;
use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Toggled, Value};
use renderer_core::{RectStyle, TextStyle};

use super::*;
use crate::OwnedBuild;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::text::Text;

fn text_at(text: &str, rect: Rect) -> DrawCommand {
    DrawCommand::Text {
        spans: None,
        text: Arc::from(text),
        rect,
        style: Arc::new(TextStyle::new(12.0, renderer_core::Color::BLACK)),
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, w, h)
}

/// A button built the ordinary way is announced with the label it draws — nobody wrote an accessible name for it, and that is the point: a second copy of the text is a second thing to keep true.
#[test]
fn a_control_is_named_by_the_text_it_draws() {
    reset_layout_runtime();
    focus::clear();
    let label = Text::new(
        || "Save".to_string(),
        LayoutStyle::new().width(40.0).height(16.0),
        || TextStyle::new(12.0, renderer_core::Color::BLACK),
    )
    .unwrap();
    let button = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_r| RectStyle::default(),
        vec![box_item(label)],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(button)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let nodes = snapshot(&[text_at("Save", rect(10.0, 5.0, 40.0, 16.0))]);
    let button = nodes
        .iter()
        .find(|n| n.id.is_some())
        .expect("the button is exposed");
    assert_eq!(button.name, "Save");
    assert_eq!(button.role, Role::Button);
    assert!(
        button.enabled,
        "a control is exposed enabled unless it says otherwise"
    );
}

/// Text belonging to no control is content, not noise. A reader handed only the buttons cannot say what the buttons are for.
#[test]
fn text_outside_any_control_is_still_announced() {
    reset_layout_runtime();
    focus::clear();
    let nodes = snapshot(&[text_at("Delete everything?", rect(0.0, 0.0, 200.0, 20.0))]);
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].role, Role::Label);
    assert_eq!(nodes[0].name, "Delete everything?");
    assert_eq!(nodes[0].id, None);
}

/// Nesting: the label goes to the smallest control that contains it, so a button inside a card is named by its own text rather than by everything the card happens to hold.
#[test]
fn a_label_belongs_to_the_smallest_control_around_it() {
    let outer = rect(0.0, 0.0, 200.0, 100.0);
    let inner = rect(10.0, 10.0, 50.0, 20.0);
    assert!(
        contains(outer, inner),
        "the outer box encloses the inner one"
    );
    assert!(
        contains(inner, rect(20.0, 15.0, 10.0, 8.0)),
        "and the inner one encloses the label"
    );
    assert!(
        !contains(inner, rect(120.0, 15.0, 10.0, 8.0)),
        "a label to the side of it is not inside"
    );
    assert!(
        area(inner) < area(outer),
        "the inner box is the smaller of the two, so the label is its"
    );
}

/// A value control that reports only its role has not said the one thing it exists to report: a slider announced as "Volume, slider" leaves the number — the whole content of the control — unsaid.
#[test]
fn a_valued_control_reports_where_it_stands() {
    reset_layout_runtime();
    focus::clear();
    let track = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Slider)
    .valued(|| platform_core::NumericValue::new(0.0..=1.0, 0.25).ok());
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(track)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let nodes = snapshot(&[]);
    let slider = nodes.iter().find(|n| n.id.is_some()).expect("exposed");
    let value = slider
        .value
        .as_ref()
        .and_then(Value::reading)
        .expect("a slider carries a number");
    assert_eq!(value.now(), 0.25);
    assert_eq!((value.min(), value.max()), (0.0, 1.0));
}

/// `toggled` was populated only through `labeled_control`, so a tab never said it was the selected one.
#[test]
fn a_control_that_carries_a_state_reports_it() {
    reset_layout_runtime();
    focus::clear();
    let tab = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Tab)
    .toggled(|| true);
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(tab)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let nodes = snapshot(&[]);
    let tab = nodes.iter().find(|n| n.id.is_some()).expect("exposed");
    assert_eq!(tab.toggled, Some(Toggled::On));
}

#[test]
fn a_tree_row_reports_its_check_beside_its_selection() {
    reset_layout_runtime();
    focus::clear();
    let row = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::TreeItem)
    .toggled(|| true)
    .checked(|| Toggled::Mixed);
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(row)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let nodes = snapshot(&[]);
    let row = nodes.iter().find(|n| n.id.is_some()).expect("exposed");
    assert_eq!(row.toggled, Some(Toggled::On));
    assert_eq!(row.checked, Some(Toggled::Mixed));
    assert_eq!(row.is_checked(), Some(Toggled::Mixed));
}

/// The reading order a reader walks is the order things sit on screen, not the order they were built — which is what tab order is, and stays.
#[test]
fn nodes_come_back_in_reading_order() {
    reset_layout_runtime();
    focus::clear();
    let nodes = snapshot(&[
        text_at("second", rect(0.0, 40.0, 50.0, 16.0)),
        text_at("first", rect(0.0, 10.0, 50.0, 16.0)),
        text_at("third", rect(60.0, 40.0, 50.0, 16.0)),
    ]);
    let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, vec!["first", "second", "third"]);
}

fn open(node: NodeId, bounds: Rect) -> DrawCommand {
    DrawCommand::PushElement {
        element: Arc::new(renderer_core::Element::new(
            renderer_core::ElementId(node.into()),
            renderer_core::Semantics::group(),
            "",
            bounds,
        )),
    }
}

fn letter(c: &'static str) -> Text {
    Text::new(
        move || c.to_string(),
        LayoutStyle::new().width(10.0).height(16.0),
        || TextStyle::new(12.0, renderer_core::Color::BLACK),
    )
    .unwrap()
}

/// Split letters: the row is read as the word it spells, once, and none of the letters is read on its own.
#[test]
fn a_named_box_over_hidden_letters_reads_as_one_word() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let h = letter("H").a11y_hidden();
    let i = letter("i").a11y_hidden();
    let (h_node, i_node) = (h.layout_node(), i.layout_node());
    let word = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(h), box_item(i)],
    )
    .unwrap()
    .a11y_label(|| "Hi")
    .lang(|| i18n_core::locale_tag!("en"));
    compute_layout(
        word.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let frame = [
        open(word.layout_node(), rect(0.0, 0.0, 20.0, 16.0)),
        open(h_node, rect(0.0, 0.0, 10.0, 16.0)),
        text_at("H", rect(0.0, 0.0, 10.0, 16.0)),
        DrawCommand::PopElement,
        open(i_node, rect(10.0, 0.0, 10.0, 16.0)),
        text_at("i", rect(10.0, 0.0, 10.0, 16.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ];
    let nodes = snapshot(&frame);
    assert_eq!(nodes.len(), 1, "one word, not a word and its letters");
    assert_eq!(nodes[0].name, "Hi");
    assert_eq!(nodes[0].role, Role::Label);
    assert_eq!(nodes[0].lang, Some(i18n_core::locale_tag!("en")));
    assert_eq!(platform_core::accessibility::transcript(&nodes), "Hi");
}

/// A language reaches everything under the box that said it, and a nearer one wins.
#[test]
fn a_language_reaches_the_text_beneath_it() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let quote = letter("Hola").lang(|| i18n_core::locale_tag!("es"));
    let quote_node = quote.layout_node();
    let page = Container::new(LayoutStyle::new(), vec![box_item(quote)])
        .unwrap()
        .lang(|| i18n_core::locale_tag!("en"));
    let frame = [
        open(page.layout_node(), rect(0.0, 0.0, 100.0, 40.0)),
        text_at("Hello", rect(0.0, 0.0, 40.0, 16.0)),
        open(quote_node, rect(0.0, 20.0, 40.0, 16.0)),
        text_at("Hola", rect(0.0, 20.0, 40.0, 16.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ];
    let nodes = snapshot(&frame);
    let lang_of = |name: &str| {
        nodes
            .iter()
            .find(|n| n.name == name)
            .and_then(|n| n.lang.clone())
    };
    assert_eq!(lang_of("Hello"), Some(i18n_core::locale_tag!("en")));
    assert_eq!(lang_of("Hola"), Some(i18n_core::locale_tag!("es")));
}

/// A control the application named is announced by that name, and not by the glyph it draws.
#[test]
fn a_named_control_is_not_renamed_by_its_icon() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let close = StyledContainer::new(
        LayoutStyle::new().width(30.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
    .a11y_label(|| "Close");
    let node = close.layout_node();
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(close)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let nodes = snapshot(&[
        open(node, rect(0.0, 0.0, 30.0, 30.0)),
        text_at("×", rect(5.0, 5.0, 20.0, 20.0)),
        DrawCommand::PopElement,
    ]);
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].name, "Close");
    assert_eq!(nodes[0].role, Role::Button);
    assert_eq!(
        platform_core::accessibility::transcript(&nodes),
        "Close, button"
    );
}

/// A control inside a hidden box is not offered to a reader either: hiding takes the subtree.
#[test]
fn a_hidden_box_takes_its_controls_with_it() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let button = StyledContainer::new(
        LayoutStyle::new().width(30.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let button_node = button.layout_node();
    let decoration = Container::new(LayoutStyle::new(), vec![box_item(button)])
        .unwrap()
        .a11y_hidden();
    compute_layout(
        decoration.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let nodes = snapshot(&[
        open(decoration.layout_node(), rect(0.0, 0.0, 30.0, 30.0)),
        open(button_node, rect(0.0, 0.0, 30.0, 30.0)),
        text_at("Go", rect(0.0, 0.0, 30.0, 30.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]);
    assert!(
        nodes.is_empty(),
        "nothing under a hidden box is read: {nodes:?}"
    );
}

/// A picture is read only when it is named, and then as an image.
#[test]
fn a_named_picture_is_read_as_an_image() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let logo = letter("").a11y_label(|| "Company logo");
    let node = logo.layout_node();
    compute_layout(
        node,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let picture = DrawCommand::Image {
        data: Arc::new(
            renderer_core::ImageData::new(vec![0; 4], 1, 1).expect("the pixels fill the image"),
        ),
        rect: rect(0.0, 0.0, 10.0, 16.0),
        raster: renderer_core::Raster::Smooth,
        fill: renderer_core::ImageFill::Stretch,
    };
    let nodes = snapshot(&[
        open(node, rect(0.0, 0.0, 10.0, 16.0)),
        picture,
        DrawCommand::PopElement,
    ]);
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].role, Role::Drawing);
    assert_eq!(
        platform_core::accessibility::transcript(&nodes),
        "Company logo, image"
    );
}

/// A link run inside a paragraph is announced as a link of its own, named by its words and carrying where it goes, after the paragraph that holds it.
#[test]
fn a_link_run_is_a_link_after_its_paragraph() {
    reset_layout_runtime();
    let spans: Arc<[renderer_core::Span]> = Arc::from(vec![
        renderer_core::Span::new(9..13, renderer_core::Declared::default())
            .linking_to(platform_core::Destination::external("https://example.com").unwrap()),
    ]);
    let nodes = snapshot(&[DrawCommand::Text {
        spans: Some(spans),
        text: Arc::from("Meet the team today"),
        rect: rect(0.0, 0.0, 200.0, 20.0),
        style: Arc::new(TextStyle::new(12.0, renderer_core::Color::BLACK)),
    }]);
    let described: Vec<(Role, &str)> = nodes
        .iter()
        .map(|node| (node.role.clone(), node.name.as_str()))
        .collect();
    assert_eq!(
        described,
        [
            (Role::Label, "Meet the team today"),
            (
                Role::Link(Link::to(
                    platform_core::Destination::external("https://example.com").unwrap()
                )),
                "team"
            ),
        ]
    );
}

/// A raster target draws a label in its own box's space and moves it into place with a matrix, so the label is read where the matrix puts it. Read where it was drawn, every label sat at the window's corner and no control was named by its text.
#[test]
fn a_label_moved_into_place_by_a_matrix_names_its_control() {
    reset_layout_runtime();
    focus::clear();
    let pad = Container::new(LayoutStyle::new().height(100.0), vec![]).unwrap();
    let button = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(pad), box_item(button)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let frame = [
        DrawCommand::PushMatrix {
            transform: Transform::translate(10.0, 105.0),
        },
        text_at("Save", rect(0.0, 0.0, 40.0, 16.0)),
        DrawCommand::PopMatrix,
    ];
    assert!(frame.iter().all(is_read), "the runner keeps the matrices");
    let nodes = snapshot(&frame);
    let button = nodes
        .iter()
        .find(|n| n.id.is_some())
        .expect("the button is exposed");
    assert_eq!(button.name, "Save");
}

/// A tree keeps focus while its cursor walks the rows, so the snapshot names the row the cursor is on; a cursor on something the snapshot does not carry names nothing.
#[test]
fn a_focused_tree_names_the_row_its_cursor_rests_on() {
    reset_layout_runtime();
    focus::clear();
    let row = || {
        StyledContainer::new(
            LayoutStyle::new().width(100.0).height(20.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .presented(Role::TreeItem, || {})
    };
    let (first, second) = (row(), row());
    let rows = [first.focus_id().unwrap(), second.focus_id().unwrap()];
    let elsewhere = focus::next_id();
    focus::register_as(elsewhere, focus::FocusKind::Widget);
    let cursor = reactive_core::signal(rows[1]);
    let tree = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(first), box_item(second)],
    )
    .unwrap()
    .stop(Role::Tree)
    .active_descendant(move || Some(cursor.get()));
    let tree_id = tree.focus_id().unwrap();
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(tree)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    focus::request(tree_id);

    let tree_node = |nodes: &[AccessNode]| {
        nodes
            .iter()
            .find(|n| n.role == Role::Tree)
            .cloned()
            .expect("the tree is exposed")
    };
    let nodes = snapshot(&[]);
    let said = tree_node(&nodes);
    assert!(said.focused, "focus stays on the tree");
    assert_eq!(said.active_descendant, Some(AccessId::own(rows[1])));
    let read = platform_core::accessibility::transcript(&nodes);
    assert!(
        read.ends_with("\ntreeitem, focused") && !read.contains("tree, focused"),
        "a reader says the row is focused, not the tree: {read:?}"
    );

    cursor.set(elsewhere);
    assert_eq!(tree_node(&snapshot(&[])).active_descendant, None);
    focus::clear();
}

/// An open combobox keeps focus and names the list it opened, which is somewhere else on the screen; a list that is gone is named by nobody.
#[test]
fn a_combobox_names_the_list_it_controls() {
    reset_layout_runtime();
    focus::clear();
    let list = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(40.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .presented(Role::ListBox, || {});
    let list_id = list.focus_id().unwrap();
    let gone = focus::next_id();
    let target = reactive_core::signal(list_id);
    let combobox = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::ComboBox)
    .controls(move || Some(target.get()));
    let combobox_id = combobox.focus_id().unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(combobox), box_item(list)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    focus::request(combobox_id);

    let combobox = |nodes: &[AccessNode]| {
        nodes
            .iter()
            .find(|n| n.role == Role::ComboBox)
            .cloned()
            .expect("the combobox is exposed")
    };
    assert_eq!(
        combobox(&snapshot(&[])).controls,
        Some(AccessId::own(list_id))
    );
    target.set(gone);
    assert_eq!(combobox(&snapshot(&[])).controls, None);
    focus::clear();
}

/// The list a select opens is that select's choices: with no name of its own, it is called what the select is called.
#[test]
fn a_list_with_no_name_of_its_own_is_called_what_the_combobox_controlling_it_is() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let list = |named: bool| {
        let list = StyledContainer::new(
            LayoutStyle::new().width(100.0).height(40.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .presented(Role::ListBox, || {});
        let id = list.focus_id().unwrap();
        let list: Box<dyn LayoutItem> = match named {
            true => box_item(list.a11y_label(|| "Choices")),
            false => box_item(list),
        };
        (list, id)
    };
    let combobox = |controlled: focus::FocusId| {
        StyledContainer::new(
            LayoutStyle::new().width(100.0).height(20.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .stop(Role::ComboBox)
        .controls(move || Some(controlled))
        .a11y_label(|| "Size")
    };
    let (unnamed, unnamed_id) = list(false);
    let (named, named_id) = list(true);
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![
            box_item(combobox(unnamed_id)),
            unnamed,
            box_item(combobox(named_id)),
            named,
        ],
    )
    .unwrap();
    let nodes = snapshot_of(root);
    assert_eq!(names_of(&nodes, Role::ListBox), ["Size", "Choices"]);
    focus::clear();
}

/// The menu a menu button opens is that button's, as the menu a submenu row opens is that row's: with no name of its own, it is called what the control opening it is, a control that opens no menu naming nothing.
#[test]
fn a_menu_with_no_name_of_its_own_is_called_what_the_control_opening_it_is() {
    reset_layout_runtime();
    focus::clear();
    let menu = || {
        let menu = StyledContainer::new(
            LayoutStyle::new().width(100.0).height(40.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .stop(Role::Menu);
        let id = menu.focus_id().unwrap();
        (menu, id)
    };
    let opener = |controlled: focus::FocusId, popup: Option<focus::HasPopup>| {
        let button = StyledContainer::new(
            LayoutStyle::new().flex_row(),
            |_r| RectStyle::default(),
            vec![box_item(words("File"))],
        )
        .unwrap()
        .stop(Role::Button)
        .on_press(|_| {})
        .controls(move || Some(controlled));
        match popup {
            Some(popup) => button.has_popup(popup),
            None => button,
        }
    };
    let (opened, opened_id) = menu();
    let (beside, beside_id) = menu();
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![
            box_item(opener(opened_id, Some(focus::HasPopup::Menu))),
            box_item(opened),
            box_item(opener(beside_id, None)),
            box_item(beside),
        ],
    )
    .unwrap();
    let nodes = snapshot_of(root);
    assert_eq!(names_of(&nodes, Role::Menu), ["File", ""]);
    focus::clear();
}

/// A scroll area places its content in a space of its own and moves it by the scroll offset, so a control inside one is reported where it is drawn: in window space, the same space its label is read in.
#[test]
fn a_control_inside_a_scrolled_area_is_named_where_it_is_drawn() {
    use crate::scroll_area::LayoutScrollArea;
    reset_layout_runtime();
    focus::clear();
    let label = Text::new(
        || "Save".to_string(),
        LayoutStyle::new().width(40.0).height(16.0),
        || TextStyle::new(12.0, renderer_core::Color::BLACK),
    )
    .unwrap();
    let button = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_r| RectStyle::default(),
        vec![box_item(label)],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let spacer = Container::new(LayoutStyle::new().height(300.0), vec![]).unwrap();
    let content = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(spacer), box_item(button)],
    )
    .unwrap();
    let (offset_x, offset_y) = (reactive_core::signal(0.0f32), reactive_core::signal(0.0f32));
    let scroll = LayoutScrollArea::new_keeping(
        LayoutStyle::new().width(200.0).height(100.0),
        (offset_x, offset_y),
        |_| Ok(box_item(content)),
    )
    .unwrap();
    let header = Container::new(LayoutStyle::new().height(50.0), vec![]).unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column().pad_left(20.0),
        vec![box_item(header), box_item(scroll)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    offset_y.set(250.0);
    let tree = ui_tree::ComponentList::new(root);

    let nodes = snapshot(&tree.commands());
    let button = nodes
        .iter()
        .find(|n| n.id.is_some())
        .expect("the button is exposed");
    assert_eq!(
        button.name, "Save",
        "the label it draws is inside it on screen"
    );
    assert_eq!(button.rect, rect(20.0, 100.0, 80.0, 30.0));
}

fn drawn_tab(caption: &'static str) -> StyledContainer {
    drawing(caption).stop(Role::Tab)
}

fn drawing(caption: &'static str) -> StyledContainer {
    let words = Text::new(
        move || caption.to_string(),
        LayoutStyle::new().width(50.0).height(20.0),
        || TextStyle::new(12.0, renderer_core::Color::BLACK),
    )
    .unwrap();
    StyledContainer::new(
        LayoutStyle::new().pad(5.0),
        |_r| RectStyle::default(),
        vec![box_item(words)],
    )
    .unwrap()
}

/// A box with no role named `name` around `items`.
fn named_box(name: &'static str, items: Vec<Box<dyn LayoutItem>>) -> Container {
    use crate::annotation::Accessible;
    Container::new(LayoutStyle::new().flex_row(), items)
        .unwrap()
        .a11y_label(move || name)
}

fn node_of(nodes: &[AccessNode], role: Role) -> &AccessNode {
    nodes
        .iter()
        .find(|n| n.role == role)
        .unwrap_or_else(|| panic!("a {role:?} is read: {nodes:?}"))
}

fn snapshot_of(root: Container) -> Vec<AccessNode> {
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    snapshot(&ui_tree::ComponentList::new(root).commands())
}

fn names_of(nodes: &[AccessNode], role: Role) -> Vec<&str> {
    nodes
        .iter()
        .filter(|n| n.role == role)
        .map(|n| n.name.as_str())
        .collect()
}

fn read_on_its_own(nodes: &[AccessNode], name: &str) -> bool {
    nodes.iter().any(|n| n.id.is_none() && n.name == name)
}

/// `beside` laid over the end of `control`, in the box holding both.
fn over_the_end_of(control: Box<dyn LayoutItem>, beside: Box<dyn LayoutItem>) -> Container {
    let over = Container::new(
        LayoutStyle::new().absolute().inset_top(0.0).inset_end(0.0),
        vec![beside],
    )
    .unwrap();
    Container::new(
        LayoutStyle::new().flex_column().width(300.0),
        vec![control, box_item(over)],
    )
    .unwrap()
}

/// A count laid over the end of a row that has a name of its own is no word of that name, and is read after the row.
#[test]
fn what_is_drawn_over_a_named_control_is_read_beside_it() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let row = drawing("Drafts").stop(Role::Button).a11y_label(|| "Drafts");
    let count = named_box("3 unread", vec![box_item(caption("3"))]);
    let nodes = snapshot_of(over_the_end_of(box_item(row), box_item(count)));
    assert_eq!(names_of(&nodes, Role::Button), ["Drafts"]);
    assert!(read_on_its_own(&nodes, "3 unread"), "{nodes:?}");
}

/// A control with no name of its own is still called by the words laid over it.
#[test]
fn what_is_drawn_over_an_unnamed_control_names_it() {
    reset_layout_runtime();
    focus::clear();
    let face = drawing("").stop(Role::Button);
    let nodes = snapshot_of(over_the_end_of(box_item(face), box_item(caption("Drafts"))));
    assert_eq!(names_of(&nodes, Role::Button), ["Drafts"]);
}

/// A named box with a role of its own names itself and never a control inside it: a tab list of one tab still leaves that tab its own name.
#[test]
fn a_named_group_does_not_rename_the_control_inside_it() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let list = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(drawn_tab("General"))],
    )
    .unwrap()
    .role(Role::TabList)
    .a11y_label(|| "Sections");
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(list)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(names_of(&nodes, Role::Tab), ["General"]);
    assert!(
        read_on_its_own(&nodes, "Sections"),
        "the group's name is read on its own: {nodes:?}"
    );
}

/// A named box with no role is a group of its own, whether it holds one control, several, or words beside its control: its name is read on its own and renames none of them, so a control is named only by what it draws or by a name of its own.
#[test]
fn a_named_box_names_itself_and_never_the_controls_inside_it() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let pair = Container::new(
        LayoutStyle::new().flex_row(),
        vec![
            box_item(drawn_tab("General")),
            box_item(drawn_tab("Advanced")),
        ],
    )
    .unwrap()
    .a11y_label(|| "Sections");
    let caption = Text::new(
        || "Fixed layer".to_string(),
        LayoutStyle::new().width(80.0).height(20.0),
        || TextStyle::new(12.0, renderer_core::Color::BLACK),
    )
    .unwrap();
    let bar = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(caption), box_item(drawn_tab("Tap"))],
    )
    .unwrap()
    .a11y_label(|| "Fixed bar");
    let page = named_box("Page", vec![box_item(drawn_tab("2"))]);
    let speed = named_box("Speed", vec![box_item(drawing("40").stop(Role::Slider))]);
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![
            box_item(pair),
            box_item(bar),
            box_item(page),
            box_item(speed),
        ],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    let mut tabs = names_of(&nodes, Role::Tab);
    tabs.sort();
    assert_eq!(tabs, ["2", "Advanced", "General", "Tap"]);
    assert_eq!(names_of(&nodes, Role::Slider), ["40"]);
    for group in ["Sections", "Fixed bar", "Page", "Speed"] {
        assert!(
            read_on_its_own(&nodes, group),
            "{group} is read on its own: {nodes:?}"
        );
    }
}

fn caption(words: &'static str) -> Text {
    Text::new(
        move || words.to_string(),
        LayoutStyle::new().width(80.0).height(20.0),
        || TextStyle::new(12.0, renderer_core::Color::BLACK),
    )
    .unwrap()
}

/// A counter is read as the name its author gave it, once: the digit it shows is not read again beside it.
#[test]
fn a_named_box_is_read_as_its_name_in_place_of_the_words_it_draws() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let counter = Container::new(LayoutStyle::new().flex_row(), vec![box_item(caption("3"))])
        .unwrap()
        .a11y_label(|| "3 unread comments");
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(counter)]).unwrap();

    let nodes = snapshot_of(root);
    let read: Vec<(Role, &str)> = nodes
        .iter()
        .map(|n| (n.role.clone(), n.name.as_str()))
        .collect();
    assert_eq!(read, [(Role::Label, "3 unread comments")]);
}

/// The name replaces only the words no control owns: a control inside the named box is still reached, by its own name.
#[test]
fn a_control_inside_a_named_box_keeps_its_own_name() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let item = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(caption("Logo")), box_item(drawn_tab("Remove"))],
    )
    .unwrap()
    .a11y_label(|| "Logo layer");
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(item)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(names_of(&nodes, Role::Tab), ["Remove"]);
    assert!(read_on_its_own(&nodes, "Logo layer"), "{nodes:?}");
    assert!(!read_on_its_own(&nodes, "Logo"), "{nodes:?}");
}

fn image_at(rect: Rect) -> DrawCommand {
    DrawCommand::Image {
        data: Arc::new(
            renderer_core::ImageData::new(vec![0; 4], 1, 1).expect("the pixels fill the image"),
        ),
        rect,
        raster: renderer_core::Raster::Smooth,
        fill: renderer_core::ImageFill::Stretch,
    }
}

/// Each box says whether a reader skips it, what it is called and what language it is in, resolved along the frame's nesting: hiding reaches everything inside, and a skipped box is called nothing whatever it was named.
#[test]
fn a_frame_reading_says_what_each_box_is_called_and_whether_it_is_skipped() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let named = letter("A").a11y_label(|| "Alpha");
    let hidden_named = letter("B").a11y_label(|| "Beta");
    let (named_node, hidden_named_node) = (named.layout_node(), hidden_named.layout_node());
    let hidden = Container::new(LayoutStyle::new(), vec![box_item(hidden_named)])
        .unwrap()
        .a11y_hidden();
    let hidden_node = hidden.layout_node();
    let page = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(named), box_item(hidden)],
    )
    .unwrap()
    .lang(|| i18n_core::locale_tag!("en"));
    let page_node = page.layout_node();

    let reading = FrameReading::of(&[
        open(page_node, rect(0.0, 0.0, 100.0, 40.0)),
        open(named_node, rect(0.0, 0.0, 10.0, 16.0)),
        text_at("A", rect(0.0, 0.0, 10.0, 16.0)),
        DrawCommand::PopElement,
        open(hidden_node, rect(0.0, 20.0, 10.0, 16.0)),
        open(hidden_named_node, rect(0.0, 20.0, 10.0, 16.0)),
        text_at("B", rect(0.0, 20.0, 10.0, 16.0)),
        DrawCommand::PopElement,
        DrawCommand::PopElement,
        DrawCommand::PopElement,
    ]);

    let named = reading.get(named_node).expect("drawn");
    assert!(!named.skipped);
    assert_eq!(named.name.as_deref(), Some("Alpha"));
    assert_eq!(named.lang, Some(i18n_core::locale_tag!("en")));
    assert!(reading.skips(hidden_node));
    assert!(reading.skips(hidden_named_node), "hiding takes the subtree");
    assert_eq!(reading.get(hidden_named_node).unwrap().name, None);
    assert!(!reading.skips(page_node));
    assert_eq!(reading.boxes().count(), 4);
    assert!(reading.get(NodeId::from(u64::MAX)).is_none());
}

/// Each picture says whether a reader skips it and what it hears for it: the name of a box that draws only it, nothing under a box that also draws words, and nothing at all once hidden.
#[test]
fn a_frame_reading_says_which_pictures_are_read_and_by_what_name() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let logo = letter("").a11y_label(|| "Company logo");
    let captioned = letter("").a11y_label(|| "Card");
    let ornament = letter("").a11y_hidden();
    let bare = letter("");
    let nodes = [
        logo.layout_node(),
        captioned.layout_node(),
        ornament.layout_node(),
        bare.layout_node(),
    ];
    let button = StyledContainer::new(
        LayoutStyle::new().width(30.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
    .a11y_label(|| "Close");
    let button_node = button.layout_node();
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(button)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let square = rect(0.0, 0.0, 10.0, 10.0);
    let mut frame = Vec::new();
    for node in nodes {
        frame.push(open(node, square));
        frame.push(image_at(square));
        if node == nodes[1] {
            frame.push(text_at("Caption", square));
        }
        frame.push(DrawCommand::PopElement);
    }
    frame.push(image_at(square));
    frame.push(open(button_node, rect(0.0, 0.0, 30.0, 30.0)));
    frame.push(image_at(square));
    frame.push(DrawCommand::PopElement);
    let reading = FrameReading::of(&frame);

    let art = reading.artwork();
    assert_eq!(art.len(), 6);
    assert!(
        art.iter()
            .all(|art| matches!(frame[art.index], DrawCommand::Image { .. }))
    );
    let [logo, captioned, ornament, bare, outside, in_button] = art else {
        unreachable!()
    };
    assert_eq!(logo.node, Some(nodes[0]));
    assert_eq!(logo.name.as_deref(), Some("Company logo"));
    assert!(!logo.skipped);
    assert_eq!(
        captioned.name, None,
        "the card's name is its words', not the picture's"
    );
    assert!(ornament.skipped);
    assert_eq!(ornament.name, None);
    assert!(!bare.skipped && bare.name.is_none() && !bare.in_control);
    assert_eq!(outside.node, None);
    assert!(!outside.skipped && !outside.in_control);
    assert!(in_button.in_control);
    assert_eq!(in_button.node, Some(button_node));
}

/// A menu opened over a page covers the page's text: the heading under its first item is the page's, not part of what the item is called.
#[test]
fn text_a_control_is_drawn_over_is_not_part_of_its_name() {
    reset_layout_runtime();
    focus::clear();
    let item = StyledContainer::new(
        LayoutStyle::new().width(120.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::MenuItem)
    .on_press(|_| {});
    let node = item.layout_node();
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(item)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let nodes = snapshot(&[
        text_at("Page title", rect(10.0, 5.0, 60.0, 16.0)),
        open(node, rect(0.0, 0.0, 120.0, 30.0)),
        text_at("Default", rect(10.0, 7.0, 50.0, 16.0)),
        DrawCommand::PopElement,
        text_at("Hint", rect(80.0, 7.0, 30.0, 16.0)),
    ]);
    let item = nodes
        .iter()
        .find(|node| node.id.is_some())
        .expect("the item is exposed");
    assert_eq!(
        item.name, "Default Hint",
        "what it draws, and what is drawn over it"
    );
    assert!(
        nodes
            .iter()
            .any(|node| node.id.is_none() && node.name == "Page title"),
        "the covered heading is still the page's: {nodes:?}"
    );
}

/// A wide named box an open overlay covers stays its own node: the overlay control is not named by it.
#[test]
fn a_named_box_under_an_overlay_control_is_not_part_of_its_name() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let overlay = StyledContainer::new(
        LayoutStyle::new().absolute_fill(),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::MenuItem)
    .on_press(|_| {});
    let node = overlay.layout_node();
    let status = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .role(Role::Status)
    .a11y_label(|| "Header status");
    let status_node = status.layout_node();
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(status), box_item(overlay)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let nodes = snapshot(&[
        open(status_node, rect(0.0, 0.0, 200.0, 20.0)),
        DrawCommand::PopElement,
        open(node, rect(0.0, 0.0, 400.0, 200.0)),
        text_at("Copy", rect(10.0, 40.0, 40.0, 16.0)),
        DrawCommand::PopElement,
    ]);
    let item = nodes
        .iter()
        .find(|node| node.id.is_some())
        .expect("the overlay control is exposed");
    assert_eq!(item.name, "Copy");
    assert!(
        read_on_its_own(&nodes, "Header status"),
        "the covered box keeps its own node: {nodes:?}"
    );
}

/// A pane folded away clips its content to nothing: what it drew is not on screen to be read.
#[test]
fn text_clipped_to_nothing_is_not_announced() {
    reset_layout_runtime();
    focus::clear();
    let clip = |rect| DrawCommand::PushClip {
        rect,
        radius: renderer_core::BorderRadius::zero(),
    };
    let nodes = snapshot(&[
        clip(rect(0.0, 40.0, 0.0, 300.0)),
        clip(rect(0.0, 40.0, 200.0, 20.0)),
        text_at("Folded", rect(0.0, 40.0, 60.0, 16.0)),
        DrawCommand::PopClip,
        DrawCommand::PopClip,
        clip(rect(0.0, 40.0, 200.0, 20.0)),
        text_at("Shown", rect(10.0, 40.0, 40.0, 16.0)),
        DrawCommand::PopClip,
        text_at("Unclipped", rect(10.0, 80.0, 0.0, 0.0)),
    ]);
    let names: Vec<&str> = nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(names, ["Shown", "Unclipped"]);
}

/// A node of `role` that says nothing.
fn blank_node(role: Role) -> AccessNode {
    AccessNode {
        role_description: None,
        id: None,
        origin: platform_core::AccessOrigin {
            surface: None,
            element: None,
            part: platform_core::AccessPart::Words,
            nth: 0,
        },
        parent: None,
        role,
        name: String::new(),
        rect: rect(0.0, 0.0, 10.0, 10.0),
        focused: false,
        enabled: true,
        toggled: None,
        value: None,
        description: None,
        invalid: false,
        required: false,
        readonly: false,
        busy: false,
        orientation: None,
        expanded: None,
        checked: None,
        position: None,
        lang: None,
        direction: None,
        active_descendant: None,
        controls: None,
        has_popup: None,
        keyboard_shortcut: None,
        sort: None,
        multiselectable: false,
        current: None,
        modal: false,
        selection: None,
        line_starts: Vec::new(),
        supports: Default::default(),
        utterance: None,
        silent: false,
    }
}

#[test]
fn an_id_a_nested_surface_was_placed_under_names_its_control_there() {
    let key = |n: u64| SurfaceKey(std::num::NonZeroU64::new(n).unwrap());
    let node = AccessNode {
        id: Some(AccessId::own(focus::FocusId(3))),
        name: "Inside".to_string(),
        ..blank_node(Role::Button)
    };
    let nested = |surface| NestedSurface {
        surface,
        commands: 0..0,
        placement: Transform::IDENTITY,
    };
    let inside = AccessId {
        surface: Some(key(7)),
        id: focus::FocusId(3),
    };
    assert_eq!(nested(key(7)).place(node.clone()).id, Some(inside));
    assert_eq!(
        nested(key(2)).place(nested(key(7)).place(node)).id,
        Some(inside),
        "a surface nested deeper keeps its own key in the id"
    );
}

/// A plain box says nothing of the axis it was told, and a rule says its own: a reader's platform is told what a role takes and nothing else, whatever the box was built with.
#[test]
fn a_node_is_told_only_what_its_role_takes() {
    let node = |role| AccessNode {
        orientation: Some(platform_core::Axis::Vertical),
        multiselectable: true,
        required: true,
        ..blank_node(role)
    };
    let group = node(Role::NamedGroup).kept_to_its_role();
    assert_eq!(group.orientation, None);
    assert!(!group.multiselectable && !group.required);
    let list = node(Role::ListBox).kept_to_its_role();
    assert_eq!(list.orientation, Some(platform_core::Axis::Vertical));
    assert!(list.multiselectable && list.required);
}

/// While a modal layer is up a reader keeps to it, as Tab does: the page's text under it is not read, the layer's is, and a dialog in it is modal, one that asks for an answer as much as any other. The control it was opened from is still read by what it draws, and closing the layer gives the page back.
#[test]
fn a_modal_layer_that_is_up_keeps_a_reader_inside_it() {
    for role in [Role::Dialog, Role::AlertDialog] {
        a_modal_layer_holding(role);
    }
}

fn a_modal_layer_holding(role: Role) {
    use crate::annotation::Accessible;
    use crate::{Overlay, WindowRoot, relayout_if_dirty};

    reset_layout_runtime();
    focus::clear();
    let open = reactive_core::signal(true);
    let (mut tree, _built) = OwnedBuild::run(|| {
        let words = |text: &'static str| {
            box_item(
                Text::new(
                    move || text.to_string(),
                    LayoutStyle::new().width(120.0).height(16.0),
                    || TextStyle::new(12.0, renderer_core::Color::BLACK),
                )
                .unwrap(),
            )
        };
        let opener = StyledContainer::new(
            LayoutStyle::new().width(120.0).height(30.0),
            |_r| RectStyle::default(),
            vec![words("Choose")],
        )
        .unwrap()
        .stop(Role::Button)
        .on_press(|_| {});
        let opener_node = opener.layout_node();
        let dialog_role = role.clone();
        let layer = crate::Region::new(
            LayoutStyle::column(),
            move || open.get(),
            move |open| -> Result<Box<dyn LayoutItem>, layout_core::LayoutError> {
                if !open {
                    return Ok(box_item(Container::new(
                        LayoutStyle::new().width(0.0).height(0.0),
                        vec![],
                    )?));
                }
                let dialog = StyledContainer::new(
                    LayoutStyle::new().width(200.0).height(100.0),
                    |_r| RectStyle::default(),
                    vec![words("Accept the terms")],
                )?
                .role(dialog_role.clone())
                .a11y_label(|| "Terms");
                Ok(box_item(
                    Overlay::new(LayoutStyle::new(), || Ok(vec![box_item(dialog)]))?
                        .owned_by(opener_node),
                ))
            },
        )
        .unwrap();
        let page = Container::new(
            LayoutStyle::new().flex_column(),
            vec![words("Background notes"), box_item(opener), box_item(layer)],
        )
        .unwrap();
        crate::set_surface_size(geometry_core::Size::new(400.0, 300.0));
        ui_tree::ComponentList::new(WindowRoot::new(Box::new(page)))
    });
    tree.on_event(&Event::WindowResized {
        width: 400,
        height: 300,
    });
    relayout_if_dirty();

    let nodes = snapshot(&tree.commands());
    assert!(!read_on_its_own(&nodes, "Background notes"), "{nodes:#?}");
    assert!(read_on_its_own(&nodes, "Accept the terms"));
    let dialog = nodes
        .iter()
        .find(|n| n.role == role)
        .expect("the dialog is read");
    assert!(dialog.modal);
    assert_eq!(names_of(&nodes, Role::Button), ["Choose"]);

    open.set(false);
    relayout_if_dirty();
    let nodes = snapshot(&tree.commands());
    assert!(read_on_its_own(&nodes, "Background notes"));
    assert!(nodes.iter().all(|n| n.role != role && !n.modal));
}

/// A live region is read whatever modal layer is up, so a notice arriving behind a dialog is still announced, an alert as one; a button on it is out of reach with the rest of the page, and so is its label.
#[test]
fn a_live_region_behind_a_modal_layer_is_still_read() {
    use crate::{Overlay, WindowRoot, relayout_if_dirty};

    for live in [Role::Status, Role::Alert] {
        reset_layout_runtime();
        focus::clear();
        let (mut tree, _built) = OwnedBuild::run(|| {
            let words = |text: &'static str| {
                box_item(
                    Text::new(
                        move || text.to_string(),
                        LayoutStyle::new().width(120.0).height(16.0),
                        || TextStyle::new(12.0, renderer_core::Color::BLACK),
                    )
                    .unwrap(),
                )
            };
            let undo = StyledContainer::new(
                LayoutStyle::new().width(60.0).height(30.0),
                |_r| RectStyle::default(),
                vec![words("Undo")],
            )
            .unwrap()
            .stop(Role::Button)
            .on_press(|_| {});
            let region = StyledContainer::new(
                LayoutStyle::new().flex_column(),
                |_r| RectStyle::default(),
                vec![words("File deleted"), box_item(undo)],
            )
            .unwrap()
            .role(live.clone());
            let dialog = StyledContainer::new(
                LayoutStyle::new().width(200.0).height(100.0),
                |_r| RectStyle::default(),
                vec![words("Accept the terms")],
            )
            .unwrap()
            .role(Role::Dialog);
            let layer = Overlay::new(LayoutStyle::new(), || Ok(vec![box_item(dialog)])).unwrap();
            let page = Container::new(
                LayoutStyle::new().flex_column(),
                vec![words("Background notes"), box_item(region), box_item(layer)],
            )
            .unwrap();
            crate::set_surface_size(geometry_core::Size::new(400.0, 300.0));
            ui_tree::ComponentList::new(WindowRoot::new(Box::new(page)))
        });
        tree.on_event(&Event::WindowResized {
            width: 400,
            height: 300,
        });
        relayout_if_dirty();

        let nodes = snapshot(&tree.commands());
        assert!(!read_on_its_own(&nodes, "Background notes"), "{nodes:#?}");
        let region = nodes
            .iter()
            .position(|n| n.role == live)
            .unwrap_or_else(|| panic!("the {live:?} region is read: {nodes:#?}"));
        assert!(
            nodes
                .iter()
                .any(|n| n.name == "File deleted" && n.parent == Some(region)),
            "what it says is read inside it: {nodes:#?}"
        );
        assert!(names_of(&nodes, Role::Button).is_empty(), "{nodes:#?}");
        assert!(!nodes.iter().any(|n| n.name == "Undo"), "{nodes:#?}");
    }
}

/// An item scrolled out of view is drawn where its text may land on another control; it is named by the text it draws, wherever that is.
#[test]
fn a_control_is_named_by_its_text_wherever_scrolling_put_it() {
    reset_layout_runtime();
    focus::clear();
    let clip = |rect| DrawCommand::PushClip {
        rect,
        radius: renderer_core::BorderRadius::zero(),
    };
    let control = |role, width, height| {
        StyledContainer::new(
            LayoutStyle::new().width(width).height(height),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .stop(role)
        .on_press(|_| {})
    };
    let item = control(Role::Option, 120.0, 30.0);
    let hidden_item = control(Role::Option, 120.0, 30.0);
    let trigger = control(Role::Button, 60.0, 20.0);
    let (item_node, hidden_node, trigger_node) = (
        item.layout_node(),
        hidden_item.layout_node(),
        trigger.layout_node(),
    );
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(item), box_item(hidden_item), box_item(trigger)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let trigger_box = crate::input_region::visible_rect(trigger_node).unwrap();
    let nodes = snapshot(&[
        open(item_node, rect(0.0, 0.0, 120.0, 30.0)),
        text_at(
            "Beside the trigger",
            rect(trigger_box.x + 5.0, trigger_box.y + 2.0, 40.0, 16.0),
        ),
        DrawCommand::PopElement,
        clip(rect(0.0, 0.0, 0.0, 0.0)),
        open(hidden_node, rect(0.0, 30.0, 120.0, 30.0)),
        text_at("Folded away", rect(0.0, 30.0, 60.0, 16.0)),
        DrawCommand::PopElement,
        DrawCommand::PopClip,
        open(trigger_node, trigger_box),
        text_at(
            "Open",
            rect(trigger_box.x + 5.0, trigger_box.y + 2.0, 30.0, 16.0),
        ),
        DrawCommand::PopElement,
    ]);
    assert_eq!(
        names_of(&nodes, Role::Option),
        ["Beside the trigger", "Folded away"]
    );
    assert_eq!(names_of(&nodes, Role::Button), ["Open"]);
}

fn placed(position: u32, size: u32) -> platform_core::SetPosition {
    platform_core::SetPosition {
        level: NonZeroU32::MIN,
        position: NonZeroU32::new(position).unwrap(),
        size: NonZeroU32::new(size),
    }
}

fn header_cell(caption: &'static str) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new(),
        |_r| RectStyle::default(),
        vec![box_item(letter(caption))],
    )
    .unwrap()
    .stop(Role::ColumnHeader)
    .on_press(|_| {})
}

fn header_row(cells: Vec<StyledContainer>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().flex_row(),
        |_r| RectStyle::default(),
        cells.into_iter().map(box_item).collect(),
    )
    .unwrap()
    .role(Role::Row)
    .positioned_by(|| placed(1, 40))
}

/// A box that is no control and has no name, but says where it sits among items a reader cannot count, is read as its role and its place: a grid's header row, ahead of the headers it holds, which keep their own names.
#[test]
fn an_unnamed_box_that_says_where_it_sits_is_read_for_its_place() {
    for capturing in [false, true] {
        let document = capturing.then(crate::on_a_document);
        reset_layout_runtime();
        focus::clear();
        let (nodes, _built) = OwnedBuild::run(|| {
            let row = header_row(vec![header_cell("N"), header_cell("S")]);
            let root =
                Container::new(LayoutStyle::new().flex_column(), vec![box_item(row)]).unwrap();
            snapshot_of(root)
        });
        drop(document);
        let read: Vec<(Role, &str, Option<u32>)> = nodes
            .iter()
            .map(|n| {
                (
                    n.role.clone(),
                    n.name.as_str(),
                    n.position.map(|p| p.position.get()),
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                (Role::Row, "", Some(1)),
                (Role::ColumnHeader, "N", None),
                (Role::ColumnHeader, "S", None),
            ],
            "capturing elements: {capturing}"
        );
        assert_eq!(nodes[0].id, None, "nothing addresses the row");
        assert_eq!(nodes[0].position, Some(placed(1, 40)));
        assert_eq!(
            platform_core::accessibility::transcript(&nodes[..1]),
            "row, 1 of 40"
        );
    }
}

/// An unnamed box that says a place its role does not take has nothing a reader would hear, while an item is read as one around what it holds, named or not, as the document a list becomes says it: a list holding its buttons with no items between has nothing to count.
#[test]
fn an_unnamed_item_is_read_and_a_plain_box_told_a_place_is_not() {
    reset_layout_runtime();
    focus::clear();
    let item = Container::new(LayoutStyle::new(), vec![box_item(letter("A"))])
        .unwrap()
        .role(Role::ListItem);
    let unroled = StyledContainer::new(
        LayoutStyle::new(),
        |_r| RectStyle::default(),
        vec![box_item(letter("B"))],
    )
    .unwrap()
    .positioned(placed(2, 3));
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(item), box_item(unroled)],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    let read: Vec<(Role, &str)> = nodes
        .iter()
        .map(|n| (n.role.clone(), n.name.as_str()))
        .collect();
    assert_eq!(
        read,
        [(Role::ListItem, ""), (Role::Label, "A"), (Role::Label, "B")]
    );
    assert_eq!(nodes[1].parent, Some(0));
}

/// A placed box a reader is told to skip is skipped with everything in it, as any other box is.
#[test]
fn a_hidden_placed_box_is_not_read() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let row = header_row(vec![]).a11y_hidden();
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(row)]).unwrap();
    assert_eq!(snapshot_of(root), []);
}

/// A named box that says where it sits keeps its place with its name: a named list item is read as one item of so many.
#[test]
fn a_named_box_keeps_its_place() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let item = StyledContainer::new(
        LayoutStyle::new().width(40.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .role(Role::ListItem)
    .positioned(placed(4, 9))
    .a11y_label(|| "Chapter four");
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(item)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    assert_eq!(nodes[0].name, "Chapter four");
    assert_eq!(nodes[0].role, Role::ListItem);
    assert_eq!(nodes[0].position, Some(placed(4, 9)));
}

/// A row that draws its cells on more lines than one, as a list on a phone does, still reads them in the order of its columns, which is how a reader knows the column of each.
#[test]
fn the_cells_of_a_row_are_read_in_the_order_of_its_columns_wherever_each_stands() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let cell = |text, top: f32| {
        let style = LayoutStyle::new()
            .absolute()
            .inset_top(top)
            .width(60.0)
            .height(16.0);
        StyledContainer::new(style, |_r| RectStyle::default(), vec![])
            .unwrap()
            .role(Role::Cell)
            .a11y_label(move || text)
    };
    let cells = [("name", 20.0), ("kind", 40.0), ("size", 10.0)];
    let cells = cells.map(|(text, top)| box_item(cell(text, top)) as Box<dyn LayoutItem>);
    let row = StyledContainer::new(
        LayoutStyle::new().height(60.0),
        |_r| RectStyle::default(),
        Vec::from(cells),
    )
    .unwrap()
    .role(Role::Row);
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(row)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        held(&nodes, Some(0)),
        [
            (Role::Cell, "name"),
            (Role::Cell, "kind"),
            (Role::Cell, "size")
        ]
    );
}

/// What the node at `parent` holds, or the window for `None`, by role and name in reading order.
fn held(nodes: &[AccessNode], parent: Option<usize>) -> Vec<(Role, &str)> {
    platform_core::accessibility::children_of(nodes, parent)
        .map(|child| (nodes[child].role.clone(), nodes[child].name.as_str()))
        .collect()
}

fn at(nodes: &[AccessNode], role: Role, name: &str) -> usize {
    nodes
        .iter()
        .position(|node| node.role == role && node.name == name)
        .unwrap_or_else(|| panic!("a {role:?} named {name:?} among {nodes:#?}"))
}

fn words(text: &'static str) -> Text {
    Text::new(
        move || text.to_string(),
        LayoutStyle::new().width(60.0).height(16.0),
        || TextStyle::new(12.0, renderer_core::Color::BLACK),
    )
    .unwrap()
}

fn presented(role: Role, children: Vec<Box<dyn LayoutItem>>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().flex_row(),
        |_r| RectStyle::default(),
        children,
    )
    .unwrap()
    .presented(role, || {})
}

/// Every node comes after the one it sits in, and the window's own come in reading order: what lets a flat reader walk the list and a tree reader walk the parents, and see the same thing.
fn assert_listed_as_a_tree(nodes: &[AccessNode]) {
    for (index, node) in nodes.iter().enumerate() {
        if let Some(parent) = node.parent {
            assert!(parent < index, "{index} sits in {parent}, listed after it");
            let between = &nodes[parent + 1..index];
            assert!(
                between.iter().all(|other| {
                    std::iter::successors(other.parent, |&above| nodes[above].parent)
                        .any(|above| above == parent)
                }),
                "everything between {parent} and {index} sits in {parent}"
            );
        }
    }
}

/// A reader steps into a grid by its rows and into a row by its cells: each cell is held by the row it is built in, and each row by the grid, whatever the boxes between them.
#[test]
fn a_grid_holds_its_rows_and_each_row_its_cells() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let cell = |text| presented(Role::GridCell, vec![box_item(words(text))]);
    let header =
        header_row(vec![header_cell("N"), header_cell("S")]).positioned_by(|| placed(1, 3));
    let body = |first, second, place| {
        presented(
            Role::Row,
            vec![box_item(cell(first)), box_item(cell(second))],
        )
        .positioned(placed(place, 3))
    };
    let rows = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(body("a", "1", 2)), box_item(body("b", "2", 3))],
    )
    .unwrap();
    let grid = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(header), box_item(rows)],
    )
    .unwrap()
    .stop(Role::Grid)
    .a11y_label(|| "Files");
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(words("Above")), box_item(grid)],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, None),
        [(Role::Label, "Above"), (Role::Grid, "Files")]
    );
    let grid = at(&nodes, Role::Grid, "Files");
    let rows: Vec<usize> = platform_core::accessibility::children_of(&nodes, Some(grid)).collect();
    let places: Vec<Option<u32>> = rows
        .iter()
        .map(|&row| nodes[row].position.map(|place| place.position.get()))
        .collect();
    assert_eq!(places, [Some(1), Some(2), Some(3)]);
    assert!(rows.iter().all(|&row| nodes[row].role == Role::Row));
    assert_eq!(
        held(&nodes, Some(rows[0])),
        [(Role::ColumnHeader, "N"), (Role::ColumnHeader, "S")]
    );
    assert_eq!(
        held(&nodes, Some(rows[2])),
        [(Role::GridCell, "b"), (Role::GridCell, "2")]
    );
    assert_eq!(
        platform_core::accessibility::transcript(&nodes),
        "Above\nFiles, grid\n  row, 1 of 3\n    N, columnheader\n    S, columnheader\n  row, 2 of 3\n    a, gridcell\n    1, gridcell\n  row, 3 of 3\n    b, gridcell\n    2, gridcell",
        "the transcript indents each node under the one it sits in"
    );
}

/// A list box holds its options, and the label beside it stays beside it.
#[test]
fn a_list_box_holds_its_options() {
    reset_layout_runtime();
    focus::clear();
    let options = ["Apple", "Pear"]
        .into_iter()
        .enumerate()
        .map(|(i, fruit)| {
            box_item(
                presented(Role::Option, vec![box_item(words(fruit))]).positioned(SetPosition {
                    level: NonZeroU32::MIN,
                    position: NonZeroU32::new(i as u32 + 1).unwrap(),
                    size: NonZeroU32::new(2),
                }),
            )
        })
        .collect();
    let list = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        options,
    )
    .unwrap()
    .stop(Role::ListBox);
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(words("Fruit")), box_item(list)],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, None),
        [(Role::Label, "Fruit"), (Role::ListBox, "")]
    );
    let list = at(&nodes, Role::ListBox, "");
    assert_eq!(
        held(&nodes, Some(list)),
        [(Role::Option, "Apple"), (Role::Option, "Pear")]
    );
}

/// A tree whose rows are built inside the rows they hang from, each branch's children in a group of its own, reads the same way: a row holds the rows under it, and the group boxes between them, which say nothing, are not nodes.
#[test]
fn a_tree_row_holds_the_rows_nested_under_it() {
    reset_layout_runtime();
    focus::clear();
    let row = |name, children: Vec<Box<dyn LayoutItem>>| {
        let mut content: Vec<Box<dyn LayoutItem>> = vec![box_item(words(name))];
        if !children.is_empty() {
            let group = Container::new(LayoutStyle::new().flex_column(), children)
                .unwrap()
                .role(Role::Group);
            content.push(box_item(group));
        }
        StyledContainer::new(
            LayoutStyle::new().flex_column(),
            |_r| RectStyle::default(),
            content,
        )
        .unwrap()
        .presented(Role::TreeItem, || {})
    };
    let primary = row("Primary", vec![]);
    let button = row("Button", vec![box_item(primary)]);
    let inputs = row("Inputs", vec![box_item(button)]);
    let about = row("About", vec![]);
    let tree = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(inputs), box_item(about)],
    )
    .unwrap()
    .stop(Role::Tree);
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(tree)]).unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    let tree = at(&nodes, Role::Tree, "");
    assert_eq!(
        held(&nodes, Some(tree)),
        [(Role::TreeItem, "Inputs"), (Role::TreeItem, "About")]
    );
    let inputs = at(&nodes, Role::TreeItem, "Inputs");
    assert_eq!(held(&nodes, Some(inputs)), [(Role::TreeItem, "Button")]);
    let button = at(&nodes, Role::TreeItem, "Button");
    assert_eq!(held(&nodes, Some(button)), [(Role::TreeItem, "Primary")]);
}

/// A dialog holds what it asks and the controls that answer it; text the application only drew there is the dialog's content, not a sibling of it.
#[test]
fn a_dialog_holds_its_content() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let ok = StyledContainer::new(
        LayoutStyle::new().width(60.0).height(24.0),
        |_r| RectStyle::default(),
        vec![box_item(words("OK"))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let dialog = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(words("Delete it?")), box_item(ok)],
    )
    .unwrap()
    .role(Role::Dialog)
    .a11y_label(|| "Confirm");
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(dialog), box_item(words("Below"))],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, None),
        [(Role::Dialog, "Confirm"), (Role::Label, "Below")]
    );
    let dialog = at(&nodes, Role::Dialog, "Confirm");
    assert_eq!(
        held(&nodes, Some(dialog)),
        [(Role::Label, "Delete it?"), (Role::Button, "OK")]
    );
}

/// A dialog holding the keyboard itself is read as focused, and still holds what it asks and the controls that answer it rather than being named by them, one that asks for an answer as much as any other.
#[test]
fn a_dialog_that_takes_focus_is_read_focused_and_holds_its_content() {
    for role in [Role::Dialog, Role::AlertDialog] {
        a_dialog_taking_focus(role);
    }
}

fn a_dialog_taking_focus(role: Role) {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let (nodes, _built) = OwnedBuild::run(|| {
        let ok = StyledContainer::new(
            LayoutStyle::new().width(60.0).height(24.0),
            |_r| RectStyle::default(),
            vec![box_item(words("OK"))],
        )
        .unwrap()
        .stop(Role::Button)
        .on_press(|_| {});
        let dialog = StyledContainer::new(
            LayoutStyle::new().flex_column(),
            |_r| RectStyle::default(),
            vec![box_item(words("Delete it?")), box_item(ok)],
        )
        .unwrap()
        .takes_focus(role.clone())
        .a11y_label(|| "Confirm");
        focus::pass_to(dialog.focus_id().expect("the dialog takes focus"));
        let root = Container::new(
            LayoutStyle::new().flex_column(),
            vec![box_item(dialog), box_item(words("Below"))],
        )
        .unwrap();
        snapshot_of(root)
    });

    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, None),
        [(role.clone(), "Confirm"), (Role::Label, "Below")]
    );
    let dialog = at(&nodes, role, "Confirm");
    assert!(nodes[dialog].focused, "{nodes:#?}");
    assert_eq!(
        held(&nodes, Some(dialog)),
        [(Role::Label, "Delete it?"), (Role::Button, "OK")]
    );
}

/// A box with a structural role and no name is still the node a reader steps into, as long as it holds something: a tab list around its tabs. Holding nothing, it is not read at all.
#[test]
fn an_unnamed_tab_list_holds_its_tabs_and_an_empty_one_is_not_read() {
    reset_layout_runtime();
    focus::clear();
    let tabs = Container::new(
        LayoutStyle::new().flex_row(),
        vec![
            box_item(drawn_tab("General")),
            box_item(drawn_tab("Advanced")),
        ],
    )
    .unwrap()
    .role(Role::TabList);
    let empty = Container::new(LayoutStyle::new().width(40.0).height(20.0), vec![])
        .unwrap()
        .role(Role::TabList);
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(tabs), box_item(empty)],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(held(&nodes, None), [(Role::TabList, "")]);
    assert_eq!(
        held(&nodes, Some(0)),
        [(Role::Tab, "General"), (Role::Tab, "Advanced")]
    );
}

/// A box named as a group reads as its name, a caption beside what it groups, so what is inside it is read beside it rather than inside a label.
#[test]
fn a_named_group_is_read_beside_what_it_holds() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let pair = Container::new(
        LayoutStyle::new().flex_row(),
        vec![
            box_item(drawn_tab("General")),
            box_item(drawn_tab("Advanced")),
        ],
    )
    .unwrap()
    .a11y_label(|| "Sections");
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(pair)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        held(&nodes, None),
        [
            (Role::Label, "Sections"),
            (Role::Tab, "General"),
            (Role::Tab, "Advanced"),
        ]
    );
}

/// A menu opened in a modal layer holds its items, and the page under the layer is not read.
#[test]
fn a_menu_in_a_modal_layer_holds_its_items() {
    use crate::{Overlay, WindowRoot, relayout_if_dirty};

    reset_layout_runtime();
    focus::clear();
    let opener = StyledContainer::new(
        LayoutStyle::new().width(120.0).height(30.0),
        |_r| RectStyle::default(),
        vec![box_item(words("Edit"))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let opener_node = opener.layout_node();
    let item = |name| {
        StyledContainer::new(
            LayoutStyle::new().width(120.0).height(24.0),
            |_r| RectStyle::default(),
            vec![box_item(words(name))],
        )
        .unwrap()
        .stop(Role::MenuItem)
        .on_press(|_| {})
    };
    let menu = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(item("Cut")), box_item(item("Copy"))],
    )
    .unwrap()
    .stop(Role::Menu);
    let layer = Overlay::new(LayoutStyle::new(), || Ok(vec![box_item(menu)]))
        .unwrap()
        .owned_by(opener_node);
    let page = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(words("Notes")), box_item(opener), box_item(layer)],
    )
    .unwrap();
    crate::set_surface_size(geometry_core::Size::new(400.0, 300.0));
    let mut tree = ui_tree::ComponentList::new(WindowRoot::new(Box::new(page)));
    tree.on_event(&Event::WindowResized {
        width: 400,
        height: 300,
    });
    relayout_if_dirty();

    let nodes = snapshot(&tree.commands());
    assert_listed_as_a_tree(&nodes);
    assert!(!read_on_its_own(&nodes, "Notes"), "{nodes:#?}");
    let menu = at(&nodes, Role::Menu, "");
    assert_eq!(
        held(&nodes, Some(menu)),
        [(Role::MenuItem, "Cut"), (Role::MenuItem, "Copy")]
    );
}

const UNPLACED: AccessOrigin = AccessOrigin {
    surface: None,
    element: None,
    part: AccessPart::Whole,
    nth: 0,
};

fn bare(role: Role, name: &str, at: Rect, parent: Option<usize>) -> AccessNode {
    AccessNode {
        parent,
        ..unaddressed(UNPLACED, role, name.to_string(), at)
    }
}

/// A surface's snapshot joins the frame's under the node it is drawn in, its top nodes read among that node's own by where they fall, and every node keeps what it holds.
#[test]
fn a_grafted_snapshot_joins_the_node_it_is_drawn_in() {
    let frame = vec![
        bare(Role::Main, "Page", rect(0.0, 0.0, 400.0, 400.0), None),
        bare(Role::Label, "Top", rect(0.0, 0.0, 100.0, 20.0), Some(0)),
        bare(
            Role::Label,
            "Bottom",
            rect(0.0, 300.0, 100.0, 20.0),
            Some(0),
        ),
        bare(Role::Label, "Footer", rect(0.0, 500.0, 100.0, 20.0), None),
    ];
    let canvas = vec![
        bare(Role::List, "Inner", rect(0.0, 100.0, 100.0, 100.0), None),
        bare(Role::Label, "Item", rect(0.0, 100.0, 100.0, 20.0), Some(0)),
    ];
    let nodes = graft(frame, vec![(Some(0), canvas)], Direction::Ltr);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, Some(0)),
        [
            (Role::Label, "Top"),
            (Role::List, "Inner"),
            (Role::Label, "Bottom"),
        ]
    );
    let inner = at(&nodes, Role::List, "Inner");
    assert_eq!(held(&nodes, Some(inner)), [(Role::Label, "Item")]);
    assert_eq!(
        held(&nodes, None),
        [(Role::Main, "Page"), (Role::Label, "Footer")]
    );
}

/// A heading given no name is read as a heading of its level, named by the words drawn in it as a document's `<h2>` is, rather than as the plain text it holds.
#[test]
fn a_heading_given_no_name_is_named_by_its_text() {
    reset_layout_runtime();
    focus::clear();
    let heading = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(words("Release")), box_item(words("notes"))],
    )
    .unwrap()
    .role(Role::Heading(HeadingLevel::Two));
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(heading), box_item(words("Below"))],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        held(&nodes, None),
        [
            (Role::Heading(HeadingLevel::Two), "Release notes"),
            (Role::Label, "Below")
        ]
    );
    assert_eq!(
        platform_core::accessibility::transcript(&nodes),
        "Release notes, heading, level 2\nBelow"
    );
}

/// A heading's name takes the name of a box inside it that has no role of its own, as split letters spell their word, and the link runs of its text are links inside it.
#[test]
fn a_heading_is_named_by_the_names_inside_it_and_holds_its_links() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let word = Container::new(
        LayoutStyle::new().flex_row(),
        vec![
            box_item(letter("T").a11y_hidden()),
            box_item(letter("e").a11y_hidden()),
        ],
    )
    .unwrap()
    .a11y_label(|| "Te");
    let line = Text::runs(
        vec![
            crate::text_runs::TextRun::new(|| "read ".to_string()),
            crate::text_runs::TextRun::new(|| "more".to_string())
                .to(|| platform_core::Location::root().segment("more")),
        ],
        LayoutStyle::new().width(120.0).height(16.0),
        |style| style,
    )
    .unwrap();
    let heading = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(word), box_item(line)],
    )
    .unwrap()
    .role(Role::Heading(HeadingLevel::One));
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(heading)]).unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, None),
        [(Role::Heading(HeadingLevel::One), "Te read more")]
    );
    assert_eq!(
        held(&nodes, Some(0)),
        [(
            Role::Link(Link::to(
                platform_core::Location::root().segment("more").into()
            )),
            "more"
        )]
    );
}

fn pressable(caption: &'static str) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new(),
        |_r| RectStyle::default(),
        vec![box_item(words(caption))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
}

fn heading_of(level: HeadingLevel, held: Vec<Box<dyn LayoutItem>>) -> Container {
    Container::new(LayoutStyle::new().flex_row(), held)
        .unwrap()
        .role(Role::Heading(level))
}

/// A heading holding a control is named by the control's name, as a document's `<h3>` around a button is, and still holds the control with its own role and name.
#[test]
fn a_heading_is_named_by_the_words_of_the_control_it_holds() {
    reset_layout_runtime();
    focus::clear();
    let heading = heading_of(HeadingLevel::Three, vec![box_item(pressable("Shipping"))]);
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(heading)]).unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, None),
        [(Role::Heading(HeadingLevel::Three), "Shipping")]
    );
    assert_eq!(held(&nodes, Some(0)), [(Role::Button, "Shipping")]);
}

/// A control given a name is called that inside a heading too: the heading takes the control's name, not the words it draws.
#[test]
fn a_heading_is_named_by_the_name_given_to_the_control_it_holds() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let button = pressable("Shipping").a11y_label(|| "Shipping options");
    let heading = heading_of(HeadingLevel::Three, vec![box_item(button)]);
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(heading)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        held(&nodes, None),
        [(Role::Heading(HeadingLevel::Three), "Shipping options")]
    );
    assert_eq!(held(&nodes, Some(0)), [(Role::Button, "Shipping options")]);
}

/// A heading's name is what it holds in order: its own words, and the name of each control among them. The words are not read again on their own; the controls are.
#[test]
fn a_heading_is_named_by_its_words_and_its_controls_in_order() {
    reset_layout_runtime();
    focus::clear();
    let heading = heading_of(
        HeadingLevel::Two,
        vec![
            box_item(words("Orders")),
            box_item(pressable("Edit")),
            box_item(words("today")),
        ],
    );
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(heading)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        held(&nodes, None),
        [(Role::Heading(HeadingLevel::Two), "Orders Edit today")]
    );
    assert_eq!(held(&nodes, Some(0)), [(Role::Button, "Edit")]);
}

/// A box given a name inside a heading lends the heading that name in place of everything inside it, whatever its role.
#[test]
fn a_heading_takes_the_name_of_a_named_box_in_place_of_what_it_holds() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let keys = Container::new(LayoutStyle::new().flex_row(), vec![box_item(words("^K"))])
        .unwrap()
        .role(Role::KeyboardInput)
        .a11y_label(|| "Control K");
    let heading = heading_of(
        HeadingLevel::Two,
        vec![box_item(words("Press")), box_item(keys)],
    );
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(heading)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        held(&nodes, None),
        [(Role::Heading(HeadingLevel::Two), "Press Control K")]
    );
    assert_eq!(held(&nodes, Some(0)), [(Role::KeyboardInput, "Control K")]);
}

/// A box with no role of its own, given a name and drawing words, is read as its name in place of those words, as a document says the name as text there: the controls inside it still add their names to the heading's, in draw order, and are read inside the heading under their own.
#[test]
fn a_heading_takes_the_controls_inside_a_named_box_read_in_place_of_its_words() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let unread = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(words("3")), box_item(pressable("Open"))],
    )
    .unwrap()
    .a11y_label(|| "3 unread");
    let heading = heading_of(
        HeadingLevel::Two,
        vec![
            box_item(words("Inbox")),
            box_item(unread),
            box_item(words("today")),
        ],
    );
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(heading)]).unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, None),
        [(
            Role::Heading(HeadingLevel::Two),
            "Inbox 3 unread Open today"
        )]
    );
    assert_eq!(held(&nodes, Some(0)), [(Role::Button, "Open")]);
}

/// A named box that draws no words of its own outside its controls is called by its name, which stands in the heading's name for everything inside it; the controls inside it are still read under their own names.
#[test]
fn a_heading_takes_only_the_name_of_a_named_box_that_draws_no_words() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let actions = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(pressable("Edit")), box_item(pressable("Delete"))],
    )
    .unwrap()
    .a11y_label(|| "Actions");
    let heading = heading_of(
        HeadingLevel::Two,
        vec![box_item(words("Orders")), box_item(actions)],
    );
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(heading)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        names_of(&nodes, Role::Heading(HeadingLevel::Two)),
        ["Orders Actions"]
    );
    assert_eq!(names_of(&nodes, Role::Button), ["Edit", "Delete"]);
}

/// A text holding a link, inside a named box in a heading, names the heading with its words once the box is read as its name in place of other words it draws, as a document leaves such a text to be read there. In a box drawing no other words, the box's name stands for it, and the text is read inside the heading on its own.
#[test]
fn a_heading_takes_a_linked_text_inside_a_named_box_only_while_the_box_is_read_in_place() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let linked = || {
        Text::runs(
            vec![
                crate::text_runs::TextRun::new(|| "read ".to_string()),
                crate::text_runs::TextRun::new(|| "more".to_string())
                    .to(|| platform_core::Location::root().segment("more")),
            ],
            LayoutStyle::new().width(120.0).height(16.0),
            |style| style,
        )
        .unwrap()
    };
    let read_in_place = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(words("3")), box_item(linked())],
    )
    .unwrap()
    .a11y_label(|| "3 new");
    let only_linked = Container::new(LayoutStyle::new().flex_row(), vec![box_item(linked())])
        .unwrap()
        .a11y_label(|| "Notes");
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![
            box_item(heading_of(HeadingLevel::Two, vec![box_item(read_in_place)])),
            box_item(heading_of(HeadingLevel::Two, vec![box_item(only_linked)])),
        ],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    let more = Role::Link(Link::to(
        platform_core::Location::root().segment("more").into(),
    ));
    let first = at(&nodes, Role::Heading(HeadingLevel::Two), "3 new read more");
    assert_eq!(held(&nodes, Some(first)), [(more.clone(), "more")]);
    let second = at(&nodes, Role::Heading(HeadingLevel::Two), "Notes");
    assert_eq!(
        held(&nodes, Some(second)),
        [(Role::Label, "read more"), (more, "more")]
    );
}

/// A heading's name leaves out what is inside a box a browser does not look into while naming it, given no name: a toolbar, a landmark, a group of controls under one name. Such a box is still read inside the heading with what it holds. A section and a list given no name are looked into.
#[test]
fn a_heading_is_not_named_by_what_a_toolbar_or_a_landmark_inside_it_holds() {
    reset_layout_runtime();
    focus::clear();
    let boxed = |role: Role, held: Vec<Box<dyn LayoutItem>>| {
        Container::new(LayoutStyle::new().flex_row(), held)
            .unwrap()
            .role(role)
    };
    let heading = heading_of(
        HeadingLevel::Two,
        vec![
            box_item(words("Orders")),
            box_item(boxed(Role::Toolbar, vec![box_item(pressable("Edit"))])),
            box_item(boxed(Role::Navigation, vec![box_item(words("Places"))])),
            box_item(boxed(Role::NamedGroup, vec![box_item(pressable("Pick"))])),
            box_item(boxed(Role::Section, vec![box_item(words("this"))])),
            box_item(boxed(Role::List, vec![box_item(words("week"))])),
        ],
    );
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(heading)]).unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, None),
        [(Role::Heading(HeadingLevel::Two), "Orders this week")]
    );
    assert_eq!(
        held(&nodes, Some(0)),
        [
            (Role::Toolbar, ""),
            (Role::Navigation, ""),
            (Role::NamedGroup, "")
        ]
    );
    assert_eq!(
        held(&nodes, Some(at(&nodes, Role::Toolbar, ""))),
        [(Role::Button, "Edit")]
    );
    assert_eq!(
        held(&nodes, Some(at(&nodes, Role::Navigation, ""))),
        [(Role::Label, "Places")]
    );
    assert_eq!(
        held(&nodes, Some(at(&nodes, Role::NamedGroup, ""))),
        [(Role::Button, "Pick")]
    );
}

/// A progress bar inside a heading says how far it has filled there, named or not, as a browser reads a range inside a name by its value.
#[test]
fn a_heading_takes_the_value_of_a_progress_bar_inside_it() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let bar = |filled: f64| {
        StyledContainer::new(
            LayoutStyle::new().width(40.0).height(8.0),
            |_r| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .role(Role::ProgressBar)
        .valued(move || platform_core::NumericValue::new(0.0..=100.0, filled).ok())
    };
    let heading = heading_of(
        HeadingLevel::Two,
        vec![
            box_item(words("Upload")),
            box_item(bar(40.0)),
            box_item(words("sync")),
            box_item(bar(70.0).a11y_label(|| "Sync")),
        ],
    );
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(heading)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        names_of(&nodes, Role::Heading(HeadingLevel::Two)),
        ["Upload 40 sync 70"]
    );
    assert_eq!(names_of(&nodes, Role::ProgressBar), ["", "Sync"]);
}

/// A heading inside another is part of the outer one's name, as a browser reads the inner element while naming the outer, and is still a heading of its own level named by what it holds.
#[test]
fn a_heading_inside_another_is_part_of_its_name() {
    reset_layout_runtime();
    focus::clear();
    let inner = heading_of(
        HeadingLevel::Three,
        vec![box_item(words("notes")), box_item(pressable("Edit"))],
    );
    let outer = heading_of(
        HeadingLevel::Two,
        vec![box_item(words("Release")), box_item(inner)],
    );
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(outer)]).unwrap();

    let nodes = snapshot_of(root);
    assert_listed_as_a_tree(&nodes);
    assert_eq!(
        held(&nodes, None),
        [(Role::Heading(HeadingLevel::Two), "Release notes Edit")]
    );
    assert_eq!(
        held(&nodes, Some(0)),
        [(Role::Heading(HeadingLevel::Three), "notes Edit")]
    );
    assert_eq!(held(&nodes, Some(1)), [(Role::Button, "Edit")]);
}

/// A role said from outside a widget is read as the box's own over a plain group, a heading said over a text is named by it, and a control keeps the role it was made with.
#[test]
fn a_role_said_from_outside_is_read_over_a_group_and_never_over_a_control() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let places = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(words("Home"))],
    )
    .unwrap()
    .a11y_role(Role::Navigation);
    let title = words("Recent").a11y_role(Role::Heading(HeadingLevel::Two));
    let button = StyledContainer::new(
        LayoutStyle::new(),
        |_r| RectStyle::default(),
        vec![box_item(words("Save"))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
    .a11y_role(Role::Status);
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(places), box_item(title), box_item(button)],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        held(&nodes, None),
        [
            (Role::Navigation, ""),
            (Role::Heading(HeadingLevel::Two), "Recent"),
            (Role::Button, "Save"),
        ]
    );
    assert_eq!(held(&nodes, Some(0)), [(Role::Label, "Home")]);
}

/// Every role a call may say reaches the native tree: said on purpose, a landmark, an article, a list item, a section, a form or a live region is a node around what it holds even with no name, unlike a wrapper the widget gave that role; a heading is named by its text at its level; and a group says nothing.
#[test]
fn every_role_said_from_outside_is_read_natively() {
    use crate::annotation::Accessible;
    let annotatable = [
        Role::Group,
        Role::Banner,
        Role::Navigation,
        Role::Main,
        Role::Complementary,
        Role::ContentInfo,
        Role::Article,
        Role::Section,
        Role::Form,
        Role::Search,
        Role::Heading(HeadingLevel::Two),
        Role::ListItem,
        Role::Status,
        Role::Log,
    ];
    for role in annotatable {
        assert!(role.is_annotatable(), "{role:?}");
        reset_layout_runtime();
        focus::clear();
        let (nodes, _built) = OwnedBuild::run(|| {
            let said = Container::new(LayoutStyle::new(), vec![box_item(words("Inside"))])
                .unwrap()
                .a11y_role(role.clone());
            let root =
                Container::new(LayoutStyle::new().flex_column(), vec![box_item(said)]).unwrap();
            snapshot_of(root)
        });
        let transcript = platform_core::accessibility::transcript(&nodes);
        match role {
            Role::Group => {
                assert_eq!(held(&nodes, None), [(Role::Label, "Inside")], "{role:?}");
                assert_eq!(transcript, "Inside");
            }
            Role::Heading(_) => {
                assert_eq!(held(&nodes, None), [(role.clone(), "Inside")], "{role:?}");
                assert_eq!(transcript, "Inside, heading, level 2");
            }
            _ => {
                assert_eq!(held(&nodes, None), [(role.clone(), "")], "{role:?}");
                assert_eq!(held(&nodes, Some(0)), [(Role::Label, "Inside")], "{role:?}");
                assert_eq!(transcript, format!("{}\n  Inside", role.as_str()));
            }
        }
    }
}

/// A role said over a box that holds nothing to read adds no empty node, and `group` said over a region takes the landmark away.
#[test]
fn a_said_role_holding_nothing_is_not_read_and_a_said_group_unmakes_a_region() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let empty = StyledContainer::new(
        LayoutStyle::new().width(40.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .a11y_role(Role::ListItem);
    let unmade = Container::new(LayoutStyle::new(), vec![box_item(words("Aside"))])
        .unwrap()
        .role(Role::Complementary)
        .a11y_role(Role::Group);
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(empty), box_item(unmade)],
    )
    .unwrap();
    let nodes = snapshot_of(root);
    assert_eq!(held(&nodes, None), [(Role::Label, "Aside")]);
}

/// A document writes a progress bar with no name and no reading as one, so every target reads it as one: work is under way, and the checks can say it needs a name.
#[test]
fn a_progress_bar_with_no_name_and_no_reading_is_still_read_as_one() {
    reset_layout_runtime();
    focus::clear();
    let square = || LayoutStyle::new().width(24.0).height(24.0);
    let busy = StyledContainer::new(square(), |_r| RectStyle::default(), vec![])
        .unwrap()
        .role(Role::ProgressBar);
    let plain = StyledContainer::new(square(), |_r| RectStyle::default(), vec![]).unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(busy), box_item(plain)],
    )
    .unwrap();
    let nodes = snapshot_of(root);
    assert_eq!(held(&nodes, None), [(Role::ProgressBar, "")]);
}

/// A reader hears only what changes in a live region it already knows, so a status that has said nothing yet is still in the tree, ready for what it says next.
#[test]
fn a_live_region_that_has_said_nothing_yet_is_still_read() {
    reset_layout_runtime();
    focus::clear();
    let square = || LayoutStyle::new().width(24.0).height(24.0);
    let status = Container::new(square(), vec![]).unwrap().role(Role::Status);
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(status)]).unwrap();
    let nodes = snapshot_of(root);
    assert_eq!(held(&nodes, None), [(Role::Status, "")]);
}

/// A live region draws nothing until it speaks, so a status laid out with no height in a column is read and announces all the same.
#[test]
fn a_live_region_with_no_size_is_read_and_announces() {
    use crate::annotation::{Accessible, Announcement};
    reset_layout_runtime();
    focus::clear();
    let said = reactive_core::signal(Announcement::default());
    let status = Container::new(LayoutStyle::new().width(200.0).height(0.0), vec![])
        .unwrap()
        .role(Role::Status)
        .announces(move || said.get());
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(status)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let list = ui_tree::ComponentList::new(root);

    said.update(|said| said.say("Saved"));

    let nodes = snapshot(&list.commands());
    assert_eq!(node_of(&nodes, Role::Status).name, "Saved");
}

/// Hiding a box from readers still wins over its having no size.
#[test]
fn a_hidden_live_region_with_no_size_is_not_read() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let status = Container::new(LayoutStyle::new().width(200.0).height(0.0), vec![])
        .unwrap()
        .role(Role::Status)
        .a11y_hidden();
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(status)]).unwrap();
    let nodes = snapshot_of(root);
    assert_eq!(held(&nodes, None), []);
}

/// A live region that draws nothing, laid where a control stands, is still its own node: it is not the words of that control.
#[test]
fn a_live_region_with_no_size_over_a_control_is_not_part_of_its_name() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let button = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(40.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
    .a11y_label(|| "Show");
    let status = Container::new(LayoutStyle::new().absolute(), vec![])
        .unwrap()
        .role(Role::Status)
        .a11y_label(|| "Loading");
    let root = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(button), box_item(status)],
    )
    .unwrap();
    let nodes = snapshot_of(root);
    assert_eq!(
        held(&nodes, None),
        [(Role::Button, "Show"), (Role::Status, "Loading")]
    );
}

/// A reading set above its base is heard after it, in the paragraph and in the name of a link it sits on.
#[test]
fn a_reader_hears_each_base_with_its_reading() {
    reset_layout_runtime();
    focus::clear();
    let line = Text::runs(
        vec![
            crate::text_runs::TextRun::new(|| "漢字".to_string()).ruby(|| "かんじ".to_string()),
            crate::text_runs::TextRun::new(|| "を".to_string()),
            crate::text_runs::TextRun::new(|| "読む".to_string())
                .ruby(|| Some("よ".to_string()))
                .to(|| platform_core::Location::root().segment("yomu")),
        ],
        LayoutStyle::new().width(300.0),
        |style| style,
    )
    .unwrap();
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(line)]).unwrap();

    let nodes = snapshot_of(root);
    assert!(
        read_on_its_own(&nodes, "漢字(かんじ)を読む(よ)"),
        "{:?}",
        nodes.iter().map(|n| n.name.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(
        names_of(
            &nodes,
            Role::Link(Link::to(
                platform_core::Location::root().segment("yomu").into()
            ))
        ),
        ["読む(よ)"]
    );
}

/// A list item a person moves through is named by its words as it takes focus, and still holds what it draws: a heading inside it is read as a heading at its level and a sentence as text of its own, while a button inside it keeps its label to itself.
#[test]
fn a_focusable_list_item_is_named_by_its_words_and_keeps_what_it_holds() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let item = |children: Vec<Box<dyn LayoutItem>>| {
        StyledContainer::new(
            LayoutStyle::new().flex_row(),
            |_r| RectStyle::default(),
            children,
        )
        .unwrap()
        .stop(Role::ListItem)
    };
    let fold = StyledContainer::new(
        LayoutStyle::new(),
        |_r| RectStyle::default(),
        vec![box_item(words("Fold"))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let heading = item(vec![
        box_item(fold),
        box_item(words("Chapter").a11y_role(Role::Heading(HeadingLevel::Two))),
    ]);
    let sentence = item(vec![box_item(words("It rained."))]);
    let list = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(heading), box_item(sentence)],
    )
    .unwrap()
    .role(Role::List);
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(list)]).unwrap();

    let nodes = snapshot_of(root);
    let list = at(&nodes, Role::List, "");
    assert_eq!(
        held(&nodes, Some(list)),
        [(Role::ListItem, "Chapter"), (Role::ListItem, "It rained.")]
    );
    assert_eq!(
        held(&nodes, Some(at(&nodes, Role::ListItem, "Chapter"))),
        [
            (Role::Button, "Fold"),
            (Role::Heading(HeadingLevel::Two), "Chapter")
        ]
    );
    assert_eq!(
        held(&nodes, Some(at(&nodes, Role::ListItem, "It rained."))),
        [(Role::Label, "It rained.")]
    );
}

/// A structure a person operates holds the words drawn in it outside its own controls rather than being called by them: a list box with a caption over its options is not named by the caption.
#[test]
fn an_operated_structure_is_not_named_by_what_it_shows() {
    reset_layout_runtime();
    focus::clear();
    let options = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(words("No results"))],
    )
    .unwrap()
    .stop(Role::ListBox);
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(options)]).unwrap();

    let nodes = snapshot_of(root);
    let list = at(&nodes, Role::ListBox, "");
    assert_eq!(held(&nodes, Some(list)), [(Role::Label, "No results")]);
}

fn drawn_checkbox(caption: &'static str) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().pad(5.0),
        |_r| RectStyle::default(),
        vec![box_item(words(caption))],
    )
    .unwrap()
    .stop(Role::CheckBox)
}

/// A set of controls under one name is a node of its own that holds them, named even where it draws a legend of its own, said with what describes it and whether it is invalid, and renaming no control inside it.
#[test]
fn a_field_group_holds_its_controls_under_its_name_and_says_what_describes_it() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let invalid = reactive_core::signal(true);
    let legend = words("Show on canvas").a11y_hidden();
    let group = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![
            box_item(legend),
            box_item(drawn_checkbox("Rulers")),
            box_item(drawn_checkbox("Guides")),
        ],
    )
    .unwrap()
    .role(Role::NamedGroup)
    .described(|| Some(String::from("Drawn over the canvas")))
    .invalid(move || invalid.get())
    .a11y_label(|| "Show on canvas");
    let lone = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(drawn_checkbox("Grid"))],
    )
    .unwrap()
    .role(Role::NamedGroup)
    .a11y_label(|| "Grid lines");
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(group), box_item(lone)],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        held(&nodes, None),
        [
            (Role::NamedGroup, "Show on canvas"),
            (Role::NamedGroup, "Grid lines"),
        ]
    );
    let shown = at(&nodes, Role::NamedGroup, "Show on canvas");
    assert_eq!(
        held(&nodes, Some(shown)),
        [(Role::CheckBox, "Rulers"), (Role::CheckBox, "Guides")]
    );
    assert_eq!(
        nodes[shown].description.as_deref(),
        Some("Drawn over the canvas")
    );
    assert!(nodes[shown].invalid);
    let lone = at(&nodes, Role::NamedGroup, "Grid lines");
    assert_eq!(held(&nodes, Some(lone)), [(Role::CheckBox, "Grid")]);
    assert!(!nodes[lone].invalid);
    assert_eq!(nodes[lone].description, None);
}

/// A rule with no name is still read, as a separator running the way it does, and holds nothing.
#[test]
fn a_rule_is_read_with_the_way_it_runs() {
    reset_layout_runtime();
    focus::clear();
    let rule = StyledContainer::new(
        LayoutStyle::new().width(1.0).height(40.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .role(Role::Separator)
    .oriented(platform_core::Axis::Vertical);
    let root = Container::new(LayoutStyle::new().flex_row(), vec![box_item(rule)]).unwrap();
    let nodes = snapshot_of(root);
    assert_eq!(held(&nodes, None), [(Role::Separator, "")]);
    assert_eq!(nodes[0].orientation, Some(platform_core::Axis::Vertical));
}

/// A note drawn beside a field's label is heard with the field, after what the field says of itself, as well as where it stands.
#[test]
fn a_control_described_by_a_box_hears_its_words_after_its_own() {
    reset_layout_runtime();
    focus::clear();
    let note = Container::new(LayoutStyle::new(), vec![box_item(words("Recommended"))]).unwrap();
    let note_node = note.layout_node();
    let field = drawn_checkbox("Webhook")
        .described(|| Some(String::from("Called on every save")))
        .described_by(move || Some(note_node));
    let plain = drawn_checkbox("Plain").described_by(move || Some(note_node));
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(note), box_item(field), box_item(plain)],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    let field = at(&nodes, Role::CheckBox, "Webhook");
    assert_eq!(
        nodes[field].description.as_deref(),
        Some("Called on every save Recommended")
    );
    let plain = at(&nodes, Role::CheckBox, "Plain");
    assert_eq!(nodes[plain].description.as_deref(), Some("Recommended"));
    assert!(
        read_on_its_own(&nodes, "Recommended"),
        "and where it stands"
    );
}

/// A note drawn beside a group's caption is heard with the group, after what the group says of itself, as a control's is: a box that is no control names the box describing it on itself.
#[test]
fn a_group_described_by_a_box_hears_its_words_after_its_own() {
    use crate::annotation::Accessible;

    reset_layout_runtime();
    focus::clear();
    let note = Container::new(LayoutStyle::new(), vec![box_item(words("Beta"))]).unwrap();
    let note_node = note.layout_node();
    let group = |name: &'static str| {
        StyledContainer::new(
            LayoutStyle::new().flex_column(),
            |_r| RectStyle::default(),
            vec![box_item(drawn_checkbox(name))],
        )
        .unwrap()
        .role(Role::NamedGroup)
        .described_by(move || Some(note_node))
    };
    let described = group("Snap")
        .described(|| Some(String::from("Applies while you drag")))
        .a11y_label(|| "Snapping");
    let plain = group("Rulers").a11y_label(|| "Guides");
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(note), box_item(described), box_item(plain)],
    )
    .unwrap();

    let nodes = snapshot_of(root);
    let described = at(&nodes, Role::NamedGroup, "Snapping");
    assert_eq!(
        nodes[described].description.as_deref(),
        Some("Applies while you drag Beta")
    );
    let plain = at(&nodes, Role::NamedGroup, "Guides");
    assert_eq!(nodes[plain].description.as_deref(), Some("Beta"));
}

/// A dialog drawn over the control that opened it, as one centered over its button is, is read as the dialog: what it draws covers the control rather than labels it.
#[test]
fn a_dialog_drawn_over_its_opener_is_read_as_the_dialog() {
    use crate::annotation::Accessible;
    use crate::{Overlay, WindowRoot, relayout_if_dirty};

    reset_layout_runtime();
    focus::clear();
    let opener = StyledContainer::new(
        LayoutStyle::new().width(120.0).height(30.0),
        |_r| RectStyle::default(),
        vec![box_item(words("Choose"))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let opener_node = opener.layout_node();
    let dialog = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(100.0),
        |_r| RectStyle::default(),
        vec![box_item(words("Accept the terms"))],
    )
    .unwrap()
    .role(Role::Dialog)
    .a11y_label(|| "Terms");
    let centered = || {
        LayoutStyle::new()
            .flex_column()
            .align(layout_core::AlignItems::CENTER)
            .justify(layout_core::JustifyContent::CENTER)
    };
    let layer = Overlay::new(centered(), || Ok(vec![box_item(dialog)]))
        .unwrap()
        .owned_by(opener_node);
    let page = Container::new(
        centered().width(400.0).height(300.0),
        vec![box_item(opener), box_item(layer)],
    )
    .unwrap();
    crate::set_surface_size(geometry_core::Size::new(400.0, 300.0));
    let mut tree = ui_tree::ComponentList::new(WindowRoot::new(Box::new(page)));
    tree.on_event(&Event::WindowResized {
        width: 400,
        height: 300,
    });
    relayout_if_dirty();

    let nodes = snapshot(&tree.commands());
    assert_eq!(names_of(&nodes, Role::Dialog), ["Terms"], "{nodes:#?}");
    assert_eq!(names_of(&nodes, Role::Button), ["Choose"]);
    assert!(read_on_its_own(&nodes, "Accept the terms"));
}

/// A status that says the same words again is read at a new saying, the one thing that changed, which a platform announces as a saying of its own.
#[test]
fn a_status_saying_its_words_again_is_read_at_a_new_saying() {
    use crate::annotation::{Accessible, Announcement};
    reset_layout_runtime();
    focus::clear();
    let said = reactive_core::signal(Announcement::default());
    let status = Container::new(LayoutStyle::new().width(200.0).height(20.0), vec![])
        .unwrap()
        .role(Role::Status)
        .announces(move || said.get());
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(status)]).unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let list = ui_tree::ComponentList::new(root);
    let read = || {
        let nodes = snapshot(&list.commands());
        let status = node_of(&nodes, Role::Status);
        (status.name.clone(), status.utterance)
    };

    said.update(|said| said.say("Position 4 of 4"));
    let (words, first) = read();
    said.update(|said| said.say("Position 4 of 4"));
    let (again, second) = read();

    assert_eq!(words, "Position 4 of 4");
    assert_eq!(again, words);
    assert!(
        first.is_some() && second.is_some() && first != second,
        "{first:?} {second:?}"
    );
    assert_eq!(read().1, second, "a frame drawn again says nothing anew");
}

/// A control named by what it holds says its words and the named boxes among them in the order they are drawn, so a mark named after the words is said after them.
#[test]
fn a_control_says_a_named_box_drawn_after_its_words_after_them() {
    reset_layout_runtime();
    focus::clear();
    let mark = named_box("(external link)", Vec::new());
    let link = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(words("Color guidelines")), box_item(mark)],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {});
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(link)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        names_of(&nodes, Role::Button),
        ["Color guidelines (external link)"]
    );
}

/// A group a reader moves into and given a name, as a navigation menu's panel is, holds the heading and the words inside it, where a group named by what it draws would swallow them.
#[test]
fn a_named_group_a_reader_moves_into_holds_what_it_draws() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let heading = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(words("Releases"))],
    )
    .unwrap()
    .role(Role::Heading(HeadingLevel::Three));
    let panel = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(heading), box_item(words("Notes"))],
    )
    .unwrap()
    .presented(Role::Group, || {})
    .a11y_label(|| "Product");
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(panel)]).unwrap();

    let nodes = snapshot_of(root);
    let panel = at(&nodes, Role::Group, "Product");
    assert_eq!(
        held(&nodes, Some(panel)),
        [
            (Role::Heading(HeadingLevel::Three), "Releases"),
            (Role::Label, "Notes")
        ]
    );
    focus::clear();
}

/// A group of controls that takes the keyboard and is given a name, as a step of a form answered a step at a time is, holds the heading and the words inside it, where a box named by what it draws would swallow them.
#[test]
fn a_named_group_that_takes_the_keyboard_holds_what_it_draws() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let heading = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(words("Contact"))],
    )
    .unwrap()
    .role(Role::Heading(HeadingLevel::Three));
    let step = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(heading), box_item(words("Notes"))],
    )
    .unwrap()
    .takes_focus(Role::NamedGroup)
    .a11y_label(|| "Step");
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(step)]).unwrap();

    let nodes = snapshot_of(root);
    let step = at(&nodes, Role::NamedGroup, "Step");
    assert_eq!(
        held(&nodes, Some(step)),
        [
            (Role::Heading(HeadingLevel::Three), "Contact"),
            (Role::Label, "Notes")
        ]
    );
    focus::clear();
}

/// A role description is what a reader calls the kind of box in place of its role's word, the box keeping its name and holding what it held.
#[test]
fn a_role_description_is_said_in_place_of_the_role_word() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let slide = Container::new(
        LayoutStyle::new().flex_row(),
        vec![box_item(pressable("Edit"))],
    )
    .unwrap()
    .role(Role::NamedGroup)
    .a11y_label(|| "1 of 3")
    .role_description(|| "slide");
    let carousel = Container::new(LayoutStyle::new().flex_column(), vec![box_item(slide)])
        .unwrap()
        .role(Role::Section)
        .a11y_label(|| "Templates")
        .role_description(|| "carousel");
    let root = Container::new(LayoutStyle::new().flex_column(), vec![box_item(carousel)]).unwrap();

    let nodes = snapshot_of(root);
    assert_eq!(
        platform_core::accessibility::transcript(&nodes),
        "Templates, carousel\n  1 of 3, slide\n    Edit, button"
    );
    focus::clear();
}

/// An inert box is told to no reader while it is inert, as a document's `inert` takes it out of the tree, and is heard again once it is not.
#[test]
fn an_inert_box_is_heard_only_once_it_is_not() {
    reset_layout_runtime();
    focus::clear();
    let away = reactive_core::signal(true);
    let pane = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_r| RectStyle::default(),
        vec![box_item(pressable("Duplicate")), box_item(words("Logo"))],
    )
    .unwrap()
    .inert(move || away.get());
    let root = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(pressable("Export")), box_item(pane)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let tree = ui_tree::ComponentList::new(root);
    let heard = || platform_core::accessibility::transcript(&snapshot(&tree.commands()));
    assert_eq!(heard(), "Export, button");
    away.set(false);
    assert_eq!(heard(), "Export, button\nDuplicate, button\nLogo");
    focus::clear();
}

/// A part of a log that is still being written is read where it stands and marked as one whose changes are not announced, for as long as it says so; a status inside it still speaks.
#[test]
fn a_silent_part_of_a_log_is_read_but_not_announced_while_it_says_so() {
    use crate::annotation::Accessible;
    reset_layout_runtime();
    focus::clear();
    let writing = reactive_core::signal(true);
    let part = Container::new(
        LayoutStyle::new().flex_column(),
        vec![
            box_item(words("The answer")),
            box_item(
                Container::new(
                    LayoutStyle::new().flex_column(),
                    vec![box_item(words("Half done"))],
                )
                .unwrap()
                .role(Role::Status),
            ),
        ],
    )
    .unwrap()
    .silent(move || writing.get());
    let log = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(words("The question")), box_item(part)],
    )
    .unwrap()
    .role(Role::Log);
    compute_layout(
        log.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let tree = ui_tree::ComponentList::new(log);
    let silent = || -> Vec<(String, bool)> {
        snapshot(&tree.commands())
            .into_iter()
            .filter(|node| node.role == Role::Label)
            .map(|node| (node.name, node.silent))
            .collect()
    };
    let read = |answer: bool| {
        vec![
            ("The question".to_string(), false),
            ("The answer".to_string(), answer),
            ("Half done".to_string(), false),
        ]
    };
    assert_eq!(silent(), read(true));

    writing.set(false);
    assert_eq!(silent(), read(false));
}
