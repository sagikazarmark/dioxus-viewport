#[cfg(target_arch = "wasm32")]
use dioxus::prelude::*;
#[cfg(target_arch = "wasm32")]
use dioxus_viewport::prelude::*;

#[cfg(target_arch = "wasm32")]
fn main() {
    dioxus::web::launch::launch_cfg(app, Default::default());
}

#[cfg(target_arch = "wasm32")]
fn app() -> Element {
    let geometry = use_hook(|| {
        let mesh = Mesh::indexed(
            vec![[0., 0., 0.], [3., 0., 0.], [1., 2., 0.]],
            vec![[0, 1, 2]],
            vec![[0., 0., 1.]; 3],
        )
        .expect("valid triangle");
        Geometry::from(Scene::try_single(mesh).expect("valid scene"))
    });
    rsx! { div { style: "height: 80vh", Viewport { mesh: geometry } } }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("Build for wasm32-unknown-unknown");
}
