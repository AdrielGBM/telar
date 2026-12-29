use std::cell::RefCell;

use lifecycle_core::{Connection, set_connection};
use reactive_core::{dispose_owner, live_signal_count};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::test_server::{
    ApiError, Mounted, Notes, Rows, Todos, aborted, ask, asked, mount, pass, reply, run, turn,
};
use crate::{Remote, remote};

const SECOND: std::time::Duration = std::time::Duration::from_secs(1);

#[derive(PartialEq, Eq)]
struct TodoId(u32);

/// Writes a todo down, behind any other write to the same one.
#[derive(Clone, Debug, PartialEq)]
struct Rename(u32, &'static str);

impl Mutate for Rename {
    type Output = Rows;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Rows, ApiError> {
        ask(format!("rename/{}/{}", self.0, self.1)).await
    }

    fn changes(&self, _: Result<&Rows, &ApiError>, changed: &mut Changed) {
        changed.all::<Todos>();
    }

    fn lane(&self) -> Option<Lane> {
        Some(Lane::of(TodoId(self.0)))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Delete(u32);

impl Mutate for Delete {
    type Output = Rows;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Rows, ApiError> {
        ask(format!("delete/{}", self.0)).await
    }

    fn changes(&self, outcome: Result<&Rows, &ApiError>, changed: &mut Changed) {
        if let Ok(left) = outcome {
            changed.set(Todos(1), left.clone());
            changed.forget(Notes(self.0));
        }
    }

    fn lane(&self) -> Option<Lane> {
        Some(Lane::of(TodoId(self.0)))
    }
}

/// Sent up to three times, each saying which run it is of.
#[derive(Clone, Debug, PartialEq)]
struct Pay;

impl Mutate for Pay {
    type Output = Rows;
    type Error = ApiError;

    async fn send(self, run: RunId) -> Result<Rows, ApiError> {
        ask(format!("pay/{run}")).await
    }

    fn changes(&self, _: Result<&Rows, &ApiError>, _: &mut Changed) {}

    fn policy() -> MutationPolicy<Self> {
        MutationPolicy::new().retries(2)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct SaveHere;

impl Mutate for SaveHere {
    type Output = Rows;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Rows, ApiError> {
        ask("save".to_owned()).await
    }

    fn changes(&self, _: Result<&Rows, &ApiError>, _: &mut Changed) {}

    fn policy() -> MutationPolicy<Self> {
        MutationPolicy::new().answers_offline()
    }
}

/// How each run ended, as `mutation` told of it.
fn heard<M: Mutate<Output = Rows>>(
    mutation: Mutation<M>,
) -> Rc<RefCell<Vec<Result<Rows, M::Error>>>> {
    let heard = Rc::<RefCell<Vec<_>>>::default();
    let told = Rc::clone(&heard);
    mutation.on_settled(move |outcome| told.borrow_mut().push(outcome.map(|rows| rows.to_vec())));
    heard
}

/// A list that is on screen with `Milk` in it.
fn shown() -> Remote<Todos> {
    let todos = remote(|| Todos(1));
    turn();
    reply("todos/1", Ok(vec!["Milk"]));
    asked();
    todos
}

fn rows(todos: Remote<Todos>) -> Rows {
    todos.data().map(|rows| rows.to_vec()).unwrap_or_default()
}

#[test]
fn a_write_is_pending_until_the_server_answers() {
    let _run = run();
    let rename = mutation::<Rename>();
    let heard = heard(rename);
    assert_eq!((rename.pending(), rename.outcome()), (vec![], None));

    rename.run(Rename(1, "Bread"));
    assert_eq!(rename.pending(), [Rename(1, "Bread")]);
    assert_eq!(rename.activity(), Activity::Fetching);
    turn();
    assert_eq!(asked(), ["rename/1/Bread"]);

    reply("rename/1/Bread", Ok(vec!["Bread"]));
    assert_eq!(rename.pending(), []);
    assert_eq!(rename.activity(), Activity::Idle);
    assert_eq!(rename.outcome(), Some(Ok(Rc::new(vec!["Bread"]))));
    assert_eq!(*heard.borrow(), [Ok(vec!["Bread"])]);
}

#[test]
fn a_write_the_server_refuses_says_why_and_is_not_sent_again() {
    let _run = run();
    let rename = mutation::<Rename>();
    let heard = heard(rename);
    rename.run(Rename(1, "Bread"));
    turn();
    reply("rename/1/Bread", Err(ApiError::Busy));
    pass(SECOND * 60);
    assert_eq!(asked(), ["rename/1/Bread"]);
    assert_eq!(rename.outcome(), Some(Err(ApiError::Busy)));
    assert_eq!(*heard.borrow(), [Err(ApiError::Busy)]);
}

#[test]
fn what_a_write_changed_is_asked_for_again_whether_or_not_it_was_accepted() {
    let _run = run();
    let todos = shown();
    let rename = mutation::<Rename>();
    for (outcome, left) in [
        (Ok(vec![]), vec!["Bread"]),
        (Err(ApiError::Busy), vec!["Eggs"]),
    ] {
        rename.run(Rename(1, "Bread"));
        turn();
        assert_eq!(asked(), ["rename/1/Bread"]);
        reply("rename/1/Bread", outcome);
        turn();
        assert_eq!(asked(), ["todos/1"]);
        reply("todos/1", Ok(left.clone()));
        assert_eq!(rows(todos), left);
    }
}

#[test]
fn what_the_server_said_is_shown_without_asking_and_what_went_is_let_go_of() {
    let _run = run();
    let todos = shown();
    remote_cache().set(Notes(7), vec!["By the door"]);
    let delete = mutation::<Delete>();
    delete.run(Delete(7));
    turn();
    reply("delete/7", Ok(vec!["Eggs"]));
    turn();
    assert_eq!(rows(todos), ["Eggs"]);
    assert_eq!(remote_cache().peek(&Notes(7)), None);
    assert_eq!(asked(), ["delete/7"]);
}

#[test]
fn a_write_outlives_the_page_that_sent_it_and_acts_for_it_no_more() {
    let _run = run();
    let todos = shown();
    let Mounted(heard, page) = mount(|| {
        let rename = mutation::<Rename>();
        rename.run(Rename(1, "Bread"));
        heard(rename)
    });
    dispose_owner(page);
    turn();
    assert!(aborted().is_empty());
    reply("rename/1/Bread", Ok(vec![]));
    turn();
    reply("todos/1", Ok(vec!["Bread"]));
    assert_eq!(rows(todos), ["Bread"]);
    assert!(heard.borrow().is_empty());
}

#[test]
fn whoever_registered_from_a_part_that_is_gone_is_not_told() {
    let _run = run();
    let rename = mutation::<Rename>();
    let Mounted(of_the_part, part) = mount(|| heard(rename));
    let of_the_page = heard(rename);
    dispose_owner(part);
    rename.run(Rename(1, "Bread"));
    turn();
    reply("rename/1/Bread", Ok(vec![]));
    assert_eq!(of_the_part.borrow().len(), 0);
    assert_eq!(of_the_page.borrow().len(), 1);
}

#[test]
fn writes_of_one_lane_go_in_order_and_the_others_do_not_wait() {
    let _run = run();
    let (rename, delete) = (mutation::<Rename>(), mutation::<Delete>());
    rename.run(Rename(1, "Bread"));
    rename.run(Rename(1, "Eggs"));
    delete.run(Delete(1));
    rename.run(Rename(2, "Tea"));
    turn();
    assert_eq!(asked(), ["rename/1/Bread", "rename/2/Tea"]);

    reply("rename/1/Bread", Err(ApiError::Missing));
    turn();
    assert_eq!(asked(), ["rename/1/Eggs"], "a refusal holds nobody back");
    reply("rename/1/Eggs", Ok(vec![]));
    turn();
    assert_eq!(asked(), ["delete/1"], "whatever type it is of");
}

#[test]
fn the_outcome_is_that_of_the_last_one_and_each_is_told_of() {
    let _run = run();
    let rename = mutation::<Rename>();
    let heard = heard(rename);
    rename.run(Rename(1, "Bread"));
    rename.run(Rename(2, "Tea"));
    turn();
    reply("rename/2/Tea", Ok(vec!["Tea"]));
    assert_eq!(rename.outcome(), Some(Ok(Rc::new(vec!["Tea"]))));
    assert_eq!(rename.pending(), [Rename(1, "Bread")]);
    reply("rename/1/Bread", Err(ApiError::Missing));
    assert_eq!(rename.outcome(), Some(Ok(Rc::new(vec!["Tea"]))));
    assert_eq!(*heard.borrow(), [Ok(vec!["Tea"]), Err(ApiError::Missing)]);

    rename.run(Rename(3, "Jam"));
    assert_eq!(rename.outcome(), None, "another is under way");
}

#[test]
fn two_handles_tell_each_of_its_own() {
    let _run = run();
    let (one, other) = (mutation::<Rename>(), mutation::<Rename>());
    let heard = heard(other);
    one.run(Rename(1, "Bread"));
    assert!(other.pending().is_empty());
    turn();
    reply("rename/1/Bread", Ok(vec![]));
    assert_eq!(other.outcome(), None);
    assert!(heard.borrow().is_empty());
}

#[test]
fn with_no_network_a_write_waits_and_goes_as_it_returns() {
    let _run = run();
    set_connection(Connection::Offline);
    let (rename, save) = (mutation::<Rename>(), mutation::<SaveHere>());
    rename.run(Rename(1, "Bread"));
    rename.run(Rename(1, "Eggs"));
    save.run(SaveHere);
    turn();
    assert_eq!(asked(), ["save"], "what needs no network goes");
    assert_eq!(rename.activity(), Activity::Waiting);
    assert_eq!(rename.pending().len(), 2);

    set_connection(Connection::Online);
    turn();
    assert_eq!(asked(), ["rename/1/Bread"]);
    assert_eq!(rename.activity(), Activity::Fetching);
}

#[test]
fn one_that_may_be_repeated_is_sent_again_as_the_same_run() {
    let _run = run();
    let pay = mutation::<Pay>();
    pay.run(Pay);
    turn();
    let first = asked().remove(0);
    reply(&first, Err(ApiError::Busy));
    assert_eq!(pay.activity(), Activity::Retrying { failures: 1 });
    pass(SECOND);
    assert_eq!(asked(), std::slice::from_ref(&first));
    reply(&first, Err(ApiError::BusyFor(SECOND * 9)));
    set_connection(Connection::Offline);
    pass(SECOND * 60);
    assert_eq!(pay.activity(), Activity::Waiting);
    set_connection(Connection::Online);
    pass(SECOND * 9);
    assert_eq!(asked(), std::slice::from_ref(&first));
    reply(&first, Err(ApiError::Busy));
    assert_eq!(pay.outcome(), Some(Err(ApiError::Busy)));

    pay.run(Pay);
    turn();
    assert_ne!(asked(), [first], "another run is another write");
}

#[test]
fn clearing_the_cache_gives_up_on_every_write() {
    let _run = run();
    let rename = mutation::<Rename>();
    let heard = heard(rename);
    rename.run(Rename(1, "Bread"));
    rename.run(Rename(1, "Eggs"));
    turn();
    remote_cache().clear();
    assert_eq!(aborted(), ["rename/1/Bread"]);
    turn();
    assert_eq!(
        asked(),
        ["rename/1/Bread"],
        "nor is what waited behind it sent"
    );
    assert_eq!((rename.pending(), rename.outcome()), (vec![], None));
    assert!(heard.borrow().is_empty());
}

#[test]
fn an_answer_put_in_place_of_the_server_is_what_a_write_gets() {
    let _run = run();
    remote_cache().answer_mutation_with(|rename: Rename, _| async move { Ok(vec![rename.1]) });
    let rename = mutation::<Rename>();
    rename.run(Rename(1, "Bread"));
    turn();
    assert_eq!(rename.outcome(), Some(Ok(Rc::new(vec!["Bread"]))));
    assert!(asked().is_empty());
    remote_cache().answer_mutation_with(Rename::send);
}

#[test]
fn a_write_that_ended_leaves_nothing_behind() {
    let _run = run();
    let write = || {
        let page = mount(|| mutation::<Rename>().run(Rename(1, "Bread")));
        turn();
        page.unmount();
        reply("rename/1/Bread", Ok(vec![]));
        live_signal_count()
    };
    let after_one = write();
    assert_eq!(write(), after_one);
}

#[cfg(not(target_arch = "wasm32"))]
mod that_panics {
    use std::future::pending;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;

    #[test]
    fn a_write_whose_future_panics_ends_with_no_outcome_and_the_next_goes() {
        let _run = run();
        remote_cache().answer_mutation_with(|rename: Rename, _| async move {
            assert_ne!(rename.1, "Bread", "it does not serialize");
            pending().await
        });
        let rename = mutation::<Rename>();
        rename.run(Rename(1, "Bread"));
        rename.run(Rename(1, "Eggs"));
        assert!(catch_unwind(AssertUnwindSafe(turn)).is_err());
        assert_eq!(rename.pending(), [Rename(1, "Eggs")]);
        assert_eq!(rename.outcome(), None);
        assert_eq!(rename.activity(), Activity::Fetching);
    }

    #[derive(Clone)]
    struct Careless;

    impl Mutate for Careless {
        type Output = Rows;
        type Error = ApiError;

        async fn send(self, _: RunId) -> Result<Rows, ApiError> {
            Ok(vec![])
        }

        fn changes(&self, _: Result<&Rows, &ApiError>, _: &mut Changed) {
            panic!("it takes for granted what is not there");
        }
    }

    #[test]
    fn a_write_that_cannot_say_what_it_changed_has_ended_all_the_same() {
        let _run = run();
        let careless = mutation::<Careless>();
        careless.run(Careless);
        assert!(catch_unwind(AssertUnwindSafe(turn)).is_err());
        assert_eq!(careless.pending().len(), 0);
        assert_eq!(careless.outcome(), Some(Ok(Rc::new(vec![]))));
    }
}
