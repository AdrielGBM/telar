use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use web_time::Instant;

use super::*;
use crate::Surface;
use reactive_core::{
    OwnerGuard, current_surface, drain_tasks, effect, hold_tasks, live_signal_count, owner_scope,
    run_held_tasks,
};

/// Never actually resolves: `load` records the call and parks the `reply` until the test releases it, so a test can tell "the transport was asked" apart from "the transport already answered".
#[derive(Default)]
struct GatedTransport {
    calls: Mutex<Vec<AssetKey>>,
    pending: Mutex<Vec<(AssetKey, Reply)>>,
}

impl AssetTransport for GatedTransport {
    fn load(&self, key: &AssetKey, reply: Reply) {
        self.calls.lock().unwrap().push(key.clone());
        self.pending.lock().unwrap().push((key.clone(), reply));
    }
}

impl GatedTransport {
    fn call_count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }

    fn resolve_all_ok(&self, bytes: &[u8]) {
        let pending = std::mem::take(&mut *self.pending.lock().unwrap());
        for (_, reply) in pending {
            reply(Ok(bytes.to_vec()));
        }
    }
}

/// Answers each request at once with the next answer it was given, so with the work [held] nothing waits on a thread.
#[derive(Default)]
struct Scripted {
    asked: Mutex<Vec<String>>,
    answers: Mutex<VecDeque<Result<&'static str, AssetError>>>,
}

impl Scripted {
    fn answers(&self, answer: Result<&'static str, AssetError>) {
        self.answers.lock().unwrap().push_back(answer);
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl AssetTransport for Scripted {
    fn load(&self, key: &AssetKey, reply: Reply) {
        self.asked.lock().unwrap().push(key.id.clone());
        let answer = self.answers.lock().unwrap().pop_front();
        reply(
            answer
                .expect("the test scripts every answer")
                .map(|text| text.as_bytes().to_vec()),
        );
    }
}

fn echoing(transport: &Arc<Scripted>) -> AssetLoader<Arc<str>> {
    AssetLoader::new(
        Arc::clone(transport) as Arc<dyn AssetTransport>,
        None,
        Arc::new(EchoDecoder),
    )
}

/// Runs `test` in a window whose background work waits for [`run_work`].
fn held(test: impl FnOnce()) {
    let window = Surface::new();
    hold_tasks(window.handle());
    window.with_entered(test);
}

fn run_work() {
    run_held_tasks(current_surface().expect("the test runs in a held window"));
    drain_tasks();
}

fn dispose(scope: OwnerGuard) {
    let id = scope.id();
    drop(scope);
    dispose_owner(id);
}

fn pass(by: Duration) {
    reactive_core::advance_clock(by);
    reactive_core::fire_timers();
}

struct PanicTransport;
impl AssetTransport for PanicTransport {
    fn load(&self, _key: &AssetKey, _reply: Reply) {
        panic!("the cache should have answered before the transport was ever asked");
    }
}

#[derive(Default)]
struct SpyCache {
    stored: Mutex<HashMap<AssetKey, Vec<u8>>>,
    puts: Mutex<Vec<AssetKey>>,
}

impl AssetCache for SpyCache {
    fn get(&self, key: &AssetKey) -> Option<Vec<u8>> {
        self.stored.lock().unwrap().get(key).cloned()
    }
    fn put(&self, key: &AssetKey, bytes: &[u8]) {
        self.puts.lock().unwrap().push(key.clone());
        self.stored
            .lock()
            .unwrap()
            .insert(key.clone(), bytes.to_vec());
    }
}

struct EchoDecoder;
impl AssetDecoder for EchoDecoder {
    fn kind(&self) -> &'static str {
        "echo"
    }
    type Output = Arc<str>;
    fn decode(&self, bytes: &[u8]) -> Result<Self::Output, AssetError> {
        std::str::from_utf8(bytes)
            .map(Arc::from)
            .map_err(|e| AssetError::permanent(e.to_string()))
    }
}

fn wait_until(mut done: impl FnMut() -> bool, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while !done() {
        assert!(Instant::now() < deadline, "condition never became true");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Drains delivered task values, standing in for the runner's per-frame `drain_tasks`, until `read` leaves `Loading` or the timeout gives up.
fn settle<V: Clone + Send + 'static>(read: &ReadSignal<AssetState<V>>, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        drain_tasks();
        if !matches!(read.get(), AssetState::Loading) || Instant::now() > deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_first_read_returns_loading_without_blocking() {
    let loader: AssetLoader<Arc<str>> = AssetLoader::new(
        Arc::new(GatedTransport::default()),
        None,
        Arc::new(EchoDecoder),
    );

    assert!(
        matches!(loader.get("greeting").get(), AssetState::Loading),
        "a first read answers Loading rather than blocking"
    );
}

#[test]
fn repeated_reads_of_the_same_id_share_one_transport_call() {
    let transport = Arc::new(GatedTransport::default());
    let loader: AssetLoader<Arc<str>> = AssetLoader::new(
        Arc::clone(&transport) as Arc<dyn AssetTransport>,
        None,
        Arc::new(EchoDecoder),
    );

    let reads: Vec<_> = (0..5).map(|_| loader.get("hello")).collect();

    wait_until(|| transport.call_count() == 1, Duration::from_secs(5));
    transport.resolve_all_ok(b"hi");
    settle(&reads[0], Duration::from_secs(5));

    assert_eq!(transport.call_count(), 1);
    for (i, read) in reads.iter().enumerate() {
        assert!(
            matches!(read.get(), AssetState::Ready(_)),
            "one request served every reader of the key, so reader {i} must see it too"
        );
    }
}

#[test]
fn a_failed_decode_never_reaches_cache_put() {
    let transport = Arc::new(GatedTransport::default());
    let cache = Arc::new(SpyCache::default());
    let loader: AssetLoader<Arc<str>> = AssetLoader::new(
        Arc::clone(&transport) as Arc<dyn AssetTransport>,
        Some(Arc::clone(&cache) as Arc<dyn AssetCache>),
        Arc::new(EchoDecoder),
    );

    let read = loader.get("bad");
    wait_until(|| transport.call_count() == 1, Duration::from_secs(5));
    transport.resolve_all_ok(&[0xff, 0xfe]);
    settle(&read, Duration::from_secs(5));

    assert!(
        matches!(read.get(), AssetState::Failed(_)),
        "a body that does not decode leaves the read Failed"
    );
    assert!(
        cache.puts.lock().unwrap().is_empty(),
        "a decode failure must never reach AssetCache::put"
    );
}

#[test]
fn a_cache_hit_never_reaches_the_transport() {
    let cache = Arc::new(SpyCache::default());
    let key = AssetKey::new(EchoDecoder.kind(), "cached");
    cache
        .stored
        .lock()
        .unwrap()
        .insert(key, b"already here".to_vec());

    let loader: AssetLoader<Arc<str>> = AssetLoader::new(
        Arc::new(PanicTransport),
        Some(Arc::clone(&cache) as Arc<dyn AssetCache>),
        Arc::new(EchoDecoder),
    );

    let read = loader.get("cached");
    settle(&read, Duration::from_secs(5));

    assert!(
        matches!(read.get(), AssetState::Ready(_)),
        "a cache hit resolves without the transport"
    );
}

/// The in-flight limit governs the queue, not merely deduplication: two *distinct* ids must not both reach the transport at once when the default cap is 1.
#[test]
fn a_second_distinct_id_waits_for_the_first_to_finish() {
    let transport = Arc::new(GatedTransport::default());
    let loader: AssetLoader<Arc<str>> = AssetLoader::new(
        Arc::clone(&transport) as Arc<dyn AssetTransport>,
        None,
        Arc::new(EchoDecoder),
    );

    let a = loader.get("a");
    let _b = loader.get("b");

    wait_until(|| transport.call_count() >= 1, Duration::from_secs(5));
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(
        transport.call_count(),
        1,
        "a second id must wait its turn rather than starting alongside the first"
    );

    transport.resolve_all_ok(b"x");
    settle(&a, Duration::from_secs(5));
    wait_until(|| transport.call_count() == 2, Duration::from_secs(5));
}

struct DroppingTransport;

impl AssetTransport for DroppingTransport {
    fn load(&self, _key: &AssetKey, reply: Reply) {
        drop(reply);
    }
}

#[derive(Default)]
struct FlakyTransport {
    calls: Mutex<usize>,
    succeed_from: usize,
}

impl AssetTransport for FlakyTransport {
    fn load(&self, _key: &AssetKey, reply: Reply) {
        let mut calls = self.calls.lock().unwrap();
        *calls += 1;
        match *calls >= self.succeed_from {
            true => reply(Ok(b"fine".to_vec())),
            false => reply(Err(AssetError::transient("offline"))),
        }
    }
}

#[test]
fn the_transport_error_reaches_the_signal() {
    let transport = Arc::new(FlakyTransport {
        succeed_from: usize::MAX,
        ..Default::default()
    });
    let loader: AssetLoader<Arc<str>> = AssetLoader::new(transport, None, Arc::new(EchoDecoder));

    let read = loader.get("x");
    settle(&read, Duration::from_secs(5));

    match read.get() {
        AssetState::Failed(error) => assert_eq!(error, AssetError::transient("offline")),
        _ => panic!("expected Failed"),
    }
}

#[test]
fn a_dropped_reply_becomes_a_transient_failure() {
    let loader: AssetLoader<Arc<str>> =
        AssetLoader::new(Arc::new(DroppingTransport), None, Arc::new(EchoDecoder));

    let read = loader.get("x");
    settle(&read, Duration::from_secs(5));

    assert!(matches!(read.get(), AssetState::Failed(error) if error.is_transient()));
}

#[test]
fn a_transient_failure_is_requested_again_only_after_the_backoff() {
    const BACKOFF: Duration = Duration::from_millis(300);
    const STEP: Duration = Duration::from_millis(1);
    let transport = Arc::new(FlakyTransport {
        succeed_from: 2,
        ..Default::default()
    });
    let loader: AssetLoader<Arc<str>> = AssetLoader::new(
        Arc::clone(&transport) as Arc<dyn AssetTransport>,
        None,
        Arc::new(EchoDecoder),
    )
    .with_retry_backoff(BACKOFF, Duration::from_secs(5));

    let read = loader.get("x");
    settle(&read, Duration::from_secs(5));
    assert!(matches!(read.get(), AssetState::Failed(_)));

    reactive_core::advance_clock(BACKOFF - STEP);
    loader.get("x");
    assert!(
        matches!(read.get(), AssetState::Failed(_)),
        "too early to retry"
    );

    reactive_core::advance_clock(STEP);
    let again = loader.get("x");
    assert!(matches!(again.get(), AssetState::Loading));
    settle(&read, Duration::from_secs(5));

    assert_eq!(*transport.calls.lock().unwrap(), 2);
    assert!(matches!(read.get(), AssetState::Ready(_)));
}

#[test]
fn the_backoff_doubles_per_consecutive_failure_up_to_the_cap() {
    let backoff = Backoff {
        base: Duration::from_secs(1),
        max: Duration::from_secs(5),
    };
    let delays: Vec<_> = (1..=5).map(|n| backoff.delay(n).as_secs()).collect();
    assert_eq!(delays, [1, 2, 4, 5, 5]);
}

struct MissingTransport {
    calls: Mutex<usize>,
}

impl AssetTransport for MissingTransport {
    fn load(&self, _key: &AssetKey, reply: Reply) {
        *self.calls.lock().unwrap() += 1;
        reply(Err(AssetError::permanent("404")));
    }
}

#[test]
fn a_permanent_failure_is_never_requested_again() {
    let transport = Arc::new(MissingTransport {
        calls: Mutex::new(0),
    });
    let loader: AssetLoader<Arc<str>> = AssetLoader::new(
        Arc::clone(&transport) as Arc<dyn AssetTransport>,
        None,
        Arc::new(EchoDecoder),
    )
    .with_retry_backoff(Duration::from_millis(50), Duration::from_millis(50));

    let read = loader.get("x");
    settle(&read, Duration::from_secs(5));
    reactive_core::advance_clock(Duration::from_millis(50));

    let again = loader.get("x");
    drain_tasks();

    assert!(
        matches!(again.get(), AssetState::Failed(_)),
        "stays Failed, no flip to Loading"
    );
    assert_eq!(*transport.calls.lock().unwrap(), 1);
}

#[test]
fn a_decode_failure_is_permanent() {
    struct Garbage;
    impl AssetTransport for Garbage {
        fn load(&self, _key: &AssetKey, reply: Reply) {
            reply(Ok(vec![0xff, 0xfe]));
        }
    }
    let loader: AssetLoader<Arc<str>> =
        AssetLoader::new(Arc::new(Garbage), None, Arc::new(EchoDecoder));

    let read = loader.get("x");
    settle(&read, Duration::from_secs(5));

    match read.get() {
        AssetState::Failed(error) => assert!(!error.is_transient()),
        _ => panic!("expected Failed"),
    }
}

#[test]
fn an_asset_outlives_the_first_component_that_read_it() {
    held(|| {
        let transport = Arc::new(Scripted::default());
        let loader = echoing(&transport);
        transport.answers(Ok("mark"));
        let component = owner_scope();
        loader.get("logo");
        run_work();
        dispose(component);

        assert!(loader.get("logo").get().is_ready());
        assert_eq!(transport.asked(), ["logo"]);
    });
}

#[test]
fn an_answer_after_the_first_reader_is_gone_still_arrives() {
    held(|| {
        let transport = Arc::new(Scripted::default());
        let loader = echoing(&transport);
        transport.answers(Ok("mark"));
        let component = owner_scope();
        loader.get("logo");
        dispose(component);
        run_work();

        assert!(loader.get("logo").get().is_ready());
        assert_eq!(transport.asked(), ["logo"]);
    });
}

#[test]
fn a_first_read_inside_a_detached_call_leaves_the_asset_to_its_loader() {
    let before = live_signal_count();
    let loader = echoing(&Arc::new(Scripted::default()));
    reactive_core::detached(|| loader.get("logo"));
    drop(loader);
    assert_eq!(live_signal_count(), before);
}

#[test]
fn closing_a_window_leaves_the_loader_working() {
    let transport = Arc::new(GatedTransport::default());
    let loader: AssetLoader<Arc<str>> = AssetLoader::new(
        Arc::clone(&transport) as Arc<dyn AssetTransport>,
        None,
        Arc::new(EchoDecoder),
    );
    let window = Surface::new();
    window.with_entered(|| loader.get("a"));
    wait_until(|| transport.call_count() == 1, Duration::from_secs(5));
    drop(window);
    let b = loader.get("b");
    transport.resolve_all_ok(b"a");
    wait_until(
        || {
            drain_tasks();
            transport.call_count() == 2
        },
        Duration::from_secs(5),
    );
    transport.resolve_all_ok(b"b");
    settle(&b, Duration::from_secs(5));

    assert!(b.get().is_ready());
    assert!(loader.get("a").get().is_ready());
}

#[test]
fn a_visible_asset_that_failed_is_requested_again() {
    held(|| {
        let transport = Arc::new(Scripted::default());
        let loader = Rc::new(echoing(&transport));
        transport.answers(Err(AssetError::transient("offline")));
        transport.answers(Ok("mark"));
        let shown = Rc::clone(&loader);
        effect(move || drop(shown.get("logo").get()));
        let read = loader.get("logo");
        run_work();
        assert!(matches!(read.get(), AssetState::Failed(_)));

        pass(DEFAULT_RETRY_BASE);
        assert!(matches!(read.get(), AssetState::Loading));
        settle(&read, Duration::from_secs(5));
        assert!(read.get().is_ready());
    });
}

#[test]
fn a_failed_asset_nobody_shows_waits_until_it_is_read() {
    held(|| {
        let transport = Arc::new(Scripted::default());
        let loader = echoing(&transport);
        transport.answers(Err(AssetError::transient("offline")));
        transport.answers(Ok("mark"));
        let read = loader.get("logo");
        run_work();
        pass(DEFAULT_RETRY_BASE * 3);
        run_work();
        assert_eq!(transport.asked().len(), 1);

        loader.get("logo");
        run_work();
        assert!(read.get().is_ready());
    });
}

#[test]
fn closing_the_window_that_saw_the_failure_does_not_lose_the_retry() {
    let transport = Arc::new(FlakyTransport {
        succeed_from: 2,
        ..Default::default()
    });
    let loader: Rc<AssetLoader<Arc<str>>> =
        Rc::new(AssetLoader::new(transport, None, Arc::new(EchoDecoder)));
    let window = Surface::new();
    let read = window.with_entered(|| loader.get("logo"));
    settle(&read, Duration::from_secs(5));
    let shown = Rc::clone(&loader);
    effect(move || drop(shown.get("logo").get()));
    drop(window);

    pass(DEFAULT_RETRY_BASE);
    settle(&read, Duration::from_secs(5));
    assert!(read.get().is_ready());
}

#[test]
fn a_permanent_failure_leaves_nothing_waiting() {
    held(|| {
        let transport = Arc::new(Scripted::default());
        let loader = echoing(&transport);
        transport.answers(Err(AssetError::permanent("404")));
        loader.get("logo");
        run_work();

        assert_eq!(reactive_core::next_timer_due(), None);
    });
}

#[test]
fn an_asset_waiting_to_be_asked_again_does_not_hold_the_next_one_back() {
    held(|| {
        let transport = Arc::new(Scripted::default());
        let loader = echoing(&transport);
        transport.answers(Err(AssetError::transient("busy")));
        transport.answers(Ok("mark"));
        let first = loader.get("first");
        let second = loader.get("second");
        run_work();
        run_work();

        assert!(matches!(first.get(), AssetState::Failed(_)));
        assert!(second.get().is_ready());
    });
}

#[test]
fn a_dropped_loader_frees_its_signals_and_a_late_answer_writes_nothing() {
    let used_and_dropped = || {
        let transport = Arc::new(Scripted::default());
        let loader = echoing(&transport);
        transport.answers(Err(AssetError::transient("offline")));
        transport.answers(Ok("mark"));
        loader.get("waiting");
        run_work();
        loader.get("under way");
        drop(loader);
        run_work();
        live_signal_count()
    };
    held(|| {
        let after_one = used_and_dropped();
        assert_eq!(used_and_dropped(), after_one);
        assert_eq!(reactive_core::next_timer_due(), None);
        assert!(reactive_core::running_tasks().is_empty());
    });
}

#[test]
fn a_request_is_named_for_what_it_decodes_and_says_where_its_loader_was_made() {
    let loader: AssetLoader<Arc<str>> = AssetLoader::new(
        Arc::new(GatedTransport::default()),
        None,
        Arc::new(EchoDecoder),
    );
    let made = line!() - 5;
    loader.get("greeting");

    let running = reactive_core::running_tasks();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].origin.name, Some("echo"));
    assert_eq!(running[0].origin.at.file(), file!());
    assert_eq!(running[0].origin.at.line(), made);
}

#[test]
fn a_request_canceled_by_its_id_gives_its_place_to_the_next_and_is_asked_again_after_the_backoff() {
    held(|| {
        let transport = Arc::new(Scripted::default());
        let loader =
            echoing(&transport).with_retry_backoff(Duration::from_secs(1), Duration::from_secs(1));
        let canceled = loader.get("logo");
        let waiting = loader.get("icon");
        reactive_core::cancel_task(reactive_core::running_tasks()[0].id);
        assert!(
            matches!(canceled.get(), AssetState::Failed(error) if error.is_transient()),
            "it does not stay loading for ever"
        );
        transport.answers(Ok("the logo nobody waits for"));
        transport.answers(Ok("icon"));
        run_work();
        assert_eq!(waiting.get().as_ready().map(|text| &**text), Some("icon"));

        pass(Duration::from_secs(1));
        transport.answers(Ok("logo"));
        let again = loader.get("logo");
        run_work();
        assert_eq!(again.get().as_ready().map(|text| &**text), Some("logo"));
    });
}

/// A loader of one place with 20 ids asked of it, the first of them at the transport.
fn a_queue_of_twenty() -> (Arc<GatedTransport>, AssetLoader<Arc<str>>) {
    let transport = Arc::new(GatedTransport::default());
    let loader = AssetLoader::new(
        Arc::clone(&transport) as Arc<dyn AssetTransport>,
        None,
        Arc::new(EchoDecoder),
    );
    for icon in 0..20 {
        loader.get(&format!("icon-{icon}"));
    }
    wait_until(|| transport.call_count() == 1, Duration::from_secs(5));
    (transport, loader)
}

/// How many requests reached `transport` once nothing is left that could still ask it.
fn asked_in_all(transport: &Arc<GatedTransport>) -> usize {
    wait_until(|| Arc::strong_count(transport) == 1, Duration::from_secs(5));
    transport.call_count()
}

#[test]
fn a_reset_that_ends_a_request_asks_for_none_of_those_in_line() {
    let (transport, loader) = a_queue_of_twenty();
    reactive_core::reset_runtime();
    drop(loader);
    assert_eq!(asked_in_all(&transport), 1);
}

#[test]
fn a_thread_that_lets_go_of_what_it_holds_asks_for_none_of_those_in_line() {
    let (transport, loader) = a_queue_of_twenty();
    reactive_core::thread_exit::release_thread();
    drop(loader);
    assert_eq!(asked_in_all(&transport), 1);
}

#[test]
fn a_reset_that_ends_a_request_runs_no_effect_of_whoever_shows_it() {
    held(|| {
        let loader = echoing(&Arc::new(Scripted::default()));
        let logo = loader.get("logo");
        let runs = Rc::new(Cell::new(0));
        let counting = Rc::clone(&runs);
        effect(move || {
            logo.get();
            counting.set(counting.get() + 1);
        });
        reactive_core::reset_runtime();
        assert_eq!(runs.get(), 1);
    });
}

#[test]
fn requests_canceled_as_they_start_all_end_however_many_are_in_line() {
    held(|| {
        let loader = echoing(&Arc::new(Scripted::default()));
        let last = {
            for icon in 0..5_000 {
                loader.get(&format!("icon-{icon}"));
            }
            loader.get("last")
        };
        let _canceling = reactive_core::observe_tasks(|event| {
            if let reactive_core::TaskEvent::Started(started) = event {
                reactive_core::cancel_task(started.id);
            }
        });
        reactive_core::cancel_task(reactive_core::running_tasks()[0].id);
        assert!(matches!(last.get(), AssetState::Failed(_)));
        assert!(reactive_core::running_tasks().is_empty());
    });
}

#[test]
fn a_view_that_panics_on_a_failure_does_not_stop_those_in_line() {
    held(|| {
        let transport = Arc::new(Scripted::default());
        let loader = echoing(&transport);
        let logo = loader.get("logo");
        let icon = loader.get("icon");
        effect(move || assert!(!matches!(logo.get(), AssetState::Failed(_)), "no logo"));
        let canceling = std::panic::AssertUnwindSafe(|| {
            reactive_core::cancel_task(reactive_core::running_tasks()[0].id)
        });
        assert!(std::panic::catch_unwind(canceling).is_err());

        transport.answers(Ok("the logo nobody waits for"));
        transport.answers(Ok("icon"));
        run_work();
        assert!(icon.get().is_ready());
    });
}

/// Panics when this thread wakes the loop, as it does to set the wait of a request that failed, until dropped.
struct WakerThatPanics;

impl WakerThatPanics {
    fn set() -> Self {
        let here = std::thread::current().id();
        reactive_core::set_task_waker(move || {
            assert_ne!(std::thread::current().id(), here, "the loop is gone");
        });
        Self
    }
}

impl Drop for WakerThatPanics {
    fn drop(&mut self) {
        reactive_core::set_task_waker(|| {});
    }
}

#[test]
fn a_request_whose_failure_cannot_be_waited_out_has_failed_all_the_same_and_is_asked_again() {
    held(|| {
        let transport = Arc::new(Scripted::default());
        let loader = echoing(&transport);
        let logo = loader.get("logo");
        transport.answers(Err(AssetError::transient("busy")));
        run_held_tasks(current_surface().expect("the test runs in a held window"));
        let waker = WakerThatPanics::set();
        let draining = std::panic::AssertUnwindSafe(drain_tasks);
        assert!(std::panic::catch_unwind(draining).is_err());
        drop(waker);
        assert!(matches!(logo.get(), AssetState::Failed(_)));

        pass(DEFAULT_RETRY_MAX);
        transport.answers(Ok("logo"));
        let again = loader.get("logo");
        run_work();
        assert!(again.get().is_ready());
    });
}
