//! One frame, in three phases: plan the damage, clear what it covers, then replay the commands into it.

use std::iter;
use std::num::NonZeroU32;

use geometry_core::Rect;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use renderer_core::perf::{self, Phase};
use renderer_core::{
    BlendMode, BorderRadius, Color, DrawCommand, LayerMask, RenderBackend, RendererError,
    expand_fill_layers,
};
use smallvec::SmallVec;
use tiny_skia::{Mask, Pixmap, PixmapMut, PixmapRef};

use super::SoftwareRenderer;
use super::clip::{ClipMask, ClipShape};
use super::pixels::{
    LayerBounds, apply_scroll_blit, clamp_to_pixels, compute_layer_bounds, cull_bounds,
    fill_region, hash_commands_with_dimensions,
};
use super::present::FrameOp;

pub(super) type Regions = SmallVec<[Rect; 8]>;

// Past every cadence a live UI repaints at — a seconds clock at 1 Hz, a caret blinking at about 2 Hz — with room for jitter, so a window that is still changing never gives up its second buffer and masks only to allocate them again a frame later. Past it, what they cost to make again is one copy of the frame on screen, at most once per idle stretch.
const IDLE_RELEASE: std::time::Duration = std::time::Duration::from_secs(2);

enum FrameAction {
    Present(FrameOp),
    Render(FramePlan),
}

// `damage` holds the whole-pixel regions to clear and redraw, `None` meaning the whole frame.
struct FramePlan {
    frame_op: FrameOp,
    damage: Option<Regions>,
    input_hash: u64,
    blit: Option<ScrollBlit>,
}

impl FramePlan {
    fn full(input_hash: u64) -> Self {
        Self {
            frame_op: FrameOp::Full,
            damage: None,
            input_hash,
            blit: None,
        }
    }
}

// Content inside `clip` moved by the delta, applied to the previous frame before this one is drawn over it.
struct ScrollBlit {
    clip: Rect,
    delta_x: f32,
    delta_y: f32,
}

pub(super) struct Layer {
    pixmap: Pixmap,
    opacity: f32,
    blend: tiny_skia::BlendMode,
    origin: (i32, i32),
    role: LayerMask,
    /// For a layer a mask applies to, the source it is shown through.
    source: Option<(Pixmap, (i32, i32))>,
    // The clips already open when the layer was pushed mask its composite, so only those opened inside it mask its content.
    clip_depth: usize,
    mask: Option<ClipMask>,
}

/// A mask source once it has been drawn: what it covered, or nothing at all, which hides the layer it applies to.
pub(super) enum MaskSource {
    Empty,
    Drawn(Pixmap, (i32, i32)),
}

fn skia_blend(blend: BlendMode) -> tiny_skia::BlendMode {
    match blend {
        BlendMode::Normal => tiny_skia::BlendMode::SourceOver,
        BlendMode::Multiply => tiny_skia::BlendMode::Multiply,
        BlendMode::Screen => tiny_skia::BlendMode::Screen,
        BlendMode::Overlay => tiny_skia::BlendMode::Overlay,
        BlendMode::Darken => tiny_skia::BlendMode::Darken,
        BlendMode::Lighten => tiny_skia::BlendMode::Lighten,
        BlendMode::ColorDodge => tiny_skia::BlendMode::ColorDodge,
        BlendMode::ColorBurn => tiny_skia::BlendMode::ColorBurn,
        BlendMode::HardLight => tiny_skia::BlendMode::HardLight,
        BlendMode::SoftLight => tiny_skia::BlendMode::SoftLight,
        BlendMode::Difference => tiny_skia::BlendMode::Difference,
        BlendMode::Exclusion => tiny_skia::BlendMode::Exclusion,
        BlendMode::Hue => tiny_skia::BlendMode::Hue,
        BlendMode::Saturation => tiny_skia::BlendMode::Saturation,
        BlendMode::Color => tiny_skia::BlendMode::Color,
        BlendMode::Luminosity => tiny_skia::BlendMode::Luminosity,
        BlendMode::Plus => tiny_skia::BlendMode::Plus,
    }
}

struct Canvas<'a> {
    pixmap: PixmapMut<'a>,
    mask: Option<&'a Mask>,
    origin: (i32, i32),
    transform: tiny_skia::Transform,
    clip: Option<Rect>,
    blur_scratch: &'a mut Vec<u8>,
}

fn on_pixels(rects: impl IntoIterator<Item = Rect>, width: u32, height: u32) -> Regions {
    rects
        .into_iter()
        .filter_map(|rect| clamp_to_pixels(rect, width, height))
        .map(|(x0, y0, x1, y1)| Rect::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32))
        .collect()
}

fn repaints(damage: Option<&[Rect]>, rect: Rect) -> bool {
    damage.is_none_or(|regions| regions.iter().any(|region| region.overlaps(rect)))
}

fn take_mask(pool: &mut Vec<ClipMask>, width: u32, height: u32) -> Option<ClipMask> {
    pool.pop()
        .filter(|mask| mask.fits(width, height))
        .or_else(|| ClipMask::new(width, height))
}

impl<D, W> SoftwareRenderer<D, W>
where
    D: HasDisplayHandle,
    W: HasWindowHandle,
{
    fn plan_frame(&mut self, commands: &[DrawCommand], clear_color: Option<Color>) -> FrameAction {
        let shadows = self.poll_pending_shadows();
        let forced = std::mem::take(&mut self.redraw_in_full);
        let clear_color_changed = clear_color != self.prev_clear_color;
        if shadows.is_empty()
            && !forced
            && !clear_color_changed
            && commands == self.prev_commands.as_slice()
        {
            return FrameAction::Present(FrameOp::NoChange);
        }

        let change = (!self.prev_commands.is_empty()).then(|| {
            let fm = &self.font_metrics;
            self.frame_diff
                .compare(commands, &self.prev_commands, |c, m| {
                    renderer_core::culling::command_visual_rect(c, m, fm)
                })
        });
        let (damage, maybe_scroll) = change.map_or((None, None), |c| (Some(c.damage), c.scroll));

        let input_hash = renderer_core::hash_draw_commands(commands);
        if input_hash != self.prev_commands_hash {
            self.prev_commands.clear();
            self.prev_commands.extend(commands.iter().cloned());
            self.prev_commands_hash = input_hash;
        }
        self.prev_clear_color = clear_color;

        let full = FrameAction::Render(FramePlan::full(input_hash));
        // Every pixel is cleared to it, so this is the one change no region can bound.
        if forced || clear_color_changed {
            return full;
        }
        let (width, height) = (self.width, self.height);
        // A shadow that finished blurring changes the frame where its command paints, and the commands around it did not change, so its footprint is the only thing pointing at those pixels.
        let arrived = || shadows.iter().copied();
        let (damage, changed, blit) = match (maybe_scroll, damage) {
            (Some(scroll), _) => {
                let extra = scroll.extra_dirty.iter().copied();
                (
                    on_pixels(
                        iter::once(scroll.exposed_band)
                            .chain(extra.clone())
                            .chain(arrived()),
                        width,
                        height,
                    ),
                    on_pixels(
                        iter::once(scroll.scroll_clip).chain(extra).chain(arrived()),
                        width,
                        height,
                    ),
                    Some(ScrollBlit {
                        clip: scroll.scroll_clip,
                        delta_x: scroll.delta_x as f32,
                        delta_y: scroll.delta_y as f32,
                    }),
                )
            }
            (None, Some(rects)) => {
                let damage = on_pixels(rects.into_iter().chain(arrived()), width, height);
                (damage.clone(), damage, None)
            }
            // No frame before this one to diff against.
            (None, None) => return full,
        };
        if changed.is_empty() {
            return FrameAction::Present(FrameOp::NoChange);
        }
        FrameAction::Render(FramePlan {
            frame_op: FrameOp::Regions(changed),
            damage: Some(damage),
            input_hash,
            blit,
        })
    }

    pub(super) fn render(
        &mut self,
        commands: &[DrawCommand],
        clear_color: Option<Color>,
    ) -> FrameOp {
        let plan_start = perf::now_if_enabled();
        let action = self.plan_frame(commands, clear_color);
        perf::record_since(Phase::Plan, plan_start);
        let Some(action) = self.bind(action, commands) else {
            return FrameOp::NoChange;
        };
        let FramePlan {
            frame_op,
            damage,
            input_hash,
            blit,
        } = match action {
            FrameAction::Present(op) => return op,
            FrameAction::Render(plan) => plan,
        };

        let interpret_start = perf::now_if_enabled();
        if let (Some(blit), Some(mut target)) = (blit, self.target.pixmap_mut()) {
            apply_scroll_blit(&mut target, blit.clip, blit.delta_x, blit.delta_y);
        }
        self.clear(clear_color, damage.as_deref());
        self.draw_state.reset();
        self.clip_shapes.clear();
        self.layer_stack.clear();
        self.pending_mask = None;

        match &self.expanded_commands_cache {
            Some((cached_hash, _)) if *cached_hash == input_hash => {}
            _ => {
                let stored = expand_fill_layers(commands).unwrap_or_else(|| commands.to_vec());
                self.expanded_commands_cache = Some((input_hash, stored));
            }
        };

        let layer_boxes = {
            let commands: &[DrawCommand] = &self.expanded_commands_cache.as_ref().unwrap().1;
            let bbox_hash = hash_commands_with_dimensions(commands, self.width, self.height);
            match &self.layer_bounds_cache {
                Some((cached_hash, cached)) if *cached_hash == bbox_hash => cached.clone(),
                _ => {
                    let result =
                        compute_layer_bounds(commands, self.width, self.height, &self.font_metrics);
                    self.layer_bounds_cache = Some((bbox_hash, result.clone()));
                    result
                }
            }
        };

        // The command loop needs `&mut self` but the expanded list lives inside it, so it is moved out for the duration and restored after, preserving the expand cache exactly.
        let taken = std::mem::take(&mut self.expanded_commands_cache);
        self.run_commands(&taken.as_ref().unwrap().1, damage.as_deref(), &layer_boxes);
        self.expanded_commands_cache = taken;
        perf::record_since(Phase::Interpret, interpret_start);
        frame_op
    }

    // On the in-place path the frame is drawn into a present buffer, which is picked and caught up with the frame on screen first; one that cannot be is drawn whole. `None` when there is no buffer to draw into, and the frame is lost.
    fn bind(&mut self, action: FrameAction, commands: &[DrawCommand]) -> Option<FrameAction> {
        #[cfg(target_os = "linux")]
        if let Some(alpha) = self
            .target
            .alpha
            .as_mut()
            .filter(|alpha| alpha.draws_in_place())
        {
            // A frame that changed nothing is already on screen, so it takes no buffer.
            let whole = match &action {
                FrameAction::Present(_) => return Some(action),
                FrameAction::Render(plan) => matches!(plan.frame_op, FrameOp::Full),
            };
            match alpha.begin(self.width, self.height, &self.present_log, whole) {
                None => {
                    self.forget_previous_frame();
                    return None;
                }
                Some(false) if !whole => {
                    let input_hash = renderer_core::hash_draw_commands(commands);
                    return Some(FrameAction::Render(FramePlan::full(input_hash)));
                }
                Some(_) => {}
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = commands;
        Some(action)
    }

    // So the next frame is drawn whole, since nothing holds this one.
    pub(super) fn forget_previous_frame(&mut self) {
        self.prev_commands.clear();
        self.prev_commands_hash = 0;
        self.prev_clear_color = None;
    }

    fn clear(&mut self, clear_color: Option<Color>, damage: Option<&[Rect]>) {
        let Some(mut pixmap) = self.target.pixmap_mut() else {
            return;
        };
        let color = clear_color
            .map(crate::primitives::to_skia_color)
            .unwrap_or(tiny_skia::Color::TRANSPARENT);
        match damage {
            None => pixmap.fill(color),
            Some(regions) => {
                let pixel = color.premultiply().to_color_u8();
                for region in regions {
                    fill_region(&mut pixmap, *region, pixel);
                }
            }
        }
    }

    fn canvas(&mut self, damage: Option<&[Rect]>) -> Option<Canvas<'_>> {
        let geometry_core::Transform { a, b, c, d, e, f } = self.draw_state.cumulative_matrix;
        let clip = self.draw_state.current_clip();
        // The innermost clip's rect comes from `draw_state`, already intersected with every clip around it; its radius is its own.
        let shape = clip
            .zip(self.clip_shapes.last().map(|innermost| innermost.radius))
            .map(|(rect, radius)| ClipShape { rect, radius });
        let open_clips = self.clip_shapes.len();
        let (pixmap, mask, origin) = match self.layer_stack.last_mut() {
            Some(Layer {
                pixmap,
                origin,
                clip_depth,
                mask,
                ..
            }) => {
                let mask = match shape {
                    Some(shape) if open_clips > *clip_depth => {
                        if mask.is_none() {
                            *mask = take_mask(&mut self.mask_pool, pixmap.width(), pixmap.height());
                        }
                        // The clips the layer was pushed under mask its composite instead, so they are the parent canvas's to apply.
                        let ancestors = &self.clip_shapes[*clip_depth..open_clips - 1];
                        mask.as_mut()
                            .map(|mask| mask.show(shape, ancestors, *origin, None))
                    }
                    _ => None,
                };
                (pixmap.as_mut(), mask, *origin)
            }
            None => {
                let surface = ClipShape {
                    rect: Rect::new(0.0, 0.0, self.width as f32, self.height as f32),
                    radius: BorderRadius::default(),
                };
                let target = match shape {
                    Some(_) => &mut self.clip_mask,
                    None => &mut self.damage_mask,
                };
                if target.is_none() {
                    *target = ClipMask::new(self.width, self.height);
                }
                let ancestors = &self.clip_shapes[..open_clips.saturating_sub(1)];
                let mask = target
                    .as_mut()
                    .map(|mask| mask.show(shape.unwrap_or(surface), ancestors, (0, 0), damage));
                (self.target.pixmap_mut()?, mask, (0, 0))
            }
        };
        let (ox, oy) = (origin.0 as f32, origin.1 as f32);
        Some(Canvas {
            pixmap,
            mask,
            origin,
            transform: tiny_skia::Transform::from_row(a, b, c, d, e - ox, f - oy),
            clip: clip.map(|clip| Rect::new(clip.x - ox, clip.y - oy, clip.width, clip.height)),
            blur_scratch: &mut self.blur_scratch,
        })
    }

    fn take_pixmap(&mut self, width: u32, height: u32) -> Option<Pixmap> {
        let mut pixmap = match self
            .pixmap_pool
            .iter()
            .position(|p| p.width() == width && p.height() == height)
        {
            Some(at) => self.pixmap_pool.swap_remove(at),
            None => Pixmap::new(width, height)?,
        };
        pixmap.fill(tiny_skia::Color::TRANSPARENT);
        Some(pixmap)
    }

    fn open_layer(&mut self, bounds: LayerBounds, opacity: f32, blend: BlendMode) -> Option<Layer> {
        let (x, y, width, height) = bounds.layer;
        let mut pixmap = self.take_pixmap(width, height)?;
        if let Some(((bx, by, bw, bh), radius)) = bounds.backdrop {
            let mut blurred = self.take_pixmap(bw, bh)?;
            let top;
            let (parent, (parent_x, parent_y)): (PixmapRef<'_>, _) = match self.layer_stack.last() {
                Some(parent) => (parent.pixmap.as_ref(), parent.origin),
                None => {
                    top = self.target.pixmap_mut()?;
                    (top.as_ref(), (0, 0))
                }
            };
            let copy = tiny_skia::PixmapPaint {
                opacity: 1.0,
                blend_mode: tiny_skia::BlendMode::Source,
                quality: tiny_skia::FilterQuality::Nearest,
            };
            blurred.draw_pixmap(
                parent_x - bx,
                parent_y - by,
                parent,
                &copy,
                tiny_skia::Transform::identity(),
                None,
            );
            // A radius, as `Shadow::blur_radius` is and as the margin the dirty tracker reserves around this layer already assumes, both of them measured through this same conversion. Handed straight over as the deviation, one number meant two different blurs.
            crate::primitives::gaussian_blur(
                blurred.data_mut(),
                bw,
                bh,
                renderer_core::blur_sigma(radius),
                &mut self.blur_scratch,
            );
            pixmap.draw_pixmap(
                bx - x,
                by - y,
                blurred.as_ref(),
                &copy,
                tiny_skia::Transform::identity(),
                None,
            );
            self.pixmap_pool.push(blurred);
        }
        Some(Layer {
            pixmap,
            opacity,
            blend: skia_blend(blend),
            origin: (x, y),
            clip_depth: self.clip_shapes.len(),
            mask: None,
            role: LayerMask::None,
            source: None,
        })
    }

    /// Keeps only as much of `layer` as `source`, placed at `origin`, covers: multiplied by its alpha where the two overlap, cleared where it drew nothing.
    fn show_through(&mut self, layer: &mut Layer, source: &Pixmap, origin: (i32, i32)) {
        let (width, height) = (layer.pixmap.width(), layer.pixmap.height());
        let Some(mut placed) = self
            .pixmap_pool
            .pop()
            .filter(|p| p.width() == width && p.height() == height)
            .or_else(|| Pixmap::new(width, height))
        else {
            return;
        };
        placed.fill(tiny_skia::Color::TRANSPARENT);
        placed.draw_pixmap(
            origin.0 - layer.origin.0,
            origin.1 - layer.origin.1,
            source.as_ref(),
            &tiny_skia::PixmapPaint {
                opacity: 1.0,
                blend_mode: tiny_skia::BlendMode::Source,
                quality: tiny_skia::FilterQuality::Nearest,
            },
            tiny_skia::Transform::identity(),
            None,
        );
        let coverage = tiny_skia::Mask::from_pixmap(placed.as_ref(), tiny_skia::MaskType::Alpha);
        layer.pixmap.apply_mask(&coverage);
        self.pixmap_pool.push(placed);
    }

    fn run_commands(
        &mut self,
        commands: &[DrawCommand],
        damage: Option<&[Rect]>,
        layer_boxes: &[Option<LayerBounds>],
    ) {
        let mut skipped_layers: usize = 0;
        let synchronous_shadows = self.config.synchronous_shadows;

        for (index, cmd) in commands.iter().enumerate() {
            #[cfg(test)]
            self.fail_after_commands();
            if skipped_layers > 0 {
                match cmd {
                    DrawCommand::PushLayer { .. } => skipped_layers += 1,
                    DrawCommand::PopLayer => skipped_layers -= 1,
                    _ => {}
                }
                continue;
            }

            if let DrawCommand::Rect { rect, style } = cmd
                && (rect.width <= 0.0
                    || rect.height <= 0.0
                    || (style.fill.is_none() && style.painted_border().is_none()))
            {
                continue;
            }

            let painted = renderer_core::culling::command_visual_rect(
                cmd,
                self.draw_state.cumulative_matrix,
                &self.font_metrics,
            );
            if let Some(painted) = painted {
                // A layer's pixmap starts empty, so everything in it is drawn whenever any of it is.
                let repainted = !self.layer_stack.is_empty() || repaints(damage, painted);
                if !repainted || cull_bounds(painted, self.draw_state.current_clip()) {
                    continue;
                }
            }
            // Only the commands that paint nothing have no footprint, and none of those casts a shadow to remember one for.
            let painted = painted.unwrap_or_default();

            match cmd {
                DrawCommand::Rect { rect, style } => {
                    let Some(mut canvas) = self.canvas(damage) else {
                        break;
                    };
                    crate::caches::with_caches(|c| {
                        crate::primitives::rect::draw_rect(
                            &mut canvas.pixmap,
                            *rect,
                            painted,
                            style,
                            canvas.transform,
                            canvas.mask,
                            &mut c.shadow_cache,
                            &mut c.pending_shadows,
                            &mut c.recent_shadow,
                            synchronous_shadows,
                            canvas.blur_scratch,
                        );
                    });
                }
                DrawCommand::Text {
                    text,
                    spans,
                    rect,
                    style,
                } => {
                    let Some(mut canvas) = self.canvas(damage) else {
                        break;
                    };
                    crate::caches::with_caches(|c| {
                        crate::primitives::text::draw_text(
                            &mut canvas.pixmap,
                            &mut c.text_shaper,
                            text,
                            spans.as_deref(),
                            *rect,
                            painted,
                            style,
                            canvas.transform,
                            canvas.mask,
                            canvas.clip,
                            canvas.blur_scratch,
                            &mut c.text_shadow_cache,
                            &mut c.pending_text_shadows,
                            &mut c.recent_text_shadow,
                            synchronous_shadows,
                        );
                    });
                }
                DrawCommand::Image {
                    data,
                    rect,
                    raster,
                    fill,
                } => {
                    let Some(mut canvas) = self.canvas(damage) else {
                        break;
                    };
                    crate::primitives::image::draw_image(
                        &mut canvas.pixmap,
                        data,
                        *rect,
                        *raster,
                        *fill,
                        canvas.transform,
                        canvas.mask,
                    );
                }
                DrawCommand::Line { p1, p2, style } => {
                    let Some(mut canvas) = self.canvas(damage) else {
                        break;
                    };
                    crate::primitives::line::draw_line(
                        &mut canvas.pixmap,
                        *p1,
                        *p2,
                        **style,
                        canvas.transform,
                        canvas.mask,
                        canvas.clip,
                    );
                }
                DrawCommand::Path { data, style } => {
                    let Some(mut canvas) = self.canvas(damage) else {
                        break;
                    };
                    crate::caches::with_caches(|c| {
                        crate::primitives::path::draw_path(
                            &mut canvas.pixmap,
                            data,
                            painted,
                            style,
                            canvas.transform,
                            canvas.mask,
                            canvas.clip,
                            canvas.blur_scratch,
                            &mut c.path_shadow_cache,
                            &mut c.pending_path_shadows,
                            &mut c.recent_path_shadow,
                            synchronous_shadows,
                        );
                    });
                }
                DrawCommand::PushClip { rect, radius } => {
                    let rect = renderer_core::transform_clip_rect(
                        self.draw_state.cumulative_matrix,
                        *rect,
                    );
                    self.draw_state.push_clip(rect);
                    // Its own rect rather than the one its parents cut it down to: that is where its corners are, and corners moved inwards would cut what the clip covers.
                    self.clip_shapes.push(ClipShape {
                        rect,
                        radius: *radius,
                    });
                }
                DrawCommand::PopClip => {
                    self.draw_state.pop_clip();
                    self.clip_shapes.pop();
                }
                DrawCommand::PushMatrix { transform } => self.draw_state.push_matrix(*transform),
                DrawCommand::PopMatrix => self.draw_state.pop_matrix(),
                DrawCommand::PushLayer {
                    opacity,
                    blend,
                    mask,
                    ..
                } => {
                    let source = match mask {
                        LayerMask::Apply => self.pending_mask.take(),
                        _ => None,
                    };
                    if matches!(source, Some(MaskSource::Empty)) {
                        skipped_layers = 1;
                        continue;
                    }
                    let opened = layer_boxes[index]
                        .filter(|bounds| {
                            let (x, y, width, height) = bounds.layer;
                            !self.layer_stack.is_empty()
                                || repaints(
                                    damage,
                                    Rect::new(x as f32, y as f32, width as f32, height as f32),
                                )
                        })
                        .and_then(|bounds| self.open_layer(bounds, *opacity, *blend));
                    match opened {
                        Some(mut layer) => {
                            layer.role = *mask;
                            layer.source = match source {
                                Some(MaskSource::Drawn(pixmap, origin)) => Some((pixmap, origin)),
                                _ => None,
                            };
                            self.layer_stack.push(layer);
                        }
                        None => {
                            if *mask == LayerMask::Source {
                                self.pending_mask = Some(MaskSource::Empty);
                            }
                            if let Some(MaskSource::Drawn(pixmap, _)) = source {
                                self.pixmap_pool.push(pixmap);
                            }
                            skipped_layers = 1;
                        }
                    }
                }
                DrawCommand::PopLayer => {
                    let Some(mut layer) = self.layer_stack.pop() else {
                        continue;
                    };
                    if layer.role == LayerMask::Source {
                        self.mask_pool.extend(layer.mask);
                        self.pending_mask = Some(MaskSource::Drawn(layer.pixmap, layer.origin));
                        continue;
                    }
                    if let Some((source, origin)) = layer.source.take() {
                        self.show_through(&mut layer, &source, origin);
                        self.pixmap_pool.push(source);
                    }
                    if let Some(mut canvas) = self.canvas(damage) {
                        canvas.pixmap.draw_pixmap(
                            layer.origin.0 - canvas.origin.0,
                            layer.origin.1 - canvas.origin.1,
                            layer.pixmap.as_ref(),
                            &tiny_skia::PixmapPaint {
                                opacity: layer.opacity,
                                blend_mode: layer.blend,
                                quality: tiny_skia::FilterQuality::Nearest,
                            },
                            tiny_skia::Transform::identity(),
                            canvas.mask,
                        );
                    }
                    self.pixmap_pool.push(layer.pixmap);
                    self.mask_pool.extend(layer.mask);
                }
                // Structure, for a backend whose output is a document. Every command inside carries the position it was laid out at, so skipping the markers draws the same frame.
                DrawCommand::PushElement { .. }
                | DrawCommand::PopElement
                | DrawCommand::PushSurface { .. }
                | DrawCommand::PopSurface => {}
            }
        }
    }
}

impl<D, W> RenderBackend for SoftwareRenderer<D, W>
where
    D: HasDisplayHandle,
    W: HasWindowHandle,
{
    fn owe_present(&mut self) {
        self.present_owed = true;
    }

    // Built up front on the thread that will draw, so the first frame does not pay for loading fonts mid-frame.
    fn bind_to_render_thread(&mut self) {
        self.ensure_caches();
    }

    // Matches the horizon its own entries are bound by, so a sweep any earlier would evict nothing.
    fn idle_sweep_after(&self) -> Option<std::time::Duration> {
        Some(renderer_cache::limits::CPU_IDLE)
    }

    fn sweep_idle_caches(&mut self) {
        crate::caches::sweep_idle();
    }

    fn idle_release_after(&self) -> Option<std::time::Duration> {
        Some(IDLE_RELEASE)
    }

    fn release_idle_buffers(&mut self) -> Option<std::time::Duration> {
        SoftwareRenderer::release_idle_buffers(self)
    }

    fn forget_frames(&mut self) {
        self.forget_previous_frame();
        self.expanded_commands_cache = None;
        self.layer_bounds_cache = None;
    }

    fn begin_frame(
        &mut self,
        width: u32,
        height: u32,
        _scale_factor: f32,
        _generation: u64,
    ) -> Result<(), RendererError> {
        // Draw commands arrive pre-scaled, so the software backend tracks neither.
        self.ensure_caches();

        if width != self.width || height != self.height {
            // Headless has no surface to resize, and the Wayland alpha presenter sizes its buffers as it fills them. Resized first so a failure leaves the old size in force and the next frame retries.
            if let (Some(w), Some(h), Some(surface)) = (
                NonZeroU32::new(width),
                NonZeroU32::new(height),
                self.surface.as_mut(),
            ) {
                surface
                    .resize(w, h)
                    .map_err(|e| RendererError::Resize(e.to_string()))?;
            }
            self.width = width;
            self.height = height;
            self.target.pixmap = if self.target.draws_in_place() {
                None
            } else {
                Pixmap::new(width, height)
            };
            self.clip_mask = None;
            self.damage_mask = None;
            self.pixmap_pool.clear();
            self.mask_pool.clear();
            self.prev_commands.clear();
            self.prev_commands_hash = 0;
            self.prev_clear_color = None;
            self.expanded_commands_cache = None;
            self.layer_bounds_cache = None;
            // The logged regions were measured at the old size, so the next present refreshes and declares everything.
            self.present_log.reset();
        }
        crate::caches::publish_stats();
        Ok(())
    }

    fn read_rgba(&self) -> Option<Vec<u8>> {
        self.target.rgba().map(<[u8]>::to_vec)
    }

    fn render_frame(
        &mut self,
        commands: &[DrawCommand],
        clear_color: Option<Color>,
    ) -> Result<(), RendererError> {
        let _frame_span = perf::span(Phase::Frame);
        #[cfg(target_os = "linux")]
        {
            self.idle_retries = 0;
        }
        let frame = FrameInFlight(self);
        let frame_op = frame.0.render(commands, clear_color);
        frame.0.present_pixmap(frame_op)
    }
}

// The render thread catches a frame that unwinds and carries on, so what the frame left half drawn is abandoned on the way out.
struct FrameInFlight<'a, D: HasDisplayHandle, W: HasWindowHandle>(&'a mut SoftwareRenderer<D, W>);

impl<D: HasDisplayHandle, W: HasWindowHandle> Drop for FrameInFlight<'_, D, W> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.abandon_frame();
        }
    }
}
