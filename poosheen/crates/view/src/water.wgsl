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
    let most = vec2<i32>(textureDimensions(shore)) - 1;
    if !VIEWS {
        // Where all points that this could lie between are alike, as they are out on most water, one says it all.
        let v = textureLoad(shore, clamp(vec2<i32>(floor(at / l.sea.x)), vec2<i32>(0), most), 0);
        if v.z == 0u && v.w != 0u {
            return Depth(f32(v.x) / 80.0, f32(v.y) / 40.0, -1, 0.0);
        }
    }
    // Lines of equal depth wander a little, or they would run along the tiles.
    let off = vec2<f32>(billow(at / 15.0 + 3.0), billow(at / 15.0 + 60.0)) - 0.5;
    let q = (at + off * l.soil.w * 0.4) / l.sea.x;
    let b = vec2<i32>(floor(q));
    let f = fract(q);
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
    if d.other < 0 && d.share > 0.0 {
        // This liquid has crept a little over to the other one's side, where each point only tells of this one. A point
        // farther on lies beyond the line between them and names the other.
        for (var i = 0; i < 16; i++) {
            let v = textureLoad(shore, clamp(b + vec2<i32>(i & 3, i >> 2u) - 1, vec2<i32>(0), most), 0);
            if v.z != 0u && i32(v.z) - 1 != ramp {
                d.other = i32(v.z) - 1;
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
    let own = in_ramp(low, ramp);
    if s == low {
        return own;
    }
    return mix(own, in_ramp(low + 1.0, ramp), s - low);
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

const ROUND = array<vec2<i32>, 8>(
    vec2<i32>(0, -1), vec2<i32>(0, 1), vec2<i32>(1, 0), vec2<i32>(-1, 0),
    vec2<i32>(1, -1), vec2<i32>(-1, -1), vec2<i32>(1, 1), vec2<i32>(-1, 1),
);

struct Image {
    ramp: i32,
    step: f32,
    glow: f32,
    // How high above the water it is, as a part of the highest that is seen. 0 for nothing but the sky.
    up: f32,
    // Whether something comes out of the water close by: 0 no, 1 near, 2 right at it.
    foam: i32,
};

// What mirror.wgsl has laid into the water at a pixel.
fn image_in(p: vec2<i32>) -> Image {
    let v = vec4<i32>(floor(textureLoad(behind_it, p, 0) * 255.0 + 0.5));
    return Image(
        v.x + (v.y >> 5u) * 256, f32(v.z >> 5u), f32(v.y & 31) / 31.0, f32(v.z & 31) / 31.0, (v.w + 1) / 128,
    );
}

// How much of a lamp shows in level water at `z`: its image, drawn out toward the viewer and broken by ripples.
// It hangs so many pixels `before` its wall, and is seen in the water as if it hung on it.
fn flame_in_water(world: vec2<f32>, z: i32, spot: vec4<f32>, before: f32) -> f32 {
    let up = spot.z - f32(z);
    // What floats on the water itself has no image apart from it.
    if up <= l.soil.w * 0.4 || up > l.soil.w * 3.0 {
        return 0.0;
    }
    let row = spot.y - f32(z) + up - before * 2.0;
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

// How far it is to what water ends at, in pixels, up to 7, and whether that is a building. Looked for in eight directions.
struct Bank {
    far: f32,
    built: bool,
}

// Whether a pixel of a building is over the ground it stands on, and not only seen before what lies behind it: straight
// under it, on the ground, there is more of that building.
fn stands_there(q: vec2<i32>, z: i32) -> bool {
    let up = height(q) - z;
    if up <= 2 {
        return true;
    }
    let r = q - vec2<i32>(0, up);
    return !inside(r) || ((kind(r) & 63) == BUILT && height(r) > z);
}

fn to_bank(p: vec2<i32>, z: i32) -> Bank {
    var sorts = 0u;
    for (var i = 0; i < 4; i++) {
        sorts |= square(clamp(p + vec2<i32>((i & 1) * 12 - 6, (i >> 1u) * 12 - 6), vec2<i32>(0), l.size.xy - 1)).z;
    }
    if (sorts & BANK) == 0u {
        return Bank(9.0, false);
    }
    var best = 9.0;
    var built = false;
    var ways = ROUND;
    for (var i = 0; i < 8; i++) {
        let way = ways[i];
        let long = select(1.0, 1.4142, way.x != 0 && way.y != 0);
        for (var n = 1; n <= 7 && f32(n) * long < best; n++) {
            let q = p + way * n;
            if !inside(q) {
                break;
            }
            let k = kind(q);
            let s = k & 31;
            if (k & 32) == 0 && ((s >= 1 && s <= 8) || s == EDGE || s == BUILT) && height(q) >= z {
                if s != BUILT || stands_there(q, z) {
                    best = f32(n) * long;
                    built = s == BUILT;
                }
                break;
            }
        }
    }
    return Bank(best, built);
}

// The bank right above a pixel, as the water at its foot shows it: how high it is there, and its ramp and step. Nothing
// for 0.
fn bank_in(p: vec2<i32>) -> vec3<i32> {
    let high = i32(l.soil.w * 0.16 + 0.5);
    for (var n = 1; n <= high; n++) {
        let q = p - vec2<i32>(0, n);
        if !inside(q) {
            break;
        }
        let k = kind(q);
        if is_water(k & 31) && (k & 32) == 0 {
            continue;
        }
        let r = q - vec2<i32>(0, n - 1);
        if (k & 63) != EDGE || !inside(r) || (kind(r) & 63) != EDGE {
            break;
        }
        let a = textureLoad(paint, r, 0);
        let step = select(0, i32(a.z * 6.0 + 0.5), (kind(r) & 64) != 0);
        return vec3<i32>(n, i32(a.x * 255.0 + 0.5) + i32(a.y * 255.0 + 0.5) * 256, step);
    }
    return vec3<i32>(0);
}

// The scum on still water: how thick it lies, 0 to 3, and how light the leaf is, -1 to 1. It is made of small round
// leaves, each of them there or not as a whole, so no border and no hole in it follows the grid of the noise.
struct Scum {
    much: f32,
    tone: f32,
}

// A number for a leaf, 0 to 1.
fn lot_of(cell: vec2<i32>, which: u32) -> f32 {
    var h = u32(cell.x) * 374761393u + u32(cell.y) * 668265263u + which * 2246822519u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32((h ^ (h >> 16u)) & 1023u) / 1023.0;
}

// Billows at two slants at once: neither grid shows.
fn swirl(p: vec2<f32>) -> f32 {
    let a = vec2<f32>(p.x * 0.80 - p.y * 0.60, p.x * 0.60 + p.y * 0.80);
    let b = vec2<f32>(p.x * 0.39 + p.y * 0.92, p.y * 0.39 - p.x * 0.92) * 1.17 + 53.0;
    return (billow(a) + billow(b)) * 0.5;
}

fn scum_at(world: vec2<i32>, d: Depth) -> Scum {
    let at = vec2<f32>(world) / l.soil.w;
    let bend = vec2<f32>(swirl(at * 0.6 + 31.0), swirl(at * 0.6 + 87.0)) - 0.5;
    let q = at + bend * 2.6;
    // It gathers in shallows, else by the place in the world alone.
    var much = 0.5 + (swirl(q * 0.42 + 13.0) - 0.5) * 1.1 + (swirl(q * 1.1 + 5.0) - 0.5) * 0.35;
    much += 0.10 * (1.0 - smoothstep(0.1, 1.4, d.far));
    // Out on the open water a few leaves drift together.
    much = max(much, 0.18 + 0.42 * swirl(at * 1.9 + 47.0));
    // Where another liquid flows in, it is washed away.
    much -= 0.9 * d.share;
    // The water tears it open in long bends, here and there.
    let tear = abs(swirl(q * 0.9 + 71.0) - 0.5);
    much -= 0.16 * (1.0 - smoothstep(0.0, 0.05, tear)) * smoothstep(0.42, 0.6, swirl(at * 0.5 + 23.0));
    if much < 0.36 {
        return Scum(0.0, 0.0);
    }
    // The leaf on top at this pixel, of all that reach it.
    let wide = max(l.soil.w / 8.0, 2.0);
    let here = vec2<f32>(world) + 0.5;
    let cell = vec2<i32>(floor(here / wide));
    var top = -1.0;
    var out = Scum(0.0, 0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = cell + vec2<i32>(x, y);
            let own = lot_of(c, 0u);
            let there = much + (own - 0.5) * 0.16 - 0.47;
            if there <= 0.0 || own <= top {
                continue;
            }
            let mid = (vec2<f32>(c) + vec2<f32>(lot_of(c, 1u), lot_of(c, 2u))) * wide;
            let off = (here - mid) * vec2<f32>(1.0, 1.2);
            let r = wide * (0.50 + 0.38 * lot_of(c, 3u));
            if dot(off, off) < r * r {
                top = own;
                out = Scum(clamp(1.0 + floor(there / 0.06), 1.0, 3.0), lot_of(c, 4u) * 2.0 - 1.0);
            }
        }
    }
    return out;
}

// What mirrors in water, laid over what is seen through it.
fn mirrored(before: vec3<f32>, seen: Image, at: vec2<f32>, tint: vec3<f32>, still: f32, much_of_it: f32) -> vec3<f32> {
    if seen.up <= 0.0 {
        return before;
    }
    var image = stained(in_ramp(seen.step, seen.ramp), tint, l.air.z * still, l.hue.x * still) * 0.9;
    let burns = min(seen.glow * 1.5, 1.0);
    image = mix(image, in_ramp(seen.step + 2.0, seen.ramp), burns);
    // Lost with the height, in a few steps with loose borders.
    let much = floor((1.0 - seen.up) * 6.0 + billow(at / 3.0) - 0.2) / 6.0;
    // What burns is seen from any height.
    return mix(before, image, max(clamp(much, 0.0, 1.0), burns) * l.k.reflection_strength * much_of_it);
}

// A pixel of water or of a puddle with all that is seen in and on it.
fn watered(
    before: vec3<f32>, p: vec2<i32>, z: i32, world: vec2<i32>, tint: vec3<f32>, still: f32, ramp: i32, own: f32,
    d: Depth, pool: bool, near: u32, much_of_it: f32,
) -> vec3<f32> {
    var color = before;
    let at = vec2<f32>(world);
    let seen = image_in(p);
    var clear = 1.0;
    if !pool {
        // Most have none, and then the first says so.
        let named = i32(textureLoad(palette, vec2<i32>(0, ramp), 0).w * 255.0 + 0.5);
        if named > 0 {
            let scum = named - 1 + i32(textureLoad(palette, vec2<i32>(1, ramp), 0).w * 255.0 + 0.5) * 255;
            let leaf = scum_at(world, d);
            let much = leaf.much;
            // Thin it only dulls the water, thick it is a skin.
            let film = in_ramp(1.6 + much * 0.4 + leaf.tone * 0.45, scum);
            color = mix(color, stained(film, tint, l.air.z * still, l.hue.x * still), much * 0.25);
            clear = 1.0 - much * 0.25;
        }
        if (HAS & SHORES) != 0u && (near & BANKS) != 0u && l.k.reflection_strength > 0.0 {
            let bank = bank_in(p);
            if bank.x > 0 {
                let image = stained(in_ramp(f32(bank.z), bank.y), tint, l.air.z * still, l.hue.x * still) * 0.9;
                color = mix(color, image, 0.7 * l.k.reflection_strength * clear);
            }
        }
    }
    color = mirrored(color, seen, at, tint, still, much_of_it * clear);
    if !pool {
        // Waves run up the shore where the water behind them is wide and deep.
        let open = smoothstep(0.02, 0.2, d.steps) * smoothstep(0.25, 0.5, d.far) * (1.0 - smoothstep(1.0, 1.9, d.far));
        if open > 0.0 && l.k.foam_strength > 0.0 {
            let t = d.far * 1.1 + l.air.w * (0.16 * l.k.foam_speed) + billow(at / 40.0) * 1.5;
            if fract(t) < 0.075 * l.k.foam_width && billow(at / 7.0 + floor(t) * 9.0) > 1.0 - open * (0.55 * l.k.foam_amount) {
                color = mix(color, foam(ramp, tint, still), 0.55 * l.k.foam_strength);
            }
        }
        // Where it meets land it laps, up and back again.
        var bank = Bank(9.0, false);
        if (HAS & SHORES) != 0u && (near & BANKS) != 0u && l.k.foam_strength > 0.0 {
            bank = to_bank(p, z);
        }
        if bank.far < 8.0 && bank.built {
            // Before masonry it does not run out: a line lies right at the wall and comes loose from it here and there.
            let lift = sin((l.air.w * 0.35 * l.k.foam_speed + billow(at / (l.soil.w * 0.4) + 41.0)) * 6.2832);
            let wide = l.k.foam_width * (1.5 + 0.8 * lift);
            if bank.far <= max(wide, 1.0) {
                color = whiter(color, foam(ramp, tint, still), min((0.62 + 0.2 * lift) * l.k.foam_strength, 1.0));
            }
        } else if bank.far < 8.0 {
            let tile = l.soil.w;
            let place = billow(at / (tile * 0.4) + 41.0);
            let swell = sin((l.air.w * 0.35 * l.k.foam_speed + place) * 6.2832) * 0.035 * tile;
            let line = 0.10 * tile + swell + place * 0.05 * tile;
            let wide = max(tile / 20.0, 1.0) * l.k.foam_width;
            let white = foam(ramp, tint, still);
            if bank.far <= line {
                // Thin water over the ground, where the last wave has just been.
                color = mix(color, white, 0.10 * l.k.foam_strength);
            } else if bank.far <= line + wide && billow(at / (tile * 0.2) + 43.0) > 0.52 - 0.22 * l.k.foam_amount {
                color = mix(color, white, 0.62 * l.k.foam_strength);
            }
        }
        // Water is stirred up around what stands in it. What it shows of that begins right there and is not covered.
        if seen.foam > 0 && seen.up == 0.0 {
            color = stained(between(own + 0.5 * f32(seen.foam), ramp), tint, l.air.z * still, l.hue.x * still);
        }
        // The same broken line as before a bank, right where it comes out.
        if seen.foam > 1 && l.k.foam_strength > 0.0 {
            let lap = billow(at / (l.soil.w * 0.16) + vec2<f32>(43.0, l.air.w * 0.25 * l.k.foam_speed));
            if lap > 0.6 - 0.25 * l.k.foam_amount {
                color = mix(color, foam(ramp, tint, still), 0.5 * l.k.foam_strength);
            }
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

// The foot of a bank, which water washes over and darkens.
fn washed(before: vec3<f32>, p: vec2<i32>, z: i32, world: vec2<i32>, tint: vec3<f32>, still: f32) -> vec3<f32> {
    for (var n = 1; n <= 2; n++) {
        let q = p + vec2<i32>(0, n);
        if !inside(q) {
            break;
        }
        let k = kind(q);
        if (k & 32) == 0 && is_water(k & 31) && height(q) <= z {
            let a = textureLoad(paint, q, 0);
            let ramp = i32(a.x * 255.0 + 0.5) + i32(a.y * 255.0 + 0.5) * 256;
            let up = 0.5 + 0.5 * sin((l.air.w * 0.35 * l.k.foam_speed + billow(vec2<f32>(world) / (l.soil.w * 0.4) + 41.0)) * 6.2832);
            let water = stained(in_ramp(3.0, ramp), tint, l.air.z * still, l.hue.x * still);
            return mix(before, water, select(0.25 * up, 0.35 + 0.25 * up, n == 1));
        }
    }
    return before;
}

// A pixel of a thing, a house or a pile, which may stand in water: below its line it is seen through the water, less
// the deeper it is.
fn standing(
    before: vec3<f32>, p: vec2<i32>, z: i32, k: i32, world: vec2<i32>, tint: vec3<f32>, still: f32,
) -> vec3<f32> {
    if l.sea.x == 0.0 || (k & 63) == AFLOAT {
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
    // The line of foam is where it comes out of the water: under water itself, and what is seen above it is not. So it is
    // a pixel wide however slantwise it does.
    let over = p - vec2<i32>(0, 1);
    if (there & 31) == WATER && l.k.foam_strength > 0.0 && inside(over) && stands(kind(over)) && f32(height(over) - z) > below {
        return whiter(before, foam(ramp, tint, still), l.k.foam_strength);
    }
    let d = depth_at(world, ramp);
    let water = stained(in_sea(3.0 - sunk_steps(d, WATER), ramp, d), tint, l.air.z * still, l.hue.x * still);
    let deep = select(DRAUGHT + 1.0, l.soil.w * 0.6 - drop_of_span(), span);
    let much = floor(clamp(0.4 + 0.6 * below / deep, 0.0, 1.0) * 6.0 + 0.5) / 6.0;
    // Its image lies on the water, and so over what of it is under that.
    return mirrored(mix(before, water, much), image_in(p), vec2<f32>(world), tint, still, 1.0);
}
