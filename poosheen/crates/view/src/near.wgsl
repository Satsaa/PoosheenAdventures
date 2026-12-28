// After spots.wgsl and before the light: what there is in each square of the picture and as far around it as any of its
// pixels looks. Where that is no shadow at all, or nothing but shadow, `light.wgsl` has nothing to blur, and where nothing
// is higher no corner to darken. It never says less than there is: without it all would look the same.

struct Near {
    // As in spots.wgsl.
    mask: vec4<i32>,
    around: vec4<i32>,
    more: vec4<f32>,
    soft: vec4<f32>,
    // As in rays.wgsl.
    turn: vec4<i32>,
    // For each spot around another, line by line, which of the 32 that `contact` in light.wgsl asks may lie in it, by bits.
    corners: array<vec4<u32>, 64>,
};
@group(0) @binding(0) var<uniform> n: Near;
@group(0) @binding(1) var spots: texture_2d<u32>;
// The second picture of rays.wgsl with what gather.wgsl added, and the second and third of tops.wgsl.
@group(0) @binding(2) var told: texture_2d<u32>;
@group(0) @binding(3) var highs: texture_2d<u32>;
@group(0) @binding(4) var lows: texture_2d<u32>;

// How many spots of spots.wgsl are along a square of tops.wgsl.
const SPOTS = 2;
const SPOT = 4;
// As many spots around one as `corners` holds.
const HELD = 7;
// So many spots around, or twenty pixels, light.wgsl may take what it blurs from.
const FAR = 5;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// Where tops.wgsl keeps a square of the picture.
fn slot(q: vec2<i32>) -> vec2<i32> {
    let at = q + n.turn.xy;
    return select(at, at - n.turn.zw, at >= n.turn.zw);
}

// How far around a pixel light.wgsl looks for shadows that are blurred so wide: `reach_of` there.
fn reach_of(wide: f32) -> f32 {
    let grain = f32(n.mask.z);
    return max(1.4 * max(wide, select(0.0, 0.8 * grain, grain > 1.0)) + 1.5, 1.5 * grain);
}

// How many spots one is from the square, and how far that is at least, in pixels, from the nearest one of the square to the
// nearest one of the spot.
fn off_of(x: i32, y: i32) -> i32 {
    return max(max(-x, x - SPOTS + 1), max(-y, y - SPOTS + 1));
}

fn far_of(off: i32) -> f32 {
    return f32(max(off * SPOT - SPOT + 1, 0));
}

// The same for each spot of the square on its own, to the nearest of some others.
fn fars_of(first: vec2<i32>, last: vec2<i32>) -> vec4<f32> {
    let x = max(first.x - OWN_X, OWN_X - last.x);
    let y = max(first.y - OWN_Y, OWN_Y - last.y);
    return vec4<f32>(max(max(x, y) * SPOT - SPOT + 1, vec4<i32>(0)));
}

// The spots of a square, line by line.
const OWN_X = vec4<i32>(0, 1, 0, 1);
const OWN_Y = vec4<i32>(0, 0, 1, 1);

// Which pixels that may be asked for one in each spot of the square may lie in another spot.
fn asks_from(o: vec2<i32>) -> vec4<u32> {
    let x = clamp(o.x - OWN_X, vec4<i32>(-HELD), vec4<i32>(HELD)) + HELD;
    let y = clamp(o.y - OWN_Y, vec4<i32>(-HELD), vec4<i32>(HELD)) + HELD;
    let i = y * (2 * HELD + 1) + x;
    return vec4<u32>(n.corners[i.x / 4][i.x % 4], n.corners[i.y / 4][i.y % 4], n.corners[i.z / 4][i.z % 4], n.corners[i.w / 4][i.w % 4]);
}

struct Known {
    @location(0) all: vec4<u32>,
    // For each spot of the square which of the pixels that `contact` asks may be higher than the one it is for.
    @location(1) corners: vec4<u32>,
};

// A bit for each of the four that is so.
fn bits_of(v: vec4<bool>) -> u32 {
    let b = select(vec4<u32>(0u), vec4<u32>(1u, 2u, 4u, 8u), v);
    return b.x | b.y | b.z | b.w;
}

// First the colors of the mask with any shadow nearby. Third of the sun:
// 1 for any shadow, 2 where that of land is not a whole one, 4 for that of land and 8 for that of things, 16 where all is level ground;
// 32 where there is nothing but open ground, 64 for something built, 128 for what breaks off, 256 for things or nothing,
// 512 for rock that faces more ways than one, 1024 where all is level but for things, 2048 for some liquid; from bit 16 on how wide those of land
// are blurred at most, in quarters of a pixel. Second, by bits, in which of its four spots a pixel may be in or beside the
// shadow of a thing in the sun, from bit 4 on near one of land, and from bit 8 on near where that of land is not whole.
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> Known {
    let at = vec2<i32>(floor(pos.xy)) - vec2<i32>(0, i32(n.more.z));
    let most = vec2<i32>(textureDimensions(spots));
    let squares = vec2<i32>(textureDimensions(told)) / vec2<i32>(1, 2);
    var some = 0u;
    // Cobbles and the like are part of the ground: see `much` in `contact`.
    let grounds = vec4<f32>(textureLoad(lows, slot(at), 0)) + 3.0 * f32(n.around.w) / 32.0;
    let ground = min(min(grounds.x, grounds.y), min(grounds.z, grounds.w));
    var asks = vec4<u32>(0u);
    // How wide the shadows of the sun are that get here, and how far off the nearest of each sort is.
    var soft = -1.0;
    var lit = 1000.0;
    var things = 1000.0;
    // The same for each spot of the square.
    var fars = vec4<f32>(1000.0);
    var fars_lit = vec4<f32>(1000.0);
    var fars_things = vec4<f32>(1000.0);
    var top = 0u;
    var land_top = 0u;
    var low = 65535u;
    var sorts = 0u;
    var close = 0u;
    // All else is asked by squares, and by their spots only where something may be in one of them.
    let wide = max(n.around.z, (max(FAR, max(n.around.x, n.around.y)) + 1) / 2);
    // So far off things in the sun are of no matter: see `spots_of` below.
    let beside = select(0.0, 1.5 * f32(n.mask.z), n.mask.z > 1);
    for (var y = -wide; y <= wide; y++) {
        for (var x = -wide; x <= wide; x++) {
            let q = at + vec2<i32>(x, y);
            if any(q < vec2<i32>(0)) || any(q >= squares) {
                continue;
            }
            let t = textureLoad(told, q, 0);
            let away = max(abs(x), abs(y));
            if away <= n.around.z {
                top = max(top, t.x & 0xffffu);
                low = min(low, t.x >> 16u);
                land_top = max(land_top, t.y >> 16u);
                sorts |= t.y & 0xffffu;
                close |= select(0u, t.y & 0xffffu, away <= 1);
            }
            // How many spots off the nearest in that square is, and the farthest.
            let nearest = max(2 * away - 1, 0);
            // Of things only the spots right about it count.
            let colors = t.w & 0xffffu;
            if nearest <= n.around.x && colors != 0u {
                let thrown = n.more.y > 0.0 && (colors & 1u) != 0u && far_of(nearest) <= beside;
                if 2 * away <= n.around.x && !thrown {
                    some |= colors;
                } else if thrown || (colors & ~some) != 0u {
                    for (var i = 0; i < 4; i++) {
                        let o = vec2<i32>(x, y) * SPOTS + vec2<i32>(i & 1, i >> 1u);
                        if off_of(o.x, o.y) > n.around.x || any(at * SPOTS + o >= most) {
                            continue;
                        }
                        let s = textureLoad(spots, at * SPOTS + o, 0).x;
                        some |= s;
                        if thrown && (s & 1u) != 0u {
                            things = min(things, far_of(off_of(o.x, o.y)));
                            fars_things = min(fars_things, fars_of(o, o));
                        }
                    }
                }
            }
            // Where there is none in any of its spots it is as if land had not been looked for.
            let shaded = nearest <= FAR && (t.z & 0xffffu) != 0u && ((t.w >> 16u) & 3u) != 2u;
            if nearest <= FAR && !shaded {
                // No land throws a shadow there.
                lit = min(lit, far_of(nearest));
                fars_lit = min(fars_lit, fars_of(vec2<i32>(x, y) * SPOTS, vec2<i32>(x, y) * SPOTS + SPOTS - 1));
            }
            let higher = nearest <= n.around.y && f32(t.z >> 16u) > ground;
            if !shaded && !higher {
                continue;
            }
            var tall = vec4<u32>(0u);
            if higher {
                tall = textureLoad(highs, slot(q), 0);
            }
            for (var i = 0; i < 4; i++) {
                let o = vec2<i32>(x, y) * SPOTS + vec2<i32>(i & 1, i >> 1u);
                let off = off_of(o.x, o.y);
                if shaded && off <= FAR && all(at * SPOTS + o < most) {
                    let s = textureLoad(spots, at * SPOTS + o, 0).z;
                    let far = far_of(off);
                    let each = fars_of(o, o);
                    fars = select(fars, min(fars, each), (s & 1u) != 0u);
                    fars_lit = select(fars_lit, min(fars_lit, each), (s & 2u) != 0u);
                    if (s & 1u) != 0u {
                        let gets = f32(s >> 8u) / 4.0;
                        if far <= max(min(reach_of(gets), n.more.w), 1.5 * f32(n.mask.z)) {
                            soft = max(soft, gets);
                        }
                    }
                    lit = select(lit, min(lit, far), (s & 2u) != 0u);
                }
                if off <= n.around.y && f32(tall[i]) > ground {
                    asks |= select(vec4<u32>(0u), asks_from(o), vec4<f32>(f32(tall[i])) > grounds);
                }
            }
        }
    }
    var sun = 0u;
    // As far as `fallen_shade` in light.wgsl looks for either, and what rounding adds. Between the spots of coarse shadows it
    // asks the four about it.
    let looks = max(select(0.0, min(reach_of(soft), n.more.w), soft >= 0.0), 1.5 * f32(n.mask.z)) + 1.0;
    let spots_of = bits_of(fars_things <= vec4<f32>(beside)) | (bits_of(fars <= vec4<f32>(looks)) << 4u) | (bits_of(fars_lit <= vec4<f32>(looks)) << 8u);
    if soft >= 0.0 {
        let reach = reach_of(soft);
        sun = 1u | 4u | select(0u, 2u, lit <= reach);
        sun |= u32(soft * 4.0) << 16u;
    }
    // Of things it asks only the pixel itself, or the spots about it.
    if things <= beside {
        sun |= 1u | 8u;
    }
    // See `together` in light.wgsl.
    if (sorts & 16u) == 0u && top >= low && top - low <= 4u {
        sun |= 16u;
    }
    sun |= select(0u, 1024u, land_top <= low + 4u);
    sun |= select(0u, 2048u, (close & 2u) != 0u);
    let faces = sorts >> 8u;
    sun |= select(0u, 32u, (close & 32u) == 0u) | (close & 64u) | select(0u, 128u, (close & 8u) != 0u);
    sun |= select(0u, 256u, (sorts & 16u) != 0u) | select(0u, 512u, (faces & (faces - min(faces, 1u))) != 0u);
    return Known(vec4<u32>(some, spots_of, sun, 0u), asks);
}
