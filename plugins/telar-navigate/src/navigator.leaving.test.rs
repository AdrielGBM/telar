use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{Scoped, find_text, mount};
use telar::{
    ComponentList, HistoryStep, LayoutError, LayoutItem, LayoutStyle, Leave, LeaveCause, Location,
    LocationFormat, Route, RouteParams, RwSignal, Template, Text, WindowCommand, box_item,
    hold_leave, relayout_if_dirty, reset_layout_runtime, signal,
};

use crate::{
    KeptPages, NavHostProps, Navigator, PageEntry, PagePolicy, Passage, TabHostProps, TabStacks,
    nav_host, tab_host,
};

const POLICIES: [PagePolicy; 3] = [
    PagePolicy::KeepAlive(KeptPages::Last(10)),
    PagePolicy::KeepAlive(KeptPages::All),
    PagePolicy::Transient,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, RouteParams)]
struct Zoom {
    level: u32,
}

/// A place to write in, whose drafts are lost as their page goes.
#[derive(Clone, Copy, Debug, PartialEq, Route)]
enum Desk {
    #[route("/")]
    Home,
    #[route("/drafts/:id")]
    Draft {
        id: u32,
        #[params]
        zoom: Zoom,
    },
    #[route("/sign-in")]
    SignIn,
}

fn draft(id: u32) -> Desk {
    Desk::Draft {
        id,
        zoom: Zoom::default(),
    }
}

fn at(address: &str) -> Location {
    LocationFormat::root().parse(address).unwrap()
}

type Questions = Rc<RefCell<Vec<(Desk, Leave)>>>;

/// A desk whose every draft is unsaved until told otherwise.
struct Visit {
    tree: Scoped<ComponentList>,
    nav: Navigator<Desk>,
    is_unsaved: RwSignal<bool>,
    questions: Questions,
}

/// The template of a page, which holds its reader where it is a draft.
fn holding(
    is_unsaved: RwSignal<bool>,
    questions: Questions,
) -> impl Fn(Desk) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> + Clone {
    move |route| {
        if let Desk::Draft { .. } = route {
            let questions = questions.clone();
            hold_leave(
                move || is_unsaved.get(),
                move |leave| questions.borrow_mut().push((route, leave)),
            );
        }
        let name = name_of(route);
        let text = Text::declaring(move || name.clone(), LayoutStyle::new(), |t| t)?;
        Ok(vec![box_item(text)])
    }
}

fn name_of(route: Desk) -> String {
    match route {
        Desk::Home => "home".into(),
        Desk::Draft { id, .. } => format!("draft {id}"),
        Desk::SignIn => "sign in".into(),
    }
}

fn visit(stack: &[Desk], policy: PagePolicy) -> Visit {
    visit_over(Navigator::new(stack[0]), stack, policy)
}

fn visit_over(nav: Navigator<Desk>, stack: &[Desk], policy: PagePolicy) -> Visit {
    reset_layout_runtime();
    let is_unsaved = signal(true);
    let questions = Questions::default();
    let page = holding(is_unsaved, questions.clone());
    let tree = mount(
        move || {
            let page = Template::new(move |entry: PageEntry<Desk>| page(entry.route()));
            nav_host(
                NavHostProps::props()
                    .navigator(nav)
                    .page(page)
                    .policy(policy)
                    .build(),
            )
            .unwrap()
        },
        400,
        300,
    );
    let visit = Visit {
        tree,
        nav,
        is_unsaved,
        questions,
    };
    visit.frame();
    for page in &stack[1..] {
        visit.nav.push(*page);
        visit.frame();
    }
    visit
}

impl Visit {
    fn frame(&self) {
        relayout_if_dirty();
        self.tree.commands();
        relayout_if_dirty();
    }

    fn shows(&self, page: Desk) -> bool {
        self.frame();
        find_text(&self.tree, &name_of(page))
    }

    fn stack(&self) -> Vec<Desk> {
        self.nav.peek_stack(<[Desk]>::to_vec)
    }

    /// The pages asked about so far, in order.
    fn asked(&self) -> Vec<Desk> {
        let questions = self.questions.borrow();
        questions.iter().map(|(page, _)| *page).collect()
    }

    fn go(&self) {
        let (_, leave) = self.questions.borrow().last().cloned().expect("it asked");
        leave.go();
    }
}

type Move = fn(&Navigator<Desk>);

#[test]
fn a_move_that_takes_unsaved_work_away_asks_and_is_made_once_told_to() {
    let moves: [(&str, Move, &[Desk]); 6] = [
        ("pop", |nav| assert!(nav.pop()), &[Desk::Home]),
        ("back", |nav| assert!(nav.back()), &[Desk::Home]),
        ("pop_to", |nav| assert!(nav.pop_to(0)), &[Desk::Home]),
        ("pop_to_root", |nav| nav.pop_to_root(), &[Desk::Home]),
        (
            "replace",
            |nav| nav.replace(Desk::SignIn),
            &[Desk::Home, Desk::SignIn],
        ),
        ("reset", |nav| nav.reset(Desk::SignIn), &[Desk::SignIn]),
    ];
    for policy in POLICIES {
        for (how, move_it, arrives_at) in moves {
            let how = format!("{how}, {policy:?}");
            let visit = visit(&[Desk::Home, draft(1)], policy);
            move_it(&visit.nav);
            assert_eq!(visit.stack(), [Desk::Home, draft(1)], "{how}: it stays");
            assert!(visit.shows(draft(1)), "{how}");
            assert_eq!(visit.asked(), [draft(1)], "{how}");
            assert_eq!(visit.questions.borrow()[0].1.cause(), LeaveCause::Page);

            visit.go();
            assert_eq!(visit.stack(), arrives_at, "{how}");
            assert!(visit.shows(arrives_at[arrives_at.len() - 1]), "{how}");
            assert_eq!(visit.asked().len(), 1, "{how}: it is not asked twice");
        }
    }
}

#[test]
fn a_mouse_s_back_asks_and_is_answered_for_the_platform() {
    reset_layout_runtime();
    telar::backend::receive_location_history(vec![at("/"), at("/drafts/1")]);
    let nav = Navigator::new(Desk::Home).follow_location();
    let visit = visit_over(nav, &[Desk::Home], PagePolicy::default());
    assert!(telar::navigate_back(), "the press was used");
    assert_eq!(visit.asked(), [draft(1)]);
    assert_eq!(telar::location_history().len(), 2);

    visit.go();
    assert_eq!(telar::location_history(), [at("/")]);
    assert!(visit.shows(Desk::Home));
}

fn steps() -> Vec<HistoryStep> {
    let commands = telar::backend::take_window_commands();
    let steps = commands.into_iter().filter_map(|command| match command {
        WindowCommand::Navigate(update) => Some(update.step),
        _ => None,
    });
    steps.collect()
}

/// An app that follows the address, on an unsaved draft over two pages.
fn visit_followed(policy: PagePolicy) -> Visit {
    telar::backend::receive_location_history(vec![at("/"), at("/sign-in"), at("/drafts/1")]);
    let nav = Navigator::new(Desk::Home).follow_location();
    let visit = visit_over(nav, &[Desk::Home], policy);
    steps();
    visit
}

#[test]
fn the_platform_s_own_back_is_undone_while_the_person_is_asked() {
    for policy in POLICIES {
        for arrived in [&[at("/"), at("/sign-in")][..], &[at("/")]] {
            let visit = visit_followed(policy);
            telar::batch(|| telar::backend::receive_location_history(arrived.to_vec()));
            assert!(visit.shows(draft(1)));
            assert_eq!(visit.asked(), [draft(1)]);
            assert_eq!(telar::location_history().len(), 3);
            assert_eq!(steps(), [HistoryStep::Stay]);

            telar::batch(|| visit.go());
            assert_eq!(telar::location_history(), arrived);
            assert_eq!(steps(), [HistoryStep::Back(3 - arrived.len())]);
        }
    }
}

#[test]
fn a_second_back_while_being_asked_asks_again() {
    let visit = visit_followed(PagePolicy::default());
    telar::backend::receive_location_history(vec![at("/"), at("/sign-in")]);
    telar::backend::receive_location_history(vec![at("/")]);
    assert_eq!(visit.asked().len(), 2);
    assert_eq!(steps(), [HistoryStep::Stay, HistoryStep::Stay]);

    let (_, first) = visit.questions.borrow()[0].clone();
    first.go();
    assert_eq!(visit.stack().len(), 3, "the newest is the one to answer");
    visit.go();
    assert_eq!(telar::location_history(), [at("/")]);
}

#[test]
fn an_answer_given_at_once_leaves_the_platform_where_it_went() {
    reset_layout_runtime();
    telar::backend::receive_location_history(vec![at("/"), at("/drafts/1")]);
    let nav = Navigator::new(Desk::Home).follow_location();
    let page = Template::new(move |_: PageEntry<Desk>| {
        hold_leave(|| true, |leave| leave.go());
        Ok(Vec::new())
    });
    let _tree = mount(
        move || nav_host(NavHostProps::props().navigator(nav).page(page).build()).unwrap(),
        400,
        300,
    );
    steps();
    telar::batch(|| telar::backend::receive_location_history(vec![at("/")]));
    assert_eq!(nav.current(), Desk::Home);
    assert_eq!(telar::location_history(), [at("/")]);
    assert!(steps().is_empty());
}

#[test]
fn what_loses_no_work_asks_nothing() {
    let moves: [(&str, Move); 3] = [
        ("a page over it", |nav| nav.push(draft(2))),
        ("another parameter", |nav| {
            nav.replace(Desk::Draft {
                id: 1,
                zoom: Zoom { level: 2 },
            });
        }),
        ("a parameter visited", |nav| {
            nav.push(Desk::Draft {
                id: 1,
                zoom: Zoom { level: 2 },
            });
            nav.pop();
        }),
    ];
    for policy in POLICIES {
        for (how, move_it) in moves {
            let visit = visit(&[Desk::Home, draft(1)], policy);
            move_it(&visit.nav);
            visit.frame();
            assert!(visit.asked().is_empty(), "{how}, {policy:?}");
        }
        let visit = visit(&[Desk::Home, draft(1)], policy);
        visit.is_unsaved.set(false);
        visit.nav.pop();
        assert_eq!(visit.stack(), [Desk::Home], "saved, {policy:?}");
        assert!(visit.asked().is_empty());
    }
}

/// Two tabs of desks, the first of them on screen.
fn tabs() -> (TabStacks<u8, Desk>, Questions, Scoped<ComponentList>) {
    reset_layout_runtime();
    let stacks = TabStacks::new(signal(0u8), &[0, 1], |_| Navigator::new(Desk::Home));
    let questions = Questions::default();
    let (shown, page) = (stacks.clone(), holding(signal(true), questions.clone()));
    let tree = mount(
        move || {
            let page = Template::new(move |(_, entry): (u8, PageEntry<Desk>)| page(entry.route()));
            tab_host(TabHostProps::props().stacks(shown).page(page).build()).unwrap()
        },
        400,
        300,
    );
    (stacks, questions, tree)
}

#[test]
fn another_tab_asks_nothing_and_going_back_inside_one_does() {
    let (stacks, questions, tree) = tabs();
    let frame = || {
        relayout_if_dirty();
        tree.commands();
    };
    stacks.push(draft(1));
    frame();
    stacks.select(1);
    frame();
    stacks.select(0);
    frame();
    assert!(questions.borrow().is_empty());

    stacks.select(0);
    assert_eq!(questions.borrow().len(), 1, "home again from the draft");
    assert!(stacks.back());
    assert_eq!(questions.borrow().len(), 2);
    assert_eq!(stacks.depth(), 2);
}

#[test]
fn a_guard_that_refuses_the_page_asks_nothing() {
    let is_signed_in = signal(true);
    let nav = Navigator::new(Desk::Home).guarded(move |route| match route {
        Desk::Draft { .. } if !is_signed_in.get() => Passage::Redirect(Desk::SignIn),
        _ => Passage::Open,
    });
    let visit = visit_over(nav, &[Desk::Home, draft(1)], PagePolicy::default());
    visit.nav.pop();
    assert_eq!(visit.asked(), [draft(1)]);

    is_signed_in.set(false);
    assert!(visit.shows(Desk::SignIn));
    assert_eq!(visit.asked().len(), 1);
    visit.go();
    assert_eq!(
        visit.stack(),
        [Desk::Home, Desk::SignIn],
        "the page the question was about has gone already"
    );
}

#[test]
fn work_on_two_pages_is_asked_about_from_the_top_down() {
    for policy in POLICIES {
        let visit = visit(&[Desk::Home, draft(1), draft(2)], policy);
        visit.nav.pop_to_root();
        assert_eq!(visit.asked(), [draft(2)]);
        visit.go();
        assert_eq!(visit.asked(), [draft(2), draft(1)]);
        assert_eq!(visit.stack(), [Desk::Home, draft(1)]);
        assert!(
            visit.shows(draft(1)),
            "the question is asked where it is seen"
        );
        visit.go();
        assert_eq!(visit.stack(), [Desk::Home]);
    }
}

#[test]
fn closing_the_window_brings_the_page_with_the_work_back_into_view() {
    for policy in POLICIES {
        let visit = visit(&[Desk::Home, draft(1), draft(2), Desk::SignIn], policy);
        let closes = || telar::backend::take_window_commands().contains(&WindowCommand::Close);
        telar::window::close();
        assert_eq!(visit.asked(), [draft(2)], "the nearest to the top");
        assert!(visit.shows(draft(2)));
        visit.go();
        assert_eq!(visit.asked(), [draft(2), draft(1)]);
        assert!(visit.shows(draft(1)));
        assert!(!closes());
        visit.go();
        assert!(closes());
    }
}

#[test]
fn closing_the_window_asks_in_the_tab_the_work_is_in() {
    let (stacks, questions, tree) = tabs();
    let frame = || {
        relayout_if_dirty();
        tree.commands();
    };
    stacks.push(draft(1));
    frame();
    stacks.select(1);
    frame();
    telar::window::close();
    frame();
    assert_eq!(questions.borrow().len(), 1);
    assert_eq!(stacks.peek_active(), 0);
    assert!(find_text(&tree, &name_of(draft(1))));
}

#[test]
fn a_page_opened_while_being_asked_is_asked_about_too() {
    let visit = visit(&[Desk::Home, draft(1)], PagePolicy::default());
    visit.nav.pop();
    let (_, first) = visit.questions.borrow()[0].clone();
    visit.nav.push(draft(2));
    visit.frame();
    first.go();
    assert_eq!(visit.asked(), [draft(1), draft(2)]);
    assert_eq!(visit.stack().len(), 3);
    visit.go();
    assert_eq!(visit.stack(), [Desk::Home]);
}

/// A page whose own host has a stack of drafts, inside a stack of its own.
fn nested(outer: Navigator<Desk>, inner: Navigator<Desk>) -> (Scoped<ComponentList>, Questions) {
    reset_layout_runtime();
    let questions = Questions::default();
    let page = holding(signal(true), questions.clone());
    let tree = mount(
        move || {
            let page = Template::new(move |entry: PageEntry<Desk>| {
                if entry.route() == Desk::Home {
                    return Ok(Vec::new());
                }
                let page = page.clone();
                let page = Template::new(move |entry: PageEntry<Desk>| page(entry.route()));
                Ok(vec![nav_host(
                    NavHostProps::props().navigator(inner).page(page).build(),
                )?])
            });
            nav_host(NavHostProps::props().navigator(outer).page(page).build()).unwrap()
        },
        400,
        300,
    );
    outer.push(Desk::SignIn);
    settle(&tree);
    inner.push(draft(1));
    settle(&tree);
    (tree, questions)
}

fn settle(tree: &Scoped<ComponentList>) {
    relayout_if_dirty();
    tree.commands();
    relayout_if_dirty();
}

#[test]
fn work_in_a_nested_host_holds_the_page_around_it() {
    let (outer, inner) = (Navigator::new(Desk::Home), Navigator::new(Desk::Home));
    let (_tree, questions) = nested(outer, inner);
    assert!(outer.pop());
    assert_eq!(outer.depth(), 2);
    assert_eq!(questions.borrow().len(), 1);
    let leave = questions.borrow()[0].1.clone();
    leave.go();
    assert_eq!(outer.depth(), 1);
}

#[test]
fn work_let_go_with_its_page_is_not_asked_about_again_while_the_page_is_kept() {
    let (outer, inner) = (Navigator::new(Desk::Home), Navigator::new(Desk::Home));
    let (tree, questions) = nested(outer, inner);
    inner.pop();
    let leave = questions.borrow()[0].1.clone();
    leave.go();
    settle(&tree);
    assert!(outer.pop());
    assert_eq!(questions.borrow().len(), 1, "it was answered for");
    assert_eq!(outer.depth(), 1);
}
