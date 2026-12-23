//! Synthetic grid probe; run with --release --features wire.
#[cfg(any(not(feature = "wire"), target_arch = "wasm32"))]
fn main() {
    eprintln!("Run on native with wire to record serialized size");
}

#[cfg(all(feature = "wire", not(target_arch = "wasm32")))]
fn main() {
    use dioxus_viewport_core::{
        Body, InstanceId, Orientation, Packet, PartId, Pose, Projection, Scene,
    };
    use std::{sync::Arc, time::Instant};

    println!(
        "layout,instances,triangles,packet_us,scene_us,index_bytes,wire_bytes,decode_us,reposition_us,ray,pick_ns,linear_ns,hit"
    );
    for (count, total) in [
        (1, 1000),
        (2, 10000),
        (8, 100000),
        (16, 100000),
        (32, 100000),
        (64, 100000),
        (1, 1000000),
        (64, 1000000),
    ] {
        for unique in [false, true] {
            let start = Instant::now();
            let n = total / count;
            let side = (n as f64 / 2.).sqrt().ceil() as u32;
            let mut p = Vec::new();
            let mut t = Vec::new();
            for y in 0..=side {
                for x in 0..=side {
                    p.push([x as f32, y as f32, 0.]);
                    if x < side && y < side {
                        let a = y * (side + 1) + x;
                        let b = a + side + 1;
                        t.extend([[a, a + 1, b + 1], [a, b + 1, b]]);
                    }
                }
            }
            t.truncate(n);
            let normals = vec![[0., 0., 1.]; p.len()];
            let shared = Arc::new(Packet::indexed(p, t, normals).unwrap());
            let bodies = (0..count)
                .map(|i| {
                    let mut m = shared.clone();
                    if unique {
                        Arc::make_mut(&mut m).faces[n - 1] += i as u32;
                    }
                    let mut b = Body::new(m, InstanceId(i as u32), PartId(0));
                    let cols = (count as f32).sqrt().ceil() as usize;
                    let pitch = side as f32 + 1.;
                    b.translation = [(i % cols) as f32 * pitch, (i / cols) as f32 * pitch, 0.];
                    b
                })
                .collect();
            let packet = start.elapsed().as_micros();
            let start = Instant::now();
            let scene = Scene::new(bodies).unwrap();
            let build = start.elapsed().as_micros();
            let bytes = scene.encode();
            let start = Instant::now();
            let decoded = Scene::decode(&bytes).unwrap();
            let decode = start.elapsed().as_micros();
            assert_eq!(decoded.bounds(), scene.bounds());
            drop(decoded);
            let poses = scene
                .bodies()
                .iter()
                .map(|b| (b.rotation, b.translation))
                .collect::<Vec<_>>();
            let start = Instant::now();
            let moved = scene.reposition(&poses).unwrap();
            let place = start.elapsed().as_micros();
            let cam = Pose::oriented(Orientation::Top).view(&moved, 1., Projection::Orthographic);
            for (i, (x, y)) in [(0.51, 0.48), (0., 0.), (0.39, 0.59), (0.5, 0.5), (0.5, 0.5)]
                .into_iter()
                .enumerate()
            {
                let start = Instant::now();
                let hit = moved.pick(&cam, x, y);
                let indexed = start.elapsed().as_nanos();
                let start = Instant::now();
                let linear = moved.pick_linear(&cam, x, y);
                let elapsed = start.elapsed().as_nanos();
                assert_eq!(hit, linear);
                println!(
                    "{},{count},{},{packet},{build},{},{},{decode},{place},{i},{indexed},{elapsed},{}",
                    if unique { "unique" } else { "shared" },
                    n * count,
                    scene.index_bytes(),
                    bytes.len(),
                    hit.is_some()
                );
            }
        }
    }
}
