use dioxus_viewport_core::*;
use glam::{Mat3, Mat4, Vec3};
use std::sync::Arc;

fn body(id: u32, mesh: &Arc<Packet>, translation: [f32; 3]) -> Body {
    Body {
        mesh: mesh.clone(),
        rotation: Body::IDENTITY,
        tessellation: None,
        instance: InstanceId(id),
        part: PartId(42),
        translation,
        visible: true,
        color: [0.5; 3],
    }
}

#[test]
fn legacy_and_versioned_packets() {
    let mut packet = Packet::fixed();
    packet.revision = u32::from_le_bytes(*b"CADP");
    packet.parts = Some(vec![12; packet.faces.len()]);
    // Frozen legacy field sequence, including a revision colliding with the magic prefix.
    let legacy = bincode::serialize(&(
        packet.revision,
        &packet.units,
        &packet.positions,
        &packet.normals,
        &packet.triangles,
        &packet.faces,
        &packet.parts,
        packet.bounds,
    ))
    .unwrap();
    assert_eq!(Packet::decode(&legacy).unwrap(), packet);
    packet.edges.push([[0., 0., 0.], [90., 0., 0.]]);
    let current = packet.encode();
    assert_eq!(Packet::decode(&current).unwrap(), packet);
    for mut bytes in [legacy, current.clone()] {
        assert!(Packet::decode(&bytes[..bytes.len() - 1]).is_err());
        bytes.push(0);
        assert!(Packet::decode(&bytes).is_err());
    }
    let mut future = current;
    future[5] = u8::MAX;
    assert!(Packet::decode(&future).is_err());
    assert!(Packet::decode(b"CADPV").is_err());
    assert!(Packet::decode(&[255; 64]).is_err());
}

#[test]
fn malformed_metadata_and_stl() {
    for i in 0..7 {
        let mut packet = Packet::fixed();
        match i {
            0 => packet.units = "m".into(),
            1 => packet.bounds[0][0] += 1.,
            2 => packet.edges.push([[0.; 3]; 2]),
            3 => packet.edges.push([[f32::NAN; 3]; 2]),
            4 => packet.parts = Some(vec![4]),
            5 => packet.triangles[0][1] = packet.triangles[0][0],
            _ => packet.normals[1][0] = f32::INFINITY,
        }
        assert!(Packet::decode(&packet.encode()).is_err());
        assert!(Scene::new(vec![body(0, &Arc::new(packet), [0.; 3])]).is_err());
    }
    let mut stl = vec![0; 134];
    for n in [0u32, 1, 2, u32::MAX] {
        stl[80..84].copy_from_slice(&n.to_le_bytes());
        assert!(Packet::binary_stl(&stl).is_err());
    }
    assert!(Packet::binary_stl(&stl[..83]).is_err());
}

#[test]
fn crease_welds_split_vertices_and_hides_diagonals() {
    let mut block = Packet::fixed();
    block.positions[2][2] = -0.;
    // Synthetic per-triangle keys should not turn flat faces into wireframe.
    block.faces = (0..12).collect();
    let lines = block.feature_edges();
    assert_eq!(lines.len(), 12);
    assert_eq!(lines, block.feature_edges());
    let sheet = Packet::new(
        0,
        vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        vec![[0., 0., 1.]; 3],
        vec![[0, 1, 2]],
        vec![7],
    )
    .unwrap();
    assert_eq!(sheet.feature_edges().len(), 3);
}

#[test]
fn nearest_instance_identity_and_hidden_geometry() {
    let mut m = Packet::fixed();
    m.revision = 19;
    m.parts = Some(vec![88; 12]);
    let mesh = Arc::new(m);
    let mut hidden = body(7, &mesh, [10., -5., 1500.]);
    hidden.visible = false;
    let mut nearer = body(5, &mesh, [10., -5., 50.]);
    nearer.part = PartId(21);
    let scene = Scene::new(vec![body(1, &mesh, [10., -5., 0.]), nearer, hidden]).unwrap();
    assert_eq!(scene.bounds(), [[10., -5., 0.], [100., 55., 88.]]);
    for projection in [Projection::Orthographic, Projection::Perspective] {
        let camera = Pose::oriented(Orientation::Top).view(&scene, 1., projection);
        let h = scene.pick(&camera, 0.5, 0.5).unwrap();
        assert_eq!(
            (h.revision, h.part, h.instance, h.face),
            (19, PartId(21), InstanceId(5), FaceId(1))
        );
        assert_eq!(h.position, [55., 25., 76.]);
        assert_eq!(h.triangle, 2);
        assert!((h.distance - (camera.eye[2] - 76.)).abs() < 0.001);
        for (x, y) in [(0., 0.), (f32::NAN, 0.5), (1.1, 0.5)] {
            assert_eq!(scene.pick(&camera, x, y), None);
        }
    }
}

#[test]
fn axis_parallel_boundary_hit_and_clipped_surface() {
    let mesh = Arc::new(Packet::fixed());
    // Both world boxes meet at x=90. The center ray lies exactly on both slabs.
    let scene = Scene::new(vec![body(0, &mesh, [0.; 3]), body(1, &mesh, [90., 0., 0.])]).unwrap();
    let cam = Pose::oriented(Orientation::Top).view(&scene, 1., Projection::Orthographic);
    let hit = scene.pick(&cam, 0.5, 0.5).unwrap();
    assert_eq!(hit.position, [90., 30., 38.]);
    assert_eq!(hit.instance, InstanceId(0));
    assert_eq!(Some(hit), scene.pick_linear(&cam, 0.5, 0.5));

    // Reuse the same camera: one object falls behind the eye, one beyond far.
    let clipped = Scene::new(vec![
        body(0, &mesh, [45., 0., 1000.]),
        body(1, &mesh, [45., 0., -1000.]),
    ])
    .unwrap();
    assert_eq!(clipped.pick(&cam, 0.5, 0.5), None);
}

#[test]
fn rigid_instances_match_baked_mesh_and_reject_stale_hits() {
    let mesh = Arc::new(Packet::fixed());
    let shift = Vec3::new(133., -17., 5.);
    let rotation = Mat3::from_rotation_z(0.73) * Mat3::from_rotation_y(-0.49);
    let mut placed = body(5, &mesh, shift.into());
    placed.rotation = rotation.to_cols_array_2d();
    let other = body(1, &mesh, [-32., -17., 0.]);
    let scene = Scene::new(vec![other.clone(), placed.clone()]).unwrap();
    let scene = Scene::decode(&scene.encode()).unwrap();
    let transform = |p| rotation * Vec3::from(p);
    let baked = Packet::new(
        0,
        mesh.positions
            .iter()
            .map(|&p| (transform(p) + shift).into())
            .collect(),
        mesh.normals.iter().map(|&p| transform(p).into()).collect(),
        mesh.triangles.clone(),
        mesh.faces.clone(),
    )
    .unwrap();
    let reference = Scene::new(vec![other, body(5, &Arc::new(baked), [0.; 3])]).unwrap();
    for (a, b) in scene.bounds().into_iter().zip(reference.bounds()) {
        assert!(Vec3::from(a).abs_diff_eq(b.into(), 2e-5), "{a:?} {b:?}");
    }
    let mut hits = vec![];
    for orientation in [Orientation::Top, Orientation::Front, Orientation::Isometric] {
        for projection in [Projection::Orthographic, Projection::Perspective] {
            let cam = Pose::oriented(orientation).view(&scene, 1., projection);
            for i in 0..31 {
                for j in 0..31 {
                    let (x, y) = (i as f32 / 30., j as f32 / 30.);
                    let hit = scene.pick(&cam, x, y);
                    assert_eq!(hit, scene.pick_linear(&cam, x, y));
                    let expected = reference.pick_linear(&cam, x, y);
                    let ids = |h: Hit| (h.instance, h.face);
                    assert_eq!(hit.map(ids), expected.map(ids));
                    if let (Some(h), Some(e)) = (hit, expected)
                        && h.instance == InstanceId(5)
                    {
                        assert!(Vec3::from(h.position).abs_diff_eq(e.position.into(), 0.002));
                        assert!((h.distance - e.distance).abs() < 0.002);
                        hits.push(h);
                    }
                }
            }
        }
    }
    assert!(hits.len() > 100);
    let hit = hits[0];
    assert!(scene.contains_hit(hit));
    assert!(!scene.contains_hit(Hit { revision: 1, ..hit }));
    assert!(!scene.contains_hit(Hit {
        face: FaceId(u32::MAX),
        ..hit
    }));
    assert!(!scene.contains_hit(Hit {
        triangle: u32::MAX,
        ..hit
    }));
    placed.visible = false;
    assert!(!Scene::new(vec![placed]).unwrap().contains_hit(hit));
}

#[test]
fn reposition_preserves_order_validates_and_reindexes_instances() {
    let mesh = Arc::new(Packet::fixed());
    let mut hidden = body(5, &mesh, [200., 20., 0.]);
    hidden.visible = false;
    let scene = Scene::new(vec![
        body(7, &mesh, [0.; 3]),
        hidden,
        body(1, &mesh, [120., 0., 0.]),
    ])
    .unwrap();
    let before = scene.encode();
    let rotate = Mat3::from_rotation_y(0.7).to_cols_array_2d();
    let mut poses = [
        (rotate, [125., 5., 8.]),
        (rotate, [1000.; 3]),
        (Body::IDENTITY, [0.; 3]),
    ];
    let moved = scene.reposition(&poses).unwrap();
    let rebuilt = Scene::new(moved.bodies().to_vec()).unwrap();
    assert_eq!(moved.bounds(), rebuilt.bounds());
    assert!(moved.bounds()[1][0] < 250.);
    assert_eq!(moved.encode(), rebuilt.encode());
    for ((a, b), pose) in scene.bodies().iter().zip(moved.bodies()).zip(poses) {
        assert!(Arc::ptr_eq(&a.mesh, &b.mesh));
        assert_eq!((b.rotation, b.translation), pose);
        assert_eq!((a.instance, a.visible), (b.instance, b.visible));
    }
    let pose = Pose::oriented(Orientation::Top);
    let camera = pose.frame(scene.bounds(), 1., Projection::Orthographic);
    assert_eq!(camera, pose.view(&scene, 1., Projection::Orthographic));
    for (x, id) in [(0.25, 1), (0.75, 7)] {
        let hit = moved.pick(&camera, x, 0.5).unwrap();
        assert_eq!(hit.instance, InstanceId(id));
        assert_eq!(Some(hit), moved.pick_linear(&camera, x, 0.5));
    }
    assert!(scene.reposition(&poses[..2]).is_err());
    poses[1].1[1] = f32::INFINITY;
    assert!(scene.reposition(&poses).is_err());
    poses[1] = (Body::IDENTITY, [0.; 3]);
    poses[1].0[0][0] = -1.;
    assert!(scene.reposition(&poses).is_err());
    assert_eq!(before, scene.encode());
}

#[test]
fn rotated_bounds_use_vertices_instead_of_local_box_corners() {
    let mesh = Arc::new(
        Packet::new(
            3,
            vec![[0., 0., 0.], [10., 0., 0.], [0., 10., 0.]],
            vec![[0., 0., 1.]; 3],
            vec![[0, 1, 2]],
            vec![1],
        )
        .unwrap(),
    );
    let mut placed = body(5, &mesh, [2., 4., 6.]);
    placed.rotation = Mat3::from_rotation_z(std::f32::consts::FRAC_PI_4).to_cols_array_2d();
    let mut hidden = body(6, &mesh, [200., 400., 600.]);
    hidden.visible = false;
    let scene = Scene::new(vec![placed, hidden]).unwrap();
    let [lo, hi] = scene.bounds().map(Vec3::from);
    let span = 5. * std::f32::consts::SQRT_2;
    assert!(lo.abs_diff_eq(Vec3::new(2. - span, 4., 6.), 1e-5));
    assert!(hi.abs_diff_eq(Vec3::new(2. + span, 4. + span, 6.), 1e-5));
}

#[test]
fn reject_scaled_reflected_or_invalid_rotation_and_tessellation() {
    let mesh = Arc::new(Packet::fixed());
    for x in [-1., 0., 1.1, f32::NAN, f32::INFINITY] {
        let mut b = body(1, &mesh, [0.; 3]);
        b.rotation[0][0] = x;
        assert!(Scene::new(vec![b]).is_err());
    }
    let mut b = body(1, &mesh, [0.; 3]);
    b.tessellation = Some(Tessellation {
        linear: 0.1,
        angular: f64::NAN,
        relative_linear: false,
    });
    assert!(Scene::new(vec![b]).is_err());
}

#[test]
fn no_visible_bodies_and_invalid_transforms() {
    let mesh = Arc::new(Packet::fixed());
    let mut b = body(1, &mesh, [0.; 3]);
    assert!(Scene::new(vec![b.clone(), b.clone()]).is_err());
    b.visible = false;
    for bodies in [vec![], vec![b.clone()]] {
        let scene = Scene::new(bodies).unwrap();
        let c = Pose::default().view(&scene, 1., Projection::Perspective);
        assert!(c.matrix.iter().all(|v| v.is_finite()));
        assert_eq!(scene.pick(&c, 0.5, 0.5), None);
    }
    b.translation[0] = f32::NAN;
    assert!(Scene::new(vec![b.clone()]).is_err());
    b.translation[0] = f32::MAX;
    assert!(Scene::new(vec![b.clone()]).is_err());
    b.translation[0] = 0.;
    b.color[0] = 1.01;
    assert!(Scene::new(vec![b]).is_err());
}

#[test]
fn aliases_share_index_and_exact_ties_respect_draw_order() {
    let mesh = Arc::new(Packet::fixed());
    let a = body(10, &mesh, [0.; 3]);
    let mut b = body(1, &mesh, [0.; 3]);
    let shared = Scene::new(vec![a.clone(), b.clone()]).unwrap();
    b.mesh = Arc::new((*mesh).clone());
    let separate = Scene::new(vec![a, b]).unwrap();
    assert!(shared.index_bytes() < separate.index_bytes());
    let c = Pose::oriented(Orientation::Top).view(&shared, 1., Projection::Orthographic);
    assert_eq!(shared.pick(&c, 0.5, 0.5).unwrap().instance, InstanceId(10));
}

#[test]
fn scene_roundtrip_rebuilds_indices_and_rejects_bad_references() {
    let mesh = Arc::new(Packet::fixed());
    let mut hidden = body(2, &mesh, [0.; 3]);
    hidden.visible = false;
    let original = Scene::new(vec![body(1, &mesh, [100., 50., 45.]), hidden]).unwrap();
    let mut bytes = original.encode();
    let scene = Scene::decode(&bytes).unwrap();
    let b = scene.bodies();
    assert!(Arc::ptr_eq(&b[0].mesh, &b[1].mesh));
    assert!(!b[1].visible);
    let camera = Pose::default().view(&scene, 1., Projection::Perspective);
    let hit = scene.pick(&camera, 0.5, 0.5).unwrap();
    assert_eq!(Some(hit), original.pick(&camera, 0.5, 0.5));
    assert_eq!(scene.encode(), bytes);
    // V2 adds nine floats and a None tessellation tag per instance.
    let last = bytes.len() - (37 + 36 + 1);
    bytes[last] = 1;
    assert!(Scene::decode(&bytes).is_err());
    bytes[last] = 0;
    bytes[5] = 0;
    assert!(matches!(Scene::decode(&bytes),Err(msg) if msg.contains("version")));
    let mut legacy = b"CADSC\x01".to_vec();
    let instance = (
        0u32,
        InstanceId(5),
        PartId(42),
        [0f32; 3],
        true,
        [0.5f32; 3],
    );
    legacy.extend(bincode::serialize(&(vec![mesh.as_ref()], vec![instance])).unwrap());
    let decoded = Scene::decode(&legacy).unwrap();
    assert_eq!(decoded.bodies()[0].rotation, Body::IDENTITY);
    assert_eq!(decoded.bodies()[0].tessellation, None);
}

#[test]
fn projection_fit_and_ray_reprojection() {
    let mesh = Arc::new(Packet::fixed());
    let scene = Scene::new(vec![
        body(0, &mesh, [0.; 3]),
        body(4, &mesh, [62., -20., 17.]),
    ])
    .unwrap();
    for orientation in [
        Orientation::Isometric,
        Orientation::Front,
        Orientation::Side,
        Orientation::Top,
    ] {
        for projection in [Projection::Orthographic, Projection::Perspective] {
            for aspect in [0.35, 1.7] {
                let cam = Pose::oriented(orientation).view(&scene, aspect, projection);
                let matrix = Mat4::from_cols_array(&cam.matrix);
                for b in scene.bodies() {
                    for &p in &mesh.positions {
                        let ndc = matrix.project_point3(Vec3::from(p) + Vec3::from(b.translation));
                        assert!(ndc.abs().max_element() < 1. && ndc.z > 0.);
                    }
                }
                let mut hits = 0;
                for i in 0..31 {
                    for j in 0..31 {
                        let (x, y) = (i as f32 / 30., j as f32 / 30.);
                        let pick = scene.pick(&cam, x, y);
                        assert_eq!(pick, scene.pick_linear(&cam, x, y));
                        if let Some(h) = pick {
                            hits += 1;
                            let p = matrix.project_point3(h.position.into());
                            assert!(
                                (p.x - (2. * x - 1.)).abs() < 1e-5
                                    && (p.y - (1. - 2. * y)).abs() < 1e-5
                            );
                        }
                    }
                }
                assert!(hits > 0);
            }
        }
    }
}

#[test]
fn axes_zoom_pan_orbit_and_fit() {
    let scene = Scene::single(Packet::fixed());
    for (orientation, axis) in [
        (Orientation::Top, [1., 0., 0., -1., 0., 0.]),
        (Orientation::Side, [0., 0., 1., 0., 0., -1.]),
        (Orientation::Front, [1., 0., 0., 0., 0., -1.]),
    ] {
        let mut pose = Pose::oriented(orientation);
        let initial = pose.view(&scene, 0.5, Projection::Orthographic);
        assert_eq!(initial.axes, axis);
        pose.wheel(-400.);
        pose.drag(0.1, 0.2, 0.5, true);
        let moved = pose.view(&scene, 0.5, Projection::Orthographic);
        assert!(moved.height < initial.height);
        let p = Mat4::from_cols_array(&moved.matrix).project_point3(initial.center.into());
        assert!((p.x - 0.4).abs() < 1e-5 && (p.y + 0.4).abs() < 1e-5);
        pose.fit();
        assert_eq!(pose, Pose::oriented(orientation));
        pose.drag(0.04, -0.1, 0.5, false);
        assert_ne!(pose.view(&scene, 0.5, Projection::Orthographic).axes, axis);
        let before = pose;
        pose.wheel(f32::NAN);
        pose.drag(f32::INFINITY, 0., 1., false);
        assert_eq!(pose, before);
    }
}
