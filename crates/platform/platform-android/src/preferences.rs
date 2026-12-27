//! Android's [`SystemPreferences`]: night mode from the configuration, the rest, the font scale among them, from the settings providers and `LocaleList` over JNI, and the date from the system clock and time zone.

use android_activity::AndroidApp;
use android_activity::ndk::configuration::{Configuration, UiModeNight};
use jni::objects::{JObject, JString, JValue};
use jni::{Env, JavaVM, jni_sig, jni_str};
use platform_core::{
    ColorScheme, LocalDate, LocaleTag, RegionalPreferences, SystemPreferences, TextScale,
};

use crate::preference_values::{
    animator_scale_reduces_motion, configuration_locale, regional_preferences, split_language_tags,
};

/// Everything the device answers right now, with `today` as the date.
///
/// The configuration is read from the **asset manager**, not from `AndroidApp::config()`. That cached `ConfigurationRef` is only refreshed when android-activity receives NativeActivity's `onConfigurationChanged`, and that callback does not always arrive: on a Redmi/HyperOS device the system applied `night` to the activity while the cached config stayed on its launch value for the life of the process. The asset manager tracks the change either way.
pub(crate) fn read(app: &AndroidApp, today: Option<LocalDate>) -> SystemPreferences {
    let configuration = Configuration::from_asset_manager(&app.asset_manager());
    let color_scheme = match configuration.ui_mode_night() {
        UiModeNight::Yes => Some(ColorScheme::Dark),
        UiModeNight::No => Some(ColorScheme::Light),
        _ => None,
    };
    let java = from_java(app).unwrap_or_else(|error| {
        tracing::debug!(%error, "system preferences unreachable over JNI");
        FromJava::default()
    });
    let locales = if java.locales.is_empty() {
        configuration_locale(
            configuration.language().as_deref(),
            configuration.country().as_deref(),
        )
        .into_iter()
        .collect()
    } else {
        java.locales
    };
    SystemPreferences {
        color_scheme,
        reduced_motion: java.reduced_motion,
        high_contrast: java.high_contrast,
        locales,
        regional: java.regional,
        text_scale: java.text_scale,
        today,
    }
}

#[derive(Default)]
struct FromJava {
    reduced_motion: Option<bool>,
    high_contrast: Option<bool>,
    locales: Vec<LocaleTag>,
    regional: RegionalPreferences,
    text_scale: TextScale,
}

fn from_java(app: &AndroidApp) -> jni::errors::Result<FromJava> {
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let activity = app.activity_as_ptr();
    vm.attach_current_thread(|env| {
        let activity = unsafe { JObject::from_raw(env, activity.cast()) };
        let resolver = env
            .call_method(
                &activity,
                jni_str!("getContentResolver"),
                jni_sig!("()Landroid/content/ContentResolver;"),
                &[],
            )?
            .l()?;
        let tags = language_tags(env, &activity).unwrap_or_default();
        let clock = clock_setting(env, &resolver).ok().flatten();
        Ok(FromJava {
            reduced_motion: animator_duration_scale(env, &resolver)
                .ok()
                .map(animator_scale_reduces_motion),
            high_contrast: high_text_contrast(env, &resolver).ok(),
            locales: split_language_tags(&tags),
            regional: regional_preferences(&tags, clock.as_deref()),
            text_scale: font_scale(env, &resolver)
                .ok()
                .and_then(TextScale::new)
                .unwrap_or(TextScale::UNSCALED),
        })
    })
}

fn animator_duration_scale(env: &mut Env, resolver: &JObject) -> jni::errors::Result<f32> {
    let name = env.new_string("animator_duration_scale")?;
    env.call_static_method(
        jni_str!("android/provider/Settings$Global"),
        jni_str!("getFloat"),
        jni_sig!("(Landroid/content/ContentResolver;Ljava/lang/String;F)F"),
        &[
            JValue::Object(resolver),
            JValue::Object(&name),
            JValue::Float(1.0),
        ],
    )?
    .f()
}

/// The font size the display settings set, as `Configuration.fontScale` carries it to every app.
fn font_scale(env: &mut Env, resolver: &JObject) -> jni::errors::Result<f32> {
    let name = env.new_string("font_scale")?;
    env.call_static_method(
        jni_str!("android/provider/Settings$System"),
        jni_str!("getFloat"),
        jni_sig!("(Landroid/content/ContentResolver;Ljava/lang/String;F)F"),
        &[
            JValue::Object(resolver),
            JValue::Object(&name),
            JValue::Float(1.0),
        ],
    )?
    .f()
}

/// The hours the clock was set to count, `12` or `24`, and `None` while it follows the locale.
fn clock_setting(env: &mut Env, resolver: &JObject) -> jni::errors::Result<Option<String>> {
    let name = env.new_string("time_12_24")?;
    let value = env
        .call_static_method(
            jni_str!("android/provider/Settings$System"),
            jni_str!("getString"),
            jni_sig!("(Landroid/content/ContentResolver;Ljava/lang/String;)Ljava/lang/String;"),
            &[JValue::Object(resolver), JValue::Object(&name)],
        )?
        .l()?;
    if value.is_null() {
        return Ok(None);
    }
    let value = env.cast_local::<JString>(value)?;
    value.try_to_string(env).map(Some)
}

// `high_text_contrast_enabled` is not in the public SDK, but `Settings.Secure` reads any key by name, and it is the switch the accessibility settings flip.
fn high_text_contrast(env: &mut Env, resolver: &JObject) -> jni::errors::Result<bool> {
    let name = env.new_string("high_text_contrast_enabled")?;
    let value = env
        .call_static_method(
            jni_str!("android/provider/Settings$Secure"),
            jni_str!("getInt"),
            jni_sig!("(Landroid/content/ContentResolver;Ljava/lang/String;I)I"),
            &[
                JValue::Object(resolver),
                JValue::Object(&name),
                JValue::Int(0),
            ],
        )?
        .i()?;
    Ok(value == 1)
}

// `Configuration.getLocales()` is API 24; below that the call fails and the caller falls back to the configuration's single locale.
fn language_tags(env: &mut Env, activity: &JObject) -> jni::errors::Result<String> {
    let resources = env
        .call_method(
            activity,
            jni_str!("getResources"),
            jni_sig!("()Landroid/content/res/Resources;"),
            &[],
        )?
        .l()?;
    let configuration = env
        .call_method(
            &resources,
            jni_str!("getConfiguration"),
            jni_sig!("()Landroid/content/res/Configuration;"),
            &[],
        )?
        .l()?;
    let locales = env
        .call_method(
            &configuration,
            jni_str!("getLocales"),
            jni_sig!("()Landroid/os/LocaleList;"),
            &[],
        )?
        .l()?;
    let tags = env
        .call_method(
            &locales,
            jni_str!("toLanguageTags"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let tags = env.cast_local::<JString>(tags)?;
    tags.try_to_string(env)
}
