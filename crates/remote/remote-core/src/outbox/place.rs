//! [`OutboxPlace`]: where the runs of an application are written down, and how two of its processes tell whose each one is.

use std::cell::RefCell;
use std::rc::Rc;

use rustc_hash::FxHashSet;

use crate::cache::Leaves;
use crate::{ByteStore, LocalFuture, MemoryCache};

/// Has one run be sent by this process and no other, until it is dropped.
pub(crate) struct Claim(Option<Box<dyn FnOnce(IsOver)>>);

/// Whether the run a claim was of has ended, so nobody will ask for it again.
type IsOver = bool;

impl Claim {
    fn new(release: impl FnOnce(IsOver) + 'static) -> Self {
        Self(Some(Box::new(release)))
    }

    /// Gives it back along with what it was made of: the run it is of has ended.
    pub(crate) fn finish(mut self) {
        if let Some(release) = self.0.take() {
            release(true);
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release(false);
        }
    }
}

/// How a run is claimed.
trait Claims {
    /// `None` where another process holds it.
    fn claim(&self, run: String) -> LocalFuture<Option<Claim>>;
}

/// Where the runs of an application that are to outlive it are written down.
#[derive(Clone)]
pub(crate) struct OutboxPlace {
    pub(crate) store: Rc<dyn ByteStore>,
    claims: Rc<dyn Claims>,
}

impl OutboxPlace {
    pub(crate) fn claim(&self, run: String) -> LocalFuture<Option<Claim>> {
        self.claims.claim(run)
    }

    /// In memory, gone with the thread.
    pub(crate) fn in_memory() -> Self {
        Self {
            store: Rc::new(MemoryCache::new(usize::MAX)),
            claims: Rc::new(InMemory::default()),
        }
    }

    /// In the directory `root`, which the system must not empty by itself.
    #[cfg(not(target_arch = "wasm32"))]
    fn in_directory(root: impl Into<std::path::PathBuf>) -> Self {
        let root = root.into();
        Self {
            store: Rc::new(crate::DiskCache::new(root.join("runs")).with_budget(u64::MAX)),
            claims: Rc::new(files::Locks::new(root.join("locks"))),
        }
    }

    /// In the browser's own database, under `name`.
    #[cfg(target_arch = "wasm32")]
    fn in_browser(name: &str) -> Self {
        Self {
            store: Rc::new(crate::BrowserCache::new(name).with_budget(u64::MAX)),
            claims: Rc::new(page::Locks::new(name)),
        }
    }
}

#[derive(Default)]
struct InMemory(Rc<RefCell<FxHashSet<String>>>);

impl Claims for InMemory {
    fn claim(&self, run: String) -> LocalFuture<Option<Claim>> {
        let is_free = self.0.borrow_mut().insert(run.clone());
        let held = Rc::clone(&self.0);
        let claim = is_free.then(|| {
            Claim::new(move |_| {
                held.borrow_mut().remove(&run);
            })
        });
        Box::pin(std::future::ready(claim))
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod files {
    //! A locked file to a run, which the system lets go of however the process ends.

    use std::fs::{self, File, TryLockError};
    use std::io;
    use std::path::{Path, PathBuf};

    use reactive_core::run_on_worker;

    use super::{Claim, Claims};
    use crate::LocalFuture;

    pub(super) struct Locks(PathBuf);

    impl Locks {
        pub(super) fn new(root: PathBuf) -> Self {
            Self(root)
        }
    }

    impl Claims for Locks {
        fn claim(&self, run: String) -> LocalFuture<Option<Claim>> {
            let path = self.0.join(run);
            Box::pin(async move {
                let asked = path.clone();
                let locked = run_on_worker(move |_| lock(&asked)).await;
                let file = match locked {
                    Ok(file) => Some(file?),
                    Err(error) => {
                        tracing::warn!(
                            "{} cannot be locked, so another run of the application may send what this one does: {error}",
                            path.display()
                        );
                        None
                    }
                };
                Some(Claim::new(move |is_over| {
                    if is_over {
                        // One that is left is locked again by whoever looks for its run, and says nothing.
                        let _ = fs::remove_file(&path);
                    }
                    drop(file);
                }))
            })
        }
    }

    fn lock(path: &Path) -> io::Result<Option<File>> {
        if let Some(root) = path.parent() {
            fs::create_dir_all(root)?;
        }
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod page {
    //! A lock of the browser's to a run, which it lets go of however the page ends.

    use js_sys::{Function, Object, Promise, Reflect};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    use super::{Claim, Claims};
    use crate::LocalFuture;

    pub(super) struct Locks(String);

    impl Locks {
        pub(super) fn new(name: &str) -> Self {
            Self(name.to_owned())
        }
    }

    impl Claims for Locks {
        fn claim(&self, run: String) -> LocalFuture<Option<Claim>> {
            let asked = ask(&format!("{}/{run}", self.0));
            Box::pin(async move {
                let answered = match asked {
                    Ok(asked) => JsFuture::from(asked).await,
                    Err(error) => Err(error),
                };
                match answered {
                    Ok(release) => Some(Claim::new({
                        let release: Function = release.dyn_into().ok()?;
                        move |_| {
                            // What it calls is the page's own, which throws nothing.
                            let _ = release.call0(&JsValue::UNDEFINED);
                        }
                    })),
                    // A page served without encryption has no locks, and is taken to be alone.
                    Err(_) => Some(Claim::new(|_| {})),
                }
            })
        }
    }

    /// Asks for the lock `name` if nobody has it: what lets go of it, or `null`.
    fn ask(name: &str) -> Result<Promise, JsValue> {
        let window = web_sys::window().ok_or("there is no page")?;
        let navigator = Reflect::get(&window, &"navigator".into())?;
        let locks = Reflect::get(&navigator, &"locks".into())?;
        let request: Function = Reflect::get(&locks, &"request".into())?.dyn_into()?;
        let options = Object::new();
        Reflect::set(&options, &"ifAvailable".into(), &JsValue::TRUE)?;
        let mut outcome = Ok(JsValue::UNDEFINED);
        let asked = Promise::new(&mut |answer, _| {
            let held = Closure::once_into_js(move |lock: JsValue| -> JsValue {
                if lock.is_null() {
                    let _ = answer.call1(&JsValue::UNDEFINED, &JsValue::NULL);
                    return JsValue::UNDEFINED;
                }
                Promise::new(&mut |release, _| {
                    let _ = answer.call1(&JsValue::UNDEFINED, &release);
                })
                .into()
            });
            outcome = request.call3(&locks, &name.into(), &options, &held);
        });
        outcome.map(|_| asked)
    }
}

reactive_core::dropless_thread_local! {
    /// Where the application writes its runs down, once the runner has said where its files go.
    static IN_FILES: released Option<OutboxPlace> = const { None };
    /// Where it does until then, and where nothing is a file's, as in a test.
    static IN_MEMORY: released Option<OutboxPlace> = const { None };
}

/// Lets go of the runs written down in memory, so what runs next on the thread finds none.
pub(crate) fn forget() {
    let forgotten = IN_MEMORY.with(|place| place.borrow_mut().take());
    drop(forgotten);
}

/// The place of a cache that leaves what it does as `leaves` says.
pub(crate) fn of(leaves: Leaves) -> OutboxPlace {
    let known = IN_FILES.with(|place| place.borrow().clone());
    match leaves {
        Leaves::InFiles => known.or_else(open).unwrap_or_else(in_memory),
        Leaves::InMemory => in_memory(),
        Leaves::Nothing => OutboxPlace::in_memory(),
    }
}

fn in_memory() -> OutboxPlace {
    IN_MEMORY.with(|place| {
        let mut place = place.borrow_mut();
        place.get_or_insert_with(OutboxPlace::in_memory).clone()
    })
}

/// Among the application's own data, which no system empties by itself, or `None` where it has none.
fn open() -> Option<OutboxPlace> {
    #[cfg(not(target_arch = "wasm32"))]
    let place = OutboxPlace::in_directory(services_core::app_paths::data()?.join("outbox"));
    #[cfg(target_arch = "wasm32")]
    let place = OutboxPlace::in_browser(&format!("{}-outbox", services_core::app_paths::name()?));
    IN_FILES.with(|known| known.replace(Some(place.clone())));
    Some(place)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "place.test.rs"]
mod tests;
