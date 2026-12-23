# Dioxus Viewport

Interactive indexed triangles for Dioxus Web 0.7.10. See `examples/triangle.rs`
for a complete app. Give the parent a definite height. Use `prelude::*`,
create `Mesh::indexed(positions, triangles, normals)?`, then wrap
`Scene::try_single(mesh)?` in `Geometry::from` once per scene change.
WebGPU with WebGL2 fallback during acquisition is the default. After a
WebGPU connection, missing `GPUCanvasContext.getConfiguration`, device
error events or the loss promise will fail initialization. Build with
`default-features = false, features = ["webgl"]` for those browsers.
Disable defaults to choose
`webgpu`, `webgl` or `three-d` alone. At least one is required for wasm32.
With default features plus `three-d`, use `renderer: Renderer::ThreeD`
for a WebGL2 canvas next to `Renderer::Wgpu`. Give the component a new key
when switching renderers. With only `three-d`, it is selected automatically.
Enable `stl` for binary STL import. Native builds expose data types only.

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

On the wgpu path, `Appearance` controls the backing scale, lighting, and
antialiasing. Set `views` to the number of canvases sharing `budget_mib`.
`scale` multiplies the device pixel ratio (0.5–1.5). `msaa: true` requests
four samples. Directional shadows require fragment lighting and an unclipped
model and use 4 MiB per active view. The experimental three-d backend uses
its own shaders and sample behavior.

`clip_z` discards fragments above a world height, hides annotations and
context, and disables picking. `inspection_only` disables picking independently.
These display options leave the scene unchanged.

`onready` reports the backend. `onframe` reports CPU submission time, CSS
and backing dimensions, actual samples, and gesture state. Call
`Pacing::submit` once per submitted frame per surface and reset on visibility
change. `onerror` reports surface failures. Retry creates a fresh canvas;
reduced retry requests half scale with MSAA and shadows disabled. Remount
to clear that override.

## Installation

For local use install Rust 1.100.1 with wasm32-unknown-unknown, Dioxus CLI
0.7.10 and wasm-bindgen-cli 0.2.130. The declared Rust floor is 1.97.
To install from a registry containing the four packages:

```console
cargo add dioxus@=0.7.10 --no-default-features --features minimal,web
cargo add dioxus-viewport
```

Copy the example into `src/main.rs` and check with
`cargo check --target wasm32-unknown-unknown`.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
