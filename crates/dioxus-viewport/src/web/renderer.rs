use super::{Camera, HtmlCanvasElement, Metrics, Scene, Style};
use crate::{Appearance, Targets};

/// Renderer for a single canvas. The default is wgpu when available.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// Uses the enabled wgpu backends, preferring WebGPU over WebGL2.
    #[cfg(any(feature = "webgpu", feature = "webgl"))]
    #[default]
    Wgpu,
    /// Experimental WebGL2 renderer with a smaller feature set.
    #[cfg(feature = "three-d")]
    #[cfg_attr(not(any(feature = "webgpu", feature = "webgl")), default)]
    ThreeD,
}

pub(super) enum Web {
    #[cfg(any(feature = "webgpu", feature = "webgl"))]
    Wgpu(Box<dioxus_viewport_wgpu::Web>),
    #[cfg(feature = "three-d")]
    ThreeD(Box<dioxus_viewport_three_d::Web>),
}

// Keep the concrete renderer crates independently usable, with no Dioxus
// dependency. Both implement the same small set of surface operations.
macro_rules! delegate {
    ($this:ident, $method:ident $(, $arg:ident)*) => {
        match $this {
            #[cfg(any(feature = "webgpu", feature = "webgl"))]
            Web::Wgpu(gpu) => gpu.$method($($arg),*),
            #[cfg(feature = "three-d")]
            Web::ThreeD(gpu) => gpu.$method($($arg),*),
        }
    };
}

impl Web {
    pub(super) async fn new(
        renderer: Renderer,
        canvas: HtmlCanvasElement,
        report: impl Fn(String) + 'static,
    ) -> Result<Self, String> {
        Ok(match renderer {
            #[cfg(any(feature = "webgpu", feature = "webgl"))]
            Renderer::Wgpu => Self::Wgpu(Box::new(
                dioxus_viewport_wgpu::Web::with_fault_handler(canvas, report).await?,
            )),
            #[cfg(feature = "three-d")]
            Renderer::ThreeD => Self::ThreeD(Box::new(
                dioxus_viewport_three_d::Web::with_fault_handler(canvas, report).await?,
            )),
        })
    }

    pub(super) fn set_uncached(&mut self, value: bool) {
        delegate!(self, set_uncached, value)
    }

    pub(super) fn diagnostics(&self) -> String {
        delegate!(self, diagnostics)
    }

    pub(super) fn appearance(&mut self, settings: Appearance, css: [f64; 2], dpr: f64) -> Targets {
        delegate!(self, appearance, settings, css, dpr)
    }

    pub(super) fn upload_scene(&mut self, scene: &Scene) -> Result<u64, String> {
        delegate!(self, upload_scene, scene)
    }

    pub(super) fn draw(
        &mut self,
        w: u32,
        h: u32,
        camera: &Camera,
        style: Style,
    ) -> Result<(), String> {
        delegate!(self, draw, w, h, camera, style)
    }

    pub(super) fn metrics(&self) -> Metrics {
        delegate!(self, metrics)
    }
}
