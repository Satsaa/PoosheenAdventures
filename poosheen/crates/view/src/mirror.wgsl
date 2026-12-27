// Lays what stands at water into it once more, and foam around what stands in it: see mirror.rs. Pixels are copied one
// to one from the atlas, in whole pixels. The answer goes where things say how deep they are, which water never does, and
// water.wgsl reads it there.

struct View {
    corner: vec2<i32>,
    size: vec2<i32>,
    seconds: f32,
    // How dark people find it, 0 without lamps: see `Light::dusk`.
    evening: f32,
    // Pixels per tile, and the highest above water that is still seen in it.
    px: i32,
    tall: i32,
    sway: f32,
    foam: f32,
    // Whether there are puddles.
    wet: i32,
    pad: i32,
};
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var atlas: texture_2d_array<f32>;
@group(0) @binding(2) var strips: texture_2d<i32>;
@group(0) @binding(3) var swaps: texture_2d<u32>;
@group(0) @binding(4) var paint: texture_2d<f32>;
@group(0) @binding(5) var rest: texture_2d<f32>;

const FLIP = 1;
// Something by itself, which says how deep it is where a house says how its panes look.
const THING = 2;
const FOAM = 4;
// As in water.wgsl.
const DRAUGHT = 4;

struct Inst {
    @location(0) at: vec2<i32>,
    // Pixels its foot is above the water, and the height of that. For foam: the height of its own pixels at 0 above it.
    @location(1) zs: vec2<i32>,
    @location(2) slot: u32,
    // As in draw.wgsl.
    @location(3) play: vec2<u32>,
    // The row about which it is turned over, from `at.y`, and which of the above it is.
    @location(4) form: vec2<i32>,
    @location(5) swap: u32,
};

struct Flat {
    @builtin(position) pos: vec4<f32>,
    // Where the pivot is on the picture.
    @location(0) @interpolate(flat) at: vec2<i32>,
    // The drawing on its page, and its pivot in it.
    @location(1) @interpolate(flat) rect: vec4<i32>,
    @location(2) @interpolate(flat) pivot: vec2<i32>,
    // Page layer, rise, height of the water, row of the foot.
    @location(3) @interpolate(flat) info: vec4<i32>,
    @location(4) @interpolate(flat) how: i32,
    @location(5) @interpolate(flat) swap: u32,
    @location(6) @interpolate(flat) lamps: u32,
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
    let at = i.at - view.corner;
    let foot = i.form.x;
    // Left, top, right and bottom from the pivot.
    var start = -more.xy;
    var end = rect.zw - more.xy;
    let wide = i32(ceil(view.sway * 0.5));
    if (i.form.y & FOAM) != 0 {
        start -= vec2<i32>(3, 2);
        end += vec2<i32>(3, 2);
    } else {
        if (i.form.y & FLIP) != 0 {
            let top = 2 * foot - end.y + 1;
            end.y = 2 * foot - start.y + 1;
            start.y = top;
        }
        start += vec2<i32>(-wide, 2 * i.zs.x);
        end += vec2<i32>(wide, 2 * i.zs.x);
    }
    let c = vec2<i32>(i32(v & 1u), i32(v >> 1u));
    let p = vec2<f32>(at + start + c * (end - start)) / vec2<f32>(view.size) * 2.0 - 1.0;
    var out: Flat;
    out.pos = vec4<f32>(p.x, -p.y, 0.5, 1.0);
    out.at = at;
    out.rect = rect;
    out.pivot = more.xy;
    out.info = vec4<i32>(more.z, i.zs.x, i.zs.y, foot);
    out.how = i.form.y;
    out.swap = i.swap;
    out.lamps = i.play.x;
    return out;
}

// Both as in light.wgsl.
fn speck(p: vec2<i32>) -> f32 {
    var h = u32(p.x) * 374761393u + u32(p.y) * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32((h ^ (h >> 16u)) & 255u) / 255.0;
}

fn billow(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(p));
    return mix(
        mix(speck(i), speck(i + vec2<i32>(1, 0)), f.x),
        mix(speck(i + vec2<i32>(0, 1)), speck(i + vec2<i32>(1, 1)), f.x),
        f.y,
    );
}

fn height(p: vec2<i32>) -> i32 {
    let r = textureLoad(rest, p, 0);
    return i32(r.x * 255.0 + 0.5) + i32(r.y * 255.0 + 0.5) * 256 - 8192;
}

// How stirred up the water is by what comes out of it close by: 1 right at it, less a bit farther out.
fn ring(in: Flat, p: vec2<i32>) -> f32 {
    let world = p + view.corner;
    let swell = 1.5 + 0.5 * sin(view.seconds * 1.7 + speck(world / 24) * 6.3);
    let wide = min(swell * view.foam, 2.6);
    var best = 9.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -3; x <= 3; x++) {
            let t = p - in.at + in.pivot + vec2<i32>(x, y);
            if t.x < 0 || t.y < 0 || t.x >= in.rect.z || t.y >= in.rect.w {
                continue;
            }
            // Its own heights say where it passes through the water. A hull bulges over the line, so a little above it counts.
            let high = i32(textureLoad(atlas, in.rect.xy + t, in.info.x + 1, 0).w * 255.0 + 0.5);
            let above = high + in.info.y;
            if above < -2 || above > view.px / 5 || textureLoad(atlas, in.rect.xy + t, in.info.x, 0).w == 0.0 {
                continue;
            }
            // The line is on the ground, which may be hidden behind what rises before it. Seen slantwise, a ring is an
            // oval.
            best = min(best, length(vec2<f32>(f32(x), f32(y + above) * 1.3)));
        }
    }
    return select(select(0.0, 0.5, best <= wide + 1.0), 1.0, best <= wide);
}

struct Laid {
    // Low byte of the ramp; its high bits and how it glows; its step and how high it is; foam.
    @location(0) image: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs(in: Flat) -> Laid {
    let p = vec2<i32>(floor(in.pos.xy));
    // Only water shows anything, and only what stands over that very water.
    let k = i32(textureLoad(paint, p, 0).w * 255.0 + 0.5);
    let what = k & 31;
    let water = what == 9 || what == 18;
    let damp = view.wet != 0 && (what == 14 || what == 15);
    let z = height(p);
    let pile = (k & 63) == 17;
    if (k & 32) != 0 || pile || what == 19 {
        // Of what stands in the water, only that which is under it. Of what floats (48) nothing is.
        let line = in.info.z + select(DRAUGHT, -(view.px * 9) / 25, pile);
        if (k & 63) == 48 || (in.how & FOAM) != 0 || z > line {
            discard;
        }
    } else if !(water || damp) || z - ((z % view.px) + view.px) % view.px != in.info.z {
        discard;
    }
    if (in.how & FOAM) != 0 {
        var line = 0.0;
        if water {
            line = ring(in, p);
        }
        return Laid(vec4<f32>(0.0, 0.0, 0.0, line), 0.5);
    }
    var side = 0;
    if !damp {
        // Whole rows of it shift as two swells go by, toward the viewer and away. All of a row goes the same way at once:
        // if that hung on where along the row one is, pixels would be doubled and dropped.
        let row = f32(p.y + view.corner.y);
        let near = billow(vec2<f32>(0.0, row / 9.0 - view.seconds * 0.7));
        let away = billow(vec2<f32>(7.0, row / 14.0 + view.seconds * 0.4));
        side = i32(round((near * 0.7 + away * 0.3 - 0.5) * view.sway));
    }
    let row = p.y - in.at.y - 2 * in.info.y;
    let turned = (in.how & FLIP) != 0;
    let own = vec2<i32>(p.x + side - in.at.x, select(row, 2 * in.info.w - row, turned));
    let t = own + in.pivot;
    if t.x < 0 || t.y < 0 || t.x >= in.rect.z || t.y >= in.rect.w {
        discard;
    }
    var a = textureLoad(atlas, in.rect.xy + t, in.info.x, 0);
    if a.w == 0.0 {
        discard;
    }
    let high = i32(textureLoad(atlas, in.rect.xy + t, in.info.x + 1, 0).w * 255.0 + 0.5);
    let up = in.info.y + select(high, in.info.w - own.y, turned);
    // Puddles lie between stones and tufts, which are no more than rough ground.
    if up < select(1, 5, damp) || up > view.tall {
        discard;
    }
    // What it shines like, as in draw.wgsl.
    let c = textureLoad(atlas, in.rect.xy + t, in.info.x + 2, 0);
    let thing = (in.how & THING) != 0;
    var glow = c.z;
    let glass = select(u32(c.w * 255.0 + 0.5), 0u, thing);
    if glass != 0u {
        let pane = u32(c.z * 255.0 + 0.5);
        if view.evening > f32(in.lamps >> 8u) / 200.0 && (in.lamps & 15u) >= ((pane >> 3u) & 15u) {
            glow = 1.0;
        } else {
            a.x = f32(glass - 1u) / 255.0;
            a.y = 0.0;
            a.z = f32(pane & 7u) / 6.0;
            glow = 0.0;
        }
    }
    if thing && (in.lamps & 0x8000u) != 0u && glow > 0.0 {
        glow = 0.0;
        a.z = a.z * 0.25;
    }
    var ramp = u32(a.x * 255.0 + 0.5) | (u32(a.y * 255.0 + 0.5) << 8u);
    if in.swap != 0u {
        for (var i = 0; i < 8; i++) {
            let s = textureLoad(swaps, vec2<i32>(i, i32(in.swap)), 0).xy;
            if s.x == ramp + 1u {
                ramp = s.y;
                break;
            }
        }
    }
    // Lines are the darkest there is.
    let step = select(0u, u32(clamp(a.z * 6.0 - 0.5, 0.0, 6.0)), a.w > 0.75);
    let share = u32(clamp(ceil(f32(up) / f32(view.tall) * 31.0), 1.0, 31.0));
    let more = (((ramp >> 8u) & 7u) << 5u) | u32(glow * 31.0 + 0.5);
    var out: Laid;
    out.image = vec4<f32>(f32(ramp & 255u), f32(more), f32((step << 5u) | share), 0.0) / 255.0;
    // The water looks up: what is lowest hides the rest.
    out.depth = 1.0 - f32(up) / 1024.0;
    return out;
}
