use std::rc::Rc;

use telar::testing::{Scoped, press, scoped};
use telar::{
    AvailableSpace, ComponentList, Delivery, DrawCommand, Event, Key, ModifiersState, NamedKey,
    compute_layout, layout_signal, new_container,
};

use crate::controls::text_input::text_input::*;
use crate::shared;
use crate::test_support::find_text;
use telar::{
    Border, BorderRadius, LayoutItem, LayoutStyle, PasteAnswer, PasteRequest, Reactive, RectStyle,
    RwSignal, StyledContainer, SurfaceAmendment, TextWrap, signal,
};

// Returns the field mounted and its absolute box rect. Valid only when `label` is empty: a labeled field's outer node is the wrapping column, offset above the box by the caption row.
fn laid_out_field(props: TextInputProps) -> (Scoped<ComponentList>, telar::Rect) {
    crate::test_support::fresh_layout_runtime();
    lay_out_field(props)
}

fn lay_out_field(props: TextInputProps) -> (Scoped<ComponentList>, telar::Rect) {
    let mut rect = None;
    let tree = scoped(|| {
        let field = text_input(props).unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(200.0),
            &[field.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(200.0),
        )
        .unwrap();
        rect = Some(layout_signal(field.layout_node()).unwrap().get());
        ComponentList::new(field)
    });
    (tree, rect.expect("the field is laid out as it is built"))
}

/// The §1.4 bug, made unwritable: a properties panel that says its region is 11px used to get a field at 14.98 among 11px labels, with no attribute to correct it — `TextInputProps` has no size.
#[test]
fn a_field_takes_the_size_the_region_around_it_declared() {
    let value = signal("hi".to_string());
    crate::test_support::fresh_layout_runtime();
    let field = text_input(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .value(value)
            .build(),
    )
    .unwrap();
    let box_node = field.layout_node();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(200.0),
        &[box_node],
    )
    .unwrap();
    telar::declare(root, telar::Declared::default().with_font_size(11.0));
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let tree = ComponentList::new(field);
    let size = tree
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCommand::Text { text, style, .. } if text.as_ref() == "hi" => Some(style.font_size),
            _ => None,
        })
        .expect("the field drew its value");
    assert_eq!(size, 11.0);

    let height = layout_signal(box_node).unwrap().get().height;
    assert_eq!(
        height,
        shared::control_height(telar::ControlSize::Regular),
        "the box stays one control tall whatever size its text is, so it stands level with a button beside it"
    );
}

#[test]
fn controlled_value_renders_as_input_text() {
    let value = signal("hi".to_string());
    let (tree, _) = laid_out_field(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .value(value)
            .build(),
    );
    assert!(
        find_text(&tree.commands(), "hi"),
        "a controlled value is what the field draws"
    );
}

#[test]
fn empty_value_renders_placeholder() {
    let (tree, _) = laid_out_field(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .placeholder("Search…")
            .build(),
    );
    assert!(
        find_text(&tree.commands(), "Search…"),
        "an empty field draws its placeholder instead"
    );
}

#[test]
fn typing_into_a_focused_field_edits_the_bound_signal() {
    let value = signal("a".to_string());
    let (mut tree, rect) = laid_out_field(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .value(value)
            .build(),
    );
    let _ = tree.commands();

    // Past the end of what is in it, which is where a press puts the caret.
    let press_x = (rect.x + rect.width
        - TextInputTokens::current().pad_x(telar::ControlSize::Regular)
        - 2.0) as f64;
    let press_y = (rect.y + rect.height / 2.0) as f64;
    tree.on_event(&press(press_x, press_y));
    tree.on_event(&Event::KeyPressed {
        key: Key::Char('z'),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    });

    assert_eq!(value.get(), "az");
}

#[test]
fn enter_fires_on_submit_while_focused() {
    use std::cell::Cell;

    let value = signal("a".to_string());
    let fired = Rc::new(Cell::new(false));
    let sink = fired.clone();
    let (mut tree, rect) = laid_out_field(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .value(value)
            .on_submit(move || sink.set(true))
            .build(),
    );
    let _ = tree.commands();

    let press_x = (rect.x + rect.width
        - TextInputTokens::current().pad_x(telar::ControlSize::Regular)
        - 2.0) as f64;
    let press_y = (rect.y + rect.height / 2.0) as f64;
    tree.on_event(&press(press_x, press_y));
    tree.on_event(&Event::KeyPressed {
        key: Key::Named(NamedKey::Enter),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    });

    assert!(fired.get(), "Enter while focused should fire on_submit");
}

#[test]
fn label_adds_a_caption_row_above_the_box() {
    let (tree, _) = laid_out_field(
        TextInputProps::props()
            .label("Name")
            .placeholder("Type your name")
            .build(),
    );
    assert!(
        find_text(&tree.commands(), "Name"),
        "the caption row draws the label"
    );
    assert!(
        find_text(&tree.commands(), "Type your name"),
        "and the box still draws its placeholder"
    );
}

#[test]
fn a_key_hook_hears_keys_first_and_takes_only_the_ones_it_answers() {
    use std::cell::{Cell, RefCell};

    let value = signal("a".to_string());
    let submitted = Rc::new(Cell::new(false));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (submit, sink) = (submitted.clone(), heard.clone());
    let (mut tree, rect) = laid_out_field(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .value(value)
            .on_submit(move || submit.set(true))
            .on_key(Rc::new(move |key: &Key, _: ModifiersState| {
                sink.borrow_mut().push(key.clone());
                matches!(key, Key::Named(NamedKey::Enter))
            }))
            .build(),
    );
    let _ = tree.commands();
    tree.on_event(&press(
        (rect.x + rect.width - TextInputTokens::current().pad_x(telar::ControlSize::Regular) - 2.0)
            as f64,
        (rect.y + rect.height / 2.0) as f64,
    ));
    for key in [Key::Named(NamedKey::Enter), Key::Char('z')] {
        tree.on_event(&Event::KeyPressed {
            key,
            modifiers: ModifiersState::default(),
            unmodified: None,
            delivery: Delivery::Direct,
        });
    }

    assert!(!submitted.get(), "the hook took Enter");
    assert_eq!(value.get(), "az", "and left the letter to the field");
    assert_eq!(
        *heard.borrow(),
        [Key::Named(NamedKey::Enter), Key::Char('z')]
    );
}

#[test]
fn a_field_points_a_reader_at_the_suggestion_its_cursor_is_on() {
    crate::test_support::fresh_layout_runtime();
    let row = StyledContainer::new(LayoutStyle::new(), |_r| RectStyle::default(), vec![])
        .unwrap()
        .presented(telar::focus::Role::Option, || {});
    let suggestion = row.focus_id().expect("a presented row has an id");
    let (_field, _) = lay_out_field(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .active_descendant(Rc::new(move || Some(suggestion)))
            .build(),
    );
    let input = telar::focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == telar::focus::Role::TextInput)
        .map(|exposed| exposed.id)
        .max()
        .expect("the field is in the tab order");
    assert_eq!(
        telar::focus::active_descendant_state(input),
        Some(suggestion)
    );
}

/// The control is the input, and an input as tall as its bare line (18px at the workbench's 13) was a target too small to be sure of — while the box drawn around it, padding included, was not.
#[test]
fn the_input_is_as_tall_as_the_box_so_the_whole_field_is_the_target() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let field = text_input(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(200.0),
        &[field.layout_node()],
    )
    .unwrap();
    telar::declare(root, telar::Declared::default().with_font_size(13.0));
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();

    let input = telar::focus::exposed()
        .into_iter()
        .find(|e| e.role == telar::focus::Role::TextInput)
        .expect("the field exposes its input");
    let target = layout_signal(input.node).unwrap().get();
    let boxed = layout_signal(field.layout_node()).unwrap().get();
    assert!(
        target.height >= shared::MIN_TARGET,
        "the input is a full-size target: {target:?}"
    );
    assert_eq!(
        target.height, boxed.height,
        "and is the whole height of the box: {target:?} in {boxed:?}"
    );
}

/// A field is one line however long its value: drawn whole and cut at the box, not wrapped onto a second row that ran out of a box one control tall.
#[test]
fn a_long_value_is_drawn_on_the_field_s_one_line() {
    const LONG: &str =
        "a value far longer than the field it is typed into, which used to wrap onto a second row";
    let value = signal(LONG.to_string());
    let (tree, rect) = laid_out_field(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .value(value)
            .build(),
    );
    let commands = tree.commands();
    let wrap = commands
        .iter()
        .find_map(|c| match c {
            DrawCommand::Text { text, style, .. } if text.as_ref() == LONG => Some(style.text_wrap),
            _ => None,
        })
        .expect("the field drew its value");
    assert_eq!(wrap, TextWrap::NoWrap);
    assert!(
        commands
            .iter()
            .any(|c| matches!(c, DrawCommand::PushClip { .. })),
        "and cut it at the box"
    );
    assert_eq!(
        rect.height,
        shared::control_height(telar::ControlSize::Regular)
    );
}

fn mounted(props: TextInputProps) -> Scoped<ComponentList> {
    laid_out_field(props).0
}

#[test]
fn the_corner_is_the_theme_s_control_role_until_the_text_input_tokens_name_one() {
    crate::test_support::assert_corner_follows_the_role_until_the_tokens_name_one(
        || {
            mounted(
                TextInputProps::props()
                    .label("Name")
                    .label_hidden(true)
                    .build(),
            )
        },
        |tree| crate::test_support::first_painted(tree).radius,
        |_, role| BorderRadius::all(role),
        |radius| TextInputTokens {
            radius: Some(radius),
            ..TextInputTokens::default()
        },
    );
}

#[derive(Clone)]
struct Hairline(f32);

impl telar::ThemeTokens for Hairline {
    fn border_width(&self) -> f32 {
        self.0
    }
}

#[test]
fn the_frame_is_the_theme_s_control_boundary_at_its_hairline_width() {
    telar::set_theme(Hairline(3.0));
    let tree = mounted(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .build(),
    );
    assert_eq!(
        crate::test_support::first_painted(&tree).border,
        Some(Border::uniform(
            telar::use_theme_tokens().control_border(),
            3.0
        ))
    );
}

#[test]
fn a_style_amendment_reshapes_the_box() {
    let flat: SurfaceAmendment =
        Rc::new(|s: RectStyle, _: telar::Rect| s.with_radius(BorderRadius::all(0.0)));
    let tree = mounted(
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .style(flat)
            .build(),
    );
    let painted = crate::test_support::first_painted(&tree);
    assert_eq!(painted.radius, BorderRadius::all(0.0));
    assert!(painted.border.is_some(), "the rest of the paint is kept");
}

/// A field with no width of its own takes the theme's measure at its size, and so does the caption column around it.
#[test]
fn the_default_width_follows_the_size() {
    for size in [
        telar::ControlSize::Small,
        telar::ControlSize::Regular,
        telar::ControlSize::Large,
    ] {
        crate::test_support::fresh_layout_runtime();
        let laid = scoped(|| {
            let field =
                text_input(TextInputProps::props().label("Name").size(size).build()).unwrap();
            let rect = layout_signal(field.layout_node()).unwrap();
            let root = new_container(
                LayoutStyle::new().flex_column().width(800.0).height(200.0),
                &[field.layout_node()],
            )
            .unwrap();
            (field, rect, root)
        });
        let (_, rect, root) = &*laid;
        compute_layout(
            *root,
            AvailableSpace::Definite(800.0),
            AvailableSpace::Definite(200.0),
        )
        .unwrap();
        let width = shared::measure(size, WIDTH_EMS);
        assert_eq!(TextInputTokens::current().width(size), width, "{size:?}");
        assert_eq!(rect.get().width, width, "{size:?}");
    }
}

/// The fields a call can place, one for each box that can be the outermost: the frame alone, a caption's column around it, and a column holding the count under it.
fn every_outermost_box() -> [TextInputProps; 3] {
    [
        TextInputProps::props()
            .label("Name")
            .label_hidden(true)
            .build(),
        TextInputProps::props().label("Name").build(),
        TextInputProps::props().label("Name").counter(true).build(),
    ]
}

/// The frame a laid-out field draws, found by the border it alone is drawn with.
fn frame_of(tree: &ComponentList) -> telar::Rect {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { rect, style } if style.border.is_some() => Some(*rect),
            _ => None,
        })
        .expect("the field draws its frame")
}

/// A column narrower than a field's width narrows the field, frame and all, instead of letting it overflow.
#[test]
fn a_field_narrows_to_a_column_narrower_than_its_width() {
    for props in every_outermost_box() {
        crate::test_support::fresh_layout_runtime();
        let laid = scoped(|| {
            let field = text_input(props).unwrap();
            let rect = telar::testing::lay_out(field.layout_node(), 120.0, 200.0);
            (rect, ComponentList::new(field))
        });
        let (rect, tree) = &*laid;
        assert!(TextInputTokens::current().width(telar::ControlSize::Regular) > 120.0);
        assert_eq!(rect.width, 120.0);
        assert_eq!(frame_of(tree).width, 120.0);
    }
}

/// A call placing a field wider than its width widens the frame with it, whichever of its boxes the call places.
#[test]
fn a_call_placing_a_field_wider_widens_its_frame() {
    for props in every_outermost_box() {
        crate::test_support::fresh_layout_runtime();
        let laid = scoped(|| {
            let field = text_input(props).unwrap();
            telar::place_item(field.layout_node(), |style| {
                style.width(telar::SizeDimension::Percent(1.0))
            })
            .unwrap();
            let rect = telar::testing::lay_out(field.layout_node(), 600.0, 200.0);
            (rect, ComponentList::new(field))
        });
        let (rect, tree) = &*laid;
        assert_eq!(rect.width, 600.0);
        assert_eq!(frame_of(tree).width, 600.0);
    }
}

/// A field of several lines: the same frame around an `Input` of several lines, sized by its rows.
mod multiline {
    use telar::testing::{key_with, lay_out, named, press, release, route};
    use telar::{AccessNode, ComponentList, Key, NamedKey, Role, focus, relayout_if_dirty};

    use super::*;
    use crate::shared;

    struct Mounted {
        tree: Scoped<ComponentList>,
        value: RwSignal<String>,
    }

    impl Mounted {
        fn new(props: TextInputPropsBuilder<telar::Reactive<String>>) -> Self {
            crate::test_support::fresh_layout_runtime();
            focus::clear();
            let value = signal(String::new());
            let tree = scoped(|| {
                let item = text_input(props.multiline(true).value(value).build()).unwrap();
                lay_out(item.layout_node(), 400.0, 400.0);
                ComponentList::new(item)
            });
            let mut mounted = Self { tree, value };
            mounted.settle();
            mounted
        }

        fn settle(&mut self) {
            relayout_if_dirty();
            let _ = self.tree.commands();
            relayout_if_dirty();
            let _ = self.tree.commands();
        }

        fn read(&self) -> Vec<AccessNode> {
            telar::inspect::snapshot(&self.tree.commands())
        }

        fn area(&self) -> AccessNode {
            self.read()
                .into_iter()
                .find(|node| node.role == Role::MultilineTextInput)
                .expect("a multi-line field")
        }

        fn frame_height(&self) -> f32 {
            let area = self.area().rect;
            let painted = self
                .tree
                .commands()
                .iter()
                .find_map(|command| match command {
                    telar::DrawCommand::Rect { rect, .. } if rect.width > area.width => Some(*rect),
                    _ => None,
                })
                .expect("the frame is painted");
            painted.height
        }

        fn type_text(&mut self, text: &str) {
            for c in text.chars() {
                let event = match c {
                    '\n' => named(NamedKey::Enter),
                    c => key_with(Key::Char(c), Default::default()),
                };
                route(&mut self.tree, &event);
                self.settle();
            }
        }

        fn click_area(&mut self) {
            let rect = self.area().rect;
            let (x, y) = (
                f64::from(rect.x + rect.width / 2.0),
                f64::from(rect.y + rect.height - 2.0),
            );
            route(&mut self.tree, &press(x, y));
            route(&mut self.tree, &release(x, y));
            self.settle();
        }
    }

    fn line() -> f32 {
        telar::line_box(&shared::control_text(
            telar::ControlSize::Regular,
            telar::Inherited::initial().text,
            1.0,
        ))
    }

    #[test]
    fn a_text_area_is_a_named_multi_line_field_in_a_text_input_s_frame() {
        let mounted = Mounted::new(
            TextInputProps::props()
                .label("Notes")
                .placeholder("Say more"),
        );
        let area = mounted.area();
        assert_eq!(area.name, "Notes");
        assert_eq!(crate::test_support::first_painted(&mounted.tree), frame());
    }

    #[test]
    fn an_area_whose_label_is_hidden_is_called_by_it_and_not_by_its_placeholder() {
        let mounted = Mounted::new(
            TextInputProps::props()
                .label("Bug report")
                .label_hidden(true)
                .placeholder("Describe the bug"),
        );
        assert_eq!(mounted.area().name, "Bug report");
    }

    #[test]
    fn it_is_rows_lines_tall_and_one_row_stands_as_tall_as_a_field() {
        let three = Mounted::new(
            TextInputProps::props()
                .label("Name")
                .label_hidden(true)
                .rows(3),
        );
        assert!(
            (three.area().rect.height - 3.0 * line()).abs() < 1.0,
            "{} for three lines of {}",
            three.area().rect.height,
            line()
        );
        drop(three);
        let one = Mounted::new(
            TextInputProps::props()
                .label("Name")
                .label_hidden(true)
                .rows(1),
        );
        assert!(
            (one.frame_height() - shared::control_height(telar::ControlSize::Regular)).abs() < 1.0,
            "{} beside a control height of {}",
            one.frame_height(),
            shared::control_height(telar::ControlSize::Regular)
        );
    }

    #[test]
    fn it_grows_with_what_is_typed_up_to_max_rows_and_scrolls_past_it() {
        let mut mounted = Mounted::new(
            TextInputProps::props()
                .label("Name")
                .label_hidden(true)
                .rows(2)
                .max_rows(4),
        );
        let rest = mounted.frame_height();
        mounted.click_area();
        mounted.type_text("one\ntwo\nthree");
        let grown = mounted.frame_height();
        assert!(
            (grown - rest - line()).abs() < 1.0,
            "a third line grows the box by one: {rest} → {grown}"
        );
        mounted.type_text("\nfour\nfive\nsix");
        let capped = mounted.frame_height();
        assert!(
            (capped - rest - 2.0 * line()).abs() < 1.0,
            "and it stops at four: {rest} → {capped}"
        );
        assert_eq!(mounted.value.get(), "one\ntwo\nthree\nfour\nfive\nsix");
    }

    #[test]
    fn a_press_low_in_an_empty_area_still_lands_in_it() {
        let mut mounted = Mounted::new(
            TextInputProps::props()
                .label("Name")
                .label_hidden(true)
                .rows(4),
        );
        mounted.click_area();
        assert_eq!(
            focus::current().map(telar::AccessId::own),
            mounted.area().id
        );
        mounted.type_text("hi");
        assert_eq!(mounted.value.get(), "hi");
    }

    #[test]
    fn the_counter_counts_characters_against_the_limit_and_says_so() {
        let mut mounted = Mounted::new(
            TextInputProps::props()
                .label("Name")
                .label_hidden(true)
                .counter(true)
                .max_length(5),
        );
        assert!(telar::testing::find_text(&mounted.tree, "0 / 5"));
        mounted.value.set("héllo!".to_string());
        mounted.settle();
        assert!(telar::testing::find_text(&mounted.tree, "6 / 5"));
        assert!(
            mounted
                .read()
                .iter()
                .any(|node| node.name == "6 of 5 characters"),
            "a reader hears the count in words"
        );
        let over = mounted
            .tree
            .commands()
            .iter()
            .find_map(|command| match command {
                telar::DrawCommand::Text { text, style, .. } if text.as_ref() == "6 / 5" => {
                    Some(style.color.solid_color())
                }
                _ => None,
            })
            .expect("the count is drawn");
        assert_eq!(over, shared::error_ink());
    }

    #[test]
    fn without_a_counter_nothing_is_counted() {
        let mounted = Mounted::new(TextInputProps::props().label("Name").label_hidden(true));
        assert!(!telar::testing::find_text(&mounted.tree, "0"));
    }

    const LONG_LINE: &str =
        "a line long enough to need several rows in a box as narrow as a text input";

    #[test]
    fn a_long_line_wraps_onto_rows_and_the_box_grows_with_them() {
        let mut mounted = Mounted::new(
            TextInputProps::props()
                .label("Name")
                .label_hidden(true)
                .rows(1)
                .max_rows(6),
        );
        let rest = mounted.frame_height();
        let width = mounted.area().rect.width;
        mounted.click_area();
        mounted.type_text(LONG_LINE);
        let grown = mounted.frame_height();
        let rows = ((grown - rest) / line()).round() + 1.0;
        assert!(rows >= 2.0, "{rest} → {grown}");
        assert!(
            (grown - rest - (rows - 1.0) * line()).abs() < 1.0,
            "the box grows a whole row at a time: {rest} → {grown}"
        );
        assert_eq!(mounted.area().rect.width, width, "and never wider");
        assert_eq!(mounted.value.get(), LONG_LINE, "a wrap is no newline");
    }

    #[test]
    fn an_area_that_does_not_wrap_keeps_a_long_line_on_one_row() {
        let mut mounted = Mounted::new(
            TextInputProps::props()
                .label("Name")
                .label_hidden(true)
                .rows(1)
                .max_rows(6)
                .text_wrap(TextWrap::NoWrap),
        );
        let rest = mounted.frame_height();
        mounted.click_area();
        mounted.type_text(LONG_LINE);
        assert!((mounted.frame_height() - rest).abs() < 1.0);
    }
}

/// What the field's hook answers is what reaches the value, for a field of one line and for one of several, and a paste the application handled leaves the value as the application left it.
#[test]
fn a_paste_hook_decides_what_a_field_of_either_kind_inserts() {
    for multiline in [false, true] {
        let value = signal(String::new());
        let (mut tree, rect) = laid_out_field(
            TextInputProps::props()
                .label("Name")
                .label_hidden(true)
                .value(value)
                .multiline(multiline)
                .on_paste(Rc::new(move |request: PasteRequest| {
                    match request.pasted.strip_prefix("app:") {
                        Some(_) => {
                            value.set("taken".to_string());
                            PasteAnswer::HandledByApp
                        }
                        None => PasteAnswer::Insert(request.pasted.to_uppercase()),
                    }
                }))
                .build(),
        );
        let _ = tree.commands();
        tree.on_event(&press(
            (rect.x + rect.width / 2.0) as f64,
            (rect.y + rect.height / 2.0) as f64,
        ));

        tree.on_event(&Event::Paste { text: "ab".into() });
        assert_eq!(value.get(), "AB", "multiline: {multiline}");

        tree.on_event(&Event::Paste {
            text: "app:x".into(),
        });
        assert_eq!(value.get(), "taken", "multiline: {multiline}");
    }
}

/// The hook learns the field's text and where the paste lands in it, for a field of one line and for one of several.
#[test]
fn a_paste_hook_is_told_the_field_s_text_and_where_the_paste_lands() {
    for multiline in [false, true] {
        let value = signal("hello".to_string());
        let heard = Rc::new(std::cell::RefCell::new(None));
        let hearing = Rc::clone(&heard);
        let (mut tree, rect) = laid_out_field(
            TextInputProps::props()
                .label("Name")
                .label_hidden(true)
                .value(value)
                .multiline(multiline)
                .on_paste(Rc::new(move |request: PasteRequest| {
                    *hearing.borrow_mut() = Some((request.text.to_string(), request.selection));
                    PasteAnswer::HandledByApp
                }))
                .build(),
        );
        let _ = tree.commands();
        tree.on_event(&press(
            (rect.x + rect.width / 2.0) as f64,
            (rect.y + rect.height / 2.0) as f64,
        ));
        tree.on_event(&Event::Paste { text: "x".into() });
        let (text, selection) = heard.borrow().clone().expect("the hook was asked");
        assert_eq!(text, "hello", "multiline: {multiline}");
        assert!(
            selection.is_empty(),
            "a caret is an empty range, multiline: {multiline}"
        );
    }
}

/// What the slots hold stands inside the frame either side of the line typed into, and a control in the trailing one is read and pressed as itself.
#[test]
fn the_slots_stand_in_the_frame_either_side_of_the_line() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let pressed = signal(0);
    let field = text_input(
        TextInputProps::props()
            .label("Share link")
            .leading(telar::Children::one(|| {
                shared::mark(
                    shared::MarkProps::props()
                        .name(shared::Mark::External)
                        .build(),
                )
            }))
            .trailing(telar::Children::one(move || {
                crate::button(
                    crate::ButtonProps::props()
                        .label("Copy")
                        .on_press(move |_| pressed.update(|count| *count += 1))
                        .build(),
                )
            }))
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(field.layout_node(), 400.0, 200.0);
    let mut tree = ComponentList::new(field);
    let read = telar::inspect::snapshot(&tree.commands());
    let at = |role: telar::Role| {
        read.iter()
            .find(|node| node.role == role)
            .expect("the node is read")
            .clone()
    };
    let (line, copy, frame) = (
        at(telar::Role::TextInput),
        at(telar::Role::Button),
        frame_of(&tree),
    );
    assert_eq!(copy.name, "Copy");
    assert!(
        frame.x < line.rect.x,
        "the leading slot stands before the line"
    );
    assert!(line.rect.x + line.rect.width <= copy.rect.x);
    assert!(copy.rect.x + copy.rect.width <= frame.x + frame.width);
    let (x, y) = telar::testing::center(copy.rect);
    telar::testing::route(&mut tree, &press(x, y));
    telar::testing::route(&mut tree, &telar::testing::release(x, y));
    assert_eq!(pressed.get(), 1);
}

/// An input disabled by its own `disabled` is announced disabled, drawn muted and passed over by Tab, and is enabled again once it is not.
#[test]
fn its_own_disabled_disables_and_mutes_the_input_while_it_holds() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let disabled = signal(true);
    let input = text_input(
        TextInputProps::props()
            .label("Layer name")
            .value(signal(String::from("Logo")))
            .disabled(Reactive::of(move || disabled.get()))
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(input.layout_node(), 400.0, 200.0);
    let tree = ComponentList::new(input);
    let enabled = || {
        telar::focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == telar::Role::TextInput)
            .expect("the input is exposed")
            .enabled
    };
    let ink = |tree: &ComponentList| {
        tree.commands()
            .iter()
            .find_map(|command| match command {
                DrawCommand::Text { text, style, .. } if text.as_ref() == "Logo" => {
                    Some(style.color.solid_color())
                }
                _ => None,
            })
            .expect("the value is drawn")
    };
    assert!(!enabled());
    assert!(telar::focus::tab_order().is_empty(), "Tab passes over it");
    assert_eq!(ink(&tree), shared::muted());
    disabled.set(false);
    telar::relayout_if_dirty();
    assert!(enabled());
    assert!(!telar::focus::tab_order().is_empty());
    assert_ne!(ink(&tree), shared::muted());
}

/// A button set in a slot is rounded concentric with the input's frame, the frame's radius less the space between them, at every size and in either writing direction, and so is the clear button under the pointer.
#[test]
fn a_button_in_a_slot_is_rounded_concentric_with_the_frame() {
    for direction in [telar::Direction::Ltr, telar::Direction::Rtl] {
        for size in [
            telar::ControlSize::Small,
            telar::ControlSize::Regular,
            telar::ControlSize::Large,
        ] {
            crate::test_support::fresh_layout_runtime();
            telar::focus::clear();
            telar::set_direction(direction);
            let mut tree = scoped(|| {
                let input = text_input(
                    TextInputProps::props()
                        .label("Name")
                        .label_hidden(true)
                        .size(size)
                        .value(signal(String::from("logo")))
                        .on_clear(|| {})
                        .trailing(telar::Children::one(|| {
                            crate::button(
                                crate::ButtonProps::props()
                                    .label("Copy")
                                    .variant(telar::Variant::Outline)
                                    .size(telar::ControlSize::Small)
                                    .build(),
                            )
                        }))
                        .build(),
                )
                .unwrap();
                telar::testing::lay_out(input.layout_node(), 600.0, 200.0);
                ComponentList::new(input)
            });
            let read = telar::inspect::snapshot(&tree.commands());
            let button = |name: &str| {
                read.iter()
                    .find(|node| node.role == telar::Role::Button && node.name == name)
                    .unwrap_or_else(|| panic!("the {name} button is read"))
                    .rect
            };
            let (copy, clear) = (button("Copy"), button("Clear"));
            let frame = frame_of(&tree);
            let expected =
                (TextInputTokens::current().radius() - (frame.height - copy.height) / 2.0).max(0.0);
            let corner = |tree: &ComponentList, at: telar::Rect| {
                crate::test_support::painted_at(tree, at).radius.top_left
            };
            assert_eq!(corner(&tree, copy), expected, "{direction:?} {size:?}");
            let (x, y) = telar::testing::center(clear);
            telar::testing::route(&mut tree, &telar::testing::moved(x, y));
            assert_eq!(
                corner(&tree, clear),
                expected,
                "{direction:?} {size:?} clear"
            );
            telar::set_direction(telar::Direction::Ltr);
        }
    }
}

/// A button outside any framed box keeps its own corner.
#[test]
fn a_button_outside_a_frame_keeps_its_own_corner() {
    crate::test_support::fresh_layout_runtime();
    let button = crate::button(
        crate::ButtonProps::props()
            .label("Copy")
            .variant(telar::Variant::Outline)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(button.layout_node(), 200.0, 100.0);
    let tree = ComponentList::new(button);
    assert_eq!(
        crate::test_support::first_painted(&tree).radius.top_left,
        crate::ButtonTokens::current().radius()
    );
}

/// What a slot holds stands as far from the frame's side as from its top and bottom, whatever its height, so the corner it is rounded to is the frame's less the gap it really has on every side.
#[test]
fn what_a_slot_holds_stands_as_far_from_the_side_as_from_the_top() {
    for size in [
        telar::ControlSize::Small,
        telar::ControlSize::Regular,
        telar::ControlSize::Large,
    ] {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let seen: Rc<std::cell::RefCell<Option<crate::FramedContext>>> = Rc::default();
        let held = seen.clone();
        let tree = scoped(|| {
            let input = text_input(
                TextInputProps::props()
                    .label("Name")
                    .label_hidden(true)
                    .size(size)
                    .leading(telar::Children::one(move || {
                        crate::mark(
                            crate::MarkProps::props()
                                .name(crate::Mark::Search)
                                .size(size)
                                .build(),
                        )
                    }))
                    .trailing(telar::Children::one(move || {
                        *held.borrow_mut() = telar::use_membership::<crate::FramedContext>();
                        crate::button(
                            crate::ButtonProps::props()
                                .label("Copy")
                                .variant(telar::Variant::Outline)
                                .size(telar::ControlSize::Small)
                                .build(),
                        )
                    }))
                    .build(),
            )
            .unwrap();
            telar::testing::lay_out(input.layout_node(), 600.0, 200.0);
            ComponentList::new(input)
        });
        let copy = telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .find(|node| node.role == telar::Role::Button)
            .expect("the button is read")
            .rect;
        let frame = frame_of(&tree);
        let side = (frame.x + frame.width) - (copy.x + copy.width);
        assert_eq!(side, copy.y - frame.y, "{size:?}");
        let edge = seen
            .borrow()
            .clone()
            .expect("the button is set into the frame");
        assert_eq!(edge.inset(copy.height), side, "{size:?}");
        assert_eq!(
            edge.concentric(copy.height),
            (TextInputTokens::current().radius() - side).max(0.0),
            "{size:?}"
        );
    }
}

/// A hidden caption is not drawn and is still the name a reader calls the input by.
#[test]
fn a_hidden_caption_is_heard_and_not_drawn() {
    crate::test_support::fresh_layout_runtime();
    let widget = crate::text_input(
        crate::TextInputProps::props()
            .label("Search layers")
            .label_hidden(true)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(widget.layout_node(), 300.0, 100.0);
    let tree = telar::ComponentList::new(widget);
    assert!(!crate::test_support::find_text(
        &tree.commands(),
        "Search layers"
    ));
    let heard = telar::inspect::snapshot(&tree.commands());
    assert!(
        heard
            .iter()
            .any(|node| node.role == telar::Role::TextInput && node.name == "Search layers"),
        "{heard:?}"
    );
}

/// Where `role` stands inside a text input's `trailing`, and where the input's frame does.
fn trailing_in_frame(
    trailing: telar::Children,
    role: impl Fn(&telar::Role) -> bool,
) -> (telar::Rect, telar::Rect) {
    crate::test_support::fresh_layout_runtime();
    let widget = crate::text_input(
        crate::TextInputProps::props()
            .label("Search layers")
            .label_hidden(true)
            .trailing(trailing)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(widget.layout_node(), 300.0, 100.0);
    let tree = telar::ComponentList::new(widget);
    telar::relayout_if_dirty();
    let commands = tree.commands();
    let frame = commands
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::Rect { rect, style }
                if style.fill.map(|fill| fill.solid_color())
                    == Some(crate::shared::surface_alt()) =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .expect("the frame is drawn");
    let held = telar::inspect::snapshot(&commands)
        .into_iter()
        .find(|node| role(&node.role))
        .expect("the trailing control is heard")
        .rect;
    (frame, held)
}

/// A key cap at a frame's edge stands as far from its side as from its top, as an icon does, since it says how tall it is drawn.
#[test]
fn a_key_cap_in_a_slot_stands_as_far_from_the_side_as_from_the_top() {
    let cap =
        telar::Children::one(|| crate::kbd(crate::KbdProps::props().shortcut("Ctrl+K").build()));
    let (frame, held) = trailing_in_frame(cap, |role| *role == telar::Role::KeyboardInput);
    let side = frame.x + frame.width - (held.x + held.width);
    let top = held.y - frame.y;
    assert!(
        (side - top).abs() < 0.5,
        "{side} from the side, {top} from the top"
    );
}

/// What a reader calls the text field and the buttons inside a box named "Search" holding an input labeled "Find", its label hidden, that shows its clear button, and `beside` after it.
fn heard_in_a_named_box(
    beside: impl FnOnce() -> Option<Box<dyn LayoutItem>>,
) -> (String, Vec<String>) {
    use telar::{Accessible, Container, Role};
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let tree = scoped(|| {
        let field = text_input(
            TextInputProps::props()
                .label("Find")
                .label_hidden(true)
                .value(signal("cats".to_string()))
                .on_clear(|| {})
                .build(),
        )
        .unwrap();
        let held = [Some(field), beside()].into_iter().flatten().collect();
        let search = Container::new(LayoutStyle::row(), held)
            .unwrap()
            .a11y_label(|| "Search");
        telar::testing::lay_out(search.layout_node(), 400.0, 200.0);
        ComponentList::new(search)
    });
    for _ in 0..2 {
        telar::relayout_if_dirty();
        let _ = tree.commands();
    }
    let heard = telar::inspect::snapshot(&tree.commands());
    let field = heard
        .iter()
        .find(|node| node.role == Role::TextInput)
        .expect("a text field");
    let mut buttons: Vec<String> = heard
        .iter()
        .filter(|node| node.role == Role::Button)
        .map(|node| node.name.clone())
        .collect();
    buttons.sort();
    (field.name.clone(), buttons)
}

/// The input keeps the name its label gives it whatever box the application names around it, and its clear button, a part of the input, keeps its own; a button the caller sets beside the input is a control of its own.
#[test]
fn an_input_keeps_its_label_s_name_inside_a_named_box() {
    let (field, buttons) = heard_in_a_named_box(|| None);
    assert_eq!(field, "Find");
    assert_eq!(buttons, ["Clear"]);

    let (field, buttons) = heard_in_a_named_box(|| {
        Some(crate::button(crate::ButtonProps::props().label("Go").build()).unwrap())
    });
    assert_eq!(field, "Find");
    assert_eq!(buttons, ["Clear", "Go"]);
}

/// The fills `tree` draws, in order.
fn fills(tree: &ComponentList) -> Vec<telar::Color> {
    let mut fills = Vec::new();
    telar::backend::for_each_with_matrix(&tree.commands(), |command, _| {
        if let DrawCommand::Rect { style, .. } = command
            && let Some(fill) = &style.fill
        {
            fills.push(fill.solid_color());
        }
    });
    fills
}

/// What a field draws once a press puts the keyboard in it and the primary modifier and A select all it holds, with `tone` given or not.
fn selected_in(tone: Option<telar::Tone>) -> Vec<telar::Color> {
    let props = TextInputProps::props()
        .label("Name")
        .label_hidden(true)
        .value(signal("Draft".to_string()));
    let props = match tone {
        Some(tone) => props.tone(tone).build(),
        None => props.build(),
    };
    let (mut tree, rect) = laid_out_field(props);
    let _ = tree.commands();
    tree.on_event(&press(
        (rect.x + rect.width / 2.0) as f64,
        (rect.y + rect.height / 2.0) as f64,
    ));
    let primary = telar::keyboard_convention().primary();
    tree.on_event(&Event::KeyPressed {
        key: Key::Char('a'),
        modifiers: primary,
        unmodified: None,
        delivery: Delivery::Direct,
    });
    fills(&tree)
}

/// A field with no tone draws what is selected in it on the theme's `selection` band, as selected static text is, so a theme moves both; a field with a tone draws it in a wash of that tone.
#[test]
fn an_untoned_field_selects_on_the_theme_s_band_and_a_toned_one_in_its_tone() {
    crate::test_support::fresh_layout_runtime();
    let theme = telar::use_theme_tokens();
    let band = theme.selection();
    let danger = theme.error();
    let untoned = selected_in(None);
    assert!(untoned.contains(&band), "{untoned:?}");
    let toned = selected_in(Some(telar::Tone::Danger));
    assert!(!toned.contains(&band), "{toned:?}");
    assert!(
        toned.contains(&danger.with_alpha(danger.a * 0.25)),
        "{toned:?}"
    );
}

fn told_the_document(props: TextInputProps) -> (telar::TextKind, telar::Autofill) {
    let was = telar::testing::set_element_capture(true);
    let (mut tree, rect) = laid_out_field(props);
    let _ = tree.commands();
    tree.on_event(&press(
        (rect.x + rect.width / 2.0) as f64,
        (rect.y + rect.height / 2.0) as f64,
    ));
    let editing = tree
        .commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::PushElement { element } => element.editing.clone(),
            _ => None,
        })
        .expect("the field holding the keyboard tells the document what it holds");
    telar::testing::set_element_capture(was);
    (editing.kind(), editing.autofill())
}

/// Each kind of text asks for its keyboard and lets the platform offer the person's own value of it, a password the one they sign in with.
#[test]
fn a_field_asks_for_the_keyboard_and_suggestions_of_its_kind_of_text() {
    use telar::{Autofill, TextKind};
    let field = || TextInputProps::props().label("Contact").label_hidden(true);
    for (kind, autofill) in [
        (TextKind::Text, Autofill::Off),
        (TextKind::Email, Autofill::Email),
        (TextKind::Url, Autofill::Url),
        (TextKind::Phone, Autofill::Phone),
        (TextKind::Number, Autofill::Off),
    ] {
        assert_eq!(
            told_the_document(field().text_kind(kind).build()),
            (kind, autofill)
        );
        assert_eq!(
            told_the_document(field().text_kind(kind).multiline(true).build()),
            (kind, autofill)
        );
    }
    assert_eq!(
        told_the_document(field().text_kind(TextKind::Email).secret(true).build()),
        (TextKind::Email, Autofill::CurrentPassword)
    );
}

/// A password being chosen lets a password manager offer to make one up, and a field asking for someone else's address offers nothing of the person's, whatever its kind.
#[test]
fn a_field_offers_a_new_password_or_nothing_where_its_caller_says() {
    use telar::{Autofill, TextKind};
    let field = || TextInputProps::props().label("Contact").label_hidden(true);
    assert_eq!(
        told_the_document(
            field()
                .secret(true)
                .autofill(TextAutofill::NewPassword)
                .build()
        ),
        (TextKind::Text, Autofill::NewPassword)
    );
    for kind in [TextKind::Email, TextKind::Url, TextKind::Phone] {
        assert_eq!(
            told_the_document(field().text_kind(kind).autofill(TextAutofill::Off).build()),
            (kind, Autofill::Off)
        );
    }
    assert_eq!(
        told_the_document(field().secret(true).autofill(TextAutofill::Off).build()),
        (TextKind::Text, Autofill::Off)
    );
}

/// A new password is a password's, so a field that is not secret asking for one is refused when it is built.
#[test]
fn a_new_password_on_an_ordinary_input_is_an_error() {
    crate::test_support::fresh_layout_runtime();
    let built = scoped(|| {
        text_input(
            TextInputProps::props()
                .label("Email")
                .text_kind(telar::TextKind::Email)
                .autofill(TextAutofill::NewPassword)
                .build(),
        )
        .map(|_| ())
    });
    assert!(built.is_err());
}

/// A password is one line, so a secret area is refused when it is built.
#[test]
fn a_secret_multiline_input_is_an_error() {
    crate::test_support::fresh_layout_runtime();
    let built = scoped(|| {
        text_input(
            TextInputProps::props()
                .label("Password")
                .secret(true)
                .multiline(true)
                .build(),
        )
        .map(|_| ())
    });
    assert!(built.is_err());
}

fn sending_area(value: RwSignal<String>, sent: Rc<std::cell::Cell<u32>>) -> TextInputProps {
    TextInputProps::props()
        .label("Message")
        .label_hidden(true)
        .value(value)
        .multiline(true)
        .enter_key(telar::EnterKey::Submits)
        .on_submit(move || sent.set(sent.get() + 1))
        .build()
}

/// An area that sends sends on Enter and breaks its line on Shift+Enter; one left to break its line breaks it on Enter.
#[test]
fn enter_sends_an_area_that_sends_and_shift_enter_breaks_its_line() {
    let value = signal("hi".to_string());
    let sent = Rc::new(std::cell::Cell::new(0));
    let (mut tree, rect) = laid_out_field(sending_area(value, sent.clone()));
    let _ = tree.commands();
    tree.on_event(&press(
        (rect.x + rect.width / 2.0) as f64,
        (rect.y + rect.height / 2.0) as f64,
    ));
    let enter = |modifiers| Event::KeyPressed {
        key: Key::Named(NamedKey::Enter),
        modifiers,
        unmodified: None,
        delivery: Delivery::Direct,
    };
    tree.on_event(&enter(ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    }));
    assert_eq!((sent.get(), value.get().as_str()), (0, "hi\n"));
    tree.on_event(&enter(ModifiersState::default()));
    assert_eq!((sent.get(), value.get().as_str()), (1, "hi\n"));
}

/// How a field of `kind` reads on a right-to-left surface with fixed text at its ends: the direction a reader is told its text reads in, what stands in it from left to right (`prefix`, the field, the clear button, `suffix`), and the direction each fixed text is drawn in.
struct ReadRightToLeft {
    direction: Option<telar::Direction>,
    from_the_left: Vec<String>,
    drawn: Vec<(String, telar::Direction)>,
}

fn read_right_to_left(kind: telar::TextKind, prefix: &str, suffix: &str) -> ReadRightToLeft {
    crate::test_support::fresh_layout_runtime();
    telar::set_direction(telar::Direction::Rtl);
    let (prefix, suffix) = (prefix.to_string(), suffix.to_string());
    let tree = scoped(|| {
        let (prefix, suffix) = (prefix.clone(), suffix.clone());
        let input = text_input(
            TextInputProps::props()
                .label("Contact")
                .label_hidden(true)
                .text_kind(kind)
                .value(signal(String::from("logo")))
                .on_clear(|| {})
                .leading(telar::Children::one(move || {
                    Ok(telar::box_item({
                        let shown = prefix.clone();
                        telar::Text::new(
                            move || shown.clone(),
                            LayoutStyle::new(),
                            || telar::TextStyle::new(12.0, telar::Color::BLACK),
                        )?
                    }))
                }))
                .trailing(telar::Children::one(move || {
                    Ok(telar::box_item({
                        let shown = suffix.clone();
                        telar::Text::new(
                            move || shown.clone(),
                            LayoutStyle::new(),
                            || telar::TextStyle::new(12.0, telar::Color::BLACK),
                        )?
                    }))
                }))
                .build(),
        )
        .unwrap();
        telar::testing::lay_out(input.layout_node(), 400.0, 200.0);
        ComponentList::new(input)
    });
    let commands = tree.commands();
    let read = telar::inspect::snapshot(&commands);
    telar::set_direction(telar::Direction::Ltr);
    let field = read
        .iter()
        .find(|node| node.role == telar::Role::TextInput && node.name == "Contact")
        .expect("the field is read");
    let mut placed: Vec<(f32, String)> = read
        .iter()
        .filter(|node| {
            node.role == telar::Role::TextInput
                || (node.role == telar::Role::Button && node.name == "Clear")
                || node.name == prefix
                || node.name == suffix
        })
        .map(|node| (node.rect.x, node.name.to_string()))
        .collect();
    placed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut drawn = Vec::new();
    for command in commands.iter() {
        if let DrawCommand::Text { text, style, .. } = command
            && (**text == *prefix || **text == *suffix)
        {
            drawn.push((text.to_string(), style.direction));
        }
    }
    ReadRightToLeft {
        direction: field.direction,
        from_the_left: placed.into_iter().map(|(_, name)| name).collect(),
        drawn,
    }
}

/// An email address, a web address, a phone number or a number reads left to right on a right-to-left page, the fixed text at its ends with it: `https://` at its left, the suffix and the clear button at its right, so the whole address reads left to right.
#[test]
fn a_field_of_an_address_a_phone_or_a_number_reads_left_to_right_with_its_ends_on_a_right_to_left_page()
 {
    use telar::{Direction, TextKind};
    for kind in [
        TextKind::Email,
        TextKind::Url,
        TextKind::Phone,
        TextKind::Digits,
        TextKind::Decimal,
        TextKind::Number,
    ] {
        let read = read_right_to_left(kind, "https://", ".example.com");
        assert_eq!(read.direction, Some(Direction::Ltr), "{kind:?}");
        assert_eq!(
            read.from_the_left,
            ["https://", "Contact", "Clear", ".example.com"],
            "{kind:?}"
        );
        assert_eq!(
            read.drawn,
            [
                ("https://".to_string(), Direction::Ltr),
                (".example.com".to_string(), Direction::Ltr)
            ],
            "{kind:?}"
        );
    }
}

/// A field of words reads in the page's direction, its start at the right, while each fixed text at its ends reads in the direction its own first letter is written in: a Latin `https://` is not mirrored into `//:https`, an Arabic word reads right to left, and text with no letter reads in the page's direction.
#[test]
fn fixed_text_beside_a_field_of_words_reads_in_its_own_direction() {
    use telar::{Direction, TextKind};
    let read = read_right_to_left(TextKind::Text, "https://", "بريد");
    assert_ne!(read.direction, Some(Direction::Ltr));
    assert_eq!(read.from_the_left, ["بريد", "Clear", "Contact", "https://"]);
    assert_eq!(
        read.drawn,
        [
            ("https://".to_string(), Direction::Ltr),
            ("بريد".to_string(), Direction::Rtl)
        ]
    );
    let unlettered = read_right_to_left(TextKind::Text, "#", "%");
    assert_eq!(
        unlettered.drawn,
        [
            ("#".to_string(), Direction::Rtl),
            ("%".to_string(), Direction::Rtl)
        ]
    );
}

/// The direction the hint of an empty field of `kind` is drawn in on a right-to-left page.
fn hint_read_right_to_left(kind: telar::TextKind, hint: &'static str) -> telar::Direction {
    crate::test_support::fresh_layout_runtime();
    telar::set_direction(telar::Direction::Rtl);
    let tree = scoped(|| {
        let input = text_input(
            TextInputProps::props()
                .label("Contact")
                .text_kind(kind)
                .placeholder(hint)
                .build(),
        )
        .unwrap();
        telar::testing::lay_out(input.layout_node(), 400.0, 200.0);
        ComponentList::new(input)
    });
    let commands = tree.commands();
    telar::set_direction(telar::Direction::Ltr);
    commands
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { text, style, .. } if **text == *hint => Some(style.direction),
            _ => None,
        })
        .expect("the empty field draws its hint")
}

/// On a right-to-left page a field of an address keeps its value at its left, while its hint reads in the direction of its own words, an Arabic one from the right and a Latin one from the left; a field of words shows any hint from the page's start.
#[test]
fn the_hint_of_a_field_of_an_address_reads_in_the_direction_of_its_words() {
    use telar::{Direction, TextKind};
    assert_eq!(
        hint_read_right_to_left(TextKind::Email, "بريد زميلك"),
        Direction::Rtl
    );
    assert_eq!(
        hint_read_right_to_left(TextKind::Email, "name@example.com"),
        Direction::Ltr
    );
    assert_eq!(
        hint_read_right_to_left(TextKind::Text, "Search"),
        Direction::Rtl
    );
}

/// A lock screen: what is typed there is never shown.
#[test]
fn a_secret_field_with_its_reveal_button_hidden_offers_nothing_that_shows_its_text() {
    let password = || {
        TextInputProps::props()
            .label("Password")
            .label_hidden(true)
            .value(signal(String::from("hunter2")))
            .secret(true)
    };
    let shown = mounted(password().build());
    assert_eq!(
        crate::test_support::drawn(telar::focus::Role::Button).len(),
        1
    );
    drop(shown);

    let tree = mounted(password().reveal_button_hidden(true).build());
    assert_eq!(
        crate::test_support::drawn(telar::focus::Role::Button),
        Vec::<telar::Rect>::new()
    );
    assert!(!find_text(&tree.commands(), "hunter2"));
}
