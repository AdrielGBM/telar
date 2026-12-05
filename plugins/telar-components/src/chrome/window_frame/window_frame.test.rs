use std::cell::{Cell, RefCell};
use std::rc::Rc;

use telar::testing::{center, moved, press, release, route};
use telar::{
    AvailableSpace, Children, Color, Component, ComponentList, ControlSize, Event, Handler,
    LayoutItem, LayoutStyle, PointerSource, Rect, RectStyle, Role, RwSignal, ShapeStyle,
    SizeDimension, StyledContainer, WindowCommand, box_item, compute_layout,
};

use crate::chrome::window_frame::window_frame::{WindowFrameProps, window_frame};

fn panel() -> Children {
    Children::one(|| {
        Ok(box_item(StyledContainer::new(
            LayoutStyle::new().width(100.0).height(40.0),
            |_r| RectStyle::default(),
            vec![],
        )?))
    })
}

/// A frame titled `title` round [`panel`], whose close does nothing and that draws no grip.
fn framing(title: &'static str) -> WindowFrameProps {
    WindowFrameProps::props()
        .title(title)
        .on_close(|| {})
        .children(panel())
        .build()
}

fn laid_out(props: WindowFrameProps, (width, height): (f32, f32)) -> Box<dyn LayoutItem> {
    let frame = window_frame(props).unwrap();
    compute_layout(
        frame.layout_node(),
        AvailableSpace::Definite(width),
        AvailableSpace::Definite(height),
    )
    .unwrap();
    telar::relayout_if_dirty();
    frame
}

fn resizing(asked: &Rc<RefCell<Vec<(f32, f32)>>>) -> Option<Handler<fn(f32, f32)>> {
    let sink = asked.clone();
    Some(Handler::from(move |w, h| sink.borrow_mut().push((w, h))))
}

/// The grip's whole job is arithmetic, and every part of it is invisible until it is wrong.
///
/// `on_drag` reports a position *local to the grip*, so a grip that forgot to add its own origin back would resize the window to about the size of the grip the moment it was touched. And the grab offset, the distance from the pointer to the corner when the drag began, is what stops the corner jumping to the cursor on the first event: press the middle of the grip and the window must not change size at all.
#[test]
fn the_grip_resizes_by_the_distance_dragged_not_to_the_pointer() {
    crate::test_support::fresh_layout_runtime();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let mut frame = laid_out(
        WindowFrameProps {
            on_resize: resizing(&asked),
            ..framing("Settings")
        },
        (400.0, 300.0),
    );

    let (side, inset) = (
        crate::shared::icon_size(ControlSize::Regular),
        crate::shared::gap_sm(ControlSize::Regular),
    );
    let (start_x, start_y) = (400.0 - inset - side / 2.0, 300.0 - inset - side / 2.0);
    frame.on_event(&press(start_x as f64, start_y as f64));
    frame.on_event(&Event::PointerMoved {
        x: (start_x + 60.0) as f64,
        y: (start_y + 40.0) as f64,
        source: PointerSource::Mouse,
    });

    let asked = asked.borrow();
    assert_eq!(
        asked.first().copied(),
        Some((400.0, 300.0)),
        "grabbing the grip without moving must ask for the size the window already is"
    );
    assert_eq!(
        asked.last().copied(),
        Some((460.0, 340.0)),
        "the window grows by what the pointer traveled, not to where the pointer is"
    );
}

/// A body sized to fill the window, which will not shrink below its content, would push the grip row past the bottom edge, where it lays out and is never seen.
#[test]
fn the_grip_stays_inside_a_window_whose_body_wants_all_of_it() {
    crate::test_support::fresh_layout_runtime();
    const SURFACE: (f32, f32) = (920.0, 680.0);
    let hungry = Children::one(|| {
        Ok(box_item(StyledContainer::new(
            LayoutStyle::new().width(600.0).height(SURFACE.1),
            |_r| RectStyle::default(),
            vec![],
        )?))
    });
    let asked = Rc::new(RefCell::new(Vec::new()));
    let mut frame = laid_out(
        WindowFrameProps {
            children: hungry,
            on_resize: resizing(&asked),
            ..framing("Settings")
        },
        SURFACE,
    );

    let reach = crate::shared::gap_sm(ControlSize::Regular)
        + crate::shared::icon_size(ControlSize::Regular) / 2.0;
    let (x, y) = (SURFACE.0 - reach, SURFACE.1 - reach);
    frame.on_event(&press(x as f64, y as f64));
    frame.on_event(&Event::PointerMoved {
        x: (x + 40.0) as f64,
        y: (y + 30.0) as f64,
        source: PointerSource::Mouse,
    });

    assert_eq!(
        asked.borrow().last().copied(),
        Some((SURFACE.0 + 40.0, SURFACE.1 + 30.0)),
        "nothing at the window's bottom-right corner answered a drag"
    );
}

#[test]
fn a_grip_is_drawn_only_for_a_frame_that_can_be_resized() {
    let paths = |props: WindowFrameProps| {
        tree_of(props)
            .commands()
            .iter()
            .filter(|command| matches!(command, telar::DrawCommand::Path { .. }))
            .count()
    };
    let fixed = paths(framing("Clock"));
    let resizable = paths(WindowFrameProps {
        on_resize: Some(Handler::from(|_: f32, _: f32| {})),
        ..framing("Clock")
    });
    assert_eq!(resizable, fixed + 1, "the grip is one mark more");
}

/// The corner of a resizable frame, where its grip stands.
fn corner() -> (f64, f64) {
    let reach = crate::shared::gap_sm(ControlSize::Regular)
        + crate::shared::icon_size(ControlSize::Regular) / 2.0;
    ((300.0 - reach) as f64, (200.0 - reach) as f64)
}

#[test]
fn the_pointer_over_the_grip_says_it_resizes() {
    let mut tree = tree_of(WindowFrameProps {
        on_resize: Some(Handler::from(|_: f32, _: f32| {})),
        ..framing("Clock")
    });
    telar::take_window_commands();
    let (x, y) = corner();
    route(&mut tree, &moved(x, y));
    assert!(
        telar::take_window_commands()
            .contains(&WindowCommand::SetCursor(telar::Cursor::NwseResize))
    );
}

/// A frame that is its window's own leaves resizing to the window system, from its edges and corners, and draws no grip of its own.
#[test]
fn a_window_s_own_frame_is_resized_by_the_window_system_from_its_edges() {
    let mut tree = window(true, true);
    let (x, y) = (299.0, 100.0);
    route(&mut tree, &press(x, y));
    route(&mut tree, &moved(x + 10.0, y));
    assert!(
        asked()
            .iter()
            .any(|command| matches!(command, WindowCommand::DragResize(_)))
    );
}

/// An empty box laid out as `style`, built where the frame places it, that records where it was laid out in `rect`.
fn recording(rect: &Rc<Cell<Option<RwSignal<Rect>>>>, style: fn() -> LayoutStyle) -> Children {
    let rect = rect.clone();
    Children::one(move || {
        let item = StyledContainer::new(style(), |_r| RectStyle::default(), vec![])?;
        rect.set(telar::track_layout(item.layout_node()));
        Ok(box_item(item))
    })
}

/// A leading item takes room in the strip without pushing the title out of it, and a zero body pad gives the body the full width below: an application window, an icon beside its title and content owning everything under the strip, is this frame rather than a second one.
#[test]
fn a_leading_item_and_a_zero_body_pad_reshape_the_frame_without_replacing_it() {
    let laid = |pad: Option<f32>, with_icon: bool| {
        crate::test_support::fresh_layout_runtime();
        let body_rect = Rc::new(Cell::new(None));
        let leading_rect = Rc::new(Cell::new(None));
        let children = recording(&body_rect, || {
            LayoutStyle::new()
                .width(SizeDimension::Percent(1.0))
                .height(40.0)
        });
        let leading = match with_icon {
            true => recording(&leading_rect, || {
                LayoutStyle::new().width(16.0).height(16.0)
            }),
            false => Children::default(),
        };
        let _frame = laid_out(
            WindowFrameProps {
                leading,
                children,
                body_pad: pad,
                ..framing("Files")
            },
            (300.0, 200.0),
        );
        (
            body_rect.get().expect("the body was built").get(),
            leading_rect.get().map(|r: RwSignal<Rect>| r.get()),
        )
    };

    let (flush, icon_rect) = laid(Some(0.0), true);
    assert_eq!(icon_rect.map(|r| r.width), Some(16.0));
    assert_eq!(flush.x, 0.0, "a zero pad leaves the body flush");
    assert_eq!(flush.width, 300.0, "and gives it the whole width");

    let (padded, _) = laid(None, false);
    assert_eq!(
        padded.x,
        crate::shared::gap_lg(ControlSize::Regular),
        "the default pad holds the body off the edge"
    );
}

#[derive(Clone, telar::ThemeTokens)]
#[theme(default(
    on_primary,
    radius,
    spacing,
    icon_size,
    muted,
    scrollbar,
    ink,
    surface_alt,
    border,
    success,
    warning,
    error,
    on_error,
    info,
    highlight_low,
    highlight_med,
    highlight_high
))]
struct PaperTheme {
    primary: Color,
    surface: Color,
}

fn fills(commands: &[telar::DrawCommand]) -> Vec<telar::Paint> {
    commands
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::Rect { style, .. } => style.fill,
            _ => None,
        })
        .collect()
}

fn tree_of(props: WindowFrameProps) -> ComponentList {
    crate::test_support::fresh_layout_runtime();
    ComponentList::new(laid_out(props, (300.0, 200.0)))
}

#[test]
fn a_frame_restyles_on_a_mode_switch_without_being_rebuilt() {
    let light = Color::rgba(1.0, 1.0, 1.0, 1.0);
    let dark = Color::rgba(0.0, 0.0, 0.0, 1.0);
    let frame_light = telar::register_mode("frame-light", move || {
        telar::set_theme(PaperTheme {
            primary: light,
            surface: light,
        })
    });
    let frame_dark = telar::register_mode("frame-dark", move || {
        telar::set_theme(PaperTheme {
            primary: dark,
            surface: dark,
        })
    });
    telar::set_mode(&frame_light);
    let tree = tree_of(framing("Files"));
    assert!(fills(&tree.commands()).contains(&light.into()));

    telar::set_mode(&frame_dark);
    let after = fills(&tree.commands());
    assert!(after.contains(&dark.into()), "the card kept its old color");
    assert!(!after.contains(&light.into()));
}

/// A frame given no paint is drawn in the theme's own: a card in `surface`, a strip in `surface_alt`, square.
#[test]
fn an_unstyled_frame_paints_from_the_theme_roles() {
    let theme = PaperTheme {
        primary: Color::rgba(0.2, 0.3, 0.9, 1.0),
        surface: Color::rgba(0.95, 0.94, 0.9, 1.0),
    };
    telar::set_theme(theme.clone());
    let tree = tree_of(framing("Files"));
    let card = crate::test_support::first_painted(&tree);
    assert_eq!(card.fill, Some(theme.surface.into()));
    assert_eq!(
        card.radius,
        telar::BorderRadius::all(0.0),
        "square unless asked"
    );
    assert!(fills(&tree.commands()).contains(&telar::ThemeTokens::surface_alt(&theme).into()));
}

#[test]
fn the_card_and_the_strip_take_amendments_of_their_own() {
    let card_fill = Color::rgba(0.1, 0.1, 0.1, 0.8);
    let strip_fill = Color::rgba(0.3, 0.2, 0.1, 1.0);
    let tree = tree_of(WindowFrameProps {
        style: Some(Rc::new(move |paint: RectStyle| {
            paint
                .with_fill(card_fill)
                .with_radius(telar::BorderRadius::all(9.0))
        })),
        bar_style: Some(Rc::new(move |paint: RectStyle| paint.with_fill(strip_fill))),
        ..framing("Files")
    });
    let card = crate::test_support::first_painted(&tree);
    assert_eq!(card.fill, Some(card_fill.into()));
    assert_eq!(card.radius, telar::BorderRadius::all(9.0));
    assert!(fills(&tree.commands()).contains(&strip_fill.into()));
}

fn asked() -> Vec<WindowCommand> {
    telar::take_window_commands()
        .into_iter()
        .filter(|command| !matches!(command, WindowCommand::SetCursor(_)))
        .collect()
}

/// A point of the title strip between the title and the controls.
const STRIP: (f64, f64) = (150.0, 12.0);

fn window(moves_window: bool, maximize: bool) -> ComponentList {
    let tree = tree_of(WindowFrameProps {
        moves_window,
        minimize: true,
        maximize,
        ..framing("Files")
    });
    telar::take_window_commands();
    tree
}

fn double_click(tree: &mut ComponentList) {
    let (x, y) = STRIP;
    for count in [1, 2] {
        let count = telar::PressCount::new(count).unwrap();
        route(tree, &telar::testing::counted_press(x, y, count));
        route(tree, &release(x, y));
    }
}

#[test]
fn the_strip_of_a_frame_that_moves_the_window_moves_and_maximizes_it() {
    let mut tree = window(true, true);
    double_click(&mut tree);
    assert_eq!(asked(), [WindowCommand::ToggleMaximize]);

    let (x, y) = STRIP;
    route(&mut tree, &press(x, y));
    route(&mut tree, &moved(x + 20.0, y));
    assert_eq!(asked(), [WindowCommand::Drag]);
}

/// A strip that does not move the window is not its title bar, and a double-click on one never maximizes a window whose frame offers no maximize.
#[test]
fn a_strip_that_is_not_the_window_s_title_bar_leaves_the_window_as_it_is() {
    for (moves_window, maximize) in [(false, true), (true, false)] {
        let mut tree = window(moves_window, maximize);
        double_click(&mut tree);
        assert!(
            asked().is_empty(),
            "moves {moves_window}, maximize {maximize}"
        );
        if !moves_window {
            let (x, y) = STRIP;
            route(&mut tree, &press(x, y));
            route(&mut tree, &moved(x + 20.0, y));
            assert!(asked().is_empty());
        }
    }
}

#[test]
fn closing_the_frame_runs_its_close() {
    let closed = Rc::new(Cell::new(0));
    let count = closed.clone();
    let mut tree = tree_of(WindowFrameProps {
        on_close: Handler::from(move || count.set(count.get() + 1)),
        ..framing("Files")
    });
    let close = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .find(|node| node.role == Role::Button && node.name == "Close")
        .expect("the frame draws a close button")
        .rect;
    let (x, y) = center(close);
    route(&mut tree, &press(x, y));
    route(&mut tree, &release(x, y));
    assert_eq!(closed.get(), 1);
}

/// A frame hands its size to the window controls it builds, so a small frame's close button is a small one.
#[test]
fn the_frame_s_size_reaches_its_window_controls() {
    let close_width = |size: ControlSize| {
        let tree = tree_of(WindowFrameProps {
            size,
            ..framing("Settings")
        });
        telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .find(|node| node.role == Role::Button && node.name == "Close")
            .expect("the frame draws a close button")
            .rect
            .width
    };
    let widths = [ControlSize::Small, ControlSize::Regular, ControlSize::Large].map(close_width);
    assert!(widths[0] < widths[1] && widths[1] < widths[2], "{widths:?}");
}

/// The close button stands as far from the frame's side as from its top, so the corner it sits in reads as one margin.
#[test]
fn the_close_button_stands_as_far_from_the_side_as_from_the_top() {
    for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        let tree = tree_of(WindowFrameProps {
            size,
            ..framing("Files")
        });
        let close = telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .find(|node| node.role == Role::Button && node.name == "Close")
            .expect("the frame draws a close button")
            .rect;
        assert_eq!(300.0 - (close.x + close.width), close.y, "{size:?}");
    }
}
