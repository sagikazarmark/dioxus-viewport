//! Experimental WebGL2 renderer. Each mount owns its context and geometry.
#![cfg(target_arch = "wasm32")]

use dioxus_viewport_core::{
    Body, Camera, Packet, Scene,
    render::{Counters, Metrics, Streams, Style, Writes},
};
use std::{collections::HashMap, rc::Rc, sync::Arc};
use three_d::{
    Context, DepthTest, ElementBuffer, Mat3, Mat4, Program, RenderStates, Vec3, VertexBuffer,
    Viewport, WriteMask, context,
};
use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlContextAttributes, WebglLoseContext,
};

struct Geometry {
    positions: VertexBuffer<[f32; 3]>,
    normals: VertexBuffer<[f32; 3]>,
    faces: VertexBuffer<u32>,
    indices: ElementBuffer<u32>,
    lines: Option<VertexBuffer<[f32; 3]>>,
    bytes: u64,
}

impl Geometry {
    fn upload(ctx: &Context, mesh: &Packet, writes: &mut Writes) -> Result<Self, String> {
        let s = Streams::new(mesh)?;
        s.check(i32::MAX as u64)?;
        let start = writes.bytes;
        for bytes in [
            size_of_val(&*s.positions),
            size_of_val(&*s.normals),
            size_of_val(&*s.faces),
            size_of_val(&*s.triangles),
            size_of_val(&*s.lines),
        ] {
            if bytes != 0 {
                writes.write(bytes as u64, true);
            }
        }
        let geometry = Self {
            positions: VertexBuffer::new_with_data(ctx, &s.positions),
            normals: VertexBuffer::new_with_data(ctx, &s.normals),
            faces: VertexBuffer::new_with_data(ctx, &s.faces),
            indices: ElementBuffer::new_with_data(ctx, s.triangles.as_flattened()),
            lines: (!s.lines.is_empty())
                .then(|| VertexBuffer::new_with_data(ctx, s.lines.as_flattened())),
            bytes: writes.bytes - start,
        };
        ctx.error_check().map_err(|e| format!("mesh upload: {e}"))?;
        Ok(geometry)
    }
}

struct Canvas(Gl);

impl Drop for Canvas {
    fn drop(&mut self) {
        if let Ok(Some(ext)) = self.0.get_extension("WEBGL_lose_context") {
            ext.unchecked_into::<WebglLoseContext>().lose_context();
        }
    }
}

/// One WebGL2 context per canvas. Release buffers and programs before losing it.
pub struct Web {
    ctx: Context,
    solid: Program,
    edges: Program,
    geometry: HashMap<*const Packet, Rc<Geometry>>,
    // Each key stays alive through its body's Arc. Preserve draw order at equal depth.
    draws: Vec<(Body, Rc<Geometry>)>,
    pending: Counters,
    metrics: Metrics,
    canvas: Canvas,
}

impl Web {
    pub async fn with_fault_handler(
        canvas: HtmlCanvasElement,
        _report: impl Fn(String) + 'static,
    ) -> Result<Self, String> {
        Self::new(canvas).await
    }

    pub async fn new(canvas: HtmlCanvasElement) -> Result<Self, String> {
        let options = WebGlContextAttributes::new();
        options.set_antialias(false);
        options.set_alpha(false);
        options.set_depth(true);
        let canvas = Canvas(
            canvas
                .get_context_with_context_options("webgl2", &options)
                .map_err(|_| "WebGL2 context creation failed")?
                .ok_or("WebGL2 unavailable")?
                .unchecked_into(),
        );
        let gl = context::Context::from_webgl2_context(canvas.0.clone());
        let ctx = Context::from_gl_context(gl.into()).map_err(|e| e.to_string())?;
        let shader = |prefix: &str| {
            Program::from_source(
                &ctx,
                &format!("{prefix}{}", include_str!("mesh.vert")),
                "in vec3 rgb; out vec4 color; void main() { color = vec4(rgb, 1.0); }",
            )
            .map_err(|e| format!("three-d shader: {e}"))
        };
        Ok(Self {
            solid: shader("")?,
            edges: shader("#define EDGES\n")?,
            ctx,
            geometry: HashMap::new(),
            draws: Vec::new(),
            pending: Counters::default(),
            metrics: Metrics::default(),
            canvas,
        })
    }

    pub fn diagnostics(&self) -> String {
        "WebGL2 (three-d, experimental)".into()
    }

    pub fn appearance(
        &mut self,
        settings: dioxus_viewport_core::render::Appearance,
        css: [f64; 2],
        dpr: f64,
    ) -> dioxus_viewport_core::render::Targets {
        settings.targets(css, dpr, 4096, false)
    }

    pub fn set_uncached(&mut self, uncached: bool) {
        self.metrics.uncached = uncached;
    }

    pub fn metrics(&self) -> Metrics {
        self.metrics
    }

    fn check(&self) -> Result<(), String> {
        if self.canvas.0.is_context_lost() {
            return Err("WebGL2 context lost; remount viewport".into());
        }
        Ok(())
    }

    pub fn upload_scene(&mut self, scene: &Scene) -> Result<u64, String> {
        self.check()?;
        let mut delta = Counters::default();
        let mut next = HashMap::new();
        let mut draws = Vec::new();
        for body in scene.bodies().iter().filter(|b| b.visible) {
            let key = Arc::as_ptr(&body.mesh);
            let geometry = match next.entry(key) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    if !self.metrics.uncached
                        && let Some(old) = self.geometry.get(&key)
                    {
                        delta.hits += 1;
                        e.insert(old.clone())
                    } else {
                        delta.misses += 1;
                        e.insert(Rc::new(Geometry::upload(
                            &self.ctx,
                            &body.mesh,
                            &mut delta.geometry,
                        )?))
                    }
                }
            };
            draws.push((body.clone(), geometry.clone()));
        }
        self.check()?;
        delta.evictions = self.geometry.len() as u64 - delta.hits;
        self.pending.add(delta);
        self.metrics.entries = next.len();
        self.metrics.resident_bytes = next.values().map(|g| g.bytes).sum();
        self.geometry = next;
        self.draws = draws;
        Ok(delta.geometry.bytes)
    }

    pub fn draw(&mut self, w: u32, h: u32, camera: &Camera, style: Style) -> Result<(), String> {
        self.check()?;
        let gl = &self.canvas.0;
        if gl.drawing_buffer_width() as u32 != w || gl.drawing_buffer_height() as u32 != h {
            return Err(format!("WebGL2 cannot allocate a {w}×{h} canvas"));
        }
        let viewport = Viewport::new_at_origo(w, h);
        let mut states = RenderStates {
            depth_test: DepthTest::Less,
            ..Default::default()
        };
        gl.depth_mask(true);
        // sRGB encoding of the shared linear background (0.055, 0.09, 0.14).
        gl.clear_color(0.2601, 0.3318, 0.4100, 1.);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
        let columns: [[f32; 4]; 4] = camera.matrix.as_chunks::<4>().0.try_into().unwrap();
        let transform = Mat4::from(columns);
        let writes = &mut self.pending.uniforms;
        let p = &self.solid;
        p.use_uniform("transform", transform);
        writes.write(64, false);
        for (body, g) in &self.draws {
            let hit = style.selected.filter(|hit| {
                hit.revision == body.mesh.revision
                    && hit.part == body.part
                    && hit.instance == body.instance
            });
            pose(p, body, writes);
            p.use_uniform("base", Vec3::from(body.color));
            p.use_uniform(
                "mode",
                if hit.is_none() {
                    0i32
                } else if style.whole_part {
                    2
                } else {
                    1
                },
            );
            p.use_uniform("selectedFace", hit.map_or(0, |h| h.face.0));
            for bytes in [12, 4, 4] {
                writes.write(bytes, false);
            }
            p.use_vertex_attribute("position", &g.positions);
            p.use_vertex_attribute("normal", &g.normals);
            p.use_vertex_attribute("face", &g.faces);
            p.draw_elements(states, viewport, &g.indices);
        }
        if style.edges {
            states.depth_test = DepthTest::LessOrEqual;
            states.write_mask = WriteMask::COLOR;
            let p = &self.edges;
            p.use_uniform("transform", transform);
            writes.write(64, false);
            for (body, g) in &self.draws {
                if let Some(lines) = &g.lines {
                    pose(p, body, writes);
                    p.use_vertex_attribute("position", lines);
                    p.draw_with(states, viewport, || {
                        gl.draw_arrays(Gl::LINES, 0, lines.vertex_count() as i32);
                    });
                }
            }
        }
        self.check()?;
        self.metrics.frame = std::mem::take(&mut self.pending);
        self.metrics.total.add(self.metrics.frame);
        Ok(())
    }
}

fn pose(p: &Program, body: &Body, writes: &mut Writes) {
    p.use_uniform("rotation", Mat3::from(body.rotation));
    p.use_uniform("translation", Vec3::from(body.translation));
    writes.write(36, false);
    writes.write(12, false);
}
