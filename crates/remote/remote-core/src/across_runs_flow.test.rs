//! What one run of an application leaves for the next, over the files and the locks of the system, or those of a real browser. A binary of its own, since where the files of an application go is said once for a process.

use std::cell::Cell;
use std::convert::Infallible;
use std::rc::Rc;
use std::time::Duration;

use lifecycle_core::{AppAttention, Connection, set_app_attention, set_connection};
use reactive_core::{OwnerId, dispose_owner, drain_tasks, fire_timers, owner_scope};
use serde::{Deserialize, Serialize};
use telar_remote_core::engine::{Home, Leaves};
use telar_remote_core::{
    Changed, Fetch, Keep, Mutate, MutationPolicy, Outbox, Policy, RemoteState, RunId, mutation,
    open_surface_cache, remote, remote_cache,
};

#[cfg(target_arch = "wasm32")]
wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// How many turns something is waited for, a few milliseconds each.
const PATIENCE: usize = 1_000;
/// How many are let pass for something that is not to happen.
const A_WHILE: usize = 60;

thread_local! {
    static ASKED: Cell<usize> = const { Cell::new(0) };
    static SENT: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Todos(u32);

impl Fetch for Todos {
    type Data = Vec<String>;
    type Error = Infallible;

    async fn fetch(self) -> Result<Vec<String>, Infallible> {
        ASKED.set(ASKED.get() + 1);
        Ok(vec!["Milk".to_owned()])
    }

    fn policy() -> Policy<Self> {
        Policy::new().keep(Keep::named("todos", 1).across_runs(DAY))
    }
}

/// Never answered, so the application ends with it on its way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Add(String);

impl Mutate for Add {
    type Output = ();
    type Error = Infallible;

    async fn send(self, _: RunId) -> Result<(), Infallible> {
        SENT.set(SENT.get() + 1);
        std::future::pending().await
    }

    fn changes(&self, _: Result<&(), &Infallible>, _: &mut Changed) {}

    fn policy() -> MutationPolicy<Self> {
        MutationPolicy::new().outbox(Outbox::named("add", 1))
    }
}

/// One turn of the application, and a while for what it asked the system to be done.
async fn turn() {
    fire_timers();
    drain_tasks();
    pause().await;
}

#[cfg(not(target_arch = "wasm32"))]
async fn pause() {
    std::thread::sleep(Duration::from_millis(3));
}

#[cfg(target_arch = "wasm32")]
async fn pause() {
    let passed = js_sys::Promise::new(&mut |passed, _| {
        let window = web_sys::window().expect("there is a page");
        window
            .set_timeout_with_callback_and_timeout_and_arguments_0(&passed, 3)
            .expect("a page has timers");
    });
    let _ = wasm_bindgen_futures::JsFuture::from(passed).await;
}

async fn until(what: &str, has_happened: impl Fn() -> bool) {
    for _ in 0..PATIENCE {
        if has_happened() {
            return;
        }
        turn().await;
    }
    panic!("{what} never happened");
}

async fn a_while() {
    for _ in 0..A_WHILE {
        turn().await;
    }
}

/// A process of the application, with what its components made.
struct Process {
    cache: Home,
    components: Vec<OwnerId>,
}

impl Process {
    /// Starts one. The one before goes on unless it was ended.
    fn start() -> Self {
        install_paths();
        open_surface_cache(Leaves::InFiles);
        Self {
            cache: Home::in_force(),
            components: Vec::new(),
        }
    }

    fn mount<T>(&mut self, component: impl FnOnce() -> T) -> T {
        let scope = owner_scope();
        self.components.push(scope.id());
        component()
    }

    fn unmount(&mut self) {
        for component in self.components.drain(..) {
            dispose_owner(component);
        }
    }

    fn end(mut self) {
        self.unmount();
        self.cache.end();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn install_paths() {
    use std::path::PathBuf;
    use std::sync::{Arc, LazyLock};

    static ROOT: LazyLock<tempfile::TempDir> =
        LazyLock::new(|| tempfile::tempdir().expect("a directory for the tests"));

    struct Dirs;

    impl services_core::AppPathsProvider for Dirs {
        fn config_dir(&self) -> Option<PathBuf> {
            None
        }

        fn data_dir(&self) -> Option<PathBuf> {
            Some(ROOT.path().join("data"))
        }

        fn cache_dir(&self) -> Option<PathBuf> {
            Some(ROOT.path().join("cache"))
        }

        fn reaches_system(&self) -> bool {
            false
        }
    }

    services_core::app_paths::install("across-runs", None, Arc::new(Dirs));
}

#[cfg(target_arch = "wasm32")]
fn install_paths() {
    services_core::app_paths::install(
        "across-runs",
        None,
        std::sync::Arc::new(services_core::NoPaths),
    );
}

async fn the_next_run_finds_what_was_kept_until_somebody_signs_out() {
    let mut first = Process::start();
    let todos = first.mount(|| remote(|| Todos(1)));
    until("the first answer", || todos.get().is_ready()).await;
    assert_eq!(ASKED.replace(0), 1);
    a_while().await;
    first.end();

    let mut second = Process::start();
    let todos = second.mount(|| remote(|| Todos(1)));
    until("what was left", || todos.get().is_ready()).await;
    a_while().await;
    assert_eq!(ASKED.get(), 0, "nobody was asked for what is fresh");
    second.unmount();
    remote_cache().clear();
    a_while().await;
    second.end();

    let mut third = Process::start();
    ASKED.set(0);
    let todos = third.mount(|| remote(|| Todos(1)));
    until("another answer", || {
        matches!(todos.get(), RemoteState::Ready(_))
    })
    .await;
    assert_eq!(ASKED.get(), 1, "nothing of it was left");
    third.end();
}

async fn a_write_is_sent_by_one_process_at_a_time_until_it_is_answered() {
    set_connection(Connection::Online);
    let mut first = Process::start();
    let add = first.mount(mutation::<Add>);
    add.run(Add("Milk".to_owned()));
    until("the write", || SENT.get() == 1).await;

    let second = Process::start();
    remote_cache().resume::<Add>();
    a_while().await;
    assert_eq!(SENT.get(), 1, "the first is there to send it");

    first.end();
    set_app_attention(AppAttention::Hidden);
    turn().await;
    set_app_attention(AppAttention::Focused);
    until("the write taken over", || SENT.get() == 2).await;
    second.end();

    let third = Process::start();
    let answered = Rc::new(Cell::new(false));
    let answers = Rc::clone(&answered);
    remote_cache().answer_mutation_with(move |add: Add, _| {
        answers.set(add == Add("Milk".to_owned()));
        async { Ok(()) }
    });
    remote_cache().resume::<Add>();
    until("the answer", || answered.get()).await;
    a_while().await;
    third.end();

    let fourth = Process::start();
    SENT.set(0);
    remote_cache().resume::<Add>();
    a_while().await;
    assert_eq!(SENT.get(), 0, "it was answered");
    fourth.end();
}

macro_rules! flows {
    ($($name:ident),* $(,)?) => {
        #[cfg(not(target_arch = "wasm32"))]
        mod on_disk {
            use std::future::Future;
            use std::pin::pin;
            use std::task::{Context, Waker};

            /// Polls `flow` to its end: what it waits for passes as it is asked.
            fn finish(flow: impl Future<Output = ()>) {
                let mut flow = pin!(flow);
                let mut context = Context::from_waker(Waker::noop());
                while flow.as_mut().poll(&mut context).is_pending() {}
            }

            $(#[test] fn $name() { finish(super::$name()) })*
        }

        #[cfg(target_arch = "wasm32")]
        mod in_a_browser {
            use wasm_bindgen_test::wasm_bindgen_test;

            $(#[wasm_bindgen_test] async fn $name() { super::$name().await })*
        }
    };
}

flows! {
    a_write_is_sent_by_one_process_at_a_time_until_it_is_answered,
    the_next_run_finds_what_was_kept_until_somebody_signs_out,
}
