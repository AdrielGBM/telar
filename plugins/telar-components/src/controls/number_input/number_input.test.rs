use telar::testing::{center, key_with, lay_out, named, press, release, route, texts};
use telar::{
    AccessNode, ComponentList, Event, Key, NamedKey, Role, focus, relayout_if_dirty, set_locale,
    signal,
};

use crate::{NumberInputProps, number_input};

struct Mounted {
    tree: ComponentList,
}

impl Mounted {
    fn new(value: telar::RwSignal<f32>) -> Self {
        crate::test_support::fresh_layout_runtime();
        focus::clear();
        let item = number_input(
            NumberInputProps::props()
                .label("Ratio")
                .value(value)
                .build(),
        )
        .unwrap();
        lay_out(item.layout_node(), 400.0, 200.0);
        let mut mounted = Self {
            tree: ComponentList::new(item),
        };
        mounted.settle();
        mounted
    }

    fn settle(&mut self) {
        relayout_if_dirty();
        let _ = self.tree.commands();
        relayout_if_dirty();
        let _ = self.tree.commands();
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn spin(&self) -> AccessNode {
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.role == Role::SpinButton)
            .expect("a spin button")
    }

    /// Leaves the input and clicks it again, which selects its whole number, then types `text` over it and presses Enter.
    fn type_over(&mut self, text: &str) {
        focus::clear();
        self.settle();
        let at = center(self.spin().rect);
        self.send(press(at.0, at.1));
        self.send(release(at.0, at.1));
        for c in text.chars() {
            self.send(key_with(Key::Char(c), Default::default()));
        }
        self.send(named(NamedKey::Enter));
    }
}

/// The number is written with the language's decimal separator and read back by it, or by a point, which a number pad types whatever the language.
#[test]
fn a_number_follows_the_language_s_decimal_separator() {
    set_locale(telar::locale_tag!("es"));
    let value = signal(1.5f32);
    let mut mounted = Mounted::new(value);
    assert!(texts(&mounted.tree).iter().any(|text| text == "1,5"));
    mounted.type_over("2,5");
    assert_eq!(value.get(), 2.5);
    mounted.type_over("3.25");
    assert_eq!(value.get(), 3.25);
    focus::clear();
    set_locale(telar::locale_tag!("en"));
    mounted.settle();
    assert!(texts(&mounted.tree).iter().any(|text| text == "3.25"));
}
