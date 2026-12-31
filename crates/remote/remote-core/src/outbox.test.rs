use std::time::Duration;

use lifecycle_core::{AppAttention, Connection, set_app_attention, set_connection};
use reactive_core::signal;
use serde::Deserialize;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::cache::{end_shared, forget_left, set_shared_aside};
use crate::test_server::{
    ApiError, Rows as Reply, Running, Todos, ask, asked, mount, pass, reply, run, turn,
};
use crate::{
    Activity, Changed, Drafts, Lane, MutationPolicy, Remote, RunId, mutation, remote, remote_cache,
};

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

reactive_core::dropless_thread_local! {
    /// Which run each request of a write said it was, in order.
    static RUNS: released Vec<RunId> = Vec::new();
}

/// Which runs the server was told of since the last call.
fn runs() -> Vec<RunId> {
    RUNS.with(|runs| std::mem::take(&mut *runs.borrow_mut()))
}

/// Puts a row first in the list, one after another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Add(String);

impl Mutate for Add {
    type Output = Reply;
    type Error = ApiError;

    async fn send(self, run: RunId) -> Result<Reply, ApiError> {
        RUNS.with(|runs| runs.borrow_mut().push(run));
        assert_ne!(self.0, "broken", "it cannot be sent");
        ask(format!("add/{}", self.0)).await
    }

    fn changes(&self, _: Result<&Reply, &ApiError>, changed: &mut Changed) {
        changed.all::<Todos>();
    }

    fn draft(&self, drafts: &mut Drafts) {
        let row: &'static str = self.0.clone().leak();
        drafts.edit(Todos(1), move |rows| rows.insert(0, row));
    }

    fn lane(&self) -> Option<Lane> {
        Some(Lane::of("add"))
    }

    fn policy() -> MutationPolicy<Self> {
        MutationPolicy::new().outbox(Outbox::named("add", 1))
    }
}

/// What `Add` is in a later version of the application, which reads the one before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct AddTo {
    list: u32,
    row: String,
}

impl Mutate for AddTo {
    type Output = Reply;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Reply, ApiError> {
        ask(format!("add/{}/{}", self.list, self.row)).await
    }

    fn changes(&self, _: Result<&Reply, &ApiError>, _: &mut Changed) {}

    fn policy() -> MutationPolicy<Self> {
        let outbox = Outbox::named("add", 2).migrate(|version, text| {
            let row: String = serde_json::from_str(text).ok()?;
            (version == 1 && row != "unreadable").then_some(Self { list: 1, row })
        });
        MutationPolicy::new().outbox(outbox)
    }
}

fn add(row: &str) {
    let add = mount(mutation::<Add>);
    add.0.run(Add(row.to_owned()));
    add.unmount();
}

/// The first run of an application on the thread, which in a browser every test shares.
fn first_run() -> Running {
    end_shared();
    forget_left();
    run()
}

/// Ends the application, and starts it again with the network it is said to have.
fn start_again(connection: Connection) {
    end_shared();
    set_connection(connection);
    turn();
}

fn settle() {
    for _ in 0..6 {
        turn();
    }
}

fn rows(of: Remote<Todos>) -> Reply {
    of.data().map(|rows| rows.to_vec()).unwrap_or_default()
}

fn inputs() -> Vec<Option<Add>> {
    let refused = remote_cache().refused_runs();
    refused.iter().map(RefusedRun::input::<Add>).collect()
}

#[test]
fn what_the_application_ended_before_it_was_sent_is_sent_by_the_next_and_shown_meanwhile() {
    let _run = first_run();
    set_connection(Connection::Offline);
    add("Milk");
    settle();
    assert_eq!(asked(), [""; 0]);

    start_again(Connection::Offline);
    remote_cache().resume::<Add>();
    remote_cache().set(Todos(1), vec!["Bread"]);
    let todos = remote(|| Todos(1));
    settle();
    assert_eq!(rows(todos), ["Milk", "Bread"], "it is on its way still");

    set_connection(Connection::Online);
    settle();
    assert_eq!(asked(), ["add/Milk"]);
    reply("add/Milk", Ok(Vec::new()));
    settle();
    start_again(Connection::Online);
    remote_cache().resume::<Add>();
    settle();
    assert_eq!(asked(), ["todos/1"], "it was sent once");
}

#[test]
fn what_was_sent_and_never_answered_is_sent_again_as_the_same_run() {
    let _run = first_run();
    add("Milk");
    settle();
    let first = runs();
    assert_eq!(first.len(), 1);

    start_again(Connection::Online);
    remote_cache().resume::<Add>();
    settle();
    assert_eq!(runs(), first, "the server can tell it was handed it before");
}

#[test]
fn what_was_left_goes_before_what_is_run_since_in_the_order_it_was_run() {
    let _run = first_run();
    set_connection(Connection::Offline);
    add("Milk");
    pass(Duration::from_secs(1));
    add("Bread");
    settle();

    start_again(Connection::Online);
    let eggs = mutation::<Add>();
    eggs.run(Add("Eggs".to_owned()));
    assert_eq!(eggs.activity(), Activity::Fetching);
    settle();
    for row in ["add/Milk", "add/Bread", "add/Eggs"] {
        assert_eq!(asked(), [row]);
        reply(row, Ok(Vec::new()));
        settle();
    }
}

#[test]
fn it_is_tried_again_for_as_long_as_it_takes() {
    let _run = first_run();
    add("Milk");
    settle();
    for _ in 0..12 {
        assert_eq!(asked(), ["add/Milk"]);
        reply("add/Milk", Err(ApiError::Busy));
        pass(Duration::from_secs(30));
    }
}

#[test]
fn one_the_server_refuses_is_kept_for_somebody_to_decide() {
    let _run = first_run();
    let milk = mutation::<Add>();
    milk.run(Add("Milk".to_owned()));
    settle();
    let first = runs();
    reply("add/Milk", Err(ApiError::Missing));
    assert_eq!(milk.outcome().map(|outcome| outcome.is_ok()), Some(false));
    assert_eq!(inputs(), [Some(Add("Milk".to_owned()))]);
    settle();

    start_again(Connection::Online);
    remote_cache().resume::<Add>();
    settle();
    assert_eq!(asked(), ["add/Milk"], "it is not sent again by itself");
    let refused = remote_cache().refused_runs();
    assert_eq!((refused.len(), refused[0].name()), (1, "add"));

    refused[0].retry();
    assert_eq!(remote_cache().refused_runs(), []);
    settle();
    assert_eq!(asked(), ["add/Milk"]);
    assert_ne!(runs(), first, "it is another run to the server");
    reply("add/Milk", Err(ApiError::Missing));
    remote_cache().refused_runs()[0].discard();
    settle();

    start_again(Connection::Online);
    remote_cache().resume::<Add>();
    settle();
    assert_eq!(remote_cache().refused_runs(), []);
    assert_eq!(asked(), [""; 0]);
}

// A panic ends a page.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn one_that_breaks_what_sends_it_does_not_break_the_next_run_too() {
    let _run = first_run();
    add("broken");
    assert!(std::panic::catch_unwind(settle).is_err());
    settle();
    start_again(Connection::Online);
    remote_cache().resume::<Add>();
    settle();
    assert_eq!(inputs(), [Some(Add("broken".to_owned()))]);
}

#[test]
fn what_an_earlier_version_left_is_read_by_the_next_or_listed() {
    let _run = first_run();
    set_connection(Connection::Offline);
    add("Milk");
    add("unreadable");
    settle();

    start_again(Connection::Online);
    remote_cache().resume::<AddTo>();
    settle();
    assert_eq!(asked(), ["add/1/Milk"]);
    let refused = remote_cache().refused_runs();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].input::<AddTo>(), None);
    refused[0].retry();
    assert_eq!(remote_cache().refused_runs(), refused, "nothing reads it");
}

#[test]
fn what_nobody_resumes_is_left_where_it_is() {
    let _run = first_run();
    set_connection(Connection::Offline);
    add("Milk");
    settle();

    start_again(Connection::Online);
    assert_eq!(remote_cache().refused_runs(), []);
    settle();
    assert_eq!(asked(), [""; 0]);
    remote_cache().resume::<Add>();
    settle();
    assert_eq!(asked(), ["add/Milk"]);
}

#[test]
fn of_two_processes_each_sends_its_own_and_takes_over_from_one_that_is_gone() {
    let _run = first_run();
    set_connection(Connection::Offline);
    add("Milk");
    settle();
    let end_the_first = set_shared_aside();
    remote_cache().resume::<Add>();
    settle();
    set_connection(Connection::Online);
    settle();
    assert_eq!(asked(), ["add/Milk"], "by the first alone");

    end_the_first();
    let _add = remote_cache();
    settle();
    set_app_attention(AppAttention::Hidden);
    set_app_attention(AppAttention::Focused);
    settle();
    assert_eq!(
        asked(),
        ["add/Milk"],
        "by the second, once the first is gone"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_library_that_is_swapped_for_another_lets_go_of_what_it_was_sending() {
    // It ends with the runtime, which is not there to end it again.
    std::mem::forget(first_run());
    add("Milk");
    settle();
    let run = runs()[0].to_string();
    let place = super::place::of(crate::engine::Leaves::InFiles);
    assert!(crate::test_server::finish(place.claim(run.clone())).is_none());
    reactive_core::reset_runtime();
    assert!(crate::test_server::finish(place.claim(run)).is_some());
}

#[test]
fn signing_out_lets_go_of_what_was_to_be_sent_and_of_what_was_refused() {
    let _run = first_run();
    add("Milk");
    settle();
    reply("add/Milk", Err(ApiError::Missing));
    set_connection(Connection::Offline);
    add("Bread");
    settle();

    start_again(Connection::Online);
    remote_cache().clear();
    let refused = signal(remote_cache().refused_runs());
    settle();
    asked();
    start_again(Connection::Online);
    remote_cache().resume::<Add>();
    settle();
    assert_eq!(asked(), [""; 0]);
    assert_eq!(refused.peek(), []);
    assert_eq!(remote_cache().refused_runs(), []);
}

// A panic ends a page.
#[cfg(not(target_arch = "wasm32"))]
#[test]
#[should_panic(expected = "are written under a name of its own")]
fn two_mutations_under_one_name_are_refused() {
    let _run = first_run();
    remote_cache().resume::<Add>();
    remote_cache().resume::<AddTo>();
}
