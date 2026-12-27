//! Integration test for a client built on a runtime of its own, awaited on the UI thread the two ways `docs/background-work.md` gives, against a server on this machine that says when its connection closes.
#![cfg(not(target_arch = "wasm32"))]

use std::future::Future;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use telar::backend::{drain_tasks, set_task_waker};
use telar::{RwSignal, dispose_owner, owner_scope, signal, spawn_future};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::task::JoinSet;

static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);

fn runtime() -> MutexGuard<'static, Option<Runtime>> {
    RUNTIME.lock().unwrap_or_else(PoisonError::into_inner)
}

fn start_runtime() {
    let started = telar::threads::spawn("runtime", || {
        let mut runtime = Builder::new_multi_thread();
        runtime.worker_threads(1).enable_all().build()
    });
    *runtime() = Some(started.unwrap().join().unwrap().unwrap());
    telar::on_unload(stop_runtime);
}

fn stop_runtime() {
    let running = runtime().take();
    drop(running);
}

fn handle() -> Handle {
    let runtime = runtime();
    runtime.as_ref().expect("the runtime runs").handle().clone()
}

/// Runs `work` on the runtime's own threads and answers with what it does, aborting it when dropped.
async fn on_runtime<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> T {
    let mut running = JoinSet::new();
    running.spawn_on(work, &handle());
    let answered = running.join_next().await.expect("one task was started");
    answered.expect("the work neither panicked nor was aborted")
}

#[derive(Debug, PartialEq)]
enum Seen {
    Asked,
    Closed,
}

/// A server on a port of its own that answers `pong` to every `ping`, and says what it sees of its one connection, waking `turns` to look. Any other question it leaves unanswered.
fn server(turns: &Turns) -> (SocketAddr, Receiver<Seen>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let (tell, seen) = channel();
    let wake = turns.wake.clone();
    std::thread::spawn(move || {
        let (mut connection, _) = listener.accept().unwrap();
        let mut question = [0; 4];
        while connection.read_exact(&mut question).is_ok() {
            if &question == b"ping" {
                connection.write_all(b"pong").unwrap();
            }
            let _ = tell.send(Seen::Asked);
            let _ = wake.send(());
        }
        let _ = tell.send(Seen::Closed);
    });
    (address, seen)
}

async fn ask(server: SocketAddr, question: &'static [u8; 4]) -> String {
    let mut connection = TcpStream::connect(server).await.unwrap();
    connection.write_all(question).await.unwrap();
    let mut answer = [0; 4];
    connection.read_exact(&mut answer).await.unwrap();
    String::from_utf8(answer.to_vec()).unwrap()
}

/// The turns of a UI thread, one each time background work wakes it.
struct Turns {
    wake: Sender<()>,
    woken: Receiver<()>,
}

impl Turns {
    /// The runtime, its turns and the waker belong to the process, so one test has them at a time.
    fn alone() -> (Self, MutexGuard<'static, ()>) {
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        let alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let (wake, woken) = channel();
        let waker = Arc::new(Mutex::new(wake.clone()));
        set_task_waker(move || {
            let _ = waker.lock().unwrap().send(());
        });
        (Self { wake, woken }, alone)
    }

    fn until(&self, mut is_done: impl FnMut() -> bool) {
        drain_tasks();
        while !is_done() {
            self.woken.recv().unwrap();
            drain_tasks();
        }
    }
}

/// Starts `request` in a view, leaves the view once the server was asked, and answers with what the server saw then and what the view was told.
fn left_while_asking(
    turns: &Turns,
    seen: &Receiver<Seen>,
    request: impl Future<Output = String> + 'static,
) -> (Seen, Option<String>) {
    let told = signal(None);
    let view = owner_scope();
    let left = view.id();
    spawn_future(request, move |answer| told.set(Some(answer)));
    drop(view);
    turns.until(|| seen.try_recv().is_ok_and(|seen| seen == Seen::Asked));
    dispose_owner(left);
    (seen.recv().unwrap(), told.get())
}

fn answered(turns: &Turns, request: impl Future<Output = String> + 'static) -> String {
    let told: RwSignal<Option<String>> = signal(None);
    spawn_future(request, move |answer| told.set(Some(answer)));
    turns.until(|| told.get().is_some());
    told.get().unwrap()
}

#[test]
fn a_client_on_the_runtime_s_own_threads_answers_and_closes_its_connection_as_its_view_goes() {
    let (turns, _alone) = Turns::alone();
    start_runtime();

    let (address, _) = server(&turns);
    assert_eq!(answered(&turns, on_runtime(ask(address, b"ping"))), "pong");

    let (address, seen) = server(&turns);
    let slow = on_runtime(ask(address, b"slow"));
    assert_eq!(left_while_asking(&turns, &seen, slow), (Seen::Closed, None));
    stop_runtime();
}

#[test]
fn a_client_polled_inside_the_runtime_s_context_answers_and_closes_its_connection_as_its_view_goes()
{
    let (turns, _alone) = Turns::alone();
    start_runtime();
    let runtime = handle();
    let context = runtime.enter();

    let (address, _) = server(&turns);
    assert_eq!(answered(&turns, ask(address, b"ping")), "pong");

    let (address, seen) = server(&turns);
    let slow = ask(address, b"slow");
    assert_eq!(left_while_asking(&turns, &seen, slow), (Seen::Closed, None));
    stop_runtime();
    drop(context);
}

#[test]
fn a_library_about_to_be_unloaded_stops_the_runtime_it_started_and_what_runs_there() {
    let (turns, _alone) = Turns::alone();
    reactive_local::thread_exit::leave_to_host();
    start_runtime();
    let (address, seen) = server(&turns);
    spawn_future(on_runtime(ask(address, b"slow")), |_| {});
    turns.until(|| seen.try_recv().is_ok_and(|seen| seen == Seen::Asked));

    reactive_local::thread_exit::release_guest();

    assert_eq!(seen.recv(), Ok(Seen::Closed));
    assert!(runtime().is_none());
}
