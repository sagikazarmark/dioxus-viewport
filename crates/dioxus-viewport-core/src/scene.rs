use crate::{Camera, Packet};
#[cfg(feature = "wire")]
use bincode::Options;
use bvh::{
    aabb::{Aabb, Bounded},
    bounding_hierarchy::{BHShape, BoundingHierarchy},
    flat_bvh::{FlatBvh, FlatNode},
};
use glam::{DMat3, DVec3, Mat3, Vec3};
#[cfg(feature = "wire")]
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
pub struct FaceId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
pub struct PartId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
pub struct InstanceId(pub u32);

/// Triangle is the original packet index. Position and ray distance are in world mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub revision: u32,
    pub face: FaceId,
    pub part: PartId,
    pub instance: InstanceId,
    pub triangle: u32,
    pub position: [f32; 3],
    pub distance: f32,
}

/// Effective mesher parameters, independent of the recipe or quality label.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
pub struct Tessellation {
    pub linear: f64,
    pub angular: f64,
    pub relative_linear: bool,
}

/// One rigid instance of one part. Scene identity supersedes legacy Packet::parts.
#[derive(Clone, Debug)]
pub struct Body {
    pub mesh: Arc<Packet>,
    pub tessellation: Option<Tessellation>,
    pub instance: InstanceId,
    pub part: PartId,
    /// Column-major local-to-world rotation; applied before translation.
    pub rotation: [[f32; 3]; 3],
    pub translation: [f32; 3],
    pub visible: bool,
    pub color: [f32; 3],
}

impl Body {
    /// Make a visible instance at the origin. Share the same Arc across copies.
    /// Scene construction checks transform, color and instance uniqueness.
    pub fn new(mesh: Arc<Packet>, instance: InstanceId, part: PartId) -> Self {
        Self {
            mesh,
            instance,
            part,
            rotation: Self::IDENTITY,
            translation: [0.; 3],
            visible: true,
            color: [0.19, 0.78, 0.85],
            tessellation: None,
        }
    }
    pub const IDENTITY: [[f32; 3]; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

    fn matrix(&self) -> DMat3 {
        Mat3::from_cols_array_2d(&self.rotation).as_dmat3()
    }

    /// Single-mesh clients expect the original oriented, untranslated packet.
    /// Scene::encode retains the local mesh instead.
    #[cfg(feature = "wire")]
    pub fn encode_legacy_packet(&self) -> Vec<u8> {
        if self.rotation == Self::IDENTITY {
            return self.mesh.encode();
        }
        let rotation = self.matrix();
        let mut mesh = (*self.mesh).clone();
        for p in mesh
            .positions
            .iter_mut()
            .chain(&mut mesh.normals)
            .chain(mesh.edges.iter_mut().flatten())
        {
            *p = (rotation * Vec3::from(*p).as_dvec3()).as_vec3().to_array();
        }
        mesh.bounds = crate::bounds(&mesh.positions);
        mesh.encode()
    }

    fn world_bounds(&self) -> Result<[Vec3; 2], String> {
        let shift = Vec3::from(self.translation).as_dvec3();
        let [lo, hi] = if self.rotation == Self::IDENTITY {
            self.mesh.bounds.map(|p| Vec3::from(p).as_dvec3())
        } else {
            let m = self.matrix();
            if !m.is_finite()
                || m.determinant() <= 0.
                || !(m.transpose() * m).abs_diff_eq(DMat3::IDENTITY, 1e-6)
            {
                return Err("invalid instance rotation".into());
            }
            // Rotating the local box overestimates the extent of sparse or
            // curved parts. Find the actual extrema of the rendered mesh.
            let mut lo = DVec3::splat(f64::INFINITY);
            let mut hi = -lo;
            for &p in &self.mesh.positions {
                let p = m * Vec3::from(p).as_dvec3();
                lo = lo.min(p);
                hi = hi.max(p);
            }
            [lo, hi]
        };
        let [a, b] = [lo, hi].map(|p| (p + shift).as_vec3());
        // Even a flat axis needs enough precision for the camera offset.
        let magnitude = a.abs().max(b.abs()).max_element();
        if magnitude.next_up() - magnitude > a.distance(b) * 0.01 {
            return Err("insufficient world precision; recenter the mesh near the origin".into());
        }
        if !a.is_finite()
            || !b.is_finite()
            || (0..3).any(|axis| a[axis] == b[axis] && lo[axis] != hi[axis])
        {
            return Err("invalid transformed bounds".into());
        }
        Ok([a, b])
    }
}

pub struct Scene {
    bodies: Vec<Body>,
    bounds: [[f32; 3]; 2],
    instances: Index,
    meshes: Arc<Vec<Index>>,
    mesh_ids: Vec<usize>,
}

#[cfg(feature = "wire")]
#[derive(Serialize, Deserialize)]
struct WireBody {
    mesh: u32,
    instance: InstanceId,
    part: PartId,
    translation: [f32; 3],
    visible: bool,
    color: [f32; 3],
}

#[cfg(feature = "wire")]
const SCENE_V1: &[u8] = b"CADSC\x01";
#[cfg(feature = "wire")]
const SCENE_V2: &[u8] = b"CADSC\x02";

#[cfg(feature = "wire")]
#[derive(Serialize, Deserialize)]
struct PlacedBody {
    body: WireBody,
    rotation: [[f32; 3]; 3],
    tessellation: Option<Tessellation>,
}

impl Scene {
    /// Store each distinct mesh once. Acceleration is rebuilt locally on decode.
    #[cfg(feature = "wire")]
    pub fn encode(&self) -> Vec<u8> {
        let mut packets = Vec::with_capacity(self.meshes.len());
        let mut instances = Vec::with_capacity(self.bodies.len());
        for (b, &mesh) in self.bodies.iter().zip(&self.mesh_ids) {
            if mesh == packets.len() {
                packets.push(b.mesh.as_ref());
            }
            instances.push(PlacedBody {
                body: WireBody {
                    mesh: mesh as u32,
                    instance: b.instance,
                    part: b.part,
                    translation: b.translation,
                    visible: b.visible,
                    color: b.color,
                },
                rotation: b.rotation,
                tessellation: b.tessellation,
            });
        }
        crate::encode_tagged(SCENE_V2, &(packets, instances))
    }

    #[cfg(feature = "wire")]
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 128 * 1024 * 1024 {
            return Err("wire scene exceeds 128 MiB".into());
        }
        let (packets, instances): (Vec<Packet>, Vec<PlacedBody>) =
            if let Some(payload) = bytes.strip_prefix(SCENE_V2) {
                crate::wire_options(payload)
                    .deserialize(payload)
                    .map_err(|e| e.to_string())?
            } else if let Some(payload) = bytes.strip_prefix(SCENE_V1) {
                let (packets, old): (_, Vec<WireBody>) = crate::wire_options(payload)
                    .deserialize(payload)
                    .map_err(|e| e.to_string())?;
                (
                    packets,
                    old.into_iter()
                        .map(|body| PlacedBody {
                            body,
                            rotation: Body::IDENTITY,
                            tessellation: None,
                        })
                        .collect(),
                )
            } else {
                return Err("missing or unsupported scene schema version".into());
            };
        let meshes: Vec<_> = packets.into_iter().map(Arc::new).collect();
        let mut bodies = Vec::with_capacity(instances.len());
        for PlacedBody {
            body: b,
            rotation,
            tessellation,
        } in instances
        {
            let mesh = meshes
                .get(b.mesh as usize)
                .ok_or("invalid mesh reference")?;
            bodies.push(Body {
                mesh: mesh.clone(),
                rotation,
                tessellation,
                instance: b.instance,
                part: b.part,
                translation: b.translation,
                visible: b.visible,
                color: b.color,
            });
        }
        let scene = Self::new(bodies)?;
        if scene.meshes.len() != meshes.len() {
            return Err("unreferenced mesh".into());
        }
        Ok(scene)
    }

    /// Validate a single indexed mesh and build its picking index.
    pub fn try_single(mesh: Packet) -> Result<Self, String> {
        Self::new(vec![Body::new(Arc::new(mesh), InstanceId(0), PartId(0))])
    }

    /// Convenience for a validated packet. Use `try_single` for fallible construction.
    pub fn single(packet: Packet) -> Self {
        Self::try_single(packet).expect("Scene::single requires a valid packet")
    }

    pub fn new(bodies: Vec<Body>) -> Result<Self, String> {
        let mut ids = HashSet::new();
        let mut shared = HashMap::new();
        let mut mesh_ids = Vec::new();
        let mut meshes = Vec::new();
        if bodies.len() > u32::MAX as usize / 3 {
            return Err("too many instances".into());
        }
        for body in &bodies {
            if !ids.insert(body.instance) {
                return Err("duplicate instance ID".into());
            }
            if body.color.iter().any(|v| !(0. ..=1.).contains(v)) {
                return Err("invalid instance RGB".into());
            }
            if body.tessellation.is_some_and(|t| {
                [t.linear, t.angular]
                    .iter()
                    .any(|v| !v.is_finite() || *v <= 0.)
            }) {
                return Err("invalid tessellation settings".into());
            }
            let id = match shared.entry(Arc::as_ptr(&body.mesh)) {
                std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    body.mesh.validate()?;
                    let id = meshes.len();
                    meshes.push(Index::mesh(&body.mesh));
                    e.insert(id);
                    id
                }
            };
            mesh_ids.push(id);
        }
        Self::place(bodies, Arc::new(meshes), mesh_ids)
    }

    /// Replace all world poses in `bodies()` order, including hidden instances.
    /// Shares immutable packets and triangle indexes; rebuilds only world bounds
    /// and the instance hierarchy. Rotations use the columns of the local basis.
    /// Exact bounds scan vertices of non-identity rotations, including unchanged
    /// ones. Identity translations only need each packet's cached bounds.
    #[allow(clippy::type_complexity)]
    pub fn reposition(&self, poses: &[([[f32; 3]; 3], [f32; 3])]) -> Result<Self, String> {
        if poses.len() != self.bodies.len() {
            return Err(format!(
                "expected {} instance poses, received {}",
                self.bodies.len(),
                poses.len()
            ));
        }
        let mut bodies = self.bodies.clone();
        for (body, &(rotation, translation)) in bodies.iter_mut().zip(poses) {
            body.rotation = rotation;
            body.translation = translation;
        }
        Self::place(bodies, self.meshes.clone(), self.mesh_ids.clone())
    }

    fn place(
        bodies: Vec<Body>,
        meshes: Arc<Vec<Index>>,
        mesh_ids: Vec<usize>,
    ) -> Result<Self, String> {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let (mut all_lo, mut all_hi) = (lo, hi);
        let mut boxes = Vec::with_capacity(bodies.len());
        for body in &bodies {
            let [a, b] = body.world_bounds()?;
            all_lo = all_lo.min(a);
            all_hi = all_hi.max(b);
            boxes.push(Leaf::new(a, b));
            if body.visible {
                lo = lo.min(a);
                hi = hi.max(b);
            }
        }
        if boxes.is_empty() || !lo.is_finite() {
            lo = Vec3::splat(-0.5);
            hi = -lo;
        }
        if !boxes.is_empty() && !crate::valid_extent(all_lo, all_hi, boxes.len()) {
            return Err("invalid scene extent".into());
        }
        Ok(Self {
            bodies,
            bounds: [lo.into(), hi.into()],
            instances: Index::build(boxes),
            meshes,
            mesh_ids,
        })
    }

    pub fn bodies(&self) -> &[Body] {
        &self.bodies
    }
    pub fn bounds(&self) -> [[f32; 3]; 2] {
        self.bounds
    }

    pub fn contains_hit(&self, hit: Hit) -> bool {
        self.bodies.iter().any(|body| {
            body.visible
                && body.instance == hit.instance
                && body.part == hit.part
                && body.mesh.revision == hit.revision
                && body.mesh.faces.get(hit.triangle as usize) == Some(&hit.face.0)
        })
    }

    /// Retained flat node and per-instance index buffers; excludes input and build scratch.
    pub fn index_bytes(&self) -> usize {
        self.instances.bytes()
            + self.meshes.iter().map(Index::bytes).sum::<usize>()
            + self.mesh_ids.capacity() * size_of::<usize>()
            + self.meshes.capacity() * size_of::<Index>()
    }

    /// Normalized canvas coordinates, origin at the top left.
    pub fn pick(&self, camera: &Camera, x: f32, y: f32) -> Option<Hit> {
        self.trace(camera, x, y, true)
    }
    /// Exhaustive reference path for measuring broad-phase accuracy and cost.
    pub fn pick_linear(&self, camera: &Camera, x: f32, y: f32) -> Option<Hit> {
        self.trace(camera, x, y, false)
    }
    fn trace(&self, camera: &Camera, x: f32, y: f32, indexed: bool) -> Option<Hit> {
        let (origin, dir) = camera.ray(x, y)?;
        let world = Ray {
            o: origin.as_dvec3(),
            d: dir.as_dvec3().normalize(),
        };
        let depth_scale = world.d.dot(camera.dir.as_dvec3());
        let mut best = (f64::INFINITY, usize::MAX, usize::MAX);
        let visit_body = |i: usize| {
            let body = &self.bodies[i];
            if !body.visible {
                return;
            }
            let mesh = &body.mesh;
            let mut local = Ray {
                o: world.o - Vec3::from(body.translation).as_dvec3(),
                ..world
            };
            if body.rotation != Body::IDENTITY {
                // Invert the actual f32 matrix in double precision. Keep
                // direction unnormalized so t is still a world distance.
                let inverse = body.matrix().inverse();
                local.o = inverse * local.o;
                local.d = inverse * local.d;
            }
            let mut visit_triangle = |j: usize| {
                let Some(t) = local.intersect(mesh.vertices(mesh.triangles[j])) else {
                    return;
                };
                let depth = t * depth_scale;
                if depth >= camera.near as f64 && depth < camera.far as f64 && (t, i, j) < best {
                    best = (t, i, j);
                }
            };
            if indexed {
                self.meshes[self.mesh_ids[i]].visit(local, |k| {
                    let start = k * GROUP;
                    (start..(start + GROUP).min(mesh.triangles.len()))
                        .for_each(&mut visit_triangle);
                });
            } else {
                (0..mesh.triangles.len()).for_each(visit_triangle);
            }
        };
        if indexed {
            self.instances.visit(world, visit_body);
        } else {
            (0..self.bodies.len()).for_each(visit_body);
        }
        let (distance, i, j) = best;
        let body = self.bodies.get(i)?;
        Some(Hit {
            revision: body.mesh.revision,
            face: FaceId(body.mesh.faces[j]),
            part: body.part,
            instance: body.instance,
            triangle: j as u32,
            distance: distance as f32,
            position: (world.o + world.d * distance).as_vec3().into(),
        })
    }
}

#[test]
fn reposition_shares_triangle_indexes() {
    let scene = Scene::single(Packet::fixed());
    let moved = scene.reposition(&[(Body::IDENTITY, [1.; 3])]).unwrap();
    assert!(Arc::ptr_eq(&scene.meshes, &moved.meshes));
}

// Keep input order and amortize build cost over short runs of adjacent triangles.
const GROUP: usize = 8;
struct Leaf {
    bounds: Aabb<f32, 3>,
    node: usize,
}
impl Leaf {
    fn new(lo: Vec3, hi: Vec3) -> Self {
        Self {
            bounds: Aabb::with_bounds(lo.to_array().into(), hi.to_array().into()),
            node: 0,
        }
    }
}
impl Bounded<f32, 3> for Leaf {
    fn aabb(&self) -> Aabb<f32, 3> {
        self.bounds
    }
}
impl BHShape<f32, 3> for Leaf {
    fn set_bh_node_index(&mut self, index: usize) {
        self.node = index
    }
    fn bh_node_index(&self) -> usize {
        self.node
    }
}

struct Index(FlatBvh<f32, 3>);
impl Index {
    fn mesh(m: &Packet) -> Self {
        Self::build(
            m.triangles
                .chunks(GROUP)
                .map(|group| {
                    let mut lo = Vec3::splat(f32::INFINITY);
                    let mut hi = -lo;
                    for v in group.iter().flat_map(|&t| m.vertices(t)) {
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                    Leaf::new(lo, hi)
                })
                .collect(),
        )
    }
    fn build(mut leaves: Vec<Leaf>) -> Self {
        let mut tree = FlatBvh::build(&mut leaves);
        tree.shrink_to_fit();
        Self(tree)
    }
    fn bytes(&self) -> usize {
        self.0.capacity() * size_of::<FlatNode<f32, 3>>()
    }
    fn visit(&self, ray: Ray, mut f: impl FnMut(usize)) {
        // Flat branches guard every leaf except a singleton root.
        let mut i = 0;
        while let Some(node) = self.0.get(i) {
            i = node.exit_index as usize;
            if node.is_leaf() {
                f(node.shape_index as usize);
            } else if ray.overlaps(&node.aabb) {
                i = node.entry_index as usize;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Ray {
    o: DVec3,
    d: DVec3,
}
impl Packet {
    /// Exhaustive ray query, returning only the face key.
    pub fn pick(&self, o: [f32; 3], d: [f32; 3]) -> Option<u32> {
        self.pick_where(o, d, |_| true)
    }
    pub(crate) fn pick_where(
        &self,
        o: [f32; 3],
        d: [f32; 3],
        accept: impl Fn(f64) -> bool,
    ) -> Option<u32> {
        if self
            .triangles
            .iter()
            .flatten()
            .any(|&i| i as usize >= self.positions.len())
        {
            return None;
        }
        let ray = Ray {
            o: Vec3::from(o).as_dvec3(),
            d: Vec3::from(d).as_dvec3(),
        };
        self.triangles
            .iter()
            .zip(&self.faces)
            .filter_map(|(&triangle, &face)| {
                let t = ray.intersect(self.vertices(triangle))?;
                (t >= 0. && t.is_finite() && accept(t)).then_some((t, face))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, face)| face)
    }
}
impl Ray {
    // Include parallel rays lying on a slab. The upstream ray treats these as misses.
    fn overlaps(self, aabb: &Aabb<f32, 3>) -> bool {
        let mut near = 0f64;
        let mut far = f64::INFINITY;
        for axis in 0..3 {
            let lo = aabb.min[axis].next_down() as f64 - self.o[axis];
            let hi = aabb.max[axis].next_up() as f64 - self.o[axis];
            let d = self.d[axis];
            if d == 0. {
                if lo > 0. || hi < 0. {
                    return false;
                }
                continue;
            }
            let (a, b) = (lo / d, hi / d);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return false;
            }
        }
        true
    }
    fn intersect(self, vertices: [Vec3; 3]) -> Option<f64> {
        let [a, b, c] = vertices.map(|v| v.as_dvec3());
        let e = b - a;
        let f = c - a;
        let h = self.d.cross(f);
        let det = e.dot(h);
        if det == 0. {
            return None;
        }
        let s = self.o - a;
        let u = s.dot(h) / det;
        if !(0. ..=1.).contains(&u) {
            return None;
        }
        let q = s.cross(e);
        let v = self.d.dot(q) / det;
        (v >= 0. && u + v <= 1.).then(|| f.dot(q) / det)
    }
}
