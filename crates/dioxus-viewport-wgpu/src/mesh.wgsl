struct View {
    transform: mat4x4f,
    selection: vec4u, // revision, part, instance, face
    flags: vec4u,     // selected, whole part, padding
    lights: vec4f,
    eye: vec4f,
    plane: vec4f,
    key: vec4f,
    fill: vec4f,
    toward_eye: vec4f,
    stroke: vec4f, // backing width, height, radius in backing pixels, depth bias
}
@group(0) @binding(0) var<uniform> view: View;
struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) rgb: vec3f,
    @location(1) world: vec3f,
    @location(2) normal: vec3f,
    @location(3) @interpolate(flat) lit: u32,
}
@vertex fn vertex(
    @location(0) position: vec3f, @location(1) normal: vec3f, @location(2) face: u32,
    @location(3) translation: vec3f, @location(4) color: vec3f, @location(5) ids: vec3u,
    @location(6) x: vec3f, @location(7) y: vec3f, @location(8) z: vec3f,
) -> Vertex {
    let rotation = mat3x3f(x, y, z);
    let light = normalize(vec3f(-0.4, -0.5, 0.8));
    let world = rotation * position + translation;
    let k = 0.46 + 0.54 * max(dot(light, rotation * normal), 0.);
    let highlight = view.flags.x != 0u && all(ids == view.selection.xyz)
        && (view.flags.y != 0u || face == view.selection.w);
    let rgb = select(select(color * k, color, view.flags.z != 0u), vec3f(1., 0.59, 0.14), highlight);
    return Vertex(view.transform * vec4f(world, 1.), rgb, world, rotation*normal, select(view.flags.z,0u,highlight));
}
@vertex fn shadow(@location(0) position: vec3f, @location(3) translation: vec3f,
    @location(6) x: vec3f, @location(7) y: vec3f, @location(8) z: vec3f) -> Vertex {
    let world = mat3x3f(x,y,z) * position + translation;
    let ground = world - (world.z-view.plane.x)*vec3f(-0.5,-0.625,1.);
    return Vertex(view.transform * vec4f(ground,1.),vec3f(0.024,0.041,0.067),ground,vec3f(0.),0u);
}
struct Edge {
    @builtin(position) clip: vec4f,
    @location(0) local: vec3f, // along, across, projected segment length
}
@vertex fn line(@builtin(vertex_index) corner: u32,
    @location(0) start: vec3f, @location(1) end: vec3f, @location(3) translation: vec3f,
    @location(6) x: vec3f, @location(7) y: vec3f, @location(8) z: vec3f) -> Edge {
    let rotation = mat3x3f(x, y, z);
    var a = rotation * start + translation;
    var b = rotation * end + translation;
    let hidden = Edge(vec4f(0.,0.,-1.,1.), vec3f(0.));
    if (view.flags.w != 0u) {
        let height = view.plane.y;
        if (min(a.z,b.z) > height) { return hidden; }
        if (a.z > height) { a = mix(a,b,(height-a.z)/(b.z-a.z)); }
        if (b.z > height) { b = mix(b,a,(height-b.z)/(a.z-b.z)); }
    }

    // Clip before dividing by w. Interpolate the expanded strip in screen
    // space (w = 1), including on WebGL2 without noperspective varyings.
    var p = view.transform * vec4f(a,1.);
    var q = view.transform * vec4f(b,1.);
    if (max(p.z,q.z) < 0.) { return hidden; }
    if (p.z < 0.) { p = mix(p,q,p.z/(p.z-q.z)); }
    if (q.z < 0.) { q = mix(q,p,q.z/(q.z-p.z)); }
    let first = p.xyz / p.w;
    let last = q.xyz / q.w;
    let half_size = view.stroke.xy * 0.5;
    let delta = (last.xy - first.xy) * half_size;
    let len = length(delta);
    if (len < 0.001) { return hidden; }
    let tangent = delta / len;
    let normal = vec2f(-tangent.y,tangent.x);
    let pad = view.stroke.z + 1.;
    let at_end = corner >= 2u;
    // Bound the depth extrapolation of caps on nearly end-on segments.
    let slope = (last.z-first.z)/len;
    let cap = min(pad,4.*view.stroke.w/max(abs(slope),1e-9));
    let along = select(-cap,cap,at_end);
    let across = select(-pad,pad,(corner & 1u) != 0u);
    let base = select(first,last,at_end);
    let xy = base.xy + (tangent*along + normal*across)/half_size;
    // At a receding crease, face and stroke samples can differ by up to
    // a pixel along the segment. Allow for that depth change in addition
    // to the stroke radius, keeping the offset bounded for end-on edges.
    let bias = min(view.stroke.w + abs(slope), 0.001);
    let depth = base.z + along * slope - bias;
    return Edge(vec4f(xy,depth,1.),vec3f(select(0.,len,at_end)+along,across,len));
}
fn output_color(rgb: vec3f) -> vec4f {
    if (view.eye.w == 0.) { return vec4f(rgb,1.); }
    let c = clamp(rgb,vec3f(0.),vec3f(1.));
    return vec4f(select(12.92*c,1.055*pow(c,vec3f(1./2.4))-0.055,c>vec3f(0.0031308)),1.);
}
const ink = vec3f(0.02,0.04,0.06);
fn stroke_distance(local: vec3f) -> f32 {
    let beyond = local.x - clamp(local.x,0.,local.z);
    return length(vec2f(beyond,local.y));
}
@fragment fn opaque_stroke(v: Edge) -> @location(0) vec4f {
    // Exclude the AA fringe. Break exact ties on one side so a stroke
    // between pixel centers stays one pixel wide instead of two.
    let d = stroke_distance(v.local);
    if (d > view.stroke.z || (d == view.stroke.z && v.local.y > 0.)) { discard; }
    return output_color(ink);
}
@fragment fn stroke(v: Edge) -> @location(0) vec4f {
    // Integrate a one-pixel filter across the stroke, including hairlines.
    let radius = view.stroke.z;
    let coverage = clamp(radius + 0.5 - stroke_distance(v.local),0.,min(1.,2.*radius));
    return vec4f(output_color(ink).rgb,coverage);
}
fn shade(v: Vertex, visibility: f32) -> vec4f {
    if (view.flags.w != 0u && v.world.z > view.plane.y) { discard; }
    if (v.lit == 0u) { return output_color(v.rgb); }
    let n = normalize(v.normal);
    let eye = normalize(select(view.toward_eye.xyz,view.eye.xyz-v.world,view.toward_eye.w>0.));
    let light = normalize(view.key.xyz);
    let diffuse = visibility * max(dot(light,n),0.);
    let rim = pow(1. - clamp(dot(eye,n),0.,1.), 3.);
    let h = eye + light;
    let spec = pow(max(dot(n,h)/max(length(h),0.0001),0.), 32.) * diffuse;
    let k = dot(view.lights, vec4f(1.,diffuse,max(dot(normalize(view.fill.xyz),n),0.),rim));
    let rgb = v.rgb*k + vec3f(view.key.w*spec);
    let excess = max(rgb-vec3f(0.8),vec3f(0.));
    return output_color(min(rgb,vec3f(0.8))+excess/(1.+5.*excess));
}
@fragment fn fragment(v: Vertex) -> @location(0) vec4f {
    return shade(v,1.);
}
@group(0) @binding(1) var depth_map: texture_depth_2d;
@group(0) @binding(2) var comparison: sampler_comparison;
fn light_space(world: vec3f) -> vec3f {
    let d = normalize(view.key.xyz);
    let axis = select(vec3f(0.,0.,1.),vec3f(0.,1.,0.),abs(d.z)>0.98);
    let right = normalize(cross(axis,d));
    let up = cross(d,right);
    let p = (world-view.plane.xyz)/view.plane.w;
    return vec3f(dot(right,p),dot(up,p),0.5-0.5*dot(d,p));
}
@vertex fn caster(@location(0) position: vec3f, @location(3) translation: vec3f,
    @location(6) x: vec3f, @location(7) y: vec3f, @location(8) z: vec3f) -> @builtin(position) vec4f {
    return vec4f(light_space(mat3x3f(x,y,z)*position+translation),1.);
}
@fragment fn mapped(v: Vertex) -> @location(0) vec4f {
    let q = light_space(v.world);
    let uv = q.xy*vec2f(0.5,-0.5)+0.5;
    let visible = textureSampleCompare(depth_map,comparison,uv,q.z-0.00015);
    return shade(v,0.2+0.8*visible);
}
