use telar::testing::{Scoped, key_with, lay_out, route, scoped};
use telar::{
    AccessNode, ComponentList, Key, NamedKey, Role, RwSignal, focus, relayout_if_dirty, signal,
};
use telar_i18n::{Date, Iso};

use crate::{DateInputProps, date_input};

struct Mounted {
    tree: Scoped<ComponentList>,
    value: RwSignal<Option<Date<Iso>>>,
}

impl Mounted {
    fn holding(locale: &str, date: Option<Date<Iso>>) -> Self {
        crate::test_support::fresh_layout_runtime();
        focus::clear();
        telar::set_system_preferences(telar::SystemPreferences::headless());
        telar::set_locale(locale.parse().unwrap());
        let value = signal(date);
        let tree = scoped(|| {
            let item = date_input(
                DateInputProps::props()
                    .label("Delivery date")
                    .value(value)
                    .build(),
            )
            .unwrap();
            lay_out(item.layout_node(), 800.0, 600.0);
            ComponentList::new(item)
        });
        let mut mounted = Self { tree, value };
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
