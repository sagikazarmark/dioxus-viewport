# dioxus-viewport-wgpu

[![crates.io](https://img.shields.io/crates/v/dioxus-viewport-wgpu?style=flat-square)](https://crates.io/crates/dioxus-viewport-wgpu)
[![docs.rs](https://img.shields.io/docsrs/dioxus-viewport-wgpu?style=flat-square)](https://docs.rs/dioxus-viewport-wgpu)
[![Rust version](https://img.shields.io/crates/msrv/dioxus-viewport-wgpu?style=flat-square)](https://crates.io/crates/dioxus-viewport-wgpu)

**Render scenes to a native wgpu texture or a browser canvas and reuse uploaded geometry across frames.**

Part of [Dioxus Viewport](https://github.com/sagikazarmark/dioxus-viewport).

## Quick start

For a native Rust 1.97+ application, select a backend such as Vulkan.
Use `cargo pkgid` to add the same `wgpu` release that Cargo resolved for
`dioxus-viewport-wgpu` so the device and texture types match:

```bash
cargo add dioxus-viewport-core
cargo add dioxus-viewport-wgpu --no-default-features
cargo add "$(cargo pkgid wgpu | cut -d'#' -f2)" --no-default-features --features std,wgsl,vulkan
```

In your renderer, create one `Pipeline` per device and target format. This
function draws the built-in sample to a square, single-sample color view:

```rust
use dioxus_viewport_core::{Packet, Pose, Projection, Scene};
use dioxus_viewport_wgpu::{Pipeline, Style};
use wgpu::{Device, Queue, TextureFormat, TextureView};

fn draw_sample(
    device: &Device,
    queue: &Queue,
    format: TextureFormat,
    view: &TextureView,
    side: u32,
) -> Result<Pipeline, String> {
    let scene = Scene::try_single(Packet::fixed())?;
    let camera = Pose::default().view(&scene, 1., Projection::Orthographic);
    let mut pipeline = Pipeline::new(device, format);
    pipeline.upload_scene(device, queue, &scene)?;
    pipeline.draw(device, queue, view, [side, side], &camera, Style::default());
    Ok(pipeline)
}
```

Pass the side length in physical pixels. Present the texture after drawing
to see a block with a sloping roof. Reuse the returned pipeline for later
draws and call `upload_scene` only when the scene changes.
On targets without guaranteed blending support, such as `Rgba32Float`,
`Pipeline::new` draws opaque feature edges without antialiasing.

## Examples

- [Offscreen tests](src/tests.rs) — Read back pixels from a native Vulkan texture.
- [Lighting and antialiasing](https://dioxus-viewport-demo.dioxus.cc/appearance) — Compare browser settings with a shared camera.

## Feature flags

| Feature | Default | Description |
|---|:---:|---|
| `webgpu` | ✅ | Use WebGPU on HTTPS or localhost |
| `webgl` | | Use WebGL2 alone or as a fallback during WebGPU acquisition |

On `wasm32`, `Web::new(canvas).await` takes ownership of a canvas surface.
Enable at least one backend. For both, run
`cargo add dioxus-viewport-wgpu --features webgl`. For WebGL2 alone, add
`--no-default-features`.
Fallback only applies before WebGPU connects; device loss requires a new
canvas.

## Render budgets

The Web host divides 128–512 MiB by simultaneous views and reserves
two generations. It limits each side to 4096 or the device maximum and
area to four million pixels (six million when requesting MSAA, including
unsupported requests). Four samples need color resolve and depth support.
The Web host prioritizes native resolution over four samples, and four
samples over extra resolution requested with `scale` above 1. Feature
edges use screen-space coverage even with a single sample. Their default
width is one CSS pixel on the Web and one target pixel in `Pipeline::new`.
`Targets::bytes` estimates one generation, excluding geometry, drivers and
browser compositor. Upload misses use a separate 512 MiB conservative
payload ceiling before seam expansion. Temporary maps and active meshes
can require additional memory. Simplify a rejected scene before retrying.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
