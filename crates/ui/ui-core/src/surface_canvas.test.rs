use std::cell::Cell;
use std::rc::Rc;

use geometry_core::{Insets, Rect, Size, Transform};
use layout_core::{LayoutStyle, SizeDimension};
use platform_core::{
    Delivery, Event, Key, ModifiersState, NamedKey, PointerButton, PointerSource, ScrollDelta,
};
use reactive_core::{RwSignal, detached, dispose_owner, effect, owner_scope, signal, with_owner};
use renderer_core::{Color, RectStyle, ShapeStyle};
use ui_tree::{EventResult, RenderNode};

use super::*;
use crate::{Container, LayoutScrollArea, Overlay, StyledContainer, reset_layout_runtime};

fn press(x: f64, y: f64) -> Event {
    Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

fn release(x: f64, y: f64) -> Event {
    Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

fn fill() -> LayoutStyle {
    LayoutStyle::new()
        .width(SizeDimension::Percent(1.0))
        .height(SizeDimension::Percent(1.0))
}

fn counting_scrim(hits: Rc<Cell<u32>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let scrim = Container::new(fill(), vec![])?.on_press(move |_| hits.set(hits.get() + 1));
    Ok(Box::new(Overlay::new(LayoutStyle::new(), || {
        Ok(vec![Box::new(scrim)])
    })?))
}

/// Overlay ids are minted per surface, so the canvas's first overlay and the page's share an id. Content owned by the scope that built the canvas was torn down when that scope was, with the page's world active, and withdrew the page's overlay in place of its own.
#[test]
fn dropping_a_host_withdraws_its_overlays_from_its_own_surface_only() {
    reset_layout_runtime();
    let page_hits = Rc::new(Cell::new(0));
    let _page_overlay = counting_scrim(page_hits.clone()).unwrap();
    crate::set_surface_size(Size::new(100.0, 100.0));
    crate::relayout_if_dirty();

    let component = owner_scope();
    let canvas = SurfaceCanvas::new(Size::new(100.0, 100.0), || {
        counting_scrim(Rc::new(Cell::new(0)))
    })
    .unwrap();
    let component_id = component.id();
    drop(component);
    drop(canvas);
    dispose_owner(component_id);

    crate::dispatch_overlays(&press(10.0, 10.0));
    crate::dispatch_overlays(&release(10.0, 10.0));
    assert_eq!(page_hits.get(), 1, "the page's overlay is still registered");
}

#[test]
fn dispatch_maps_the_pointer_back_through_the_placement() {
    reset_layout_runtime();
    let pressed = signal(0u32);
    let canvas = SurfaceCanvas::new(Size::new(100.0, 100.0), move || {
        let target = StyledContainer::new(
            LayoutStyle::new().width(20.0).height(20.0),
            |_| RectStyle::default().with_fill(Color::BLACK),
            vec![],
        )?
        .on_press(move |_| pressed.set(pressed.get() + 1));
        Ok(Box::new(Container::new(fill(), vec![Box::new(target)])?) as Box<dyn LayoutItem>)
    })
    .unwrap();
    canvas.resize(Size::new(100.0, 100.0));
    let _ = canvas.frame_commands();
    canvas.set_placement(Transform {
        a: 2.0,
        d: 2.0,
        e: 100.0,
        f: 100.0,
        ..Transform::IDENTITY
    });

    canvas.dispatch(&press(30.0, 30.0));
    canvas.dispatch(&release(30.0, 30.0));
    assert_eq!(
        pressed.get(),
        0,
        "the outer point (30, 30) is outside the placed surface"
    );

    canvas.dispatch(&press(130.0, 130.0));
    canvas.dispatch(&release(130.0, 130.0));
    assert_eq!(
        pressed.get(),
        1,
        "(130, 130) lands on the surface's (15, 15)"
    );
}

/// A press handler inside a placed surface reads where the pointer is in the surface's own coordinates, as its boxes are laid out, and the space outside reads its own again after: what a menu opened by a secondary press in a zoomed canvas is placed at.
#[test]
fn the_pointer_reads_in_the_surface_s_own_coordinates_while_an_event_crosses_it() {
    reset_layout_runtime();
    let seen = Rc::new(Cell::new(None));
    let canvas = {
        let seen = seen.clone();
        SurfaceCanvas::new(Size::new(100.0, 100.0), move || {
            let seen = seen.clone();
            let target = StyledContainer::new(
                LayoutStyle::new().width(20.0).height(20.0),
                |_| RectStyle::default().with_fill(Color::BLACK),
                vec![],
            )?
            .on_press(move |_| seen.set(crate::pointer_position()));
            Ok(Box::new(Container::new(fill(), vec![Box::new(target)])?) as Box<dyn LayoutItem>)
        })
        .unwrap()
    };
    canvas.resize(Size::new(100.0, 100.0));
    let _ = canvas.frame_commands();
    canvas.set_placement(Transform {
        a: 2.0,
        d: 2.0,
        e: 100.0,
        f: 100.0,
        ..Transform::IDENTITY
    });

    for event in [press(130.0, 130.0), release(130.0, 130.0)] {
        crate::observe_pointer(&event);
        canvas.dispatch(&event);
    }
    assert_eq!(seen.get(), Some((15.0, 15.0)), "the surface's own point");
    assert_eq!(
        crate::pointer_position(),
        Some((130.0, 130.0)),
        "the space outside reads its own"
    );
}

#[test]
fn content_lives_as_long_as_the_host_and_not_the_scope_it_was_built_in() {
    reset_layout_runtime();
    let source = signal(0u32);
    let seen = Rc::new(Cell::new(0u32));
    let caller = owner_scope();
    let canvas = {
        let seen = seen.clone();
        SurfaceCanvas::new(Size::new(10.0, 10.0), move || {
            effect(move || seen.set(source.get()));
            Ok(Box::new(Container::new(fill(), vec![])?) as Box<dyn LayoutItem>)
        })
        .unwrap()
    };
    let caller_id = caller.id();
    drop(caller);
    dispose_owner(caller_id);

    source.set(3);
    assert_eq!(
        seen.get(),
        3,
        "disposing the caller's scope left the content running"
    );

    drop(canvas);
    source.set(4);
    assert_eq!(seen.get(), 3, "dropping the canvas stopped it");
}

#[test]
fn a_composited_surface_is_clipped_to_where_it_lands() {
    let clip_of = |node: RenderNode| match node {
        RenderNode::Clip { rect, .. } => rect,
        _ => panic!("a composited surface is a clip"),
    };
    let size = Size::new(100.0, 50.0);
    let zoomed = Transform {
        a: 0.5,
        d: 0.5,
        e: 10.0,
        f: 20.0,
        ..Transform::IDENTITY
    };
    assert_eq!(
        clip_of(composite_surface(zoomed, size, [])),
        Rect::new(10.0, 20.0, 50.0, 25.0)
    );
    let mirrored = Transform {
        a: -1.0,
        e: 200.0,
        ..Transform::IDENTITY
    };
    assert_eq!(
        clip_of(composite_surface(mirrored, size, [])),
        Rect::new(100.0, 0.0, 100.0, 50.0)
    );
}

#[test]
fn a_host_routes_overlays_before_its_tree() {
    reset_layout_runtime();
    let behind = signal(0u32);
    let modal_hits = Rc::new(Cell::new(0));
    let canvas = {
        let modal_hits = modal_hits.clone();
        SurfaceCanvas::new(Size::new(100.0, 100.0), move || {
            let page = Container::new(fill(), vec![])?.on_press(move |_| behind.set(1));
            let modal = counting_scrim(modal_hits)?;
            Ok(
                Box::new(Container::new(fill(), vec![Box::new(page), modal])?)
                    as Box<dyn LayoutItem>,
            )
        })
        .unwrap()
    };
    canvas.resize(Size::new(100.0, 100.0));

    assert_eq!(canvas.dispatch(&press(50.0, 50.0)), EventResult::Handled);
    canvas.dispatch(&release(50.0, 50.0));
    assert_eq!(modal_hits.get(), 1);
    assert_eq!(
        behind.get(),
        0,
        "the modal kept the press from the page behind it"
    );
}

#[test]
fn a_canvas_in_an_environment_is_built_in_it() {
    reset_layout_runtime();
    let env = SurfaceEnv {
        mode: Some(theme_core::register_mode("dusk", || {})),
        locale: Some(i18n_core::locale_tag!("ar")),
        direction: Some(Direction::Rtl),
        high_contrast: Some(true),
        safe_area: Insets::new(44.0, 0.0, 34.0, 0.0),
        ..SurfaceEnv::default()
    };
    let built_in = Rc::new(Cell::new(None));
    let seen = Rc::clone(&built_in);
    let canvas = SurfaceCanvas::new_in(Size::new(10.0, 10.0), &env, move || {
        seen.set(Some(SurfaceEnv {
            mode: theme_core::use_mode(),
            locale: i18n_core::peek_locale(),
            direction: Some(crate::peek_direction()),
            high_contrast: preferences_core::high_contrast(),
            safe_area: crate::use_safe_area_insets(),
            ..SurfaceEnv::default()
        }));
        Ok(Box::new(Container::new(fill(), vec![])?) as Box<dyn LayoutItem>)
    })
    .unwrap();
    assert_eq!(built_in.take(), Some(env));
    assert_eq!(canvas.direction(), Some(Direction::Rtl));
    assert_eq!(canvas.safe_area(), Insets::new(44.0, 0.0, 34.0, 0.0));
}

/// A process-wide asset cache first reached during one canvas's build hands out signals every later canvas reads.
#[test]
fn a_cache_first_reached_in_a_canvas_outlives_it() {
    reset_layout_runtime();
    let cached: Rc<Cell<Option<RwSignal<u32>>>> = Rc::new(Cell::new(None));
    let reached = Rc::clone(&cached);
    let first = SurfaceCanvas::new(Size::new(10.0, 10.0), move || {
        let cache = detached(owner_scope).id();
        reached.set(Some(with_owner(Some(cache), || signal(7u32))));
        Ok(Box::new(Container::new(fill(), vec![])?) as Box<dyn LayoutItem>)
    })
    .unwrap();
    let cached = cached.get().expect("the build reached the cache");

    drop(first);

    let read = Rc::new(Cell::new(0u32));
    let seen = Rc::clone(&read);
    let _second = SurfaceCanvas::new(Size::new(10.0, 10.0), move || {
        seen.set(cached.get());
        Ok(Box::new(Container::new(fill(), vec![])?) as Box<dyn LayoutItem>)
    })
    .unwrap();
    assert_eq!(
        read.get(),
        7,
        "another canvas reads what the first one's build cached"
    );
}

fn tab(shift: bool) -> Event {
    Event::KeyPressed {
        key: Key::Named(NamedKey::Tab),
        modifiers: ModifiersState {
            is_shift: shift,
            ..ModifiersState::default()
        },
        unmodified: None,
        delivery: Delivery::Direct,
    }
}

const CANVAS: Size = Size::new(100.0, 100.0);

/// Two 20×20 focusables side by side in the canvas's top-left corner, each telling its signal in `focused` whether it holds focus.
fn two_focusables(
    focused: [RwSignal<bool>; 2],
) -> impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError> {
    move || {
        let boxes = focused
            .map(|focused| {
                StyledContainer::new(
                    LayoutStyle::new().width(20.0).height(20.0),
                    |_| RectStyle::default().with_fill(Color::BLACK),
                    vec![],
                )
                .map(|swatch| {
                    Box::new(swatch.on_focus(move |now| focused.set(now))) as Box<dyn LayoutItem>
                })
            })
            .into_iter()
            .collect::<Result<_, _>>()?;
        Ok(Box::new(Container::new(fill().flex_row(), boxes)?) as Box<dyn LayoutItem>)
    }
}

fn shown(canvas: &SurfaceCanvas) {
    canvas.resize(CANVAS);
    let _ = canvas.frame_commands();
}

fn click(canvas: &SurfaceCanvas, x: f64, y: f64) {
    canvas.dispatch(&press(x, y));
    canvas.dispatch(&release(x, y));
}

fn presses_let_the_keyboard_go(canvas: &SurfaceCanvas, first: RwSignal<bool>) {
    click(canvas, 10.0, 10.0);
    assert!(first.get(), "a press on a focusable takes focus");
    click(canvas, 10.0, 10.0);
    assert!(first.get(), "a press on the focused box keeps it");
    click(canvas, 80.0, 80.0);
    assert!(!canvas.holds_focus(), "a press on nothing clears focus");
}

#[test]
fn tab_with_nothing_focused_enters_a_canvas_from_either_end() {
    reset_layout_runtime();
    let [first, second] = [signal(false), signal(false)];
    let build = two_focusables([first, second]);
    let canvas = SurfaceCanvas::new(CANVAS, build).unwrap();
    shown(&canvas);

    assert_eq!(canvas.dispatch(&tab(false)), EventResult::Handled);
    assert!(first.get(), "Tab from nothing lands on the first focusable");
    canvas.dispatch(&tab(false));
    canvas.dispatch(&tab(false));
    assert!(
        first.get(),
        "Tab past the last focusable wraps round to the first"
    );

    canvas.blur();
    canvas.dispatch(&tab(true));
    assert!(
        second.get(),
        "Shift+Tab from nothing lands on the last focusable"
    );
}

#[test]
fn a_press_on_nothing_lets_a_canvas_keyboard_go() {
    reset_layout_runtime();
    let [first, second] = [signal(false), signal(false)];
    let build = two_focusables([first, second]);
    let canvas = SurfaceCanvas::new(CANVAS, build).unwrap();
    shown(&canvas);
    presses_let_the_keyboard_go(&canvas, first);
}

#[test]
fn a_press_on_nothing_lets_a_nested_canvas_keyboard_go() {
    reset_layout_runtime();
    let [first, second] = [signal(false), signal(false)];
    let build = two_focusables([first, second]);
    let canvas = NestedCanvas::new(CANVAS, build).unwrap();
    shown(&canvas);
    presses_let_the_keyboard_go(&canvas, first);
}

#[test]
fn a_nested_canvas_leaves_tab_from_nothing_to_the_tree_around_and_steps_out_past_its_ends() {
    reset_layout_runtime();
    let [first, second] = [signal(false), signal(false)];
    let build = two_focusables([first, second]);
    let canvas = NestedCanvas::new(CANVAS, build).unwrap();
    shown(&canvas);

    assert_eq!(canvas.dispatch(&tab(false)), EventResult::Ignored);
    assert!(
        !canvas.holds_focus(),
        "Tab with nothing focused is the tree around's to move"
    );

    assert!(
        canvas.arrive(false),
        "focus arriving from the stop around lands inside"
    );
    assert!(first.get());
    assert!(!canvas.tab(&tab(false)), "Tab walks the focusables inside");
    assert!(second.get());
    assert!(canvas.tab(&tab(false)), "Tab past the last steps out");
    assert!(!canvas.holds_focus(), "and leaves nothing focused inside");
}

#[test]
fn a_standalone_canvas_takes_the_boundary_its_environment_states_and_a_nested_one_always_releases()
{
    reset_layout_runtime();
    let leaves_at_the_last_stop = |canvas: &SurfaceCanvas| {
        shown(canvas);
        canvas.with_entered(|| {
            crate::focus::focus_previous();
            crate::focus::tab_leaves().forward
        })
    };
    let [first, second] = [signal(false), signal(false)];
    let release = SurfaceEnv {
        conventions: platform_core::SurfaceConventions {
            focus_boundary: FocusBoundary::Release,
            ..platform_core::SurfaceConventions::default()
        },
        ..SurfaceEnv::default()
    };
    let releasing =
        SurfaceCanvas::new_in(CANVAS, &release, two_focusables([first, second])).unwrap();
    assert!(leaves_at_the_last_stop(&releasing));

    let wrapping = SurfaceCanvas::new(CANVAS, two_focusables([first, second])).unwrap();
    assert!(!leaves_at_the_last_stop(&wrapping));

    let nested = NestedCanvas::new(CANVAS, two_focusables([first, second])).unwrap();
    assert!(leaves_at_the_last_stop(&nested));
}

/// How many times each of `count` texts, every one in a box that declares a color for what it holds, is asked for its style while a canvas of them is built.
fn styles_read_per_text(count: u32) -> f32 {
    let read = Rc::new(Cell::new(0));
    let boxes = |read: &Rc<Cell<u32>>| -> Result<Box<dyn LayoutItem>, LayoutError> {
        let one = |_| -> Result<Box<dyn LayoutItem>, LayoutError> {
            let read = Rc::clone(read);
            let words = crate::Text::declaring(
                || "words".to_owned(),
                LayoutStyle::new(),
                move |inherited| {
                    read.set(read.get() + 1);
                    inherited
                },
            )?;
            let held = Container::new(LayoutStyle::new(), vec![Box::new(words)])?;
            let black = || renderer_core::Declared::default().with_color(Color::BLACK);
            Ok(Box::new(held.declaring(black)))
        };
        let held = (0..count).map(one).collect::<Result<_, _>>()?;
        Ok(Box::new(Container::new(fill(), held)?))
    };
    let _canvas = SurfaceCanvas::new(Size::new(100.0, 100.0), || boxes(&read)).unwrap();
    read.get() as f32 / count as f32
}

#[test]
fn a_text_of_a_long_canvas_is_styled_as_few_times_as_one_of_a_short_one() {
    reset_layout_runtime();
    assert_eq!(styles_read_per_text(200), styles_read_per_text(5));
}

#[test]
fn an_effect_that_sizes_a_canvas_does_not_size_it_again_as_what_it_holds_scrolls() {
    reset_layout_runtime();
    let offset = signal(0.0);
    let canvas = Rc::new(
        SurfaceCanvas::new(CANVAS, || {
            let long = Container::new(LayoutStyle::new().width(50.0).height(900.0), vec![])?;
            let scroll = LayoutScrollArea::new_keeping(fill(), (signal(0.0), offset), |_| {
                Ok(Box::new(long))
            })?;
            Ok(Box::new(scroll))
        })
        .unwrap(),
    );
    let (size, sized) = (signal(CANVAS), Rc::new(Cell::new(0)));
    let (driven, times) = (canvas.clone(), sized.clone());
    effect(move || {
        driven.resize(size.get());
        times.set(times.get() + 1);
    });

    canvas.dispatch(&Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -40.0 },
        x: 10.0,
        y: 10.0,
        delivery: Delivery::Direct,
    });
    canvas.relayout_if_dirty();
    assert_eq!(offset.get(), 40.0);
    assert_eq!(sized.get(), 1);

    size.set(Size::new(80.0, 80.0));
    assert_eq!((canvas.size(), sized.get()), (Size::new(80.0, 80.0), 2));
}
