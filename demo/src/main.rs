#[cfg(all(feature = "gallery", target_arch = "wasm32"))]
mod app;
#[cfg(target_arch = "wasm32")]
mod compare;
#[cfg(all(feature = "gallery", target_arch = "wasm32"))]
mod components;
#[cfg(any(test, target_arch = "wasm32"))]
mod examples;
#[cfg(all(feature = "gallery", target_arch = "wasm32"))]
mod pages;
#[cfg(any(test, target_arch = "wasm32"))]
mod ring;

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("The viewport is a Web demo. Run `devenv up demo:serve` from the repository root.");
}

#[cfg(target_arch = "wasm32")]
fn main() {
    #[cfg(feature = "gallery")]
    use app::app;
    #[cfg(not(feature = "gallery"))]
    fn app() -> dioxus::prelude::Element {
        use crate::examples::viewer::Viewer;
        use dioxus::prelude::*;
        // The registry rehearsal uses wasm-bindgen directly and links the CSS in its HTML.
        #[cfg(feature = "web")]
        #[used]
        static STYLE: Asset = asset!("/src/style.css", AssetOptions::css().with_static_head(true));
        rsx! {
            main { Viewer { expanded: false } }
        }
    }
    dioxus::web::launch::launch_cfg(app, Default::default());
}

#[cfg(all(test, feature = "gallery"))]
mod tests {
    use super::examples::assembly;
    use std::sync::Arc;

    #[test]
    fn collars_share_geometry() {
        let scene = assembly::model();
        let bodies = scene.bodies();
        assert_eq!(bodies.len(), 10);
        for collar in &bodies[2..] {
            assert!(Arc::ptr_eq(&collar.mesh, &bodies[2].mesh));
        }
        assert!(assembly::home().zoom > 0.);
    }

    #[test]
    fn explode_only_changes_height() {
        let model = assembly::model();
        let expanded = assembly::place(&model, true);
        let assembled = assembly::place(&model, false);
        for (i, body) in model.bodies().iter().enumerate() {
            let moved = &expanded.bodies()[i];
            assert_eq!(moved.instance, body.instance);
            assert!(Arc::ptr_eq(&moved.mesh, &body.mesh));
            let mut expected = body.translation;
            expected[2] += match i {
                0 => 0.,
                1 => 8.,
                _ => 15.,
            };
            assert_eq!(moved.translation, expected);
            assert_eq!(assembled.bodies()[i].translation, body.translation);
        }
    }
}
