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

MIT OR Apache-2.0. Intentional contributions are dual licensed on these terms
unless explicitly stated otherwise.
