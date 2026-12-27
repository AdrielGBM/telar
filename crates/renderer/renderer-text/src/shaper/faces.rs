//! Which installed family a style is set in, and at which of its weights.
//!
//! cosmic-text sets text in the family it is asked for only when that family has a face of exactly the weight asked for, or a variable one over it, and leaves the family otherwise. So the weight is matched here first, inside the family, by the rules of CSS Fonts, and cosmic-text is asked for one the family has.
//!
//! It is asked for one family alone, and sets what that one lacks in the platform's fallbacks. So the rest of a list is walked here once it has shaped a line, and each cluster an earlier family lacks is asked for in the first that has it.

use std::ops::RangeInclusive;
use std::sync::{Arc, OnceLock};

use cosmic_text::fontdb::{Database, FaceInfo, ID, Query};
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, LayoutGlyph, Metrics, Shaping, Weight, harfrust,
};
use renderer_core::{FontFamily, FontStyle, TextStyle};
use rustc_hash::{FxHashMap, FxHashSet};
use skrifa::MetadataProvider;

use super::{LEFT_TO_RIGHT_MARK, RIGHT_TO_LEFT_MARK, cosmic_style};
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
    faces: FxHashMap<(FontFamily, Wanted), Option<Drawn>>,
    lists: FxHashMap<(FontFamily, Wanted), Arc<FaceList>>,
    /// Whether a face has every letter of a cluster.
    covered: FxHashMap<ID, FxHashMap<Box<str>, bool>>,
    fallbacks: FxHashMap<(FontFamily, FontStyle), FxHashMap<Box<str>, Option<FontFamily>>>,
}

/// The face a family draws a style in, and the weight it is drawn at.
#[derive(Clone, Copy)]
struct Drawn {
    face: ID,
    weight: Weight,
}

/// Where a style's text is set: the family it is shaped in, and what the letters that one lacks are looked for in.
pub(super) struct FaceList {
    wanted: Wanted,
    /// As the style names it.
    asked: FontFamily,
    /// The first family tried that has a face, which cosmic-text is asked for.
    shaped: FontFamily,
    weight: Weight,
    /// Whether `shaped` has a face of its own, rather than being a generic no face answers to.
    has_face: bool,
    /// The face its letters are drawn in, or those of its [`stand_in`](FaceMatcher::stand_in).
    drawn: Option<Drawn>,
    /// Whether there is another family to try where `shaped` lacks a letter.
    is_a_list: bool,
    /// Whether a letter no family tried has is right where cosmic-text sets it, as it is at the regular weight.
    keeps_fallbacks: bool,
    /// Every family tried that has a face, in order, worked out once a letter is lacked.
    members: OnceLock<Vec<Member>>,
}

struct Member {
    family: FontFamily,
    drawn: Drawn,
}

impl FaceList {
    pub(super) fn family(&self) -> Family<'_> {
        cosmic_family(&self.shaped)
    }

    pub(super) fn weight(&self) -> Weight {
        self.weight
    }

    /// Whether `glyph` is drawn where the first family tried draws it.
    fn draws(&self, glyph: &LayoutGlyph) -> bool {
        self.drawn
            .is_some_and(|drawn| (drawn.face, drawn.weight) == (glyph.font_id, glyph.font_weight))
    }

    /// Whether every letter stays where cosmic-text sets it.
    pub(super) fn is_settled(&self) -> bool {
        self.keeps_fallbacks && !self.is_a_list
    }
}

impl FaceMatcher {
    /// A matcher over a database whose faces are declared to cover `declared`, knowing no answer yet: one with other faces needs another matcher.
    pub(super) fn new(declared: DeclaredWeights) -> Self {
        Self {
            declared,
            installed: FxHashMap::default(),
            faces: FxHashMap::default(),
            lists: FxHashMap::default(),
            covered: FxHashMap::default(),
            fallbacks: FxHashMap::default(),
        }
    }

    /// The first family `family` tries that has a face, whatever its weight, or the default where none has: what a document does with a `font-family` list. `SystemUi` has no face of its own in a font database, so it is the default family too.
    pub(super) fn resolve<'a>(
        &mut self,
        family: &'a FontFamily,
        database: &Database,
    ) -> &'a FontFamily {
        let found = match family {
            FontFamily::Named(_) | FontFamily::Stack(_) => family
                .tried()
                .into_iter()
                .find(|member| self.exists(member, database)),
            generic => Some(generic),
        };
        match found {
            None | Some(FontFamily::SystemUi) => &FontFamily::SansSerif,
            Some(found) => found,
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
    fn weight(
        &mut self,
        family: &FontFamily,
        wanted: Wanted,
        font_system: &mut FontSystem,
    ) -> Weight {
        if let Some(drawn) = self.drawn(family, wanted, font_system.db()) {
            return drawn.weight;
        }
        if wanted.is_regular() {
            return Weight::NORMAL;
        }
        match self.stand_in(family, wanted.style, font_system) {
            Some(fallback) => self.weight(&fallback, wanted, font_system),
            None => Weight(wanted.weight),
        }
    }

    /// The face `family` draws `wanted` in, or `None` when it has none.
    fn drawn(&mut self, family: &FontFamily, wanted: Wanted, database: &Database) -> Option<Drawn> {
        let key = (family.clone(), wanted);
        if let Some(&known) = self.faces.get(&key) {
            return known;
        }
        let cosmic = cosmic_family(family);
        let drawn = nearest_face(
            database,
            &self.declared,
            database.family_name(&cosmic),
            wanted,
        );
        self.faces.insert(key, drawn);
        drawn
    }

    /// The family that answers for a generic no face answers to: the one its letters fall back to.
    fn stand_in(
        &mut self,
        generic: &FontFamily,
        style: FontStyle,
        font_system: &mut FontSystem,
    ) -> Option<FontFamily> {
        self.fallback(generic, "x", style, font_system)
    }

    /// Where text in `style` is set.
    pub(super) fn list(
        &mut self,
        style: &TextStyle,
        font_system: &mut FontSystem,
    ) -> Arc<FaceList> {
        let wanted = Wanted::of(style);
        let key = (style.font_family.clone(), wanted);
        if let Some(known) = self.lists.get(&key) {
            return known.clone();
        }
        let shaped = self.resolve(&style.font_family, font_system.db()).clone();
        let weight = self.weight(&shaped, wanted, font_system);
        let own = self.drawn(&shaped, wanted, font_system.db());
        let is_a_list = matches!(
            style.font_family,
            FontFamily::Named(_) | FontFamily::Stack(_)
        );
        let drawn = match own {
            None if is_a_list => self
                .member(&shaped, wanted, font_system)
                .map(|member| member.drawn),
            own => own,
        };
        let list = Arc::new(FaceList {
            wanted,
            asked: style.font_family.clone(),
            weight,
            has_face: own.is_some(),
            drawn,
            shaped,
            is_a_list,
            keeps_fallbacks: wanted.is_regular() && weight == Weight::NORMAL,
            members: OnceLock::new(),
        });
        self.lists.insert(key, list.clone());
        list
    }

    fn members(&mut self, list: &FaceList, font_system: &mut FontSystem) -> Vec<Member> {
        let mut members: Vec<Member> = Vec::new();
        for family in list.asked.tried() {
            let Some(member) = self.member(family, list.wanted, font_system) else {
                continue;
            };
            if members
                .iter()
                .all(|other| other.drawn.face != member.drawn.face)
            {
                members.push(member);
            }
        }
        members
    }

    fn member(
        &mut self,
        family: &FontFamily,
        wanted: Wanted,
        font_system: &mut FontSystem,
    ) -> Option<Member> {
        if let Some(drawn) = self.drawn(family, wanted, font_system.db()) {
            let family = family.clone();
            return Some(Member { family, drawn });
        }
        if let FontFamily::Named(_) = family {
            return None;
        }
        let family = self.stand_in(family, wanted.style, font_system)?;
        let drawn = self.drawn(&family, wanted, font_system.db())?;
        Some(Member { family, drawn })
    }

    /// The family and weight `cluster` is asked for in when what its text is shaped in is not where it belongs: the first family of `list` that has it, or else its [`fallback`](Self::fallback) at the weight that family has nearest the one asked for, rather than the one the text's own family ended up with.
    fn substitute(
        &mut self,
        list: &FaceList,
        cluster: &str,
        font_system: &mut FontSystem,
    ) -> Option<(FontFamily, Weight)> {
        let members = match list.members.get() {
            Some(members) => members,
            None => {
                let members = self.members(list, font_system);
                list.members.get_or_init(|| members)
            }
        };
        let has_it = members
            .iter()
            .find(|member| self.covers(member.drawn, cluster, font_system));
        if let Some(member) = has_it {
            let is_shaped_in = list.has_face
                && list
                    .drawn
                    .is_some_and(|drawn| drawn.face == member.drawn.face);
            return (!is_shaped_in).then(|| (member.family.clone(), member.drawn.weight));
        }
        if list.keeps_fallbacks {
            return None;
        }
        let fallback = self.fallback(&list.shaped, cluster, list.wanted.style, font_system)?;
        let weight = self.weight(&fallback, list.wanted, font_system);
        Some((fallback, weight))
    }

    fn covers(&mut self, drawn: Drawn, cluster: &str, font_system: &mut FontSystem) -> bool {
        let known = self.covered.entry(drawn.face).or_default();
        if let Some(&known) = known.get(cluster) {
            return known;
        }
        let Some(font) = font_system.get_font(drawn.face, drawn.weight) else {
            return false;
        };
        let mut buffer = harfrust::UnicodeBuffer::new();
        buffer.push_str(cluster);
        buffer.guess_segment_properties();
        let shaped = font.shaper().shape(buffer, &[]);
        let covers = shaped.glyph_infos().iter().all(|glyph| glyph.glyph_id != 0);
        known.insert(cluster.into(), covers);
        covers
    }

    /// Where the family changes between two clusters of `text`, all in `style`, by the byte the second one starts at.
    pub(super) fn family_changes(
        &mut self,
        text: &str,
        style: &TextStyle,
        font_system: &mut FontSystem,
    ) -> Vec<usize> {
        let list = self.list(style, font_system);
        if list.is_settled() {
            return Vec::new();
        }
        let mut changes = Vec::new();
        let mut before = None;
        let mut clusters = text
            .char_indices()
            .filter(|&(_, letter)| !joins_the_letter_before(letter))
            .map(|(at, _)| at)
            .peekable();
        while let Some(at) = clusters.next() {
            let end = clusters.peek().copied().unwrap_or(text.len());
            let family = self.substitute(&list, &text[at..end], font_system);
            if before.as_ref().is_some_and(|before| *before != family) {
                changes.push(at);
            }
            before = Some(family);
        }
        changes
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

    /// Sets each glyph of `buffer` its family lacks where [`substitute`](Self::substitute) says, and shapes the lines this changes again. `list_of` answers for the run a glyph's metadata names.
    pub(super) fn settle_fallbacks<'a>(
        &mut self,
        buffer: &mut Buffer,
        font_system: &mut FontSystem,
        list_of: impl Fn(usize) -> &'a FaceList,
    ) {
        // Each place is settled once, so every pass has fewer left, whatever face the new shaping puts there.
        let mut settled = FxHashSet::default();
        while self.settle_visible(buffer, font_system, &list_of, &mut settled) {
            // May let lines into the box that were not shaped before.
            buffer.shape_until_scroll(font_system, false);
        }
    }

    /// One pass of [`settle_fallbacks`](Self::settle_fallbacks) over the lines shaped so far, leaving out the places already `settled`, each a line and the byte a cluster starts at in it. Says whether it settled any.
    fn settle_visible<'a>(
        &mut self,
        buffer: &mut Buffer,
        font_system: &mut FontSystem,
        list_of: &impl Fn(usize) -> &'a FaceList,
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
                let list = list_of(run[0].metadata);
                if list.is_settled() || list.draws(&run[0]) {
                    continue;
                }
                for glyph in run {
                    if settled.contains(&(at, glyph.start)) {
                        continue;
                    }
                    let cluster = glyph.start..glyph.end;
                    let text = &line.text()[cluster.clone()];
                    let Some((family, weight)) = self.substitute(list, text, font_system) else {
                        continue;
                    };
                    if weight == glyph.font_weight
                        && has_face(font_system.db(), &family, glyph.font_id)
                    {
                        continue;
                    }
                    settled.insert((at, glyph.start));
                    let attrs = line.attrs_list().get_span(glyph.start);
                    changed
                        .get_or_insert_with(|| line.attrs_list().clone())
                        .add_span(
                            cluster,
                            &attrs.family(cosmic_family(&family)).weight(weight),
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

/// Whether `letter` is set with the one before it: a mark over it, or a character that is not drawn.
fn joins_the_letter_before(letter: char) -> bool {
    use unicode_bidi::BidiClass::{BN, FSI, LRE, LRI, LRO, NSM, PDF, PDI, RLE, RLI, RLO};
    matches!(letter, LEFT_TO_RIGHT_MARK | RIGHT_TO_LEFT_MARK)
        || matches!(
            unicode_bidi::bidi_class(letter),
            BN | FSI | LRE | LRI | LRO | NSM | PDF | PDI | RLE | RLI | RLO
        )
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

/// The face `family` draws `wanted` in, or `None` when it has none: its width is matched first, then its slant, then its weight, a variable face taking the weight clamped to its range.
fn nearest_face(
    database: &Database,
    declared: &DeclaredWeights,
    family: &str,
    wanted: Wanted,
) -> Option<Drawn> {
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
    let front_reaches = front_weights.drawable.contains(&drawn);
    let astray = match front_reaches {
        true => front.id != face.id && !front_weights.covered.contains(&drawn),
        false => others
            .iter()
            .any(|(_, weights)| weights.drawable.contains(&drawn)),
    };
    Some(Drawn {
        face: match front_reaches || astray {
            true => front.id,
            false => face.id,
        },
        weight: match astray {
            true => front.weight,
            false => Weight(drawn),
        },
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
