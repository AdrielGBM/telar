//! The browser's answers as a `SystemPreferences`, against a real page. Needs a browser, so it runs under `wasm-bindgen-test` rather than `cargo test`.

#![cfg(target_arch = "wasm32")]

use platform_core::{ColorScheme, RegionalPreferences, TextScale};
use telar_platform_web::{MediaAnswers, read_system_preferences};
use wasm_bindgen::JsValue;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
fn the_page_reports_its_languages_in_order() {
    let languages: Vec<String> = web_sys::window()
        .unwrap()
        .navigator()
        .languages()
        .iter()
        .filter_map(|language| language.as_string())
        .collect();
    let preferences = read_system_preferences();
    if !languages.is_empty() {
        assert_eq!(
            preferences.locales,
            platform_core::platform_locales(languages)
        );
    }
    assert!(
        !preferences.locales.is_empty(),
        "a browser always has a language"
    );
}

#[wasm_bindgen_test]
fn regional_preferences_are_those_the_first_language_spells_out() {
    let reported = |languages: &[&str]| {
        let navigator = web_sys::window().unwrap().navigator();
        let listed: js_sys::Array = languages.iter().map(|tag| JsValue::from_str(tag)).collect();
        let own = js_sys::Object::new();
        js_sys::Reflect::set(&own, &"value".into(), &listed).unwrap();
        js_sys::Reflect::set(&own, &"configurable".into(), &true.into()).unwrap();
        js_sys::Object::define_property(&navigator, &"languages".into(), &own);
        let preferences = read_system_preferences();
        js_sys::Reflect::delete_property(&navigator, &"languages".into()).unwrap();
        preferences
    };
    let british = reported(&["en-GB", "en-US-u-fw-sat"]);
    assert_eq!(british.regional, RegionalPreferences::default());
    let chosen = reported(&["en-US-u-fw-mon-hc-h23", "es"]);
    assert_eq!(chosen.regional.to_string(), "fw-mon-hc-h23");
    assert_eq!(chosen.locales[0], platform_core::locale_tag!("en-US"));
}

#[wasm_bindgen_test]
fn a_modern_browser_answers_every_appearance_query() {
    let preferences = read_system_preferences();
    assert!(preferences.color_scheme.is_some());
    assert!(preferences.reduced_motion.is_some());
    assert!(preferences.high_contrast.is_some());
}

#[wasm_bindgen_test]
fn the_snapshot_agrees_with_the_dark_query() {
    let dark = web_sys::window()
        .unwrap()
        .match_media("(prefers-color-scheme: dark)")
        .unwrap()
        .unwrap()
        .matches();
    assert_eq!(
        read_system_preferences().color_scheme == Some(ColorScheme::Dark),
        dark
    );
}

#[wasm_bindgen_test]
fn unsupported_features_stay_unknown() {
    let preferences = MediaAnswers::default().into_preferences(
        Vec::new(),
        RegionalPreferences::default(),
        TextScale::UNSCALED,
        None,
    );
    assert_eq!(preferences.color_scheme, None);
    assert_eq!(preferences.reduced_motion, None);
    assert_eq!(preferences.high_contrast, None);
}

#[wasm_bindgen_test]
fn forced_colors_count_as_more_contrast() {
    let preferences = MediaAnswers {
        more_contrast: Some(false),
        forced_colors: Some(true),
        ..MediaAnswers::default()
    }
    .into_preferences(
        Vec::new(),
        RegionalPreferences::default(),
        TextScale::UNSCALED,
        None,
    );
    assert_eq!(preferences.high_contrast, Some(true));

    let preferences = MediaAnswers {
        more_contrast: Some(false),
        forced_colors: None,
        ..MediaAnswers::default()
    }
    .into_preferences(
        Vec::new(),
        RegionalPreferences::default(),
        TextScale::UNSCALED,
        None,
    );
    assert_eq!(preferences.high_contrast, Some(false));
}

#[wasm_bindgen_test]
fn a_light_or_dark_answer_names_the_scheme() {
    let dark = MediaAnswers {
        dark: Some(true),
        light: Some(false),
        ..MediaAnswers::default()
    };
    let light = MediaAnswers {
        dark: Some(false),
        light: Some(true),
        ..MediaAnswers::default()
    };
    assert_eq!(
        dark.into_preferences(
            Vec::new(),
            RegionalPreferences::default(),
            TextScale::UNSCALED,
            None,
        )
        .color_scheme,
        Some(ColorScheme::Dark)
    );
    assert_eq!(
        light
            .into_preferences(
                Vec::new(),
                RegionalPreferences::default(),
                TextScale::UNSCALED,
                None,
            )
            .color_scheme,
        Some(ColorScheme::Light)
    );
}

#[wasm_bindgen_test]
fn the_text_scale_follows_the_root_font_size() {
    let root = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .document_element()
        .unwrap();
    root.set_attribute("style", "font-size:24px").unwrap();
    let scaled = read_system_preferences().text_scale;
    root.remove_attribute("style").unwrap();
    assert_eq!(scaled.get(), 1.5);
}

#[wasm_bindgen_test]
fn today_is_the_date_the_browser_shows_where_the_reader_is() {
    let before = js_sys::Date::new_0();
    let today = read_system_preferences()
        .today
        .expect("a browser always knows the date");
    let after = js_sys::Date::new_0();
    let date_of = |date: &js_sys::Date| {
        (
            date.get_full_year() as i32,
            date.get_month() as u8 + 1,
            date.get_date() as u8,
        )
    };
    let read = (today.year(), today.month(), today.day());
    assert!(
        read == date_of(&before) || read == date_of(&after),
        "the date read is the browser's local one"
    );
}
