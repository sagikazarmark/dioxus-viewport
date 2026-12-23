//! CPU-only timing and exhaustive parity probe. Run in release mode; stdout is CSV.
use dioxus_viewport_core::{
    Body, InstanceId, Orientation, Packet, PartId, Pose, Projection, Scene,
};
use std::{hint::black_box, sync::Arc};

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

#[cfg(target_arch = "wasm32")]
mod wasm {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace=performance)]
        fn now() -> f64;
        #[wasm_bindgen(js_namespace=console)]
        pub fn log(line: &str);
    }

    pub struct Instant(f64);
    impl Instant {
        pub fn now() -> Self {
            Self(now())
        }
        pub fn elapsed(&self) -> std::time::Duration {
            std::time::Duration::from_secs_f64((now() - self.0) / 1000.)
        }
    }
}
#[cfg(target_arch = "wasm32")]
use wasm::Instant;

fn emit(line: &str) {
    #[cfg(target_arch = "wasm32")]
    wasm::log(line);
    #[cfg(not(target_arch = "wasm32"))]
    println!("{line}");
}

fn offset(i: usize, side: usize) -> [f32; 3] {
    [(i % side) as f32 * 140., (i / side) as f32 * 140., 0.]
}

fn grid(source: &Packet, side: usize, shared: bool) -> Vec<Body> {
    let mesh = if shared || side == 1 {
        Arc::new(source.clone())
    } else {
        let mut positions = Vec::with_capacity(side * side * source.positions.len());
        let mut normals = Vec::with_capacity(positions.capacity());
        let mut triangles = Vec::with_capacity(side * side * source.triangles.len());
        let mut faces = Vec::with_capacity(triangles.capacity());
        for i in 0..side * side {
            let [dx, dy, _] = offset(i, side);
            let base = positions.len() as u32;
            positions.extend(
                source
                    .positions
                    .iter()
                    .map(|&[x, y, z]| [x + dx, y + dy, z]),
            );
            normals.extend_from_slice(&source.normals);
            triangles.extend(source.triangles.iter().map(|t| t.map(|j| j + base)));
            let first = faces.len() as u32;
            faces.extend(source.faces.iter().map(|f| f + first));
        }
        Arc::new(Packet::new(0, positions, normals, triangles, faces).unwrap())
    };
    (0..if shared { side * side } else { 1 })
        .map(|i| Body {
            mesh: mesh.clone(),
            rotation: Body::IDENTITY,
            tessellation: None,
            instance: InstanceId(i as u32),
            part: PartId(1),
            visible: true,
            translation: offset(i, side),
            color: [1.; 3],
        })
        .collect()
}

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("Use --release for timings");
    }
    let source = Packet::fixed();
    emit(
        "layout,triangles,instances,build_ns,index_bytes,ray,x,y,projection,hit,linear_ns,bvh_ns,equal",
    );
    for (side, shared) in [
        (1, false),
        (8, false),
        (8, true),
        (24, false),
        (24, true),
        (54, false),
        (54, true),
    ] {
        let bodies = grid(&source, side, shared);
        let count = bodies.len();
        let triangles = count * bodies[0].mesh.triangles.len();
        let layout = if shared { "shared" } else { "merged" };
        let start = Instant::now();
        let scene = Scene::new(bodies).unwrap();
        let build = start.elapsed().as_nanos();
        let bytes = scene.index_bytes();
        let top = Pose::oriented(Orientation::Top).view(&scene, 1., Projection::Orthographic);
        let iso = Pose::oriented(Orientation::Isometric).view(&scene, 1., Projection::Perspective);
        let mut seed = 987_654_321u32;
        let mut sample = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            0.1 + 0.8 * (seed as f32 / u32::MAX as f32)
        };
        for i in -5i32..100 {
            let (camera, projection) = if i % 2 == 0 {
                (&top, "top")
            } else {
                (&iso, "iso")
            };
            let (x, y) = (sample(), sample());
            let timed = |indexed: bool| {
                let start = Instant::now();
                let hit = black_box(if indexed {
                    scene.pick(camera, x, y)
                } else {
                    scene.pick_linear(camera, x, y)
                });
                (hit, start.elapsed().as_nanos())
            };
            let ((a, linear), (b, bvh)) = if i & 2 == 0 {
                (timed(false), timed(true))
            } else {
                let b = timed(true);
                (timed(false), b)
            };
            if i >= 0 {
                emit(&format!(
                    "{layout},{triangles},{count},{build},{bytes},{i},{x},{y},{projection},{},{linear},{bvh},{}",
                    a.is_some(),
                    a == b
                ));
            }
            assert_eq!(a, b, "{layout} {triangles} {i}");
        }
    }
}
