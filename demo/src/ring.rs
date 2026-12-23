use dioxus_viewport::prelude::Mesh;
use glam::Vec3;

// Revolve a closed stepped annular section, splitting each hard edge.
pub(super) fn ring(bore: f32, radius: f32) -> Mesh {
    let mut positions = vec![];
    let mut normals = vec![];
    let mut triangles = vec![];
    let mut faces = vec![];
    let section = [
        (bore, 0.),
        (radius, 0.),
        (radius, 6.),
        (radius * 0.68, 6.),
        (radius * 0.68, 3.),
        (bore, 3.),
        (bore, 0.),
    ];
    for (face, pair) in section.windows(2).enumerate() {
        let [(a, z), (b, h)] = [pair[0], pair[1]];
        let base = positions.len() as u32;
        for i in 0..96 {
            let (s, c) = (std::f32::consts::TAU * i as f32 / 96.).sin_cos();
            let radial = Vec3::new(c, s, 0.);
            let n = (radial * (h - z) - Vec3::Z * (b - a)).normalize();
            for (r, t) in pair {
                positions.push((radial * *r + Vec3::Z * *t).into());
                normals.push(n.into());
            }
            let j = base + i * 2;
            let k = base + (i + 1) % 96 * 2;
            triangles.extend([[j, k, j + 1], [j + 1, k, k + 1]]);
            faces.extend([face as u32; 2]);
        }
    }
    let mut m = Mesh::new(1, positions, normals, triangles, faces).unwrap();
    m.edges = m.feature_edges();
    m
}
