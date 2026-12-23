//! Right handed, millimetres, Z up. Face and part keys are revision-local.
#[cfg(feature = "wire")]
use bincode::Options;
use glam::{Mat4, Vec3, vec3};
#[cfg(feature = "wire")]
use serde::{Deserialize, Serialize};
pub mod render;
mod scene;
pub use scene::*;

// Fifth byte differs from the low byte of the legacy units string length (2).
#[cfg(feature = "wire")]
const PACKET_V1: &[u8] = b"CADPV\x01";

#[cfg(feature = "wire")]
fn encode_tagged(tag: &[u8], value: &impl Serialize) -> Vec<u8> {
    let mut bytes =
        Vec::with_capacity(tag.len() + bincode::serialized_size(value).unwrap() as usize);
    bytes.extend_from_slice(tag);
    bincode::serialize_into(&mut bytes, value).unwrap();
    bytes
}

#[cfg(feature = "wire")]
fn wire_options(bytes: &[u8]) -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(bytes.len() as u64)
        .reject_trailing_bytes()
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
pub struct Packet {
    pub revision: u32,
    pub units: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub faces: Vec<u32>,
    pub parts: Option<Vec<u32>>,
    pub bounds: [[f32; 3]; 2],
    #[cfg_attr(feature = "wire", serde(default))]
    pub edges: Vec<[[f32; 3]; 2]>,
}
fn bounds(p: &[[f32; 3]]) -> [[f32; 3]; 2] {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for &v in p {
        lo = lo.min(v.into());
        hi = hi.max(v.into());
    }
    [lo.into(), hi.into()]
}
// The builder's SAH cost uses 2 * squared diagonal * leaf count.
// Validate the worst case before passing even finite coordinates to the builder.
fn valid_extent(lo: Vec3, hi: Vec3, count: usize) -> bool {
    let d2 = lo.distance_squared(hi);
    d2 > 0. && (lo + hi).is_finite() && (2. * d2 * count as f32).is_finite()
}
// Convert before subtracting. A rounded f32 cross can invent a nonzero
// area for collinear points, and squaring it can overflow or underflow.
fn face_normal(points: [Vec3; 3]) -> Option<Vec3> {
    let [a, b, c] = points.map(|v| v.as_dvec3());
    (b - a).cross(c - a).try_normalize().map(|n| n.as_vec3())
}
impl Packet {
    /// Build a millimetre mesh with revision 0 and zero-based face IDs in
    /// triangle order. Indices must wind counterclockwise as seen from outside.
    /// Supply one finite unit normal per vertex; split vertices at hard edges.
    /// Use `new` for explicit revision and face groups.
    pub fn indexed(
        positions: Vec<[f32; 3]>,
        indices: Vec<[u32; 3]>,
        normals: Vec<[f32; 3]>,
    ) -> Result<Self, String> {
        let count = u32::try_from(indices.len()).map_err(|_| "too many triangles")?;
        Self::new(0, positions, normals, indices, (0..count).collect())
    }

    pub fn new(
        revision: u32,
        positions: Vec<[f32; 3]>,
        normals: Vec<[f32; 3]>,
        triangles: Vec<[u32; 3]>,
        faces: Vec<u32>,
    ) -> Result<Self, String> {
        let p = Self {
            revision,
            units: "mm".into(),
            bounds: bounds(&positions),
            positions,
            normals,
            triangles,
            faces,
            parts: None,
            edges: Vec::new(),
        };
        p.validate()?;
        Ok(p)
    }
    pub fn validate(&self) -> Result<(), String> {
        let n = self.triangles.len();
        if n == 0 || self.positions.is_empty() {
            return Err("a mesh needs vertices and at least one triangle".into());
        }
        if self.positions.len() != self.normals.len()
            || self
                .normals
                .iter()
                .any(|&v| !(0.99..1.01).contains(&Vec3::from(v).length()))
        {
            return Err("expected one finite unit normal per vertex".into());
        }
        if self.positions.iter().flatten().any(|v| !v.is_finite()) {
            return Err("non-finite vertex coordinate".into());
        }
        if self.units != "mm"
            || n > u32::MAX as usize
            || self.faces.len() != n
            || self.parts.as_ref().is_some_and(|p| p.len() != n)
            || self.positions.len() > u32::MAX as usize
            || self.bounds != bounds(&self.positions)
            || !valid_extent(self.bounds[0].into(), self.bounds[1].into(), n)
            || self
                .edges
                .iter()
                .any(|[a, b]| a == b || a.iter().chain(b).any(|x| !x.is_finite()))
        {
            return Err("invalid packet dimensions, units, bounds, normals or edges".into());
        }
        let [lo, hi] = self.bounds.map(Vec3::from);
        let magnitude = lo.abs().max(hi.abs()).max_element();
        if magnitude.next_up() - magnitude > lo.distance(hi) * 0.01 {
            return Err("insufficient packet precision; recenter the mesh near the origin".into());
        }
        for &t in &self.triangles {
            if t.iter().any(|&i| i as usize >= self.positions.len()) {
                return Err("index out of range".into());
            }
            let [a, b, c] = self.vertices(t).map(|p| p.as_dvec3());
            let normal = (b - a).cross(c - a);
            if t.iter()
                .any(|&i| normal.dot(Vec3::from(self.normals[i as usize]).as_dvec3()) <= 0.)
            {
                return Err("degenerate triangle or reversed winding".into());
            }
        }
        Ok(())
    }
    /// Boundary and crease segments, welding coincident split vertices exactly.
    pub fn feature_edges(&self) -> Vec<[[f32; 3]; 2]> {
        use std::collections::BTreeMap;
        if self.validate().is_err() {
            return vec![];
        }
        let mut lines = BTreeMap::new();
        for &triangle in &self.triangles {
            let [a, b, c] = self.vertices(triangle);
            let Some(normal) = face_normal([a, b, c]) else {
                continue;
            };
            let [a, b, c] =
                [a, b, c].map(|v| v.to_array().map(|x| if x == 0. { 0 } else { x.to_bits() }));
            for mut line in [[a, b], [b, c], [c, a]] {
                line.sort_unstable();
                lines
                    .entry(line)
                    .and_modify(|(first, show): &mut (Option<Vec3>, bool)| {
                        // Keep non-manifold edges regardless of triangle order.
                        *show = first
                            .take()
                            .is_none_or(|n| n.dot(normal) < 30f32.to_radians().cos());
                    })
                    .or_insert((Some(normal), true));
            }
        }
        lines
            .into_iter()
            .filter(|(_, (_, show))| *show)
            .map(|(line, _)| line.map(|p| p.map(f32::from_bits)))
            .collect()
    }
    fn vertices(&self, t: [u32; 3]) -> [Vec3; 3] {
        t.map(|i| self.positions[i as usize].into())
    }
    #[cfg(feature = "wire")]
    pub fn encode(&self) -> Vec<u8> {
        encode_tagged(PACKET_V1, self)
    }
    #[cfg(feature = "wire")]
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 128 * 1024 * 1024 {
            return Err("wire packet exceeds 128 MiB".into());
        }
        let m: Self = if let Some(payload) = bytes.strip_prefix(PACKET_V1) {
            wire_options(payload)
                .deserialize(payload)
                .map_err(|e| e.to_string())?
        } else if bytes.starts_with(b"CADPV") {
            return Err("missing or unsupported preview schema version".into());
        } else {
            // Legacy bincode has no field names or struct length.
            let (revision, units, positions, normals, triangles, faces, parts, bounds) =
                wire_options(bytes)
                    .deserialize(bytes)
                    .map_err(|e| e.to_string())?;
            Self {
                revision,
                units,
                positions,
                normals,
                triangles,
                faces,
                parts,
                bounds,
                edges: vec![],
            }
        };
        m.validate()?;
        Ok(m)
    }
    // Expand at face boundaries for identical, deterministic vertex lighting and highlight.
    pub fn shaded(&self, selected: Option<u32>) -> Vec<[f32; 6]> {
        if self
            .triangles
            .iter()
            .flatten()
            .any(|&i| i as usize >= self.positions.len().min(self.normals.len()))
        {
            return vec![];
        }
        let mut out = Vec::with_capacity(3 * self.faces.len());
        let light = vec3(-0.4, -0.5, 0.8).normalize();
        for (&t, &face) in self.triangles.iter().zip(&self.faces) {
            for i in t {
                let [x, y, z] = self.positions[i as usize];
                let k = 0.46 + 0.54 * light.dot(self.normals[i as usize].into()).max(0.);
                let [r, g, b] = if selected == Some(face) {
                    [1., 0.59, 0.14]
                } else {
                    [0.19 * k, 0.78 * k, 0.85 * k]
                };
                out.push([x, y, z, r, g, b]);
            }
        }
        out
    }
    pub fn stress(&self) -> Self {
        if self.validate().is_err() {
            return self.clone();
        }
        let side = (100000. / self.faces.len() as f32).sqrt().ceil() as u32;
        let mut m = self.clone();
        // Diagnostic copies only. Never multiply a large sparse packet
        // into an unbounded allocation or overflow an arbitrary face key.
        let copies = (side * side) as usize;
        if self.positions.len().max(self.edges.len()) > 3_000_000 / copies {
            return m;
        }
        let stride = self.faces.iter().max().unwrap().wrapping_add(1);
        for i in 1..side * side {
            let offset = m.positions.len() as u32;
            let shift = |[x, y, z]: [f32; 3]| {
                [
                    x + (i % side) as f32 * 140.,
                    y + (i / side) as f32 * 140.,
                    z,
                ]
            };
            m.positions
                .extend(self.positions.iter().copied().map(shift));
            m.edges
                .extend(self.edges.iter().map(|line| line.map(shift)));
            m.normals.extend(&self.normals);
            m.triangles
                .extend(self.triangles.iter().map(|t| t.map(|j| j + offset)));
            m.faces.extend(
                self.faces
                    .iter()
                    .map(|f| f.wrapping_add(i.wrapping_mul(stride))),
            );
        }
        m.parts = None;
        m.bounds = bounds(&m.positions);
        m
    }
    pub fn fixed() -> Self {
        let mut p = vec![];
        let mut n = vec![];
        let mut t = vec![];
        let mut keys = vec![];
        // Tapered block with an asymmetric sloping roof. Bottom, roof, front, right, back, left.
        let corners = [
            [0., 0., 0.],
            [90., 0., 0.],
            [90., 60., 0.],
            [0., 60., 0.],
            [0., 0., 14.],
            [90., 0., 38.],
            [90., 60., 38.],
            [0., 60., 14.],
        ];
        for (k, ids) in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ]
        .into_iter()
        .enumerate()
        {
            let [a, b, c, _] = ids.map(|i| Vec3::from(corners[i]));
            let i = p.len() as u32;
            n.extend([(b - a).cross(c - a).normalize().to_array(); 4]);
            p.extend(ids.map(|i| corners[i]));
            t.extend([[i, i + 1, i + 2], [i, i + 2, i + 3]]);
            keys.extend([k as u32; 2]);
        }
        Self::new(0, p, n, t, keys).unwrap()
    }
    #[cfg(feature = "stl")]
    /// Parse binary STL in mm. Bound input size before reading untrusted files.
    /// Missing (zero) facet normals are reconstructed from winding.
    pub fn binary_stl(data: &[u8]) -> Result<Self, String> {
        if data.len() < 84
            || data.len() > 84 + 50 * 1_000_000
            || data.len() as u64
                != 84 + 50 * u32::from_le_bytes(data[80..84].try_into().unwrap()) as u64
        {
            return Err("invalid binary STL".into());
        }
        let mut p = vec![];
        let mut n = vec![];
        let mut t = vec![];
        for f in data[84..].as_chunks::<50>().0 {
            let v: [f32; 12] = std::array::from_fn(|i| {
                f32::from_le_bytes(f[4 * i..4 * i + 4].try_into().unwrap())
            });
            let j = u32::try_from(p.len())
                .ok()
                .filter(|j| *j <= u32::MAX - 3)
                .ok_or("too many STL vertices")?;
            t.push([j, j + 1, j + 2]);
            let mut normal = [v[0], v[1], v[2]];
            if normal == [0.; 3] {
                let [a, b, c] = [3, 6, 9].map(|i| vec3(v[i], v[i + 1], v[i + 2]));
                normal = face_normal([a, b, c])
                    .ok_or("invalid or degenerate STL facet")?
                    .to_array();
            }
            for a in v[3..].as_chunks::<3>().0 {
                p.push([a[0], a[1], a[2]]);
                n.push(normal);
            }
        }
        let keys = (0..t.len() as u32).collect();
        Self::new(0, p, n, t, keys)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Orientation {
    Isometric,
    Front,
    Side,
    Top,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Projection {
    Orthographic,
    Perspective,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: [f32; 3],
    pub center: [f32; 3],
    pub height: f32,
    pub far: f32,
    pub matrix: [f32; 16],
    pub axes: [f32; 6],
    right: Vec3,
    up: Vec3,
    dir: Vec3,
    aspect: f32,
    projection: Projection,
    near: f32,
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub yaw: f32,
    pub pitch: f32,
    pub pan: [f32; 2],
    pub zoom: f32,
}
impl Pose {
    /// Camera looking from any face, edge or corner of a Z-up orientation cube.
    pub fn from_direction([x, y, z]: [i8; 3]) -> Option<Self> {
        if [x, y, z] == [0; 3] || [x, y, z].iter().any(|v| !(-1..=1).contains(v)) {
            return None;
        }
        let [x, y, z] = [x, y, z].map(f32::from);
        let azimuth = if x == 0. && y == 0. { 0. } else { x.atan2(-y) };
        Some(Self {
            yaw: azimuth - 0.48,
            pitch: z.atan2(x.hypot(y)) - 0.85,
            ..Default::default()
        })
    }

    pub fn is_valid(&self) -> bool {
        self.yaw.is_finite()
            && self.pitch.is_finite()
            && self.pan.iter().all(|v| v.is_finite() && v.abs() <= 1e6)
            && (-3. ..=3.).contains(&self.zoom)
    }
    pub fn oriented(orientation: Orientation) -> Self {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
        let (azimuth, elevation) = match orientation {
            Orientation::Isometric => (FRAC_PI_4, (1f32 / 3f32.sqrt()).asin()),
            Orientation::Front => (0., 0.),
            Orientation::Side => (FRAC_PI_2, 0.),
            Orientation::Top => (0., FRAC_PI_2),
        };
        Self {
            yaw: azimuth - 0.48,
            pitch: elevation - 0.85,
            ..Self::default()
        }
    }
    pub fn drag(&mut self, dx: f32, dy: f32, aspect: f32, pan: bool) {
        if !dx.is_finite() || !dy.is_finite() || !aspect.is_finite() || aspect <= 0. {
            return;
        }
        if pan {
            let scale = self.scale(aspect);
            self.pan[0] -= dx * scale;
            self.pan[1] += dy * scale;
        } else {
            self.yaw -= dx * 4.;
            self.pitch = (self.pitch + dy * 4.).clamp(
                -std::f32::consts::FRAC_PI_2 - 0.85,
                std::f32::consts::FRAC_PI_2 - 0.85,
            );
        }
    }
    fn scale(&self, aspect: f32) -> f32 {
        1.07 / (aspect.min(1.) * self.zoom.exp())
    }
    pub fn wheel(&mut self, delta_y: f32) {
        if delta_y.is_finite() {
            self.zoom = (self.zoom - delta_y * 0.001).clamp(-3., 3.)
        }
    }
    pub fn fit(&mut self) {
        self.pan = [0.; 2];
        self.zoom = 0.;
    }
    pub fn view(&self, scene: &Scene, aspect: f32, projection: Projection) -> Camera {
        self.frame(scene.bounds(), aspect, projection)
    }
    pub fn camera(&self, packet: &Packet, aspect: f32) -> Camera {
        self.frame(packet.bounds, aspect, Projection::Orthographic)
    }
    /// Frame explicit world bounds, e.g. the pre-drag bounds of a moving scene.
    pub fn frame(&self, bounds: [[f32; 3]; 2], aspect: f32, projection: Projection) -> Camera {
        let aspect = if aspect.is_finite() && aspect > 0. {
            aspect
        } else {
            1.
        };
        let [lo, hi] = bounds.map(Vec3::from);
        let size = lo.distance(hi);
        let height = size * self.scale(aspect);
        let (s, c) = (self.yaw + 0.48).sin_cos();
        let limit = std::f32::consts::FRAC_PI_2;
        let (p, q) = (self.pitch + 0.85).clamp(-limit, limit).sin_cos();
        let snap = |v: f32| if v.abs() < 1e-7 { 0. } else { v };
        let (s, c, q) = (snap(s), snap(c), snap(q));
        let dir = vec3(-s * q, c * q, -p);
        let right = vec3(c, s, 0.);
        let up = right.cross(dir);
        let center = (lo + hi) * 0.5 + (right * self.pan[0] + up * self.pan[1]) * size;
        let eye = center - dir * size * 2.;
        let far = size * 4.;
        let w = height * aspect * 0.5;
        let h = height * 0.5;
        let near = size * 0.5;
        let matrix = match projection {
            Projection::Orthographic => Mat4::orthographic_rh(-w, w, -h, h, near, far),
            Projection::Perspective => {
                Mat4::perspective_rh(2. * (h / (size * 2.)).atan(), aspect, near, far)
            }
        } * Mat4::look_to_rh(eye, dir, up);
        Camera {
            eye: eye.into(),
            center: center.into(),
            height,
            far,
            matrix: matrix.to_cols_array(),
            axes: [right.x, -up.x, right.y, -up.y, right.z, -up.z],
            right,
            up,
            dir,
            aspect,
            near,
            projection,
        }
    }
}
impl Camera {
    /// Camera-space direction (+Z toward the viewer) and perspective flag.
    pub fn light_vector(&self, [x, y, z]: [f32; 3]) -> [f32; 4] {
        (self.right * x + self.up * y - self.dir * z)
            .extend(if self.projection == Projection::Perspective {
                1.
            } else {
                0.
            })
            .into()
    }
    fn ray(&self, x: f32, y: f32) -> Option<(Vec3, Vec3)> {
        if !(0. ..=1.).contains(&x) || !(0. ..=1.).contains(&y) {
            return None;
        }
        let offset = (self.right * ((x - 0.5) * self.aspect) + self.up * (0.5 - y)) * self.height;
        let eye = Vec3::from(self.eye);
        Some(match self.projection {
            Projection::Orthographic => (eye + offset, self.dir),
            Projection::Perspective => (eye, (self.dir * (self.far * 0.5) + offset).normalize()),
        })
    }
    pub fn hit(&self, m: &Packet, x: f32, y: f32) -> Option<u32> {
        let (o, d) = self.ray(x, y)?;
        let depth_scale = d.as_dvec3().dot(self.dir.as_dvec3());
        m.pick_where(o.into(), d.into(), |t| {
            (self.near as f64..self.far as f64).contains(&(t * depth_scale))
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(feature = "wire")]
    fn roundtrip() {
        let mut m = Packet::fixed();
        assert_eq!(Packet::decode(&m.encode()).unwrap(), m);
        m.faces.pop();
        assert!(Packet::decode(&m.encode()).is_err());
    }
    #[test]
    fn malformed() {
        for i in 0..4 {
            let mut m = Packet::fixed();
            match i {
                0 => m.positions[0][0] = f32::NAN,
                1 => m.triangles[0][2] = 999,
                2 => m.triangles[0].swap(1, 2),
                _ => m.normals[1] = [0.; 3],
            };
            assert!(m.validate().is_err())
        }
    }
    #[test]
    fn nearest_and_group() {
        let m = Packet::fixed();
        assert_eq!(m.pick([30., 20., 80.], [0., 0., -1.]), Some(1));
        assert_eq!(m.pick([-1., 20., 80.], [0., 0., -1.]), None);
        assert_eq!(m.shaded(Some(1)).iter().filter(|v| v[3] == 1.).count(), 6);
    }
    #[test]
    fn fit() {
        let m = Packet::fixed();
        for a in [0.4, 1.6] {
            let cam = Pose::default().camera(&m, a);
            for p in &m.positions {
                let v = Mat4::from_cols_array(&cam.matrix).project_point3((*p).into());
                assert!(v.abs().max_element() < 1. && v.z > 0.)
            }
        }
    }
}
