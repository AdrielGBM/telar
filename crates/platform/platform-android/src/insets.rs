//! The part of the window Android keeps for itself — status and navigation bars, a display cutout, the soft keyboard while it is up — read from the decor view's root `WindowInsets` over JNI. The app's `dev.telar.TelarActivity` tells [`insets_changed`] when to read it again.

use std::sync::{Mutex, MutexGuard, PoisonError};

use android_activity::AndroidApp;
use geometry_core::Insets;
use jni::errors::{LogErrorAndDefault, Result};
use jni::objects::{JClass, JObject};
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str, native_method};

use crate::intent::{TELAR_ACTIVITY, telar_activity_class, with_activity};

type OnChange = Box<dyn Fn() + Send>;

// `insetsChanged` is a static Java method with nowhere to carry state, so what hears it waits here.
static ON_CHANGE: Mutex<Option<OnChange>> = Mutex::new(None);

fn listening() -> MutexGuard<'static, Option<OnChange>> {
    ON_CHANGE.lock().unwrap_or_else(PoisonError::into_inner)
}

// The macro's one-time ABI check calls `AtomicBool::fetch_update`, which this toolchain deprecates.
#[allow(deprecated)]
const INSETS_CHANGED: NativeMethod = native_method! {
    static fn insets_changed(),
    error_policy = LogErrorAndDefault,
};

/// Calls `on_change` from the activity's own thread each time the system keeps another part of the window for itself, in place of what the last call was handed. Never calls it where the activity is not a `TelarActivity`.
pub(crate) fn watch(app: &AndroidApp, on_change: impl Fn() + Send + 'static) {
    *listening() = Some(Box::new(on_change));
    match with_activity(app, follow) {
        Ok(true) => {}
        Ok(false) => tracing::warn!(
            "the activity is not a {TELAR_ACTIVITY}, so the soft keyboard may cover what is under it"
        ),
        Err(error) => tracing::warn!(%error, "the window insets could not be followed"),
    }
}

fn follow(env: &mut Env, activity: &JObject) -> Result<bool> {
    let Some(class) = telar_activity_class(env, activity)? else {
        return Ok(false);
    };
    // SAFETY: `native_method!` checked `insets_changed` against the signature it registers.
    unsafe { env.register_native_methods(&class, &[INSETS_CHANGED]) }?;
    env.call_method(activity, jni_str!("watchInsets"), jni_sig!("()V"), &[])?;
    Ok(true)
}

fn insets_changed<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> Result<()> {
    if let Some(on_change) = listening().as_ref() {
        on_change();
    }
    Ok(())
}

/// The window's safe area in logical units, `scale_factor` physical pixels to one. `None` while the view has no insets to give, before it is attached to its window.
pub(crate) fn read(app: &AndroidApp, scale_factor: f64) -> Option<Insets> {
    let [top, right, bottom, left] = physical(app)
        .inspect_err(|error| tracing::debug!(%error, "window insets unreachable over JNI"))
        .ok()??;
    let logical = |px: i32| (px.max(0) as f64 / scale_factor.max(f64::EPSILON)) as f32;
    Some(Insets::new(
        logical(top),
        logical(right),
        logical(bottom),
        logical(left),
    ))
}

fn physical(app: &AndroidApp) -> Result<Option<[i32; 4]>> {
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let activity = app.activity_as_ptr();
    vm.attach_current_thread(|env| {
        let activity = unsafe { JObject::from_raw(env, activity.cast()) };
        let window = env
            .call_method(
                &activity,
                jni_str!("getWindow"),
                jni_sig!("()Landroid/view/Window;"),
                &[],
            )?
            .l()?;
        let decor = env
            .call_method(
                &window,
                jni_str!("getDecorView"),
                jni_sig!("()Landroid/view/View;"),
                &[],
            )?
            .l()?;
        let insets = env
            .call_method(
                &decor,
                jni_str!("getRootWindowInsets"),
                jni_sig!("()Landroid/view/WindowInsets;"),
                &[],
            )?
            .l()?;
        if insets.is_null() {
            return Ok(None);
        }
        let sdk = env
            .get_static_field(
                jni_str!("android/os/Build$VERSION"),
                jni_str!("SDK_INT"),
                jni_sig!("I"),
            )?
            .i()?;
        if sdk >= 30 {
            kept_by_the_system(env, &insets).map(Some)
        } else {
            system_window(env, &insets).map(Some)
        }
    })
}

// `WindowInsets.getInsets(int)` is API 30: the bars, the cutout and the soft keyboard together, which is everything a layout has to keep clear of.
fn kept_by_the_system(env: &mut Env, insets: &JObject) -> Result<[i32; 4]> {
    let kind = |env: &mut Env, name| -> Result<i32> {
        env.call_static_method(
            jni_str!("android/view/WindowInsets$Type"),
            name,
            jni_sig!("()I"),
            &[],
        )?
        .i()
    };
    let types = kind(env, jni_str!("systemBars"))?
        | kind(env, jni_str!("displayCutout"))?
        | kind(env, jni_str!("ime"))?;
    let edges = env
        .call_method(
            insets,
            jni_str!("getInsets"),
            jni_sig!("(I)Landroid/graphics/Insets;"),
            &[jni::objects::JValue::Int(types)],
        )?
        .l()?;
    let side =
        |env: &mut Env, name| -> Result<i32> { env.get_field(&edges, name, jni_sig!("I"))?.i() };
    Ok([
        side(env, jni_str!("top"))?,
        side(env, jni_str!("right"))?,
        side(env, jni_str!("bottom"))?,
        side(env, jni_str!("left"))?,
    ])
}

// Below API 30 the system-window insets are the bars and the soft keyboard, which the native activity asks to be counted; a cutout is folded into them where the device reports one.
fn system_window(env: &mut Env, insets: &JObject) -> Result<[i32; 4]> {
    let side = |env: &mut Env, name| -> Result<i32> {
        env.call_method(insets, name, jni_sig!("()I"), &[])?.i()
    };
    Ok([
        side(env, jni_str!("getSystemWindowInsetTop"))?,
        side(env, jni_str!("getSystemWindowInsetRight"))?,
        side(env, jni_str!("getSystemWindowInsetBottom"))?,
        side(env, jni_str!("getSystemWindowInsetLeft"))?,
    ])
}
