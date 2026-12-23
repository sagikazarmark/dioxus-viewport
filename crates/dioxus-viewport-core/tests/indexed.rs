use dioxus_viewport_core::{Body, InstanceId, Packet, PartId, Scene};

#[test]
fn ordinary_triangles() {
    let vertices = vec![[0., 0., 0.], [7., 0., 0.], [1., 3., 0.]];
    let make = |t| Packet::indexed(vertices.clone(), vec![t], vec![[0., 0., 1.]; 3]);
    assert!(make([0, 1, 3]).is_err());
    assert!(make([1, 1, 2]).is_err());
    assert!(Packet::indexed(vec![], vec![], vec![]).is_err());
    assert!(Packet::indexed(vertices, vec![[0, 1, 2]], vec![[f32::NAN; 3]; 3]).is_err());
}

#[test]
fn shared_mesh_and_invalid_placement() {
    let mesh = Packet::indexed(
        vec![[0., 0., 0.], [5., 0., 0.], [1., 2., 0.]],
        vec![[0, 1, 2]],
        vec![[0., 0., 1.]; 3],
    )
    .unwrap();
    assert_eq!(mesh.faces, [0]);
    let a = Body::new(mesh.into(), InstanceId(5), PartId(1));
    let b = Body::new(a.mesh.clone(), InstanceId(6), PartId(1));
    let scene = Scene::new(vec![a, b]).unwrap();
    assert!(
        scene
            .reposition(&[(Body::IDENTITY, [f32::INFINITY; 3]); 2])
            .is_err()
    );
    assert_eq!(scene.bounds()[1], [5., 2., 0.]);
}

#[cfg(feature = "stl")]
#[test]
fn generated_facet() {
    let mut bytes = vec![0; 134];
    bytes[80] = 1;
    bytes[108..112].copy_from_slice(&7f32.to_le_bytes());
    bytes[124..128].copy_from_slice(&3f32.to_le_bytes());
    assert_eq!(Packet::binary_stl(&bytes).unwrap().bounds[1], [7., 3., 0.]);
    assert!(Packet::binary_stl(&bytes[1..]).is_err());
}
