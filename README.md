# Dioxus Viewport

[![CI](https://img.shields.io/github/actions/workflow/status/sagikazarmark/dioxus-viewport/ci.yaml?branch=main&style=flat-square&label=CI)](https://github.com/sagikazarmark/dioxus-viewport/actions/workflows/ci.yaml)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/projects/github.com/sagikazarmark/dioxus-viewport/badge?style=flat-square)](https://securityscorecards.dev/viewer/?uri=github.com/sagikazarmark/dioxus-viewport)

**Interactive 3D views for [Dioxus](https://dioxuslabs.com) Web. Orbit a
model, select a face, and move parts across linked views.**

Dioxus Viewport displays indexed triangle meshes in a browser canvas. Start
with a single `Viewport` or share camera and selection signals between
canvases. You can also use the scene and rendering packages independently
of Dioxus.

| Package | What it does |
| --- | --- |
| [`dioxus-viewport`](crates/dioxus-viewport/README.md) | Provides the Dioxus Web component, camera controls, selection, overlays, and transform handles. |
| [`dioxus-viewport-core`](crates/dioxus-viewport-core/README.md) | Validates meshes, places instances, fits cameras, and accelerates ray picking on native and WebAssembly targets. |
| [`dioxus-viewport-wgpu`](crates/dioxus-viewport-wgpu/README.md) | Caches geometry and renders to a browser canvas or a texture supplied by a native wgpu application. |
| [`dioxus-viewport-three-d`](crates/dioxus-viewport-three-d/README.md) | Provides an experimental WebGL2 renderer using three-d. |

## Features

- **Navigation:** orbit, pan, and zoom with a pointer, touch, or keyboard.
  Switch between orthographic and perspective views or jump to one of 26
  orientations with `OrientationCube`.
- **Linked views:** share a camera to compare renderers side by side, or
  share only the selection to inspect the same face from different angles.
- **Assemblies:** reuse one mesh across multiple instances with independent
  transforms, colors, and visibility. Reposition parts without rebuilding
  their triangle indexes.
- **Inspection:** highlight faces, show feature edges, measure between
  surface hits, and display grids, markers, and dimensions. Enable the
  `stl` feature to read binary STL files.
- **Manipulation:** translate and rotate parts with handles. Optional
  snapping rounds movement to 1 mm or 15°. The application controls
  editing, cancellation, and undo.

## Status

The four packages are released together. Version `0.0.0` is reserved for
initial registration. The component targets Dioxus Web 0.7.10. Native
applications can use the scene core and wgpu pipeline directly.

The default renderer tries WebGPU first and falls back to WebGL2 if it
cannot acquire an adapter or device. WebGPU requires HTTPS or localhost.
See the [renderer comparison](COMPARISON.md) for the differences between
the two WebGL2 implementations.

## Quick Start

In a Dioxus Web application next to this checkout, add these dependencies
to `Cargo.toml`:

```toml
[dependencies]
dioxus = { version = "=0.7.10", default-features = false, features = ["minimal", "web"] }
dioxus-viewport = { path = "../dioxus-viewport/crates/dioxus-viewport" }
```

Create a triangle once with `use_hook` and give its parent a height. The
viewport fills the available space.

```rust
use dioxus::prelude::*;
use dioxus_viewport::prelude::*;

fn main() {
    dioxus::web::launch::launch_cfg(app, Default::default());
}

fn app() -> Element {
    let geometry = use_hook(|| {
        let mesh = Mesh::indexed(
            vec![[0., 0., 0.], [3., 0., 0.], [1., 2., 0.]],
            vec![[0, 1, 2]],
            vec![[0., 0., 1.]; 3],
        )
        .expect("valid triangle");
        Geometry::from(Scene::try_single(mesh).expect("valid scene"))
    });

    rsx! {
        div { style: "height: 80vh",
            Viewport { mesh: geometry }
        }
    }
}
```

Run `dx serve --platform web` with the `wasm32-unknown-unknown` target
installed. Drag to orbit, Shift-drag to pan, and scroll to zoom. Click the
triangle to select it or empty space to clear the selection. With the
canvas focused, press **F** to fit the model or **Home** to reset the view.

See the [complete triangle example](crates/dioxus-viewport/examples/triangle.rs)
for a `main.rs` that also builds on a native target.

## Working with Scenes

`Mesh::indexed` takes positions, counterclockwise triangle indices, and one
unit normal per vertex. Coordinates are right-handed, Z up, in millimetres.
Face IDs start at zero in triangle order. Use `Mesh::new` to assign the
same face ID to several triangles so they highlight together.

Keep the same `Geometry` while the scene is unchanged. For assemblies, give
each `Body` a unique `InstanceId` and share an `Arc<Mesh>` between copies.
`Scene::reposition` takes absolute poses in body order, including hidden
instances. See the [exploded assembly](demo/src/examples/assembly.rs).

Omit `camera` and `selection` for local state, or pass a `Signal<Pose>` and
a `Signal<Option<Hit>>` to control them independently. When replacing a
model, validate the new scene before displaying it and clear stale hits.
The [linked viewer](demo/src/examples/viewer.rs) shows how to coordinate
selection, inspection tools, and edits across three views.

## Rendering

To select a single backend, disable default features and enable `webgpu`,
`webgl`, or `three-d`. To use both renderers in one app, keep the defaults,
enable `three-d`, and set `renderer: Renderer::ThreeD` on the second view.
Give the component a new key when switching renderers on a mounted canvas.

On the wgpu path, `Appearance` controls lighting, resolution, multisampling,
and shadows. Set `views` to the number of canvases sharing `budget_mib`.
`onframe` reports CPU submission time, backing dimensions, and actual sample
count. It does not measure when the browser presents the frame.

## Examples

Explore the [live gallery](https://dioxus-viewport-demo.dioxus.cc/) or
[run it locally](demo/README.md#quick-start). Compare renderers, explode an
assembly, or open a binary STL file. Files stay in the browser tab.

## Acknowledgements

The [gallery](demo/README.md) adapts its layout from
[Schemaform](https://github.com/sagikazarmark/schemaform) and
[Dioform](https://github.com/sagikazarmark/dioform). The license below covers
original code. Tailwind CSS and daisyUI retain their own
[license notices](https://dioxus-viewport-demo.dioxus.cc/css-licenses.txt).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
