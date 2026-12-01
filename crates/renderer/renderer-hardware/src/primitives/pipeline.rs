//! Render-pipeline construction shared by every primitive.

use super::clip::CLIP_GROUP;

// Each of the five primitives passes its own shader and layouts beside the renderer's shared format, sample count and cache; a params struct would only restate wgpu's pipeline descriptor.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_render_pipeline(
    device: &wgpu::Device,
    label: &str,
    shader_source: &str,
    bind_group_layouts: &[Option<&wgpu::BindGroupLayout>],
    vertex_buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    surface_format: wgpu::TextureFormat,
    msaa_samples: u32,
    cache: Option<&wgpu::PipelineCache>,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(&format!("telar-{label}-shader")),
        source: wgpu::ShaderSource::Wgsl(shader_source.to_owned().into()),
    });

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(&format!("telar-{label}-pipeline-layout")),
        bind_group_layouts,
        immediate_size: 0,
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&format!("telar-{label}-pipeline")),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: vertex_buffers,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: surface_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: msaa_samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache,
    })
}

/// The layouts every pipeline drawing into a pass shares: where the pass's attachment lies in the window, at group 0, and the rounded clip in force, at [`CLIP_GROUP`].
#[derive(Clone)]
pub(crate) struct PassLayouts {
    pub(crate) viewport: wgpu::BindGroupLayout,
    pub(crate) clip: wgpu::BindGroupLayout,
}

impl PassLayouts {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        Self {
            viewport: super::viewport::create_viewport_bind_group_layout(device),
            clip: super::clip::create_clip_bind_group_layout(device),
        }
    }

    /// A pipeline's bind group layouts: the viewport at group 0, `own` from group 1 on, the clip at [`CLIP_GROUP`], and none at a group left between them.
    pub(crate) fn around<'a>(
        &'a self,
        own: &[&'a wgpu::BindGroupLayout],
    ) -> Vec<Option<&'a wgpu::BindGroupLayout>> {
        let clip_group = CLIP_GROUP as usize;
        assert!(
            own.len() < clip_group,
            "a pipeline's own groups must stop short of the clip's"
        );
        let mut layouts = vec![None; clip_group + 1];
        layouts[0] = Some(&self.viewport);
        for (slot, layout) in layouts[1..].iter_mut().zip(own) {
            *slot = Some(*layout);
        }
        layouts[clip_group] = Some(&self.clip);
        layouts
    }
}
