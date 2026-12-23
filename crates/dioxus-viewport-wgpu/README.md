# dioxus-viewport-wgpu

**Render scenes to a native wgpu texture or a browser canvas and reuse uploaded geometry across frames.**

Part of [Dioxus Viewport](https://github.com/sagikazarmark/dioxus-viewport).
The `0.0.0` release reserves the name. Use a local checkout.

## Quick start

For a native Rust 1.97+ application next to the `dioxus-viewport` checkout,
use wgpu 26.0.1 and select a native backend in your application. For example,
to use Vulkan, set these dependencies in `Cargo.toml`:

```toml
[dependencies]
dioxus-viewport-core = { path = "../dioxus-viewport/crates/dioxus-viewport-core" }
dioxus-viewport-wgpu = { path = "../dioxus-viewport/crates/dioxus-viewport-wgpu", default-features = false }
wgpu = { version = "=26.0.1", default-features = false, features = ["std", "wgsl", "vulkan"] }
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

## Examples

- [Offscreen tests](src/tests.rs) — Read back pixels from a native Vulkan texture.
- [Lighting and antialiasing](https://dioxus-viewport-demo.dioxus.cc/appearance) — Compare browser settings with a shared camera.

## Feature flags

| Feature | Default | Description |
|---|:---:|---|
| `webgpu` | ✅ | Use WebGPU on HTTPS or localhost |
| `webgl` | | Use WebGL2 alone or as a fallback during WebGPU acquisition |

On `wasm32`, `Web::new(canvas).await` takes ownership of a canvas surface.
Enable at least one backend. For both, add `features = ["webgl"]` with
defaults enabled. For WebGL2 alone, disable defaults and enable `webgl`.
Fallback only applies before WebGPU connects; device loss requires a new
canvas.

## Render budgets

The Web host divides 128–512 MiB by simultaneous views and reserves
two generations. It limits each side to 4096 or the device maximum and
area to four million pixels (six million when requesting MSAA, including
unsupported requests). Four samples need color resolve and depth support.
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
