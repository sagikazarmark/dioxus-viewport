use crate::{Counters, Metrics};
use bytemuck::{Pod, Zeroable};
use dioxus_viewport_core::render::{Streams, check_size};
use dioxus_viewport_core::{Packet, Scene, Tessellation};
use std::sync::Arc;
use wgpu::{Buffer, BufferDescriptor, BufferUsages, Device, IndexFormat, Queue, RenderPass};

type Point = [f32; 3];

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Transform {
    translation: Point,
    rotation: [Point; 3],
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct InstanceData {
    color: Point,
    ids: [u32; 3],
    // Solids read the first transform per body. Edges instance the segments
    // instead, reading one transform per strip corner. WebGL2 has no portable
    // constant vertex stride. Repeat the small pose, not every mesh segment.
    corners: [Transform; 4],
}

impl InstanceData {
    pub const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: size_of::<Self>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![4=>Float32x3,5=>Uint32x3,3=>Float32x3,
                6=>Float32x3,7=>Float32x3,8=>Float32x3],
    };

    pub const EDGE_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: size_of::<Transform>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![3=>Float32x3,6=>Float32x3,7=>Float32x3,8=>Float32x3],
    };
}

#[derive(Clone)]
struct Source {
    mesh: Arc<Packet>,
    tessellation: Option<Tessellation>,
}

fn identical<T: Pod>(a: &[T], b: &[T]) -> bool {
    bytemuck::cast_slice::<_, u8>(a) == bytemuck::cast_slice::<_, u8>(b)
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.mesh, &other.mesh);
        self.tessellation == other.tessellation
            && (Arc::ptr_eq(a, b)
                || (a.units == b.units
                    && a.bounds == b.bounds
                    && identical(&a.positions, &b.positions)
                    && identical(&a.normals, &b.normals)
                    && a.triangles == b.triangles
                    && a.faces == b.faces
                    && a.parts == b.parts
                    && identical(&a.edges, &b.edges)))
    }
}

impl Source {
    // Narrow the search without rescanning all shared vertices on every
    // reposition. Collisions only affect performance: always compare bytes.
    fn bucket(&self) -> (usize, usize, usize, [u32; 3]) {
        let p = &self.mesh;
        let n = p.faces.len();
        (
            p.positions.len(),
            n,
            p.edges.len(),
            [p.faces[0], p.faces[n / 2], p.faces[n - 1]],
        )
    }

    fn packet_bytes(&self) -> u64 {
        let p = &self.mesh;
        (p.units.capacity()
            + (p.positions.capacity() + p.normals.capacity()) * size_of::<Point>()
            + p.triangles.capacity() * size_of::<[u32; 3]>()
            + p.faces.capacity() * size_of::<u32>()
            + p.parts.as_ref().map_or(0, Vec::capacity) * size_of::<u32>()
            + p.edges.capacity() * size_of::<[Point; 2]>()) as u64
    }
}

struct Group {
    source: Source,
    instances: Vec<InstanceData>,
}

#[derive(Debug, PartialEq)]
struct Run {
    slot: usize,
    first: u32,
    count: u32,
}

fn groups(scene: &Scene) -> (Vec<Group>, Vec<Run>) {
    let mut groups: Vec<Group> = Vec::new();
    let mut runs: Vec<Run> = Vec::new();
    let mut index = std::collections::HashMap::new();
    for b in scene.bodies().iter().filter(|b| b.visible) {
        let source = Source {
            mesh: b.mesh.clone(),
            tessellation: b.tessellation,
        };
        let bucket = index
            .entry(source.bucket())
            .or_insert_with(Vec::<usize>::new);
        let slot = bucket
            .iter()
            .copied()
            .find(|&slot| groups[slot].source == source)
            .unwrap_or_else(|| {
                bucket.push(groups.len());
                groups.push(Group {
                    source,
                    instances: vec![],
                });
                groups.len() - 1
            });
        // Only consecutive occurrences can share a draw at equal depth.
        if let Some(last) = runs.last_mut()
            && last.slot == slot
        {
            last.count += 1;
        } else {
            runs.push(Run {
                slot,
                first: groups[slot].instances.len() as u32,
                count: 1,
            });
        }
        groups[slot].instances.push(InstanceData {
            corners: [Transform {
                rotation: b.rotation,
                translation: b.translation,
            }; 4],
            color: b.color,
            ids: [b.mesh.revision, b.part.0, b.instance.0],
        });
    }
    (groups, runs)
}

// Current draws stay resident regardless of size. Bound the *additional*
// undo/visibility history by both count and combined CPU/GPU payload.
const MAX_INACTIVE: usize = 16;
const MAX_INACTIVE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone)]
struct Entry<G> {
    source: Source,
    geometry: G,
    bytes: u64,
}

enum Prepared<'a> {
    Reuse(usize),
    Upload(Streams<'a>),
}

// Active groups first; older entries follow in most recently used order.
// Stage a replacement so a failed upload leaves the last scene usable.
fn prepare<G: Clone>(
    previous: &[Entry<G>],
    groups: &[Group],
    uncached: bool,
    limit: u64,
    stats: &mut Counters,
    mut upload: impl FnMut(&Packet, Streams<'_>) -> (G, u64),
) -> Result<Vec<Entry<G>>, String> {
    let mut entries = Vec::with_capacity(groups.len());
    let mut used = vec![false; previous.len()];
    // Validate the final stream sizes (including seam splits and generated
    // edges) for every miss before the first queue write.
    let mut staged = Vec::with_capacity(groups.len());
    let mut index = std::collections::HashMap::new();
    if !uncached {
        for (slot, e) in previous.iter().enumerate() {
            index
                .entry(e.source.bucket())
                .or_insert_with(Vec::new)
                .push(slot);
        }
    }
    // Conservative payload ceiling across misses. A face split may add
    // three vertices per triangle and a generated wireframe up to three
    // segments. This excludes allocator overhead and temporary lookup tables.
    let mut remaining = 512 * 1024 * 1024u64;
    for group in groups {
        check_size("instances", &group.instances, limit)?;
        if let Some(i) = index
            .get(&group.source.bucket())
            .into_iter()
            .flatten()
            .copied()
            .find(|&i| previous[i].source == group.source)
        {
            staged.push(Prepared::Reuse(i));
        } else {
            let p = &group.source.mesh;
            let n = p.triangles.len() as u64;
            let lines = if p.edges.is_empty() {
                3 * n
            } else {
                p.edges.len() as u64
            };
            let upper = 28 * (p.positions.len() as u64 + 3 * n) + 12 * n + 24 * lines;
            remaining = remaining
                .checked_sub(upper)
                .ok_or("mesh staging estimate exceeds 512 MiB; simplify or split the scene")?;
            check_size("positions", &p.positions, limit)?;
            check_size("indices", &p.triangles, limit)?;
            let streams = Streams::new(&group.source.mesh)?;
            streams.check(limit)?;
            staged.push(Prepared::Upload(streams));
        }
    }
    for (group, prepared) in groups.iter().zip(staged) {
        let (geometry, bytes) = match prepared {
            Prepared::Reuse(i) => {
                used[i] = true;
                stats.hits += 1;
                (previous[i].geometry.clone(), previous[i].bytes)
            }
            Prepared::Upload(streams) => {
                stats.misses += 1;
                upload(&group.source.mesh, streams)
            }
        };
        // Refresh the CPU reference on hits to avoid pinning an old revision.
        entries.push(Entry {
            source: group.source.clone(),
            geometry,
            bytes,
        });
    }
    if !uncached {
        let mut budget = MAX_INACTIVE_BYTES;
        for (entry, used) in previous.iter().zip(used) {
            if used {
                continue;
            }
            let cost = entry.bytes + entry.source.packet_bytes();
            if cost <= budget && entries.len() - groups.len() < MAX_INACTIVE {
                budget -= cost;
                entries.push(entry.clone());
            } else {
                stats.evictions += 1;
            }
        }
    }
    Ok(entries)
}

#[derive(Clone)]
struct Geometry {
    positions: Buffer,
    normals: Buffer,
    faces: Buffer,
    indices: Buffer,
    count: u32,
    lines: Option<(Buffer, u32)>,
}

#[derive(Default)]
pub(super) struct Batches {
    entries: Vec<Entry<Geometry>>,
    instances: Vec<(Buffer, u32)>,
    runs: Vec<Run>,
}

impl Batches {
    pub fn metrics(&self, metrics: &mut Metrics) {
        metrics.entries = self.entries.len();
        metrics.resident_bytes = self.entries.iter().map(|e| e.bytes).sum();
        let inactive = &self.entries[self.instances.len()..];
        metrics.inactive_bytes = inactive.iter().map(|e| e.bytes).sum();
        metrics.inactive_packet_bytes = inactive.iter().map(|e| e.source.packet_bytes()).sum();
    }

    fn slice(&self, run: &Run) -> wgpu::BufferSlice<'_> {
        // WebGL2 requires first_instance = 0. Offset the binding instead.
        let stride = size_of::<InstanceData>() as u64;
        let start = u64::from(run.first) * stride;
        self.instances[run.slot]
            .0
            .slice(start..start + u64::from(run.count) * stride)
    }

    pub fn draw(&self, pass: &mut RenderPass<'_>) {
        for run in &self.runs {
            let g = &self.entries[run.slot].geometry;
            pass.set_vertex_buffer(0, g.positions.slice(..));
            pass.set_vertex_buffer(1, self.slice(run));
            pass.set_vertex_buffer(2, g.normals.slice(..));
            pass.set_vertex_buffer(3, g.faces.slice(..));
            pass.set_index_buffer(g.indices.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..g.count, 0, 0..run.count);
        }
    }

    pub fn draw_lines(&self, pass: &mut RenderPass<'_>) {
        for run in &self.runs {
            if let Some((lines, n)) = &self.entries[run.slot].geometry.lines {
                pass.set_vertex_buffer(0, lines.slice(..));
                let stride = size_of::<InstanceData>() as u64;
                let offset = std::mem::offset_of!(InstanceData, corners) as u64;
                for i in run.first..run.first + run.count {
                    let start = u64::from(i) * stride;
                    let poses = self.instances[run.slot]
                        .0
                        .slice(start + offset..start + stride);
                    pass.set_vertex_buffer(1, poses);
                    pass.draw(0..4, 0..*n);
                }
            }
        }
    }
}

struct Upload<'a> {
    device: &'a Device,
    queue: &'a Queue,
    writes: crate::Writes,
}

impl Upload<'_> {
    fn buffer<T: Pod>(&mut self, label: &str, data: &[T], usage: BufferUsages) -> Buffer {
        let size = size_of_val(data) as u64;
        let buffer = self.device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size,
            usage: usage | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&buffer, 0, bytemuck::cast_slice(data));
        self.writes.write(size, true);
        buffer
    }

    fn geometry(&mut self, s: Streams<'_>) -> (Geometry, u64) {
        let start = self.writes.bytes;
        let vertex = BufferUsages::VERTEX;
        let geometry = Geometry {
            positions: self.buffer("positions", &s.positions, vertex),
            normals: self.buffer("normals", &s.normals, vertex),
            faces: self.buffer("faces", &s.faces, vertex),
            indices: self.buffer("indices", &s.triangles, BufferUsages::INDEX),
            count: (s.triangles.len() * 3) as u32,
            lines: if s.lines.is_empty() {
                None
            } else {
                Some((self.buffer("lines", &s.lines, vertex), s.lines.len() as u32))
            },
        };
        (geometry, self.writes.bytes - start)
    }
}

pub(super) fn upload(
    device: &Device,
    queue: &Queue,
    scene: &Scene,
    previous: &Batches,
    uncached: bool,
) -> Result<(Batches, Counters), String> {
    let mut stats = Counters::default();
    let mut upload = Upload {
        device,
        queue,
        writes: Default::default(),
    };
    let (groups, runs) = groups(scene);
    let entries = prepare(
        &previous.entries,
        &groups,
        uncached,
        device.limits().max_buffer_size,
        &mut stats,
        |_, streams| upload.geometry(streams),
    )?;
    stats.geometry = std::mem::take(&mut upload.writes);
    // All fallible mesh preparation is complete. Instance slots have no
    // identity: rewrite the entire slot and reuse only exact-size buffers.
    let mut instances = Vec::with_capacity(groups.len());
    for (i, g) in groups.iter().enumerate() {
        let count = g.instances.len() as u32;
        let buffer = if let Some((buffer, n)) = previous.instances.get(i)
            && *n == count
        {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&g.instances));
            upload.writes.write(buffer.size(), false);
            buffer.clone()
        } else {
            upload.buffer("instances", &g.instances, BufferUsages::VERTEX)
        };
        instances.push((buffer, count));
    }
    stats.instances = upload.writes;
    Ok((
        Batches {
            entries,
            instances,
            runs,
        },
        stats,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dioxus_viewport_core::{Body, InstanceId, PartId};

    #[test]
    fn batch_visible_instances_by_content() {
        let mesh = Arc::new(Packet::fixed());
        let body = |i, mesh| Body {
            mesh,
            rotation: Body::IDENTITY,
            tessellation: None,
            part: PartId(22),
            instance: InstanceId(i),
            color: [0., 0.1 * i as f32, 1.],
            visible: i != 3,
            translation: [i as f32 * 100., 0., 0.],
        };
        let scene = Scene::new(vec![
            body(1, mesh.clone()),
            body(2, Arc::new(Packet::fixed())),
            body(3, mesh.clone()),
            body(4, mesh),
        ])
        .unwrap();
        let (batches, runs) = groups(&scene);
        assert_eq!(
            runs,
            [Run {
                slot: 0,
                first: 0,
                count: 3
            }]
        );
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].instances.len(), 3);
        let last = batches[0].instances[2];
        assert_eq!(last.corners[0].translation, [400., 0., 0.]);
        assert_eq!(last.color, [0., 0.4, 1.]);
        assert_eq!(last.ids, [0, 22, 4]);
    }

    fn submit(
        previous: &[Entry<u32>],
        scene: &Scene,
        uncached: bool,
    ) -> (Vec<Entry<u32>>, Counters) {
        let mut stats = Counters::default();
        let entries = prepare(
            previous,
            &groups(scene).0,
            uncached,
            u64::MAX,
            &mut stats,
            |p, _| (p.revision, 1024),
        )
        .unwrap();
        (entries, stats)
    }

    #[test]
    fn placement_independence_visibility_edits_and_undo() {
        let mut a = Scene::single(Packet::fixed()).bodies()[0].clone();
        let mut b = a.clone();
        b.instance = InstanceId(1);
        let original = Scene::new(vec![a.clone(), b.clone()]).unwrap();
        let (first, stats) = submit(&[], &original, false);
        assert_eq!((stats.misses, stats.hits), (1, 0));
        Arc::make_mut(&mut a.mesh).revision = 7;
        Arc::make_mut(&mut b.mesh).revision = 7;
        b.part = PartId(42);
        b.translation = [5., 8., 13.];
        b.rotation = [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]];
        b.color = [0.2; 3];
        let moved = Scene::new(vec![a.clone(), b.clone()]).unwrap();
        let moved = Scene::decode(&moved.encode()).unwrap();
        let (second, stats) = submit(&first, &moved, false);
        assert_eq!((stats.misses, stats.hits), (0, 1));
        assert_eq!(second[0].geometry, 0);
        assert!(Arc::ptr_eq(&second[0].source.mesh, &moved.bodies()[0].mesh));
        let data = groups(&moved).0[0].instances[1];
        assert_eq!(data.ids, [7, 42, 1]);
        assert_eq!(data.corners[0].rotation, b.rotation);
        assert_eq!(data.color, b.color);
        assert_eq!(data.corners[0].translation, b.translation);
        let (_, stats) = submit(&first, &moved, true);
        assert_eq!((stats.misses, stats.hits), (1, 0));

        Arc::make_mut(&mut b.mesh).faces[5] += 1;
        let edited = Scene::new(vec![a.clone(), b.clone()]).unwrap();
        let (third, stats) = submit(&second, &edited, false);
        assert_eq!((stats.misses, stats.hits), (1, 1));
        let (undo, stats) = submit(&third, &moved, false);
        assert_eq!((stats.misses, stats.hits), (0, 1));
        let (redo, stats) = submit(&undo, &edited, false);
        assert_eq!((stats.misses, stats.hits), (0, 2));
        a.visible = false;
        b.visible = false;
        let hidden = Scene::new(vec![a, b]).unwrap();
        assert!(groups(&hidden).0.is_empty());
        let (idle, stats) = submit(&redo, &hidden, false);
        assert_eq!(stats, Counters::default());
        let (_, stats) = submit(&idle, &edited, false);
        assert_eq!((stats.misses, stats.hits), (0, 2));
    }

    #[test]
    fn stable_ids_and_matching_bounds_cannot_hide_changed_streams() {
        let mut body = Scene::single(Packet::fixed()).bodies()[0].clone();
        body.tessellation = Some(Tessellation {
            linear: 0.1,
            angular: 0.3,
            relative_linear: false,
        });
        Arc::make_mut(&mut body.mesh).edges = body.mesh.feature_edges();
        let scene = Scene::new(vec![body.clone()]).unwrap();
        let (first, _) = submit(&[], &scene, false);
        for i in 0..10 {
            let mut changed = body.clone();
            let p = Arc::make_mut(&mut changed.mesh);
            match i {
                0 => p.positions[0][0] += 0.1,
                1 => p.normals[0][0] += 0.01,
                2 => p.triangles[0].rotate_left(1),
                3 => p.faces[0] += 1,
                4 => p.edges[0][0][0] += 0.1,
                5 => p.edges.clear(),
                6 => p.parts = Some(vec![1; p.faces.len()]),
                7 => changed.tessellation.as_mut().unwrap().linear *= 2.,
                8 => changed.tessellation.as_mut().unwrap().angular *= 2.,
                _ => changed.tessellation.as_mut().unwrap().relative_linear = true,
            }
            let scene = Scene::new(vec![changed]).unwrap();
            let (_, stats) = submit(&first, &scene, false);
            assert_eq!((stats.misses, stats.hits), (1, 0), "case {i}");
        }
    }

    #[test]
    fn evict_by_count_and_payload_and_retry_cold() {
        let mut entries = vec![];
        for i in 0..MAX_INACTIVE + 2 {
            let mut mesh = Packet::fixed();
            mesh.faces[0] = i as u32;
            let (next, stats) = submit(&entries, &Scene::single(mesh), false);
            assert_eq!(stats.evictions, u64::from(i > MAX_INACTIVE));
            entries = next;
        }
        assert_eq!(entries.len(), MAX_INACTIVE + 1);
        let original = Scene::single(Packet::fixed());
        let (mut entries, stats) = submit(&entries, &original, false);
        assert_eq!(stats.misses, 1);
        entries[0].bytes = MAX_INACTIVE_BYTES;
        let (entries, stats) = submit(&entries, &Scene::new(vec![]).unwrap(), false);
        assert_eq!(stats.evictions, 1);
        assert_eq!(submit(&entries, &original, false).1.misses, 1);
        assert_eq!(entries.len(), MAX_INACTIVE);
    }

    #[test]
    fn interleaved_groups_and_late_size_failure() {
        let a = Scene::single(Packet::fixed()).bodies()[0].clone();
        let mut b = a.clone();
        b.instance = InstanceId(1);
        Arc::make_mut(&mut b.mesh).edges = vec![[[0.; 3], [1.; 3]]; 19];
        let mut copy = a.clone();
        copy.instance = InstanceId(2);
        copy.mesh = Arc::new(Packet::fixed());
        let scene = Scene::new(vec![a, b, copy]).unwrap();
        let (groups, runs) = groups(&scene);
        assert_eq!(groups.len(), 2);
        assert_eq!(
            runs,
            [
                Run {
                    slot: 0,
                    first: 0,
                    count: 1
                },
                Run {
                    slot: 1,
                    first: 0,
                    count: 1
                },
                Run {
                    slot: 0,
                    first: 1,
                    count: 1
                },
            ]
        );
        // A's two instances take 432 bytes; only B's final lines exceed it.
        let mut stats = Counters::default();
        let failed = prepare::<()>(&[], &groups, false, 432, &mut stats, |_, _| {
            panic!("queue write before preflight completed")
        });
        assert!(failed.is_err_and(|e| e.starts_with("lines:")));
        assert_eq!(stats, Counters::default());
    }
}
