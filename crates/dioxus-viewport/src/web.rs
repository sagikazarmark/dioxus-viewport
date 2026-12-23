use crate::gizmo::{Framing, Gesture, Projected};
use crate::{Gizmo, Manipulation, Marker, controls::Pinch};
use dioxus::{prelude::*, web::WebEventExt};
use dioxus_viewport_core::render::{Metrics, Style};
use dioxus_viewport_core::{Camera, Hit, Orientation, Pose, Projection, Scene};
use gloo_events::{EventListener, EventListenerOptions};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, KeyboardEvent as Key, PointerEvent as Pointer};

mod overlay;
mod renderer;
pub use renderer::Renderer;
use renderer::Web;
mod schedule;
use schedule::{Frames, Pending};

/// Cheap prop equality even for multi-million triangle meshes.
#[derive(Clone)]
pub struct Geometry(pub Rc<Scene>);

impl From<Scene> for Geometry {
    fn from(scene: Scene) -> Self {
        Self(Rc::new(scene))
    }
}
impl PartialEq for Geometry {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Timings are CPU wall times in ms. Submission does not wait for GPU completion.
#[derive(Clone, Debug)]
pub struct Frame {
    pub css: [f64; 2],
    pub pixels: [u32; 2],
    pub samples: u32,
    pub targets: dioxus_viewport_core::render::Targets,
    pub gesture: bool,
    pub submitted: f64,
    pub submit_ms: f64,
    pub upload_ms: f64,
    pub uploaded: u64,
    pub gpu: Metrics,
    pub bounds: [[f32; 3]; 2],
    pub revision: Option<u32>,
    pub pose: Pose,
    pub selected: Option<Hit>,
    pub pick_ms: Option<f64>,
}

struct Surface {
    canvas: HtmlCanvasElement,
    gpu: Web,
    geometry: Option<Geometry>,
    _lost: EventListener,
}

#[derive(Clone, Copy, PartialEq)]
struct Screen {
    camera: Camera,
    size: [f64; 2],
}

fn now() -> f64 {
    web_sys::window().unwrap().performance().unwrap().now()
}

impl Surface {
    fn hover(&self, ev: &Pointer, drawn: Screen) -> Option<Hit> {
        let rect = self.canvas.get_bounding_client_rect();
        if drawn.size != [rect.width(), rect.height()] {
            return None;
        }
        let [x, y] = pointer(ev, &rect);
        self.geometry.as_ref()?.0.pick(
            &drawn.camera,
            (x / rect.width()) as f32,
            (y / rect.height()) as f32,
        )
    }

    fn render(
        &mut self,
        mesh: Geometry,
        framing: Framing,
        style: Style,
        appearance: crate::Appearance,
    ) -> Result<Option<(Frame, Screen)>, String> {
        let c = &self.canvas;
        let dpr = web_sys::window().unwrap().device_pixel_ratio();
        let rect = c.get_bounding_client_rect();
        let css = [rect.width(), rect.height()];
        if !framing.pose.is_valid() {
            return Err("Invalid camera. Reset the camera and retry.".into());
        }
        let targets = self.gpu.appearance(appearance, css, dpr);
        let [w, h] = targets.pixels;
        if w == 0 || h == 0 {
            if css.contains(&0.) {
                if c.width() != 1 {
                    c.set_width(1);
                }
                if c.height() != 1 {
                    c.set_height(1);
                }
            }
            return if css.contains(&0.) {
                Ok(None)
            } else {
                Err(targets.limit.into())
            };
        }
        if c.width() != w || c.height() != h {
            c.set_width(w);
            c.set_height(h);
        }
        let (uploaded, upload_ms) = if self.geometry.as_ref() != Some(&mesh) {
            let start = now();
            let bytes = self.gpu.upload_scene(&mesh.0)?;
            (bytes, now() - start)
        } else {
            (0, 0.)
        };
        let start = now();
        let cam = framing.camera(w as f32 / h as f32);
        self.gpu.draw(w, h, &cam, style)?;
        self.geometry = Some(mesh.clone());
        let submitted = now();
        Ok(Some((
            Frame {
                css,
                pixels: [w, h],
                samples: targets.samples,
                targets,
                gesture: false,
                submitted,
                submit_ms: submitted - start,
                upload_ms,
                uploaded,
                gpu: self.gpu.metrics(),
                bounds: mesh.0.bounds(),
                revision: mesh.0.bodies().first().map(|b| b.mesh.revision),
                pose: framing.pose,
                selected: style.selected,
                pick_ms: None,
            },
            Screen {
                camera: cam,
                size: [rect.width(), rect.height()],
            },
        )))
    }
}

struct Drag {
    scene: Weak<Scene>,
    press: Option<Screen>,
    origin: [f64; 2],
    id: i32,
    x: f32,
    y: f32,
    distance: f32,
    pan: bool,
    touch: bool,
    second: Option<(i32, f32, f32)>,
    pinch: Option<Pinch>,
    start: [f32; 2],
    canvas: HtmlCanvasElement,
}

impl Drop for Drag {
    fn drop(&mut self) {
        let _ = self.canvas.release_pointer_capture(self.id);
        if let Some((id, ..)) = self.second {
            let _ = self.canvas.release_pointer_capture(id);
        }
    }
}

impl Drag {
    fn size(&self) -> Option<[f32; 2]> {
        let rect = self.canvas.get_bounding_client_rect();
        let size = [rect.width() as f32, rect.height() as f32];
        size.iter().all(|v| *v > 0.).then_some(size)
    }

    fn add_contact(&mut self, ev: &Pointer, pose: Pose) {
        let id = ev.pointer_id();
        if self.touch
            && ev.pointer_type() == "touch"
            && self.second.is_none()
            && self.id != id
            && let Some(size) = self.size()
            && self.canvas.set_pointer_capture(id).is_ok()
            && self.canvas.has_pointer_capture(id)
        {
            let (x, y) = (ev.client_x() as f32, ev.client_y() as f32);
            self.pinch = Some(Pinch::new(pose, size, [self.x, self.y], [x, y]));
            self.second = Some((id, x, y));
            self.distance = 4.;
        }
    }

    fn move_to(&mut self, ev: &Pointer, pose: &mut Pose, size: [f32; 2]) {
        let [w, h] = size;
        let (x, y) = (ev.client_x() as f32, ev.client_y() as f32);
        if let Some((id, sx, sy)) = &mut self.second {
            let Some(pinch) = &mut self.pinch else {
                return;
            };
            let previous = [[self.x, self.y], [*sx, *sy]];
            if *id == ev.pointer_id() {
                (*sx, *sy) = (x, y);
            } else if ev.pointer_id() == self.id {
                (self.x, self.y) = (x, y);
            } else {
                return;
            };
            pinch.update(pose, size, previous, [[self.x, self.y], [*sx, *sy]]);
        } else if ev.pointer_id() == self.id {
            let (dx, dy) = (x - self.x, y - self.y);
            let pending = self.distance < 4.;
            self.distance += dx.hypot(dy);
            (self.x, self.y) = (x, y);
            if self.distance >= 4. {
                let (dx, dy) = if pending {
                    (x - self.start[0], y - self.start[1])
                } else {
                    (dx, dy)
                };
                pose.drag(dx / h, dy / h, w / h, self.pan);
            }
        }
    }
}

// A host may synchronously blur the window from Begin or Move. Release
// capture immediately, but never invoke a Dioxus callback recursively.
#[derive(Default)]
struct Delivery {
    calling: Cell<bool>,
    deferred: RefCell<VecDeque<(EventHandler<Manipulation>, Manipulation)>>,
}

#[derive(Clone)]
struct Reporter {
    callback: EventHandler<Manipulation>,
    delivery: Rc<Delivery>,
}

impl Reporter {
    fn call(&self, event: Manipulation) {
        let queue = &self.delivery;
        if queue.calling.replace(true) {
            queue
                .deferred
                .borrow_mut()
                .push_back((self.callback, event));
            return;
        }
        self.callback.call(event);
        loop {
            let next = queue.deferred.borrow_mut().pop_front();
            let Some((callback, event)) = next else { break };
            callback.call(event);
        }
        queue.calling.set(false);
    }
}

struct Handle {
    id: i32,
    canvas: HtmlCanvasElement,
    size: [f64; 2],
    origin: [f64; 2],
    gesture: Gesture,
    report: Reporter,
    _escape: EventListener,
}

type Active = Signal<Option<Handle>>;

fn detach(mut active: Active) -> Option<Reporter> {
    let h = active.write().take()?;
    let _ = h.canvas.release_pointer_capture(h.id);
    Some(h.report)
}

fn cancel(active: Active) {
    if let Some(report) = detach(active) {
        report.call(Manipulation::Cancel);
    }
}

fn pointer(ev: &Pointer, rect: &web_sys::DomRect) -> [f64; 2] {
    [
        f64::from(ev.client_x()) - rect.left(),
        f64::from(ev.client_y()) - rect.top(),
    ]
}

fn begin(
    mut active: Active,
    ev: &Pointer,
    canvas: &HtmlCanvasElement,
    size: [f64; 2],
    gesture: Gesture,
    report: Reporter,
) -> bool {
    let id = ev.pointer_id();
    // Capture on the persistent canvas: even a disappearing or clipped SVG
    // handle must continue delivering moves and release outside the viewport.
    if canvas.set_pointer_capture(id).is_err() || !canvas.has_pointer_capture(id) {
        return false;
    }
    let window = web_sys::window().unwrap();
    let rect = canvas.get_bounding_client_rect();
    active.set(Some(Handle {
        id,
        canvas: canvas.clone(),
        size,
        origin: [rect.left(), rect.top()],
        gesture,
        report: report.clone(),
        _escape: EventListener::new_with_options(
            &window,
            "keydown",
            EventListenerOptions::run_in_capture_phase(),
            move |event| {
                if event
                    .dyn_ref::<Key>()
                    .is_some_and(|k| !k.is_composing() && k.key() == "Escape")
                {
                    cancel(active);
                }
            },
        ),
    }));
    report.call(Manipulation::Begin);
    // The host can cancel synchronously during Begin. Capture still
    // invalidated the hit, even if the handle is already detached.
    true
}

fn advance(mut active: Active, ev: &Pointer, release: bool) {
    let mut guard = active.write();
    let Some(h) = guard.as_mut().filter(|h| h.id == ev.pointer_id()) else {
        return;
    };
    let rect = h.canvas.get_bounding_client_rect();
    if h.size != [rect.width(), rect.height()] || h.origin != [rect.left(), rect.top()] {
        drop(guard);
        cancel(active);
        return;
    }
    let report = h.report.clone();
    let movement = h.gesture.update(pointer(ev, &rect));
    if release {
        guard.take();
    }
    drop(guard);
    if let Some(m) = movement {
        report.call(m);
    }
    if release {
        report.call(Manipulation::End);
    }
}

/// Pass the same `selection` signal to link views, or omit it for local selection.
/// A `camera` signal allows external fit/reset and optionally linked navigation.
/// `orientation` sets the initial pose of an uncontrolled camera.
#[component]
pub fn Viewport(
    mesh: Geometry,
    /// Fixed for the lifetime of a canvas. Change the component key to switch.
    #[props(default)]
    renderer: Renderer,
    #[props(default = "3D mesh".to_string())] label: String,
    #[props(default = true)] wheel_zoom: bool,
    #[props(default)] appearance: crate::Appearance,
    #[props(default)] inspection_only: bool,
    /// Diagnostic mode, fixed for the lifetime of this mount.
    #[props(default)]
    uncached: bool,
    #[props(default = Orientation::Isometric)] orientation: Orientation,
    #[props(default = Projection::Orthographic)] projection: Projection,
    #[props(default = true)] show_axes: bool,
    #[props(default)] show_edges: bool,
    #[props(default)] whole_part: bool,
    camera: Option<Signal<Pose>>,
    selection: Option<Signal<Option<Hit>>>,
    gizmo: Option<Gizmo>,
    onmanipulate: Option<EventHandler<Manipulation>>,
    #[props(default)] markers: Vec<Marker>,
    grid: Option<crate::Plane>,
    /// X-ray context. Only explicit feature edges are drawn. Never affects
    /// fit, selection or the solid pass. Suppressed during clipping.
    ghost: Option<Geometry>,
    #[props(default)] dimensions: Vec<crate::Dimension>,
    ondimension: Option<EventHandler<u32>>,
    /// Set on all linked views from Begin through End/Cancel. Holds the last
    /// unlocked framing and suspends navigation, picking and new gestures.
    #[props(default)]
    locked: bool,
    onselect: Option<EventHandler<Option<Hit>>>,
    /// Also reports `None` on pointer capture, a skipped pick or a change
    /// in display scale. In a linked host, clear only this view's hit.
    onhover: Option<EventHandler<Option<Hit>>>,
    onerror: Option<EventHandler<String>>,
    onready: Option<EventHandler<String>>,
    onframe: Option<EventHandler<Frame>>,
) -> Element {
    let local_pose = use_signal(|| Pose::oriented(orientation));
    let mut pose = camera.unwrap_or(local_pose);
    let local_hit = use_signal(|| None);
    let mut hit = selection.unwrap_or(local_hit);
    let controlled = selection.is_some();
    let mut surface = use_signal(|| None::<Surface>);
    let mut error = use_signal(String::new);
    let mut screen = use_signal(|| None::<Screen>);
    let mut drag = use_signal(|| None::<Drag>);
    let active = use_signal(|| None::<Handle>);
    // A handler may be shared by multiple handles or linked views. Keep
    // the delivery guard alive even after a nested blur detaches a handle.
    let delivery =
        use_root_context(|| Signal::new_in_scope(Rc::<Delivery>::default(), ScopeId::ROOT));
    let mut framing = use_signal(|| Framing {
        bounds: mesh.0.bounds(),
        pose: *pose.peek(),
        projection,
    });
    let mut epoch = use_signal(|| 0u32);
    let mut reduced = use_signal(|| false);
    let appearance = if reduced() {
        crate::Appearance {
            scale: 0.5,
            msaa: false,
            directional: false,
            shadow: false,
            ..appearance
        }
    } else {
        appearance
    };
    let mut callbacks = use_signal(|| (onready, onframe, onerror, onhover));
    callbacks.set((onready, onframe, onerror, onhover));
    let mut stop = move || {
        drag.set(None);
        cancel(active);
    };
    use_drop(stop);
    let _listeners = use_hook(move || {
        let w = web_sys::window().unwrap();
        let doc = w.document().unwrap();
        let visibility = EventListener::new(&doc.clone(), "visibilitychange", move |_| {
            if doc.hidden() {
                stop();
            }
        });
        Rc::new((visibility, EventListener::new(&w, "blur", move |_| stop())))
    });
    use_effect(use_reactive(&locked, move |locked| {
        if locked
            && let Some(d) = drag.write().take()
            && let Some(s) = &*surface.peek()
        {
            let _ = s.canvas.release_pointer_capture(d.id);
        }
    }));
    let mut pick_time = use_signal(|| None::<f64>);
    let mut size_change = use_signal(|| 0u64);
    let mut ready = use_signal(|| false);
    // The app owns the queue. Only a mounted view keeps its draw alive.
    let frames = use_root_context(|| Signal::new_in_scope(Frames::default(), ScopeId::ROOT));
    let mut pending = use_signal(|| None::<Pending>);
    let mut latest = use_signal(|| None);
    let mut watcher = use_signal(|| None::<EventListener>);
    let mut dpi_change = use_signal(|| 0u64);
    // Invalidate immediately during a failed draw. A successful sibling's
    // report can send input before this view's own error report runs.
    let mut invalidate = move |message: String| -> Option<Box<dyn FnOnce()>> {
        if !error.peek().is_empty() {
            return None;
        }
        ready.set(false);
        screen.set(None);
        latest.set(None);
        pick_time.set(None);
        error.set(message.clone());
        drag.set(None);
        let cancelled = detach(active);
        let report = callbacks.peek().2;
        Some(Box::new(move || {
            if let Some(gesture) = cancelled {
                gesture.call(Manipulation::Cancel);
            }
            if let Some(report) = report {
                report.call(message);
            }
        }))
    };
    let mut fail = move |message: String| {
        if let Some(notify) = invalidate(message) {
            notify();
        }
    };
    // Drop listeners after the error handler returns, never inside its
    // own JS callback. Retry mounts a new canvas and keeps valid signals.
    use_effect(move || {
        if !error.read().is_empty() {
            pending.set(None);
            surface.set(None);
        }
    });
    use_effect(move || {
        dpi_change();
        let window = web_sys::window().unwrap();
        let query = format!("(resolution: {}dppx)", window.device_pixel_ratio());
        if let Ok(Some(media)) = window.match_media(&query) {
            watcher.set(Some(EventListener::new(&media, "change", move |_| {
                // Rounding backing dimensions can change the camera aspect
                // even when the CSS box and the pointer haven't moved.
                dpi_change += 1;
                let report = callbacks.peek().3;
                if let Some(report) = report {
                    report.call(None);
                }
            })));
        }
    });

    // Reserve the next frame before returning to a frame-paced input source.
    // Waiting for the reactive effect lets the next input run first and fold
    // into the pending draw on every other tick. The effect still owns the
    // render state, so a burst replaces the input without queuing more draws.
    let mut schedule = move || {
        if pending.peek().as_ref().is_some_and(|p| p.camera == pose) {
            return;
        }
        pending.set(Some(Pending::new(frames, pose, move || {
            pending.set(None);
            let (mesh, view, style, appearance, locked) = latest.write().take()?;
            let result = surface
                .write()
                .as_mut()
                .map(|s| s.render(mesh, view, style, appearance));
            match result {
                Some(Ok(Some((mut frame, drawn)))) => {
                    if *screen.peek() != Some(drawn) {
                        screen.set(Some(drawn));
                    }
                    frame.pick_ms = pick_time.write().take();
                    frame.gesture = drag.peek().is_some() || active.peek().is_some() || locked;
                    let report = callbacks.peek().1?;
                    Some(Box::new(move || report.call(frame)))
                }
                Some(Err(message)) => invalidate(message),
                Some(Ok(None)) => {
                    screen.set(None);
                    drag.set(None);
                    let gesture = detach(active)?;
                    Some(Box::new(move || gesture.call(Manipulation::Cancel)))
                }
                _ => None,
            }
        })));
    };
    use_effect(use_reactive(
        (
            &mesh,
            &projection,
            &show_edges,
            &whole_part,
            &pose,
            &hit,
            &(locked, appearance, controlled),
        ),
        move |(
            mesh,
            projection,
            edges,
            whole_part,
            pose,
            mut hit,
            (locked, appearance, controlled),
        )| {
            let view = framing.write().update(
                Framing {
                    bounds: mesh.0.bounds(),
                    pose: pose(),
                    projection,
                },
                locked,
            );
            if !ready() {
                return;
            }
            if let Some(previous) = surface.peek().as_ref().and_then(|s| s.geometry.clone())
                && previous != mesh
            {
                drag.set(None);
                let was = previous.0.bodies();
                let next = mesh.0.bodies();
                if active.peek().is_some()
                    && (was.len() != next.len()
                        || was.iter().zip(next).any(|(a, b)| {
                            a.instance != b.instance
                                || a.part != b.part
                                || a.visible != b.visible
                                || !std::sync::Arc::ptr_eq(&a.mesh, &b.mesh)
                        }))
                {
                    cancel(active);
                }
            }
            size_change();
            dpi_change();
            let mut selected = hit();
            if let Some(h) = selected
                && !mesh.0.contains_hit(h)
            {
                selected = None;
                if !controlled {
                    hit.set(None);
                }
            }
            let style = Style {
                selected,
                whole_part,
                edges,
            };
            latest.set(Some((mesh, view, style, appearance, locked)));
            schedule();
        },
    ));
    let drawn = screen();
    let cue = drawn.map_or([0.; 6], |s| s.camera.axes);
    let abort = move |e: PointerEvent| {
        let id = e.data().pointer_id();
        if active.peek().as_ref().is_some_and(|h| h.id == id) {
            cancel(active);
        }
        if drag
            .peek()
            .as_ref()
            .is_some_and(|d| d.id == id || d.second.is_some_and(|s| s.0 == id))
        {
            drag.set(None);
        }
    };
    let scene_id = Rc::as_ptr(&mesh.0);
    let start = move |ev: Pointer, axis: usize, rotation: bool, frame: Projected| {
        if delivery.peek().calling.get() {
            return;
        }
        // A second touch may hit the SVG sibling rather than the canvas.
        let mut contacts = drag;
        if *ready.peek()
            && !locked
            && let Some(d) = contacts.write().as_mut()
        {
            d.add_contact(&ev, *pose.peek());
            return;
        }
        if !*ready.peek()
            || locked
            || pending.peek().is_some()
            || ev.ctrl_key()
            || ev.meta_key()
            || ev.alt_key()
            || ev.button() != 0
            || !ev.is_primary()
            || active.peek().is_some()
            || drag.peek().is_some()
        {
            return;
        }
        if let (Some(s), Some(report), Some(gizmo), Some(drawn)) =
            (&*surface.peek(), onmanipulate, gizmo, drawn)
        {
            let rect = s.canvas.get_bounding_client_rect();
            if s.geometry
                .as_ref()
                .is_some_and(|g| Rc::as_ptr(&g.0) == scene_id)
                && *screen.peek() == Some(drawn)
                && drawn.size == [rect.width(), rect.height()]
                && let Some(g) =
                    Gesture::start(frame, axis, rotation, gizmo.snap, pointer(&ev, &rect))
            {
                let reporter = Reporter {
                    callback: report,
                    delivery: Rc::clone(&delivery.peek()),
                };
                if begin(active, &ev, &s.canvas, drawn.size, g, reporter)
                    && let Some(clear) = onhover
                {
                    clear.call(None);
                }
            }
        }
    };
    rsx! {
        div { class:"cad-viewport", style:"position:relative;width:100%;height:100%;overflow:hidden",
            onwheel: move |e| {
                if !wheel_zoom || !*ready.peek() || locked || active.peek().is_some() { return; }
                let wheel = e.data().as_web_event();
                if wheel.ctrl_key() || wheel.meta_key() || wheel.delta_y()==0. {return;}
                e.prevent_default();
                let unit = match wheel.delta_mode() { 1 => 16., 2 => drawn.map_or(500.,|s|s.size[1]), _ => 1. };
                pose.write().wheel((wheel.delta_y()*unit) as f32);
                schedule();
            },
            for (attempt,mesh) in [(epoch(),mesh.clone())] {
            canvas {
                key:"{attempt}",
                tabindex:"0", aria_label:"{label}. Arrows orbit, Shift and arrows pan, plus and minus zoom, F fits, Home resets.",
                style:"display:block;width:100%;height:100%;touch-action:none;outline-offset:-3px",
                onkeydown:move |e| {
                    let k=e.data().as_web_event();
                    if k.is_composing() || k.ctrl_key() || k.meta_key() || k.alt_key() {return;}
                    if k.key()=="Escape" {stop();return;}
                    if !*ready.peek() || locked || active.peek().is_some() {return;}
                    let aspect=drawn.map_or(1.,|s|(s.size[0]/s.size[1]) as f32);
                    let mut next=*pose.peek();
                    match k.key().as_str(){
                        "ArrowUp"=>next.drag(0.,-0.04,aspect,k.shift_key()),
                        "ArrowDown"=>next.drag(0.,0.04,aspect,k.shift_key()),
                        "ArrowLeft"=>next.drag(-0.04,0.,aspect,k.shift_key()),
                        "ArrowRight"=>next.drag(0.04,0.,aspect,k.shift_key()),
                        "+"|"="=>next.wheel(-120.),
                        "-"=>next.wheel(120.),
                        "f"|"F"=>next.fit(),
                        "Home"=>next=Pose::oriented(orientation),
                        _=>return,
                    }
                    e.prevent_default();
                    pose.set(next);
                    schedule();
                },
                onmounted: move |e| async move {
                    let Ok(canvas) = e.data().as_web_event().dyn_into::<HtmlCanvasElement>() else {
                        fail("Expected an HTML canvas".into());
                        return;
                    };
                    let lost = EventListener::new(&canvas, "webglcontextlost", move |_| {
                        if *epoch.peek()==attempt {fail("WebGL context lost. Retry on a fresh canvas.".into());}
                    });
                    let result=Web::new(renderer, canvas.clone(), move |msg| {
                        let mut fail=fail;
                        if *epoch.peek()==attempt { fail(msg); }
                    }).await;
                    if *epoch.peek()!=attempt || !canvas.is_connected() || !error.peek().is_empty() {return;}
                    match result {
                        Ok(mut gpu) => {
                            gpu.set_uncached(uncached);
                            let info = gpu.diagnostics();
                            surface.set(Some(Surface { canvas, gpu, geometry: None, _lost: lost }));
                            ready.set(true);
                            let report = callbacks.peek().0;
                            if let Some(report) = report { report.call(info); }
                        }
                        Err(message) => fail(message),
                    }
                },
                onresize: move |_| {
                    if active.peek().as_ref().is_some_and(|h| {
                        let r = h.canvas.get_bounding_client_rect();
                        h.size != [r.width(), r.height()]
                    }) { cancel(active); }
                    size_change += 1;
                },
                oncontextmenu: move |e| e.prevent_default(),
                onpointerdown: move |e| {
                    if !*ready.peek() || locked || active.peek().is_some() || delivery.peek().calling.get() { return; }
                    let ev = e.data().as_web_event();
                    let touch = ev.pointer_type()=="touch";
                    if let Some(d)=drag.write().as_mut(){
                        d.add_contact(&ev,*pose.peek());
                        return;
                    }
                    if !ev.is_primary() || ev.ctrl_key() || ev.meta_key() || ev.alt_key() {return;}
                    if let Some(s) = &*surface.peek() && let Some(shown) = &s.geometry {
                        if s.canvas.set_pointer_capture(ev.pointer_id()).is_err() || !s.canvas.has_pointer_capture(ev.pointer_id()) { return; }
                        let rect=s.canvas.get_bounding_client_rect();
                        drag.set(Some(Drag { scene: Rc::downgrade(&shown.0),
                            press:screen.peek().filter(|frame|frame.size==[rect.width(),rect.height()]),
                            origin:[rect.left(),rect.top()],
                            start:[ev.client_x() as f32,ev.client_y() as f32],touch,second:None,pinch:None,canvas:s.canvas.clone(),
                            id: ev.pointer_id(), x: ev.client_x() as f32,
                             y: ev.client_y() as f32, distance: 0., pan: ev.shift_key() || ev.button()!=0 }));
                        // Captured moves under the drag threshold do not update
                        // the pose, so a camera effect cannot clear this hit.
                        if let Some(clear)=onhover {clear.call(None);}
                    }
                },
                onpointermove: move |e| {
                    let ev = e.data().as_web_event();
                    if active.peek().is_some() { return advance(active, &ev, false); }
                    if !*ready.peek() || locked { return; }
                    let mut guard = drag.write();
                    if let Some(d) = guard.as_mut() {
                        let Some(size)=d.size() else {
                            guard.take();
                            return;
                        };
                        let mut next=*pose.peek();
                        d.move_to(&ev,&mut next,size);
                        if *pose.peek()!=next {
                            pose.set(next);
                            schedule();
                        }
                    } else if let Some(report)=onhover {
                        drop(guard);
                        // This may be the last move. Never leave the previous
                        // hit visible if the submitted frame cannot be used.
                        let hit = if !inspection_only && appearance.clip_z.is_none()
                            && pending.peek().is_none() && let Some(drawn)=drawn
                            && *screen.peek()==Some(drawn) {
                            surface.peek().as_ref().and_then(|s|s.hover(&ev,drawn))
                        } else { None };
                        report.call(hit);
                    }
                },
                onpointerleave:move |_|if let Some(report)=onhover {report.call(None);},
                onpointercancel: abort,
                onlostpointercapture: abort,
                onpointerup: move |e| {
                    let ev = e.data().as_web_event();
                    if active.peek().is_some() { return advance(active, &ev, true); }
                    if !*ready.peek() || locked {return;}
                    if let Some(d)=drag.write().as_mut() && let Some((id,x,y))=d.second {
                        if d.id==ev.pointer_id() {d.id=id;d.x=x;d.y=y;}
                        else if id!=ev.pointer_id(){return;}
                        d.second=None;
                        d.pinch=None;
                        return;
                    }
                    if !drag.peek().as_ref().is_some_and(|d| d.id == ev.pointer_id()) { return; }
                    // A host can synchronously blur or dispatch another input
                    // from onselect. Finish capture and release all guards first.
                    let released = drag.write().take();
                    if let Some(d) = released
                        && !inspection_only && appearance.clip_z.is_none()
                        && !d.pan && d.distance + (d.x-ev.client_x() as f32).hypot(d.y-ev.client_y() as f32) < 4.
                        && pending.peek().is_none()
                        && let Some(drawn) = drawn
                        && d.scene.upgrade().is_some_and(|scene| Rc::ptr_eq(&scene, &mesh.0)) {
                        let Some(rect) = surface.peek().as_ref()
                            .filter(|s|s.geometry.as_ref()==Some(&mesh))
                            .map(|s|s.canvas.get_bounding_client_rect()) else {return;};
                        if d.press!=Some(drawn) || d.origin!=[rect.left(),rect.top()]
                            || drawn.size != [rect.width(),rect.height()] || *screen.peek()!=Some(drawn) {return;}
                        drop(d);
                        let x = (f64::from(ev.client_x()) - rect.left()) / rect.width();
                        let y = (f64::from(ev.client_y()) - rect.top()) / rect.height();
                        let t = now();
                        let value = mesh.0.pick(&drawn.camera, x as f32, y as f32);
                        pick_time.set(Some(now()-t));
                        hit.set(value);
                        if let Some(report) = onselect { report.call(value); }
                    }
                }
            }
            }
            if let Some(drawn) = drawn {
                if appearance.clip_z.is_none(){
                    if let Some(ref context)=ghost { {overlay::ghost(drawn, &context.0)} }
                    {overlay::annotations(drawn, screen, grid, &dimensions, ondimension.filter(|_|!locked && !inspection_only))}
                }
                {overlay::render(drawn, gizmo, if appearance.clip_z.is_none() { &markers } else { &[] }, start)}
            }
            if show_axes && ready() {
                svg { view_box:"0 0 100 100", style:"position:absolute;bottom:4px;left:4px;width:90px;pointer-events:none",
                    for i in 0..3 {
                        g { color: ["#ff887d","#9adf8d","#7bc4ff"][i],
                            line { x1:"50", y1:"50", x2:50.+cue[2*i]*32., y2:50.+cue[2*i+1]*32.,
                                stroke:"currentColor", stroke_width:"2" }
                            text { x:46.+cue[2*i]*43., y:54.+cue[2*i+1]*43.,
                                fill:"currentColor", font_size:"13", {["X","Y","Z"][i]} }
                        }
                    }
                }
            }
            if !error.read().is_empty() {
                div { role:"alert", style:"position:absolute;inset:10%;color:#ffc7ab;background:#102234;padding:1em;overflow:auto",
                    "{error}"
                    button { r#type:"button", onclick:move |_| {
                        reduced.set(false);
                        error.set(String::new());
                        epoch += 1;
                    }, "Retry viewport" }
                    button { r#type:"button", onclick:move |_| {
                        reduced.set(true);
                        error.set(String::new());
                        epoch += 1;
                    }, "Retry at half resolution without AA or shadows" }
                }
            }
        }
    }
}
