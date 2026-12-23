use crate::ring::ring;
use dioxus_viewport::prelude::*;
use std::sync::Arc;

pub fn home() -> Pose {
    Pose {
        zoom: 0.24,
        ..Pose::oriented(Orientation::Isometric)
    }
}

pub fn model() -> Scene {
    let mut base = Body::new(Arc::new(ring(5., 18.)), InstanceId(0), PartId(0));
    base.color = [0.28, 0.42, 0.95];
    let mut hub = Body::new(Arc::new(ring(3.2, 8.)), InstanceId(1), PartId(1));
    hub.translation[2] = 3.;
    hub.color = [0.20, 0.82, 0.86];
    let mut parts = vec![base, hub];
    let collar = Arc::new(ring(1.05, 2.45));
    for i in 0..8 {
        let (s, c) = (std::f32::consts::TAU * i as f32 / 8.).sin_cos();
        let mut bolt = Body::new(collar.clone(), InstanceId(i + 2), PartId(2));
        bolt.translation = [15. * c, 15. * s, 6.];
        bolt.color = [0.86, 0.91, 1.];
        parts.push(bolt);
    }
    Scene::new(parts).unwrap()
}

pub fn place(scene: &Scene, expanded: bool) -> Scene {
    let poses = scene
        .bodies()
        .iter()
        .map(|body| {
            let mut position = body.translation;
            if expanded {
                position[2] += match body.part.0 {
                    0 => 0.,
                    1 => 8.,
                    _ => 15.,
                };
            }
            (body.rotation, position)
        })
        .collect::<Vec<_>>();
    scene.reposition(&poses).unwrap()
}
