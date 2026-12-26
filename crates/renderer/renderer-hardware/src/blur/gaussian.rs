//! Separable Gaussian blur: a horizontal pass and a vertical one through a scratch texture.

use wgpu::Device;

use super::{BlurParams, BlurPipeline};

impl BlurPipeline {
    pub(super) fn apply_gaussian(
        &mut self,
        device: &Device,
        encoder: &mut wgpu::CommandEncoder,
        src_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        sigma: f32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let (intermediate, intermediate_view) = self.take(device, width, height);
        let (output, output_view) = self.take(device, width, height);

        // Extracted before the closure so rustc counts them as reads.
        let pipeline = &self.pipeline;
        let bind_group_layout = &self.bind_group_layout;
        let sampler = &self.sampler;
        let use_immediates = self.use_immediates;

        let texture_size = [width as f32, height as f32];

        let make_bg_with_params = |view: &wgpu::TextureView, params: &BlurParams| {
            if use_immediates {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("telar-blur-bind-group"),
                    layout: bind_group_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        },
                    ],
                })
            } else {
                use wgpu::util::DeviceExt;
                let params_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("telar-blur-params"),
                    contents: bytemuck::bytes_of(params),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("telar-blur-bind-group"),
                    layout: bind_group_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: params_buf.as_entire_binding(),
                        },
                    ],
                })
            }
        };

        {
            let params = BlurParams {
                direction: [1.0, 0.0],
                texture_size,
                sigma,
                _pad: [0.0; 3],
            };
            let bg = make_bg_with_params(src_view, &params);
            let mut pass = crate::pass::color_pass(
                encoder,
                "telar-blur-h-pass",
                &intermediate_view,
                None,
                crate::pass::clear_store(),
            );
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bg, &[]);
            if use_immediates {
                pass.set_immediates(0, bytemuck::bytes_of(&params));
            }
            pass.draw(0..6, 0..1);
        }

        {
            let params = BlurParams {
                direction: [0.0, 1.0],
                texture_size,
                sigma,
                _pad: [0.0; 3],
            };
            let bg = make_bg_with_params(&intermediate_view, &params);
            let mut pass = crate::pass::color_pass(
                encoder,
                "telar-blur-v-pass",
                &output_view,
                None,
                crate::pass::clear_store(),
            );
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bg, &[]);
            if use_immediates {
                pass.set_immediates(0, bytemuck::bytes_of(&params));
            }
            pass.draw(0..6, 0..1);
        }

        self.give_back(intermediate, intermediate_view);

        (output, output_view)
    }
}
