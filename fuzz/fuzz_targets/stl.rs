#![no_main]

use dioxus_viewport_core::Packet;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(mesh) = Packet::binary_stl(data) {
        mesh.validate().unwrap();
        assert_eq!(data.len(), 84 + 50 * mesh.triangles.len());
        for (facet, triangle) in data[84..].as_chunks::<50>().0.iter().zip(&mesh.triangles) {
            for (vertex, &index) in facet[12..48].as_chunks::<12>().0.iter().zip(triangle) {
                let point = mesh.positions[index as usize];
                assert_eq!(point.map(f32::to_le_bytes).as_flattened(), vertex);
            }
        }
    }
});
