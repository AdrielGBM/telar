use std::cell::Cell;
use std::rc::Rc;

use crate::test_support::{find_text, tall_body, text_body};
use crate::{DialogKind, DialogProps, DialogTokens, IconContent, dialog};
use telar::{
    AvailableSpace, BorderRadius, Children, Color, ComponentList, Container, ControlSize,
    DrawCommand, Handler, LayoutItem, LayoutStyle, RectStyle, ShapeStyle, StyledContainer,
    box_item, compute_layout, focus::Role, new_container, relayout_if_dirty, signal,
};

const CONFIRM: telar::OverlayName = telar::OverlayName::new("confirm-test");

// A named dialog has nothing holding its state, so opening it before it is built must still bring it up: the name resolves to one shared signal either way.
#[test]
fn a_named_dialog_opens_from_anywhere_even_before_it_is_built() {
    crate::test_support::fresh_layout_runtime();
    telar::close_overlay(CONFIRM);
    telar::open_overlay(CONFIRM);

    let dialog = dialog(
        DialogProps::props()
            .open(CONFIRM)
            .title("Confirm")
            .children(text_body("Body"))
            .footer(ok_button())
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[dialog.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let tree = ComponentList::new(dialog);
    relayout_if_dirty();
    assert!(
        find_text(&tree.commands(), "Confirm"),
        "the dialog came up open, from a name opened before it existed"
    );

    assert!(
        telar::dismiss_top(telar::CloseCause::Escape),
        "the named dialog is on the dismiss stack"
    );
    relayout_if_dirty();
    assert!(
        !telar::overlay_signal(CONFIRM).peek(),
        "dismissing clears its open state"
    );
    assert!(
        find_text(&tree.commands(), "Confirm"),
        "it fades out rather than vanishing"
    );
    assert!(
        !telar::dismiss_top(telar::CloseCause::Escape),
        "and is off the dismiss stack while it does"
    );
    telar::testing::settle_motion();
    assert!(
        !find_text(&tree.commands(), "Confirm"),
        "so it draws nothing once it has faded"
    );
}

/// A button outside the dialog that held the keyboard before it opened, and a dialog bound to `open`.
fn opener_and_dialog(open: telar::RwSignal<bool>) -> (ComponentList, telar::focus::FocusId) {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let opener = StyledContainer::new(
        LayoutStyle::new().width(80.0).height(30.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(|_| {})
    .stop(Role::Button);
    let opener_id = opener.focus_id().expect("a control");
    let dialog = dialog(
        DialogProps::props()
            .open(open)
            .title("Confirm")
            .children(text_body("Body"))
            .build(),
    )
    .unwrap();
    let root = Container::new(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        vec![box_item(opener), dialog],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    let tree = ComponentList::new(root);
    telar::focus::request_from_pointer(opener_id);
    (tree, opener_id)
}

/// A dialog whose action sent the keyboard somewhere else on its way out leaves it there.
#[test]
fn closing_leaves_the_keyboard_where_the_dialog_sent_it() {
    let open = signal(false);
    let (tree, _opener) = opener_and_dialog(open);
    let elsewhere = telar::focus::next_id();
    telar::focus::register_as(elsewhere, telar::focus::FocusKind::Widget);
    open.set(true);
    relayout_if_dirty();
    let _ = tree.commands();

    telar::focus::request(elsewhere);
    open.set(false);
    relayout_if_dirty();
    assert_eq!(telar::focus::current(), Some(elsewhere));
    telar::focus::unregister(elsewhere);
}

/// A dialog holding only text, opened from the keyboard, takes the keyboard itself rather than onto its Close, so no hint of the Close stands in the way and the first Escape closes the dialog.
#[test]
fn a_dialog_with_nothing_to_start_on_holds_the_keyboard_itself_and_one_escape_closes_it() {
    let open = signal(false);
    let (tree, opener) = opener_and_dialog(open);
    telar::focus::request(opener);
    relayout_if_dirty();
    let _ = tree.commands();
    open.set(true);
    relayout_if_dirty();

    let commands = tree.commands();
    let nodes = telar::inspect::snapshot(&commands);
    let dialog = nodes
        .iter()
        .find(|node| node.role == Role::Dialog)
        .expect("the dialog is open");
    assert!(dialog.focused, "{nodes:#?}");
    assert!(
        !find_text(&commands, "Close"),
        "no hint of the Close is shown"
    );

    assert!(telar::dismiss_top(telar::CloseCause::Escape));
    relayout_if_dirty();
    assert!(!open.peek(), "one Escape closes it");
    assert_eq!(telar::focus::current(), Some(opener));
}

/// An open dialog in a 400×400 window, built after the caller installed its theme.
fn open_dialog(props: DialogProps) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_surface_size(telar::Size::new(400.0, 400.0));
    let tree = telar::testing::scoped(|| {
        let dialog = dialog(DialogProps {
            children: text_body("Body"),
            ..props
        })
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[dialog.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(dialog)
    });
    relayout_if_dirty();
    tree
}

/// The dialog card's paint, found where a reader is told the dialog is.
fn card_paint(tree: &ComponentList) -> RectStyle {
    let nodes = telar::inspect::snapshot(&tree.commands());
    let dialog = nodes
        .iter()
        .find(|node| node.role == Role::Dialog)
        .expect("the dialog is open");
    crate::test_support::painted_at(tree, dialog.rect)
}

#[test]
fn the_card_is_rounded_by_the_dialog_role_until_the_tokens_name_a_radius() {
    crate::test_support::assert_panel_corner_follows_its_role(
        crate::test_support::PanelRole::Dialog,
        || {
            open_dialog(
                DialogProps::props()
                    .open(signal(true))
                    .title("Confirm")
                    .build(),
            )
        },
        |tree| card_paint(tree).radius,
        BorderRadius::all,
        |radius| DialogTokens {
            radius: Some(radius),
            ..DialogTokens::default()
        },
    );
}

#[test]
fn the_tokens_size_the_card_at_the_dialog_s_size() {
    let tokens = DialogTokens {
        pad: Some(10.0),
        min_width: Some(200.0),
        max_width: Some(300.0),
        ..DialogTokens::default()
    };
    let small = ControlSize::Small;
    assert_eq!(
        (
            tokens.pad(small),
            tokens.min_width(small),
            tokens.max_width(small),
        ),
        (
            10.0 * small.scale(),
            (200.0 * small.text_scale()).round(),
            (300.0 * small.text_scale()).round(),
        )
    );

    let unset = DialogTokens::default();
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        assert_eq!(
            unset.pad(size),
            crate::metrics::gap_xl(size),
            "an unset pad is the extra-large gap of the dialog's size"
        );
        assert!(
            unset.min_width(size) < unset.max_width(size),
            "the measured defaults leave the card room to grow"
        );
    }
}

/// A dialog laid out at a size is as wide as its tokens say at that size, and stands that size's pad off a narrow window's edge.
#[test]
fn the_card_is_laid_out_at_the_dialog_s_size() {
    plain_theme(Some(DialogTokens {
        pad: Some(20.0),
        min_width: Some(250.0),
        max_width: Some(250.0),
        ..DialogTokens::default()
    }));
    for size in [ControlSize::Small, ControlSize::Large] {
        let tree = open_dialog_sized(size, text_body("Body"), (800.0, 400.0));
        assert_eq!(
            card_rect(&tree).width,
            (250.0 * size.text_scale()).round(),
            "{size:?}"
        );
        drop(tree);
        let tree = open_dialog_sized(size, text_body("Body"), (200.0, 400.0));
        assert_eq!(card_rect(&tree).x, 20.0 * size.scale(), "{size:?}");
    }
}

#[test]
fn a_style_amendment_restyles_the_card_over_its_own_paint() {
    let ink = Color::rgb(0.9, 0.1, 0.4);
    let tree = open_dialog(
        DialogProps::props()
            .open(signal(true))
            .title("Confirm")
            .style(move |paint: RectStyle, _: telar::Rect| {
                paint.with_fill(ink).with_radius(BorderRadius::all(0.0))
            })
            .build(),
    );
    let paint = card_paint(&tree);
    assert_eq!(paint.fill, Some(ink.into()));
    assert_eq!(paint.radius, BorderRadius::all(0.0));
    assert!(
        paint.border.is_some(),
        "what the amendment left alone is the dialog's own"
    );
}

#[derive(Clone)]
struct Dimmed(Color);

impl telar::ThemeTokens for Dimmed {
    fn overlay(&self) -> Color {
        self.0
    }
}

fn scrim_drawn(tree: &ComponentList, overlay: Color) -> bool {
    tree.commands().iter().any(|command| {
        matches!(command, DrawCommand::Rect { style, .. } if style.fill == Some(overlay.into()))
    })
}

#[test]
fn the_scrim_is_the_theme_overlay_and_follows_a_switch() {
    let first = Color::rgba(0.1, 0.0, 0.2, 0.4);
    let second = Color::rgba(0.0, 0.3, 0.0, 0.7);
    telar::set_theme(Dimmed(first));
    let tree = open_dialog(
        DialogProps::props()
            .open(signal(true))
            .title("Confirm")
            .build(),
    );
    assert!(
        scrim_drawn(&tree, first),
        "the scrim is the theme's overlay"
    );

    telar::set_theme(Dimmed(second));
    assert!(
        scrim_drawn(&tree, second),
        "and is read again when it paints"
    );
    assert!(!scrim_drawn(&tree, first));
}

fn open_dialog_with(body: Children, window: (f32, f32)) -> telar::testing::Scoped<ComponentList> {
    open_dialog_sized(ControlSize::Regular, body, window)
}

fn open_dialog_sized(
    size: ControlSize,
    body: Children,
    window: (f32, f32),
) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_surface_size(telar::Size::new(window.0, window.1));
    let tree = telar::testing::scoped(|| {
        let dialog = dialog(
            DialogProps::props()
                .open(signal(true))
                .title("Confirm")
                .size(size)
                .children(body)
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new()
                .flex_column()
                .width(window.0)
                .height(window.1),
            &[dialog.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(window.0),
            AvailableSpace::Definite(window.1),
        )
        .unwrap();
        ComponentList::new(dialog)
    });
    relayout_if_dirty();
    tree
}

fn card_rect(tree: &ComponentList) -> telar::Rect {
    telar::inspect::snapshot(&tree.commands())
        .iter()
        .find(|node| node.role == Role::Dialog)
        .expect("the dialog is open")
        .rect
}

fn plain_theme(tokens: Option<DialogTokens>) {
    telar::set_theme(crate::test_support::PanelTheme {
        role: crate::test_support::PanelRole::Dialog,
        radius: 9.0,
        tokens,
    });
}

#[test]
fn an_unset_width_is_the_tokens_and_the_window_bounds_it() {
    plain_theme(Some(DialogTokens {
        pad: Some(20.0),
        min_width: Some(250.0),
        max_width: Some(250.0),
        ..DialogTokens::default()
    }));
    let tree = open_dialog_with(text_body("Body"), (800.0, 400.0));
    assert_eq!(card_rect(&tree).width, 250.0, "the tokens size the card");
    drop(tree);

    let tree = open_dialog_with(text_body("Body"), (240.0, 400.0));
    let card = card_rect(&tree);
    assert_eq!(card.width, 200.0, "the window less the tokens' pad wins");
    assert_eq!(
        card.x, 20.0,
        "the pad is what the card stands off the edge by"
    );
}

#[test]
fn a_narrow_window_never_overflows_the_card() {
    plain_theme(None);
    let pad = DialogTokens::default().pad(ControlSize::Regular);
    for width in [120.0, 200.0, 300.0, 368.0] {
        let tree = open_dialog_with(text_body("Body"), (width, 400.0));
        let card = card_rect(&tree);
        assert!(card.x >= 0.0, "left edge at {width}: {card:?}");
        assert!(
            card.x + card.width <= width,
            "right edge at {width}: {card:?}"
        );
        assert!(card.width <= (width - pad * 2.0).max(0.0) + 0.5);
    }
}

#[test]
fn a_tall_body_scrolls_inside_a_card_that_fits_the_window() {
    plain_theme(None);
    let pad = DialogTokens::default().pad(ControlSize::Regular);
    let tree = open_dialog_with(tall_body(40), (600.0, 400.0));
    let card = card_rect(&tree);
    assert!(card.y >= 0.0 && card.y + card.height <= 400.0, "{card:?}");
    assert!(card.height <= 400.0 - pad * 2.0 + 0.5, "{card:?}");

    let close = crate::test_support::drawn(Role::Button);
    assert_eq!(close.len(), 1, "the Close button is on screen");
    assert!(
        close[0].y >= card.y && close[0].y + close[0].height <= card.y + card.height,
        "{close:?} {card:?}"
    );

    let stops = telar::focus::exposed()
        .into_iter()
        .filter(|exposed| exposed.role == Role::ScrollArea)
        .filter_map(|exposed| telar::visible_rect(exposed.node))
        .collect::<Vec<_>>();
    assert_eq!(
        stops.len(),
        1,
        "an overflowing body is a stop the keyboard can scroll"
    );
    assert!(stops[0].y >= card.y && stops[0].y + stops[0].height <= card.y + card.height);
}

#[test]
fn a_short_body_is_no_stop_of_its_own() {
    plain_theme(None);
    let _tree = open_dialog_with(text_body("Body"), (600.0, 400.0));
    assert!(
        telar::focus::exposed()
            .iter()
            .all(|exposed| exposed.role != Role::ScrollArea)
    );
}

/// What a document says of the scroll areas of a dialog holding `body`: the name of each that has one or that Tab stops on, and whether it does.
fn scrolls_in_document(body: Children) -> Vec<(Option<String>, bool)> {
    let document = telar::testing::on_a_document();
    let tree = open_dialog_with(body, (600.0, 400.0));
    let scrolls = tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::PushElement { element } if element.semantics.role == Role::ScrollArea => {
                Some((
                    element.semantics.label.as_deref().map(str::to_string),
                    element.semantics.focusable.is_some_and(|f| f.tab_stop),
                ))
            }
            _ => None,
        })
        .filter(|(name, stop)| name.is_some() || *stop)
        .collect();
    drop(document);
    scrolls
}

#[test]
fn a_body_that_scrolls_is_a_stop_named_after_the_dialog() {
    plain_theme(None);
    let tree = open_dialog_with(tall_body(40), (600.0, 400.0));
    let names: Vec<String> = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.role == Role::ScrollArea)
        .map(|node| node.name)
        .collect();
    assert_eq!(names, ["Confirm"], "a reader hears what it is scrolling");
    drop(tree);

    assert_eq!(
        scrolls_in_document(tall_body(40)),
        [(Some("Confirm".to_string()), true)],
        "a document makes it a named Tab stop"
    );
}

#[test]
fn a_body_that_fits_says_nothing_of_its_own() {
    plain_theme(None);
    assert_eq!(
        scrolls_in_document(text_body("Body")),
        [],
        "the dialog's name is not said a second time on the way in"
    );
}

/// A bar over what has nowhere to go says there is more to see where there is none.
#[test]
fn a_dialog_with_room_for_all_it_holds_scrolls_nowhere() {
    plain_theme(None);
    let held = Rc::new(Cell::new(None));
    let body = {
        let held = Rc::clone(&held);
        Children::new(move || {
            let body = Container::new(LayoutStyle::new().height(200.0), vec![])?;
            held.set(Some(body.layout_node()));
            Ok(vec![box_item(body)])
        })
    };
    let _tree = open_dialog_with(body, (600.0, 400.0));
    let held = held.get().expect("the dialog built its body");
    let reach: Vec<_> = telar::scroll_viewports_of(held)
        .iter()
        .map(telar::ScrollViewport::max_offset_y)
        .collect();
    assert!(!reach.is_empty(), "the body stands in what would scroll it");
    assert!(reach.iter().all(|reach| *reach == Some(0.0)), "{reach:?}");
}

fn ok_button() -> Children {
    Children::one(|| crate::button(crate::ButtonProps::props().label("OK").build()))
}

/// The `icon` is drawn in the dialog of either kind and at every size without being heard, and the kind says how the dialog is heard and whether it draws a Close.
#[test]
fn the_icon_is_drawn_unheard_and_the_kind_says_the_role_and_the_close() {
    for (kind, role, close) in [
        (DialogKind::Standard, Role::Dialog, 1),
        (DialogKind::Alert, Role::AlertDialog, 0),
    ] {
        for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
            let tree = open_dialog(
                DialogProps::props()
                    .open(signal(true))
                    .kind(kind)
                    .size(size)
                    .title("Confirm")
                    .icon(IconContent::drawn(text_body("Mark")))
                    .build(),
            );
            let commands = tree.commands();
            assert!(find_text(&commands, "Mark"), "{kind:?} {size:?}");
            let nodes = telar::inspect::snapshot(&commands);
            assert!(
                nodes.iter().all(|node| !node.name.contains("Mark")),
                "{kind:?} {size:?}: {nodes:#?}"
            );
            assert!(
                nodes
                    .iter()
                    .any(|node| node.role == role && node.name == "Confirm"),
                "{kind:?} {size:?}: {nodes:#?}"
            );
            let closes = nodes
                .iter()
                .filter(|node| node.role == Role::Button && node.name == "Close")
                .count();
            assert_eq!(closes, close, "{kind:?} {size:?}");
        }
    }
}

/// The headings a reader meets in the open dialog, each with the role of the node holding it.
fn headings(tree: &ComponentList) -> Vec<(Role, String, Option<Role>)> {
    let nodes = telar::inspect::snapshot(&tree.commands());
    nodes
        .iter()
        .filter(|node| matches!(node.role, Role::Heading(_)))
        .map(|node| {
            let parent = node.parent.map(|parent| nodes[parent].role.clone());
            (node.role.clone(), node.name.clone(), parent)
        })
        .collect()
}

#[test]
fn the_title_is_a_second_level_heading_inside_the_dialog() {
    let tree = open_dialog(
        DialogProps::props()
            .open(signal(true))
            .title("Confirm")
            .build(),
    );
    assert_eq!(
        headings(&tree),
        vec![(
            Role::Heading(telar::HeadingLevel::Two),
            "Confirm".to_string(),
            Some(Role::Dialog)
        )]
    );
}

#[test]
fn the_title_takes_the_heading_level_it_is_given() {
    let tree = open_dialog(
        DialogProps::props()
            .open(signal(true))
            .title("Confirm")
            .heading_level(telar::HeadingLevel::One)
            .build(),
    );
    assert_eq!(
        headings(&tree),
        vec![(
            Role::Heading(telar::HeadingLevel::One),
            "Confirm".to_string(),
            Some(Role::Dialog)
        )]
    );
}

/// An open dialog bound to `open`, in an app whose root is a 200×100 box on an 800×600 surface.
fn open_in_a_small_root(open: telar::RwSignal<bool>) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    let tree = telar::testing::mount(
        move || {
            let dialog = dialog(
                DialogProps::props()
                    .open(open)
                    .title("Confirm")
                    .children(text_body("Body"))
                    .build(),
            )
            .expect("the dialog builds");
            Container::new(LayoutStyle::new().width(200.0).height(100.0), vec![dialog])
                .expect("the root builds")
        },
        800,
        600,
    );
    telar::testing::settle_motion();
    relayout_if_dirty();
    tree
}

/// Whatever box the app's root is, a dialog's scrim covers the surface and its card stands in the surface's middle.
#[test]
fn the_scrim_covers_the_surface_whatever_box_the_app_s_root_is() {
    let tree = open_in_a_small_root(signal(true));
    let scrim = Some(crate::shared::overlay().into());
    let scrims: Vec<telar::Rect> = tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, style } if style.fill == scrim => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(scrims, vec![telar::Rect::new(0.0, 0.0, 800.0, 600.0)]);
    let card = card_rect(&tree);
    assert_eq!(
        (card.x + card.width / 2.0, card.y + card.height / 2.0),
        (400.0, 300.0),
        "the card is centered on the surface: {card:?}"
    );
}

/// A press on the scrim far outside the app's root dismisses the dialog as a press beside its card does.
#[test]
fn a_press_on_the_scrim_outside_the_app_s_root_dismisses_the_dialog() {
    let open = signal(true);
    let mut tree = open_in_a_small_root(open);
    telar::testing::route(&mut tree, &telar::testing::press(700.0, 500.0));
    telar::testing::route(&mut tree, &telar::testing::release(700.0, 500.0));
    relayout_if_dirty();
    assert!(!open.get(), "the press away put the dialog away");
}

/// On a window with bars and a notch, the scrim still covers all of it, while a dialog too tall for the window stands inside what the bars leave, its Close among it.
#[test]
fn a_dialog_stands_inside_what_the_bars_leave_of_the_window() {
    use crate::test_support::{KEPT, inside, safe_area};
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_safe_area_insets(KEPT);
    let tree = telar::testing::mount(
        || {
            dialog(
                DialogProps::props()
                    .open(signal(true))
                    .title("Confirm")
                    .children(tall_body(60))
                    .build(),
            )
            .expect("the dialog builds")
        },
        800,
        600,
    );
    telar::testing::settle_motion();
    relayout_if_dirty();
    let safe = safe_area(800.0, 600.0, KEPT);
    let card = card_rect(&tree);
    assert!(inside(card, safe), "{card:?} in {safe:?}");
    assert!(
        card.height > safe.height / 2.0,
        "as tall as the room lets it be: {card:?}"
    );
    let close = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Close")
        .expect("the dialog draws its Close")
        .rect;
    assert!(inside(close, safe), "{close:?} in {safe:?}");

    let scrim = Some(crate::shared::overlay().into());
    let scrims: Vec<telar::Rect> = tree
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, style } if style.fill == scrim => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(scrims, vec![telar::Rect::new(0.0, 0.0, 800.0, 600.0)]);
}

/// Whether the field of a dialog and the button that answers it are wholly in the room left once the on-screen keyboard takes `keyboard` of a `width`×`height` window, with the field tapped before it comes up.
fn field_and_answer_stay_in_view(width: u32, height: u32, keyboard: f32) -> (bool, bool) {
    use crate::test_support::{inside, safe_area};
    crate::test_support::fresh_layout_runtime();
    telar::backend::set_surface_size(telar::Size::new(width as f32, height as f32));
    let text = signal(String::new());
    let tree = telar::testing::mount(
        move || {
            dialog(
                DialogProps::props()
                    .open(signal(true))
                    .title("Rename")
                    .description("The name everybody sees")
                    .children(Children::new(move || {
                        let above = Container::new(LayoutStyle::new().height(200.0), vec![])?;
                        let props = crate::TextInputProps::props().label("Name").value(text);
                        Ok(vec![box_item(above), crate::text_input(props.build())?])
                    }))
                    .footer(ok_button())
                    .build(),
            )
            .expect("the dialog builds")
        },
        width,
        height,
    );
    telar::testing::settle_motion();
    relayout_if_dirty();
    let field = telar::focus::exposed()
        .into_iter()
        .find(|exposed| exposed.role == Role::TextInput)
        .expect("the dialog holds its field")
        .id;
    telar::focus::request(field);
    relayout_if_dirty();

    let kept = telar::Insets::new(0.0, 0.0, keyboard, 0.0);
    telar::backend::set_safe_area_insets(kept);
    relayout_if_dirty();
    relayout_if_dirty();
    let safe = safe_area(width as f32, height as f32, kept);
    let in_view = |role, name: &str| {
        telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .any(|node| node.role == role && node.name == name && inside(node.rect, safe))
    };
    (
        in_view(Role::TextInput, "Name"),
        in_view(Role::Button, "OK"),
    )
}

/// The on-screen keyboard takes its part of the window like a bar does: the card keeps to what is left, its answer in view, and its body scrolls to the field being typed into.
#[test]
fn a_dialog_keeps_its_field_and_its_answer_above_the_on_screen_keyboard() {
    assert_eq!(field_and_answer_stay_in_view(412, 915, 336.0), (true, true));
}

/// On a phone lying on its side the keyboard leaves less than the title and the answer take between them: nothing stays put then, and the field typed into is what is in view.
#[test]
fn a_dialog_in_too_little_room_scrolls_whole_to_the_field_typed_into() {
    let (field, _) = field_and_answer_stay_in_view(915, 412, 285.0);
    assert!(field);
}

/// Every opening runs `on_open` once, before what the dialog holds is built, and `on_close` once as it ends, whether the person closed it or the app wrote false to its `open`.
#[test]
fn each_opening_of_a_dialog_is_told_once_whoever_opens_and_closes_it() {
    let told = crate::test_support::Told::default();
    let open = signal(false);
    let tree = telar::testing::scoped(|| {
        crate::test_support::fresh_layout_runtime();
        telar::backend::set_surface_size(telar::Size::new(400.0, 400.0));
        let dialog = dialog(
            DialogProps::props()
                .open(open)
                .title("Confirm")
                .on_open(told.on_open())
                .on_close(told.on_close())
                .children(told.body())
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[dialog.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(dialog)
    });
    relayout_if_dirty();
    assert!(told.so_far().is_empty(), "nothing is told while it is shut");

    open.set(true);
    relayout_if_dirty();
    let _ = tree.commands();
    assert_eq!(told.so_far(), ["open", "body"]);

    open.set(false);
    relayout_if_dirty();
    assert_eq!(
        told.so_far(),
        ["open", "body", "close"],
        "the app closed it"
    );

    open.set(true);
    relayout_if_dirty();
    let _ = tree.commands();
    assert!(telar::dismiss_top(telar::CloseCause::Escape));
    relayout_if_dirty();
    assert!(!open.peek(), "the person closed it");
    assert_eq!(
        told.so_far(),
        ["open", "body", "close", "open", "body", "close"]
    );
}

/// What a button in a dialog starts itself ends with the dialog, and what a handler written outside starts arrives though the dialog closed as it was pressed.
#[test]
fn work_belongs_to_where_its_handler_is_written_the_dialog_or_the_page_that_opened_it() {
    let open = signal(false);
    let (previewed, exported) = (signal(0u32), signal(0u32));
    let mut tree = telar::testing::scoped(|| {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        telar::backend::set_surface_size(telar::Size::new(400.0, 400.0));
        let export = Handler::from(move || {
            telar::spawn_task(|| 1u32, move |files| exported.update(|all| *all += files));
        });
        let dialog = dialog(
            DialogProps::props()
                .open(open)
                .title("Export")
                .children(Children::one(move || {
                    crate::button(
                        crate::ButtonProps::props()
                            .label("Export")
                            .on_press(move |_| {
                                telar::spawn_task(
                                    || 1u32,
                                    move |pages| previewed.update(|all| *all += pages),
                                );
                                export.run();
                                open.set(false);
                            })
                            .build(),
                    )
                }))
                .build(),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(400.0).height(400.0),
            &[dialog.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        ComponentList::new(dialog)
    });
    open.set(true);
    relayout_if_dirty();
    telar::testing::settle_motion();
    let export = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Export")
        .expect("the dialog shows its button")
        .rect;
    let (x, y) = telar::testing::center(export);
    telar::testing::route(&mut tree, &telar::testing::press(x, y));
    telar::testing::route(&mut tree, &telar::testing::release(x, y));
    relayout_if_dirty();
    telar::testing::settle_motion();
    assert!(!find_text(&tree.commands(), "Export"), "the dialog closed");

    let deadline = web_time::Instant::now() + std::time::Duration::from_secs(5);
    while exported.peek() == 0 || !telar::running_tasks().is_empty() {
        assert!(
            web_time::Instant::now() < deadline,
            "the export never arrived"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
        telar::backend::drain_tasks();
    }
    assert_eq!((previewed.peek(), exported.peek()), (0, 1));
}

#[test]
fn the_bar_of_a_tall_body_stands_beside_its_lines() {
    plain_theme(None);
    let tree = open_dialog_with(tall_body(40), (600.0, 400.0));
    crate::test_support::assert_the_bar_stands_beside_the_lines(&tree);
}

#[test]
fn the_title_is_as_large_as_a_heading_of_its_level_until_the_tokens_name_a_size() {
    let sizes = |title_scale| {
        plain_theme(Some(DialogTokens {
            title_scale,
            ..DialogTokens::default()
        }));
        let tree = open_dialog(
            DialogProps::props()
                .title("Export")
                .open(telar::signal(true))
                .build(),
        );
        ["Export", "Body"].map(|words| {
            tree.commands()
                .iter()
                .find_map(|command| match command {
                    telar::DrawCommand::Text { text, style, .. } if text.as_ref() == words => {
                        Some(style.font_size)
                    }
                    _ => None,
                })
                .unwrap()
        })
    };
    let [title, body] = sizes(None);
    assert_eq!(
        title,
        body * crate::metrics::heading_scale(telar::HeadingLevel::Two)
    );
    let [title, body] = sizes(Some(1.125));
    assert_eq!(title, body * 1.125);
}
