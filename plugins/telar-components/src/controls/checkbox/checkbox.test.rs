use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{center, press, release};
use telar::{
    AccessNode, BorderRadius, Color, Component, ComponentList, ControlSize, DrawCommand,
    LayoutItem, NON_TEXT_CONTRAST, NodeId, Rect, RectStyle, Role, Tone, focus, signal,
};

use crate::{CheckboxProps, CheckboxTokens, checkbox};

fn lay_out(node: NodeId) -> (f64, f64) {
    center(telar::testing::lay_out(node, 200.0, 100.0))
}

fn tap(widget: &mut Box<dyn LayoutItem>, (x, y): (f64, f64)) {
    widget.on_event(&press(x, y));
    widget.on_event(&release(x, y));
}

#[test]
fn on_toggle_reports_new_state() {
    let seen: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
    let sink = seen.clone();
    crate::test_support::fresh_layout_runtime();
    let mut widget = checkbox(
        CheckboxProps::props()
            .label("Snap to grid")
            .on_toggle(move |v| sink.set(Some(v)))
            .build(),
    )
    .unwrap();
    let at = lay_out(widget.layout_node());

    tap(&mut widget, at);
    assert_eq!(
        seen.get(),
        Some(true),
        "on_toggle fires with the new checked state"
    );
}

#[derive(Clone)]
struct Squared {
    item: f32,
    checkboxes: Option<CheckboxTokens>,
}

impl telar::ThemeTokens for Squared {
    fn radius_item(&self) -> f32 {
        self.item
    }
    fn border_width_strong(&self) -> f32 {
        3.0
    }
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(checkboxes) = &self.checkboxes {
            extensions.insert(checkboxes.clone());
        }
    }
}

/// What a checkbox draws, laid out: its box, the mark in it, and its label.
struct Drawn {
    rect: Rect,
    style: RectStyle,
    mark: Option<(Rect, Color)>,
    label: Option<(String, Color)>,
}

fn drawn(props: CheckboxProps) -> Drawn {
    let tree = telar::testing::scoped(|| {
        let item = built(props);
        telar::testing::lay_out(item.layout_node(), 200.0, 100.0);
        ComponentList::new(item)
    });
    let commands = tree.commands();
    let (rect, style) = commands
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { rect, style } if style.fill.is_some() => Some((*rect, **style)),
            _ => None,
        })
        .expect("a checkbox paints its box");
    let mark = commands.iter().find_map(|command| match command {
        DrawCommand::Path { data, style } => {
            let ink = style.stroke.as_ref()?.paint.solid_color();
            Some((data.bounds()?, ink))
        }
        _ => None,
    });
    let label = commands.iter().find_map(|command| match command {
        DrawCommand::Text { text, style, .. } => {
            Some((text.to_string(), style.color.solid_color()))
        }
        _ => None,
    });
    Drawn {
        rect,
        style,
        mark,
        label,
    }
}

fn checked(on: bool) -> CheckboxProps {
    CheckboxProps::props()
        .selected(signal(on))
        .label("Snap to grid")
        .build()
}

fn built(props: CheckboxProps) -> Box<dyn LayoutItem> {
    checkbox(props).unwrap()
}

fn fill_of(style: &RectStyle) -> Color {
    style
        .fill
        .as_ref()
        .expect("the box is filled")
        .solid_color()
}

#[test]
fn the_box_is_an_icon_square_framed_at_the_strong_width_and_rounded_like_an_item() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Squared {
        item: 3.5,
        checkboxes: None,
    });
    let drawn = drawn(checked(true));
    let side = crate::metrics::icon_size(ControlSize::Regular);
    assert_eq!((drawn.rect.width, drawn.rect.height), (side, side));
    assert_eq!(drawn.style.radius, BorderRadius::all(3.5));
    assert_eq!(drawn.style.border.map(|b| b.widths[0]), Some(3.0));
    let (mark, _) = drawn.mark.expect("a checked box is marked");
    let inset = crate::metrics::gap_sm(ControlSize::Regular);
    assert!(
        mark.width <= side - inset * 2.0,
        "the check is inset from the box's edge: {mark:?}"
    );
}

#[test]
fn a_theme_with_square_items_draws_square_boxes() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Squared {
        item: 0.0,
        checkboxes: None,
    });
    assert_eq!(drawn(checked(false)).style.radius, BorderRadius::all(0.0));
}

#[test]
fn the_checkbox_tokens_win_over_the_roles_and_unset_ones_follow_them() {
    crate::test_support::fresh_layout_runtime();
    telar::set_theme(Squared {
        item: 3.5,
        checkboxes: Some(CheckboxTokens {
            size: Some(22.0),
            radius: Some(11.0),
            border_width: None,
        }),
    });
    let drawn = drawn(checked(true));
    assert_eq!((drawn.rect.width, drawn.rect.height), (22.0, 22.0));
    assert_eq!(drawn.style.radius, BorderRadius::all(11.0));
    assert_eq!(drawn.style.border.map(|b| b.widths[0]), Some(3.0));
    let (mark, _) = drawn.mark.expect("a checked box is marked");
    let regular = crate::metrics::icon_size(ControlSize::Regular);
    assert!(
        mark.width > regular / 2.0,
        "the check grows with its box: {mark:?}"
    );
}

/// The box is the icon size of the checkbox's own size, and a side its tokens name at the regular size scales with it.
#[test]
fn the_box_scales_with_the_checkbox_s_size() {
    let side_at = |size: ControlSize, tokens: Option<CheckboxTokens>| {
        crate::test_support::fresh_layout_runtime();
        telar::set_theme(Squared {
            item: 3.5,
            checkboxes: tokens,
        });
        let mut props = checked(false);
        props.size = size;
        drawn(props).rect.width
    };
    let named = CheckboxTokens {
        size: Some(20.0),
        ..CheckboxTokens::default()
    };
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        crate::test_support::fresh_layout_runtime();
        let icon = crate::metrics::icon_size(size);
        assert_eq!(side_at(size, None), icon, "{size:?}");
        assert_eq!(
            side_at(size, Some(named.clone())),
            20.0 * size.scale(),
            "{size:?}"
        );
    }
}

/// A box whose corner kept its length as it shrank would close into the circle of a radio.
#[test]
fn the_box_keeps_its_shape_at_every_size() {
    let corner_at = |size: ControlSize, tokens: Option<CheckboxTokens>| {
        crate::test_support::fresh_layout_runtime();
        telar::set_theme(Squared {
            item: 6.0,
            checkboxes: tokens,
        });
        let mut props = checked(false);
        props.size = size;
        drawn(props).style.radius
    };
    let named = CheckboxTokens {
        radius: Some(4.0),
        ..CheckboxTokens::default()
    };
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let scaled = |radius: f32| BorderRadius::all(radius * size.scale());
        assert_eq!(corner_at(size, None), scaled(6.0), "{size:?}");
        assert_eq!(
            corner_at(size, Some(named.clone())),
            scaled(4.0),
            "{size:?}"
        );
    }
}

#[test]
fn a_style_amendment_reshapes_the_box_checked_and_unchecked() {
    let round = |s: RectStyle, _: telar::Rect| s.with_radius(BorderRadius::all(5.0));
    for on in [false, true] {
        crate::test_support::fresh_layout_runtime();
        let mut props = checked(on);
        props.style = Some(round.into());
        assert_eq!(
            drawn(props).style.radius,
            BorderRadius::all(5.0),
            "checked {on}"
        );
    }
}

/// A checked box is filled in its tone, a color of the caller's included, and its check is inked to be seen on that fill.
#[test]
fn a_checked_box_is_filled_in_its_tone_and_its_check_reads_on_it() {
    let brand = Color::rgb(0.49, 0.23, 0.93);
    for (tone, fill) in [
        (Tone::Accent, telar::use_theme_tokens().primary()),
        (Tone::from(brand), brand),
    ] {
        crate::test_support::fresh_layout_runtime();
        let drawn = drawn(
            CheckboxProps::props()
                .label("Snap to grid")
                .selected(signal(true))
                .tone(tone)
                .build(),
        );
        assert_eq!(fill_of(&drawn.style), fill, "{tone:?}");
        let (_, ink) = drawn.mark.expect("a checked box is marked");
        assert!(ink.contrast_ratio(fill) >= NON_TEXT_CONTRAST, "{tone:?}");
    }
}

/// An indeterminate box is filled as a checked one, and marked with a dash, a level stroke, in place of the check.
#[test]
fn an_indeterminate_box_is_filled_and_marked_with_a_dash() {
    crate::test_support::fresh_layout_runtime();
    let drawn = drawn(
        CheckboxProps::props()
            .label("Select all")
            .indeterminate(true)
            .build(),
    );
    assert_eq!(fill_of(&drawn.style), telar::use_theme_tokens().primary());
    let (mark, _) = drawn.mark.expect("an indeterminate box is marked");
    assert_eq!(mark.height, 0.0, "the dash is level");
    assert!(mark.width > 0.0);
}

/// A press on an indeterminate checkbox turns it on whatever `selected` held, so a "select all" over a partial selection selects everything; it is the caller who clears `indeterminate`.
#[test]
fn a_press_on_an_indeterminate_checkbox_turns_it_on_whatever_it_held() {
    for held in [false, true] {
        crate::test_support::fresh_layout_runtime();
        let selected = signal(held);
        let seen = Rc::new(Cell::new(None));
        let sink = seen.clone();
        let mut laid = telar::testing::scoped(|| {
            let widget = built(
                CheckboxProps::props()
                    .label("Select all")
                    .selected(selected)
                    .indeterminate(true)
                    .on_toggle(move |on| sink.set(Some(on)))
                    .build(),
            );
            let at = lay_out(widget.layout_node());
            (widget, at)
        });
        let (widget, at) = &mut *laid;
        tap(widget, *at);
        assert!(selected.get(), "held {held}");
        assert_eq!(seen.get(), Some(true), "held {held}");
    }
}

fn heard(tree: &ComponentList) -> AccessNode {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::CheckBox)
        .expect("the checkbox is heard as a checkbox")
}

/// The label is followed as it changes: the words drawn and the name a reader hears.
#[test]
fn the_label_is_followed_where_it_is_drawn_and_heard() {
    crate::test_support::fresh_layout_runtime();
    let label = signal(String::from("Show rulers"));
    let widget = built(CheckboxProps::props().label(label).build());
    telar::testing::lay_out(widget.layout_node(), 200.0, 100.0);
    let tree = ComponentList::new(widget);
    assert_eq!(heard(&tree).name, "Show rulers");

    label.set(String::from("Show guides"));
    assert_eq!(heard(&tree).name, "Show guides");
    assert!(crate::test_support::find_text(
        &tree.commands(),
        "Show guides"
    ));
}

/// A hidden label is not drawn and is still the checkbox's name, the box alone being what the pointer finds, grown to a full target.
#[test]
fn a_hidden_label_is_heard_and_not_drawn() {
    crate::test_support::fresh_layout_runtime();
    let widget = built(
        CheckboxProps::props()
            .label("Select Logo")
            .label_hidden(true)
            .build(),
    );
    telar::testing::lay_out(widget.layout_node(), 200.0, 100.0);
    let tree = ComponentList::new(widget);
    assert!(!crate::test_support::find_text(
        &tree.commands(),
        "Select Logo"
    ));
    let heard = heard(&tree);
    assert_eq!(heard.name, "Select Logo");
    assert!(heard.rect.width >= telar::MIN_TARGET);
    assert!(heard.rect.height >= telar::MIN_TARGET);
}

/// A disabled checkbox is announced as unavailable, skipped by Tab, and left as it was by a tap; once enabled again a tap toggles it.
#[test]
fn a_disabled_checkbox_is_announced_unavailable_skipped_and_not_toggled() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let disabled = signal(true);
    let selected = signal(false);
    let mut widget = built(
        CheckboxProps::props()
            .label("Snap to grid")
            .selected(selected)
            .disabled(telar::Reactive::of(move || disabled.get()))
            .build(),
    );
    let at = lay_out(widget.layout_node());
    let exposed = || {
        focus::exposed()
            .into_iter()
            .find(|exposed| exposed.role == Role::CheckBox)
            .expect("the checkbox is exposed")
    };
    assert!(!exposed().enabled);
    focus::focus_next();
    assert!(!focus::is_focused(exposed().id), "Tab skips it");
    tap(&mut widget, at);
    assert!(!selected.get());

    disabled.set(false);
    assert!(exposed().enabled);
    tap(&mut widget, at);
    assert!(selected.get());
}

/// Disabled, the checkbox draws in the theme's `muted`: its label, its frame while off, and while on a wash of it under a check in it, as a disabled filled button is.
#[test]
fn a_disabled_checkbox_draws_muted_on_and_off() {
    let muted = || telar::use_theme_tokens().muted();
    for on in [false, true] {
        crate::test_support::fresh_layout_runtime();
        let drawn = drawn(
            CheckboxProps::props()
                .label("Snap to grid")
                .selected(signal(on))
                .disabled(true)
                .build(),
        );
        let (_, label) = drawn.label.expect("the label is drawn");
        assert_eq!(label, muted(), "checked {on}");
        match on {
            false => assert_eq!(
                drawn.style.border.map(|b| b.paint.solid_color()),
                Some(muted())
            ),
            true => {
                let wash = crate::metrics::held_wash().a;
                assert_eq!(fill_of(&drawn.style), muted().with_alpha(wash));
                assert_eq!(drawn.mark.map(|(_, ink)| ink), Some(muted()));
            }
        }
    }
}

/// A checkbox bound to one field of a value a signal holds flips that field, and leaves the rest of the value as it was.
#[test]
fn tap_toggles_a_bound_field() {
    #[derive(Clone, Default)]
    struct Export {
        transparent: bool,
        scale: u8,
    }

    crate::test_support::fresh_layout_runtime();
    let export = signal(Export {
        transparent: false,
        scale: 2,
    });
    let mut widget = checkbox(
        CheckboxProps::props()
            .selected(export.bind(|e| e.transparent, |e, on| e.transparent = on))
            .label("Transparent background")
            .build(),
    )
    .unwrap();
    let at = lay_out(widget.layout_node());

    tap(&mut widget, at);
    assert!(export.get().transparent);
    assert_eq!(export.get().scale, 2);
}

/// A description is drawn under the label and heard as what describes the checkbox.
#[test]
fn a_description_is_drawn_and_heard_as_the_checkbox_s() {
    crate::test_support::fresh_layout_runtime();
    let widget = built(
        CheckboxProps::props()
            .label("Export hidden layers")
            .description("Layers turned off are kept")
            .build(),
    );
    telar::testing::lay_out(widget.layout_node(), 200.0, 100.0);
    let tree = ComponentList::new(widget);
    assert!(crate::test_support::find_text(
        &tree.commands(),
        "Layers turned off are kept"
    ));
    let heard = heard(&tree);
    assert_eq!(
        heard.description.as_deref(),
        Some("Layers turned off are kept")
    );
}

/// With its label hidden, the checkbox draws no description and is still described by it.
#[test]
fn a_hidden_label_leaves_the_description_heard_and_not_drawn() {
    crate::test_support::fresh_layout_runtime();
    let widget = built(
        CheckboxProps::props()
            .label("Select Logo")
            .label_hidden(true)
            .description("Hidden on export")
            .build(),
    );
    telar::testing::lay_out(widget.layout_node(), 200.0, 100.0);
    let tree = ComponentList::new(widget);
    assert!(!crate::test_support::find_text(
        &tree.commands(),
        "Hidden on export"
    ));
    assert_eq!(
        heard(&tree).description.as_deref(),
        Some("Hidden on export")
    );
}
