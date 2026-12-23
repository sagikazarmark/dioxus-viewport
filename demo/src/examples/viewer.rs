use crate::compare;
use dioxus::{html::FileData, prelude::*};
use dioxus_viewport::prelude::*;
use glam::{Mat3, Vec3};
use std::sync::Arc;

const LIMIT: u64 = 4 * 1024 * 1024;
const PRESETS: [Orientation; 3] = [Orientation::Isometric, Orientation::Top, Orientation::Front];

fn copies(mesh: Mesh) -> Result<Geometry, String> {
    // Centre the local pivot once, so rotations leave the instance centre fixed.
    let [lo, hi] = mesh.bounds.map(Vec3::from);
    let centre = (lo + hi) / 2.;
    let mut mesh = Mesh::new(
        mesh.revision,
        mesh.positions
            .into_iter()
            .map(|p| (Vec3::from(p) - centre).into())
            .collect(),
        mesh.normals,
        mesh.triangles,
        mesh.faces,
    )?;
    mesh.edges = mesh.feature_edges();
    let shared = Arc::new(mesh);
    let mut left = Body::new(shared.clone(), InstanceId(0), PartId(0));
    let mut right = Body::new(shared, InstanceId(1), PartId(0));
    let gap = (hi.x - lo.x) * 0.5 + hi.distance(lo) * 0.09;
    left.translation[0] = -gap;
    right.translation[0] = gap;
    right.color = [0.61, 0.57, 0.98];
    Scene::new(vec![left, right]).map(Geometry::from)
}

fn moved(
    start: &Scene,
    index: usize,
    axis: usize,
    rotation: bool,
    delta: f64,
) -> Result<Geometry, String> {
    let mut poses: Vec<_> = start
        .bodies()
        .iter()
        .map(|b| (b.rotation, b.translation))
        .collect();
    let (basis, offset) = &mut poses[index];
    if rotation {
        let turn = Mat3::from_axis_angle(Vec3::AXES[axis], (delta as f32).to_radians());
        let matrix = turn * Mat3::from_cols_array_2d(basis);
        *basis = Mat3::from_quat(glam::Quat::from_mat3(&matrix).normalize()).to_cols_array_2d();
    } else {
        offset[axis] += delta as f32;
    }
    start.reposition(&poses).map(Geometry::from)
}

async fn load(file: FileData) -> Result<Geometry, String> {
    if file.size() > LIMIT {
        return Err("File exceeds 4 MiB".into());
    }
    let bytes = file
        .read_bytes()
        .await
        .map_err(|_| "Could not read local file")?;
    copies(Mesh::binary_stl(&bytes)?)
}

#[component]
pub fn Viewer(expanded: bool) -> Element {
    let mut comparing = use_signal(|| false);
    let sample = use_hook(|| copies(Mesh::fixed()).unwrap());
    let mut mesh = use_signal(|| sample.clone());
    let mut selection = use_signal(|| None::<Hit>);
    let mut start = use_signal(|| None::<Geometry>);
    let mut edges = use_signal(|| true);
    let mut studio = use_signal(|| false);
    let mut snap = use_signal(|| false);
    let mut whole = use_signal(|| false);
    let mut loading = use_signal(|| false);
    let mut error = use_signal(String::new);
    let mut epoch = use_signal(|| 0u32);
    let mut grid = use_signal(|| None::<Plane>);
    let mut tools = use_signal(|| expanded);
    let mut perspective = use_signal(|| false);
    let mut hover = use_signal(|| None::<(usize, Hit)>);
    let mut anchor = use_signal(|| None::<[f64; 3]>);
    let mut undo = use_signal(|| None::<Geometry>);
    let mut isolate = use_signal(|| false);
    let mut context = use_signal(|| false);
    let isolated = use_memo(move || {
        if !isolate() {
            return None;
        }
        let [a, b]: [Body; 2] = mesh().0.bodies().to_vec().try_into().ok()?;
        Some((
            Geometry::from(Scene::new(vec![a]).ok()?),
            Geometry::from(Scene::new(vec![b]).ok()?),
        ))
    });
    let mut views = PRESETS.map(|orientation| use_signal(|| Pose::oriented(orientation)));
    let mut clear_hover = move |i: usize| {
        if hover
            .peek()
            .as_ref()
            .is_some_and(|(source, _)| *source == i)
        {
            hover.set(None);
        }
    };
    // Keep a fixed hook per view. Callback::new in the render loop would
    // accumulate scope-owned entries until the entire app unmounts.
    let report_hover = [0, 1, 2].map(|i| {
        use_effect(move || {
            if tools() {
                let _ = views[i].read();
                clear_hover(i);
            }
        });
        use_callback(move |value: Option<Hit>| match value {
            Some(hit) => hover.set(Some((i, hit))),
            None => clear_hover(i),
        })
    });
    use_effect(move || {
        if tools() {
            let _ = mesh.read();
            let _ = (perspective(), epoch(), isolate(), comparing());
            if hover.peek().is_some() {
                hover.set(None);
            }
        }
    });
    let backends = PRESETS.map(|_| use_signal(String::new));
    let locked = start.read().is_some();
    let busy = locked || loading();
    let index = selection().map_or(0, |h| h.instance.0 as usize);
    let origin = mesh.read().0.bodies()[index].translation.map(f64::from);
    let handle = Gizmo {
        axes: Body::IDENTITY.map(|a| a.map(f64::from)),
        origin,
        snap: snap(),
    };
    let pick = selection().map_or_else(
        || "Select a face".to_string(),
        |h| format!("Copy {} · Face {}", h.instance.0 + 1, h.face.0),
    );
    let mut update = move |result: Result<Geometry, String>| match result {
        Ok(next) => {
            isolate.set(false);
            anchor.set(None);
            undo.set(None);
            hover.set(None);
            selection.set(None);
            mesh.set(next);
            error.set(String::new());
            for (mut camera, orientation) in views.into_iter().zip(PRESETS) {
                camera.set(Pose::oriented(orientation));
            }
        }
        Err(message) => error.set(message),
    };
    let manipulate = move |event| match event {
        Manipulation::Begin => start.set(Some(mesh())),
        Manipulation::Move {
            axis,
            rotation,
            delta,
        } => {
            if let Some(base) = start.peek().as_ref() {
                match moved(&base.0, index, axis, rotation, delta) {
                    Ok(next) => mesh.set(next),
                    Err(message) => error.set(message),
                }
            }
        }
        Manipulation::End => {
            if let Some(base) = start.write().take() {
                if base
                    .0
                    .bodies()
                    .iter()
                    .zip(mesh.peek().0.bodies())
                    .any(|(a, b)| a.translation != b.translation || a.rotation != b.rotation)
                {
                    undo.set(Some(base));
                    anchor.set(None);
                    selection.set(None);
                } else {
                    mesh.set(base);
                }
            }
        }
        Manipulation::Cancel => {
            if let Some(old) = start.write().take() {
                mesh.set(old);
            }
        }
    };
    rsx! {
        div { class:"explorer",
            header {
                if !cfg!(feature="gallery") {
                    h1 { "Dioxus " span { "Viewport" } }
                }
                if !cfg!(any(feature="three-d", feature="gallery")) {
                    button{disabled:busy,onclick:move |_|comparing.toggle(),if comparing(){"Return to viewer"}else{"Compare"}}
                }
                if !comparing(){
                label { class: "open", "Open binary STL"
                    input { r#type: "file", accept: ".stl", disabled: busy,
                        onchange: move |event| async move {
                            let Some(file) = event.files().into_iter().next() else { return };
                            loading.set(true);
                            update(load(file).await);
                            loading.set(false);
                        }
                    }
                }
                button { disabled: busy, onclick: move |_| update(Ok(sample.clone())), "Sample" }
                }
            }
            if comparing(){compare::Compare{}}else{
            nav { aria_label:"View controls",
                for preset in [Orientation::Isometric, Orientation::Top, Orientation::Front, Orientation::Side] {
                    button { disabled: busy, onclick: move |_| views[0].set(Pose::oriented(preset)), "{preset:?}" }
                }
                button { disabled: busy, onclick: move |_| for mut view in views { view.write().fit() }, "Fit" }
                button { aria_pressed: edges(), onclick: move |_| edges.toggle(), "Edges" }
                if cfg!(feature="gallery") || !cfg!(feature="three-d") {
                    button { aria_pressed: studio(), onclick: move |_| studio.toggle(), "Studio lighting" }
                }
                button { aria_pressed: whole(), onclick: move |_| whole.toggle(), "Whole copy" }
                button { aria_pressed: snap(), disabled: busy, onclick: move |_| snap.toggle(), "Snap" }
                button { disabled: busy, onclick: move |_| epoch += 1, "Remount" }
                button { disabled:busy,aria_pressed:tools(),onclick:move |_|{isolate.set(false);hover.set(None);tools.toggle();},"View tools" }
            }
            if tools(){
                nav{aria_label:"Camera and measurement",
                    OrientationCube{camera:views[0],disabled:busy}
                    button{disabled:busy,aria_pressed:perspective(),onclick:move |_|perspective.toggle(),"Perspective"}
                    button{disabled:busy,aria_pressed:isolate(),onclick:move |_|{
                        selection.set(None);hover.set(None);anchor.set(None);isolate.toggle();
                    },"Isolate first copy"}
                    button{disabled:busy||!isolate(),aria_pressed:context(),onclick:move |_|context.toggle(),"Ghost second copy"}
                    for plane in [Plane::XY,Plane::XZ,Plane::YZ] {
                        button{disabled:busy,aria_pressed:grid()==Some(plane),onclick:move |_|{
                            let next=if grid()==Some(plane){None}else{Some(plane)};
                            grid.set(next);
                        },"Grid {plane:?}"}
                    }
                    button{disabled:busy||selection().is_none(),onclick:move |_|anchor.set(selection().map(|h|h.position.map(f64::from))),"Set mesh anchor"}
                    button{disabled:busy||undo.read().is_none(),onclick:move |_|{
                        if let Some(previous)=undo.write().take(){mesh.set(previous);selection.set(None);anchor.set(None);}
                    },"Undo move"}
                    for axis in 0..3{
                        button{disabled:busy,onclick:move |_|{
                            let base=mesh();
                            if let Ok(next)=moved(&base.0,index,axis,false,1.){undo.set(Some(base));mesh.set(next);selection.set(None);anchor.set(None);}
                        },"Move +1 mm "{["X","Y","Z"][axis]}}
                    }
                    for (i,b) in mesh.read().0.bodies().iter().enumerate(){
                        button{disabled:busy||isolate(),onclick:move |_|{
                            let current=mesh();
                            let b=&current.0.bodies()[i];
                            let camera=views[0]().view(&current.0,1.,if perspective(){Projection::Perspective}else{Projection::Orthographic});
                            // Select via the same geometric query used by the canvas.
                            let p=Vec3::from(b.translation);
                            let ndc=glam::Mat4::from_cols_array(&camera.matrix).project_point3(p);
                            selection.set(current.0.pick(&camera,(ndc.x+1.)/2.,(1.-ndc.y)/2.));
                        },{format!("Pick at pivot {}",b.instance.0+1)}}
                    }
                    span { class:"hover-readout",
                        if let Some((_,h))=hover() { {format!("Hover: copy {} · face {}",h.instance.0+1,h.face.0)} }
                    }
                }
            }
            if !error().is_empty() { p { role: "alert", "{error}" } }
            div { class: "views",
                for (i, label) in ["Orbit", "Top", "Front"].into_iter().enumerate() {
                    section { key: "{epoch}-{i}",
                        // A resize changes framing without writing a camera pose.
                        onresize: move |_| clear_hover(i),
                        Viewport {
                            label:label.to_owned(),
                            orientation:PRESETS[i],
                            projection:if perspective(){Projection::Perspective}else{Projection::Orthographic},
                            grid:if tools(){grid()}else{None},
                            onhover:tools().then_some(report_hover[i]),
                            onerror:move |_|clear_hover(i),
                            dimensions:if tools() && !busy {
                                anchor().zip(selection()).and_then(|(p,h)|Dimension::estimate(0,[p,h.position.map(f64::from)])).into_iter().collect()
                            }else{vec![]},
                            appearance:dioxus_viewport::Appearance{views:3,lights:studio().then_some([0.35,0.55,0.22,0.19]),..Default::default()},
                            mesh: isolated().map_or_else(&*mesh,|pair|pair.0), camera: views[i], selection,
                            ghost: isolated().filter(|_|context()).map(|pair|pair.1),
                            onready: move |info| {
                                let mut backend = backends[i];
                                backend.set(info);
                            },
                            show_edges: edges(), whole_part: whole(), locked: busy,
                            gizmo: handle, onmanipulate: manipulate,
                        }
                        small { title: backends[i](), "{label}" }
                    }
                }
            }
            footer {
                output { "{pick}" }
                span { id: "position", "Pivot {origin:.1?} mm" }
                span { "Drag to orbit · Shift to pan · Wheel to zoom" }
            }
            p { "Drag an arrow to move or a ring to rotate. Escape cancels. Files stay in this tab (4 MiB max)." }
            }
        }
    }
}
