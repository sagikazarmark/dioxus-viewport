#![cfg(not(target_arch = "wasm32"))]

use dioxus_viewport_core::{
    Body, InstanceId, Packet, PartId, Pose, Projection, Scene, render::Appearance,
};
use glam::{Mat3, Mat4, Vec3};
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence;
use std::sync::Arc;

// Heights change the triangle planes without changing winding. The grid spans
// multiple picking leaves, including triangles sharing vertices across leaves.
fn terrain(heights: [i8; 25], scale: f32) -> Packet {
    let mut triangles = Vec::new();
    let mut positions = Vec::new();
    for (i, z) in heights.into_iter().enumerate() {
        let (x, y) = (i % 5, i / 5);
        positions.push([x as f32 * scale, y as f32 * scale, z as f32 / 128. * scale]);
        if x < 4 && y < 4 {
            let a = i as u32;
            triangles.extend([[a, a + 1, a + 6], [a, a + 6, a + 5]]);
        }
    }
    Packet::indexed(positions, triangles, vec![[0., 0., 1.]; 25]).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_failure_persistence(
        FileFailurePersistence::Direct("proptest-regressions/properties.txt")
    ))]

    #[test]
    fn picking_after_reposition(
        heights in any::<[i8; 25]>(),
        exponent in -8..=8,
        placements in prop::collection::vec(
            (prop::array::uniform3(-4i8..=4), -180i16..=180, -90i8..=90, any::<bool>()),
            1..=8,
        ),
        yaw in -3f32..3.,
        pitch in -2.4f32..0.8,
        aspect in 0.4f32..2.5,
        cursor in [0f32..=1., 0f32..=1.],
    ) {
        let scale = 2f32.powi(exponent);
        let mesh = Arc::new(terrain(heights, scale));
        let mut bodies: Vec<_> = placements.iter().enumerate().map(|(i, &(_, _, _, visible))| {
            let mut body = Body::new(mesh.clone(), InstanceId(i as u32), PartId(0));
            body.visible = i == 0 || visible;
            body
        }).collect();
        let initial = Scene::new(bodies.clone()).unwrap();
        let mut poses = Vec::new();
        for (body, (shift, z, x, _)) in bodies.iter_mut().zip(placements) {
            let rotation = Mat3::from_rotation_z((z as f32).to_radians())
                * Mat3::from_rotation_x((x as f32).to_radians());
            body.rotation = rotation.to_cols_array_2d();
            body.translation = shift.map(|v| v as f32 * scale);
            poses.push((body.rotation, body.translation));
        }
        let moved = initial.reposition(&poses).unwrap();
        let rebuilt = Scene::new(bodies).unwrap();
        prop_assert_eq!(moved.bounds(), rebuilt.bounds());

        // Aim at a visible body's triangle as well as a random pixel, so a
        // sparse layout doesn't reduce the comparison to a series of misses.
        let local = mesh.triangles[0].map(|i| Vec3::from(mesh.positions[i as usize]));
        let centroid = local.into_iter().sum::<Vec3>() / 3.;
        let world = Mat3::from_cols_array_2d(&poses[0].0) * centroid + Vec3::from(poses[0].1);
        let pose = Pose { yaw, pitch, ..Pose::default() };
        for projection in [Projection::Orthographic, Projection::Perspective] {
            let camera = pose.view(&rebuilt, aspect, projection);
            let matrix = Mat4::from_cols_array(&camera.matrix);
            let point = matrix.project_point3(world);
            for [x, y] in [cursor, [0.5, 0.5], [(1. + point.x) / 2., (1. - point.y) / 2.]] {
                let hit = moved.pick(&camera, x, y);
                prop_assert_eq!(hit, rebuilt.pick_linear(&camera, x, y));
                if let Some(hit) = hit {
                    prop_assert!(moved.contains_hit(hit));
                    let ndc = matrix.project_point3(hit.position.into());
                    prop_assert!((ndc.x - (2. * x - 1.)).abs() < 1e-5);
                    prop_assert!((ndc.y - (1. - 2. * y)).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn rejects_invalid_indices(triangle in 0..32usize, corner in 0..3usize, index in 25..=u32::MAX) {
        let mut mesh = terrain([0; 25], 1.);
        mesh.triangles[triangle][corner] = index;
        prop_assert!(Scene::try_single(mesh).is_err());
    }

    #[cfg(feature = "wire")]
    #[test]
    fn wire_roundtrip(
        heights in any::<[i8; 25]>(),
        revision in any::<u32>(),
        shift in prop::array::uniform3(-64i8..=64),
    ) {
        let mut mesh = terrain(heights, 1.);
        mesh.revision = revision;
        mesh.edges = mesh.feature_edges();
        prop_assert_eq!(&Packet::decode(&mesh.encode()).unwrap(), &mesh);
        let mut body = Body::new(mesh.into(), InstanceId(1), PartId(2));
        let mut copy = body.clone();
        copy.instance = InstanceId(3);
        body.translation = shift.map(f32::from);
        let scene = Scene::new(vec![body, copy]).unwrap();
        let bytes = scene.encode();
        let decoded = Scene::decode(&bytes).unwrap();
        prop_assert_eq!(decoded.bounds(), scene.bounds());
        prop_assert_eq!(decoded.encode(), bytes);
    }

    #[test]
    fn render_targets_fit_budget(
        css in [0.01f64..8192., 0.01f64..8192.],
        dpr in 0.5f64..4.,
        scale in 0.5f64..=1.5,
        views in 1u32..=32,
        budget_mib in 128u32..=512,
        max_side in 1u32..=8192,
        msaa in any::<bool>(),
        resolve in any::<bool>(),
        directional in any::<bool>(),
    ) {
        let appearance = Appearance {
            scale, views, budget_mib, msaa, directional, lights: Some([0.5; 4]),
            ..Appearance::default()
        };
        let t = appearance.targets(css, dpr, max_side, resolve);
        prop_assert!(t.bytes * 2 * u64::from(views) <= u64::from(budget_mib) << 20);
        prop_assert!(t.pixels.iter().all(|&n| n <= max_side.min(4096)));
        prop_assert!(t.samples == 1 || (t.samples == 4 && msaa && resolve));
        if t.bytes == 0 {
            prop_assert_eq!(t.pixels, [0, 0]);
            prop_assert!(directional && (max_side < 1024 || budget_mib <= 8 * views));
        } else {
            prop_assert!(!t.pixels.contains(&0));
            let pixels = u64::from(t.pixels[0]) * u64::from(t.pixels[1]);
            let shadow = if directional { 4 << 20 } else { 0 };
            let bytes_per_pixel = if t.samples == 4 { 36 } else { 8 };
            prop_assert_eq!(t.bytes, pixels * bytes_per_pixel + shadow);
        }
    }
}
