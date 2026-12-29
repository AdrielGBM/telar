use std::time::Duration;

use lifecycle_core::{Connection, set_connection};
use reactive_core::{AnswerSender, answer, signal};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::test_server::{ApiError, FRESH, Rows, Todos, ask, asked, mount, pass, reply, run, turn};
use crate::{Changed, Drafts, LocalFuture, Mutate, Policy, Remote, RunId, mutation, remote};

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

/// One connection a board is followed through, ended with what is sent to it.
struct Line {
    board: u32,
    feed: Feed<Board>,
    cut: AnswerSender<Result<(), ApiError>>,
}

/// Takes the line out of those open as the future that held it goes.
struct Hung(u32);

reactive_core::dropless_thread_local! {
    static LINES: released Vec<Line> = Vec::new();
}

impl Drop for Hung {
    fn drop(&mut self) {
        LINES.with(|lines| lines.borrow_mut().retain(|line| line.board != self.0));
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Board(u32);

impl Fetch for Board {
    type Data = Rows;
    type Error = ApiError;

    async fn fetch(self) -> Result<Rows, ApiError> {
        ask(format!("board/{}", self.0)).await
    }

    fn follow(self, feed: Feed<Self>) -> Option<LocalFuture<Result<(), ApiError>>> {
        Some(Box::pin(async move {
            let (cut, ended) = answer();
            let board = self.0;
            LINES.with(|lines| lines.borrow_mut().push(Line { board, feed, cut }));
            let _hung = Hung(board);
            ended.await.expect("the line is cut before it is dropped")
        }))
    }

    fn policy() -> Policy<Self> {
        Policy::new().fresh_for(FRESH)
    }
}

/// The boards followed now.
fn followed() -> Vec<u32> {
    LINES.with(|lines| lines.borrow().iter().map(|line| line.board).collect())
}

fn feed(board: u32) -> Feed<Board> {
    LINES.with(|lines| {
        let lines = lines.borrow();
        let line = lines.iter().find(|line| line.board == board);
        line.expect("the board is followed").feed.clone()
    })
}

/// Tells that `row` was put on a board.
fn hear(board: u32, row: &'static str) {
    feed(board).edit(move |rows| {
        if !rows.contains(&row) {
            rows.push(row);
        }
    });
}

fn cut(board: u32, with: Result<(), ApiError>) {
    let line = LINES.with(|lines| {
        let mut lines = lines.borrow_mut();
        let at = lines.iter().position(|line| line.board == board);
        lines.remove(at.expect("the board is followed"))
    });
    line.cut.send(with);
    turn();
}

fn rows(board: Remote<Board>) -> Rows {
    board.data().map(|rows| rows.to_vec()).unwrap_or_default()
}

fn read() -> Remote<Board> {
    let board = remote(|| Board(1));
    turn();
    reply("board/1", Ok(vec!["Milk"]));
    asked();
    board
}

#[test]
fn what_is_heard_is_shown_and_asks_for_nothing() {
    let _run = run();
    let board = read();
    hear(1, "Bread");
    assert_eq!(rows(board), ["Milk", "Bread"]);
    turn();
    assert_eq!(asked(), [""; 0]);
}

#[test]
fn what_is_heard_before_the_first_answer_is_not_lost() {
    let _run = run();
    let board = remote(|| Board(1));
    turn();
    hear(1, "Bread");
    assert!(board.get().is_loading());
    reply("board/1", Ok(vec!["Milk"]));
    assert_eq!(rows(board), ["Milk", "Bread"]);
}

#[test]
fn what_is_heard_during_a_refresh_is_there_once_whether_the_answer_holds_it_or_not() {
    let _run = run();
    let board = read();
    for answer in [vec!["Milk"], vec!["Milk", "Bread"]] {
        board.refresh();
        turn();
        hear(1, "Bread");
        assert_eq!(rows(board), ["Milk", "Bread"], "and at once");
        reply("board/1", Ok(answer));
        assert_eq!(rows(board), ["Milk", "Bread"]);
    }
}

#[test]
fn a_feed_that_only_says_something_changed_has_it_asked_for() {
    let _run = run();
    let board = read();
    feed(1).refresh();
    turn();
    assert_eq!(asked(), ["board/1"]);
    reply("board/1", Ok(vec!["Bread"]));
    assert_eq!(rows(board), ["Bread"]);
}

#[test]
fn a_connection_that_drops_is_made_again_and_what_was_missed_asked_for() {
    let _run = run();
    let board = read();
    cut(1, Err(ApiError::Busy));
    assert_eq!(followed(), [0; 0]);
    assert_eq!(rows(board), ["Milk"], "it stays meanwhile");
    pass(Duration::from_secs(1));
    assert_eq!(followed(), [1]);
    assert_eq!(asked(), ["board/1"]);
    reply("board/1", Ok(vec!["Milk", "Bread"]));
    assert_eq!(rows(board), ["Milk", "Bread"]);
}

#[test]
fn it_is_made_again_for_as_long_as_it_takes_and_sooner_once_it_worked() {
    let _run = run();
    let _board = read();
    for rest in [1, 2, 4, 8, 16, 30, 30] {
        cut(1, Err(ApiError::Busy));
        pass(Duration::from_secs(rest) - Duration::from_millis(1));
        assert_eq!(followed(), [0; 0], "after {rest} s");
        pass(Duration::from_millis(1));
        assert_eq!(followed(), [1], "after {rest} s");
    }
    hear(1, "Bread");
    cut(1, Err(ApiError::Busy));
    pass(Duration::from_secs(1));
    assert_eq!(followed(), [1]);

    pass(Duration::from_secs(60));
    cut(1, Err(ApiError::Busy));
    pass(Duration::from_secs(1));
    assert_eq!(followed(), [1], "one that lasted worked as well");
}

#[test]
fn one_that_would_not_answer_otherwise_waits_to_be_asked() {
    let _run = run();
    let board = read();
    for end in [Err(ApiError::Missing), Ok(())] {
        cut(1, end);
        pass(Duration::from_secs(60));
        assert_eq!(followed(), [0; 0]);
        board.refresh();
        turn();
        assert_eq!(followed(), [1]);
        reply("board/1", Ok(vec!["Milk"]));
    }
}

#[test]
fn with_no_network_it_waits_for_one() {
    let _run = run();
    let _board = read();
    set_connection(Connection::Offline);
    cut(1, Err(ApiError::Busy));
    pass(Duration::from_secs(60));
    assert_eq!(followed(), [0; 0]);
    set_connection(Connection::Online);
    turn();
    assert_eq!(followed(), [1]);
    assert_eq!(asked(), ["board/1"]);
}

#[test]
fn a_board_is_followed_once_while_it_is_shown_and_asked_for_as_it_is_again() {
    let _run = run();
    let first = mount(|| remote(|| Board(1)));
    let second = mount(|| remote(|| Board(1)));
    turn();
    reply("board/1", Ok(vec!["Milk"]));
    assert_eq!(followed(), [1]);
    first.unmount();
    turn();
    assert_eq!(followed(), [1]);

    second.unmount();
    let third = mount(|| remote(|| Board(1)));
    turn();
    assert_eq!(followed(), [1], "built again in the same turn");
    asked();

    let kept = feed(1);
    third.unmount();
    turn();
    assert_eq!(followed(), [0; 0]);
    kept.edit(|rows| rows.clear());

    let board = remote(|| Board(1));
    assert_eq!(rows(board), ["Milk"], "the feed that ended says nothing");
    turn();
    assert_eq!(followed(), [1]);
    assert_eq!(asked(), ["board/1"], "fresh, but nothing heard of it since");
}

#[test]
fn another_key_is_followed_in_place_of_the_one_before() {
    let _run = run();
    let shown = signal(1);
    let _board = remote(move || Board(shown.get()));
    turn();
    shown.set(2);
    turn();
    assert_eq!(followed(), [2]);
}

#[test]
fn what_is_asked_for_ahead_is_not_followed() {
    let _run = run();
    crate::remote_cache().prefetch(Board(1));
    turn();
    assert_eq!(followed(), [0; 0]);
}

/// Puts a row on every board.
#[derive(Clone)]
struct Put(&'static str);

impl Mutate for Put {
    type Output = Rows;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Rows, ApiError> {
        ask(format!("put/{}", self.0)).await
    }

    fn changes(&self, _: Result<&Rows, &ApiError>, changed: &mut Changed) {
        changed.all::<Board>();
    }

    fn draft(&self, drafts: &mut Drafts) {
        let row = self.0;
        drafts.edit(Board(1), move |rows| rows.push(row));
    }
}

#[test]
fn what_is_heard_of_a_write_under_way_is_not_shown_twice() {
    let _run = run();
    let board = read();
    let put = mutation::<Put>();
    put.run(Put("Bread"));
    turn();
    hear(1, "Bread");
    hear(1, "Eggs");
    assert_eq!(rows(board), ["Milk", "Bread"]);
    reply("put/Bread", Ok(Vec::new()));
    assert_eq!(rows(board), ["Milk", "Bread"]);
    turn();
    reply("board/1", Ok(vec!["Milk", "Bread"]));
    assert_eq!(rows(board), ["Milk", "Bread", "Eggs"]);
}

#[test]
fn signing_out_follows_anew() {
    let _run = run();
    let _board = read();
    let before = feed(1);
    crate::remote_cache().clear();
    turn();
    assert_eq!(followed(), [1]);
    reply("board/1", Ok(vec!["Milk"]));
    before.edit(|rows| rows.clear());
    let held = crate::remote_cache().peek(&Board(1));
    assert_eq!(held.as_deref(), Some(&vec!["Milk"]));
}

#[test]
fn a_test_tells_of_a_key_itself() {
    let _run = run();
    let cache = crate::remote_cache();
    cache.answer_with(|_: Todos| async { Ok(vec!["Milk"]) });
    cache.follow_with(|_: Todos, feed: Feed<Todos>| async move {
        feed.edit(|rows| rows.push("Bread"));
        std::future::pending().await
    });
    let todos = remote(|| Todos(1));
    turn();
    assert_eq!(todos.data().as_deref(), Some(&vec!["Milk", "Bread"]));
    cache.answer_with(Todos::fetch);
}
