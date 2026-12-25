// After tops.wgsl and before the light: for each square of the picture, how far off on the way to the sun land may be in
// the way of any of its pixels, so that `land.wgsl` looks only there, and in most squares nowhere. It never says less
// than there is: without it all would look the same.

struct Rays {
    // To the sun, one pixel long on the picture's larger axis, and how many of those a shadow of land reaches, or 0.
    way: vec4<f32>,
    // Height of the highest pixel of the land, and what land.wgsl knows.
    high: vec4<f32>,
};
@group(0) @binding(0) var<uniform> r: Rays;
@group(0) @binding(1) var tops: texture_2d<u32>;

// As in light.wgsl.
const SQUARE = 8;
// So many steps of a ray are looked at together.
const STRIDE = 8;
// Rays begin in the middle of pixels, and a little is left for rounding.
const NEAR = 0.4;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn holds(at: vec2<i32>) -> bool {
    return all(at >= vec2<i32>(0)) && all(at < vec2<i32>(textureDimensions(tops)));
}

// The first step at which something may be in the way plus 256 times the last, the highest pixel in this square and two
// around it, and the sorts and the highest land of tops.wgsl.
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<u32> {
    let at = vec2<i32>(floor(pos.xy));
    let own = textureLoad(tops, at, 0);
    if own.x < own.y {
        return vec4<u32>(0u, 0u, own.zw);
    }
    var around = 0u;
    for (var i = 0; i < 25; i++) {
        // As far around as `contact` in light.wgsl asks.
        let q = at + vec2<i32>(i % 5 - 2, i / 5 - 2);
        if holds(q) {
            around = max(around, textureLoad(tops, q, 0).x);
        }
    }
    let low = f32(own.y) - 8192.0;
    let d = vec2<f32>(r.way.x, r.way.y - r.way.z);
    let corner = vec2<f32>(at * SQUARE);
    let steps = min(i32(r.way.w), i32((r.high.x - low) / max(r.way.z, 0.01)) + 1);
    var first = 0;
    var last = 0;
    for (var i = 2; i <= steps; i += STRIDE) {
        let end = min(i + STRIDE - 1, steps);
        let a = d * f32(i);
        let b = d * f32(end);
        let start = vec2<i32>(floor((corner + NEAR + min(a, b)) / f32(SQUARE)));
        let stop = vec2<i32>(floor((corner + f32(SQUARE) - NEAR + max(a, b)) / f32(SQUARE)));
        // The lowest that a ray of this square is there.
        let z = low + min(r.way.z * f32(i), r.way.z * f32(end));
        var high = 0u;
        for (var y = start.y; y <= stop.y; y++) {
            for (var x = start.x; x <= stop.x; x++) {
                if holds(vec2<i32>(x, y)) {
                    high = max(high, textureLoad(tops, vec2<i32>(x, y), 0).w);
                }
            }
        }
        if f32(high) - 8192.0 - z > 0.99 {
            first = select(first, i, first == 0);
            last = end;
        }
    }
    return vec4<u32>(u32(first) + u32(last) * 256u, around, own.zw);
}
