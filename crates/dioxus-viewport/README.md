# dioxus-viewport

[![crates.io](https://img.shields.io/crates/v/dioxus-viewport?style=flat-square)](https://crates.io/crates/dioxus-viewport)
[![docs.rs](https://img.shields.io/docsrs/dioxus-viewport?style=flat-square)](https://docs.rs/dioxus-viewport)
[![Rust version](https://img.shields.io/crates/msrv/dioxus-viewport?style=flat-square)](https://crates.io/crates/dioxus-viewport)

**Display indexed meshes in Dioxus Web and share camera, selection and editing controls across canvases.**

Part of [Dioxus Viewport](https://github.com/sagikazarmark/dioxus-viewport).

## Quick start

Use Rust 1.97 or later with the `wasm32-unknown-unknown` target, the Dioxus
CLI and a browser with WebGPU or WebGL2. In a new binary crate, run:

```bash
cargo add dioxus --no-default-features --features minimal,web
cargo add dioxus-viewport
```

Copy the [triangle example](https://github.com/sagikazarmark/dioxus-viewport/blob/v0.1.0/crates/dioxus-viewport/examples/triangle.rs)
into `src/main.rs`, then run:

```bash
dx serve --platform web
```

Open the local URL and click the triangle to highlight it. The example uses
`Mesh::indexed` and `Scene::try_single` to build `Geometry` once in `use_hook`.
Give the parent a definite height so the canvas has space to fill.

## Examples

- [Linked viewer](https://dioxus-viewport-demo.dioxus.cc/linked) — Select a face in three views and move a part.
- [Renderer comparison](https://dioxus-viewport-demo.dioxus.cc/renderers) — Share a camera between wgpu and three-d.

## Feature flags

| Feature | Default | Description |
|---|:---:|---|
| `webgpu` | ✅ | Prefer WebGPU through wgpu over HTTPS or on localhost |
| `webgl` | ✅ | Use WebGL2 through wgpu, including fallback during WebGPU acquisition |
| `three-d` | | Add the experimental three-d WebGL2 renderer |
| `stl` | | Enable `Mesh::binary_stl` through the core crate |

With `--no-default-features`, enable at least one renderer on `wasm32`.
With only `three-d`, the component selects it automatically. With both
renderers, set `renderer: Renderer::ThreeD` to override `Renderer::Wgpu`.
Give the component a new key when switching renderers.

## Platform support

`Viewport` requires Dioxus Web. Native builds expose data types and controls
without a canvas. The default renderer falls back to WebGL2 if it cannot
acquire a WebGPU adapter or device. After connection, initialization fails
if `GPUCanvasContext.getConfiguration`, device error events or the device
loss promise are unavailable. For those browsers, use WebGL2 alone:

```bash
cargo add dioxus-viewport --no-default-features --features webgl
```

## Compatibility

The component pins Dioxus 0.7.10. The workspace uses Rust 1.100.1 and
`wasm-bindgen-cli` 0.2.130 to match `wasm-bindgen`.

## Linked views

`Geometry` compares `Rc<Scene>` identity. Reuse it across renders so camera
and selection changes redraw without uploading the geometry. Supply `camera`
or `selection` to share the host's writable signal. Filtered views skip an
absent hit without resetting the host. Clear hits on model replacement.

Ready views with work queued for the same camera submit in one animation
callback before the host receives their frame reports. Read `Frame.pose`
for the submitted pose: the signal may already hold the next pose.
`Pose::fit` preserves orientation; `Pose::oriented` resets to a preset.

Give each canvas a distinct `label`. Tab to focus, use the arrows to orbit,
Shift and arrows to pan, plus/minus to zoom, F to fit, and Home to restore
the initial orientation. Two touch contacts pan and pinch. Set
`wheel_zoom: false` to leave wheel handling to a scrolling page. Control/Meta wheel
remains available for browser zoom.

## Inspection and editing

Set `mesh.edges = mesh.feature_edges()` before sharing a mesh to show
boundaries and sharp creases. For isolation, build a scene of retained
bodies. `ghost` draws up to 4096 explicit feature edges from context bodies
as a dashed overlay. Keep the original scene for export and undo.

Supply `dimensions: Vec<Dimension>` in world coordinates. Only editable
labels with `ondimension` accept clicks, forwarding the host's ID. Use a
new ID when the edit target changes and validate the model revision before
editing. `onhover` performs synchronous picking. Capture or a display scale
change can report `None`; clear only the readout from that source.

Pass `Gizmo` and `onmanipulate` together. On `Manipulation::Begin` capture
the base pose and lock linked views. Apply each `Move` total to that base.
Commit once on `End`, restore on `Cancel`, then unlock. Deltas use world
millimetres or right-handed degrees about the starting axis. Escape, resize,
blur, or lost capture can cancel a gesture. A cancellation during a callback
is delivered after it returns. Nearly end-on handles disappear, so provide
keyboard or numeric controls as well.

## Display and diagnostics

With `show_edges: true`, wgpu draws antialiased feature edges in screen space.
Set `Appearance.edge_width` in CSS pixels (0.25–8, default 1). The stroke
scales with the actual backing resolution, so a one-pixel stroke covers two
device pixels on a 2× display. Try **Wide edges** in the [lighting and
antialiasing demo](https://dioxus-viewport-demo.dioxus.cc/appearance).

`scale` multiplies the device pixel ratio (0.5–1.5, default 1.0). Set `views`
to the number of canvases sharing `budget_mib`. By default `msaa: true`
requests four samples for mesh silhouettes. If unsupported or too expensive
at native resolution, the viewport uses one sample (8 instead of 36 bytes
per pixel). Feature edges still receive antialiasing. Check `frame.samples`,
`frame.pixels`, `frame.targets.requested` and `frame.targets.limit` in
`onframe` to see the actual settings. If the resolution was reduced,
`limit` explains why. `frame.targets.unsupported` separately reports
whether the backend lacks support for the requested MSAA.

Directional shadows require fragment lighting and an unclipped model and
use 4 MiB per active view. The experimental three-d backend uses one sample.

`clip_z` discards fragments above a world height, hides annotations and
context, and disables picking. `inspection_only` disables picking independently.
These display options leave the scene unchanged.

`onready` reports the backend. `onframe` reports CPU submission time, CSS
and backing dimensions, actual samples, and gesture state. Call
`Pacing::submit` once per submitted frame per surface and reset on visibility
change. `onerror` reports surface failures. Retry creates a fresh canvas;
reduced retry requests half scale with MSAA and shadows disabled. Remount
to clear that override.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
