use telar::testing::{Scoped, key_with, lay_out, route, scoped};
use telar::{
    AccessNode, Children, ComponentList, HourCycle, Key, NamedKey, Role, RwSignal, focus,
    relayout_if_dirty, signal,
};
use telar_i18n::Time;

use crate::{FieldProps, TimeInputProps, field, time_input};

struct Mounted {
    tree: Scoped<ComponentList>,
    value: RwSignal<Option<Time>>,
}

#[derive(Clone, Copy, Default)]
struct Options {
    in_field: bool,
    seconds: bool,
    cycle: Option<HourCycle>,
    min: Option<Time>,
    max: Option<Time>,
}

impl Mounted {
    fn holding(locale: &str, time: Option<Time>) -> Self {
        Self::build(locale, time, Options::default())
    }

    fn build(locale: &str, time: Option<Time>, options: Options) -> Self {
        crate::test_support::fresh_layout_runtime();
        focus::clear();
        telar::backend::set_system_preferences(telar::SystemPreferences::headless());
        telar::set_locale(locale.parse().unwrap());
        let value = signal(time);
        let tree = scoped(|| {
            let control = move || {
                let mut props = TimeInputProps::props()
                    .label("Departure")
                    .value(value)
                    .seconds(options.seconds);
                if let Some(cycle) = options.cycle {
                    props = props.hour_cycle(cycle);
                }
                if let Some(min) = options.min {
                    props = props.min(min);
                }
                if let Some(max) = options.max {
                    props = props.max(max);
                }
                time_input(props.build())
            };
            let item = match options.in_field {
                true => field(FieldProps::props().children(Children::one(control)).build()),
                false => control(),
            }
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

    fn parts(&mut self) -> Vec<String> {
        self.frame()
            .into_iter()
            .filter(|node| node.role == Role::SpinButton)
            .map(|node| node.name)
            .collect()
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

    fn period(&mut self) -> Option<String> {
        match self.part("AM/PM").value? {
            telar::Value::Number { text, .. } => text.map(|text| text.to_string()),
            _ => None,
        }
    }
}

fn at(hour: u8, minute: u8, second: u8) -> Time {
    Time::try_new(hour, minute, second, 0).unwrap()
}

#[test]
fn a_time_is_typed_a_part_at_a_time_each_moving_on_once_it_says_all_it_can() {
    let mut field = Mounted::holding("en", None);
    assert_eq!(field.parts(), ["Hour", "Minute", "AM/PM"]);
    field.focus_first_part();
    field.type_text("4");
    assert_eq!(
        field.focused(),
        "Minute",
        "no hour starts with a 4 and goes on"
    );
    field.type_text("05");
    assert_eq!(field.focused(), "AM/PM");
    assert_eq!(field.value.get(), None);
    field.type_text("p");
    assert_eq!(field.period().as_deref(), Some("PM"));
    assert_eq!(field.value.get(), Some(at(16, 5, 0)));
}

#[test]
fn a_clock_counting_the_whole_day_takes_no_period_and_seconds_take_a_part() {
    let mut field = Mounted::build(
        "es",
        None,
        Options {
            seconds: true,
            ..Options::default()
        },
    );
    assert_eq!(field.parts(), ["Hora", "Minuto", "Segundo"]);
    field.focus_first_part();
    field.type_text("163009");
    assert_eq!(field.value.get(), Some(at(16, 30, 9)));
}

#[test]
fn the_hours_are_counted_as_asked_whatever_the_locale_counts() {
    let mut field = Mounted::build(
        "en",
        Some(at(16, 5, 0)),
        Options {
            cycle: Some(HourCycle::Clock24),
            ..Options::default()
        },
    );
    assert_eq!(field.parts(), ["Hour", "Minute"]);
    assert_eq!(field.number("Hour"), Some(16.0));
}

#[test]
fn a_time_held_is_written_on_the_locale_s_clock() {
    let mut field = Mounted::holding("en", Some(at(0, 30, 0)));
    assert_eq!(field.number("Hour"), Some(12.0));
    assert_eq!(field.period().as_deref(), Some("AM"));
    drop(field);

    let mut korean = Mounted::holding("ko", Some(at(13, 0, 0)));
    korean.focus_first_part();
    assert_eq!(korean.focused(), "AM/PM", "the period comes first");
    assert_eq!(korean.period().as_deref(), Some("오후"));
}

#[test]
fn up_and_down_step_a_part_round_its_range_and_turn_the_period() {
    let mut field = Mounted::holding("en", Some(at(11, 59, 0)));
    field.focus_first_part();
    field.key(Key::Named(NamedKey::ArrowUp));
    assert_eq!(field.number("Hour"), Some(12.0));
    field.key(Key::Named(NamedKey::ArrowRight));
    field.key(Key::Named(NamedKey::ArrowUp));
    assert_eq!(field.number("Minute"), Some(0.0));
    field.key(Key::Named(NamedKey::ArrowRight));
    field.key(Key::Named(NamedKey::ArrowDown));
    assert_eq!(field.value.get(), Some(at(12, 0, 0)));
}

#[test]
fn up_on_an_empty_part_starts_from_min_or_from_the_start_of_its_range() {
    let mut field = Mounted::holding("es", None);
    field.focus_first_part();
    field.key(Key::Named(NamedKey::ArrowUp));
    assert_eq!(field.number("Hora"), Some(0.0));
    field.key(Key::Named(NamedKey::ArrowRight));
    field.key(Key::Named(NamedKey::ArrowDown));
    assert_eq!(field.number("Minuto"), Some(59.0));
    drop(field);

    let mut opening = Mounted::build(
        "es",
        None,
        Options {
            min: Some(at(9, 30, 0)),
            ..Options::default()
        },
    );
    opening.focus_first_part();
    opening.key(Key::Named(NamedKey::ArrowUp));
    assert_eq!(opening.number("Hora"), Some(9.0));
}

#[test]
fn a_time_outside_min_and_max_or_not_on_the_clock_is_invalid_and_leaves_no_value() {
    let mut field = Mounted::build(
        "es",
        None,
        Options {
            min: Some(at(9, 0, 0)),
            max: Some(at(17, 0, 0)),
            ..Options::default()
        },
    );
    field.focus_first_part();
    field.type_text("1830");
    assert!(field.part("Hora").invalid);
    assert_eq!(field.value.get(), None);
    field.focus_first_part();
    field.type_text("1275");
    assert!(field.part("Minuto").invalid);
    assert_eq!(field.value.get(), None);
    field.focus_first_part();
    field.type_text("1230");
    assert!(!field.part("Minuto").invalid);
    assert_eq!(field.value.get(), Some(at(12, 30, 0)));
}

#[test]
fn backspace_in_an_empty_part_goes_back_and_a_mark_typed_moves_on() {
    let mut field = Mounted::holding("en", None);
    field.focus_first_part();
    field.type_text("1:");
    assert_eq!(field.focused(), "Minute");
    field.key(Key::Named(NamedKey::Backspace));
    assert_eq!(field.focused(), "Hour");
    assert_eq!(field.number("Hour"), Some(1.0));
}

#[test]
fn a_time_is_unfinished_only_while_some_parts_hold_something_and_others_nothing() {
    use crate::controls::time_input::time_parts::TypedTime;
    assert!(!TypedTime::Nothing.unfinished());
    assert!(TypedTime::Partly.unfinished());
    assert!(!TypedTime::Time(at(7, 30, 0)).unfinished());
    assert!(!TypedTime::NoSuchTime.unfinished(), "wrong, not unfinished");
}

#[test]
fn a_time_drawn_follows_the_clock_preferred_as_it_changes() {
    let mut field = Mounted::holding("en", Some(at(16, 5, 0)));
    assert_eq!(field.parts(), ["Hour", "Minute", "AM/PM"]);
    assert_eq!(field.number("Hour"), Some(4.0));

    telar::backend::set_system_preferences(telar::SystemPreferences {
        regional: "hc-c24".parse().unwrap(),
        ..telar::SystemPreferences::headless()
    });
    assert_eq!(field.parts(), ["Hour", "Minute"]);
    assert_eq!(field.number("Hour"), Some(16.0));

    telar::set_regional_preferences_override("hc-c12".parse().unwrap());
    assert_eq!(field.parts(), ["Hour", "Minute", "AM/PM"]);
    assert_eq!(field.number("Hour"), Some(4.0));
    assert_eq!(field.period().as_deref(), Some("PM"));

    telar::set_regional_preferences_override(Default::default());
    telar::backend::set_system_preferences(telar::SystemPreferences::headless());
    assert_eq!(field.value.peek(), Some(at(16, 5, 0)));
}

#[test]
fn a_timetable_keeps_its_clock_whatever_the_person_prefers() {
    let timetable = Options {
        cycle: Some(HourCycle::Clock24),
        ..Options::default()
    };
    let mut field = Mounted::build("en", Some(at(16, 5, 0)), timetable);
    telar::set_regional_preferences_override("hc-c12".parse().unwrap());
    let shown = (field.parts(), field.number("Hour"));
    telar::set_regional_preferences_override(Default::default());
    assert_eq!(shown, (vec!["Hour".into(), "Minute".into()], Some(16.0)));
}

#[test]
fn a_time_that_cannot_be_says_why_in_its_field() {
    let (opens, closes) = (Some(at(9, 0, 0)), Some(at(17, 30, 0)));
    let day = Options {
        in_field: true,
        cycle: Some(HourCycle::Clock24),
        ..Options::default()
    };
    for (options, typed, reason) in [
        (day, "2575", "That time does not exist."),
        (
            Options { min: opens, ..day },
            "0859",
            "Enter a time no earlier than 09:00.",
        ),
        (
            Options { max: closes, ..day },
            "1731",
            "Enter a time no later than 17:30.",
        ),
        (
            Options {
                min: opens,
                max: closes,
                ..day
            },
            "1845",
            "Enter a time from 09:00 to 17:30.",
        ),
    ] {
        let mut field = Mounted::build("en", None, options);
        field.focus_first_part();
        field.type_text(typed);
        assert_eq!(field.value.get(), None);
        let hour = field.part("Hour");
        assert_eq!(hour.description.as_deref(), Some(reason), "{typed}");
        assert!(hour.invalid);
    }
}
