// What shines spills over: the glow of flames, lamps, eyes and sparks, spread at a quarter of the picture's resolution
// and laid back over it pixel by pixel of the world. Nothing in the picture gets finer than those.

struct Step {
    // 0 gathers, 1 spreads sideways, 2 up and down, 3 lays it over the picture.
    what: i32,
    pad0: i32,
    pad1: i32,
    pad2: i32,
    k: Knobs,
};
@group(0) @binding(0) var<uniform> s: Step;
@group(0) @binding(1) var source: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn at(p: vec2<i32>) -> vec3<f32> {
    let most = vec2<i32>(textureDimensions(source)) - 1;
    return textureLoad(source, clamp(p, vec2<i32>(0), most), 0).xyz;
}

fn gather(p: vec2<i32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            sum += at(p * 4 + vec2<i32>(x, y));
        }
    }
    // A single spark still has to count for something in its sixteen pixels.
    return clamp(sum / 6.0 - s.k.bloom_threshold, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn spread(p: vec2<i32>, way: vec2<i32>) -> vec3<f32> {
    // A tight core and a wide veil.
    var weights = array<f32, 8>(0.215, 0.150, 0.075, 0.042, 0.030, 0.022, 0.015, 0.009);
    if s.k.bloom_width != 1.0 {
        // The same light, closer to where it comes from or farther out.
        var whole = 0.0;
        for (var i = 0; i < 8; i++) {
            let share = pow(weights[i], 1.0 / s.k.bloom_width);
            weights[i] = share;
            whole += select(2.0, 1.0, i == 0) * share;
        }
        for (var i = 0; i < 8; i++) {
            weights[i] *= 0.901 / whole;
        }
    }
    var sum = at(p) * weights[0];
    for (var i = 1; i < 8; i++) {
        sum += (at(p + way * i) + at(p - way * i)) * weights[i];
    }
    return sum * 1.12;
}

fn smoothly(p: vec2<i32>) -> vec3<f32> {
    let q = (vec2<f32>(p) + 0.5) / 4.0 - 0.5;
    let b = vec2<i32>(floor(q));
    let f = q - floor(q);
    return mix(
        mix(at(b), at(b + vec2<i32>(1, 0)), f.x),
        mix(at(b + vec2<i32>(0, 1)), at(b + vec2<i32>(1, 1)), f.x),
        f.y,
    );
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    var c = vec3<f32>(0.0);
    if s.what == 0 {
        c = gather(p);
    } else if s.what == 1 {
        c = spread(p, vec2<i32>(1, 0));
    } else if s.what == 2 {
        c = spread(p, vec2<i32>(0, 1));
    } else {
        c = smoothly(p);
        // Much light at one spot grows wider and deeper in color, not whiter.
        let most = max(c.x, max(c.y, c.z));
        let gray = dot(c, vec3<f32>(0.3, 0.59, 0.11));
        c = max(mix(vec3<f32>(gray), c, s.k.bloom_color), vec3<f32>(0.0)) * 1.25 / (1.0 + 1.9 * most) * s.k.bloom_strength;
        // Adds, and hides nothing.
        return vec4<f32>(c, 0.0);
    }
    return vec4<f32>(c, 1.0);
}
