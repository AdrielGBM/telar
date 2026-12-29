//! Writes to one list, answered in any order while it is refreshed from elsewhere, against what the server holds.

use test_generated::{Just, Strategy, any, collection, law, prop_oneof};

use crate::test_server::{ApiError, Rows, Todos, ask, is_open, reply, run, turn};
use crate::{Changed, Drafts, Mutate, RunId, mutation, remote, remote_cache};

const NAMES: [&str; 12] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];

#[derive(Clone, Debug, PartialEq)]
struct Add(&'static str);

impl Mutate for Add {
    type Output = Rows;
    type Error = ApiError;

    async fn send(self, _: RunId) -> Result<Rows, ApiError> {
        ask(format!("add/{}", self.0)).await
    }

    /// The server may answer with the whole list, or with nothing.
    fn changes(&self, outcome: Result<&Rows, &ApiError>, changed: &mut Changed) {
        if let Ok(rows) = outcome
            && !rows.is_empty()
        {
            changed.set(Todos(1), rows.clone());
        }
    }

    fn draft(&self, drafts: &mut Drafts) {
        let row = self.0;
        drafts.edit(Todos(1), move |rows| rows.push(row));
    }
}

#[derive(Clone, Copy, Debug)]
enum Happens {
    Added,
    /// The write at this place among those under way is answered, with the whole list if it `says_all`.
    Answered {
        at: usize,
        is_accepted: bool,
        says_all: bool,
    },
    Invalidated,
    Refreshed,
    Arrives,
}

fn happenings() -> impl Strategy<Value = Happens> {
    let answered = (0..4_usize, any::<bool>(), any::<bool>());
    let answered = answered.prop_map(|(at, is_accepted, says_all)| Happens::Answered {
        at,
        is_accepted,
        says_all,
    });
    prop_oneof![
        3 => Just(Happens::Added),
        3 => answered,
        1 => Just(Happens::Invalidated),
        1 => Just(Happens::Refreshed),
        2 => Just(Happens::Arrives),
    ]
}

/// What the server holds, and the writes it has yet to answer.
#[derive(Default)]
struct Server {
    held: Rows,
    under_way: Rows,
}

impl Server {
    fn answer(&mut self, at: usize, is_accepted: bool, says_all: bool) {
        let name = self.under_way.remove(at);
        let answer = match is_accepted {
            true => {
                self.held.push(name);
                Ok(if says_all {
                    self.held.clone()
                } else {
                    Vec::new()
                })
            }
            false => Err(ApiError::Missing),
        };
        reply(&format!("add/{name}"), answer);
    }

    fn sends_the_list(&self) {
        if is_open("todos/1") {
            reply("todos/1", Ok(self.held.clone()));
        }
    }
}

fn sorted(mut rows: Rows) -> Rows {
    rows.sort_unstable();
    rows
}

#[test]
fn what_is_shown_is_what_the_server_took_and_what_it_has_yet_to_answer() {
    law(2_000, collection::vec(happenings(), 1..40), |all| {
        let _run = run();
        let todos = remote(|| Todos(1));
        turn();
        reply("todos/1", Ok(vec![]));
        let adding = mutation::<Add>();
        let mut names = NAMES.iter();
        let mut server = Server::default();
        for what in all {
            match what {
                Happens::Added => {
                    if let Some(name) = names.next() {
                        adding.run(Add(name));
                        server.under_way.push(name);
                    }
                }
                Happens::Answered {
                    at,
                    is_accepted,
                    says_all,
                } if at < server.under_way.len() => server.answer(at, is_accepted, says_all),
                Happens::Answered { .. } => {}
                Happens::Invalidated => remote_cache().invalidate(&Todos(1)),
                Happens::Refreshed => todos.refresh(),
                Happens::Arrives => server.sends_the_list(),
            }
            turn();
            let is_written = !server.under_way.is_empty();
            assert!(!is_written || !is_open("todos/1"), "asked for mid-write");
            let shown = todos.data().expect("it arrived").to_vec();
            let expected = [&*server.held, &*server.under_way].concat();
            assert_eq!(sorted(shown), sorted(expected), "after {what:?}");
        }
        while !server.under_way.is_empty() {
            server.answer(0, false, false);
        }
        turn();
        server.sends_the_list();
        assert_eq!(*todos.data().expect("it arrived"), server.held);
        assert!(!is_open("todos/1"));
    });
}
