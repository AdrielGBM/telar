use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{Scoped, center, moved, press, release, route};
use telar::{
    AvailableSpace, Children, Color, ComponentList, ControlSize, Handler, LayoutItem, LayoutStyle,
    ReadSignal, Rect, RectStyle, Role, RwSignal, ShapeStyle, Size, SizeDimension, StyledContainer,
    WindowCommand, box_item, compute_layout,
};

use crate::chrome::window_frame::window_frame::{MIN_FRAME_SIZE, WindowFrameProps, window_frame};

fn panel() -> Children {
    Children::one(|| {
        Ok(box_item(StyledContainer::new(
            LayoutStyle::new().width(100.0).height(40.0),
            |_r| RectStyle::default(),
            vec![],
        )?))
    })
}

/// A frame titled `title` round [`panel`], whose close does nothing and that lays no handles of its own.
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

/// Where a press lands on the corner of a frame laid out `width` by `height` whose body's edges resize it: the corner of the card, where the two edge handles meet.
fn corner_at(width: f32, height: f32) -> (f64, f64) {
    let reach = crate::ResizableTokens::current().thickness() / 2.0;
    ((width - reach) as f64, (height - reach) as f64)
}

/// A frame of [`framing`] whose edge handles write into `surface`.
fn sized(surface: RwSignal<Size>) -> WindowFrameProps {
    WindowFrameProps::props()
        .title("Settings")
        .on_close(|| {})
        .children(panel())
        .surface_size(surface)
        .build()
}

/// The corner grows the surface by how far the pointer traveled from where it took hold, never jumping the corner to the pointer, and never below the smallest a frame asks to become.
#[test]
fn the_corner_resizes_by_the_distance_dragged_not_to_the_pointer() {
    crate::test_support::fresh_layout_runtime();
    let surface = telar::signal(Size::new(400.0, 300.0));
    let mut tree = ComponentList::new(laid_out(sized(surface), (400.0, 300.0)));
    let (x, y) = corner_at(400.0, 300.0);
    route(&mut tree, &press(x, y));
    route(&mut tree, &moved(x + 60.0, y + 40.0));
    assert_eq!(surface.get(), Size::new(460.0, 340.0));
    route(&mut tree, &moved(x - 1_000.0, y - 1_000.0));
    assert_eq!(
        surface.get(),
        Size::new(MIN_FRAME_SIZE.0, MIN_FRAME_SIZE.1),
        "a frame is never dragged to nothing"
    );
    route(&mut tree, &release(x - 1_000.0, y - 1_000.0));
}

/// Escape during a drag of the corner puts the surface back at the size it had before the drag, as every resize handle does.
#[test]
fn escape_puts_the_surface_back_as_it_was_before_the_drag() {
    crate::test_support::fresh_layout_runtime();
    let surface = telar::signal(Size::new(400.0, 300.0));
    let mut tree = ComponentList::new(laid_out(sized(surface), (400.0, 300.0)));
    let (x, y) = corner_at(400.0, 300.0);
    route(&mut tree, &press(x, y));
    route(&mut tree, &moved(x + 30.0, y + 30.0));
    assert_eq!(surface.get(), Size::new(430.0, 330.0));
    route(&mut tree, &telar::testing::named(telar::NamedKey::Escape));
    assert_eq!(surface.get(), Size::new(400.0, 300.0));
}

/// A body sized to fill the window, which will not shrink below its content, still leaves the corner where the surface's is, where a pointer finds it.
#[test]
fn the_corner_stays_inside_a_window_whose_body_wants_all_of_it() {
    crate::test_support::fresh_layout_runtime();
    const SURFACE: (f32, f32) = (920.0, 680.0);
    let hungry = Children::one(|| {
        Ok(box_item(StyledContainer::new(
            LayoutStyle::new().width(600.0).height(SURFACE.1),
            |_r| RectStyle::default(),
            vec![],
        )?))
    });
    let surface = telar::signal(Size::new(SURFACE.0, SURFACE.1));
    let props = WindowFrameProps {
        children: hungry,
        ..sized(surface)
    };
    let mut tree = ComponentList::new(laid_out(props, SURFACE));
    let (x, y) = corner_at(SURFACE.0, SURFACE.1);
    route(&mut tree, &press(x, y));
    route(&mut tree, &moved(x + 40.0, y + 30.0));
    assert_eq!(
        surface.get(),
        Size::new(SURFACE.0 + 40.0, SURFACE.1 + 30.0),
        "nothing at the window's bottom-right corner answered a drag"
    );
}

#[test]
fn edge_handles_are_laid_only_for_a_frame_that_can_be_resized() {
    let splitters = |props: WindowFrameProps| {
        let tree = tree_of(props);
        let read = telar::inspect::snapshot(&tree.commands());
        read.iter()
            .filter(|node| node.role == Role::Splitter)
            .count()
    };
    assert_eq!(splitters(framing("Clock")), 0);
    assert_eq!(
        splitters(sized(telar::signal(Size::new(300.0, 200.0)))),
        2,
        "the body's inline-end and bottom edges"
    );
}

#[test]
fn the_pointer_over_the_corner_says_it_resizes_both_ways() {
    let mut tree = tree_of(sized(telar::signal(Size::new(300.0, 200.0))));
    telar::backend::take_window_commands();
    let (x, y) = corner_at(300.0, 200.0);
    route(&mut tree, &moved(x, y));
    assert!(
        telar::backend::take_window_commands()
            .contains(&WindowCommand::SetCursor(telar::Cursor::NwseResize))
    );
}

/// A frame that is its window's own leaves resizing to the window system, from its edges and corners, and lays no handles of its own.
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
fn recording(rect: &Rc<Cell<Option<ReadSignal<Rect>>>>, style: fn() -> LayoutStyle) -> Children {
    let rect = rect.clone();
    Children::one(move || {
        let item = StyledContainer::new(style(), |_r| RectStyle::default(), vec![])?;
        rect.set(telar::layout_signal(item.layout_node()));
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
        let _frame = telar::testing::scoped(|| {
            laid_out(
                WindowFrameProps {
                    leading,
                    children,
                    body_pad: pad,
                    ..framing("Files")
                },
                (300.0, 200.0),
            )
        });
        (
            body_rect.get().expect("the body was built").get(),
            leading_rect.get().map(|r: ReadSignal<Rect>| r.get()),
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

fn tree_of(props: WindowFrameProps) -> Scoped<ComponentList> {
    crate::test_support::fresh_layout_runtime();
    telar::testing::scoped(|| ComponentList::new(laid_out(props, (300.0, 200.0))))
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
        style: Some(telar::Handler::from(
            move |paint: RectStyle, _: telar::Rect| {
                paint
                    .with_fill(card_fill)
                    .with_radius(telar::BorderRadius::all(9.0))
            },
        )),
        bar_style: Some(telar::Handler::from(
            move |paint: RectStyle, _: telar::Rect| paint.with_fill(strip_fill),
        )),
        ..framing("Files")
    });
    let card = crate::test_support::first_painted(&tree);
    assert_eq!(card.fill, Some(card_fill.into()));
    assert_eq!(card.radius, telar::BorderRadius::all(9.0));
    assert!(fills(&tree.commands()).contains(&strip_fill.into()));
}

fn asked() -> Vec<WindowCommand> {
    telar::backend::take_window_commands()
        .into_iter()
        .filter(|command| !matches!(command, WindowCommand::SetCursor(_)))
        .collect()
}

/// A point of the title strip between the title and the controls.
const STRIP: (f64, f64) = (150.0, 12.0);

fn window(moves_window: bool, maximize: bool) -> Scoped<ComponentList> {
    let tree = tree_of(WindowFrameProps {
        moves_window,
        minimize_button: true,
        maximize_button: maximize,
        ..framing("Files")
    });
    telar::backend::take_window_commands();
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
