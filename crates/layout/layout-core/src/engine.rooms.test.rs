use super::*;
use crate::Rooms;

const LOW: Size = Size::new(300.0, 80.0);
const NARROW: Size = Size::new(100.0, 400.0);

/// Words filling 6000 square pixels however wide they are set, on lines 20 px tall.
fn words() -> MeasureFn {
    Box::new(|input: MeasureInput| {
        let area = 6000.0_f32;
        let width = match input.width {
            AvailableSpace::Definite(width) => width,
            AvailableSpace::MinContent => 40.0,
            AvailableSpace::MaxContent => area / 20.0,
        }
        .clamp(40.0, area / 20.0);
        Measured {
            width,
            height: (area / width / 20.0).ceil() * 20.0,
            baseline: None,
            placed: Vec::new(),
        }
    })
}

fn absolute(rooms: Rooms) -> LayoutStyle {
    LayoutStyle::column().absolute().max_size_within(rooms)
}

/// A box of `width` by `height` that may be laid out in either of `rooms`, on a surface larger than both.
fn boxed(rooms: Rooms, width: f32, height: f32) -> (LayoutEngine, NodeId, NodeId) {
    let mut engine = LayoutEngine::new();
    let held = engine
        .new_leaf(LayoutStyle::new().width(width).height(height).shrink(0.0))
        .unwrap();
    let panel = engine.new_container(absolute(rooms), &[held]).unwrap();
    let root = on_a_surface(&mut engine, panel);
    (engine, root, panel)
}

fn on_a_surface(engine: &mut LayoutEngine, panel: NodeId) -> NodeId {
    let surface = LayoutStyle::column().width(800.0).height(600.0);
    let root = engine.new_container(surface, &[panel]).unwrap();
    lay_out(engine, root);
    root
}

fn lay_out(engine: &mut LayoutEngine, root: NodeId) {
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(800.0),
            AvailableSpace::Definite(600.0),
        )
        .unwrap();
}

fn size(engine: &LayoutEngine, node: NodeId) -> (f32, f32) {
    let rect = engine.layout(node).unwrap();
    (rect.width, rect.height)
}

#[test]
fn a_box_that_fits_either_of_its_rooms_is_as_large_as_it_asks_to_be() {
    for (width, height) in [(300.0, 80.0), (100.0, 400.0), (20.0, 20.0)] {
        let (engine, _, panel) = boxed(Rooms::from(LOW).or(NARROW), width, height);
        assert_eq!(size(&engine, panel), (width, height));
    }
}

#[test]
fn a_box_that_fits_neither_room_is_capped_to_the_one_that_shows_the_most_of_it() {
    let rooms = Rooms::from(LOW).or(NARROW);
    let (engine, _, tall) = boxed(rooms, 110.0, 500.0);
    assert_eq!(size(&engine, tall), (100.0, 400.0));
    let (engine, _, wide) = boxed(rooms, 500.0, 90.0);
    assert_eq!(size(&engine, wide), (300.0, 80.0));
}

#[test]
fn what_a_capped_box_holds_is_laid_out_again_in_the_room_it_took() {
    let mut engine = LayoutEngine::new();
    let text = engine
        .new_measured_leaf(LayoutStyle::new(), words())
        .unwrap();
    let rooms = Rooms::from(Size::new(300.0, 5.0)).or(NARROW);
    let panel = engine.new_container(absolute(rooms), &[text]).unwrap();
    on_a_surface(&mut engine, panel);
    assert_eq!(size(&engine, panel), (100.0, 60.0));
    assert_eq!(size(&engine, text), (100.0, 60.0));
}

#[test]
fn a_capped_box_asks_for_its_size_anew_once_what_it_holds_changes() {
    let (mut engine, root, panel) = boxed(Rooms::from(LOW).or(NARROW), 110.0, 500.0);
    let held = engine.children(panel)[0];
    engine
        .set_style(
            held,
            LayoutStyle::new().width(250.0).height(60.0).shrink(0.0),
        )
        .unwrap();
    lay_out(&mut engine, root);
    assert_eq!(size(&engine, panel), (250.0, 60.0));
}

#[test]
fn a_style_declared_again_leaves_a_capped_box_as_it_is() {
    let rooms = Rooms::from(LOW).or(NARROW);
    let (mut engine, _, panel) = boxed(rooms, 110.0, 500.0);
    assert!(!engine.set_style(panel, absolute(rooms)).unwrap());
    let closer = Rooms::from(LOW).or(Size::new(100.0, 300.0));
    assert!(engine.set_style(panel, absolute(closer)).unwrap());
}

#[test]
fn a_document_is_told_the_room_a_box_was_capped_to() {
    let (mut engine, _, panel) = boxed(Rooms::from(LOW).or(NARROW), 110.0, 500.0);
    assert!(engine.take_redirected().contains(&panel));
    let css = engine.css(panel).unwrap().to_string();
    assert!(css.contains("max-width:100px"), "{css}");
    assert!(css.contains("max-height:400px"), "{css}");
}
