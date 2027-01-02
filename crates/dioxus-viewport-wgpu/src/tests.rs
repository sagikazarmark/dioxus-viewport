use super::*;
use dioxus_viewport_core::{Hit, InstanceId, Orientation, Packet, Pose, Projection};
use std::{hint::black_box, time::Instant};

fn device() -> (Device, Queue) {
    let instance = Instance::new(&InstanceDescriptor {
        backends: Backends::VULKAN,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    println!("{:?}", adapter.get_info());
    pollster::block_on(adapter.request_device(&DeviceDescriptor {
        required_limits: Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .unwrap()
}

#[test]
#[ignore = "requires --features wgpu/vulkan and an available Vulkan adapter"]
fn pixels() {
    let (device, queue) = device();
    let format = TextureFormat::Rgba8Unorm;
    let mut pipe = Pipeline::new(&device, format);
    let scene = Scene::single(Packet::fixed());
    let camera = Pose::default().view(&scene, 1., Projection::Orthographic);
    let h = scene.pick(&camera, 0.5, 0.5).unwrap();
    let instance_bytes = size_of::<InstanceData>() as u64;
    assert_eq!(
        pipe.upload_scene(&device, &queue, &scene).unwrap(),
        24 * 28 + 12 * 12 + 12 * 24 + instance_bytes
    );
    assert_eq!(
        pipe.upload_scene(&device, &queue, &scene).unwrap(),
        instance_bytes
    );
    let size = Extent3d {
        width: 256,
        height: 256,
        depth_or_array_layers: 1,
    };
    let render = |pipe: &mut Pipeline, camera: &Camera, selected, whole_part, edges| {
        let bytes_per_row = size.width * pipe.format.block_copy_size(None).unwrap();
        let output = device.create_texture(&TextureDescriptor {
            label: None,
            size,
            format: pipe.format,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let read = device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(bytes_per_row * size.height),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        pipe.draw(
            &device,
            &queue,
            &output.create_view(&Default::default()),
            [256; 2],
            camera,
            Style {
                selected,
                whole_part,
                edges,
            },
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            output.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &read,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: None,
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        read.slice(..).map_async(MapMode::Read, |r| r.unwrap());
        device.poll(PollType::Wait).unwrap();
        let pixels = read.slice(..).get_mapped_range().to_vec();
        read.unmap();
        pixels
    };
    let counts = |pixels: &[u8]| {
        let rgba = pixels.as_chunks::<4>().0;
        let orange = rgba
            .iter()
            .filter(|p| p[0] > 250 && p[1].abs_diff(202) < 3 && p[2].abs_diff(105) < 3)
            .count();
        // Count strongly covered stroke pixels, including partially blended
        // ones. The clear color is (66, 85, 105).
        let dark = rgba.iter().filter(|p| p[0] < 60 && p[1] < 75).count();
        (orange, dark)
    };
    let mut single = |hit, part, edges| counts(&render(&mut pipe, &camera, hit, part, edges));
    assert_eq!(single(None, false, false), (0, 0));
    assert_eq!(single(Some(Hit { revision: 1, ..h }), false, false), (0, 0));
    assert_eq!(
        single(
            Some(Hit {
                instance: InstanceId(1),
                ..h
            }),
            true,
            false
        ),
        (0, 0)
    );
    let face = single(Some(h), false, false);
    let part = single(Some(h), true, false);
    let lines = single(Some(h), true, true);
    println!("(orange, dark) face={face:?} part={part:?} lines={lines:?}");
    assert!(face.0 > 100 && part.0 > face.0 && lines.0 < part.0 && lines.1 > 100);

    // Front instance drawn first; the selected rear instance must be occluded.
    let mut front = scene.bodies()[0].clone();
    front.translation[2] = 45.;
    front.instance = InstanceId(u32::MAX);
    let pair = Scene::new(vec![front, scene.bodies()[0].clone()]).unwrap();
    let top = Pose::oriented(Orientation::Top).view(&pair, 1., Projection::Orthographic);
    assert_eq!(
        pipe.upload_scene(&device, &queue, &pair).unwrap(),
        2 * instance_bytes
    );
    assert_eq!(pipe.metrics().entries, 1);
    let rear = counts(&render(&mut pipe, &top, Some(h), true, false));
    let near = counts(&render(
        &mut pipe,
        &top,
        pair.pick(&top, 0.5, 0.5),
        true,
        false,
    ));
    println!("overlap rear={rear:?} front={near:?}");
    assert_eq!(rear.0, 0);
    assert!(near.0 > 100);
    let stats = pipe.metrics();
    assert_eq!(
        stats.total.geometry,
        Writes {
            bytes: 1104,
            uploads: 5,
            allocations: 5
        }
    );
    assert_eq!(
        stats.total.instances,
        Writes {
            bytes: 4 * instance_bytes,
            uploads: 3,
            allocations: 2
        }
    );
    assert_eq!(
        stats.total.uniforms,
        Writes {
            bytes: 8 * size_of::<View>() as u64,
            uploads: 8,
            allocations: 1
        }
    );
    assert_eq!(stats.frame.geometry, Writes::default());
    assert_eq!(stats.frame.instances, Writes::default());

    // A decoded revision with different orientation, colour and placement.
    // Check solid shading, edges and selection against an independent CPU
    // bake as well as forced cold uploads.
    let mut moved = scene.bodies()[0].clone();
    moved.rotation = [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]];
    moved.translation = [120., 7., -3.];
    moved.color = [0.83, 0.15, 0.35];
    std::sync::Arc::make_mut(&mut moved.mesh).revision = 2;
    let rotated = Scene::decode(&Scene::new(vec![moved.clone()]).unwrap().encode()).unwrap();
    let mut baked = (*moved.mesh).clone();
    // Keep the same draw order at blended joints. Regenerating edges after
    // rotation would sort them differently and change rounding by one level.
    baked.edges = baked.feature_edges();
    for [x, y, _] in baked
        .positions
        .iter_mut()
        .chain(&mut baked.normals)
        .chain(baked.edges.as_flattened_mut())
    {
        (*x, *y) = (-*y, *x);
    }
    baked.bounds = [[-60., 0., 0.], [0., 90., 38.]];
    moved.mesh = std::sync::Arc::new(baked);
    moved.rotation = dioxus_viewport_core::Body::IDENTITY;
    let reference = Scene::new(vec![moved]).unwrap();
    let cam = Pose::default().view(&rotated, 1., Projection::Orthographic);
    let selected = rotated.pick(&cam, 0.5, 0.5).unwrap();
    assert_eq!(rotated.bounds(), reference.bounds());
    assert_eq!(selected.revision, 2);
    assert_eq!(
        pipe.upload_scene(&device, &queue, &rotated).unwrap(),
        instance_bytes
    );
    let cached = render(&mut pipe, &cam, Some(selected), false, true);
    assert_eq!(pipe.metrics().frame.hits, 1);
    assert_eq!(pipe.metrics().frame.geometry, Writes::default());
    assert!(counts(&cached).0 > 100);
    let stale = render(&mut pipe, &cam, Some(h), false, true);
    assert_eq!(counts(&stale).0, 0);
    pipe.set_uncached(true);
    for scene in [&rotated, &reference] {
        assert_eq!(
            pipe.upload_scene(&device, &queue, scene).unwrap(),
            1104 + instance_bytes
        );
        assert_eq!(render(&mut pipe, &cam, Some(selected), false, true), cached);
        assert_eq!(pipe.metrics().frame.misses, 1);
        assert_eq!(pipe.metrics().frame.instances.allocations, 0);
        assert_eq!(pipe.metrics().frame.geometry.bytes, 1104);
    }

    // At equal depth the first occurrence must win, as in CPU picking. Use a
    // distinct face stream for B and independently allocated A' geometry.
    // Check the actual center pixel, independent of the uncached path.
    pipe.set_uncached(false);
    let mut a = scene.bodies()[0].clone();
    a.color = [1., 0., 0.];
    let mut b = a.clone();
    b.instance = InstanceId(1);
    b.color = [0., 1., 0.];
    std::sync::Arc::make_mut(&mut b.mesh).faces.fill(77);
    let mut copy = a.clone();
    copy.mesh = std::sync::Arc::new(Packet::fixed());
    copy.instance = InstanceId(2);
    copy.color = [0., 0., 1.];
    let overlap = Scene::new(vec![a, b, copy]).unwrap();
    let top = Pose::oriented(Orientation::Top).view(&overlap, 1., Projection::Orthographic);
    pipe.upload_scene(&device, &queue, &overlap).unwrap();
    let pixels = render(&mut pipe, &top, None, false, false);
    let i = (128 * 256 + 128) * 4;
    assert_eq!(
        overlap.pick(&top, 0.5, 0.5).unwrap().instance,
        InstanceId(0)
    );
    assert_eq!(&pixels[i + 1..i + 3], &[0, 0]);
    assert!(pixels[i] > 100);
    assert_eq!(pipe.metrics().frame.instances.uploads, 2);

    // A stroke halfway between pixel centers should cover both rows, even
    // without MSAA. Integrate across the face, including hidden segments.
    let mut plate = Packet::indexed(
        vec![[-1., -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]],
        vec![[0, 1, 2], [0, 2, 3]],
        vec![[0., 0., 1.]; 4],
    )
    .unwrap();
    plate.edges = vec![
        [[-0.5, 0., 0.], [0.5, 0., 0.]],
        [[-0.5, 0.2, -0.1], [0.5, 0.2, -0.1]],
        // Nearly end-on: an unbounded slope bias would expose this edge.
        [[0.004, -0.2, -0.06], [0.012, -0.2, -0.18]],
    ];
    let plate = Scene::single(plate);
    let top = Pose::oriented(Orientation::Top).view(&plate, 1., Projection::Orthographic);
    pipe.upload_scene(&device, &queue, &plate).unwrap();
    let green = |frame: &[u8], y: usize| f32::from(frame[(y * 256 + 128) * 4 + 1]);
    let face = green(&render(&mut pipe, &top, None, false, false), 128);
    for (scale, width) in [(1., 1.), (2., 1.), (2., 1.5)] {
        pipe.pixels_per_css = scale;
        pipe.appearance.edge_width = width;
        let frame = render(&mut pipe, &top, None, false, true);
        // The stroke's green channel is 0.04 linear, or 56 after sRGB encoding.
        let coverage = |y| (face - green(&frame, y)) / (face - 56.);
        let total: f32 = (90..166).map(coverage).sum();
        assert!((total - scale * width).abs() < 0.05, "coverage {total}");
        assert!((coverage(127) - coverage(128)).abs() < 0.02);
        assert_eq!(pipe.metrics().frame.geometry, Writes::default());
    }
    pipe.appearance.clip_z = Some(-0.2);
    assert_eq!(
        render(&mut pipe, &top, None, false, true),
        render(&mut pipe, &top, None, false, false)
    );

    // Rgba32Float is renderable but not blendable with default features.
    // A one-pixel opaque stroke must not paint the strip's AA padding.
    let mut float = Pipeline::new(&device, TextureFormat::Rgba32Float);
    float.upload_scene(&device, &queue, &plate).unwrap();
    let solid = render(&mut float, &top, None, false, false);
    let outlined = render(&mut float, &top, None, false, true);
    let changed: Vec<_> = (90..166)
        .filter(|&y| {
            let i = (y * 256 + 128) * 16;
            solid[i..i + 16] != outlined[i..i + 16]
        })
        .collect();
    assert!(matches!(changed.as_slice(), [127] | [128]), "{changed:?}");
}

#[test]
#[ignore = "release microbenchmark; requires --features wgpu/vulkan and Vulkan"]
fn selection_cost() {
    let (device, queue) = device();
    let mut pipe = Pipeline::new(&device, TextureFormat::Rgba8Unorm);
    for mut packet in [Packet::fixed(), Packet::fixed().stress()] {
        // Precompute line segments for this test: triangulation/edge extraction
        // and acceleration building are outside the timed selection updates.
        packet.edges = packet.feature_edges();
        let scene = Scene::single(packet);
        let p = &scene.bodies()[0].mesh;
        let camera = Pose::default().view(&scene, 1., Projection::Orthographic);
        let hit = Hit {
            revision: p.revision,
            part: scene.bodies()[0].part,
            instance: InstanceId(0),
            face: dioxus_viewport_core::FaceId(1),
            position: [0.; 3],
            distance: 0.,
            triangle: 2,
        };
        let mesh_bytes = pipe.upload_scene(&device, &queue, &scene).unwrap();
        let shaded = p.shaded(Some(1));
        println!(
            "triangles={} initial_indexed={} old_shaded_capacity_bytes={} old_write={} new_write={}",
            p.faces.len(),
            mesh_bytes,
            shaded.capacity() * size_of::<[f32; 6]>(),
            size_of_val(shaded.as_slice()),
            size_of::<View>()
        );
        let mut samples = [Vec::new(), Vec::new()];
        for i in 0..34 {
            for j in [i % 2, 1 - i % 2] {
                let selected = (i % 2 == 0).then_some(hit);
                let start = Instant::now();
                if j == 0 {
                    // Reference: shade + allocate replacement vertex buffer + write.
                    let v = black_box(p).shaded(selected.map(|h| h.face.0));
                    let bytes = bytemuck::cast_slice(&v);
                    let b = device.create_buffer(&BufferDescriptor {
                        label: None,
                        size: bytes.len() as u64,
                        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    });
                    queue.write_buffer(&b, 0, bytes);
                } else {
                    let view = View::new(
                        black_box(&camera),
                        Style {
                            selected,
                            ..Default::default()
                        },
                    );
                    queue.write_buffer(&pipe.uniform, 0, bytemuck::bytes_of(&view));
                }
                let ns = start.elapsed().as_nanos();
                if i >= 4 {
                    samples[j].push(ns);
                }
                queue.submit([]);
                device.poll(PollType::Wait).unwrap();
            }
        }
        for (stage, mut times) in ["shaded", "uniform"].into_iter().zip(samples) {
            println!("{stage} ns {times:?}");
            times.sort_unstable();
            println!(
                "{stage} median_ns={} p95_ns={}",
                (times[14] + times[15]) / 2,
                times[28]
            );
        }
    }
}
