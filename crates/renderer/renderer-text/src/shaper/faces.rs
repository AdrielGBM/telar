//! Which installed family a style is set in, and at which of its weights.
//!
//! cosmic-text sets text in the family it is asked for only when that family has a face of exactly the weight asked for, or a variable one over it, and leaves the family otherwise. So the weight is matched here first, inside the family, by the rules of CSS Fonts, and cosmic-text is asked for one the family has.

use std::ops::RangeInclusive;
use std::sync::Arc;

use cosmic_text::fontdb::{Database, FaceInfo, ID, Query};
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Weight};
use renderer_core::{FontFamily, FontStyle, TextStyle};
use rustc_hash::{FxHashMap, FxHashSet};
use skrifa::MetadataProvider;

use super::cosmic_style;
use crate::fonts::DeclaredWeights;

/// What a style asks of a family's faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Wanted {
    weight: u16,
    /// Where a `wght` setting places a variable face, which chooses no face, as in a document.
    axis: Option<u16>,
    style: FontStyle,
}

impl Wanted {
    pub(super) fn of(style: &TextStyle) -> Self {
        Self {
            weight: style.font_weight,
            axis: style
                .font_variations
                .get("wght")
                .map(|wght| wght.round().clamp(1.0, 1000.0) as u16),
            style: style.font_style,
        }
    }

    fn is_regular(self) -> bool {
        let regular = Weight::NORMAL.0;
        self.weight == regular && self.axis.is_none_or(|axis| axis == regular)
    }
}

/// The families and weights the font database answers with, each worked out once. Unbounded, since each table is bounded by the families and styles an application names and the glyphs its families lack, not by how often it shapes.
pub(super) struct FaceMatcher {
    declared: DeclaredWeights,
    installed: FxHashMap<Arc<str>, bool>,
    weights: FxHashMap<(FontFamily, Wanted), Weight>,
    fallbacks: FxHashMap<(FontFamily, FontStyle), FxHashMap<Box<str>, Option<FontFamily>>>,
}

impl FaceMatcher {
    /// A matcher over a database whose faces are declared to cover `declared`, knowing no answer yet: one with other faces needs another matcher.
    pub(super) fn new(declared: DeclaredWeights) -> Self {
        Self {
            declared,
            installed: FxHashMap::default(),
            weights: FxHashMap::default(),
            fallbacks: FxHashMap::default(),
        }
    }

    /// The first member of `family` that has a face, whatever its weight, or the default where none has: what a document does with a `font-family` list. `SystemUi` has no face of its own in a font database, so it is the default family too.
    pub(super) fn resolve<'a>(
        &mut self,
        family: &'a FontFamily,
        database: &Database,
    ) -> &'a FontFamily {
        match family {
            FontFamily::Stack(members) => members
                .iter()
                .find(|member| self.exists(member, database))
                .map_or(&FontFamily::SansSerif, |member| {
                    self.resolve(member, database)
                }),
            FontFamily::SystemUi => &FontFamily::SansSerif,
            leaf => leaf,
        }
    }

    /// Whether `family` has a face. A generic always does: it is the database's own vocabulary, not a name that can miss.
    pub(super) fn exists(&mut self, family: &FontFamily, database: &Database) -> bool {
        match family {
            FontFamily::Named(name) => {
                if let Some(&known) = self.installed.get(name) {
                    return known;
                }
                let found = faces_of(database, name).next().is_some();
                self.installed.insert(name.clone(), found);
                found
            }
            FontFamily::Stack(members) => {
                members.iter().any(|member| self.exists(member, database))
            }
            _ => true,
        }
    }

    /// The weight at which `family`, as [`resolve`](Self::resolve) gave it, has the face `wanted` matches.
    pub(super) fn weight(
        &mut self,
        family: &FontFamily,
        wanted: Wanted,
        font_system: &mut FontSystem,
    ) -> Weight {
        let key = (family.clone(), wanted);
        if let Some(&known) = self.weights.get(&key) {
            return known;
        }
        let cosmic = cosmic_family(family);
        let database = font_system.db();
        let name = database.family_name(&cosmic);
        let weight = match nearest_weight(database, &self.declared, name, wanted) {
            Some(weight) => weight,
            None if wanted.is_regular() => Weight::NORMAL,
            None => match self.fallback(family, "x", wanted.style, font_system) {
                Some(fallback) => self.weight(&fallback, wanted, font_system),
                None => Weight(wanted.weight),
            },
        };
        self.weights.insert(key, weight);
        weight
    }

    /// The family `cluster` is set in when `family` lacks it: the one it falls back to at the regular weight. At another weight cosmic-text passes over every fallback without exactly that one, and ends in any face that has it.
    fn fallback(
        &mut self,
        family: &FontFamily,
        cluster: &str,
        style: FontStyle,
        font_system: &mut FontSystem,
    ) -> Option<FontFamily> {
        let known = self.fallbacks.entry((family.clone(), style)).or_default();
        if let Some(known) = known.get(cluster) {
            return known.clone();
        }
        let fallback = regular_fallback(cosmic_family(family), cluster, style, font_system)
            .and_then(|face| font_system.db().face(face)?.families.first())
            .map(|(name, _)| FontFamily::Named(name.as_str().into()));
        known.insert(cluster.into(), fallback.clone());
        fallback
    }

    /// Sets each glyph of `buffer` its family lacks in its [`fallback`](Self::fallback), at the weight that family has nearest the one its style asks for rather than the one its own ended up with, and shapes the lines this changes again. `style_of` answers for the run a glyph's metadata names.
    pub(super) fn settle_fallbacks<'a>(
        &mut self,
        buffer: &mut Buffer,
        font_system: &mut FontSystem,
        style_of: impl Fn(usize) -> &'a TextStyle,
    ) {
        // Each place is settled once, so every pass has fewer left, whatever face the new shaping puts there.
        let mut settled = FxHashSet::default();
        while self.settle_visible(buffer, font_system, &style_of, &mut settled) {
            // May let lines into the box that were not shaped before.
            buffer.shape_until_scroll(font_system, false);
        }
    }

    /// One pass of [`settle_fallbacks`](Self::settle_fallbacks) over the lines shaped so far, leaving out the places already `settled`, each a line and the byte a cluster starts at in it. Says whether it settled any.
    fn settle_visible<'a>(
        &mut self,
        buffer: &mut Buffer,
        font_system: &mut FontSystem,
        style_of: &impl Fn(usize) -> &'a TextStyle,
        settled: &mut FxHashSet<(usize, usize)>,
    ) -> bool {
        let before = settled.len();
        for (at, line) in buffer.lines.iter_mut().enumerate() {
            let Some(layout) = line.layout_opt() else {
                continue;
            };
            let mut changed = None;
            for run in layout.iter().flat_map(|line| {
                line.glyphs.chunk_by(|a, b| {
                    (a.metadata, a.font_id, a.font_weight) == (b.metadata, b.font_id, b.font_weight)
                })
            }) {
                let style = style_of(run[0].metadata);
                let wanted = Wanted::of(style);
                if wanted.is_regular() && run[0].font_weight == Weight::NORMAL {
                    continue;
                }
                let family = self.resolve(&style.font_family, font_system.db());
                if has_face(font_system.db(), family, run[0].font_id) {
                    continue;
                }
                for glyph in run {
                    if settled.contains(&(at, glyph.start)) {
                        continue;
                    }
                    let cluster = glyph.start..glyph.end;
                    let text = &line.text()[cluster.clone()];
                    let Some(fallback) = self.fallback(family, text, wanted.style, font_system)
                    else {
                        continue;
                    };
                    let weight = self.weight(&fallback, wanted, font_system);
                    if weight == glyph.font_weight
                        && has_face(font_system.db(), &fallback, glyph.font_id)
                    {
                        continue;
                    }
                    settled.insert((at, glyph.start));
                    let attrs = line.attrs_list().get_span(glyph.start);
                    changed
                        .get_or_insert_with(|| line.attrs_list().clone())
                        .add_span(
                            cluster,
                            &attrs.family(cosmic_family(&fallback)).weight(weight),
                        );
                }
            }
            if let Some(changed) = changed {
                line.set_attrs_list(changed);
            }
        }
        settled.len() > before
    }
}

/// The name cosmic-text knows a family without members by.
pub(super) fn cosmic_family(family: &FontFamily) -> Family<'_> {
    match family {
        FontFamily::Serif => Family::Serif,
        FontFamily::Monospace => Family::Monospace,
        FontFamily::Cursive => Family::Cursive,
        FontFamily::Fantasy => Family::Fantasy,
        FontFamily::Named(name) => Family::Name(name),
        FontFamily::SansSerif | FontFamily::SystemUi | FontFamily::Stack(_) => Family::SansSerif,
    }
}

fn faces_of<'a>(database: &'a Database, family: &'a str) -> impl Iterator<Item = &'a FaceInfo> {
    database
        .faces()
        .filter(move |face| belongs_to(face, family))
}

fn belongs_to(face: &FaceInfo, family: &str) -> bool {
    face.families.iter().any(|(name, _)| name == family)
}

fn has_face(database: &Database, family: &FontFamily, face: ID) -> bool {
    let family = cosmic_family(family);
    let name = database.family_name(&family);
    database
        .face(face)
        .is_some_and(|face| belongs_to(face, name))
}

/// The face `cluster` is set in at the regular weight.
fn regular_fallback(
    family: Family,
    cluster: &str,
    style: FontStyle,
    font_system: &mut FontSystem,
) -> Option<ID> {
    let attrs = Attrs::new().family(family).style(cosmic_style(style));
    let mut buffer = Buffer::new(font_system, Metrics::new(16.0, 16.0));
    buffer.set_text(cluster, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(font_system, false);
    let run = buffer.layout_runs().next()?;
    run.glyphs.first().map(|glyph| glyph.font_id)
}

/// The weight `family` draws `wanted` at, or `None` when it has no face: its width is matched first, then its slant, then its weight, a variable face taking the weight clamped to its range.
fn nearest_weight(
    database: &Database,
    declared: &DeclaredWeights,
    family: &str,
    wanted: Wanted,
) -> Option<Weight> {
    let preferred = |weight| {
        database
            .query(&Query {
                families: &[Family::Name(family)],
                weight: Weight(weight),
                style: cosmic_style(wanted.style),
                ..Query::default()
            })
            .and_then(|id| database.face(id))
    };
    let shape = preferred(wanted.weight)?;
    let (candidates, others): (Vec<_>, Vec<_>) = faces_of(database, family)
        .map(|face| (face, Weights::of(database, declared, face)))
        .partition(|(face, _)| face.stretch == shape.stretch && face.style == shape.style);
    let (face, weights) = candidates.iter().min_by_key(|(_, weights)| {
        distance(wanted.weight, clamp(wanted.weight, &weights.covered))
    })?;
    let drawn = weights.drawn_at(wanted);
    // cosmic-text prefers the face whose nominal weight is nearest, whatever weights it is declared at, and passes over the slant when that one cannot be drawn at `drawn`, so the preferred face is taken at its own weight where the wrong one would win.
    let front = preferred(drawn)?;
    let front_weights = candidates
        .iter()
        .find(|(face, _)| face.id == front.id)
        .map(|(_, weights)| weights)?;
    let astray = match front_weights.drawable.contains(&drawn) {
        true => front.id != face.id && !front_weights.covered.contains(&drawn),
        false => others
            .iter()
            .any(|(_, weights)| weights.drawable.contains(&drawn)),
    };
    Some(match astray {
        true => front.weight,
        false => Weight(drawn),
    })
}

/// The weights of one face.
struct Weights {
    /// Those it is matched by: the ones it is declared at, or else the ones its file has.
    covered: RangeInclusive<u16>,
    /// Those its file can be drawn at: its axis's range for a variable face, its own weight for any other.
    drawable: RangeInclusive<u16>,
}

impl Weights {
    fn of(database: &Database, declared: &DeclaredWeights, face: &FaceInfo) -> Self {
        let drawable = drawable_weights(database, face);
        Self {
            covered: declared
                .get(&face.id)
                .map_or_else(|| drawable.clone(), |weight| weight.min()..=weight.max()),
            drawable,
        }
    }

    fn drawn_at(&self, wanted: Wanted) -> u16 {
        let asked = wanted
            .axis
            .unwrap_or_else(|| clamp(wanted.weight, &self.covered));
        clamp(asked, &self.drawable)
    }
}

fn drawable_weights(database: &Database, face: &FaceInfo) -> RangeInclusive<u16> {
    database
        .with_face_data(face.id, |data, index| {
            let font = skrifa::FontRef::from_index(data, index).ok()?;
            let axis = font.axes().get_by_tag(skrifa::Tag::new(b"wght"))?;
            Some(axis.min_value().ceil() as u16..=axis.max_value().floor() as u16)
        })
        .flatten()
        .unwrap_or(face.weight.0..=face.weight.0)
}

fn clamp(weight: u16, weights: &RangeInclusive<u16>) -> u16 {
    weight.max(*weights.start()).min(*weights.end())
}

/// How far `weight` is from `asked` in the order CSS Fonts tries them: lighter first below 400, heavier first above 500, and between the two heavier up to 500, then lighter, then heavier still.
fn distance(asked: u16, weight: u16) -> (u8, u16) {
    let heavier = weight > asked;
    let turn = match asked {
        _ if weight == asked => 0,
        ..400 => u8::from(heavier),
        400..=500 if heavier && weight <= 500 => 0,
        400..=500 => 1 + u8::from(heavier),
        501.. => u8::from(!heavier),
    };
    (turn, weight.abs_diff(asked))
}
