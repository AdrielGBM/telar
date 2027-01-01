use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{
    Scoped, center, hold, key_with, lay_out, moved, named, press, release, route, scoped,
    secondary_click, texts,
};
use telar::{
    AccessNode, Children, ComponentList, Event, Key, LayoutItem, ModifiersState, NamedKey, Role,
    RwSignal, Transaction, focus, relayout_if_dirty, set_locale, signal,
};

use crate::test_support::on_the_keypad;
use crate::{ButtonProps, NumberInputProps, PopoverProps, button, number_input, popover};

struct Mounted {
    tree: Scoped<ComponentList>,
}

impl Mounted {
    fn new(value: RwSignal<f32>) -> Self {
        Self::of(|| {
            NumberInputProps::props()
                .label("Ratio")
                .value(value)
                .build()
        })
    }

    fn of(props: impl FnOnce() -> NumberInputProps) -> Self {
        Self::holding(|| number_input(props()).unwrap())
    }

    fn holding(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::testing::reset_keyboard();
        focus::clear();
        let tree = scoped(|| {
            let item = build();
            lay_out(item.layout_node(), 400.0, 200.0);
            ComponentList::new(item)
        });
        let mut mounted = Self { tree };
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

    fn leave(&mut self) {
        focus::clear();
        self.settle();
    }

    fn click(&mut self) {
        let at = center(self.spin().rect);
        self.send(press(at.0, at.1));
        self.send(release(at.0, at.1));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.send(key_with(Key::Char(c), Default::default()));
        }
    }

    /// Leaves the input and clicks it again, which selects its whole number, then types `text` over it and presses Enter.
    fn type_over(&mut self, text: &str) {
        self.leave();
        self.click();
        self.type_text(text);
        self.send(named(NamedKey::Enter));
    }

    fn step(&mut self, key: NamedKey, modifiers: ModifiersState) {
        self.send(key_with(Key::Named(key), modifiers));
    }

    /// Presses the input and drags it `by` px across, still held, answering where the pointer is.
    fn drag_across(&mut self, by: f64) -> (f64, f64) {
        let (x, y) = center(self.spin().rect);
        self.send(press(x, y));
        self.send(moved(x + by / 2.0, y));
        self.send(moved(x + by, y));
        (x + by, y)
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

/// An input whose label is hidden is still called by it, and its step buttons, parts of the input rather than controls beside it, keep their own names.
#[test]
fn a_hidden_label_still_names_the_input_and_its_step_buttons_keep_theirs() {
    let mounted = Mounted::of(|| {
        NumberInputProps::props()
            .label("Speed")
            .label_hidden(true)
            .value(signal(0.0))
            .build()
    });

    let heard = telar::inspect::snapshot(&mounted.tree.commands());
    assert_eq!(mounted.spin().name, "Speed");
    let mut buttons: Vec<&str> = heard
        .iter()
        .filter(|node| node.role == Role::Button)
        .map(|node| node.name.as_str())
        .collect();
    buttons.sort();
    assert_eq!(buttons, ["Decrease", "Increase"]);
    assert!(
        !texts(&mounted.tree).iter().any(|text| text == "Speed"),
        "the hidden label is not drawn"
    );
}

#[test]
fn a_number_typed_after_a_step_is_kept_on_leaving() {
    let value = signal(1.0f32);
    let mut mounted = Mounted::new(value);
    mounted.click();
    mounted.step(NamedKey::ArrowUp, Default::default());
    assert_eq!(value.get(), 2.0);
    mounted.leave();
    mounted.click();
    mounted.type_text("7");
    mounted.leave();
    assert_eq!(value.get(), 7.0);
}

#[test]
fn a_visit_that_types_nothing_leaves_the_number_whole_and_tells_nobody() {
    let value = signal(1.23456f32);
    let told = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&told);
    let mut mounted = Mounted::of(|| {
        NumberInputProps::props()
            .label("Ratio")
            .value(value)
            .on_change(move |now| sink.borrow_mut().push(now))
            .build()
    });
    mounted.click();
    mounted.leave();
    assert_eq!(value.get(), 1.23456);
    mounted.click();
    mounted.send(named(NamedKey::Enter));
    assert_eq!(value.get(), 1.23456);
    assert!(told.borrow().is_empty(), "{:?}", told.borrow());
}

#[test]
fn a_step_starts_from_the_number_and_not_from_its_text() {
    let value = signal(1.23456f32);
    let mut mounted = Mounted::new(value);
    mounted.click();
    mounted.step(NamedKey::ArrowUp, Default::default());
    assert_eq!(value.get(), 2.23456);
}

#[test]
fn a_step_after_typing_starts_from_what_was_typed_and_is_one_change() {
    let value = signal(1.0f32);
    let commits = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&commits);
    let transaction = Transaction::new(value)
        .on_commit(move |before, after| sink.borrow_mut().push((*before, *after)));
    let mut mounted = Mounted::of(|| {
        NumberInputProps::props()
            .label("Ratio")
            .transaction(transaction)
            .build()
    });
    mounted.click();
    mounted.type_text("7");
    mounted.step(NamedKey::ArrowUp, Default::default());
    assert_eq!(value.get(), 8.0);
    assert_eq!(*commits.borrow(), [(1.0, 8.0)]);
}

#[test]
fn a_step_finer_than_three_decimals_adds_up_and_is_shown() {
    let value = signal(0.0f32);
    let mut mounted = Mounted::of(|| {
        NumberInputProps::props()
            .label("Ratio")
            .value(value)
            .step(0.0001)
            .build()
    });
    mounted.click();
    for _ in 0..3 {
        mounted.step(NamedKey::ArrowUp, Default::default());
    }
    assert_eq!(value.get(), 0.0003);
    assert!(texts(&mounted.tree).iter().any(|text| text == "0.0003"));
    mounted.leave();
    assert_eq!(value.get(), 0.0003);
}

#[test]
fn a_number_is_typed_on_the_keypad() {
    let value = signal(5.0f32);
    let mut mounted = Mounted::new(value);
    mounted.click();
    for key in ['-', '7', '.', '2'] {
        mounted.send(on_the_keypad(Key::Char(key)));
    }
    mounted.send(on_the_keypad(Key::Named(NamedKey::Enter)));
    assert_eq!(value.get(), -7.2);
}

#[test]
fn shift_steps_ten_times_as_far_and_alt_a_tenth() {
    let value = signal(5.0f32);
    let mut mounted = Mounted::new(value);
    mounted.click();
    mounted.step(NamedKey::ArrowUp, hold(true, false));
    assert_eq!(value.get(), 15.0);
    mounted.step(NamedKey::ArrowDown, hold(false, true));
    assert_eq!(value.get(), 14.9);
    mounted.step(NamedKey::ArrowDown, hold(true, true));
    assert_eq!(value.get(), 13.9, "both held cancel out");
}

/// What the application writes shows at once in an input whose number nobody is typing over, and waits behind one somebody is.
#[test]
fn a_number_the_application_writes_shows_unless_one_is_being_typed() {
    let value = signal(1.0f32);
    let mut mounted = Mounted::new(value);
    mounted.click();
    value.set(4.0);
    mounted.settle();
    assert!(texts(&mounted.tree).iter().any(|text| text == "4"));
    mounted.leave();
    assert_eq!(value.get(), 4.0);

    mounted.click();
    mounted.type_text("9");
    value.set(6.0);
    mounted.settle();
    assert!(texts(&mounted.tree).iter().any(|text| text == "9"));
    mounted.leave();
    assert_eq!(value.get(), 9.0);
}

/// Whatever gives a drag up puts back the number it began at, once, and moving on and letting go afterwards change nothing.
#[test]
fn a_drag_given_up_puts_the_number_back() {
    let causes: [&dyn Fn((f64, f64)) -> Event; 3] = [
        &|_| named(NamedKey::Escape),
        &|at| secondary_click(at.0, at.1)[0].clone(),
        &|_| Event::FocusChanged { is_focused: false },
    ];
    for cause in causes {
        let value = signal(5.0f32);
        let told = Rc::new(RefCell::new(Vec::new()));
        let ended = Rc::new(RefCell::new(Vec::new()));
        let (sink, commits, reverts) = (Rc::clone(&told), Rc::clone(&ended), Rc::clone(&ended));
        let transaction = Transaction::new(value)
            .on_commit(move |_, after| commits.borrow_mut().push(("commit", *after)))
            .on_revert(move |before| reverts.borrow_mut().push(("revert", *before)));
        let mut mounted = Mounted::of(|| {
            NumberInputProps::props()
                .label("Ratio")
                .transaction(transaction)
                .on_change(move |now| sink.borrow_mut().push(now))
                .build()
        });
        let at = mounted.drag_across(40.0);
        assert_eq!(value.get(), 15.0);

        mounted.send(cause(at));
        assert_eq!(value.get(), 5.0);
        assert_eq!(told.borrow().last(), Some(&5.0));
        let heard = told.borrow().len();

        mounted.send(moved(at.0 + 40.0, at.1));
        mounted.send(release(at.0 + 40.0, at.1));
        assert_eq!(value.get(), 5.0);
        assert_eq!(told.borrow().len(), heard);
        assert_eq!(*ended.borrow(), [("revert", 5.0)]);
        assert!(!transaction.is_open());
        assert!(texts(&mounted.tree).iter().any(|text| text == "5"));
    }
}

#[test]
fn a_drag_let_go_where_it_began_ends_with_one_revert_and_tells_no_number_twice() {
    let value = signal(5.0f32);
    let told = Rc::new(RefCell::new(Vec::new()));
    let ended = Rc::new(RefCell::new(Vec::new()));
    let (sink, commits, reverts) = (Rc::clone(&told), Rc::clone(&ended), Rc::clone(&ended));
    let transaction = Transaction::new(value)
        .on_commit(move |_, after| commits.borrow_mut().push(("commit", *after)))
        .on_revert(move |before| reverts.borrow_mut().push(("revert", *before)));
    let mut mounted = Mounted::of(|| {
        NumberInputProps::props()
            .label("Ratio")
            .transaction(transaction)
            .on_change(move |now| sink.borrow_mut().push(now))
            .build()
    });
    let at = mounted.drag_across(40.0);
    mounted.send(moved(at.0 - 40.0, at.1));
    assert_eq!(value.get(), 5.0);
    mounted.send(release(at.0 - 40.0, at.1));

    assert_eq!(*ended.borrow(), [("revert", 5.0)]);
    let told = told.borrow();
    assert_eq!(told.last(), Some(&5.0));
    assert!(told.windows(2).all(|pair| pair[0] != pair[1]), "{told:?}");
}

#[test]
fn a_drag_is_one_commit() {
    let value = signal(5.0f32);
    let commits = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&commits);
    let transaction = Transaction::new(value)
        .on_commit(move |before, after| sink.borrow_mut().push((*before, *after)));
    let mut mounted = Mounted::of(|| {
        NumberInputProps::props()
            .label("Ratio")
            .transaction(transaction)
            .build()
    });
    let at = mounted.drag_across(40.0);
    mounted.send(release(at.0, at.1));
    assert_eq!(*commits.borrow(), [(5.0, 15.0)]);
}

#[test]
fn an_input_freed_while_it_is_dragged_closes_the_transaction_it_was_handed() {
    let value = signal(5.0f32);
    let transaction = Transaction::new(value);
    let mut mounted = Mounted::of(|| {
        NumberInputProps::props()
            .label("Ratio")
            .transaction(transaction)
            .build()
    });
    mounted.drag_across(40.0);
    assert!(transaction.is_open());
    drop(mounted);
    assert!(!transaction.is_open());
    assert_eq!(value.get(), 5.0);
}

#[test]
fn escape_while_dragging_in_a_popover_ends_the_drag_and_leaves_it_open() {
    let (value, open) = (signal(5.0f32), signal(false));
    let mut mounted = Mounted::holding(|| {
        popover(
            PopoverProps::props()
                .open(open)
                .label("Frame")
                .trigger(crate::test_support::text_body("Frame"))
                .children(Children::new(move || {
                    Ok(vec![
                        button(ButtonProps::props().label("Reset").build())?,
                        number_input(
                            NumberInputProps::props()
                                .label("Ratio")
                                .value(value)
                                .build(),
                        )?,
                    ])
                }))
                .build(),
        )
        .unwrap()
    });
    open.set(true);
    mounted.settle();
    telar::testing::settle_motion();
    mounted.settle();

    mounted.drag_across(40.0);
    assert_eq!(value.get(), 15.0);
    mounted.send(named(NamedKey::Escape));
    assert_eq!(value.get(), 5.0);
    assert!(open.get(), "the first Escape is the drag's");
    mounted.send(named(NamedKey::Escape));
    assert!(!open.get());
}
