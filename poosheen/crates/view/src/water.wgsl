// What makes water of a liquid: its depth, what mirrors in it, foam, and what stands in it. Goes with light.wgsl, whose
// names it uses.

@group(0) @binding(10) var shore: texture_2d<u32>;

struct Depth {
    // Steps down the ramp, and tiles from land.
    steps: f32,
    far: f32,
    // The ramp of another liquid close by, or -1, and how much of it shows.
    other: i32,
    share: f32,
};

// How deep it is at a pixel of the world. See shore.rs for the points.
fn depth_at(world: vec2<i32>, ramp: i32) -> Depth {
    var d = Depth(0.0, 9.0, -1, 0.0);
    if l.sea.x == 0.0 {
        return d;
    }
    let at = vec2<f32>(world) + 0.5;
    // Lines of equal depth wander a little, or they would run along the tiles.
    let off = vec2<f32>(billow(at / 15.0 + 3.0), billow(at / 15.0 + 60.0)) - 0.5;
    let q = (at + off * l.soil.w * 0.4) / l.sea.x;
    let b = vec2<i32>(floor(q));
    let f = fract(q);
    let most = vec2<i32>(textureDimensions(shore)) - 1;
    d.far = 0.0;
    for (var i = 0; i < 4; i++) {
        let o = vec2<i32>(i & 1, i >> 1u);
        let v = textureLoad(shore, clamp(b + o, vec2<i32>(0), most), 0);
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
        d.steps += w * f32(v.x) / 80.0;
        d.far += w * f32(v.y) / 40.0;
        if v.z != 0u {
            let there = f32(v.w) / 255.0;
            if i32(v.z) - 1 == ramp {
                // A point on the other side of where they meet, to which this one is the other.
                d.share += w * (1.0 - there);
            } else {
                d.other = i32(v.z) - 1;
                d.share += w * there;
            }
        }
    }
    return d;
}

// Shallow water by the shore is brighter than any that is said to be deep.
fn sunk_steps(d: Depth, what: i32) -> f32 {
    return d.steps - select(0.4, 0.8, is_water(what)) * (1.0 - smoothstep(0.0, 1.3, d.far));
}

// Between two steps of a ramp, in a few parts of one: too fine to be seen as edges, and still flat patches.
const PARTS = 6.0;
fn between(step: f32, ramp: i32) -> vec3<f32> {
    let s = floor(clamp(step, 0.0, 6.0) * PARTS + 0.5) / PARTS;
    let low = floor(s);
    return mix(in_ramp(low, ramp), in_ramp(low + 1.0, ramp), s - low);
}

fn in_sea(step: f32, ramp: i32, d: Depth) -> vec3<f32> {
    let own = between(step, ramp);
    if d.other < 0 {
        return own;
    }
    return mix(own, between(step, d.other), floor(d.share * PARTS * 2.0 + 0.5) / (PARTS * 2.0));
}

// Piles and piers reach down between water and deck: the water lies this much lower than the banks for them.
fn drop_of_span() -> f32 {
    return floor(l.soil.w * 0.36);
}
// How many pixels of a thing are under water.
const DRAUGHT = 4.0;

// How far a pixel of something that stands in water is above the water's line around it.
fn above_line(k: i32, up: i32) -> f32 {
    if (k & 63) == SPAN {
        return f32(up) + drop_of_span();
    }
    return f32(up) - DRAUGHT;
}

fn stands(k: i32) -> bool {
    return k != 0 && (sort_of(k) == 0 || sort_of(k) == SPAN);
}

struct Image {
    // What is seen in the water, in pixels of the picture, and how high above the water it is, or 0 for the sky.
    at: vec2<i32>,
    up: i32,
    // Whether it is seen from below, where no light falls.
    under: bool,
};

// Follows the line of sight from level water, where it is thrown back, north and up: a pixel up for each to the north,
// which is two rows of the picture. Every pixel says how high it is, so what the line meets is known exactly. A pixel
// it passes behind is no obstacle; what lies behind may still be seen. What is not as high as `least` is only rough
// ground.
fn image(p: vec2<i32>, z: i32, sway: i32, least: i32) -> Image {
    let most = select(0, min(i32(l.soil.w * l.k.reflection_height), l.on.w - z + i32(drop_of_span())), l.k.reflection_strength > 0.0);
    var foot = -1;
    var row = -1;
    for (var up = 1; up <= most; up++) {
        let q = p + vec2<i32>(sway, -2 * up);
        if !inside(q) {
            break;
        }
        // Where there is only water, or nothing that rises out of it, on to the next square.
        if q.y / SQUARE != row {
            row = q.y / SQUARE;
            let around = square(q);
            if (around.z & LAND) == 0u || (i32(around.y) - 8192 >= z && i32(around.x) - 8192 < z + least) {
                up += (q.y % SQUARE) / 2;
                continue;
            }
        }
        var high = height(q) - z;
        // Level with the water or far below there is nothing to see.
        if (high >= 0 && high < least) || high < -i32(l.soil.w) {
            continue;
        }
        let k = kind(q);
        let s = sort_of(k);
        if k == 0 || is_water(s) || s == EDGE || s == MELT {
            continue;
        }
        if s == SPAN {
            // What is thin is met in every row or in none, so there is no room for being nearly right.
            high += i32(drop_of_span());
            if high == up {
                return Image(q, up, false);
            }
            // From below one comes to the dark side of a deck, never to its top.
            let deep = i32(textureLoad(behind_it, q, 0).x * 255.0 + 0.5);
            if high > up && deep > 0 && high - deep < up {
                return Image(q, up, true);
            }
            continue;
        }
        if s >= 1 && s <= 8 {
            // Cliffs lean back as much as the line does and would never be met. They count as upright.
            if foot < 0 {
                foot = 2 * up - 2 * min(high, 3);
            }
            high = 2 * up - foot;
        }
        if high < up - 1 || high > up + 3 {
            continue;
        }
        // Two rows were taken at once. If the row between them is met as well, it is the first.
        let r = q + vec2<i32>(0, 1);
        if kind(r) == k && abs(height(r) - height(q)) <= 2 {
            return Image(r, up, false);
        }
        return Image(q, up, false);
    }
    return Image(p, 0, false);
}

// How much of a lamp shows in level water at `z`: its image, drawn out toward the viewer and broken by ripples.
fn flame_in_water(world: vec2<f32>, z: i32, spot: vec4<f32>) -> f32 {
    let up = spot.z - f32(z);
    // What floats on the water itself has no image apart from it.
    if up <= l.soil.w * 0.4 || up > l.soil.w * 3.0 {
        return 0.0;
    }
    let row = spot.y - f32(z) + up;
    let long = l.soil.w * select(0.35, 0.8, world.y > row);
    let y = abs(world.y - row) / long;
    let wide = l.soil.w * 0.17 * (1.0 + y);
    let ripple = billow(vec2<f32>(world.x / 7.0, world.y / 1.6 - l.air.w * 2.2));
    let x = abs(world.x + 0.5 - spot.x + (ripple - 0.5) * 7.0) / wide;
    return max(1.0 - x, 0.0) * max(1.0 - y, 0.0) * smoothstep(0.25, 0.5, ripple) * 1.6;
}

// Rings where drops fall: how bright, by a pixel of the world and the time.
fn drops(world: vec2<i32>, hard: f32) -> f32 {
    let cell = vec2<i32>(18, 12);
    var most = 0.0;
    for (var i = 0; i < 2; i++) {
        let at = world + i * vec2<i32>(9, 6);
        let c = vec2<i32>(floor(vec2<f32>(at) / vec2<f32>(cell)));
        let own = speck(c + i * 57);
        let t = l.air.w * 1.3 + own * 7.0;
        let turn = i32(floor(t));
        if speck(c * 3 + vec2<i32>(turn, i)) > hard {
            continue;
        }
        let mid = vec2<f32>(c * cell) + vec2<f32>(5.0 + 8.0 * speck(c + turn), 4.0 + 4.0 * speck(c - turn));
        let d = (vec2<f32>(at) + 0.5 - mid) * vec2<f32>(1.0, 1.6);
        let r = fract(t) * 6.0;
        if abs(length(d) - r) < 0.6 {
            most = max(most, 1.0 - fract(t));
        }
    }
    return most;
}

// Whether something comes out of the water close by: 0 far, 1 at the bright line around it, 2 right at it.
fn coast(p: vec2<i32>, z: i32, wide: f32) -> i32 {
    // Mostly there is nothing far and wide.
    let most = l.size - 1;
    let a = max(p - vec2<i32>(3, 2), vec2<i32>(0));
    let b = min(p + vec2<i32>(3, 2), most);
    let sorts = square(a).z | square(b).z | square(vec2<i32>(a.x, b.y)).z | square(vec2<i32>(b.x, a.y)).z;
    if (sorts & STANDS) == 0u {
        return 0;
    }
    var best = 9.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -3; x <= 3; x++) {
            let q = p + vec2<i32>(x, y);
            if !inside(q) {
                continue;
            }
            let k = kind(q);
            if !stands(k) {
                continue;
            }
            let up = height(q) - z;
            let above = above_line(k, up);
            if abs(above) > 2.0 {
                continue;
            }
            // Where the water's line is on the ground, which is hidden behind whatever rises before it. Seen
            // slantwise, a ring is an oval.
            let far = length(vec2<f32>(f32(x), (f32(y) + above) * 1.3));
            if far >= best || far > wide + 1.0 {
                continue;
            }
            if (k & 63) != SPAN {
                // Whoever is on a deck or a bank has that below the feet, not water.
                let below = q + vec2<i32>(0, max(up, 0) + 2);
                if inside(below) && !is_water(surface(below)) && !stands(kind(below)) {
                    continue;
                }
                if inside(below) && (kind(below) & 63) == SPAN {
                    continue;
                }
            }
            best = far;
        }
    }
    return select(select(0, 1, best <= wide + 1.0), 2, best <= wide);
}

fn foam(ramp: i32, tint: vec3<f32>, still: f32) -> vec3<f32> {
    let white = mix(in_ramp(6.0, ramp), vec3<f32>(0.86, 0.95, 1.0), 0.5);
    return stained(white, tint, l.air.z * still, l.hue.x * still);
}

fn whiter(c: vec3<f32>, foam: vec3<f32>, much: f32) -> vec3<f32> {
    if much >= 1.0 {
        return foam;
    }
    return mix(c, foam, much);
}

fn swell(world: vec2<i32>) -> f32 {
    return 1.2 + 0.7 * sin(l.air.w * 1.7 + speck(world / 24) * 6.3);
}

// A pixel of water or of a puddle with all that is seen in and on it.
fn watered(
    before: vec3<f32>, p: vec2<i32>, z: i32, world: vec2<i32>, tint: vec3<f32>, still: f32, ramp: i32, own: f32,
    d: Depth, pool: bool, much_of_it: f32,
) -> vec3<f32> {
    var color = before;
    let at = vec2<f32>(world);
    var sway = 0;
    if !pool {
        // Whole rows of an image shift, more or less as the swell goes by. Where it is met is found after that, so it
        // stays one piece.
        sway = i32(round((billow(vec2<f32>(at.x / 24.0, at.y / 9.0 - l.air.w * 0.7)) - 0.5) * l.k.reflection_sway));
    }
    // Stones and tufts stand out of level ground, water lies between them.
    let tile = i32(l.soil.w);
    let level = select(z, z - ((z % tile) + tile) % tile, pool);
    let seen = image(p, level, sway, select(1, 5, pool));
    if seen.up > 0 {
        let there = textureLoad(paint, seen.at, 0);
        let k = i32(there.w * 255.0 + 0.5);
        let r = i32(there.x * 255.0 + 0.5) + i32(there.y * 255.0 + 0.5) * 256;
        var step = there.z * 6.0 - 1.0;
        if (k & 64) == 0 || seen.under {
            step = 0.0;
        }
        var glow = textureLoad(rest, seen.at, 0).w;
        if seen.under {
            glow = 0.0;
        }
        var image = in_ramp(max(step, 0.0), r);
        image = stained(image, tint, l.air.z * still, l.hue.x * still) * 0.9;
        image = mix(image, in_ramp(step + 2.0, r), min(glow * 1.5, 1.0));
        // Lost with the height, in a few steps with loose borders.
        let gone = f32(seen.up) / (l.soil.w * l.k.reflection_height);
        let much = floor((1.0 - gone) * 6.0 + billow(at / 3.0) - 0.2) / 6.0;
        color = mix(color, image, clamp(much, 0.0, 1.0) * l.k.reflection_strength * much_of_it);
    }
    if !pool {
        // Waves run up the shore where the water behind them is wide and deep.
        let open = smoothstep(0.02, 0.2, d.steps) * smoothstep(0.25, 0.5, d.far) * (1.0 - smoothstep(1.0, 1.9, d.far));
        if open > 0.0 && l.k.foam_strength > 0.0 {
            let t = d.far * 1.1 + l.air.w * (0.16 * l.k.foam_speed) + billow(at / 40.0) * 1.5;
            if fract(t) < 0.075 * l.k.foam_width && billow(at / 7.0 + floor(t) * 9.0) > 1.0 - open * (0.55 * l.k.foam_amount) {
                color = mix(color, foam(ramp, tint, still), 0.55 * l.k.foam_strength);
            }
        }
        // Sun or moon on the crests: short dashes that come and go, together in drifting patches.
        let much = billow(at / vec2<f32>(70.0, 34.0) + vec2<f32>(l.air.w * 0.12, 7.0)) - 0.5;
        if much > 0.0 && surface(p) == WATER && l.hue.w > 0.0 && l.sun.w > 0.02 {
            let c = vec2<i32>((world.x + world.y % 2) / 3, world.y);
            let beat = floor(l.air.w * 1.6 + speck(c) * 8.0);
            if speck(c * 5 + vec2<i32>(i32(beat) * 13, i32(beat) * 7)) < much * (0.06 * l.k.reflection_glitter) {
                let bright = l.sun.xyz / max(max(l.sun.x, max(l.sun.y, l.sun.z)), 0.01);
                color = mix(color, bright, 0.5 * min(l.sun.w * 1.5 + 0.15, 1.0));
            }
        }
        var c = 0;
        if l.k.foam_strength > 0.0 {
            // As far as one looks for what stands there.
            c = coast(p, z, min(swell(world) * l.k.foam_width, 2.6));
        }
        if c == 2 {
            color = stained(between(own + 1.0, ramp), tint, l.air.z * still, l.hue.x * still);
        } else if c == 1 && surface(p) == WATER && billow(at / 4.0 + 11.0) > 0.36 {
            color = whiter(color, foam(ramp, tint, still), l.k.foam_strength);
        }
    }
    if l.soil.z > 0.0 && much_of_it > 0.9 {
        let ring = drops(world, l.soil.z * 0.4);
        if ring > 0.15 {
            color = mix(color, vec3<f32>(0.78, 0.88, 1.0), 0.5 * ring);
        }
    }
    return color;
}

// A pixel of a thing, a house or a pile, which may stand in water: below its line it is seen through the water, less
// the deeper it is.
fn standing(
    before: vec3<f32>, p: vec2<i32>, z: i32, k: i32, world: vec2<i32>, tint: vec3<f32>, still: f32,
) -> vec3<f32> {
    if l.sea.x == 0.0 {
        return before;
    }
    let span = (k & 63) == SPAN;
    let tile = i32(l.soil.w);
    // Ground lies at whole tiles of height, so most pixels are known to be too high without a look around.
    let up = ((z % tile) + tile) % tile;
    if !span && up > i32(DRAUGHT) {
        return before;
    }
    var most = i32(DRAUGHT) + 4;
    if span {
        most = tile;
    }
    // No water below, none to stand in.
    var sorts = 0u;
    for (var i = 1; i < most + SQUARE; i += SQUARE) {
        sorts |= square(vec2<i32>(p.x, min(p.y + min(i, most), l.size.y - 1))).z;
    }
    if (sorts & LIQUID) == 0u {
        return before;
    }
    var q = p;
    var there = 0;
    for (var i = 1; i <= most; i++) {
        q = p + vec2<i32>(0, i);
        if !inside(q) {
            return before;
        }
        there = kind(q);
        if !stands(there) || ((there & 63) == SPAN) != span {
            break;
        }
    }
    if (there & 32) != 0 || !is_water(there & 31) {
        return before;
    }
    let below = -above_line(k, z - height(q));
    if below < 0.0 {
        return before;
    }
    let a = textureLoad(paint, q, 0);
    let ramp = i32(a.x * 255.0 + 0.5) + i32(a.y * 255.0 + 0.5) * 256;
    if below < 1.0 && (there & 31) == WATER && billow(vec2<f32>(world) / 4.0 + 11.0) > 0.3 {
        return foam(ramp, tint, still);
    }
    let d = depth_at(world, ramp);
    let water = stained(in_sea(3.0 - sunk_steps(d, WATER), ramp, d), tint, l.air.z * still, l.hue.x * still);
    let deep = select(DRAUGHT + 1.0, l.soil.w * 0.6 - drop_of_span(), span);
    let much = floor(clamp(0.4 + 0.6 * below / deep, 0.0, 1.0) * 6.0 + 0.5) / 6.0;
    return mix(before, water, much);
}
