//! Shared CAD renderer. One pipeline owner per GPU device/target format.
#[cfg(all(
    target_arch = "wasm32",
    not(any(feature = "webgpu", feature = "webgl"))
))]
compile_error!("enable webgpu or webgl for a browser render target");
mod directional;
mod geometry;
pub use dioxus_viewport_core::render::{Counters, Metrics, Style, Writes};
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
#[cfg(all(target_arch = "wasm32", any(feature = "webgpu", feature = "webgl")))]
mod web;
#[cfg(all(target_arch = "wasm32", any(feature = "webgpu", feature = "webgl")))]
pub use web::Web;

use bytemuck::{Pod, Zeroable};
use dioxus_viewport_core::{Camera, Scene};
use geometry::{Batches, InstanceData};
use wgpu::*;

pub use dioxus_viewport_core::render::{Appearance, Targets};

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct View {
    transform: [f32; 16],
    selection: [u32; 4],
    flags: [u32; 4],
    lights: [f32; 4],
    eye: [f32; 4],
    plane: [f32; 4],
    key: [f32; 4],
    fill: [f32; 4],
    toward_eye: [f32; 4],
    stroke: [f32; 4],
}

impl View {
    fn new(camera: &Camera, style: Style) -> Self {
        Self {
            transform: camera.matrix,
            lights: [0.; 4],
            eye: [camera.eye[0], camera.eye[1], camera.eye[2], 0.],
            plane: [0.; 4],
            key: [-0.4, -0.5, 0.8, 0.],
            fill: [0.9, 0.4, 0.3, 0.],
            toward_eye: camera.light_vector([0., 0., 1.]),
            stroke: [0.; 4],
            selection: style
                .selected
                .map_or([0; 4], |h| [h.revision, h.part.0, h.instance.0, h.face.0]),
            flags: [
                style.selected.is_some() as u32,
                style.whole_part as u32,
                0,
                0,
            ],
        }
    }
}

const DEPTH: TextureFormat = TextureFormat::Depth24Plus;

pub struct Pipeline {
    solid: RenderPipeline,
    line: RenderPipeline,
    uniform: Buffer,
    group: BindGroup,
    batches: Batches,
    pending: Counters,
    metrics: Metrics,
    depth: Option<(u32, u32, TextureView)>,
    multisampled: Option<TextureView>,
    format: TextureFormat,
    samples: u32,
    appearance: Appearance,
    pixels_per_css: f32,
    floor: f32,
    sphere: [f32; 4],
    map: Option<directional::Map>,
    shadow: RenderPipeline,
}

impl Pipeline {
    /// Targets without guaranteed blending support use opaque, hard-edged strokes.
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        Self::with_samples(device, format, 1)
    }

    fn with_samples(device: &Device, format: TextureFormat, samples: u32) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("CAD mesh"),
            source: ShaderSource::Wgsl(include_str!("mesh.wgsl").into()),
        });
        let uniform = device.create_buffer(&BufferDescriptor {
            label: Some("view"),
            size: size_of::<View>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: uniform.size().try_into().ok(),
                },
                count: None,
            }],
        });
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &bindings,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&bindings],
            push_constant_ranges: &[],
        });
        let blendable = format
            .guaranteed_format_features(device.features())
            .flags
            .contains(TextureFormatFeatureFlags::BLENDABLE);
        let stroke = if blendable { "stroke" } else { "opaque_stroke" };
        let make = |entry, buffers: &[VertexBufferLayout<'_>]| {
            let edge = entry == "line";
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: PrimitiveState {
                    topology: if edge {
                        PrimitiveTopology::TriangleStrip
                    } else {
                        PrimitiveTopology::TriangleList
                    },
                    ..Default::default()
                },
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: entry == "vertex",
                    // Exact depth ties agree with Scene::pick: first solid wins.
                    depth_compare: if edge {
                        CompareFunction::LessEqual
                    } else {
                        CompareFunction::Less
                    },
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some(if edge { stroke } else { "fragment" }),
                    compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState {
                        format,
                        blend: (edge && blendable).then_some(BlendState::ALPHA_BLENDING),
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        let position = VertexBufferLayout {
            array_stride: 12,
            step_mode: VertexStepMode::Vertex,
            attributes: &vertex_attr_array![0=>Float32x3],
        };
        let solid = make(
            "vertex",
            &[
                position.clone(),
                InstanceData::LAYOUT,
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
            ],
        );
        let shadow = make("shadow", &[position, InstanceData::LAYOUT]);
        let line = make(
            "line",
            &[
                VertexBufferLayout {
                    array_stride: 24,
                    step_mode: VertexStepMode::Instance,
                    attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3],
                },
                InstanceData::EDGE_LAYOUT,
            ],
        );
        Self {
            solid,
            line,
            uniform,
            group,
            batches: Batches::default(),
            pending: Counters {
                uniforms: Writes {
                    allocations: 1,
                    ..Default::default()
                },
                ..Default::default()
            },
            metrics: Metrics::default(),
            depth: None,
            multisampled: None,
            samples,
            format,
            appearance: Appearance::default(),
            pixels_per_css: 1.,
            floor: 0.,
            sphere: [0., 0., 0., 1.],
            map: None,
            shadow,
        }
    }

    /// For comparisons, bypass cross-scene retention on subsequent uploads.
    pub fn set_uncached(&mut self, uncached: bool) {
        self.metrics.uncached = uncached;
    }

    /// Most recent submitted draw and cumulative counters for this pipeline.
    pub fn metrics(&self) -> Metrics {
        self.metrics
    }

    /// Returns payload bytes queued, excluding the per-frame view uniform.
    pub fn upload_scene(
        &mut self,
        device: &Device,
        queue: &Queue,
        scene: &Scene,
    ) -> Result<u64, String> {
        let (batches, delta) =
            geometry::upload(device, queue, scene, &self.batches, self.metrics.uncached)?;
        self.floor = scene.bounds()[0][2];
        let [lo, hi] = scene.bounds();
        let mut radius = 0.;
        for i in 0..3 {
            self.sphere[i] = (lo[i] + hi[i]) * 0.5;
            radius += (hi[i] - lo[i]).powi(2);
        }
        self.sphere[3] = (radius.sqrt() * 0.51).max(0.001);
        self.pending.add(delta);
        batches.metrics(&mut self.metrics);
        self.batches = batches;
        Ok(delta.geometry.bytes + delta.instances.bytes)
    }

    pub fn draw(
        &mut self,
        device: &Device,
        queue: &Queue,
        color: &TextureView,
        [w, h]: [u32; 2],
        camera: &Camera,
        style: Style,
    ) {
        if w == 0 || h == 0 {
            return;
        }
        if self.depth.as_ref().is_none_or(|d| (d.0, d.1) != (w, h)) {
            let depth = device.create_texture(&TextureDescriptor {
                label: Some("CAD depth"),
                size: Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: self.samples,
                dimension: TextureDimension::D2,
                format: DEPTH,
                usage: TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.depth = Some((w, h, depth.create_view(&Default::default())));
            self.multisampled = (self.samples > 1).then(|| {
                device
                    .create_texture(&TextureDescriptor {
                        label: Some("MSAA colour"),
                        size: Extent3d {
                            width: w,
                            height: h,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: self.samples,
                        dimension: TextureDimension::D2,
                        format: self.format,
                        usage: TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            });
        }
        let mut view = View::new(camera, style);
        let radius = 0.5 * self.appearance.edge_width * self.pixels_per_css;
        // A small screen-relative depth offset keeps the stroke centered on
        // slanted faces without moving the solid depth used for occlusion.
        let bias = (radius * camera.height / (h as f32 * camera.far)).clamp(0.000002, 0.001);
        view.stroke = [w as f32, h as f32, radius, bias];
        // Both Classic and fragment lighting produce linear RGB. sRGB
        // attachments perform this conversion in hardware.
        let encode = !self.format.is_srgb();
        view.eye[3] = f32::from(encode);
        let channel = |x: f64| {
            if encode {
                1.055 * x.powf(1. / 2.4) - 0.055
            } else {
                x
            }
        };
        if let Some(weights) = self.appearance.lights {
            view.flags[2] = 1;
            view.lights = weights.map(|v| v.clamp(0., 1.));
            if self.appearance.camera_light {
                view.key = camera.light_vector([-0.5, 0.7, 0.6]);
                view.fill = camera.light_vector([0.85, -0.25, 0.35]);
            }
            view.key[3] = self.appearance.specular.clamp(0., 1.);
        }
        view.plane[0] = self.floor;
        if let Some(z) = self.appearance.clip_z {
            view.flags[3] = 1;
            view.plane[1] = z;
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        if self.appearance.casts() {
            view.plane = self.sphere;
            let map = self.map.get_or_insert_with(|| {
                directional::Map::new(device, self.format, self.samples, &self.uniform)
            });
            map.render(&mut encoder, &self.batches);
        } else {
            self.map = None;
        }
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&view));
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("CAD"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: self.multisampled.as_ref().unwrap_or(color),
                    depth_slice: None,
                    resolve_target: self.multisampled.as_ref().map(|_| color),
                    ops: Operations {
                        load: LoadOp::Clear(Color {
                            r: channel(0.055),
                            g: channel(0.09),
                            b: channel(0.14),
                            a: 1.,
                        }),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.depth.as_ref().unwrap().2,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.group, &[]);
            // Projected silhouette is a backdrop and never owns depth.
            if self.appearance.shadow
                && self.map.is_none()
                && if view.toward_eye[3] == 0. {
                    view.toward_eye[2] > 0.
                } else {
                    camera.eye[2] > self.floor
                }
                && self.appearance.clip_z.is_none()
            {
                pass.set_pipeline(&self.shadow);
                self.batches.draw(&mut pass);
            }
            if let Some(map) = &self.map {
                pass.set_pipeline(&map.receive);
                pass.set_bind_group(0, &map.read, &[]);
            } else {
                pass.set_pipeline(&self.solid);
            }
            self.batches.draw(&mut pass);
            if style.edges {
                pass.set_pipeline(&self.line);
                pass.set_bind_group(0, &self.group, &[]);
                self.batches.draw_lines(&mut pass);
            }
        }
        queue.submit([encoder.finish()]);
        // Attribute the pipeline's one uniform allocation to its first draw.
        self.pending.uniforms.write(self.uniform.size(), false);
        self.metrics.frame = std::mem::take(&mut self.pending);
        self.metrics.total.add(self.metrics.frame);
    }
}
