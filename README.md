# Dioxus Viewport

[![CI](https://img.shields.io/github/actions/workflow/status/sagikazarmark/dioxus-viewport/ci.yaml?branch=main&style=flat-square&label=CI)](https://github.com/sagikazarmark/dioxus-viewport/actions/workflows/ci.yaml)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/projects/github.com/sagikazarmark/dioxus-viewport/badge?style=flat-square)](https://securityscorecards.dev/viewer/?uri=github.com/sagikazarmark/dioxus-viewport)
[![crates.io](https://img.shields.io/crates/v/dioxus-viewport?style=flat-square)](https://crates.io/crates/dioxus-viewport)
[![docs.rs](https://img.shields.io/docsrs/dioxus-viewport?style=flat-square)](https://docs.rs/dioxus-viewport)
[![Rust version](https://img.shields.io/crates/msrv/dioxus-viewport?style=flat-square)](https://crates.io/crates/dioxus-viewport)

**Add interactive 3D model views to your [Dioxus](https://dioxuslabs.com) Web app.**

Use `Viewport` to inspect indexed triangle meshes in a browser canvas.
Link several views to select a face or move parts from different angles.
Native Rust applications can use the scene core and wgpu renderer directly.

[Live demo](https://dioxus-viewport-demo.dioxus.cc/) · [Examples](demo/README.md#examples) · [Documentation](#documentation) · [API reference](https://docs.rs/dioxus-viewport)

[![A 3D assembly with a central hub and eight collars, with controls for exploding the assembly and toggling edges](docs/images/preview.png)](https://dioxus-viewport-demo.dioxus.cc/)

## Features

- 🧭 **Navigation** — Orbit, pan and zoom with a pointer, touch or keyboard. Jump to 26 orientations with `OrientationCube`.
- 🔗 **Linked views** — Share a camera across canvases or inspect the same selection from different angles.
- 🧩 **Assemblies** — Reuse meshes with independent transforms, colors and visibility without rebuilding triangle indexes.
- 📐 **Inspection** — Highlight faces and edges, measure between surface hits and add grids, markers and dimensions.
- 🛠️ **Transform handles** — Translate or rotate parts with optional 1 mm or 15° snapping. Your app controls edits, cancellation and undo.
- 📂 **Binary STL** — Load a local model directly in the browser.

## Crates

| Crate | Description | Version | Documentation |
|---|---|---|---|
| [`dioxus-viewport`](crates/dioxus-viewport/) | Start here for the Dioxus Web component | [![crates.io](https://img.shields.io/crates/v/dioxus-viewport?style=flat-square)](https://crates.io/crates/dioxus-viewport) | [![docs.rs](https://img.shields.io/docsrs/dioxus-viewport?style=flat-square)](https://docs.rs/dioxus-viewport) |
| [`dioxus-viewport-core`](crates/dioxus-viewport-core/) | Validate meshes, fit cameras and pick faces without a GPU | [![crates.io](https://img.shields.io/crates/v/dioxus-viewport-core?style=flat-square)](https://crates.io/crates/dioxus-viewport-core) | [![docs.rs](https://img.shields.io/docsrs/dioxus-viewport-core?style=flat-square)](https://docs.rs/dioxus-viewport-core) |
| [`dioxus-viewport-wgpu`](crates/dioxus-viewport-wgpu/) | Render to a browser canvas or native texture | [![crates.io](https://img.shields.io/crates/v/dioxus-viewport-wgpu?style=flat-square)](https://crates.io/crates/dioxus-viewport-wgpu) | [![docs.rs](https://img.shields.io/docsrs/dioxus-viewport-wgpu?style=flat-square)](https://docs.rs/dioxus-viewport-wgpu) |
| [`dioxus-viewport-three-d`](crates/dioxus-viewport-three-d/) | Try the experimental three-d WebGL2 renderer | [![crates.io](https://img.shields.io/crates/v/dioxus-viewport-three-d?style=flat-square)](https://crates.io/crates/dioxus-viewport-three-d) | [![docs.rs](https://img.shields.io/docsrs/dioxus-viewport-three-d?style=flat-square)](https://docs.rs/dioxus-viewport-three-d) |

## Quick start

Use Rust 1.97 or later, the Dioxus CLI and a browser with WebGPU or
WebGL2. WebGPU requires HTTPS or localhost.

Add the WebAssembly target and create a new application:

```bash
rustup target add wasm32-unknown-unknown
cargo new --bin viewer
cd viewer
cargo add dioxus --no-default-features --features minimal,web
cargo add dioxus-viewport
```

In `src/main.rs`, create a triangle once with `use_hook`. Give the parent
a height so the viewport has space to fill.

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

Run the app from `viewer`:

```bash
dx serve --platform web
```

Open the local URL and click the triangle to highlight it. Click empty
space to clear the selection. Drag to orbit, Shift-drag to pan and scroll
to zoom. With the canvas focused, press **F** to fit or **Home** to reset.

## Examples

| Example | Description | Demo |
|---|---|---|
| [Triangle](crates/dioxus-viewport/examples/triangle.rs) | A complete Web app with a native build stub | [Pick a face](https://dioxus-viewport-demo.dioxus.cc/triangle) |
| [Assembly](demo/src/examples/assembly.rs) | Place multiple copies of a mesh | [Explode the assembly](https://dioxus-viewport-demo.dioxus.cc/) |
| [Linked viewer](demo/src/examples/viewer.rs) | Coordinate selection, inspection and edits across three views | [Move a part](https://dioxus-viewport-demo.dioxus.cc/linked) |
| [Renderers](demo/src/examples/renderers.rs) | Show one scene with wgpu and three-d | [Compare views](https://dioxus-viewport-demo.dioxus.cc/renderers) |

[Run the gallery locally](demo/README.md#run-locally) or open a binary STL
up to 4 MiB in the [playground](https://dioxus-viewport-demo.dioxus.cc/playground).
Files stay in the browser tab.

## Documentation

| I want to… | Start here |
|---|---|
| Build an assembly or group triangles into faces | [Working with scenes](#working-with-scenes) |
| Share camera and selection signals | [Linked views](crates/dioxus-viewport/README.md#linked-views) |
| Handle dimensions, dragging and cancellation | [Inspection and editing](crates/dioxus-viewport/README.md#inspection-and-editing) |
| Choose a WebGL2 implementation | [Renderer comparison](COMPARISON.md) |
| Tune rendering quality and memory | [Display and diagnostics](crates/dioxus-viewport/README.md#display-and-diagnostics) and [render budgets](crates/dioxus-viewport-wgpu/README.md#render-budgets) |
| Pick faces without Dioxus | [Core quick start](crates/dioxus-viewport-core/README.md#quick-start) |

## Feature flags

### `dioxus-viewport`

| Feature | Default | Description |
|---|:---:|---|
| `webgpu` | ✅ | Prefer WebGPU through wgpu |
| `webgl` | ✅ | Use WebGL2 through wgpu, including fallback during WebGPU acquisition |
| `three-d` | | Add the experimental three-d WebGL2 renderer |
| `stl` | | Forward the core `stl` feature for `Mesh::binary_stl` |

On `wasm32`, enable at least one renderer. To use only three-d, replace
the quick start's `cargo add dioxus-viewport` command with:

```bash
cargo add dioxus-viewport --no-default-features --features three-d
```

To compare both renderers, run `cargo add dioxus-viewport --features three-d`
and set `renderer: Renderer::ThreeD` on the second view. Give the component
a new key when switching renderers on a mounted canvas.

### `dioxus-viewport-core`

| Feature | Default | Description |
|---|:---:|---|
| `stl` | | Import binary STL up to one million facets; check file size before reading |
| `wire` | | Enable serialization and packet and scene codecs for [trusted peers only](crates/dioxus-viewport-core/README.md#limitations) |

### `dioxus-viewport-wgpu`

| Feature | Default | Description |
|---|:---:|---|
| `webgpu` | ✅ | Use WebGPU in the browser |
| `webgl` | | Add WebGL2 fallback or disable defaults for WebGL2 alone |

Direct `wasm32` users must enable at least one backend. Native hosts choose
their own wgpu backend. `dioxus-viewport-three-d` has no feature flags.

## Platform support

| Platform | Support | Notes |
|---|---|---|
| Dioxus Web (WASM) | Supported | Chromium tests cover WebGPU, device loss and fallback. WebGL2 also runs in Firefox tests. |
| `three-d` on the web | Experimental | Requires WebGL2. Remount after context loss. |
| Native Rust | Supported | Use the core or wgpu pipeline directly. Offscreen tests verify Vulkan pixels. |
| Native Dioxus component | Unsupported | Native builds expose data types and controls without `Viewport`. |

## Compatibility

The four crates share a version. The [workspace environment](devenv.nix)
uses Rust 1.100.1.

| Dependency | Supported version |
|---|---|
| Rust | 1.97 or later |
| Dioxus | 0.7.10 (pinned) |
| `wasm-bindgen` | 0.2.130 (pinned) |
| `wgpu` | 26.0.1 (pinned) |
| `three-d` | 0.19.0 (pinned) |

If you install `wasm-bindgen-cli` separately, match the pinned `wasm-bindgen` version.

## Working with scenes

`Mesh::indexed` takes positions, counterclockwise triangle indices, and one
unit normal per vertex. Coordinates are right-handed, Z up, in millimetres.
Face IDs start at zero in triangle order. Use `Mesh::new` to assign the
same face ID to several triangles so they highlight together.

Keep the same `Geometry` while the scene is unchanged. For assemblies, give
each `Body` a unique `InstanceId` and share an `Arc<Mesh>` between copies.
`Scene::reposition` takes absolute poses in body order, including hidden
instances.

Omit `camera` and `selection` for local state, or pass a `Signal<Pose>` and
a `Signal<Option<Hit>>` to control them independently. When replacing a
model, validate the new scene before displaying it and clear stale hits.
Choose `Projection::Orthographic` or `Projection::Perspective` per view.

## Rendering

The default renderer falls back to WebGL2 if it cannot acquire a WebGPU
adapter or device. After connection, missing device-loss or error monitoring
causes initialization to fail. Use a [WebGL2-only build](crates/dioxus-viewport/README.md#platform-support)
for those browsers.

With `show_edges: true`, the wgpu viewport draws antialiased feature edges
one CSS pixel wide. Set `Appearance.edge_width` to change the width, or
use `show_edges: false` for shading alone. Below, the same corner appears
with gaps from depth testing (left), corrected outlines (center), and
shading alone (right). All three use 4× MSAA on a 2× display, with a
3× detail underneath.

![A receding crease with a broken outline, a continuous outline, and no outline](docs/images/antialiasing.png)

The viewport requests 4× multisample antialiasing (MSAA) by default but
prioritizes native resolution when the memory budget cannot fit both.
Set `Appearance.msaa` to `false` to opt out. Set `views` to the number
of canvases sharing `budget_mib`.
`onframe` reports CPU submission time, backing dimensions, and actual sample
count. It does not measure when the browser presents the frame.

## Testing the core

Run these commands from the workspace root in the development shell:

```bash
just test                         # Includes native property tests
just bench                        # Criterion CPU benchmarks
just bench reposition --quick     # Short, filtered run
just fuzz stl -runs=100000         # Bounded binary STL fuzzing
```

On pull requests and pushes to `main`, [core CI](.github/workflows/core-checks.yaml)
runs `just bench --test` and `just fuzz stl -runs=10000`. At 03:17 UTC daily
and on manual dispatch, it measures the full benchmark suite and fuzzes for
10 minutes. GitHub Actions retains Criterion measurements and any failing
fuzz inputs for 30 days. Timing changes do not gate merges.

The [property tests](crates/dioxus-viewport-core/tests/properties.rs) compare
accelerated picking after repositioning with an exhaustive search in a rebuilt
scene. They also check hit reprojection, mesh validation, wire round trips and
render target budgets. Set `PROPTEST_CASES` to increase the number of cases.

The [benchmarks](crates/dioxus-viewport-core/benches/viewport.rs) measure scene
construction, picking, translation versus rotation, edge extraction, STL import
and packet codecs. To compare revisions on the same machine, run
`just bench --save-baseline before` and then `just bench --baseline before`.

`just fuzz stl` runs until interrupted or a failure occurs. It starts with
[valid files](fuzz/corpus/stl) with and without supplied normals and checks
that accepted meshes preserve the input vertices. Replay a failing input with
`cargo fuzz run --sanitizer none stl fuzz/artifacts/stl/<filename>`.
The recipe uses coverage instrumentation on stable Rust. With nightly Rust
and `cargo-fuzz`, use `cargo +nightly fuzz run stl` for AddressSanitizer.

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
