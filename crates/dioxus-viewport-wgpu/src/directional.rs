//! Optional single light, fitted to the visible scene's bounding sphere.
use super::*;

pub(super) struct Map {
    depth: TextureView,
    cast: RenderPipeline,
    write: BindGroup,
    pub receive: RenderPipeline,
    pub read: BindGroup,
}

impl Map {
    pub fn new(device: &Device, format: TextureFormat, samples: u32, uniform: &Buffer) -> Self {
        let depth = device
            .create_texture(&TextureDescriptor {
                label: Some("key light depth"),
                size: Extent3d {
                    width: 1024,
                    height: 1024,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: DEPTH,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            compare: Some(CompareFunction::LessEqual),
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            ..Default::default()
        });
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Directional"),
            source: ShaderSource::Wgsl(include_str!("mesh.wgsl").into()),
        });
        let buffers = [
            VertexBufferLayout {
                array_stride: 12,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![0=>Float32x3],
            },
            VertexBufferLayout {
                array_stride: size_of::<InstanceData>() as u64,
                step_mode: VertexStepMode::Instance,
                attributes: &vertex_attr_array![3=>Float32x3,4=>Float32x3,5=>Uint32x3,6=>Float32x3,7=>Float32x3,8=>Float32x3],
            },
            VertexBufferLayout {
                array_stride: 12,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![1=>Float32x3],
            },
            VertexBufferLayout {
                array_stride: 4,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![2=>Uint32],
            },
        ];
        let targets = [Some(format.into())];
        let build = |cast: bool| {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(if cast {
                    "Light depth"
                } else {
                    "Shadow receiver"
                }),
                layout: None,
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some(if cast { "caster" } else { "vertex" }),
                    compilation_options: Default::default(),
                    buffers: if cast { &buffers[..2] } else { &buffers },
                },
                primitive: Default::default(),
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: true,
                    depth_compare: CompareFunction::Less,
                    stencil: Default::default(),
                    bias: DepthBiasState {
                        constant: if cast { 2 } else { 0 },
                        slope_scale: if cast { 1.6 } else { 0. },
                        clamp: 0.,
                    },
                }),
                multisample: MultisampleState {
                    count: if cast { 1 } else { samples },
                    ..Default::default()
                },
                fragment: if cast {
                    None
                } else {
                    Some(FragmentState {
                        module: &shader,
                        entry_point: Some("mapped"),
                        compilation_options: Default::default(),
                        targets: &targets,
                    })
                },
                multiview: None,
                cache: None,
            })
        };
        let cast = build(true);
        let receive = build(false);
        let entries = [
            BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::TextureView(&depth),
            },
            BindGroupEntry {
                binding: 2,
                resource: BindingResource::Sampler(&sampler),
            },
        ];
        let group = |pipe: &RenderPipeline, len| {
            device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipe.get_bind_group_layout(0),
                entries: &entries[..len],
            })
        };
        let write = group(&cast, 1);
        let read = group(&receive, 3);
        Self {
            depth,
            cast,
            write,
            receive,
            read,
        }
    }
    pub fn render(&self, encoder: &mut CommandEncoder, batches: &Batches) {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Key shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.cast);
        pass.set_bind_group(0, &self.write, &[]);
        batches.draw(&mut pass);
    }
}
