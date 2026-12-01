//! The viewport uniform: the NDC transform every pipeline binds, for the attachment its pass draws into.

use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Viewport {
    pub size: [f32; 2],
    pub offset: [f32; 2],
    pub scale: f32,
    pub _pad: [f32; 3],
}

impl Viewport {
    pub(crate) fn new(size: [f32; 2], offset: [f32; 2], scale: f32) -> Self {
        Self {
            size,
            offset,
            scale,
            _pad: [0.0; 3],
        }
    }
}

// Locks the GPU/CPU contract: the WGSL `Viewport` is 32 bytes.
const _: () = assert!(std::mem::size_of::<Viewport>() == 32);

pub(crate) fn create_viewport_buffer(
    device: &wgpu::Device,
    label: &str,
    viewport: &Viewport,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::bytes_of(viewport),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

pub(super) fn create_viewport_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("telar-viewport-bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Viewport>() as u64),
            },
            count: None,
        }],
    })
}
