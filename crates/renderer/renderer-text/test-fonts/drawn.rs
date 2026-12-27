//! Faces drawn from the test face for the tests that ask which one a letter is set in: each at an em of its own, so the width of a letter says which face set it.

#![allow(dead_code)]

use telar_renderer_text::fonts;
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
pub const EM: u16 = 2048;
/// The letters a face of letters alone has.
pub const TEXT: &str = "Wide words";

#[derive(Clone, Copy)]
pub struct Drawn {
    pub em: u16,
    /// The weights its axis runs over, or none for a face of one weight.
    pub axis: Option<(f64, f64)>,
    /// The weight the file gives itself.
    own_weight: u16,
    fixed_pitch: bool,
    /// Whether it lacks every character but the letters of [`TEXT`].
    letters_only: bool,
    /// The only characters it has beside the space, each with the letter it draws them as, or none for those of the test face.
    characters: &'static [(char, char)],
}

impl Drawn {
    pub const fn at(em: u16) -> Self {
        Self {
            em,
            axis: None,
            own_weight: 400,
            fixed_pitch: false,
            letters_only: false,
            characters: &[],
        }
    }

    pub const fn only(self, characters: &'static [(char, char)]) -> Self {
        Self { characters, ..self }
    }

    pub const fn letters_only(self) -> Self {
        Self {
            letters_only: true,
            ..self
        }
    }

    pub const fn weighing(self, own_weight: u16) -> Self {
        Self { own_weight, ..self }
    }

    pub const fn fixed_pitch(self) -> Self {
        Self {
            fixed_pitch: true,
            ..self
        }
    }

    pub const fn variable(self, min: f64, max: f64) -> Self {
        Self {
            axis: Some((min, max)),
            ..self
        }
    }

    pub fn bytes(self) -> Vec<u8> {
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
            let glyphs = [(' ', ' ')]
                .iter()
                .chain(self.characters)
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
