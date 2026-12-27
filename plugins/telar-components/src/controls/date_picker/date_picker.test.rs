use telar::testing::{Scoped, lay_out, press, release, route, scoped};
use telar::{AccessNode, ComponentList, Role, focus, relayout_if_dirty, signal};
use telar_i18n::Date;

use crate::{DatePickerProps, date_picker};

struct Mounted {
    tree: Scoped<ComponentList>,
}

impl Mounted {
    fn new() -> Self {
        Self::laid_out(1, 800.0)
    }

    fn laid_out(months: usize, width: f32) -> Self {
        crate::test_support::fresh_layout_runtime();
        focus::clear();
        telar::set_locale("en".parse().unwrap());
        let picked = signal(Some(Date::try_new_iso(2024, 3, 15).unwrap()));
        let tree = scoped(|| {
            let item = date_picker(
                DatePickerProps::props()
                    .label("Delivery date")
                    .value(picked)
                    .months(months)
                    .build(),
            )
            .unwrap();
            lay_out(item.layout_node(), width, 900.0);
            ComponentList::new(item)
        });
        let mut mounted = Self { tree };
        mounted.frame();
        mounted.frame();
        mounted
    }

    fn frame(&mut self) -> Vec<AccessNode> {
        relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn press_named(&mut self, name: &str) {
        let nodes = self.frame();
        let rect = nodes
            .iter()
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("a control named {name}"))
            .rect;
        let (x, y) = (
            f64::from(rect.x + rect.width / 2.0),
            f64::from(rect.y + rect.height / 2.0),
        );
        route(&mut self.tree, &press(x, y));
        route(&mut self.tree, &release(x, y));
    }

    fn grids(nodes: &[AccessNode]) -> Vec<String> {
        nodes
            .iter()
            .filter(|node| node.role == Role::Grid)
            .map(|node| node.name.clone())
            .collect()
    }
}

#[test]
fn turning_the_month_draws_only_the_month_turned_to_from_the_next_frame() {
    let mut picker = Mounted::new();
    picker.press_named("Next month");
    let first = Mounted::grids(&picker.frame());
    assert_eq!(first, ["April 2024"]);
}

#[test]
fn the_title_lays_out_the_months_and_then_the_years_to_turn_the_days_to() {
    let mut picker = Mounted::new();
    picker.press_named("March 2024");
    assert_eq!(Mounted::grids(&picker.frame()), ["2024"]);
    picker.press_named("2024");
    assert_eq!(Mounted::grids(&picker.frame()), ["2016 \u{2013} 2027"]);
    picker.press_named("2019");
    assert_eq!(Mounted::grids(&picker.frame()), ["2019"]);
    picker.press_named("July");
    let nodes = picker.frame();
    assert_eq!(Mounted::grids(&nodes), ["July 2019"]);
    let focused = nodes
        .iter()
        .find(|node| node.focused)
        .map(|node| node.name.as_str());
    assert_eq!(focused, Some("Monday, July 15, 2019"));
}

#[test]
fn months_that_do_not_fit_side_by_side_stack() {
    let grids = |width: f32| {
        let mut picker = Mounted::laid_out(2, width);
        let nodes = picker.frame();
        let tops: Vec<f32> = nodes
            .iter()
            .filter(|node| node.role == Role::Grid)
            .map(|node| node.rect.y)
            .collect();
        tops
    };
    let wide = grids(800.0);
    assert_eq!(wide.len(), 2);
    assert_eq!(wide[0], wide[1], "side by side where they fit");
    let narrow = grids(360.0);
    assert!(
        narrow[1] > narrow[0],
        "the second below the first where they do not"
    );
}

#[test]
fn turning_the_month_under_the_pointer_draws_only_the_month_turned_to() {
    let mut picker = Mounted::new();
    let nodes = picker.frame();
    let rect = nodes
        .iter()
        .find(|node| node.name == "Next month")
        .unwrap()
        .rect;
    let (x, y) = telar::testing::center(rect);
    picker.tree.on_event(&telar::testing::moved(x, y));
    telar::testing::advance_time(crate::HoverTokens::current().open_delay());
    relayout_if_dirty();
    assert!(
        crate::test_support::find_text(&picker.tree.commands(), "Next month"),
        "the hint shows"
    );
    picker.press_named("Next month");
    let first = Mounted::grids(&picker.frame());
    assert_eq!(first, ["April 2024"]);
}

#[test]
fn days_grow_into_room_up_to_half_again_their_width_and_the_picker_centers_past_that() {
    let cells = |width: f32| {
        let mut picker = Mounted::laid_out(1, width);
        let nodes = picker.frame();
        let grid = nodes
            .iter()
            .find(|node| node.role == Role::Grid)
            .unwrap()
            .rect;
        let day = nodes
            .iter()
            .find(|node| node.role == Role::GridCell)
            .unwrap()
            .rect;
        (grid, day)
    };
    let (_, natural) = cells(250.0);
    let (_, phone) = cells(390.0);
    assert!(phone.width > natural.width, "{phone:?} {natural:?}");
    let (wide_grid, wide) = cells(1600.0);
    assert!(wide.width <= natural.width * 1.5 + 1.0, "{wide:?}");
    let (left, right) = (wide_grid.x, 1600.0 - (wide_grid.x + wide_grid.width));
    assert!((left - right).abs() < 2.0, "centered: {left} {right}");
}

/// The frames drawn in the danger tone by a date picker inside a field, with an error or without, and where each day of the month is drawn.
fn danger_frames_and_days(error: bool) -> (Vec<telar::Rect>, Vec<telar::Rect>) {
    crate::test_support::fresh_layout_runtime();
    focus::clear();
    telar::set_locale("en".parse().unwrap());
    let picked = signal(Some(Date::try_new_iso(2024, 3, 15).unwrap()));
    let tree = scoped(move || {
        let control = telar::Children::one(move || {
            date_picker(
                DatePickerProps::props()
                    .label("Delivery date")
                    .value(picked)
                    .build(),
            )
        });
        let mut props = crate::FieldProps::props().build();
        if error {
            props.error = telar::Reactive::constant(vec![String::from("Pick a weekday")]);
        }
        let item = crate::field(crate::FieldProps {
            children: control,
            ..props
        })
        .unwrap();
        lay_out(item.layout_node(), 800.0, 900.0);
        ComponentList::new(item)
    });
    relayout_if_dirty();
    let mut frames = Vec::new();
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, style } = command
            && style
                .border
                .as_ref()
                .is_some_and(|border| border.paint.solid_color() == crate::shared::error_ink())
        {
            frames.push(telar::backend::transform_clip_rect(matrix, *rect));
        }
    });
    (frames, crate::test_support::drawn(Role::GridCell))
}

/// Inside a field with an error, the month's grid is framed once in the danger tone around every day, rather than each day in it.
#[test]
fn an_invalid_picker_frames_its_month_once_in_the_danger_tone() {
    let (frames, days) = danger_frames_and_days(true);
    assert_eq!(frames.len(), 1, "one frame: {frames:?}");
    assert_eq!(days.len(), 31);
    assert!(
        days.iter()
            .all(|day| crate::test_support::inside(*day, frames[0])),
        "every day stands inside the frame"
    );
    let (frames, _) = danger_frames_and_days(false);
    assert!(frames.is_empty(), "no frame without an error: {frames:?}");
}

fn weekday_columns(nodes: &[AccessNode]) -> Vec<String> {
    nodes
        .iter()
        .filter(|node| node.role == Role::ColumnHeader)
        .map(|node| node.name.clone())
        .collect()
}

#[test]
fn a_month_drawn_is_laid_out_again_as_the_first_day_of_the_week_changes() {
    let mut picker = Mounted::new();
    let columns = weekday_columns(&picker.frame());
    assert_eq!(columns.first().map(String::as_str), Some("Sunday"));
    let column_of = |nodes: &[AccessNode], day: &str| {
        let left = |name: &str| {
            let node = nodes.iter().find(|node| node.name == name);
            node.unwrap_or_else(|| panic!("a cell named {name}")).rect.x
        };
        let mut lefts: Vec<f32> = nodes
            .iter()
            .filter(|node| node.role == Role::ColumnHeader)
            .map(|node| node.rect.x)
            .collect();
        lefts.sort_by(f32::total_cmp);
        lefts
            .iter()
            .position(|column| (column - left(day)).abs() < 1.0)
    };
    let friday = "Friday, March 15, 2024";
    assert_eq!(column_of(&picker.frame(), friday), Some(5));

    telar::backend::set_system_preferences(telar::SystemPreferences {
        regional: "fw-mon".parse().unwrap(),
        ..telar::SystemPreferences::headless()
    });
    let nodes = picker.frame();
    assert_eq!(weekday_columns(&nodes)[0], "Monday");
    assert_eq!(column_of(&nodes, friday), Some(4));

    telar::set_regional_preferences_override("fw-sat".parse().unwrap());
    let nodes = picker.frame();
    assert_eq!(weekday_columns(&nodes)[0], "Saturday");
    assert_eq!(column_of(&nodes, friday), Some(6));

    telar::set_regional_preferences_override(Default::default());
    telar::backend::set_system_preferences(telar::SystemPreferences::headless());
    assert_eq!(weekday_columns(&picker.frame())[0], "Sunday");
}

#[test]
fn a_month_drawn_is_counted_in_the_calendar_preferred_as_it_changes() {
    let mut picker = Mounted::new();
    assert_eq!(Mounted::grids(&picker.frame()), ["March 2024"]);
    telar::set_regional_preferences_override("ca-buddhist".parse().unwrap());
    let grids = Mounted::grids(&picker.frame());
    telar::set_regional_preferences_override(Default::default());
    assert_eq!(grids.len(), 1);
    assert!(grids[0].contains("2567"), "{grids:?}");
}
