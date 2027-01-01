use std::cell::Cell;
use std::rc::Rc;

use telar::{
    AlignItems, AvailableSpace, Border, BorderRadius, Color, Component, ComponentList, ControlSize,
    Delivery, DrawCommand, Event, Handler, KeyPress, LayoutItem, LayoutStyle, PointerButton,
    PointerSource, Reactive, RectStyle, Tone, Variant, compute_layout,
    focus::Role,
    layout_signal, new_container,
    testing::{Scoped, scoped},
};

use crate::shared;
use crate::test_support::{Does, Done, docs, doing, followed};
use crate::{ButtonProps, ButtonTokens, button};

/// A ghost button in `ink` paints no surface, so its label is a word on the page like any other and takes the ink the page is written in, as a toolbar's buttons do in a region that declared its own color.
#[test]
fn an_ink_ghost_label_keeps_the_ink_of_the_region_around_it() {
    crate::test_support::fresh_layout_runtime();
    let btn = button(
        ButtonProps::props()
            .label("Undo")
            .variant(Variant::Ghost)
            .tone(Tone::Ink)
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(200.0).height(80.0),
        &[btn.layout_node()],
    )
    .unwrap();
    let declared = Color::rgba(0.9, 0.2, 0.1, 1.0);
    telar::declare(root, telar::Declared::default().with_color(declared));
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(80.0),
    )
    .unwrap();

    let tree = ComponentList::new(btn);
    let ink = tree
        .commands()
        .iter()
        .find_map(|c| match c {
            DrawCommand::Text { text, style, .. } if text.as_ref() == "Undo" => {
                Some(style.color.solid_color())
            }
            _ => None,
        })
        .expect("the button drew its label");
    assert_eq!(ink, declared);
}

#[test]
fn tap_fires_on_press() {
    let flag = Rc::new(Cell::new(false));
    let sink = flag.clone();
    crate::test_support::fresh_layout_runtime();
    let mut btn = button(
        ButtonProps::props()
            .label("OK")
            .tone(Tone::from(Color::rgba(0.2, 0.4, 0.9, 1.0)))
            .on_press(move |_| sink.set(true))
            .build(),
    )
    .unwrap();
    let node = btn.layout_node();
    let rect = layout_signal(node).unwrap();
    compute_layout(
        node,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(80.0),
    )
    .unwrap();

    let r = rect.get();
    let (cx, cy) = ((r.x + r.width / 2.0) as f64, (r.y + r.height / 2.0) as f64);
    btn.on_event(&Event::PointerPressed {
        x: cx,
        y: cy,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    });
    assert!(!flag.get(), "press alone must not fire on_press");
    btn.on_event(&Event::PointerReleased {
        x: cx,
        y: cy,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    });
    assert!(flag.get(), "a tap fires on_press");
}

/// A theme switch has to re-*space*, not only re-color.
///
/// Paint is a closure the renderer re-runs every frame, so a color token switches for free. A metric is a number handed to the layout tree once, when the node is made — so until [`telar::style_follows`] the button kept the padding of the theme it was built under, and only a rebuild caught it up.
#[test]
fn switching_theme_re_spaces_the_button() {
    use telar::relayout_if_dirty;
    use telar::{ThemeTokens, set_theme};

    #[derive(Clone)]
    struct Spaced(f32);
    impl ThemeTokens for Spaced {
        fn spacing(&self) -> f32 {
            self.0
        }
    }

    crate::test_support::fresh_layout_runtime();
    set_theme(Spaced(8.0));
    // Measured with an empty label, so the width is the padding alone: what a font system makes of the text is a different question from whether the box followed the theme.
    let btn = button(ButtonProps::props().label("").build()).unwrap();
    let node = btn.layout_node();
    let rect = layout_signal(node).unwrap();
    compute_layout(node, AvailableSpace::MaxContent, AvailableSpace::MaxContent).unwrap();
    assert_eq!(
        rect.get().width,
        2.0 * 8.0 * 1.5,
        "a button starts at the padding of the theme it was built under"
    );

    set_theme(Spaced(24.0));
    relayout_if_dirty();
    assert_eq!(
        rect.get().width,
        2.0 * 24.0 * 1.5,
        "and follows the theme it is switched to, without being rebuilt"
    );
}

/// A button's size moves the unit under its proportions rather than naming lengths of its own, so its padding carries through at every size.
#[test]
fn the_size_scales_the_padding_through_the_button_s_own_proportions() {
    use telar::{ThemeTokens, set_theme};

    #[derive(Clone)]
    struct Plain;
    impl ThemeTokens for Plain {
        fn spacing(&self) -> f32 {
            8.0
        }
    }

    let width_at = |size: ControlSize| {
        crate::test_support::fresh_layout_runtime();
        set_theme(Plain);
        let laid = scoped(|| {
            let btn = button(ButtonProps::props().label("").size(size).build()).unwrap();
            let rect = layout_signal(btn.layout_node()).unwrap();
            (btn, rect)
        });
        let (btn, rect) = &*laid;
        let node = btn.layout_node();
        compute_layout(node, AvailableSpace::MaxContent, AvailableSpace::MaxContent).unwrap();
        rect.get().width
    };
    let regular = width_at(ControlSize::Regular);
    for size in [ControlSize::Small, ControlSize::Large] {
        assert_eq!(width_at(size), regular * size.scale(), "{size:?}");
    }
}

/// A button is 24, 32 and 40 px tall from small to large, so the smallest is already the smallest pointer target.
#[test]
fn a_button_stands_at_its_size_s_height() {
    for (size, height) in [
        (ControlSize::Small, 24.0),
        (ControlSize::Regular, 32.0),
        (ControlSize::Large, 40.0),
    ] {
        crate::test_support::fresh_layout_runtime();
        let laid = scoped(|| {
            let btn = button(ButtonProps::props().label("Save").size(size).build()).unwrap();
            let rect = layout_signal(btn.layout_node()).unwrap();
            (btn, rect)
        });
        let (btn, rect) = &*laid;
        let node = btn.layout_node();
        compute_layout(node, AvailableSpace::MaxContent, AvailableSpace::MaxContent).unwrap();
        assert_eq!(rect.get().height, height, "{size:?}");
        assert!(height >= telar::MIN_TARGET);
    }
}

#[test]
fn a_button_under_a_provider_paints_with_that_theme() {
    use telar::Color;
    use telar::{ThemeTokens, set_theme};

    #[derive(Clone)]
    struct Palette {
        primary: Color,
        spacing: f32,
    }
    impl ThemeTokens for Palette {
        fn primary(&self) -> Color {
            self.primary
        }
        fn ink(&self) -> Color {
            Color::BLACK
        }
        fn spacing(&self) -> f32 {
            self.spacing
        }
    }
    let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
    let blue = Color::rgba(0.0, 0.0, 1.0, 1.0);

    crate::test_support::fresh_layout_runtime();
    set_theme(Palette {
        primary: blue,
        spacing: 8.0,
    });
    let themed = telar::provide_theme(
        Palette {
            primary: red,
            spacing: 16.0,
        },
        || button(ButtonProps::props().label("A").build()),
    )
    .unwrap();
    let themed_rect = layout_signal(themed.layout_node()).unwrap();
    let plain = button(ButtonProps::props().label("A").build()).unwrap();
    let plain_rect = layout_signal(plain.layout_node()).unwrap();
    let row = telar::Container::new(
        LayoutStyle::new().flex_row().align(AlignItems::START),
        vec![Box::new(themed), plain],
    )
    .unwrap();
    compute_layout(
        row.layout_node(),
        AvailableSpace::MaxContent,
        AvailableSpace::MaxContent,
    )
    .unwrap();

    let tree = ComponentList::new(row);
    let commands = tree.commands();
    let fills: Vec<Color> = commands
        .iter()
        .filter_map(|c| match c {
            DrawCommand::Rect { style, .. } => style
                .fill
                .as_ref()
                .map(|p| p.solid_color())
                .filter(|fill| fill.a > 0.0),
            _ => None,
        })
        .collect();
    assert_eq!(fills, vec![red, blue]);
    assert!(
        themed_rect.get().width > plain_rect.get().width,
        "the provider's spacing pads the button it covers"
    );
}

#[test]
fn a_ghost_button_is_washed_while_the_pointer_rests_on_it() {
    use telar::testing::{center, moved, route};

    crate::test_support::fresh_layout_runtime();
    let btn = button(
        ButtonProps::props()
            .label("Undo")
            .variant(Variant::Ghost)
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_row().width(200.0).height(80.0),
        &[btn.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(80.0),
    )
    .unwrap();
    telar::relayout_if_dirty();
    let mut tree = ComponentList::new(btn);
    let filled = |tree: &ComponentList| {
        tree.commands()
            .iter()
            .filter(|c| matches!(c, DrawCommand::Rect { style, .. } if style.fill.as_ref().is_some_and(|fill| fill.solid_color().a > 0.0)))
            .count()
    };
    assert_eq!(filled(&tree), 0);
    let (x, y) = center(crate::test_support::drawn(telar::focus::Role::Button)[0]);
    route(&mut tree, &moved(x, y));
    assert_eq!(filled(&tree), 1);
}

#[derive(Clone)]
struct Rounded {
    control: f32,
    buttons: Option<ButtonTokens>,
}

impl telar::ThemeTokens for Rounded {
    fn radius_control(&self) -> f32 {
        self.control
    }
    fn border_width_strong(&self) -> f32 {
        3.0
    }
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(buttons) = &self.buttons {
            extensions.insert(buttons.clone());
        }
    }
}

fn laid_out(props: ButtonProps) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    scoped(|| {
        let btn = button(props).unwrap();
        compute_layout(
            btn.layout_node(),
            AvailableSpace::MaxContent,
            AvailableSpace::MaxContent,
        )
        .unwrap();
        ComponentList::new(btn)
    })
}

/// The box the button paints, `None` where it paints none, as a ghost at rest does.
fn painted_box(tree: &ComponentList) -> Option<RectStyle> {
    tree.commands().iter().find_map(|c| match c {
        DrawCommand::Rect { style, .. } => Some(**style),
        _ => None,
    })
}

fn box_style(tree: &ComponentList) -> RectStyle {
    painted_box(tree).expect("the button paints its box")
}

#[test]
fn the_corner_is_the_theme_s_control_role_until_the_button_tokens_name_one() {
    telar::set_theme(Rounded {
        control: 7.0,
        buttons: None,
    });
    let tree = laid_out(ButtonProps::props().label("Save").build());
    assert_eq!(box_style(&tree).radius, BorderRadius::all(7.0));

    telar::set_theme(Rounded {
        control: 7.0,
        buttons: Some(ButtonTokens {
            radius: Some(2.0),
            ..ButtonTokens::default()
        }),
    });
    assert_eq!(
        box_style(&tree).radius,
        BorderRadius::all(2.0),
        "the theme's own button radius wins, and the paint follows the switch"
    );

    telar::set_theme(Rounded {
        control: 12.0,
        buttons: Some(ButtonTokens::default()),
    });
    assert_eq!(
        box_style(&tree).radius,
        BorderRadius::all(12.0),
        "tokens left unset keep following the role"
    );
}

#[test]
fn an_outline_is_framed_at_the_theme_s_strong_border_width() {
    telar::set_theme(Rounded {
        control: 4.0,
        buttons: None,
    });
    let red = Color::rgba(0.8, 0.1, 0.1, 1.0);
    let tree = laid_out(
        ButtonProps::props()
            .label("Cancel")
            .variant(Variant::Outline)
            .tone(Tone::from(red))
            .build(),
    );
    let style = box_style(&tree);
    assert_eq!(style.border, Some(Border::uniform(red, 3.0)));
    assert!(
        style.fill.is_none_or(|fill| fill.solid_color().a == 0.0),
        "an outline at rest is not filled"
    );
}

#[test]
fn a_soft_button_is_a_wash_of_its_color_at_the_theme_s_strength() {
    telar::set_theme(Rounded {
        control: 4.0,
        buttons: None,
    });
    let red = Color::rgba(0.8, 0.1, 0.1, 1.0);
    let tree = laid_out(
        ButtonProps::props()
            .label("Archive")
            .variant(Variant::Soft)
            .tone(Tone::from(red))
            .build(),
    );
    let wash = telar::use_theme_tokens().highlight_med();
    assert_eq!(
        box_style(&tree).fill.map(|p| p.solid_color()),
        Some(red.with_alpha(wash.a))
    );
}

/// `@class` and the `style` prop amend the finished paint, so they reach the hovered box as well as the resting one.
#[test]
fn a_style_amendment_reshapes_every_state() {
    use telar::testing::{center, moved, route};

    telar::set_theme(Rounded {
        control: 9.0,
        buttons: None,
    });
    let square = |s: RectStyle, _: telar::Rect| s.with_radius(BorderRadius::all(0.0));
    let mut tree = laid_out(
        ButtonProps::props()
            .label("Save")
            .variant(Variant::Ghost)
            .style(square)
            .build(),
    );
    assert_eq!(painted_box(&tree), None, "a ghost at rest paints no box");
    let (x, y) = center(crate::test_support::drawn(telar::focus::Role::Button)[0]);
    route(&mut tree, &moved(x, y));
    let hovered = box_style(&tree);
    assert!(hovered.fill.is_some(), "the hover wash is drawn");
    assert_eq!(
        hovered.radius,
        BorderRadius::all(0.0),
        "on the amended shape"
    );
}

fn label_height_in(width: f32) -> f32 {
    crate::test_support::fresh_layout_runtime();
    let tree = scoped(|| {
        let btn = button(ButtonProps::props().label("Get started now").build()).unwrap();
        compute_layout(
            btn.layout_node(),
            AvailableSpace::Definite(width),
            AvailableSpace::MaxContent,
        )
        .unwrap();
        ComponentList::new(btn)
    });
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { rect, .. } => Some(rect.height),
            _ => None,
        })
        .expect("the button draws its label")
}

/// A button names one action, so a narrow space makes it overflow or its neighbors move, never break its label over two lines that the box has no vertical padding to hold.
#[test]
fn a_label_wider_than_its_space_stays_on_one_line() {
    assert_eq!(label_height_in(40.0), label_height_in(400.0));
}

/// A button sized by its label stands it in the middle of its face: the padding before the first glyph's advance is the padding after the last, to within the half pixel layout rounds its edges to.
#[test]
fn a_hugging_button_pads_its_label_evenly_on_both_sides() {
    crate::test_support::fresh_layout_runtime();
    let btn = button(
        ButtonProps::props()
            .label("Settings")
            .variant(Variant::Ghost)
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_row().width(400.0).height(80.0),
        &[btn.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(80.0),
    )
    .unwrap();
    let tree = ComponentList::new(btn);
    let face = crate::test_support::drawn(telar::focus::Role::Button)[0];
    let (before, after) = crate::test_support::run_insets(&tree, "Settings", face);
    let pad = crate::shared::control_pad_x(telar::ControlSize::Regular);
    assert!((before - pad).abs() <= 0.5, "{before} {after}");
    assert!((after - pad).abs() <= 0.5, "{before} {after}");
}

fn press_and_release(tree: &mut ComponentList, rect: telar::Rect) {
    let (x, y) = (
        (rect.x + rect.width / 2.0) as f64,
        (rect.y + rect.height / 2.0) as f64,
    );
    for event in [
        Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        },
        Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
    ] {
        tree.on_event(&event);
    }
}

fn enter() -> Event {
    Event::KeyPressed(KeyPress::typed(telar::Key::Named(telar::NamedKey::Enter)))
}

fn exposed_button() -> telar::focus::Exposed {
    telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Button)
        .expect("the button is exposed as a button")
}

#[test]
fn enter_of_the_keypad_presses_a_button() {
    let fired = Rc::new(Cell::new(0));
    telar::focus::clear();
    let sink = fired.clone();
    let mut tree = laid_out(
        ButtonProps::props()
            .label("OK")
            .on_press(move |_| sink.set(sink.get() + 1))
            .build(),
    );
    telar::focus::focus_next();
    let enter = telar::Key::Named(telar::NamedKey::Enter);
    tree.on_event(&crate::test_support::on_the_keypad(enter));
    assert_eq!(fired.get(), 1);
}

/// A disabled button is announced as unavailable, is not a tab stop, and neither a tap nor Enter fires it; once enabled again it fires.
#[test]
fn a_disabled_button_is_announced_as_unavailable_and_does_not_fire() {
    let fired = Rc::new(Cell::new(0));
    let disabled = telar::signal(true);
    telar::focus::clear();
    let sink = fired.clone();
    let mut tree = laid_out(
        ButtonProps::props()
            .label("OK")
            .disabled(Reactive::of(move || disabled.get()))
            .on_press(move |_| sink.set(sink.get() + 1))
            .build(),
    );
    let rect = tree.commands().iter().find_map(|c| match c {
        DrawCommand::Rect { rect, .. } => Some(*rect),
        _ => None,
    });
    let rect = rect.expect("the button painted its box");

    assert!(!exposed_button().enabled);
    press_and_release(&mut tree, rect);
    telar::focus::focus_next();
    tree.on_event(&enter());
    assert_eq!(fired.get(), 0);

    disabled.set(false);
    let _ = tree.commands();
    assert!(exposed_button().enabled);
    press_and_release(&mut tree, rect);
    assert_eq!(fired.get(), 1);
}

#[test]
fn a_disabled_button_draws_its_label_muted() {
    let ink_of = |disabled: bool| {
        let tree = laid_out(
            ButtonProps::props()
                .label("OK")
                .variant(Variant::Outline)
                .disabled(disabled)
                .build(),
        );
        tree.commands()
            .iter()
            .find_map(|c| match c {
                DrawCommand::Text { style, .. } => Some(style.color.solid_color()),
                _ => None,
            })
            .expect("the button drew its label")
    };
    assert_ne!(ink_of(true), ink_of(false));
    assert_eq!(ink_of(true), shared::muted());
}

/// A loading button is announced busy, keeps its place in the tab order and its focus, takes no press from a tap or Enter, and its spinner says nothing of its own; once done it fires again.
#[test]
fn a_loading_button_is_announced_busy_and_does_not_fire() {
    let fired = Rc::new(Cell::new(0));
    let loading = telar::signal(true);
    telar::focus::clear();
    let sink = fired.clone();
    let mut tree = laid_out(
        ButtonProps::props()
            .label("Export")
            .loading(Reactive::of(move || loading.get()))
            .on_press(move |_| sink.set(sink.get() + 1))
            .build(),
    );
    telar::relayout_if_dirty();
    let rect = crate::test_support::drawn(Role::Button)[0];

    let exposed = exposed_button();
    assert!(exposed.busy);
    assert!(exposed.enabled);
    let read = telar::inspect::snapshot(&tree.commands());
    assert!(
        read.iter()
            .any(|node| node.role == Role::Button && node.name == "Export" && node.busy),
        "{read:?}"
    );
    assert!(
        read.iter().all(|node| node.role != Role::ProgressBar),
        "the spinner is the button's, not something a reader hears on its own: {read:?}"
    );
    press_and_release(&mut tree, rect);
    telar::focus::focus_next();
    assert!(telar::focus::is_focused(exposed.id));
    tree.on_event(&enter());
    assert_eq!(fired.get(), 0);

    loading.set(false);
    let _ = tree.commands();
    assert!(!exposed_button().busy);
    tree.on_event(&enter());
    assert_eq!(fired.get(), 1);
}

fn label_ink(tree: &ComponentList) -> Color {
    tree.commands()
        .iter()
        .find_map(|c| match c {
            DrawCommand::Text { style, .. } => Some(style.color.solid_color()),
            _ => None,
        })
        .expect("the button drew its label")
}

/// A solid button's label is the theme's `on_primary` wherever that reads on its fill at 4.5:1, even where the theme's ink would read a little better: the theme chose it for its filled controls.
#[test]
fn a_solid_label_is_the_theme_s_on_primary_wherever_it_reads() {
    #[derive(Clone)]
    struct Pale;
    impl telar::ThemeTokens for Pale {
        fn primary(&self) -> Color {
            Color::rgba(1.0, 1.0, 0.6, 1.0)
        }
        fn on_primary(&self) -> Color {
            Color::rgba(0.1, 0.1, 0.3, 1.0)
        }
        fn ink(&self) -> Color {
            Color::BLACK
        }
    }
    telar::set_theme(Pale);
    let tree = laid_out(ButtonProps::props().label("Export").build());
    assert_eq!(label_ink(&tree), telar::ThemeTokens::on_primary(&Pale));
}

/// What the call authors about the label's text lands over the color the button works out for it, as a class on the call does: `button @quiet`.
#[test]
fn a_color_the_call_authors_is_the_label_s() {
    use telar::{AuthoredText, Declared};
    let authored = Color::rgba(0.9, 0.2, 0.1, 1.0);
    crate::test_support::fresh_layout_runtime();
    let btn = button(ButtonProps::props().label("Export").build())
        .unwrap()
        .authored_text(move || Declared::default().with_color(authored));
    compute_layout(
        btn.layout_node(),
        AvailableSpace::MaxContent,
        AvailableSpace::MaxContent,
    )
    .unwrap();
    assert_eq!(label_ink(&ComponentList::new(btn)), authored);
}

/// Lays `item` out alone in the middle of a 200×80 window, with room around it for a pointer to land past its edges.
fn centered(item: impl FnOnce() -> Box<dyn LayoutItem>) -> Scoped<ComponentList> {
    scoped(|| {
        let root = telar::Container::new(
            LayoutStyle::row()
                .width(200.0)
                .height(80.0)
                .align(AlignItems::CENTER)
                .justify(telar::JustifyContent::CENTER),
            vec![item()],
        )
        .unwrap();
        compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(200.0),
            AvailableSpace::Definite(80.0),
        )
        .unwrap();
        let tree = ComponentList::new(telar::box_item(root));
        let _ = tree.commands();
        tree
    })
}

fn mounted(props: ButtonProps) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    centered(|| button(props).unwrap())
}

/// [`mounted`] in a box that binds `commands`.
fn mounted_running(commands: &'static [Does], props: ButtonProps) -> Scoped<ComponentList> {
    mounted_item(|| {
        doing(
            "page",
            commands,
            &Done::default(),
            vec![button(props).unwrap()],
        )
    })
}

fn drawn_texts(tree: &ComponentList) -> Vec<String> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

fn heard_button(tree: &ComponentList) -> telar::AccessNode {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button)
        .expect("the button is heard as a button")
}

/// What is drawn once the keyboard is on the button, the tooltip it raises included.
fn drawn_with_the_keyboard_on(tree: &ComponentList) -> Vec<String> {
    telar::focus::request(exposed_button().id);
    telar::relayout_if_dirty();
    drawn_texts(tree)
}

#[derive(Debug, PartialEq)]
enum Drawn {
    Path(std::sync::Arc<telar::PathData>),
    Glyph(String),
}

/// The paths and words `tree` draws, wherever it draws them.
fn drawn_marks(tree: &ComponentList) -> Vec<Drawn> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Path { data, .. } => Some(Drawn::Path(data.clone())),
            DrawCommand::Text { text, .. } => Some(Drawn::Glyph(text.to_string())),
            _ => None,
        })
        .collect()
}

/// Whether `tree` draws what the picture of `icon` draws alone.
fn draws_icon(tree: &ComponentList, icon: impl Into<telar::IconName>) -> bool {
    let alone = centered(|| {
        shared::icon_content(shared::IconContentProps::props().icon(icon).build()).unwrap()
    });
    let expected = drawn_marks(&alone);
    let drawn = drawn_marks(tree);
    !expected.is_empty() && expected.iter().all(|mark| drawn.contains(mark))
}

/// An icon stands in for the words: the button draws the icon and not its label, and is still heard by the label.
#[test]
fn an_icon_is_drawn_in_place_of_the_label_which_stays_the_name() {
    let tree = mounted(
        ButtonProps::props()
            .label("Search")
            .icon(telar::icon!("lucide:search"))
            .build(),
    );
    assert!(draws_icon(&tree, telar::icon!("lucide:search")));
    assert!(!draws_icon(&tree, telar::icon!("lucide:x")));
    assert!(!drawn_texts(&tree).contains(&"Search".to_string()));
    assert_eq!(heard_button(&tree).name, "Search");
}

/// `button icon:"lucide:x"` in a package that bakes icons hands the prop the artifact's triple, which the prop takes as it does an id.
#[test]
fn the_triple_a_baked_rsx_literal_becomes_draws_its_icon() {
    let tree = mounted(
        ButtonProps::props()
            .label("Remove")
            .icon(telar::__baked_id!(icon, "lucide:x", telar))
            .build(),
    );
    assert!(draws_icon(&tree, telar::icon!("lucide:x")));
}

/// A button drawn as an icon is a square as tall as a button of its size, the smallest pointer target at its least.
#[test]
fn a_button_drawn_as_an_icon_is_a_square_as_tall_as_its_size() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let _tree = mounted(
            ButtonProps::props()
                .label("Remove")
                .icon(telar::icon!("lucide:x"))
                .size(size)
                .build(),
        );
        let face = crate::test_support::drawn(Role::Button)[0];
        let side = shared::control_height(size);
        assert_eq!((face.width, face.height), (side, side), "{size:?}");
    }
}

const SEARCH: Does = Does("Search", "Mod+K");

/// The label of a button drawn as an icon is what its tooltip shows, beside its shortcut; a button drawn as words shows them already, so its tooltip is the shortcut alone, and without a shortcut it has none.
#[test]
fn the_tooltip_shows_what_the_button_does_not_draw() {
    let tree = mounted_running(
        &[SEARCH],
        ButtonProps::props()
            .command(SEARCH)
            .icon(telar::icon!("lucide:search"))
            .build(),
    );
    let drawn = drawn_with_the_keyboard_on(&tree);
    assert!(
        drawn.ends_with(&["Search".to_string(), "Ctrl".to_string(), "K".to_string()]),
        "{drawn:?}"
    );
    assert_eq!(heard_button(&tree).description, None);
    drop(tree);

    let tree = mounted_running(
        &[Does("Duplicate", "Mod+D")],
        ButtonProps::props()
            .command(Does("Duplicate", "Mod+D"))
            .build(),
    );
    assert_eq!(
        drawn_with_the_keyboard_on(&tree),
        ["Duplicate", "Ctrl", "D"]
    );
    drop(tree);

    let tree = mounted(ButtonProps::props().label("Duplicate").build());
    assert_eq!(drawn_with_the_keyboard_on(&tree), ["Duplicate"]);
}

/// The keys a button's tooltip shows run what the button does, and are told to a reader in the form it takes.
#[test]
fn the_keys_of_its_command_are_announced_by_the_button() {
    let tree = mounted(
        ButtonProps::props()
            .command(SEARCH)
            .icon(telar::icon!("lucide:search"))
            .build(),
    );
    assert_eq!(
        exposed_button().keyboard_shortcut.as_deref(),
        Some("Control+K")
    );
    drop(tree);

    let _tree = mounted(ButtonProps::props().label("Search").build());
    assert_eq!(exposed_button().keyboard_shortcut, None);
}

#[test]
fn the_keys_a_person_gives_its_command_are_the_ones_shown_and_announced() {
    let tree = mounted_running(
        &[SEARCH],
        ButtonProps::props()
            .command(SEARCH)
            .icon(telar::icon!("lucide:search"))
            .build(),
    );
    let search = telar::AnyCommand::from(SEARCH);
    telar::rebind_command(&search, vec![telar::keys!("Alt+J")]);
    let drawn = drawn_with_the_keyboard_on(&tree);
    assert!(
        drawn.ends_with(&["Search".to_string(), "Alt".to_string(), "J".to_string()]),
        "{drawn:?}"
    );
    assert_eq!(exposed_button().keyboard_shortcut.as_deref(), Some("Alt+J"));
    telar::rebind_command(&search, vec![]);
    assert!(!telar::testing::texts(&tree).contains(&"Alt".to_string()));
    assert_eq!(exposed_button().keyboard_shortcut, None);
}

/// A button handed no state says nothing about being pressed; one handed `selected` is a toggle button that a press flips and that reports the new state to `on_toggle`.
#[test]
fn selected_makes_a_toggle_button_that_a_press_flips() {
    let plain = mounted(ButtonProps::props().label("Snap to grid").build());
    assert_eq!(exposed_button().toggled, None);
    drop(plain);

    let snapping = telar::signal(false);
    let told = Rc::new(Cell::new(None));
    let sink = told.clone();
    let mut tree = mounted(
        ButtonProps::props()
            .label("Snap to grid")
            .icon(telar::icon!("lucide:star"))
            .selected(snapping)
            .on_toggle(move |on| sink.set(Some(on)))
            .build(),
    );
    assert_eq!(exposed_button().toggled, Some(telar::Toggled::Off));
    telar::focus::focus_next();
    tree.on_event(&enter());
    assert!(snapping.get());
    assert_eq!(told.get(), Some(true));
    assert_eq!(exposed_button().toggled, Some(telar::Toggled::On));
}

/// An `on_toggle` alone makes a toggle that keeps its own state, starting off.
#[test]
fn on_toggle_alone_makes_a_toggle_that_keeps_its_own_state() {
    let told = Rc::new(Cell::new(None));
    let sink = told.clone();
    let mut tree = mounted(
        ButtonProps::props()
            .label("Bold")
            .on_toggle(move |on| sink.set(Some(on)))
            .build(),
    );
    assert_eq!(exposed_button().toggled, Some(telar::Toggled::Off));
    telar::focus::focus_next();
    tree.on_event(&enter());
    assert_eq!(told.get(), Some(true));
    assert_eq!(exposed_button().toggled, Some(telar::Toggled::On));
}

#[test]
fn a_disabled_button_drawn_as_an_icon_draws_it_muted_and_an_enabled_one_in_the_ink_around_it() {
    for disabled in [false, true] {
        let tree = mounted(
            ButtonProps::props()
                .label("Search")
                .icon(telar::icon!("lucide:search"))
                .variant(Variant::Ghost)
                .tone(Tone::Ink)
                .disabled(disabled)
                .build(),
        );
        let inks = crate::test_support::icon_inks(&tree.commands());
        let muted = telar::Paint::Solid(shared::muted());
        assert!(!inks.is_empty(), "the icon is drawn");
        assert_eq!(
            inks.iter().all(|ink| *ink == muted),
            disabled,
            "disabled: {disabled}, inks: {inks:?}"
        );
    }
}

fn toggle_paint(variant: Variant, on: bool) -> (Color, Color) {
    let tree = laid_out(
        ButtonProps::props()
            .label("Run")
            .variant(variant)
            .tone(Tone::Ink)
            .selected(telar::signal(on))
            .build(),
    );
    let style = painted_box(&tree).unwrap_or_default();
    (
        style
            .fill
            .map_or(Color::TRANSPARENT, |paint| paint.solid_color()),
        style
            .border
            .map_or(Color::TRANSPARENT, |border| border.paint.solid_color()),
    )
}

/// A ghost toggle that is on is held in the theme's wash and one that is off is a plain ghost, while every other variant frames an off toggle in the neutral boundary.
#[test]
fn a_ghost_toggle_is_held_in_the_theme_s_wash_while_on_and_plain_while_off() {
    assert_eq!(
        toggle_paint(Variant::Ghost, true),
        (shared::held_wash(), Color::TRANSPARENT)
    );
    assert_eq!(
        toggle_paint(Variant::Ghost, false),
        (Color::TRANSPARENT, Color::TRANSPARENT)
    );
    for variant in [Variant::Solid, Variant::Soft, Variant::Outline] {
        assert_eq!(
            toggle_paint(variant, false).1,
            shared::control_border(),
            "{variant:?} off"
        );
    }
}

fn shown_from_the_root() {
    telar::backend::receive_location_history(vec![telar::Location::root()]);
}

fn heard_link(tree: &ComponentList) -> telar::AccessNode {
    telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role.link().is_some())
        .expect("the button is heard as a link")
}

fn exposed_link() -> telar::focus::Exposed {
    telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role.link().is_some())
        .expect("the button is exposed as a link")
}

/// A button handed `to` is a link a reader hears named by its label, drawn exactly as the same button handed none, which is a button.
#[test]
fn a_button_that_goes_somewhere_is_a_link_drawn_as_a_button() {
    let props = || {
        ButtonProps::props()
            .label("Read the docs")
            .variant(Variant::Soft)
    };
    let plain = mounted(props().build());
    assert_eq!(heard_button(&plain).name, "Read the docs");
    let plain_box = box_style(&plain);
    let plain_texts = drawn_texts(&plain);
    let plain_ink = label_ink(&plain);
    drop(plain);

    let link = mounted(props().to(docs()).build());
    let heard = heard_link(&link);
    assert_eq!(heard.name, "Read the docs");
    assert_eq!(heard.role, Role::Link(telar::Link::to(docs().into())));
    assert!(
        telar::focus::exposed()
            .iter()
            .all(|exposed| exposed.role != Role::Button),
        "it is no button to a reader"
    );
    assert_eq!(box_style(&link), plain_box);
    assert_eq!(drawn_texts(&link), plain_texts);
    assert_eq!(label_ink(&link), plain_ink);
}

fn marks_drawn(tree: &ComponentList) -> usize {
    tree.commands()
        .iter()
        .filter(|command| matches!(command, DrawCommand::Path { .. }))
        .count()
}

fn draws_a_mark(tree: &ComponentList) -> bool {
    marks_drawn(tree) > 0
}

/// A button that goes outside the application is heard and drawn as a link that does: named an external link, with an arrow after its words.
#[test]
fn a_button_that_leaves_the_application_is_named_an_external_link_and_draws_an_arrow() {
    let tree = mounted(
        ButtonProps::props()
            .label("View the source")
            .to(telar::external("https://example.com/telar"))
            .build(),
    );
    assert_eq!(heard_link(&tree).name, "View the source (external link)");
    assert!(draws_a_mark(&tree), "an arrow follows the words");
}

const SIZES: [ControlSize; 3] = [ControlSize::Small, ControlSize::Regular, ControlSize::Large];

/// The path the mark `shape` draws standing alone at `size`.
fn lone_mark(shape: crate::Mark, size: ControlSize) -> std::sync::Arc<telar::PathData> {
    let tree = mounted_item(move || {
        shared::mark(shared::MarkProps::props().name(shape).size(size).build()).unwrap()
    });
    drawn_paths(&tree).pop().expect("the mark is drawn")
}

fn mounted_item(item: impl FnOnce() -> Box<dyn LayoutItem>) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    centered(item)
}

fn drawn_paths(tree: &ComponentList) -> Vec<std::sync::Arc<telar::PathData>> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Path { data, .. } => Some(data.clone()),
            _ => None,
        })
        .collect()
}

/// The arrow after the words of a button that leaves the application is drawn at the button's size, as the words are.
#[test]
fn the_arrow_of_a_button_that_leaves_the_application_follows_its_size() {
    for size in SIZES {
        let alone = lone_mark(crate::Mark::External, size);
        let tree = mounted(
            ButtonProps::props()
                .label("View the source")
                .size(size)
                .to(telar::external("https://example.com/telar"))
                .build(),
        );
        assert_eq!(drawn_paths(&tree), [alone], "{size:?}");
    }
}

/// In a menu's trigger the mark a button draws to say it drops the menu is drawn at the button's size, as the words are.
#[test]
fn the_caret_of_a_button_in_a_menu_s_trigger_follows_its_size() {
    for size in SIZES {
        let alone = lone_mark(crate::Mark::ChevronDown, size);
        let tree = mounted_item(move || {
            crate::menu(
                crate::MenuProps::props()
                    .trigger(telar::Children::one(move || {
                        button(ButtonProps::props().label("Sort").size(size).build())
                    }))
                    .children(crate::test_support::menu_items(&["Name", "Date"]))
                    .build(),
            )
            .unwrap()
        });
        assert_eq!(drawn_paths(&tree), [alone], "{size:?}");
    }
}

#[test]
fn a_button_that_goes_to_a_route_is_named_by_its_label_and_draws_no_arrow() {
    let tree = mounted(
        ButtonProps::props()
            .label("Read the docs")
            .to(docs())
            .build(),
    );
    assert_eq!(heard_link(&tree).name, "Read the docs");
    assert!(!draws_a_mark(&tree));
}

/// Drawn as an icon the button stays a square with nothing after it, and its name still says where it goes.
#[test]
fn an_icon_button_that_leaves_the_application_is_named_an_external_link_and_draws_no_arrow() {
    let props = || ButtonProps::props().label("Source").icon("lucide:search");
    let plain = mounted(props().build());
    let plain_marks = marks_drawn(&plain);
    drop(plain);

    let tree = mounted(
        props()
            .to(telar::external("https://example.com/telar"))
            .build(),
    );
    assert_eq!(heard_link(&tree).name, "Source (external link)");
    assert_eq!(marks_drawn(&tree), plain_marks, "no arrow is added");
}

/// A press or Enter follows the button's link once its `on_press` has run, as a link's does.
#[test]
fn a_press_or_enter_runs_on_press_and_then_follows() {
    shown_from_the_root();
    let seen_before_following = Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = seen_before_following.clone();
    let mut tree = mounted(
        ButtonProps::props()
            .label("Docs")
            .to(docs())
            .on_press(move |_| sink.borrow_mut().push(followed()))
            .build(),
    );
    let rect = telar::visible_rect(exposed_link().node).expect("the button is drawn");
    press_and_release(&mut tree, rect);
    assert_eq!(followed(), 1, "a tap follows it");

    shown_from_the_root();
    telar::focus::focus_next();
    assert!(
        telar::focus::is_focused(exposed_link().id),
        "Tab reaches it"
    );
    tree.on_event(&enter());
    assert_eq!(followed(), 1, "and Enter follows it");
    assert_eq!(
        *seen_before_following.borrow(),
        [0, 0],
        "on_press runs before each follow"
    );
}

/// Space presses a button but does not follow a link, so a button that is one is left alone by it, on_press and all.
#[test]
fn space_does_not_follow_a_button_that_is_a_link() {
    shown_from_the_root();
    let pressed = Rc::new(Cell::new(0));
    let sink = pressed.clone();
    let mut tree = mounted(
        ButtonProps::props()
            .label("Docs")
            .to(docs())
            .on_press(move |_| sink.set(sink.get() + 1))
            .build(),
    );
    telar::focus::focus_next();
    tree.on_event(&telar::testing::named(telar::NamedKey::Space));
    assert_eq!(followed(), 0);
    assert_eq!(pressed.get(), 0);
}

/// A disabled button that is a link is announced unavailable and followed by neither a tap, Enter nor a reader.
#[test]
fn a_disabled_button_that_is_a_link_is_not_followed() {
    shown_from_the_root();
    let mut tree = mounted(
        ButtonProps::props()
            .label("Docs")
            .to(docs())
            .disabled(true)
            .build(),
    );
    let exposed = exposed_link();
    assert!(!exposed.enabled);
    let rect = telar::visible_rect(exposed.node).expect("the button is drawn");
    press_and_release(&mut tree, rect);
    telar::focus::focus_next();
    tree.on_event(&enter());
    assert!(!telar::focus::perform(
        exposed.id,
        telar::focus::AccessAction::Activate
    ));
    assert_eq!(followed(), 0);
}

/// A button drawn as an icon that goes somewhere is a link named by its label, which its tooltip still shows.
#[test]
fn a_button_drawn_as_an_icon_that_goes_somewhere_is_a_link_named_by_its_label() {
    let tree = mounted(
        ButtonProps::props()
            .label("Search the docs")
            .icon(telar::icon!("lucide:search"))
            .to(docs())
            .build(),
    );
    assert!(draws_icon(&tree, telar::icon!("lucide:search")));
    assert_eq!(heard_link(&tree).name, "Search the docs");
    telar::focus::request(exposed_link().id);
    telar::relayout_if_dirty();
    assert!(drawn_texts(&tree).contains(&"Search the docs".to_string()));
}

/// A soft wash alone reads faintly as on, so a soft toggle that is on is framed in its tone, as an outline one is; a soft button that toggles nothing keeps no frame.
#[test]
fn a_soft_toggle_that_is_on_is_framed_in_its_tone() {
    let (_, framed) = toggle_paint(Variant::Soft, true);
    assert_ne!(framed, Color::TRANSPARENT);
    assert_eq!(framed, toggle_paint(Variant::Outline, true).1);

    let plain = laid_out(
        ButtonProps::props()
            .label("Run")
            .variant(Variant::Soft)
            .tone(Tone::Ink)
            .build(),
    );
    let frame = painted_box(&plain)
        .unwrap_or_default()
        .border
        .map_or(Color::TRANSPARENT, |border| border.paint.solid_color());
    assert_eq!(frame, Color::TRANSPARENT);
}

/// A row taken away by a button inside it, with the keyboard, leaves the keyboard working on the rows that stay.
#[test]
fn a_row_its_own_button_takes_away_leaves_the_keyboard_to_the_rows_that_stay() {
    use telar::__markup::{MarkupCall, MarkupEach, markup};
    use telar::testing::{mount, named, route};
    use telar::{Children, NamedKey, focus, signal};

    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let layers = signal(vec!["Sky", "Sea"]);
    let build = move || {
        let rows: Children = markup(move |rows| {
            MarkupEach::each(
                rows,
                move || layers.get(),
                |layer: &&str| *layer,
                move |row, layer| {
                    let remove: Handler<fn(telar::Press)> = Handler::from(move |_| {
                        let name = layer.peek();
                        layers.update(|layers| layers.retain(|kept| *kept != name));
                        assert_eq!(layer.peek(), name, "the row's own state is still there");
                    });
                    let props = ButtonProps::props()
                        .label("Remove")
                        .on_press(move |press| remove.run(press))
                        .build();
                    MarkupCall::call(row, props, button)
                },
                0.0,
            )
        });
        telar::Container::new(LayoutStyle::new().flex_column(), rows.build().unwrap()).unwrap()
    };
    let mut tree = mount(build, 200, 100);

    focus::focus_next();
    route(&mut tree, &named(NamedKey::Enter));
    assert_eq!(layers.peek(), ["Sea"]);
    route(&mut tree, &named(NamedKey::ArrowDown));
    focus::focus_next();
    route(&mut tree, &named(NamedKey::Enter));
    assert!(layers.peek().is_empty());
}

#[test]
fn a_label_is_in_the_weight_of_the_text_around_it_until_the_button_tokens_name_one() {
    for (label_weight, drawn) in [
        (None, telar::Inherited::initial().text.font_weight),
        (Some(500), 500),
    ] {
        telar::set_theme(crate::test_support::TokensTheme {
            role: 0.0,
            tokens: Some(ButtonTokens {
                label_weight,
                ..ButtonTokens::default()
            }),
        });
        let tree = laid_out(ButtonProps::props().label("Save").build());
        let weight = tree.commands().iter().find_map(|command| match command {
            DrawCommand::Text { style, .. } => Some(style.font_weight),
            _ => None,
        });
        assert_eq!(weight, Some(drawn), "{label_weight:?}");
    }
}

/// A press runs the button's own work, then its command, and a state shown beside a command is the command's to change.
#[test]
fn a_press_runs_the_command_and_leaves_its_state_to_it() {
    let done = Done::default();
    let bold = telar::signal(false);
    let mut tree = mounted_item(|| {
        let own = Rc::clone(&done);
        let button = button(
            ButtonProps::props()
                .command(Does("Bold", "Mod+B"))
                .selected(bold)
                .on_press(move |_| own.borrow_mut().push("pressed".to_string()))
                .build(),
        );
        doing(
            "page",
            &[Does("Bold", "Mod+B")],
            &done,
            vec![button.unwrap()],
        )
    });
    assert_eq!(heard_button(&tree).name, "Bold");
    let at = heard_button(&tree).rect;
    press_and_release(&mut tree, at);
    assert_eq!(done.take(), ["pressed", "page: Bold"]);
    assert!(!bold.get());
}

/// A button whose command nothing binds is disabled, whatever its own `disabled` says.
#[test]
fn a_button_whose_command_is_bound_nowhere_is_disabled() {
    let _tree = mounted(ButtonProps::props().command(SEARCH).build());
    assert!(!exposed_button().enabled);
}
