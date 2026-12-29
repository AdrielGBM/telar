//! The path from a server to what a view reads, wired together: the loader, [`HttpTransport`], a [`DiskCache`] and [`SvgDecoder`].

#![cfg(not(target_arch = "wasm32"))]

use std::cell::Cell;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use telar::backend::{drain_tasks, set_task_waker};
use telar::remote::{ByteStore, DiskCache, LocalFuture, StoreKey};
use telar::{AssetLoader, RemoteState, SvgData, running_tasks, spawn_future};
use telar_dynamic::{AssetError, AssetKey, AssetTransport, HttpTransport, SvgDecoder};

const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M2 2 H22 V22 H2 Z"/></svg>"#;

/// A server on a loopback port that knows one asset, and counts how many times it was asked for it.
struct Server {
    port: u16,
    hits: Arc<AtomicUsize>,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let served = Arc::clone(&hits);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let found = String::from_utf8_lossy(&buf).contains("/known.svg");
                let response = if found {
                    served.fetch_add(1, Ordering::Relaxed);
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{SVG}",
                        SVG.len()
                    )
                } else {
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_string()
                };
                let _ = stream.write_all(response.as_bytes());
            }
        });
        Self { port, hits }
    }

    fn transport(&self) -> Rc<dyn AssetTransport> {
        let template = format!("http://127.0.0.1:{}/{{name}}.svg", self.port);
        Rc::new(HttpTransport::new(template))
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::Relaxed)
    }
}

/// Answers every request with the same bytes.
struct Fixed(&'static str);

impl AssetTransport for Fixed {
    fn load(&self, _: AssetKey) -> LocalFuture<Result<Vec<u8>, AssetError>> {
        let bytes = self.0.as_bytes().to_vec();
        Box::pin(async move { Ok(bytes) })
    }

    fn needs_network(&self) -> bool {
        false
    }
}

type Icons = AssetLoader<Arc<SvgData>>;

fn icons(transport: Rc<dyn AssetTransport>, kept_in: &Path) -> Icons {
    let store: Rc<dyn ByteStore> = Rc::new(DiskCache::new(kept_in));
    AssetLoader::new(transport, Some(store), Arc::new(SvgDecoder))
}

/// How many times a worker had something to hand over, whichever test it was for.
static HANDED_OVER: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

/// Takes what workers hand over, asleep until there is something, for as long as `is_over` does not hold.
fn wait_until(is_over: impl Fn() -> bool) {
    const LONGEST: Duration = Duration::from_secs(30);
    let (count, woken) = &HANDED_OVER;
    let handed_over = || count.lock().unwrap_or_else(PoisonError::into_inner);
    set_task_waker(move || {
        *count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        woken.notify_all();
    });
    loop {
        let seen = *handed_over();
        drain_tasks();
        if is_over() {
            return;
        }
        let waited = woken.wait_timeout_while(handed_over(), LONGEST, |now| *now == seen);
        let is_late = waited.unwrap_or_else(PoisonError::into_inner).1.timed_out();
        assert!(!is_late, "nothing is handed over any more");
    }
}

fn settled(icons: &Icons, id: &str) -> RemoteState<Arc<SvgData>, AssetError> {
    wait_until(|| !matches!(icons.get(id), RemoteState::Loading));
    icons.get(id)
}

/// Waits for whatever is still on its way to the store.
fn write_out() {
    wait_until(|| running_tasks().is_empty());
}

fn is_kept(root: &Path, id: &str) -> bool {
    let store = DiskCache::new(root);
    let found = Rc::new(Cell::new(None));
    let sink = Rc::clone(&found);
    let _reading = spawn_future(store.read(&StoreKey::new("svg", id)), move |bytes| {
        sink.set(Some(bytes.is_some()));
    });
    wait_until(|| found.get().is_some());
    found.get() == Some(true)
}

#[test]
fn what_was_fetched_is_shown_and_the_next_run_asks_nobody() {
    let server = Server::start();
    let root = tempfile::tempdir().unwrap();
    let first = icons(server.transport(), root.path());
    assert!(matches!(first.get("known"), RemoteState::Loading));
    assert!(settled(&first, "known").is_ready());
    write_out();

    let second = icons(server.transport(), root.path());
    assert!(settled(&second, "known").is_ready());
    assert_eq!(server.hits(), 1);
}

#[test]
fn what_the_server_does_not_have_has_failed_and_is_not_kept() {
    let server = Server::start();
    let root = tempfile::tempdir().unwrap();
    let icons = icons(server.transport(), root.path());
    assert!(matches!(settled(&icons, "absent"), RemoteState::Failed(_)));
    write_out();
    assert!(!is_kept(root.path(), "absent"));
}

/// A server that answers a mistyped name with a page and a 200 would otherwise be believed for good.
#[test]
fn a_page_in_place_of_an_asset_is_not_kept() {
    let root = tempfile::tempdir().unwrap();
    let icons = icons(Rc::new(Fixed("<html>not here</html>")), root.path());
    assert!(matches!(settled(&icons, "known"), RemoteState::Failed(_)));
    write_out();
    assert!(!is_kept(root.path(), "known"));
}
