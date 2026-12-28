use reactive_core::{OwnerId, RwSignal, dispose_owner, effect, owner_scope, signal};

use super::*;
use crate::Surface;

/// A page of the application: work that may be unsaved, and every question asked about it.
struct Page {
    owner: OwnerId,
    unsaved: RwSignal<bool>,
    asked: Rc<RefCell<Vec<Leave>>>,
}

impl Page {
    fn new() -> Self {
        let scope = owner_scope();
        Self::inside(scope.id()).holding()
    }

    fn inside(owner: OwnerId) -> Self {
        Self {
            owner,
            unsaved: signal(true),
            asked: Rc::default(),
        }
    }

    fn holding(self) -> Self {
        let (unsaved, asked) = (self.unsaved, self.asked.clone());
        hold_leave(
            move || unsaved.get(),
            move |leave| asked.borrow_mut().push(leave),
        );
        self
    }

    fn questions(&self) -> usize {
        self.asked.borrow().len()
    }

    fn question(&self) -> Leave {
        self.asked.borrow().last().cloned().expect("it was asked")
    }
}

/// Counts the moves that were made.
fn moves() -> (Rc<Cell<usize>>, impl Fn() + Clone) {
    let made = Rc::new(Cell::new(0));
    let counted = made.clone();
    (made, move || counted.set(counted.get() + 1))
}

#[test]
fn nothing_unsaved_leaves_the_move_to_the_caller() {
    let page = Page::new();
    page.unsaved.set(false);
    let (made, go) = moves();
    assert!(!ask_to_leave(vec![page.owner], go.clone()));
    assert!(!ask_to_close(go));
    assert_eq!((made.get(), page.questions()), (0, 0));
}

#[test]
fn unsaved_work_is_asked_about_once_per_attempt_and_leaves_once() {
    let page = Page::new();
    let (made, go) = moves();
    assert!(ask_to_leave(vec![page.owner], go));
    assert_eq!((made.get(), page.questions()), (0, 1));
    assert_eq!(page.question().cause(), LeaveCause::Page);

    page.question().go();
    page.question().go();
    assert_eq!((made.get(), page.questions()), (1, 1));
}

#[test]
fn an_answer_to_an_earlier_question_leaves_nowhere() {
    let page = Page::new();
    let (made, go) = moves();
    ask_to_leave(vec![page.owner], go.clone());
    let earlier = page.question();
    ask_to_close(go);
    earlier.go();
    assert_eq!(made.get(), 0, "the person was asked again since");
    page.question().go();
    assert_eq!(made.get(), 1);
}

#[test]
fn a_hold_deep_inside_a_page_holds_that_page_and_no_other() {
    let (outer, inner) = {
        let outer = owner_scope();
        let form = owner_scope();
        (outer.id(), Page::inside(form.id()).holding())
    };
    let beside = owner_scope().id();
    let (made, go) = moves();
    assert!(!ask_to_leave(vec![beside], go.clone()));
    assert!(ask_to_leave(vec![outer], go));
    assert_eq!((made.get(), inner.questions()), (0, 1));
}

#[test]
fn a_hold_goes_with_its_owner() {
    let page = Page::new();
    dispose_owner(page.owner);
    let (made, go) = moves();
    assert!(!ask_to_close(go));
    assert_eq!((made.get(), page.questions()), (0, 0));
}

#[test]
fn work_held_in_two_pages_is_asked_about_one_after_the_other() {
    let (beneath, top) = (Page::new(), Page::new());
    let (made, go) = moves();
    assert!(ask_to_leave(vec![top.owner, beneath.owner], go));
    assert_eq!((top.questions(), beneath.questions()), (1, 0));

    top.question().go();
    assert_eq!((top.questions(), beneath.questions()), (1, 1));
    assert_eq!(made.get(), 0, "there is work on the page beneath too");

    beneath.question().go();
    assert_eq!(made.get(), 1);
    assert_eq!((top.questions(), beneath.questions()), (1, 1));
}

#[test]
fn a_hold_on_one_window_does_not_hold_another() {
    let (editor, viewer) = (Surface::new(), Surface::new());
    let page = editor.with_entered(Page::new);
    let (made, go) = moves();
    assert!(!viewer.with_entered(|| ask_to_close(go.clone())));
    assert!(editor.with_entered(|| ask_to_close(go)));
    assert_eq!((made.get(), page.questions()), (0, 1));
    assert_eq!(page.question().cause(), LeaveCause::Window);
}

#[test]
fn work_on_a_page_taken_away_counts_again_once_it_is_come_back_to() {
    let (tab_stands, page_stands) = (signal(true), signal(true));
    let tab = owner_scope();
    hold_only_while(move || tab_stands.get());
    let scope = owner_scope();
    hold_only_while(move || page_stands.get());
    let page = Page::inside(scope.id()).holding();
    drop((scope, tab));

    let asks = || ask_to_close(|| {});
    assert!(asks());
    page_stands.set(false);
    assert!(!asks());
    page_stands.set(true);
    tab_stands.set(false);
    assert!(!asks(), "nor where what is around it was taken away");
    tab_stands.set(true);
    assert!(asks());
    assert_eq!(page.questions(), 2);
}

#[test]
fn asking_and_leaving_run_on_the_surface_of_each() {
    let (editor, shell) = (Surface::new(), Surface::new());
    let here = || HomeSurface::here().handle();
    let (asked_on, went_on) = (Rc::new(Cell::new(None)), Rc::new(Cell::new(None)));
    let leaving = Rc::new(RefCell::new(None));
    let page = editor.with_entered(|| {
        let scope = owner_scope();
        let (asked_on, leaving) = (asked_on.clone(), leaving.clone());
        hold_leave(
            || true,
            move |leave| {
                asked_on.set(here());
                leaving.replace(Some(leave));
            },
        );
        scope.id()
    });
    shell.with_entered(|| {
        let went_on = went_on.clone();
        ask_to_leave(vec![page], move || went_on.set(here()));
    });
    assert_eq!(asked_on.get(), Some(editor.handle()));

    let leave: Leave = leaving.take().expect("it was asked");
    editor.with_entered(|| leave.go());
    assert_eq!(went_on.get(), Some(shell.handle()));
}

#[test]
fn being_asked_subscribes_nobody_to_what_is_unsaved() {
    let page = Page::new();
    let attempts = Rc::new(Cell::new(0));
    let (counted, owner) = (attempts.clone(), page.owner);
    effect(move || {
        counted.set(counted.get() + 1);
        ask_to_leave(vec![owner], || {});
    });
    page.unsaved.set(false);
    page.unsaved.set(true);
    assert_eq!(attempts.get(), 1);
}
