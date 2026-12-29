use telar::testing::{Scoped, mount};
use telar::{ComponentList, Container, HistoryStep, LayoutStyle, Leave, reset_layout_runtime};

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Home,
    Reading,
    Settings,
}

const SECTIONS: [Section; 3] = [Section::Home, Section::Reading, Section::Settings];

#[derive(Clone, Debug, PartialEq, telar::Route)]
enum Page {
    #[route("/")]
    Home,
    #[route("/reading")]
    Library,
    #[route("/reading/:id")]
    Text { id: u32 },
    #[route("/settings", title = "Settings")]
    Settings,
    #[route("/help")]
    Help,
}

use Page::{Help, Home, Library};
use Section::{Reading, Settings};

fn text(id: u32) -> Page {
    Page::Text { id }
}

impl Section {
    fn root(self) -> Page {
        match self {
            Section::Home => Home,
            Reading => Library,
            Settings => Page::Settings,
        }
    }
}

impl Page {
    fn section(&self) -> Option<Section> {
        match self {
            Home => Some(Section::Home),
            Library | Page::Text { .. } => Some(Reading),
            Page::Settings => Some(Settings),
            Help => None,
        }
    }
}

fn unfollowed() -> TabStacks<Section, Page> {
    TabStacks::new(signal(Section::Home), &SECTIONS, |section| {
        Navigator::new(section.root())
    })
}

fn following() -> TabStacks<Section, Page> {
    unfollowed().follow_location(Page::section)
}

/// The platform goes to `pages` by itself, as a browser does as its back is pressed or its address edited: in one batch, as every event reaches an app.
fn go_to(pages: &[Page]) {
    batch(|| telar::backend::receive_location_history(addresses(pages)));
}

fn addresses(pages: &[Page]) -> Vec<telar::Location> {
    pages.iter().map(Route::to_location).collect()
}

fn stack_of(stacks: &TabStacks<Section, Page>, section: Section) -> Vec<Page> {
    let nav = stacks.navigator_for(&section).unwrap();
    nav.peek_stack(<[Page]>::to_vec)
}

fn steps() -> Vec<HistoryStep> {
    telar::backend::take_window_commands()
        .into_iter()
        .filter_map(|command| match command {
            telar::WindowCommand::Navigate(update) => Some(update.step),
            _ => None,
        })
        .collect()
}

#[test]
fn an_address_opens_the_tab_of_its_page_on_top_of_the_root_of_that_tab() {
    for (page, section, stack) in [
        (Home, Section::Home, vec![Home]),
        (Library, Reading, vec![Library]),
        (text(7), Reading, vec![Library, text(7)]),
        (Page::Settings, Settings, vec![Page::Settings]),
    ] {
        go_to(&[page]);
        let stacks = following();
        assert_eq!(stacks.peek_active(), section);
        assert_eq!(stack_of(&stacks, section), stack);
        assert_eq!(telar::location_history(), addresses(&stack));
    }
}

#[test]
fn a_page_of_no_tab_opens_in_the_one_on_screen() {
    go_to(&[Library, Help]);
    let stacks = following();
    assert_eq!(stacks.peek_active(), Reading);
    assert_eq!(stack_of(&stacks, Reading), [Library, Help]);

    stacks.select(Settings);
    assert!(telar::push_location(Help.to_location()));
    assert_eq!(stacks.peek_active(), Settings);
    assert_eq!(stack_of(&stacks, Settings), [Page::Settings, Help]);
}

#[test]
fn an_address_of_no_page_leaves_the_tab_and_its_pages_as_they_were() {
    let stacks = following();
    stacks.select(Reading);
    stacks.push(text(7));
    steps();
    batch(|| {
        telar::backend::receive_location_history(vec![telar::Location::from_segments(["gone"])])
    });
    assert_eq!(stacks.peek_active(), Reading);
    assert_eq!(stack_of(&stacks, Reading), [Library, text(7)]);
    assert_eq!(
        telar::location_history(),
        addresses(&[Library, text(7)]),
        "and the address is corrected"
    );
    assert_eq!(steps(), [HistoryStep::Replace]);
}

#[test]
fn selecting_a_tab_adds_an_entry_for_each_page_it_is_deep() {
    let stacks = following();
    steps();
    stacks.select(Reading);
    stacks.push(text(7));
    stacks.select(Settings);
    stacks.select(Reading);
    assert_eq!(
        steps(),
        [
            HistoryStep::Visit(1),
            HistoryStep::Push(1),
            HistoryStep::Visit(1),
            HistoryStep::Visit(2),
        ]
    );
    assert_eq!(telar::location_history(), addresses(&[Library, text(7)]));
}

#[test]
fn a_tab_bar_that_writes_the_active_tab_itself_visits_it_too() {
    let stacks = following();
    steps();
    stacks.active_signal().set(Settings);
    assert_eq!(steps(), [HistoryStep::Visit(1)]);
    assert_eq!(telar::location_history(), addresses(&[Page::Settings]));
}

#[test]
fn the_back_of_the_platform_walks_out_of_a_tab_and_leaves_its_pages_standing() {
    let stacks = following();
    stacks.push(Help);
    stacks.select(Reading);
    stacks.push(text(7));
    stacks.push(text(8));
    steps();

    for (pages, section) in [
        (vec![Library, text(7)], Reading),
        (vec![Library], Reading),
        (vec![Home, Help], Section::Home),
    ] {
        go_to(&pages);
        assert_eq!(stacks.peek_active(), section);
        assert_eq!(stack_of(&stacks, section), pages);
    }
    assert!(steps().is_empty(), "the platform is there already");
    assert_eq!(stack_of(&stacks, Reading), [Library]);

    go_to(&[Library, text(7), text(8)]);
    assert_eq!(stacks.peek_active(), Reading, "and forward again");
    assert_eq!(stack_of(&stacks, Section::Home), [Home, Help]);
}

#[test]
fn a_link_to_a_page_of_another_tab_opens_it_there_as_one_visit() {
    let stacks = following();
    steps();
    assert!(telar::push_location(text(7).to_location()));
    assert_eq!(stacks.peek_active(), Reading);
    assert_eq!(stack_of(&stacks, Reading), [Library, text(7)]);
    assert_eq!(stack_of(&stacks, Section::Home), [Home]);
    assert_eq!(steps(), [HistoryStep::Visit(2)]);

    stacks.select(Section::Home);
    steps();
    assert!(telar::replace_location(text(8).to_location()));
    assert_eq!(stack_of(&stacks, Reading), [Library, text(7), text(8)]);
    assert_eq!(steps(), [HistoryStep::Visit(3)], "in place of nothing");
}

#[test]
fn a_link_to_the_root_of_a_tab_goes_to_the_top_of_it() {
    go_to(&[Library, text(7)]);
    let stacks = following();
    steps();
    assert!(telar::push_location(Library.to_location()));
    assert_eq!(stack_of(&stacks, Reading), [Library]);
    assert_eq!(steps(), [HistoryStep::Back(1)]);
}

#[test]
fn a_link_followed_to_another_tab_keeps_the_anchor_it_names() {
    let _stacks = following();
    steps();
    let anchor = text(7).to_location().with_fragment("notes");
    assert!(telar::push_location(anchor.clone()));
    let mut history = addresses(&[Library, text(7)]);
    history.push(anchor);
    assert_eq!(telar::location_history(), history);
    assert_eq!(steps(), [HistoryStep::Visit(3)]);
}

#[test]
fn selecting_the_active_tab_goes_to_its_root_however_it_was_opened() {
    let stacks = following();
    stacks.navigator_for(&Reading).unwrap().reset(text(7));
    stacks.select(Reading);
    assert_eq!(stack_of(&stacks, Reading), [text(7)]);
    stacks.select(Reading);
    assert_eq!(stack_of(&stacks, Reading), [Library]);
    assert_eq!(telar::location_history(), addresses(&[Library]));
}

#[test]
fn the_app_s_own_back_crosses_tabs_only_with_tab_history() {
    let stacks = following();
    stacks.select(Reading);
    assert!(!telar::can_navigate_back());
    assert!(!telar::history_back());
    assert_eq!(stacks.peek_active(), Reading);
    drop(stacks);

    let stacks = unfollowed()
        .follow_location(Page::section)
        .with_tab_history();
    go_to(&[Home]);
    stacks.push(Help);
    stacks.select(Reading);
    stacks.push(text(7));
    steps();
    assert!(telar::history_back());
    assert!(telar::can_navigate_back());
    assert!(telar::history_back());
    assert_eq!(stacks.peek_active(), Section::Home);
    assert_eq!(steps(), [HistoryStep::Back(1), HistoryStep::Back(1)]);
    assert_eq!(telar::location_history(), addresses(&[Home, Help]));
}

#[test]
fn the_app_s_back_after_the_platform_s_goes_past_the_tabs_it_already_left() {
    let stacks = following().with_tab_history();
    go_to(&[Home]);
    stacks.select(Reading);
    stacks.select(Settings);
    go_to(&[Library]);
    assert!(telar::history_back());
    assert_eq!(stacks.peek_active(), Section::Home);
    assert!(!telar::can_navigate_back());
    assert!(!telar::history_back());
}

#[test]
fn a_tab_answers_for_its_title_and_its_guard() {
    telar::backend::init_surface_title("App", "App");
    let stacks = unfollowed();
    let reading = stacks.navigator_for(&Reading).unwrap();
    let _ = reading.guarded(|page| match page {
        Page::Text { id: 0 } => crate::Passage::Redirect(Library),
        _ => crate::Passage::Open,
    });
    let stacks = stacks.follow_location(Page::section);
    assert!(telar::push_location(text(0).to_location()));
    assert_eq!(stack_of(&stacks, Reading), [Library]);
    assert_eq!(telar::location_history(), addresses(&[Library]));

    stacks.select(Settings);
    assert_eq!(telar::peek_surface_title(), "Settings — App");
    stacks.select(Reading);
    assert_eq!(telar::peek_surface_title(), "App");
}

type Questions = Rc<RefCell<Vec<Leave>>>;

/// The tabs shown, each page but the root of a tab holding work a person would lose.
fn mount_drafts(stacks: &TabStacks<Section, Page>) -> (Scoped<ComponentList>, Questions) {
    reset_layout_runtime();
    let asked: Questions = Rc::default();
    let (stacks, questions) = (stacks.clone(), asked.clone());
    let tree = mount(
        move || {
            let host: TabHost<_, _> = TabHost::new(
                stacks,
                move |section: &Section, page: PageEntry<Page>| {
                    if page.route() != section.root() {
                        let questions = questions.clone();
                        telar::hold_leave(|| true, move |leave| questions.borrow_mut().push(leave));
                    }
                    filled(Vec::new())
                },
                TabSettings::default(),
            )
            .unwrap();
            Container::new(LayoutStyle::new().flex_column(), vec![box_item(host)]).unwrap()
        },
        400,
        300,
    );
    (tree, asked)
}

#[test]
fn an_address_that_takes_work_away_in_another_tab_waits_there_for_the_answer() {
    let stacks = following();
    stacks.select(Reading);
    let (tree, asked) = mount_drafts(&stacks);
    stacks.push(text(7));
    let _ = tree.commands().len();
    stacks.select(Section::Home);
    let _ = tree.commands().len();

    go_to(&[Library, text(8)]);
    assert_eq!(stacks.peek_active(), Reading, "where the work is");
    assert_eq!(stack_of(&stacks, Reading), [Library, text(7)]);
    assert_eq!(telar::location_history(), addresses(&[Library, text(7)]));

    let question = asked.borrow_mut().pop().expect("the person is asked");
    question.go();
    assert_eq!(stack_of(&stacks, Reading), [Library, text(8)]);
    assert_eq!(telar::location_history(), addresses(&[Library, text(8)]));
}
