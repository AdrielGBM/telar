use std::cell::Cell;

use serde::{Deserialize, Serialize};

use super::*;
use crate::engine::{leave_page, take_page_up, write_page_down};
use crate::test_server::{ApiError, Todos, ask, asked, mount, reply, run, turn};
use crate::{
    Changed, Feed, Fetch, Keep, LocalFuture, Mutate, Policy, RunId, mutation, remote, remote_cache,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Posts(u32);

impl Fetch for Posts {
    type Data = Vec<String>;
    type Error = ApiError;

    async fn fetch(self) -> Result<Vec<String>, ApiError> {
        let rows = ask(format!("posts/{}", self.0)).await?;
        Ok(rows.into_iter().map(str::to_owned).collect())
    }

    fn policy() -> Policy<Self> {
        Policy::new().keep(Keep::named("posts", 1).in_pages())
    }

    fn follow(self, _: Feed<Self>) -> Option<LocalFuture<Result<(), ApiError>>> {
        FOLLOWED.set(true);
        None
    }
}

reactive_core::dropless_thread_local! {
    static FOLLOWED: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone)]
struct Visit;

impl Mutate for Visit {
    type Output = Vec<&'static str>;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Vec<&'static str>, ApiError> {
        ask("visit".to_owned()).await
    }

    fn changes(&self, _: Result<&Self::Output, &ApiError>, _: &mut Changed) {}
}

/// What `program` answers, run where nothing else was.
fn in_a_program<T: Send + 'static>(program: impl FnOnce() -> T + Send + 'static) -> T {
    let running = std::thread::spawn(|| {
        let _run = run();
        program()
    });
    running.join().expect("the program ends")
}

fn hello() -> Vec<String> {
    vec!["Hello".to_owned()]
}

fn written() -> String {
    in_a_program(|| {
        write_page();
        let posts = remote(|| Posts(1));
        turn();
        assert_eq!(page_requests().waiting, ["`posts` 1"]);
        reply("posts/1", Ok(vec!["Hello"]));
        assert_eq!(posts.data().as_deref(), Some(&hello()));
        assert_eq!(page_requests(), PageRequests::default());
        write_page_down().expect("a post is in the page")
    })
}

#[test]
fn only_what_is_kept_in_pages_is_asked_for_as_one_is_written() {
    in_a_program(|| {
        write_page();
        remote_cache().answer_with(|_: Todos| async { Ok(vec!["Milk"]) });
        let todos = remote(|| Todos(1));
        mutation::<Visit>().run(Visit);
        let _posts = remote(|| Posts(1));
        turn();
        turn();
        assert_eq!(asked(), ["posts/1"]);
        assert!(
            todos.get().is_loading(),
            "the browser starts from it loading"
        );
        assert!(!FOLLOWED.get());
    });
}

#[test]
fn what_cannot_be_had_is_told_with_why() {
    in_a_program(|| {
        write_page();
        let _posts = remote(|| Posts(2));
        turn();
        reply("posts/2", Err(ApiError::Missing));
        assert_eq!(page_requests().failed, ["`posts` 2: Missing"]);
    });
}

#[test]
fn the_first_tree_starts_from_what_the_page_holds_and_it_is_asked_for_once_that_stands() {
    let page = written();
    in_a_program(move || {
        take_page_up(&page);
        let posts = mount(|| remote(|| Posts(1)));
        turn();
        assert_eq!(posts.0.data().as_deref(), Some(&hello()));
        assert_eq!(posts.0.activity(), crate::Activity::Idle);
        assert_eq!(asked(), [""; 0]);

        leave_page();
        turn();
        assert_eq!(asked(), ["posts/1"]);
        assert_eq!(posts.0.data().as_deref(), Some(&hello()));
    });
}

#[test]
fn what_the_first_tree_does_not_read_is_asked_for_as_it_is_read() {
    let page = written();
    in_a_program(move || {
        take_page_up(&page);
        leave_page();
        let posts = remote(|| Posts(1));
        assert_eq!(posts.data().as_deref(), Some(&hello()));
        turn();
        assert_eq!(asked(), ["posts/1"]);
    });
}
