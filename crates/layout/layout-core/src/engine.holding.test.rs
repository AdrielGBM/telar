use super::*;
use std::cell::RefCell;
use std::rc::Rc;

/// A paragraph that sets each box it holds after the last on one line, starting a new line below the tallest box where the next would not fit, and remembers the boxes it was last given.
fn paragraph(heard: Rc<RefCell<Vec<HeldBox>>>) -> MeasureFn {
    Box::new(move |input: MeasureInput| {
        *heard.borrow_mut() = input.held.to_vec();
        let room = match input.width {
            AvailableSpace::Definite(width) => width,
            AvailableSpace::MinContent => 0.0,
            AvailableSpace::MaxContent => f32::INFINITY,
        };
        let (mut x, mut top, mut line, mut widest) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
        let mut placed = Vec::new();
        for held in input.held {
            if x > 0.0 && x + held.width > room {
                top += line;
                (x, line) = (0.0, 0.0);
            }
            placed.push(Some((x, top)));
            x += held.width;
            widest = widest.max(x);
            line = line.max(held.height);
        }
        Measured {
            width: widest,
            height: top + line,
            baseline: input.placing.then_some(line),
            placed: if input.placing { placed } else { Vec::new() },
        }
    })
}

fn lay_out(engine: &mut LayoutEngine, root: NodeId, width: f32) {
    engine
        .compute_layout(
            root,
            AvailableSpace::Definite(width),
            AvailableSpace::MaxContent,
        )
        .unwrap();
}

#[test]
fn a_measured_node_places_the_boxes_it_holds_where_its_measure_says() {
    let mut engine = LayoutEngine::new();
    let heard = Rc::default();
    let text = engine
        .new_measured_leaf(LayoutStyle::new(), paragraph(Rc::clone(&heard)))
        .unwrap();
    let first = engine
        .new_leaf(LayoutStyle::new().width(60.0).height(20.0))
        .unwrap();
    let second = engine
        .new_leaf(LayoutStyle::new().width(60.0).height(30.0))
        .unwrap();
    engine.set_children(text, &[first, second]).unwrap();
    lay_out(&mut engine, text, 100.0);
    let (first, second) = (
        engine.layout(first).unwrap(),
        engine.layout(second).unwrap(),
    );
    assert_eq!(first.y, 0.0);
    assert!(
        second.y >= first.y + first.height,
        "the second box did not fit beside the first, so it is on the next line"
    );
    assert_eq!(engine.layout(text).unwrap().height, 50.0);
    assert_eq!(heard.borrow().len(), 2);
}

#[test]
fn a_held_box_is_as_wide_as_what_it_holds_rather_than_the_room() {
    let mut engine = LayoutEngine::new();
    let heard: Rc<RefCell<Vec<HeldBox>>> = Rc::default();
    let text = engine
        .new_measured_leaf(LayoutStyle::new(), paragraph(Rc::clone(&heard)))
        .unwrap();
    let label = engine
        .new_leaf(LayoutStyle::new().width(40.0).height(10.0))
        .unwrap();
    let button = engine
        .new_container(LayoutStyle::row().padding_all(4.0), &[label])
        .unwrap();
    engine.set_children(text, &[button]).unwrap();
    lay_out(&mut engine, text, 300.0);
    assert_eq!(engine.layout(button).unwrap().width, 48.0);
    assert_eq!(heard.borrow()[0].width, 48.0);
}

#[test]
fn a_held_box_takes_all_the_room_the_margins_around_the_text_leave() {
    let mut engine = LayoutEngine::new();
    let label = |engine: &mut LayoutEngine| {
        engine
            .new_leaf(
                LayoutStyle::new()
                    .width(140.0)
                    .height(10.0)
                    .flex_shrink(0.0),
            )
            .unwrap()
    };
    let labels = [label(&mut engine), label(&mut engine)];
    let wrapping = engine
        .new_container(LayoutStyle::row().flex_wrap(), &labels)
        .unwrap();
    let text = engine
        .new_measured_leaf(
            LayoutStyle::new()
                .margin_inline_start(20.0)
                .margin_inline_end(20.0),
            paragraph(Rc::default()),
        )
        .unwrap();
    engine.set_children(text, &[wrapping]).unwrap();
    let column = engine
        .new_container(
            LayoutStyle::column().align_items(crate::style::AlignItems::FLEX_START),
            &[text],
        )
        .unwrap();
    lay_out(&mut engine, column, 300.0);
    assert_eq!(engine.layout(wrapping).unwrap().width, 260.0);
}

#[test]
fn a_held_box_stands_on_the_baseline_of_the_text_inside_it() {
    let mut engine = LayoutEngine::new();
    let heard: Rc<RefCell<Vec<HeldBox>>> = Rc::default();
    let inner = Rc::default();
    let text = engine
        .new_measured_leaf(LayoutStyle::new(), paragraph(Rc::clone(&heard)))
        .unwrap();
    let label = engine
        .new_measured_leaf(LayoutStyle::new(), paragraph(Rc::clone(&inner)))
        .unwrap();
    let glyphs = engine
        .new_leaf(LayoutStyle::new().width(30.0).height(12.0))
        .unwrap();
    engine.set_children(label, &[glyphs]).unwrap();
    let button = engine
        .new_container(LayoutStyle::row().padding_all(4.0), &[label])
        .unwrap();
    engine.set_children(text, &[button]).unwrap();
    lay_out(&mut engine, text, 300.0);
    assert_eq!(
        heard.borrow()[0].baseline,
        16.0,
        "the box's baseline is its label's, below the padding above it"
    );
}

#[test]
fn a_held_box_the_measure_leaves_out_is_hidden() {
    let mut engine = LayoutEngine::new();
    let text = engine
        .new_measured_leaf(
            LayoutStyle::new(),
            Box::new(|input: MeasureInput| Measured {
                width: 10.0,
                height: 10.0,
                baseline: None,
                placed: vec![None; input.held.len()],
            }),
        )
        .unwrap();
    let held = engine
        .new_leaf(LayoutStyle::new().width(60.0).height(20.0))
        .unwrap();
    engine.set_children(text, &[held]).unwrap();
    lay_out(&mut engine, text, 100.0);
    let rect = engine.layout(held).unwrap();
    assert_eq!((rect.width, rect.height), (0.0, 0.0));
}

#[test]
fn a_held_box_is_declared_inline_on_the_baseline_and_one_set_elsewhere_is_not() {
    let mut engine = LayoutEngine::new();
    let text = engine
        .new_measured_leaf(LayoutStyle::new(), paragraph(Rc::default()))
        .unwrap();
    let button = engine.new_container(LayoutStyle::row(), &[]).unwrap();
    let css = |engine: &LayoutEngine| {
        engine
            .declared_css(button, engine.surface_size(), engine.grid())
            .unwrap()
            .into_string()
    };
    assert!(css(&engine).starts_with("display:flex;"));
    engine.set_children(text, &[button]).unwrap();
    assert!(engine.take_redirected().contains(&button));
    let held = css(&engine);
    assert!(held.starts_with("display:inline-flex;"), "{held}");
    assert!(held.contains("vertical-align:baseline;"), "{held}");
}
