// Third pass: small lights and weather over the lit picture, still at its resolution.

struct View {
    corner: vec2<i32>,
    size: vec2<i32>,
    seconds: f32,
    pad: f32,
};
@group(0) @binding(0) var<uniform> view: View;

struct Dot {
    @location(0) at: vec2<i32>,
    // Height of the ground, own height above it.
    @location(1) z: vec2<i32>,
    @location(2) color: vec4<f32>,
    // Width, height, shape, glow. A puff has as its height which one it is, as it is as high as wide. A line has BACK
    // added to them if it goes west or north from its tail.
    @location(3) form: vec4<u32>,
};

const BACK = 128u;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) origin: vec2<i32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) form: vec4<u32>,
};

// Whether it is a line: a streak, whose tail fades, or a flake.
fn is_line(form: vec4<u32>) -> bool {
    return (form.z & 7u) == 2u || (form.z & 7u) == 3u;
}

fn size_of(form: vec4<u32>) -> vec2<i32> {
    if is_line(form) {
        return vec2<i32>(form.xy & vec2<u32>(BACK - 1u));
    }
    return vec2<i32>(select(form.xy, form.xx, (form.z & 7u) == 6u));
}

@vertex
fn vs(@builtin(vertex_index) v: u32, i: Dot) -> Out {
    let size = size_of(i.form);
    // A beam stands on its spot, everything else has its middle there.
    let low = select(size.y / 2, size.y, (i.form.z & 7u) == 4u);
    let place = i.at - vec2<i32>(size.x / 2, low + i.z.y) - view.corner;
    let c = vec2<i32>(i32(v & 1u), i32(v >> 1u));
    let p = vec2<f32>(place + c * size) / vec2<f32>(view.size) * 2.0 - 1.0;
    // A beam rises, so its top is above what stands behind it.
    let rises = select(0, (1 - c.y) * size.y, (i.form.z & 7u) == 4u);
    let depth = (f32((i.z.x + i.z.y + rises) * 16 + 32) + 131072.0) / 1048576.0;
    var out: Out;
    out.pos = vec4<f32>(p.x, -p.y, depth, 1.0);
    out.origin = place;
    out.color = i.color;
    out.form = i.form;
    return out;
}

struct Seen {
    @location(0) color: vec4<f32>,
    // What spills over. Adds to what is there.
    @location(1) shines: vec4<f32>,
};

fn speck(v: i32) -> f32 {
    var h = u32(v) * 374761393u + 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32((h ^ (h >> 16u)) & 255u) / 255.0;
}

// Light that rises: soft to its sides, fading with height, in streaks of a pixel or two that climb at their own pace,
// and in steps like all other light.
fn beam(q: vec2<i32>, size: vec2<i32>) -> f32 {
    let x = f32(q.x - size.x / 2);
    let half = f32(size.x) * 0.5;
    let up = 1.0 - (f32(q.y) + 0.5) / f32(size.y);
    // Narrower toward its end.
    let side = abs(x) / (half * (1.0 - 0.45 * up));
    if side >= 1.0 {
        return 0.0;
    }
    let lane = q.x / 2;
    let own = speck(lane);
    let climbs = fract(up * (1.2 + own) - view.seconds * (0.25 + 0.35 * own) + own * 7.0);
    let streak = 0.62 + 0.38 * smoothstep(0.0, 0.25, climbs) * (1.0 - smoothstep(0.45, 1.0, climbs));
    let ends = (1.0 - up) * (1.0 - up * (0.4 + 0.6 * own));
    let core = (1.0 - side * side) * (1.0 - 0.5 * abs(side));
    // It gathers just above its foot instead of beginning at a hard edge.
    let foot = smoothstep(0.0, 0.16, up + 0.05 * (own - 0.5) - 0.05 * side * side);
    let breath = 0.94 + 0.06 * sin(view.seconds * 1.7);
    // Loose pixels between one step and the next.
    let loose = speck(q.x * 31 + (q.y + i32(view.seconds * 9.0)) * 7919);
    return floor(core * ends * foot * streak * breath * 9.0 + loose) / 9.0;
}

// The shade of a pixel of a fleck, 0 where there is none: no corners, and no two pixels quite alike.
fn fleck(q: vec2<i32>, side: i32, at: vec2<i32>) -> f32 {
    let own = speck(at.x * 31 + at.y * 7919 + i32(view.seconds * 12.0) * 131);
    if side >= 3 && q.x != 1 && q.y != 1 {
        return 0.0;
    }
    if side == 2 && q.x + q.y != 1 && own < 0.5 {
        return 0.0;
    }
    return 0.7 + 0.3 * floor(own * 3.0) * 0.5;
}

// How much of a pixel of a puff there is, and its shade: round lumps leaning on each other, each lit from above and
// the left. All of it goes by the place in the puff and not by the clock, so it holds still as it rises.
fn puff(q: vec2<i32>, side: i32, own: i32, much: f32) -> vec2<f32> {
    let p = (vec2<f32>(q) + 0.5) / f32(side) * 2.0 - 1.0;
    var deep = 0.0;
    var lit = 0.0;
    for (var i = 0; i < 6; i++) {
        let turn = (f32(i) + 0.7 * speck(own * 13 + i)) * 1.2566;
        let far = select(0.42 + 0.14 * speck(own * 29 + i), 0.0, i == 5);
        let r = select(0.32 + 0.16 * speck(own * 53 + i), 0.52, i == 5);
        let d = (p - vec2<f32>(cos(turn), sin(turn)) * far) / r;
        let h = 1.0 - dot(d, d);
        if h > 0.0 && h * r > deep {
            deep = h * r;
            lit = dot(vec3<f32>(d, sqrt(h)), vec3<f32>(-0.4, -0.7, 0.59));
        }
    }
    // It frays from its edges inwards as it thins.
    let grain = speck((q.x - side / 2) * 31 + (q.y - side / 2) * 7919 + own * 131);
    if deep <= (1.0 - much) * 0.3 * (0.35 + 0.65 * grain) {
        return vec2<f32>(0.0);
    }
    return vec2<f32>(0.2 + 0.5 * much, 0.68 + 0.14 * clamp(floor((lit + 0.1 * grain) * 4.0), 0.0, 3.0));
}

// Which pixel of a line this is, from its tail, or -1. There is one in each step along its longer side, so it has no
// gaps however it lies. The same as `DotShape::line`.
fn line(q: vec2<i32>, size: vec2<i32>, back: vec2<bool>) -> i32 {
    let from = select(q, size - 1 - q, back);
    let long = max(size.x, size.y);
    let i = select(from.y, from.x, size.x > size.y);
    let on = i * size / long;
    return select(-1, i, from.x == on.x && from.y == on.y);
}

@fragment
fn fs(in: Out) -> Seen {
    let shape = in.form.z & 7u;
    let emits = f32(in.form.z >> 3u) / 31.0;
    let q = vec2<i32>(floor(in.pos.xy)) - in.origin;
    let size = size_of(in.form);
    var a = in.color.w;
    var color = in.color.xyz;
    if shape == 1u {
        let d = abs(q - size / 2);
        if d.x + d.y > 1 {
            discard;
        }
        if d.x + d.y == 1 {
            a *= 0.35;
        }
    } else if shape == 4u {
        a *= beam(q, size);
        if a <= 0.0 {
            discard;
        }
    } else if shape == 5u {
        let shade = fleck(q, size.x, vec2<i32>(floor(in.pos.xy)) + view.corner);
        if shade <= 0.0 {
            discard;
        }
        color *= shade;
    } else if shape == 6u {
        let own = puff(q, size.x, i32(in.form.y), a);
        if own.x <= 0.0 {
            discard;
        }
        a = own.x;
        color *= own.y;
    } else if is_line(in.form) {
        let i = line(q, size, (in.form.xy & vec2<u32>(BACK)) != vec2<u32>(0u));
        if i < 0 {
            discard;
        }
        if shape == 2u {
            // Its tail fades out behind it.
            a *= ceil(f32(i + 1) / f32(max(size.x, size.y)) * 4.0) / 4.0;
        } else if (i & 1) != 0 {
            color *= 0.78;
        }
    }
    return Seen(
        vec4<f32>(color * a, a * (1.0 - f32(in.form.w) / 255.0)),
        vec4<f32>(color * a * emits, 0.0),
    );
}
