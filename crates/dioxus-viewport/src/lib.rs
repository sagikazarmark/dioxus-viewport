//! A Dioxus Web host. Scene identity controls uploads; each mount owns its surface.
pub use dioxus_viewport_core::render::{Appearance, Counters, Metrics, Targets, Writes};
mod controls;
mod pacing;
pub use controls::*;
pub use dioxus_viewport_core::{Hit, Orientation, Pose, Projection, Scene};
pub use pacing::{Pacing, Sample};

#[cfg(all(
    target_arch = "wasm32",
    not(any(feature = "webgpu", feature = "webgl", feature = "three-d"))
))]
compile_error!("enable webgpu or webgl or three-d for the Web component");

/// Scene inputs and interaction events for a Web component.
pub mod prelude {
    pub use super::{Dimension, Plane};
    #[cfg(all(
        target_arch = "wasm32",
        any(feature = "webgpu", feature = "webgl", feature = "three-d")
    ))]
    pub use super::{Geometry, OrientationCube, Renderer, Viewport};
    pub use super::{Gizmo, Hit, Manipulation, Marker, Orientation, Pose, Projection, Scene};
    pub use dioxus_viewport_core::{Body, FaceId, InstanceId, Packet as Mesh, PartId};
}

#[cfg(any(target_arch = "wasm32", test))]
mod gizmo;
#[cfg(all(
    target_arch = "wasm32",
    any(feature = "webgpu", feature = "webgl", feature = "three-d")
))]
mod web;
#[cfg(all(
    target_arch = "wasm32",
    any(feature = "webgpu", feature = "webgl", feature = "three-d")
))]
pub use web::*;

/// Origin in world mm and three right-handed unit directions in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gizmo {
    pub origin: [f64; 3],
    pub axes: [[f64; 3]; 3],
    /// Round displacement from the starting pose to 1 mm or 15 degrees.
    pub snap: bool,
}

/// A passive, labelled frame. Same coordinates as [`Gizmo`].
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub origin: [f64; 3],
    pub axes: [[f64; 3]; 3],
    pub label: String,
}

/// Apply each move to the pose captured on `Begin`. Discard it on `Cancel`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Manipulation {
    Begin,
    Move {
        /// Index into the starting gizmo's axes.
        axis: usize,
        rotation: bool,
        /// Signed right-handed degrees for rotations, otherwise signed mm.
        delta: f64,
    },
    End,
    Cancel,
}
