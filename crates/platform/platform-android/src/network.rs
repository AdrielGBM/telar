//! Whether the device has a network, as the system tells the app's `dev.telar.TelarActivity` and it tells [`connected`].

use std::sync::{Mutex, MutexGuard, PoisonError};

use android_activity::AndroidApp;
use jni::errors::{LogErrorAndDefault, Result};
use jni::objects::{JClass, JObject, JValue};
use jni::sys::jboolean;
use jni::{Env, NativeMethod, jni_sig, jni_str, native_method};
use platform_core::Connection;

use crate::intent::{telar_activity_class, with_activity};

type OnChange = Box<dyn Fn(Connection) + Send>;

// `connected` is a static Java method with nowhere to carry state, so what hears it waits here.
static ON_CHANGE: Mutex<Option<OnChange>> = Mutex::new(None);

fn listening() -> MutexGuard<'static, Option<OnChange>> {
    ON_CHANGE.lock().unwrap_or_else(PoisonError::into_inner)
}

// The macro's one-time ABI check calls `AtomicBool::fetch_update`, which this toolchain deprecates.
#[allow(deprecated)]
const CONNECTED: NativeMethod = native_method! {
    static fn connected(is_available: jboolean),
    error_policy = LogErrorAndDefault,
};

/// Calls `on_change` with whether the device has a network, from a thread of the system's, now and again as that changes, in place of what the last call was handed. Never calls it where the activity is not a `TelarActivity` or the app's manifest does not ask for `ACCESS_NETWORK_STATE`.
pub(crate) fn watch(app: &AndroidApp, on_change: impl Fn(Connection) + Send + 'static) {
    *listening() = Some(Box::new(on_change));
    match with_activity(app, follow) {
        Ok(true) => {}
        Ok(false) => tracing::debug!(
            "the network is not followed: the activity is not a TelarActivity or the manifest does not ask for ACCESS_NETWORK_STATE"
        ),
        Err(error) => tracing::warn!(%error, "the network could not be followed"),
    }
}

fn follow(env: &mut Env, activity: &JObject) -> Result<bool> {
    let Some(class) = telar_activity_class(env, activity)? else {
        return Ok(false);
    };
    // SAFETY: `native_method!` checked `connected` against the signature it registers.
    unsafe { env.register_native_methods(&class, &[CONNECTED]) }?;
    env.call_static_method(
        &class,
        jni_str!("watchNetwork"),
        jni_sig!("(Landroid/content/Context;)Z"),
        &[JValue::Object(activity)],
    )?
    .z()
}

fn connected<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    is_available: jboolean,
) -> Result<()> {
    if let Some(on_change) = listening().as_ref() {
        on_change(match is_available {
            true => Connection::Online,
            false => Connection::Offline,
        });
    }
    Ok(())
}
