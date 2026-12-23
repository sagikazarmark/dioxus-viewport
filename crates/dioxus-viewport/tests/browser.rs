#![cfg(target_arch = "wasm32")]

use dioxus::prelude::*;
use dioxus_viewport::prelude::*;
use std::task::{Context, Waker};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::*;
use web_sys::{Event, EventInit, HtmlElement, HtmlSelectElement};

wasm_bindgen_test_configure!(run_in_browser);

fn linked_controls() -> Element {
    let camera = use_signal(|| Pose::oriented(Orientation::Top));
    let mut visible = use_signal(|| true);
    rsx! {
        button { onclick: move |_| visible.toggle(), "Toggle second control" }
        OrientationCube { camera }
        if visible() {
            OrientationCube { camera }
        }
    }
}

#[wasm_bindgen_test]
fn linked_orientation_survives_unmount_and_remount() {
    let document = web_sys::window().unwrap().document().unwrap();
    let root = document.create_element("div").unwrap();
    document.body().unwrap().append_child(&root).unwrap();
    let config = dioxus::web::Config::new().rootelement(root.clone());
    let mut app = Box::pin(dioxus::web::run(VirtualDom::new(linked_controls), config));
    // Drive the render loop until it waits for the next browser event.
    let mut render = || {
        let mut cx = Context::from_waker(Waker::noop());
        assert!(app.as_mut().poll(&mut cx).is_pending());
    };
    render();
    let toggle = root
        .query_selector("button")
        .unwrap()
        .unwrap()
        .dyn_into::<HtmlElement>()
        .unwrap();
    let first = root
        .query_selector("select")
        .unwrap()
        .unwrap()
        .dyn_into::<HtmlSelectElement>()
        .unwrap();
    let second = || root.query_selector("div + div select").unwrap();
    assert_eq!(first.length(), 27); // custom plus 26 directions
    let old = second().unwrap();
    toggle.click();
    render();
    assert!(!old.is_connected());
    assert!(second().is_none());

    first.set_value("4"); // Front
    let init = EventInit::new();
    init.set_bubbles(true);
    first
        .dispatch_event(&Event::new_with_event_init_dict("change", &init).unwrap())
        .unwrap();
    render();
    toggle.click();
    render();
    let restored = second().unwrap().dyn_into::<HtmlSelectElement>().unwrap();
    assert_eq!(restored.value(), "4");
    root.remove();
}
