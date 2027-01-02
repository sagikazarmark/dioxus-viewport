use crate::ring::ring;
use dioxus::prelude::*;
use dioxus_viewport::prelude::*;
use dioxus_viewport::{Appearance, Frame};
use std::sync::Arc;

fn scene() -> Geometry {
    let mut parts = vec![];
    let small = Arc::new(ring(0.65, 4.));
    for (i, (m, t)) in [
        (Arc::new(ring(3., 16.)), [0., 0., 0.]),
        (small.clone(), [-12., 0., 6.]),
        (small, [12., 0., 6.]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut b = Body::new(m, InstanceId(i as u32), PartId(u32::from(i > 0)));
        b.translation = t;
        parts.push(b);
    }
    // Thin diagonal ribbon over the cavity.
    let m = Mesh::indexed(
        vec![
            [-9., -9., 7.],
            [-8.75, -9., 7.],
            [9., 9., 7.],
            [8.75, 9., 7.],
        ],
        vec![[0, 1, 2], [0, 2, 3]],
        vec![[0., 0., 1.]; 4],
    )
    .unwrap();
    parts.push(Body::new(Arc::new(m), InstanceId(3), PartId(2)));
    Scene::new(parts).unwrap().into()
}

#[component]
pub fn Compare() -> Element {
    let mesh = use_hook(scene);
    let mut camera = use_signal(|| Pose::oriented(Orientation::Isometric));
    let selection = use_signal(|| None::<Hit>);
    let mut preset = use_signal(|| "High");
    let readings = [(); 2].map(|_| use_signal(String::new));
    let submissions = [(); 2].map(|_| use_signal(|| 0u64));
    let mut edges = use_signal(|| true);
    let defaults = Appearance {
        views: 2,
        ..Default::default()
    };
    let base = Appearance {
        msaa: false,
        ..defaults
    };
    let studio = Appearance {
        lights: Some([0.35, 0.55, 0.22, 0.19]),
        ..base
    };
    let candidate = match preset() {
        "Light only" => studio,
        "Key shadows" => Appearance {
            directional: true,
            ..studio
        },
        "AA only" => defaults,
        "Wide edges" => Appearance {
            edge_width: 2.,
            ..base
        },
        "Scale only" => Appearance {
            scale: 1.25,
            ..base
        },
        "Fast" => Appearance {
            scale: 0.65,
            ..base
        },
        "High" => Appearance {
            scale: 1.25,
            msaa: true,
            ..studio
        },
        _ => base,
    };
    rsx! {
        nav{aria_label:"Appearance settings",
            for name in ["Fast","Light only","Key shadows","AA only","Wide edges","Scale only","High","Legacy"]{
                button{aria_pressed:preset()==name,onclick:move |_|preset.set(name),"{name}"}
            }
            button{onclick:move |_|edges.toggle(),"Toggle edges"}
            button{onclick:move |_|camera.set(Pose::oriented(Orientation::Isometric)),"Reset cameras"}
        }
        div{class:"comparison",style:"display:grid;grid-template-columns:repeat(2,minmax(0,1fr));height:64vh;gap:8px",
            for (i,appearance) in [base,candidate].into_iter().enumerate(){
                section{key:"{i}",style:"grid-area:auto",
                    Viewport{mesh:mesh.clone(),camera,selection,appearance,show_edges:edges(),
                        label:if i==0{"Classic view".to_owned()}else{format!("Comparison: {}",preset())},
                        onframe:move |f:Frame|{
                            let mut text=readings[i];
                            let mut count=submissions[i];
                            count+=1;
                            text.set(format!("{}×{} · {}× AA · {:.1} MiB · {:.2} ms CPU submit",f.pixels[0],f.pixels[1],f.samples,f.targets.bytes as f64/1048576.,f.submit_ms));
                        }}
                    small{"data-submissions":submissions[i]().to_string(),
                        if i==0{"Classic"}else{"{preset}"} br{} {readings[i]()}}
                }
            }
        }
    }
}
