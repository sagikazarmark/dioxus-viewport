//! CPU feasibility experiment, not part of the renderer. Redirect stdout to PPM.
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use dioxus_viewport_core::{Body, InstanceId, Packet, PartId, Pose, Projection, Scene};
    use std::{io::Write, sync::Arc, time::Instant};
    const W: usize = 320;
    let mesh = Arc::new(Packet::fixed());
    let bodies = (0..3)
        .map(|i| {
            let mut b = Body::new(mesh.clone(), InstanceId(i), PartId(i));
            b.translation = [[0.; 3], [24., 5., 38.], [0., 61., 0.]][i as usize];
            b
        })
        .collect();
    let scene = Scene::new(bodies).unwrap();
    let cam = Pose::default().view(&scene, 1., Projection::Orthographic);
    let mut depth = vec![f32::INFINITY; W * W];
    let mut rgb = vec![18u8; 2 * 3 * W * W];
    let start = Instant::now();
    for (i, d) in depth.iter_mut().enumerate() {
        if let Some(hit) = scene.pick(
            &cam,
            ((i % W) as f32 + 0.5) / W as f32,
            ((i / W) as f32 + 0.5) / W as f32,
        ) {
            *d = hit.distance;
        }
    }
    let raster = start.elapsed();
    let start = Instant::now();
    let mut changed = 0;
    for (i, &z) in depth.iter().enumerate().filter(|(_, z)| z.is_finite()) {
        let x = i % W;
        let y = i / W;
        // Opposed samples cancel the first-order gradient on a plane.
        let mut darkness = 0.;
        for radius in [2, 4, 8] {
            for (dx, dy) in [
                (radius, 0),
                (0, radius),
                (radius, radius),
                (radius, -radius),
            ] {
                let neighbor = |sign: i32| {
                    let a = (x as i32 + sign * dx) as usize;
                    let b = (y as i32 + sign * dy) as usize;
                    if a >= W || b >= W {
                        return z;
                    }
                    let d = depth[b * W + a];
                    if (d - z).abs() < 15. { d } else { z }
                };
                darkness += ((2. * z - neighbor(1) - neighbor(-1) - 0.25) / 6.).clamp(0., 1.);
            }
        }
        let amount = darkness / 24.;
        changed += usize::from(amount > 0.);
        for (j, f) in [1., 1. - amount].into_iter().enumerate() {
            let off = 3 * (y * 2 * W + j * W + x);
            rgb[off..off + 3].copy_from_slice(&[80., 190., 205.].map(|v| (v * f) as u8));
        }
    }
    eprintln!(
        "{}x{} depth={raster:?} filter+rgb={:?} changed={changed} depth_bytes={}",
        W,
        W,
        start.elapsed(),
        depth.len() * 4
    );
    assert!(changed > 0);
    let mut out = std::io::stdout().lock();
    write!(out, "P6\n{} {W}\n255\n", 2 * W).unwrap();
    out.write_all(&rgb).unwrap();
}
