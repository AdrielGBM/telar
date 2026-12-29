//! [`BrowserCache`]: bytes kept in the browser's own database, so another visit finds them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use reactive_core::{answer, wall_now};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    DomException, IdbDatabase, IdbKeyRange, IdbObjectStore, IdbRequest, IdbTransaction,
    IdbTransactionMode,
};
use web_time::{SystemTime, UNIX_EPOCH};

use super::{ByteStore, LASTING_BUDGET_BYTES, StoreKey};
use crate::LocalFuture;

/// The bytes, by kind and name.
const BYTES: &str = "bytes";
/// How long each record is and when it was last read, apart from the bytes so making room loads none of them.
const RECORDS: &str = "records";
const LENGTH: &str = "length";
const READ_AT: &str = "readAt";

/// A [`ByteStore`] in the browser's own database, which outlives the page: what `DiskCache` is elsewhere. It holds up to a budget, 64 MiB by default, and lets go first of what was read longest ago.
///
/// Every page of one site shares it by its name. A browser may empty it when it runs short of room, and a private window forgets it as it closes.
#[derive(Clone)]
pub struct BrowserCache(Rc<Browser>);

struct Browser {
    name: String,
    budget: f64,
    /// The database, asked for once.
    opened: RefCell<Option<Promise>>,
    /// How many bytes the database holds, as far as this page knows, `None` until it is counted.
    size: Cell<Option<f64>>,
    has_warned: Cell<bool>,
}

impl BrowserCache {
    /// The cache of this site called `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self::of(name.into(), LASTING_BUDGET_BYTES)
    }

    /// The same cache, holding at most `bytes`.
    pub fn with_budget(self, bytes: u64) -> Self {
        Self::of(self.0.name.clone(), bytes)
    }

    fn of(name: String, budget: u64) -> Self {
        Self(Rc::new(Browser {
            name,
            budget: budget as f64,
            opened: RefCell::new(None),
            size: Cell::new(None),
            has_warned: Cell::new(false),
        }))
    }

    /// Runs `work` as a task of the page, since a transaction ends unless its next request is made as the last one is answered, which a future polled by the turns of the application is too late for.
    fn on_page<T: Send + 'static, Work>(
        &self,
        fallback: T,
        work: impl FnOnce(Rc<Browser>) -> Work,
    ) -> LocalFuture<T>
    where
        Work: Future<Output = Result<T, JsValue>> + 'static,
    {
        let (sender, answered) = answer();
        let browser = Rc::clone(&self.0);
        let working = work(Rc::clone(&browser));
        wasm_bindgen_futures::spawn_local(async move {
            let done = working.await;
            sender.send(done.unwrap_or_else(|error| {
                browser.warn(&error);
                fallback
            }));
        });
        Box::pin(async move {
            answered
                .await
                .expect("the page answers every task of its own")
        })
    }
}

impl ByteStore for BrowserCache {
    fn read(&self, key: &StoreKey) -> LocalFuture<Option<Vec<u8>>> {
        let (key, now) = (record_key(key), since_epoch(wall_now()));
        self.on_page(
            None,
            move |browser| async move { browser.read(&key, now).await },
        )
    }

    fn write(&self, key: &StoreKey, bytes: Vec<u8>) -> LocalFuture<()> {
        let (key, now) = (record_key(key), since_epoch(wall_now()));
        self.on_page((), move |browser| async move {
            browser.write(&key, &bytes, now).await
        })
    }

    fn remove(&self, key: &StoreKey) -> LocalFuture<()> {
        let key = record_key(key);
        self.on_page((), move |browser| async move {
            let open = Open::begin(&browser).await?;
            open.remove(&key)?;
            browser.size.set(None);
            open.ended().await
        })
    }

    fn keys(&self, kind: &str) -> LocalFuture<Vec<StoreKey>> {
        let kind = kind.to_owned();
        self.on_page(Vec::new(), move |browser| async move {
            browser.keys(kind).await
        })
    }
}

impl Browser {
    fn warn(&self, error: &JsValue) {
        if !self.has_warned.replace(true) {
            tracing::warn!(
                "the cache `{}` cannot be used as it should, so what it holds may be asked for again: {error:?}",
                self.name
            );
        }
    }

    async fn database(&self) -> Result<IdbDatabase, JsValue> {
        let opening = self.opened.borrow().clone();
        let opening = match opening {
            Some(opening) => opening,
            None => {
                let opening = open(&self.name)?;
                self.opened.replace(Some(opening.clone()));
                opening
            }
        };
        JsFuture::from(opening).await?.dyn_into()
    }

    async fn read(&self, key: &JsValue, now: f64) -> Result<Option<Vec<u8>>, JsValue> {
        let open = Open::begin(self).await?;
        let found = answered(&open.bytes.get(key)?).await?;
        let Some(bytes) = found.dyn_ref::<Uint8Array>() else {
            return Ok(None);
        };
        open.note(key, f64::from(bytes.length()), now)?;
        Ok(Some(bytes.to_vec()))
    }

    async fn write(&self, key: &JsValue, bytes: &[u8], now: f64) -> Result<(), JsValue> {
        let open = Open::begin(self).await?;
        let length = bytes.len() as f64;
        // Counted again by the next write if this one comes to nothing.
        let known = self.size.take();
        if length > self.budget {
            open.remove(key)?;
            return open.ended().await;
        }
        let replaced = length_of(&answered(&open.records.get(key)?).await?);
        open.bytes.put_with_key(&Uint8Array::from(bytes), key)?;
        open.note(key, length, now)?;
        let held = match known {
            Some(held) if held - replaced + length <= self.budget => held - replaced + length,
            _ => open.make_room(self.budget).await?,
        };
        open.ended().await?;
        self.size.set(Some(held));
        Ok(())
    }

    async fn keys(&self, kind: String) -> Result<Vec<StoreKey>, JsValue> {
        let open = Open::begin(self).await?;
        let from = Array::of1(&kind.as_str().into());
        // A list sorts after every name.
        let to = Array::of2(&kind.as_str().into(), &Array::new());
        let of_kind = IdbKeyRange::bound(&from, &to)?;
        let keys = answered(&open.records.get_all_keys_with_key(&of_kind)?).await?;
        let named = |key: JsValue| {
            let name = Array::from(&key).get(1).as_string()?;
            Some(StoreKey::new(kind.clone(), name))
        };
        Ok(Array::from(&keys).iter().filter_map(named).collect())
    }
}

/// A transaction over both halves of the database.
struct Open {
    transaction: IdbTransaction,
    bytes: IdbObjectStore,
    records: IdbObjectStore,
}

impl Open {
    async fn begin(browser: &Browser) -> Result<Self, JsValue> {
        let database = browser.database().await?;
        let transaction = database.transaction_with_str_sequence_and_mode(
            &Array::of2(&BYTES.into(), &RECORDS.into()),
            IdbTransactionMode::Readwrite,
        )?;
        Ok(Self {
            bytes: transaction.object_store(BYTES)?,
            records: transaction.object_store(RECORDS)?,
            transaction,
        })
    }

    fn note(&self, key: &JsValue, length: f64, now: f64) -> Result<(), JsValue> {
        let record = Object::new();
        Reflect::set(&record, &LENGTH.into(), &length.into())?;
        Reflect::set(&record, &READ_AT.into(), &now.into())?;
        self.records.put_with_key(&record, key)?;
        Ok(())
    }

    fn remove(&self, key: &JsValue) -> Result<(), JsValue> {
        self.bytes.delete(key)?;
        self.records.delete(key)?;
        Ok(())
    }

    /// Lets go of what was read longest ago if there is more than `budget`, until an eighth of it is free, so the next few writes need not look again, and answers what is left.
    async fn make_room(&self, budget: f64) -> Result<f64, JsValue> {
        // Both are asked for at once, and come in the order of their keys.
        let (keys, records) = (self.records.get_all_keys()?, self.records.get_all()?);
        let keys = Array::from(&answered(&keys).await?);
        let records = Array::from(&answered(&records).await?);
        let mut records: Vec<_> = keys
            .iter()
            .zip(records.iter())
            .map(|(key, record)| (key, length_of(&record), number(&record, READ_AT)))
            .collect();
        let mut held: f64 = records.iter().map(|(_, length, _)| length).sum();
        if held <= budget {
            return Ok(held);
        }
        records.sort_by(|(_, _, one), (_, _, other)| one.total_cmp(other));
        // What was just written stays, whatever the rest comes to.
        records.pop();
        for (key, length, _) in records {
            if held <= budget - budget / 8.0 {
                break;
            }
            self.remove(&key)?;
            held -= length;
        }
        Ok(held)
    }

    /// Waits until what the transaction wrote is there to stay.
    async fn ended(&self) -> Result<(), JsValue> {
        settled(|done, failed| {
            self.transaction.set_oncomplete(Some(done));
            self.transaction.set_onabort(Some(failed));
        })
        .await
        .map_err(|_| reason(self.transaction.error()))?;
        Ok(())
    }
}

/// The database `name`, with what it is made of put in it the first time.
fn open(name: &str) -> Result<Promise, JsValue> {
    let window = web_sys::window().ok_or("there is no page")?;
    let factory = window.indexed_db()?.ok_or("the browser has no database")?;
    let request = factory.open_with_u32(name, 1)?;
    let made = request.clone();
    let make = Closure::once_into_js(move || {
        let Ok(database) = made
            .result()
            .and_then(|made| made.dyn_into::<IdbDatabase>())
        else {
            return;
        };
        for half in [BYTES, RECORDS] {
            // One that cannot be made fails the first transaction, which is told of.
            let _ = database.create_object_store(half);
        }
    });
    request.set_onupgradeneeded(Some(make.unchecked_ref()));
    let opened: IdbRequest = request.unchecked_into();
    Ok(wasm_bindgen_futures::future_to_promise(async move {
        answered(&opened).await
    }))
}

/// What `request` answers.
async fn answered(request: &IdbRequest) -> Result<JsValue, JsValue> {
    settled(|done, failed| {
        request.set_onsuccess(Some(done));
        request.set_onerror(Some(failed));
    })
    .await
    .map_err(|_| reason(request.error().ok().flatten()))?;
    request.result()
}

fn reason(error: Option<DomException>) -> JsValue {
    error.map_or(JsValue::UNDEFINED, JsValue::from)
}

/// Waits for whichever of the two functions handed to `listen` is called.
fn settled(listen: impl FnOnce(&Function, &Function)) -> JsFuture {
    let mut listen = Some(listen);
    JsFuture::from(Promise::new(&mut |done, failed| {
        if let Some(listen) = listen.take() {
            listen(&done, &failed);
        }
    }))
}

fn record_key(key: &StoreKey) -> JsValue {
    Array::of2(&(&*key.kind).into(), &key.name.as_str().into()).into()
}

fn number(record: &JsValue, field: &str) -> f64 {
    let value = Reflect::get(record, &field.into());
    value.ok().and_then(|value| value.as_f64()).unwrap_or(0.0)
}

fn length_of(record: &JsValue) -> f64 {
    match record.is_object() {
        true => number(record, LENGTH),
        false => 0.0,
    }
}

fn since_epoch(time: SystemTime) -> f64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    since.as_secs_f64()
}
