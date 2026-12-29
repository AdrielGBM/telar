use std::cell::{Cell, RefCell};

use super::*;
use crate::{HistoryStep, LocationFormat, take_window_commands};

fn at(path: &str) -> Location {
    LocationFormat::root().parse(path).unwrap()
}

fn navigations() -> Vec<HistoryUpdate> {
    take_window_commands()
        .into_iter()
        .filter_map(|command| match command {
            WindowCommand::Navigate(update) => Some(update),
            _ => None,
        })
        .collect()
}

#[derive(Default)]
struct Recorder {
    calls: RefCell<Vec<String>>,
    holds: Cell<bool>,
    goes_back: Cell<bool>,
}

impl HistoryFollower for Recorder {
    fn adopt(&self, history: &[Location]) -> Adoption {
        let paths: Vec<String> = history
            .iter()
            .map(|l| LocationFormat::root().format(l))
            .collect();
        self.calls
            .borrow_mut()
            .push(format!("adopt {}", paths.join(" ")));
        match self.holds.get() {
            true => Adoption::Held,
            false => Adoption::Shown,
        }
    }

    fn push(&self, location: &Location) -> bool {
        self.calls
            .borrow_mut()
            .push(format!("push {}", LocationFormat::root().format(location)));
        true
    }

    fn replace(&self, location: &Location) -> bool {
        self.calls.borrow_mut().push(format!(
            "replace {}",
            LocationFormat::root().format(location)
        ));
        true
    }

    fn back(&self) -> bool {
        self.calls.borrow_mut().push("back".into());
        false
    }

    fn can_back(&self) -> bool {
        self.goes_back.get()
    }
}

#[test]
fn a_reported_history_reaches_the_platform_as_one_step() {
    receive_location_history(vec![at("/")]);
    report_location_history(vec![at("/"), at("/a")]);
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Push(1),
            history: vec![at("/"), at("/a")],
        }]
    );
    assert_eq!(location_history(), [at("/"), at("/a")]);

    report_location_history(vec![at("/"), at("/a")]);
    assert!(
        navigations().is_empty(),
        "a history the platform already has is not sent again"
    );
}

#[test]
fn a_visit_adds_every_page_on_top_and_going_back_from_it_takes_them_all_off() {
    receive_location_history(vec![at("/"), at("/a")]);
    push_page_anchor("notes");
    navigations();
    visit_location_history(vec![at("/b"), at("/b/1")]);
    assert_eq!(location_history(), [at("/b"), at("/b/1")]);
    visit_location_history(vec![at("/b"), at("/b/1")]);
    push_page_anchor("notes");
    return_to_location_history(vec![at("/"), at("/a")]);
    return_to_location_history(vec![at("/"), at("/a")]);
    let steps: Vec<HistoryStep> = navigations().into_iter().map(|u| u.step).collect();
    assert_eq!(
        steps,
        [
            HistoryStep::Visit(2),
            HistoryStep::Push(1),
            HistoryStep::Back(3)
        ]
    );
    assert_eq!(location_history(), [at("/"), at("/a")]);
}

#[test]
fn a_visit_is_made_from_somewhere_or_names_the_first_address() {
    visit_location_history(vec![at("/b"), at("/b/1")]);
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Replace,
            history: vec![at("/b"), at("/b/1")],
        }]
    );
}

#[test]
fn a_visit_is_written_in_the_locale_the_address_carries() {
    let _language = bind("es");
    receive_location_history(vec![in_locales("/es/a")]);
    visit_location_history(vec![at("/b")]);
    assert_eq!(location_history(), [in_locales("/es/b")]);
    return_to_location_history(vec![at("/a")]);
    assert_eq!(location_history(), [in_locales("/es/a")]);
}

#[test]
fn a_received_history_is_never_echoed_back() {
    receive_location_history(vec![at("/"), at("/a"), at("/b")]);
    report_location_history(vec![at("/"), at("/a"), at("/b")]);
    assert!(navigations().is_empty());
}

#[test]
fn a_rewrite_replaces_the_current_entry_even_where_a_diff_would_step_back() {
    receive_location_history(vec![at("/"), at("/unknown")]);
    rewrite_location_history(vec![at("/")]);
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Replace,
            history: vec![at("/")],
        }]
    );
    rewrite_location_history(vec![at("/")]);
    assert!(navigations().is_empty());
}

#[test]
fn the_follower_hears_every_received_history_and_carries_every_request() {
    let recorder = Rc::new(Recorder::default());
    let id = follow_location_history(recorder.clone());
    receive_location_history(vec![at("/"), at("/a")]);
    assert!(push_location(at("/b")));
    assert!(replace_location(at("/c")));
    assert!(!history_back(), "the follower's own answer is the answer");
    assert_eq!(
        *recorder.calls.borrow(),
        ["adopt / /a", "push /b", "replace /c", "back"]
    );
    assert!(
        navigations().is_empty(),
        "the follower reports its own moves"
    );

    unfollow_location_history(id);
    receive_location_history(vec![at("/")]);
    assert_eq!(recorder.calls.borrow().len(), 4);
}

#[test]
fn a_replaced_follower_cannot_withdraw_its_successor() {
    let first = Rc::new(Recorder::default());
    let second = Rc::new(Recorder::default());
    let first_id = follow_location_history(first.clone());
    follow_location_history(second.clone());
    unfollow_location_history(first_id);
    receive_location_history(vec![at("/")]);
    assert!(first.calls.borrow().is_empty());
    assert_eq!(*second.calls.borrow(), ["adopt /"]);
}

#[test]
fn without_a_follower_requests_move_the_history_itself() {
    receive_location_history(vec![at("/")]);
    assert!(push_location(at("/a")));
    assert!(replace_location(at("/b")));
    assert!(history_back());
    assert!(
        !history_back(),
        "the first entry is the platform's to leave"
    );
    let steps: Vec<HistoryStep> = navigations().into_iter().map(|u| u.step).collect();
    assert_eq!(
        steps,
        [
            HistoryStep::Push(1),
            HistoryStep::Replace,
            HistoryStep::Back(1)
        ]
    );
    assert_eq!(location_history(), [at("/")]);
}

#[test]
fn without_a_follower_going_to_the_place_being_shown_adds_no_entry() {
    receive_location_history(vec![at("/"), at("/a?tag=x")]);
    assert!(push_location(at("/a?tag=x")));
    assert!(navigations().is_empty());
    assert!(
        push_location(at("/a?tag=y")),
        "other parameters are another place"
    );
    assert_eq!(navigations().len(), 1);
}

fn revealed() -> Rc<RefCell<Vec<String>>> {
    let revealed = Rc::new(RefCell::new(Vec::new()));
    let sink = revealed.clone();
    set_page_anchor_revealer(move |anchor| sink.borrow_mut().push(anchor.to_owned()));
    revealed
}

#[test]
fn a_followed_anchor_is_an_entry_of_its_own_on_the_same_page() {
    let revealed = revealed();
    let recorder = Rc::new(Recorder::default());
    let id = follow_location_history(recorder.clone());
    receive_location_history(vec![at("/"), at("/a")]);
    navigations();
    push_page_anchor("contact");
    assert_eq!(location_history(), [at("/"), at("/a"), at("/a#contact")]);
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Push(1),
            history: vec![at("/"), at("/a"), at("/a#contact")],
        }]
    );
    push_page_anchor("contact");
    assert!(
        navigations().is_empty(),
        "the same anchor twice is one entry"
    );
    assert_eq!(*revealed.borrow(), ["contact", "contact"]);
    assert_eq!(
        *recorder.calls.borrow(),
        ["adopt / /a"],
        "the follower sees pages, and the page did not change"
    );
    unfollow_location_history(id);
}

#[test]
fn the_follower_sees_the_pages_an_anchored_history_shows() {
    let _revealed = revealed();
    let recorder = Rc::new(Recorder::default());
    let id = follow_location_history(recorder.clone());
    receive_location_history(vec![at("/a#intro"), at("/a#contact"), at("/b")]);
    assert_eq!(*recorder.calls.borrow(), ["adopt /a /b"]);
    assert_eq!(pages_of(&[at("/a"), at("/a")]), [at("/a"), at("/a")]);
    unfollow_location_history(id);
}

#[test]
fn a_reported_page_keeps_the_anchor_entries_of_the_pages_that_stay() {
    receive_location_history(vec![at("/a"), at("/a#contact"), at("/b")]);
    report_location_history(vec![at("/a")]);
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Back(1),
            history: vec![at("/a"), at("/a#contact")],
        }],
        "back from the next page returns to where the reader was on this one"
    );
    report_location_history(vec![at("/a"), at("/c")]);
    assert_eq!(location_history(), [at("/a"), at("/a#contact"), at("/c")]);
}

#[test]
fn arriving_at_an_anchor_reveals_it_once_something_can() {
    receive_location_history(vec![at("/a#simulation")]);
    let revealed = revealed();
    assert_eq!(*revealed.borrow(), ["simulation"]);
    receive_location_history(vec![at("/a#simulation")]);
    assert_eq!(
        revealed.borrow().len(),
        1,
        "an entry the platform already showed is not arrived at again"
    );
}

#[test]
fn pushing_another_pages_anchor_opens_the_page_then_the_anchor() {
    let revealed = revealed();
    receive_location_history(vec![at("/")]);
    navigations();
    assert!(push_location(at("/b#team")));
    assert_eq!(location_history(), [at("/"), at("/b"), at("/b#team")]);
    assert_eq!(*revealed.borrow(), ["team"]);
}

#[test]
fn back_over_an_anchor_leaves_the_page_where_it_is() {
    let recorder = Rc::new(Recorder::default());
    let id = follow_location_history(recorder.clone());
    receive_location_history(vec![at("/a"), at("/a#contact")]);
    assert!(history_back());
    assert_eq!(location_history(), [at("/a")]);
    assert_eq!(*recorder.calls.borrow(), ["adopt /a"]);
    unfollow_location_history(id);
}

fn in_locales(path: &str) -> Location {
    LocationFormat::root()
        .with_locales([
            semantics_core::locale_tag!("es"),
            semantics_core::locale_tag!("en"),
        ])
        .parse(path)
        .unwrap()
}

#[derive(Default)]
struct Language {
    chooses: String,
    adopted: RefCell<Vec<String>>,
}

impl LocaleFollower for Language {
    fn choose(&self) -> LocaleTag {
        LocaleTag::parse(&self.chooses).unwrap()
    }

    fn adopt(&self, locale: &LocaleTag) {
        self.adopted.borrow_mut().push(locale.to_string());
    }
}

fn bind(chooses: &str) -> Rc<Language> {
    let language = Rc::new(Language {
        chooses: chooses.to_owned(),
        ..Language::default()
    });
    bind_location_locale(
        vec![
            semantics_core::locale_tag!("es"),
            semantics_core::locale_tag!("en"),
        ],
        language.clone(),
    );
    language
}

#[test]
fn the_address_opened_at_decides_the_locale_over_one_set_before() {
    let language = bind("es");
    set_location_locale(&semantics_core::locale_tag!("es"));
    receive_location_history(vec![in_locales("/en/a")]);
    assert_eq!(location_locale(), Some(semantics_core::locale_tag!("en")));
    assert_eq!(*language.adopted.borrow(), ["en"]);
    assert!(navigations().is_empty());
}

#[test]
fn an_address_naming_no_locale_is_written_in_the_one_chosen() {
    let language = bind("en");
    receive_location_history(vec![at("/"), at("/a")]);
    assert_eq!(*language.adopted.borrow(), ["en"]);
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Replace,
            history: vec![in_locales("/en/"), in_locales("/en/a")],
        }]
    );
}

#[test]
fn the_follower_never_sees_a_locale() {
    let _language = bind("es");
    let recorder = Rc::new(Recorder::default());
    let id = follow_location_history(recorder.clone());
    receive_location_history(vec![in_locales("/es/"), in_locales("/es/a#team")]);
    assert_eq!(*recorder.calls.borrow(), ["adopt / /a"]);
    report_location_history(vec![at("/"), at("/a"), at("/b")]);
    assert_eq!(
        location_history(),
        [
            in_locales("/es/"),
            in_locales("/es/a#team"),
            in_locales("/es/b")
        ],
        "a page the follower adds is written in the locale"
    );
    unfollow_location_history(id);
}

#[test]
fn a_switch_rewrites_every_entry_in_place() {
    let language = bind("es");
    receive_location_history(vec![in_locales("/es/"), in_locales("/es/#contact")]);
    navigations();
    set_location_locale(&semantics_core::locale_tag!("en"));
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Replace,
            history: vec![in_locales("/en/"), in_locales("/en/#contact")],
        }]
    );
    set_location_locale(&semantics_core::locale_tag!("fr"));
    assert!(
        navigations().is_empty(),
        "a locale the address does not carry"
    );
    assert_eq!(
        *language.adopted.borrow(),
        ["es"],
        "the app asked for the switch, so it is not told of it"
    );
}

#[test]
fn an_app_that_binds_no_locale_keeps_its_first_segments() {
    receive_location_history(vec![at("/es/a")]);
    assert_eq!(location_history(), [Location::from_segments(["es", "a"])]);
    assert_eq!(location_locale(), None);
    set_location_locale(&semantics_core::locale_tag!("en"));
    assert!(navigations().is_empty());
}

#[test]
fn a_locale_bound_after_the_history_opened_settles_on_what_it_shows() {
    receive_location_history(vec![at("/a")]);
    navigations();
    let language = bind("en");
    assert_eq!(*language.adopted.borrow(), ["en"]);
    assert_eq!(location_history(), [in_locales("/en/a")]);
    assert_eq!(navigations().len(), 1);
}

#[test]
fn a_renamed_anchor_is_renamed_in_every_entry_naming_it() {
    receive_location_history(vec![at("/a#simulacion"), at("/b")]);
    navigations();
    rename_page_anchor("simulacion", "simulation");
    assert_eq!(location_history(), [at("/a#simulation"), at("/b")]);
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Replace,
            history: vec![at("/a#simulation"), at("/b")],
        }]
    );
    rename_page_anchor("elsewhere", "anywhere");
    assert!(navigations().is_empty());
}

#[test]
fn a_move_the_app_does_not_follow_is_put_back_on_both_sides() {
    let revealed = Rc::new(RefCell::new(Vec::new()));
    let seen = revealed.clone();
    set_page_anchor_revealer(move |anchor| seen.borrow_mut().push(anchor.to_owned()));
    let before = [at("/"), at("/a"), at("/a#end"), at("/b")];
    receive_location_history(before.to_vec());
    let follower = Rc::new(Recorder::default());
    follow_location_history(follower.clone());
    follower.holds.set(true);
    navigations();

    receive_location_history(before[..3].to_vec());
    assert_eq!(*follower.calls.borrow(), ["adopt / /a"]);
    assert_eq!(location_history(), before);
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Stay,
            history: before.to_vec(),
        }]
    );
    assert!(revealed.borrow().is_empty(), "the reader has not moved");

    report_location_history(vec![at("/"), at("/a")]);
    assert_eq!(
        navigations(),
        [HistoryUpdate {
            step: HistoryStep::Back(1),
            history: before[..3].to_vec(),
        }],
        "going is the app's own step"
    );
}

struct OnePage;

impl HistoryFollower for OnePage {
    fn adopt(&self, _history: &[Location]) -> Adoption {
        Adoption::Shown
    }

    fn push(&self, _location: &Location) -> bool {
        false
    }

    fn replace(&self, _location: &Location) -> bool {
        false
    }

    fn back(&self) -> bool {
        false
    }

    fn can_back(&self) -> bool {
        false
    }

    fn has_page(&self, location: &Location) -> bool {
        *location == at("/a")
    }
}

#[test]
fn a_page_is_known_whatever_anchor_and_locale_its_address_names() {
    assert!(location_has_page(&at("/b")), "nobody can say yet");
    follow_location_history(Rc::new(OnePage));
    let page = at("/a#middle").with_locale(LocaleTag::parse("es").unwrap());
    assert!(location_has_page(&page));
    assert!(!location_has_page(&at("/b")));
}

#[test]
fn whoever_listens_hears_when_going_back_starts_and_stops_having_somewhere_to_go() {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let hearing = heard.clone();
    set_history_listener(move || hearing.borrow_mut().push(history_can_back()));
    let heard = || heard.borrow_mut().drain(..).next_back();

    receive_location_history(vec![at("/")]);
    assert_eq!(heard(), Some(false));
    push_location(at("/a"));
    assert_eq!(heard(), Some(true));
    history_back();
    assert_eq!(heard(), Some(false));
    push_page_anchor("middle");
    assert_eq!(heard(), Some(true), "an anchor is stepped back over too");
    history_back();
    assert_eq!(heard(), Some(false));

    let follower = Rc::new(Recorder::default());
    follower.goes_back.set(true);
    let id = follow_location_history(follower);
    assert_eq!(heard(), Some(true), "the follower's to say");
    unfollow_location_history(id);
    assert_eq!(heard(), Some(false));
}

#[test]
fn a_link_opens_on_top_unless_it_goes_to_the_place_shown() {
    let shown = vec![at("/"), at("/a?n=1")];
    let opened = history_with_link(shown.clone(), at("/b"));
    assert_eq!(opened, [at("/"), at("/a?n=1"), at("/b")]);
    let spanish = at("/a?n=1").with_locale(LocaleTag::parse("es").unwrap());
    assert_eq!(history_with_link(shown.clone(), spanish), shown);
    assert_eq!(history_with_link(Vec::new(), at("/b")), [at("/b")]);
}
