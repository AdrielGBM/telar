use super::*;
use geometry_core::Point;
use renderer_core::{FontFamily, TextWrap};

fn css_of(style: &TextStyle) -> String {
    let mut out = String::new();
    text_style(style, crate::document::DEFAULT_ROOT_FONT_SIZE, &mut out);
    out
}

/// The document's default collapses a newline to a space and a run of spaces to one; Telar's model does neither, and a paragraph written on several lines came out as a single line.
#[test]
fn the_lines_an_author_wrote_stay_lines() {
    assert!(
        css_of(&TextStyle::new(12.0, Color::BLACK)).contains("white-space:pre-wrap;"),
        "wrapping text has to keep its breaks and still wrap"
    );
}

#[test]
fn text_that_must_not_wrap_still_keeps_its_spaces() {
    let style = TextStyle::new(12.0, Color::BLACK).with_text_wrap(TextWrap::NoWrap);
    let css = css_of(&style);
    assert!(css.contains("white-space:pre;"), "{css}");
    assert!(!css.contains("pre-wrap"), "{css}");
    assert!(!css.contains("overflow-wrap"), "{css}");
}

/// The line clamp marks only the lines it drops, so a line that never breaks ran past its box cut with no ellipsis, where every other target ends it in one.
#[test]
fn a_clamped_line_that_never_breaks_ends_in_an_ellipsis_where_its_box_does() {
    let max = std::num::NonZeroU16::MIN;
    let unbroken = TextStyle::new(12.0, Color::BLACK).with_text_wrap(TextWrap::NoWrap);
    let marked = css_of(&unbroken.clone().with_clamp(max, true));
    assert!(marked.contains("text-overflow:ellipsis;"), "{marked}");
    assert!(marked.contains("overflow:hidden;"), "{marked}");
    let unmarked = css_of(&unbroken.with_clamp(max, false));
    assert!(!unmarked.contains("text-overflow"), "{unmarked}");
}

/// A word wider than its box breaks between grapheme clusters, as the measurers break it, instead of running past the edge they measured.
#[test]
fn a_word_wider_than_its_box_breaks_inside_itself() {
    let css = css_of(&TextStyle::new(12.0, Color::BLACK));
    assert!(css.contains("overflow-wrap:break-word;"), "{css}");
}

/// `color` takes a color, so a gradient written there was dropped and the glyphs came out in whatever they had inherited — the page's black, under a dark theme as much as a light one.
#[test]
fn glyphs_filled_with_a_gradient_are_a_background_clipped_to_them() {
    let gradient = Gradient::linear(
        Point::new(0.0, 0.0),
        Point::new(40.0, 0.0),
        &[(0.0, Color::BLACK), (1.0, Color::WHITE)],
    );
    let style = TextStyle::new(12.0, Paint::Gradient(gradient));
    let css = css_of(&style);
    assert!(
        !css.contains("color:linear-gradient"),
        "a color property cannot carry a gradient: {css}"
    );
    assert!(css.contains("background-image:linear-gradient("), "{css}");
    assert!(css.contains("background-clip:text;"), "{css}");
    assert!(css.contains("color:transparent;"), "{css}");
    assert!(
        text_claims_background(&style),
        "and so it cannot share an element with a box that paints one"
    );
}

#[test]
fn a_color_is_still_just_a_color() {
    let style = TextStyle::new(12.0, Color::BLACK);
    assert!(
        css_of(&style).contains("color:#000000;"),
        "{}",
        css_of(&style)
    );
    assert!(
        !text_claims_background(&style),
        "a plain color must not claim a background: {}",
        css_of(&style)
    );
}

/// Drawn on every other backend and on none of this one, so text that leaned on it for contrast had none.
#[test]
fn a_shadow_behind_the_glyphs_is_drawn() {
    let style = TextStyle::new(12.0, Color::WHITE).with_text_shadow(Shadow {
        offset_x: 0.0,
        offset_y: 1.0,
        blur_radius: 3.0,
        spread: 4.0,
        color: Color::BLACK,
    });
    let css = css_of(&style);
    assert!(
        css.contains("text-shadow:0px 1px 3px #000000;"),
        "and no spread, which `text-shadow` has no length for: {css}"
    );
}

/// The bug: a generic quoted like a face name never reached the browser as the keyword it was — `"monospace"` is not the same declaration as `monospace`.
#[test]
fn a_generic_family_goes_out_unquoted() {
    let style = TextStyle::new(12.0, Color::BLACK).with_font_family(FontFamily::Monospace);
    let css = css_of(&style);
    assert!(
        css.contains("font-family:monospace;"),
        "the generic has to reach the browser as its own keyword, not a quoted string: {css}"
    );
}

/// The default sans-serif names nothing, so it declares nothing and leaves the document's own stylesheet to decide — unchanged since before there was a generic to name.
#[test]
fn the_default_sans_serif_declares_nothing() {
    let style = TextStyle::new(12.0, Color::BLACK);
    assert!(
        !css_of(&style).contains("font-family"),
        "{}",
        css_of(&style)
    );
}

/// A bare name with no author-written fallback still degrades to sans-serif, as it always has.
#[test]
fn a_named_family_is_quoted_with_a_sans_serif_fallback() {
    let style = TextStyle::new(12.0, Color::BLACK).with_font_family(FontFamily::named("Iosevka"));
    let css = css_of(&style);
    assert!(
        css.contains(r#"font-family:"Iosevka",sans-serif;"#),
        "{css}"
    );
}

/// A quote inside a family name would otherwise close the CSS string early and let the rest of the name run as raw CSS.
#[test]
fn a_family_name_with_a_quote_is_escaped() {
    let style =
        TextStyle::new(12.0, Color::BLACK).with_font_family(FontFamily::named(r#"Weird"Face"#));
    let css = css_of(&style);
    assert!(
        css.contains(r#"font-family:"Weird\"Face",sans-serif;"#),
        "{css}"
    );
}

#[test]
fn a_family_name_cannot_end_its_string_and_add_declarations() {
    let style = TextStyle::new(12.0, Color::BLACK)
        .with_font_family(FontFamily::named("Face\\\n;color:red</style>\u{1}"));
    let css = css_of(&style);
    assert!(
        css.contains(r#"font-family:"Face\\\a ;color:red\3c /style>\1 ",sans-serif;"#),
        "{css}"
    );
}

/// An explicit fallback list is emitted in the order the author wrote it, with no extra generic appended after it — the author already chose where the chain ends.
#[test]
fn a_stack_is_emitted_in_order_with_no_extra_fallback() {
    let style = TextStyle::new(12.0, Color::BLACK).with_font_family(FontFamily::stack([
        FontFamily::named("Iosevka"),
        FontFamily::Monospace,
    ]));
    let css = css_of(&style);
    assert!(css.contains(r#"font-family:"Iosevka",monospace;"#), "{css}");
}

#[test]
fn axes_and_features_are_the_settings_a_browser_reads() {
    let style = TextStyle::new(16.0, Color::BLACK)
        .with_font_variations(
            renderer_core::FontVariations::new()
                .with("wght", 650.0)
                .with("wdth", 87.5),
        )
        .with_font_features(renderer_core::FontFeatures::new().with("tnum", 1));
    let css = css_of(&style);
    assert!(
        css.contains("font-variation-settings:\"wdth\" 87.5, \"wght\" 650"),
        "{css}"
    );
    assert!(css.contains("font-feature-settings:\"tnum\" 1"), "{css}");
    assert!(
        !css_of(&TextStyle::new(16.0, Color::BLACK)).contains("font-variation-settings"),
        "a face left alone says nothing"
    );
}

#[test]
fn a_text_case_is_a_text_transform_so_the_document_keeps_what_was_written() {
    let style = TextStyle::new(12.0, Color::BLACK).with_text_case(renderer_core::TextCase::Upper);
    assert!(css_of(&style).contains("text-transform:uppercase;"));
    assert!(!css_of(&TextStyle::new(12.0, Color::BLACK)).contains("text-transform"));
}

#[test]
fn an_underline_is_the_text_decoration_longhands_without_skipping_ink() {
    let style = TextStyle::new(12.0, Color::BLACK)
        .with_underline(true)
        .with_underline_offset(4.0)
        .with_decoration_thickness(2.0)
        .with_decoration_color(Color::from_rgb_u8(255, 0, 0));
    let css = css_of(&style);
    for declaration in [
        "text-decoration-line:underline;",
        "text-decoration-skip-ink:none;",
        "text-underline-offset:4px;",
        "text-decoration-thickness:2px;",
        "text-decoration-color:",
    ] {
        assert!(css.contains(declaration), "{declaration} in {css}");
    }
    let from_font = css_of(&TextStyle::new(12.0, Color::BLACK).with_underline(true));
    assert!(!from_font.contains("text-underline-offset"), "{from_font}");
    assert!(!from_font.contains("text-decoration-color"), "{from_font}");
}

#[test]
fn a_span_says_its_own_case_and_underline_in_em_as_written() {
    let mut css = String::new();
    span_style(
        &renderer_core::Declared::default()
            .with_text_case(renderer_core::TextCase::Capitalize)
            .with_underline(true)
            .with_underline_offset(renderer_core::TextLength::Em(0.18)),
        crate::document::DEFAULT_ROOT_FONT_SIZE,
        &mut css,
    );
    assert!(css.contains("text-transform:capitalize;"), "{css}");
    assert!(css.contains("text-decoration-line:underline;"), "{css}");
    assert!(css.contains("text-underline-offset:0.18em;"), "{css}");
}

#[test]
fn a_strike_through_is_a_line_through_beside_or_instead_of_the_underline() {
    let struck = css_of(&TextStyle::new(12.0, Color::BLACK).with_strikethrough(true));
    assert!(
        struck.contains("text-decoration-line:line-through;"),
        "{struck}"
    );
    let both = css_of(
        &TextStyle::new(12.0, Color::BLACK)
            .with_underline(true)
            .with_strikethrough(true),
    );
    assert!(
        both.contains("text-decoration-line:underline line-through;"),
        "{both}"
    );
    let mut css = String::new();
    span_style(
        &renderer_core::Declared::default().with_strikethrough(true),
        crate::document::DEFAULT_ROOT_FONT_SIZE,
        &mut css,
    );
    assert!(css.contains("text-decoration-line:line-through;"), "{css}");
}

#[test]
fn a_wavy_underline_is_the_documents_own_wavy_line() {
    let wavy = css_of(
        &TextStyle::new(12.0, Color::BLACK)
            .with_underline(true)
            .with_decoration_style(renderer_core::DecorationStyle::Wavy),
    );
    assert!(wavy.contains("text-decoration-style:wavy;"), "{wavy}");
    let straight = css_of(&TextStyle::new(12.0, Color::BLACK).with_underline(true));
    assert!(!straight.contains("text-decoration-style"), "{straight}");
    let mut css = String::new();
    span_style(
        &renderer_core::Declared::default()
            .with_underline(true)
            .with_decoration_style(renderer_core::DecorationStyle::Wavy),
        crate::document::DEFAULT_ROOT_FONT_SIZE,
        &mut css,
    );
    assert!(css.contains("text-decoration-style:wavy;"), "{css}");
}

#[test]
fn a_backdrop_blur_radius_is_half_as_a_css_deviation() {
    assert_eq!(backdrop_filter(20.0), "blur(10px)");
}

/// A text's size is written in `rem`, so the browser's text size setting reaches it: at the default root a size in pixels is that many sixteenths of a `rem`, and at a root the reader enlarged, the size layout already scaled comes back to the same `rem`.
#[test]
fn a_run_s_font_size_is_written_in_rem_of_the_root() {
    assert!(
        css_of(&TextStyle::new(20.0, Color::BLACK)).contains("font-size:1.25rem;"),
        "{}",
        css_of(&TextStyle::new(20.0, Color::BLACK))
    );
    let mut enlarged = String::new();
    text_style(&TextStyle::new(25.0, Color::BLACK), 20.0, &mut enlarged);
    assert!(enlarged.contains("font-size:1.25rem;"), "{enlarged}");
}

#[test]
fn a_span_s_size_in_pixels_is_written_in_rem_and_one_in_em_stays_em() {
    let css = |size: renderer_core::TextLength| {
        let mut css = String::new();
        span_style(
            &renderer_core::Declared::default().with_font_size(size),
            crate::document::DEFAULT_ROOT_FONT_SIZE,
            &mut css,
        );
        css
    };
    assert_eq!(
        css(renderer_core::TextLength::Px(24.0)),
        "font-size:1.5rem;"
    );
    assert_eq!(css(renderer_core::TextLength::Em(1.5)), "font-size:1.5em;");
}

/// A paragraph reading in the direction of its own first letter says so on the text, since the document would otherwise set it in the direction of the boxes around it; one reading in its box's says nothing and keeps the document's.
#[test]
fn text_reading_in_its_own_direction_declares_it() {
    let boxed = TextStyle::new(12.0, Color::BLACK).with_direction(semantics_core::Direction::Rtl);
    assert!(!css_of(&boxed).contains("direction"), "{}", css_of(&boxed));
    let own = css_of(&boxed.clone().with_direction_of("https://"));
    assert!(own.contains("direction:ltr;"), "{own}");
    let unlettered = css_of(&boxed.with_direction_of("42"));
    assert!(unlettered.contains("direction:rtl;"), "{unlettered}");
}
