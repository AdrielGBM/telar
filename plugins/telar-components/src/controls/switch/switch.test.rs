use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{center, press, release};
use telar::{
    BorderRadius, Color, Component, ControlSize, Direction, LayoutItem, NodeId, RectStyle,
    ShapeStyle, signal,
};

use crate::{SwitchProps, SwitchTokens, switch};

fn lay_out(node: NodeId) -> (f64, f64) {
    center(telar::testing::lay_out(node, 200.0, 100.0))
}

#[test]
fn tap_toggles_bound_signal() {
    crate::test_support::fresh_layout_runtime();
    let on = signal(false);
    let mut widget = switch(
        SwitchProps::props()
            .selected(on)
            .label("Notifications")
            .build(),
    )
    .unwrap();
    let (cx, cy) = lay_out(widget.layout_node());

    widget.on_event(&press(cx, cy));
    widget.on_event(&release(cx, cy));
    assert!(on.get(), "a tap switches it on");

    widget.on_event(&press(cx, cy));
    widget.on_event(&release(cx, cy));
    assert!(!on.get(), "a second tap switches it back off");
}

#[test]
fn on_toggle_reports_new_state() {
    let seen: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
    let sink = seen.clone();
    crate::test_support::fresh_layout_runtime();
    let mut widget = switch(
        SwitchProps::props()
            .label("Wi-Fi")
            .on_toggle(move |v| sink.set(Some(v)))
            .build(),
    )
    .unwrap();
    let (cx, cy) = lay_out(widget.layout_node());

    widget.on_event(&press(cx, cy));
    widget.on_event(&release(cx, cy));
    assert_eq!(seen.get(), Some(true), "on_toggle fires with the new state");
}

#[derive(Clone, Default)]
struct Plain {
    switches: Option<SwitchTokens>,
}

impl telar::ThemeTokens for Plain {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(switches) = &self.switches {
            extensions.insert(switches.clone());
        }
    }
}

/// A primary as light as a theme might pick for its accent, in either scheme, with a dark ink on it.
#[derive(Clone)]
struct Butter;

impl telar::ThemeTokens for Butter {
    fn primary(&self) -> Color {
        Color::rgba(1.0, 0.88, 0.45, 1.0)
    }
    fn on_primary(&self) -> Color {
        Color::rgba(0.12, 0.1, 0.05, 1.0)
    }
}

/// What a laid-out item paints as boxes, in paint order.
fn rects(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Vec<(telar::Rect, RectStyle)> {
    telar::testing::scoped(|| {
        let item = build();
        telar::testing::lay_out(item.layout_node(), 200.0, 100.0);
        telar::ComponentList::new(item)
    })
    .commands()
    .iter()
    .filter_map(|command| match command {
        telar::DrawCommand::Rect { rect, style } => Some((*rect, **style)),
        _ => None,
    })
    .collect()
}

/// The track and the knob, the two filled boxes a switch paints, in that order.
fn track_and_knob(
    build: impl FnOnce() -> Box<dyn LayoutItem>,
) -> ((telar::Rect, RectStyle), (telar::Rect, RectStyle)) {
    let filled: Vec<_> = rects(build)
        .into_iter()
        .filter(|(_, style)| style.fill.is_some())
        .collect();
    assert_eq!(filled.len(), 2, "a switch paints its track and its knob");
    (filled[0], filled[1])
}

fn switch_at(on: bool) -> Box<dyn LayoutItem> {
    switch(
        SwitchProps::props()
            .label("Wi-Fi")
            .selected(signal(on))
            .build(),
    )
    .unwrap()
}

fn solid(style: &RectStyle) -> Color {
    style.fill.expect("filled").solid_color()
}

#[test]
fn the_knob_stands_out_from_its_track_in_either_scheme_and_on_a_light_primary() {
    for dark in [false, true] {
        for light_primary in [false, true] {
            crate::test_support::fresh_layout_runtime();
            let light_mode = telar::register_mode("light", || {});
            let dark_mode = telar::register_mode("dark", || {});
            telar::follow_system_scheme(&light_mode, &dark_mode);
            telar::set_scheme_preference(if dark {
                telar::SchemePreference::Dark
            } else {
                telar::SchemePreference::Light
            });
            assert_eq!(telar::use_dark(), dark);
            if light_primary {
                telar::set_theme(Butter);
            } else {
                telar::set_theme(Plain::default());
            }
            for on in [false, true] {
                let ((_, track), (_, knob)) = track_and_knob(|| switch_at(on));
                let under = solid(&track).over(crate::shared::surface());
                let ratio = under.contrast_ratio(solid(&knob));
                assert!(
                    ratio >= 3.0,
                    "dark {dark}, light primary {light_primary}, on {on}: the knob reads at {ratio:.2}:1 on its track"
                );
            }
        }
    }
}

#[test]
fn the_knob_is_the_theme_s_thumb_wherever_that_reads() {
    crate::test_support::fresh_layout_runtime();
    telar::set_scheme_preference(telar::SchemePreference::Light);
    telar::set_theme(Plain::default());
    let (_, (_, knob)) = track_and_knob(|| switch_at(true));
    assert_eq!(solid(&knob), telar::use_theme_tokens().thumb());
}

#[test]
fn the_track_is_sized_from_the_knob_and_follows_the_tokens() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Plain::default());
    let ((track, style), (knob, _)) = track_and_knob(|| switch_at(false));
    let (icon, inset) = (
        crate::metrics::icon_size(telar::ControlSize::Regular),
        crate::metrics::gap_xs(telar::ControlSize::Regular),
    );
    assert_eq!((knob.width, knob.height), (icon, icon));
    assert_eq!(
        (track.width, track.height),
        (icon * 2.0 + inset * 2.0, icon + inset * 2.0)
    );
    assert_eq!(
        style.radius,
        BorderRadius::all(track.height / 2.0),
        "a pill"
    );

    telar::set_theme(Plain {
        switches: Some(SwitchTokens {
            knob: Some(20.0),
            inset: Some(3.0),
            radius: Some(5.0),
        }),
    });
    let ((track, style), (knob, knob_style)) = track_and_knob(|| switch_at(false));
    assert_eq!((knob.width, knob.height), (20.0, 20.0));
    assert_eq!((track.width, track.height), (46.0, 26.0));
    assert_eq!(style.radius, BorderRadius::all(5.0));
    assert_eq!(
        knob_style.radius,
        BorderRadius::all(2.0),
        "the knob's corner is concentric with the track's"
    );
}

#[test]
fn the_switch_scales_with_its_size() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Plain::default());
    let ((regular, _), _) = track_and_knob(|| switch_at(false));
    for size in [ControlSize::Small, ControlSize::Large] {
        crate::test_support::fresh_layout_runtime();
        let ((track, _), _) = track_and_knob(|| {
            switch(
                SwitchProps::props()
                    .label("Wi-Fi")
                    .selected(signal(false))
                    .size(size)
                    .build(),
            )
            .unwrap()
        });
        assert_eq!(
            (track.width, track.height),
            (regular.width * size.scale(), regular.height * size.scale()),
            "{size:?}"
        );
    }
}

#[test]
fn a_style_amendment_reshapes_the_track_on_and_off() {
    let square: telar::SurfaceAmendment =
        Rc::new(|s: RectStyle, _: telar::Rect| s.with_radius(BorderRadius::all(0.0)));
    for on in [false, true] {
        crate::test_support::fresh_layout_runtime();
        telar::set_theme(Plain::default());
        let ((_, track), (_, knob)) = track_and_knob(|| {
            switch(
                SwitchProps::props()
                    .label("Wi-Fi")
                    .selected(signal(on))
                    .style(square.clone())
                    .build(),
            )
            .unwrap()
        });
        assert_eq!(track.radius, BorderRadius::all(0.0));
        assert_ne!(
            knob.radius,
            BorderRadius::all(0.0),
            "the knob is not the principal surface"
        );
    }
}

fn heard(tree: &telar::ComponentList) -> telar::AccessNode {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == telar::Role::Switch)
        .expect("the switch is heard as a switch")
}

fn mounted(props: SwitchProps) -> telar::ComponentList {
    crate::test_support::fresh_layout_runtime();
    let widget = switch(props).unwrap();
    telar::testing::lay_out(widget.layout_node(), 200.0, 100.0);
    telar::ComponentList::new(widget)
}

/// A hidden label is not drawn and is still the switch's name, the track alone being what the pointer finds, grown to a full target.
#[test]
fn a_hidden_label_is_heard_and_not_drawn() {
    let tree = mounted(
        SwitchProps::props()
            .label("Snap to grid")
            .label_hidden(true)
            .build(),
    );
    assert!(!crate::test_support::find_text(
        &tree.commands(),
        "Snap to grid"
    ));
    let heard = heard(&tree);
    assert_eq!(heard.name, "Snap to grid");
    assert!(heard.rect.width >= telar::MIN_TARGET);
    assert!(heard.rect.height >= telar::MIN_TARGET);
}

/// A disabled switch is announced as unavailable and left as it was by a tap; once enabled again a tap flips it.
#[test]
fn a_disabled_switch_is_announced_unavailable_and_not_flipped() {
    crate::test_support::fresh_layout_runtime();
    let disabled = signal(true);
    let on = signal(false);
    let mut widget = switch(
        SwitchProps::props()
            .label("Notifications")
            .selected(on)
            .disabled(telar::Reactive::of(move || disabled.get()))
            .build(),
    )
    .unwrap();
    let (cx, cy) = lay_out(widget.layout_node());
    let tap = |widget: &mut Box<dyn LayoutItem>| {
        widget.on_event(&press(cx, cy));
        widget.on_event(&release(cx, cy));
    };
    let enabled = || {
        telar::focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == telar::Role::Switch)
            .expect("the switch is exposed")
            .enabled
    };
    assert!(!enabled());
    tap(&mut widget);
    assert!(!on.get());

    disabled.set(false);
    assert!(enabled());
    tap(&mut widget);
    assert!(on.get());
}

/// On, the track fills in the switch's tone.
#[test]
fn the_track_fills_in_its_tone_while_on() {
    let tone = telar::Color::rgba(0.1, 0.6, 0.3, 1.0);
    let tree = mounted(
        SwitchProps::props()
            .label("Notifications")
            .selected(signal(true))
            .tone(telar::Tone::from(tone))
            .build(),
    );
    let filled = tree.commands().iter().any(|command| {
        matches!(command, telar::DrawCommand::Rect { style, .. }
            if style.fill.map(|fill| fill.solid_color()) == Some(tone))
    });
    assert!(filled);
}

fn in_field(field_props: crate::FieldProps, props: SwitchProps) -> telar::ComponentList {
    crate::test_support::fresh_layout_runtime();
    let props = std::cell::RefCell::new(Some(props));
    let control = telar::Children::one(move || {
        switch(
            props
                .borrow_mut()
                .take()
                .expect("the control is built once"),
        )
    });
    let item = crate::field(crate::FieldProps {
        children: control,
        ..field_props
    })
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 200.0);
    telar::ComponentList::new(item)
}

/// Inside a field, the switch is described by its description and error, announced invalid and required, and its off track is framed in the danger tone while there is an error.
#[test]
fn a_switch_in_a_field_is_described_invalid_required_and_framed_in_danger() {
    let mut props = crate::FieldProps::props()
        .description("Sends a digest every morning")
        .required(true)
        .build();
    props.error = telar::Reactive::Const(vec![String::from("Accept the terms first")]);
    let tree = in_field(props, SwitchProps::props().label("Daily digest").build());
    let heard = heard(&tree);
    assert!(heard.invalid);
    assert!(heard.required);
    let description = heard.description.unwrap_or_default();
    assert!(
        description.contains("Sends a digest every morning"),
        "{description}"
    );
    assert!(
        description.contains("Accept the terms first"),
        "{description}"
    );
    let danger = tree.commands().iter().any(|command| {
        matches!(command, telar::DrawCommand::Rect { style, .. }
            if style.border.is_some_and(|border| border.paint.solid_color() == crate::shared::error_ink()))
    });
    assert!(danger, "the off track is framed in the danger tone");
}

/// Inside a field, the switch's own description is drawn under its label and heard first, then the field's description.
#[test]
fn its_own_description_is_said_before_the_field_s() {
    let props = crate::FieldProps::props()
        .description("Sent every morning at nine")
        .build();
    let tree = in_field(
        props,
        SwitchProps::props()
            .label("Daily digest")
            .description("A summary of the day's comments")
            .build(),
    );
    assert!(crate::test_support::find_text(
        &tree.commands(),
        "A summary of the day's comments"
    ));
    assert_eq!(
        heard(&tree).description.as_deref(),
        Some("A summary of the day's comments Sent every morning at nine")
    );
}

const TRACK: Color = Color::rgba(0.0, 0.5, 0.25, 1.0);

#[test]
fn the_knob_moves_inside_its_track_either_way_the_words_run() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        crate::test_support::fresh_layout_runtime();
        telar::set_direction(direction);
        let on = signal(false);
        let tree = telar::testing::scoped(|| {
            let item = switch(
                SwitchProps::props()
                    .label("Wi-Fi")
                    .selected(on)
                    .style(Rc::new(|paint: RectStyle, _: telar::Rect| {
                        paint.with_fill(TRACK)
                    }))
                    .build(),
            )
            .unwrap();
            telar::testing::lay_out(item.layout_node(), 200.0, 100.0);
            telar::ComponentList::new(item)
        });
        let boxes = || {
            let filled = |track: bool| {
                telar::testing::drawn_where(&tree, |command| match command {
                    telar::DrawCommand::Rect { rect, style } => style
                        .fill
                        .filter(|fill| (fill.solid_color() == TRACK) == track)
                        .map(|_| *rect),
                    _ => None,
                })
                .unwrap()
                .rect
            };
            (filled(true), filled(false))
        };
        let (track, off) = boxes();
        on.set(true);
        let (_, lit) = boxes();
        let (left, right) = match direction {
            Direction::Ltr => (off, lit),
            Direction::Rtl => (lit, off),
        };
        assert!(track.x < left.x, "{direction:?}: {left:?} in {track:?}");
        assert!(left.x < right.x, "{direction:?}: {left:?} then {right:?}");
        assert!(
            right.x + right.width < track.x + track.width,
            "{direction:?}: {right:?} in {track:?}"
        );
    }
    telar::set_direction(Direction::Ltr);
}
