// After spots.wgsl and before the light: what there is in each square of the picture and as far around it as any of its
// pixels looks. Where that is no shadow at all, or nothing but shadow, `light.wgsl` has nothing to blur, and where nothing
// is higher no corner to darken. It never says less than there is: without it all would look the same.

struct Near {
    // As in spots.wgsl.
    mask: vec4<i32>,
    around: vec4<i32>,
    more: vec4<f32>,
    soft: vec4<f32>,
    // For each spot around a square, line by line, which of the 32 that `contact` in light.wgsl asks may lie in it, by bits.
    corners: array<vec4<u32>, 64>,
};
@group(0) @binding(0) var<uniform> n: Near;
@group(0) @binding(1) var spots: texture_2d<u32>;
@group(0) @binding(2) var tops: texture_2d<u32>;

// How many spots of spots.wgsl are along a square of tops.wgsl.
const SPOTS = 2;
const SPOT = 4;
// As many spots around a square as `corners` holds.
const HELD = 7;
// So many spots around, or twenty pixels, light.wgsl may take what it blurs from.
const FAR = 5;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// How far around a pixel light.wgsl looks for shadows that are blurred so wide: `reach_of` there.
fn reach_of(wide: f32) -> f32 {
    let grain = f32(n.mask.z);
    return max(1.4 * max(wide, select(0.0, 0.8 * grain, grain > 1.0)) + 1.5, 1.5 * grain);
}

// First the colors of the mask with any shadow nearby, and from bit 16 on those with less than a whole one. Third of the sun:
// 1 for any shadow, 2 for less than a whole one, 4 for that of land and 8 for that of things, 16 where all is level ground;
// 32 where there is nothing but open ground, 64 for something built, 128 for what breaks off, 256 for things or nothing,
// 512 for rock that faces more ways than one, 1024 where all is level but for things; from bit 16 on how wide its shadows
// are blurred at most, in quarters of a pixel. Second the highest pixel, and last which of the pixels that `contact` asks
// may be higher than the one it is for.
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<u32> {
    let at = vec2<i32>(floor(pos.xy)) - vec2<i32>(0, i32(n.more.z));
    let most = vec2<i32>(textureDimensions(spots));
    let wide = max(FAR, max(n.around.x, n.around.y));
    var some = 0u;
    var less = 0u;
    var high = 0u;
    // Cobbles and the like are part of the ground: see `much` in `contact`.
    let ground = f32(textureLoad(tops, at, 0).y) + 3.0 * f32(n.around.w) / 32.0;
    var asks = 0u;
    // How wide the shadows of the sun are that get here, and how far off the nearest of each sort is.
    var soft = -1.0;
    var lit = 1000.0;
    var land = 1000.0;
    var things = 1000.0;
    for (var y = -wide; y < SPOTS + wide; y++) {
        for (var x = -wide; x < SPOTS + wide; x++) {
            let q = at * SPOTS + vec2<i32>(x, y);
            if any(q < vec2<i32>(0)) || any(q >= most) {
                continue;
            }
            let s = textureLoad(spots, q, 0);
            // How far from the square that is.
            let off = max(max(-x, x - SPOTS + 1), max(-y, y - SPOTS + 1));
            if off <= n.around.x {
                some |= s.x;
                less |= s.y;
            }
            if off <= FAR {
                // In pixels, from the nearest one of the square to the nearest one of the spot.
                let far = f32(max(off * SPOT - SPOT + 1, 0));
                if (s.z & 1u) != 0u {
                    let gets = f32(s.z >> 8u) / 4.0;
                    if far <= max(min(reach_of(gets), n.more.w), 1.5 * f32(n.mask.z)) {
                        soft = max(soft, gets);
                    }
                }
                lit = select(lit, min(lit, far), (s.z & 2u) != 0u);
                land = select(land, min(land, far), (s.z & 4u) != 0u);
                things = select(things, min(things, far), n.more.y > 0.0 && (s.x & 1u) != 0u);
            }
            if off <= n.around.y {
                high = max(high, s.w);
                if f32(s.w) > ground {
                    let i = (clamp(y, -HELD, SPOTS + HELD - 1) + HELD) * (SPOTS + 2 * HELD) + clamp(x, -HELD, SPOTS + HELD - 1) + HELD;
                    asks |= n.corners[i / 4][i % 4];
                }
            }
        }
    }
    var sun = 0u;
    if soft >= 0.0 {
        let reach = reach_of(soft);
        sun = 1u | select(0u, 2u, lit <= reach) | select(0u, 4u, land <= reach) | select(0u, 8u, things <= reach);
        sun |= u32(soft * 4.0) << 16u;
    }
    var top = 0u;
    var land_top = 0u;
    var low = 65535u;
    var sorts = 0u;
    var close = 0u;
    let squares = vec2<i32>(textureDimensions(tops));
    for (var y = -n.around.z; y <= n.around.z; y++) {
        for (var x = -n.around.z; x <= n.around.z; x++) {
            let q = at + vec2<i32>(x, y);
            if any(q < vec2<i32>(0)) || any(q >= squares) {
                continue;
            }
            let t = textureLoad(tops, q, 0);
            top = max(top, t.x);
            land_top = max(land_top, t.w);
            low = min(low, t.y);
            sorts |= t.z;
            if max(abs(x), abs(y)) <= 1 {
                close |= t.z;
            }
        }
    }
    // See `together` in light.wgsl.
    if (sorts & 16u) == 0u && top >= low && top - low <= 4u {
        sun |= 16u;
    }
    sun |= select(0u, 1024u, land_top <= low + 4u);
    let faces = sorts >> 8u;
    sun |= select(0u, 32u, (close & 32u) == 0u) | (close & 64u) | select(0u, 128u, (close & 8u) != 0u);
    sun |= select(0u, 256u, (sorts & 16u) != 0u) | select(0u, 512u, (faces & (faces - min(faces, 1u))) != 0u);
    return vec4<u32>(some | (less << 16u), high, sun, asks);
}
