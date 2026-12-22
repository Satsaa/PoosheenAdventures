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
    // Width, height, shape, glow.
    @location(3) form: vec4<u32>,
};
struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) origin: vec2<i32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) form: vec4<u32>,
};

@vertex
fn vs(@builtin(vertex_index) v: u32, i: Dot) -> Out {
    let size = vec2<i32>(i.form.xy);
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
    let core = 1.0 - side * side;
    let breath = 0.94 + 0.06 * sin(view.seconds * 1.7);
    return floor(core * ends * streak * breath * 9.0 + 0.5) / 9.0;
}

// Smooth noise over the map, its marks as many pixels large as asked.
fn cloud(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(p));
    let row = vec2<i32>(i.y, i.y + 1) * 7919;
    let a = mix(speck(i.x + row.x), speck(i.x + 1 + row.x), f.x);
    let b = mix(speck(i.x + row.y), speck(i.x + 1 + row.y), f.x);
    return mix(a, b, f.y);
}

// Whether a pixel of a wisp is there. Thick in its middle and low down, torn into tongues and then loose pixels
// toward its edge. The pattern belongs to the map, so wisps that overlap tear alike and make one flame.
fn wisp(q: vec2<i32>, size: vec2<i32>, at: vec2<i32>) -> bool {
    if size.x <= 1 {
        return q.y == 0;
    }
    let d = (vec2<f32>(q) + 0.5) / vec2<f32>(size) * 2.0 - 1.0;
    let far = length(vec2<f32>(d.x * (1.25 - 0.35 * d.y), d.y));
    let p = vec2<f32>(at) + vec2<f32>(0.0, view.seconds * 46.0);
    let torn = cloud(p / vec2<f32>(2.6, 5.5)) * 0.7 + speck(at.x * 31 + (at.y + i32(view.seconds * 24.0)) * 7919) * 0.3;
    // Small ones are nearly whole, or little would be left of a candle.
    let least = mix(0.8, 0.3, clamp(f32(size.x - 3) / 12.0, 0.0, 1.0));
    return far < least + (1.1 - least) * torn;
}

@fragment
fn fs(in: Out) -> Seen {
    let shape = in.form.z & 7u;
    let emits = f32(in.form.z >> 3u) / 31.0;
    let q = vec2<i32>(floor(in.pos.xy)) - in.origin;
    let size = vec2<i32>(in.form.xy);
    var a = in.color.w;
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
        if !wisp(q, size, vec2<i32>(floor(in.pos.xy)) + view.corner) {
            discard;
        }
    } else if shape >= 2u {
        // A slanting line, one pixel wide in every row. 2 leans east on its way down, 3 west.
        var x = q.y * size.x / size.y;
        if shape == 3u {
            x = size.x - 1 - x;
        }
        if q.x != x {
            discard;
        }
        a *= select(1.0, 0.5, q.y * 2 < size.y);
    }
    return Seen(
        vec4<f32>(in.color.xyz * a, a * (1.0 - f32(in.form.w) / 255.0)),
        vec4<f32>(in.color.xyz * a * emits, 0.0),
    );
}
