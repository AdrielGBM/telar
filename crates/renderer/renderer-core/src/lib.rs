//! The vocabulary every renderer shares: draw commands, styles, dirty tracking and the backend trait.
//!
//! Holds no rasterizer of its own — the software, hardware, terminal and document backends all consume these types, which is what lets a frame be composed once and drawn by any of them.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod align;
mod blend;
mod command;
pub mod culling;
mod debug_settings;
pub mod dirty;
#[cfg(any(test, feature = "test-support"))]
pub mod dirty_scenarios;
mod draw_state;
mod element;
mod error;
pub mod font_config;
pub mod gpu_sync;
mod hash;
mod image;
mod image_fill;
mod metrics;
mod path;
pub mod perf;
mod preprocess;
mod renderer;
mod shadow;
mod style;
mod style_pool;
mod text_lines;
pub mod wire;

/// The control-point ratio that approximates a quarter circle with a cubic Bézier.
pub const BEZIER_CIRCLE_K: f32 = 0.552_284_8;

pub use blend::BlendMode;
pub use command::{BackdropBlur, DrawCommand, LayerMask, SurfaceLinks};
pub use culling::{FontMetrics, corner_boxes, extend_bounds};
pub use debug_settings::{DebugFlag, DebugSettings};
#[doc(hidden)]
pub use dirty::ScrollBlit;
pub use draw_state::{DrawState, Surface, for_each_with_matrix, transform_clip_rect};
pub use element::{
    Annotation, Autofill, Characters, ConsumedKeys, CurrentKind, Destination, EdgeFade, Editing,
    Element, ElementId, FixedAt, Focusable, ForcedColors, HeadingLevel, LayerMark, LetterCase,
    Link, Modal, Picture, PictureFit, PointerReach, Role, ScrollMotion, ScrollSnap, ScrollTo,
    Selecting, Semantics, SurfaceKey, TextKind, ToggleKind, Toggled, Utterance, Value, WordLinks,
    aria_live, decimal_digit,
};
pub use error::RendererError;
pub use font_config::{
    ExclusiveFontsError, FontAsset, FontAxis, FontConfig, FontHost, FontSource, FontSources,
    FontWeight, GenericFamilies, WeightRangeError,
};
pub use geometry_core::{BorderRadius, Color, Insets};
pub use hash::{hash_draw_commands, hash_draw_commands_into, hash_pod_slice, hash_spans_into};
pub use image::{ExternalTexture, ImageData, ImageDataError, Linked, premultiply_rgba};
pub use image_fill::{ImageFill, ImageSlice, SlicePiece};
pub use metrics::{TextMetrics, TextPlacement};
pub use path::{PathData, PathVerb};
pub use preprocess::{ScaleScratch, blur_padding, blur_sigma, expand_fill_layers};
pub use renderer::{BuiltRenderer, RenderBackend, RendererBuild, RendererFactory};
pub use shadow::ShadowLayout;
pub use style::{
    Border, BorderKind, CasedText, Clamp, Dash, Declared, DecorationLength, DecorationMetric,
    DecorationStyle, FillRule, FitWidth, FontFamily, FontFeatures, FontFit, FontStyle, FontTag,
    FontVariations, Gradient, GradientKind, GradientStop, GradientStops, InlineBox, LineCap,
    LineHeight, LineJoin, MITER_LIMIT, OBJECT_REPLACEMENT, Paint, PathStyle, Raster, RectStyle,
    ResolvedGradient, RubyFit, RubyStyle, Scale, Segment, Shadow, ShapeStyle, Span, SpanLink,
    Stroke, TextAlign, TextCase, TextDecoration, TextLength, TextShadow, TextStyle, TextWrap,
    UnpaintedFrame, WAVY_UNDERLINE_DEPTH, WORD_JOINER, between_boxes, border_inner_shape,
    case_text, css_string, inline_boxes, link_at, links_among, ruby_inline, span_segments,
};
pub use style_pool::{hash_declared, hash_path_style, hash_text_style};
pub use text_lines::{PlacedGlyph, TextCluster, TextLine};
