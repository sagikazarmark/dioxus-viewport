# dioxus-viewport-core

[![crates.io](https://img.shields.io/crates/v/dioxus-viewport-core?style=flat-square)](https://crates.io/crates/dioxus-viewport-core)
[![docs.rs](https://img.shields.io/docsrs/dioxus-viewport-core?style=flat-square)](https://docs.rs/dioxus-viewport-core)
[![Rust version](https://img.shields.io/crates/msrv/dioxus-viewport-core?style=flat-square)](https://crates.io/crates/dioxus-viewport-core)

**Build and pick 3D scenes on native and WebAssembly targets without Dioxus or a GPU.**

Part of [Dioxus Viewport](https://github.com/sagikazarmark/dioxus-viewport).

## Quick start

In a Rust 1.97+ binary crate, run:

```bash
cargo add dioxus-viewport-core
```

In `src/main.rs`, build a scene and pick the centre of a square top view:

```rust
use dioxus_viewport_core::{Orientation, Packet, Pose, Projection, Scene};

fn main() -> Result<(), String> {
    let mesh = Packet::indexed(
        vec![[0., 0., 0.], [2., 0., 0.], [1., 2., 0.]],
        vec![[0, 1, 2]],
        vec![[0., 0., 1.]; 3],
    )?;
    let scene = Scene::try_single(mesh)?;
    let camera = Pose::oriented(Orientation::Top).view(&scene, 1., Projection::Orthographic);
    let hit = scene.pick(&camera, 0.5, 0.5).ok_or("missed the triangle")?;
    println!("Face {}", hit.face.0);
    Ok(())
}
```

Run `cargo run` in the binary crate. The triangle has one face, so the
program prints `Face 0`.

## Examples

Run the [picking example](examples/picking.rs) from the workspace root to
compare indexed and exhaustive picking for merged and shared meshes.
It prints CSV timings and checks that every pair of hits agrees.

```bash
cargo run --release -p dioxus-viewport-core --example picking
```

## Feature flags

Neither feature is enabled by default.

| Feature | Default | Description |
|---|:---:|---|
| `stl` | | Import binary STL in millimetres with `Packet::binary_stl` |
| `wire` | | Enable legacy serialization and tagged packet and scene codecs with Serde and bincode |

## Scene conventions

Use right-handed coordinates in millimetres with Z up, counterclockwise
triangles and one unit normal per vertex. `Scene::try_single` validates the
packet and builds a bounding volume hierarchy for picking. If you edit a
packet directly, handle the validation result from `render::Streams::new`.

For each `Body`, rotate local points using the three columns of
`Body::rotation`, then add the world translation. Recenter models if the
spacing between representable world coordinates exceeds 1% of a body's
diagonal.

Revisions, triangle indices, face groups and part and instance IDs are
local to your application. Change the revision when replacing geometry
and check `Scene::contains_hit` before reusing a selection.

## Limitations

Check file sizes against your application's limits before reading. Binary
STL accepts at most one million facets. Use `wire` only with trusted peers:
the decoders reject inputs over 128 MiB, but that limit does not bound
allocations during decoding.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
