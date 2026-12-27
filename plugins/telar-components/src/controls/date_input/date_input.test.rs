use telar::testing::{Scoped, key_with, lay_out, route, scoped};
use telar::{
    AccessNode, ComponentList, Key, NamedKey, Role, RwSignal, focus, relayout_if_dirty, signal,
};
use telar_i18n::{Date, Iso};

use crate::{DateInputProps, DateRange, date_input};

struct Mounted {
    tree: Scoped<ComponentList>,
    value: RwSignal<Option<Date<Iso>>>,
    range: RwSignal<Option<DateRange>>,
}

impl Mounted {
    fn holding(locale: &str, date: Option<Date<Iso>>) -> Self {
        Self::build(locale, date, false)
    }

    fn ranged() -> Self {
        Self::build("en", None, true)
    }

    fn build(locale: &str, date: Option<Date<Iso>>, ranged: bool) -> Self {
        crate::test_support::fresh_layout_runtime();
        focus::clear();
        telar::backend::set_system_preferences(telar::SystemPreferences::headless());
        telar::set_locale(locale.parse().unwrap());
        let (value, range) = (signal(date), signal(None));
        let tree = scoped(|| {
            let props = DateInputProps::props().label("Delivery date");
            let item = match ranged {
                true => date_input(props.range(range).build()),
                false => date_input(props.value(value).build()),
            }
            .unwrap();
            lay_out(item.layout_node(), 800.0, 600.0);
            ComponentList::new(item)
        });
        let mut mounted = Self { tree, value, range };
        mounted.frame();
        mounted
    }

    fn frame(&mut self) -> Vec<AccessNode> {
        relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn part(&mut self, name: &str) -> AccessNode {
        self.frame()
            .into_iter()
            .find(|node| node.role == Role::SpinButton && node.name == name)
            .unwrap_or_else(|| panic!("a part named {name}"))
    }

    fn focused(&mut self) -> String {
        self.frame()
            .into_iter()
            .find(|node| node.focused)
            .map(|node| node.name)
            .unwrap_or_default()
    }

    fn focus_first_part(&mut self) {
        focus::request(focus::tab_order()[0].id);
        self.frame();
    }

    fn key(&mut self, key: Key) {
        route(&mut self.tree, &key_with(key, Default::default()));
        self.frame();
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.key(Key::Char(c));
        }
    }

    fn number(&mut self, name: &str) -> Option<f64> {
        match self.part(name).value? {
            telar::Value::Number { reading, .. } => Some(reading.now()),
            _ => None,
        }
    }
}

fn iso(year: i32, month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(year, month, day).unwrap()
}

#[test]
fn a_date_is_typed_a_part_at_a_time_each_moving_on_once_it_says_all_it_can() {
    let mut field = Mounted::holding("en", None);
    field.focus_first_part();
    assert_eq!(field.focused(), "Month");
    field.type_text("7");
    assert_eq!(
        field.focused(),
        "Day",
        "no month starts with a 7 and goes on"
    );
    field.type_text("04");
    assert_eq!(field.focused(), "Year");
    field.type_text("2025");
    assert_eq!(field.value.get(), Some(iso(2025, 7, 4)));
}

#[test]
fn a_date_the_calendar_does_not_have_is_invalid_and_leaves_no_value() {
    let mut field = Mounted::holding("en", None);
    field.focus_first_part();
    field.type_text("2302023");
    assert_eq!(field.number("Day"), Some(30.0));
    assert!(field.part("Month").invalid);
    assert_eq!(field.value.get(), None);
}

#[test]
fn up_on_an_empty_part_starts_from_today_and_left_and_right_walk_the_parts() {
    let mut field = Mounted::holding("en", None);
    field.focus_first_part();
    field.key(Key::Named(NamedKey::ArrowUp));
    assert_eq!(field.number("Month"), Some(3.0));
    field.key(Key::Named(NamedKey::ArrowRight));
    assert_eq!(field.focused(), "Day");
    field.key(Key::Named(NamedKey::ArrowLeft));
    assert_eq!(field.focused(), "Month");
}

#[test]
fn a_date_is_typed_in_the_locale_s_calendar_and_order() {
    let mut persian = Mounted::holding("fa", Some(iso(2024, 3, 20)));
    assert_eq!(persian.number("Year"), Some(1403.0));
    persian.focus_first_part();
    assert_eq!(persian.focused(), "Year");
    drop(persian);

    let mut arabic = Mounted::holding("ar-EG", Some(iso(2024, 3, 15)));
    arabic.focus_first_part();
    assert_eq!(arabic.focused(), "Day");
    arabic.key(Key::Named(NamedKey::ArrowLeft));
    assert_eq!(arabic.focused(), "Month", "the parts run from the right");
}

#[test]
fn the_picker_opens_on_the_date_held() {
    let mut field = Mounted::holding("en", Some(iso(2024, 3, 15)));
    let button = field
        .frame()
        .into_iter()
        .find(|node| node.name == "Choose date")
        .unwrap();
    let (x, y) = telar::testing::center(button.rect);
    route(&mut field.tree, &telar::testing::press(x, y));
    route(&mut field.tree, &telar::testing::release(x, y));
    assert_eq!(field.focused(), "Friday, March 15, 2024");
}

#[test]
fn a_range_s_first_date_typed_full_moves_on_into_its_last() {
    let mut field = Mounted::ranged();
    field.focus_first_part();
    field.type_text("0311202403152024");
    assert_eq!(
        field.range.get(),
        Some(DateRange::new(iso(2024, 3, 11), iso(2024, 3, 15)))
    );
    assert!(!field.part("Year").invalid);
}

#[test]
fn a_range_whose_last_date_comes_before_its_first_is_invalid_and_holds_none() {
    let mut field = Mounted::ranged();
    field.focus_first_part();
    field.type_text("0315202403102024");
    assert_eq!(field.range.get(), None);
    let invalid: Vec<bool> = field
        .frame()
        .iter()
        .filter(|node| node.role == Role::SpinButton)
        .map(|node| node.invalid)
        .collect();
    assert_eq!(invalid, [false, false, false, true, true, true]);
}

#[test]
fn a_date_typed_is_written_again_in_the_calendar_and_the_digits_preferred_as_they_change() {
    let march = Date::try_new_iso(2024, 3, 15).ok();
    let mut field = Mounted::holding("en", march);
    let year = |field: &mut Mounted| match field.part("Year").value {
        Some(telar::Value::Number { reading, .. }) => reading.now(),
        other => panic!("a year in numbers, not {other:?}"),
    };
    let shows = |field: &mut Mounted, text: &str| {
        field.frame();
        crate::test_support::find_text(&field.tree.commands(), text)
    };
    assert_eq!(year(&mut field), 2024.0);
    assert!(shows(&mut field, "15"));

    telar::set_regional_preferences_override("ca-buddhist-nu-deva".parse().unwrap());
    let changed = (year(&mut field), shows(&mut field, "१५"));
    telar::set_regional_preferences_override(Default::default());
    assert_eq!(changed, (2567.0, true));
    assert_eq!(field.value.peek(), march, "the date kept is the same day");
    assert_eq!(year(&mut field), 2024.0);
}
