# dioxus-viewport-core

Construct a `Packet::indexed(positions, triangles, normals)` with one unit
normal per vertex. `Scene::try_single(packet)` validates inputs and builds a
BVH. See `examples/picking.rs` for shared instances and exhaustive checks.
Coordinates are right-handed, Z up, in mm. Rotate local points by the
three columns of `Body::rotation`, then add world translation. Revisions,
triangle indices, face groups and part/instance IDs are application-local.
Change revision when replacing geometry. Check `Scene::contains_hit` before
reusing selection. `stl` enables binary import; `wire` enables legacy
serialization and tagged packet and scene codecs for trusted peers.
The decoder rejects inputs over 128 MiB. This input limit does not bound
expanded allocations. Binary STL accepts at most one million facets.
Check application limits before reading a file. Recenter models if the
world coordinate spacing is larger than 1% of a body's diagonal.
`Streams::new` validates mutable packets and returns `Result`.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
