use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{moved, named, press, release};
use telar::{
    Axis, Children, Color, Component, ControlSize, Direction, LayoutItem, LayoutStyle, NamedKey,
    NodeId, Rect, RectStyle, ShapeStyle, StyledContainer, Tone, box_item, signal,
};

use crate::controls::slider::slider::*;
use crate::shared;

fn lay_out(node: NodeId) -> Rect {
    telar::testing::lay_out(node, 300.0, 100.0)
}

/// A slider its call places `width` wide.
fn placed<T: SliderValue>(props: SliderProps<T>, width: f32) -> Box<dyn LayoutItem> {
    let item = slider(props).unwrap();
    telar::place_item(item.layout_node(), move |style| style.width(width)).unwrap();
    item
}

/// Where across `rect`, a horizontal slider's lane, a thumb's center stands at `share` of its range.
fn across(rect: Rect, share: f32) -> f64 {
    let thumb = thumb_size(ControlSize::Regular);
    f64::from(rect.x + thumb / 2.0 + share * (rect.width - thumb))
}

fn middle(rect: Rect) -> f64 {
    f64::from(rect.y + rect.height / 2.0)
}

/// The names a reader hears the sliders of `item` by, in order.
#[test]
fn a_press_on_the_track_takes_the_thumb_there() {
    crate::test_support::fresh_layout_runtime();
    let value = signal(0.0f32);
    let mut widget = placed(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .build(),
        200.0,
    );
    let rect = lay_out(widget.layout_node());

    widget.on_event(&press(across(rect, 0.5), middle(rect)));
    assert!((value.get() - 0.5).abs() < 1e-4, "got {}", value.get());
}

#[test]
fn on_change_hears_where_a_press_puts_the_thumb() {
    let seen: Rc<Cell<f32>> = Rc::new(Cell::new(-1.0));
    let sink = seen.clone();
    crate::test_support::fresh_layout_runtime();
    let mut widget = placed(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(signal(0.0f32))
            .on_change(move |v| sink.set(v))
            .build(),
        100.0,
    );
    let rect = lay_out(widget.layout_node());

    widget.on_event(&press(across(rect, 0.25), middle(rect)));
    assert!((seen.get() - 0.25).abs() < 1e-4, "got {}", seen.get());
}

#[test]
fn a_press_reads_in_the_slider_s_range_and_snaps_to_its_step() {
    crate::test_support::fresh_layout_runtime();
    let value = signal(0.0f32);
    let mut widget = placed(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .max(100.0)
            .step(10.0)
            .build(),
        200.0,
    );
    let rect = lay_out(widget.layout_node());

    widget.on_event(&press(across(rect, 0.5), middle(rect)));
    assert!((value.get() - 50.0).abs() < 1e-3, "got {}", value.get());
    widget.on_event(&release(across(rect, 0.5), middle(rect)));
    widget.on_event(&press(across(rect, 0.23), middle(rect)));
    assert!((value.get() - 20.0).abs() < 1e-4, "got {}", value.get());
}

/// A column narrower than the track's length narrows the track instead of letting it overflow, captioned or not, and a press is measured against the length it was laid out to.
#[test]
fn a_column_narrower_than_the_track_narrows_it() {
    for label in ["", "Volume"] {
        crate::test_support::fresh_layout_runtime();
        let value = signal(0.0f32);
        assert!(SliderTokens::current().width(ControlSize::Regular) > 120.0);
        let mut laid = telar::testing::scoped(|| {
            let widget = slider(SliderProps::props().value(value).label(label).build()).unwrap();
            let rect = telar::testing::lay_out(widget.layout_node(), 120.0, 100.0);
            (widget, rect)
        });
        let (widget, rect) = &mut *laid;
        assert_eq!(rect.width, 120.0, "{label:?}");

        let lane_y = rect.y + rect.height - thumb_size(ControlSize::Regular) / 2.0;
        widget.on_event(&press(f64::from(rect.x + 60.0), f64::from(lane_y)));
        assert!(
            (value.get() - 0.5).abs() < 1e-4,
            "{label:?}: got {}",
            value.get()
        );
    }
}

#[test]
fn only_the_focused_slider_answers_the_arrows() {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    telar::focus::clear();
    let (volume, brightness) = (signal(0.5f32), signal(0.5f32));
    let mut sliders: Vec<_> = [volume, brightness]
        .into_iter()
        .map(|value| {
            slider(
                SliderProps::props()
                    .label("Opacity")
                    .label_hidden(true)
                    .value(value)
                    .step(0.1)
                    .build(),
            )
            .unwrap()
        })
        .collect();
    let right = telar::testing::named(telar::NamedKey::ArrowRight);

    for widget in &mut sliders {
        widget.on_event(&right);
    }
    assert_eq!(
        (volume.peek(), brightness.peek()),
        (0.5, 0.5),
        "nothing is focused"
    );

    telar::focus::focus_next();
    for widget in &mut sliders {
        widget.on_event(&right);
    }
    assert!((volume.peek() - 0.6).abs() < 1e-4, "{}", volume.peek());
    assert_eq!(brightness.peek(), 0.5, "the unfocused slider stayed put");
}

/// A reader steps a slider as its arrow keys do and writes a number into it as a drag would land it, each reported to the caller.
#[test]
fn a_reader_steps_the_slider_and_sets_it_to_a_step() {
    use telar::focus::AccessAction;
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let value = signal(0.5f32);
    let seen: Rc<Cell<f32>> = Rc::new(Cell::new(-1.0));
    let sink = seen.clone();
    let _widget = slider(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .step(0.1)
            .on_change(move |v| sink.set(v))
            .build(),
    )
    .unwrap();
    let id = telar::focus::tab_order()[0].id;

    assert!(telar::focus::perform(id, AccessAction::Increment));
    assert!((value.peek() - 0.6).abs() < 1e-4, "{}", value.peek());
    assert!((seen.get() - 0.6).abs() < 1e-4);
    assert!(telar::focus::perform(id, AccessAction::Decrement));
    assert!((value.peek() - 0.5).abs() < 1e-4, "{}", value.peek());

    let to = |now: f64| {
        AccessAction::SetValue(telar::Value::from(
            telar::NumericValue::new(0.0..=1.0, now).expect("a reading within its range"),
        ))
    };
    assert!(telar::focus::perform(id, to(0.83)));
    assert!((value.peek() - 0.8).abs() < 1e-4, "{}", value.peek());
    assert!(
        !telar::focus::perform(
            id,
            AccessAction::SetValue(telar::Value::Text("loud".into()))
        ),
        "a slider holds no text"
    );
}

/// Alt with an arrow steps a slider a tenth as far as the arrow does, a chord the slider keeps from a host; Alt with Page Up or Home is the host's, and moves nothing.
#[test]
fn alt_with_an_arrow_steps_finer_and_alt_with_the_paging_and_edge_keys_is_left_to_the_host() {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    telar::focus::clear();
    let value = signal(50.0f32);
    let mut widget = slider(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .max(100.0)
            .build(),
    )
    .unwrap();
    telar::focus::focus_next();
    let mut press_holding = |key: NamedKey, alt: bool| {
        let held = telar::testing::hold(false, alt);
        widget.on_event(&telar::testing::key_with(telar::Key::Named(key), held));
    };

    press_holding(NamedKey::ArrowRight, false);
    let step = value.peek() - 50.0;
    assert!(step > 0.0);
    press_holding(NamedKey::ArrowRight, true);
    let fine = value.peek() - 50.0 - step;
    assert!(
        (fine - step / 10.0).abs() < 1e-3,
        "{fine} is a tenth of {step}"
    );

    let before = value.peek();
    for key in [NamedKey::PageUp, NamedKey::Home, NamedKey::End] {
        press_holding(key, true);
    }
    assert_eq!(value.peek(), before);

    let kept = telar::focus::Role::Slider.consumed_keys();
    let alt = telar::testing::hold(false, true);
    assert!(telar::consumes(
        kept,
        &telar::KeyPress::typed(telar::Key::Named(NamedKey::ArrowRight)).with_modifiers(alt),
        telar::keyboard_convention()
    ));
    assert!(!telar::consumes(
        kept,
        &telar::KeyPress::typed(telar::Key::Named(NamedKey::PageUp)).with_modifiers(alt),
        telar::keyboard_convention()
    ));
    telar::testing::reset_keyboard();
}

#[test]
fn a_page_of_a_stepped_slider_is_whole_steps() {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    telar::focus::clear();
    let value = signal(0.0f32);
    let mut widget = slider(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .max(100.0)
            .step(3.0)
            .build(),
    )
    .unwrap();
    telar::focus::focus_next();

    widget.on_event(&telar::testing::named(telar::NamedKey::PageUp));
    assert_eq!(value.peek(), 9.0);
}

/// Each thumb of a range is a Tab stop of its own, and stops where the other stands.
#[test]
fn the_thumbs_of_a_range_never_pass_each_other() {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    telar::focus::clear();
    let value = signal([20.0f32, 60.0]);
    let mut widget = slider(
        SliderProps::props()
            .value(value)
            .label("Frames")
            .max(100.0)
            .step(1.0)
            .build(),
    )
    .unwrap();
    telar::focus::focus_next();
    widget.on_event(&telar::testing::named(telar::NamedKey::End));
    assert_eq!(value.peek(), [60.0, 60.0], "the first stops at the second");
    telar::focus::focus_next();
    widget.on_event(&telar::testing::named(telar::NamedKey::Home));
    assert_eq!(value.peek(), [60.0, 60.0], "the second stops at the first");
    widget.on_event(&telar::testing::named(telar::NamedKey::ArrowRight));
    assert_eq!(value.peek(), [60.0, 61.0]);
}

/// Values the application wrote outside the range or out of order stand where they are drawn, inside it and in order, and a key moves a thumb from there.
#[test]
fn a_thumb_of_values_out_of_range_or_out_of_order_moves_from_where_it_is_drawn() {
    use NamedKey::{ArrowLeft, ArrowRight, End, Home};
    let moved = |found: [f32; 3], thumb: usize, key: NamedKey| {
        crate::test_support::fresh_layout_runtime();
        telar::testing::reset_keyboard();
        telar::focus::clear();
        let value = signal(found);
        let mut widget = telar::testing::scoped(|| {
            placed(
                SliderProps::props()
                    .label("Stops")
                    .label_hidden(true)
                    .value(value)
                    .step(0.1)
                    .build(),
                200.0,
            )
        });
        lay_out(widget.layout_node());
        telar::focus::request(telar::focus::tab_order()[thumb].id);
        widget.on_event(&named(key));
        value.get()
    };
    assert_eq!(moved([2.0, 3.0, 4.0], 1, ArrowLeft), [1.0, 1.0, 1.0]);
    assert_eq!(moved([2.0, 3.0, 4.0], 0, ArrowLeft), [0.9, 1.0, 1.0]);
    assert_eq!(moved([-3.0, -2.0, 0.5], 1, ArrowRight), [0.0, 0.1, 0.5]);
    assert_eq!(moved([0.8, 0.2, 0.5], 1, Home), [0.8, 0.8, 0.8]);
    assert_eq!(moved([0.8, 0.2, 0.5], 1, End), [0.8, 0.8, 0.8]);
    assert_eq!(moved([0.8, 0.2, 0.5], 2, End), [0.8, 0.8, 1.0]);
}

/// A press on a range's track moves the thumb nearest it and hands that thumb the keyboard.
#[test]
fn a_press_moves_the_nearest_thumb_and_focuses_it() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let value = signal([0.2f32, 0.6]);
    let mut widget = placed(
        SliderProps::props()
            .value(value)
            .label("Frames")
            .label_hidden(true)
            .build(),
        200.0,
    );
    let rect = lay_out(widget.layout_node());

    widget.on_event(&press(across(rect, 0.9), middle(rect)));
    assert!((value.peek()[1] - 0.9).abs() < 1e-4, "{:?}", value.peek());
    assert!((value.peek()[0] - 0.2).abs() < 1e-4, "{:?}", value.peek());
    let second = telar::focus::tab_order()[1].id;
    assert_eq!(telar::focus::current(), Some(second));
    widget.on_event(&release(across(rect, 0.9), middle(rect)));

    widget.on_event(&press(across(rect, 0.1), middle(rect)));
    assert!((value.peek()[0] - 0.1).abs() < 1e-4, "{:?}", value.peek());
    widget.on_event(&release(across(rect, 0.1), middle(rect)));
}

/// Alt steps a slider with a step of its own a tenth of it, and the next bare arrow lands on the step's decimals again.
#[test]
fn alt_steps_finer_than_the_step_a_slider_was_given() {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    telar::focus::clear();
    let value = signal(50.0f32);
    let mut widget = slider(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .max(100.0)
            .step(1.0)
            .build(),
    )
    .unwrap();
    telar::focus::focus_next();
    let mut arrow = |alt: bool| {
        let held = telar::testing::hold(false, alt);
        widget.on_event(&telar::testing::key_with(
            telar::Key::Named(NamedKey::ArrowRight),
            held,
        ));
        value.peek()
    };
    assert_eq!(arrow(true), 50.1);
    assert_eq!(arrow(true), 50.2);
    assert_eq!(arrow(false), 51.0);
    telar::testing::reset_keyboard();
}

/// Two thumbs standing on one value, pressed where they stand and dragged either way, part: the one that can move that way does, and holds the keyboard.
#[test]
fn thumbs_standing_on_one_value_part_whichever_way_they_are_dragged() {
    for (from, to, parted, held) in [
        (0.5f32, 0.8f32, [0.5f32, 0.8f32], 1),
        (0.5, 0.2, [0.2, 0.5], 0),
        (0.0, 0.4, [0.0, 0.4], 1),
        (1.0, 0.6, [0.6, 1.0], 0),
    ] {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let value = signal([from, from]);
        let mut widget = telar::testing::scoped(|| {
            placed(
                SliderProps::props()
                    .value(value)
                    .label("Frames")
                    .label_hidden(true)
                    .build(),
                200.0,
            )
        });
        let rect = lay_out(widget.layout_node());
        for nudge in [0.0, 1.0, -1.0] {
            value.set([from, from]);
            let y = middle(rect);
            let pressed = across(rect, from) + nudge;
            let travel = across(rect, to) - across(rect, from);
            widget.on_event(&press(pressed, y));
            widget.on_event(&telar::testing::moved(pressed + travel, y));
            widget.on_event(&release(pressed + travel, y));
            let now = value.peek();
            assert!(
                now.iter()
                    .zip(parted)
                    .all(|(at, to)| (at - to).abs() < 1e-3),
                "{now:?} dragged from {from} to {to}, pressed {nudge} off"
            );
            let thumb = telar::focus::tab_order()[held].id;
            assert_eq!(telar::focus::current(), Some(thumb));
        }
    }
}

/// Two thumbs standing together part toward the press: the one that can move that way is taken.
#[test]
fn of_thumbs_standing_together_the_one_that_can_move_toward_the_press_is_taken() {
    assert_eq!(nearest(&[0.5f32, 0.5], 0.7), 1);
    assert_eq!(nearest(&[0.5f32, 0.5], 0.3), 0);
    assert_eq!(nearest(&[0.1f32, 0.5, 0.9], 0.6), 1);
}

/// A vertical slider rises: a press near its top reads near its end, and every arrow pointing up or right moves toward the end.
#[test]
fn a_vertical_slider_rises() {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    telar::focus::clear();
    let value = signal(0.5f32);
    let mut widget = slider(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .step(0.1)
            .orientation(Axis::Vertical)
            .build(),
    )
    .unwrap();
    let rect = lay_out(widget.layout_node());
    let thumb = thumb_size(ControlSize::Regular);
    assert_eq!(
        rect.height,
        SliderTokens::current().width(ControlSize::Regular)
    );
    assert_eq!(
        telar::focus::orientation_state(telar::focus::tab_order()[0].id),
        Some(Axis::Vertical)
    );

    let near_top = rect.y + thumb / 2.0 + 0.1 * (rect.height - thumb);
    widget.on_event(&press(f64::from(rect.x + thumb / 2.0), f64::from(near_top)));
    assert!((value.peek() - 0.9).abs() < 1e-4, "got {}", value.peek());
    widget.on_event(&release(
        f64::from(rect.x + thumb / 2.0),
        f64::from(near_top),
    ));
    telar::focus::focus_next();
    widget.on_event(&telar::testing::named(telar::NamedKey::ArrowDown));
    widget.on_event(&telar::testing::named(telar::NamedKey::ArrowDown));
    assert!((value.peek() - 0.7).abs() < 1e-4, "got {}", value.peek());
    widget.on_event(&telar::testing::named(telar::NamedKey::ArrowRight));
    assert!((value.peek() - 0.8).abs() < 1e-4, "got {}", value.peek());
}

/// A disabled slider takes no press and its thumb is no Tab stop.
#[test]
fn a_disabled_slider_takes_no_press_and_no_tab() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let value = signal(0.5f32);
    let mut widget = placed(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .disabled(true)
            .build(),
        200.0,
    );
    let rect = lay_out(widget.layout_node());

    widget.on_event(&press(across(rect, 0.9), middle(rect)));
    assert_eq!(value.peek(), 0.5);
    assert!(telar::focus::tab_order().is_empty());
}

#[derive(Clone, Default)]
struct Plain {
    sliders: Option<SliderTokens>,
}

impl telar::ThemeTokens for Plain {
    fn border_width_strong(&self) -> f32 {
        2.5
    }
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(sliders) = &self.sliders {
            extensions.insert(sliders.clone());
        }
    }
}

/// The track, the fill and the thumb a laid-out slider paints.
fn painted(build: impl FnOnce() -> Box<dyn LayoutItem>) -> [(Rect, RectStyle); 3] {
    let tree = telar::testing::scoped(|| {
        let item = build();
        telar::testing::lay_out(item.layout_node(), 400.0, 100.0);
        telar::ComponentList::new(item)
    });
    let rects: Vec<(Rect, RectStyle)> = tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::Rect { rect, style } if style.fill.is_some() => {
                Some((*rect, **style))
            }
            _ => None,
        })
        .collect();
    let thumb = *rects
        .iter()
        .find(|(_, style)| style.border.is_some())
        .expect("the thumb is ringed");
    [rects[0], rects[1], thumb]
}

fn plain_slider(
    style: Option<telar::Handler<fn(telar::RectStyle, telar::Rect) -> telar::RectStyle>>,
) -> Box<dyn LayoutItem> {
    let mut props = SliderProps::props()
        .label("Opacity")
        .label_hidden(true)
        .value(signal(0.5f32))
        .build();
    props.style = style;
    slider(props).unwrap()
}

#[test]
fn the_track_and_thumb_follow_the_roles_until_the_slider_tokens_name_their_own() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Plain::default());
    let [(track, track_style), _, (thumb, thumb_style)] = painted(|| plain_slider(None));
    assert_eq!(
        track.height,
        crate::metrics::spacing(telar::ControlSize::Regular)
    );
    assert_eq!(
        track_style.radius,
        telar::BorderRadius::all(track.height / 2.0)
    );
    assert_eq!(
        thumb.width,
        crate::metrics::icon_size(telar::ControlSize::Regular)
    );
    assert_eq!(thumb_style.border.map(|b| b.widths[0]), Some(2.5));

    telar::set_theme(Plain {
        sliders: Some(SliderTokens {
            width: Some(300.0),
            track: Some(4.0),
            thumb: Some(20.0),
            ring: Some(1.0),
        }),
    });
    let [(track, _), _, (thumb, thumb_style)] = painted(|| plain_slider(None));
    assert_eq!((track.width, track.height), (300.0, 4.0));
    assert_eq!(thumb.width, 20.0);
    assert_eq!(thumb_style.border.map(|b| b.widths[0]), Some(1.0));
}

/// The track's thickness and the thumb scale with the slider's size, and its length follows the text, as a field's does.
#[test]
fn the_slider_scales_with_its_size() {
    crate::test_support::fresh_layout_runtime();
    let [(regular, _), _, (regular_thumb, _)] = painted(|| plain_slider(None));
    for size in [ControlSize::Small, ControlSize::Large] {
        crate::test_support::fresh_layout_runtime();
        let [(track, _), _, (thumb, _)] = painted(|| {
            slider(
                SliderProps::props()
                    .label("Opacity")
                    .label_hidden(true)
                    .value(signal(0.5f32))
                    .size(size)
                    .build(),
            )
            .unwrap()
        });
        assert_eq!(
            (track.width, track.height, thumb.width),
            (
                shared::measure(size, WIDTH_EMS),
                regular.height * size.scale(),
                regular_thumb.width * size.scale()
            ),
            "{size:?}"
        );
    }
}

#[test]
fn a_style_amendment_reshapes_the_track() {
    crate::test_support::fresh_layout_runtime();
    let square = |s: RectStyle, _: telar::Rect| s.with_radius(telar::BorderRadius::all(0.0));
    let [(_, track), _, (_, thumb)] = painted(|| plain_slider(Some(square.into())));
    assert_eq!(track.radius, telar::BorderRadius::all(0.0));
    assert_ne!(thumb.radius, telar::BorderRadius::all(0.0));
}

#[test]
fn a_press_beside_the_thin_track_still_takes_hold_of_it() {
    crate::test_support::fresh_layout_runtime();
    let value = signal(0.0f32);
    let mut widget = placed(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .size(ControlSize::Small)
            .build(),
        200.0,
    );
    let rect = lay_out(widget.layout_node());
    assert!(rect.height < telar::MIN_TARGET, "{rect:?}");
    let below = rect.y + rect.height + (telar::MIN_TARGET - rect.height) / 2.0 - 1.0;
    let thumb = thumb_size(ControlSize::Small);
    let x = rect.x + thumb / 2.0 + 0.5 * (rect.width - thumb);
    widget.on_event(&press(f64::from(x), f64::from(below)));
    assert!((value.get() - 0.5).abs() < 1e-4, "got {}", value.get());
}

#[test]
fn a_range_with_nothing_to_slide_over_a_step_that_moves_nothing_or_a_mark_outside_is_refused() {
    crate::test_support::fresh_layout_runtime();
    let value = || signal(0.0f32);
    assert!(
        slider(
            SliderProps::props()
                .label("Opacity")
                .label_hidden(true)
                .value(value())
                .min(1.0)
                .max(0.0)
                .build()
        )
        .is_err()
    );
    assert!(
        slider(
            SliderProps::props()
                .label("Opacity")
                .label_hidden(true)
                .value(value())
                .min(2.0)
                .max(2.0)
                .build()
        )
        .is_err()
    );
    assert!(
        slider(
            SliderProps::props()
                .label("Opacity")
                .label_hidden(true)
                .value(value())
                .step(-1.0)
                .build()
        )
        .is_err()
    );
    assert!(
        slider(
            SliderProps::props()
                .label("Opacity")
                .label_hidden(true)
                .value(value())
                .marks(vec![SliderMark::at(2.0)])
                .build()
        )
        .is_err()
    );
    assert!(
        slider(
            SliderProps::props()
                .label("Opacity")
                .label_hidden(true)
                .value(signal([0.0f32; 0]))
                .build()
        )
        .is_err()
    );
}

#[test]
fn the_steps_of_a_range_mark_each_step_from_its_start_to_its_end() {
    let at: Vec<f32> = SliderMark::steps(0.0..=1.0, 0.25)
        .iter()
        .map(|mark| mark.value)
        .collect();
    assert_eq!(at, [0.0, 0.25, 0.5, 0.75, 1.0]);
}

/// The fill and thumb carry the tone whole and the track a wash of it, and a transparent tone draws all three transparent.
#[test]
fn the_fill_and_thumb_carry_the_tone_and_the_track_a_wash_of_it() {
    crate::test_support::fresh_layout_runtime();
    let [(_, track), (_, fill), (_, thumb)] = painted(|| plain_slider(None));
    let accent = shared::accent();
    assert_eq!(fill.fill.map(|paint| paint.solid_color()), Some(accent));
    assert_eq!(thumb.fill.map(|paint| paint.solid_color()), Some(accent));
    assert_eq!(
        track.fill.map(|paint| paint.solid_color()),
        Some(accent.with_alpha(accent.a * shared::held_wash().a))
    );

    let tree = telar::testing::scoped(|| {
        let item = slider(
            SliderProps::props()
                .label("Opacity")
                .label_hidden(true)
                .value(signal(0.5f32))
                .tone(Tone::Color(Color::TRANSPARENT))
                .build(),
        )
        .unwrap();
        telar::testing::lay_out(item.layout_node(), 400.0, 100.0);
        telar::ComponentList::new(item)
    });
    let fills: Vec<Color> = tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::Rect { style, .. } => style.fill.map(|paint| paint.solid_color()),
            _ => None,
        })
        .collect();
    assert!(
        fills.iter().all(|fill| *fill == Color::TRANSPARENT),
        "{fills:?}"
    );
}

fn drawn_commands(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Vec<telar::DrawCommand> {
    let tree = telar::testing::scoped(|| {
        let item = build();
        lay_out(item.layout_node());
        telar::ComponentList::new(item)
    });
    tree.commands().clone()
}

/// The value is written only while `readout` says so: as `format` writes it, else as a number input writes a number.
#[test]
fn readout_writes_the_value_as_format_says_or_as_a_plain_number() {
    crate::test_support::fresh_layout_runtime();
    let unread = drawn_commands(|| {
        slider(
            SliderProps::props()
                .value(signal(0.25f32))
                .label("Opacity")
                .build(),
        )
        .unwrap()
    });
    assert!(!crate::test_support::find_text(&unread, "0.25"));

    let plain = drawn_commands(|| {
        slider(
            SliderProps::props()
                .value(signal(0.25f32))
                .label("Opacity")
                .readout(true)
                .build(),
        )
        .unwrap()
    });
    assert!(crate::test_support::find_text(&plain, "0.25"));

    let percent = |share: f32| format!("{:.0}%", share * 100.0);
    let formatted = drawn_commands(|| {
        slider(
            SliderProps::props()
                .value(signal([0.25f32, 0.5]))
                .label("Range")
                .readout(true)
                .format(percent)
                .build(),
        )
        .unwrap()
    });
    assert!(crate::test_support::find_text(&formatted, "25% – 50%"));
}

/// A stepped value lands on the decimals its step is written with, so steps of 0.01 from 0.4 read 0.43 rather than a hair beside it.
#[test]
fn a_stepped_value_lands_on_the_step_s_decimals() {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    telar::focus::clear();
    let value = signal(0.4f32);
    let mut widget = slider(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .step(0.01)
            .build(),
    )
    .unwrap();
    telar::focus::focus_next();
    for _ in 0..3 {
        widget.on_event(&telar::testing::named(telar::NamedKey::ArrowRight));
    }
    assert_eq!(value.peek(), 0.43);
    assert_eq!(value.peek().to_string(), "0.43");
}

#[test]
fn a_drawn_track_takes_the_place_of_the_themes_and_still_carries_the_thumb() {
    crate::test_support::fresh_layout_runtime();
    let painted = Color::rgb(1.0, 0.0, 1.0);
    let value = signal(0.0f32);
    let track = Children::one(move || {
        Ok(box_item(StyledContainer::new(
            LayoutStyle::new().height(8.0),
            move |_r| RectStyle::default().with_fill(painted),
            vec![],
        )?))
    });
    let mut widget = placed(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(value)
            .track(track)
            .build(),
        200.0,
    );
    let rect = lay_out(widget.layout_node());
    widget.on_event(&press(across(rect, 1.0), middle(rect)));
    assert!((value.get() - 1.0).abs() < 1e-4, "got {}", value.get());

    let fills: Vec<telar::Paint> = telar::ComponentList::new(widget)
        .commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::Rect { style, .. } => style.fill,
            _ => None,
        })
        .collect();
    assert!(
        fills.contains(&telar::Paint::Solid(painted)),
        "the track drawn is the one given: {fills:?}"
    );
}

fn told(seen: &Rc<std::cell::RefCell<Vec<f32>>>) -> Box<dyn LayoutItem> {
    let sink = Rc::clone(seen);
    placed(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .value(signal(0.2f32))
            .on_change(move |v| sink.borrow_mut().push(v))
            .build(),
        200.0,
    )
}

/// Escape before letting go puts back what the stroke moved, and the caller hears the value back where it was.
#[test]
fn escape_during_a_drag_puts_the_value_back_and_says_so() {
    crate::test_support::fresh_layout_runtime();
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let widget = told(&seen);
    let rect = lay_out(widget.layout_node());
    let mut tree = telar::ComponentList::new(widget);

    telar::testing::route(&mut tree, &press(across(rect, 0.5), middle(rect)));
    telar::testing::route(&mut tree, &moved(across(rect, 0.8), middle(rect)));
    telar::testing::route(&mut tree, &named(NamedKey::Escape));
    telar::testing::route(&mut tree, &release(across(rect, 0.8), middle(rect)));

    let seen = seen.borrow();
    assert_eq!(seen.last().copied(), Some(0.2), "{seen:?}");
    assert_eq!(seen.len(), 3, "{seen:?}");
}

/// A stroke that never moved the thumb has nothing to put back, and the caller hears nothing.
#[test]
fn escape_during_a_drag_that_moved_nothing_says_nothing() {
    crate::test_support::fresh_layout_runtime();
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let widget = told(&seen);
    let rect = lay_out(widget.layout_node());
    let mut tree = telar::ComponentList::new(widget);

    telar::testing::route(&mut tree, &press(across(rect, 0.2), middle(rect)));
    telar::testing::route(&mut tree, &named(NamedKey::Escape));

    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
}

/// The page read right to left starts the range at the right: a thumb still goes where it is pressed and the way an arrow points, and the fill still runs between the ends.
#[test]
fn the_thumbs_follow_the_pointer_and_the_arrows_whichever_way_the_page_reads() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        crate::test_support::fresh_layout_runtime();
        telar::testing::reset_keyboard();
        telar::focus::clear();
        telar::set_direction(direction);
        let value = signal([20.0f32, 60.0]);
        let mut tree = telar::testing::scoped(|| {
            let item = placed(
                SliderProps::props()
                    .value(value)
                    .label("Frames")
                    .label_hidden(true)
                    .max(100.0)
                    .step(1.0)
                    .build(),
                200.0,
            );
            lay_out(item.layout_node());
            telar::ComponentList::new(item)
        });
        let ends = |tree: &telar::ComponentList| {
            telar::relayout_if_dirty();
            let thumbs: Vec<Rect> = telar::inspect::snapshot(&tree.commands())
                .into_iter()
                .filter(|node| node.role == telar::Role::Slider)
                .map(|node| node.rect)
                .collect();
            let fill = tree
                .commands()
                .iter()
                .filter_map(|command| match command {
                    telar::DrawCommand::Rect { rect, .. } => Some(*rect),
                    _ => None,
                })
                .nth(1)
                .expect("the fill follows the track");
            let middles = [thumbs[0], thumbs[1]].map(|rect| rect.x + rect.width / 2.0);
            let (left, right) = (middles[0].min(middles[1]), middles[0].max(middles[1]));
            let reach = thumb_size(ControlSize::Regular) / 2.0;
            assert!(
                (fill.x - left).abs() <= reach && (fill.x + fill.width - right).abs() <= reach,
                "{direction:?}: {fill:?} between {middles:?}"
            );
            middles
        };
        let lane = tree
            .commands()
            .iter()
            .find_map(|command| match command {
                telar::DrawCommand::Rect { rect, .. } => Some(*rect),
                _ => None,
            })
            .expect("the track runs the length of the lane");
        let stands = |at: f32| match direction {
            Direction::Ltr => across(lane, at) as f32,
            Direction::Rtl => across(lane, 1.0 - at) as f32,
        };
        let [first, second] = ends(&tree);
        assert!((first - stands(0.2)).abs() < 1.0, "{direction:?}: {first}");
        assert!(
            (second - stands(0.6)).abs() < 1.0,
            "{direction:?}: {second}"
        );

        tree.on_event(&press(stands(0.9), middle(lane)));
        tree.on_event(&release(stands(0.9), middle(lane)));
        let [_, second] = ends(&tree);
        assert_eq!(value.peek(), [20.0, 90.0], "{direction:?}");
        assert!(
            (second - stands(0.9)).abs() < 1.0,
            "{direction:?}: {second}"
        );

        tree.on_event(&named(NamedKey::ArrowLeft));
        tree.on_event(&named(NamedKey::ArrowLeft));
        let [_, moved] = ends(&tree);
        assert!(moved < second, "{direction:?}: {moved} from {second}");
    }
    telar::set_direction(Direction::Ltr);
}

/// A slider over a transaction of the caller's, and what each commit of it said: before and after.
fn committed() -> (
    Box<dyn LayoutItem>,
    telar::Transaction<f32>,
    Rc<std::cell::RefCell<Vec<(f32, f32)>>>,
) {
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = Rc::clone(&commits);
    let transaction = telar::Transaction::new(signal(0.2f32))
        .on_commit(move |before, after| sink.borrow_mut().push((*before, *after)));
    let widget = placed(
        SliderProps::props()
            .label("Opacity")
            .label_hidden(true)
            .transaction(transaction)
            .build(),
        200.0,
    );
    (widget, transaction, commits)
}

#[test]
fn a_drag_is_one_commit_of_the_transaction_and_one_given_up_is_none() {
    let (widget, transaction, commits) = committed();
    let rect = lay_out(widget.layout_node());
    let mut tree = telar::ComponentList::new(widget);
    let mut stroke = |last: telar::Event| {
        telar::testing::route(&mut tree, &press(across(rect, 0.5), middle(rect)));
        for share in [0.6, 0.7, 0.8] {
            telar::testing::route(&mut tree, &moved(across(rect, share), middle(rect)));
        }
        telar::testing::route(&mut tree, &last);
        telar::testing::route(&mut tree, &release(across(rect, 0.8), middle(rect)));
    };

    stroke(named(NamedKey::Escape));
    assert!(commits.borrow().is_empty(), "{:?}", commits.borrow());
    assert_eq!(transaction.target().peek(), 0.2);

    stroke(moved(across(rect, 0.8), middle(rect)));
    let commits = commits.borrow();
    assert_eq!(commits.len(), 1, "{commits:?}");
    assert_eq!(commits[0].0, 0.2);
    assert!((commits[0].1 - 0.8).abs() < 0.01);
}

#[test]
fn a_press_on_a_thumb_off_its_center_changes_nothing() {
    let (widget, transaction, commits) = committed();
    let rect = lay_out(widget.layout_node());
    let mut tree = telar::ComponentList::new(widget);
    let at = across(rect, 0.2) + f64::from(thumb_size(ControlSize::Regular)) / 3.0;

    telar::testing::route(&mut tree, &press(at, middle(rect)));
    telar::testing::route(&mut tree, &moved(at + 8.0, middle(rect)));
    telar::testing::route(&mut tree, &moved(at, middle(rect)));
    telar::testing::route(&mut tree, &release(at, middle(rect)));

    assert!(commits.borrow().is_empty(), "{:?}", commits.borrow());
    assert_eq!(transaction.target().peek(), 0.2);
}

#[test]
fn every_step_from_the_keyboard_is_a_commit() {
    let (widget, _transaction, commits) = committed();
    let rect = lay_out(widget.layout_node());
    let mut tree = telar::ComponentList::new(widget);
    telar::testing::route(&mut tree, &press(across(rect, 0.2), middle(rect)));
    telar::testing::route(&mut tree, &release(across(rect, 0.2), middle(rect)));
    for _ in 0..3 {
        telar::testing::route(&mut tree, &named(NamedKey::ArrowRight));
    }
    assert_eq!(commits.borrow().len(), 3, "{:?}", commits.borrow());
}

#[test]
fn everyone_listening_to_a_slider_s_transaction_hears_its_commit() {
    let (widget, transaction, commits) = committed();
    let also = Rc::new(Cell::new(0));
    let count = Rc::clone(&also);
    let _ = transaction.on_commit(move |_, _| count.set(count.get() + 1));
    let rect = lay_out(widget.layout_node());
    let mut tree = telar::ComponentList::new(widget);
    telar::testing::route(&mut tree, &press(across(rect, 0.6), middle(rect)));
    telar::testing::route(&mut tree, &release(across(rect, 0.6), middle(rect)));
    assert_eq!((commits.borrow().len(), also.get()), (1, 1));
}
