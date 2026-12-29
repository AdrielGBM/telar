use std::cell::Cell;

use reactive_core::answer;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use super::*;
use crate::test_server::finish;

fn icon(name: &str) -> StoreKey {
    StoreKey::new("icon", name)
}

/// A store that answers what it holds, counting how often it is read, once it is let to.
#[derive(Default)]
struct Slow {
    held: MemoryCache,
    reads: Rc<Cell<usize>>,
    gate: RefCell<Option<LocalFuture<()>>>,
}

impl ByteStore for Slow {
    fn read(&self, key: &StoreKey) -> LocalFuture<Option<Vec<u8>>> {
        self.reads.set(self.reads.get() + 1);
        let (gate, reading) = (self.gate.take(), self.held.read(key));
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.await;
            }
            reading.await
        })
    }

    fn write(&self, key: &StoreKey, bytes: Vec<u8>) -> LocalFuture<()> {
        self.held.write(key, bytes)
    }

    fn remove(&self, key: &StoreKey) -> LocalFuture<()> {
        self.held.remove(key)
    }

    fn keys(&self, kind: &str) -> LocalFuture<Vec<StoreKey>> {
        self.held.keys(kind)
    }
}

#[test]
fn what_the_store_below_answered_is_not_asked_of_it_again() {
    let below = Slow::default();
    let reads = Rc::clone(&below.reads);
    finish(async move {
        below.write(&icon("home"), b"a house".to_vec()).await;
        let cache = MemoryCache::default().over(below);
        for _ in 0..3 {
            assert!(cache.read(&icon("home")).await.is_some());
        }
        cache.clear();
        assert!(cache.read(&icon("home")).await.is_some());
    });
    assert_eq!(reads.get(), 2, "once, and once more after it was emptied");
}

#[test]
fn what_was_written_while_the_store_below_was_read_is_not_undone() {
    finish(async {
        let below = Slow::default();
        below.write(&icon("home"), b"the old house".to_vec()).await;
        let (open, opened) = answer();
        below.gate.replace(Some(Box::pin(async move {
            opened.await.expect("the gate is opened");
        })));
        let cache = MemoryCache::default().over(below);
        let reading = cache.read(&icon("home"));
        cache.write(&icon("home"), b"the new house".to_vec()).await;
        open.send(());
        reading.await;
        assert_eq!(
            cache.read(&icon("home")).await.as_deref(),
            Some(&b"the new house"[..])
        );
    });
}

#[test]
fn it_says_how_much_it_holds() {
    let cache = MemoryCache::new(1_000);
    finish(cache.write(&icon("home"), vec![0; 300]));
    let stat = cache.stat();
    assert_eq!((stat.bytes, stat.entries, stat.capacity), (300, 1, 1_000));
}
