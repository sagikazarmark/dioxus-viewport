# dioxus-viewport-three-d

**Render Dioxus Viewport scenes in a browser with the experimental three-d WebGL2 backend.**

Part of [Dioxus Viewport](https://github.com/sagikazarmark/dioxus-viewport).
The `0.0.0` release reserves the name. Use a local checkout.

## Quick start

Use Rust 1.97 or later with the `wasm32-unknown-unknown` target, Dioxus CLI
0.7.10 and a WebGL2 browser. In a new binary crate next to the
`dioxus-viewport` checkout, enable `three-d` on the component in `Cargo.toml`:

```toml
[dependencies]
dioxus = { version = "=0.7.10", default-features = false, features = ["minimal", "web"] }
dioxus-viewport = { path = "../dioxus-viewport/crates/dioxus-viewport", default-features = false, features = ["three-d"] }
```

From the new crate, copy and run the triangle example:

```bash
cp ../dioxus-viewport/crates/dioxus-viewport/examples/triangle.rs src/main.rs
dx serve --platform web
```

Open the local URL and drag to orbit the triangle. With only `three-d`
enabled, `Viewport` selects it automatically. If you also enable the default
wgpu features, set `renderer: Renderer::ThreeD` on the desired `Viewport`.
Use a new component key to switch renderers after mounting.

## Examples

Try [two linked renderers](https://dioxus-viewport-demo.dioxus.cc/renderers)
with shared camera and selection signals. See the
[WebGL2 comparison](https://github.com/sagikazarmark/dioxus-viewport/blob/main/COMPARISON.md)
for bundle sizes and timing measurements.

## Compatibility

This crate uses three-d 0.19.0 on `wasm32` only. If you own the canvas,
call `dioxus_viewport_three_d::Web::new(canvas).await` directly with a
`web_sys::HtmlCanvasElement` and handle the initialization result.

## Rendering

The renderer uses three-d programs and indexed buffers. The scene core
prepares face seams and feature edges for both renderers. Camera depth is
converted to WebGL clip space in the vertex shader. Selection changes
uniforms; no CPU recoloring or mesh upload is needed.

Each canvas retains one set of buffers per visible `Arc<Packet>` and draws
in scene order. Transforms and colors are per-draw uniforms. `resident_bytes`
counts geometry payload, excluding textures, driver overhead and CPU data.

## Limitations

Share the same `Arc<Packet>` between copies. The renderer does not batch
instances, match content across distinct allocations or cache inactive
meshes. There is no WebGPU fallback. Remount after context loss.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
