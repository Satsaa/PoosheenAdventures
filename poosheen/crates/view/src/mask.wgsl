// Shadows of things: each shape that they are made of lays its own onto the picture, before the light. A shape covers what
// may lie in its shadow with a rectangle, and each pixel there looks along its ray to the light whether the shape is
// in the way. Pixels are places in space here: east, south, up, as in light.wgsl.

struct Throw {
    // Of the picture, and the size of the mask, which is larger.
    corner: vec2<i32>,
    size: vec2<i32>,
    // To the sun, one pixel long on the picture's larger axis, and how many of those a shadow reaches: more than
    // light.wgsl looks for that of land.
    way: vec4<f32>,
    // The lowest there is, and how many pixels wide a spot of the mask is.
    low: vec4<f32>,
};
@group(0) @binding(0) var<uniform> l: Throw;
// See art::Part: four texels each.
@group(0) @binding(1) var parts: texture_2d<i32>;
@group(0) @binding(2) var lamps: texture_2d<f32>;
@group(0) @binding(3) var paint: texture_2d<f32>;
@group(0) @binding(4) var normals: texture_2d<f32>;
@group(0) @binding(5) var rest: texture_2d<f32>;

struct Cast {
    // Where its thing stands: east and south, then how high, and the lamp or -1 for the sun.
    @location(0) at: vec2<i32>,
    @location(1) what: vec2<i32>,
    @location(2) part: u32,
    // How long a lamp's shadow is, in 1/16 pixels, and which of the four colors holds it.
    @location(3) long: vec2<u32>,
    // From a pixel of the picture to where the mask holds it: see held.rs.
    @location(4) shift: vec2<i32>,
};

struct Flat {
    @builtin(position) pos: vec4<f32>,
    // From space into the shape's own, with the middle in the last of each.
    @location(0) @interpolate(flat) x: vec4<f32>,
    @location(1) @interpolate(flat) y: vec4<f32>,
    @location(2) @interpolate(flat) z: vec4<f32>,
    // How wide it is at its ends and how long, and how long its shadow.
    @location(3) @interpolate(flat) form: vec4<f32>,
    // The light: a place and how far it reaches, or a direction and 0.
    @location(4) @interpolate(flat) light: vec4<f32>,
    // Kind, first of what is taken out of it, how many of those, color.
    @location(5) @interpolate(flat) info: vec4<i32>,
    // Where its thing stands, and whether the shadow in the sun ends too early, 0 to 1.
    @location(6) @interpolate(flat) at: vec4<f32>,
    @location(7) @interpolate(flat) shift: vec2<i32>,
};

const EGG = 0;
const BOX = 1;
const CONE = 2;
const LIMB = 3;

struct Part {
    a: vec3<f32>,
    b: vec3<f32>,
    c: vec3<f32>,
    middle: vec3<f32>,
    form: vec3<f32>,
    kind: i32,
    cuts: i32,
};
fn part_at(i: i32) -> Part {
    let at = vec2<i32>(i % 256 * 4, i / 256);
    let p = textureLoad(parts, at, 0);
    let q = textureLoad(parts, at + vec2<i32>(1, 0), 0);
    let r = textureLoad(parts, at + vec2<i32>(2, 0), 0);
    let s = textureLoad(parts, at + vec2<i32>(3, 0), 0);
    var out: Part;
    out.a = vec3<f32>(p.xyz) / 32.0;
    out.b = vec3<f32>(vec3<i32>(p.w, q.xy)) / 32.0;
    out.c = vec3<f32>(vec3<i32>(q.zw, r.x)) / 32.0;
    out.middle = vec3<f32>(r.yzw) / 32.0;
    out.form = vec3<f32>(s.yzw) / vec3<f32>(4096.0, 4096.0, 64.0);
    out.kind = s.x & 15;
    out.cuts = s.x >> 4u;
    return out;
}

// How far a shape reaches from its middle in a direction, or a little more.
fn reach(p: Part, way: vec3<f32>) -> f32 {
    let a = abs(vec3<f32>(dot(p.a, way), dot(p.b, way), dot(p.c, way)));
    if p.kind == BOX {
        return a.x + a.y + a.z;
    }
    if p.kind == CONE {
        return length(a.xy) + a.z;
    }
    if p.kind == LIMB {
        return length(a) + a.z * p.form.z;
    }
    return length(a);
}

// The same on the picture, where what is high is further up.
fn wide(p: Part, way: vec2<f32>) -> f32 {
    return reach(p, vec3<f32>(way, -way.y));
}

fn on_picture(p: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(p.x, p.y - p.z);
}

// The rows that lead into a shape's own space.
struct Into {
    x: vec4<f32>,
    y: vec4<f32>,
    z: vec4<f32>,
};
fn into_of(p: Part) -> Into {
    let x = cross(p.b, p.c);
    let y = cross(p.c, p.a);
    let z = cross(p.a, p.b);
    let size = dot(p.a, x);
    let k = 1.0 / select(size, 0.000001, abs(size) < 0.000001);
    return Into(
        vec4<f32>(x, -dot(x, p.middle)) * k,
        vec4<f32>(y, -dot(y, p.middle)) * k,
        vec4<f32>(z, -dot(z, p.middle)) * k,
    );
}

@vertex
fn vs(@builtin(vertex_index) v: u32, i: Cast) -> Flat {
    let p = part_at(i32(i.part));
    let at = vec3<f32>(vec2<f32>(i.at - l.corner), f32(i.what.x));
    let middle = at + p.middle;
    let up = reach(p, vec3<f32>(0.0, 0.0, 1.0));
    let low = l.low.x;
    // A line on the picture along which the shadow falls, and how much wider it is at its end.
    var falls = vec2<f32>(0.0);
    var grows = 1.0;
    var light = vec4<f32>(l.way.xyz, 0.0);
    var most = l.way.w;
    var cut = 0.0;
    if i.what.y < 0 {
        let long = clamp((middle.z + up - low) / max(l.way.z, 0.01), 0.0, l.way.w);
        falls = -on_picture(l.way.xyz) * long;
        // One that is whole on level ground stays dark to its end.
        cut = smoothstep(1.0, 1.25, (middle.z + up - at.z) / max(l.way.z, 0.01) / max(most, 1.0));
    } else {
        let lamp = i.what.y;
        let texel = vec2<i32>(lamp % 256 * 3, lamp / 256);
        let spot = textureLoad(lamps, texel, 0).xyz;
        // As far as it ever reaches, or the shadows would have to be laid anew whenever it flickers.
        let steady = textureLoad(lamps, texel + vec2<i32>(2, 0), 0).w;
        light = vec4<f32>(spot - vec3<f32>(vec2<f32>(l.corner), 0.0), steady);
        most = f32(i.long.x) / 16.0;
        let away = middle - light.xyz;
        // How often the way from the lamp to the shape its shadow is long.
        let side = max(reach(p, vec3<f32>(1.0, 0.0, 0.0)), reach(p, vec3<f32>(0.0, 1.0, 0.0)));
        var long = most / max(length(away.xy) - side, 4.0);
        let under = light.z - middle.z - up;
        if under > 0.5 {
            long = min(long, (middle.z + up - low) / under);
        }
        long = clamp(long, 0.0, light.w / max(length(away), 1.0));
        falls = on_picture(away) * long;
        grows = 1.0 + long;
    }
    let far = length(falls);
    let along = select(vec2<f32>(1.0, 0.0), falls / max(far, 0.001), far > 0.01);
    let aside = vec2<f32>(-along.y, along.x);
    let before = -wide(p, along) - 2.5;
    let beyond = far + wide(p, along) * grows + 2.5;
    let half = wide(p, aside) * grows + 2.5;
    let c = vec2<f32>(f32(v & 1u), f32(v >> 1u));
    let q = on_picture(middle) + along * mix(before, beyond, c.x) + aside * half * (c.y * 2.0 - 1.0);
    let s = (q + vec2<f32>(i.shift)) / vec2<f32>(l.size) * 2.0 - 1.0;
    let into = into_of(p);
    var out: Flat;
    out.pos = vec4<f32>(s.x, -s.y, 0.5, 1.0);
    out.x = into.x;
    out.y = into.y;
    out.z = into.z;
    out.form = vec4<f32>(p.form, most);
    out.light = light;
    out.info = vec4<i32>(p.kind, i32(i.part) + 1, p.cuts, i32(i.long.y));
    out.at = vec4<f32>(at, cut);
    out.shift = i.shift;
    return out;
}

// Stretches of a line, from and to, and nothing where that is before this.
const NOTHING = vec2<f32>(1.0, -1.0) * 1000000.0;
const ALL = vec2<f32>(-1.0, 1.0) * 1000000.0;

fn both(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(max(a.x, b.x), min(a.y, b.y));
}

fn through_ball(o: vec3<f32>, d: vec3<f32>, r: f32) -> vec2<f32> {
    let a = max(dot(d, d), 0.0000001);
    let b = dot(o, d);
    let under = b * b - a * (dot(o, o) - r * r);
    if under < 0.0 {
        return NOTHING;
    }
    let root = sqrt(under);
    return vec2<f32>(-b - root, -b + root) / a;
}

// Something other than zero to divide by.
fn some(v: f32) -> f32 {
    return select(v, select(-0.0000001, 0.0000001, v >= 0.0), abs(v) < 0.0000001);
}

// Round about z, `p` wide at -long and `q` at long.
fn through_cone(o: vec3<f32>, d: vec3<f32>, p: f32, q: f32, long: f32) -> vec2<f32> {
    let dz = some(d.z);
    let e = (vec2<f32>(-long, long) - o.z) / dz;
    let within = vec2<f32>(min(e.x, e.y), max(e.x, e.y));
    let widens = (q - p) / (2.0 * long);
    let r = p + widens * (o.z + long);
    let grows = widens * d.z;
    let k = some(dot(d.xy, d.xy) - grows * grows);
    let half = dot(o.xy, d.xy) - r * grows;
    let under = half * half - k * (dot(o.xy, o.xy) - r * r);
    if under < 0.0 {
        return select(NOTHING, within, k < 0.0);
    }
    let root = sqrt(under);
    let a = (-half - root) / k;
    let b = (-half + root) / k;
    if k > 0.0 {
        return both(within, vec2<f32>(a, b));
    }
    // Steeper than the cone: inside before the one and after the other, one of which is its mirror image past the tip.
    let first = both(within, vec2<f32>(ALL.x, b));
    if first.x <= first.y {
        return first;
    }
    return both(within, vec2<f32>(a, ALL.y));
}

// Between which distances a line is inside a shape, in its own space.
fn through(kind: i32, form: vec3<f32>, o: vec3<f32>, d: vec3<f32>) -> vec2<f32> {
    if kind == BOX {
        let k = vec3<f32>(some(d.x), some(d.y), some(d.z));
        let a = (-1.0 - o) / k;
        let b = (1.0 - o) / k;
        let near = min(a, b);
        let far = max(a, b);
        return vec2<f32>(max(near.x, max(near.y, near.z)), min(far.x, min(far.y, far.z)));
    }
    if kind == CONE {
        return through_cone(o, d, form.x, form.y, 1.0);
    }
    if kind == LIMB {
        let e = vec3<f32>(0.0, 0.0, form.z);
        let a = through_ball(o + e, d, form.x);
        let b = through_ball(o - e, d, form.y);
        var out = vec2<f32>(min(a.x, b.x), max(a.y, b.y));
        if form.z > 0.001 {
            let c = through_cone(o, d, form.x, form.y, form.z);
            if c.x <= c.y {
                out = vec2<f32>(min(out.x, c.x), max(out.y, c.y));
            }
        }
        return out;
    }
    return through_ball(o, d, 1.0);
}

@fragment
fn fs(in: Flat) -> @location(0) vec4<f32> {
    let grain = i32(l.low.y);
    let p = vec2<i32>(floor(in.pos.xy)) * grain + grain / 2 - in.shift;
    let k = i32(textureLoad(paint, p, 0).w * 255.0 + 0.5);
    if k == 0 {
        discard;
    }
    let c = textureLoad(rest, p, 0);
    let z = f32(i32(c.x * 255.0 + 0.5) + i32(c.y * 255.0 + 0.5) * 256 - 8192);
    var origin = vec3<f32>(f32(p.x) + 0.5, f32(p.y) + 0.5 + z, z);
    // The pixels of a thing are only about where its shapes are, so its own surface is not in the way of itself.
    var near = 0.0;
    if (k & 32) != 0 {
        let n = textureLoad(normals, p, 0).xyz * 255.0 - 128.0;
        origin += n / max(length(n), 1.0) * 1.5;
        near = 1.5;
    }
    var way = in.light.xyz;
    var far = in.form.w;
    if in.light.w > 0.0 {
        let to = in.light.xyz - origin;
        let long = length(to);
        if long >= in.light.w {
            discard;
        }
        way = to / max(long, 0.001);
        far = long - 2.0;
    }
    let o = origin - in.at.xyz;
    let own = vec4<f32>(o, 1.0);
    let s = through(
        in.info.x,
        in.form.xyz,
        vec3<f32>(dot(in.x, own), dot(in.y, own), dot(in.z, own)),
        vec3<f32>(dot(in.x.xyz, way), dot(in.y.xyz, way), dot(in.z.xyz, way)),
    );
    var met = vec2<f32>(max(s.x, near), min(s.y, far));
    // Twice, as one may reach on where another ends.
    for (var i = 0; i < in.info.z * 2; i++) {
        if met.y - met.x < 0.2 {
            break;
        }
        let q = part_at(in.info.y + i % in.info.z);
        let m = into_of(q);
        let t = through(
            q.kind,
            q.form,
            vec3<f32>(dot(m.x, own), dot(m.y, own), dot(m.z, own)),
            vec3<f32>(dot(m.x.xyz, way), dot(m.y.xyz, way), dot(m.z.xyz, way)),
        );
        if t.x <= met.x {
            met.x = max(met.x, t.y);
        } else if t.y >= met.y {
            met.y = min(met.y, t.x);
        }
    }
    if met.y - met.x < 0.2 {
        discard;
    }
    // What is laid down is how near that is which throws the shadow, 0 being none at all: of several shadows on one spot the
    // nearest then stays. `kept` in light.wgsl makes of it how dark that is and how soft.
    let part = met.x / in.form.w;
    // As in land.wgsl: gone where it would be cut off.
    var much = (0.1 + 0.9 * (1.0 - sqrt(clamp(part, 0.0, 1.0)))) * (1.0 - in.at.w * smoothstep(0.6, 1.0, part));
    if in.light.w > 0.0 {
        much = clamp(1.0 - met.x * length(way.xy) / in.form.w, 0.0, 1.0);
    }
    return select(vec4<f32>(0.0), vec4<f32>(much), vec4<i32>(0, 1, 2, 3) == vec4<i32>(in.info.w));
}
