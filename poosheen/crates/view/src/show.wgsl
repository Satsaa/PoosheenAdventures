// Last pass: the finished picture enlarged by a whole number, and the overlay on it.

struct Show {
    zoom: i32,
    scale: i32,
    at: vec2<i32>,
    size: vec2<i32>,
    // Where in the picture the window begins.
    start: vec2<i32>,
    // The window wants linear values and encodes them itself.
    linear: i32,
    // The picture is one of the views of views.rs, whose colors mean something and stay as they are.
    plain: i32,
    pad1: i32,
    pad2: i32,
    k: Knobs,
};
@group(0) @binding(0) var<uniform> s: Show;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var overlay: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// The picture's colors as a whole. Not touched where nothing is asked for.
fn graded(before: vec3<f32>) -> vec3<f32> {
    var c = before;
    if s.k.color_warmth != 0.0 {
        c *= vec3<f32>(1.0) + s.k.color_warmth * vec3<f32>(0.18, 0.02, -0.26);
    }
    if s.k.color_saturation != 1.0 {
        c = mix(vec3<f32>(dot(c, vec3<f32>(0.3, 0.59, 0.11))), c, s.k.color_saturation);
    }
    if s.k.color_contrast != 1.0 {
        // Around the middle of a picture that is mostly dusk.
        c = (c - 0.35) * s.k.color_contrast + 0.35;
    }
    if s.k.color_brightness != 1.0 {
        c *= s.k.color_brightness;
    }
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    var c = textureLoad(picture, p / s.zoom + s.start, 0).xyz;
    if s.plain == 0 {
        c = graded(c);
    }
    if s.scale > 0 {
        let q = p - s.at;
        let o = q / s.scale;
        if q.x >= 0 && q.y >= 0 && o.x < s.size.x && o.y < s.size.y {
            let t = textureLoad(overlay, o, 0);
            c = mix(c, t.xyz, t.w);
        }
    }
    if s.linear != 0 {
        c = select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
    }
    return vec4<f32>(c, 1.0);
}
