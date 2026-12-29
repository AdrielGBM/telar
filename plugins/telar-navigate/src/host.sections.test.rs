use std::cell::{Cell, RefCell};
use std::rc::Rc;

use telar::testing::{Scoped, find_text, key_with, mount, press, rect_of, release, route};
use telar::{
    ComponentList, Delivery, DrawCommand, Input, Key, LayoutScrollArea, LayoutStyle, Leave, Lines,
    ModifiersState, ReactiveList, Route, RouteParams, ScrollDelta, Service, Text, box_item,
    hold_leave, on_cleanup, provide, relayout_if_dirty, reset_layout_runtime, signal, use_service,
};

use super::*;
use crate::Passage;

const POLICIES: [PagePolicy; 2] = [
    PagePolicy::KeepAlive(KeptPages::Last(0)),
    PagePolicy::Transient,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, RouteParams)]
struct Filter {
    page: u32,
}

/// An application whose settings have a menu of their own, and whose account pages, inside them, have another.
#[derive(Clone, Copy, Debug, PartialEq, Route)]
enum App {
    #[route("/")]
    Home,
    #[route("/settings")]
    General(#[params] Filter),
    #[route("/settings/sounds")]
    Sounds,
    #[route("/settings/account")]
    Profile,
    #[route("/settings/account/keys")]
    Keys,
}

use App::{General, Home, Keys, Profile, Sounds};

const GENERAL: App = General(Filter { page: 0 });

#[derive(Clone, Copy, Debug, PartialEq)]
enum Section {
    Settings,
    Account,
}

impl App {
    fn sections(self) -> Vec<Section> {
        match self {
            Home => vec![],
            General(_) | Sounds => vec![Section::Settings],
            Profile | Keys => vec![Section::Settings, Section::Account],
        }
    }

    fn name(self) -> &'static str {
        match self {
            Home => "home page",
            General(_) => "general page",
            Sounds => "sounds page",
            Profile => "profile page",
            Keys => "keys page",
        }
    }
}

/// The name of the section around whatever asks for it.
#[derive(Clone, Service)]
struct Inside(Section);

fn line(text: impl Fn() -> String + 'static) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Text::declaring(text, LayoutStyle::new(), |t| t)?))
}

#[derive(Default)]
struct Log {
    built: RefCell<Vec<Section>>,
    gone: RefCell<Vec<Section>>,
    pages: Cell<usize>,
    questions: RefCell<Vec<Leave>>,
    arrivals: Cell<usize>,
}

/// What a section shows: its name and a field over a list, beside its pages.
fn section(
    (named, inside): (Section, Children),
    log: Rc<Log>,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    log.built.borrow_mut().push(named);
    let typed = signal(String::new());
    if named == Section::Account {
        let asked = log.clone();
        hold_leave(
            move || typed.with(|typed| !typed.is_empty()),
            move |leave| asked.questions.borrow_mut().push(leave),
        );
    }
    provide(Inside(named)).expect("a section provides itself once");
    on_cleanup(move || log.gone.borrow_mut().push(named));
    let list = LayoutScrollArea::new(
        LayoutStyle::new().width(180.0).height(40.0),
        box_item(Container::new(
            LayoutStyle::new().flex_column().height(400.0),
            vec![line(move || format!("top of {named:?}"))?],
        )?),
    )?;
    let menu = Container::new(
        LayoutStyle::new().flex_column().width(180.0),
        vec![
            line(move || format!("{named:?}: {}", typed.get()))?,
            box_item(Input::declaring(
                typed,
                Lines::One,
                LayoutStyle::new().width(100.0),
                |t| t,
            )?),
            box_item(list),
        ],
    )?;
    let pages = Container::new(LayoutStyle::new().flex_column().grow(1.0), inside.build()?)?;
    let row = LayoutStyle::new().flex_row().grow(1.0);
    Ok(vec![box_item(Container::new(
        row,
        vec![box_item(menu), box_item(pages)],
    )?)])
}

struct Visit {
    tree: Scoped<ComponentList>,
    nav: Navigator<App>,
    log: Rc<Log>,
}

fn visit(policy: PagePolicy) -> Visit {
    visit_over(Navigator::new(Home), policy)
}

fn visit_over(nav: Navigator<App>, policy: PagePolicy) -> Visit {
    reset_layout_runtime();
    let log = Rc::new(Log::default());
    let logged = log.clone();
    let tree = mount(
        move || {
            let (pages, arrivals) = (logged.clone(), logged.clone());
            let page = Template::new(move |page: PageEntry<App>| {
                pages.pages.set(pages.pages.get() + 1);
                let name = page.route().name();
                let around = use_service::<Inside>();
                Ok(vec![line(move || match &around {
                    Some(Inside(section)) => format!("{name} in {section:?}"),
                    None => name.to_string(),
                })?])
            });
            nav_host(
                NavHostProps::props()
                    .navigator(nav)
                    .sections(App::sections)
                    .page(page)
                    .waiting(Children::new(|| Ok(vec![line(|| "one moment".into())?])))
                    .section(Template::new(move |given| section(given, logged.clone())))
                    .transition(NavTransition::Fade)
                    .policy(policy)
                    .on_navigate(move || arrivals.arrivals.set(arrivals.arrivals.get() + 1))
                    .build(),
            )
            .unwrap()
        },
        600,
        300,
    );
    let visit = Visit { tree, nav, log };
    visit.frame();
    visit
}

impl Visit {
    fn frame(&self) {
        relayout_if_dirty();
        self.tree.commands();
    }

    fn open(&self, page: App) {
        self.nav.push(page);
        self.frame();
        telar::testing::settle_motion();
        self.frame();
    }

    fn shows(&self, text: &str) -> bool {
        self.frame();
        find_text(&self.tree, text)
    }

    /// Types `letter` in the field of a section.
    fn type_in(&mut self, named: Section, letter: char) {
        let label = rect_of(&self.tree, &format!("{named:?}: ")).expect("the section is shown");
        let field = (label.x + 5.0, label.y + label.height * 1.5);
        route(&mut self.tree, &press(field.0, field.1));
        route(&mut self.tree, &release(field.0, field.1));
        let key = key_with(Key::Char(letter), ModifiersState::default());
        route(&mut self.tree, &key);
        assert!(self.shows(&format!("{named:?}: {letter}")));
    }

    fn scroll(&mut self, named: Section) {
        let top = self.top_of(named);
        let (x, y) = (top.0 + 5.0, top.1 + 5.0);
        let delta = ScrollDelta::Pixels { x: 0.0, y: -10.0 };
        let delivery = Delivery::Direct;
        route(
            &mut self.tree,
            &Event::Scrolled {
                delta,
                x: x.into(),
                y: y.into(),
                delivery,
            },
        );
        self.frame();
        assert_ne!(self.top_of(named), top, "the list scrolls");
    }

    /// Where the first line of a section's list is.
    fn top_of(&self, named: Section) -> (f32, f32) {
        self.frame();
        let rect = rect_of(&self.tree, &format!("top of {named:?}")).expect("the list is shown");
        (rect.x, rect.y)
    }

    /// The words drawn while something is still entering, in the layer that enters.
    fn entering(&self) -> Vec<String> {
        self.frame();
        let mut depth = 0;
        let mut entering = Vec::new();
        for command in self.tree.commands().iter() {
            match command {
                DrawCommand::PushLayer { opacity, .. } if depth > 0 || *opacity < 1.0 => depth += 1,
                DrawCommand::PopLayer if depth > 0 => depth -= 1,
                DrawCommand::Text { text, .. } if depth > 0 => entering.push(text.to_string()),
                _ => {}
            }
        }
        entering
    }
}

#[test]
fn a_section_stays_as_it_is_between_its_pages_and_is_built_anew_after_leaving() {
    for policy in POLICIES {
        let mut visit = visit(policy);
        visit.open(GENERAL);
        assert!(visit.shows("general page in Settings"));
        visit.type_in(Section::Settings, 'a');
        visit.scroll(Section::Settings);
        let scrolled = visit.top_of(Section::Settings);

        visit.nav.replace(Sounds);
        assert!(visit.shows("sounds page in Settings"));
        assert!(!visit.shows("general page"));
        assert!(visit.shows("Settings: a"), "{policy:?}");
        assert_eq!(visit.top_of(Section::Settings), scrolled, "{policy:?}");
        assert!(visit.log.gone.borrow().is_empty());

        visit.nav.pop_to_root();
        assert!(visit.shows("home page"));
        assert!(!visit.shows("Settings: "));
        assert_eq!(*visit.log.gone.borrow(), [Section::Settings], "{policy:?}");

        visit.open(GENERAL);
        assert!(visit.shows("Settings: "));
        assert!(!visit.shows("Settings: a"), "{policy:?}");
    }
}

#[test]
fn a_section_under_the_page_on_screen_is_come_back_to_as_it_was() {
    for policy in POLICIES {
        let mut visit = visit(policy);
        visit.open(GENERAL);
        visit.type_in(Section::Settings, 'a');
        visit.open(Home);
        assert!(!visit.shows("Settings: a"));
        visit.nav.pop();
        assert!(visit.shows("Settings: a"), "{policy:?}");
        assert!(visit.shows("general page"));
    }
}

#[test]
fn an_outer_section_stays_while_the_ones_inside_it_change() {
    for policy in POLICIES {
        let mut visit = visit(policy);
        visit.open(Keys);
        assert!(visit.shows("keys page in Account"));
        assert_eq!(
            *visit.log.built.borrow(),
            [Section::Settings, Section::Account]
        );
        visit.type_in(Section::Settings, 'a');

        visit.nav.replace(Sounds);
        assert!(visit.shows("sounds page in Settings"));
        assert!(visit.shows("Settings: a"), "{policy:?}");
        assert!(!visit.shows("Account: "));
        assert_eq!(*visit.log.gone.borrow(), [Section::Account], "{policy:?}");

        visit.nav.reset(Home);
        assert!(visit.shows("home page"));
        assert_eq!(
            *visit.log.gone.borrow(),
            [Section::Account, Section::Settings]
        );
    }
}

#[test]
fn a_kept_page_keeps_the_sections_it_sits_in() {
    let mut visit = visit(PagePolicy::default());
    visit.open(Profile);
    visit.type_in(Section::Settings, 'a');
    visit.nav.pop();
    assert!(visit.shows("home page"));
    assert!(visit.log.gone.borrow().is_empty());
    visit.open(Profile);
    assert!(visit.shows("Settings: a"));
    assert_eq!(visit.log.built.borrow().len(), 2);
}

#[test]
fn a_changed_parameter_builds_neither_the_page_nor_its_section() {
    for policy in POLICIES {
        let visit = visit(policy);
        visit.open(GENERAL);
        let (pages, arrivals) = (visit.log.pages.get(), visit.log.arrivals.get());
        visit.nav.push(General(Filter { page: 2 }));
        visit.frame();
        assert!(visit.entering().is_empty());
        assert_eq!(visit.log.pages.get(), pages);
        assert_eq!(visit.log.arrivals.get(), arrivals);
        assert_eq!(*visit.log.built.borrow(), [Section::Settings]);
    }
}

#[test]
fn what_enters_is_the_outermost_thing_that_changed() {
    let visit = visit(PagePolicy::Transient);
    visit.nav.push(GENERAL);
    let entering = visit.entering();
    assert!(entering.iter().any(|text| text.starts_with("Settings")));
    telar::testing::settle_motion();

    visit.nav.push(Profile);
    let entering = visit.entering();
    assert!(entering.iter().any(|text| text.starts_with("Account")));
    assert!(!entering.iter().any(|text| text.starts_with("Settings")));
    telar::testing::settle_motion();

    visit.nav.push(Keys);
    assert_eq!(visit.entering(), ["keys page in Account"]);
    telar::testing::settle_motion();
    assert_eq!(visit.log.arrivals.get(), 3, "each is a navigation");

    visit.nav.reset(Home);
    assert_eq!(visit.entering(), ["home page"]);
}

#[test]
fn the_work_in_a_section_is_asked_about_as_its_last_page_goes() {
    let mut visit = visit(PagePolicy::Transient);
    visit.open(Profile);
    visit.type_in(Section::Account, 'a');
    visit.open(Keys);
    visit.nav.pop();
    assert!(visit.shows("profile page"), "it is still around this page");

    visit.nav.replace(Sounds);
    assert!(visit.shows("profile page"));
    let question = visit.log.questions.borrow_mut().pop().expect("asked");
    assert!(visit.log.questions.borrow().is_empty(), "once");
    question.go();
    assert!(visit.shows("sounds page"));
}

#[test]
fn a_page_that_waits_shows_no_section_until_the_guard_answers() {
    let is_ready = signal(false);
    let nav = Navigator::new(Home).guarded(move |route| match route {
        Profile if !is_ready.get() => Passage::Wait,
        _ => Passage::Open,
    });
    nav.push(Profile);
    let visit = visit_over(nav, PagePolicy::default());
    assert!(visit.shows("one moment"));
    assert!(visit.log.built.borrow().is_empty());

    is_ready.set(true);
    assert!(visit.shows("profile page in Account"));
    assert!(!visit.shows("one moment"));

    is_ready.set(false);
    assert!(visit.shows("one moment"));
    assert!(!visit.shows("Settings: "));
}

#[test]
fn a_section_that_places_its_pages_again_moves_them_and_builds_none() {
    reset_layout_runtime();
    let (is_wide, builds) = (signal(true), Rc::new(Cell::new(0)));
    let nav = Navigator::new(GENERAL);
    let counted = builds.clone();
    let tree = mount(
        move || {
            nav_host(
                NavHostProps::props()
                    .navigator(nav)
                    .sections(App::sections)
                    .page(Template::new(move |page: PageEntry<App>| {
                        counted.set(counted.get() + 1);
                        let name = page.route().name();
                        Ok(vec![line(move || name.into())?])
                    }))
                    .section(Template::new(move |(_, inside): (Section, Children)| {
                        let arranged = ReactiveList::new(
                            LayoutStyle::new().flex_column().grow(1.0),
                            move || vec![is_wide.get()],
                            |is_wide| *is_wide,
                            move |is_wide| {
                                let mut items =
                                    vec![line(move || format!("wide: {}", is_wide.get()))?];
                                items.extend(inside.build()?);
                                let row = LayoutStyle::new().flex_row().grow(1.0);
                                Ok(box_item(Container::new(row, items)?))
                            },
                        )?;
                        Ok(vec![box_item(arranged)])
                    }))
                    .build(),
            )
            .unwrap()
        },
        600,
        300,
    );
    for wide in [true, false, true] {
        is_wide.set(wide);
        relayout_if_dirty();
        tree.commands();
        assert!(find_text(&tree, &format!("wide: {wide}")));
        assert!(find_text(&tree, "general page"));
    }
    assert_eq!(builds.get(), 1);
}

#[test]
fn a_tab_s_frame_is_around_its_sections_and_each_tab_has_its_own() {
    reset_layout_runtime();
    let stacks = crate::TabStacks::new(signal('a'), &['a', 'b'], |_| Navigator::new(GENERAL));
    let shown = stacks.clone();
    let log = Rc::new(Log::default());
    let logged = log.clone();
    let tree = mount(
        move || {
            crate::tab_host(
                crate::TabHostProps::props()
                    .stacks(shown)
                    .sections(App::sections)
                    .page(Template::new(|(tab, page): (char, PageEntry<App>)| {
                        let name = page.route().name();
                        Ok(vec![line(move || format!("{name} of {tab}"))?])
                    }))
                    .frame(Template::new(|(tab, pages): (char, Children)| {
                        let mut items = vec![line(move || format!("frame of {tab}"))?];
                        items.extend(pages.build()?);
                        Ok(items)
                    }))
                    .section(Template::new(move |given| section(given, logged.clone())))
                    .policy(PagePolicy::Transient)
                    .build(),
            )
            .unwrap()
        },
        600,
        300,
    );
    let shows = |text: &str| {
        relayout_if_dirty();
        tree.commands();
        find_text(&tree, text)
    };
    assert!(shows("frame of a") && shows("Settings: ") && shows("general page of a"));
    stacks.push(Home);
    assert!(shows("frame of a") && shows("home page of a") && !shows("Settings: "));
    stacks.select('b');
    assert!(shows("frame of b") && shows("general page of b"));
    assert_eq!(
        *log.built.borrow(),
        [Section::Settings, Section::Settings],
        "one for each tab"
    );
    assert!(log.gone.borrow().is_empty());
}
