use std::cell::Cell;
use std::rc::Rc;

use telar::testing::{PlayResult, Query, Visitor, by_role};
use telar::{
    App, Container, Key, LayoutItem, LayoutStyle, NamedKey, OwnerId, Role, ask_to_leave,
    owner_in_force,
};

use crate::{LeaveDialogProps, leave_dialog, strings};

/// A window with nothing in it but unsaved work.
#[derive(Clone, Default)]
struct Editor {
    page: Rc<Cell<Option<OwnerId>>>,
}

impl App for Editor {
    fn root(&self) -> Box<dyn LayoutItem> {
        self.page.set(owner_in_force());
        let dialog =
            leave_dialog(LeaveDialogProps::props().dirty(true).build()).expect("the dialog builds");
        let fills = LayoutStyle::new().grow(1.0);
        Box::new(Container::new(fills, vec![dialog]).expect("the page builds"))
    }
}

fn open(editor: &Editor) -> Visitor {
    Visitor::of(editor.clone()).expect("the editor starts")
}

fn questions(visitor: &Visitor) -> usize {
    visitor.find_all(&by_role(Role::AlertDialog)).len()
}

fn button(visitor: &Visitor, words: &'static str) -> Query {
    by_role(Role::Button).named(visitor.within(|| strings::text(words)))
}

#[test]
fn a_window_closed_again_and_again_with_the_question_up_stands_and_the_question_with_it()
-> PlayResult {
    let mut visitor = open(&Editor::default());
    let discard = button(&visitor, strings::DISCARD);
    visitor.request_close()?;
    visitor.tab()?;
    visitor.expect_focused(discard.clone())?;
    for _ in 0..3 {
        visitor.request_close()?;
        assert_eq!(questions(&visitor), 1);
        visitor.expect_focused(discard.clone())?;
    }
    visitor.click(discard)?;
    visitor
        .settle()
        .expect_err("the answer to the last request closes the window");
    Ok(())
}

#[test]
fn a_person_who_kept_editing_is_asked_again_the_next_time_they_close() -> PlayResult {
    let mut visitor = open(&Editor::default());
    let keep = button(&visitor, strings::KEEP_EDITING);
    for _ in 0..2 {
        visitor.request_close()?;
        visitor.click(keep.clone())?;
        assert_eq!(questions(&visitor), 0);
        visitor.request_close()?;
        visitor.press(Key::Named(NamedKey::Escape))?;
        assert_eq!(questions(&visitor), 0);
    }
    visitor.request_close()?;
    assert_eq!(questions(&visitor), 1);
    Ok(())
}

#[test]
fn staying_lets_go_of_what_leaving_would_have_done() -> PlayResult {
    let editor = Editor::default();
    let mut visitor = open(&editor);
    let page = editor.page.get().expect("a page is built under an owner");
    let move_away = Rc::new(());
    let ask = |visitor: &mut Visitor| {
        let held = move_away.clone();
        visitor.within(|| assert!(ask_to_leave(vec![page], move || drop(held))));
        visitor.settle()
    };
    ask(&mut visitor)?;
    assert_eq!(Rc::strong_count(&move_away), 2);
    visitor.click(button(&visitor, strings::KEEP_EDITING))?;
    assert_eq!(Rc::strong_count(&move_away), 1);

    ask(&mut visitor)?;
    visitor.press(Key::Named(NamedKey::Escape))?;
    assert_eq!(Rc::strong_count(&move_away), 1);
    Ok(())
}
