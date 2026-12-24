//! The pipeline that draws a finished layer texture into its parent.

pub(crate) struct LayerPipeline {
    target_format: wgpu::TextureFormat,
    msaa_samples: u32,
}

impl LayerPipeline {
    pub(crate) fn new(
        _device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        msaa_samples: u32,
    ) -> Self {
        Self {
            target_format,
            msaa_samples,
        }
    }

    pub(crate) fn create_layer_textures(
        &self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> (
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
    ) {
        let msaa = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("telar-layer-msaa"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: self.msaa_samples,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let msaa_view = msaa.create_view(&wgpu::TextureViewDescriptor::default());
        let resolve = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("telar-layer-resolve"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            // Copyable so a blended layer nested in this one can take what this one holds as its backdrop.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let resolve_view = resolve.create_view(&wgpu::TextureViewDescriptor::default());
        (msaa, msaa_view, resolve, resolve_view)
    }
}
