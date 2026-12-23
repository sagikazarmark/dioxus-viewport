use dioxus_viewport_core::{
    Body, InstanceId, Orientation, Packet, PartId, Pose, Projection, Scene,
};
use glam::{DMat4, DVec3, Mat3};
use std::sync::Arc;

fn triangle(scale: f32) -> Packet {
    Packet::indexed(
        vec![[0.; 3], [scale, 0., 0.], [0., scale, 0.]],
        vec![[0, 1, 2]],
        vec![[0., 0., 1.]; 3],
    )
    .unwrap()
}

#[test]
fn winding_and_precision() {
    let e = 2f32.powi(-22);
    let bad = vec![[e, 3. * e, 0.], [1., 3., 0.], [2., 6., 0.]];
    assert!(Packet::indexed(bad, vec![[0, 1, 2]], vec![[0., 0., -1.]; 3]).is_err());
    let d = 1. / 4096.;
    let thin = vec![[0.; 3], [1. + d, 1., 0.], [1. + 2. * d, 1. + d, 0.]];
    assert!(Packet::indexed(thin, vec![[0, 1, 2]], vec![[0., 0., 1.]; 3]).is_ok());
    let mut body = Body::new(triangle(0.01).into(), InstanceId(1), PartId(1));
    body.translation[2] = 1e6;
    assert!(Scene::new(vec![body]).is_err());
    let mut bad = triangle(1.);
    bad.triangles[0][0] = u32::MAX;
    assert!(dioxus_viewport_core::render::Streams::new(&bad).is_err());
    assert!(bad.pick([0.; 3], [0.; 3]).is_none());
    assert!(Scene::try_single(bad).is_err());
}

#[test]
fn fixed_camera_clips_packet_rays() {
    let cam = Pose::oriented(Orientation::Top).frame(
        [[-1.5, -2., 0.], [1.5, 2., 0.]],
        1.,
        Projection::Orthographic,
    );
    for z in [-10., -9.99] {
        let p = Packet::indexed(
            vec![[-1., -1., z], [1., -1., z], [0., 1., z]],
            vec![[0, 1, 2]],
            vec![[0., 0., 1.]; 3],
        )
        .unwrap();
        assert_eq!(cam.hit(&p, 0.5, 0.5).is_some(), z > -10.);
        assert_eq!(Scene::single(p).pick(&cam, 0.5, 0.5).is_some(), z > -10.);
    }
    let camera = Pose::oriented(Orientation::Top).frame(
        [[0.; 3], [1., 1., 0.]],
        1.,
        Projection::Orthographic,
    );
    let mut m = triangle(1.);
    for v in &mut m.positions {
        v[2] = -10.;
    }
    m.bounds[0][2] = -10.;
    m.bounds[1][2] = -10.;
    assert_eq!(m.pick([0.25, 0.25, 1.], [0., 0., -1.]), Some(0));
    assert_eq!(camera.hit(&m, 0.4, 0.6), None);
}

#[cfg(feature = "stl")]
#[test]
fn stl_normals_and_lengths() {
    let mut far = vec![0; 134];
    far[80] = 1;
    for offset in [104, 116, 128] {
        far[offset..offset + 4].copy_from_slice(&1e6f32.to_le_bytes());
    }
    for offset in [108, 124] {
        far[offset..offset + 4].copy_from_slice(&1f32.to_le_bytes());
    }
    assert!(Packet::binary_stl(&far).unwrap_err().contains("precision"));
    for scale in [1e-12f32, 1., 1e10] {
        let mut bytes = vec![0; 134];
        bytes[80] = 1;
        bytes[108..112].copy_from_slice(&scale.to_le_bytes());
        bytes[124..128].copy_from_slice(&scale.to_le_bytes());
        assert_eq!(Packet::binary_stl(&bytes).unwrap(), triangle(scale));
        for n in 0..134 {
            assert!(Packet::binary_stl(&bytes[..n]).is_err());
        }
        bytes.push(0);
        assert!(Packet::binary_stl(&bytes).is_err());
    }
}

fn random(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    *seed
}

#[cfg(feature = "wire")]
#[test]
fn bounded_decode_mutations() {
    let mut seed = 0x572a;
    let m = triangle(1.);
    let bytes = m.encode();
    let scene = Scene::single(m).encode();
    for end in 0..scene.len() {
        assert!(Scene::decode(&scene[..end]).is_err());
    }
    for _ in 0..4096 {
        for src in [&bytes, &scene] {
            let mut input = src.clone();
            input[random(&mut seed) as usize % src.len()] ^= 1 << (random(&mut seed) % 8);
            if let Ok(p) = Packet::decode(&input) {
                p.validate().unwrap();
            }
            if let Ok(s) = Scene::decode(&input) {
                assert_eq!(Scene::decode(&s.encode()).unwrap().bounds(), s.bounds());
            }
        }
    }
}

#[test]
fn seeded_independent_plane_oracle() {
    // Intersect an unprojected segment with horizontal planes and solve
    // two 2D coordinates. No production ray, triangle or slab test.
    let mut seed = 0x646;
    let shared = Arc::new(triangle(2.));
    for count in [1, 16, 32, 64] {
        let bodies = (0..count)
            .map(|i| {
                let mut b = Body::new(shared.clone(), InstanceId(i), PartId(0));
                b.rotation = Mat3::from_rotation_z(i as f32 * 0.37).to_cols_array_2d();
                b.translation = [
                    (i % 4) as f32,
                    (i / 4 % 4) as f32,
                    (i % 7) as f32 * 0.4 + i as f32 * 0.001,
                ];
                b.visible = i % 5 != 4;
                b
            })
            .collect();
        let s = Scene::new(bodies).unwrap();
        for projection in [Projection::Orthographic, Projection::Perspective] {
            let cam = Pose::oriented(Orientation::Isometric).view(&s, 1.3, projection);
            let inv = DMat4::from_cols_array(&cam.matrix.map(f64::from)).inverse();
            let mut hits = 0;
            for _ in 0..1000 {
                let [x, y] = [(); 2].map(|_| random(&mut seed) as f32 / u32::MAX as f32);
                let unproject =
                    |z| inv.project_point3(DVec3::new(2. * x as f64 - 1., 1. - 2. * y as f64, z));
                let a = unproject(0.);
                let d = unproject(1.) - a;
                let mut expected = None;
                let mut nearest = 1.;
                for b in s.bodies().iter().filter(|b| b.visible) {
                    let t = DVec3::from_array(b.translation.map(f64::from));
                    let time = (t.z - a.z) / d.z;
                    let p = a + time * d - t;
                    let local = Mat3::from_cols_array_2d(&b.rotation).as_dmat3().inverse() * p;
                    if time >= 0.
                        && time < nearest
                        && local.x >= 0.
                        && local.y >= 0.
                        && local.x + local.y <= 2.
                    {
                        nearest = time;
                        expected = Some(b.instance);
                    }
                }
                let hit = s.pick(&cam, x, y);
                assert_eq!(hit, s.pick_linear(&cam, x, y));
                if let Some(h) = hit {
                    hits += 1;
                    assert!(
                        DVec3::from_array(h.position.map(f64::from)).distance(a + nearest * d)
                            < 1e-4
                    );
                    assert_eq!(expected, Some(h.instance));
                }
                assert_eq!(hit.is_some(), expected.is_some());
            }
            assert!(hits > 10);
        }
    }
}
