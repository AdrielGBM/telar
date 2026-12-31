use std::cell::Cell;

use lifecycle_core::{Connection, set_connection};
use reactive_core::{
    AnswerSender, OwnerId, answer, cancel_task, current_surface, dispose_owner, drain_tasks,
    effect, hold_tasks, live_signal_count, next_timer_due, owner_scope, run_held_tasks,
    running_tasks,
};
use remote_core::engine::Leaves;
use remote_core::{MemoryCache, open_surface_cache};

use super::*;
use crate::Surface;

const MINUTE: Duration = Duration::from_secs(60);

type Answer = Result<Vec<u8>, AssetError>;

/// A server that answers when the test says.
#[derive(Default)]
struct Server {
    is_local: bool,
    requests: Cell<usize>,
    asked: RefCell<Vec<String>>,
    open: OpenRequests,
}

type OpenRequests = Rc<RefCell<Vec<Request>>>;

struct Request {
    number: usize,
    id: String,
    reply: AnswerSender<Answer>,
}

impl AssetTransport for Rc<Server> {
    fn load(&self, key: AssetKey) -> LocalFuture<Answer> {
        /// A request closed once it is let go of, answered or not.
        struct Open(OpenRequests, usize);

        impl Drop for Open {
            fn drop(&mut self) {
                self.0
                    .borrow_mut()
                    .retain(|request| request.number != self.1);
            }
        }

        let (reply, replied) = answer();
        self.asked.borrow_mut().push(key.id.clone());
        let number = self.requests.replace(self.requests.get() + 1);
        let id = key.id;
        self.open.borrow_mut().push(Request { number, id, reply });
        let open = Open(Rc::clone(&self.open), number);
        Box::pin(async move {
            let replied = replied.await.expect("the server answers what it was asked");
            drop(open);
            replied
        })
    }

    fn needs_network(&self) -> bool {
        !self.is_local
    }
}

impl Server {
    /// Every id asked for since the last call.
    fn asked(&self) -> Vec<String> {
        self.asked.take()
    }

    fn open(&self) -> Vec<String> {
        self.open
            .borrow()
            .iter()
            .map(|request| request.id.clone())
            .collect()
    }

    fn answer(&self, id: &str, answer: Answer) {
        let reply = {
            let mut open = self.open.borrow_mut();
            let at = open.iter().position(|request| request.id == id);
            open.remove(at.expect("a request is open")).reply
        };
        reply.send(answer);
        turn();
    }

    fn sends(&self, id: &str, text: &str) {
        self.answer(id, Ok(text.as_bytes().to_vec()));
    }

    fn fails(&self, id: &str) {
        self.answer(id, Err(AssetError::transient("busy")));
    }
}

struct Words;

impl AssetDecoder for Words {
    fn kind(&self) -> &'static str {
        "words"
    }

    type Output = Arc<str>;

    fn decode(&self, bytes: &[u8]) -> Result<Self::Output, AssetError> {
        let text = std::str::from_utf8(bytes).map_err(|e| AssetError::permanent(e.to_string()))?;
        assert_ne!(text, "a bug", "the decoder trips over it");
        Ok(Arc::from(text))
    }
}

type Loader = AssetLoader<Arc<str>>;

fn loader(server: &Rc<Server>) -> Loader {
    AssetLoader::new(Rc::new(Rc::clone(server)), None, Arc::new(Words))
}

fn keeping(server: &Rc<Server>, store: &Rc<MemoryCache>) -> Loader {
    let store: Rc<dyn ByteStore> = Rc::new(Rc::clone(store));
    AssetLoader::new(Rc::new(Rc::clone(server)), Some(store), Arc::new(Words))
}

/// Runs `test` in a window whose work is done as the test turns the loop, with a server to ask.
fn in_window(test: impl FnOnce(Rc<Server>)) {
    let window = Surface::new();
    hold_tasks(window.handle());
    window.with_entered(|| {
        open_surface_cache(Leaves::Nothing);
        test(Rc::default());
    });
}

/// [`in_window`], with the connection left as it was.
fn held(test: impl FnOnce(Rc<Server>)) {
    in_window(test);
    set_connection(Connection::Unknown);
}

/// Turns the loop until nothing is left to do but wait.
fn turn() {
    let window = current_surface().expect("the test runs in a window");
    loop {
        let ran = run_held_tasks(window);
        drain_tasks();
        if !ran {
            return;
        }
    }
}

fn pass(time: Duration) {
    reactive_core::advance_clock(time);
    reactive_core::fire_timers();
    turn();
}

/// What a component shows of an asset, until it goes.
struct Shown {
    text: Rc<RefCell<String>>,
    draws: Rc<Cell<usize>>,
    owner: OwnerId,
}

fn show(loader: &Rc<Loader>, id: &'static str) -> Shown {
    let (text, draws) = (
        Rc::<RefCell<String>>::default(),
        Rc::<Cell<usize>>::default(),
    );
    let component = owner_scope();
    let (loader, drawn, count) = (Rc::clone(loader), Rc::clone(&text), Rc::clone(&draws));
    effect(move || {
        count.set(count.get() + 1);
        *drawn.borrow_mut() = match loader.get(id) {
            RemoteState::Idle => "idle".to_owned(),
            RemoteState::Loading => "loading".to_owned(),
            RemoteState::Ready(text) => text.to_string(),
            RemoteState::Failed(error) => format!("failed: {error}"),
        };
    });
    let owner = component.id();
    drop(component);
    turn();
    Shown { text, draws, owner }
}

impl Shown {
    fn text(&self) -> String {
        self.text.borrow().clone()
    }

    fn unmount(self) {
        dispose_owner(self.owner);
    }
}

#[test]
fn an_asset_is_loading_until_it_arrives_and_then_shown() {
    held(|server| {
        let logo = show(&Rc::new(loader(&server)), "logo");
        assert_eq!(logo.text(), "loading");
        server.sends("logo", "a logo");
        assert_eq!(logo.text(), "a logo");
        assert_eq!(logo.draws.get(), 2);
    });
}

#[test]
fn an_id_is_asked_for_once_however_many_read_it() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        let shown = [show(&loader, "logo"), show(&loader, "logo")];
        assert_eq!(server.asked(), ["logo"]);
        server.sends("logo", "a logo");
        assert_eq!(shown.map(|shown| shown.text()), ["a logo", "a logo"]);
        show(&loader, "logo").unmount();
        assert_eq!(server.asked(), [""; 0]);
    });
}

#[test]
fn what_is_shown_in_place_of_an_asset_goes_as_it_arrives() {
    held(|server| {
        let loader = loader(&server);
        let words = || loader.get_or("logo", || Arc::from("no logo yet"));
        assert_eq!(&*words(), "no logo yet");
        turn();
        server.sends("logo", "a logo");
        assert_eq!(&*words(), "a logo");
    });
}

#[test]
fn ids_wait_for_their_turn_in_the_order_they_were_asked_for() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        let _shown = ["a", "b", "c"].map(|id| show(&loader, id));
        assert_eq!(server.open(), ["a"]);
        server.sends("a", "A");
        assert_eq!(server.open(), ["b"]);
        server.fails("b");
        assert_eq!(server.open(), ["c"], "one that rests holds nobody back");
    });
}

#[test]
fn as_many_are_asked_for_at_once_as_the_loader_is_told() {
    held(|server| {
        let loader = Rc::new(loader(&server).with_max_in_flight(2));
        let _shown = ["a", "b", "c"].map(|id| show(&loader, id));
        assert_eq!(server.open(), ["a", "b"]);
        server.sends("b", "B");
        assert_eq!(server.open(), ["a", "c"]);
    });
}

#[test]
fn an_id_nobody_shows_any_more_is_not_asked_for_when_its_turn_comes() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        let _first = show(&loader, "first");
        let scrolled_by = show(&loader, "scrolled by");
        let last = show(&loader, "last");
        scrolled_by.unmount();
        server.sends("first", "1");
        server.sends("last", "3");
        assert_eq!(server.asked(), ["first", "last"]);
        assert_eq!(last.text(), "3");
    });
}

#[test]
fn an_id_read_ahead_of_being_shown_is_asked_for_in_its_turn() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        for id in ["first", "second"] {
            loader.get(id);
        }
        turn();
        server.sends("first", "1");
        server.sends("second", "2");
        assert_eq!(show(&loader, "second").text(), "2");
        assert_eq!(server.asked(), ["first", "second"]);
    });
}

#[test]
fn an_asset_does_not_go_with_the_component_that_asked_for_it() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        let first = show(&loader, "logo");
        first.unmount();
        server.sends("logo", "a logo");
        assert_eq!(show(&loader, "logo").text(), "a logo");
        assert_eq!(server.asked(), ["logo"]);
    });
}

#[test]
fn what_may_answer_later_is_asked_again_after_a_rest_that_doubles_up_to_the_longest() {
    held(|server| {
        let seconds = Duration::from_secs;
        let loader = loader(&server).with_retry_backoff(seconds(1), seconds(5));
        let logo = show(&Rc::new(loader), "logo");
        for rest in [1, 2, 4, 5, 5] {
            server.asked();
            server.fails("logo");
            pass(seconds(rest) - Duration::from_millis(1));
            assert_eq!(server.asked(), [""; 0], "before {rest} s");
            pass(Duration::from_millis(1));
            assert_eq!(server.asked(), ["logo"], "after {rest} s");
        }
        assert_eq!(logo.text(), "loading");
        server.sends("logo", "a logo");
        assert_eq!(logo.text(), "a logo");
    });
}

#[test]
fn a_source_that_says_when_to_come_back_is_asked_then() {
    held(|server| {
        let _logo = show(&Rc::new(loader(&server)), "logo");
        server.answer("logo", Err(AssetError::transient_for("busy", MINUTE)));
        pass(MINUTE - Duration::from_secs(1));
        assert_eq!(server.asked(), ["logo"]);
        pass(Duration::from_secs(1));
        assert_eq!(server.asked(), ["logo"]);
    });
}

#[test]
fn one_that_runs_out_of_tries_has_failed_until_there_is_a_reason_to_ask_again() {
    held(|server| {
        let loader = Rc::new(loader(&server).with_retries(1));
        let logo = show(&loader, "logo");
        server.fails("logo");
        pass(RETRY_REST);
        server.fails("logo");
        assert_eq!(logo.text(), "failed: busy");
        server.asked();

        pass(MINUTE);
        assert_eq!(show(&loader, "logo").text(), "failed: busy");
        assert_eq!(server.asked(), [""; 0]);

        loader.invalidate("logo");
        turn();
        server.sends("logo", "a logo");
        assert_eq!(logo.text(), "a logo");
    });
}

#[test]
fn a_failure_that_would_answer_the_same_is_final_until_it_is_invalidated() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        let logo = show(&loader, "logo");
        server.answer("logo", Err(AssetError::permanent("not here")));
        assert_eq!(logo.text(), "failed: not here");
        pass(MINUTE);
        assert_eq!(show(&loader, "logo").text(), "failed: not here");
        assert_eq!(server.asked(), ["logo"]);

        loader.invalidate("logo");
        turn();
        server.sends("logo", "a logo");
        assert_eq!(logo.text(), "a logo");
    });
}

#[test]
fn one_that_failed_is_not_asked_again_once_nobody_shows_it_until_it_is_read() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        let logo = show(&loader, "logo");
        server.fails("logo");
        logo.unmount();
        pass(MINUTE);
        assert_eq!(server.asked(), ["logo"]);

        let logo = show(&loader, "logo");
        server.sends("logo", "a logo");
        assert_eq!(logo.text(), "a logo");
    });
}

#[test]
fn bytes_nothing_can_be_made_of_have_failed_for_good_and_are_not_kept() {
    held(|server| {
        let store = Rc::new(MemoryCache::default());
        let loader = Rc::new(keeping(&server, &store));
        for (id, bytes) in [("noise", &[0xff, 0xfe][..]), ("trap", b"a bug")] {
            let shown = show(&loader, id);
            server.answer(id, Ok(bytes.to_vec()));
            assert!(shown.text().starts_with("failed"), "{}", shown.text());
            pass(MINUTE);
        }
        assert_eq!(server.asked(), ["noise", "trap"]);
        assert_eq!(store.stat().entries, 0);
    });
}

#[test]
fn what_is_in_the_store_is_not_asked_for_even_with_no_network() {
    held(|server| {
        let store = Rc::new(MemoryCache::default());
        let first = Rc::new(keeping(&server, &store));
        show(&first, "logo");
        server.sends("logo", "a logo");
        drop(first);
        server.asked();

        set_connection(Connection::Offline);
        assert_eq!(
            show(&Rc::new(keeping(&server, &store)), "logo").text(),
            "a logo"
        );
        assert_eq!(server.asked(), [""; 0]);
    });
}

#[test]
fn with_no_network_only_a_transport_that_needs_none_is_asked() {
    held(|server| {
        set_connection(Connection::Offline);
        let logo = show(&Rc::new(loader(&server)), "logo");
        assert_eq!(server.asked(), [""; 0]);
        assert_eq!(logo.text(), "loading");
        set_connection(Connection::Online);
        turn();
        assert_eq!(server.asked(), ["logo"]);

        set_connection(Connection::Offline);
        let folder = Rc::new(Server {
            is_local: true,
            ..Server::default()
        });
        let _icon = show(&Rc::new(loader(&folder)), "icon");
        assert_eq!(folder.asked(), ["icon"]);
    });
}

#[test]
fn an_asset_that_changed_is_asked_for_again_past_the_store_and_shown_meanwhile() {
    held(|server| {
        let store = Rc::new(MemoryCache::default());
        let loader = Rc::new(keeping(&server, &store));
        let logo = show(&loader, "logo");
        server.sends("logo", "the old one");

        loader.invalidate("logo");
        turn();
        assert_eq!(logo.text(), "the old one");
        server.sends("logo", "the new one");
        assert_eq!(logo.text(), "the new one");

        server.asked();
        let next_run = Rc::new(keeping(&server, &store));
        assert_eq!(show(&next_run, "logo").text(), "the new one");
        assert_eq!(server.asked(), [""; 0]);
    });
}

#[test]
fn an_asset_that_changed_twice_is_not_read_from_the_store_until_both_removals_are_done() {
    /// A store of one thing that removes nothing until the test says, and not what was written since it was asked to.
    #[derive(Default)]
    struct Slow {
        held: Rc<MemoryCache>,
        writes: Rc<Cell<usize>>,
        removing: Rc<RefCell<Vec<AnswerSender<()>>>>,
    }

    impl ByteStore for Slow {
        fn read(&self, key: &StoreKey) -> LocalFuture<Option<Vec<u8>>> {
            self.held.read(key)
        }

        fn write(&self, key: &StoreKey, bytes: Vec<u8>) -> LocalFuture<()> {
            self.writes.set(self.writes.get() + 1);
            self.held.write(key, bytes)
        }

        fn remove(&self, key: &StoreKey) -> LocalFuture<()> {
            let (done, told) = answer();
            self.removing.borrow_mut().push(done);
            let (held, key) = (Rc::clone(&self.held), key.clone());
            let (writes, before) = (Rc::clone(&self.writes), self.writes.get());
            Box::pin(async move {
                told.await.expect("the test says when");
                if writes.get() == before {
                    held.remove(&key).await;
                }
            })
        }

        fn keys(&self, kind: &str) -> LocalFuture<Vec<StoreKey>> {
            self.held.keys(kind)
        }
    }

    held(|server| {
        let store = Slow::default();
        let removing = Rc::clone(&store.removing);
        let loader = Rc::new(AssetLoader::new(
            Rc::new(Rc::clone(&server)),
            Some(Rc::new(store)),
            Arc::new(Words),
        ));
        loader.invalidate("logo");
        let logo = show(&loader, "logo");
        server.sends("logo", "before the second change");
        logo.unmount();
        loader.invalidate("logo");
        server.asked();

        let first = removing.borrow_mut().remove(0);
        first.send(());
        turn();
        let _logo = show(&loader, "logo");
        assert_eq!(server.asked(), ["logo"]);
    });
}

#[test]
fn an_asset_that_changed_and_nobody_shows_is_asked_for_when_it_is_read() {
    held(|server| {
        let store = Rc::new(MemoryCache::default());
        let loader = Rc::new(keeping(&server, &store));
        let logo = show(&loader, "logo");
        server.sends("logo", "the old one");
        logo.unmount();
        server.asked();

        loader.invalidate("logo");
        turn();
        assert_eq!(server.asked(), [""; 0]);
        let logo = show(&loader, "logo");
        server.sends("logo", "the new one");
        assert_eq!(logo.text(), "the new one");
    });
}

#[test]
fn what_nobody_shows_is_let_go_of_after_a_while_and_what_is_shown_is_not() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        let logo = show(&loader, "logo");
        server.sends("logo", "a logo");
        let icon = show(&loader, "icon");
        server.sends("icon", "an icon");
        icon.unmount();
        server.asked();

        for _ in 0..15 {
            pass(MINUTE);
        }
        assert_eq!(logo.text(), "a logo");
        assert_eq!(show(&loader, "logo").text(), "a logo");
        assert_eq!(show(&loader, "icon").text(), "loading");
        assert_eq!(server.asked(), ["icon"]);
    });
}

#[test]
fn a_surface_with_a_cache_of_its_own_has_assets_of_its_own() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        let _here = show(&loader, "logo");
        let preview = Surface::new();
        hold_tasks(preview.handle());
        preview.with_entered(|| {
            open_surface_cache(Leaves::Nothing);
            show(&loader, "logo");
        });
        assert_eq!(server.asked(), ["logo", "logo"]);
        assert_eq!(server.open().len(), 2);
        drop(preview);
        assert_eq!(server.open().len(), 1, "its request goes with it");
    });
}

#[test]
fn closing_a_window_leaves_what_the_others_share() {
    let server = Rc::<Server>::default();
    let loader = Rc::new(loader(&server));
    let window = Surface::new();
    window.with_entered(|| loader.get("logo"));
    drain_tasks();
    drop(window);
    drain_tasks();
    assert_eq!(server.open(), ["logo"]);
    loader.get("logo");
    drain_tasks();
    assert_eq!(server.asked(), ["logo"]);
}

#[test]
fn a_dropped_loader_leaves_nothing_behind() {
    held(|server| {
        let asks_and_goes = || {
            let loader = Rc::new(loader(&server));
            loader.get("arrived");
            turn();
            server.sends("arrived", "here");
            loader.get("resting");
            turn();
            server.fails("resting");
            loader.get("under way");
            loader.get("in line");
            turn();
            drop(loader);
            turn();
            live_signal_count()
        };
        let after_one = asks_and_goes();
        assert_eq!(asks_and_goes(), after_one);
        assert_eq!(server.open(), [""; 0]);
        assert_eq!(next_timer_due(), None);
        assert!(running_tasks().is_empty());
    });
}

#[test]
fn a_request_is_named_for_what_it_decodes_and_says_where_its_loader_was_made() {
    held(|server| {
        let made = line!() + 1;
        let loader = AssetLoader::new(Rc::new(server), None, Arc::new(Words));
        loader.get("greeting");
        let running = running_tasks();
        assert_eq!(running.len(), 1);
        assert_eq!(running[0].origin.name, Some("words"));
        assert_eq!(running[0].origin.at.file(), file!());
        assert_eq!(running[0].origin.at.line(), made);
    });
}

#[test]
fn a_request_canceled_by_its_id_gives_its_place_to_the_next() {
    held(|server| {
        let loader = Rc::new(loader(&server));
        let _logo = show(&loader, "logo");
        let _icon = show(&loader, "icon");
        cancel_task(running_tasks()[0].id);
        turn();
        assert_eq!(server.open(), ["icon"]);
        let logo = show(&loader, "logo");
        server.sends("icon", "an icon");
        server.sends("logo", "a logo");
        assert_eq!(logo.text(), "a logo");
    });
}

#[test]
fn a_reset_asks_for_none_of_those_in_line() {
    // Not in `held`: a reset frees the connection it would put back.
    in_window(|server| {
        let loader = Rc::new(loader(&server));
        for icon in 0..20 {
            loader.get(&format!("icon-{icon}"));
        }
        turn();
        reactive_core::reset_runtime();
        drop(loader);
        assert_eq!(server.asked(), ["icon-0"]);
        assert_eq!(server.open(), [""; 0]);
    });
}
