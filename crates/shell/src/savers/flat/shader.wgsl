// The flat savers' one shader: triangles in logical pixels with a colour at each vertex. On a
// stroke, the fragment covers what lies within half the width of the middle line, with half a
// pixel of ramp on each side. See `sketch.rs` for what a vertex holds.

struct Globals {
    // xy: from logical pixels to clip space; z: the pixels of the target in a logical pixel.
    units: vec4<f32>,
}
@group(0) @binding(0) var<uniform> g: Globals;

// Centroid: with multisampling, a pixel on an edge is shaded inside the triangle. At its centre,
// outside, the colours would be extrapolated past their ends.
struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) colour: vec4<f32>,
    // x: the distance from the middle line; y: the half width, below 0 on a fill.
    @location(1) @interpolate(perspective, centroid) edge: vec2<f32>,
}

@vertex
fn vs(
    @location(0) at: vec2<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) edge: vec2<f32>,
) -> Out {
    var out: Out;
    out.clip = vec4<f32>(at.x * g.units.x - 1.0, at.y * g.units.y + 1.0, 0.0, 1.0);
    out.colour = colour;
    out.edge = edge;
    return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    var a = in.colour.a;
    if (in.edge.y >= 0.0) {
        let half = in.edge.y * g.units.z;
        // A line thinner than a pixel is a pixel wide and fainter: as much ink as it would have.
        let shown = max(half, 0.5);
        let across = abs(in.edge.x) * g.units.z;
        a *= clamp(shown + 0.5 - across, 0.0, 1.0) * min(2.0 * half, 1.0);
    }
    // The target holds premultiplied sRGB, and blends there, as the vector renderer does.
    return vec4<f32>(in.colour.rgb * a, a);
}