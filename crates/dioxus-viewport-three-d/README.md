# dioxus-viewport-three-d

[![crates.io](https://img.shields.io/crates/v/dioxus-viewport-three-d?style=flat-square)](https://crates.io/crates/dioxus-viewport-three-d)
[![docs.rs](https://img.shields.io/docsrs/dioxus-viewport-three-d?style=flat-square)](https://docs.rs/dioxus-viewport-three-d)
[![Rust version](https://img.shields.io/crates/msrv/dioxus-viewport-three-d?style=flat-square)](https://crates.io/crates/dioxus-viewport-three-d)

**Render Dioxus Viewport scenes in a browser with the experimental three-d WebGL2 backend.**

Part of [Dioxus Viewport](https://github.com/sagikazarmark/dioxus-viewport).

## Quick start

Use Rust 1.97 or later with the `wasm32-unknown-unknown` target, the Dioxus
CLI and a WebGL2 browser. In a new binary crate, enable `three-d` on
the component:

```bash
cargo add dioxus --no-default-features --features minimal,web
cargo add dioxus-viewport --no-default-features --features three-d
```

Copy the [triangle example](https://github.com/sagikazarmark/dioxus-viewport/blob/v0.1.0/crates/dioxus-viewport/examples/triangle.rs)
into `src/main.rs`, then run:

```bash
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
