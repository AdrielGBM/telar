use geometry_core::{LayoutGrid, Size};
use layout_core::LayoutStyle;
use platform_core::{
    ChordModifiers, ConsumedKeys, Event, FocusBoundary, KeyboardConvention, ModifiersState,
    SurfaceConventions,
};

use super::*;
use crate::{
    Container, LayoutItem, LayoutScrollArea, NestedCanvas, SurfaceCanvas, SurfaceEnv, layout_signal,
};

fn cells() -> LayoutGrid {
    LayoutGrid::new(8.0, 16.0).expect("a positive, finite step")
}

fn canvas_on(grid: LayoutGrid) -> (SurfaceCanvas, layout_core::NodeId) {
    let env = SurfaceEnv {
        conventions: SurfaceConventions {
            grid,
            ..SurfaceConventions::default()
        },
        ..SurfaceEnv::default()
    };
    let probe = std::rc::Rc::new(std::cell::Cell::new(None));
    let seen = std::rc::Rc::clone(&probe);
    let canvas = SurfaceCanvas::new_in(Size::new(200.0, 100.0), &env, move || {
        let item = Container::new(LayoutStyle::new().width(20.0).height(20.0), vec![])?;
        seen.set(Some(item.layout_node()));
        let column = Container::new(LayoutStyle::column(), vec![Box::new(item)])?;
        Ok(Box::new(column) as Box<dyn LayoutItem>)
    })
    .unwrap();
    canvas.lay_out(Size::new(200.0, 100.0));
    (canvas, probe.get().expect("the probe was built"))
}

fn laid_out_size(canvas: &SurfaceCanvas, node: layout_core::NodeId) -> (f32, f32) {
    let rect = canvas.with_entered(|| layout_signal(node).expect("a live node").peek());
    (rect.width, rect.height)
}

/// Each surface resolves its tree on its own grid, so a terminal and a window can share a thread and a process.
#[test]
fn two_surfaces_snap_the_same_style_to_their_own_grids() {
    let (terminal, on_cells) = canvas_on(cells());
    let (window, on_pixels) = canvas_on(LayoutGrid::UNIT);

    assert_eq!(laid_out_size(&terminal, on_cells), (24.0, 16.0));
    assert_eq!(laid_out_size(&window, on_pixels), (20.0, 20.0));
    assert_eq!(terminal.with_entered(surface_conventions).grid, cells());
    assert_eq!(
        window.with_entered(surface_conventions).grid,
        LayoutGrid::UNIT
    );
}

#[test]
fn a_surface_reads_back_the_conventions_it_was_put_on() {
    let canvas = SurfaceCanvas::new(Size::new(10.0, 10.0), || {
        Ok(Box::new(Container::new(LayoutStyle::new(), vec![])?) as Box<dyn LayoutItem>)
    })
    .unwrap();
    let conventions = SurfaceConventions {
        grid: cells(),
        keyboard: KeyboardConvention::Mac,
        smooth_wheel: false,
        reserved_keys: ConsumedKeys::character('w').chord(ChordModifiers::CTRL),
        focus_boundary: FocusBoundary::Release,
        reads_elements: true,
        scrolls_content: false,
        selects_text: true,
    };
    canvas.with_entered(|| set_surface_conventions(conventions));
    assert_eq!(canvas.with_entered(surface_conventions), conventions);
    assert_eq!(surface_conventions(), SurfaceConventions::default());
}

fn canvas_with_keyboard(keyboard: KeyboardConvention) -> SurfaceCanvas {
    let env = SurfaceEnv {
        conventions: SurfaceConventions {
            keyboard,
            ..SurfaceConventions::default()
        },
        ..SurfaceEnv::default()
    };
    SurfaceCanvas::new_in(Size::new(10.0, 10.0), &env, || {
        Ok(Box::new(Container::new(LayoutStyle::new(), vec![])?) as Box<dyn LayoutItem>)
    })
    .unwrap()
}

/// The same press is the primary modifier on the surface whose platform has a PC keyboard and not on the one whose platform has a Mac's, both on one thread.
#[test]
fn the_same_press_is_primary_on_one_surface_and_not_on_another() {
    let pc = canvas_with_keyboard(KeyboardConvention::Pc);
    let mac = canvas_with_keyboard(KeyboardConvention::Mac);
    let ctrl = ModifiersState {
        is_ctrl: true,
        ..ModifiersState::default()
    };
    let save = platform_core::Chord::parse("Mod+S").expect("a chord");
    let press = Event::KeyPressed(
        platform_core::KeyPress::typed(platform_core::Key::Char('s')).with_modifiers(ctrl),
    );
    let primary_on = |canvas: &SurfaceCanvas| {
        canvas.with_entered(|| {
            crate::observe_keyboard(&press);
            (
                ctrl.is_primary(platform_core::keyboard_convention()),
                crate::chord_pressed(&save),
            )
        })
    };
    assert_eq!(primary_on(&pc), (true, true));
    assert_eq!(primary_on(&mac), (false, false));
}

fn scrolled(conventions: SurfaceConventions) -> SurfaceCanvas {
    let env = SurfaceEnv {
        conventions,
        ..SurfaceEnv::default()
    };
    let size = Size::new(100.0, 100.0);
    let canvas = SurfaceCanvas::new_in(size, &env, || {
        let style = LayoutStyle::new().width(100.0).height(100.0);
        let area = LayoutScrollArea::new_with(style, |_| {
            let tall = LayoutStyle::new().width(100.0).height(400.0);
            Ok(crate::box_item(Container::new(tall, vec![])?))
        })?;
        Ok(crate::box_item(area))
    })
    .unwrap();
    canvas.lay_out(size);
    canvas.dispatch(&Event::Scrolled {
        x: 50.0,
        y: 50.0,
        delta: platform_core::ScrollDelta::Pixels { x: 0.0, y: -60.0 },
        delivery: platform_core::Delivery::Direct,
    });
    canvas
}

/// How far up a frame draws its content, and where it asks for the content of its scroll to go.
fn moved_and_asked(canvas: &SurfaceCanvas) -> (bool, Option<f32>) {
    let commands = canvas.frame_commands();
    let asked = commands.iter().find_map(|command| match command {
        renderer_core::DrawCommand::PushElement { element } => element.scroll_to.map(|to| to.y),
        _ => None,
    });
    let moved = commands.iter().any(|command| {
        matches!(command, renderer_core::DrawCommand::PushMatrix { transform } if transform.f == -60.0)
    });
    (moved, asked)
}

#[test]
fn a_document_and_a_drawn_surface_on_one_thread_each_scroll_their_own_way() {
    let document = scrolled(SurfaceConventions::default().as_document());
    let drawn = scrolled(SurfaceConventions::default());
    assert_eq!(moved_and_asked(&document), (false, Some(60.0)));
    assert_eq!(moved_and_asked(&drawn), (true, None));
}

#[test]
fn a_canvas_nested_in_a_document_is_part_of_it_and_one_drawn_apart_is_not() {
    let nothing =
        || Ok(Box::new(Container::new(LayoutStyle::new(), vec![])?) as Box<dyn LayoutItem>);
    let _document = on_a_document();
    let size = Size::new(10.0, 10.0);
    let nested = NestedCanvas::new(size, nothing).unwrap();
    let apart = SurfaceCanvas::new(size, nothing).unwrap();
    assert!(nested.with_entered(surface_conventions).reads_elements);
    assert!(!apart.with_entered(surface_conventions).reads_elements);
}
