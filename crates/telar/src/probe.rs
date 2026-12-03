//! Autoref specialization, so generated code can declare every `signal()` without knowing whether `T` is serde-able: serializable types get [`crate::hot_signal`] when keyed, everything else a plain signal.

use reactive_core::RwSignal;
use serde::Deserialize;
use serde::Serialize;

pub struct Probe<'a, T>(pub &'a T);
pub struct SerdeTag;
pub struct PlainTag;

pub trait SignalValue {
    type Value;
}
impl<T> SignalValue for RwSignal<T> {
    type Value = T;
}

pub trait SerdeKind {
    fn kind(&self) -> SerdeTag;
}
// Receiver `&Probe` matches this impl directly, so it wins over the autoref fallback whenever the bounds hold.
impl<'a, T: Clone + Serialize + Deserialize<'static> + 'static> SerdeKind for Probe<'a, T> {
    fn kind(&self) -> SerdeTag {
        SerdeTag
    }
}

pub trait PlainKind {
    fn kind(&self) -> PlainTag;
}
impl<'a, T> PlainKind for &Probe<'a, T> {
    fn kind(&self) -> PlainTag {
        PlainTag
    }
}

impl SerdeTag {
    pub fn make<T: Clone + Serialize + Deserialize<'static> + 'static>(
        self,
        key: Option<&str>,
        init: T,
    ) -> RwSignal<T> {
        match key {
            Some(key) => crate::hot_signal(key, init),
            None => reactive_core::signal(init),
        }
    }
}
impl PlainTag {
    pub fn make<T: 'static>(self, key: Option<&str>, init: T) -> RwSignal<T> {
        let _ = key;
        reactive_core::signal(init)
    }
}

/// A `[logic]` signal binding, as the rsx transpiler emits it in every build: with `@key "…",` (hot-reload builds) a serde-able value is kept across a dylib swap through [`crate::hot_signal`], and anything else is a plain signal.
///
/// The probe runs keyed or not, so a value whose type is only settled after its declaration (`None` for an `Option<NotSerde>`) fails alike in every build: it is probed as `Option<_>`, which picks serde and then fails its bounds. `type RwSignal<T>,` before the value fixes `T` first.
#[macro_export]
macro_rules! signal_auto {
    (@key $key:expr, type $signal:ty, $init:expr $(,)?) => {
        $crate::signal_auto!(@make ::core::option::Option::Some($key), <$signal as $crate::probe::SignalValue>::Value, $init)
    };
    (@key $key:expr, $init:expr $(,)?) => {
        $crate::signal_auto!(@make ::core::option::Option::Some($key), _, $init)
    };
    (type $signal:ty, $init:expr $(,)?) => {
        $crate::signal_auto!(@make ::core::option::Option::None, <$signal as $crate::probe::SignalValue>::Value, $init)
    };
    (@make $key:expr, $value:ty, $init:expr) => {{
        #[allow(unused_imports)]
        use $crate::probe::{PlainKind as _, SerdeKind as _};
        let __rsx_init: $value = $init;
        (&$crate::probe::Probe(&__rsx_init))
            .kind()
            .make($key, __rsx_init)
    }};
    ($init:expr $(,)?) => {
        $crate::signal_auto!(@make ::core::option::Option::None, _, $init)
    };
}
