// Snow on the layers, before they are lit. How much of it a place has is said by the sheet that snow.rs makes; this
// lays it down pixel by pixel: patches with an edge while it is thin, drifts when it is deep, caps on what stands
// about. Everything follows from the pixel of the world or from what is drawn there, so nothing crawls or flickers.
// It follows light.wgsl in one program and uses what is there.

@group(0) @binding(14) var fallen_snow: texture_2d<f32>;
@group(0) @binding(17) var smooth_snow: sampler;

struct Fallen {
    // How far the snow here is above what it takes to cover the spot. Nothing lies where it is 0 or less.
    cover: f32,
    // The way its own surface looks.
    n: vec3<f32>,
    // Steps to add to its tone.
    tone: f32,
    // Ice on water rather than snow.
    ice: bool,
    // How much darker bare ground is, right below the edge of a patch.
    under: f32,
    // How much darker it is than all that, however brightly it is lit: the rows of a roof.
    rows: f32,
};

const BARE = Fallen(0.0, vec3<f32>(0.0, 0.0, 1.0), 0.0, false, 0.0, 0.0);

// From deep blue shade to the white of a glint. 4 lies level in daylight.
fn snow_tone(i: i32) -> vec3<f32> {
    var c = array<vec3<f32>, 7>(
        vec3<f32>(0.23, 0.27, 0.50), vec3<f32>(0.33, 0.40, 0.66), vec3<f32>(0.47, 0.56, 0.80),
        vec3<f32>(0.57, 0.66, 0.87), vec3<f32>(0.67, 0.76, 0.92), vec3<f32>(0.79, 0.86, 0.96),
        vec3<f32>(1.0, 1.0, 1.0),
    );
    return c[clamp(i, 0, 6)];
}

// Pixels of the picture for one of 32 to a tile. The map has its own.
fn grain() -> f32 {
    return select(l.soil.w / 32.0, 1.0, l.soil.w < 8.0);
}

// How much lies on the ground here, up to twice what fell, and how much on what stands there.
fn lies(world: vec2<i32>) -> vec2<f32> {
    if l.snow.z == 0 {
        return vec2<f32>(l.soil.y) * l.k.snow_amount;
    }
    // The sampler mixes the four spots around.
    let q = (vec2<f32>(world - l.snow.xy) + 0.5) / f32(l.snow.z) / vec2<f32>(textureDimensions(fallen_snow));
    return textureSampleLevel(fallen_snow, smooth_snow, q, 0.0).xy * vec2<f32>(2.0, 1.0) * l.k.snow_amount;
}

// How much snow it takes to cover a spot of open ground, 0.05 to 0.95: long low drifts along the wind. Where it is `most` or
// more anyway, that is all it says: any number from there up to what it is.
fn needs(world: vec2<i32>, most: f32) -> f32 {
    let at = vec2<f32>(world) / grain();
    let q = vec2<f32>(at.x * 0.95 + at.y * 0.4, at.y * 1.2 - at.x * 0.3);
    if most <= 0.05 {
        return 0.05;
    }
    let much = billow(q / vec2<f32>(46.0, 31.0) + 23.0) * 0.64;
    let least = 0.05 + 0.90 * smoothstep(0.2, 0.8, much);
    if least >= most {
        return least;
    }
    return 0.05 + 0.90 * smoothstep(0.2, 0.8, much + billow(q / vec2<f32>(15.0, 11.0) + 5.0) * 0.36);
}
// It changes by no more than this from a pixel to the one above, for one of 32 to a tile.
const DRIFTS = 0.27;

// What snow does on a pixel: the ground (0), a face of rock (1), a roof or the like (2), a thing (3), water (4),
// or nothing (5).
fn lie_of(k: i32, up: f32) -> i32 {
    let s = sort_of(k);
    if k == 0 {
        return 5;
    }
    if (k & 32) != 0 {
        return 3;
    }
    if s >= 1 && s <= 8 {
        return 1;
    }
    // Bog and molten rock are too warm.
    if s == OUTSIDE || s == MELT || s == MIRE {
        return 5;
    }
    if is_water(s) {
        return 4;
    }
    // Turf that hangs over a cliff and stones before its foot are no roofs: on what is steep of them snow lies as on rock,
    // and no ice hangs there.
    if s == EDGE {
        return select(1, 0, up > 0.93);
    }
    // Tiles on a gentle roof look up nearly as much as a level one does.
    return select(2, 0, (s >= DRY && s != SPAN) || up > select(0.93, 0.985, s == 0));
}

// Whether something was built here, a roof or a deck: it lies over the ground and has snow of its own.
fn is_built(k: i32) -> bool {
    return (k & 32) == 0 && ((k & 31) == BUILT || (k & 31) == SPAN);
}

// Where the snow of a pixel has its pattern from. What was built takes it from the spot of the map it is over, and from
// another part of it: else a patch would run on from the ground to the roof that hides the rest of it.
fn pattern(p: vec2<i32>, k: i32) -> vec2<i32> {
    let world = p + l.corner;
    return select(world, world + vec2<i32>(1709, 2903 + height(p)), is_built(k));
}

// How the picture jumps from a pixel to the one at `way` from it: 1 down to what lies behind or below, -1 up to
// something built that hides what is here, 0 where it goes on.
fn jump(p: vec2<i32>, z: i32, k: i32, way: vec2<i32>) -> i32 {
    let q = p + way;
    if !inside(q) {
        return 0;
    }
    let other = kind(q);
    if other == 0 || (other & 32) != 0 || !(is_built(k) || is_built(other)) {
        return 0;
    }
    let down = z - height(q);
    let least = i32(6.0 * grain());
    if is_built(k) && down >= least {
        return 1;
    }
    return select(0, -1, is_built(other) && down <= -least);
}

fn normal_at(p: vec2<i32>) -> vec3<f32> {
    return normalize(textureLoad(normals, p, 0).xyz * 255.0 - 128.0);
}

// Whether a pixel of a building or the like is of a wall rather than a roof. Both are drawn leaning back, so only
// heights tell them apart: up a wall every pixel of the picture is one higher. Posts below a deck have no height
// at all, though they face the viewer.
fn upright(p: vec2<i32>, n: vec3<f32>) -> bool {
    let z = height(p);
    var same = 0;
    var up = 0;
    for (var i = 0; i < 4; i++) {
        // Four and eight pixels up and down: boards and sills stand out a little.
        let far = (i & 1) * 4 + 4;
        let way = 1 - (i & 2);
        let q = p - vec2<i32>(0, way * far);
        // What is left to ask cannot make it one any more.
        if up + 4 - i < 2 && same + 4 - i < 3 {
            return false;
        }
        if !inside(q) {
            continue;
        }
        let k = kind(q);
        if (k & 32) != 0 || k == 0 {
            continue;
        }
        let rise = (height(q) - z) * way;
        let more = rise - far;
        // One may be chance: the board below its eaves is as far down as a wall.
        up += select(0, 1, more >= 0 && more <= 1);
        same += select(0, 1, rise == 0);
        if up > 1 {
            return true;
        }
    }
    // A ridge is level too, but not so far, and so is a slope that looks aside, whose tiles have ends that do not.
    return same > 2 && roof_normal(p, n).y > 0.6;
}

// How a roof lies, without the edges of its shingles.
fn roof_normal(p: vec2<i32>, n: vec3<f32>) -> vec3<f32> {
    var sum = n;
    for (var i = -2; i <= 2; i++) {
        let q = p + vec2<i32>(i, i * 2);
        if i != 0 && inside(q) && lie_of(kind(q), 0.0) == 2 {
            sum += normal_at(q);
        }
    }
    return normalize(sum);
}

// The cover of a pixel of open ground that has `here`, see `cover_of`.
fn on_ground(p: vec2<i32>, world: vec2<i32>, here: f32, exact: bool) -> f32 {
    let c = here * 1.15 - needs(world, select(here * 1.15, 9.0, exact));
    if c <= 0.0 {
        return c;
    }
    let r = textureLoad(rest, p, 0);
    if r.w > 0.02 {
        return 0.0;
    }
    // Tufts and stones look out of thin snow, and wear caps in deep.
    let tier = max(i32(l.soil.w), 1);
    let z = i32(r.x * 255.0 + 0.5) + i32(r.y * 255.0 + 0.5) * 256 - 8192;
    let up = (z % tier + tier) % tier;
    if up > 1 && up < 14 {
        // Never so bare that the ground beside it would count as such, see DRIFTS.
        return min(c, max(here * 0.9 - 0.35 - 0.8 * (1.0 - normal_at(p).z), -0.2));
    }
    return c;
}

// The cover of one pixel. Whatever is bare is 0 or less, and how much less matters only if it is to be `exact`. `near` is what
// `nearby` knows, third.
fn cover_of(p: vec2<i32>, much: vec2<f32>, exact: bool, near: u32) -> f32 {
    if !inside(p) {
        return 1.0;
    }
    if (near & PLAIN) != 0u {
        return on_ground(p, p + l.corner, much.x, exact);
    }
    return cover_with(p, kind(p), much, exact);
}

// The same for one inside, of a known kind.
fn cover_with(p: vec2<i32>, k: i32, much: vec2<f32>, exact: bool) -> f32 {
    let s = sort_of(k);
    var n = vec3<f32>(0.0, 0.0, 1.0);
    // Of anything else it does not matter here.
    if (k & 32) == 0 && (s == EDGE || s == 0 || s == SPAN) {
        n = normal_at(p);
    }
    let lie = lie_of(k, n.z);
    if lie == 5 {
        return 0.0;
    }
    if lie == 0 {
        // A bridge is as flat as snowy ground, but what the map has there is the water below it.
        return on_ground(p, pattern(p, k), select(much.x, max(much.x, much.y * 0.8), s == 0 || s == SPAN), exact);
    }
    if lie == 4 {
        let c = much.x * 1.2 - 0.15 - needs(p + l.corner, (much.x * 1.2 - 0.15) / 0.75) * 0.75;
        return select(c, 0.0, c > 0.0 && textureLoad(rest, p, 0).w > 0.02);
    }
    if lie == 2 {
        let most = (much.y * 1.3 - 0.1) / 0.72;
        let c = (most - needs(pattern(p, k), select(most, 9.0, exact))) * 0.72;
        if c > 0.0 && textureLoad(rest, p, 0).w > 0.02 {
            return -0.01;
        }
        return select(c, 0.0, c > 0.0 && upright(p, n));
    }
    var stays = much.y;
    if lie == 1 {
        // However deep it is: a face white all over could not be told from the ground.
        stays = min(much.x, 1.0) * 0.05;
    } else if (k & 31) > OUTSIDE {
        stays *= f32(31 - (k & 31)) / 15.0;
    } else if (k & 31) > 0 {
        // Somebody alive.
        stays *= f32(16 - (k & 31)) / 15.0;
    }
    // Outlines stay, or neither things nor cliffs could be told from the ground.
    if stays < 0.06 || (k & 64) == 0 || textureLoad(rest, p, 0).w > 0.02 {
        return 0.0;
    }
    // Caps: only faces that look up, more of them the deeper it is. Leaves and fur are rough, so the look around
    // a pixel counts too, or snow on them were noise.
    // On a wall a pixel counts no more than those around it: earth and rock are full of ledges a pixel high.
    var many = select(2.0, 1.0, lie == 1);
    var up = normal_at(p).z * many;
    let least = mix(1.0, select(0.50, 0.48, lie == 1), stays);
    // However those around it look, it is too steep.
    if up + 4.0 <= least * (many + 4.0) && up <= least * many {
        return 0.0;
    }
    for (var i = 0; i < 4; i++) {
        let q = p + vec2<i32>((i & 1) * 4 - 2, (i >> 1u) * 4 - 2);
        if inside(q) && lie_of(kind(q), 1.0) == lie {
            up += normal_at(q).z;
            many += 1.0;
        }
    }
    let c = up / many - least;
    // The last snow is on a wall only where it is on the ground, or it were flecks.
    return select(c, min(c, much.x * 1.15 - needs(p + l.corner, much.x * 1.15)), lie == 1);
}

// Ice that hangs from a snowy edge over this pixel of a wall.
fn icicle(p: vec2<i32>, z: i32, much: vec2<f32>) -> f32 {
    let world = p + l.corner;
    let own = speck(vec2<i32>(world.x, 77));
    let long = i32(own * own * 7.0 * grain() * clamp(much.y * 1.5, 0.0, 1.0));
    for (var i = 1; i <= long; i++) {
        let q = p - vec2<i32>(0, i);
        if !inside(q) {
            return 0.0;
        }
        // The edge stands before the wall, so on the same line of sight it is higher than the wall goes on.
        if height(q) - z - i >= 2 {
            let k = kind(q);
            return select(0.0, 1.0, (k & 32) == 0 && lie_of(k, 0.0) == 2 && cover_of(q - vec2<i32>(0, 2), much, false, 0u) > 0.0);
        }
    }
    return 0.0;
}

// Whether the ground breaks off here: rock begins within two pixels, and goes down. Single stones stand out of it, so
// that is asked a little further on.
fn brink(p: vec2<i32>, z: i32) -> bool {
    for (var i = 0; i < 4; i++) {
        let way = (i & 2) - 1;
        let q = p + select(vec2<i32>(way * 2, 0), vec2<i32>(0, way * 2), (i & 1) == 0);
        let k = kind(q);
        if inside(q) && (k & 32) == 0 && (k & 31) >= 1 && (k & 31) <= 8 {
            let on = q + (q - p) * 3;
            if inside(on) && height(on) < z - 2 {
                return true;
            }
        }
    }
    return false;
}

// Whether the edge of a shingle is seen under the snow of a roof here. Their rows lie level, so the height of a pixel
// says which row it is of, whichever way the roof looks. In places they are drifted over.
fn course(z: i32, world: vec2<i32>, aside: bool) -> bool {
    let wide = max(i32(8.0 * grain()), 4);
    let row = (z + 64 * wide) / wide;
    let half = wide / 2;
    let along = select(world.x, world.y, aside) + (row & 1) * half;
    let off = f32(abs((along % wide + wide) % wide - half)) / f32(half);
    let at = vec2<f32>(world) / grain();
    return (z + 64 * wide) % wide == i32(off * off * f32(wide) * 0.4)
        && billow(at / vec2<f32>(27.0, 19.0) + 7.0) > 0.36;
}

fn fallen(p: vec2<i32>, k: i32, z: i32, n: vec3<f32>, near: u32) -> Fallen {
    let world = p + l.corner;
    let much = lies(world);
    // Less covers nothing at all, see `cover_of`.
    if much.x < 0.043 && much.y < 0.054 {
        return BARE;
    }
    let lie = lie_of(k, n.z);
    if lie == 5 {
        return BARE;
    }
    var c = 0.0;
    if (near & PLAIN) != 0u {
        c = on_ground(p, world, much.x, false);
    } else {
        c = cover_with(p, k, much, false);
    }
    if c <= 0.0 {
        if lie == 2 && much.y > 0.35 && (c == 0.0 || upright(p, n)) && icicle(p, z, much) > 0.0 {
            return Fallen(0.2, vec3<f32>(0.0, 0.5, 0.86), 0.0, true, 0.0, 0.0);
        }
        // The edge of a patch throws a line of shade on what is below it.
        var out = BARE;
        let far = (near & PLAIN) != 0u && c * grain() < -DRIFTS;
        if (k & 64) != 0 && !far && cover_of(p - vec2<i32>(0, 1), much, false, near) > 0.0 {
            out.under = 1.0;
        }
        return out;
    }
    let south = cover_of(p + vec2<i32>(0, 1), much, lie == 0 || lie == 2, near);
    if lie == 1 || lie == 3 {
        // Soft over whatever is under it, and thick at its lower edge.
        let soft = normalize(mix(n, vec3<f32>(0.0, 0.0, 1.0), 0.4));
        let own = select(0.0, -1.0, lie == 1);
        return Fallen(c, soft, select(own, -2.0, south <= 0.0), false, 0.0, 0.0);
    }
    if lie == 4 {
        return Fallen(c, vec3<f32>(0.0, 0.0, 1.0), select(0.0, 1.0, south <= 0.0), true, 0.0, 0.0);
    }
    // Its surface: round at the edges, and low drifts within.
    let east = cover_of(p + vec2<i32>(1, 0), much, true, near);
    let slope = vec2<f32>(c - east, c - south);
    let steep = mix(9.0, 3.0, smoothstep(0.04, 0.25, c)) * grain();
    var way = normalize(vec3<f32>(clamp(slope * steep, vec2<f32>(-0.7), vec2<f32>(0.7)), 1.0));
    var tone = 0.0;
    var rows = 0.0;
    if lie == 2 {
        let roof = roof_normal(p, n);
        way = normalize(way * 0.3 + roof);
        // Sides that look away from the viewer are a step darker, or a white house were one flat sheet.
        tone = select(1.0, -1.0, roof.y < 0.25);
        // What it is covered with shows through, course by course, as nothing does on the ground.
        if course(z, world, abs(roof.x) > roof.y) {
            rows = 1.0;
        }
    }
    // A roof stands out from the snow behind it by a light rim, a dark lip and the shade beside it.
    let houses = (near & HOUSES) != 0u;
    var below = 0;
    var above = 0;
    var west = 0;
    var aside = 0;
    if houses {
        below = jump(p, z, k, vec2<i32>(0, 1));
        above = jump(p, z, k, vec2<i32>(0, -1));
        west = jump(p, z, k, vec2<i32>(-1, 0));
        aside = jump(p, z, k, vec2<i32>(1, 0));
    }
    if min(min(below, above), min(west, aside)) < 0 {
        return Fallen(c, way, -3.0, false, 0.0, rows);
    }
    if below > 0 {
        return Fallen(c, way, -2.0, false, 0.0, rows);
    }
    if above > 0 {
        return Fallen(c, way, 1.0, false, 0.0, rows);
    }
    if max(west, aside) > 0 {
        tone -= 1.0;
    } else if houses && jump(p, z, k, vec2<i32>(0, 2)) < 0 {
        tone -= 1.0;
    }
    if south <= 0.0 || (lie == 0 && (near & BANKS) != 0u && brink(p, z)) {
        // Where a cliff begins has to be seen however deep it lies.
        tone -= 2.0;
    } else if cover_of(p + vec2<i32>(0, 2), much, false, near) <= 0.0 && c > 0.05 {
        tone -= 1.0;
    }
    return Fallen(c, way, tone, false, 0.0, rows);
}

// Its color before the hour tints it. `more` is how much brighter it is lit than level ground, `most` the lightest
// it gets.
fn snow_color(f: Fallen, world: vec2<i32>, more: f32, most: i32) -> vec3<f32> {
    var step = 4.0 + floor(clamp(more * 7.0, -3.0, 2.0) + 0.5) + f.tone;
    // The wind has drawn short lines here and there.
    let at = vec2<f32>(world) / grain();
    if f.tone == 0.0 && !f.ice && billow(at / vec2<f32>(13.0, 1.7) + 61.0) > 0.86 {
        step -= 1.0;
    }
    return snow_tone(min(i32(step), most) - i32(f.rows));
}

// Single crystals that catch the light, one after another.
fn glints(world: vec2<i32>) -> bool {
    let own = speck(world + vec2<i32>(311, 97));
    return own > 1.0 - 0.006 * l.k.snow_glints && speck(world.yx) > 0.6 && sin(l.air.w * 1.1 + speck(world * 3) * 6.28) > 0.55;
}
