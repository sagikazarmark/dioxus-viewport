#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
criterion::criterion_main!(native::benches);

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use criterion::{BatchSize, BenchmarkId, Criterion, criterion_group};
    use dioxus_viewport_core::{
        Body, InstanceId, Orientation, Packet, PartId, Pose, Projection, Scene,
    };
    use glam::Mat3;
    use std::{hint::black_box, sync::Arc};

    fn grid(side: u32) -> Arc<Packet> {
        let mut positions = Vec::new();
        let mut triangles = Vec::new();
        for y in 0..=side {
            for x in 0..=side {
                let a = positions.len() as u32;
                positions.push([x as f32, y as f32, 0.]);
                if x < side && y < side {
                    let b = a + side + 1;
                    triangles.extend([[a, a + 1, b + 1], [a, b + 1, b]]);
                }
            }
        }
        let normals = vec![[0., 0., 1.]; positions.len()];
        Arc::new(Packet::indexed(positions, triangles, normals).unwrap())
    }

    fn build(c: &mut Criterion, name: &str, bodies: &[Body]) {
        let count: usize = bodies.iter().map(|b| b.mesh.triangles.len()).sum();
        c.bench_function(&format!("build/{name}/{count}"), |b| {
            b.iter_batched(
                || bodies.to_vec(),
                |input| Scene::new(input).unwrap(),
                BatchSize::PerIteration,
            )
        });
    }

    fn picking(c: &mut Criterion) {
        for side in [16, 64, 224] {
            let mesh = grid(side);
            let count = mesh.triangles.len();
            let body = Body::new(mesh, InstanceId(0), PartId(0));
            build(c, "single", std::slice::from_ref(&body));
            let scene = Scene::new(vec![body]).unwrap();
            let camera =
                Pose::oriented(Orientation::Top).view(&scene, 1., Projection::Orthographic);
            for (name, x) in [("hit", 0.53), ("miss", 0.02)] {
                assert_eq!(scene.pick(&camera, x, 0.47).is_some(), name == "hit");
                c.bench_with_input(
                    BenchmarkId::new(format!("pick/{name}"), count),
                    &x,
                    |b, x| b.iter(|| scene.pick(&camera, black_box(*x), 0.47)),
                );
            }
        }
    }

    fn assembly(c: &mut Criterion) {
        let mesh = grid(64);
        let shared: Vec<_> = (0..16)
            .map(|i| {
                let mut body = Body::new(mesh.clone(), InstanceId(i), PartId(0));
                body.translation = [(i % 4) as f32 * 100., (i / 4) as f32 * 100., 0.];
                body
            })
            .collect();
        let mut unique = shared.clone();
        for body in &mut unique {
            body.mesh = Arc::new((*mesh).clone());
        }
        build(c, "shared", &shared);
        build(c, "unique", &unique);

        let scene = Scene::new(shared).unwrap();
        for (name, rotation) in [
            ("translate", Body::IDENTITY),
            ("rotate", Mat3::from_rotation_y(0.7).to_cols_array_2d()),
        ] {
            let poses: Vec<_> = scene
                .bodies()
                .iter()
                .map(|body| {
                    let [x, y, _] = body.translation;
                    (rotation, [x, y, 10.])
                })
                .collect();
            c.bench_function(&format!("reposition/{name}"), |b| {
                b.iter(|| scene.reposition(black_box(&poses)).unwrap())
            });
        }
    }

    fn mesh_operations(c: &mut Criterion) {
        let mesh = grid(64);
        let mut stl = vec![0; 80];
        stl.extend((mesh.triangles.len() as u32).to_le_bytes());
        for triangle in &mesh.triangles {
            stl.extend([0; 12]); // Reconstruct normals on import.
            for &index in triangle {
                stl.extend(
                    mesh.positions[index as usize]
                        .into_iter()
                        .flat_map(f32::to_le_bytes),
                );
            }
            stl.extend([0; 2]);
        }
        c.bench_function("mesh/binary_stl", |b| {
            b.iter(|| Packet::binary_stl(black_box(&stl)).unwrap())
        });
        c.bench_function("mesh/feature_edges", |b| b.iter(|| mesh.feature_edges()));
        c.bench_function("mesh/encode", |b| b.iter(|| mesh.encode()));
        let encoded = mesh.encode();
        c.bench_function("mesh/decode", |b| {
            b.iter(|| Packet::decode(black_box(&encoded)).unwrap())
        });
    }

    criterion_group!(benches, picking, assembly, mesh_operations);
}
