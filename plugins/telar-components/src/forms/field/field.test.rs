use telar::testing::Scoped;
use telar::{
    AccessNode, Children, Color, ComponentList, ControlSize, DrawCommand, LayoutItem, Role, signal,
};

use crate::{CheckboxProps, FieldProps, checkbox, field};

const SNAPPING: &str = "Objects snap to the 8 px grid as you move them";

fn around_checkbox(
    field_props: FieldProps,
    checkbox_props: CheckboxProps,
) -> Scoped<ComponentList> {
    let props = std::cell::RefCell::new(Some(checkbox_props));
    let control = Children::one(move || {
        checkbox(
            props
                .borrow_mut()
                .take()
                .expect("the control is built once"),
        )
    });
    telar::testing::scoped(|| {
        let item: Box<dyn LayoutItem> = field(FieldProps {
            children: control,
            ..field_props
        })
        .unwrap();
        telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
        ComponentList::new(item)
    })
}

fn heard(tree: &ComponentList) -> Vec<AccessNode> {
    telar::inspect::snapshot(&tree.commands())
}

fn frame_of_the_box(tree: &ComponentList) -> Color {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { style, .. } if style.fill.is_some() => {
                Some(style.border.as_ref()?.paint.solid_color())
            }
            _ => None,
        })
        .expect("a checkbox paints its framed box")
}

fn described(description: &'static str) -> FieldProps {
    FieldProps::props().description(description).build()
}

/// While the field has an error, the box of a checkbox that is off is framed in the danger tone; with no error it keeps the control frame.
#[test]
fn an_error_frames_an_unchecked_box_in_the_danger_tone() {
    for error in [true, false] {
        crate::test_support::fresh_layout_runtime();
        let mut props = FieldProps::props().build();
        if error {
            props.error = telar::Reactive::constant(vec![String::from("Accept the license")]);
        }
        let tree = around_checkbox(
            props,
            CheckboxProps::props()
                .label("Accept the export license")
                .build(),
        );
        let expected = match error {
            true => crate::shared::error_ink(),
            false => telar::use_theme_tokens().control_border(),
        };
        assert_eq!(frame_of_the_box(&tree), expected, "error {error}");
    }
}

/// A checked box in a field with an error is still filled and framed in its tone: the danger frame is for the box that is off.
#[test]
fn a_checked_box_keeps_its_tone_in_a_field_with_an_error() {
    crate::test_support::fresh_layout_runtime();
    let tree = around_checkbox(
        FieldProps::props().error("Not this one").build(),
        CheckboxProps::props()
            .label("Accept the export license")
            .selected(signal(true))
            .build(),
    );
    assert_ne!(frame_of_the_box(&tree), crate::shared::error_ink());
}

/// The description lines up with the checkbox's label, past the box and the gap after it, at every size; with the label hidden it lines up with the box.
#[test]
fn the_texts_under_a_checkbox_line_up_with_its_label() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        for hidden in [false, true] {
            crate::test_support::fresh_layout_runtime();
            let mut field_props = described(SNAPPING);
            field_props.size = size;
            let tree = around_checkbox(
                field_props,
                CheckboxProps::props()
                    .label("Snap to grid")
                    .label_hidden(hidden)
                    .size(size)
                    .build(),
            );
            let nodes = heard(&tree);
            let checkbox = nodes
                .iter()
                .find(|node| node.role == Role::CheckBox)
                .expect("the checkbox is heard");
            let box_start = crate::test_support::drawn(Role::CheckBox)[0].x;
            let description = nodes
                .iter()
                .find(|node| node.name == SNAPPING)
                .expect("the description is read");
            let expected = match hidden {
                false => box_start + crate::metrics::icon_size(size) + crate::metrics::gap_md(size),
                true => box_start,
            };
            assert_eq!(description.rect.x, expected, "{size:?} hidden {hidden}");
            assert_eq!(checkbox.description.as_deref(), Some(SNAPPING));
        }
    }
}

/// The error is drawn in the danger tone inside a region a reader follows, which is there before any error is, so an error arriving in it is announced.
#[test]
fn the_error_is_drawn_in_the_danger_tone_in_a_region_that_is_always_there() {
    crate::test_support::fresh_layout_runtime();
    let error = signal(Vec::<String>::new());
    let mut props = described(SNAPPING);
    props.error = telar::Reactive::of(move || error.get());
    let tree = around_checkbox(props, CheckboxProps::props().label("Snap to grid").build());
    let document = telar::testing::on_a_document();
    let status = |tree: &ComponentList| {
        tree.commands()
            .iter()
            .filter(|command| matches!(command, DrawCommand::PushElement { element } if element.semantics.role == Role::Status))
            .count()
    };
    assert_eq!(status(&tree), 1, "the region is there with nothing in it");
    error.set(vec![String::from("Turn the grid on to snap")]);
    telar::relayout_if_dirty();
    assert_eq!(status(&tree), 1);
    drop(document);
    let ink = tree.commands().iter().find_map(|command| match command {
        DrawCommand::Text { text, style, .. } if &**text == "Turn the grid on to snap" => {
            Some(style.color.solid_color())
        }
        _ => None,
    });
    assert_eq!(ink, Some(crate::shared::error_ink()));
}

/// A checkbox in a field and under a tooltip is described by both, the field's description and error first and the tooltip's text after, neither taking the other's place, whichever was declared last.
#[test]
fn a_checkbox_in_a_field_and_a_tooltip_is_described_by_both() {
    crate::test_support::fresh_layout_runtime();
    let error = signal(Vec::<String>::new());
    let mut props = described("Objects snap to the grid");
    props.error = telar::Reactive::of(move || error.get());
    props.children = Children::one(|| {
        crate::tooltip(
            crate::TooltipProps::props()
                .text("Shift turns snapping off while you drag")
                .children(Children::one(|| {
                    checkbox(CheckboxProps::props().label("Snap to grid").build())
                }))
                .build(),
        )
    });
    let item = field(props).unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
    let tree = ComponentList::new(item);
    let said = |tree: &ComponentList| {
        heard(tree)
            .into_iter()
            .find(|node| node.role == Role::CheckBox)
            .expect("the checkbox is heard")
            .description
    };
    assert_eq!(
        said(&tree).as_deref(),
        Some("Objects snap to the grid Shift turns snapping off while you drag")
    );
    error.set(vec![String::from("Turn the grid on first")]);
    assert_eq!(
        said(&tree).as_deref(),
        Some(
            "Objects snap to the grid Turn the grid on first Shift turns snapping off while you drag"
        )
    );
}

fn drawn_marks(tree: &ComponentList) -> Vec<Color> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, style, .. } if &**text == crate::shared::REQUIRED_MARK => {
                Some(style.color.solid_color())
            }
            _ => None,
        })
        .collect()
}

/// A checkbox in a required field draws the required mark after its label, in the danger ink and out of its name, which a reader hears as required instead; a hidden label draws no mark, nor does a field that is not required.
#[test]
fn a_required_field_marks_its_checkbox_label() {
    for (required, hidden, marked) in [
        (true, false, true),
        (true, true, false),
        (false, false, false),
    ] {
        crate::test_support::fresh_layout_runtime();
        let tree = around_checkbox(
            FieldProps::props().required(required).build(),
            CheckboxProps::props()
                .label("Accept the export license")
                .label_hidden(hidden)
                .build(),
        );
        let expected = match marked {
            true => vec![crate::shared::error_ink()],
            false => Vec::new(),
        };
        assert_eq!(
            drawn_marks(&tree),
            expected,
            "required {required} hidden {hidden}"
        );
        let checkbox = heard(&tree)
            .into_iter()
            .find(|node| node.role == Role::CheckBox)
            .expect("the checkbox is heard");
        assert_eq!(checkbox.name, "Accept the export license");
        assert_eq!(checkbox.required, required);
    }
}

/// Several errors are drawn a line each, in order and in the danger tone, and said in that order after the description; the control is invalid while any is left.
#[test]
fn several_errors_are_drawn_a_line_each_and_said_in_order() {
    crate::test_support::fresh_layout_runtime();
    let errors = signal(vec![
        String::from("Accept the license"),
        String::from("Choose a folder to export to"),
    ]);
    let mut props = described("Exports every layer");
    props.error = telar::Reactive::of(move || errors.get());
    let tree = around_checkbox(
        props,
        CheckboxProps::props()
            .label("Accept the export license")
            .build(),
    );
    let lines = |tree: &ComponentList| -> Vec<(String, Color)> {
        tree.commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Text { text, style, .. }
                    if text.starts_with("Accept the l") || text.starts_with("Choose") =>
                {
                    Some((text.to_string(), style.color.solid_color()))
                }
                _ => None,
            })
            .collect()
    };
    let danger = crate::shared::error_ink();
    assert_eq!(
        lines(&tree),
        [
            (String::from("Accept the license"), danger),
            (String::from("Choose a folder to export to"), danger),
        ]
    );
    let checkbox = || {
        heard(&tree)
            .into_iter()
            .find(|node| node.role == Role::CheckBox)
            .expect("the checkbox is heard")
    };
    assert_eq!(
        checkbox().description.as_deref(),
        Some("Exports every layer Accept the license Choose a folder to export to")
    );
    assert!(checkbox().invalid);
    errors.set(Vec::new());
    assert!(lines(&tree).is_empty());
    assert!(!checkbox().invalid);
}

/// A control set in a slot of the field's control, a checkbox in a text input's `footer`, is no member of the field: the field describes, marks invalid and requires the text input alone.
#[test]
fn a_control_in_a_slot_of_the_field_s_control_is_no_member_of_the_field() {
    crate::test_support::fresh_layout_runtime();
    let footer = Children::one(|| {
        checkbox(
            CheckboxProps::props()
                .label("Send on Enter")
                .size(ControlSize::Small)
                .build(),
        )
    });
    let control = Children::one(move || {
        crate::text_input(
            crate::TextInputProps::props()
                .label("Message")
                .footer(footer)
                .build(),
        )
    });
    let tree = telar::testing::scoped(|| {
        let item = field(
            FieldProps::props()
                .description("Seen by everyone in the channel")
                .error(vec![String::from("Too long")])
                .required(true)
                .children(control)
                .build(),
        )
        .unwrap();
        telar::testing::lay_out(item.layout_node(), 400.0, 300.0);
        ComponentList::new(item)
    });
    let heard = heard(&tree);
    let control = |role: Role| {
        heard
            .iter()
            .find(|node| node.role == role)
            .unwrap_or_else(|| panic!("the {role:?} is heard"))
    };
    let (message, checkbox) = (control(Role::TextInput), control(Role::CheckBox));
    assert_eq!(
        message.description.as_deref(),
        Some("Seen by everyone in the channel Too long")
    );
    assert!(message.invalid && message.required);
    assert_eq!(checkbox.description, None);
    assert!(!checkbox.invalid && !checkbox.required);
}

/// The marks drawn before what is wrong with a field, read by the ink they are in.
fn error_marks(tree: &ComponentList) -> usize {
    crate::test_support::icon_inks(&tree.commands())
        .into_iter()
        .filter(|ink| ink.solid_color() == crate::shared::error_ink())
        .count()
}

#[test]
fn each_error_stands_after_a_mark_unless_the_theme_leaves_it_out() {
    for (error_mark_hidden, marked) in [(None, true), (Some(true), false)] {
        crate::test_support::fresh_layout_runtime();
        telar::set_theme(crate::test_support::TokensTheme {
            role: 0.0,
            tokens: Some(crate::FieldTokens { error_mark_hidden }),
        });
        let error = "Accept the license";
        let props = FieldProps::props().error(error).build();
        let tree = around_checkbox(props, CheckboxProps::props().label("License").build());
        assert_eq!(error_marks(&tree) > 0, marked, "{error_mark_hidden:?}");
        assert!(
            !heard(&tree).iter().any(|node| node.role == Role::Drawing),
            "a reader hears the words alone"
        );
        assert!(crate::test_support::find_text(&tree.commands(), error));
    }
}
