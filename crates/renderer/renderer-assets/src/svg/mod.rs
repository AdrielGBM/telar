//! [`SvgData`]: an SVG as either a vector display list or a rasterized fallback, fitted per use.

#[cfg(feature = "dynamic-svg")]
mod bake;
mod grid;
#[cfg(feature = "dynamic-svg")]
mod parse;
#[cfg(feature = "dynamic-svg")]
mod raster;
mod refit;
#[cfg(all(test, feature = "dynamic-svg"))]
#[path = "svg.test.rs"]
mod tests;
#[cfg(feature = "dynamic-svg")]
mod vector;

use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use geometry_core::{ObjectFit, Point};
use rustc_hash::{FxHashMap, FxHasher};

use renderer_core::{
    BlendMode, Color, DrawCommand, ImageData, PathData, PathStyle, PathVerb, hash_path_style,
};

#[cfg(feature = "bake")]
pub use bake::{NoStrokes, bake_to_source, no_strokes};

#[derive(Debug, Clone, thiserror::Error)]
#[error("failed to parse SVG: {0}")]
/// An SVG could not be parsed or converted.
pub struct SvgError(String);

/// How the strokes of artwork are drawn where it is fitted. The default draws them as the artwork does, growing with it.
///
/// It changes nothing in artwork that has no stroke: a filled shape keeps its outline, and artwork drawn as pixels has none left to widen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ArtworkStroke {
    /// The width of every stroke, in the units the artwork is drawn in, or in pixels where [`in_pixels`](Self::in_pixels) says so; `None` keeps each stroke's own.
    pub width: Option<f32>,
    /// Whether a stroke is as many pixels wide as its width says, and its dashes as long, whatever size the artwork is drawn at.
    pub in_pixels: bool,
    /// The device's pixels to draw on; `None` leaves strokes at the width and place the size gives them.
    pub grid: Option<PixelGrid>,
}

/// The pixels of the device that strokes are drawn on, each stroke a whole number of them wide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelGrid {
    /// How many of the device's pixels one unit of the box the artwork is fitted in covers.
    pub density: f32,
    /// Whether what the artwork draws level or upright is also moved onto whole pixels. Artwork that turns is left where it is, for it stands on them at no other angle.
    pub places: bool,
}

/// What the display list depends on, a number by its bits.
#[derive(PartialEq, Eq, Hash)]
struct MemoKey {
    size: (u32, u32),
    tint: Option<[u32; 4]>,
    stroke_width: Option<u32>,
    stroke_in_pixels: bool,
    grid: Option<(u32, bool)>,
    fit: u8,
}

/// An SVG document that converts to the renderer's `DrawCommand`s.
///
/// It is either parsed at runtime with usvg (the `dynamic-svg` path) or BAKED at build time, into the same display list, which renders with no SVG dependency. The vector case is the common one; SVGs using features without a drawing primitive fall back to a single rasterized `DrawCommand::Image`.
pub struct SvgData {
    // Content-derived (not a counter) so rebuilding the same SVG keeps a stable id for downstream caches.
    id: u64,
    size: (f32, f32),
    source: SvgSource,
    memo: Mutex<FxHashMap<MemoKey, Arc<Vec<DrawCommand>>>>,
}

enum SvgSource {
    Converted(BakedSvg),
    // Parsed at run time and beyond our primitives, so rasterized at each size it is drawn.
    #[cfg(feature = "dynamic-svg")]
    Rasterized(Box<usvg::Tree>),
}

/// A pre-converted SVG in intrinsic viewBox space, with original colors and no letterbox fit applied. One command of a baked vector list: exactly the three shapes `vector::convert_group` produces, and no others.
///
/// A `Vec<DrawCommand>` said the same thing in a comment, and three walkers over it each answered a different way when handed something else — one panicked, one cloned it through with a debug assertion, one hashed a marker byte — while the public constructor accepted any command at all. Narrowing the type deletes the question: every walk is exhaustive and there is no unexpected command to disagree about.
#[derive(Debug, Clone, PartialEq)]
pub enum VectorCommand {
    /// One filled or stroked path.
    Path {
        /// The outline, shared with every other command that draws the same shape.
        data: Arc<PathData>,
        /// How the outline is painted.
        style: Arc<PathStyle>,
        /// How long one unit the path was drawn in is in this list's space, which a stroke width given in the units it was drawn in is scaled by.
        unit: f32,
    },
    /// Starts compositing what follows as one group, until the matching [`PopLayer`](Self::PopLayer).
    PushLayer {
        /// How opaque the finished group is drawn, from 0 to 1.
        opacity: f32,
    },
    /// Ends the group the last unmatched [`PushLayer`](Self::PushLayer) opened.
    PopLayer,
}

impl VectorCommand {
    /// The renderer's own command for this one. Total in this direction — every vector command is a draw command, which is why the narrowing costs nothing at the point of use.
    pub(crate) fn to_draw(&self) -> DrawCommand {
        match self {
            VectorCommand::Path { data, style, .. } => DrawCommand::Path {
                data: Arc::clone(data),
                style: Arc::clone(style),
            },
            VectorCommand::PushLayer { opacity } => DrawCommand::PushLayer {
                opacity: *opacity,
                backdrop_blur: None,
                blend: BlendMode::Normal,
                mask: renderer_core::LayerMask::None,
            },
            VectorCommand::PopLayer => DrawCommand::PopLayer,
        }
    }
}

pub(crate) enum BakedSvg {
    // Paths plus PushLayer/PopLayer, exactly what `vector::convert_group` produces under an identity transform.
    Vector(Vec<VectorCommand>),
    // The whole SVG pre-rasterized (the fallback for unsupported features), at its own resolution.
    Raster {
        image: Arc<ImageData>,
        raster_size: (f32, f32),
    },
}

// Marks conversion of a feature we have no primitive for; the caller then rasterizes the whole tree.
#[cfg(feature = "dynamic-svg")]
pub(crate) struct Unsupported;

// SvgData is shared across threads via Arc; hold this for every feature combination.
const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SvgData>();
};

impl SvgData {
    // Named `from_str` per the public API; it is fallible on content, not a `FromStr` impl.
    /// Parses SVG source at run time; the content hash of `svg` is the [`id`](Self::id).
    #[cfg(feature = "dynamic-svg")]
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(svg: &str) -> Result<Self, SvgError> {
        let tree = parse::parse(svg)?;
        let size = tree.size();
        let source = match vector::convert(&tree) {
            Ok(commands) => SvgSource::Converted(BakedSvg::Vector(commands)),
            Err(Unsupported) => SvgSource::Rasterized(Box::new(tree)),
        };
        let mut hasher = FxHasher::default();
        svg.as_bytes().hash(&mut hasher);
        Ok(Self {
            id: hasher.finish(),
            size: (size.width(), size.height()),
            source,
            memo: Mutex::new(FxHashMap::default()),
        })
    }

    /// A pre-baked vector display list (paths plus PushLayer/PopLayer) in intrinsic viewBox space, with original colors and no fit applied. `commands_for` re-fits it into widget space.
    pub fn from_baked_vector(intrinsic: (f32, f32), commands: Vec<VectorCommand>) -> Self {
        Self::from_baked(intrinsic, BakedSvg::Vector(commands))
    }

    /// A pre-rasterized SVG (the fallback for features without a vector primitive). `raster_size` is the bitmap's own resolution; `commands_for` draws it into the letterboxed content rect.
    pub fn from_baked_raster(
        intrinsic: (f32, f32),
        image: ImageData,
        raster_size: (f32, f32),
    ) -> Self {
        Self::from_baked(
            intrinsic,
            BakedSvg::Raster {
                image: Arc::new(image),
                raster_size,
            },
        )
    }

    pub(crate) fn from_baked(intrinsic: (f32, f32), baked: BakedSvg) -> Self {
        Self {
            id: hash_baked(intrinsic, &baked),
            size: intrinsic,
            source: SvgSource::Converted(baked),
            memo: Mutex::new(FxHashMap::default()),
        }
    }

    /// Stable, content-derived id. Same content produces the same id across instances.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The SVG's own width and height, in the viewBox space its commands are baked in.
    pub fn intrinsic_size(&self) -> (f32, f32) {
        self.size
    }

    /// Whether any of it is drawn as a stroke, which is what an [`ArtworkStroke`] changes: not where every shape is filled, nor where it is drawn as pixels for a feature with no drawing primitive.
    pub fn has_strokes(&self) -> bool {
        match &self.source {
            SvgSource::Converted(BakedSvg::Vector(commands)) => has_strokes(commands),
            _ => false,
        }
    }

    /// Display list in the widget's LOCAL space (`0,0..width,height`), memoized per what it is given. `stroke` says how every stroked path is drawn, in parsed and baked artwork alike.
    pub fn commands_for(
        &self,
        width: f32,
        height: f32,
        tint: Option<Color>,
        stroke: ArtworkStroke,
        fit: ObjectFit,
    ) -> Arc<Vec<DrawCommand>> {
        let key = MemoKey {
            size: (width.to_bits(), height.to_bits()),
            tint: tint.map(|c| [c.r.to_bits(), c.g.to_bits(), c.b.to_bits(), c.a.to_bits()]),
            stroke_width: stroke.width.map(f32::to_bits),
            stroke_in_pixels: stroke.in_pixels,
            grid: stroke
                .grid
                .map(|grid| (grid.density.to_bits(), grid.places)),
            fit: fit_key(fit),
        };
        let mut memo = self.memo.lock().unwrap();
        if let Some(cached) = memo.get(&key) {
            return Arc::clone(cached);
        }
        let commands = Arc::new(self.build_commands(width, height, tint, stroke, fit));
        // Simple bound: drop the whole cache rather than track an LRU; these display lists are cheap to rebuild.
        if memo.len() >= 16 {
            memo.clear();
        }
        memo.insert(key, Arc::clone(&commands));
        commands
    }

    fn build_commands(
        &self,
        width: f32,
        height: f32,
        tint: Option<Color>,
        stroke: ArtworkStroke,
        fit: ObjectFit,
    ) -> Vec<DrawCommand> {
        let (vb_w, vb_h) = self.size;
        if vb_w <= 0.0 || vb_h <= 0.0 || width <= 0.0 || height <= 0.0 {
            return Vec::new();
        }
        // `contain`/`cover` give `sx == sy` (uniform, centered); `fill` gives `sx != sy` at the origin.
        let (sx, sy, offset_x, offset_y) = fit_params(vb_w, vb_h, width, height, fit);
        let fitted_w = vb_w * sx;
        let fitted_h = vb_h * sy;

        match &self.source {
            SvgSource::Converted(BakedSvg::Vector(commands)) => {
                let fitted =
                    refit::refit_vector(commands, (sx, sy), (offset_x, offset_y), tint, stroke);
                match stroke.grid {
                    Some(grid) => grid::on_grid(fitted, (width, height), grid),
                    None => fitted,
                }
            }
            SvgSource::Converted(BakedSvg::Raster { image, .. }) => {
                refit::refit_raster(image, fitted_w, fitted_h, offset_x, offset_y, tint)
            }
            #[cfg(feature = "dynamic-svg")]
            SvgSource::Rasterized(tree) => raster::raster_fallback(
                tree, self.size, fitted_w, fitted_h, offset_x, offset_y, tint,
            ),
        }
    }
}

fn has_strokes(commands: &[VectorCommand]) -> bool {
    commands.iter().any(|command| match command {
        VectorCommand::Path { style, .. } => style.stroke.is_some(),
        VectorCommand::PushLayer { .. } | VectorCommand::PopLayer => false,
    })
}

/// Maps the intrinsic viewBox into widget space for `fit`, as `(scale_x, scale_y, offset_x, offset_y)`.
///
/// `contain` and `cover` are uniform (`sx == sy`) and centered — `contain` fits inside (letterbox), `cover` fills and overflows (the widget clips it). `fill` stretches each axis independently to the box, anchored at the origin.
fn fit_params(
    vb_w: f32,
    vb_h: f32,
    width: f32,
    height: f32,
    fit: ObjectFit,
) -> (f32, f32, f32, f32) {
    match fit {
        ObjectFit::Fill => (width / vb_w, height / vb_h, 0.0, 0.0),
        // A vector has no pixel grid to keep even and no pixels to repeat, so `ContainInteger` and `Tile` place it as `Contain` does.
        ObjectFit::Contain
        | ObjectFit::Cover
        | ObjectFit::ContainInteger
        | ObjectFit::Tile { .. } => {
            let sx = width / vb_w;
            let sy = height / vb_h;
            let s = if fit == ObjectFit::Cover {
                sx.max(sy)
            } else {
                sx.min(sy)
            };
            (s, s, (width - vb_w * s) * 0.5, (height - vb_h * s) * 0.5)
        }
    }
}

/// The part of `fit` that changes the display list: `ContainInteger` and `Tile` place artwork exactly as `Contain` does.
fn fit_key(fit: ObjectFit) -> u8 {
    match fit {
        ObjectFit::Fill => 0,
        ObjectFit::Contain | ObjectFit::ContainInteger | ObjectFit::Tile { .. } => 1,
        ObjectFit::Cover => 2,
    }
}

fn hash_baked(intrinsic: (f32, f32), baked: &BakedSvg) -> u64 {
    let mut h = FxHasher::default();
    intrinsic.0.to_bits().hash(&mut h);
    intrinsic.1.to_bits().hash(&mut h);
    match baked {
        BakedSvg::Vector(cmds) => {
            0u8.hash(&mut h);
            cmds.len().hash(&mut h);
            for cmd in cmds {
                hash_command(cmd, &mut h);
            }
        }
        BakedSvg::Raster { image, raster_size } => {
            1u8.hash(&mut h);
            raster_size.0.to_bits().hash(&mut h);
            raster_size.1.to_bits().hash(&mut h);
            image.width().hash(&mut h);
            image.height().hash(&mut h);
            image.pixels().hash(&mut h);
        }
    }
    h.finish()
}

fn hash_command<H: Hasher>(cmd: &VectorCommand, h: &mut H) {
    match cmd {
        VectorCommand::Path { data, style, unit } => {
            0u8.hash(h);
            for v in data.verbs() {
                hash_verb(v, h);
            }
            hash_path_style(style).hash(h);
            unit.to_bits().hash(h);
        }
        VectorCommand::PushLayer { opacity } => {
            1u8.hash(h);
            opacity.to_bits().hash(h);
        }
        VectorCommand::PopLayer => 2u8.hash(h),
    }
}

fn hash_verb<H: Hasher>(v: &PathVerb, h: &mut H) {
    match v {
        PathVerb::MoveTo(p) => {
            0u8.hash(h);
            hash_point(p, h);
        }
        PathVerb::LineTo(p) => {
            1u8.hash(h);
            hash_point(p, h);
        }
        PathVerb::QuadTo { ctrl, to } => {
            2u8.hash(h);
            hash_point(ctrl, h);
            hash_point(to, h);
        }
        PathVerb::CubicTo { ctrl1, ctrl2, to } => {
            3u8.hash(h);
            hash_point(ctrl1, h);
            hash_point(ctrl2, h);
            hash_point(to, h);
        }
        PathVerb::Close => 4u8.hash(h),
    }
}

fn hash_point<H: Hasher>(p: &Point, h: &mut H) {
    p.x.to_bits().hash(h);
    p.y.to_bits().hash(h);
}
