use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use lifecycle_core::{Connection, set_connection};
use reactive_core::spawn_future;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use crate::test_server::{
    ApiError, FRESH, Prices, Rows, Todos, aborted, ask, asked, mount, pass, reply, run, turn,
};
use crate::{
    Activity, Changed, Drafts, Mutate, Mutation, Remote, RunId, mutation, remote, remote_cache,
};

/// Adds a row at the end of a list, seen at once. It says nothing of what it changed: what is drafted counts as such.
#[derive(Clone, Debug, PartialEq)]
struct Add(u32, &'static str);

impl Mutate for Add {
    type Output = Rows;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Rows, ApiError> {
        ask(format!("add/{}", self.1)).await
    }

    fn changes(&self, _: Result<&Rows, &ApiError>, _: &mut Changed) {}

    fn draft(&self, drafts: &mut Drafts) {
        let row = self.1;
        drafts.edit(Todos(self.0), move |rows| rows.push(row));
    }
}

/// Changes every list a row is in, and is answered with the first one as it is now.
#[derive(Clone, Debug, PartialEq)]
struct Rename(&'static str, &'static str);

impl Mutate for Rename {
    type Output = Rows;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Rows, ApiError> {
        ask(format!("rename/{}", self.0)).await
    }

    fn changes(&self, outcome: Result<&Rows, &ApiError>, changed: &mut Changed) {
        if let Ok(rows) = outcome {
            changed.set(Todos(1), rows.clone());
        }
    }

    fn draft(&self, drafts: &mut Drafts) {
        let (from, to) = (self.0, self.1);
        let rename = move |rows: &mut Rows| {
            let named = rows.iter_mut().filter(|row| **row == from);
            named.for_each(|row| *row = to);
        };
        drafts.edit_where(|_: &Todos| true, rename);
    }
}

/// Raises a price that is asked for by the clock.
#[derive(Clone)]
struct Raise;

impl Mutate for Raise {
    type Output = Rows;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Rows, ApiError> {
        ask("raise".to_owned()).await
    }

    fn changes(&self, _: Result<&Rows, &ApiError>, _: &mut Changed) {}

    fn draft(&self, drafts: &mut Drafts) {
        drafts.edit(Prices(1), |prices| prices.push("more"));
    }
}

/// A list on screen with `held` in it.
fn shown(id: u32, held: Rows) -> Remote<Todos> {
    let todos = remote(move || Todos(id));
    turn();
    reply(&format!("todos/{id}"), Ok(held));
    asked();
    todos
}

fn rows(todos: Remote<Todos>) -> Rows {
    todos.data().map(|rows| rows.to_vec()).unwrap_or_default()
}

fn add(adding: Mutation<Add>, row: &'static str) {
    adding.run(Add(1, row));
    turn();
}

#[test]
fn a_write_is_seen_at_once_and_stays_until_what_the_server_holds_arrives() {
    let _run = run();
    let todos = shown(1, vec!["Milk"]);
    add(mutation(), "Bread");
    assert_eq!(rows(todos), ["Milk", "Bread"]);
    let peeked = remote_cache().peek(&Todos(1));
    assert_eq!(peeked.as_deref(), Some(&vec!["Milk", "Bread"]));

    reply("add/Bread", Ok(vec![]));
    turn();
    assert_eq!(rows(todos), ["Milk", "Bread"], "it does not flicker");
    assert_eq!(asked(), ["add/Bread", "todos/1"]);
    reply("todos/1", Ok(vec!["Milk", "Bread", "Eggs"]));
    assert_eq!(rows(todos), ["Milk", "Bread", "Eggs"]);
}

#[test]
fn one_that_is_refused_goes_and_what_the_server_holds_is_asked_for() {
    let _run = run();
    let todos = shown(1, vec!["Milk"]);
    add(mutation(), "Bread");
    reply("add/Bread", Err(ApiError::Missing));
    assert_eq!(rows(todos), ["Milk"]);
    turn();
    assert_eq!(asked(), ["add/Bread", "todos/1"]);
}

/// Adds `Bread` and then `Eggs` to a list with `Milk` in it, answers `first` and then `second`, and says what is shown after each.
fn of_two_that_overlap(first: &str, is_accepted: bool, second: &str) -> [Rows; 2] {
    let _run = run();
    let todos = shown(1, vec!["Milk"]);
    let adding = mutation();
    add(adding, "Bread");
    add(adding, "Eggs");
    assert_eq!(rows(todos), ["Milk", "Bread", "Eggs"]);
    asked();

    let answer = |is_accepted| match is_accepted {
        true => Ok(vec![]),
        false => Err(ApiError::Missing),
    };
    reply(&format!("add/{first}"), answer(is_accepted));
    turn();
    let meanwhile = rows(todos);
    assert_eq!(asked(), [""; 0], "the other is under way");
    reply(&format!("add/{second}"), answer(!is_accepted));
    let left = rows(todos);
    turn();
    assert_eq!(asked(), ["todos/1"], "it is asked for once");
    [meanwhile, left]
}

#[test]
fn the_first_of_two_is_accepted_and_the_second_then_refused() {
    let [meanwhile, left] = of_two_that_overlap("Bread", true, "Eggs");
    assert_eq!(meanwhile, ["Milk", "Bread", "Eggs"]);
    assert_eq!(left, ["Milk", "Bread"]);
}

#[test]
fn the_first_of_two_is_refused_and_the_second_then_accepted() {
    let [meanwhile, left] = of_two_that_overlap("Bread", false, "Eggs");
    assert_eq!(meanwhile, ["Milk", "Eggs"]);
    assert_eq!(left, ["Milk", "Eggs"]);
}

#[test]
fn the_second_of_two_is_accepted_and_the_first_then_refused() {
    let [meanwhile, left] = of_two_that_overlap("Eggs", true, "Bread");
    assert_eq!(meanwhile, ["Milk", "Bread", "Eggs"]);
    assert_eq!(left, ["Milk", "Eggs"]);
}

#[test]
fn the_second_of_two_is_refused_and_the_first_then_accepted() {
    let [meanwhile, left] = of_two_that_overlap("Eggs", false, "Bread");
    assert_eq!(meanwhile, ["Milk", "Bread"]);
    assert_eq!(left, ["Milk", "Bread"]);
}

#[test]
fn what_is_edited_is_not_asked_for_until_the_write_has_ended() {
    let _run = run();
    let todos = shown(1, vec!["Milk"]);
    todos.refresh();
    turn();
    assert_eq!(asked(), ["todos/1"]);
    add(mutation(), "Bread");
    assert_eq!(aborted(), ["todos/1"], "it may or may not hold the write");

    remote_cache().invalidate(&Todos(1));
    todos.refresh();
    pass(FRESH);
    set_connection(Connection::Offline);
    set_connection(Connection::Online);
    turn();
    assert_eq!(asked(), ["add/Bread"]);
    assert_eq!(todos.activity(), Activity::Idle);

    reply("add/Bread", Ok(vec![]));
    turn();
    assert_eq!(asked(), ["todos/1"]);
}

#[test]
fn what_is_asked_for_by_the_clock_waits_for_the_write_as_well() {
    let _run = run();
    let _prices = remote(|| Prices(1));
    turn();
    reply("prices/1", Ok(vec!["1"]));
    mutation::<Raise>().run(Raise);
    pass(Duration::from_secs(60));
    assert_eq!(asked(), ["prices/1", "raise"]);
    reply("raise", Ok(vec![]));
    turn();
    assert_eq!(asked(), ["prices/1"]);
}

#[test]
fn what_the_server_answers_takes_the_place_of_the_edit_with_nothing_asked() {
    let _run = run();
    let first = shown(1, vec!["Milk"]);
    let second = shown(2, vec!["Tea", "Milk"]);
    mutation::<Rename>().run(Rename("Milk", "Oat milk"));
    turn();
    assert_eq!(rows(first), ["Oat milk"]);
    assert_eq!(rows(second), ["Tea", "Oat milk"]);
    asked();
    reply("rename/Milk", Ok(vec!["Oat milk", "Jam"]));
    turn();
    assert_eq!(rows(first), ["Oat milk", "Jam"]);
    assert_eq!(asked(), ["todos/2"], "the one it said nothing of");
}

#[test]
fn what_is_set_while_a_write_is_under_way_is_shown_with_its_edit() {
    let _run = run();
    let todos = shown(1, vec!["Milk"]);
    add(mutation(), "Bread");
    remote_cache().set(Todos(1), vec!["Tea"]);
    assert_eq!(rows(todos), ["Tea", "Bread"]);
    reply("add/Bread", Err(ApiError::Missing));
    assert_eq!(rows(todos), ["Tea"]);
}

#[test]
fn a_list_that_had_not_arrived_is_not_edited_and_is_asked_for_again() {
    let _run = run();
    let todos = remote(|| Todos(1));
    add(mutation(), "Bread");
    assert!(todos.get().is_loading());
    reply("todos/1", Ok(vec!["Milk"]));
    assert_eq!(
        rows(todos),
        ["Milk"],
        "nobody knows whether the write is in it"
    );
    asked();
    reply("add/Bread", Ok(vec![]));
    turn();
    assert_eq!(asked(), ["todos/1"]);
}

#[test]
fn an_edit_nobody_reads_is_there_for_who_reads_it_next() {
    let _run = run();
    let page = mount(|| shown(1, vec!["Milk"]));
    add(mutation(), "Bread");
    page.unmount();
    pass(Duration::from_secs(60 * 60));
    assert_eq!(rows(remote(|| Todos(1))), ["Milk", "Bread"]);
    turn();
    assert_eq!(asked(), ["add/Bread"]);
}

#[test]
fn code_that_waits_for_what_is_edited_is_told_what_the_server_holds() {
    let _run = run();
    let _todos = shown(1, vec!["Milk"]);
    add(mutation(), "Bread");
    remote_cache().invalidate(&Todos(1));
    let told = Rc::<RefCell<Rows>>::default();
    let sink = Rc::clone(&told);
    spawn_future(remote_cache().load(Todos(1)), move |rows| {
        *sink.borrow_mut() = rows.expect("it is there").to_vec();
    });
    turn();
    assert!(told.borrow().is_empty());
    reply("add/Bread", Ok(vec![]));
    turn();
    reply("todos/1", Ok(vec!["Milk", "Bread", "Eggs"]));
    turn();
    assert_eq!(*told.borrow(), ["Milk", "Bread", "Eggs"]);
}

#[test]
fn clearing_the_cache_takes_every_edit_with_it() {
    let _run = run();
    let todos = shown(1, vec!["Milk"]);
    add(mutation(), "Bread");
    remote_cache().clear();
    turn();
    assert!(todos.get().is_loading());
    reply("todos/1", Ok(vec!["Tea"]));
    assert_eq!(rows(todos), ["Tea"]);
}

#[cfg(not(target_arch = "wasm32"))]
mod that_panics {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;

    #[derive(Clone)]
    struct Blind;

    impl Mutate for Blind {
        type Output = Rows;
        type Error = ApiError;

        async fn send(self, _: RunId) -> Result<Rows, ApiError> {
            ask("blind".to_owned()).await
        }

        fn changes(&self, _: Result<&Rows, &ApiError>, _: &mut Changed) {}

        fn draft(&self, drafts: &mut Drafts) {
            drafts.edit(Todos(1), |rows| rows[7] = "Eggs");
        }
    }

    #[test]
    fn an_edit_that_panics_leaves_what_was_there_and_nothing_is_sent() {
        let _run = run();
        let todos = shown(1, vec!["Milk"]);
        let blind = mutation::<Blind>();
        let running = AssertUnwindSafe(|| blind.run(Blind));
        assert!(catch_unwind(running).is_err());
        assert_eq!(rows(todos), ["Milk"]);
        assert_eq!(blind.pending().len(), 0);
        turn();
        assert_eq!(asked(), ["todos/1"]);
    }

    #[test]
    fn a_write_whose_future_panics_takes_its_edit_with_it() {
        let _run = run();
        let todos = shown(1, vec!["Milk"]);
        remote_cache().answer_mutation_with(|_: Add, _| async { panic!("it does not serialize") });
        mutation().run(Add(1, "Bread"));
        assert_eq!(rows(todos), ["Milk", "Bread"]);
        assert!(catch_unwind(AssertUnwindSafe(turn)).is_err());
        assert_eq!(rows(todos), ["Milk"]);
        turn();
        assert_eq!(asked(), ["todos/1"]);
    }
}
