//! Shared mesh preparation, style and submission counters for viewport renderers.
use super::{Hit, Packet};
use std::{borrow::Cow, collections::HashMap};
type Point = [f32; 3];

#[path = "quality.rs"]
mod quality;
pub use quality::{Appearance, Targets};

#[derive(Clone, Copy, Debug, Default)]
pub struct Style {
    pub selected: Option<Hit>,
    pub whole_part: bool,
    pub edges: bool,
}

/// Buffer payloads queued by this pipeline. Excludes GPU-side copies, textures
/// and implementation-specific allocation overhead.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Writes {
    pub bytes: u64,
    pub uploads: u64,
    pub allocations: u64,
}

impl Writes {
    pub fn write(&mut self, bytes: u64, allocated: bool) {
        self.bytes += bytes;
        self.uploads += 1;
        self.allocations += u64::from(allocated);
    }

    fn add(&mut self, delta: Self) {
        self.bytes += delta.bytes;
        self.uploads += delta.uploads;
        self.allocations += delta.allocations;
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Counters {
    pub geometry: Writes,
    pub instances: Writes,
    pub uniforms: Writes,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

impl Counters {
    pub fn add(&mut self, delta: Self) {
        self.geometry.add(delta.geometry);
        self.instances.add(delta.instances);
        self.uniforms.add(delta.uniforms);
        self.hits += delta.hits;
        self.misses += delta.misses;
        self.evictions += delta.evictions;
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Metrics {
    pub uncached: bool,
    pub frame: Counters,
    pub total: Counters,
    pub entries: usize,
    pub resident_bytes: u64,
    pub inactive_bytes: u64,
    pub inactive_packet_bytes: u64,
}

pub fn check_size<T>(label: &str, data: &[T], limit: u64) -> Result<(), String> {
    let size = size_of_val(data) as u64;
    if size == 0 || size > limit {
        return Err(format!(
            "{label}: invalid buffer size {size} (limit {limit})"
        ));
    }
    Ok(())
}

/// Indexed vertex streams with unambiguous per-vertex face IDs.
pub struct Streams<'a> {
    pub positions: Cow<'a, [Point]>,
    pub normals: Cow<'a, [Point]>,
    pub triangles: Cow<'a, [[u32; 3]]>,
    pub faces: Vec<u32>,
    pub lines: Cow<'a, [[Point; 2]]>,
}

impl<'a> Streams<'a> {
    pub fn check(&self, limit: u64) -> Result<(), String> {
        check_size("positions", &self.positions, limit)?;
        check_size("normals", &self.normals, limit)?;
        check_size("faces", &self.faces, limit)?;
        check_size("indices", &self.triangles, limit)?;
        if !self.lines.is_empty() {
            check_size("lines", &self.lines, limit)?;
        }
        if self.triangles.len() > u32::MAX as usize / 3 || self.lines.len() > u32::MAX as usize / 2
        {
            return Err("draw count exceeds u32".into());
        }
        Ok(())
    }

    /// Prepare validated streams. Recheck mutable packet data before indexing.
    pub fn new(p: &'a Packet) -> Result<Self, String> {
        p.validate()?;
        // WebGL2 has no portable per-primitive ID. Borrow the original streams
        // unless an index belongs to multiple faces; split just those seams.
        let mut positions = Cow::Borrowed(p.positions.as_slice());
        let mut normals = Cow::Borrowed(p.normals.as_slice());
        let mut triangles = Cow::Borrowed(p.triangles.as_slice());
        let mut faces = vec![0; p.positions.len()];
        for (&tri, &face) in p.triangles.iter().zip(&p.faces) {
            for i in tri {
                faces[i as usize] = face;
            }
        }
        let mut splits = HashMap::new();
        for (t, (&tri, &face)) in p.triangles.iter().zip(&p.faces).enumerate() {
            for (j, i) in tri.into_iter().enumerate() {
                if faces[i as usize] != face {
                    triangles.to_mut()[t][j] = *splits.entry((i, face)).or_insert_with(|| {
                        positions.to_mut().push(p.positions[i as usize]);
                        normals.to_mut().push(p.normals[i as usize]);
                        faces.push(face);
                        (faces.len() - 1) as u32
                    });
                }
            }
        }
        let lines = if p.edges.is_empty() {
            Cow::Owned(p.feature_edges())
        } else {
            Cow::Borrowed(p.edges.as_slice())
        };
        Ok(Self {
            positions,
            normals,
            triangles,
            faces,
            lines,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn borrow_streams_except_shared_face_seams() {
        let mut p = Packet::fixed();
        let s = Streams::new(&p).unwrap();
        assert_eq!(s.lines.len(), 12);
        assert!(matches!(s.positions, Cow::Borrowed(_)));
        assert!(matches!(s.triangles, Cow::Borrowed(_)));
        drop(s);
        p.faces[0] = u32::MAX;
        p.edges = vec![[p.positions[0], p.positions[1]]];
        let s = Streams::new(&p).unwrap();
        assert_eq!(s.positions.len(), p.positions.len() + 2);
        assert!(matches!(s.lines, Cow::Borrowed(_)));
        assert_eq!(*s.lines, p.edges);
        for (t, tri) in s.triangles.iter().enumerate() {
            for (j, &i) in tri.iter().enumerate() {
                let old = p.triangles[t][j] as usize;
                assert_eq!(s.positions[i as usize], p.positions[old]);
                assert_eq!(s.normals[i as usize], p.normals[old]);
                assert_eq!(s.faces[i as usize], p.faces[t]);
            }
        }
    }
}
