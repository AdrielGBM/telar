use geometry_core::LayoutGrid;
use layout_core::AvailableSpace;
use reactive_core::signal;
use renderer_core::RectStyle;

use super::*;
use crate::context::reset_layout_runtime;
use crate::{ComponentList, Container, OwnedBuild, StyledContainer, box_item, relayout_if_dirty};

const WINDOW: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 400.0,
    height: 300.0,
};
const PANEL: Size = Size::new(150.0, 140.0);

/// A chip half way down the window, with less than the height of [`PANEL`] above it and below it.
fn chip(x: f32) -> Rect {
    Rect::new(x, 130.0, 40.0, 40.0)
}

fn over(anchor: Rect, direction: Direction) -> Anchoring {
    Anchoring::new(anchor, Side::Above, WINDOW, direction)
}

#[test]
fn a_panel_turns_to_the_other_axis_where_neither_side_of_its_own_holds_it() {
    let turns = over(chip(40.0), Direction::Ltr).or(Side::End).gap(6.0);
    assert_eq!(turns.taken(PANEL), Side::End);
    assert_eq!(turns.place(PANEL), Rect::new(86.0, 80.0, 150.0, 140.0));

    let low = Size::new(150.0, 60.0);
    assert_eq!(turns.taken(low), Side::Above, "what fits above stays there");
    assert_eq!(turns.place(low), Rect::new(40.0, 64.0, 150.0, 60.0));
}

#[test]
fn a_panel_flips_on_its_own_axis_before_it_turns() {
    let high = Rect::new(40.0, 20.0, 40.0, 40.0);
    let turns = over(high, Direction::Ltr).or(Side::End);
    assert_eq!(turns.taken(PANEL), Side::Below);
}

#[test]
fn a_panel_that_turns_takes_the_side_across_where_the_one_named_is_too_small() {
    let turns = over(chip(300.0), Direction::Ltr).or(Side::End);
    assert_eq!(turns.taken(PANEL), Side::Start);
    assert_eq!(turns.place(PANEL).x, 300.0 - PANEL.width);
}

#[test]
fn the_end_a_panel_turns_to_is_the_left_right_to_left() {
    let turns = over(chip(300.0), Direction::Rtl).or(Side::End);
    assert_eq!(turns.taken(PANEL), Side::End);
    assert_eq!(turns.place(PANEL).x, 300.0 - PANEL.width);
}

#[test]
fn a_panel_that_fits_on_no_side_goes_where_the_most_of_it_shows() {
    let tall = Size::new(200.0, 600.0);
    let beside = over(chip(40.0), Direction::Ltr).or(Side::End);
    assert_eq!(beside.taken(tall), Side::End);
    let wide = Size::new(380.0, 150.0);
    assert_eq!(beside.taken(wide), Side::Above);
}

#[test]
fn a_panel_lines_up_as_the_side_it_opened_on_reads_unless_told_how() {
    let turns = over(chip(40.0), Direction::Ltr).or(Side::End);
    let centered = turns.place(PANEL);
    assert_eq!(centered.y + centered.height / 2.0, 150.0);
    let topped = turns.align(Align::Start).place(PANEL);
    assert_eq!(topped.y, 130.0);
}

#[test]
fn a_panel_keeps_the_edge_margin_it_is_given() {
    let corner = Rect::new(380.0, 0.0, 20.0, 20.0);
    for margin in [0.0, 12.0] {
        let placed = Anchoring::new(corner, Side::Below, WINDOW, Direction::Ltr)
            .edge_margin(margin)
            .place(PANEL);
        assert_eq!(placed.x + placed.width, 400.0 - margin);
        let tall = Size::new(100.0, 900.0);
        let capped = Anchoring::new(corner, Side::Below, WINDOW, Direction::Ltr)
            .edge_margin(margin)
            .place(tall);
        assert_eq!(capped.y + capped.height, 300.0 - margin);
    }
}

#[test]
fn the_side_taken_is_the_one_the_panel_is_set_on() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for (x, y) in [(0.0, 0.0), (40.5, 130.0), (200.0, 260.0), (370.0, 90.25)] {
            let anchor = Rect::new(x, y, 30.0, 30.0);
            for side in [Side::Above, Side::Below, Side::Start, Side::End] {
                let or = match side.vertical() {
                    true => Side::Start,
                    false => Side::Below,
                };
                for size in [PANEL, Size::new(390.0, 20.0), Size::new(33.3, 280.0)] {
                    let anchoring = Anchoring::new(anchor, side, WINDOW, direction).or(or);
                    let placed = anchoring.place(size);
                    let clear = match anchoring.taken(size).edge(direction) {
                        ScaffoldPlace::Top => anchor.y - (placed.y + placed.height),
                        ScaffoldPlace::Bottom => placed.y - (anchor.y + anchor.height),
                        ScaffoldPlace::Left => anchor.x - (placed.x + placed.width),
                        _ => placed.x - (anchor.x + anchor.width),
                    };
                    assert!(
                        clear > -1.0,
                        "{side:?} or {or:?} of {anchor:?} for {size:?}, {direction:?}: {placed:?}"
                    );
                }
            }
        }
    }
}

/// A window with a chip at `chip` and, beside it, a panel of a box `held` large, set above the chip or at its end, and what a test reads of them.
struct Scene {
    tree: ComponentList,
    _built: OwnedBuild,
    side: RwSignal<Option<Side>>,
    chip: NodeId,
    held: NodeId,
    panel: NodeId,
}

fn at(rect: Rect) -> LayoutStyle {
    LayoutStyle::new()
        .absolute()
        .inset_start(rect.x)
        .inset_top(rect.y)
        .width(rect.width)
        .height(rect.height)
}

fn sized(size: Size) -> LayoutStyle {
    LayoutStyle::new()
        .width(size.width)
        .height(size.height)
        .shrink(0.0)
}

fn scene(chip: Rect, held: Size) -> Scene {
    reset_layout_runtime();
    crate::set_surface_size(Size::new(WINDOW.width, WINDOW.height));
    let side = signal(None);
    let ((tree, chip, held, panel), built) = OwnedBuild::run(|| {
        let chip = Container::new(at(chip), vec![]).unwrap();
        let held = Container::new(sized(held), vec![]).unwrap();
        let (chip_node, held_node) = (chip.layout_node(), held.layout_node());
        let panel = StyledContainer::new(
            LayoutStyle::column(),
            |_| RectStyle::default(),
            vec![box_item(held)],
        )
        .unwrap()
        .anchored(move || Anchored::new(chip_node, Side::Above).or(Side::End))
        .unwrap()
        .track_side(side)
        .unwrap();
        let panel_node = panel.layout_node();
        let overlay =
            Overlay::click_through(LayoutStyle::new(), || Ok(vec![box_item(panel)])).unwrap();
        let root = Container::new(
            LayoutStyle::column()
                .width(WINDOW.width)
                .height(WINDOW.height),
            vec![box_item(chip), box_item(overlay)],
        )
        .unwrap();
        crate::context::compute_layout(
            root.layout_node(),
            AvailableSpace::Definite(WINDOW.width),
            AvailableSpace::Definite(WINDOW.height),
        )
        .unwrap();
        (ComponentList::new(root), chip_node, held_node, panel_node)
    });
    let scene = Scene {
        tree,
        _built: built,
        side,
        chip,
        held,
        panel,
    };
    scene.settle();
    scene
}

impl Scene {
    fn settle(&self) {
        relayout_if_dirty();
        let _ = self.tree.commands();
    }

    fn drawn(&self) -> Rect {
        crate::visible_rect(self.panel).expect("the panel is drawn")
    }

    fn restyle(&self, node: NodeId, style: LayoutStyle) {
        crate::context::set_layout_style(node, style);
        self.settle();
    }
}

#[test]
fn a_box_tells_which_side_it_is_on_as_its_target_and_its_size_change() {
    let scene = scene(chip(40.0), Size::new(150.0, 60.0));
    assert_eq!(scene.side.peek(), Some(Side::Above));

    scene.restyle(scene.held, sized(PANEL));
    assert_eq!(scene.side.peek(), Some(Side::End));
    assert_eq!(scene.drawn(), Rect::new(80.0, 80.0, 150.0, 140.0));

    scene.restyle(scene.chip, at(Rect::new(40.0, 0.0, 40.0, 40.0)));
    assert_eq!(scene.side.peek(), Some(Side::Below));
    assert_eq!(scene.drawn(), Rect::new(40.0, 40.0, 150.0, 140.0));
}

#[test]
fn a_box_too_large_for_every_side_is_laid_out_in_the_room_of_the_one_it_takes() {
    let scene = scene(chip(40.0), Size::new(200.0, 600.0));
    assert_eq!(scene.side.peek(), Some(Side::End));
    assert_eq!(scene.drawn(), Rect::new(80.0, 4.0, 200.0, 292.0));

    scene.restyle(scene.held, sized(Size::new(380.0, 140.0)));
    assert_eq!(scene.side.peek(), Some(Side::Above));
    assert_eq!(scene.drawn(), Rect::new(16.0, 4.0, 380.0, 126.0));
}

#[test]
fn a_box_as_large_as_its_room_stands_in_it_at_a_fractional_scale() {
    for scale in [1.25, 1.5, 1.75] {
        let step = 1.0 / scale;
        let grid = LayoutGrid::new(step, step).expect("a positive, finite step");
        layout_reactive::set_layout_grid(grid);
        let scene = scene(chip(40.3), Size::new(500.0, 291.7));
        assert_eq!(scene.side.peek(), Some(Side::End), "at {scale}");
        let drawn = scene.drawn();
        assert!(drawn.x >= 80.0, "at {scale}: {drawn:?}");
        assert!(drawn.x + drawn.width <= 398.0, "at {scale}: {drawn:?}");
        drop(scene);
        layout_reactive::set_layout_grid(LayoutGrid::UNIT);
    }
}

#[test]
fn a_box_set_beside_nothing_has_no_side_to_tell() {
    reset_layout_runtime();
    let alone = StyledContainer::new(LayoutStyle::new(), |_| RectStyle::default(), vec![]).unwrap();
    assert!(alone.track_side(signal(None)).is_err());
}
