//! What a tool is told of a cache: every try as it starts and as it ends, and how all of it stands when it asks. In a build without `panels` nothing is told, and what would be said is not even worked out.

#[cfg(feature = "panels")]
mod key;
#[cfg(feature = "panels")]
mod shown;

#[cfg(feature = "panels")]
use std::cell::{Cell, OnceCell};
use std::marker::PhantomData;
#[cfg(feature = "panels")]
use std::rc::Rc;

#[cfg(feature = "panels")]
pub(crate) use key::spelled;
#[cfg(feature = "panels")]
pub use shown::{Held, Resource, Standing, Told, Write, WriteStanding};

/// Who is told of what a cache does.
#[cfg(feature = "panels")]
pub trait Witness: 'static {
    /// Something starts: `what` in a word, `with` what it is done, and which row it is `about`. What this answers is called with whether it went well, or dropped where it was given up on.
    fn begin(&self, what: &'static str, with: String, about: String) -> Box<dyn FnOnce(bool)>;
}

/// Makes the witness of a cache as something is first asked through it, with the cache's own surface and owner in force.
#[cfg(feature = "panels")]
pub type MakeWitness = fn(crate::RemoteCache) -> Rc<dyn Witness>;

#[cfg(feature = "panels")]
reactive_core::dropless_thread_local! {
    static MAKE_WITNESS: Cell<Option<MakeWitness>> = const { Cell::new(None) };
}

/// Has every cache of the thread have a witness, those already used among them.
#[cfg(feature = "panels")]
pub fn witness_caches(make: MakeWitness) {
    if MAKE_WITNESS.replace(Some(make)).is_none() {
        crate::cache::witness_used();
    }
}

/// The witness of one cache, once there is one.
#[derive(Clone, Default)]
pub(crate) struct Witnessed {
    #[cfg(feature = "panels")]
    by: Rc<OnceCell<Rc<dyn Witness>>>,
}

impl Witnessed {
    #[cfg(feature = "panels")]
    pub(crate) fn begin_with(&self, cache: crate::RemoteCache) {
        if self.by.get().is_none()
            && let Some(make) = MAKE_WITNESS.get()
        {
            let witness = cache.home().enter(|| make(cache));
            self.by.set(witness).ok();
        }
    }

    /// Tells that `what` starts, with what and about which row `said` answers.
    pub(crate) fn begin(&self, what: &'static str, said: impl FnOnce() -> [String; 2]) -> Try {
        #[cfg(feature = "panels")]
        {
            Try {
                told: self.by.get().map(|witness| {
                    let [with, about] = said();
                    witness.begin(what, with, about)
                }),
            }
        }
        #[cfg(not(feature = "panels"))]
        {
            let _ = (what, said);
            Try {}
        }
    }
}

/// Something that was told of as it started. Dropped, it was given up on.
pub(crate) struct Try {
    #[cfg(feature = "panels")]
    told: Option<Box<dyn FnOnce(bool)>>,
}

impl Try {
    pub(crate) fn end(self, went_well: bool) {
        #[cfg(feature = "panels")]
        if let Some(told) = self.told {
            told(went_well);
        }
        #[cfg(not(feature = "panels"))]
        let _ = went_well;
    }
}

/// What tells of the entries of one kind.
pub(crate) struct Teller<K: 'static> {
    pub(crate) witnessed: Witnessed,
    /// What an entry is called.
    #[cfg(feature = "panels")]
    pub(crate) name: Rc<dyn Fn(&K) -> String>,
    pub(crate) _of: PhantomData<fn(K)>,
}

impl<K: std::hash::Hash> Teller<K> {
    /// For entries no tool is told of.
    pub(crate) fn silent() -> Self {
        Self {
            witnessed: Witnessed::default(),
            #[cfg(feature = "panels")]
            name: Rc::new(spelled),
            _of: PhantomData,
        }
    }
}

impl<K> Teller<K> {
    pub(crate) fn begin(&self, what: &'static str, key: &K) -> Try {
        self.witnessed.begin(what, || {
            #[cfg(feature = "panels")]
            let name = (self.name)(key);
            #[cfg(not(feature = "panels"))]
            let name = {
                let _ = key;
                String::new()
            };
            [name.clone(), name]
        })
    }
}

/// The last part of a type's name.
#[cfg(feature = "panels")]
pub(crate) fn short_name<T>() -> &'static str {
    let name = std::any::type_name::<T>();
    let outside = name.split('<').next().unwrap_or(name);
    outside.rsplit("::").next().unwrap_or(outside)
}
