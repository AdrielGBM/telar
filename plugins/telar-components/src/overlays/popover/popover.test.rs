use telar::{
    AvailableSpace, ComponentList, LayoutStyle, RwSignal, compute_layout, new_container,
    relayout_if_dirty, signal,
};

use crate::test_support::text_body;
use crate::{PopoverProps, popover};

fn mounted(open: RwSignal<bool>) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    let item = popover(
        PopoverProps::props()
            .open(open)
            .label("Filters")
            .trigger(text_body("Filters"))
            .children(text_body("Body"))
            .build(),
    )
    .unwrap();
    let root = new_container(
        LayoutStyle::new().flex_column().width(400.0).height(400.0),
        &[item.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
    ComponentList::new(item)
}

#[test]
fn an_open_popover_is_what_escape_closes() {
    let open = signal(false);
    let _tree = mounted(open);
    let before = telar::peek_dismiss_depth();
    open.set(true);
    relayout_if_dirty();
    assert_eq!(telar::peek_dismiss_depth(), before + 1);
    assert!(telar::dismiss_top(telar::CloseCause::Escape));
    relayout_if_dirty();
    assert!(!open.get());
}

/// Closed, the panel fades out where it was, while a reader already hears the page without it and Escape reaches what is under it.
#[test]
fn a_closed_popover_fades_out_unheard() {
    let open = signal(false);
    let tree = mounted(open);
    let before = telar::peek_dismiss_depth();
    open.set(true);
    relayout_if_dirty();
    telar::testing::settle_motion();
    let panel_heard = || {
        telar::inspect::snapshot(&tree.commands())
            .iter()
            .any(|node| node.role == telar::Role::Dialog)
    };
    let body_drawn = || {
        telar::testing::texts(&tree)
            .iter()
            .any(|text| text == "Body")
    };
    assert!(panel_heard() && body_drawn());

    open.set(false);
    relayout_if_dirty();
    assert!(body_drawn(), "still drawn while it fades");
    assert!(!panel_heard(), "but no longer heard");
    assert_eq!(telar::peek_dismiss_depth(), before, "nor reached by Escape");

    telar::testing::settle_motion();
    assert!(!body_drawn(), "gone once it has faded");
}

/// A popover's description is drawn at its top and is what a reader hears the dialog described by, once and not again as text inside it.
#[test]
fn a_description_describes_the_dialog() {
    crate::test_support::fresh_layout_runtime();
    let item = popover(
        PopoverProps::props()
            .open(signal(true))
            .label("Filters")
            .description("Narrow the layers shown")
            .trigger(text_body("Filters"))
            .children(text_body("Body"))
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 400.0);
    let tree = ComponentList::new(item);
    for _ in 0..3 {
        relayout_if_dirty();
        let _ = tree.commands();
    }
    assert!(
        telar::testing::texts(&tree)
            .iter()
            .any(|text| text == "Narrow the layers shown"),
        "drawn"
    );
    let nodes = telar::inspect::snapshot(&tree.commands());
    let dialog = nodes
        .iter()
        .find(|node| node.role == telar::Role::Dialog)
        .expect("the open popover is a dialog");
    assert_eq!(
        dialog.description.as_deref(),
        Some("Narrow the layers shown")
    );
    assert!(
        !nodes
            .iter()
            .any(|node| node.role != telar::Role::Dialog && node.name == "Narrow the layers shown"),
        "and said once"
    );
}

/// A press on the panel stays there, where it holds nothing as well as on a control, while one away from it closes it.
#[test]
fn a_press_on_the_panel_keeps_it_open_and_one_away_closes_it() {
    use telar::testing::{press, release, route};

    let open = signal(true);
    let mut tree = mounted(open);
    relayout_if_dirty();
    let panel = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == telar::Role::Dialog)
        .expect("the open popover is a dialog")
        .rect;
    let (x, y) = (panel.x + 2.0, panel.y + 2.0);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    assert!(open.get(), "a press on the panel's edge keeps it open");

    route(&mut tree, &press(395.0, 395.0));
    assert!(open.get(), "a press away may still be taken back");
    route(&mut tree, &release(395.0, 395.0));
    assert!(!open.get(), "let go away from it, it closes it");
}

/// Where an open popover's panel and its trigger's label are drawn, the trigger `trigger_at` down an app root 200 wide and `root_height` tall, on an 800×600 surface.
fn opened_in_a_root(root_height: f32, trigger_at: f32) -> (telar::Rect, telar::Rect) {
    crate::test_support::fresh_layout_runtime();
    let tree = telar::testing::mount(
        || {
            let item = popover(
                PopoverProps::props()
                    .open(signal(true))
                    .label("Filters")
                    .trigger(text_body("Filters"))
                    .children(text_body("Body"))
                    .build(),
            )
            .expect("the popover builds");
            telar::Container::new(
                LayoutStyle::new()
                    .flex_column()
                    .width(200.0)
                    .height(root_height)
                    .pad_top(trigger_at),
                vec![item],
            )
            .expect("the root builds")
        },
        800,
        600,
    );
    telar::testing::settle_motion();
    relayout_if_dirty();
    let panel = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == telar::Role::Dialog)
        .expect("the popover is open")
        .rect;
    let trigger = telar::testing::drawn_text(&tree, "Filters")
        .expect("the trigger is drawn")
        .rect;
    (panel, trigger)
}

/// A popover is placed and flipped against the surface's edges, whatever box the app's root is: it opens under a trigger at the bottom of a short root, and flips over one near the bottom of the surface in a root that runs on past it.
#[test]
fn a_popover_opens_and_flips_against_the_surface_s_edges_not_the_root_s() {
    let (panel, trigger) = opened_in_a_root(100.0, 70.0);
    assert!(
        panel.y >= trigger.y + trigger.height && panel.y + panel.height > 100.0,
        "under its trigger, past the bottom of a root 100 tall: {panel:?}"
    );

    let (panel, trigger) = opened_in_a_root(1000.0, 570.0);
    assert!(
        panel.y + panel.height <= trigger.y,
        "over its trigger, near the bottom of the surface though the root runs on: {panel:?}"
    );
}

type Built = Box<dyn telar::LayoutItem>;

/// An open popover showing `body`, built by `region` around it, on an 800×600 surface.
fn opened_in(
    body: telar::Children,
    region: impl FnOnce(Box<dyn FnOnce() -> Built>) -> Built,
) -> telar::testing::Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    let open = move || {
        popover(
            PopoverProps::props()
                .open(signal(true))
                .label("Filters")
                .trigger(text_body("Filters"))
                .children(body)
                .build(),
        )
        .expect("the popover builds")
    };
    let tree = telar::testing::mount(move || region(Box::new(open)), 800, 600);
    telar::testing::settle_motion();
    relayout_if_dirty();
    tree
}

fn text_color(tree: &ComponentList, needle: &str) -> Option<telar::Color> {
    tree.commands().iter().find_map(|command| match command {
        telar::DrawCommand::Text { text, style, .. } if text.as_ref() == needle => {
            Some(style.color.solid_color())
        }
        _ => None,
    })
}

#[derive(Clone)]
struct Night;

impl telar::ThemeTokens for Night {
    fn surface(&self) -> telar::Color {
        telar::Color::rgb(0.05, 0.05, 0.1)
    }
    fn ink(&self) -> telar::Color {
        telar::Color::rgb(0.95, 0.95, 0.9)
    }
}

/// A popover declared inside a region of its own theme is drawn in that theme, its panel and the text it holds alike, though it is drawn over the page.
#[test]
fn a_popover_inside_a_themed_region_is_drawn_in_that_theme() {
    let tree = opened_in(text_body("Body"), |item| {
        Box::new(telar::provide_theme(Night, move || Ok(item())).expect("the region builds"))
    });
    let panel = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == telar::Role::Dialog)
        .expect("the popover is open")
        .rect;
    let fill = crate::test_support::painted_at(&tree, panel).fill;
    assert_eq!(fill, Some(telar::ThemeTokens::surface(&Night).into()));
    assert_eq!(
        text_color(&tree, "Body"),
        Some(telar::ThemeTokens::ink(&Night))
    );
}

/// What a box around a popover declares for the text under it reaches the text the popover shows, as it reaches any box declared there.
#[test]
fn a_popover_s_text_inherits_from_the_box_it_is_declared_in() {
    let ink = telar::Color::rgb(0.6, 0.1, 0.3);
    let tree = opened_in(text_body("Body"), move |item| {
        let region =
            telar::Container::new(LayoutStyle::new(), vec![item()]).expect("the region builds");
        telar::declare(
            telar::LayoutItem::layout_node(&region),
            telar::Declared::default().with_color(ink),
        );
        Box::new(region)
    });
    assert_eq!(text_color(&tree, "Body"), Some(ink));
}

/// A popover declared inside a right-to-left region lays out right to left: its panel stands at its trigger's start, on the right, and a row inside it runs from the right.
#[test]
fn a_popover_inside_a_right_to_left_region_lays_out_right_to_left() {
    use telar::Accessible;
    let row = telar::Children::one(|| {
        let word = |said: &'static str| {
            telar::Text::declaring(
                move || said.to_string(),
                LayoutStyle::new().height(20.0),
                |t| t,
            )
        };
        let row = telar::Container::new(
            LayoutStyle::new().flex_row(),
            telar::children![word("First")?, word("Second")?],
        )?;
        Ok(telar::box_item(row))
    });
    let tree = opened_in(row, |item| {
        let region = telar::Container::new(LayoutStyle::new().width(400.0), vec![item()])
            .expect("the region builds")
            .dir(telar::Direction::Rtl);
        Box::new(region)
    });
    let at = |needle: &str| {
        telar::testing::drawn_text(&tree, needle)
            .unwrap_or_else(|| panic!("`{needle}` is drawn"))
            .rect
    };
    let (first, second, trigger) = (at("First"), at("Second"), at("Filters"));
    assert!(
        first.x > second.x,
        "the row runs from the right: {first:?} {second:?}"
    );
    let dialog = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == telar::Role::Dialog)
        .expect("the popover is open");
    let panel = dialog.rect;
    assert!(
        panel.x + panel.width > 300.0 && trigger.x + trigger.width > 300.0,
        "the trigger and the panel stand at the region's right: {trigger:?} {panel:?}"
    );
    assert_eq!(
        dialog.direction,
        Some(telar::Direction::Rtl),
        "a reader is told it reads right to left"
    );
}

/// A panel holding nothing the keyboard can stop on takes it itself, and gives it back to the trigger as it closes.
#[test]
fn a_popover_with_nothing_to_focus_takes_the_keyboard_itself() {
    crate::test_support::fresh_layout_runtime();
    telar::focus::clear();
    let open = signal(false);
    let tree = telar::testing::mount(
        move || {
            popover(
                PopoverProps::props()
                    .open(open)
                    .label("About")
                    .trigger(crate::test_support::menu_trigger("Info"))
                    .children(text_body("Version 3"))
                    .build(),
            )
            .expect("the popover builds")
        },
        800,
        600,
    );
    let focused = || {
        relayout_if_dirty();
        telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .find(|node| node.focused)
            .map(|node| (node.role, node.name))
    };
    telar::focus::focus_next();
    assert_eq!(focused(), Some((telar::Role::Button, "Info".to_string())));
    open.set(true);
    assert_eq!(focused(), Some((telar::Role::Dialog, "About".to_string())));
    open.set(false);
    assert_eq!(focused(), Some((telar::Role::Button, "Info".to_string())));
}

#[test]
fn the_bar_of_a_tall_body_stands_beside_its_lines() {
    let tree = opened_in(crate::test_support::tall_body(60), |item| item());
    crate::test_support::assert_the_bar_stands_beside_the_lines(&tree);
}

/// A panel a chip of another window opens: nothing on this surface to press, and only where that chip stands to open beside.
#[test]
fn a_popover_with_no_trigger_opens_beside_the_rect_it_is_given_and_follows_it() {
    crate::test_support::fresh_layout_runtime();
    let (open, chip) = (
        signal(true),
        signal(telar::Rect::new(200.0, 40.0, 30.0, 20.0)),
    );
    let tree = telar::testing::mount(
        || {
            popover(
                PopoverProps::props()
                    .open(open)
                    .label("Volume")
                    .anchor(chip)
                    .children(text_body("Louder"))
                    .build(),
            )
            .unwrap()
        },
        800,
        600,
    );
    let settled = || {
        relayout_if_dirty();
        telar::testing::settle_motion();
        relayout_if_dirty();
        telar::testing::rect_of(&tree, "Louder").expect("the panel is drawn")
    };
    let first = settled();
    assert!(first.y > 60.0 && first.x >= 200.0, "{first:?}");
    chip.set(telar::Rect::new(320.0, 140.0, 30.0, 20.0));
    let moved = settled();
    assert_eq!((moved.x - first.x, moved.y - first.y), (120.0, 100.0));
}
