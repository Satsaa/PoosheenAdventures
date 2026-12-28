// Shadows of land, after rays.wgsl and before the light: for each spot of the shadows how much of the sun land keeps from
// it, and how far off that land is. A pass of its own, so that the light can ask for what is around a pixel and blur it,
// and so that a spot may be larger than a pixel.

struct Rays {
    // As in rays.wgsl.
    way: vec4<f32>,
    // Height of the highest pixel of the land, how much paler a shadow is at its farthest, pixels per spot.
    high: vec4<f32>,
};
@group(0) @binding(0) var<uniform> r: Rays;
@group(0) @binding(1) var paint: texture_2d<f32>;
@group(0) @binding(2) var normals: texture_2d<f32>;
@group(0) @binding(3) var rest: texture_2d<f32>;
@group(0) @binding(4) var behind_it: texture_2d<f32>;
@group(0) @binding(5) var tops: texture_2d<u32>;

// As in light.wgsl.
const SQUARE = 8;
const EDGE = 12;
const SPAN = 17;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn square(at: vec2<i32>) -> vec4<u32> {
    return textureLoad(tops, at / SQUARE, 0);
}

fn height_of(c: vec4<f32>) -> i32 {
    return i32(c.x * 255.0 + 0.5) + i32(c.y * 255.0 + 0.5) * 256 - 8192;
}

fn inside(p: vec2<i32>) -> bool {
    return all(p >= vec2<i32>(0)) && all(p < vec2<i32>(textureDimensions(paint)));
}

fn kind(p: vec2<i32>) -> i32 {
    return i32(textureLoad(paint, p, 0).w * 255.0 + 0.5);
}

// How far a pixel of a kind goes on behind what is seen, 0 for ever.
fn far_behind(p: vec2<i32>, k: i32) -> f32 {
    if (k & 32) == 0 && (k & 63) != SPAN {
        return 0.0;
    }
    return textureLoad(behind_it, p, 0).x * 255.0;
}

// How much land stands between a pixel and a light, 0 to 1; things are in the mask, see mask.wgsl. `way` leads there in space (east,
// south, up) and is one pixel long on the picture's larger axis. A pixel is the near end of a stretch of what it
// shows, along the line of sight, and the ray is stopped only where it passes through that stretch: what hangs free
// says how long it is, land has no end.
// room.rs knows how far this looks, and that much is drawn beyond the window. `where_to` is what rays.wgsl
// knows of this. Second in the answer is how far off it is, as a part of how far this looks.
// All of it or nothing, but for rock in the way of rock (`own_rock`): a cliff is rough, and a hard answer would jump from
// stone to stone, at every bend and with the hour. There it counts how far the sun is behind the edge, seen from here.
fn blocked(p: vec2<i32>, z: i32, way: vec3<f32>, most: i32, where_to: u32, own_rock: bool) -> vec2<f32> {
    if where_to == 0u {
        return vec2<f32>(0.0);
    }
    let q = vec3<f32>(f32(p.x) + 0.5, f32(p.y) + 0.5, f32(z));
    let d = vec3<f32>(way.x, way.y - way.z, way.z);
    var much = vec2<f32>(0.0);
    // The square one is in, and the highest there.
    var here = vec2<i32>(-1);
    var top = 0.0;
    // Above all there is nothing is in the way.
    let steps = min(min(most, i32(where_to >> 8u)), i32((r.high.x - f32(z)) / max(way.z, 0.01)) + 1);
    for (var i = i32(where_to & 255u); i <= steps; i++) {
        let s = q + d * f32(i);
        let at = vec2<i32>(floor(s.xy));
        if !inside(at) {
            return much;
        }
        if any(at / SQUARE != here) {
            here = at / SQUARE;
            top = f32(i32(square(at).w) - 8192);
        }
        if top - s.z <= 1.0 && way.z >= 0.0 {
            // Over all there is in this square, so on to its last pixel on the way. A hair's breadth is left at its
            // border, where rounding could put a pixel into the next.
            let corner = vec2<f32>(here * SQUARE);
            let left = select(s.xy - corner, corner + f32(SQUARE) - s.xy, d.xy > vec2<f32>(0.0)) - 0.01;
            let on = left / max(abs(d.xy), vec2<f32>(0.00001));
            i += i32(clamp(min(on.x, on.y), 0.0, 1000.0));
            continue;
        }
        let c = textureLoad(rest, at, 0);
        let over = f32(height_of(c)) - s.z;
        // Less is never in the way. Nor is a pixel with nothing on it, which counts as low as can be.
        if over <= 1.0 || c.w >= 0.5 {
            continue;
        }
        let k = kind(at);
        if (k & 32) != 0 {
            continue;
        }
        // Paler away from what throws it, if that is wished, and always gone where sight ends: a shadow cut off there
        // would end in a straight line across the ground.
        let part = f32(i) / f32(most);
        let left = (1.0 - r.high.y * part) * (1.0 - smoothstep(0.6, 1.0, part));
        if own_rock {
            let here = min((over - 1.0) / (2.5 + 0.35 * f32(i)), 1.0) * left;
            if here > much.x {
                much = vec2<f32>(here, part);
            }
            if much.x >= 1.0 {
                return much;
            }
            continue;
        }
        if over <= 2.5 {
            continue;
        }
        let deep = far_behind(at, k);
        if deep == 0.0 || over < deep + way.z {
            return vec2<f32>(left, part);
        }
    }
    return much;
}

// What light.wgsl asks of the pixel in the middle of a spot to tell whether it lies on the same surface as another: its
// height, and whether it is a thing or nothing at all. With the shadow that is all of a spot that a blurred one follows from:
// see `fs_stirred` in soft.wgsl.
fn seen_of(k: i32, c: vec4<f32>) -> vec2<f32> {
    if k == 0 {
        return vec2<f32>(1.0);
    }
    return vec2<f32>(c.x, c.y + select(0.0, 128.0 / 255.0, (k & 32) != 0));
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let grain = i32(r.high.z);
    let p = vec2<i32>(floor(pos.xy)) * grain + grain / 2;
    if !inside(p) {
        return vec4<f32>(0.0);
    }
    let where_to = square(p).x;
    // Most squares have nothing in the way, and need not be asked what they are, unless somebody keeps what is found.
    if where_to == 0u && grain == 1 {
        return vec4<f32>(0.0);
    }
    let k = kind(p);
    let c = textureLoad(rest, p, 0);
    let seen = seen_of(k, c);
    if where_to == 0u || k == 0 {
        return vec4<f32>(0.0, 0.0, seen);
    }
    let n = normalize(textureLoad(normals, p, 0).xyz * 255.0 - 128.0);
    let what = select(k & 31, 0, (k & 32) != 0);
    // Stones of a cliff that lie before its foot or stand out of its top are rock as well.
    let craggy = (what >= 1 && what <= 8) || (what == EDGE && n.z < 0.9);
    if craggy && dot(n, r.way.xyz) < -0.4 {
        // It looks far enough away from the sun to have none of it, however round its corners are.
        return vec4<f32>(0.0, 0.0, seen);
    }
    let far = blocked(p, height_of(c), r.way.xyz, i32(r.way.w), where_to, craggy);
    return vec4<f32>(far.x, select(0.0, 1.0 - sqrt(far.y), far.x > 0.0), seen);
}
