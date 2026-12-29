//! What the tests ask instead of a network: a server on the thread that answers when it is told to, and what an application does around a cache, a turn at a time.

use std::future::Future;
use std::num::NonZeroU64;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use lifecycle_core::{AppAttention, Connection, set_app_attention, set_connection};
use reactive_core::{
    AnswerSender, OwnerGuard, OwnerId, SurfaceHandle, advance_clock, answer, dispose_owner,
    drain_tasks, fire_timers, hold_tasks, owner_scope, release_tasks, run_held_tasks,
    with_current_surface,
};

use crate::{Failure, Fetch, Policy, Retry, remote_cache};

pub(crate) const FRESH: Duration = Duration::from_secs(60);
pub(crate) const POLLED: Duration = Duration::from_secs(10);
pub(crate) const KEPT: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ApiError {
    Busy,
    BusyFor(Duration),
    Missing,
}

impl Failure for ApiError {
    fn retry(&self) -> Retry {
        match self {
            Self::Busy => Retry::Backoff,
            Self::BusyFor(time) => Retry::After(*time),
            Self::Missing => Retry::Never,
        }
    }
}

pub(crate) type Rows = Vec<&'static str>;
type Reply = Result<Rows, ApiError>;

struct Asked {
    path: String,
    reply: AnswerSender<Reply>,
}

#[derive(Default)]
struct Server {
    /// Every path asked for since the test last looked.
    asked: Vec<String>,
    open: Vec<Asked>,
    aborted: Vec<String>,
}

reactive_core::dropless_thread_local! {
    static SERVER: released Server = Server::default();
}

fn with_server<R>(run: impl FnOnce(&mut Server) -> R) -> R {
    SERVER.with(|server| run(&mut server.borrow_mut()))
}

/// A request as the server sees it: one dropped before it was answered was aborted.
struct Open(Option<String>);

impl Drop for Open {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            with_server(|server| {
                server.open.retain(|asked| asked.path != path);
                server.aborted.push(path);
            });
        }
    }
}

pub(crate) async fn ask(path: String) -> Reply {
    let (reply, replied) = answer();
    with_server(|server| {
        server.asked.push(path.clone());
        server.open.push(Asked {
            path: path.clone(),
            reply,
        });
    });
    let mut open = Open(Some(path));
    let replied = replied.await.expect("the server answers what it was asked");
    open.0 = None;
    replied
}

/// Every path asked for since the last call.
pub(crate) fn asked() -> Vec<String> {
    with_server(|server| std::mem::take(&mut server.asked))
}

/// Every path given up on before it was answered, since the last call.
pub(crate) fn aborted() -> Vec<String> {
    with_server(|server| std::mem::take(&mut server.aborted))
}

/// Whether there is a request open for `path`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn is_open(path: &str) -> bool {
    with_server(|server| server.open.iter().any(|asked| asked.path == path))
}

/// Answers the request open for `path`, which arrives by the next turn.
pub(crate) fn reply(path: &str, with: Reply) {
    let asked = with_server(|server| {
        let at = server.open.iter().position(|asked| asked.path == path);
        at.map(|at| server.open.remove(at))
    });
    asked.expect("a request is open").reply.send(with);
    turn();
}

/// One turn of the loop.
pub(crate) fn turn() {
    fire_timers();
    drain_tasks();
}

/// Lets `time` pass at once, and a turn after it.
pub(crate) fn pass(time: Duration) {
    advance_clock(time);
    turn();
}

/// What `future` answers, with whatever it hands a worker done on this thread, so nothing is waited for.
pub(crate) fn finish<T>(future: impl Future<Output = T>) -> T {
    let window = SurfaceHandle::from_raw(NonZeroU64::new(1 << 42).expect("it is not zero"));
    hold_tasks(window);
    let mut future = pin!(future);
    let answered = with_current_surface(Some(window), || {
        loop {
            if let Poll::Ready(value) = future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                return value;
            }
            assert!(
                run_held_tasks(window),
                "it waits for something that never comes"
            );
        }
    });
    release_tasks(window);
    answered
}

/// What a component made, until it goes.
pub(crate) struct Mounted<T>(pub(crate) T, pub(crate) OwnerId);

impl<T> Mounted<T> {
    pub(crate) fn unmount(self) {
        dispose_owner(self.1);
    }
}

pub(crate) fn mount<T>(build: impl FnOnce() -> T) -> Mounted<T> {
    let scope = owner_scope();
    let owner = scope.id();
    Mounted(build(), owner)
}

/// An application with somebody at it and nothing held yet. What it did to the thread is undone as it drops, since in a browser every test shares one.
pub(crate) struct Running(Option<OwnerGuard>);

pub(crate) fn run() -> Running {
    asked();
    aborted();
    Running(Some(owner_scope()))
}

impl Drop for Running {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let scope = self.0.take().expect("a run ends once");
        let owner = scope.id();
        drop(scope);
        dispose_owner(owner);
        set_app_attention(AppAttention::Focused);
        set_connection(Connection::Unknown);
        remote_cache().clear();
        turn();
    }
}

/// Defines a key asked for under its own name and number, with a policy.
macro_rules! resource {
    ($name:ident, $path:literal, $policy:expr) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub(crate) struct $name(pub(crate) u32);

        impl Fetch for $name {
            type Data = Rows;
            type Error = ApiError;

            async fn fetch(self) -> Result<Rows, ApiError> {
                ask(format!(concat!($path, "/{}"), self.0)).await
            }

            fn policy() -> Policy<Self> {
                $policy
            }
        }
    };
}

resource!(Todos, "todos", Policy::new().fresh_for(FRESH));
resource!(
    Prices,
    "prices",
    Policy::new().fresh_for(FRESH).every(POLLED)
);
resource!(Catalog, "catalog", Policy::new().fresh_until_invalidated());
resource!(
    Notes,
    "notes",
    Policy::new().fresh_for(FRESH).answers_offline()
);
resource!(Once, "once", Policy::new().retries(0));
