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
@vertex fn line(@location(0) position: vec3f, @location(3) translation: vec3f,
    @location(6) x: vec3f, @location(7) y: vec3f, @location(8) z: vec3f) -> Vertex {
    let world = mat3x3f(x, y, z) * position + translation;
    // Keep polygon visibility unbiased. Pull only the cosmetic edge forward.
    var clip = view.transform * vec4f(world, 1.);
    clip.z -= 0.000002 * clip.w;
    return Vertex(clip, vec3f(0.02, 0.04, 0.06),world,vec3f(0.),0u);
}
fn output_color(rgb: vec3f) -> vec4f {
    if (view.eye.w == 0.) { return vec4f(rgb,1.); }
    let c = clamp(rgb,vec3f(0.),vec3f(1.));
    return vec4f(select(12.92*c,1.055*pow(c,vec3f(1./2.4))-0.055,c>vec3f(0.0031308)),1.);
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
