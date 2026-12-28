// Before the light: how much of the sun is kept from each pixel by what throws shadows, and how much of the sky by
// what stands close to it. Both ask many pixels around, so each is reckoned in a program of its own, which is small:
// cards run it for many more pixels at once than they do the light. Goes with light.wgsl, whose names it uses and which
// decides what becomes of it; here only what cannot count is left out.

// Around what is looked at only what shines counts, not how it looks itself.
fn is_seen(p: vec2<i32>) -> bool {
    return VIEWS || (all(p >= l.eye.xy) && all(p < l.eye.xy + l.eye.zw));
}

// Snow and puddles lie otherwise than what is under them.
fn is_bare() -> bool {
    return l.hue.w <= 0.0 || (l.soil.x <= 0.0 && l.soil.y <= 0.0);
}

// For each spot of four pixels in a square, line by line, which pixels `contact` has to ask: see near.wgsl.
@group(0) @binding(18) var corners: texture_2d<u32>;

// How much of the sun land keeps from each pixel, as `fs_fallen` found it, now or for an earlier picture. It holds the world
// by its pixels, as the mask does, and so does all below.
@group(0) @binding(19) var held_shade: texture_2d<f32>;
// The shadows of land of the last picture, which that followed from.
@group(0) @binding(20) var was: texture_2d<f32>;
// Squares of the mask in which pixels are new, see `Held::land` in held.rs, and all those that `fs_stirred` found.
@group(0) @binding(21) var asked: texture_2d<f32>;
@group(0) @binding(22) var stirred: texture_2d<f32>;
// Side of a square, as in held.rs.
const HELD = 16;
// So far from a pixel its blurred shadow of land follows from what is there, and how wide near.wgsl takes that for.
const FELT = 24;

// The number of the spot of its square that a pixel is in.
fn spot_in(p: vec2<i32>) -> u32 {
    return u32((p.x >> 2u) & 1) + u32((p.y >> 2u) & 1) * 2u;
}

// What gets to the square of a pixel may not get to its own spot.
fn in_spot(p: vec2<i32>) -> vec4<u32> {
    let near = nearby(p);
    let own = near.y >> spot_in(p);
    let none = select(SUN_THINGS, 0u, (own & 1u) != 0u) | select(SUN_LAND, 0u, (own & 16u) != 0u) | select(SUN_LESS, 0u, (own & 256u) != 0u);
    return vec4<u32>(near.xy, near.z & ~none, near.w);
}

// Whether a square of the mask holds a pixel whose shadow of land may be another one than that which is held.
@fragment
fn fs_stirred(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(floor(pos.xy));
    if textureLoad(asked, at, 0).x > 0.0 {
        return vec4<f32>(1.0);
    }
    let most = vec2<i32>(textureDimensions(mask));
    let grain = l.snow.w;
    // Its place in the picture, of which it may lie half outside.
    let first = at * HELD - vec2<i32>(l.sea.zw);
    let p = select(first, first + most * grain, first <= vec2<i32>(-HELD));
    var some = 0u;
    for (var i = 0; i < 4; i++) {
        let q = p + vec2<i32>(i & 1, i >> 1u) * SQUARE;
        if inside(q) {
            some |= nearby(q).z;
        }
    }
    // Where there is none now nobody asks what is held, and no other can come without a change here.
    if (some & SUN_LAND) == 0u {
        return vec4<f32>(0.0);
    }
    let last = min((p + HELD - 1 + FELT) / grain, (l.size - 1) / grain);
    let corner = vec2<i32>(l.sea.zw) / grain;
    let layer = i32(textureNumLayers(mask)) - 1;
    let start = max(p - FELT, vec2<i32>(0)) / grain;
    for (var y = start.y; y <= last.y; y++) {
        for (var x = start.x; x <= last.x; x++) {
            let q = vec2<i32>(x, y);
            let there = q + corner;
            let off = textureLoad(mask, q, layer, 0) - textureLoad(was, select(there, there - most, there >= most), 0);
            if any(abs(off) > vec4<f32>(0.001)) {
                return vec4<f32>(1.0);
            }
        }
    }
    return vec4<f32>(0.0);
}

// Each of those squares, and all others nowhere.
@vertex
fn vs_fallen(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> @builtin(position) vec4<f32> {
    let squares = vec2<i32>(textureDimensions(stirred));
    let at = vec2<i32>(i32(i) % squares.x, i32(i) / squares.x);
    if textureLoad(stirred, at, 0).x <= 0.0 {
        return vec4<f32>(2.0, 2.0, 0.0, 1.0);
    }
    let c = vec2<f32>(at + vec2<i32>(i32(v & 1u), i32(v >> 1u))) / vec2<f32>(squares) * 2.0 - 1.0;
    return vec4<f32>(c.x, -c.y, 0.0, 1.0);
}

// The shadow of land on a pixel. It follows from nothing but the pixel itself and the shadows of land around it, where the
// sun is or not, so it stays for as long as those do.
@fragment
fn fs_fallen(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(mask)) * l.snow.w;
    let at = vec2<i32>(floor(pos.xy)) - vec2<i32>(l.sea.zw);
    let p = select(at, at + size, at < vec2<i32>(0));
    if !inside(p) {
        return vec4<f32>(0.0);
    }
    let near = in_spot(p);
    if (near.z & SUN_LAND) == 0u {
        return vec4<f32>(0.0);
    }
    let k = kind(p);
    if k == 0 {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(land_shade(p, k, near), 0.0, 0.0, 1.0);
}

fn land_shade(p: vec2<i32>, k: i32, near: vec4<u32>) -> f32 {
    let what = sort_of(k);
    var rough = what >= 1 && what <= 8;
    if what == EDGE {
        rough = normalize(textureLoad(normals, p, 0).xyz * 255.0 - 128.0).z < 0.9;
    }
    return in_steps(p, fallen_shade(p, height(p), (k & 32) != 0, rough, near));
}

// Goes to red.
@fragment
fn fs_sun(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    if l.on.y == 0 || l.sun.w <= 0.02 {
        return vec4<f32>(0.0);
    }
    let near = in_spot(p);
    // Nothing is held where a spot of the shadows is a pixel.
    let finds = l.snow.w == 1 && (near.z & SUN_LAND) != 0u;
    var much = 0.0;
    if !finds && (near.z & SUN_LAND) != 0u {
        let size = vec2<i32>(textureDimensions(held_shade));
        let at = p + vec2<i32>(l.sea.zw);
        much = textureLoad(held_shade, select(at, at - size, at >= size), 0).x;
    }
    if much <= 0.0 && !finds && (near.z & SUN_THINGS) == 0u {
        return vec4<f32>(0.0);
    }
    let k = kind(p);
    if k == 0 {
        return vec4<f32>(0.0);
    }
    let thing = (k & 32) != 0;
    let what = sort_of(k);
    let rock = what >= 1 && what <= 8;
    let bare = is_bare();
    let b = textureLoad(normals, p, 0);
    let leans = normalize(b.xyz * 255.0 - 128.0);
    // What looks away from the sun has no light to lose. Rock may look a little further round, see `round_corner`.
    let counts = is_seen(p) || !bare || (thing && b.w > 0.65) || textureLoad(rest, p, 0).w > 0.0;
    if !counts || (dot(leans, l.toward.xyz) <= select(0.0, 0.05, rock) && (bare || rock)) {
        return vec4<f32>(0.0);
    }
    // The darker one counts. Under a whole shadow nothing adds to it.
    if much < 1.0 && (near.z & SUN_THINGS) != 0u {
        much = max(much, in_steps(p, thrown_shade(p, height(p), thing, 0, near)));
    }
    if finds && much < 1.0 {
        much = max(much, land_shade(p, k, near));
    }
    return vec4<f32>(much, 0.0, 0.0, 1.0);
}

// Goes to green.
@fragment
fn fs_sky(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    if l.k.fine_contact <= 0.0 || !is_seen(p) {
        return vec4<f32>(0.0);
    }
    let asks = textureLoad(corners, p / SQUARE + vec2<i32>(0, i32(textureDimensions(corners).y) / 2), 0)[spot_in(p)];
    if asks == 0u {
        return vec4<f32>(0.0);
    }
    let k = kind(p);
    let what = sort_of(k);
    let rock = what >= 1 && what <= 8;
    if k == 0 || (k & 32) != 0 || rock || what == MELT || (what == OUTSIDE && l.hue.w <= 0.0) {
        return vec4<f32>(0.0);
    }
    if is_bare() && normalize(textureLoad(normals, p, 0).xyz * 255.0 - 128.0).z <= 0.9 {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(0.0, contact(p, height(p), asks), 0.0, 1.0);
}
