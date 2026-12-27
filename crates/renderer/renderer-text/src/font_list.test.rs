//! Which family of a `font_family` list each letter is set in, and at which weight. A process of its own, because the faces are all this process has.
//!
//! Each face is the test face at an em of its own, so the width of a letter says which face set it.

use std::sync::OnceLock;

use cosmic_text::{Fallback, PlatformFallback};
use geometry_core::Rect;
use renderer_core::{
    Color, Declared, FontAsset, FontFamily, FontStyle, FontWeight, Span, TextStyle,
};
use semantics_core::Direction;
use telar_renderer_text::{TextShaper, fonts};

#[path = "../test-fonts/drawn.rs"]
mod drawn;

use drawn::{Drawn, TEXT};

const ZHE: char = 'ж';
const HAN: char = '漢';
const GRIN: char = '😀';
const ARROW: char = '→';
const ALEF: char = 'א';
const BET: char = 'ב';
const GIMEL: char = 'ג';
const ACCENT: char = '\u{301}';
/// A character no face has.
const UNKNOWN: char = '\u{4e02}';

const DEFAULT: u16 = 2100;
const LATIN: u16 = 2400;
const LATIN_BOLD: u16 = 2500;
const FALLBACK: u16 = 8000;
const FALLBACK_BOLD: u16 = 9000;
const EMOJI: u16 = 8500;

/// The family this platform's glyphs fall back to first, and the one its emoji do.
fn fallback_families() -> (&'static str, &'static str) {
    let common = PlatformFallback.common_fallback();
    let emoji = common.iter().find(|name| name.contains("Emoji"));
    (common[0], emoji.expect("a platform with emoji"))
}

fn shaper() -> TextShaper {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let face = |family: &str, weight, drawn: Drawn| {
            FontAsset::bytes(drawn.bytes())
                .named(family)
                .with_weight(FontWeight::fixed(weight).unwrap())
        };
        let (fallback, emoji) = fallback_families();
        let every = &[
            (ZHE, 'W'),
            (HAN, 'W'),
            (ARROW, 'W'),
            (ALEF, 'W'),
            (BET, 'W'),
            (GIMEL, 'W'),
        ];
        let faces = vec![
            face("Default", 400, Drawn::at(DEFAULT).only(&[(ARROW, 'W')])),
            face("Latin", 400, Drawn::at(LATIN).letters_only()),
            face("Latin", 700, Drawn::at(LATIN_BOLD).letters_only()),
            face(
                "Cyrillic",
                400,
                Drawn::at(3000).only(&[(ZHE, 'W'), (HAN, 'W')]),
            ),
            face(
                "Cyrillic",
                700,
                Drawn::at(3100).only(&[(ZHE, 'W'), (HAN, 'W')]),
            ),
            face("Han", 400, Drawn::at(3500).only(&[(HAN, 'W')])),
            face("Regular Half", 400, Drawn::at(3700).only(&[(ZHE, 'W')])),
            face("Regular Half", 700, Drawn::at(3800).only(&[(HAN, 'W')])),
            face("Leaning", 400, Drawn::at(4000).only(&[(ZHE, 'W')])),
            face("Leaning", 400, Drawn::at(4100).only(&[(ZHE, 'W')])).with_style(FontStyle::Italic),
            face("Leaning", 700, Drawn::at(4200).only(&[(ZHE, 'W')])).with_style(FontStyle::Italic),
            face(
                "Courier New",
                400,
                Drawn::at(4500).only(&[(ZHE, 'W')]).fixed_pitch(),
            ),
            face("Faces", 400, Drawn::at(4700).only(&[(GRIN, 'W')])),
            face("Alef", 400, Drawn::at(5000).only(&[(ALEF, 'W')])),
            face(
                "Alef Bet",
                400,
                Drawn::at(5200).only(&[(ALEF, 'W'), (BET, 'W')]),
            ),
            face("Marks", 400, Drawn::at(5500).only(&[(ACCENT, 'W')])),
            face(
                "Marked",
                400,
                Drawn::at(5600).only(&[('W', 'W'), (ACCENT, '\'')]),
            ),
            face(fallback, 400, Drawn::at(FALLBACK).only(every)),
            face(fallback, 700, Drawn::at(FALLBACK_BOLD).only(every)),
            face(emoji, 400, Drawn::at(EMOJI).only(&[(GRIN, 'W')])),
        ];
        fonts::install_only(faces, vec!["Default".to_string()]).unwrap();
    });
    TextShaper::new()
}

fn list(names: &str) -> TextStyle {
    let families = names.split(", ").map(|name| match name {
        "monospace" => FontFamily::Monospace,
        "sans-serif" => FontFamily::SansSerif,
        name => FontFamily::named(name),
    });
    TextStyle::new(100.0, Color::BLACK).with_font_family(FontFamily::stack(families))
}

fn width(shaper: &mut TextShaper, text: &str, style: &TextStyle) -> f32 {
    shaper.measure_text(text, None, 10_000.0, style).0
}

/// How wide the `W` every character here is drawn as is at an em of `em`.
fn width_at(em: u16) -> f32 {
    static SHIPPED: OnceLock<f32> = OnceLock::new();
    let shipped = SHIPPED.get_or_init(|| {
        width(&mut shaper(), &ARROW.to_string(), &list("sans-serif")) * f32::from(DEFAULT)
    });
    shipped / f32::from(em)
}

/// The em of the face that sets `character`.
#[track_caller]
fn em_of(character: char, style: &TextStyle) -> u16 {
    let own = width(&mut shaper(), &character.to_string(), style);
    let em = width_at(DEFAULT) * f32::from(DEFAULT) / own;
    (em / 10.0).round() as u16 * 10
}

#[test]
fn a_letter_the_first_family_lacks_comes_from_the_next_that_has_it() {
    for (names, character, em) in [
        ("Latin, Cyrillic", ZHE, 3000),
        ("Latin, Cyrillic", 'W', LATIN),
        ("Latin, Han, Cyrillic", ZHE, 3000),
        ("Latin, Han, Cyrillic", HAN, 3500),
        ("Latin, Cyrillic, Han", HAN, 3000),
        ("Latin, Not Installed, Cyrillic", ZHE, 3000),
        ("Not Installed, Latin, Cyrillic", ZHE, 3000),
        ("Latin, monospace, Cyrillic", ZHE, 4500),
        ("Latin, sans-serif, Cyrillic", ARROW, DEFAULT),
        ("Latin, sans-serif, Cyrillic", ZHE, 3000),
    ] {
        assert_eq!(
            em_of(character, &list(names)),
            em,
            "{character} in {names:?}"
        );
    }
}

#[test]
fn a_letter_no_family_of_the_list_has_comes_from_the_platforms_fallback() {
    for (weight, em) in [(400, FALLBACK), (700, FALLBACK_BOLD)] {
        for names in ["Latin", "Latin, Han", "Latin, Han, sans-serif"] {
            let style = list(names).with_font_weight(weight);
            assert_eq!(em_of(ZHE, &style), em, "{names:?} at {weight}");
        }
    }
}

#[test]
fn a_family_named_alone_is_followed_by_the_default_one() {
    assert_eq!(em_of(ARROW, &list("Latin")), DEFAULT);
    assert_eq!(em_of(ARROW, &list("Not Installed")), DEFAULT);
    assert_eq!(em_of(ARROW, &list("Latin, Han")), FALLBACK);
}

#[test]
fn each_family_of_the_list_is_drawn_at_its_own_nearest_weight() {
    for (names, weight, character, em) in [
        ("Latin, Cyrillic", 700, 'W', LATIN_BOLD),
        ("Latin, Cyrillic", 700, ZHE, 3100),
        ("Latin, Cyrillic", 900, ZHE, 3100),
        ("Latin, Cyrillic", 300, ZHE, 3000),
        ("Latin, Han", 700, HAN, 3500),
        ("Han, Cyrillic", 700, ZHE, 3100),
    ] {
        assert_eq!(
            em_of(character, &list(names).with_font_weight(weight)),
            em,
            "{character} in {names:?} at {weight}"
        );
    }
}

#[test]
fn a_family_whose_face_of_the_weight_lacks_the_letter_is_passed_over() {
    let names = "Latin, Regular Half, Cyrillic";
    assert_eq!(em_of(ZHE, &list(names)), 3700);
    assert_eq!(em_of(ZHE, &list(names).with_font_weight(700)), 3100);
}

#[test]
fn a_slant_is_matched_inside_each_family_of_the_list() {
    let italic = |names, weight| {
        list(names)
            .with_font_style(FontStyle::Italic)
            .with_font_weight(weight)
    };
    assert_eq!(em_of(ZHE, &italic("Latin, Leaning", 400)), 4100);
    assert_eq!(em_of(ZHE, &italic("Latin, Leaning", 700)), 4200);
    assert_eq!(em_of(ZHE, &italic("Latin, Cyrillic", 700)), 3100);
}

#[test]
fn an_emoji_comes_from_the_platforms_unless_a_family_of_the_list_has_it() {
    for weight in [400, 700] {
        let at = |names| em_of(GRIN, &list(names).with_font_weight(weight));
        assert_eq!(at("Latin"), EMOJI, "at {weight}");
        assert_eq!(at("Latin, Cyrillic, sans-serif"), EMOJI, "at {weight}");
        assert_eq!(at("Latin, Cyrillic, Faces"), 4700, "at {weight}");
    }
}

#[test]
fn a_text_of_several_scripts_takes_each_part_from_its_own_family() {
    let mut shaper = shaper();
    let mixed = format!("{TEXT}{ZHE}{HAN}{GRIN}{TEXT}{UNKNOWN}{ARROW}");
    for weight in [400, 700] {
        let style = list("Latin, Han, Cyrillic, sans-serif").with_font_weight(weight);
        let apart = [TEXT, "ж", "漢", "😀", TEXT, "\u{4e02}", "→"]
            .map(|part| width(&mut shaper, part, &style))
            .iter()
            .sum::<f32>();
        let together = width(&mut shaper, &mixed, &style);
        assert!((together - apart).abs() < 0.2, "{together} for {apart}");
    }
}

#[test]
fn a_letter_and_its_mark_come_from_the_first_family_with_both() {
    let marked = format!("W{ACCENT}");
    let both = width(&mut shaper(), &marked, &list("Marked"));
    let drawn = width(&mut shaper(), &marked, &list("Latin, Marks, Marked"));
    assert_eq!(drawn, both);
}

#[test]
fn a_run_with_a_list_of_its_own_is_set_in_it() {
    let text = format!("{ZHE}{ZHE}");
    let over = Declared::default().with_font_family(list("Latin, Leaning").font_family);
    let spans = [Span::new(2..4, over)];
    let (drawn, _) = shaper().measure_text(&text, Some(&spans), 10_000.0, &list("Latin, Cyrillic"));
    let expected = width_at(3000) + width_at(4000);
    assert!((drawn - expected).abs() < 0.1, "{drawn} for {expected}");
}

#[test]
fn a_word_read_right_to_left_keeps_its_order_over_several_families() {
    let mut shaper = shaper();
    let word = format!("{ALEF}{BET}{GIMEL}");
    let (alef, bet) = (width_at(5000), width_at(5200));
    for (direction, weight, fallback) in [
        (Direction::Rtl, 400, FALLBACK),
        (Direction::Ltr, 400, FALLBACK),
        (Direction::Rtl, 700, FALLBACK_BOLD),
    ] {
        let gimel = width_at(fallback);
        let style = list("Latin, Alef, Alef Bet")
            .with_direction(direction)
            .with_font_weight(weight);
        let measured = width(&mut shaper, &word, &style);
        assert!((measured - (alef + bet + gimel)).abs() < 0.2, "{measured}");
        let mut at = |x| shaper.index_at(&word, None, measured, &style, (x, 20.0));
        assert_eq!(at(gimel / 2.0), Some(4), "{direction:?}");
        assert_eq!(at(gimel + bet / 2.0), Some(2), "{direction:?}");
        assert_eq!(at(gimel + bet + alef / 2.0), Some(0), "{direction:?}");
    }
}

#[test]
fn what_is_pressed_and_drawn_is_what_was_measured() {
    let mut shaper = shaper();
    let style = list("Latin, Cyrillic").with_underline(true);
    let text = format!("{TEXT}{ZHE}");
    let measured = width(&mut shaper, &text, &style);
    let rect = Rect::new(0.0, 0.0, 10_000.0, 200.0);
    let end = shaper
        .decorations(&text, None, rect, &style, 1.0)
        .iter()
        .map(|line| line.rect.x + line.rect.width)
        .fold(0.0, f32::max);
    assert!((end - measured).abs() < 0.1, "{end} for {measured}");
    let last = shaper.index_at(&text, None, 10_000.0, &style, (measured - 1.0, 20.0));
    assert_eq!(last, Some(TEXT.len()));
}

#[test]
fn a_later_family_that_arrives_takes_the_letters_it_has() {
    let mut shaper = shaper();
    let style = list("Latin, Arrives");
    let zhe = ZHE.to_string();
    assert_eq!(width(&mut shaper, &zhe, &style), {
        width(&mut shaper, &zhe, &list("Latin, Han"))
    });
    let face = Drawn::at(6000).only(&[(ZHE, 'W')]);
    fonts::add_faces(vec![FontAsset::bytes(face.bytes()).named("Arrives")]);
    let arrived = width(&mut shaper, &zhe, &style);
    assert!((arrived - width_at(6000)).abs() < 0.1, "{arrived}");
}
