//! One frame: acquiring the surface, planning damage, splitting the command list into passes, and executing them.

use super::*;

use super::pool::{bucket_size, return_pooled_texture, take_layer_textures, take_pooled_texture};
use super::shadow::{ShadowCacheKind, ShadowKind};
use super::steps::{Boundary, LayerAccum, MaskSource, merge_batches};
use crate::composite::{MaskParams, RoundedArea};
use renderer_core::{BackdropBlur, LayerMask};

// Built from the steps every frame; boxing `Boundary` would put a heap allocation on every layer boundary in the hot path.
#[allow(clippy::large_enum_variant)]
pub(super) enum Segment {
    Draw { start: usize, end: usize },
    Boundary(Boundary),
}

struct Composite<'a> {
    bind_group: &'a wgpu::BindGroup,
    /// The mask source this layer is shown through, bound at group 2.
    mask: Option<&'a wgpu::BindGroup>,
    /// The rounded clip in force where the layer lands, in the attachment it composites into.
    clip: &'a wgpu::BindGroup,
    scissor: Option<Rect>,
    blend: BlendMode,
    label: &'static str,
}

// A layer currently being rendered into: its two textures and views, the viewport bind group its draws bind, where in the window its textures lie, at the bucket size they were allocated at, and the rounded clip in force in it.
struct LayerTarget {
    msaa_texture: wgpu::Texture,
    msaa_view: wgpu::TextureView,
    resolve_texture: wgpu::Texture,
    resolve_view: wgpu::TextureView,
    viewport_bind_group: wgpu::BindGroup,
    attachment: Attachment,
    clip: wgpu::BindGroup,
}

/// Where an offscreen texture lies in the window, in logical pixels, and its size in both logical and physical pixels.
struct TexturePlacement {
    offset_x: f32,
    offset_y: f32,
    texture_width: u32,
    texture_height: u32,
    texture_width_logical: u32,
    texture_height_logical: u32,
}

enum Acquired {
    Texture(wgpu::SurfaceTexture),
    // Nothing to render into, and nothing wrong: the surface was lost, timed out or is occluded. Any reconfigure has already happened, so the caller just drops the frame.
    SkipFrame,
}

// One entry of the clip stack, shaped as what its `PopClip` has to undo.
enum ClipEntry {
    // A plain scissor rect: only the draw-state clip stack unwinds.
    Scissor,
    // A rounded clip masked in-shader by the clip uniform, carrying the scissor it displaced.
    Shader {
        outer_scissor: Option<Rect>,
    },
    // A rounded clip nested inside another: drawn into a mini-layer, composited by this bind group.
    Layer {
        composite: wgpu::BindGroup,
        outer_scissor: Option<Rect>,
    },
}

// Created together and read together. As three `Option` fields, every later phase re-stated the invariant with its own `.expect`.
pub(super) struct FrameTargets {
    surface_view: wgpu::TextureView,
    msaa_view: wgpu::TextureView,
    retained_view: wgpu::TextureView,
}

// Owned values only, never borrows of `self`, so it survives across the `&mut self` phase calls.
pub(super) struct FrameContext {
    direct_to_surface: bool,
    prime: Prime,
    dirty_scissor: Option<Rect>,
    load_op: wgpu::LoadOp<wgpu::Color>,
    clear_color: Option<Color>,
    output: Option<wgpu::SurfaceTexture>,
    targets: Option<FrameTargets>,
    frame_scratch_textures: Vec<(
        u32,
        u32,
        wgpu::TextureFormat,
        wgpu::Texture,
        wgpu::TextureView,
    )>,
}

/// A text style as it should be laid out under a matrix that scales.
///
/// The size and the shadow, which are lengths; not the line height, which is a factor of the size and follows it on its own. Untouched at scale one, so nothing that is not inside a scaled subtree pays anything for this. A paragraph's spans at the same matrix scale as its style, so a span with a size of its own is not left at the unscaled one inside a zoomed subtree.
fn spans_at_scale(
    spans: &Option<std::sync::Arc<[renderer_core::Span]>>,
    scale: f32,
) -> Option<std::sync::Arc<[renderer_core::Span]>> {
    let spans = spans.as_ref()?;
    if (scale - 1.0).abs() < f32::EPSILON {
        return Some(spans.clone());
    }
    Some(
        spans
            .iter()
            .cloned()
            .map(|s| renderer_core::Scale::scale(s, scale))
            .collect(),
    )
}

fn unpainted_spans(
    spans: &Option<std::sync::Arc<[renderer_core::Span]>>,
) -> Option<std::sync::Arc<[renderer_core::Span]>> {
    let spans = spans.as_ref()?;
    Some(
        spans
            .iter()
            .cloned()
            .map(|mut s| {
                s.over.color = None;
                s
            })
            .collect(),
    )
}

fn at_scale(style: renderer_core::TextStyle, scale: f32) -> renderer_core::TextStyle {
    if (scale - 1.0).abs() < f32::EPSILON {
        return style;
    }
    renderer_core::TextStyle {
        font_size: style.font_size * scale,
        text_shadow: match style.text_shadow {
            renderer_core::TextShadow::None => renderer_core::TextShadow::None,
            renderer_core::TextShadow::Cast(shadow) => {
                renderer_core::TextShadow::Cast(renderer_core::Shadow {
                    offset_x: shadow.offset_x * scale,
                    offset_y: shadow.offset_y * scale,
                    blur_radius: shadow.blur_radius * scale,
                    spread: shadow.spread * scale,
                    ..shadow
                })
            }
        },
        decoration: renderer_core::Scale::scale(style.decoration, scale),
        ..style
    }
}
// A clear to the application background, or a Load when it asked for none.
fn frame_load_op(clear_color: Option<Color>) -> wgpu::LoadOp<wgpu::Color> {
    match clear_color {
        Some(c) => {
            let c = c.to_array();
            wgpu::LoadOp::Clear(wgpu::Color {
                r: c[0] as f64,
                g: c[1] as f64,
                b: c[2] as f64,
                a: c[3] as f64,
            })
        }
        None => wgpu::LoadOp::Load,
    }
}

fn texel_copy(texture: &wgpu::Texture, origin: wgpu::Origin3d) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin,
        aspect: wgpu::TextureAspect::All,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Prime {
    None,
    InPlace,
    /// In place everywhere but inside the scrolled clip, whose pixels move by its delta.
    ///
    /// The multisample target draws both halves from the retained previous frame; the single-sample one is already that frame and only moves the clip's pixels, by texture copy.
    Scrolled {
        clip: Rect,
        delta: (f32, f32),
    },
}

#[derive(Clone, Copy)]
struct Reuse {
    /// Whether the previous frame has to be drawn into this frame's target before anything Loads it — true of the multisample target, which keeps the previous frame in a separate retained texture, and false of the single-sample one, which renders into the texture already holding it.
    prime: bool,
    /// Whether a scrolled region's pixels can be moved rather than repainted.
    scroll: bool,
    damage_with_clear: bool,
    damage_transparent: bool,
}

/// This frame and the target it lands on, as plain values, so [`Reuse::decide`] is a pure function of them rather than of a live renderer.
#[derive(Clone, Copy)]
struct Conditions {
    /// Sample count of the target this frame renders into.
    msaa_samples: u32,
    /// Whether the retained texture holds the previous frame, which is only ever resolved out to it on the multisample path.
    holds_retained: bool,
    clear_color: Option<Color>,
    /// Whether this frame clears to the color the previous one was drawn under. A new one lies beneath every pixel that frame left, so none of them can be kept.
    clear_kept: bool,
    frame_has_backdrop_blur: bool,
    /// [`DebugSettings::damage_tracking`](renderer_core::DebugSettings::damage_tracking).
    damage_enabled: bool,
    /// [`DebugSettings::scroll_blit`](renderer_core::DebugSettings::scroll_blit).
    scroll_enabled: bool,
}

impl Conditions {
    /// Whether this frame's clear color can be repainted as a rect inside the dirty scissor.
    ///
    /// The injected background rect draws through the premultiplied-alpha pipeline, so a translucent color would blend over the primed previous frame and accumulate error every frame it survived.
    fn clear_is_opaque(&self) -> bool {
        self.clear_color.is_some_and(|c| c.a >= 1.0)
    }

    /// Whether a layer in this frame samples what is behind it, which no partial repaint can serve: it would read the primed previous frame outside the dirty rect and pull in stale content.
    fn no_layer_samples_the_backdrop(&self) -> bool {
        !self.frame_has_backdrop_blur
    }

    /// Whether some target still holds the previous frame for priming to read back.
    ///
    /// True on the single-sample path, whose `msaa_texture` stores and is never written by an idle frame. On the multisample path the frame resolves out to the retained texture and the multisample target keeps no dependable copy, so that retained texture has to exist.
    fn holds_previous_frame(&self) -> bool {
        (self.msaa_samples > 1 && self.holds_retained) || self.msaa_samples == 1
    }

    /// Whether a frame that clears may be damage-tracked: its clear color is repainted over the preserved previous frame inside the dirty scissor, so it has to be opaque.
    fn allows_damage_with_clear(&self) -> bool {
        self.damage_enabled
            && self.clear_is_opaque()
            && self.no_layer_samples_the_backdrop()
            && self.holds_previous_frame()
    }

    /// Whether a transparent frame may be damage-tracked.
    ///
    /// A transparent frame Loads rather than Clears, assuming the target still holds the previous frame. That holds on the single-sample path and not on the multisample one, where repainting only the dirty rect blinked out everything unchanged this frame. Priming it would need an erase-to-transparent inside the dirty rect, since primed pixels are not overwritten by a background fill, so this refuses instead.
    fn allows_damage_transparent(&self) -> bool {
        self.clear_color.is_none() && self.msaa_samples == 1
    }
}

impl Reuse {
    fn decide(conditions: Conditions) -> Self {
        Self {
            // The prime quad only serves the multisample target; the single-sample path Loads its persistent `msaa_texture`, which already holds the previous frame where it stands.
            prime: conditions.msaa_samples > 1,
            // Deliberately not also gated on the sample count: a transparent frame is always single-sample, so coupling the two would stop it scrolling at all. The single-sample path moves its pixels by texture copy instead — see `scroll_target_in_place`.
            scroll: conditions.scroll_enabled,
            damage_with_clear: conditions.clear_kept && conditions.allows_damage_with_clear(),
            damage_transparent: conditions.clear_kept && conditions.allows_damage_transparent(),
        }
    }
}

/// Decided once by [`HardwareRenderer::analyze_frame`] before anything is drawn.
#[derive(Debug, PartialEq)]
struct FramePlan {
    prime: Prime,
    /// The one rect this frame is confined to, or `None` for a full repaint.
    dirty_scissor: Option<Rect>,
    /// Whether the frame is damage-tracked: the previous frame preserved outside [`Self::dirty_scissor`], the clear color repainted only inside it.
    damage: bool,
}

impl FramePlan {
    const FULL: Self = Self {
        prime: Prime::None,
        dirty_scissor: None,
        damage: false,
    };
}

impl<W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static> RenderBackend
    for HardwareRenderer<W>
{
    // Scaling is folded into the shader transform, so this path wants logical-pixel commands and must not be handed the CPU-scaled ones the software rasterizer needs.
    fn applies_scale_factor(&self) -> bool {
        true
    }

    fn forget_frames(&mut self) {
        self.prev_commands.clear();
        self.prev_generation = u64::MAX;
        self.clear_pending();
    }

    fn begin_frame(
        &mut self,
        width: u32,
        height: u32,
        scale_factor: f32,
        generation: u64,
    ) -> Result<(), RendererError> {
        // Shared with other render threads, exclusive against surface lifecycle: swapchain recreation must not overlap another window's surface teardown.
        let _gpu = renderer_core::gpu_sync::render_guard();
        self.scale_factor = scale_factor;
        self.incoming_generation = generation;
        if width != self.width || height != self.height || self.config.is_none() {
            // Pooled layer textures are sized to the previous surface and unusable at the new size.
            self.layer_texture_pool.clear();
            // Backdrop-blur scratch textures are sized to the old surface.
            self.texture_pool.clear();
            // Cached layer textures are sized to the old surface, and their hashes encode the old dimensions.
            self.layer_resolved_cache.clear();
            self.layer_resolved_cache_order.clear();
            self.width = width;
            self.height = height;
            if width > 0 && height > 0 {
                tracing::debug!(
                    "hw begin_frame: reconfigure {}x{} scale={}",
                    width,
                    height,
                    scale_factor
                );
                self.reconfigure(width, height);
            } else {
                tracing::warn!(
                    "hw begin_frame: zero size {}x{}, skipping reconfigure",
                    width,
                    height
                );
            }
        }
        self.layer_cache_pixel_budget = 4 * self.width as u64 * self.height as u64;
        self.clear_pending();
        self.publish_cache_stats();
        // The previous frame was already submitted and presented, so its uniform buffers are no longer referenced by in-flight GPU work.
        self.composite_pipeline.recycle_params_buffers();
        self.retained_blit_pipeline.recycle_params_buffers();
        self.viewport_pool.rewind();
        self.clip_pool.rewind();
        Ok(())
    }

    fn render_frame(
        &mut self,
        commands: &[DrawCommand],
        clear_color: Option<Color>,
    ) -> Result<(), RendererError> {
        // Shared with other render threads, exclusive against surface lifecycle: an acquire or present overlapping another window's surface teardown corrupts the shared driver and segfaults inside `vkAcquireNextImageKHR`.
        let _gpu = renderer_core::gpu_sync::render_guard();
        tracing::debug!(
            "hw render_frame: {} commands, clear={}",
            commands.len(),
            clear_color.is_some()
        );
        let _frame_span = renderer_core::perf::span(renderer_core::perf::Phase::Frame);
        // Direct-to-swapchain: when the frame clears and nothing samples the top-level target, render straight into the swapchain and drop the offscreen plus its full-screen copy. MSAA needs the offscreen to resolve, and a backdrop-blur layer needs a sampleable parent, so both fall back.
        let frame_has_backdrop_blur = commands.iter().any(|c| {
            matches!(
                c,
                DrawCommand::PushLayer {
                    backdrop_blur: Some(_),
                    ..
                }
            )
        });
        // A layer blending in shader copies the target it composites into, and a swapchain image is not a texture it can copy.
        let frame_copies_target = commands.iter().any(|c| {
            matches!(c, DrawCommand::PushLayer { blend, .. } if crate::composite::blend_shader_mode(*blend).is_some())
        });
        // The single-sample damage path Loads the persistent `msaa_texture`, which requires rendering through the offscreen rather than into the rotating swapchain. An app-owned target is never drawn into directly: the frame must arrive through a blend, or a direct draw would replace what the application put in the texture.
        let direct_to_surface = self.msaa_samples == 1
            && clear_color.is_some()
            && !frame_has_backdrop_blur
            && !frame_copies_target
            && !self.debug.damage_tracking
            && !self.app_owned_target;

        if self.try_idle_blit(direct_to_surface, clear_color)? {
            return Ok(());
        }

        self.draw_state.reset();

        let interpret_start = renderer_core::perf::now_if_enabled();
        let plan = self.analyze_frame(commands, clear_color, frame_has_backdrop_blur);

        renderer_core::perf::note_damage(plan.damage);
        // Repaint the app background inside the dirty scissor, so ghosts of moved or removed content left by the preserved previous frame are erased.
        let damage_bg = match (plan.damage, plan.dirty_scissor, clear_color) {
            (true, Some(ds), Some(c)) => Some((ds, c)),
            _ => None,
        };
        self.interpret_commands(commands, plan.dirty_scissor, damage_bg);
        renderer_core::perf::record_since(renderer_core::perf::Phase::Interpret, interpret_start);

        let gpu_start = renderer_core::perf::now_if_enabled();
        let mut ctx = FrameContext {
            direct_to_surface,
            prime: plan.prime,
            dirty_scissor: plan.dirty_scissor,
            load_op: frame_load_op(clear_color),
            clear_color,
            output: None,
            targets: None,
            frame_scratch_textures: Vec::new(),
        };

        if self.acquire_surface_and_upload(&mut ctx)? {
            return Ok(());
        }

        // `msaa_texture` already holds the previous frame, so Load it and preserve everything outside the dirty scissor; the injected background rect repaints the clear color only inside it.
        if plan.damage && self.msaa_samples == 1 {
            ctx.load_op = wgpu::LoadOp::Load;
        }

        // One encoder for the shadow pre-passes and the main pass: wgpu inserts the barriers between render passes, so a separate pre-encoder and extra submit are unnecessary.
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("telar-encoder"),
            });

        self.resolve_shadows(&mut encoder);

        let (steps, segments) = self.build_segments(&mut ctx)?;

        self.execute_segments(&mut encoder, &mut ctx, &steps, segments)?;

        let result = self.present(encoder, ctx, commands);
        renderer_core::perf::record_since(renderer_core::perf::Phase::Gpu, gpu_start);
        result
    }
}

impl<W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static> HardwareRenderer<W> {
    fn try_idle_blit(
        &mut self,
        direct_to_surface: bool,
        clear_color: Option<Color>,
    ) -> Result<bool, RendererError> {
        // Blit the retained texture when the content generation, clear color and viewport are unchanged. Disabled under direct-to-surface, where nothing retains the last frame, and headless, where `read_rgba` needs each call to leave a freshly composited frame in `offscreen_output`.
        if !direct_to_surface
            && self.surface.is_some()
            && self.incoming_generation == self.prev_generation
            && clear_color == self.prev_clear_color
            && self.retained_view.is_some()
            && !self.viewport_dirty
            && self.config.is_some()
            && self.width > 0
            && self.height > 0
        {
            let output = match self.acquire_surface_texture("hw idle-blit")? {
                Acquired::Texture(t) => t,
                Acquired::SkipFrame => return Ok(true),
            };
            let surface_view = output
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            {
                // On the single-sample path `msaa_texture` still holds the last active frame, since its render pass stores and idle frames never write it. On MSAA it is multisampled and unsamplable, so use the resolved texture.
                let idle_source_view = match (self.msaa_samples, self.msaa_texture.as_ref()) {
                    (1, Some(t)) => t.create_view(&wgpu::TextureViewDescriptor::default()),
                    _ => self.retained_view.clone().unwrap(), // safe: outer if checks is_some()
                };
                let retained_bg = self.retained_blit_pipeline.create_bind_group(
                    &self.device,
                    &self.queue,
                    &idle_source_view,
                    CompositeParams::blit([
                        0.0,
                        0.0,
                        self.width as f32 / self.scale_factor,
                        self.height as f32 / self.scale_factor,
                    ]),
                );
                let mut encoder =
                    self.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("telar-idle-blit"),
                        });
                {
                    let mut blit = crate::pass::color_pass(
                        &mut encoder,
                        "telar-idle-blit-pass",
                        &surface_view,
                        None,
                        crate::pass::clear_store(),
                    );
                    blit.set_pipeline(&self.retained_blit_pipeline.pipeline);
                    bind_place(&mut blit, &self.viewport_bind_group, &self.unclipped);
                    blit.set_bind_group(1, &retained_bg, &[]);
                    blit.draw(0..6, 0..1);
                }
                self.queue.submit(std::iter::once(encoder.finish()));
            }
            tracing::debug!("hw idle-blit: presenting");
            {
                let _swapchain = super::swapchain_lock();
                self.queue.present(output);
            }
            self.clear_pending();
            return Ok(true);
        }
        Ok(false)
    }

    /// What this frame may reuse of the one before it.
    fn analyze_frame(
        &mut self,
        commands: &[DrawCommand],
        clear_color: Option<Color>,
        frame_has_backdrop_blur: bool,
    ) -> FramePlan {
        let reuse = Reuse::decide(Conditions {
            msaa_samples: self.msaa_samples,
            holds_retained: self.retained_view.is_some(),
            clear_color,
            clear_kept: clear_color == self.prev_clear_color,
            frame_has_backdrop_blur,
            damage_enabled: self.debug.damage_tracking,
            scroll_enabled: self.debug.scroll_blit,
        });
        if self.prev_commands.is_empty() || !(reuse.damage_with_clear || reuse.damage_transparent) {
            return FramePlan::FULL;
        }
        let font_metrics = &self.font_metrics;
        let change = self
            .frame_diff
            .compare(commands, &self.prev_commands, |cmd, matrix| {
                renderer_core::culling::command_visual_rect(cmd, matrix, font_metrics)
            });
        plan_frame(
            &change,
            reuse,
            self.scale_factor,
            (
                self.width as f32 / self.scale_factor,
                self.height as f32 / self.scale_factor,
            ),
        )
    }

    /// This frame's swapchain texture, or [`Acquired::SkipFrame`] when the surface has none to give.
    ///
    /// Lost/Outdated reconfigures and drops the frame; Timeout and Occluded just drop it. `what` names the caller in the logs, which is the only thing that ever differed between the two copies of this.
    fn acquire_surface_texture(&mut self, what: &str) -> Result<Acquired, RendererError> {
        let acquired = {
            let _swapchain = super::swapchain_lock();
            self.surface.as_ref().unwrap().get_current_texture()
        };
        match acquired {
            wgpu::CurrentSurfaceTexture::Success(t) => Ok(Acquired::Texture(t)),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                tracing::debug!("{what}: suboptimal surface, rendering anyway");
                Ok(Acquired::Texture(t))
            }
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                tracing::warn!(
                    "{what}: surface Lost/Outdated, reconfiguring {}x{}",
                    self.width,
                    self.height
                );
                if let Some(config) = &self.config.clone() {
                    let _swapchain = super::swapchain_rebuild_lock();
                    self.surface
                        .as_ref()
                        .unwrap()
                        .configure(&self.device, config);
                }
                self.clear_pending();
                Ok(Acquired::SkipFrame)
            }
            wgpu::CurrentSurfaceTexture::Timeout => {
                tracing::warn!("{what}: surface Timeout, skipping frame");
                self.clear_pending();
                Ok(Acquired::SkipFrame)
            }
            wgpu::CurrentSurfaceTexture::Occluded => {
                tracing::warn!("{what}: surface Occluded, skipping frame");
                self.clear_pending();
                Ok(Acquired::SkipFrame)
            }
            other => {
                self.clear_pending();
                Err(RendererError::Present(format!("surface error: {other:?}")))
            }
        }
    }

    /// The surface in logical pixels, at the window's corner.
    fn logical_surface(&self) -> Rect {
        Rect::new(
            0.0,
            0.0,
            self.width as f32 / self.scale_factor,
            self.height as f32 / self.scale_factor,
        )
    }

    /// The texture an offscreen pass over `area` draws into: the part of `area` on the surface, out to whole logical pixels, or `None` when none of it is. Cut to the surface in both its logical and its physical size, since a texture smaller than the area it stands for is stretched over that area when composited.
    fn texture_over(&self, area: Rect) -> Option<TexturePlacement> {
        let shown = area.intersect(self.logical_surface())?;
        let (left, top) = (shown.x.floor(), shown.y.floor());
        let logical_width = ((shown.x + shown.width).ceil() - left).max(1.0) as u32;
        let logical_height = ((shown.y + shown.height).ceil() - top).max(1.0) as u32;
        let physical = |logical: u32, limit: u32| {
            ((logical as f32 * self.scale_factor).ceil() as u32).clamp(1, limit.max(1))
        };
        Some(TexturePlacement {
            offset_x: left,
            offset_y: top,
            texture_width: physical(logical_width, self.width),
            texture_height: physical(logical_height, self.height),
            texture_width_logical: logical_width,
            texture_height_logical: logical_height,
        })
    }

    /// Closes the layer a `PopLayer` ends, and hands back the scissor now in force.
    ///
    /// A layer that drew nothing composites nothing and is rewound entirely; one that drew folds its bounds into its parent's; one without a backdrop blur is hashed so an unchanged layer can be re-presented rather than re-rendered. `commands` and `cmd_idx` are what that hash is taken over.
    fn close_layer(
        &mut self,
        scissor_layer_stack: &mut Vec<Option<Rect>>,
        layer_accum_stack: &mut Vec<LayerAccum>,
        commands: &[DrawCommand],
        cmd_idx: usize,
        dirty_scissor: Option<Rect>,
    ) -> Option<Rect> {
        self.flush_all();
        let current_scissor = scissor_layer_stack.pop().flatten();
        if let Some(mut accum) = layer_accum_stack.pop() {
            if matches!(accum.source, Some(MaskSource::Empty)) {
                self.pending_steps.truncate(accum.begin_step_index);
                self.pending_instances
                    .truncate(accum.instance_start as usize);
                self.pending_text_instances
                    .truncate(accum.text_instance_start as usize);
                self.pending_line_instances
                    .truncate(accum.line_instance_start as usize);
                self.pending_image_instances
                    .truncate(accum.image_instance_start as usize);
                return current_scissor;
            }
            // A fully culled opacity layer composites nothing, so emit no layer passes rather than an empty full-screen texture plus render, resolve and composite passes. Emptiness is judged by "produced no draw steps"; backdrop-blur layers are kept, since they sample the framebuffer without content of their own. A layer drawn wholly off the surface composites nothing either.
            let drew_nothing =
                self.pending_steps.len() == accum.begin_step_index && accum.backdrop_blur.is_none();
            let placement = (!drew_nothing)
                .then(|| self.texture_over(accum.bounds.unwrap_or(self.logical_surface())))
                .flatten();
            let Some(placement) = placement else {
                self.pending_steps.truncate(accum.begin_step_index);
                self.pending_instances
                    .truncate(accum.instance_start as usize);
                self.pending_text_instances
                    .truncate(accum.text_instance_start as usize);
                self.pending_line_instances
                    .truncate(accum.line_instance_start as usize);
                self.pending_image_instances
                    .truncate(accum.image_instance_start as usize);
                if accum.mask == LayerMask::Source {
                    self.pending_mask = Some(MaskSource::Empty);
                }
                return current_scissor;
            };
            let TexturePlacement {
                offset_x,
                offset_y,
                texture_width,
                texture_height,
                texture_width_logical,
                texture_height_logical,
            } = placement;
            // So nested layers are included in the parent's bounds, and therefore its texture size. A mask source draws nothing into its parent.
            if accum.mask != LayerMask::Source
                && let Some(parent) = layer_accum_stack.last_mut()
            {
                let footprint = Rect::new(
                    offset_x,
                    offset_y,
                    texture_width_logical as f32,
                    texture_height_logical as f32,
                );
                parent.bounds = Some(parent.bounds.map_or(footprint, |b| b.union(footprint)));
            }
            // Never cached: a backdrop-blur layer reads framebuffer content, and what one layer of a mask shows depends on the other.
            let layer_hash: Option<u64> =
                if accum.backdrop_blur.is_none() && accum.mask == LayerMask::None {
                    use std::hash::{Hash, Hasher};
                    let base =
                        renderer_core::hash_draw_commands(&commands[accum.command_start..cmd_idx]);
                    let mut h = FxHasher::default();
                    base.hash(&mut h);
                    accum.opacity.to_bits().hash(&mut h);
                    // Unclamped floored world bounds, not the offsets max'd to 0, so different scroll positions with the same clamped offset do not alias to one cache entry and produce stale composites.
                    let (hash_bx, hash_by) = accum
                        .bounds
                        .map_or((0.0f32, 0.0f32), |b| (b.x.floor(), b.y.floor()));
                    hash_bx.to_bits().hash(&mut h);
                    hash_by.to_bits().hash(&mut h);
                    texture_width.hash(&mut h);
                    texture_height.hash(&mut h);
                    // Text shaping depends on the scale factor, so a scale change without a resize invalidates stale entries.
                    self.scale_factor.to_bits().hash(&mut h);
                    Some(h.finish())
                } else {
                    None
                };
            let cache_hit = layer_hash.is_some_and(|h| self.layer_resolved_cache.contains_key(&h));
            let bucket_w = bucket_size(texture_width);
            let bucket_h = bucket_size(texture_height);
            if cache_hit {
                let hash = layer_hash.unwrap();
                let uv_scale = [
                    texture_width as f32 / bucket_w as f32,
                    texture_height as f32 / bucket_h as f32,
                ];
                let bind_group = {
                    let (_, cached_view, _) = &self.layer_resolved_cache[&hash];
                    self.composite_pipeline.create_bind_group(
                        &self.device,
                        &self.queue,
                        cached_view,
                        CompositeParams {
                            rect: [
                                offset_x,
                                offset_y,
                                texture_width_logical as f32,
                                texture_height_logical as f32,
                            ],
                            alpha: accum.opacity,
                            rounded: None,
                            content_uv_scale: uv_scale,
                        },
                    )
                };
                // Refresh the LRU position so reused layers are not evicted first.
                if let Some(pos) = self
                    .layer_resolved_cache_order
                    .iter()
                    .position(|k| *k == hash)
                {
                    self.layer_resolved_cache_order.remove(pos);
                }
                self.layer_resolved_cache_order.push_back(hash);
                // Dropped so they neither render nor leave dangling instance ranges.
                self.pending_steps.truncate(accum.begin_step_index);
                self.pending_instances
                    .truncate(accum.instance_start as usize);
                self.pending_text_instances
                    .truncate(accum.text_instance_start as usize);
                self.pending_line_instances
                    .truncate(accum.line_instance_start as usize);
                self.pending_image_instances
                    .truncate(accum.image_instance_start as usize);
                self.pending_steps
                    .push(DrawStep::Boundary(Boundary::PrerenderedLayer {
                        bind_group,
                        scissor: current_scissor,
                        blend: accum.blend,
                    }));
                // Skip when `None`: emitting (0,0,w,h) inside the nested layer pass would use window dimensions on a smaller texture and fail validation.
                if let Some(s) = current_scissor {
                    self.pending_steps
                        .push(DrawStep::SetScissor { rect: Some(s) });
                }
            } else {
                let (msaa_texture, msaa_view, resolve_texture, resolve_view) = take_layer_textures(
                    &mut self.layer_texture_pool,
                    &self.layer_pipeline,
                    &self.device,
                    bucket_w,
                    bucket_h,
                );
                // Physical bucket dimensions: `to_ndc` multiplies logical coords by the scale factor.
                let layer_vp = Viewport::new(
                    [bucket_w as f32, bucket_h as f32],
                    [offset_x * self.scale_factor, offset_y * self.scale_factor],
                    self.scale_factor,
                );
                let layer_vp_bg = self.take_layer_viewport_bind_group(layer_vp);
                let uv_scale = [
                    texture_width as f32 / bucket_w as f32,
                    texture_height as f32 / bucket_h as f32,
                ];
                let kept = (accum.mask == LayerMask::Source).then(|| resolve_view.clone());
                // The composite bind group uses a window-absolute dest rect in logical pixels; the parent viewport converts it to NDC.
                let composite_bg = self.composite_pipeline.create_bind_group(
                    &self.device,
                    &self.queue,
                    &resolve_view,
                    CompositeParams {
                        rect: [
                            offset_x,
                            offset_y,
                            texture_width_logical as f32,
                            texture_height_logical as f32,
                        ],
                        alpha: accum.opacity,
                        rounded: None,
                        content_uv_scale: uv_scale,
                    },
                );
                self.pending_steps.insert(
                    accum.begin_step_index,
                    DrawStep::Boundary(Boundary::BeginLayer {
                        msaa_texture,
                        msaa_view,
                        resolve_texture,
                        resolve_view,
                        viewport_bind_group: layer_vp_bg,
                        origin: Point::new(offset_x, offset_y),
                        width: bucket_w,
                        height: bucket_h,
                        backdrop_blur: accum.backdrop_blur,
                    }),
                );
                let mask = match accum.source.take() {
                    Some(MaskSource::Drawn {
                        view,
                        rect,
                        uv_scale,
                    }) => {
                        self.composite_pipeline
                            .prepare_mask(&self.device, accum.blend);
                        Some(self.composite_pipeline.mask_bind_group(
                            &self.device,
                            &view,
                            MaskParams { rect, uv_scale },
                        ))
                    }
                    _ => None,
                };
                if let Some(view) = kept {
                    self.pending_mask = Some(MaskSource::Drawn {
                        view,
                        rect: [
                            offset_x,
                            offset_y,
                            texture_width_logical as f32,
                            texture_height_logical as f32,
                        ],
                        uv_scale,
                    });
                }
                self.pending_steps
                    .push(DrawStep::Boundary(Boundary::EndLayerComposite {
                        bind_group: (accum.mask != LayerMask::Source).then_some(composite_bg),
                        mask,
                        // Only when no dirty scissor is active; otherwise the layer's draws may be clipped to the dirty region, leaving a partially rendered texture.
                        cache_hash: if dirty_scissor.is_none() {
                            layer_hash
                        } else {
                            None
                        },
                        scissor: current_scissor,
                        blend: accum.blend,
                    }));
                // Skip when `None`: emitting (0,0,w,h) inside the nested layer pass would use window dimensions on a smaller texture and fail validation.
                if let Some(s) = current_scissor {
                    self.pending_steps
                        .push(DrawStep::SetScissor { rect: Some(s) });
                }
            }
            self.composite_pipeline
                .prepare_blend(&self.device, accum.blend);
        }
        current_scissor
    }

    /// Opens a clip and hands back the scissor now in force, pushing the entry [`close_clip`] will read.
    ///
    /// Three shapes, decided here and nowhere else: a square clip is a scissor; a rounded one masks its corners in-shader; a rounded one *inside* another rounded one cannot — the clip uniform holds one rounded rect — so it falls back to a mini-layer composited at the pop.
    fn open_clip(
        &mut self,
        clip_stack: &mut Vec<ClipEntry>,
        current_scissor: Option<Rect>,
        rect: &Rect,
        radius: &renderer_core::BorderRadius,
    ) -> Option<Rect> {
        self.flush_all();
        // Clip rects arrive in the emitting widget's local space, so map through the active matrix to land scissors and rounded mini-layers in window space.
        let rect = &renderer_core::transform_clip_rect(self.draw_state.cumulative_matrix, *rect);
        let shader_clip_active = clip_stack
            .iter()
            .any(|entry| matches!(entry, ClipEntry::Shader { .. }));
        if radius.is_zero() {
            let effective = self.draw_state.push_clip(*rect);
            clip_stack.push(ClipEntry::Scissor);
            self.pending_steps.push(DrawStep::SetScissor {
                rect: Some(effective),
            });
            return Some(effective);
        }
        if !shader_clip_active {
            // Non-nested rounded clip: mask corners in-shader through the clip uniform, with a scissor still bounding the cheap pixels.
            let effective = self.draw_state.push_clip(*rect);
            clip_stack.push(ClipEntry::Shader {
                outer_scissor: current_scissor,
            });
            let clip = self.take_clip_bind_group(Clip::rounded(*rect, radius.top_left));
            self.pending_steps.push(DrawStep::SetShaderClip { clip });
            self.pending_steps.push(DrawStep::SetScissor {
                rect: Some(effective),
            });
            return Some(effective);
        }
        // Nested rounded clip: draw into a mini-layer and composite with an SDF mask at `PopClip`.
        let Some(TexturePlacement {
            offset_x: ox,
            offset_y: oy,
            texture_width,
            texture_height,
            texture_width_logical,
            texture_height_logical,
        }) = self.texture_over(*rect)
        else {
            // Wholly off the surface, so nothing inside can show and the corners need no mask.
            let effective = self.draw_state.push_clip(*rect);
            clip_stack.push(ClipEntry::Scissor);
            self.pending_steps.push(DrawStep::SetScissor {
                rect: Some(effective),
            });
            return Some(effective);
        };
        let outer_scissor = current_scissor;
        self.draw_state.push_clip(*rect);
        let bucket_w = bucket_size(texture_width);
        let bucket_h = bucket_size(texture_height);
        let (msaa_texture, msaa_view, resolve_texture, resolve_view) = take_layer_textures(
            &mut self.layer_texture_pool,
            &self.layer_pipeline,
            &self.device,
            bucket_w,
            bucket_h,
        );
        // Physical bucket dimensions: `to_ndc` scales logical coords, so the size must be physical to map onto NDC.
        let layer_vp = Viewport::new(
            [bucket_w as f32, bucket_h as f32],
            [ox * self.scale_factor, oy * self.scale_factor],
            self.scale_factor,
        );
        let layer_vp_bg = self.take_layer_viewport_bind_group(layer_vp);
        let uv_scale = [
            texture_width as f32 / bucket_w as f32,
            texture_height as f32 / bucket_h as f32,
        ];
        // `composite_bg` borrows `resolve_view` before it moves into `BeginLayer`.
        let composite_bg = self.composite_pipeline.create_bind_group(
            &self.device,
            &self.queue,
            &resolve_view,
            CompositeParams {
                rect: [
                    ox,
                    oy,
                    texture_width_logical as f32,
                    texture_height_logical as f32,
                ],
                alpha: 1.0,
                rounded: Some(RoundedArea {
                    rect: [rect.x, rect.y, rect.width, rect.height],
                    radius: radius.top_left,
                }),
                content_uv_scale: uv_scale,
            },
        );
        self.pending_steps
            .push(DrawStep::Boundary(Boundary::BeginLayer {
                msaa_texture,
                msaa_view,
                resolve_texture,
                resolve_view,
                viewport_bind_group: layer_vp_bg,
                origin: Point::new(ox, oy),
                width: bucket_w,
                height: bucket_h,
                backdrop_blur: None,
            }));
        // Pool return for clip layer textures is handled by the `EndLayerComposite` path.
        clip_stack.push(ClipEntry::Layer {
            composite: composite_bg,
            outer_scissor,
        });
        None
    }

    /// Unwinds one clip and hands back the scissor now in force.
    ///
    /// Which of the three shapes a `PushClip` took is not knowable from the `PopClip` — a plain scissor, an in-shader rounded mask, or a mini-layer composite — so the entry it pushed carries the answer and this is where it is read.
    fn close_clip(
        &mut self,
        clip_stack: &mut Vec<ClipEntry>,
        current_scissor: Option<Rect>,
    ) -> Option<Rect> {
        self.flush_all();
        match clip_stack.pop() {
            Some(ClipEntry::Layer {
                composite,
                outer_scissor,
            }) => {
                self.draw_state.pop_clip();
                self.pending_steps
                    .push(DrawStep::Boundary(Boundary::EndLayerComposite {
                        bind_group: Some(composite),
                        mask: None,
                        // Round-clip layers draw the clip mask into the texture, so their content is not safely cacheable by command hash.
                        cache_hash: None,
                        scissor: outer_scissor,
                        blend: BlendMode::Normal,
                    }));
                self.pending_steps.push(DrawStep::SetScissor {
                    rect: outer_scissor,
                });
                outer_scissor
            }
            // The matching `PopClip` for the in-shader rounded clip: restore the unclipped draws and the outer scissor.
            Some(ClipEntry::Shader { outer_scissor }) => {
                self.draw_state.pop_clip();
                self.pending_steps.push(DrawStep::SetShaderClip {
                    clip: self.unclipped.clone(),
                });
                self.pending_steps.push(DrawStep::SetScissor {
                    rect: outer_scissor,
                });
                outer_scissor
            }
            Some(ClipEntry::Scissor) => {
                let effective = self.draw_state.pop_clip();
                self.pending_steps
                    .push(DrawStep::SetScissor { rect: effective });
                effective
            }
            // A `PopClip` with nothing to pop still unwinds the draw state.
            None => {
                let effective = self.draw_state.pop_clip();
                self.pending_steps
                    .push(DrawStep::SetScissor { rect: effective });
                let _ = current_scissor;
                effective
            }
        }
    }

    fn interpret_commands(
        &mut self,
        commands: &[DrawCommand],
        dirty_scissor: Option<Rect>,
        damage_bg: Option<(Rect, Color)>,
    ) {
        let mut current_scissor: Option<Rect> = None;
        self.pending_mask = None;
        let mut scissor_layer_stack: Vec<Option<Rect>> = Vec::new(); // saves/restores current_scissor across PushLayer/PopLayer; layers disable frustum culling inside their bounds
        let mut layer_accum_stack: Vec<LayerAccum> = Vec::new();
        // Parallel to the draw-state clip stack, and what each `PopClip` reads to know what it closes.
        let mut clip_stack: Vec<ClipEntry> = Vec::new();
        let expanded_commands = expand_fill_layers(commands);
        let commands: &[DrawCommand] = expanded_commands.as_deref().unwrap_or(commands);

        // The init pass seeded the whole target with the previous frame, so confine the main pass to the dirty scissor and repaint the app background there, erasing ghosts before the changed commands redraw on top.
        if let Some((dirty_rect, clear_col)) = damage_bg {
            self.pending_steps.push(DrawStep::SetScissor { rect: None });
            // Inflate 1px so the physical scissor, which floors and ceils, is fully covered by the fill.
            let bg_rect = Rect::new(
                dirty_rect.x - 1.0,
                dirty_rect.y - 1.0,
                dirty_rect.width + 2.0,
                dirty_rect.height + 2.0,
            );
            let bg_style = renderer_core::RectStyle {
                fill: Some(renderer_core::Paint::Solid(clear_col)),
                ..Default::default()
            };
            if self.batch_rect_start.is_none() {
                self.batch_rect_start = Some(self.pending_instances.len() as u32);
            }
            let inst = crate::primitives::rect::prepare_rect(
                bg_rect,
                &bg_style,
                geometry_core::Transform::IDENTITY,
            );
            self.pending_instances.push(inst);
        }

        for (cmd_idx, cmd) in commands.iter().enumerate() {
            // Ahead of the bounds below, and that order is the point: a rect that draws nothing would otherwise union into the layer accumulator and grow the layer texture to cover it.
            if let DrawCommand::Rect { rect, style } = cmd
                && (rect.width <= 0.0
                    || rect.height <= 0.0
                    || (style.fill.is_none() && style.painted_border().is_none()))
            {
                continue;
            }

            // One set of bounds for the whole body. `None` for the state commands, which must never be culled.
            if let Some(bounds) = renderer_core::culling::command_visual_rect(
                cmd,
                self.draw_state.cumulative_matrix,
                &self.font_metrics,
            ) {
                if cull_bounds(bounds, current_scissor, dirty_scissor) {
                    continue;
                }
                if let Some(accum) = layer_accum_stack.last_mut() {
                    accum.extend(bounds);
                }
            }

            match cmd {
                DrawCommand::Rect { rect, style } => {
                    let rect = *rect;
                    let style = **style;
                    self.flush_text();
                    self.flush_line();
                    self.flush_image();
                    if self.batch_rect_start.is_none() {
                        self.batch_rect_start = Some(self.pending_instances.len() as u32);
                    }
                    let inst = crate::primitives::rect::prepare_rect(
                        rect,
                        &style,
                        self.draw_state.cumulative_matrix,
                    );
                    self.pending_instances.push(inst);
                }
                DrawCommand::Text {
                    text,
                    spans,
                    rect,
                    style,
                } => {
                    let rect = *rect;
                    let spans = spans_at_scale(spans, self.draw_state.cumulative_matrix.scale());
                    // Laid out at the size the matrix makes it. The rect already goes through the matrix below; without this the box grows and the letters do not, so a zoomed subtree comes out with text of the wrong size.
                    let style =
                        at_scale((**style).clone(), self.draw_state.cumulative_matrix.scale());
                    let fill = match style.color {
                        renderer_core::Paint::Gradient(gradient) => Some(
                            gradient
                                .transformed(self.draw_state.cumulative_matrix)
                                .transformed(geometry_core::Transform::scale_around(
                                    self.scale_factor,
                                    self.scale_factor,
                                    0.0,
                                    0.0,
                                )),
                        ),
                        renderer_core::Paint::Solid(_) => None,
                    };
                    self.flush_rect();
                    self.flush_line();
                    self.flush_image();
                    let (text_tx, text_ty) = self.draw_state.apply_point(rect.x, rect.y);
                    let (text_tx2, text_ty2) = self
                        .draw_state
                        .apply_point(rect.x + rect.width, rect.y + rect.height);
                    let translated = Rect::new(
                        text_tx,
                        text_ty,
                        (text_tx2 - text_tx).abs(),
                        (text_ty2 - text_ty).abs(),
                    );
                    if let Some(shadow) = style.text_shadow.cast() {
                        self.flush_text();

                        let shadow_rect = Rect::new(
                            translated.x + shadow.offset_x,
                            translated.y + shadow.offset_y,
                            translated.width,
                            translated.height,
                        );
                        let shadow_layout = renderer_core::ShadowLayout::compute(
                            shadow.blur_radius,
                            shadow_rect.x,
                            shadow_rect.x + shadow_rect.width,
                            shadow_rect.y,
                            shadow_rect.y + shadow_rect.height,
                            self.scale_factor,
                        );
                        let sigma_phys = shadow_layout.sigma;
                        let origin_x = shadow_layout.origin_x;
                        let origin_y = shadow_layout.origin_y;
                        let texture_width_logical = shadow_layout.texture_width_logical;
                        let texture_height_logical = shadow_layout.texture_height_logical;
                        let texture_width = shadow_layout.texture_width;
                        let texture_height = shadow_layout.texture_height;

                        let shadow_style = renderer_core::TextStyle {
                            color: renderer_core::Paint::Solid(shadow.color),
                            text_shadow: renderer_core::TextShadow::None,
                            ..style.clone()
                        };
                        // A shadow is one color: the spans keep the metrics that place each glyph and give up the paint that would punch the text's own colors through it.
                        let shadow_spans = unpainted_spans(&spans);
                        let instance_start = self.pending_shadow_instances.len() as u32;
                        crate::caches::with_shared(|caches| {
                            crate::primitives::text::prepare_text(
                                &mut caches.text_shaper,
                                text,
                                shadow_spans.as_deref(),
                                shadow_rect,
                                &shadow_style,
                                None,
                                self.scale_factor,
                                &mut self.pending_shadow_instances,
                                &mut self.glyph_scratch,
                            )
                        });
                        let instance_end = self.pending_shadow_instances.len() as u32;
                        for inst in &mut self.pending_shadow_instances[instance_start as usize..] {
                            inst.dest_rect[0] -= origin_x;
                            inst.dest_rect[1] -= origin_y;
                        }

                        self.pending_shadows.push(ShadowOp {
                            kind: ShadowKind::Text {
                                instance_start,
                                instance_end,
                            },
                            sigma: sigma_phys,
                            texture_width,
                            texture_height,
                            dest: [
                                origin_x,
                                origin_y,
                                texture_width_logical as f32,
                                texture_height_logical as f32,
                            ],
                        });
                        self.pending_steps.push(DrawStep::ShadowPlaceholder {
                            op_index: self.pending_shadows.len() - 1,
                        });
                    }
                    let underlines = crate::caches::with_shared(|caches| {
                        caches.text_shaper.decorations(
                            text,
                            spans.as_deref(),
                            translated,
                            &style,
                            self.scale_factor,
                        )
                    })
                    .unwrap_or_default();
                    // Beneath the glyphs, as a document paints an underline, so a descender crosses it rather than being cut by it.
                    if !underlines.is_empty() {
                        self.flush_text();
                        if self.batch_rect_start.is_none() {
                            self.batch_rect_start = Some(self.pending_instances.len() as u32);
                        }
                        for underline in underlines {
                            self.pending_instances
                                .push(crate::primitives::rect::prepare_rect(
                                    underline.rect,
                                    &renderer_core::RectStyle {
                                        fill: Some(underline.paint),
                                        ..renderer_core::RectStyle::default()
                                    },
                                    geometry_core::Transform::IDENTITY,
                                ));
                        }
                        self.flush_rect();
                    }
                    if self.batch_text_start.is_none() {
                        self.batch_text_start = Some(self.pending_text_instances.len() as u32);
                    }
                    crate::caches::with_shared(|caches| {
                        crate::primitives::text::prepare_text(
                            &mut caches.text_shaper,
                            text,
                            spans.as_deref(),
                            translated,
                            &style,
                            fill.as_ref(),
                            self.scale_factor,
                            &mut self.pending_text_instances,
                            &mut self.glyph_scratch,
                        )
                    });
                }
                DrawCommand::Image {
                    data,
                    rect,
                    raster,
                    fill,
                } => {
                    self.flush_rect();
                    self.flush_text();
                    self.flush_line();
                    let wrap = match fill {
                        ImageFill::Tile { .. } => Wrap::Repeat,
                        ImageFill::Stretch | ImageFill::Slice(_) => Wrap::Clamp,
                    };
                    let key = (data.id(), *raster, wrap);
                    if self.batch_image_start.is_none() || self.batch_image_key != Some(key) {
                        self.flush_image();
                        self.batch_image_key = Some(key);
                        self.batch_image_start = Some(self.pending_image_instances.len() as u32);
                        self.batch_image_bind_group = crate::caches::with_shared(|caches| {
                            caches
                                .images
                                .bind_group(&self.device, &self.queue, data, *raster, wrap)
                        })
                        .flatten();
                    }
                    let whole = Rect::new(0.0, 0.0, 1.0, 1.0);
                    match fill {
                        ImageFill::Stretch => self.push_image_piece(*rect, whole),
                        ImageFill::Tile { scale } => {
                            if let Some((tile_w, tile_h)) = ImageFill::tile_size(*scale, data) {
                                let repeats =
                                    Rect::new(0.0, 0.0, rect.width / tile_w, rect.height / tile_h);
                                self.push_image_piece(*rect, repeats);
                            }
                        }
                        ImageFill::Slice(slice) => {
                            let (w, h) = (data.width() as f32, data.height() as f32);
                            for piece in slice.pieces((data.width(), data.height()), *rect) {
                                let s = piece.source;
                                let uv = Rect::new(s.x / w, s.y / h, s.width / w, s.height / h);
                                self.push_image_piece(piece.dest, uv);
                            }
                        }
                    }
                }
                DrawCommand::Line { p1, p2, style } => {
                    self.flush_rect();
                    self.flush_text();
                    self.flush_image();
                    if self.batch_line_start.is_none() {
                        self.batch_line_start = Some(self.pending_line_instances.len() as u32);
                    }
                    match style.dash {
                        Some(dash) => {
                            for (from, to) in dash.split_segment(*p1, *p2) {
                                self.push_line(from, to, **style);
                            }
                        }
                        None => self.push_line(*p1, *p2, **style),
                    }
                }
                DrawCommand::Path { data, style } => {
                    let style = **style;
                    self.flush_all();

                    if let Some(shadow) = style.shadow {
                        let shadow_fill = style
                            .fill
                            .map(|_| renderer_core::Paint::Solid(shadow.color));
                        let shadow_stroke = style.stroke.map(|s| renderer_core::Stroke {
                            paint: renderer_core::Paint::Solid(shadow.color),
                            ..s
                        });
                        let shadow_style = renderer_core::PathStyle {
                            fill: shadow_fill,
                            stroke: shadow_stroke,
                            shadow: None,
                            fill_rule: style.fill_rule,
                        };

                        let sv_start = self.pending_shadow_path_vertices.len();
                        let si_start = self.pending_shadow_path_indices.len() as u32;
                        crate::caches::with_shared(|caches| {
                            crate::primitives::path::prepare_path(
                                &mut caches.path_tess,
                                data,
                                &shadow_style,
                                &mut self.pending_shadow_path_vertices,
                                &mut self.pending_shadow_path_indices,
                                self.draw_state.cumulative_matrix,
                                &mut self.pending_shadow_path_fill_data,
                            )
                        });
                        let si_end = self.pending_shadow_path_indices.len() as u32;

                        if si_end > si_start {
                            let (mut min_x, mut min_y, mut max_x, mut max_y) =
                                (f32::MAX, f32::MAX, f32::NEG_INFINITY, f32::NEG_INFINITY);
                            for v in &self.pending_shadow_path_vertices[sv_start..] {
                                min_x = min_x.min(v.position[0]);
                                min_y = min_y.min(v.position[1]);
                                max_x = max_x.max(v.position[0]);
                                max_y = max_y.max(v.position[1]);
                            }

                            let (wmin_x, wmin_y) = self.draw_state.apply_point(min_x, min_y);
                            let (wmax_x, wmax_y) = self.draw_state.apply_point(max_x, max_y);
                            let world_min_x = wmin_x.min(wmax_x) + shadow.offset_x;
                            let world_min_y = wmin_y.min(wmax_y) + shadow.offset_y;
                            let world_max_x = wmin_x.max(wmax_x) + shadow.offset_x;
                            let world_max_y = wmin_y.max(wmax_y) + shadow.offset_y;

                            let shadow_layout = renderer_core::ShadowLayout::compute(
                                shadow.blur_radius,
                                world_min_x,
                                world_max_x,
                                world_min_y,
                                world_max_y,
                                self.scale_factor,
                            );
                            let sigma_phys = shadow_layout.sigma;
                            let origin_x = shadow_layout.origin_x;
                            let origin_y = shadow_layout.origin_y;
                            let texture_width_logical = shadow_layout.texture_width_logical;
                            let texture_height_logical = shadow_layout.texture_height_logical;
                            let texture_width = shadow_layout.texture_width;
                            let texture_height = shadow_layout.texture_height;

                            for v in &mut self.pending_shadow_path_vertices[sv_start..] {
                                let (wx, wy) =
                                    self.draw_state.apply_point(v.position[0], v.position[1]);
                                v.position[0] = wx + shadow.offset_x - origin_x;
                                v.position[1] = wy + shadow.offset_y - origin_y;
                            }

                            self.pending_shadows.push(ShadowOp {
                                kind: ShadowKind::Path {
                                    index_start: si_start,
                                    index_end: si_end,
                                },
                                sigma: sigma_phys,
                                texture_width,
                                texture_height,
                                dest: [
                                    origin_x,
                                    origin_y,
                                    texture_width_logical as f32,
                                    texture_height_logical as f32,
                                ],
                            });
                            self.pending_steps.push(DrawStep::ShadowPlaceholder {
                                op_index: self.pending_shadows.len() - 1,
                            });
                        }
                    }

                    {
                        let vertex_start = self.pending_path_vertices.len();
                        let index_start = self.pending_path_indices.len() as u32;
                        crate::caches::with_shared(|caches| {
                            crate::primitives::path::prepare_path(
                                &mut caches.path_tess,
                                data,
                                &style,
                                &mut self.pending_path_vertices,
                                &mut self.pending_path_indices,
                                self.draw_state.cumulative_matrix,
                                &mut self.pending_path_fill_data,
                            )
                        });
                        for v in &mut self.pending_path_vertices[vertex_start..] {
                            let (wx, wy) =
                                self.draw_state.apply_point(v.position[0], v.position[1]);
                            v.position[0] = wx;
                            v.position[1] = wy;
                        }
                        let index_end = self.pending_path_indices.len() as u32;
                        if index_end > index_start {
                            self.pending_steps.push(DrawStep::PathDraw {
                                index_start,
                                index_end,
                            });
                        }
                    }
                }
                DrawCommand::PushClip { rect, radius } => {
                    current_scissor =
                        self.open_clip(&mut clip_stack, current_scissor, rect, radius);
                }
                DrawCommand::PopClip => {
                    current_scissor = self.close_clip(&mut clip_stack, current_scissor);
                }
                DrawCommand::PushMatrix { transform } => {
                    self.draw_state.push_matrix(*transform);
                }
                DrawCommand::PopMatrix => {
                    self.draw_state.pop_matrix();
                }
                DrawCommand::PushLayer {
                    opacity,
                    backdrop_blur,
                    blend,
                    mask,
                } => {
                    self.flush_all();
                    let source = match mask {
                        LayerMask::Apply => self.pending_mask.take(),
                        _ => None,
                    };
                    // Disable frustum culling inside the layer, to avoid incorrect culling by an outer `PushClip`.
                    scissor_layer_stack.push(current_scissor);
                    current_scissor = None;
                    let backdrop_blur = backdrop_blur.map(|blur| BackdropBlur {
                        area: renderer_core::transform_clip_rect(
                            self.draw_state.cumulative_matrix,
                            blur.area,
                        ),
                        ..blur
                    });
                    layer_accum_stack.push(LayerAccum {
                        opacity: *opacity,
                        backdrop_blur,
                        blend: *blend,
                        begin_step_index: self.pending_steps.len(),
                        bounds: backdrop_blur.map(|blur| blur.area),
                        command_start: cmd_idx + 1,
                        instance_start: self.pending_instances.len() as u32,
                        text_instance_start: self.pending_text_instances.len() as u32,
                        line_instance_start: self.pending_line_instances.len() as u32,
                        image_instance_start: self.pending_image_instances.len() as u32,
                        mask: *mask,
                        source,
                    });
                }
                DrawCommand::PopLayer => {
                    current_scissor = self.close_layer(
                        &mut scissor_layer_stack,
                        &mut layer_accum_stack,
                        commands,
                        cmd_idx,
                        dirty_scissor,
                    );
                }
                // Structure, for a backend whose output is a document. Every command inside carries the position it was laid out at, so skipping the markers draws the same frame.
                DrawCommand::PushElement { .. }
                | DrawCommand::PopElement
                | DrawCommand::PushSurface { .. }
                | DrawCommand::PopSurface => {}
            }
        }

        self.flush_all();
    }

    fn acquire_surface_and_upload(
        &mut self,
        ctx: &mut FrameContext,
    ) -> Result<bool, RendererError> {
        if self.config.is_none() || self.width == 0 || self.height == 0 {
            tracing::warn!(
                "hw render_frame: skipping, config={} w={} h={}",
                self.config.is_some(),
                self.width,
                self.height
            );
            self.clear_pending();
            return Ok(true);
        }

        // Headless has no surface, so `output` stays `None` and every draw targets `offscreen_output`.
        let output: Option<wgpu::SurfaceTexture> = if self.surface.is_some() {
            match self.acquire_surface_texture("hw render_frame")? {
                Acquired::Texture(t) => Some(t),
                Acquired::SkipFrame => return Ok(true),
            }
        } else {
            None
        };
        ctx.output = output;

        if self.viewport_dirty {
            let viewport = Viewport::new(
                [self.width as f32, self.height as f32],
                [0.0; 2],
                self.scale_factor,
            );
            self.queue
                .write_buffer(&self.viewport_buffer, 0, bytemuck::bytes_of(&viewport));
            self.viewport_dirty = false;
        }

        crate::caches::with_shared(|caches| {
            caches
                .atlas
                .sync(&self.queue, &mut caches.text_shaper.atlas)
        });

        upload_instances(
            &self.device,
            &self.queue,
            &mut self.rect_pipeline.instances,
            &self.pending_instances,
            &mut self.prev_rect_hash,
        );
        upload_instances(
            &self.device,
            &self.queue,
            &mut self.text_pipeline.instances,
            &self.pending_text_instances,
            &mut self.prev_text_hash,
        );
        upload_instances(
            &self.device,
            &self.queue,
            &mut self.line_pipeline.instances,
            &self.pending_line_instances,
            &mut self.prev_line_hash,
        );
        upload_instances(
            &self.device,
            &self.queue,
            &mut self.image_pipeline.instances,
            &self.pending_image_instances,
            &mut self.prev_image_hash,
        );

        if !self.pending_path_vertices.is_empty() {
            self.path_pipeline.ensure_capacity(
                &self.device,
                self.pending_path_vertices.len(),
                self.pending_path_indices.len(),
            );
            self.queue.write_buffer(
                &self.path_pipeline.vertex_buffer,
                0,
                bytemuck::cast_slice(&self.pending_path_vertices),
            );
            self.queue.write_buffer(
                &self.path_pipeline.index_buffer,
                0,
                bytemuck::cast_slice(&self.pending_path_indices),
            );
        }

        if !self.pending_path_fill_data.is_empty() {
            self.path_pipeline
                .fill_data
                .ensure_capacity(&self.device, self.pending_path_fill_data.len());
            self.queue.write_buffer(
                &self.path_pipeline.fill_data.buffer,
                0,
                bytemuck::cast_slice(&self.pending_path_fill_data),
            );
        }

        Ok(false)
    }

    fn resolve_shadows(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let has_text_shadows = self
            .pending_shadows
            .iter()
            .any(|op| matches!(op.kind, ShadowKind::Text { .. }))
            && !self.pending_shadow_instances.is_empty();
        let has_path_shadows = self
            .pending_shadows
            .iter()
            .any(|op| matches!(op.kind, ShadowKind::Path { .. }));

        if !has_text_shadows && !has_path_shadows {
            return;
        }

        // Reuse the retained shadow buffer and bind group when the instance data is unchanged, avoiding a create-and-bind round trip every frame for static shadows.
        let shadow_instances_bg_opt = if has_text_shadows {
            let instances_hash = hash_pod_slice(&self.pending_shadow_instances);
            let cache_valid = self
                .shadow_instances_cache
                .as_ref()
                .is_some_and(|(h, _, _)| *h == instances_hash);
            if !cache_valid {
                let buf = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("telar-shadow-instances"),
                        contents: bytemuck::cast_slice(&self.pending_shadow_instances),
                        usage: wgpu::BufferUsages::STORAGE,
                    });
                let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("telar-shadow-instances-bg"),
                    layout: &self.text_pipeline.instances.instances_bind_group_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buf.as_entire_binding(),
                    }],
                });
                self.shadow_instances_cache = Some((instances_hash, buf, bg));
            }
            // `create_bind_group` returns an owned Arc-backed handle, so clone to hand a copy to the draw loop.
            self.shadow_instances_cache
                .as_ref()
                .map(|(_, _, bg)| bg.clone())
        } else {
            None
        };

        let shadow_path_vb_opt = if has_path_shadows {
            Some(
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("telar-shadow-path-vb"),
                        contents: bytemuck::cast_slice(&self.pending_shadow_path_vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
            )
        } else {
            None
        };
        let shadow_path_ib_opt = if has_path_shadows {
            Some(
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("telar-shadow-path-ib"),
                        contents: bytemuck::cast_slice(&self.pending_shadow_path_indices),
                        usage: wgpu::BufferUsages::INDEX,
                    }),
            )
        } else {
            None
        };
        let shadow_path_fd_bg_opt = if has_path_shadows {
            let fd_buf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("telar-shadow-path-fd"),
                    contents: bytemuck::cast_slice(&self.pending_shadow_path_fill_data),
                    usage: wgpu::BufferUsages::STORAGE,
                });
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("telar-shadow-path-fd-bg"),
                layout: &self.path_pipeline.fill_data.bind_group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: fd_buf.as_entire_binding(),
                }],
            });
            Some(bg)
        } else {
            None
        };

        let mut results: Vec<Option<wgpu::BindGroup>> =
            Vec::with_capacity(self.pending_shadows.len());

        // Hoisted so both shadow kinds can read them; created only when the corresponding kind is present.
        let shadow_instances_bg = shadow_instances_bg_opt;
        let shadow_path_vb = shadow_path_vb_opt;
        let shadow_path_ib = shadow_path_ib_opt;
        let shadow_path_fd_bg = shadow_path_fd_bg_opt;

        for op in &self.pending_shadows {
            let key = match &op.kind {
                ShadowKind::Text {
                    instance_start,
                    instance_end,
                } => {
                    let instance_count = instance_end - instance_start;
                    let instances_hash = hash_pod_slice(
                        &self.pending_shadow_instances
                            [*instance_start as usize..*instance_end as usize],
                    );
                    ShadowCacheKey {
                        kind: ShadowCacheKind::Text {
                            instance_start: *instance_start,
                            instance_count,
                            instances_hash,
                        },
                        sigma_bits: op.sigma.to_bits(),
                        texture_width: op.texture_width,
                        texture_height: op.texture_height,
                    }
                }
                ShadowKind::Path {
                    index_start,
                    index_end,
                } => {
                    let index_count = index_end - index_start;
                    let geometry_hash = {
                        let verts = &self.pending_shadow_path_vertices;
                        let idxs = &self.pending_shadow_path_indices
                            [*index_start as usize..*index_end as usize];
                        let h = hash_pod_slice(verts);
                        let mut hasher = FxHasher::default();
                        h.hash(&mut hasher);
                        hash_pod_slice(idxs).hash(&mut hasher);
                        hasher.finish()
                    };
                    ShadowCacheKey {
                        kind: ShadowCacheKind::Path {
                            index_start: *index_start,
                            index_count,
                            geometry_hash,
                        },
                        sigma_bits: op.sigma.to_bits(),
                        texture_width: op.texture_width,
                        texture_height: op.texture_height,
                    }
                }
            };

            // Cloned out of the cache — a `TextureView` is an `Arc` handle naming the same GPU object — because the bind group is built from `self.composite_pipeline` and the cache's borrow cannot be held across that.
            let cached_view = crate::caches::with_shared(|caches| {
                caches
                    .shadow_resolved
                    .get(&key)
                    .map(|(_, view)| view.clone())
            })
            .flatten();
            if let Some(cached_view) = cached_view {
                let cbw = bucket_size(op.texture_width);
                let cbh = bucket_size(op.texture_height);
                let bg = self.composite_pipeline.create_bind_group(
                    &self.device,
                    &self.queue,
                    &cached_view,
                    CompositeParams {
                        content_uv_scale: [
                            op.texture_width as f32 / cbw as f32,
                            op.texture_height as f32 / cbh as f32,
                        ],
                        ..CompositeParams::blit(op.dest)
                    },
                );
                results.push(Some(bg));
                continue;
            }

            let cap_bucket_w = bucket_size(op.texture_width);
            let cap_bucket_h = bucket_size(op.texture_height);
            let (cap_msaa_texture, cap_msaa_view, cap_resolve_texture, cap_resolve_view) =
                take_layer_textures(
                    &mut self.shadow_capture_pool,
                    &self.layer_pipeline,
                    &self.device,
                    cap_bucket_w,
                    cap_bucket_h,
                );

            // Bucket dimensions: shadow-texture vertices are 0-based local coords, so the viewport must match the physical texture rather than the logical one.
            let vp_data = Viewport::new(
                [cap_bucket_w as f32, cap_bucket_h as f32],
                [0.0, 0.0],
                self.scale_factor,
            );
            let vp_buf = crate::primitives::create_viewport_buffer(
                &self.device,
                "telar-shadow-vp",
                &vp_data,
            );
            let shadow_vp_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("telar-shadow-vp-bg"),
                layout: &self.pass_layouts.viewport,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: vp_buf.as_entire_binding(),
                }],
            });

            {
                let cap_draw_view = if self.msaa_samples > 1 {
                    &cap_msaa_view
                } else {
                    &cap_resolve_view
                };
                let cap_resolve_opt = if self.msaa_samples > 1 {
                    Some(&cap_resolve_view)
                } else {
                    None
                };
                let mut pass = crate::pass::color_pass(
                    encoder,
                    "telar-shadow-capture",
                    cap_draw_view,
                    cap_resolve_opt,
                    wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: if self.msaa_samples > 1 && cap_resolve_opt.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                );
                match &op.kind {
                    ShadowKind::Text {
                        instance_start,
                        instance_end,
                    } => {
                        let shadow_instances_bg = shadow_instances_bg.as_ref().unwrap();
                        pass.set_pipeline(&self.text_pipeline.pipeline);
                        bind_place(&mut pass, &shadow_vp_bg, &self.unclipped);
                        pass.set_bind_group(1, shadow_instances_bg, &[]);
                        pass.set_bind_group(2, &self.text_pipeline.atlas_bind_group, &[]);
                        pass.draw(0..6, *instance_start..*instance_end);
                    }
                    ShadowKind::Path {
                        index_start,
                        index_end,
                    } => {
                        let shadow_path_vb = shadow_path_vb.as_ref().unwrap();
                        let shadow_path_ib = shadow_path_ib.as_ref().unwrap();
                        let shadow_path_fd_bg = shadow_path_fd_bg.as_ref().unwrap();
                        pass.set_pipeline(&self.path_pipeline.pipeline);
                        bind_place(&mut pass, &shadow_vp_bg, &self.unclipped);
                        pass.set_bind_group(1, shadow_path_fd_bg, &[]);
                        pass.set_vertex_buffer(0, shadow_path_vb.slice(..));
                        pass.set_index_buffer(shadow_path_ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(*index_start..*index_end, 0, 0..1);
                    }
                }
            }

            let (blurred_texture, blurred_view) = self.blur_pipeline.apply(
                &self.device,
                &mut *encoder,
                &cap_resolve_view,
                cap_bucket_w,
                cap_bucket_h,
                op.sigma,
            );
            let shadow_uv_scale = [
                op.texture_width as f32 / cap_bucket_w as f32,
                op.texture_height as f32 / cap_bucket_h as f32,
            ];
            let bg = self.composite_pipeline.create_bind_group(
                &self.device,
                &self.queue,
                &blurred_view,
                CompositeParams {
                    content_uv_scale: shadow_uv_scale,
                    ..CompositeParams::blit(op.dest)
                },
            );
            results.push(Some(bg));
            crate::caches::with_shared(|caches| {
                caches
                    .shadow_resolved
                    .insert(key, (blurred_texture, blurred_view))
            });
            self.shadow_capture_pool.push(PooledTexture {
                msaa_texture: cap_msaa_texture,
                msaa_view: cap_msaa_view,
                resolve_texture: cap_resolve_texture,
                resolve_view: cap_resolve_view,
                bucket_width: cap_bucket_w,
                bucket_height: cap_bucket_h,
            });
        }

        // Recorded into the shared encoder and submitted with the main pass.
        let mut shadow_results = results;
        for step in &mut self.pending_steps {
            if let DrawStep::ShadowPlaceholder { op_index } = step
                && let Some(entry) = shadow_results.get_mut(*op_index)
                && let Some(bg) = entry.take()
            {
                *step = DrawStep::CompositeShadow { bind_group: bg };
            }
        }
    }

    fn build_segments(
        &mut self,
        ctx: &mut FrameContext,
    ) -> Result<(Vec<DrawStep>, Vec<Segment>), RendererError> {
        merge_batches(&mut self.pending_steps, &mut self.merge_out);

        // Windowed: the swapchain texture. Headless: the persistent offscreen target `read_rgba` copies from.
        let surface_view = match ctx.output.as_ref() {
            Some(o) => o
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default()),
            None => self
                .offscreen_output
                .as_ref()
                .ok_or_else(|| {
                    RendererError::Backend("offscreen_output missing in headless mode".into())
                })?
                .create_view(&wgpu::TextureViewDescriptor::default()),
        };

        // Under direct-to-surface the main target is the presentation texture, so every `msaa_view` reference renders straight to it and the trailing copy or resolve is skipped.
        let msaa_view = if ctx.direct_to_surface {
            match ctx.output.as_ref() {
                Some(o) => o
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default()),
                None => self
                    .offscreen_output
                    .as_ref()
                    .ok_or_else(|| {
                        RendererError::Backend("offscreen_output missing in headless mode".into())
                    })?
                    .create_view(&wgpu::TextureViewDescriptor::default()),
            }
        } else {
            self.msaa_texture
                .as_ref()
                .ok_or_else(|| {
                    RendererError::Backend(
                        "msaa_texture not initialized; call reconfigure first".into(),
                    )
                })?
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        ctx.targets = Some(FrameTargets {
            surface_view,
            msaa_view,
            retained_view: self.retained_view.clone().ok_or_else(|| {
                RendererError::Backend(
                    "retained_view not initialized; call begin_frame first".into(),
                )
            })?,
        });

        let mut steps = std::mem::take(&mut self.pending_steps);
        let mut segments: Vec<Segment> = Vec::new();
        // Layer-boundary steps are extracted in place via `mem::replace`, to avoid moving ownership-bearing variants.
        let mut current_start: usize = 0;
        for (i, step) in steps.iter_mut().enumerate() {
            if !matches!(step, DrawStep::Boundary(_)) {
                continue;
            }
            if i > current_start {
                segments.push(Segment::Draw {
                    start: current_start,
                    end: i,
                });
            }
            if let DrawStep::Boundary(boundary) =
                std::mem::replace(step, DrawStep::SetScissor { rect: None })
            {
                segments.push(Segment::Boundary(boundary));
            }
            current_start = i + 1;
        }
        if current_start < steps.len() {
            segments.push(Segment::Draw {
                start: current_start,
                end: steps.len(),
            });
        }
        Ok((steps, segments))
    }

    /// Runs one segment's draw steps into `render_pass`, the same way for every kind of pass — the main one, a layer's, a capture's — and hands back the rounded clip it left in force, if it set one.
    fn run_draw_steps<'a, 's>(
        &'a self,
        render_pass: &mut wgpu::RenderPass<'a>,
        draw_steps: &'s [DrawStep],
        dirty_scissor: Option<Rect>,
        attachment: Attachment,
    ) -> Option<&'s wgpu::BindGroup> {
        let mut clip_set = None;
        for step in draw_steps {
            match step {
                DrawStep::RectBatch(batch) => {
                    render_pass.set_pipeline(&self.rect_pipeline.pipeline);
                    render_pass.set_bind_group(
                        1,
                        &self.rect_pipeline.instances.instances_bind_group,
                        &[],
                    );
                    render_pass.draw(0..6, batch.instances());
                }
                DrawStep::TextBatch(batch) => {
                    render_pass.set_pipeline(&self.text_pipeline.pipeline);
                    render_pass.set_bind_group(
                        1,
                        &self.text_pipeline.instances.instances_bind_group,
                        &[],
                    );
                    render_pass.set_bind_group(2, &self.text_pipeline.atlas_bind_group, &[]);
                    render_pass.draw(0..6, batch.instances());
                }
                DrawStep::LineBatch(batch) => {
                    render_pass.set_pipeline(&self.line_pipeline.pipeline);
                    render_pass.set_bind_group(
                        1,
                        &self.line_pipeline.instances.instances_bind_group,
                        &[],
                    );
                    render_pass.draw(0..6, batch.instances());
                }
                DrawStep::ImageBatch {
                    batch,
                    bind_group,
                    key: _,
                } => {
                    render_pass.set_pipeline(&self.image_pipeline.pipeline);
                    render_pass.set_bind_group(
                        1,
                        &self.image_pipeline.instances.instances_bind_group,
                        &[],
                    );
                    render_pass.set_bind_group(2, bind_group, &[]);
                    render_pass.draw(0..6, batch.instances());
                }
                DrawStep::PathDraw {
                    index_start,
                    index_end,
                } => {
                    render_pass.set_pipeline(&self.path_pipeline.pipeline);
                    render_pass.set_bind_group(1, &self.path_pipeline.fill_data.bind_group, &[]);
                    render_pass.set_vertex_buffer(0, self.path_pipeline.vertex_buffer.slice(..));
                    render_pass.set_index_buffer(
                        self.path_pipeline.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    render_pass.draw_indexed(*index_start..*index_end, 0, 0..1);
                }
                DrawStep::SetScissor { rect } => match visible(*rect, dirty_scissor) {
                    Visible::Whole => {
                        let (x, y, w, h) = attachment.whole();
                        render_pass.set_scissor_rect(x, y, w, h);
                    }
                    Visible::Within(r) => {
                        let (x, y, w, h) = attachment.scissor(r, self.scale_factor);
                        render_pass.set_scissor_rect(x, y, w, h);
                    }
                    // Culling already dropped every draw under a clip beside the damage; an empty scissor holds the same for any step it could not.
                    Visible::Nowhere => render_pass.set_scissor_rect(0, 0, 0, 0),
                },
                DrawStep::SetShaderClip { clip } => {
                    render_pass.set_bind_group(CLIP_GROUP, clip, &[]);
                    clip_set = Some(clip);
                }
                DrawStep::CompositeShadow { bind_group } => {
                    render_pass.set_pipeline(&self.composite_pipeline.pipeline);
                    render_pass.set_bind_group(1, bind_group, &[]);
                    render_pass.draw(0..6, 0..1);
                }
                DrawStep::ShadowPlaceholder { .. } => {}
                DrawStep::Boundary(_) => {
                    unreachable!("layer boundaries are split into segments")
                }
            }
        }
        clip_set
    }

    /// Fills the part of a layer's texture under its backdrop blur's area with the framebuffer behind that area blurred, before the layer's own content draws over it.
    ///
    /// Always sampled from the root MSAA, never from whatever layer is currently on the stack: a rounded-clip mini-layer above this point is transparent at this moment, so blurring it would yield nothing.
    #[allow(clippy::too_many_arguments)]
    fn fill_layer_backdrop(
        &mut self,
        ctx: &mut FrameContext,
        encoder: &mut wgpu::CommandEncoder,
        msaa_view: &wgpu::TextureView,
        resolve_view: &wgpu::TextureView,
        blur: BackdropBlur,
        layer_msaa_view: &wgpu::TextureView,
        viewport_bind_group: &wgpu::BindGroup,
    ) {
        // Always from the root MSAA: layers above this point are transparent right now, so blurring their content would yield nothing, while the root holds the fully rendered app content.
        let (parent_w, parent_h) = (self.width, self.height);
        let sf = self.scale_factor;
        let area = blur.area;
        let x0 = ((area.x * sf).floor().max(0.0) as u32).min(parent_w);
        let y0 = ((area.y * sf).floor().max(0.0) as u32).min(parent_h);
        let x1 = (((area.x + area.width) * sf).ceil().max(0.0) as u32).min(parent_w);
        let y1 = (((area.y + area.height) * sf).ceil().max(0.0) as u32).min(parent_h);
        let (crop_w, crop_h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        if crop_w == 0 || crop_h == 0 {
            return;
        }
        let parent_msaa_view: &wgpu::TextureView = msaa_view;

        // Superset usage, so any pooled texture of this size and format can serve as either the resolve target or the crop destination.
        let scratch_usage = wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::TEXTURE_BINDING;
        let temp_resolve_entry = take_pooled_texture(
            &self.device,
            &mut self.texture_pool,
            parent_w.max(1),
            parent_h.max(1),
            self.surface_format,
            "telar-backdrop-resolve",
            scratch_usage,
        );
        let temp_resolve = &temp_resolve_entry.3;
        let temp_resolve_view = &temp_resolve_entry.4;

        if self.msaa_samples > 1 {
            let _resolve = crate::pass::color_pass(
                encoder,
                "telar-backdrop-parent-resolve",
                parent_msaa_view,
                Some(temp_resolve_view),
                wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    // Store, not Discard: the parent MSAA is still needed so `EndLayerComposite` can load it. Discarding here caused a black screen on immediate-mode GPUs.
                    store: wgpu::StoreOp::Store,
                },
            );
        } else {
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: self.msaa_texture.as_ref().unwrap(),
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: temp_resolve,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width: parent_w,
                    height: parent_h,
                    depth_or_array_layers: 1,
                },
            );
        }

        let cropped_entry = take_pooled_texture(
            &self.device,
            &mut self.texture_pool,
            crop_w,
            crop_h,
            self.surface_format,
            "telar-backdrop-crop",
            scratch_usage,
        );
        let cropped = &cropped_entry.3;
        let cropped_view = &cropped_entry.4;

        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: temp_resolve,
                mip_level: 0,
                origin: wgpu::Origin3d { x: x0, y: y0, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: cropped,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: crop_w,
                height: crop_h,
                depth_or_array_layers: 1,
            },
        );

        // `blur.radius` is a CSS blur radius, which the blur pass takes as a sigma; the damage padding around a backdrop layer is derived from the same conversion, so a raw radius here would paint a spread wider than the region that was repainted for it.
        let (_blurred_tex, blurred_view) = self.blur_pipeline.apply(
            &self.device,
            &mut *encoder,
            cropped_view,
            crop_w,
            crop_h,
            renderer_core::blur_sigma(blur.radius),
        );

        let backdrop_bg = self.composite_pipeline.create_bind_group(
            &self.device,
            &self.queue,
            &blurred_view,
            CompositeParams::blit([
                x0 as f32 / sf,
                y0 as f32 / sf,
                crop_w as f32 / sf,
                crop_h as f32 / sf,
            ]),
        );
        {
            let backdrop_target = if self.msaa_samples > 1 {
                layer_msaa_view
            } else {
                resolve_view
            };
            let mut backdrop_pass = crate::pass::color_pass(
                encoder,
                "telar-backdrop-composite",
                backdrop_target,
                None,
                crate::pass::load_store(),
            );
            backdrop_pass.set_pipeline(&self.composite_pipeline.pipeline);
            bind_place(&mut backdrop_pass, viewport_bind_group, &self.unclipped);
            backdrop_pass.set_bind_group(1, &backdrop_bg, &[]);
            backdrop_pass.draw(0..6, 0..1);
        }
        // Held until after submit: returning them to the pool now would let a later layer in this same encoder reuse and overwrite them before the GPU reads them.
        ctx.frame_scratch_textures.push(temp_resolve_entry);
        ctx.frame_scratch_textures.push(cropped_entry);
    }

    /// Draws a finished layer into the target beneath it: the parent layer, or the frame's own target when `parent` is `None`.
    fn composite_into_parent(
        &mut self,
        ctx: &mut FrameContext,
        encoder: &mut wgpu::CommandEncoder,
        parent: Option<&LayerTarget>,
        root_view: &wgpu::TextureView,
        composite: Composite<'_>,
    ) {
        // A layer can be larger than the damage and composites at opacity over the preserved previous frame, so unconfined it would blend over it again every frame.
        let scissor = visible(composite.scissor, ctx.dirty_scissor);
        if scissor == Visible::Nowhere {
            return;
        }
        // A masked composite binds its source where a blend reads its backdrop, and blends fixed-function (see `CompositePipeline::prepare_mask`).
        let backdrop = crate::composite::blend_shader_mode(composite.blend)
            .filter(|_| composite.mask.is_none())
            .map(|_| self.copy_of_target(ctx, encoder, parent, root_view));
        // At one sample, draws target the resolve view rather than the MSAA view; the wrong one lands composited content on a texture the outer layer never reads, making nested layers disappear.
        let (target_view, viewport_bind_group, attachment) = match parent {
            Some(layer) if self.msaa_samples > 1 => (
                &layer.msaa_view,
                &layer.viewport_bind_group,
                layer.attachment,
            ),
            Some(layer) => (
                &layer.resolve_view,
                &layer.viewport_bind_group,
                layer.attachment,
            ),
            None => (
                root_view,
                &self.viewport_bind_group,
                Attachment::frame(self.width, self.height),
            ),
        };
        let mut blit = crate::pass::color_pass(
            encoder,
            composite.label,
            target_view,
            None,
            crate::pass::load_store(),
        );
        match composite.mask {
            Some(_) => blit.set_pipeline(self.composite_pipeline.mask_pipeline(composite.blend)),
            None => blit.set_pipeline(self.composite_pipeline.blend_pipeline(composite.blend)),
        }
        bind_place(&mut blit, viewport_bind_group, composite.clip);
        blit.set_bind_group(1, composite.bind_group, &[]);
        if let Some(group) = composite.mask.or(backdrop.as_ref()) {
            blit.set_bind_group(2, group, &[]);
        }
        if let Visible::Within(s) = scissor {
            let (x, y, w, h) = attachment.scissor(s, self.scale_factor);
            blit.set_scissor_rect(x, y, w, h);
        }
        blit.draw(0..6, 0..1);
    }

    /// Copies the target a blended layer is about to composite into and binds the copy for the blend to read the backdrop from, taken at the composite rather than when the layer opened since nothing draws into the parent while one of its layers is open.
    fn copy_of_target(
        &mut self,
        ctx: &mut FrameContext,
        encoder: &mut wgpu::CommandEncoder,
        parent: Option<&LayerTarget>,
        root_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        let (width, height) = parent.map_or((self.width, self.height), |layer| {
            (layer.attachment.width, layer.attachment.height)
        });
        // The same usages the backdrop-blur scratch asks for, so one pool serves both.
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::TEXTURE_BINDING;
        let copy = take_pooled_texture(
            &self.device,
            &mut self.texture_pool,
            width.max(1),
            height.max(1),
            self.surface_format,
            "telar-blend-backdrop",
            usage,
        );
        if self.msaa_samples > 1 {
            let samples = parent.map_or(root_view, |layer| &layer.msaa_view);
            let _resolve = crate::pass::color_pass(
                encoder,
                "telar-blend-backdrop-resolve",
                samples,
                Some(&copy.4),
                crate::pass::load_store(),
            );
        } else {
            let source = match parent {
                Some(layer) => &layer.resolve_texture,
                None => self
                    .msaa_texture
                    .as_ref()
                    .expect("a frame that copies its target renders offscreen"),
            };
            encoder.copy_texture_to_texture(
                texel_copy(source, wgpu::Origin3d::ZERO),
                texel_copy(&copy.3, wgpu::Origin3d::ZERO),
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let bind_group = self
            .composite_pipeline
            .backdrop_bind_group(&self.device, &copy.4);
        // Held until after submit, like the backdrop-blur scratch: back in the pool now, a later layer in this encoder could overwrite it before the GPU reads it.
        ctx.frame_scratch_textures.push(copy);
        bind_group
    }

    /// Moves the scrolled pixels of the single-sample target, which is the very texture the previous frame is still in.
    ///
    /// A quad cannot do it there: a pass may not sample the attachment it draws into. So the region goes out to the otherwise idle retained texture and comes back at its new offset, as two exact texel copies — which replace the destination rather than blend over it, so a frame whose pixels are translucent moves as cleanly as an opaque one.
    fn scroll_target_in_place(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        clip: Rect,
        delta: (f32, f32),
    ) {
        let (Some(target), Some(scratch)) =
            (self.msaa_texture.as_ref(), self.retained_texture.as_ref())
        else {
            return;
        };
        // The same rect the multisample prime scissors its shifted quad to, so both paths agree on which pixels count as inside the clip.
        let (clip_x, clip_y, clip_w, clip_h) =
            Attachment::frame(self.width, self.height).scissor(clip, self.scale_factor);
        let dx = (delta.0 * self.scale_factor).round() as i32;
        let dy = (delta.1 * self.scale_factor).round() as i32;
        // Only what is still inside the clip once shifted. A scroll is reported only when its delta is smaller than the clip it moves within, so this is empty only if that ever stops holding.
        let width = clip_w.saturating_sub(dx.unsigned_abs());
        let height = clip_h.saturating_sub(dy.unsigned_abs());
        if width == 0 || height == 0 {
            return;
        }
        let source = wgpu::Origin3d {
            x: clip_x + (-dx).max(0) as u32,
            y: clip_y + (-dy).max(0) as u32,
            z: 0,
        };
        let destination = wgpu::Origin3d {
            x: clip_x + dx.max(0) as u32,
            y: clip_y + dy.max(0) as u32,
            z: 0,
        };
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        encoder.copy_texture_to_texture(
            texel_copy(target, source),
            texel_copy(scratch, source),
            extent,
        );
        encoder.copy_texture_to_texture(
            texel_copy(scratch, source),
            texel_copy(target, destination),
            extent,
        );
    }

    fn execute_segments(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        ctx: &mut FrameContext,
        steps: &[DrawStep],
        segments: Vec<Segment>,
    ) -> Result<(), RendererError> {
        // Owned clones (cheap Arc bumps), so no borrow of `ctx` is held across the writes below.
        let targets = ctx.targets.as_ref().expect("targets set in build_segments");
        let msaa_view = targets.msaa_view.clone();
        let retained_view = targets.retained_view.clone();
        let load_op = ctx.load_op;
        let dirty_scissor = ctx.dirty_scissor;
        let prime = ctx.prime;

        // Recorded here, before anything in this encoder renders into the target the scrolled pixels move within.
        let scrolled_by_copy = self.msaa_samples == 1;
        if scrolled_by_copy && let Prime::Scrolled { clip, delta } = prime {
            self.scroll_target_in_place(encoder, clip, delta);
        }

        // The top-level target needs `load_op` applied once before anything Loads it. A dedicated no-draw init pass costs a full-screen tile store and load every frame on tiled mobile GPUs, so when the first segment is a top-level Draw the clear folds into that pass instead. Gated to the single-sample path, and falling back to the standalone init pass when the frame opens with a layer. Priming draws the retained previous frame over it before the main pass Loads it. The clear is fully covered by the quads, so its value is irrelevant on primed frames.
        let (logical_w, logical_h) = (
            self.width as f32 / self.scale_factor,
            self.height as f32 / self.scale_factor,
        );
        let mut retained_at = |(dx, dy): (f32, f32)| {
            self.composite_pipeline.create_bind_group(
                &self.device,
                &self.queue,
                &retained_view,
                CompositeParams::blit([dx, dy, logical_w, logical_h]),
            )
        };
        let prime_bind_groups = match prime {
            Prime::None => None,
            // Already moved, and the rest of the target still holds the previous frame the main pass Loads.
            Prime::Scrolled { .. } if scrolled_by_copy => None,
            Prime::InPlace => Some((retained_at((0.0, 0.0)), None)),
            Prime::Scrolled { clip, delta } => {
                Some((retained_at((0.0, 0.0)), Some((clip, retained_at(delta)))))
            }
        };

        let fold_init_clear =
            self.msaa_samples == 1 && matches!(segments.first(), Some(Segment::Draw { .. }));
        if !fold_init_clear {
            let mut init = crate::pass::color_pass(
                encoder,
                "telar-main-init",
                &msaa_view,
                None,
                wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
            );
            if let Some((in_place, scrolled)) = &prime_bind_groups {
                init.set_pipeline(&self.composite_pipeline.pipeline);
                bind_place(&mut init, &self.viewport_bind_group, &self.unclipped);
                init.set_bind_group(1, in_place, &[]);
                match scrolled {
                    None => init.draw(0..6, 0..1),
                    Some((clip, shifted)) => {
                        let (x, y, w, h) = Attachment::frame(self.width, self.height)
                            .scissor(*clip, self.scale_factor);
                        // Around the clip rather than beneath it: the composite blends, and a shifted copy drawn over an unshifted one would mix the two frames.
                        let around = [
                            (0, 0, self.width, y),
                            (0, y + h, self.width, self.height.saturating_sub(y + h)),
                            (0, y, x, h),
                            (x + w, y, self.width.saturating_sub(x + w), h),
                        ];
                        for (sx, sy, sw, sh) in around {
                            if sw > 0 && sh > 0 {
                                init.set_scissor_rect(sx, sy, sw, sh);
                                init.draw(0..6, 0..1);
                            }
                        }
                        init.set_scissor_rect(x, y, w, h);
                        init.set_bind_group(1, shifted, &[]);
                        init.draw(0..6, 0..1);
                    }
                }
            }
        }

        let mut layer_stack: Vec<LayerTarget> = Vec::new();
        let mut frame_clip = self.unclipped.clone();
        // Marks draw segments preceding `EndLayerComposite` to inline the MSAA resolve into the drawing pass.
        let mut inline_resolve_targets: Vec<bool> = vec![false; segments.len()];
        for i in 0..segments.len() {
            if let (
                Segment::Draw { .. },
                Some(Segment::Boundary(Boundary::EndLayerComposite { .. })),
            ) = (&segments[i], segments.get(i + 1))
            {
                inline_resolve_targets[i] = true;
            }
        }

        let mut endlayer_resolve_done: Vec<bool> = vec![false; segments.len()];
        for i in 0..segments.len() {
            if matches!(
                segments[i],
                Segment::Boundary(Boundary::EndLayerComposite { .. })
            ) && i > 0
                && inline_resolve_targets[i - 1]
            {
                endlayer_resolve_done[i] = true;
            }
        }

        for (seg_idx, segment) in segments.into_iter().enumerate() {
            match segment {
                Segment::Draw { start, end } => {
                    let draw_steps = &steps[start..end];
                    let inline_resolve = inline_resolve_targets[seg_idx];
                    let attach_view: &wgpu::TextureView = if let Some(layer) = layer_stack.last() {
                        if self.msaa_samples > 1 {
                            &layer.msaa_view
                        } else {
                            &layer.resolve_view
                        }
                    } else {
                        &msaa_view
                    };
                    let resolve_view_opt: Option<&wgpu::TextureView> =
                        if inline_resolve && self.msaa_samples > 1 {
                            layer_stack.last().map(|layer| &layer.resolve_view)
                        } else {
                            None
                        };
                    // Scissors must be clamped to the attachment actually bound below, which inside a layer is that layer's texture. Clamping to the surface lets a nested clip name pixels outside the attachment, which wgpu rejects as fatal.
                    let attachment = layer_stack
                        .last()
                        .map_or(Attachment::frame(self.width, self.height), |layer| {
                            layer.attachment
                        });

                    // When the init pass was folded away, apply the frame's clear here rather than Loading an uninitialized target.
                    let pass_load = if seg_idx == 0 && fold_init_clear {
                        load_op
                    } else {
                        wgpu::LoadOp::Load
                    };
                    let left_in_force = {
                        let mut render_pass = crate::pass::color_pass(
                            encoder,
                            "telar-render-pass",
                            attach_view,
                            resolve_view_opt,
                            wgpu::Operations {
                                load: pass_load,
                                store: if resolve_view_opt.is_some() {
                                    wgpu::StoreOp::Discard // MSAA samples not needed after inline resolve
                                } else {
                                    wgpu::StoreOp::Store
                                },
                            },
                        );
                        let (viewport, clip) = match layer_stack.last() {
                            Some(layer) => (&layer.viewport_bind_group, &layer.clip),
                            None => (&self.viewport_bind_group, &frame_clip),
                        };
                        bind_place(&mut render_pass, viewport, clip);
                        self.run_draw_steps(&mut render_pass, draw_steps, dirty_scissor, attachment)
                            .cloned()
                    };
                    if let Some(clip) = left_in_force {
                        match layer_stack.last_mut() {
                            Some(layer) => layer.clip = clip,
                            None => frame_clip = clip,
                        }
                    }
                }

                Segment::Boundary(Boundary::BeginLayer {
                    msaa_texture,
                    msaa_view: layer_msaa_view,
                    resolve_texture,
                    resolve_view,
                    viewport_bind_group,
                    origin,
                    width,
                    height,
                    backdrop_blur,
                }) => {
                    {
                        let clear_target = if self.msaa_samples > 1 {
                            &layer_msaa_view
                        } else {
                            &resolve_view
                        };
                        let _clear = crate::pass::color_pass(
                            encoder,
                            "telar-layer-clear",
                            clear_target,
                            None,
                            wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: 0.0,
                                    g: 0.0,
                                    b: 0.0,
                                    a: 0.0,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        );
                    }

                    if let Some(blur) = backdrop_blur {
                        self.fill_layer_backdrop(
                            ctx,
                            encoder,
                            &msaa_view,
                            &resolve_view,
                            blur,
                            &layer_msaa_view,
                            &viewport_bind_group,
                        );
                    }

                    layer_stack.push(LayerTarget {
                        msaa_texture,
                        msaa_view: layer_msaa_view,
                        resolve_texture,
                        resolve_view,
                        viewport_bind_group,
                        attachment: Attachment {
                            origin,
                            width,
                            height,
                        },
                        clip: self.unclipped.clone(),
                    });
                }

                Segment::Boundary(Boundary::EndLayerComposite {
                    bind_group,
                    mask,
                    cache_hash,
                    scissor,
                    blend,
                }) => {
                    let layer = layer_stack
                        .pop()
                        .expect("layer_stack underflow on EndLayerComposite");

                    // At one sample, draws already targeted `resolve_view` directly.
                    if !endlayer_resolve_done[seg_idx] && self.msaa_samples > 1 {
                        let _resolve = crate::pass::color_pass(
                            encoder,
                            "telar-layer-resolve",
                            &layer.msaa_view,
                            Some(&layer.resolve_view),
                            wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Discard, // MSAA samples not needed after resolve
                            },
                        );
                    }

                    // A mask source is kept, not composited: the layer it applies to reads its texture, drawn by then in this same encoder.
                    if let Some(bind_group) = &bind_group {
                        self.composite_into_parent(
                            ctx,
                            encoder,
                            layer_stack.last(),
                            &msaa_view,
                            Composite {
                                bind_group,
                                mask: mask.as_ref(),
                                clip: layer_stack
                                    .last()
                                    .map_or(&frame_clip, |parent| &parent.clip),
                                scissor,
                                blend,
                                label: "telar-layer-blit",
                            },
                        );
                    }

                    if let Some(hash) = cache_hash {
                        // Retained so the next frame can composite it directly. The MSAA half is consumed by the resolve, so it drops rather than returning to the pool.
                        let pixel_count =
                            layer.attachment.width as u64 * layer.attachment.height as u64;
                        self.layer_resolved_cache.insert(
                            hash,
                            (layer.resolve_texture, layer.resolve_view, pixel_count),
                        );
                        self.layer_resolved_cache_order.push_back(hash);
                        let mut total_pixels: u64 = self
                            .layer_resolved_cache
                            .values()
                            .map(|(_, _, px)| *px)
                            .sum();
                        while total_pixels > self.layer_cache_pixel_budget {
                            match self.layer_resolved_cache_order.pop_front() {
                                Some(oldest) if oldest == hash => {
                                    // Never evict the entry just inserted; if it alone exceeds the budget, keep it for this frame.
                                    self.layer_resolved_cache_order.push_front(oldest);
                                    break;
                                }
                                Some(oldest) => {
                                    if let Some((_, _, px)) =
                                        self.layer_resolved_cache.remove(&oldest)
                                    {
                                        total_pixels = total_pixels.saturating_sub(px);
                                    }
                                }
                                None => break,
                            }
                        }
                    } else {
                        self.layer_texture_pool.push(PooledTexture {
                            msaa_texture: layer.msaa_texture,
                            msaa_view: layer.msaa_view,
                            resolve_texture: layer.resolve_texture,
                            resolve_view: layer.resolve_view,
                            bucket_width: layer.attachment.width,
                            bucket_height: layer.attachment.height,
                        });
                    }
                }

                Segment::Boundary(Boundary::PrerenderedLayer {
                    bind_group,
                    scissor,
                    blend,
                }) => {
                    self.composite_into_parent(
                        ctx,
                        encoder,
                        layer_stack.last(),
                        &msaa_view,
                        Composite {
                            bind_group: &bind_group,
                            mask: None,
                            clip: layer_stack
                                .last()
                                .map_or(&frame_clip, |parent| &parent.clip),
                            scissor,
                            blend,
                            label: "telar-prerendered-layer-blit",
                        },
                    );
                }
            }
        }
        Ok(())
    }

    /// Draws the composed frame onto the presentation target.
    ///
    /// Clears first when the target is Telar's — a swapchain image is recycled and whatever the last frame left in it is not this frame's background — and loads when it belongs to the application, which is what makes composing *into* its picture different from replacing it. The pipeline blends premultiplied-alpha over either way, so the two differ only in what is underneath.
    fn blit_to_target(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        source: &wgpu::BindGroup,
    ) {
        let mut blit = crate::pass::color_pass(
            encoder,
            "telar-retained-blit",
            target,
            None,
            wgpu::Operations {
                load: if self.app_owned_target {
                    wgpu::LoadOp::Load
                } else {
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                },
                store: wgpu::StoreOp::Store,
            },
        );
        blit.set_pipeline(&self.retained_blit_pipeline.pipeline);
        bind_place(&mut blit, &self.viewport_bind_group, &self.unclipped);
        blit.set_bind_group(1, source, &[]);
        blit.draw(0..6, 0..1);
    }

    fn present(
        &mut self,
        mut encoder: wgpu::CommandEncoder,
        ctx: FrameContext,
        orig_commands: &[DrawCommand],
    ) -> Result<(), RendererError> {
        let FrameContext {
            direct_to_surface,
            targets,
            output,
            clear_color,
            mut frame_scratch_textures,
            ..
        } = ctx;
        let FrameTargets {
            surface_view,
            msaa_view,
            retained_view,
        } = targets.expect("targets set in build_segments");

        if direct_to_surface {
            // Already rendered straight into the swapchain texture.
        } else if self.msaa_samples > 1 {
            // Resolve into `retained_view`, so the idle-blit path has valid content next frame.
            {
                let _final = crate::pass::color_pass(
                    &mut encoder,
                    "telar-final-resolve",
                    &msaa_view,
                    Some(&retained_view),
                    wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Discard,
                    },
                );
            }
            let retained_bg = self.retained_blit_pipeline.create_bind_group(
                &self.device,
                &self.queue,
                &retained_view,
                CompositeParams::blit([
                    0.0,
                    0.0,
                    self.width as f32 / self.scale_factor,
                    self.height as f32 / self.scale_factor,
                ]),
            );
            self.blit_to_target(&mut encoder, &surface_view, &retained_bg);
        } else if self.app_owned_target {
            // The copy below would replace what the application drew, so blend over it instead. `msaa_texture` carries `TEXTURE_BINDING` on this single-sample path, so it is sampleable without a resolve.
            let msaa_source = self
                .msaa_texture
                .as_ref()
                .ok_or_else(|| RendererError::Backend("msaa_texture missing for blit".into()))?
                .create_view(&wgpu::TextureViewDescriptor::default());
            let source_bg = self.retained_blit_pipeline.create_bind_group(
                &self.device,
                &self.queue,
                &msaa_source,
                CompositeParams::blit([
                    0.0,
                    0.0,
                    self.width as f32 / self.scale_factor,
                    self.height as f32 / self.scale_factor,
                ]),
            );
            self.blit_to_target(&mut encoder, &surface_view, &source_bg);
        } else {
            // Copy directly to the surface, to avoid alpha-compositing artifacts on Adreno drivers.
            let msaa_tex = self
                .msaa_texture
                .as_ref()
                .ok_or_else(|| RendererError::Backend("msaa_texture missing for copy".into()))?;
            // Windowed: the swapchain texture. Headless: the offscreen target `read_rgba` reads.
            let dest_texture: &wgpu::Texture = match output.as_ref() {
                Some(o) => &o.texture,
                None => self.offscreen_output.as_ref().ok_or_else(|| {
                    RendererError::Backend("offscreen_output missing in headless mode".into())
                })?,
            };
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: msaa_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: dest_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width: self.width,
                    height: self.height,
                    depth_or_array_layers: 1,
                },
            );
            // The idle-blit samples `msaa_texture` directly, so no second full-screen copy is needed here. `retained_texture` holds no frame on this path, serving only as a scroll's staging point.
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        // The encoder is submitted, so no in-flight pass within this frame can alias these textures.
        for entry in frame_scratch_textures.drain(..) {
            return_pooled_texture(
                &mut self.texture_pool,
                entry,
                self.max_texture_pool_per_size,
            );
        }

        // Headless has no swapchain: the frame already lives in `offscreen_output`.
        if let Some(output) = output {
            tracing::debug!("hw render_frame: presenting {}x{}", self.width, self.height);
            let present_start = renderer_core::perf::now_if_enabled();
            {
                let _swapchain = super::swapchain_lock();
                self.queue.present(output);
            }
            renderer_core::perf::record_since(renderer_core::perf::Phase::Present, present_start);
        }
        // `generation` already bumps if and only if content changed, so it replaces a per-frame hash of the draw commands. The `is_empty` guard repopulates `prev_commands` after a resize cleared it without a change.
        if self.incoming_generation != self.prev_generation || self.prev_commands.is_empty() {
            // Reuse the existing allocation instead of allocating a fresh Vec each content frame.
            self.prev_commands.clear();
            self.prev_commands.extend_from_slice(orig_commands);
        }
        self.prev_generation = self.incoming_generation;
        self.prev_clear_color = clear_color;
        self.clear_pending();
        Ok(())
    }
}

// GPUs support a single scissor rect per pass, unlike the software backend, which can clip per rect; a near-full-surface one costs more to prime than a plain full clear and repaint.
fn plan_frame(
    change: &renderer_core::dirty::FrameChange,
    reuse: Reuse,
    scale_factor: f32,
    (logical_w, logical_h): (f32, f32),
) -> FramePlan {
    let worth_priming = |scissor: &Rect| {
        scissor.width.max(0.0) * scissor.height.max(0.0) <= (logical_w * logical_h).max(1.0) * 0.6
    };
    let blit = change.scroll.as_ref().filter(|blit| {
        reuse.scroll
            && (reuse.damage_with_clear || reuse.damage_transparent)
            && blit.is_whole_pixels_at(scale_factor)
    });
    if let Some(blit) = blit {
        let scissor = blit
            .extra_dirty
            .iter()
            .copied()
            .fold(blit.exposed_band, Rect::union);
        if worth_priming(&scissor) {
            return FramePlan {
                prime: Prime::Scrolled {
                    clip: blit.scroll_clip,
                    delta: (blit.delta_x as f32, blit.delta_y as f32),
                },
                dirty_scissor: Some(scissor),
                // A transparent frame has no clear color to repaint inside the dirty rect, and confines its repaint through the scissor alone.
                damage: reuse.damage_with_clear,
            };
        }
    }
    let dirty_scissor = change
        .damage
        .iter()
        .copied()
        .reduce(Rect::union)
        .filter(|scissor| {
            (reuse.damage_with_clear || reuse.damage_transparent) && worth_priming(scissor)
        });
    let damage = reuse.damage_with_clear && dirty_scissor.is_some();
    FramePlan {
        prime: if damage && reuse.prime {
            Prime::InPlace
        } else {
            Prime::None
        },
        dirty_scissor,
        damage,
    }
}

#[cfg(test)]
#[path = "frame.test.rs"]
mod tests;
