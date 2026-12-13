use telar::testing::{Scoped, key_with, lay_out, route, scoped};
use telar::{AccessNode, ComponentList, Key, Role, RwSignal, focus, relayout_if_dirty, signal};
use telar_i18n::{Date, Iso};

use crate::{DateRange, DateRangeInputProps, date_range_input};

struct Mounted {
    tree: Scoped<ComponentList>,
    value: RwSignal<Option<DateRange>>,
}

impl Mounted {
    fn empty() -> Self {
        crate::test_support::fresh_layout_runtime();
        focus::clear();
        telar::set_system_preferences(telar::SystemPreferences::headless());
        telar::set_locale("en".parse().unwrap());
        let value = signal(None);
        let tree = scoped(|| {
            let item = date_range_input(
                DateRangeInputProps::props()
                    .label("Stay")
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

    fn type_text(&mut self, text: &str) {
        focus::request(focus::tab_order()[0].id);
        for c in text.chars() {
            route(&mut self.tree, &key_with(Key::Char(c), Default::default()));
            self.frame();
        }
    }

    fn invalid_parts(&mut self) -> usize {
        self.frame()
            .iter()
            .filter(|node| node.role == Role::SpinButton && node.invalid)
            .count()
    }
}

fn iso(year: i32, month: u8, day: u8) -> Date<Iso> {
    Date::try_new_iso(year, month, day).unwrap()
}

#[test]
fn the_first_date_typed_full_moves_on_into_the_last() {
    let mut field = Mounted::empty();
    field.type_text("0311202403152024");
    assert_eq!(
        field.value.get(),
        Some(DateRange::new(iso(2024, 3, 11), iso(2024, 3, 15)))
    );
    assert_eq!(field.invalid_parts(), 0);
}

#[test]
fn a_last_date_before_the_first_is_invalid_and_makes_no_range() {
    let mut field = Mounted::empty();
    field.type_text("0315202403102024");
    assert_eq!(field.value.get(), None);
    assert_eq!(field.invalid_parts(), 3, "the last date's parts");
}
