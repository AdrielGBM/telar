use reactive_core::signal;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::test_server::{
    ApiError, FRESH, Rows as Reply, aborted, ask, asked, mount, pass, reply, run, turn,
};
use crate::{Changed, Drafts, Mutate, Page, Policy, RunId, mutation, remote_cache};

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

type Cursor = &'static str;

/// A page as the server of the tests writes one: its rows, after `<` and what the page before it is asked for with, and before `>` and the same for the one after.
fn read_page(mut rows: Reply) -> Page<Cursor, Cursor> {
    let previous = rows.first().and_then(|row| row.strip_prefix('<'));
    let next = rows.last().and_then(|row| row.strip_prefix('>'));
    rows.retain(|row| !row.starts_with(['<', '>']));
    Page {
        items: rows,
        next,
        previous,
    }
}

macro_rules! list {
    ($name:ident, $path:literal, $policy:expr) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        struct $name(u32);

        impl FetchPages for $name {
            type Item = Cursor;
            type Cursor = Cursor;
            type Error = ApiError;

            async fn fetch_page(
                self,
                at: Option<Cursor>,
            ) -> Result<Page<Cursor, Cursor>, ApiError> {
                let at = at.unwrap_or("start");
                let rows = ask(format!(concat!($path, "/{}/{}"), self.0, at)).await?;
                Ok(read_page(rows))
            }

            fn policy() -> Policy<Self> {
                $policy
            }
        }
    };
}

list!(Messages, "messages", Policy::new().fresh_for(FRESH));
list!(Window, "window", Policy::new().fresh_for(FRESH).at_most(2));

fn rows<P: FetchPages<Item = Cursor>>(list: RemotePages<P>) -> Vec<Cursor> {
    list.data().map(|rows| rows.to_vec()).unwrap_or_default()
}

fn with_two_pages() -> RemotePages<Messages> {
    let messages = remote_pages(|| Messages(1));
    turn();
    reply("messages/1/start", Ok(vec!["a", "b", ">c"]));
    messages.load_next();
    turn();
    reply("messages/1/c", Ok(vec!["c", "d", ">e"]));
    asked();
    messages
}

#[test]
fn a_list_grows_a_page_at_a_time_until_its_end() {
    let _run = run();
    let messages = remote_pages(|| Messages(1));
    assert!(messages.get().is_loading());
    messages.load_next();
    turn();
    assert_eq!(asked(), ["messages/1/start"]);
    assert!(!messages.has_next());
    reply("messages/1/start", Ok(vec!["a", "b", ">c"]));
    assert_eq!(rows(messages), ["a", "b"]);
    turn();
    assert_eq!(asked(), [""; 0], "the second was not called for since");

    assert!(messages.has_next() && !messages.is_loading_next());
    messages.load_next();
    assert!(messages.is_loading_next());
    turn();
    assert_eq!(asked(), ["messages/1/c"]);
    assert_eq!(rows(messages), ["a", "b"], "the first stays meanwhile");
    reply("messages/1/c", Ok(vec!["c"]));
    assert_eq!(rows(messages), ["a", "b", "c"]);
    assert!(!messages.has_next() && !messages.is_loading_next());

    messages.load_next();
    turn();
    assert_eq!(asked(), [""; 0], "there is no more");
}

#[test]
fn a_page_called_for_twice_is_asked_for_once() {
    let _run = run();
    let messages = with_two_pages();
    messages.load_next();
    messages.load_next();
    turn();
    messages.load_next();
    turn();
    assert_eq!(asked(), ["messages/1/e"]);
    reply("messages/1/e", Ok(vec!["e", ">f"]));
    turn();
    assert_eq!(asked(), [""; 0]);
    assert_eq!(rows(messages), ["a", "b", "c", "d", "e"]);
}

#[test]
fn a_refresh_shows_the_pages_together_and_follows_a_cursor_that_moved() {
    let _run = run();
    let messages = with_two_pages();
    messages.refresh();
    turn();
    reply("messages/1/start", Ok(vec!["new", "a", ">b"]));
    assert_eq!(rows(messages), ["a", "b", "c", "d"], "not half of them");
    assert_eq!(asked(), ["messages/1/start", "messages/1/b"]);
    reply("messages/1/b", Ok(vec!["b", "c", ">d"]));
    assert_eq!(
        rows(messages),
        ["new", "a", "b", "c"],
        "none twice and none missing"
    );
    messages.load_next();
    turn();
    assert_eq!(asked(), ["messages/1/d"]);
}

#[test]
fn a_refresh_that_fails_keeps_every_page() {
    let _run = run();
    let messages = with_two_pages();
    messages.refresh();
    turn();
    reply("messages/1/start", Ok(vec!["new", "a", ">b"]));
    reply("messages/1/b", Err(ApiError::Missing));
    assert_eq!(rows(messages), ["a", "b", "c", "d"]);
    assert_eq!(messages.refresh_error(), Some(ApiError::Missing));

    messages.load_next();
    turn();
    assert_eq!(
        asked(),
        ["messages/1/start", "messages/1/b", "messages/1/start"],
        "what is known to be old is asked for with what is wanted"
    );
}

#[test]
fn a_page_called_for_during_a_refresh_comes_with_it() {
    let _run = run();
    let messages = with_two_pages();
    messages.refresh();
    turn();
    messages.load_next();
    assert!(messages.is_loading_next());
    reply("messages/1/start", Ok(vec!["a", "b", ">c"]));
    reply("messages/1/c", Ok(vec!["c", "d", ">e"]));
    reply("messages/1/e", Ok(vec!["e"]));
    assert_eq!(rows(messages), ["a", "b", "c", "d", "e"]);
}

#[test]
fn a_refresh_during_a_page_called_for_asks_for_every_page() {
    let _run = run();
    let messages = with_two_pages();
    messages.load_next();
    turn();
    messages.refresh();
    assert_eq!(aborted(), ["messages/1/e"]);
    turn();
    assert_eq!(asked(), ["messages/1/e", "messages/1/start"]);
    reply("messages/1/start", Ok(vec!["a", "b", ">c"]));
    reply("messages/1/c", Ok(vec!["c", "d", ">e"]));
    reply("messages/1/e", Ok(vec!["e"]));
    assert_eq!(rows(messages), ["a", "b", "c", "d", "e"]);
}

#[test]
fn a_page_that_fails_is_asked_for_again_alone() {
    let _run = run();
    let messages = with_two_pages();
    messages.load_next();
    turn();
    reply("messages/1/e", Err(ApiError::BusyFor(FRESH / 4)));
    assert_eq!(
        messages.activity(),
        Activity::Retrying { failures: 1 },
        "and by itself where it may pass"
    );
    pass(FRESH / 4);
    reply("messages/1/e", Err(ApiError::Missing));
    assert_eq!(rows(messages), ["a", "b", "c", "d"]);
    assert_eq!(messages.refresh_error(), Some(ApiError::Missing));
    asked();

    messages.load_next();
    turn();
    assert_eq!(asked(), ["messages/1/e"]);
    reply("messages/1/e", Ok(vec!["e"]));
    assert_eq!(rows(messages), ["a", "b", "c", "d", "e"]);
    assert_eq!(messages.refresh_error(), None);
}

#[test]
fn another_page_does_not_make_the_first_ones_new() {
    let _run = run();
    let messages = mount(|| remote_pages(|| Messages(1)));
    turn();
    reply("messages/1/start", Ok(vec!["a", ">b"]));
    pass(FRESH / 2);
    messages.0.load_next();
    turn();
    reply("messages/1/b", Ok(vec!["b"]));
    messages.unmount();
    turn();
    pass(FRESH / 2);
    asked();

    let messages = remote_pages(|| Messages(1));
    turn();
    assert_eq!(asked(), ["messages/1/start"]);
    assert_eq!(rows(messages), ["a", "b"]);
}

#[test]
fn a_list_of_so_many_pages_lets_go_of_the_far_end_and_comes_back_to_it() {
    let _run = run();
    let window = remote_pages(|| Window(1));
    turn();
    reply("window/1/start", Ok(vec!["a", ">b"]));
    for (path, page) in [
        ("window/1/b", vec!["<a", "b", ">c"]),
        ("window/1/c", vec!["<b", "c", ">d"]),
    ] {
        window.load_next();
        turn();
        reply(path, Ok(page));
    }
    assert_eq!(rows(window), ["b", "c"]);
    assert!(window.has_previous());

    asked();
    window.load_previous();
    assert!(window.is_loading_previous() && !window.is_loading_next());
    turn();
    assert_eq!(asked(), ["window/1/a"]);
    reply("window/1/a", Ok(vec!["a", ">b"]));
    assert_eq!(rows(window), ["a", "b"]);
    assert!(window.has_next() && !window.has_previous());

    window.refresh();
    turn();
    assert_eq!(asked(), ["window/1/a"], "from the first of those held");
}

#[test]
fn the_list_before_is_shown_while_the_next_one_loads_but_has_no_pages_to_ask_for() {
    let _run = run();
    let chat = signal(1);
    let messages = remote_pages(move || Messages(chat.get())).keep_previous();
    turn();
    reply("messages/1/start", Ok(vec!["a", ">b"]));
    chat.set(2);
    asked();
    assert!(messages.is_previous());
    assert_eq!(rows(messages), ["a"]);
    assert!(!messages.has_next());
    messages.load_next();
    turn();
    assert_eq!(asked(), ["messages/2/start"]);
}

/// Takes a message out of every list.
#[derive(Clone)]
struct Delete(Cursor);

impl Mutate for Delete {
    type Output = Reply;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Reply, ApiError> {
        ask(format!("delete/{}", self.0)).await
    }

    fn changes(&self, _: Result<&Reply, &ApiError>, changed: &mut Changed) {
        changed.all::<Messages>();
    }

    fn draft(&self, drafts: &mut Drafts) {
        let gone = self.0;
        drafts.edit(Messages(1), move |pages| pages.retain(|row| *row != gone));
    }
}

#[test]
fn a_write_takes_a_row_out_of_its_page_at_once() {
    let _run = run();
    let messages = with_two_pages();
    let delete = mutation::<Delete>();
    delete.run(Delete("b"));
    assert_eq!(rows(messages), ["a", "c", "d"]);
    turn();
    reply("delete/b", Ok(Vec::new()));
    turn();
    reply("messages/1/start", Ok(vec!["a", "c", ">d"]));
    reply("messages/1/d", Ok(vec!["d", "e"]));
    assert_eq!(rows(messages), ["a", "c", "d", "e"]);
}

#[test]
fn a_test_answers_a_page_at_a_time() {
    let _run = run();
    remote_cache().answer_pages_with(|_: Messages, at| async move {
        let rows = match at {
            None => vec!["a", ">b"],
            Some(_) => vec!["b"],
        };
        Ok(read_page(rows))
    });
    let messages = remote_pages(|| Messages(1));
    turn();
    messages.load_next();
    turn();
    assert_eq!(rows(messages), ["a", "b"]);
    assert_eq!(asked(), [""; 0]);
    remote_cache().answer_pages_with(Messages::fetch_page);
}
