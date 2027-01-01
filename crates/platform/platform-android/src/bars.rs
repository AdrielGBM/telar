//! How the system draws its clock, icons and buttons over the app, which the app's `dev.telar.TelarActivity` sets on its window.

use android_activity::AndroidApp;
use jni::objects::JValue;
use jni::{jni_sig, jni_str};
use platform_core::ColorScheme;

use crate::intent::{telar_activity_class, with_activity};

/// Has the system draw its bars to be read over a `ground`: dark over a light one, light over a dark one. Left as the app's Android theme has them where the activity is not a `TelarActivity`.
pub(crate) fn draw_over(app: &AndroidApp, ground: ColorScheme) {
    let told = with_activity(app, |env, activity| {
        if telar_activity_class(env, activity)?.is_some() {
            env.call_method(
                activity,
                jni_str!("drawBarsOver"),
                jni_sig!("(Z)V"),
                &[JValue::Bool(ground == ColorScheme::Light)],
            )?;
        }
        Ok(())
    });
    if let Err(error) = told {
        tracing::warn!(%error, "the activity was not told what its bars are drawn over");
    }
}
