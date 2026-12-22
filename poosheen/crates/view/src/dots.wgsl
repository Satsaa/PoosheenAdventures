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
    let place = i.at - vec2<i32>(size.x / 2, size.y / 2 + i.z.y) - view.corner;
    let c = vec2<i32>(i32(v & 1u), i32(v >> 1u));
    let p = vec2<f32>(place + c * size) / vec2<f32>(view.size) * 2.0 - 1.0;
    let depth = (f32((i.z.x + i.z.y) * 16 + 32) + 131072.0) / 1048576.0;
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
