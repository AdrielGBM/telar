use reactive_core::{OwnerId, RwSignal, batch, dispose_owner, effect, owner_scope, signal};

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

/// A place in view or behind another, which stands while its signal says so.
struct Place {
    stands: RwSignal<bool>,
    covered_by: Vec<OwnerId>,
    is_shown: Rc<Cell<bool>>,
}

impl Place {
    fn new(stands: RwSignal<bool>) -> Self {
        Self {
            stands,
            covered_by: Vec::new(),
            is_shown: Rc::new(Cell::new(true)),
        }
    }
}

impl HoldPlace for Place {
    fn stands(&self) -> bool {
        self.stands.get()
    }

    fn covered_by(&self) -> Vec<OwnerId> {
        self.covered_by.clone()
    }

    fn show(&self) -> bool {
        !self.is_shown.replace(true)
    }
}

#[test]
fn work_out_of_sight_is_asked_about_once_it_is_brought_into_view() {
    let over = Page::new();
    let is_shown = Rc::new(Cell::new(false));
    let seen = Rc::new(Cell::new(None));
    let scope = owner_scope();
    place_holds(Place {
        covered_by: vec![over.owner],
        is_shown: is_shown.clone(),
        ..Place::new(signal(true))
    });
    let leaving = Rc::new(RefCell::new(None));
    let (shown, seen_by_question, asked) = (is_shown.clone(), seen.clone(), leaving.clone());
    hold_leave(
        || true,
        move |leave| {
            seen_by_question.set(Some(shown.get()));
            asked.replace(Some(leave));
        },
    );
    drop(scope);

    let (made, go) = moves();
    batch(|| {
        assert!(ask_to_close(go));
        assert_eq!(over.questions(), 1, "what is over it is asked about first");
        over.question().go();
        assert!(is_shown.get());
        assert_eq!(seen.get(), None, "asked once what it took has settled");
    });
    assert_eq!(seen.get(), Some(true));
    leaving.take().expect("it was asked").go();
    assert_eq!(made.get(), 1);
}

#[test]
fn the_platform_is_told_while_there_is_work_to_lose() {
    let told = || {
        let commands = platform_core::take_window_commands();
        let held = commands.into_iter().filter_map(|command| match command {
            WindowCommand::HoldUnload(is_held) => Some(is_held),
            _ => None,
        });
        held.collect::<Vec<_>>()
    };
    let (first, stands) = (Page::new(), signal(true));
    assert_eq!(told(), [true]);
    let scope = owner_scope();
    place_holds(Place::new(stands));
    let second = Page::inside(scope.id()).holding();
    drop(scope);
    assert!(told().is_empty(), "one is as good as two");

    first.unsaved.set(false);
    assert!(told().is_empty());
    stands.set(false);
    assert_eq!(told(), [false], "a page taken away has nothing to lose");
    stands.set(true);
    assert_eq!(told(), [true]);
    dispose_owner(second.owner);
    assert_eq!(told(), [false]);
}

#[test]
fn work_on_a_page_taken_away_counts_again_once_it_is_come_back_to() {
    let (tab_stands, page_stands) = (signal(true), signal(true));
    let tab = owner_scope();
    place_holds(Place::new(tab_stands));
    let scope = owner_scope();
    place_holds(Place::new(page_stands));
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

#[test]
fn a_question_is_up_while_the_application_keeps_what_answers_it() {
    let (editor, viewer) = (Surface::new(), Surface::new());
    let page = editor.with_entered(Page::new);
    let is_up = || editor.with_entered(is_asking_to_leave);
    assert!(!is_up());

    editor.with_entered(|| ask_to_close(|| {}));
    assert!(is_up());
    assert!(
        !viewer.with_entered(is_asking_to_leave),
        "nor on another window"
    );
    page.asked.take();
    assert!(!is_up(), "let go of, as by a person who stays");

    editor.with_entered(|| ask_to_close(|| {}));
    page.question().go();
    assert!(!is_up(), "answered, whoever still keeps it");
}

#[test]
fn what_holds_work_to_lose_is_named_by_the_owner_it_was_made_under() {
    let (first, second) = (Page::new(), Page::new());
    assert_eq!(holds_in_force(), [second.owner, first.owner]);
    second.unsaved.set(false);
    assert_eq!(holds_in_force(), [first.owner]);
    dispose_owner(first.owner);
    assert!(holds_in_force().is_empty());
}
