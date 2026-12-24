use super::*;
use renderer_core::BlendMode;

fn emitted(mode: BlendMode) -> String {
    format!("BlendMode::{mode:?}")
}

/// The name a document's stylesheet gives `mode`, joined as every value of the language is.
fn spelled(mode: BlendMode) -> String {
    match mode {
        BlendMode::Plus => "plus".to_owned(),
        _ => mode.css_name().replace('-', "_"),
    }
}

#[test]
fn every_blend_mode_the_renderer_has_can_be_written() {
    for mode in BlendMode::ALL {
        assert_eq!(
            keyword(BLEND_VALUES, &spelled(mode)),
            Some(emitted(mode).as_str()),
            "{mode:?}"
        );
    }
}

#[test]
fn every_blend_spelling_offered_is_emitted_as_a_mode_the_renderer_has() {
    for (name, variant) in BLEND_VALUES {
        let named = BlendMode::ALL
            .into_iter()
            .find(|mode| emitted(*mode) == *variant)
            .unwrap_or_else(|| {
                panic!("`{name}` is emitted as `{variant}`, which is no `BlendMode`")
            });
        assert_eq!(spelled(named), *name, "{named:?}");
    }
}
