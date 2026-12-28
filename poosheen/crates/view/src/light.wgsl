// Second pass: light on the layers, one answer per pixel of the world.

struct Light {
    corner: vec2<i32>,
    size: vec2<i32>,
    sun: vec4<f32>,       // color, power
    toward: vec4<f32>,    // direction, ramp shift
    sky: vec4<f32>,       // color, power
    air: vec4<f32>,       // lamps, haze, soak, seconds
    // lamps on, shadows of the sun on, 1 for open sky, height of the highest pixel
    on: vec4<i32>,
    hue: vec4<f32>,       // own, pixels per part of the gloom or 0, deep, whether under the sky
    soil: vec4<f32>,      // wet, white with snow, rain, pixels per tile
    eye: vec4<i32>,       // corner and size of all that is looked at
    shade: vec4<f32>,     // color of what the light does not reach, how far it goes there
    // Bands of light, see sky.wgsl: power, tiles apart, tiles a second. Last how much more what shines spills over.
    veil: vec4<f32>,
    veil_colors: array<vec4<f32>, 3>,
    spell: vec4<f32>,     // pixels per tile where there is magic, or 0; which view of views.wgsl is asked for; whether the
    // mask holds shadows of the sun; height of the highest pixel of the land
    // Pixels between the points of the shore, or 0; layers of the mask that hold something; where in the mask the corner is.
    sea: vec4<f32>,
    snow: vec4<i32>,      // corner of the sheet of snow, pixels per spot of it or 0, pixels per spot of all shadows
    rings: array<vec4<i32>, 16>, // the 32 pixels around one that `contact` asks, two in each
    k: Knobs,             // how all of it looks, by the names in knobs.rs, which writes this struct
};
@group(0) @binding(0) var<uniform> l: Light;

// Whether this is the program that shows what it works with instead of the picture, see views.wgsl. The renderer makes it
// from this one, by putting true here, when somebody first asks for it.
const VIEWS = false;

// The parts that this program has. The renderer makes several of it, by putting less here, and sorts.wgsl gives each pixel to
// one with all that it needs: a program with everything needs so much room for each pixel that cards run it for few at a time.
const HAS = 31u;
const ALL = 31u;
// Lamps, liquids, magic and what hangs in the sky, snow, and where liquids meet something: banks, what stands in them, and
// puddles. Open water has no use for the last, and most water is open.
const LAMPS = 1u;
const WATERS = 2u;
const MAGIC = 4u;
const SNOWS = 8u;
const SHORES = 16u;

@group(0) @binding(1) var paint: texture_2d<f32>;
@group(0) @binding(2) var normals: texture_2d<f32>;
@group(0) @binding(3) var rest: texture_2d<f32>;
@group(0) @binding(4) var palette: texture_2d<f32>;
@group(0) @binding(5) var lamps: texture_2d<f32>;
@group(0) @binding(6) var heads: texture_2d<u32>;
@group(0) @binding(7) var list: texture_2d<u32>;
@group(0) @binding(8) var shades: texture_2d<u32>;
@group(0) @binding(9) var gloom: texture_2d<f32>;
@group(0) @binding(11) var behind_it: texture_2d<f32>;
@group(0) @binding(12) var aura: texture_2d<u32>;
// What soft.wgsl found: how much of the sun is kept from a pixel, and how much of the sky by what is close.
@group(0) @binding(13) var soft: texture_2d<f32>;
// What there is in each square of so many pixels, see tops.wgsl and rays.wgsl. It only ever saves looking: without it all
// would look the same.
// Shadows of things, a light in each color of each layer: see mask.wgsl. The last layer has those
// of land, as the picture lies: how much of the sun they keep off, and how near it is that throws them, see land.wgsl.
@group(0) @binding(16) var mask: texture_2d_array<f32>;
@group(0) @binding(15) var tops: texture_2d<u32>;
const SQUARE = 8;
const STANDS = 1u;
const LIQUID = 2u;
const LAND = 4u;
const BANK = 8u;
fn square(at: vec2<i32>) -> vec4<u32> {
    return textureLoad(tops, at / SQUARE, 0);
}

// The same of what is around it, as far as its pixels look, see near.wgsl. It lies below the other in one picture, as there
// is no place left for one more.
fn nearby(at: vec2<i32>) -> vec4<u32> {
    return textureLoad(tops, at / SQUARE + vec2<i32>(0, i32(textureDimensions(tops).y) / 2), 0);
}
const SUN_ANY = 1u;
const SUN_LESS = 2u;
const SUN_LAND = 4u;
const SUN_THINGS = 8u;
const LEVEL = 16u;
// Nothing but open ground, something built, what ground breaks off at; things or nothing; rock with more than one face; level
// ground with or without things.
const PLAIN = 32u;
const HOUSES = 64u;
const BANKS = 128u;
const THINGS = 256u;
const BENDS = 512u;
const FLAT = 1024u;
// Some liquid in it or right beside it.
const LIQUIDS = 2048u;
// Below the lamps in their picture lie the kinds of magic, one after the other: see `lamps` in render.rs.
const LAMP_ROWS = 8;
fn spell_at(kind: i32, i: i32) -> vec4<f32> {
    return textureLoad(lamps, vec2<i32>(kind * 3 + i, LAMP_ROWS), 0);
}

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

const VIEWER = vec3<f32>(0.0, 0.7071, 0.7071);

fn height(p: vec2<i32>) -> i32 {
    let r = textureLoad(rest, p, 0);
    return i32(r.x * 255.0 + 0.5) + i32(r.y * 255.0 + 0.5) * 256 - 8192;
}

fn inside(p: vec2<i32>) -> bool {
    return p.x >= 0 && p.y >= 0 && p.x < l.size.x && p.y < l.size.y;
}

fn kind(p: vec2<i32>) -> i32 {
    return i32(textureLoad(paint, p, 0).w * 255.0 + 0.5);
}

// How much of a light things keep from a pixel, by the number of the light's color, from 0, that of the sun if it throws
// any: the mask holds it as it is, with soft edges. See mask.wgsl.
fn in_mask(p: vec2<i32>, color: i32) -> f32 {
    // It holds the world by its pixels, modulo its size: see held.rs.
    let grain = l.snow.w;
    let size = vec2<i32>(textureDimensions(mask)) * grain;
    let at = p + vec2<i32>(l.sea.zw);
    let all = textureLoad(mask, select(at, at - size, at >= size) / grain, color / 4, 0);
    return dot(all, select(vec4<f32>(0.0), vec4<f32>(1.0), vec4<i32>(0, 1, 2, 3) == vec4<i32>(color % 4)));
}

// How much of the sun land keeps from the spot of the shadows that a pixel lies in, and how far off that land is, in pixels.
fn kept(p: vec2<i32>) -> vec2<f32> {
    let g = textureLoad(mask, p / l.snow.w, i32(textureNumLayers(mask)) - 1, 0).xy;
    return vec2<f32>(g.x, select(0.0, (1.0 - g.y) * (1.0 - g.y) * min(l.k.shadow_length, l.k.shadow_land), g.x > 0.0));
}

// The pixel for which the shadows around another one were reckoned.
fn spot_of(p: vec2<i32>) -> vec2<i32> {
    let grain = l.snow.w;
    return min(p / grain * grain + grain / 2, l.size - 1);
}

// Whether two pixels lie on one surface, or nearly: shadows do not run from the ground up to who stands on it.
// `near` is what `nearby` knows, third.
fn together(p: vec2<i32>, z: i32, thing: bool, q: vec2<i32>, near: u32) -> bool {
    if (near & THINGS) != 0u {
        let k = kind(q);
        if k == 0 || ((k & 32) != 0) != thing {
            return false;
        }
    }
    if !thing && (near & FLAT) != 0u {
        return true;
    }
    let off = abs(q - p);
    return abs(height(q) - z) <= 2 + 2 * max(off.x, off.y);
}

// The widest that a shadow is blurred, in pixels to each side. room.rs lights so much more than is seen.
const WIDEST = 12.0;

// How far off a shadow is felt that is blurred so wide.
fn reach_of(wide: f32) -> f32 {
    let grain = f32(l.snow.w);
    return 1.4 * max(wide, select(0.0, 0.8 * grain, grain > 1.0)) + 1.5;
}

// A shadow from spots larger than a pixel: between the four about it. Color -1 is that of land. A hard one is all or
// nothing, so that its edges are of the size of pixels.
fn of_spots(p: vec2<i32>, z: i32, thing: bool, color: i32, hard: bool, near: u32) -> f32 {
    let grain = l.snow.w;
    let at = (vec2<f32>(p) + 0.5) / f32(grain) - 0.5;
    let base = vec2<i32>(floor(at));
    let f = at - floor(at);
    // Between four that are all dark or all lit it is the same, whatever they lie on.
    var each = vec4<f32>(-1.0);
    for (var i = 0; i < 4; i++) {
        let q = (base + vec2<i32>(i & 1, i >> 1u)) * grain + grain / 2;
        if !inside(q) {
            continue;
        }
        if color < 0 {
            each[i] = kept(q).x;
        } else {
            each[i] = in_mask(q, color);
        }
    }
    if all(each <= vec4<f32>(0.0)) {
        return 0.0;
    }
    if all(each == vec4<f32>(1.0)) {
        return 1.0;
    }
    var sum = 0.0;
    var whole = 0.0;
    var hit = 0.0;
    var most = 0.0;
    for (var i = 0; i < 4; i++) {
        let o = vec2<i32>(i & 1, i >> 1u);
        let q = (base + o) * grain + grain / 2;
        let much = each[i];
        if much < 0.0 {
            continue;
        }
        let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1) * select(0.001, 1.0, together(p, z, thing, q, near));
        sum += much * w;
        whole += w;
        hit += select(0.0, w, much > 0.0);
        most = max(most, much);
    }
    if !hard {
        return sum / max(whole, 0.00001);
    }
    return select(0.0, most, hit * 2.0 >= whole && whole > 0.0);
}

// The shadow of things on a pixel in the light of a color of the mask. `near` is what `nearby` knows.
fn thrown_shade(p: vec2<i32>, z: i32, thing: bool, color: i32, near: vec4<u32>) -> f32 {
    if (near.x & (1u << u32(color))) == 0u {
        return 0.0;
    }
    if l.snow.w == 1 {
        return in_mask(p, color);
    }
    return of_spots(p, z, thing, color, l.k.shadow_blur + l.k.shadow_spread <= 0.0, near.z);
}

// The edge of a shadow in steps, as all light here, with loose borders, but for the faintest: there they would leave only
// specks.
fn in_steps(p: vec2<i32>, much: f32) -> f32 {
    let steps = l.k.shadow_steps;
    if steps < 1.0 || much <= 0.0 || much >= 1.0 || l.k.shadow_blur + l.k.shadow_spread <= 0.0 {
        return much;
    }
    let at = vec2<f32>(p + l.corner);
    return clamp(floor(much * steps + 0.5 + (billow(at / 2.5) - 0.5) * 0.5 * smoothstep(0.3, 1.5, much * steps)) / steps, 0.0, 1.0);
}

// The shadow of land on a pixel: hard as it was laid, or blurred, and that the more the farther off the land is. First it
// asks how far off that is, and only then around so far. `rough` is rock, whose shade is no matter of all or nothing.
fn fallen_shade(p: vec2<i32>, z: i32, thing: bool, rough: bool, near: vec4<u32>) -> f32 {
    if (near.z & SUN_LAND) == 0u {
        return 0.0;
    }
    let grain = l.snow.w;
    let own = kept(p);
    if l.k.shadow_blur + l.k.shadow_spread <= 0.0 {
        if grain == 1 {
            return own.x;
        }
        return of_spots(p, z, thing, -1, !rough, near.z);
    }
    if (near.z & SUN_LESS) == 0u {
        return own.x;
    }
    let spread = l.k.shadow_spread;
    let blur = l.k.shadow_blur;
    // Of the sun it is known how wide those are that get here. A small disc is asked in fewer places.
    let widest = min(reach_of(f32(near.z >> 16u) / 4.0), WIDEST);
    let looks = clamp(i32(6.0 + widest), 8, 16);
    // Turned by an angle that never comes round again, spots fill a disc evenly. Each counts the less the farther out it
    // is, and none drops out at once: a width that jumps from pixel to pixel would show as steps.
    var way = vec2<f32>(1.0, 0.0);
    var wide = select(0.0, min(blur + spread * own.y, WIDEST), own.x > 0.0);
    var many = select(0.0, 1.0, own.x > 0.0);
    var whole = own.x > 0.0;
    for (var i = 0; i < looks; i++) {
        let far = widest * sqrt((f32(i) + 0.5) / f32(looks));
        let q = p + vec2<i32>(round(way * far));
        way = vec2<f32>(way.x * -0.73737 - way.y * 0.67549, way.x * 0.67549 - way.y * 0.73737);
        if !inside(q) {
            continue;
        }
        let k = kept(q);
        whole = whole && abs(k.x - own.x) < 0.02;
        if k.x > 0.0 {
            let gets = min(blur + spread * k.y, WIDEST);
            let w = 1.0 - smoothstep(0.6 * gets, 1.4 * gets + 1.5, far);
            wide += gets * w;
            many += w;
        }
    }
    // In the middle of a shadow, as far from any, there is nothing to blur.
    if whole || many <= 0.0 {
        return own.x;
    }
    // Less than a spot of the shadows would only show how large those are.
    wide = max(wide / many, select(0.0, 0.8 * f32(grain), grain > 1));
    if wide < 0.5 {
        return own.x;
    }
    let level = (near.z & LEVEL) != 0u;
    // A small disc has few pixels, and to ask each of them twice tells no more.
    let asks = clamp(i32(10.0 + 1.9 * wide), 12, 32);
    var sum = 0.0;
    var all = 0.0;
    way = vec2<f32>(1.0, 0.0);
    for (var i = 0; i < asks; i++) {
        let part = (f32(i) + 0.5) / f32(asks);
        let q = p + vec2<i32>(round(way * wide * 1.4 * sqrt(part)));
        way = vec2<f32>(way.x * -0.73737 - way.y * 0.67549, way.x * 0.67549 - way.y * 0.73737);
        if inside(q) && (level || together(p, z, thing, spot_of(q), near.z)) {
            // Down to nothing at the rim: what is thin would come apart into streaks where a spot meets it or just does not.
            let w = 1.0 - part;
            sum += kept(q).x * w;
            all += w;
        }
    }
    if all <= 0.0 {
        return own.x;
    }
    return sum / all;
}

// How far a pixel of a kind goes on behind what is seen, 0 for ever. For water there is something else: see `image_in`.
fn far_behind(p: vec2<i32>, k: i32) -> f32 {
    if (k & 32) == 0 && (k & 63) != SPAN {
        return 0.0;
    }
    return textureLoad(behind_it, p, 0).x * 255.0;
}

// How much of a lamp's light land keeps from what is so far from it, between two directions of its row, from the vector
// that leads from the lamp to a pixel. See shade.rs for `way`.
fn shade(v: vec2<f32>, row: i32, unit: f32) -> f32 {
    let t = v.y / max(abs(v.x) + abs(v.y), 0.001);
    var way = select(t, 2.0 - t, v.x < 0.0);
    way = (way + select(0.0, 4.0, way < 0.0)) * 64.0;
    let far = length(v);
    let r = far / unit;
    if l.k.shadow_blur + l.k.shadow_spread <= 0.0 {
        return behind_wall(way, row, r);
    }
    // Directions that a pixel here is wide. There are 256 all around.
    let turn = 40.7 / max(far, 4.0);
    // How far behind the wall it is, or would be right beside its shadow.
    let widest = min(l.k.shadow_blur + l.k.shadow_spread * far, WIDEST);
    var wide = 0.0;
    var many = 0.0;
    for (var i = -2; i <= 2; i++) {
        let off = widest * 0.5 * f32(i);
        let wall = f32(textureLoad(shades, vec2<i32>(i32(round(way + off * turn)) & 255, row), 0).x);
        let gets = min(l.k.shadow_blur + l.k.shadow_spread * (r - wall) * unit, WIDEST);
        if r > wall && abs(off) <= gets + 1.0 {
            wide += gets;
            many += 1.0;
        }
    }
    if many == 0.0 {
        return behind_wall(way, row, r);
    }
    wide *= turn / many;
    var sum = 0.0;
    for (var i = 0; i < 7; i++) {
        sum += behind_wall(way + wide * (f32(i) - 3.0) / 3.5, row, r);
    }
    return sum / 7.0;
}

fn behind_wall(way: f32, row: i32, r: f32) -> f32 {
    let i = i32(floor(way));
    let a = f32(textureLoad(shades, vec2<i32>(i & 255, row), 0).x);
    let b = f32(textureLoad(shades, vec2<i32>((i + 1) & 255, row), 0).x);
    return mix(select(0.0, 1.0, r > a), select(0.0, 1.0, r > b), fract(way));
}

// The rules of light are those of `art::preview`, which models are judged by: light moves a pixel along its ramp by
// whole steps, shade is purple, edges turned away catch a cool light, shine adds steps where light would mirror, and
// lines keep their ink. Here the hour, many lamps and shadows come on top.

// Steps along the ramp for an amount of light. 0 is level ground in daylight.
fn band(light: f32) -> f32 {
    if light < 0.46 { return -2.0; }
    if light < 0.70 { return -1.0; }
    if light < 1.10 { return 0.0; }
    if light < 1.19 { return 1.0; }
    return 2.0;
}

fn mirror(n: vec3<f32>, to: vec3<f32>) -> f32 {
    return max(dot(n, normalize(to + VIEWER)), 0.0);
}

const GRAY = vec3<f32>(0.3, 0.59, 0.11);

// A color under colored light. Real substances throw back something of any light, so a strong light of one color
// shows its own on what has none of it: `soak` of it. And eyes make up for the light, so everything keeps `own` of
// its hue: grass under a red moon is a dull brown, water a dark violet, where light alone would make both black.
fn stained(c: vec3<f32>, light: vec3<f32>, soak: f32, own: f32) -> vec3<f32> {
    let gray = dot(c, GRAY);
    let bare = mix(c * light, light * (gray + 0.06) * 1.5, soak);
    let bright = max(light.x, max(light.y, light.z));
    return max(bare + (c - vec3<f32>(gray)) * bright * own, vec3<f32>(0.0));
}

// How much of the sky is hidden from a spot of level ground by what stands close to it: walls, rock and feet. It asks
// around in rings, takes each pixel there for the place in space that it is, and counts the more the nearer and the more
// overhead it lies. Soft by itself, so it needs neither steps nor specks. `asks` are those of them, by
// bits, that may be high enough: see near.wgsl. No other is even looked at.
fn contact(p: vec2<i32>, z: i32, asks: u32) -> f32 {
    let tile = l.soil.w / 32.0;
    let wide = l.k.fine_width * tile;
    var sum = 0.0;
    var left = asks;
    while left != 0u {
        // The number of the lowest bit, as the exponent of what it is worth: not every card has a word for it.
        let i = i32(bitcast<u32>(f32(left & (~left + 1u))) >> 23u) - 127;
        left &= left - 1u;
        let two = l.rings[i / 2];
        let way = select(two.xy, two.zw, (i & 1) == 1);
        let q = p + way;
        if !inside(q) {
            continue;
        }
        let r = textureLoad(rest, q, 0);
        let up = f32(i32(r.x * 255.0 + 0.5) + i32(r.y * 255.0 + 0.5) * 256 - 8192 - z);
        // A flame hides nothing. Cobbles, sills and tufts are part of the ground.
        let much = smoothstep(3.0, 7.0, up / tile);
        if r.w >= 0.5 || much <= 0.0 {
            continue;
        }
        let far = length(vec3<f32>(vec2<f32>(way) + vec2<f32>(0.0, up), up));
        let near = max(1.0 - far / (wide * 1.8), 0.0);
        sum += much * near * up / far;
    }
    return min(sum / 9.0, 1.0);
}

fn in_ramp(step: f32, ramp: i32) -> vec3<f32> {
    return textureLoad(palette, vec2<i32>(i32(clamp(floor(step + 0.5), 0.0, 6.0)), ramp), 0).xyz;
}

fn speck(p: vec2<i32>) -> f32 {
    var h = u32(p.x) * 374761393u + u32(p.y) * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32((h ^ (h >> 16u)) & 255u) / 255.0;
}

// Between the specks of four spots, all reckoned at once: one to the east or south adds the same to each.
fn billow(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(p));
    var h = vec4<u32>(u32(i.x) * 374761393u + u32(i.y) * 668265263u) + vec4<u32>(0u, 374761393u, 668265263u, 1043026656u);
    h = (h ^ (h >> vec4<u32>(13u))) * 1274126177u;
    let v = vec4<f32>((h ^ (h >> vec4<u32>(16u))) & vec4<u32>(255u)) / 255.0;
    return mix(mix(v.x, v.y, f.x), mix(v.z, v.w, f.x), f.y);
}

// How far a pixel is off from the borders between steps of light, in steps: borders wander in clumps, and tufts and
// stones catch the light before what lies between them. It hangs on the ground, so nothing crawls as one looks round.
fn ragged(world: vec2<i32>, own: f32) -> f32 {
    let at = vec2<f32>(world);
    return ((billow(at / 9.0) - 0.5) * 0.7 + (billow(at / 3.0 + 40.0) - 0.5) * 0.5 + (own - 3.0) * 0.14) * l.k.fine_ragged;
}

// How much of the area's light gets to a spot of the ground, softly from half a tile to the next, see gloom.rs.
fn reaches(at: vec2<f32>) -> f32 {
    let q = at / l.hue.y - 0.5;
    let b = vec2<i32>(floor(q));
    let f = q - floor(q);
    let most = vec2<i32>(textureDimensions(gloom)) - 1;
    let o = vec2<i32>(0);
    let nw = textureLoad(gloom, clamp(b, o, most), 0).x;
    let ne = textureLoad(gloom, clamp(b + vec2<i32>(1, 0), o, most), 0).x;
    let sw = textureLoad(gloom, clamp(b + vec2<i32>(0, 1), o, most), 0).x;
    let se = textureLoad(gloom, clamp(b + 1, o, most), 0).x;
    return mix(mix(nw, ne, f.x), mix(sw, se, f.x), f.y);
}

// How much brighter a lamp close by makes what it shines on.
const LAMP_LIFT = 0.32;

// How much each ring of its light stands out by day.
const DAY_RINGS = 0.5;

// Light in steps, each as wide as the next, so that every ring around a lamp can be told from the one within it.
fn stepped(v: f32, off: f32) -> f32 {
    let steps = l.k.lamp_steps;
    return max(floor(v * steps + 0.5 + off * min(v * steps, 1.0)), 0.0) / steps;
}

// Surfaces, as `tiles::Surface` numbers them.
const WATER = 9;
const MELT = 10;
const FALL = 11;
const EDGE = 12;
const DRY = 13;
const DAMP = 14;
const WET = 15;
const OUTSIDE = 16;
// A thing of the water, from its surface up.
const AFLOAT = 48;
const SPAN = 17;
const MIRE = 18;
const BUILT = 19;

// The surface of a pixel. Things have a number of their own there, for snow, and so has what is built.
fn sort_of(k: i32) -> i32 {
    return select(k & 31, 0, (k & 32) != 0 || (k & 31) == BUILT);
}

fn surface(p: vec2<i32>) -> i32 {
    if !inside(p) {
        return 0;
    }
    return sort_of(kind(p));
}

fn is_water(s: i32) -> bool {
    return s == WATER || s == MIRE;
}

const DIAG = 0.7071;
fn heading(face: i32) -> vec2<f32> {
    let k = face - 1;
    let step = select(1.0, DIAG, (k & 1) == 1);
    let x = select(select(-step, step, k < 4), 0.0, k % 4 == 0);
    let y = select(select(step, -step, k < 2 || k > 6), 0.0, k % 4 == 2);
    return vec2<f32>(x, y);
}

// Cliffs are built of flat stretches. Where two meet, each turns a little toward the other, so that light goes round.
fn round_corner(p: vec2<i32>, z: i32, face: i32) -> vec2<f32> {
    var sum = vec2<f32>(0.0);
    var many = 0.0;
    for (var i = 0; i < 16; i++) {
        let far = l.soil.w * select(0.28, 0.55, i >= 8);
        let q = p + vec2<i32>(round(heading(i % 8 + 1) * far));
        let s = surface(q);
        // Those that face as this one does are taken to be of the same wall.
        if s >= 1 && s <= 8 && (s == face || abs(height(q) - z) < i32(l.soil.w)) {
            sum += heading(s);
            many += 1.0;
        }
    }
    if many == 0.0 {
        return vec2<f32>(0.0);
    }
    return sum / many - heading(face);
}

// How far before a wall its light is looked up, in pixels: the stones of one lie at many depths, and the ground before
// them says for all alike whether light gets there.
const BEFORE = 9.0;
// How far lamps shine over the edge of a wall onto the rock behind it, in pixels.
const BROW = 24;

// The height of a pixel of a wall. Where ground may climb over the foot, rock is baked as low as that ground, see
// `rock_wall`, so what stands higher up on it says how high it is there.
fn on_wall(p: vec2<i32>, z: i32, face: i32) -> i32 {
    let tier = i32(l.soil.w);
    if ((z % tier) + tier) % tier != 0 {
        return z;
    }
    for (var i = 4; i <= 16; i += 4) {
        let q = p - vec2<i32>(round(heading(face) * f32(i)));
        if surface(q) != face {
            return z;
        }
        let up = height(q) - z;
        if up > 0 && up < tier {
            return z + max(up - i, 0);
        }
    }
    return z;
}

// The wall whose top a pixel of the rock behind it is near to: its face, or 0, its height and how many pixels off it is.
// Lamps shine a little way over that edge.
fn brow(p: vec2<i32>, world: vec2<i32>) -> vec3<i32> {
    let less = i32(4.0 * billow(vec2<f32>(world) / 3.0 + 23.0));
    for (var i = 0; i < BROW; i++) {
        let far = (i / 4 + 1) * 4 - less;
        let side = i % 4;
        // South, west, north and east.
        let q = p + vec2<i32>(heading(5 + 2 * side - select(0, 8, side > 1))) * far;
        if side == 0 && inside(q) && (kind(q) & 32) != 0 {
            // A door, a stair or a lamp hides the wall it is on.
            return vec3<i32>(5, height(p) + i32(l.soil.w), far);
        }
        let s = surface(q);
        if s >= 1 && s <= 8 {
            return vec3<i32>(s, height(q), far);
        }
    }
    return vec3<i32>(0);
}

fn lightest(c: vec3<f32>) -> vec3<f32> {
    return c / max(max(c.x, max(c.y, c.z)), 0.01);
}

// Patches of sun between the shadows of clouds and crowns, in a few steps, drifting slowly. 0 is shade, 1 sun.
fn patch_of_sun(at: vec2<f32>, off: f32, few: f32, steps: f32) -> f32 {
    let q = at + vec2<f32>(l.air.w * 3.0, l.air.w * 1.2);
    // Lines of equal strength follow the grid of such a noise for long stretches. So each grid lies aslant, and no two
    // alike.
    let wide = vec2<f32>(q.x * 0.80 + q.y * 0.60, q.y * 0.80 - q.x * 0.60);
    let fine = vec2<f32>(q.x * 0.92 - q.y * 0.39, q.y * 0.92 + q.x * 0.39);
    let much = billow(wide / vec2<f32>(210.0, 150.0)) * 0.65 + billow(fine / vec2<f32>(70.0, 54.0) + 9.0) * 0.35;
    return clamp(floor((much - few) * 4.33 * steps + off * steps / 6.0 + 0.5), 0.0, steps) / steps;
}

// The sky under floating land: far clouds in whole pixels and few steps, slower than the land when one looks around.
fn beyond(world: vec2<i32>, tint: vec3<f32>) -> vec3<f32> {
    let far = vec2<f32>(world / 2) + vec2<f32>(floor(l.air.w * 5.0), 0.0);
    let puff = billow(far / vec2<f32>(46.0, 17.0)) * 0.6 + billow(far / vec2<f32>(17.0, 8.0)) * 0.28
        + billow(far / vec2<f32>(6.0, 4.0)) * 0.12;
    let much = clamp(floor((puff - 0.42) * 12.0), 0.0, 3.0) / 3.0;
    let color = mix(vec3<f32>(0.36, 0.62, 0.90), vec3<f32>(0.90, 0.95, 1.0), much * 0.8);
    return stained(color, tint / max(max(tint.x, max(tint.y, tint.z)), 1.0), l.air.z, l.hue.x);
}

// Magic in the ground, by a spot of it in pixels: how much of it, and which. Softly from tile to tile; where two meet
// the stronger one has the pixel.
struct Aura {
    much: f32,
    kind: i32,
};
// The spot of the ground that a pixel lies on or stands over, and how high that is. The map has raised ground where it
// is seen, so what is high up may be a hill, or a tree on low land: the tile below it tells.
fn footing(world: vec2<i32>, z: i32) -> vec3<i32> {
    let px = i32(l.spell.x);
    let most = vec2<i32>(textureDimensions(aura)) - 1;
    var y = world.y;
    var high = 0;
    for (var i = 0; i < 3; i++) {
        let tile = clamp(vec2<i32>(floor(vec2<f32>(f32(world.x), f32(y)) / l.spell.x)), vec2<i32>(0), most);
        high = (i32(textureLoad(aura, tile, 0).z) - 128) * px;
        y = world.y + z - high;
    }
    return vec3<i32>(world.x, y, high);
}
fn aura_at(at: vec2<f32>) -> Aura {
    let q = at / l.spell.x - 0.5;
    let b = vec2<i32>(floor(q));
    let f = q - floor(q);
    let most = vec2<i32>(textureDimensions(aura)) - 1;
    let nw = textureLoad(aura, clamp(b, vec2<i32>(0), most), 0).xy;
    let ne = textureLoad(aura, clamp(b + vec2<i32>(1, 0), vec2<i32>(0), most), 0).xy;
    let sw = textureLoad(aura, clamp(b + vec2<i32>(0, 1), vec2<i32>(0), most), 0).xy;
    let se = textureLoad(aura, clamp(b + 1, vec2<i32>(0), most), 0).xy;
    var top = nw;
    if ne.x > top.x { top = ne; }
    if sw.x > top.x { top = sw; }
    if se.x > top.x { top = se; }
    let much = mix(mix(f32(nw.x), f32(ne.x), f.x), mix(f32(sw.x), f32(se.x), f.x), f.y) / 255.0;
    return Aura(much, i32(top.y));
}

// Two noises over each other, for veins to run where it passes the middle.
fn lode(at: vec2<f32>, wide: f32) -> f32 {
    return billow(at / wide) * 0.56 + billow(at / wide * 2.3 + 17.0) * 0.28 + billow(at / wide * 5.1 + 5.0) * 0.16 - 0.5;
}

// What of a magic is drawn on the ground at a pixel, 0 to 1: veins one pixel wide, along which light runs outward, and
// rings. `at` is on the ground, `much` how much magic there is here and a pixel to the east and to the south.
fn written(at: vec2<f32>, much: vec3<f32>, a: vec4<f32>, creeps: f32) -> f32 {
    var out = 0.0;
    if a.x > 0.0 {
        let q = at + vec2<f32>(floor(l.air.w * creeps), 0.0);
        let here = lode(q, a.y) > 0.0;
        let turns = here != (lode(q + vec2<f32>(1.0, 0.0), a.y) > 0.0) || here != (lode(q + vec2<f32>(0.0, 1.0), a.y) > 0.0);
        // They come up here and sink away there, or they would look like lines on a map.
        let up = clamp((billow(at / a.y * 0.8 + 31.0) - 0.62 + a.x * 0.3) * 4.0, 0.0, 1.0);
        if turns && speck(vec2<i32>(at) + 13) < up {
            // Pulses of light, in steps, on their way from the source.
            let beat = fract(much.x * 3.0 + l.air.w * 0.22 + speck(vec2<i32>(at / 64.0)) * 0.3);
            out = select(0.42, select(0.7, 1.0, beat < 0.12), beat < 0.3) * a.x;
        }
    }
    if a.z > 0.0 {
        // Lines of equal strength are rings around the source.
        let r = floor(much * a.z + l.air.w * a.w);
        if (r.x != r.y || r.x != r.z) && speck(vec2<i32>(at)) < 0.8 {
            out = max(out, 0.65);
        }
    }
    return out;
}

// A shade of a magic's color, 0 dark to 1 nearly white.
fn hue_of(color: vec3<f32>, bright: f32) -> vec3<f32> {
    let dark = mix(vec3<f32>(0.11, 0.06, 0.19), color, 0.45);
    return select(mix(color, vec3<f32>(1.0), (bright - 0.6) * 1.4), mix(dark, color, bright / 0.6), bright < 0.6);
}

// How deep in a puddle a pixel of wet ground is, less than 0 beside it. The same hollows fill first and dry last.
fn puddle(at: vec2<f32>, what: i32) -> f32 {
    let hollow = billow(at / vec2<f32>(26.0, 17.0) + 71.0) * 0.75 + billow(at / vec2<f32>(8.0, 6.0)) * 0.25;
    return hollow - 1.0 + l.soil.x * select(0.38, 0.48, what == WET) * l.k.puddles;
}
// So far beside it the ground is wet enough to mirror a little.
const SHORE = 0.14;

struct Seen {
    @location(0) color: vec4<f32>,
    // What spills over into the air around it.
    @location(1) shines: vec4<f32>,
};

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> Seen {
    var shines = vec3<f32>(0.0);
    let p = vec2<i32>(floor(pos.xy));
    let a = textureLoad(paint, p, 0);
    let k = i32(a.w * 255.0 + 0.5);
    let c = textureLoad(rest, p, 0);
    let world = p + l.corner;
    let filled = k != 0;
    let thing = (k & 32) != 0;
    let creature = thing && (k & 31) >= 1 && (k & 63) < AFLOAT;
    let z = i32(c.x * 255.0 + 0.5) + i32(c.y * 255.0 + 0.5) * 256 - 8192;

    var n = vec3<f32>(0.0, 0.0, 1.0);
    var shine = 0.0;
    var polish = 0.0;
    var glow = 0.0;
    if filled {
        let b = textureLoad(normals, p, 0);
        n = normalize(b.xyz * 255.0 - 128.0);
        shine = b.w;
        polish = c.z;
        glow = c.w;
    }

    let what = sort_of(k);
    let metal = thing && shine > 0.65;
    let near_by = nearby(p);
    // The tops of walls and what falls away behind them, without a sky above. Nothing in a room is higher, so nothing
    // throws a shadow there, and all sides lie alike in the light of the room and, but near a wall, none in that of its
    // lamps.
    let above_rooms = what == OUTSIDE && l.hue.w <= 0.0;
    if above_rooms {
        n = vec3<f32>(0.0, 0.0, 1.0);
    }
    var bent = 0.0;
    let straight = n;
    if what >= 1 && what <= 8 && l.k.fine_corners > 0.0 && (near_by.z & BENDS) != 0u {
        let bend = round_corner(p, z, what) * l.k.fine_corners;
        bent = length(bend);
        // It turns, but stays as steep.
        let turned = n.xy + bend;
        n = vec3<f32>(turned * length(n.xy) / max(length(turned), 0.001), n.z);
    }
    // Rain and snow, on what lies under the open sky.
    var pool = false;
    var brim = false;
    var snow = BARE;
    // Ground about a puddle is wet enough to mirror a little.
    var damp = 0.0;
    if filled && l.hue.w > 0.0 && l.soil.x > 0.0 {
        let at = vec2<f32>(world);
        if (HAS & SHORES) != 0u && (what == DAMP || what == WET) {
            let deep_in = puddle(at, what);
            pool = deep_in > 0.0;
            brim = deep_in < 0.018;
            damp = smoothstep(-SHORE, 0.0, deep_in) * smoothstep(0.1, 0.5, l.soil.x); // `mirror::DAMP`
        }
    }
    if (HAS & SNOWS) != 0u && filled && l.hue.w > 0.0 && l.soil.y > 0.0 {
        snow = fallen(p, k, z, n, near_by.z);
    }
    let snowed = (HAS & SNOWS) != 0u && snow.cover > 0.0;
    let level_ground = n.z > 0.93;
    if snowed {
        pool = false;
        damp = 0.0;
        n = snow.n;
    }
    let mirrors = (HAS & WATERS) != 0u && (is_water(what) || damp > 0.0) && !snowed;
    if pool {
        n = vec3<f32>(0.0, 0.0, 1.0);
    }

    // Eyes grow used to the hour: steps follow from how a pixel is lit compared with level ground, and how dark the
    // hour is follows from the color of its light. So night keeps all of a ramp's contrast.
    let level = l.sky.w + l.sun.w * max(l.toward.z, 0.0);
    var tint = l.sky.xyz * l.sky.w + l.sun.xyz * l.sun.w * max(l.toward.z, 0.0);
    let bright = clamp(dot(tint, vec3<f32>(0.3, 0.59, 0.11)) * 2.0 - 1.0, 0.0, 1.0);
    let scale = mix(0.76, 0.97, bright) / max(level, 0.01);
    tint *= select(l.k.cave_light, l.k.night_light + (l.k.day_light - l.k.night_light) * bright, l.hue.w > 0.0);
    let facing = max(dot(n, l.toward.xyz), 0.0);
    // How much a cast shadow takes. It goes with the power of the sun or moon, smoothly and not in steps, so that one
    // has faded out before the other's fades in.
    var dark = 0.0;
    let rock = what >= 1 && what <= 8;
    // Stones of a cliff that lie before its foot or stand out of its top are rock as well.
    let craggy = rock || (what == EDGE && straight.z < 0.9);
    // The less rock looks toward the sun, the less there is for a shadow to take. So none comes or goes at once when the
    // sun turns past a face, nor where a wall bends.
    let takes = select(1.0, smoothstep(0.05, 0.6, min(facing, dot(straight, l.toward.xyz))), craggy);
    let around = textureLoad(soft, p, 0);
    // Around what is looked at only what spills over from there counts, not how it looks itself.
    let seen = VIEWS || (all(p >= l.eye.xy) && all(p < l.eye.xy + l.eye.zw));
    let counts = seen || glow > 0.0 || metal || snowed;
    if filled && counts && !above_rooms && l.on.y != 0 && facing > 0.0 && takes > 0.0 && l.sun.w > 0.02 {
        dark = around.x * takes;
        if craggy {
            // In steps with ragged borders, as all light on rough stone.
            let at = vec2<f32>(world);
            let off = (billow(at / 5.0 + 11.0) - 0.5) * 0.8 + (billow(at / 2.0) - 0.5) * 0.5;
            dark = clamp(floor(dark * 4.0 + 0.5 + off * min(dark * 8.0, 1.0)), 0.0, 4.0) / 4.0;
        }
        dark *= smoothstep(0.0, 0.4, l.sun.w) * min(l.k.shadow_strength, 1.0);
    }
    var light = (l.sky.w + l.sun.w * facing) * scale;
    // Without a sky what lies level is still told from what stands, if only just.
    light *= select(0.74 + 0.26 * max(n.z, 0.0), 1.0, l.hue.w > 0.0);
    // The sun is mirrored by metal, glass and gems alone: what is merely smooth has no light patch from it.
    let sunlit = mirror(n, l.toward.xyz) * min(l.sun.w * 1.6, 1.0) * (1.0 - dark);
    var gleam = select(0.0, sunlit, metal);
    // Shade in corners is for level ground. Rock carries the dark of its own cracks in its picture, and a roof or a
    // slope rises by itself.
    let stair = (snowed && (what == 0 || what == SPAN) && !level_ground) || (what == 0 && straight.z < 0.985);
    var close = 0.0;
    if filled && seen && !thing && n.z > 0.9 && !above_rooms && !rock && !stair && what != MELT {
        close = around.y * l.k.fine_contact;
    }

    var haze = vec3<f32>(0.0);
    var fire = 0.0;
    var fire_tint = vec3<f32>(0.0);
    var fog = 0.0;
    var shimmer = vec3<f32>(0.0);
    if (HAS & LAMPS) != 0u && l.on.x != 0 {
        let bin = p / 32;
        let head = textureLoad(heads, bin, 0).x;
        let start = i32(head >> 8u);
        let count = i32(head & 255u);
        // Where this pixel is in space; the row on the map plus its height is how far south it is.
        var here = vec3<f32>(f32(world.x) + 0.5, f32(world.y + z) + 0.5, f32(z));
        // Of walls and the rock right behind them the spot before the wall, which lies in the wall's own room.
        var before = here.xy;
        var shone = 0.0;
        // The way it lies to a lamp: right behind its top as the wall does, farther off flat.
        var faces = n;
        if count > 0 {
            if filled && (k & 63) == OUTSIDE {
                let edge = brow(p, world);
                if edge.x > 0 {
                    // It is drawn as low as the floor, but goes on from the top of the wall.
                    here = vec3<f32>(here.x, f32(world.y + edge.y) + 0.5, f32(edge.y));
                    before = here.xy + heading(edge.x) * (BEFORE + f32(edge.z));
                    if heading(edge.x).y < 0.0 {
                        // One that looks north lies where it is drawn.
                        before.y -= f32(edge.y);
                    }
                    shone = 1.0 - f32(edge.z) / f32(BROW);
                    faces = normalize(vec3<f32>(heading(edge.x) * shone, 1.0 - 0.7 * shone));
                }
            } else if rock {
                let up = on_wall(p, z, what);
                here = vec3<f32>(here.x, f32(world.y + up) + 0.5, f32(up));
                before = here.xy + heading(what) * BEFORE;
            }
        }
        // How much of a roof this is. The joints between tiles look aside, so what lies beside them says it for them.
        var roof = 0.0;
        if filled && (k & 63) == BUILT && count > 0 {
            let by = normalize(textureLoad(normals, max(p + vec2<i32>(2, -3), vec2<i32>(0)), 0).xyz * 255.0 - 128.0);
            roof = smoothstep(0.46, 0.54, max(n.z, by.z));
        }
        for (var i = 0; i < count; i++) {
            let e = start + i;
            let id = i32(textureLoad(list, vec2<i32>(e % 1024, e / 1024), 0).x);
            let at = vec2<i32>(id % 256 * 3, id / 256);
            let spot = textureLoad(lamps, at, 0);
            let d = spot.xyz - here;
            let far = length(d);
            // The air around the lamp, as seen on the picture.
            let off = vec2<f32>(f32(world.x) + 0.5 - spot.x, f32(world.y) + 0.5 - (spot.y - spot.z));
            let away = 1.0 - length(off) / spot.w * (1.9 / l.k.haze_size);
            // Its square holds many pixels it does not get to.
            if away <= 0.0 && (!filled || far >= spot.w) {
                continue;
            }
            let what = textureLoad(lamps, at + vec2<i32>(1, 0), 0);
            let power = what.w * l.air.x;
            // Walls and what stands about keep its light from here, and from the air before here.
            var free = 1.0;
            let more = textureLoad(lamps, at + vec2<i32>(2, 0), 0);
            // So near no wall is, whichever way one looks.
            if more.y > 0.0 && length(before - spot.xy) / more.y > more.x {
                free -= shade(before - spot.xy, id, more.y) * l.k.lamp_shadow_strength;
            }
            // The mask does not know that a flame that flickers reaches less far.
            if filled && more.z >= 1.0 && far < spot.w && free > 0.0 {
                free *= 1.0 - in_steps(p, 0.8 * thrown_shade(p, z, thing, i32(more.z) - 1, near_by)) * l.k.lamp_shadow_strength;
            }
            if filled && (k & 63) == OUTSIDE {
                free *= shone;
            }
            if free <= 0.0 {
                continue;
            }
            if away > 0.0 {
                let glows = away * away * power * free;
                fog += glows;
                haze += what.xyz * glows;
            }
            if !filled {
                continue;
            }
            if far >= spot.w {
                continue;
            }
            if mirrors && l.k.reflection_lamps > 0.0 {
                shimmer += what.xyz * power * free * flame_in_water(vec2<f32>(world), z, spot, fract(more.z) * 64.0);
            }
            // Falls off fast at first and runs out gently.
            let left = 1.0 - far / spot.w;
            let near = left * (1.0 - l.k.lamp_fall + l.k.lamp_fall * left) * power;
            let to = d / max(far, 0.001);
            let meets = max(dot(faces, to), 0.0);
            var falls = near * free * (0.45 + 0.55 * meets);
            if roof > 0.0 {
                // A roof only has what truly meets it, and nothing of a lamp far down below its eaves. Walls stand, and
                // are lit from the ground before them too.
                free *= 1.0 - roof * (1.0 - smoothstep(-0.75, -0.2, to.z));
                falls = near * free * mix(0.45 + 0.55 * meets, meets, roof);
            }
            fire += falls;
            fire_tint += what.xyz * falls;
            gleam = max(gleam, mirror(n, to) * min(near * 1.5, 1.0) * free);
        }
    }
    // All lamps together make one light, and only that goes in steps: no rings around each, none across another's.
    // Many on one spot make it no brighter than one close by, and keep their color.
    var free = 1.0;
    if filled && l.hue.y > 0.0 {
        // A thing stands on a spot farther down the picture. Walls are drawn on the very tiles that are theirs.
        free = reaches(vec2<f32>(f32(world.x), f32(world.y + select(0, z, thing))) + 0.5);
    }
    // Magic lies on the ground, and on whatever stands there.
    var spell = Aura(0.0, 0);
    var spell_look = vec4<f32>(0.0);
    var ground = vec2<f32>(0.0);
    var above = 0;
    if (HAS & MAGIC) != 0u && filled && l.spell.x > 0.0 {
        let foot = footing(world, z);
        ground = vec2<f32>(foot.xy) + 0.5;
        above = z - foot.z;
        spell = aura_at(ground);
        if spell.much > 0.0 {
            spell_look = spell_at(spell.kind, 0);
        }
    }
    let charm = select(0.0, spell.much * spell_look.w, (HAS & MAGIC) != 0u);
    if !counts && fire + fog + gleam + charm + l.veil.x == 0.0 {
        // Nothing here shines, whatever its color.
        return Seen(vec4<f32>(0.0, 0.0, 0.0, 1.0), vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }
    var off = 0.0;
    let deep = l.hue.z;
    if charm > 0.0 || fire + fog > 0.0 || free < 0.99 || deep > 0.0 || l.veil.x > 0.0 || craggy {
        off = ragged(world, select(3.0, a.z * 6.0, filled && (k & 64) != 0));
    }
    if craggy {
        // Round stones turn away from the light at one height all along a wall, so there its steps wander as well.
        light += off * 0.12;
    }
    let lit = stepped(min(fire * 2.0, 1.0), off);
    if fog > 0.0 {
        haze *= stepped(min(fog, 1.0), off) / fog * l.air.y;
    }
    light += lit * LAMP_LIFT;
    // Beside a flame the blue of the night is no longer seen. Eyes take its light for nearly white, so that colors
    // are what they are by day and only a little warmer.
    let flame = fire_tint / max(fire, 0.001);
    let warm = mix(vec3<f32>(dot(flame, GRAY)), flame, min((0.55 + 0.4 * l.hue.z) * l.k.lamp_color, 1.0));
    tint = mix(tint, warm * 1.1 / max(max(warm.x, max(warm.y, warm.z)), 0.001), lit * 0.85);
    // By day there is little left for a lamp to add. Without this only one of its rings would be told from the ground.
    tint *= 1.0 + DAY_RINGS * lit * bright;
    // The glow of magic in steps, as if the ground itself were a lamp turned low.
    let spelled = stepped(min(charm * 0.9, 1.0), off);
    var spell_tint = vec3<f32>(0.0);
    if charm > 0.0 {
        spell_tint = hue_of(spell_look.xyz, 0.7);
        light += spelled * 0.12;
        let own = spell_tint / max(max(spell_tint.x, max(spell_tint.y, spell_tint.z)), 0.001);
        // By day the sun outshines it.
        tint = mix(tint, own * max(max(tint.x, tint.y), max(tint.z, 0.55)), spelled * mix(0.62, 0.34, bright) * (1.0 - lit * 0.5));
    }
    // Where the sun gets through; elsewhere the land lies in cool dusk.
    var sunny = 1.0;
    var beam = 0.0;
    if filled && deep > 0.0 {
        if l.hue.w > 0.0 {
            if l.k.cloud_shade > 0.0 {
                let patchy = patch_of_sun(vec2<f32>(f32(world.x), f32(world.y + z)), off, mix(0.50, 0.43, bright), select(3.0, 6.0, craggy));
                sunny = 1.0 - (1.0 - patchy) * l.k.cloud_shade;
            }
            beam = sunny * min(l.sun.w, 1.0) * (1.0 - dark);
        } else {
            sunny = 0.0;
        }
        sunny = max(sunny, max(lit, spelled * 0.75));
        if thing {
            // Shapes are modelled harder than the land behind them.
            light = 0.92 + (light - 0.92) * (1.0 + 0.5 * deep);
        }
    }
    // What the light of the hour does not reach has a color of its own.
    if l.shade.w > 0.0 {
        let away = max(dark, (1.0 - sunny) * 0.75) * (1.0 - lit) * l.shade.w;
        tint = mix(tint, l.shade.xyz * max(dot(tint, GRAY), 0.25) / max(dot(l.shade.xyz, GRAY), 0.1), away);
    }
    var hung = vec4<f32>(0.0);
    if (HAS & MAGIC) != 0u && l.veil.x > 0.0 {
        var spot = vec2<f32>(f32(world.x), f32(world.y + z));
        if mirrors {
            // Water throws back what hangs over it, drawn long and broken by its waves.
            spot += vec2<f32>(sin(f32(world.y) * 0.7 + l.air.w * 1.6) * 3.0, 0.0);
        }
        hung = veil(spot, off);
        hung.w *= 1.0 - lit * 0.6;
        light += hung.w * 0.16 * max(n.z, 0.3);
        tint += hung.xyz * hung.w * 0.45;
        sunny = max(sunny, min(hung.w * 1.3, 1.0));
    }
    // What the hour alone does to colors gives way where lamps take over.
    let still = 1.0 - lit * lit * 0.5;

    // For views.wgsl alone: the steps light has moved it, and what shadows and dark rooms leave.
    var moved = 0.0;
    var left_over = vec3<f32>(1.0);
    var sea = Depth(0.0, 9.0, -1, 0.0);

    var color = vec3<f32>(0.051, 0.035, 0.094);
    if !filled && (l.on.z & 1) != 0 {
        color = beyond(world, tint);
    }
    if filled {
        let ramp = i32(a.x * 255.0 + 0.5) + i32(a.y * 255.0 + 0.5) * 256;
        if thing && fog > 0.0 && dot(in_ramp(6.0, ramp), GRAY) < 0.1 {
            // A way into the dark, which is no brighter at its brightest. The glow of the air does not fill it.
            haze = vec3<f32>(0.0);
        }
        var own = a.z * 6.0;
        // What floats on a liquid is not of it, and neither shines nor glows.
        let runs = (HAS & WATERS) != 0u && (is_water(what) || what == MELT || what == FALL) && shine + glow > 0.0;
        if runs {
            sea = depth_at(world, ramp);
            own -= sunk_steps(sea, select(what, WATER, what == FALL));
        }
        if (k & 64) == 0 {
            let ink = textureLoad(palette, vec2<i32>(7, ramp), 0).xyz;
            let soft = clamp(light - 0.7, 0.0, 0.5) * 0.35;
            color = mix(ink, in_ramp(1.0, ramp), soft) * (0.35 + 0.65 * tint) * mix(1.0, 0.75, deep);
        } else {
            // On a bend the border between two steps breaks up instead of running straight down.
            if bent > 0.0 {
                light += (billow(vec2<f32>(world) / 3.0) - 0.5) * min(bent, 0.4) * 0.35;
            }
            var step = band(light);
            var shaded = f32(step < 0.0);
            // Level ground stays readable as the same ground in shade and right under a lamp. Each ring of light takes its
            // share of the way from the one to the other: by day a whole step at once would show one ring and no more.
            var rise = 0.0;
            if n.z > 0.9 && !thing {
                step = clamp(step, -1.0, 1.0);
                if lit > 0.0 {
                    let without = light - lit * LAMP_LIFT;
                    step = clamp(band(without), -1.0, 1.0);
                    rise = clamp(band(without + LAMP_LIFT), -1.0, 1.0) - step;
                    shaded = mix(f32(step < 0.0), f32(step + rise < 0.0), lit);
                }
            }
            if shine > 0.1 && gleam > 0.86 + 0.11 * polish {
                if thing {
                    step += 1.0 + floor(shine * 2.0 + 0.5);
                    shines = in_ramp(6.0, ramp) * shine * 0.5;
                } else if speck(world) < (gleam - 0.8) * 1.6 {
                    // A polished floor glints in loose pixels, never as one bright patch.
                    step += 1.0;
                    shines = in_ramp(5.0, ramp) * shine * 0.15;
                }
            }
            moved = step + rise * lit;
            if runs {
                color = in_sea(own + step, ramp, sea);
            } else {
                color = in_ramp(own + step, ramp);
            }
            if rise > 0.0 {
                var lifted = in_ramp(own + step + rise, ramp);
                if runs {
                    lifted = in_sea(own + step + rise, ramp, sea);
                }
                color = mix(color, lifted, lit);
            }
            // A cliff has many sides, each lit a little less than the next, and all of one turns as the hour goes. So
            // there the color of shade comes by degrees, or whole stones would switch from day to night.
            let shady = select(shaded, floor((1.0 - smoothstep(0.40, 0.78, light)) * 5.0 + 0.5) / 5.0, craggy);
            let shade_tint = mix(vec3<f32>(1.0), mix(vec3<f32>(0.90, 0.84, 1.04), vec3<f32>(0.66, 0.54, 0.92), deep), shady);
            color *= shade_tint;
            color = stained(color, tint, l.air.z * still, l.hue.x * still);
        }
        if pool {
            // The sky lies in it, in still patches, within a dark brim.
            let glint = billow(vec2<f32>(world) / vec2<f32>(15.0, 4.0) + vec2<f32>(l.air.w * 0.25, 5.0));
            let sky = vec3<f32>(0.44, 0.53, 0.68) * (0.75 + 0.25 * floor(glint * 3.2));
            // Through it one sees the ground, dark with wet.
            let above = stained(sky, tint, l.air.z * still, l.hue.x * still);
            let bottom = stained(in_ramp(max(own - 1.0, 0.0), ramp), tint, l.air.z * still, l.hue.x * still) * 0.8;
            color = mix(bottom, above, select(0.65, 0.0, brim));
        } else if l.soil.x > 0.0 && what >= DRY && what != MIRE {
            // Wet ground is darker and deeper in color.
            let wet = mix(vec3<f32>(dot(color, GRAY)), color, 1.25) * 0.72;
            color = mix(color, max(wet, vec3<f32>(0.0)), l.soil.x);
        }
        if snowed {
            // By night and under lamps it never gets lighter than what it lies on would, or it would glare.
            var white = snow_color(snow, world, light - level * scale - lit * 0.32, select(5, 4, bright < 0.25 || lit > 0.3));
            // Nights are blue enough themselves.
            white = mix(vec3<f32>(dot(white, GRAY)), white, 0.45 + 0.55 * bright);
            // Ice shows the dark under it.
            color = mix(white, in_ramp(3.0, ramp), select(0.0, 0.35, snow.ice));
            color = stained(color, tint, l.air.z * still, l.hue.x * still) * (1.0 - 0.12 * lit);
            // There is little left of it that the air before it could brighten.
            haze *= 0.5;
            if !snow.ice && snow.tone == 0.0 && glints(world) {
                let sparks = max(min(l.sun.w, 1.0) * (1.0 - dark) * (0.25 + 0.75 * sunny), lit * 0.5);
                color = mix(color, min(tint * 1.3, vec3<f32>(1.0)), sparks * 0.8);
                shines = tint * sparks * 0.25;
            }
        } else if (HAS & SNOWS) != 0u && snow.under > 0.0 {
            color *= vec3<f32>(0.66, 0.68, 0.80);
        }
        if mirrors {
            color = watered(color, p, z, world, tint, still, ramp, own, sea, (HAS & SHORES) != 0u && !is_water(what), near_by.z, select(max(damp * 0.4, f32(pool)), 1.0, is_water(what)));
            if shimmer.x + shimmer.y + shimmer.z > 0.0 {
                let share = select(damp * 0.5, 1.0, is_water(what) || pool);
                let seen = floor(min(shimmer * l.k.reflection_lamps, vec3<f32>(1.0)) * 4.0 + 0.5) / 4.0 * share;
                color += seen * (vec3<f32>(1.0) - color) * 0.75;
                shines = max(shines, seen * 0.35);
            }
        } else if (HAS & SHORES) != 0u && (thing || what == 0 || what == SPAN) {
            color = standing(color, p, z, k, world, tint, still);
        } else if (HAS & SHORES) != 0u && what == EDGE && !snowed && l.sea.x != 0.0 && (square(min(p + vec2<i32>(0, 2), l.size.xy - 1)).z & LIQUID) != 0u {
            color = washed(color, p, z, world, tint, still);
        }
        if (HAS & MAGIC) != 0u && hung.w > 0.0 {
            // Snow and water show it as it is, other ground only as far as it has anything to show it with.
            let shows = select(select(0.08, 0.28, snowed), 0.20, mirrors);
            color += hung.xyz * hung.w * shows;
            shines += hung.xyz * hung.w * shows * 0.35;
        }
        if l.soil.x > 0.5 && l.sun.w > 1.0 && dark < 0.5 && (max(gleam, sunlit) > 0.90 || pool) && what >= DRY {
            // Lightning runs along everything wet.
            color = mix(color, l.sun.xyz, 0.35 * l.soil.x);
        }
        // Lamps shine into shadows.
        var violet = vec3<f32>(0.50, 0.46, 0.66);
        if l.k.shadow_color != 1.0 {
            violet = max(mix(vec3<f32>(dot(violet, GRAY)), violet, l.k.shadow_color), vec3<f32>(0.0));
        }
        left_over = max(mix(vec3<f32>(1.0), violet, dark * (1.0 - lit * 0.8) * max(l.k.shadow_strength, 1.0)), vec3<f32>(0.0));
        // A corner keeps the light of the sky out, and that of lamps less.
        left_over *= mix(vec3<f32>(1.0), vec3<f32>(0.26, 0.22, 0.38), close * (1.0 - lit * 0.4));
        color *= left_over;
        if deep > 0.0 {
            // The land recedes: darker, duller and toward teal and violet, so that whoever stands on it stands out.
            let back = deep * (1.0 - sunny * 0.72) * select(1.0, 0.45, thing);
            let gray = dot(color, GRAY);
            let dusk = mix(vec3<f32>(gray), color, 0.66) * vec3<f32>(0.62, 0.71, 0.92) + vec3<f32>(0.010, 0.012, 0.035);
            color = mix(color, dusk, back);
            if !thing {
                color *= mix(1.0, 0.90, deep * (1.0 - beam));
            }
            color += color * l.sun.xyz * l.sun.xyz * beam * deep * 0.30;
        }
        if free < 0.99 {
            // Rooms without light of their own show what a lamp shows, and little more than outlines beyond it.
            let much = mix(clamp(stepped(free, off), l.k.unlit_rooms, 1.0), 1.0, min(lit * 1.5, 1.0));
            color *= much;
            left_over *= much;
        }
        // Not up the walls of houses.
        if (HAS & MAGIC) != 0u && charm > 0.02 && !thing && !is_water(what) && n.z > 0.5 && abs(above) < 3 {
            let more = vec3<f32>(
                spell.much,
                aura_at(ground + vec2<f32>(1.0, 0.0)).much,
                aura_at(ground + vec2<f32>(0.0, 1.0)).much,
            );
            let ink = written(ground - 0.5, more, spell_at(spell.kind, 1), spell_at(spell.kind, 2).x);
            // Thinner the farther out: fewer of its pixels, not paler ones.
            let left = clamp(charm * 1.7, 0.0, 1.0);
            if ink > 0.0 && speck(world + 91) < left + 0.12 {
                let line = hue_of(spell_look.xyz, 0.15 + 0.75 * ink * (0.45 + 0.55 * left));
                color = mix(color, line, clamp(0.35 + 0.65 * ink, 0.0, 1.0) * (0.45 + 0.55 * left));
                shines = max(shines, line * ink * left * 0.55);
            }
        }
        if glow > 0.0 {
            // What shines by itself keeps its color in the dark.
            var hot = in_ramp(own + glow, ramp);
            if runs {
                hot = in_sea(own + glow, ramp, sea);
            }
            color = mix(color, hot, min(glow * 1.5, 1.0));
            shines = max(shines, color * min(glow * 1.6, 1.0)) * (1.0 + l.veil.w);
        }
    }
    color = min(color, vec3<f32>(1.0));
    if creature {
        // The glow of the air is around it and not before it, or its own lamp would hide its lines and shade.
        haze = vec3<f32>(0.0);
    }
    color += haze * (vec3<f32>(1.0) - color) * 0.4;
    // The eye rests in the middle.
    let far = (vec2<f32>(p - l.eye.xy) + 0.5) / vec2<f32>(l.eye.zw) - 0.5;
    color *= 1.0 - deep * l.k.dark_corners * smoothstep(0.12, 0.5, dot(far, far));
    if VIEWS {
        var t: Told;
        t.kind = k;
        t.z = z;
        t.n = n;
        t.shine = shine;
        t.polish = polish;
        t.glow = glow;
        t.dark = dark;
        t.light = tint * light * left_over;
        t.moved = moved;
        t.lamps = lightest(flame) * lit;
        t.haze = haze;
        t.free = free;
        t.sea = sea;
        t.snow = snow;
        t.damp = damp;
        t.pool = pool;
        t.brim = brim;
        t.spell = spell_look.xyz * min(charm, 1.0);
        // Nothing of it spills over.
        return Seen(vec4<f32>(view_of(p, t), 1.0), vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }
    return Seen(vec4<f32>(color, 1.0), vec4<f32>(shines + haze * 0.16, 1.0));
}
