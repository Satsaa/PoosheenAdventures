// After tops.wgsl and before the light: for each square of the picture, how far off on the way to the sun land may be in
// the way of any of its pixels, so that `land.wgsl` looks only there, and in most squares nowhere. It never says less
// than there is: without it all would look the same.

struct Rays {
    // To the sun, one pixel long on the picture's larger axis, and how many of those a shadow of land reaches, or 0.
    way: vec4<f32>,
    // Height of the highest pixel of the land, and what land.wgsl knows.
    high: vec4<f32>,
    // Where the square at the corner of the picture is in what tops.wgsl knows, which holds the world modulo its size, and
    // that size. Then how many squares are drawn.
    turn: vec4<i32>,
    there: vec4<i32>,
};
@group(0) @binding(0) var<uniform> r: Rays;
@group(0) @binding(1) var tops: texture_2d<u32>;
@group(0) @binding(2) var highs: texture_2d<u32>;
@group(0) @binding(3) var blocks: texture_2d<u32>;

// As in light.wgsl.
const SQUARE = 8;
// So many steps of a ray are looked at together.
const STRIDE = 8;
// Squares along a block of blocks.wgsl, and strides that are first asked for by those.
const BLOCK = 4;
const LEAP = 4;
// Rays begin in the middle of pixels, and a little is left for rounding.
const NEAR = 0.4;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// Where tops.wgsl keeps a square of the picture.
fn slot(q: vec2<i32>) -> vec2<i32> {
    let at = q + r.turn.xy;
    return select(at, at - r.turn.zw, at >= r.turn.zw);
}

struct Span {
    start: vec2<i32>,
    stop: vec2<i32>,
};

// The boxes of so many pixels, of those there are, that rays of a square go through between two steps.
fn between(corner: vec2<f32>, d: vec2<f32>, first: i32, last: i32, wide: i32, there: vec2<u32>) -> Span {
    let a = d * f32(first);
    let b = d * f32(last);
    let start = vec2<i32>(floor((corner + NEAR + min(a, b)) / f32(wide)));
    let stop = vec2<i32>(floor((corner + f32(SQUARE) - NEAR + max(a, b)) / f32(wide)));
    return Span(max(start, vec2<i32>(0)), min(stop, vec2<i32>(there) - 1));
}

struct Known {
    // The first step at which something may be in the way plus 256 times the last, nothing, and the sorts and the highest
    // land of tops.wgsl.
    @location(0) way: vec4<u32>,
    // All that near.wgsl asks of a square: the highest pixel and from bit 16 on the lowest, the sorts and the highest land,
    // the steps as above and the highest pixel but for flames.
    @location(1) told: vec4<u32>,
};

fn known(own: vec4<u32>, way: u32, highs: vec4<u32>) -> Known {
    let high = max(max(highs.x, highs.y), max(highs.z, highs.w));
    return Known(vec4<u32>(way, 0u, own.zw), vec4<u32>(own.x | (own.y << 16u), own.z | (own.w << 16u), way | (high << 16u), 0u));
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> Known {
    let at = vec2<i32>(floor(pos.xy));
    let own = textureLoad(tops, slot(at), 0);
    if own.x < own.y {
        return known(own, 0u, vec4<u32>(0u));
    }
    let up = textureLoad(highs, slot(at), 0);
    let low = f32(own.y) - 8192.0;
    let d = vec2<f32>(r.way.x, r.way.y - r.way.z);
    let corner = vec2<f32>(at * SQUARE);
    let steps = min(i32(r.way.w), i32((r.high.x - low) / max(r.way.z, 0.01)) + 1);
    var first = 0;
    var last = 0;
    for (var j = 2; j <= steps; j += STRIDE * LEAP) {
        let far = min(j + STRIDE * LEAP - 1, steps);
        let about = between(corner, d, j, far, SQUARE * BLOCK, textureDimensions(blocks));
        var most = 0u;
        for (var y = about.start.y; y <= about.stop.y; y++) {
            for (var x = about.start.x; x <= about.stop.x; x++) {
                most = max(most, textureLoad(blocks, vec2<i32>(x, y), 0).x);
            }
        }
        // As below, for all of these strides.
        if f32(most) - 8192.0 - (low + min(r.way.z * f32(j), r.way.z * f32(far))) <= 0.99 {
            continue;
        }
        for (var i = j; i <= far; i += STRIDE) {
            let end = min(i + STRIDE - 1, far);
            let own_way = between(corner, d, i, end, SQUARE, vec2<u32>(r.there.xy));
            // The lowest that a ray of this square is there.
            let z = low + min(r.way.z * f32(i), r.way.z * f32(end));
            var high = 0u;
            for (var y = own_way.start.y; y <= own_way.stop.y; y++) {
                for (var x = own_way.start.x; x <= own_way.stop.x; x++) {
                    high = max(high, textureLoad(tops, slot(vec2<i32>(x, y)), 0).w);
                }
            }
            if f32(high) - 8192.0 - z > 0.99 {
                first = select(first, i, first == 0);
                last = end;
            }
        }
    }
    return known(own, u32(first) + u32(last) * 256u, up);
}
