//! What holds of every store of bytes, whatever it keeps them in.

use std::future::poll_fn;
use std::task::Poll;
use std::time::Duration;

use reactive_core::advance_clock;

use super::*;

/// Makes an empty store of at most so many bytes, `None` for as many as it keeps by default.
type Make = dyn Fn(Option<usize>) -> Rc<dyn ByteStore>;

const MINUTE: Duration = Duration::from_secs(60);

fn icon(name: &str) -> StoreKey {
    StoreKey::new("icon", name)
}

async fn names(store: &dyn ByteStore, kind: &str) -> Vec<String> {
    let mut names: Vec<_> = store
        .keys(kind)
        .await
        .into_iter()
        .map(|key| key.name)
        .collect();
    names.sort_unstable();
    names
}

async fn what_was_written_is_read_back(make: &Make) {
    let store = make(None);
    assert_eq!(store.read(&icon("home")).await, None);
    store.write(&icon("home"), b"a house".to_vec()).await;
    assert_eq!(
        store.read(&icon("home")).await.as_deref(),
        Some(&b"a house"[..])
    );
}

async fn what_is_written_again_replaces_what_was_there(make: &Make) {
    let store = make(None);
    store
        .write(&icon("home"), b"a house with a garden".to_vec())
        .await;
    store.write(&icon("home"), b"a house".to_vec()).await;
    assert_eq!(
        store.read(&icon("home")).await.as_deref(),
        Some(&b"a house"[..])
    );
    assert_eq!(names(&*store, "icon").await, ["home"]);
}

async fn nothing_at_all_is_something_to_keep(make: &Make) {
    let store = make(None);
    store.write(&icon("blank"), Vec::new()).await;
    assert_eq!(store.read(&icon("blank")).await, Some(Vec::new()));
}

async fn two_kinds_of_one_name_are_two_records(make: &Make) {
    let store = make(None);
    let photo = StoreKey::new("photo", "logo");
    store.write(&icon("logo"), b"drawn".to_vec()).await;
    store.write(&photo, b"taken".to_vec()).await;
    assert_eq!(
        store.read(&icon("logo")).await.as_deref(),
        Some(&b"drawn"[..])
    );
    assert_eq!(store.read(&photo).await.as_deref(), Some(&b"taken"[..]));
    assert_eq!(names(&*store, "photo").await, ["logo"]);
}

async fn what_is_removed_is_gone_and_the_rest_is_not(make: &Make) {
    let store = make(None);
    store.write(&icon("home"), b"a house".to_vec()).await;
    store.write(&icon("bell"), b"a bell".to_vec()).await;
    store.remove(&icon("home")).await;
    store.remove(&icon("never kept")).await;
    assert_eq!(store.read(&icon("home")).await, None);
    assert_eq!(names(&*store, "icon").await, ["bell"]);
}

async fn a_key_says_its_name_as_it_was_given(make: &Make) {
    let store = make(None);
    let given = [
        "",
        "../../etc/passwd",
        "CON",
        "Logo",
        "logo",
        "mdi/home",
        "ñandú 🦤",
    ];
    for name in given {
        store.write(&icon(name), name.as_bytes().to_vec()).await;
    }
    let mut expected = given.map(str::to_owned);
    expected.sort_unstable();
    assert_eq!(names(&*store, "icon").await, expected);
    for name in given {
        assert_eq!(
            store.read(&icon(name)).await.as_deref(),
            Some(name.as_bytes())
        );
    }
}

async fn past_its_budget_it_lets_go_of_what_was_read_longest_ago(make: &Make) {
    let store = make(Some(4_000));
    for name in ["first", "second", "third"] {
        store.write(&icon(name), vec![0; 1_000]).await;
        advance_clock(MINUTE);
    }
    store.read(&icon("first")).await;
    advance_clock(MINUTE);
    store.write(&icon("fourth"), vec![0; 1_000]).await;
    advance_clock(MINUTE);
    store.write(&icon("fifth"), vec![0; 1_000]).await;

    let left = names(&*store, "icon").await;
    assert!(!left.contains(&"second".to_owned()), "{left:?}");
    assert!(left.contains(&"first".to_owned()), "{left:?}");
    assert!(left.contains(&"fifth".to_owned()), "{left:?}");
}

async fn what_is_larger_than_the_budget_takes_nothing_else_with_it(make: &Make) {
    let store = make(Some(2_000));
    store.write(&icon("small"), vec![0; 100]).await;
    store.write(&icon("huge"), vec![0; 100]).await;
    store.write(&icon("huge"), vec![0; 5_000]).await;
    assert_eq!(names(&*store, "icon").await, ["small"]);
}

/// Waits for both, asking `later` how it goes before `earlier` each time.
async fn finished(earlier: LocalFuture<()>, later: LocalFuture<()>) {
    let mut left = vec![later, earlier];
    poll_fn(move |context| {
        left.retain_mut(|asked| asked.as_mut().poll(context).is_pending());
        match left.is_empty() {
            true => Poll::Ready(()),
            false => Poll::Pending,
        }
    })
    .await;
}

async fn what_is_said_last_of_a_key_stands_whichever_is_polled_first(make: &Make) {
    let store = make(None);
    let home = icon("home");
    finished(store.write(&home, b"a house".to_vec()), store.remove(&home)).await;
    assert_eq!(store.read(&home).await, None);
    finished(store.remove(&home), store.write(&home, b"a house".to_vec())).await;
    assert_eq!(store.read(&home).await.as_deref(), Some(&b"a house"[..]));
    finished(
        store.write(&home, b"a house".to_vec()),
        store.write(&home, b"a tent".to_vec()),
    )
    .await;
    assert_eq!(store.read(&home).await.as_deref(), Some(&b"a tent"[..]));
}

macro_rules! hold {
    ($($law:ident),* $(,)?) => {
        #[cfg(not(target_arch = "wasm32"))]
        mod in_memory {
            $(#[test] fn $law() { super::kept_in_memory(|make| Box::pin(super::$law(make))) })*
        }

        #[cfg(not(target_arch = "wasm32"))]
        mod in_memory_over_a_directory {
            $(#[test] fn $law() { super::kept_in_both(|make| Box::pin(super::$law(make))) })*
        }

        #[cfg(not(target_arch = "wasm32"))]
        mod in_a_directory {
            $(#[test] fn $law() { super::kept_on_disk(|make| Box::pin(super::$law(make))) })*
        }

        #[cfg(target_arch = "wasm32")]
        mod in_a_browser {
            use wasm_bindgen_test::wasm_bindgen_test;

            $(#[wasm_bindgen_test] async fn $law() { super::$law(&super::browser_cache(stringify!($law))).await })*
        }
    };
}

hold! {
    a_key_says_its_name_as_it_was_given,
    nothing_at_all_is_something_to_keep,
    past_its_budget_it_lets_go_of_what_was_read_longest_ago,
    two_kinds_of_one_name_are_two_records,
    what_is_larger_than_the_budget_takes_nothing_else_with_it,
    what_is_removed_is_gone_and_the_rest_is_not,
    what_is_said_last_of_a_key_stands_whichever_is_polled_first,
    what_is_written_again_replaces_what_was_there,
    what_was_written_is_read_back,
}

#[cfg(target_arch = "wasm32")]
fn browser_cache(name: &str) -> impl Fn(Option<usize>) -> Rc<dyn ByteStore> {
    let cache = BrowserCache::new(name);
    move |budget| match budget {
        Some(budget) => Rc::new(cache.clone().with_budget(budget as u64)),
        None => Rc::new(cache.clone()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
type Judged = fn(&Make) -> std::pin::Pin<Box<dyn Future<Output = ()> + '_>>;

#[cfg(not(target_arch = "wasm32"))]
fn kept_in_memory(law: Judged) {
    crate::test_server::finish(law(&move |budget| {
        Rc::new(budget.map_or_else(MemoryCache::default, MemoryCache::new))
    }));
}

#[cfg(not(target_arch = "wasm32"))]
fn kept_on_disk(law: Judged) {
    let root = tempfile::tempdir().expect("a directory for the test");
    crate::test_server::finish(law(&move |budget| {
        let cache = DiskCache::new(root.path());
        Rc::new(match budget {
            Some(budget) => cache.with_budget(budget as u64),
            None => cache,
        })
    }));
}

#[cfg(not(target_arch = "wasm32"))]
fn kept_in_both(law: Judged) {
    let root = tempfile::tempdir().expect("a directory for the test");
    crate::test_server::finish(law(&move |budget| {
        let below = DiskCache::new(root.path());
        Rc::new(match budget {
            Some(budget) => MemoryCache::new(budget / 2).over(below.with_budget(budget as u64)),
            None => MemoryCache::default().over(below),
        })
    }));
}
