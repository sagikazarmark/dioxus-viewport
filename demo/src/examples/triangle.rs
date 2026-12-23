use dioxus::prelude::*;
use dioxus_viewport::prelude::*;

#[component]
pub fn Example() -> Element {
    let geometry = use_hook(|| {
        let mesh = Mesh::indexed(
            vec![[0., 0., 0.], [3., 0., 0.], [1., 2., 0.]],
            vec![[0, 1, 2]],
            vec![[0., 0., 1.]; 3],
        )
        .unwrap();
        Geometry::from(Scene::try_single(mesh).unwrap())
    });
    rsx! {
        div { class: "stage mt-6 h-96",
            Viewport { mesh: geometry, label: "Triangle".to_string(), orientation: Orientation::Top }
        }
    }
}
