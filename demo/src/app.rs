//! Router and shared layout for the gallery.
// Dioxus 0.7 generates a final miss after the exhaustive catch-all route.
#![allow(unreachable_code)]

use crate::TITLE;
use crate::components::*;
use crate::pages::*;
use dioxus::prelude::*;

pub const REPO: &str = "https://github.com/sagikazarmark/dioxus-viewport";
const CSS: Asset = asset!("/assets/style.css");

#[derive(Routable, Clone, PartialEq, Debug)]
pub enum Route {
    #[layout(DemoLayout)]
    #[route("/")]
    Overview {},
    #[route("/triangle")]
    Triangle {},
    #[route("/linked")]
    Linked {},
    #[route("/tools")]
    Tools {},
    #[route("/renderers")]
    Renderers {},
    #[route("/appearance")]
    AppearanceLab {},
    #[route("/playground")]
    Playground {},
    #[route("/:..segments")]
    NotFound { segments: Vec<String> },
}

pub(super) fn app() -> Element {
    rsx! {
        document::Title { "{TITLE}" }
        document::Stylesheet { href: CSS }
        Router::<Route> {}
    }
}

#[component]
fn DemoLayout() -> Element {
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    rsx! {
        div { class: "min-h-screen bg-base-100 text-base-content",
            "data-demo-hydrated": hydrated(),
            DemoHeader { home: Route::Overview {}, mark: "dv", name: "dioxus-viewport", github_url: REPO }
            div { class: "mx-auto w-full max-w-7xl lg:flex lg:gap-8 lg:px-6",
                Sidebar {
                    SidebarNavSection { label: "Basics",
                        SidebarNavLink { route: Route::Overview {}, label: "Overview" }
                        SidebarNavLink { route: Route::Triangle {}, label: "First triangle" }
                    }
                    SidebarNavSection { label: "Interaction",
                        SidebarNavLink { route: Route::Linked {}, label: "Linked views" }
                        SidebarNavLink { route: Route::Tools {}, label: "Inspection tools" }
                    }
                    SidebarNavSection { label: "Rendering",
                        SidebarNavLink { route: Route::Renderers {}, label: "wgpu vs three-d" }
                        SidebarNavLink { route: Route::AppearanceLab {}, label: "Lighting & AA" }
                    }
                    SidebarNavSection { label: "Explore",
                        SidebarNavLink { route: Route::Playground {}, label: "STL playground" }
                    }
                }
                main { id: "main-content", class: "min-w-0 flex-1 scroll-mt-20 px-4 py-8 sm:px-6 lg:px-0 lg:py-12",
                    Outlet::<Route> {}
                }
            }
            DemoFooter {
                description: "Dioxus Viewport · MIT or Apache-2.0",
                links: rsx! {
                    a { class: "hover:text-base-content", href: "{REPO}", "Repository" }
                },
            }
        }
    }
}
