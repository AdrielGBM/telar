//! A guide to telar's API: each concept a live example beside the `.rsx` file that makes it.

// Module tree (core/, shared/) is declared by `telar::app!`.
telar::app!(
    core::theme::SandboxTheme,
    {
        let modes = core::theme::register_modes();
        // Open following the OS light/dark preference (modern for light, midnight for dark); the theme select in the top bar overrides it until the next OS change.
        telar::follow_system_scheme(&modes.modern, &modes.midnight);
        telar::follow_locale_direction();
        telar::follow_location_locale(
            [
                telar::locale_tag!("en"),
                telar::locale_tag!("es"),
                telar::locale_tag!("ar"),
            ],
            telar::locale_tag!("en"),
        );
    },
    app_config(),
    core::app::SandboxRoot
);

/// The faces this app shapes its text in.
///
/// A browser build that shapes its own glyphs has to bring them: there is no font directory behind a page, so a shaper handed nothing finds nothing and every string measures to zero. Every other target reads the system's.
///
/// One that draws as a document shapes nothing — the browser lays the text out in its own fonts — and the face would be three quarters of a megabyte in a module that never opens it.
fn app_config() -> telar::AppConfig {
    #[allow(unused_mut)]
    let mut config = telar::AppConfig::default();
    #[cfg(target_arch = "wasm32")]
    if telar::SHAPES_TEXT {
        config.fonts.push(telar::FontAsset::embedded(include_bytes!(
            "../assets/fonts/DejaVuSans.ttf"
        )));
        config.font_family = Some(telar::FontFamily::named("DejaVu Sans"));
    }
    config
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;

#[cfg(test)]
#[path = "nav.test.rs"]
mod nav;

#[cfg(test)]
#[path = "features/moved_boxes.test.rs"]
mod moved_boxes_tests;
