// The solid savers' one shader: instanced meshes lit in linear light, sunk into the fog with
// distance. See `painter.rs` for the buffers and `mod.rs` for what a scene gives.

struct Globals {
    view_proj: mat4x4<f32>,
    // xyz: where the eye is; w: how thick the fog is, per unit of distance.
    eye: vec4<f32>,
    // rgb: the fog, as light; w: 1 where light has to be made into colour here.
    fog: vec4<f32>,
    key_toward: vec4<f32>,
    key_colour: vec4<f32>,
    fill_toward: vec4<f32>,
    fill_colour: vec4<f32>,
    ambient: vec4<f32>,
}
@group(0) @binding(0) var<uniform> g: Globals;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // rgb: the colour as light; a: how much of it shows against the fog.
    @location(2) colour: vec4<f32>,
    // x: shine, y: gloss, z: glow.
    @location(3) material: vec4<f32>,
}

@vertex
fn vs(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) m0: vec4<f32>,
    @location(3) m1: vec4<f32>,
    @location(4) m2: vec4<f32>,
    @location(5) m3: vec4<f32>,
    @location(6) colour: vec4<f32>,
    @location(7) material: vec4<f32>,
) -> Out {
    let model = mat4x4<f32>(m0, m1, m2, m3);
    let world = model * vec4<f32>(position, 1.0);
    var out: Out;
    out.clip = g.view_proj * world;
    out.world = world.xyz;
    // Right while a mesh is scaled the same way across its normals, which the scenes keep to.
    out.normal = (model * vec4<f32>(normal, 0.0)).xyz;
    out.colour = colour;
    out.material = material;
    return out;
}

fn lit(n: vec3<f32>, v: vec3<f32>, toward: vec3<f32>, light: vec3<f32>, base: vec3<f32>, m: vec4<f32>) -> vec3<f32> {
    let diffuse = max(dot(n, toward), 0.0);
    let h = normalize(toward + v);
    let highlight = pow(max(dot(n, h), 0.0), m.x) * m.y * step(0.0, diffuse);
    return light * (base * diffuse + vec3<f32>(highlight));
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let low = c * 12.92;
    let high = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    let to_eye = g.eye.xyz - in.world;
    let distance = length(to_eye);
    let v = to_eye / max(distance, 1e-4);
    var n = normalize(in.normal);
    // The inside of an open tube is lit as its outside.
    if (dot(n, v) < 0.0) {
        n = -n;
    }
    let base = in.colour.rgb;
    var c = g.ambient.rgb * base + base * in.material.z;
    c += lit(n, v, g.key_toward.xyz, g.key_colour.rgb, base, in.material);
    c += lit(n, v, g.fill_toward.xyz, g.fill_colour.rgb, base, in.material);
    // A thin bright edge where the surface turns away: it reads as gloss against the dark.
    c += base * pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.35;
    let shown = exp(-g.eye.w * distance) * in.colour.a;
    c = mix(g.fog.rgb, min(c, vec3<f32>(1.0)), shown);
    if (g.fog.w > 0.5) {
        c = encode(c);
    }
    return vec4<f32>(c, 1.0);
}