use std::cell::Cell;
use std::rc::Rc;

use layout_core::LayoutStyle;
use platform_core::{KeySequence, NamedKey};
use renderer_core::RectStyle;
use ui_core::{CommandScope, DeclaredCommand, StyledContainer, commands_from};

use super::*;
use crate::testing::{mount, named, route};

/// A panel that does nothing but count how often it is made.
struct Counted;

impl Panel for Counted {
    fn title(&self) -> String {
        "Counted".into()
    }

    fn describe(&self, view: &mut View) {
        view.text("counted");
    }
}

#[test]
fn a_panel_is_made_only_in_a_build_that_can_show_it() {
    let made = Rc::new(Cell::new(0));
    let counting = Rc::clone(&made);
    register(move || {
        counting.set(counting.get() + 1);
        Counted
    });
    assert_eq!(made.get(), u32::from(cfg!(feature = "panels")));
}

#[test]
fn what_happens_is_put_in_words_only_in_a_build_that_can_show_it() {
    let written = Rc::new(Cell::new(0));
    let entry = || {
        written.set(written.get() + 1);
        Entry::new("Load").with("todos").about(1)
    };
    let log = register(|| Counted);
    log.record(entry);
    log.begin(entry).finish(PanelTone::Success);
    drop(log.begin(entry));
    assert_eq!(written.get(), 3 * u32::from(cfg!(feature = "panels")));
}

#[derive(Clone, PartialEq)]
struct Help;

impl DeclaredCommand for Help {
    fn name(&self) -> std::borrow::Cow<'static, str> {
        "help".into()
    }

    fn label(&self) -> String {
        "Help".into()
    }

    fn keys(&self) -> Vec<KeySequence> {
        vec![KeySequence::parse("F1").unwrap()]
    }
}

/// Finding out which command was out of reach asks tables the press itself never does.
#[test]
fn why_nobody_took_a_press_is_worked_out_only_in_a_build_that_can_show_it() {
    let asked = Rc::new(Cell::new(0));
    let asking = Rc::clone(&asked);
    let mut tree = mount(
        || {
            let list = move || {
                asking.set(asking.get() + 1);
                vec![Help]
            };
            let style = LayoutStyle::new().width(10.0).height(10.0);
            StyledContainer::new(style, |_| RectStyle::default(), vec![])
                .unwrap()
                .commands(commands_from(CommandScope::Within, list, |_| {}))
        },
        10,
        10,
    );
    asked.set(0);
    route(&mut tree, &named(NamedKey::F1));
    assert_eq!(asked.get(), u32::from(cfg!(feature = "panels")));
}
