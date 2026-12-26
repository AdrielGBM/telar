use std::cell::Cell;
use std::rc::Rc;

use telar::preview::a11y::Severity;
use telar::preview::{Play, PreviewContext, PreviewEntry, by_role, by_text};
use telar::{
    Accessible, AvailableSpace, BorderRadius, Color, ColorScheme, ComponentList, Delivery,
    DrawCommand, Event, Key, LayoutError, LayoutItem, LayoutStyle, NamedKey, Paint, PointerButton,
    PointerSource, Rect, RectStyle, Role, Toggled, compute_layout, layout_signal, new_container,
    testing::{Scoped, scoped},
};

use crate::shared;
use crate::test_support::{drawn_at, find_text, first_painted, fresh_layout_runtime};
use crate::{TagProps, TagTokens, tag};
use telar::testing::{center, moved, press};
use telar::{ControlSize, Tone, Variant};

const TONES: [Tone; 6] = [
    Tone::Accent,
    Tone::Neutral,
    Tone::Info,
    Tone::Success,
    Tone::Warning,
    Tone::Danger,
];
const VARIANTS: [Variant; 4] = [
    Variant::Solid,
    Variant::Soft,
    Variant::Outline,
    Variant::Ghost,
];

fn mounted(props: TagProps) -> (Scoped<ComponentList>, Rect) {
    fresh_layout_runtime();
    let mut rect = None;
    let tree = scoped(|| {
        let tag = tag(props).unwrap();
        let tracked = layout_signal(tag.layout_node()).unwrap();
        compute_layout(
            tag.layout_node(),
            AvailableSpace::MaxContent,
            AvailableSpace::MaxContent,
        )
        .unwrap();
        rect = Some(tracked.get());
        ComponentList::new(tag)
    });
    (tree, rect.expect("the tag is laid out as it is built"))
}

fn in_a_row(item: impl FnOnce() -> Box<dyn LayoutItem>) -> Scoped<ComponentList> {
    scoped(|| {
        let item = item();
        in_a_row_node(item.layout_node());
        ComponentList::new(item)
    })
}

fn label_rect(tree: &ComponentList, label: &str) -> Rect {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { text, rect, .. } if text.as_ref() == label => Some(*rect),
            _ => None,
        })
        .expect("the tag draws its label")
}

fn ink(tree: &ComponentList) -> Color {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Text { style, .. } => Some(style.color.solid_color()),
            _ => None,
        })
        .expect("the tag draws its label")
}

fn drawn_rect(tree: &ComponentList) -> Rect {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { rect, .. } => Some(*rect),
            _ => None,
        })
        .expect("the tag paints a box")
}

fn solid(paint: Option<Paint>) -> Color {
    paint.map_or(Color::TRANSPARENT, |paint| paint.solid_color())
}

fn frame(style: &RectStyle) -> Color {
    solid(style.border.map(|border| border.paint))
}

/// The fill the tag laid out at `rect` shows there, clear where it paints no box at all.
fn shown_fill(tree: &ComponentList, rect: Rect) -> Color {
    solid(drawn_at(tree, rect).and_then(|style| style.fill))
}

/// The contrast the label has over the fill of the tag laid out at `rect`, laid on the surface.
fn contrast(tree: &ComponentList, rect: Rect) -> f32 {
    ink(tree).contrast_ratio(shown_fill(tree, rect).over(shared::surface()))
}

fn in_scheme(scheme: ColorScheme) {
    let name = match scheme {
        ColorScheme::Dark => "tag-dark",
        _ => "tag-light",
    };
    let id = telar::register_mode(name, || {});
    telar::set_mode_scheme(&id, scheme);
    telar::set_mode(&id);
}

fn played(build: fn(&PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError>) -> Play {
    fresh_layout_runtime();
    let entry = PreviewEntry::new("test--tag--behavior", "tag", "behavior", build)
        .locale(const { &telar::locale_tag!("en") });
    Play::mount(&entry).unwrap_or_else(|error| panic!("the tag mounts: {error}"))
}

fn buttons(play: &Play) -> Vec<(String, Option<Toggled>)> {
    play.snapshot()
        .into_iter()
        .filter(|node| node.role == Role::Button)
        .map(|node| (node.name, node.toggled))
        .collect()
}

/// A control a caller brings to the tag's `action` slot: a button named `name`, a full pointer target, that runs `run`.
fn acting(name: &'static str, run: impl Into<telar::Handler>) -> telar::Children {
    let run = run.into();
    telar::Children::one(move || {
        let button = telar::StyledContainer::new(
            LayoutStyle::new()
                .width(shared::MIN_TARGET)
                .height(shared::MIN_TARGET),
            |_| RectStyle::default(),
            vec![],
        )?
        .stop(Role::Button)
        .on_press(move |_| run.run())
        .a11y_label(move || name);
        Ok(telar::box_item(button))
    })
}

fn static_tag(_: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    tag(TagProps::props().label("Saved").tone(Tone::Success).build())
}

fn with_an_action(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let actions = ctx.actions();
    tag(TagProps::props()
        .label("Logo")
        .action(acting("Remove Logo", move || {
            actions.log("remove", Vec::new())
        }))
        .build())
}

fn bound(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    tag(TagProps::props()
        .label("Images")
        .selected(ctx.signal("on", false))
        .build())
}

fn uncontrolled(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let actions = ctx.actions();
    tag(TagProps::props()
        .label("Images")
        .on_toggle(move |on| actions.log("on_toggle", vec![on.to_string()]))
        .build())
}

fn bound_and_told(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let actions = ctx.actions();
    tag(TagProps::props()
        .label("Images")
        .selected(ctx.signal("on", false))
        .on_toggle(move |on| actions.log("on_toggle", vec![on.to_string()]))
        .build())
}

fn filter_with_an_action(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let on = ctx.signal("on", true);
    let actions = ctx.actions();
    tag(TagProps::props()
        .label("Images")
        .selected(on)
        .action(acting("Remove Images", move || {
            actions.log("remove", Vec::new())
        }))
        .build())
}

#[test]
fn a_tag_draws_its_label() {
    fresh_layout_runtime();
    let tree = in_a_row(|| tag(TagProps::props().label("Saved").build()).unwrap());
    assert!(
        find_text(&tree.commands(), "Saved"),
        "a tag draws its label"
    );
}

#[test]
fn an_empty_label_builds_without_panic() {
    fresh_layout_runtime();
    let tree = in_a_row(|| tag(TagProps::props().label("").build()).unwrap());
    let _ = tree.commands();
}

#[test]
fn the_corner_is_the_item_role_until_the_tag_tokens_name_one() {
    crate::test_support::assert_corner_follows_the_role_until_the_tokens_name_one(
        || mounted(TagProps::props().label("Beta").build()).0,
        |tree| first_painted(tree).radius,
        |tree, role| BorderRadius::all(role.min(drawn_rect(tree).height / 2.0)),
        |radius| TagTokens {
            radius: Some(radius),
            ..TagTokens::default()
        },
    );
}

#[test]
fn a_style_amendment_reshapes_the_tag() {
    let flat = |s: RectStyle, _: telar::Rect| s.with_radius(BorderRadius::all(0.0));
    let (tree, _) = mounted(TagProps::props().label("Beta").style(flat).build());
    let painted = first_painted(&tree);
    assert_eq!(painted.radius, BorderRadius::all(0.0));
    assert!(painted.fill.is_some(), "the fill is kept");
    assert!(painted.border.is_some(), "the frame is kept");
}

const SIZES: [ControlSize; 3] = [ControlSize::Small, ControlSize::Regular, ControlSize::Large];

/// Every length follows the size the tag is written at: the padding either side of its label, and the label's share of the text around it.
#[test]
fn the_padding_and_the_label_follow_the_size() {
    for size in SIZES {
        let (tree, rect) = mounted(TagProps::props().label("Beta").size(size).build());
        let padding = rect.width - label_rect(&tree, "Beta").width;
        let expected = 2.0 * shared::gap_md(size);
        assert!(
            (padding - expected).abs() <= 0.5,
            "{size:?} padded by {padding}, not {expected}, within the half pixel layout rounds the box by"
        );
        let font_size = tree
            .commands()
            .iter()
            .find_map(|command| match command {
                DrawCommand::Text { style, .. } => Some(style.font_size),
                _ => None,
            })
            .expect("the tag draws its label");
        let expected =
            telar::Inherited::initial().text.font_size * size.text_scale() * shared::CAPTION_RATIO;
        assert!(
            (font_size - expected).abs() < 0.01,
            "{size:?} draws its label at {font_size}, not {expected}"
        );
    }
}

/// A tag stands 20, 24 and 28 px tall from small to large, and a filter never below the smallest pointer target.
#[test]
fn a_tag_stands_at_its_size_s_height_and_a_filter_at_the_smallest_target_at_least() {
    for (size, plain, filter) in [
        (ControlSize::Small, 20.0, 24.0),
        (ControlSize::Regular, 24.0, 24.0),
        (ControlSize::Large, 28.0, 28.0),
    ] {
        let (_, rect) = mounted(TagProps::props().label("Beta").size(size).build());
        assert_eq!(rect.height, plain, "a static {size:?} tag");
        let (_, rect) = mounted(
            TagProps::props()
                .label("Beta")
                .size(size)
                .selected(telar::signal(false))
                .build(),
        );
        assert_eq!(rect.height, filter, "a {size:?} filter");
    }
}

/// A padding the theme names is a length at the regular size, scaled to the tag's own.
#[test]
fn a_named_padding_scales_with_the_size() {
    let tokens = TagTokens {
        pad_x: Some(10.0),
        ..TagTokens::default()
    };
    assert_eq!(tokens.pad_x(ControlSize::Regular), 10.0);
    assert_eq!(tokens.pad_x(ControlSize::Large), 12.5);
}

fn small_remove(name: &'static str, run: telar::Handler<fn(telar::Press)>) -> telar::Children {
    telar::Children::one(move || {
        crate::button(
            crate::test_support::ghost_ink_button()
                .icon("lucide:x")
                .label(name)
                .size(ControlSize::Small)
                .maybe_on_press(Some(run))
                .build(),
        )
    })
}

/// A small button drawn as an icon is as tall as a regular tag and as a small one round an action, so removing a tag never makes it taller than a filter of its size.
#[test]
fn a_small_button_drawn_as_an_icon_in_the_action_keeps_the_tag_at_its_own_height() {
    for (size, height) in [
        (ControlSize::Small, 24.0),
        (ControlSize::Regular, 24.0),
        (ControlSize::Large, 28.0),
    ] {
        let (_, removable) = mounted(
            TagProps::props()
                .label("Logo")
                .size(size)
                .action(small_remove("Remove Logo", telar::Handler::from(|_| {})))
                .build(),
        );
        assert_eq!(
            removable.height, height,
            "a {size:?} tag round a small action"
        );
    }
}

/// A filter's toggle and the small action beside it are each a whole pointer target at every size, however short the label, and side by side rather than over each other.
#[test]
fn a_filter_and_its_small_action_are_each_a_full_target_side_by_side_at_every_size() {
    for size in SIZES {
        fresh_layout_runtime();
        telar::focus::clear();
        let _tree = in_a_row(|| {
            tag(TagProps::props()
                .label("3")
                .size(size)
                .selected(telar::signal(true))
                .action(small_remove("Remove 3", telar::Handler::from(|_| {})))
                .build())
            .unwrap()
        });
        let [toggle, remove] = crate::test_support::drawn(Role::Button)[..] else {
            panic!("a {size:?} filter with an action shows two buttons");
        };
        for (part, rect) in [("toggle", toggle), ("action", remove)] {
            assert!(
                rect.width >= shared::MIN_TARGET && rect.height >= shared::MIN_TARGET,
                "the {size:?} {part} is {rect:?}"
            );
        }
        assert!(
            toggle.x + toggle.width <= remove.x + 0.5,
            "the {size:?} toggle {toggle:?} runs into the action {remove:?}"
        );
    }
}

/// The outline's frame is drawn inside the box, so swapping one variant for another never moves what is beside it.
#[test]
fn every_variant_is_the_same_size() {
    let sizes: Vec<Rect> = VARIANTS
        .into_iter()
        .map(|variant| mounted(TagProps::props().label("Beta").variant(variant).build()).1)
        .collect();
    assert!(
        sizes
            .iter()
            .all(|r| (r.width, r.height) == (sizes[0].width, sizes[0].height)),
        "{sizes:?}"
    );
}

#[test]
fn tapping_the_action_runs_it() {
    fresh_layout_runtime();
    let removed = Rc::new(Cell::new(false));
    let sink = removed.clone();
    let mut tag = tag(TagProps::props()
        .label("Logo")
        .action(acting("Remove Logo", move || sink.set(true)))
        .build())
    .unwrap();
    let rect = layout_signal(tag.layout_node()).unwrap();
    in_a_row_node(tag.layout_node());
    let r = rect.get();
    let (x, y) = (
        (r.x + r.width - shared::MIN_TARGET / 2.0) as f64,
        (r.y + r.height / 2.0) as f64,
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
        tag.on_event(&event);
    }
    assert!(removed.get(), "a tap at the tag's end reaches its action");
}

fn in_a_row_node(node: telar::NodeId) {
    let root = new_container(
        LayoutStyle::new().flex_row().width(200.0).height(60.0),
        &[node],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(60.0),
    )
    .unwrap();
}

#[test]
fn a_tag_with_none_of_the_behaviors_is_text_and_no_tab_stop() {
    let mut play = played(static_tag);
    assert!(play.find(&by_text("Saved")).is_ok(), "the label is read");
    assert_eq!(buttons(&play), [], "nothing to operate");
    assert!(
        play.tab().is_err(),
        "Tab finds no stop in the canvas and leaves it"
    );
    assert!(play.snapshot().iter().all(|node| !node.focused));
}

#[test]
fn selected_alone_makes_a_filter_bound_to_it() {
    let mut play = played(bound);
    let images = || by_role(Role::Button).named("Images");
    assert_eq!(buttons(&play), [("Images".to_string(), Some(Toggled::Off))]);
    play.click(images()).unwrap();
    play.expect_toggled(images(), true).unwrap();
    assert!(play_signal(&play), "the press flips the bound state");
    play.expect_focused(images()).unwrap();
    play.press(Key::Named(NamedKey::Space)).unwrap();
    play.expect_toggled(images(), false).unwrap();
    assert!(!play_signal(&play));
    play.press(Key::Named(NamedKey::Enter)).unwrap();
    play.expect_toggled(images(), true).unwrap();
    assert!(play_signal(&play));
}

#[test]
fn on_toggle_alone_makes_a_filter_that_keeps_its_own_state() {
    let mut play = played(uncontrolled);
    let images = || by_role(Role::Button).named("Images");
    assert_eq!(buttons(&play), [("Images".to_string(), Some(Toggled::Off))]);
    play.click(images()).unwrap();
    play.expect_toggled(images(), true).unwrap();
    play.expect_focused(images()).unwrap();
    play.press(Key::Named(NamedKey::Space)).unwrap();
    play.expect_toggled(images(), false).unwrap();
    play.press(Key::Named(NamedKey::Enter)).unwrap();
    play.expect_toggled(images(), true).unwrap();
    let told: Vec<String> = play
        .actions()
        .calls()
        .into_iter()
        .map(|call| call.args.join(""))
        .collect();
    assert_eq!(
        told,
        ["true", "false", "true"],
        "each press tells the new state"
    );
}

#[test]
fn selected_with_on_toggle_flips_the_bound_state_and_tells_it() {
    let mut play = played(bound_and_told);
    play.click(by_role(Role::Button).named("Images")).unwrap();
    assert!(play_signal(&play));
    assert_eq!(play.actions().last().expect("told").args, ["true"]);
}

fn play_signal(play: &Play) -> bool {
    play.ctx().signal("on", false).get()
}

/// A button inside a button is one no reader can make sense of, so the action sits beside the toggle, a Tab stop of its own.
#[test]
fn a_filter_with_an_action_is_a_toggle_with_the_action_beside_it() {
    let mut play = played(filter_with_an_action);
    assert_eq!(
        buttons(&play),
        [
            ("Images".to_string(), Some(Toggled::On)),
            ("Remove Images".to_string(), None),
        ]
    );
    play.tab().unwrap();
    play.expect_focused(by_role(Role::Button).named("Images"))
        .unwrap();
    play.tab().unwrap();
    play.expect_focused(by_role(Role::Button).named("Remove Images"))
        .unwrap();
    play.press(Key::Named(NamedKey::Space)).unwrap();
    play.expect_action("remove", 1).unwrap();
    play.expect_toggled(by_role(Role::Button).named("Images"), true)
        .unwrap();
}

#[test]
fn an_unselected_filter_is_drawn_neutral_and_a_selected_one_in_its_tone() {
    let drawn = |on: bool| {
        let (tree, _) = mounted(
            TagProps::props()
                .label("Images")
                .tone(Tone::Success)
                .variant(Variant::Solid)
                .selected(telar::signal(on))
                .build(),
        );
        first_painted(&tree)
    };
    let off = drawn(false);
    assert_eq!(solid(off.fill).a, 0.0, "no fill while off");
    assert_eq!(
        frame(&off),
        shared::control_border(),
        "the theme's control boundary while off"
    );
    let on = drawn(true);
    assert_eq!(solid(on.fill), telar::use_theme_tokens().success());
}

#[test]
fn a_color_is_a_tone_of_its_own() {
    let violet = Color::rgba(0.4, 0.2, 0.7, 1.0);
    let (tree, rect) = mounted(
        TagProps::props()
            .label("Beta")
            .tone(Tone::from(violet))
            .variant(Variant::Solid)
            .build(),
    );
    assert_eq!(solid(first_painted(&tree).fill), violet);
    assert!(contrast(&tree, rect) >= 4.5);
}

/// A color worked out from state, as `tone:$theme.brand` is, re-colors the tag when that state changes.
#[test]
fn a_color_read_from_state_is_followed() {
    let violet = Color::rgba(0.4, 0.2, 0.7, 1.0);
    let teal = Color::rgba(0.1, 0.5, 0.5, 1.0);
    let brand = telar::signal(violet);
    let (tree, _) = mounted(
        TagProps::props()
            .label("Beta")
            .__follow_tone(move || brand.get())
            .variant(Variant::Solid)
            .build(),
    );
    assert_eq!(solid(first_painted(&tree).fill), violet);
    brand.set(teal);
    assert_eq!(solid(first_painted(&tree).fill), teal);
}

/// A tone written as a reading of its own, `tone:(Reactive::follow(move || …))`, is drawn at each change and leaves nothing behind.
#[test]
fn a_tone_followed_in_the_call_is_drawn_at_each_change_and_piles_nothing_up() {
    let color = |load: u8| Color::rgba(f32::from(load) / 100.0, 0.2, 0.7, 1.0);
    let load = telar::signal(0u8);
    let (tree, _) = mounted(
        TagProps::props()
            .label("Load")
            .__follow_tone(move || telar::Reactive::<Tone>::follow(move || color(load.get())))
            .variant(Variant::Solid)
            .build(),
    );
    let held: [_; 3] = crate::test_support::held_each_round(|| {
        for step in 0..50 {
            load.set(step);
            assert_eq!(solid(first_painted(&tree).fill), color(step));
        }
    });
    assert_eq!(held, [held[0]; 3]);
}

/// A caller's color is worked out as a named tone is, in every variant and every state of a filter.
#[test]
fn a_color_tone_derives_every_state_and_a_legible_ink() {
    let pale = Color::rgb(0.98, 0.85, 0.3);
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        for variant in VARIANTS {
            for (does, props) in behaviors(Tone::from(pale), variant) {
                in_scheme(scheme);
                let (ink, grounds) = ink_and_grounds(props);
                for ground in grounds {
                    let contrast = ink.contrast_ratio(ground);
                    assert!(
                        contrast >= 4.5,
                        "{scheme:?} {variant:?} {does}: {contrast:.2}"
                    );
                }
            }
            let [rest, hovered, pressed] = part_paint(
                TagProps::props()
                    .label("Tag")
                    .tone(Tone::from(pale))
                    .variant(variant)
                    .selected(telar::signal(true))
                    .build(),
            );
            assert!(
                rest != hovered && hovered != pressed,
                "{variant:?} answers the pointer"
            );
        }
    }
}

/// `transparent` is a color like any other, not a way of saying "unset": nothing is painted, and the label still reads on what shows through.
#[test]
fn a_transparent_tone_paints_nothing_and_keeps_its_label_legible() {
    for variant in VARIANTS {
        let (tree, rect) = mounted(
            TagProps::props()
                .label("Beta")
                .variant(variant)
                .tone(Tone::from(Color::TRANSPARENT))
                .build(),
        );
        assert_eq!(
            drawn_at(&tree, rect),
            None,
            "{variant:?} neither fills nor frames, so draws no box"
        );
        let contrast = contrast(&tree, rect);
        assert!(contrast >= 4.5, "{variant:?}: {contrast}");
    }
}

#[test]
fn every_tone_and_variant_reads_at_4_5_to_1_in_light_and_dark_in_every_state() {
    let mut failures = Vec::new();
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        for tone in TONES {
            for variant in VARIANTS {
                for (does, props) in behaviors(tone, variant) {
                    in_scheme(scheme);
                    let (ink, grounds) = ink_and_grounds(props);
                    for (state, ground) in ["rest", "hovered", "pressed"].iter().zip(grounds) {
                        let contrast = ink.contrast_ratio(ground);
                        if contrast < 4.5 {
                            failures.push(format!(
                                "{scheme:?} {tone:?} {variant:?} {does} {state}: {contrast:.2}"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A tag of `tone` and `variant` as each behavior makes it: static, a filter on and off, one with an action.
fn behaviors(tone: Tone, variant: Variant) -> Vec<(&'static str, TagProps)> {
    let tag = || TagProps::props().label("Tag").tone(tone).variant(variant);
    vec![
        ("static", tag().build()),
        ("filter on", tag().selected(telar::signal(true)).build()),
        ("filter off", tag().selected(telar::signal(false)).build()),
        ("with an action", tag().action(acting("Act", || {})).build()),
    ]
}

/// The label's ink, and what it sits on over the surface: at rest, then, where the tag has a part the pointer operates, under the pointer on that part and pressed on it.
fn ink_and_grounds(props: TagProps) -> (Color, Vec<Color>) {
    fresh_layout_runtime();
    let mut laid = scoped(|| {
        let item = tag(props).unwrap();
        let rect = layout_signal(item.layout_node()).unwrap();
        in_a_row_node(item.layout_node());
        (ComponentList::new(item), rect)
    });
    let (tree, rect) = &mut *laid;
    let rest = shown_fill(tree, rect.get()).over(shared::surface());
    let ink = ink(tree);
    let mut grounds = vec![rest];
    if let Some(part) = crate::test_support::drawn(Role::Button).first().copied() {
        let (x, y) = center(part);
        tree.on_event(&moved(x, y));
        grounds.push(shown_fill(tree, part).over(rest));
        tree.on_event(&press(x, y));
        grounds.push(shown_fill(tree, part).over(rest));
    }
    (ink, grounds)
}

fn part_paint(props: TagProps) -> [Option<Paint>; 3] {
    fresh_layout_runtime();
    let mut tree = in_a_row(|| tag(props).unwrap());
    let part = crate::test_support::drawn(Role::Button)[0];
    let (x, y) = center(part);
    let fill = |tree: &ComponentList| drawn_at(tree, part).and_then(|style| style.fill);
    let rest = fill(&tree);
    tree.on_event(&moved(x, y));
    let hovered = fill(&tree);
    tree.on_event(&press(x, y));
    [rest, hovered, fill(&tree)]
}

#[test]
fn a_filter_answers_the_pointer_in_every_variant() {
    for variant in VARIANTS {
        for (does, props) in behaviors(Tone::Accent, variant).into_iter().skip(1).take(2) {
            let [rest, hovered, pressed] = part_paint(props);
            assert_ne!(rest, hovered, "{variant:?} {does}: a hover shows");
            assert_ne!(hovered, pressed, "{variant:?} {does}: a press shows");
        }
    }
}

#[test]
fn a_static_tag_never_reacts_to_the_pointer() {
    for variant in VARIANTS {
        fresh_layout_runtime();
        let mut laid = scoped(|| {
            let item = tag(TagProps::props().label("Beta").variant(variant).build()).unwrap();
            let rect = layout_signal(item.layout_node()).unwrap();
            in_a_row_node(item.layout_node());
            (ComponentList::new(item), rect)
        });
        let (tree, rect) = &mut *laid;
        let at_rest = format!("{:?}", tree.commands());
        let (x, y) = center(rect.get());
        tree.on_event(&moved(x, y));
        assert_eq!(
            format!("{:?}", tree.commands()),
            at_rest,
            "{variant:?} hovered"
        );
        tree.on_event(&press(x, y));
        assert_eq!(
            format!("{:?}", tree.commands()),
            at_rest,
            "{variant:?} pressed"
        );
    }
}

fn word(text: &'static str) -> telar::Children {
    telar::Children::one(move || {
        Ok(telar::box_item(telar::Text::declaring(
            move || text.to_string(),
            LayoutStyle::new(),
            |t| t,
        )?))
    })
}

fn placed_text(tree: &ComponentList, text: &str) -> Rect {
    let mut found = None;
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let DrawCommand::Text {
            text: drawn, rect, ..
        } = command
            && drawn.as_ref() == text
        {
            found = Some(telar::backend::transform_clip_rect(matrix, *rect));
        }
    });
    found.expect("the text is drawn")
}

fn text_x(tree: &ComponentList, text: &str) -> f32 {
    placed_text(tree, text).x
}

#[test]
fn leading_and_trailing_sit_before_and_after_the_label_and_before_the_action() {
    for filter in [false, true] {
        fresh_layout_runtime();
        let props = TagProps::props()
            .label("Logo")
            .leading(word("L"))
            .trailing(word("T"))
            .action(acting("Remove Logo", || {}));
        let props = match filter {
            true => props.selected(telar::signal(true)),
            false => props,
        };
        let tree = in_a_row(|| tag(props.build()).unwrap());
        let (leading, label, trailing) = (
            text_x(&tree, "L"),
            text_x(&tree, "Logo"),
            text_x(&tree, "T"),
        );
        assert!(
            leading < label && label < trailing,
            "{leading} {label} {trailing}"
        );
        let parts = crate::test_support::drawn(Role::Button);
        let remove = parts.last().expect("the action");
        let trailing_end = placed_text(&tree, "T").x + placed_text(&tree, "T").width;
        assert!(trailing_end <= remove.x, "{remove:?}");
        if filter {
            let body = parts[0];
            assert!(
                body.x <= leading && trailing < body.x + body.width,
                "the slots are inside the toggle: {body:?}"
            );
        }
    }
}

#[test]
fn a_spinner_leading_a_tag_turns() {
    fresh_layout_runtime();
    let item = tag(TagProps::props()
        .label("Exporting")
        .leading(telar::Children::one(|| {
            crate::spinner(
                crate::SpinnerProps::props()
                    .label("Exporting")
                    .label_hidden(true)
                    .build(),
            )
        }))
        .build())
    .unwrap();
    in_a_row_node(item.layout_node());
    let tree = ComponentList::new(item);
    telar::motion::tick();
    let before = format!("{:?}", tree.commands());
    telar::testing::advance_clock(std::time::Duration::from_millis(225));
    telar::motion::tick();
    assert_ne!(
        format!("{:?}", tree.commands()),
        before,
        "the spinner moved"
    );
}

#[test]
fn solid_is_the_default_variant_and_accent_the_default_tone() {
    let props = TagProps::props().label("Saved").build();
    assert_eq!(
        (props.variant, props.tone.get()),
        (Variant::Solid, Tone::Accent)
    );
}

/// The tag places the caller's control whole: as large a pointer target as it brings, beside a toggle as well.
#[test]
fn the_action_keeps_its_full_pointer_target() {
    for build in [with_an_action, filter_with_an_action] {
        let play = played(build);
        let findings: Vec<String> = play
            .check_a11y()
            .at_least(Severity::Warning)
            .map(ToString::to_string)
            .collect();
        assert!(findings.is_empty(), "{findings:?}");
        let remove = play
            .snapshot()
            .into_iter()
            .find(|node| node.name.starts_with("Remove"))
            .expect("the action");
        assert!(
            remove.rect.width >= shared::MIN_TARGET && remove.rect.height >= shared::MIN_TARGET,
            "{:?}",
            remove.rect
        );
    }
}

/// The action sits beside the toggle, not over it, so a press at the end of the toggle's label is the toggle's at every size.
#[test]
fn a_press_at_the_toggle_s_label_edge_toggles_and_does_not_reach_the_action() {
    for size in SIZES {
        fresh_layout_runtime();
        telar::focus::clear();
        let on = telar::signal(false);
        let removed = Rc::new(Cell::new(0));
        let sink = removed.clone();
        let mut tag = scoped(|| {
            let tag = tag(TagProps::props()
                .label("Images")
                .size(size)
                .selected(on)
                .action(acting("Remove Images", move || sink.set(sink.get() + 1)))
                .build())
            .unwrap();
            in_a_row_node(tag.layout_node());
            tag
        });
        let body = crate::test_support::drawn(Role::Button)[0];
        let y = (body.y + body.height / 2.0) as f64;
        let label_end = body.x + body.width - TagTokens::current().pad_x(size);
        for x in [label_end - 0.5, body.x + body.width - 0.5] {
            let before = on.get();
            for event in [
                Event::PointerPressed {
                    x: x as f64,
                    y,
                    button: PointerButton::Primary,
                    source: PointerSource::Mouse,
                    count: None,
                },
                Event::PointerReleased {
                    x: x as f64,
                    y,
                    button: PointerButton::Primary,
                    source: PointerSource::Mouse,
                    delivery: Delivery::Direct,
                },
            ] {
                tag.on_event(&event);
            }
            assert_eq!(on.get(), !before, "a {size:?} press at x={x} toggles");
        }
        assert_eq!(removed.get(), 0, "and a {size:?} one never removes");
    }
}

/// A button in a tag's `action` is rounded concentric with the tag, the tag's corner less the space between them, at every size, in either writing direction, on a static tag and on a filter; the tag's own corner is its token's.
#[test]
fn a_button_in_the_action_is_rounded_concentric_with_the_tag() {
    for direction in [telar::Direction::Ltr, telar::Direction::Rtl] {
        for filter in [false, true] {
            for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
                telar::set_direction(direction);
                let mut props = TagProps::props()
                    .label("Logo")
                    .size(size)
                    .variant(Variant::Outline)
                    .action(telar::Children::one(|| {
                        crate::button(
                            crate::ButtonProps::props()
                                .label("Remove")
                                .variant(Variant::Outline)
                                .size(ControlSize::Small)
                                .build(),
                        )
                    }))
                    .build();
                if filter {
                    props.selected = Some(telar::signal(false).into());
                }
                let (tree, _) = mounted(props);
                let tag = drawn_rect(&tree);
                let remove = telar::inspect::snapshot(&tree.commands())
                    .into_iter()
                    .find(|node| node.role == Role::Button && node.name == "Remove")
                    .expect("the remove button is read")
                    .rect;
                let corner = first_painted(&tree).radius.top_left;
                assert_eq!(corner, TagTokens::current().radius());
                let expected = (corner - (tag.height - remove.height) / 2.0).max(0.0);
                let drawn = crate::test_support::painted_at(&tree, remove).radius;
                assert_eq!(
                    drawn,
                    BorderRadius::all(expected),
                    "{direction:?} filter {filter} {size:?}"
                );
                telar::set_direction(telar::Direction::Ltr);
            }
        }
    }
}

/// What a tag's `action` holds is set into the corner the tag paints, whatever set it: a class making the tag a pill makes a control there a pill too.
#[test]
fn a_pill_tag_states_its_painted_corner_to_what_its_action_holds() {
    for (pill, label) in [(true, "Pill"), (false, "Tag")] {
        let seen: Rc<std::cell::RefCell<Option<crate::FramedContext>>> = Rc::default();
        let held = seen.clone();
        let mut props = TagProps::props()
            .label(label)
            .size(ControlSize::Large)
            .action(telar::Children::one(move || {
                *held.borrow_mut() = telar::use_membership::<crate::FramedContext>();
                crate::button(
                    crate::ButtonProps::props()
                        .label("Remove")
                        .variant(Variant::Outline)
                        .size(ControlSize::Small)
                        .build(),
                )
            }))
            .build();
        if pill {
            let rounded = |style: RectStyle, _: telar::Rect| {
                style.with_radius(BorderRadius::all(BorderRadius::FULL))
            };
            props.style = Some(rounded.into());
        }
        let (tree, _) = mounted(props);
        let frame = seen
            .borrow()
            .clone()
            .expect("the action is set into the tag's frame");
        let height = crate::metrics::control_height(ControlSize::Small);
        let expected = match pill {
            true => height / 2.0,
            false => (TagTokens::current().radius() - frame.inset(height)).max(0.0),
        };
        assert_eq!(frame.concentric(height), expected, "{label}");
        let remove = telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .find(|node| node.role == Role::Button)
            .expect("the remove button is read")
            .rect;
        assert_eq!(
            crate::test_support::painted_at(&tree, remove).radius,
            BorderRadius::all(expected),
            "{label}"
        );
    }
}

/// A control in a tag's `action` stands as far from the tag's end as from its top and bottom.
#[test]
fn what_the_action_holds_stands_as_far_from_the_end_as_from_the_top() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let (tree, _) = mounted(
            TagProps::props()
                .label("Logo")
                .size(size)
                .variant(Variant::Outline)
                .action(telar::Children::one(|| {
                    crate::button(
                        crate::ButtonProps::props()
                            .label("Remove")
                            .variant(Variant::Outline)
                            .size(ControlSize::Small)
                            .build(),
                    )
                }))
                .build(),
        );
        let tag = drawn_rect(&tree);
        let remove = telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .find(|node| node.role == Role::Button)
            .expect("the remove button is read")
            .rect;
        assert_eq!(
            (tag.x + tag.width) - (remove.x + remove.width),
            remove.y - tag.y,
            "{size:?}"
        );
    }
}

/// The tag `props` builds in a menu's trigger, laid out, and what a reader is told of the control it is there.
fn in_a_menu_s_trigger(
    props: impl Fn() -> TagProps + 'static,
) -> (Scoped<ComponentList>, telar::focus::Exposed) {
    let tree = scoped(|| {
        let menu = crate::menu(
            crate::MenuProps::props()
                .trigger(telar::Children::one(move || tag(props())))
                .children(crate::test_support::menu_items(&["Images", "Vectors"]))
                .build(),
        )
        .unwrap();
        compute_layout(
            menu.layout_node(),
            AvailableSpace::MaxContent,
            AvailableSpace::MaxContent,
        )
        .unwrap();
        ComponentList::new(menu)
    });
    let _ = tree.commands();
    let said = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Button)
        .expect("a tag in a trigger is a control");
    (tree, said)
}

/// In a menu's trigger a tag is a button a reader hears opening a menu, standing at the smallest pointer target at least, as a filter does.
#[test]
fn in_a_menu_s_trigger_a_tag_is_a_button_that_opens_a_menu() {
    fresh_layout_runtime();
    let (_tree, said) = in_a_menu_s_trigger(|| {
        TagProps::props()
            .label("Type")
            .size(ControlSize::Small)
            .build()
    });
    assert_eq!(said.has_popup, Some(telar::HasPopup::Menu));
    assert_eq!(said.expanded, Some(false));
    assert!(said.enabled);
    let body = layout_signal(said.node).unwrap().get();
    assert_eq!(body.height, shared::MIN_TARGET, "a pressable small tag");
}

/// A filter in a menu's trigger only opens the menu on a press: its state is the caller's to set, and a reader hears no toggle there.
#[test]
fn a_filter_in_a_menu_s_trigger_only_opens_the_menu() {
    fresh_layout_runtime();
    let on = telar::signal(true);
    let (_tree, said) =
        in_a_menu_s_trigger(move || TagProps::props().label("Type").selected(on).build());
    assert_eq!(said.toggled, None);
    telar::focus::perform(said.id, telar::focus::AccessAction::Activate);
    assert!(on.get(), "the press leaves the state as the caller set it");
    assert_eq!(telar::focus::expanded_state(said.id), Some(true));
}

/// A tag in a trigger flips nothing, so one handed `on_toggle` there is refused as it builds, the error naming the fix.
#[test]
fn a_tag_told_of_toggles_in_a_trigger_is_refused() {
    fresh_layout_runtime();
    let refused = Rc::new(std::cell::RefCell::new(None));
    let kept = Rc::clone(&refused);
    let _tree = scoped(|| {
        let trigger = telar::Children::one(move || {
            let built = tag(TagProps::props().label("Type").on_toggle(|_| {}).build());
            if let Err(LayoutError::Engine(why)) = &built {
                *kept.borrow_mut() = Some(why.clone());
            }
            built
        });
        crate::menu(
            crate::MenuProps::props()
                .trigger(trigger)
                .children(crate::test_support::menu_items(&["Images"]))
                .build(),
        )
        .is_err()
    });
    let why = refused.take().expect("the tag was refused");
    assert!(why.contains("drop `on_toggle`"), "{why}");
}

/// The remove button in the `action` of a tag in a menu's trigger is no second control that opens the menu: a reader hears it opening nothing, and its press removes alone, the menu left shut.
#[test]
fn the_action_of_a_tag_in_a_menu_s_trigger_opens_nothing() {
    fresh_layout_runtime();
    let removed = Rc::new(Cell::new(0));
    let sink = Rc::clone(&removed);
    let remove: telar::Handler<fn(telar::Press)> = (move |_| sink.set(sink.get() + 1)).into();
    let (tree, _) = in_a_menu_s_trigger(move || {
        TagProps::props()
            .label("Type")
            .action(small_remove("Remove Type", remove))
            .build()
    });
    let heard = telar::inspect::snapshot(&tree.commands());
    let opening = |name: &str| {
        heard
            .iter()
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("{name} is heard"))
            .has_popup
    };
    assert_eq!(opening("Type"), Some(telar::HasPopup::Menu));
    assert_eq!(opening("Remove Type"), None);
    let (openers, others): (Vec<_>, Vec<_>) = telar::focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::Button)
        .partition(|exposed| exposed.has_popup.is_some());
    let ([opener], [action]) = (&openers[..], &others[..]) else {
        panic!("one button opens the menu and one does not");
    };
    telar::focus::perform(action.id, telar::focus::AccessAction::Activate);
    assert_eq!(removed.get(), 1);
    assert_eq!(
        telar::focus::expanded_state(opener.id),
        Some(false),
        "the menu is left shut"
    );
}

/// The paths `tree` draws: the marks among what it shows.
fn paths(tree: &ComponentList) -> Vec<std::sync::Arc<telar::PathData>> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Path { data, .. } => Some(data.clone()),
            _ => None,
        })
        .collect()
}

/// The path the mark `shape` draws standing alone at `size`, beside the words `beside` names.
fn lone_mark(
    shape: crate::Mark,
    size: ControlSize,
    beside: crate::MarkBeside,
) -> std::sync::Arc<telar::PathData> {
    fresh_layout_runtime();
    let tree = in_a_row(move || {
        crate::mark(
            crate::MarkProps::props()
                .name(shape)
                .size(size)
                .beside(beside)
                .build(),
        )
        .unwrap()
    });
    paths(&tree).pop().expect("the mark is drawn")
}

/// A filter's tick is drawn at its words' caption scale, the mark a caption takes beside it, not a control's.
#[test]
fn a_filter_s_tick_is_drawn_at_its_words_caption_scale() {
    for size in SIZES {
        let caption = lone_mark(crate::Mark::Check, size, crate::MarkBeside::Caption);
        let control = lone_mark(crate::Mark::Check, size, crate::MarkBeside::Control);
        assert_ne!(caption, control, "{size:?}");
        let (tree, _) = mounted(
            TagProps::props()
                .label("Images")
                .size(size)
                .selected(telar::signal(true))
                .build(),
        );
        assert_eq!(paths(&tree), [caption], "{size:?}");
    }
}

/// In a menu's trigger a tag's caret is drawn at its words' caption scale, as its tick is.
#[test]
fn the_caret_of_a_tag_in_a_menu_s_trigger_is_drawn_at_its_words_caption_scale() {
    for size in SIZES {
        let caption = lone_mark(crate::Mark::ChevronDown, size, crate::MarkBeside::Caption);
        fresh_layout_runtime();
        let (tree, _) =
            in_a_menu_s_trigger(move || TagProps::props().label("Type").size(size).build());
        assert_eq!(paths(&tree), [caption], "{size:?}");
    }
}

/// In a collapsible's trigger a tag draws the disclosure chevron at its words' caption scale, pointing down while what it shows is shut and up once a press opens it.
#[test]
fn a_tag_in_a_collapsible_s_trigger_draws_the_disclosure_chevron_at_its_caption_scale() {
    let down = lone_mark(
        crate::Mark::ChevronDown,
        ControlSize::Regular,
        crate::MarkBeside::Caption,
    );
    let up = lone_mark(
        crate::Mark::ChevronUp,
        ControlSize::Regular,
        crate::MarkBeside::Caption,
    );
    fresh_layout_runtime();
    let open = telar::signal(false);
    let tree = in_a_row(move || {
        crate::collapsible(
            crate::CollapsibleProps::props()
                .open(open)
                .trigger(telar::Children::one(|| {
                    tag(TagProps::props().label("Filters").build())
                }))
                .children(crate::test_support::text_body("Images"))
                .build(),
        )
        .unwrap()
    });
    assert_eq!(paths(&tree), [down]);
    let said = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::Button)
        .expect("a tag in a trigger is a control");
    telar::focus::perform(said.id, telar::focus::AccessAction::Activate);
    assert!(open.get());
    telar::relayout_if_dirty();
    assert_eq!(paths(&tree), [up]);
}
