use super::{Pipeline, Style};
use dioxus_viewport_core::{Camera, Scene};
use gloo_events::EventListener;
use js_sys::{Function, Promise, Reflect};
use std::rc::{Rc, Weak};
use std::sync::{Arc, OnceLock};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{EventTarget, HtmlCanvasElement, WebGl2RenderingContext};
use wgpu::*;

type Fault = Arc<OnceLock<String>>;

pub struct Web {
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    pipe: Pipeline,
    supports_msaa: bool,
    queue: Queue,
    device: Device,
    diagnostics: String,
    fault: Fault,
    _notify: Rc<dyn Fn(String)>,
    // Drop after wgpu releases its GL resources.
    context: Context,
}

enum Context {
    Gl(WebGl2RenderingContext),
    Gpu {
        ctx: JsValue,
        _error: Option<EventListener>,
    },
}

fn get(obj: &JsValue, name: &str) -> JsValue {
    Reflect::get(obj, &name.into()).unwrap_or_default()
}

fn call(obj: &JsValue, name: &str) -> Option<JsValue> {
    get(obj, name).dyn_into::<Function>().ok()?.call0(obj).ok()
}

// Linux WPE can present the previous frame on an idle, single-sample canvas
// even when its UA claims macOS Safari. Restrict buffer retention
// to the observed Linux WebKit signature; the first getContext fixes the flags.
fn prepare_linux_webkit_gl(canvas: &HtmlCanvasElement) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let nav = window.navigator();
    if !nav.platform().is_ok_and(|s| s.starts_with("Linux"))
        || get(&nav, "vendor").as_string().as_deref() != Some("Apple Computer, Inc.")
    {
        return;
    }

    let options = js_sys::Object::new();
    for (name, value) in [("antialias", false), ("preserveDrawingBuffer", true)] {
        if !Reflect::set(&options, &name.into(), &value.into()).unwrap_or(false) {
            return;
        }
    }
    // wgpu reuses this context. If creation fails or returns null, let wgpu
    // try its usual options and report any failure through the normal path.
    let _ = canvas.get_context_with_context_options("webgl2", &options);
}

impl Drop for Context {
    fn drop(&mut self) {
        match self {
            Self::Gl(gl) => {
                if let Ok(Some(ext)) = gl.get_extension("WEBGL_lose_context") {
                    call(&ext, "loseContext");
                }
            }
            Self::Gpu { ctx, .. } => {
                call(ctx, "unconfigure");
            }
        }
    }
}

// wgpu 26 returns an empty WebGPU adapter name. Inspect the *configured*
// device instead of requesting a second, possibly different, adapter.
fn watch_gpu(ctx: JsValue, fault: Fault, notify: Weak<dyn Fn(String)>) -> (Context, String) {
    let Some(config) = call(&ctx, "getConfiguration") else {
        let _ = fault.set("WebGPU loss monitoring unavailable; use a WebGL2 build".into());
        return (
            Context::Gpu { ctx, _error: None },
            "adapter info and loss promise unavailable".into(),
        );
    };
    let gpu = get(&config, "device");
    let error = gpu.dyn_ref::<EventTarget>().map(|target| {
        let fault = fault.clone();
        let notify = notify.clone();
        EventListener::new(target, "uncapturederror", move |event| {
            let message = get(&get(event, "error"), "message")
                .as_string()
                .unwrap_or_default();
            let message = format!("WebGPU error: {message}");
            if fault.set(message.clone()).is_ok()
                && let Some(report) = notify.upgrade()
            {
                report(message);
            }
        })
    });
    if error.is_none() {
        let _ = fault.set("WebGPU error monitoring unavailable; use a WebGL2 build".into());
    }
    if let Ok(lost) = get(&gpu, "lost").dyn_into::<Promise>() {
        spawn_local(async move {
            if let Ok(info) = JsFuture::from(lost).await {
                let message = get(&info, "message").as_string().unwrap_or_default();
                let message = format!("WebGPU device lost: {message}");
                if fault.set(message.clone()).is_ok()
                    && let Some(report) = notify.upgrade()
                {
                    report(message);
                }
            }
        });
    } else {
        let _ = fault.set("WebGPU loss monitoring unavailable; use a WebGL2 build".into());
    }
    let info = get(&gpu, "adapterInfo");
    let fields = ["vendor", "architecture", "device", "description"]
        .into_iter()
        .filter_map(|k| get(&info, k).as_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    let name = if fields.is_empty() {
        "adapter undisclosed".into()
    } else {
        fields.join(" ")
    };
    (Context::Gpu { ctx, _error: error }, name)
}

struct Connected {
    surface: Surface<'static>,
    adapter: Adapter,
    device: Device,
    queue: Queue,
}

impl Web {
    pub async fn new(canvas: HtmlCanvasElement) -> Result<Self, String> {
        Self::with_fault_handler(canvas, |_| {}).await
    }

    /// Also surface asynchronous WebGPU failures while idle. The loss
    /// promise holds only a weak reference to the mount's callback.
    pub async fn with_fault_handler(
        canvas: HtmlCanvasElement,
        report: impl Fn(String) + 'static,
    ) -> Result<Self, String> {
        let notify: Rc<dyn Fn(String)> = Rc::new(report);
        let mut fallback = String::new();
        if cfg!(feature = "webgpu") {
            match Self::connect(&canvas, false).await {
                Ok(gpu) => return Self::configure(&canvas, gpu, notify).await,
                Err(e) if cfg!(feature = "webgl") => {
                    fallback = format!("; fallback after WebGPU: {e}")
                }
                Err(e) => {
                    return Err(format!(
                        "WebGPU unavailable: {e}; use HTTPS/localhost or a WebGL2 build"
                    ));
                }
            }
        }
        let gl = Self::connect(&canvas, true).await.map_err(|e| {
            format!("WebGL2 unavailable: {e}{fallback}; check browser graphics support")
        })?;
        let mut web = Self::configure(&canvas, gl, notify).await?;
        web.diagnostics.push_str(&fallback);
        Ok(web)
    }

    async fn connect(canvas: &HtmlCanvasElement, gl: bool) -> Result<Connected, String> {
        if !gl && !get(&web_sys::window().ok_or("no window")?.navigator(), "gpu").is_object() {
            return Err("navigator.gpu missing".into());
        }
        let instance = Instance::new(&InstanceDescriptor {
            backends: if gl {
                Backends::GL
            } else {
                Backends::BROWSER_WEBGPU
            },
            ..Default::default()
        });
        let surface = || {
            instance
                .create_surface(SurfaceTarget::Canvas(canvas.clone()))
                .map_err(|e| format!("canvas: {e}"))
        };
        // Only WebGL requires a surface to find an adapter. Defer WebGPU
        // getContext until both asynchronous requests have succeeded.
        let compatible = if gl {
            prepare_linux_webkit_gl(canvas);
            Some(surface()?)
        } else {
            None
        };
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: compatible.as_ref(),
                ..Default::default()
            })
            .await
            .map_err(|e| format!("adapter: {e}"))?;
        let limits = if gl {
            Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
        } else {
            Limits::default()
        };
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                required_limits: limits,
                ..Default::default()
            })
            .await
            .map_err(|e| format!("device: {e}"))?;
        let surface = match compatible {
            Some(s) => s,
            None => surface().inspect_err(|_| device.destroy())?,
        };
        Ok(Connected {
            surface,
            adapter,
            device,
            queue,
        })
    }

    // getContext succeeded. Switching backend now requires a fresh canvas.
    async fn configure(
        canvas: &HtmlCanvasElement,
        gpu: Connected,
        notify: Rc<dyn Fn(String)>,
    ) -> Result<Self, String> {
        let Connected {
            surface,
            adapter,
            device,
            queue,
        } = gpu;
        let info = adapter.get_info();
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .ok_or("no canvas format")?;
        let fault = Fault::default();
        if info.backend == Backend::Gl {
            // Use the shader's WebGPU color encoding so WebGL2 can resolve
            // MSAA in RGBA8 and present without wgpu's fullscreen sRGB pass.
            if surface
                .get_capabilities(&adapter)
                .formats
                .contains(&TextureFormat::Rgba8Unorm)
            {
                config.format = TextureFormat::Rgba8Unorm;
            }
            let fault = fault.clone();
            device.on_uncaptured_error(Box::new(move |e| {
                let _ = fault.set(format!("GPU: {e}"));
            }));
        }
        device.push_error_scope(ErrorFilter::OutOfMemory);
        device.push_error_scope(ErrorFilter::Validation);
        let flags = |format| adapter.get_texture_format_features(format).flags;
        let supports_msaa = flags(config.format).contains(
            TextureFormatFeatureFlags::MULTISAMPLE_X4
                | TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE,
        ) && flags(super::DEPTH)
            .contains(TextureFormatFeatureFlags::MULTISAMPLE_X4);
        // Avoid rebuilding all pipelines on the first default frame.
        let samples = super::Appearance::default().sample_count(supports_msaa);
        let pipe = Pipeline::with_samples(&device, config.format, samples);
        surface.configure(&device, &config);
        let (context, name, adapter) = match info.backend {
            Backend::Gl => {
                let context = canvas
                    .get_context("webgl2")
                    .ok()
                    .flatten()
                    .ok_or("missing WebGL2 context")?;
                (
                    Context::Gl(context.unchecked_into()),
                    "WebGL2",
                    format!("{} {}", info.name, info.driver_info),
                )
            }
            Backend::BrowserWebGpu => {
                let context = canvas
                    .get_context("webgpu")
                    .ok()
                    .flatten()
                    .ok_or("missing WebGPU context")?;
                let (context, adapter) =
                    watch_gpu(context.into(), fault.clone(), Rc::downgrade(&notify));
                (context, "WebGPU", adapter)
            }
            other => return Err(format!("unexpected adapter: {other:?}")),
        };
        let diagnostics = format!(
            "{name} ({:?}); adapter: {adapter}; {:?}; max 2D {}",
            info.backend,
            config.format,
            device.limits().max_texture_dimension_2d
        );
        let web = Self {
            surface,
            config,
            device,
            queue,
            pipe,
            supports_msaa,
            diagnostics,
            fault,
            _notify: notify,
            context,
        };
        let validation = web.device.pop_error_scope().await;
        let allocation = web.device.pop_error_scope().await;
        if let Some(e) = validation.or(allocation) {
            return Err(format!("pipeline: {e}; remount on a fresh canvas"));
        }
        web.check()?;
        Ok(web)
    }

    pub fn diagnostics(&self) -> String {
        self.diagnostics.clone()
    }

    pub fn appearance(
        &mut self,
        settings: super::Appearance,
        css: [f64; 2],
        dpr: f64,
    ) -> super::Targets {
        let targets = settings.targets(
            css,
            dpr,
            self.device.limits().max_texture_dimension_2d,
            self.supports_msaa,
        );
        if targets.pixels.contains(&0) {
            self.pipe.depth = None;
            self.pipe.multisampled = None;
            self.pipe.map = None;
            if self.config.width != 1 || self.config.height != 1 {
                self.config.width = 1;
                self.config.height = 1;
                self.surface.configure(&self.device, &self.config);
            }
            return targets;
        }
        let samples = targets.samples;
        if samples != self.pipe.samples {
            let mut next = Pipeline::with_samples(&self.device, self.config.format, samples);
            next.batches = std::mem::take(&mut self.pipe.batches);
            next.pending = self.pipe.pending;
            next.metrics = self.pipe.metrics;
            next.pending.uniforms.allocations += 1;
            next.floor = self.pipe.floor;
            next.sphere = self.pipe.sphere;
            self.pipe = next;
        }
        self.pipe.appearance = settings;
        // Include supersampling and any device or budget limits, not just DPR.
        self.pipe.pixels_per_css = (f64::from(targets.pixels[1]) / css[1].max(1.)) as f32;
        targets
    }

    pub fn set_uncached(&mut self, uncached: bool) {
        self.pipe.set_uncached(uncached);
    }

    pub fn metrics(&self) -> super::Metrics {
        self.pipe.metrics()
    }

    fn check(&self) -> Result<(), String> {
        if let Context::Gl(gl) = &self.context
            && gl.is_context_lost()
        {
            return Err("WebGL2 context lost; remount viewport".into());
        }
        if let Some(error) = self.fault.get() {
            return Err(format!("{error}; remount viewport"));
        }
        Ok(())
    }

    pub fn upload_scene(&mut self, scene: &Scene) -> Result<u64, String> {
        self.check()?;
        let bytes = self.pipe.upload_scene(&self.device, &self.queue, scene)?;
        self.check()?;
        Ok(bytes)
    }

    pub fn draw(&mut self, w: u32, h: u32, camera: &Camera, style: Style) -> Result<(), String> {
        self.check()?;
        if w == 0 || h == 0 {
            return Ok(());
        }
        let max = self.device.limits().max_texture_dimension_2d;
        if w.max(h) > max {
            return Err(format!(
                "Canvas {w}×{h} exceeds GPU limit {max}; reduce viewport size"
            ));
        }
        if w != self.config.width || h != self.config.height {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.device, &self.config);
        }
        let frame = self
            .surface
            .get_current_texture()
            .or_else(|e| match e {
                SurfaceError::Lost | SurfaceError::Outdated => {
                    self.surface.configure(&self.device, &self.config);
                    self.surface.get_current_texture()
                }
                _ => Err(e),
            })
            .map_err(|e| format!("Surface: {e}; remount viewport"))?;
        self.pipe.draw(
            &self.device,
            &self.queue,
            &frame.texture.create_view(&Default::default()),
            [w, h],
            camera,
            style,
        );
        frame.present();
        self.check()
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        self.device.destroy();
    }
}
