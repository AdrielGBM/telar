//! Which face a style is set in when its family lacks the weight or the slant asked for. A process of its own, because the faces are all this process has, so a text can only leave its family for one of these.
//!
//! Each face is the test face at an em of its own, so the width of a text says which face set it.

use std::sync::OnceLock;

use cosmic_text::{Fallback, PlatformFallback};
use geometry_core::Rect;
use renderer_core::{
    Color, Declared, FontAsset, FontFamily, FontStyle, FontVariations, FontWeight, Span, TextStyle,
};
use telar_renderer_text::{TextShaper, fonts};
use write_fonts::FontBuilder;
use write_fonts::from_obj::ToOwnedTable;
use write_fonts::read::collections::IntSet;
use write_fonts::read::{FontRef, TableProvider};
use write_fonts::tables::cmap::Cmap;
use write_fonts::tables::fvar::Fvar;
use write_fonts::tables::head::Head;
use write_fonts::tables::os2::Os2;
use write_fonts::tables::post::Post;
use write_fonts::types::{Fixed, GlyphId, NameId, Tag};

/// The em of the test face as it ships.
const EM: u16 = 2048;
const TEXT: &str = "Wide words";
const LACKED: &str = "\u{2192}";
const ACCENT: char = '\u{301}';
/// A character only the regular face of the family `Half` has.
const REGULAR_ONLY: &str = "\u{4e01}";
/// A character no face has.
const UNKNOWN: &str = "\u{4e02}";

#[derive(Clone, Copy)]
struct Drawn {
    em: u16,
    /// The weights its axis runs over, or none for a face of one weight.
    axis: Option<(f64, f64)>,
    /// The weight the file gives itself.
    own_weight: u16,
    fixed_pitch: bool,
    /// Whether it lacks [`LACKED`], holding the letters of [`TEXT`] alone.
    letters_only: bool,
    /// The only characters it has, each with the letter it draws them as, or none for those of the test face.
    characters: &'static [(char, char)],
}

impl Drawn {
    const fn at(em: u16) -> Self {
        Self {
            em,
            axis: None,
            own_weight: 400,
            fixed_pitch: false,
            letters_only: false,
            characters: &[],
        }
    }

    const fn only(self, characters: &'static [(char, char)]) -> Self {
        Self { characters, ..self }
    }

    const fn letters_only(self) -> Self {
        Self {
            letters_only: true,
            ..self
        }
    }

    const fn weighing(self, own_weight: u16) -> Self {
        Self { own_weight, ..self }
    }

    const fn fixed_pitch(self) -> Self {
        Self {
            fixed_pitch: true,
            ..self
        }
    }

    const fn variable(self, min: f64, max: f64) -> Self {
        Self {
            axis: Some((min, max)),
            ..self
        }
    }

    fn bytes(self) -> Vec<u8> {
        let source = match self.letters_only {
            true => subset(fonts::TEST_FACE, TEXT),
            false => fonts::TEST_FACE.to_vec(),
        };
        let font = FontRef::new(&source).unwrap();
        let mut head: Head = font.head().unwrap().to_owned_table();
        head.units_per_em = self.em;
        let mut post: Post = font.post().unwrap().to_owned_table();
        post.is_fixed_pitch = self.fixed_pitch.into();
        let mut builder = FontBuilder::new();
        builder.add_table(&head).unwrap();
        builder.add_table(&post).unwrap();
        let mut os2: Os2 = font.os2().unwrap().to_owned_table();
        os2.us_weight_class = self.own_weight;
        builder.add_table(&os2).unwrap();
        if let Some((min, max)) = self.axis {
            let mut fvar: Fvar = font.fvar().unwrap().to_owned_table();
            for axis in &mut fvar.axis_instance_arrays.axes {
                if axis.axis_tag == Tag::new(b"wght") {
                    axis.min_value = Fixed::from_f64(min);
                    axis.max_value = Fixed::from_f64(max);
                }
            }
            builder.add_table(&fvar).unwrap();
        }
        if !self.characters.is_empty() {
            let shipped = font.cmap().unwrap();
            let glyphs = self
                .characters
                .iter()
                .map(|&(character, letter)| (character, shipped.map_codepoint(letter).unwrap()));
            builder
                .add_table(&Cmap::from_mappings(glyphs).unwrap())
                .unwrap();
        }
        const VARIATIONS: [&[u8; 4]; 6] = [b"fvar", b"gvar", b"avar", b"HVAR", b"MVAR", b"STAT"];
        for record in font.table_directory().table_records() {
            let tag = record.tag();
            let varies = VARIATIONS.iter().any(|varying| tag == Tag::new(varying));
            if !builder.contains(tag)
                && (!varies || self.axis.is_some())
                && let Some(table) = font.data_for_tag(tag)
            {
                builder.add_raw(tag, table.as_bytes().to_vec());
            }
        }
        builder.build()
    }
}

fn subset(source: &[u8], text: &str) -> Vec<u8> {
    let font = FontRef::new(source).unwrap();
    let mut letters = IntSet::<u32>::empty();
    letters.extend(text.chars().map(u32::from));
    let mut features = IntSet::<Tag>::empty();
    features.insert(Tag::new(b"kern"));
    let plan = skera::Plan::new(
        &IntSet::<GlyphId>::empty(),
        &letters,
        &font,
        skera::SubsetFlags::SUBSET_FLAGS_NOTDEF_OUTLINE,
        &IntSet::<Tag>::empty(),
        &IntSet::<Tag>::all(),
        &features,
        &(0..=255).map(NameId::new).collect(),
        &IntSet::<u16>::all(),
    );
    skera::subset_font(&font, &plan).unwrap()
}

fn face(family: &str, weight: u16, style: FontStyle, drawn: Drawn) -> FontAsset {
    FontAsset::bytes(drawn.bytes())
        .named(family)
        .with_weight(match drawn.axis {
            Some((min, max)) => FontWeight::range(min as u16, max as u16).unwrap(),
            None => FontWeight::fixed(weight).unwrap(),
        })
        .with_style(style)
}

/// A face whose declaration says nothing of its weights.
fn unsaid(family: &str, drawn: Drawn) -> FontAsset {
    FontAsset::bytes(drawn.bytes()).named(family)
}

/// A variable face over every weight, declared at `weight` alone.
fn narrowed(family: &str, em: u16, weight: FontWeight) -> FontAsset {
    unsaid(family, Drawn::at(em).variable(100.0, 900.0)).with_weight(weight)
}

/// The family this platform's glyphs fall back to first.
fn fallback_family() -> &'static str {
    PlatformFallback.common_fallback()[0]
}

const FALLBACK_REGULAR: u16 = 8000;
const FALLBACK_BOLD: u16 = 9000;

fn shaper() -> TextShaper {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let upright = FontStyle::Normal;
        let faces = vec![
            face("Default", 400, upright, Drawn::at(2100)),
            face("Default", 700, upright, Drawn::at(2200)),
            face("Single", 400, upright, Drawn::at(2300)),
            face("Letters", 400, upright, Drawn::at(2400).letters_only()),
            face("Letters Too", 400, upright, Drawn::at(2450).letters_only()),
            face("Letters Too", 600, upright, Drawn::at(2480).letters_only()),
            face("Steps", 300, upright, Drawn::at(2500)),
            face("Steps", 500, upright, Drawn::at(2600)),
            face("Steps", 800, upright, Drawn::at(2700)),
            face("Slants", 400, upright, Drawn::at(2800)),
            face("Slants", 700, upright, Drawn::at(2900)),
            face("Slants", 400, FontStyle::Italic, Drawn::at(3000)),
            face("Range", 400, upright, Drawn::at(EM).variable(300.0, 500.0)),
            face(
                "Mixed",
                400,
                FontStyle::Italic,
                Drawn::at(3100).variable(100.0, 900.0),
            ),
            face("Mixed", 700, FontStyle::Italic, Drawn::at(3200)),
            face("Mixed", 600, upright, Drawn::at(3300)),
            face("Late", 400, upright, Drawn::at(3400)),
            face("Courier New", 400, upright, Drawn::at(3500).fixed_pitch()),
            face("Courier New", 700, upright, Drawn::at(3600).fixed_pitch()),
            face("Another Mono", 600, upright, Drawn::at(3700).fixed_pitch()),
            face(fallback_family(), 400, upright, Drawn::at(FALLBACK_REGULAR)),
            face(fallback_family(), 700, upright, Drawn::at(FALLBACK_BOLD)),
            face(
                "Accents",
                700,
                upright,
                Drawn::at(6000).only(&[(ACCENT, '\'')]),
            ),
            face(
                "Accented",
                400,
                upright,
                Drawn::at(6200).only(&[('s', 's'), (ACCENT, '\'')]),
            ),
            face(
                "Half",
                400,
                upright,
                Drawn::at(6400).only(&[('\u{4e01}', 'W')]),
            ),
            face("Half", 700, upright, Drawn::at(6600).only(&[('W', 'W')])),
            unsaid("Whole", Drawn::at(EM).variable(100.0, 900.0)),
            unsaid("Own", Drawn::at(4000)),
            unsaid("Own", Drawn::at(4100).weighing(700)),
            narrowed("One", EM, FontWeight::fixed(400).unwrap()),
            narrowed("Some", EM, FontWeight::range(300, 500).unwrap()),
            narrowed("Halves", 4200, FontWeight::range(100, 500).unwrap()),
            narrowed("Halves", 4300, FontWeight::range(600, 900).unwrap()),
            face("Stranger", 100, upright, Drawn::at(10_000)),
            face("Stranger", 500, upright, Drawn::at(11_000)),
            face("Stranger", 600, upright, Drawn::at(12_000)),
            face("Stranger", 900, upright, Drawn::at(13_000)),
        ];
        fonts::install_only(faces, vec!["Default".to_string()]).unwrap();
    });
    TextShaper::new()
}

fn style(family: FontFamily, weight: u16) -> TextStyle {
    TextStyle::new(100.0, Color::BLACK)
        .with_font_family(family)
        .with_font_weight(weight)
}

fn named(family: &str, weight: u16) -> TextStyle {
    let stack = FontFamily::stack([FontFamily::Named(family.into()), FontFamily::SansSerif]);
    style(stack, weight)
}

fn width(shaper: &mut TextShaper, text: &str, style: &TextStyle) -> f32 {
    shaper.measure_text(text, None, 10_000.0, style).0
}

/// The em of the face `text` is set in: the one whose width it has.
#[track_caller]
fn em_of(shaper: &mut TextShaper, text: &str, style: &TextStyle) -> u16 {
    let shipped = {
        static SHIPPED: OnceLock<(f32, f32)> = OnceLock::new();
        let (words, lacked) = *SHIPPED.get_or_init(|| {
            let default = self::style(FontFamily::SansSerif, 400);
            let em = 2100.0;
            (
                width(shaper, TEXT, &default) * em,
                width(shaper, LACKED, &default) * em,
            )
        });
        match text {
            TEXT => words,
            LACKED => lacked,
            _ => panic!("no width known for {text:?}"),
        }
    };
    let em = shipped / width(shaper, text, style);
    (em / 10.0).round() as u16 * 10
}

#[test]
fn a_family_of_one_weight_is_drawn_whatever_the_weight() {
    let mut shaper = shaper();
    for weight in [1, 100, 300, 400, 500, 600, 700, 900, 1000] {
        assert_eq!(
            em_of(&mut shaper, TEXT, &named("Single", weight)),
            2300,
            "at {weight}"
        );
    }
}

#[test]
fn a_weight_the_family_lacks_is_the_nearest_a_document_would_pick() {
    let mut shaper = shaper();
    for (asked, em) in [
        (100, 2500),
        (300, 2500),
        (350, 2500),
        (400, 2600),
        (450, 2600),
        (500, 2600),
        (600, 2700),
        (700, 2700),
        (900, 2700),
    ] {
        assert_eq!(
            em_of(&mut shaper, TEXT, &named("Steps", asked)),
            em,
            "at {asked}"
        );
    }
}

#[test]
fn the_default_family_and_monospace_keep_their_faces_too() {
    let mut shaper = shaper();
    for (family, regular, bold) in [
        (FontFamily::SansSerif, 2100, 2200),
        (FontFamily::SystemUi, 2100, 2200),
        (FontFamily::Monospace, 3500, 3600),
    ] {
        for (asked, em) in [
            (300, regular),
            (400, regular),
            (500, regular),
            (600, bold),
            (700, bold),
            (900, bold),
        ] {
            assert_eq!(
                em_of(&mut shaper, TEXT, &style(family.clone(), asked)),
                em,
                "{family:?} at {asked}"
            );
        }
    }
}

#[test]
fn a_variable_face_takes_the_weight_clamped_to_its_range() {
    let mut shaper = shaper();
    let mut at = |weight| width(&mut shaper, TEXT, &named("Range", weight));
    let (lightest, middle, heaviest) = (at(300), at(400), at(500));
    assert!(lightest != middle && middle != heaviest);
    assert_eq!(at(100), lightest);
    assert_eq!(at(700), heaviest);
    assert_eq!(at(900), heaviest);
}

#[test]
fn a_file_declared_without_weights_is_drawn_at_each_one_it_has() {
    let mut shaper = shaper();
    let mut last = 0.0;
    for weight in [100, 300, 400, 700, 900] {
        let drawn = width(&mut shaper, TEXT, &named("Whole", weight));
        assert!(drawn > last, "{drawn} at {weight} after {last}");
        last = drawn;
    }
    assert_eq!(em_of(&mut shaper, TEXT, &named("Own", 400)), 4000);
    assert_eq!(em_of(&mut shaper, TEXT, &named("Own", 700)), 4100);
}

#[test]
fn a_variable_file_is_drawn_only_at_the_weights_it_is_declared_at() {
    let mut shaper = shaper();
    let mut at = |family, weight| width(&mut shaper, TEXT, &named(family, weight));
    let whole = |at: &mut dyn FnMut(&'static str, u16) -> f32, weight| at("Whole", weight);
    for weight in [100, 400, 500, 700, 900] {
        assert_eq!(at("One", weight), whole(&mut at, 400), "at {weight}");
    }
    for (asked, drawn) in [(100, 300), (300, 300), (450, 450), (500, 500), (900, 500)] {
        assert_eq!(at("Some", asked), whole(&mut at, drawn), "at {asked}");
    }
}

#[test]
fn a_variable_file_never_takes_the_weights_declared_for_another() {
    let mut shaper = shaper();
    let mut drawn = |weight| {
        let own = width(&mut shaper, TEXT, &named("Halves", weight));
        let whole = width(&mut shaper, TEXT, &named("Whole", weight));
        (whole * f32::from(EM) / own / 10.0).round() as u16 * 10
    };
    for (asked, em) in [
        (100, 4200),
        (400, 4200),
        (500, 4200),
        (600, 4300),
        (900, 4300),
    ] {
        assert_eq!(drawn(asked), em, "at {asked}");
    }
}

#[test]
fn an_axis_setting_goes_past_the_weights_declared_but_not_past_the_axis() {
    let mut shaper = shaper();
    let set = |family, wght| {
        named(family, 400).with_font_variations(FontVariations::new().with("wght", wght))
    };
    let heaviest = width(&mut shaper, TEXT, &named("Whole", 900));
    assert_eq!(width(&mut shaper, TEXT, &set("One", 900.0)), heaviest);
    assert_eq!(width(&mut shaper, TEXT, &set("One", 1000.0)), heaviest);
}

#[test]
fn the_slant_is_matched_before_the_weight() {
    let mut shaper = shaper();
    let italic = |family, weight| named(family, weight).with_font_style(FontStyle::Italic);
    for weight in [400, 500, 700] {
        assert_eq!(
            em_of(&mut shaper, TEXT, &italic("Slants", weight)),
            3000,
            "at {weight}"
        );
    }
    assert_eq!(
        em_of(&mut shaper, TEXT, &italic("Single", 700)),
        2300,
        "a family with no italic is slanted, not left"
    );
    let mixed = em_of(&mut shaper, TEXT, &italic("Mixed", 600));
    assert_ne!(
        mixed, 3300,
        "an upright face of the weight is not an italic"
    );
    assert!(mixed < 8000, "and the family is not left: {mixed}");
}

#[test]
fn an_axis_setting_moves_a_variable_face_and_chooses_no_other() {
    let mut shaper = shaper();
    let set = |family, weight, wght| {
        named(family, weight).with_font_variations(FontVariations::new().with("wght", wght))
    };
    assert_eq!(em_of(&mut shaper, TEXT, &set("Slants", 400, 700.0)), 2800);
    assert_eq!(em_of(&mut shaper, TEXT, &set("Slants", 700, 300.0)), 2900);
    let heaviest = width(&mut shaper, TEXT, &named("Range", 500));
    assert_eq!(
        width(&mut shaper, TEXT, &set("Range", 300, 500.0)),
        heaviest
    );
    assert_eq!(
        width(&mut shaper, TEXT, &set("Range", 300, 900.0)),
        heaviest
    );
}

#[test]
fn a_glyph_the_family_lacks_comes_from_its_fallback_at_the_weight_asked_for() {
    let mut shaper = shaper();
    for family in ["Letters", "Letters Too", "Nowhere"] {
        for (asked, em) in [
            (300, FALLBACK_REGULAR),
            (400, FALLBACK_REGULAR),
            (500, FALLBACK_REGULAR),
            (600, FALLBACK_BOLD),
            (700, FALLBACK_BOLD),
            (900, FALLBACK_BOLD),
        ] {
            let alone = style(FontFamily::Named(family.into()), asked);
            assert_eq!(
                em_of(&mut shaper, LACKED, &alone),
                em,
                "{family} at {asked}"
            );
        }
    }
}

#[test]
fn a_text_partly_in_its_family_takes_each_part_from_its_own_face() {
    let mut shaper = shaper();
    let bold = style(FontFamily::Named("Letters".into()), 700);
    let mixed = format!("{TEXT}{LACKED}");
    let parts = width(&mut shaper, TEXT, &bold) + width(&mut shaper, LACKED, &bold);
    assert_eq!(em_of(&mut shaper, TEXT, &bold), 2400);
    assert!((width(&mut shaper, &mixed, &bold) - parts).abs() < 0.1);

    let regular = style(FontFamily::Named("Letters".into()), 400);
    let spans = [Span::new(
        0..mixed.len() as u32,
        Declared::default().with_font_weight(700),
    )];
    let (spanned, _) = shaper.measure_text(&mixed, Some(&spans), 10_000.0, &regular);
    assert!((spanned - parts).abs() < 0.1, "{spanned} for {parts}");
}

#[test]
fn a_character_no_face_has_leaves_the_text_around_it_in_its_family() {
    let mut shaper = shaper();
    for family in ["Letters", "Letters Too", "Nowhere"] {
        let bold = style(FontFamily::Named(family.into()), 700);
        let parts = 2.0 * width(&mut shaper, TEXT, &bold) + width(&mut shaper, UNKNOWN, &bold);
        let around = width(&mut shaper, &format!("{TEXT}{UNKNOWN}{TEXT}"), &bold);
        assert!(
            (around - parts).abs() < 0.1,
            "{family}: {around} for {parts}"
        );
    }
}

#[test]
fn a_letter_and_its_mark_are_set_together_or_the_letter_stays_in_its_family() {
    let mut shaper = shaper();
    let mut at = |text: &str, weight| {
        width(
            &mut shaper,
            text,
            &style(FontFamily::Named("Letters".into()), weight),
        )
    };
    let (split, together) = (format!("W{ACCENT}"), format!("s{ACCENT}"));
    assert_eq!(at(&split, 700), at(&split, 400));
    assert!(at(&split, 700) >= at("W", 700));
    assert_eq!(at(&together, 700), at(&together, 400));
    assert!(
        at(&together, 700) < at("s", 700),
        "the family with both sets both, in its smaller letters"
    );
}

#[test]
fn a_glyph_only_the_regular_face_of_its_fallback_has_is_drawn_in_that_one() {
    let mut shaper = shaper();
    let mut at = |text: &str, weight| {
        width(
            &mut shaper,
            text,
            &style(FontFamily::Named("Letters".into()), weight),
        )
    };
    let regular = at(REGULAR_ONLY, 400);
    assert!((regular - at("W", 400) * 2400.0 / 6400.0).abs() < 0.1);
    assert_eq!(at(REGULAR_ONLY, 700), regular);
}

#[test]
fn what_is_drawn_and_pressed_is_what_was_measured() {
    let mut shaper = shaper();
    let bold = style(FontFamily::Named("Letters".into()), 700).with_underline(true);
    let mixed = format!("{TEXT}{LACKED}{TEXT}");
    let measured = width(&mut shaper, &mixed, &bold);
    let rect = Rect::new(0.0, 0.0, 10_000.0, 200.0);

    let lines = shaper.decorations(&mixed, None, rect, &bold, 1.0);
    let end = lines
        .iter()
        .map(|line| line.rect.x + line.rect.width)
        .fold(0.0, f32::max);
    assert!((end - measured).abs() < 0.1, "{end} for {measured}");

    let last = shaper.index_at(&mixed, None, 10_000.0, &bold, (measured - 1.0, 20.0));
    assert_eq!(last, Some(mixed.len() - 1));

    let regular = style(FontFamily::Named("Single".into()), 400);
    let heavy = style(FontFamily::Named("Single".into()), 700);
    let mut drawn = |style: &TextStyle| {
        let mut glyphs = Vec::new();
        shaper.layout_glyphs(TEXT, None, rect, style, 1.0, &mut glyphs);
        glyphs
            .iter()
            .map(|glyph| (glyph.dest_rect, glyph.uv_min, glyph.uv_max))
            .collect::<Vec<_>>()
    };
    assert_eq!(drawn(&heavy), drawn(&regular));
}

#[test]
fn a_face_of_the_weight_that_arrives_is_taken() {
    let mut shaper = shaper();
    let bold = named("Late", 700);
    assert_eq!(em_of(&mut shaper, TEXT, &bold), 3400);
    fonts::add_faces(vec![face("Late", 700, FontStyle::Normal, Drawn::at(3450))]);
    assert_eq!(em_of(&mut shaper, TEXT, &bold), 3450);
    assert_eq!(em_of(&mut shaper, TEXT, &named("Late", 400)), 3400);
}
