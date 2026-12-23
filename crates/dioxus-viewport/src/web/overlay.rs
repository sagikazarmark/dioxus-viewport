use super::{Gizmo, Marker, Pointer, Projected, Screen};
use dioxus::{prelude::*, web::WebEventExt};
use std::fmt::Write;

const COLORS: [&str; 3] = ["#ff887d", "#9adf8d", "#7bc4ff"];
const INK: &str = "#122334";
const LETTERS: [&str; 3] = ["X", "Y", "Z"];

pub(super) fn ghost(screen: Screen, scene: &crate::Scene) -> Element {
    let [width, height] = screen.size;
    let mut path = String::new();
    let mut limited = false;
    let mut remaining = 4096;
    'bodies: for body in scene.bodies().iter().filter(|b| b.visible) {
        let project = |p: [f32; 3]| {
            let world = std::array::from_fn(|i| {
                f64::from(body.translation[i])
                    + (0..3)
                        .map(|j| f64::from(p[j]) * f64::from(body.rotation[j][i]))
                        .sum::<f64>()
            });
            Projected::new(screen.camera, screen.size, world, [[0.; 3]; 3]).map(|p| p.center)
        };
        for &[a, b] in &body.mesh.edges {
            if remaining == 0 {
                limited = true;
                break 'bodies;
            }
            remaining -= 1;
            if let (Some([x, y]), Some([u, v])) = (project(a), project(b)) {
                let _ = write!(path, "M{x:.2},{y:.2}L{u:.2},{v:.2}");
            }
        }
    }
    rsx! {
        svg{view_box:"0 0 {width} {height}",style:"position:absolute;inset:0;width:100%;height:100%;pointer-events:none","aria-hidden":"true",
            path{d:path,stroke:"#ffc4ff",stroke_width:1.75,stroke_dasharray:"5 4",fill:"none"}
        }
        span{style:"position:absolute;bottom:4px;right:4px;background:{INK};color:#ffc4ff;pointer-events:none",
            "X-ray context" if limited {" · first 4096 edges"} else if remaining==4096 {" · no edges"}
        }
    }
}

pub(super) fn annotations(
    screen: Screen,
    current: Signal<Option<Screen>>,
    grid: Option<crate::Plane>,
    dimensions: &[crate::Dimension],
    edit: Option<EventHandler<u32>>,
) -> Element {
    use crate::Plane;
    if grid.is_none() && dimensions.is_empty() {
        return rsx! {};
    }
    let [width, height] = screen.size;
    let point = |p| {
        Projected::new(screen.camera, screen.size, p, [[0.; 3]; 3])
            .map(|p| p.center)
            .filter(|p| p.iter().all(|x| x.is_finite()))
    };
    let marks = dimensions
        .iter()
        .filter_map(|d| {
            let a = point(d.anchors[0])?;
            let b = point(d.anchors[1])?;
            ((0.0..=2. * width).contains(&(a[0] + b[0]))
                && (0.0..=2. * height).contains(&(a[1] + b[1])))
            .then_some((d, a, b))
        })
        .collect::<Vec<_>>();
    // Keep host edit buttons distinct even when their projected midpoints
    // coincide. Use a scrollable stack for a very short viewport.
    let panel_width = width.min(160.);
    let mut path = String::new();
    let mut caption = String::new();
    if let Some(plane) = grid
        && let Some(step) = crate::grid_step(screen.camera.height.into(), height)
    {
        let (a, b) = match plane {
            Plane::XY => (0, 1),
            Plane::YZ => (1, 2),
            Plane::XZ => (0, 2),
        };
        let center = screen.camera.center.map(f64::from);
        let radius = ((width.max(height) / 40.).ceil() as i32).clamp(2, 64);
        for (u, v) in [(a, b), (b, a)] {
            for n in -radius..=radius {
                let mut p = [0.; 3];
                p[u] = ((center[u] / step).round() + f64::from(n)) * step;
                let mut first = None;
                let mut last = None;
                for j in -radius..=radius {
                    p[v] = center[v] + f64::from(j) * step;
                    if let Some(here) = point(p) {
                        first.get_or_insert(here);
                        last = Some(here);
                    }
                }
                if let (Some([x, y]), Some([a, b])) = (first, last) {
                    let _ = write!(path, "M{x:.1},{y:.1}L{a:.1},{b:.1}");
                }
            }
        }
        caption = format!("{plane:?} · {step} mm");
    }
    rsx! {
        svg{view_box:"0 0 {width} {height}",style:"position:absolute;inset:0;width:100%;height:100%;pointer-events:none","aria-hidden":"true",
            if grid.is_some(){
                path{d:path,stroke:"white",stroke_width:"0.7",opacity:"0.26",fill:"none"}
                if let Some([x,y])=point([0.;3]){circle{cx:x,cy:y,r:4,stroke:"white",fill:INK}}
                text{x:width-8.,y:18,text_anchor:"end",fill:"white",stroke:INK,stroke_width:3,style:"paint-order:stroke;font:13px system-ui","{caption}"}
            }
            for (_,a,b) in &marks {
                line{x1:a[0],y1:a[1],x2:b[0],y2:b[1],stroke:"#ffedac",stroke_width:2}
                for p in [a,b]{circle{cx:p[0],cy:p[1],r:3,fill:"#ffedac",stroke:INK}}
            }
            if edit.is_some() && 24.+36.*marks.iter().filter(|(d,..)|d.editable).count() as f64 <= height {
                for (i,(_,a,b)) in marks.iter().filter(|(d,..)|d.editable).enumerate(){
                    line{x1:(a[0]+b[0])/2.,y1:(a[1]+b[1])/2.,x2:width-panel_width,y2:42.+36.*i as f64,stroke:"#ffedac",stroke_width:1,stroke_dasharray:"3 3"}
                }
            }
        }
        if let Some(report)=edit && marks.iter().any(|(d,..)|d.editable) {
            div{style:"position:absolute;right:0;top:24px;width:{panel_width}px;max-height:calc(100% - 24px);overflow:auto;z-index:1",
                onwheel:move |event|event.stop_propagation(),
                for (id,label) in marks.iter().filter(|(d,..)|d.editable).map(|(d,..)|(d.id,d.label.clone())){
                    button{key:"{id}",r#type:"button",style:"box-sizing:border-box;display:block;width:100%;height:36px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;background:{INK};color:white;padding:3px;border:1px solid white;outline-offset:-3px",title:"{label}",
                        onclick:move |_| {
                            // A failed draw clears the screen before the DOM
                            // removes the old edit buttons.
                            if *current.peek()==Some(screen) { report.call(id); }
                        },
                        "{label}"
                    }
                }
            }
        }
        for (d,a,b) in marks.into_iter().filter(|(d,..)|!d.editable||edit.is_none()) {
            {
                let x=(a[0]+b[0])/2.;
                let y=(a[1]+b[1])/2.;
                let style=format!("position:absolute;left:{x}px;top:{y}px;transform:translate(-50%,-50%);background:{INK};color:white;padding:3px");
                rsx!{
                    span{style:"{style};pointer-events:none","{d.label}"}
                }
            }
        }
    }
}

pub(super) fn render(
    screen: Screen,
    gizmo: Option<Gizmo>,
    markers: &[Marker],
    start: impl Fn(Pointer, usize, bool, Projected) + Copy + 'static,
) -> Element {
    if gizmo.is_none() && markers.is_empty() {
        return rsx! {};
    }
    let project = |origin, axes| Projected::new(screen.camera, screen.size, origin, axes);
    let frame = gizmo.and_then(|g| project(g.origin, g.axes));
    let [width, height] = screen.size;
    let length = (width.min(height) * 0.32).clamp(48., 80.);
    rsx! {
        svg {
            "aria-hidden": "true",
            style: "position:absolute;inset:0;width:100%;height:100%;pointer-events:none;touch-action:none;user-select:none",
            view_box: "0 0 {width} {height}",
            for marker in markers {
                if let Some(p) = project(marker.origin, marker.axes) {
                    g { "data-marker": "{marker.label}",
                        for i in 0..3 {
                            if let Some(end) = p.tip(i, 17.) {
                                line { x1:p.center[0], y1:p.center[1], x2:end[0], y2:end[1],
                                    stroke: COLORS[i], stroke_width:"2.5", stroke_linecap:"round" }
                            }
                        }
                        circle { cx:p.center[0], cy:p.center[1], r:4, fill:INK, stroke:"white", stroke_width:"1.5" }
                        text { x:p.center[0]+7., y:p.center[1]-9., style:"paint-order:stroke;stroke-linejoin:round",
                            fill:"white", stroke:INK, stroke_width:"3", font_size:"11", "{marker.label}" }
                    }
                }
            }
            if let Some(p) = frame {
                for i in 0..3 {
                    if let Some(points) = p.ring(i, length * 0.57) {
                        {
                            let mut path = String::with_capacity(1000);
                            for [x,y] in points {
                                let _ = write!(path, "{x:.2},{y:.2} ");
                            }
                            // Put the grab point between axes, on the wider diagonal.
                            let [cx,cy] = p.center;
                            let extent = |[x,y]: [f64;2]| (x-cx).hypot(y-cy);
                            let [x,y] = if extent(points[8]) >= extent(points[24]) { points[8] } else { points[24] };
                            let down = move |e: PointerEvent| {
                                e.prevent_default();
                                start(e.data().as_web_event(), i, true, p)
                            };
                            rsx! {
                                g { fill:"none", stroke_linejoin:"round",
                                    polygon { points:"{path}", stroke:INK, stroke_width:"4", opacity:"0.64" }
                                    polygon { points:"{path}", stroke:COLORS[i], stroke_width:"2" }
                                    polygon { points:"{path}", stroke:"transparent", stroke_width:"10",
                                        style:"pointer-events:stroke;cursor:grab", onpointerdown:down }
                                    circle { "data-handle": ["rx","ry","rz"][i], cx:x, cy:y, r:5,
                                        fill:INK, stroke:COLORS[i], stroke_width:"2.5",
                                        style:"pointer-events:all;cursor:grab", onpointerdown:down }
                                }
                            }
                        }
                    }
                }
                for i in 0..3 {
                    if let Some([x,y]) = p.tip(i, length) {
                        {
                            let down = move |e: PointerEvent| {
                                e.prevent_default();
                                start(e.data().as_web_event(), i, false, p)
                            };
                            rsx! {
                                g { stroke_linecap:"round",
                                    line { x1:p.center[0], y1:p.center[1], x2:x, y2:y,
                                        stroke:INK, stroke_width:"5", opacity:"0.8" }
                                    line { x1:p.center[0], y1:p.center[1], x2:x, y2:y,
                                        stroke:COLORS[i], stroke_width:"2.5" }
                                    line { x1:(x+p.center[0])/2., y1:(y+p.center[1])/2., x2:x, y2:y,
                                        stroke:"transparent", stroke_width:"11", style:"pointer-events:stroke;cursor:move",
                                        onpointerdown:down }
                                    circle { "data-handle": ["tx","ty","tz"][i], cx:x, cy:y, r:10,
                                        fill:COLORS[i], stroke:INK, stroke_width:"1.5",
                                        style:"pointer-events:all;cursor:move", onpointerdown:down }
                                    text { x:x, y:y+4., fill:INK, font_size:"11", font_weight:"bold",
                                        text_anchor:"middle", {LETTERS[i]} }
                                }
                            }
                        }
                    }
                }
                circle { cx:p.center[0], cy:p.center[1], r:4, fill:"white", stroke:INK, stroke_width:"2" }
                if !p.all_available() {
                    text { x:width-8., y:height-9., text_anchor:"end", style:"paint-order:stroke;stroke-linejoin:round",
                        fill:"white", stroke:INK, stroke_width:"3", font_size:"11", "Orbit for more handles" }
                }
            }
        }
    }
}
