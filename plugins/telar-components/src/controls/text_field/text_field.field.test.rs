use telar::testing::lay_out;
use telar::{
    AccessNode, BODY_TEXT_CONTRAST, ColorScheme, ComponentList, DrawCommand, Rect, Role,
    ThemeTokens, focus, register_mode, relayout_if_dirty, set_mode, set_mode_scheme,
};

use super::*;
use crate::{FieldGroupProps, FieldProps, field, field_group};

const RECEIPT: &str = "Only used to send your receipt";
const NO_AT: &str = "Enter an address with an @";

fn wrapped(field_props: FieldProps, props: TextFieldPropsBuilder) -> Children {
    let props = std::cell::RefCell::new(Some(props));
    let control = Children::one(move || {
        text_field(
            props
                .borrow_mut()
                .take()
                .expect("the control is built once")
                .build(),
        )
    });
    Children::one({
        let field_props = std::cell::RefCell::new(Some(field_props));
        move || {
            field(FieldProps {
                children: control.clone(),
                ..field_props
                    .borrow_mut()
                    .take()
                    .expect("the field is built once")
            })
        }
    })
}

fn mounted(build: Children, width: f32) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let mut built = build.build().unwrap();
    let item = built.pop().expect("one item is built");
    lay_out(item.layout_node(), width, 400.0);
    let tree = ComponentList::new(item);
    settle(&tree);
    tree
}

fn in_field(field_props: FieldProps, props: TextFieldPropsBuilder) -> ComponentList {
    mounted(wrapped(field_props, props), 400.0)
}

fn settle(tree: &ComponentList) {
    relayout_if_dirty();
    let _ = tree.commands();
}

fn read(tree: &ComponentList) -> Vec<AccessNode> {
    telar::inspect::snapshot(&tree.commands())
}

fn the_field(tree: &ComponentList) -> AccessNode {
    read(tree)
        .into_iter()
        .find(|node| matches!(node.role, Role::TextInput | Role::MultilineTextInput))
        .expect("the field is read")
}

fn drawn_text(tree: &ComponentList, text: &str) -> Option<Color> {
    tree.commands().iter().find_map(|command| match command {
        DrawCommand::Text {
            text: drawn, style, ..
        } if drawn.as_ref() == text => Some(style.color.solid_color()),
        _ => None,
    })
}

fn ink_of(tree: &ComponentList, text: &str) -> Color {
    drawn_text(tree, text).unwrap_or_else(|| panic!("`{text}` is drawn"))
}

/// Where a reader is told the text named `name` stands.
fn read_at(tree: &ComponentList, name: &str) -> Rect {
    read(tree)
        .into_iter()
        .find(|node| node.name == name)
        .unwrap_or_else(|| panic!("`{name}` is read"))
        .rect
}

/// The frame a field draws, found by the border it alone is drawn with, and the color of that border.
fn frame_of(tree: &ComponentList) -> (Rect, Color) {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { rect, style } => {
                Some((*rect, style.border.as_ref()?.paint.solid_color()))
            }
            _ => None,
        })
        .expect("the field draws its frame")
}

/// A field around a text field describes it with its description and then its error, makes it invalid while the error lasts, and draws both under the box.
#[test]
fn a_field_s_error_makes_the_text_field_invalid_and_is_said_after_the_description() {
    let error = signal(Some(NO_AT.to_string()));
    let tree = in_field(
        FieldProps::props()
            .description(RECEIPT)
            .error(Reactive::of(move || error.get().into_iter().collect()))
            .build(),
        TextFieldProps::props().label("Email"),
    );
    let read = the_field(&tree);
    assert!(read.invalid);
    assert_eq!(
        read.description.as_deref(),
        Some(format!("{RECEIPT} {NO_AT}").as_str())
    );
    assert!(drawn_text(&tree, RECEIPT).is_some() && drawn_text(&tree, NO_AT).is_some());

    error.set(None);
    settle(&tree);
    let read = the_field(&tree);
    assert!(!read.invalid, "no error is nothing wrong");
    assert_eq!(read.description.as_deref(), Some(RECEIPT));
    assert!(drawn_text(&tree, NO_AT).is_none());
    assert!(drawn_text(&tree, RECEIPT).is_some());
}

/// A text field in no field is described by nothing and is neither invalid nor required, with no mark after its caption.
#[test]
fn a_text_field_in_no_field_is_described_by_nothing() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let item = text_field(TextFieldProps::props().label("Name").build()).unwrap();
    lay_out(item.layout_node(), 400.0, 400.0);
    let tree = ComponentList::new(item);
    settle(&tree);
    let read = the_field(&tree);
    assert!(!read.required && !read.invalid);
    assert_eq!(read.description, None);
    assert!(drawn_text(&tree, shared::REQUIRED_MARK).is_none());
}

/// While the field is required, the text field is announced required and its caption is followed by the mark, which a reader does not hear as a word of its name.
#[test]
fn a_required_field_announces_the_text_field_required_and_marks_its_caption() {
    let required = signal(true);
    let tree = in_field(
        FieldProps::props()
            .required(Reactive::of(move || required.get()))
            .build(),
        TextFieldProps::props().label("Name"),
    );
    assert!(the_field(&tree).required);
    let drawn = telar::testing::texts(&tree);
    let caption = drawn
        .iter()
        .position(|text| text == "Name")
        .expect("the caption is drawn");
    assert_eq!(
        drawn.get(caption + 1).map(String::as_str),
        Some(shared::REQUIRED_MARK),
        "the mark follows the caption"
    );
    assert!(
        read(&tree).iter().all(|node| !node.name.contains('*')),
        "nothing a reader hears says the mark"
    );

    required.set(false);
    settle(&tree);
    assert!(!the_field(&tree).required);
    assert!(drawn_text(&tree, shared::REQUIRED_MARK).is_none());
}

#[derive(Clone)]
struct Plain;

impl ThemeTokens for Plain {}

#[derive(Clone)]
struct PaleError;

impl ThemeTokens for PaleError {
    fn error(&self) -> Color {
        Color::rgba(1.0, 0.75, 0.78, 1.0)
    }
}

/// The error and the required mark are read at 4.5:1 on the surface in either mode, even where the theme's error color alone would not be.
#[test]
fn the_error_and_the_mark_read_at_body_contrast_in_either_mode() {
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        for pale in [false, true] {
            match pale {
                true => telar::set_theme(PaleError),
                false => telar::set_theme(Plain),
            }
            let id = format!("{scheme:?}");
            let id = register_mode(id, || {});
            set_mode_scheme(&id, scheme);
            set_mode(&id);
            let tree = in_field(
                FieldProps::props().required(true).error(NO_AT).build(),
                TextFieldProps::props().label("Email"),
            );
            let surface = telar::use_theme_tokens().surface();
            for drawn in [NO_AT, shared::REQUIRED_MARK] {
                let ratio = surface.contrast_ratio(ink_of(&tree, drawn));
                assert!(
                    ratio >= BODY_TEXT_CONTRAST,
                    "{scheme:?}, pale {pale}: `{drawn}` reads at {ratio:.2}:1"
                );
            }
        }
    }
}

/// The box itself shows which control the error is about, framed in the error's color while the field has one.
#[test]
fn the_frame_takes_the_error_color_while_the_field_has_an_error() {
    let wrong = in_field(
        FieldProps::props().error("Required").build(),
        TextFieldProps::props(),
    );
    assert_eq!(frame_of(&wrong).1, shared::error_ink());
    let fine = in_field(FieldProps::props().build(), TextFieldProps::props());
    assert_ne!(frame_of(&fine).1, shared::error_ink());
}

/// The count ends the line under the box, on the description's line and at the box's end edge, while the description starts at the box's start edge.
#[test]
fn the_count_ends_the_line_the_description_starts() {
    let tree = in_field(
        FieldProps::props().description(RECEIPT).build(),
        TextFieldProps::props()
            .label("Email")
            .counter(true)
            .max_length(40),
    );
    let (frame, _) = frame_of(&tree);
    let description = read_at(&tree, RECEIPT);
    let count = read_at(&tree, "0 of 40 characters");
    assert_eq!(description.x, frame.x, "the texts line up with the box");
    assert_eq!(count.y, description.y, "one line holds both");
    assert_eq!(count.x + count.width, frame.x + frame.width);
    assert!(description.x + description.width <= count.x);
}

/// A long description wraps in the room the count leaves it, rather than running under the count or widening the field.
#[test]
fn a_long_description_wraps_beside_the_count() {
    let long =
        "Shown beside this version in the history, where everyone who opens the file can read it";
    let tree = in_field(
        FieldProps::props().description(long).build(),
        TextFieldProps::props().counter(true).max_length(40),
    );
    let (frame, _) = frame_of(&tree);
    let description = read_at(&tree, long);
    let count = read_at(&tree, "0 of 40 characters");
    assert!(description.x + description.width <= count.x);
    assert!(description.height > count.height, "the description wraps");
    assert_eq!(count.x + count.width, frame.x + frame.width);
}

/// The field around a text field takes the text field's width where what holds it leaves the room, and narrows with a column narrower than that, the box with it.
#[test]
fn the_field_takes_the_text_field_s_width() {
    for (room, expected) in [
        (
            800.0,
            TextFieldTokens::current().width(ControlSize::Regular),
        ),
        (120.0, 120.0),
    ] {
        let tree = mounted(
            wrapped(
                FieldProps::props().description(RECEIPT).build(),
                TextFieldProps::props().label("Email"),
            ),
            room,
        );
        assert_eq!(frame_of(&tree).0.width, expected, "in {room}");
    }
}

/// Inside a disabled field group, a text field is announced disabled, its frame and text are drawn muted, and it is enabled again once the group is.
#[test]
fn a_disabled_group_disables_and_mutes_the_text_field() {
    let disabled = signal(true);
    let value = signal(String::from("Ada"));
    let tree = mounted(
        Children::one(move || {
            field_group(
                FieldGroupProps::props()
                    .label("Profile")
                    .disabled(Reactive::of(move || disabled.get()))
                    .children(Children::one(move || {
                        text_field(TextFieldProps::props().label("Name").value(value).build())
                    }))
                    .build(),
            )
        }),
        400.0,
    );
    let enabled = || {
        focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == Role::TextInput)
            .expect("the field is exposed")
            .enabled
    };
    assert!(!enabled());
    assert_eq!(frame_of(&tree).1, shared::muted());
    assert_eq!(ink_of(&tree, "Ada"), shared::muted());
    disabled.set(false);
    settle(&tree);
    assert!(enabled());
    assert_ne!(frame_of(&tree).1, shared::muted());
    assert_ne!(ink_of(&tree, "Ada"), shared::muted());
}
