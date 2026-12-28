//! What the system asks of where the app is: back, and the links opened into it while it runs. The app's `dev.telar.TelarActivity` hears both and tells [`pressed_back`] and [`opened`].

use std::sync::{Mutex, MutexGuard, PoisonError};

use android_activity::AndroidApp;
use jni::errors::{LogErrorAndDefault, Result};
use jni::objects::{JClass, JObject, JString, JValue};
use jni::{Env, NativeMethod, jni_sig, jni_str, native_method};

use crate::intent::{TELAR_ACTIVITY, telar_activity_class, with_activity};

/// What the system asked for.
pub(crate) enum Asked {
    /// To go back, while the app [answers it](handle_back).
    Back,
    /// To show the address a link names.
    Open(String),
}

type OnAsked = Box<dyn Fn(Asked) + Send>;

// Both are static Java methods with nowhere to carry state, so what hears them waits here.
static ON_ASKED: Mutex<Option<OnAsked>> = Mutex::new(None);

fn listening() -> MutexGuard<'static, Option<OnAsked>> {
    ON_ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tell(asked: Asked) {
    if let Some(on_asked) = listening().as_ref() {
        on_asked(asked);
    }
}

// The macro's one-time ABI check calls `AtomicBool::fetch_update`, which this toolchain deprecates.
#[allow(deprecated)]
const PRESSED_BACK: NativeMethod = native_method! {
    static fn pressed_back(),
    error_policy = LogErrorAndDefault,
};

// As above.
#[allow(deprecated)]
const OPENED: NativeMethod = native_method! {
    static fn opened(uri: JString),
    error_policy = LogErrorAndDefault,
};

/// Calls `on_asked` with each thing the system asks for, from the activity's own thread, in place of what the last call was handed. Never calls it where the activity is not a `TelarActivity`.
pub(crate) fn follow(app: &AndroidApp, on_asked: impl Fn(Asked) + Send + 'static) {
    *listening() = Some(Box::new(on_asked));
    match with_activity(app, register) {
        Ok(true) => {}
        Ok(false) => tracing::warn!(
            "the activity is not a {TELAR_ACTIVITY}, so a link opens in the app only as it starts"
        ),
        Err(error) => {
            tracing::warn!(%error, "links opened into the running app cannot be followed");
        }
    }
}

fn register(env: &mut Env, activity: &JObject) -> Result<bool> {
    let Some(class) = telar_activity_class(env, activity)? else {
        return Ok(false);
    };
    // SAFETY: `native_method!` checked both against the signatures it registers.
    unsafe { env.register_native_methods(&class, &[PRESSED_BACK, OPENED]) }?;
    Ok(true)
}

/// Says whether back is the app's to answer. While it is not, the system leaves the app itself and shows where that goes as the gesture is made, on the versions that do.
pub(crate) fn handle_back(app: &AndroidApp, is_handled: bool) {
    let told = with_activity(app, |env, activity| {
        if telar_activity_class(env, activity)?.is_some() {
            env.call_method(
                activity,
                jni_str!("handleBack"),
                jni_sig!("(Z)V"),
                &[JValue::Bool(is_handled)],
            )?;
        }
        Ok(())
    });
    if let Err(error) = told {
        tracing::warn!(%error, "the activity was not told who answers back");
    }
}

fn pressed_back<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> Result<()> {
    tell(Asked::Back);
    Ok(())
}

fn opened<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    uri: JString<'local>,
) -> Result<()> {
    tell(Asked::Open(uri.try_to_string(env)?));
    Ok(())
}
