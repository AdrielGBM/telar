//! Whether the device's primary pointer can hover: its touch screen from the configuration, and whether a mouse is attached from `InputDevice` over JNI.

use android_activity::AndroidApp;
use android_activity::ndk::configuration::{Configuration, Touchscreen};
use jni::objects::{JIntArray, JValue};
use jni::{Env, JavaVM, jni_sig, jni_str};
use platform_core::PointerHover;

use crate::preference_values::pointer_hover;

/// `InputDevice.SOURCE_MOUSE`.
const SOURCE_MOUSE: i32 = 0x0000_2002;

/// What the device answers right now, its configuration read from the asset manager for the reason [`crate::preferences::read`] gives.
pub fn read(app: &AndroidApp) -> PointerHover {
    let configuration = Configuration::from_asset_manager(&app.asset_manager());
    let finger_touch = configuration.touchscreen() == Touchscreen::Finger;
    let mouse = has_mouse(app).unwrap_or_else(|error| {
        tracing::debug!(%error, "input devices unreachable over JNI");
        false
    });
    pointer_hover(finger_touch, mouse)
}

fn has_mouse(app: &AndroidApp) -> jni::errors::Result<bool> {
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| {
        let ids = env
            .call_static_method(
                jni_str!("android/view/InputDevice"),
                jni_str!("getDeviceIds"),
                jni_sig!("()[I"),
                &[],
            )?
            .l()?;
        let ids = env.cast_local::<JIntArray>(ids)?;
        let mut buffer = vec![0; ids.len(env)?];
        ids.get_region(env, 0, &mut buffer)?;
        for id in buffer {
            if is_mouse(env, id)? {
                return Ok(true);
            }
        }
        Ok(false)
    })
}

// A device unplugged between listing the ids and asking for it comes back null, and is no mouse.
fn is_mouse(env: &mut Env, id: i32) -> jni::errors::Result<bool> {
    let device = env
        .call_static_method(
            jni_str!("android/view/InputDevice"),
            jni_str!("getDevice"),
            jni_sig!("(I)Landroid/view/InputDevice;"),
            &[JValue::Int(id)],
        )?
        .l()?;
    if device.is_null() {
        return Ok(false);
    }
    env.call_method(
        &device,
        jni_str!("supportsSource"),
        jni_sig!("(I)Z"),
        &[JValue::Int(SOURCE_MOUSE)],
    )?
    .z()
}
