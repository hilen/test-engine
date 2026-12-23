//! A fullscreen pass that reads 2 textures and a few numbers and writes an
//! RGBA image. The planes of a frame turn into colors with one, and the 2
//! pictures of a blend are mixed with another.

use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, BlendState, Color, ColorTargetState, ColorWrites,
    CommandEncoderDescriptor, FilterMode, FragmentState, LoadOp, MultisampleState, Operations,
    PipelineCompilationOptions, PipelineLayoutDescriptor, PrimitiveState, PrimitiveTopology,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor, Sampler,
    SamplerBindingType, SamplerDescriptor, ShaderModuleDescriptor, ShaderSource, ShaderStages, StoreOp,
    TextureFormat, TextureSampleType, TextureView, TextureViewDimension, VertexState,
};

use crate::{render::uniform::make_uniform_layout, window::Window};

pub(super) struct GpuPass {
    label:      &'static str,
    pipeline:   RenderPipeline,
    textures:   BindGroupLayout,
    /// The layout of the numbers, a uniform of the fragment stage.
    pub params: BindGroupLayout,
    sampler:    Sampler,
}

impl GpuPass {
    /// `shader` has the entry points `v_main` and `f_main`. Group 0 holds
    /// the 2 textures and their sampler, group 1 the numbers.
    pub(super) fn new(label: &'static str, shader: &str) -> Self {
        let device = Window::device();

        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label:  Some(label),
            source: ShaderSource::Wgsl(shader.into()),
        });

        let texture = |binding| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Texture {
                multisampled:   false,
                view_dimension: TextureViewDimension::D2,
                sample_type:    TextureSampleType::Float { filterable: true },
            },
            count: None,
        };
        let textures = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label:   Some(label),
            entries: &[
                texture(0),
                texture(1),
                BindGroupLayoutEntry {
                    binding:    2,
                    visibility: ShaderStages::FRAGMENT,
                    ty:         BindingType::Sampler(SamplerBindingType::Filtering),
                    count:      None,
                },
            ],
        });
        let params = make_uniform_layout(label, ShaderStages::FRAGMENT);

        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label:              Some(label),
            bind_group_layouts: &[Some(&textures), Some(&params)],
            immediate_size:     0,
        });

        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label:          Some(label),
            layout:         Some(&layout),
            vertex:         VertexState {
                module:              &shader,
                entry_point:         Some("v_main"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers:             &[],
            },
            fragment:       Some(FragmentState {
                module:              &shader,
                entry_point:         Some("f_main"),
                compilation_options: PipelineCompilationOptions::default(),
                targets:             &[Some(ColorTargetState {
                    format:     TextureFormat::Rgba8Unorm,
                    blend:      Some(BlendState::REPLACE),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive:      PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                ..PrimitiveState::default()
            },
            depth_stencil:  None,
            multisample:    MultisampleState::default(),
            cache:          None,
            multiview_mask: None,
        });

        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some(label),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..SamplerDescriptor::default()
        });

        Self {
            label,
            pipeline,
            textures,
            params,
            sampler,
        }
    }

    pub(super) fn bind(&self, first: &TextureView, second: &TextureView) -> BindGroup {
        Window::device().create_bind_group(&BindGroupDescriptor {
            label:   Some(self.label),
            layout:  &self.textures,
            entries: &[
                BindGroupEntry {
                    binding:  0,
                    resource: BindingResource::TextureView(first),
                },
                BindGroupEntry {
                    binding:  1,
                    resource: BindingResource::TextureView(second),
                },
                BindGroupEntry {
                    binding:  2,
                    resource: BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    pub(super) fn draw(&self, textures: &BindGroup, params: &BindGroup, target: &TextureView) {
        let mut encoder = Window::device().create_command_encoder(&CommandEncoderDescriptor {
            label: Some(self.label),
        });
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label:                    Some(self.label),
                color_attachments:        &[Some(RenderPassColorAttachment {
                    view:           target,
                    depth_slice:    None,
                    resolve_target: None,
                    ops:            Operations {
                        load:  LoadOp::Clear(Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set:      None,
                timestamp_writes:         None,
                multiview_mask:           None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, textures, &[]);
            pass.set_bind_group(1, params, &[]);
            pass.draw(0..3, 0..1);
        }
        Window::queue().submit([encoder.finish()]);
    }
}
