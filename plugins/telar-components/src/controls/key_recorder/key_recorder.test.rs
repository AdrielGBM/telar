use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use telar::testing::{Scoped, scoped};
use telar::{
    ChordModifiers, ComponentList, ConsumedKeys, DrawCommand, Event, Key, KeyPosition, KeyPress,
    KeySequence, KeyboardConvention, ModifiersState, Role, backend, keys,
};

use crate::test_support::{fresh_layout_runtime, keyboard};
use crate::{KeyRecorderProps, key_recorder};

type Heard = Rc<RefCell<Vec<Option<KeySequence>>>>;

struct Mounted {
    tree: Scoped<ComponentList>,
    heard: Heard,
}

impl Mounted {
    /// A recorder of up to `steps` chords with the keyboard on it.
    fn new(steps: usize) -> Self {
        fresh_layout_runtime();
        keyboard(KeyboardConvention::Pc);
        let heard: Heard = Rc::default();
        let sink = Rc::clone(&heard);
        let tree = scoped(move || {
            let field = key_recorder(
                KeyRecorderProps::props()
                    .label("Save")
                    .value(Some(keys!("Mod+S")))
                    .steps(steps)
                    .on_record(move |keys| sink.borrow_mut().push(keys))
                    .build(),
            )
            .unwrap();
            telar::testing::lay_out(field.layout_node(), 400.0, 200.0);
            ComponentList::new(field)
        });
        telar::focus::focus_next();
        Self { tree, heard }
    }

    fn send(&mut self, press: KeyPress) {
        telar::testing::route(&mut self.tree, &Event::KeyPressed(press));
    }

    fn key(&mut self, text: &str) {
        let (held, key) = text.rsplit_once('+').unwrap_or(("", text));
        let key = keys_of(key);
        let press = KeyPress::typed(key);
        self.send(match held {
            "" => press,
            held => press.with_modifiers(
                ModifiersState::parse(held, KeyboardConvention::Pc).expect("modifiers"),
            ),
        });
    }

    /// What was recorded since this was last asked, as portable text.
    fn heard(&self) -> Vec<Option<String>> {
        let heard = self.heard.take();
        heard
            .into_iter()
            .map(|keys| keys.map(|keys| keys.to_string()))
            .collect()
    }

    /// The keys the field keeps from its host.
    fn kept(&self) -> ConsumedKeys {
        let keeps = self
            .tree
            .commands()
            .iter()
            .find_map(|command| match command {
                DrawCommand::PushElement { element } if element.semantics.role == Role::Button => {
                    Some(element.semantics.focusable.as_ref()?.consumes)
                }
                _ => None,
            });
        keeps.expect("the field holds focus")
    }

    fn is_recording(&self) -> bool {
        let said = self.description();
        said.contains("Press the shortcut")
    }

    fn description(&self) -> String {
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.role == Role::Button && node.name == "Save")
            .and_then(|node| node.description)
            .unwrap_or_default()
            .to_string()
    }
}

fn keys_of(name: &str) -> Key {
    telar::Chord::parse(name).expect("a key").key().clone()
}

fn recorded(keys: &str) -> Vec<Option<String>> {
    vec![Some(keys.to_string())]
}

#[test]
fn the_first_chord_pressed_after_enter_is_the_shortcut() {
    let mut field = Mounted::new(1);
    assert!(field.description().contains("Ctrl+S"));
    field.key("Enter");
    assert!(field.is_recording());
    field.key("Ctrl+Shift+P");
    assert_eq!(field.heard(), recorded("Mod+Shift+P"));
    assert!(!field.is_recording());
}

#[test]
fn while_recording_every_key_but_tab_is_the_field_s() {
    let _document = telar::testing::on_a_document();
    let mut field = Mounted::new(1);
    let paste = ConsumedKeys::character('v').chord(ChordModifiers::CTRL);
    assert!(!field.kept().contains(paste));
    field.key("Enter");
    assert!(
        field
            .kept()
            .contains(paste | ConsumedKeys::SCROLLING | ConsumedKeys::function_key(5))
    );
    assert!(!field.kept().contains(ConsumedKeys::TAB));
}

#[test]
fn a_letter_of_another_script_is_recorded_as_the_latin_one_of_its_key() {
    let mut field = Mounted::new(1);
    field.key("Enter");
    let held = ModifiersState::parse("Ctrl", KeyboardConvention::Pc).unwrap();
    field.send(
        KeyPress::typed(Key::Char('л'))
            .with_modifiers(held)
            .with_position(KeyPosition::KeyK),
    );
    assert_eq!(field.heard(), recorded("Mod+K"));
}

#[test]
fn escape_and_the_focus_leaving_give_up_with_nothing_recorded() {
    let mut field = Mounted::new(2);
    field.key("Enter");
    field.key("Ctrl+K");
    field.key("Escape");
    assert!(!field.is_recording());
    field.key("Enter");
    assert!(field.is_recording());
    telar::focus::clear();
    assert!(!field.is_recording());
    assert!(field.heard().is_empty());
}

#[test]
fn a_chord_the_host_keeps_and_a_character_of_alt_graph_are_refused_and_recording_goes_on() {
    let mut field = Mounted::new(1);
    backend::set_surface_conventions(telar::SurfaceConventions {
        reserved_keys: ConsumedKeys::character('w').chord(ChordModifiers::CTRL),
        ..telar::surface_conventions()
    });
    field.key("Enter");
    field.key("Ctrl+W");
    assert!(
        telar::testing::texts(&field.tree)
            .iter()
            .any(|text| text.contains("Ctrl+W"))
    );
    field.send(KeyPress::typed(Key::Char('@')).through_alt_graph());
    assert!(field.is_recording());
    assert!(field.heard().is_empty());
    field.key("Ctrl+E");
    assert_eq!(field.heard(), recorded("Mod+E"));
}

#[test]
fn a_sequence_ends_with_its_last_step_with_enter_or_with_the_time_between_two() {
    let mut field = Mounted::new(2);
    field.key("Enter");
    field.key("Ctrl+K");
    field.key("S");
    assert_eq!(field.heard(), recorded("Mod+K S"));

    field.key("Enter");
    field.key("Ctrl+K");
    field.key("Enter");
    assert_eq!(field.heard(), recorded("Mod+K"));

    field.key("Enter");
    field.key("Ctrl+K");
    telar::testing::advance_time(Duration::from_secs(1));
    assert_eq!(field.heard(), recorded("Mod+K"));
}

#[test]
fn enter_alone_is_a_shortcut_as_any_key_is() {
    let mut field = Mounted::new(1);
    field.key("Space");
    field.key("Enter");
    assert_eq!(field.heard(), recorded("Enter"));
}
