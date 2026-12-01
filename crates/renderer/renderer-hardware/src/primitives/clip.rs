//! The clip uniform: the rounded clip a pass's draws are masked by, bound apart from the viewport so it holds whichever attachment the pass draws into.

use geometry_core::Rect;

/// The bind group index every pipeline reads the clip from.
pub(crate) const CLIP_GROUP: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Clip {
    rect: [f32; 4],
    radius: f32,
    _pad: [f32; 3],
}

impl Clip {
    /// Masks nothing.
    pub(crate) const NONE: Self = Self {
        rect: [0.0; 4],
        radius: 0.0,
        _pad: [0.0; 3],
    };

    /// A rect in the window's logical pixels, with corners of `radius`.
    pub(crate) fn rounded(rect: Rect, radius: f32) -> Self {
        Self {
            rect: [rect.x, rect.y, rect.width, rect.height],
            radius,
            _pad: [0.0; 3],
        }
    }
}

// Locks the GPU/CPU contract: the WGSL `Clip` is 32 bytes.
const _: () = assert!(std::mem::size_of::<Clip>() == 32);

pub(super) fn create_clip_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("telar-clip-bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Clip>() as u64),
            },
            count: None,
        }],
    })
}
