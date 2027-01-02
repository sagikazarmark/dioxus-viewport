use crate::app::{REPO, Route};
use crate::compare;
use crate::components::*;
use crate::examples::{renderers::Assembly, triangle, viewer::Viewer};
use dioxus::prelude::*;
use dioxus_code::{Code, code};

#[component]
pub fn Overview() -> Element {
    rsx! {
        PageHeader {
            eyebrow: "Dioxus Viewport", title: "Interactive 3D views for Dioxus",
            intro: "Drag the assembly to orbit, scroll to zoom, or pick a face. Separate the parts to see how one mesh can appear in eight places.",
        }
        ExampleSection {
            title: "An assembly from three meshes",
            intro: rsx! { "Explode moves the hub and collars along Z. The geometry stays shared." },
            demo: rsx! { Assembly { paired: false } },
            code: rsx! { Code { src: code!("src/examples/assembly.rs"), theme: snippet_theme() } },
        }
        div { class: "mt-8 grid gap-4 sm:grid-cols-2",
            for (name, description, route) in [
                ("dioxus-viewport", "Mount a canvas and share a selection across three views.", Route::Linked {}),
                ("dioxus-viewport-core", "Build an indexed mesh and turn it into a pickable scene.", Route::Triangle {}),
                ("dioxus-viewport-wgpu", "Try WebGPU with WebGL2 fallback, lighting and multisampling.", Route::AppearanceLab {}),
                ("dioxus-viewport-three-d", "Compare the experimental WebGL2 renderer with wgpu.", Route::Renderers {}),
            ] {
                Link { to: route, class: "group rounded-2xl border border-base-300 p-5 shadow-sm transition-[background-color,border-color] hover:border-primary/40 hover:bg-base-200/40",
                    p { class: "font-semibold tracking-tight group-hover:text-primary", "{name}" }
                    p { class: "mt-1 text-sm leading-6 text-base-content/75", "{description}" }
                }
            }
        }
        DocsCallout {
            title: "Start with the README",
            action: Some(ExternalAction::new("Repository & docs", REPO)),
            "See the Cargo features, keyboard controls and examples for linking cameras and selections."
        }
    }
}

#[component]
pub fn Triangle() -> Element {
    rsx! {
        PageHeader { eyebrow: "Getting started", title: "First triangle",
            intro: "Three positions, one triangle and a normal at each vertex. Give the parent a height, then pass the scene to Viewport." }
        ExampleSection {
            title: "Mesh::indexed",
            intro: rsx! { "The top view looks down the Z axis. Pick the triangle to highlight its face." },
            demo: rsx! { triangle::Example {} },
            code: rsx! { Code { src: code!("src/examples/triangle.rs"), theme: snippet_theme() } },
            layout: ExampleLayout::Columns,
        }
    }
}

#[component]
pub fn Linked() -> Element {
    rsx! {
        PageHeader { eyebrow: "Interaction", title: "Linked views",
            intro: "Select a face in any view. All three share the selection, while each camera moves independently. Drag an arrow to translate or a ring to rotate." }
        ViewerExample { title: "Shared selection", intro: "The views share one hit signal and keep separate camera signals." }
    }
}

#[component]
pub fn Tools() -> Element {
    rsx! {
        PageHeader { eyebrow: "Interaction", title: "Inspection tools",
            intro: "Pick a face, set a mesh anchor and pick a second point to estimate the distance. Try a grid or isolate the first copy and show the second as a ghost." }
        ViewerExample { expanded: true, title: "Measure a distance", intro: "The estimate uses the world coordinates of both mesh hits." }
    }
}

#[component]
pub fn Playground() -> Element {
    rsx! {
        PageHeader { eyebrow: "Explore", title: "STL playground",
            intro: "Open a binary STL up to 4 MiB. The browser builds two instances locally. Move one copy, try snapping, or choose Sample to restore the original scene." }
        ViewerExample { title: "Load a local mesh", intro: "The two copies share the imported triangles and have independent transforms." }
    }
}

#[component]
pub fn AppearanceLab() -> Element {
    rsx! {
        PageHeader { eyebrow: "wgpu", title: "Lighting & anti-aliasing",
            intro: "Compare Classic with a different light, resolution or sample count. Both views follow the same camera. The readouts show target memory and CPU submission time." }
        ExampleSection {
            title: "Compare presets",
            intro: rsx! { "Try AA only to see how multisampling changes the thin diagonal strip, or Wide edges to compare 1 and 2 CSS pixel strokes." },
            demo: rsx! { div { class: "explorer", compare::Compare {} } },
            code: rsx! { Code { src: code!("src/compare.rs"), theme: snippet_theme() } },
        }
    }
}

#[component]
pub fn Renderers() -> Element {
    rsx! {
        PageHeader { eyebrow: "Rendering", title: "wgpu vs three-d",
            intro: "Move either camera or select a part. Both renderers use the same scene, pose and hit. The labels show the backend your browser actually opened." }
        ExampleSection {
            title: "One scene, two renderers",
            intro: rsx! { "Each Viewport chooses its renderer when the canvas mounts." },
            demo: rsx! { Assembly { paired: true } },
            code: rsx! { Code { src: code!("src/examples/renderers.rs"), theme: snippet_theme() } },
        }
        div { class: "mt-6 grid gap-5 text-sm leading-6 sm:grid-cols-2",
            p { strong { "wgpu. " } "Prefers WebGPU and can fall back to WebGL2. Batches identical geometry and caches recently used meshes." }
            p { strong { "three-d. " } "Experimental WebGL2 path. Shares visible mesh buffers across copies and issues separate draws for each instance." }
        }
    }
}

#[component]
fn ViewerExample(
    title: &'static str,
    intro: &'static str,
    #[props(default)] expanded: bool,
) -> Element {
    rsx! {
        ExampleSection {
            title,
            intro: rsx! { "{intro}" },
            demo: rsx! { Viewer { expanded } },
            code: rsx! { SourcePanel { source: include_str!("examples/viewer.rs") } },
        }
    }
}

#[component]
pub fn NotFound(segments: Vec<String>) -> Element {
    let path = format!("/{}", segments.join("/"));
    rsx! {
        PageHeader { eyebrow: "404", title: "Page not found", intro: format!("The demo has no page at {path}.") }
        Link { to: Route::Overview {}, class: "btn btn-primary mt-8", "Back to overview" }
    }
}
