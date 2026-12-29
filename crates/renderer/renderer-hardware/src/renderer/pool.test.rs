use super::*;

#[test]
fn a_window_the_adapter_cannot_draw_on_has_no_format() {
    let capabilities = wgpu::SurfaceCapabilities::default();
    assert_eq!(preferred_format(&capabilities), None);
}

#[test]
fn a_window_that_takes_neither_preferred_format_is_drawn_in_the_first_it_takes() {
    let capabilities = wgpu::SurfaceCapabilities {
        formats: vec![
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureFormat::Rgb10a2Unorm,
        ],
        ..Default::default()
    };
    assert_eq!(
        preferred_format(&capabilities),
        Some(wgpu::TextureFormat::Rgba16Float)
    );
}
