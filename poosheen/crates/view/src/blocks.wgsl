// After tops.wgsl and before rays.wgsl: the highest land in blocks of so many squares, so that most of what lies on the way
// to the sun is asked for in a few looks.

struct Rays {
    // As in rays.wgsl.
    way: vec4<f32>,
    high: vec4<f32>,
    turn: vec4<i32>,
    there: vec4<i32>,
};
@group(0) @binding(0) var<uniform> r: Rays;
@group(0) @binding(1) var tops: texture_2d<u32>;

// Squares along a block, as in rays.wgsl and render.rs.
const BLOCK = 4;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// Where tops.wgsl keeps a square of the picture.
fn slot(q: vec2<i32>) -> vec2<i32> {
    let at = q + r.turn.xy;
    return select(at, at - r.turn.zw, at >= r.turn.zw);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<u32> {
    let corner = vec2<i32>(floor(pos.xy)) * BLOCK;
    let size = min(r.there.xy - corner, vec2<i32>(BLOCK));
    var high = 0u;
    for (var y = 0; y < size.y; y++) {
        for (var x = 0; x < size.x; x++) {
            high = max(high, textureLoad(tops, slot(corner + vec2<i32>(x, y)), 0).w);
        }
    }
    return vec4<u32>(high, 0u, 0u, 0u);
}
