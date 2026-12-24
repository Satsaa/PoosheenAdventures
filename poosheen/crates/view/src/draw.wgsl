// First pass: pictures from the atlas into the layers of the low-resolution picture. Pixels are copied one to
// one; nothing here samples, scales or mixes.

struct View {
    corner: vec2<i32>,
    size: vec2<i32>,
    seconds: f32,
    // How dark people find it, 0 without lamps: see `Light::dusk`.
    evening: f32,
    // Pixels per tile.
    tile: f32,
};
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var atlas: texture_2d_array<f32>;
@group(0) @binding(2) var strips: texture_2d<i32>;
@group(0) @binding(3) var swaps: texture_2d<u32>;

struct Inst {
    @location(0) at: vec2<i32>,
    // Height of its ground, sorting row from `at.y`.
    @location(1) zs: vec2<i32>,
    @location(2) slot: u32,
    // Seconds ahead in 1/64, and for a thing the highest bit if its light is out; drawing to hold or 0xffff. For a house,
    // which holds still: how much of it is awake, and times 256 when it lights its lamps.
    @location(3) play: vec2<u32>,
    // For ground that sinks or rises (8 in the layer) instead: in `zs.y` the triangles of its tile, times 16 those of the
    // one south of it, times 256 how wet it is; in `play.x` the ramp of foam; and in `misc` how far it is down, and how
    // far drowned, or from 128 on how far its rings have spread.
    // Layer, 1 stands | 2 is a thing | 4 times its surface | 128 ends below, swap low and high.
    @location(4) misc: vec4<u32>,
};

struct Flat {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) origin: vec2<i32>,
    // Page layer, height, sorting row on the picture, layer and flags.
    @location(1) @interpolate(flat) info: vec4<i32>,
    @location(2) @interpolate(flat) swap: u32,
    @location(3) @interpolate(flat) lamps: u32,
    // For ground on its way: pixels down, triangles and wetness, drowned; and where its tile begins.
    @location(4) @interpolate(flat) tide: vec4<i32>,
    @location(5) @interpolate(flat) tile: vec2<i32>,
};

@vertex
fn vs(@builtin(vertex_index) v: u32, i: Inst) -> Flat {
    let row = i32(i.slot / 512u);
    let col = i32(i.slot % 512u) * 2;
    let head = textureLoad(strips, vec2<i32>(col + 1, row), 0);
    let count = max(head.w & 1023, 1);
    let rate = f32(head.w >> 10u) / 256.0;
    var frame = i32(floor((view.seconds + f32(i.play.x & 0x7fffu) / 64.0) * rate)) % count;
    if i.play.y != 0xffffu {
        frame = min(i32(i.play.y), count - 1);
    }
    let rect = textureLoad(strips, vec2<i32>(col + frame * 2, row), 0);
    let more = textureLoad(strips, vec2<i32>(col + frame * 2 + 1, row), 0);
    var place = i.at - more.xy - view.corner;
    let floats = (i.misc.x & 8u) != 0u;
    if floats {
        place.y += i32(i.misc.z);
    }
    let c = vec2<i32>(i32(v & 1u), i32(v >> 1u));
    let p = vec2<f32>(place + c * rect.zw) / vec2<f32>(view.size) * 2.0 - 1.0;
    var out: Flat;
    out.pos = vec4<f32>(p.x, -p.y, 0.5, 1.0);
    out.origin = rect.xy - place;
    out.info = vec4<i32>(
        more.z,
        i.zs.x,
        i.at.y + i.zs.y - view.corner.y,
        i32(i.misc.x) | (i32(i.misc.y) << 8u),
    );
    out.lamps = i.play.x;
    out.swap = i.misc.z | (i.misc.w << 8u);
    out.tide = vec4<i32>(0);
    out.tile = vec2<i32>(0);
    if floats {
        out.swap = 0u;
        out.lamps = 0u;
        out.tide = vec4<i32>(i32(i.misc.z), i.zs.y, i32(i.misc.w), i32(i.play.x));
        let n = i32(view.tile);
        out.tile = vec2<i32>(floor(vec2<f32>(i.at) / view.tile)) * n - view.corner;
    }
    return out;
}

struct Layers {
    @location(0) paint: vec4<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) rest: vec4<f32>,
    // First how far it goes on behind this, 0 for ever. In water mirror.wgsl writes over it.
    @location(3) deep: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

fn grain(p: vec2<i32>) -> f32 {
    var h = u32(p.x) * 374761393u + u32(p.y) * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32((h ^ (h >> 16u)) & 1023u) / 1024.0;
}

// Soft patches so many pixels wide, 0 to 1.
fn patches(p: vec2<i32>, wide: f32) -> f32 {
    let q = vec2<f32>(p) / wide;
    let b = vec2<i32>(floor(q));
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(q));
    let north = mix(grain(b), grain(b + vec2<i32>(1, 0)), f.x);
    let south = mix(grain(b + vec2<i32>(0, 1)), grain(b + vec2<i32>(1, 1)), f.x);
    return mix(north, south, f.y);
}

// Which triangle of a tile of n pixels one belongs to, as a bit.
fn part_of(p: vec2<i32>, n: i32) -> i32 {
    let q = 2 * p + 1 - n;
    if abs(q.y) >= abs(q.x) {
        return select(4, 1, q.y < 0);
    }
    return select(8, 2, q.x > 0);
}

// What becomes of a pixel of ground that sinks or rises: 0 it is not seen, 1 it is as ever, 2 it is wet, 3 the liquid
// stands on it, 4 foam.
fn tide(in: Flat, px: vec2<i32>) -> i32 {
    let n = i32(view.tile);
    let down = in.tide.x;
    let to = px - in.tile;
    let own = to - vec2<i32>(0, down);
    let inside = all(own >= vec2<i32>(0)) && all(own < vec2<i32>(n));
    if !inside {
        // What reaches beyond its tile is only there when all is up.
        return select(0, 1, down == 0 && in.tide.z == 0);
    }
    if (part_of(own, n) & in.tide.y) == 0 {
        return 0;
    }
    // Where it goes under, the bank stands before it.
    if to.y < n {
        if (part_of(to, n) & in.tide.y) == 0 {
            return 0;
        }
    } else if (part_of(to - vec2<i32>(0, n), n) & (in.tide.y >> 4u)) == 0 {
        return 0;
    }
    let world = own + in.tile + view.corner;
    if in.tide.z >= 128 {
        // Rings here and there, one after the other, wider and fainter.
        let age = f32(in.tide.z - 128) / 127.0;
        // They are on the liquid, not on what has sunk in it.
        let next = vec2<i32>(0, select(0, 1, to.y >= n));
        let tile = (in.tile + view.corner) / n + next;
        let at = to - next * n;
        for (var i = 0; i < 2; i++) {
            let seed = tile * 7 + vec2<i32>(i * 31, i * 17);
            let spot = (0.3 + 0.4 * vec2<f32>(grain(seed), grain(seed + 3))) * view.tile;
            if grain(seed + 9) > 0.4 {
                continue;
            }
            let since = age * 1.5 - 0.45 * grain(seed + 5) - 0.05;
            let d = vec2<f32>(at) + 0.5 - floor(spot);
            let far = length(vec2<f32>(d.x, d.y * 1.4));
            let fades = grain(world) > since * 1.1 - 0.2;
            if since > 0.0 && since < 1.0 && abs(far - since * view.tile * 0.3) < 0.55 && fades {
                return 4;
            }
        }
        return 0;
    }
    let rough = 0.66 * patches(world, view.tile * 0.55) + 0.3 * patches(world + 90, view.tile * 0.2) + 0.04 * grain(world);
    // The liquid finds the low places first.
    let under = f32(in.tide.z) / 127.0 * 1.4 - rough;
    if in.tide.z > 0 && under > 0.0 {
        if under < 0.06 {
            return 4;
        }
        return select(0, 3, patches(world + 11, view.tile * 0.12) > (under - 0.06) / 0.3);
    }
    let wet = f32(in.tide.y >> 8u) / 127.0;
    let dries = 0.6 * patches(world + 400, view.tile * 0.6) + 0.32 * patches(world + 7, view.tile * 0.14) + 0.08 * grain(world + 7);
    return select(1, 2, dries < wet * 1.05);
}

@fragment
fn fs(in: Flat) -> Layers {
    let px = vec2<i32>(floor(in.pos.xy));
    let t = in.origin + px;
    var a = textureLoad(atlas, t, in.info.x, 0);
    if a.w == 0.0 {
        discard;
    }
    var b = textureLoad(atlas, t, in.info.x + 1, 0);
    var c = textureLoad(atlas, t, in.info.x + 2, 0);
    let flags = i32(u32(in.info.w) >> 8u);
    if (in.info.w & 8) != 0 {
        let how = tide(in, px);
        if how == 0 {
            discard;
        }
        if how == 4 {
            a = vec4<f32>(f32(in.tide.w & 255) / 255.0, f32(in.tide.w >> 8u) / 255.0, 5.0 / 6.0, 1.0);
            b = vec4<f32>(0.5, 0.5, 1.0, b.w);
        } else {
            a.z = max(a.z - f32(how - 1) / 6.0, 0.0);
        }
    }
    // Things and what hangs free say how deep they are. A pane of a house that may be lit names its glass there, and
    // where it would say how it glows, when it does and how it looks dark: see `tiles::Pane`.
    let free = (flags & 130) != 0;
    let glass = select(u32(c.w * 255.0 + 0.5), 0u, free);
    if glass != 0u {
        let pane = u32(c.z * 255.0 + 0.5);
        let up = in.lamps & 15u;
        let dusk = f32(in.lamps >> 8u) / 200.0;
        if view.evening > dusk && up >= ((pane >> 3u) & 15u) {
            c.z = 1.0;
        } else {
            a.x = f32(glass - 1u) / 255.0;
            a.y = 0.0;
            a.z = f32(pane & 7u) / 6.0;
            c.z = 0.0;
        }
    }
    // A lamp that is out is cold glass, and what is left of a flame is ash.
    if (flags & 2) != 0 && (in.lamps & 0x8000u) != 0u && c.z > 0.0 {
        c.z = 0.0;
        a.z = a.z * 0.25;
    }
    let stands = (flags & 1) != 0;
    if in.swap != 0u {
        let ramp = u32(a.x * 255.0 + 0.5) | (u32(a.y * 255.0 + 0.5) << 8u);
        for (var k = 0; k < 8; k++) {
            let s = textureLoad(swaps, vec2<i32>(k, i32(in.swap)), 0).xy;
            if s.x == ramp + 1u {
                a.x = f32(s.y & 255u) / 255.0;
                a.y = f32(s.y >> 8u) / 255.0;
                break;
            }
        }
    }
    let up = i32(b.w * 255.0 + 0.5);
    let z = in.info.y + up;
    // What is nearer to the viewer along the line of sight is higher, so height is depth. A standing picture is
    // taken as an upright board on its spot: two of them never cut through each other.
    // Things are held a little higher than they are, or tufts and pebbles would eat their feet.
    var key = f32(z * 16);
    if stands {
        key = f32((in.info.y + max(in.info.z - px.y, 0)) * 16 + 56);
    }
    key += f32(in.info.w & 7);
    if (flags & 3) == 2 {
        // What lies on the ground is part of it, however deep it is carved: whoever stands on it stands before it.
        key = min(key, f32(in.info.y * 16 + 15)) + 40.0;
    }
    var out: Layers;
    let solid = a.w > 0.75;
    // Says that something is here, whether it is more than a line, and whether it is a thing or the ground.
    let kind = 128.0 + select(0.0, 64.0, solid) + select(0.0, 32.0, (flags & 2) != 0)
        + f32((flags >> 2) & 31);
    out.paint = vec4<f32>(a.xyz, kind / 255.0);
    out.normal = vec4<f32>(b.xyz, c.x);
    let zz = u32(clamp(z + 8192, 0, 65535));
    out.rest = vec4<f32>(f32(zz & 255u) / 255.0, f32(zz >> 8u) / 255.0, c.y, c.z);
    out.deep = vec4<f32>(select(0.0, max(c.w, 1.0 / 255.0), free), 0.0, 0.0, 0.0);
    out.depth = clamp((key + 131072.0) / 1048576.0, 0.0, 1.0);
    return out;
}
