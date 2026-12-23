use crate::examples::assembly;
use dioxus::prelude::*;
use dioxus_viewport::prelude::*;
use dioxus_viewport::{Appearance, Frame};

#[component]
pub fn Assembly(paired: bool) -> Element {
    let mesh = use_hook(|| std::rc::Rc::new(assembly::model()));
    let mut expanded = use_signal(|| false);
    let scene = use_memo(move || Geometry::from(assembly::place(&mesh, expanded())));
    let mut camera = use_signal(assembly::home);
    let mut selection = use_signal(|| None::<Hit>);
    let mut edges = use_signal(|| true);
    let mut perspective = use_signal(|| false);
    let renderers = [Renderer::Wgpu, Renderer::ThreeD];
    let count = if paired { 2 } else { 1 };
    let labels = renderers.map(|_| use_signal(String::new));
    let stats = renderers.map(|_| use_signal(String::new));
    let picked = selection().map_or_else(
        || "No selection".to_string(),
        |hit| format!("Instance {} · Face {}", hit.instance.0, hit.face.0),
    );
    rsx! {
        div { class: "mt-6 overflow-hidden rounded-2xl border border-base-300 shadow-sm",
            div { class: "toolbar p-3",
                button { aria_pressed: expanded(), onclick: move |_| { selection.set(None); expanded.toggle(); },
                    if expanded() { "Assemble" } else { "Explode" }
                }
                button { aria_pressed: edges(), onclick: move |_| edges.toggle(), "Edges" }
                button { aria_pressed: perspective(), onclick: move |_| perspective.toggle(), "Perspective" }
                button { onclick: move |_| camera.set(assembly::home()), "Reset camera" }
                output { class: "ml-auto px-1 text-sm tabular-nums text-base-content/75", "{picked}" }
            }
            div { class: if paired { "grid gap-2 px-2 sm:grid-cols-2" } else { "px-2" },
                for (i, renderer) in renderers.into_iter().take(count).enumerate() {
                    div { key: "{i}", class: "min-w-0",
                        div { class: if paired { "stage h-[clamp(18rem,40vh,28rem)]" } else { "stage h-[clamp(20rem,49vh,34rem)]" },
                            Viewport {
                                mesh: scene(), renderer, camera, selection,
                                label: format!("{renderer:?} assembly"),
                                show_edges: edges(),
                                projection: if perspective() { Projection::Perspective } else { Projection::Orthographic },
                                appearance: Appearance {
                                    views: count as u32, msaa: !paired,
                                    lights: (!paired).then_some([0.38,0.64,0.25,0.22]),
                                    ..Default::default()
                                },
                                onready: move |info: String| labels[i].to_owned().set(info),
                                onframe: move |f: Frame| {
                                    let mut stat = stats[i];
                                    let text = format!("{} × {} px · {} KiB geometry",f.pixels[0],f.pixels[1],f.gpu.resident_bytes / 1024);
                                    if *stat.peek() != text { stat.set(text); }
                                },
                            }
                            small { if i == 0 { "wgpu" } else { "three-d" } }
                        }
                        div { class: "reading flex flex-wrap justify-between gap-x-3 px-2 py-3 text-xs",
                            span { title: labels[i](), {labels[i]().split(';').next().unwrap_or("").to_string()} }
                            span { {stats[i]()} }
                        }
                    }
                }
            }
        }
        p { class: "reading mt-3", "Arrow keys orbit · Shift + arrows pan · + / − zoom · F fits the scene" }
    }
}
