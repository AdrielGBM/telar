use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{Scoped, counted_press, hold, moved, named, press, release, scoped};
use telar::{
    Axis, Component, ComponentList, Delivery, Event, Handler, LayoutItem, NamedKey, PressCount,
    Text, focus,
};

use telar::{
    Accessible, BorderRadius, Children, Direction, LayoutStyle, ReadSignal, Rect, RectStyle, Role,
    RwSignal, ShapeStyle, StyledContainer, box_item, signal,
};

use crate::layout::split_pane::split_pane::{
    PaneLimit, PaneSize, SizedPane, SplitPaneProps, SplitPaneTokens, SplitRegion, bar_thickness,
    split_pane,
};
use crate::shared;

fn main(orientation: Axis, rect: Rect) -> f32 {
    match orientation {
        Axis::Horizontal => rect.width,
        Axis::Vertical => rect.height,
    }
}

fn along(orientation: Axis, x: f32, y: f32) -> f32 {
    match orientation {
        Axis::Horizontal => x,
        Axis::Vertical => y,
    }
}

const WIDTH: f32 = 600.0;
const HEIGHT: f32 = 300.0;

fn labeled(label: &'static str) -> Children {
    Children::one(move || {
        let text = Text::declaring(move || label.to_string(), LayoutStyle::new(), |t| t)?;
        Ok(box_item(text))
    })
}

fn panes() -> [Children; 2] {
    [labeled("first"), labeled("second")]
}

struct Split {
    item: Box<dyn LayoutItem>,
    root: ReadSignal<Rect>,
    direction: Axis,
    bar: f32,
}

impl Split {
    fn build(props: SplitPaneProps) -> Scoped<Self> {
        Self::holding(props, panes())
    }

    fn holding(props: SplitPaneProps, panes: [Children; 2]) -> Scoped<Self> {
        Self::held_as(props, panes, |split| split)
    }

    fn held_as<T>(
        props: SplitPaneProps,
        [first, second]: [Children; 2],
        hold: impl FnOnce(Self) -> T,
    ) -> Scoped<T> {
        crate::test_support::fresh_layout_runtime();
        telar::testing::reset_keyboard();
        focus::clear();
        let direction = props.orientation;
        scoped(|| {
            let item = split_pane(SplitPaneProps {
                first,
                second,
                ..props
            })
            .unwrap();
            let node = item.layout_node();
            let root = telar::layout_signal(node).unwrap();
            telar::testing::lay_out(node, WIDTH, HEIGHT);
            hold(Self {
                item,
                root,
                direction,
                bar: bar_thickness(),
            })
        })
    }

    fn mounted(self) -> ComponentList {
        ComponentList::new(self.item)
    }

    /// Two clicks at `(x, y)`, the second press counted as the second of the run.
    fn double_click(&mut self, x: f64, y: f64) {
        for count in [PressCount::ONE, PressCount::TWO] {
            self.item.on_event(&counted_press(x, y, count));
            self.item.on_event(&release(x, y));
        }
    }

    fn applied(&self) -> f32 {
        focus::exposed()
            .iter()
            .find(|e| e.role == Role::Splitter)
            .and_then(|e| e.value.as_ref().and_then(telar::Value::reading))
            .map_or(f32::NAN, |value| value.now() as f32)
    }

    fn bar_center(&self) -> (f64, f64) {
        let bar = splitter_rect();
        (
            (bar.x + bar.width / 2.0) as f64,
            (bar.y + bar.height / 2.0) as f64,
        )
    }

    fn across(&self, offset: f64) -> (f64, f64) {
        let (x, y) = self.bar_center();
        match self.direction {
            Axis::Horizontal => (x + offset, y),
            Axis::Vertical => (x, y + offset),
        }
    }

    fn drag_by(&mut self, by: f64) {
        self.drag_from(0.0, by);
    }

    fn drag_from(&mut self, offset: f64, by: f64) {
        let (x, y) = self.across(offset);
        let (to_x, to_y) = self.across(offset + by);
        self.item.on_event(&press(x, y));
        self.item.on_event(&moved(to_x, to_y));
        self.item.on_event(&release(to_x, to_y));
    }

    fn key(&mut self, key: NamedKey) {
        self.item.on_event(&named(key));
    }
}

fn props(size: RwSignal<f32>) -> SplitPaneProps {
    SplitPaneProps::props()
        .pane_size(PaneSize::Px(size.into()))
        .build()
}

#[test]
fn the_first_pane_takes_the_bound_size() {
    let size = signal(200.0f32);
    let split = Split::build(props(size));
    assert_eq!(split.applied(), 200.0);
}

#[test]
fn dragging_the_splitter_resizes_the_first_pane() {
    let size = signal(200.0f32);
    let mut split = Split::build(props(size));
    split.drag_by(60.0);
    assert_eq!(size.get(), 260.0);
}

#[test]
fn dragging_past_the_limits_clamps_to_them() {
    let size = signal(200.0f32);
    let mut split = Split::build(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .min(PaneLimit::Px(150.0))
            .max(PaneLimit::Px(320.0))
            .collapsible(false)
            .build(),
    );
    split.drag_by(500.0);
    assert_eq!(size.get(), 320.0);
    split.drag_by(-900.0);
    assert_eq!(size.get(), 150.0);
}

#[test]
fn fractions_bound_the_size_by_the_whole_split() {
    let size = signal(200.0f32);
    let mut split = Split::build(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .min(PaneLimit::Fraction(0.25))
            .max(PaneLimit::Fraction(0.5))
            .collapsible(false)
            .build(),
    );
    split.drag_by(800.0);
    assert_eq!(size.get(), 300.0);
    split.drag_by(-800.0);
    assert_eq!(size.get(), 150.0);
}

fn shared_out(share: RwSignal<f32>) -> SplitPaneProps {
    SplitPaneProps::props()
        .pane_size(PaneSize::Fraction(share.into()))
        .min(PaneLimit::Fraction(0.25))
        .max(PaneLimit::Fraction(0.75))
        .collapsible(false)
        .build()
}

#[test]
fn a_pane_bound_as_a_share_takes_that_share_and_reads_in_percent() {
    let share = signal(0.5f32);
    let split = Split::build(shared_out(share));
    assert_eq!(split.applied(), 50.0);
}

#[test]
fn dragging_a_pane_bound_as_a_share_writes_its_share() {
    let share = signal(0.5f32);
    let mut split = Split::build(shared_out(share));
    split.drag_by(60.0);
    assert_eq!(share.get(), 360.0 / WIDTH);
    split.drag_by(-900.0);
    assert_eq!(share.get(), 0.25);
}

#[test]
fn a_pane_bound_as_a_share_keeps_it_when_the_split_is_resized() {
    let share = signal(0.5f32);
    let mut split = Split::build(shared_out(share));
    telar::testing::lay_out(split.item.layout_node(), 1000.0, HEIGHT);
    assert_eq!(split.applied(), 50.0);
    split.drag_by(100.0);
    assert_eq!(share.get(), 0.6);
}

#[test]
fn keys_move_a_pane_bound_as_a_share_in_px_and_write_its_share() {
    let share = signal(0.5f32);
    let mut split = Split::build(SplitPaneProps {
        step: 30.0,
        ..shared_out(share)
    });
    focus::focus_next();
    hold(false, false);
    split.key(NamedKey::ArrowRight);
    assert_eq!(share.get(), 330.0 / WIDTH);
    split.key(NamedKey::End);
    assert_eq!(share.get(), 0.75);
    split.key(NamedKey::Home);
    assert_eq!(share.get(), 0.25);
}

#[test]
fn limits_that_no_pane_can_keep_to_are_refused() {
    crate::test_support::fresh_layout_runtime();
    let built = |props: SplitPaneProps| split_pane(props).is_ok();
    assert!(!built(
        SplitPaneProps::props()
            .min(PaneLimit::Px(300.0))
            .max(PaneLimit::Px(200.0))
            .build()
    ));
    assert!(!built(
        SplitPaneProps::props()
            .max(PaneLimit::Fraction(1.5))
            .build()
    ));
    assert!(!built(SplitPaneProps::props().step(0.0).build()));
    assert!(built(
        SplitPaneProps::props()
            .min(PaneLimit::Px(300.0))
            .max(PaneLimit::Fraction(0.2))
            .build()
    ));
}

#[test]
fn escape_during_a_drag_restores_the_size() {
    let size = signal(200.0f32);
    let mut laid = Split::held_as(props(size), panes(), |split| {
        (split.bar_center(), split.mounted())
    });
    let ((x, y), tree) = &mut *laid;
    telar::testing::route(tree, &press(*x, *y));
    telar::testing::route(tree, &moved(*x + 40.0, *y));
    assert_eq!(size.get(), 240.0);
    telar::testing::route(tree, &named(NamedKey::Escape));
    assert_eq!(size.get(), 200.0);
}

fn snapping(size: RwSignal<f32>, collapsed: RwSignal<bool>) -> SplitPaneProps {
    SplitPaneProps::props()
        .pane_size(PaneSize::Px(size.into()))
        .collapsed(collapsed)
        .min(PaneLimit::Px(160.0))
        .build()
}

#[test]
fn a_drag_past_halfway_below_the_least_size_collapses_the_pane_keeping_its_size() {
    let (size, collapsed) = (signal(200.0f32), signal(false));
    let mut split = Split::build(snapping(size, collapsed));
    split.drag_by(-130.0);
    assert!(collapsed.get());
    assert_eq!(
        size.get(),
        200.0,
        "opening it again brings back the size it had"
    );
}

#[test]
fn a_drag_short_of_halfway_stops_at_the_least_size() {
    let (size, collapsed) = (signal(200.0f32), signal(false));
    let mut split = Split::build(snapping(size, collapsed));
    split.drag_by(-110.0);
    assert!(!collapsed.get());
    assert_eq!(size.get(), 160.0);
}

#[test]
fn dragging_a_collapsed_pane_back_past_halfway_opens_it_at_the_least_size() {
    let (size, collapsed) = (signal(300.0f32), signal(true));
    let mut split = Split::build(snapping(size, collapsed));
    split.drag_by(100.0);
    assert!(!collapsed.get());
    assert_eq!(size.get(), 160.0);
}

#[test]
fn a_pane_that_does_not_collapse_is_never_shut_by_a_drag() {
    let (size, collapsed) = (signal(200.0f32), signal(false));
    let mut props = snapping(size, collapsed);
    props.collapsible = false;
    let mut split = Split::build(props);
    split.drag_by(-190.0);
    assert!(!collapsed.get());
    assert_eq!(size.get(), 160.0);
}

#[test]
fn escape_during_a_drag_that_shut_the_pane_opens_it_again() {
    let (size, collapsed) = (signal(200.0f32), signal(false));
    let mut laid = Split::held_as(snapping(size, collapsed), panes(), |split| {
        (split.bar_center(), split.mounted())
    });
    let ((x, y), tree) = &mut *laid;
    telar::testing::route(tree, &press(*x, *y));
    telar::testing::route(tree, &moved(*x - 130.0, *y));
    assert!(collapsed.get());
    telar::testing::route(tree, &named(NamedKey::Escape));
    assert!(!collapsed.get());
    assert_eq!(size.get(), 200.0);
}

#[test]
fn a_double_click_collapses_and_restores_the_first_pane() {
    let size = signal(200.0f32);
    let collapsed = signal(false);
    let mut split = Split::build(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .collapsed(collapsed)
            .build(),
    );
    let (x, y) = split.bar_center();
    split.double_click(x, y);
    assert!(collapsed.get());
    assert_eq!(size.get(), 200.0, "the size to restore is kept");

    split.double_click(x, y);
    assert!(!collapsed.get());
}

#[test]
fn a_collapsible_off_pane_ignores_double_clicks() {
    let size = signal(200.0f32);
    let collapsed = signal(false);
    let mut split = Split::build(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .collapsed(collapsed)
            .collapsible(false)
            .build(),
    );
    let (x, y) = split.bar_center();
    split.double_click(x, y);
    assert!(!collapsed.get());
}

#[test]
fn arrows_step_the_size_and_shift_steps_further() {
    let size = signal(200.0f32);
    let mut split = Split::build(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .step(10.0)
            .build(),
    );
    focus::focus_next();

    hold(false, false);
    split.key(NamedKey::ArrowRight);
    assert_eq!(size.get(), 210.0);
    split.key(NamedKey::ArrowLeft);
    split.key(NamedKey::ArrowLeft);
    assert_eq!(size.get(), 190.0);

    hold(true, false);
    split.key(NamedKey::ArrowRight);
    assert_eq!(size.get(), 190.0 + 10.0 * telar::COARSE_STEP);
    hold(false, false);
}

/// Inside a box that reads left to right, a right-to-left surface leaves the first pane on the left, so Right widens it.
#[test]
fn right_widens_the_first_pane_inside_a_box_reading_left_to_right() {
    telar::set_direction(Direction::Rtl);
    crate::test_support::fresh_layout_runtime();
    telar::testing::reset_keyboard();
    focus::clear();
    let size = signal(200.0f32);
    let split = split_pane(SplitPaneProps {
        first: labeled("first"),
        second: labeled("second"),
        ..SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .step(10.0)
            .build()
    })
    .unwrap();
    let mut island = telar::Container::new(LayoutStyle::new(), vec![split])
        .unwrap()
        .dir(Direction::Ltr);
    telar::testing::lay_out(island.layout_node(), WIDTH, HEIGHT);
    focus::focus_next();
    island.on_event(&named(NamedKey::ArrowRight));
    telar::set_direction(Direction::Ltr);
    assert_eq!(size.get(), 210.0);
}

#[test]
fn home_and_end_go_to_the_limits() {
    let size = signal(200.0f32);
    let mut split = Split::build(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .min(PaneLimit::Px(120.0))
            .max(PaneLimit::Px(400.0))
            .build(),
    );
    focus::focus_next();
    split.key(NamedKey::End);
    assert_eq!(size.get(), 400.0);
    split.key(NamedKey::Home);
    assert_eq!(size.get(), 120.0);
}

#[test]
fn enter_toggles_the_collapse() {
    let collapsed = signal(false);
    let mut split = Split::build(SplitPaneProps::props().collapsed(collapsed).build());
    focus::focus_next();
    split.key(NamedKey::Enter);
    assert!(collapsed.get());
    split.key(NamedKey::Enter);
    assert!(!collapsed.get());
}

#[test]
fn an_arrow_on_a_collapsed_pane_reopens_it() {
    let size = signal(200.0f32);
    let collapsed = signal(true);
    let mut split = Split::build(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .collapsed(collapsed)
            .build(),
    );
    focus::focus_next();
    split.key(NamedKey::ArrowRight);
    assert!(!collapsed.get());
    assert_eq!(size.get(), 200.0);
}

#[test]
fn the_bound_size_moves_the_pane_when_the_caller_sets_it() {
    let size = signal(200.0f32);
    let split = Split::build(props(size));
    size.set(320.0);
    telar::testing::lay_out(split.item.layout_node(), WIDTH, HEIGHT);
    assert_eq!(split.applied(), 320.0);
}

#[test]
fn the_collapsed_pane_has_no_extent() {
    let collapsed = signal(true);
    let split = Split::build(SplitPaneProps::props().collapsed(collapsed).build());
    assert_eq!(split.applied(), 0.0);
}

#[test]
fn an_unbound_split_owns_its_size() {
    let mut split = Split::build(SplitPaneProps::props().build());
    assert_eq!(split.applied(), 240.0);
    split.drag_by(20.0);
}

#[test]
fn a_stacked_split_drags_along_the_vertical_axis() {
    let size = signal(100.0f32);
    let mut split = Split::build(
        SplitPaneProps::props()
            .orientation(Axis::Vertical)
            .pane_size(PaneSize::Px(size.into()))
            .build(),
    );
    let (x, y) = split.bar_center();
    split.item.on_event(&press(x, y));
    split.item.on_event(&moved(x, y + 30.0));
    split.item.on_event(&release(x, y + 30.0));
    assert_eq!(size.get(), 130.0);
}

#[test]
fn the_splitter_reports_its_value_and_orientation() {
    let size = signal(200.0f32);
    let split = Split::build(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .min(PaneLimit::Px(100.0))
            .max(PaneLimit::Px(400.0))
            .build(),
    );
    let exposed = focus::exposed();
    let splitter = exposed
        .iter()
        .find(|e| e.role == Role::Splitter)
        .expect("the splitter is exposed");
    let value = splitter
        .value
        .as_ref()
        .and_then(telar::Value::reading)
        .expect("it carries a value");
    assert_eq!(
        (value.now(), value.min(), value.max()),
        (200.0, 100.0, 400.0)
    );
    assert_eq!(splitter.orientation, Some(Axis::Vertical));
    drop(split);
}

#[test]
fn a_stacked_splitter_is_a_horizontal_bar() {
    let _split = Split::build(SplitPaneProps::props().orientation(Axis::Vertical).build());
    let exposed = focus::exposed();
    let splitter = exposed.iter().find(|e| e.role == Role::Splitter).unwrap();
    assert_eq!(splitter.orientation, Some(Axis::Horizontal));
}

/// What a reader calls the splitter of a split built from `props`.
fn splitter_name(props: SplitPaneProps) -> String {
    let tree = Split::held_as(props, panes(), Split::mounted);
    let nodes = telar::inspect::snapshot(&tree.commands());
    nodes
        .iter()
        .find(|node| node.role == Role::Splitter)
        .map(|node| node.name.clone())
        .expect("the splitter is announced")
}

#[test]
fn the_splitter_is_named_resize_unless_told_otherwise() {
    telar::set_locale(telar::locale_tag!("en"));
    assert_eq!(splitter_name(SplitPaneProps::props().build()), "Resize");
    assert_eq!(
        splitter_name(SplitPaneProps::props().label("Sidebar width").build()),
        "Sidebar width"
    );
}

fn second(size: RwSignal<f32>, direction: Axis) -> SplitPaneProps {
    SplitPaneProps::props()
        .orientation(direction)
        .sized(SizedPane::Second)
        .pane_size(PaneSize::Px(size.into()))
        .build()
}

#[test]
fn a_sized_second_pane_takes_the_bound_size() {
    let size = signal(200.0f32);
    let split = Split::build(second(size, Axis::Horizontal));
    assert_eq!(split.applied(), 200.0);
    size.set(260.0);
    telar::testing::lay_out(split.item.layout_node(), WIDTH, HEIGHT);
    assert_eq!(split.applied(), 260.0);
}

#[test]
fn dragging_toward_a_sized_second_pane_shrinks_it() {
    let size = signal(200.0f32);
    let mut split = Split::build(second(size, Axis::Horizontal));
    split.drag_by(60.0);
    assert_eq!(size.get(), 140.0);
    telar::testing::lay_out(split.item.layout_node(), WIDTH, HEIGHT);
    split.drag_by(-100.0);
    assert_eq!(size.get(), 240.0);
}

#[test]
fn a_sized_bottom_pane_grows_as_the_splitter_rises() {
    let size = signal(100.0f32);
    let mut split = Split::build(second(size, Axis::Vertical));
    focus::focus_next();
    hold(false, false);
    split.key(NamedKey::ArrowUp);
    assert_eq!(size.get(), 116.0);
    split.key(NamedKey::ArrowDown);
    split.key(NamedKey::ArrowDown);
    assert_eq!(size.get(), 84.0);
}

#[test]
fn fractions_bound_a_sized_second_pane_by_the_whole_split() {
    let size = signal(200.0f32);
    let mut split = Split::build(
        SplitPaneProps::props()
            .sized(SizedPane::Second)
            .pane_size(PaneSize::Px(size.into()))
            .min(PaneLimit::Px(160.0))
            .max(PaneLimit::Fraction(0.6))
            .collapsible(false)
            .build(),
    );
    split.drag_by(-900.0);
    assert_eq!(size.get(), WIDTH * 0.6);
    split.drag_by(900.0);
    assert_eq!(size.get(), 160.0);
}

#[test]
fn a_collapsed_second_pane_has_no_extent() {
    let collapsed = signal(true);
    let split = Split::build(
        SplitPaneProps::props()
            .sized(SizedPane::Second)
            .collapsed(collapsed)
            .build(),
    );
    assert_eq!(split.applied(), 0.0);
}

#[test]
fn a_collapsed_pane_takes_its_controls_out_of_the_tab_order() {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    let collapsed = signal(true);
    let control = || {
        Children::one(|| {
            let control =
                StyledContainer::new(LayoutStyle::new(), |_| RectStyle::default(), vec![])?
                    .stop(Role::Button);
            Ok(box_item(control))
        })
    };
    let item = split_pane(
        SplitPaneProps::props()
            .collapsed(collapsed)
            .first(control())
            .second(control())
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(item.layout_node(), WIDTH, HEIGHT);
    focus::focus_next();
    let first = focus::exposed()
        .into_iter()
        .find(|e| Some(e.id) == focus::current())
        .map(|e| e.role);
    assert_eq!(first, Some(Role::Splitter));
}

fn splitter_rect() -> Rect {
    let node = focus::exposed()
        .iter()
        .find(|e| e.role == Role::Splitter)
        .expect("the splitter is exposed")
        .node;
    telar::layout_signal(node).unwrap().get()
}

/// Just inside the far edge of the grab strip, measured from the middle of the gap: over a pane, not over the gap.
fn grab_edge() -> f64 {
    (bar_thickness() * 0.75) as f64
}

fn sized(direction: Axis, size: RwSignal<f32>) -> SplitPaneProps {
    SplitPaneProps::props()
        .orientation(direction)
        .pane_size(PaneSize::Px(size.into()))
        .collapsible(false)
        .build()
}

#[derive(Default)]
struct Heard {
    presses: Cell<u32>,
    wheels: Cell<u32>,
    laid: Cell<Option<ReadSignal<Rect>>>,
}

fn heard() -> [Rc<Heard>; 2] {
    [Rc::new(Heard::default()), Rc::new(Heard::default())]
}

/// Each pane filled by a box that counts the presses and the wheel turns it hears.
fn listening(heard: &[Rc<Heard>; 2]) -> [Children; 2] {
    filled(heard, true)
}

/// Each pane filled by a box that counts the wheel turns it hears and takes no press, as a pane of text that only scrolls does.
fn scrolling(heard: &[Rc<Heard>; 2]) -> [Children; 2] {
    filled(heard, false)
}

fn filled(heard: &[Rc<Heard>; 2], pressed: bool) -> [Children; 2] {
    heard.clone().map(|pane| {
        Children::one(move || {
            let (pressed_pane, wheeled) = (pane.clone(), pane.clone());
            let fill = StyledContainer::new(
                LayoutStyle::new().grow(1.0),
                |_| RectStyle::default(),
                vec![],
            )?
            .on_scroll(move |_, _| wheeled.wheels.set(wheeled.wheels.get() + 1));
            let fill = match pressed {
                true => {
                    fill.on_press(move |_| pressed_pane.presses.set(pressed_pane.presses.get() + 1))
                }
                false => fill,
            };
            pane.laid.set(telar::layout_signal(fill.layout_node()));
            Ok(box_item(fill))
        })
    })
}

#[test]
fn the_thin_bar_alone_divides_the_panes() {
    for direction in [Axis::Horizontal, Axis::Vertical] {
        divided_by_the_thin_bar_alone(direction);
    }
}

fn divided_by_the_thin_bar_alone(direction: Axis) {
    let panes = heard();
    let split = Split::holding(sized(direction, signal(200.0)), listening(&panes));
    let bar = splitter_rect();
    assert_eq!(main(direction, bar), bar_thickness());
    assert_eq!(along(direction, bar.x, bar.y), 200.0);
    let second = panes[1]
        .laid
        .get()
        .expect("the second pane is laid out")
        .get();
    assert_eq!(
        along(direction, second.x, second.y),
        200.0 + bar_thickness(),
        "the second pane starts where the bar ends"
    );
    let range = focus::exposed()
        .iter()
        .find(|e| e.role == Role::Splitter)
        .and_then(|e| e.value.as_ref().and_then(telar::Value::reading))
        .map(|value| value.max() as f32);
    assert_eq!(
        range,
        Some(main(direction, split.root.get()) - bar_thickness()),
        "the pane may take all but the bar"
    );
}

#[test]
fn past_the_grab_strip_the_pane_takes_the_press() {
    for direction in [Axis::Horizontal, Axis::Vertical] {
        past_the_strip_the_pane_takes_the_press(direction);
    }
}

fn past_the_strip_the_pane_takes_the_press(direction: Axis) {
    let panes = heard();
    let mut laid = Split::held_as(
        sized(direction, signal(200.0)),
        listening(&panes),
        |split| {
            let reach = (bar_thickness() / 2.0).max((telar::MIN_TARGET - bar_thickness()) / 2.0);
            let past = f64::from(bar_thickness() / 2.0 + reach + 1.0);
            let points: Vec<_> = [-1.0, 1.0]
                .into_iter()
                .map(|side| split.across(side * past))
                .collect();
            (points, split.mounted())
        },
    );
    let (points, tree) = &mut *laid;
    for (pane, &(x, y)) in panes.iter().zip(points.iter()) {
        telar::testing::route(tree, &press(x, y));
        telar::testing::route(tree, &release(x, y));
        assert_eq!(
            pane.presses.get(),
            1,
            "past the strip, what the pane keeps at its edge takes the press"
        );
    }
}

/// A reader is told the splitter stands where the pointer grabs it: the gap and half a gap over each pane, or the minimum target where that is wider.
#[test]
fn a_reader_is_told_the_splitter_s_grab_area() {
    for direction in [Axis::Horizontal, Axis::Vertical] {
        let tree = Split::held_as(sized(direction, signal(200.0)), panes(), Split::mounted);
        let told = telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .find(|node| node.role == Role::Splitter)
            .expect("the splitter is announced")
            .rect;
        let grab = (bar_thickness() * 2.0).max(telar::MIN_TARGET);
        assert_eq!(main(direction, told), grab, "{direction:?}: {told:?}");
    }
}

/// Each pane filled by a button that reaches the gap, so the splitter has a target against each of its sides.
fn buttons() -> [Children; 2] {
    ["Files", "Editor"].map(|name| {
        Children::one(move || {
            let button = StyledContainer::new(
                LayoutStyle::new().grow(1.0),
                |_| RectStyle::default(),
                vec![],
            )?
            .stop(Role::Button)
            .on_press(|_| {})
            .a11y_label(move || name);
            Ok(box_item(button))
        })
    })
}

/// Buttons filling the panes keep every point of their own rects, so the splitter between them is found across the gap alone: a reader is told as much and the target-size check reports it.
#[test]
fn a_splitter_boxed_in_by_buttons_filling_the_panes_is_reported_too_small() {
    for direction in [Axis::Horizontal, Axis::Vertical] {
        let tree = Split::held_as(sized(direction, signal(200.0)), buttons(), Split::mounted);
        let commands = tree.commands();
        let told = telar::inspect::snapshot(&commands)
            .into_iter()
            .find(|node| node.role == Role::Splitter)
            .expect("the splitter is announced")
            .rect;
        assert!(
            (main(direction, told) - bar_thickness()).abs() < 0.01,
            "{direction:?}: told {told:?} across a gap of {}",
            bar_thickness()
        );
        let small: Vec<_> = telar::inspect::audit(&commands, None)
            .violations
            .into_iter()
            .filter(|violation| violation.rule == telar::inspect::a11y::Rule::TargetSize)
            .collect();
        assert_eq!(small.len(), 1, "{direction:?}: {small:?}");
    }
}

#[test]
fn a_drag_lights_a_rule_in_the_middle_of_the_gap_as_every_resize_handle_does() {
    for divider in [true, false] {
        let mut laid = Split::held_as(
            SplitPaneProps::props()
                .pane_size(PaneSize::Px(signal(200.0).into()))
                .divider(divider)
                .build(),
            panes(),
            |split| (split.bar_center(), split.mounted()),
        );
        let ((x, y), tree) = &mut *laid;
        let at_rest = divider.then(|| shared::border().into());
        assert_eq!(rule_fill(tree), at_rest, "at rest");
        telar::testing::route(tree, &press(*x, *y));
        telar::testing::route(tree, &moved(*x + 20.0, *y));
        assert_eq!(rule_fill(tree), Some(shared::ink().into()), "while dragged");
        telar::testing::route(tree, &release(*x + 20.0, *y));
        assert_eq!(rule_fill(tree), at_rest, "let go");
    }
}

/// A pointer only crossing the gap on its way elsewhere lights nothing: the rule lights once it rests there as long as a handle waits, and goes as it leaves.
#[test]
fn the_rule_lights_once_the_pointer_rests_on_the_gap() {
    let mut laid = Split::held_as(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(signal(200.0).into()))
            .divider(false)
            .build(),
        panes(),
        |split| (split.bar_center(), split.mounted()),
    );
    let ((x, y), tree) = &mut *laid;
    telar::testing::route(tree, &moved(*x, *y));
    assert_eq!(rule_fill(tree), None, "the pointer only arrived");
    telar::testing::advance_time(crate::HoverTokens::current().light_delay());
    assert_eq!(rule_fill(tree), Some(shared::ink().into()), "it rested");
    telar::testing::route(tree, &moved(*x + 100.0, *y));
    assert_eq!(rule_fill(tree), None, "it left");
}

fn rule_fill(tree: &telar::ComponentList) -> Option<telar::Paint> {
    tree.commands().iter().find_map(|command| match command {
        telar::DrawCommand::Rect { rect, style }
            if rect.width == crate::ResizableTokens::current().rule_width() =>
        {
            style.fill
        }
        _ => None,
    })
}

#[test]
fn dragging_from_either_edge_of_the_grab_area_resizes() {
    for direction in [Axis::Horizontal, Axis::Vertical] {
        drags_from_either_edge_of_the_grab_area(direction);
    }
}

fn drags_from_either_edge_of_the_grab_area(direction: Axis) {
    let size = signal(200.0f32);
    let mut split = Split::build(sized(direction, size));
    split.drag_from(-grab_edge(), 40.0);
    assert_eq!(size.get(), 240.0, "from the edge over the first pane");
    telar::testing::lay_out(split.item.layout_node(), WIDTH, HEIGHT);
    split.drag_from(grab_edge(), 40.0);
    assert_eq!(size.get(), 280.0, "from the edge over the second pane");
}

#[test]
fn the_grab_area_takes_the_press_but_not_the_wheel_from_a_pane_that_only_scrolls() {
    for direction in [Axis::Horizontal, Axis::Vertical] {
        takes_the_press_but_not_the_wheel(direction);
    }
}

fn takes_the_press_but_not_the_wheel(direction: Axis) {
    let size = signal(200.0f32);
    let panes = heard();
    let mut split = Split::holding(sized(direction, size), scrolling(&panes));
    for (pane, side) in panes.iter().zip([-1.0, 1.0]) {
        focus::clear();
        let (x, y) = split.across(side * grab_edge());
        split.item.on_event(&telar::Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: 0.0, y: -40.0 },
            x,
            y,
            delivery: Delivery::Direct,
        });
        assert_eq!(
            pane.wheels.get(),
            1,
            "{side}: the pane under the grab area scrolls"
        );
        split.item.on_event(&press(x, y));
        split.item.on_event(&release(x, y));
        assert!(
            focus::current().is_some(),
            "{side}: the press focused the splitter"
        );
    }
    assert_eq!(size.get(), 200.0);
}

#[test]
fn a_pane_that_takes_a_press_keeps_it_inside_the_grab_area() {
    for direction in [Axis::Horizontal, Axis::Vertical] {
        let panes = heard();
        let mut split = Split::holding(sized(direction, signal(200.0)), listening(&panes));
        focus::clear();
        for (pane, side) in panes.iter().zip([-1.0, 1.0]) {
            let (x, y) = split.across(side * grab_edge());
            split.item.on_event(&press(x, y));
            split.item.on_event(&release(x, y));
            assert_eq!(
                pane.presses.get(),
                1,
                "{direction:?} {side}: the pane keeps the press"
            );
        }
        assert!(
            focus::current().is_none(),
            "{direction:?}: the splitter took none"
        );
    }
}

const SPLITS: [(Axis, SizedPane); 4] = [
    (Axis::Horizontal, SizedPane::First),
    (Axis::Horizontal, SizedPane::Second),
    (Axis::Vertical, SizedPane::First),
    (Axis::Vertical, SizedPane::Second),
];

fn in_region(
    direction: Axis,
    sized: SizedPane,
    size: RwSignal<f32>,
    collapsed: RwSignal<bool>,
) -> SplitPaneProps {
    SplitPaneProps::props()
        .orientation(direction)
        .sized(sized)
        .pane_size(PaneSize::Px(size.into()))
        .collapsed(collapsed)
        .region(SplitRegion::new(Role::Main, "Workspace"))
        .build()
}

/// Each text drawn and the splitter, in draw order, with whether it is drawn inside the main landmark.
fn inside_main(commands: &[telar::DrawCommand]) -> Vec<(String, bool)> {
    let mut open = Vec::new();
    let mut drawn = Vec::new();
    for command in commands {
        match command {
            telar::DrawCommand::PushElement { element } => {
                if element.semantics.role == Role::Splitter {
                    drawn.push(("splitter".to_string(), open.contains(&Role::Main)));
                }
                open.push(element.semantics.role.clone());
            }
            telar::DrawCommand::PopElement => {
                open.pop();
            }
            telar::DrawCommand::Text { text, .. } => {
                drawn.push((text.to_string(), open.contains(&Role::Main)));
            }
            _ => {}
        }
    }
    drawn
}

#[test]
fn a_region_holds_the_pane_that_takes_the_rest_and_the_splitter() {
    for (direction, sized) in SPLITS {
        let tree = Split::held_as(
            in_region(direction, sized, signal(200.0), signal(false)),
            panes(),
            Split::mounted,
        );
        let rest_first = sized == SizedPane::Second;
        let expected = [
            ("first".to_string(), rest_first),
            ("splitter".to_string(), true),
            ("second".to_string(), !rest_first),
        ];
        assert_eq!(
            inside_main(&tree.commands()),
            expected,
            "{direction:?} {sized:?}"
        );
        let named = telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .any(|node| node.role == Role::Main && node.name == "Workspace");
        assert!(
            named,
            "{direction:?} {sized:?}: the region is announced by its name"
        );
    }
}

#[test]
fn a_region_leaves_the_panes_where_they_were() {
    for (direction, sized) in SPLITS {
        let split = Split::build(in_region(direction, sized, signal(200.0), signal(false)));
        assert_eq!(split.applied(), 200.0, "{direction:?} {sized:?}");
        let bar = splitter_rect();
        let start = match sized {
            SizedPane::First => 200.0,
            SizedPane::Second => main(direction, split.root.get()) - 200.0 - bar_thickness(),
        };
        assert_eq!(
            along(direction, bar.x, bar.y),
            start,
            "{direction:?} {sized:?}"
        );
        assert_eq!(main(direction, bar), bar_thickness());
    }
}

#[test]
fn the_splitter_stays_in_the_region_and_reopens_a_collapsed_pane() {
    for (direction, sized) in SPLITS {
        let collapsed = signal(true);
        let mut laid = Split::held_as(
            in_region(direction, sized, signal(200.0), collapsed),
            panes(),
            |split| (split.applied(), split.mounted()),
        );
        let (applied, tree) = &mut *laid;
        assert_eq!(*applied, 0.0, "{direction:?} {sized:?}");
        let drawn = inside_main(&tree.commands());
        assert!(
            drawn.contains(&("splitter".to_string(), true)),
            "{direction:?} {sized:?}: {drawn:?}"
        );
        focus::focus_next();
        telar::testing::route(tree, &named(NamedKey::Enter));
        assert!(!collapsed.get(), "{direction:?} {sized:?}");
    }
}

/// The middle of the splitter's bar, and the point `offset` px from it across the bar, toward the end of the split.
fn across_bar(direction: Axis, offset: f64) -> (f64, f64) {
    let bar = splitter_rect();
    let (x, y) = (
        (bar.x + bar.width / 2.0) as f64,
        (bar.y + bar.height / 2.0) as f64,
    );
    match direction {
        Axis::Horizontal => (x + offset, y),
        Axis::Vertical => (x, y + offset),
    }
}

/// Every split, in a region, dragged from just inside each edge of the grab area and wheeled there: over a pane that only scrolls, the sized pane outside the region included, the splitter takes the press and the pane still takes the wheel.
fn grabbed_from_either_edge_in_a_region(direction: Axis, sized: SizedPane) {
    let size = signal(200.0f32);
    let panes = heard();
    let mut split = Split::holding(
        in_region(direction, sized, size, signal(false)),
        scrolling(&panes),
    );
    let before = match inverted(direction) {
        true => &panes[1],
        false => &panes[0],
    };
    let after = match inverted(direction) {
        true => &panes[0],
        false => &panes[1],
    };
    let reading = if inverted(direction) { -1.0 } else { 1.0 };
    let grows = toward_end(sized) * reading * 40.0;
    for (side, pane) in [(-1.0, before), (1.0, after)] {
        let from = size.get();
        let (x, y) = across_bar(direction, side * grab_edge());
        split.item.on_event(&telar::Event::Scrolled {
            delta: telar::ScrollDelta::Pixels { x: 0.0, y: -40.0 },
            x,
            y,
            delivery: Delivery::Direct,
        });
        assert_eq!(
            pane.wheels.get(),
            1,
            "{direction:?} {sized:?} {side}: the pane under the grab area scrolls"
        );
        let (to_x, to_y) = across_bar(direction, side * grab_edge() + 40.0);
        split.item.on_event(&press(x, y));
        split.item.on_event(&moved(to_x, to_y));
        split.item.on_event(&release(to_x, to_y));
        assert_eq!(
            size.get(),
            from + grows,
            "{direction:?} {sized:?} {side}: the splitter took the press"
        );
        telar::testing::lay_out(split.item.layout_node(), WIDTH, HEIGHT);
    }
}

#[test]
fn a_splitter_in_a_region_is_grabbed_from_either_edge() {
    for (direction, sized) in SPLITS {
        grabbed_from_either_edge_in_a_region(direction, sized);
    }
}

#[test]
fn a_splitter_in_a_region_is_grabbed_from_either_edge_right_to_left() {
    telar::set_direction(Direction::Rtl);
    for sized in [SizedPane::First, SizedPane::Second] {
        grabbed_from_either_edge_in_a_region(Axis::Horizontal, sized);
    }
    telar::set_direction(Direction::Ltr);
}

#[derive(Clone, Default)]
struct Plain {
    splits: Option<SplitPaneTokens>,
}

impl telar::ThemeTokens for Plain {
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(splits) = &self.splits {
            extensions.insert(splits.clone());
        }
    }
}

fn bar_paint(style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>) -> (Rect, RectStyle) {
    let mut props = SplitPaneProps::props().build();
    props.style = style;
    Split::held_as(props, panes(), Split::mounted)
        .commands()
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::Rect { rect, style } if style.fill.is_some() => {
                Some((*rect, **style))
            }
            _ => None,
        })
        .expect("the rule paints")
}

#[test]
fn the_rule_is_a_pill_as_wide_as_every_handle_s_and_never_wider_than_its_gap() {
    telar::set_theme(Plain::default());
    let (bar, style) = bar_paint(None);
    assert_eq!(
        bar.width,
        crate::metrics::gap_sm(telar::ControlSize::Regular) / 2.0
    );
    assert_eq!(style.radius, BorderRadius::all(bar.width / 2.0));

    telar::set_theme(Plain {
        splits: Some(SplitPaneTokens {
            thickness: Some(1.0),
        }),
    });
    let (bar, style) = bar_paint(None);
    assert_eq!(bar.width, 1.0);
    assert_eq!(
        style.radius,
        BorderRadius::all(bar.width / 2.0),
        "a pill however thin"
    );
}

#[test]
fn a_hairline_gap_is_still_grabbed_beside_it() {
    telar::set_theme(Plain {
        splits: Some(SplitPaneTokens {
            thickness: Some(1.0),
        }),
    });
    let size = signal(200.0f32);
    let mut split = Split::build(props(size));
    assert_eq!(split.bar, 1.0);
    split.drag_from(grab_edge(), 30.0);
    assert_eq!(size.get(), 230.0);
}

#[test]
fn a_style_amendment_reshapes_the_bar() {
    telar::set_theme(Plain::default());
    let tint = |s: RectStyle, _: telar::Rect| s.with_fill(telar::Color::rgb(0.9, 0.1, 0.1));
    let (_, style) = bar_paint(Some(tint.into()));
    assert_eq!(
        style.fill.map(|f| f.solid_color()),
        Some(telar::Color::rgb(0.9, 0.1, 0.1))
    );
}

/// A pane collapsed to a size keeps that much of itself, such as a panel's strip of tabs, and its own size waits to come back.
#[test]
fn a_pane_collapsed_to_a_size_keeps_that_much() {
    let size = signal(200.0f32);
    let collapsed = signal(true);
    let split = Split::build(
        SplitPaneProps::props()
            .pane_size(PaneSize::Px(size.into()))
            .collapsed(collapsed)
            .collapsed_size(40.0)
            .build(),
    );
    assert_eq!(split.applied(), 40.0);
    collapsed.set(false);
    telar::relayout_if_dirty();
    assert_eq!(split.applied(), 200.0);
}

/// Whether the panes of a split laid out along `orientation` read from the right, as a row does in a right-to-left language.
fn inverted(orientation: Axis) -> bool {
    orientation == Axis::Horizontal && telar::peek_direction() == Direction::Rtl
}

/// Which way the sized pane grows as the splitter moves toward the end of the split.
fn toward_end(sized: SizedPane) -> f32 {
    match sized {
        SizedPane::First => 1.0,
        SizedPane::Second => -1.0,
    }
}

/// Between rounded panes the rule keeps the panes' corner radius from each end of the gap, so it runs along the straights of their edges rather than past their curves.
#[test]
fn the_rule_between_rounded_panes_stops_short_of_their_curves() {
    let radius = 10.0;
    for direction in [Axis::Horizontal, Axis::Vertical] {
        let laid = Split::held_as(
            SplitPaneProps::props()
                .orientation(direction)
                .pane_size(PaneSize::Px(signal(200.0).into()))
                .divider(true)
                .radius(radius)
                .build(),
            panes(),
            |split| (split.root, split.mounted()),
        );
        let (root, tree) = &*laid;
        let root = root.get();
        let rule = tree
            .commands()
            .iter()
            .find_map(|command| match command {
                telar::DrawCommand::Rect { rect, style }
                    if style.fill == Some(crate::ResizableTokens::current().rule().into()) =>
                {
                    Some(*rect)
                }
                _ => None,
            })
            .expect("the rule is drawn");
        let (from, length, span) = match direction {
            Axis::Horizontal => (rule.y - root.y, rule.height, root.height),
            Axis::Vertical => (rule.x - root.x, rule.width, root.width),
        };
        assert_eq!(from, radius, "{direction:?}");
        assert_eq!(length, span - 2.0 * radius, "{direction:?}");
    }
}

/// A drag is one commit of the caller's transaction and a key step another, each in the unit the transaction holds the size in, and a drag given up is none.
#[test]
fn every_resize_is_one_commit_of_the_transaction() {
    let commits: Rc<std::cell::RefCell<Vec<(f32, f32)>>> = Rc::default();
    let share = signal(0.5f32);
    let (sink, made) = (Rc::clone(&commits), Rc::new(Cell::new(None)));
    let _owner = scoped(|| {
        let transaction = telar::Transaction::new(share)
            .on_commit(move |before, after| sink.borrow_mut().push((*before, *after)));
        made.set(Some(transaction));
    });
    let transaction = made.get().expect("the transaction was made");
    let props = SplitPaneProps::props()
        .transaction(PaneSize::Fraction(transaction))
        .build();
    let mut laid = Split::held_as(props, panes(), |split| {
        (split.bar_center(), split.mounted())
    });
    let ((x, y), tree) = &mut *laid;
    let mut stroke = |last: Event| {
        telar::testing::route(tree, &press(*x, *y));
        telar::testing::route(tree, &moved(*x + 10.0, *y));
        telar::testing::route(tree, &moved(*x + 40.0, *y));
        telar::testing::route(tree, &last);
        telar::testing::route(tree, &release(*x + 40.0, *y));
    };
    stroke(named(NamedKey::Escape));
    assert!(commits.borrow().is_empty());
    assert_eq!(share.get(), 0.5);

    stroke(moved(*x + 40.0, *y));
    let dragged = share.get();
    assert!(dragged > 0.5 && dragged < 1.0, "{dragged}");
    assert_eq!(*commits.borrow(), [(0.5, dragged)]);

    telar::testing::route(tree, &named(NamedKey::ArrowLeft));
    assert_eq!(commits.borrow().len(), 2);
}
