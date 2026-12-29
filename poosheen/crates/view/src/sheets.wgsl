// The pages of the atlas over the whole window, at a scale of their own: see sheets.rs, which has the words for each
// layer and the numbers of the cases here.

struct Sheets {
    // Where in the window the first page begins.
    origin: vec2<i32>,
    // Window pixels to a texel, and texels to a window pixel. One of them is 1.
    up: i32,
    down: i32,
    across: i32,
    first: i32,
    count: i32,
    layer: i32,
    // Corners of the picture with a frame around it, or all 0.
    framed: vec4<i32>,
    // As in show.wgsl.
    at: vec2<i32>,
    size: vec2<i32>,
    scale: i32,
    linear: i32,
    // Pixels per tile.
    tile: i32,
    pad: i32,
};
@group(0) @binding(0) var<uniform> s: Sheets;
@group(0) @binding(1) var pages: texture_2d_array<f32>;
@group(0) @binding(2) var palette: texture_2d<f32>;
@group(0) @binding(3) var overlay: texture_2d<f32>;

// Texels between two pages.
const GAP = 16;
const BEYOND = vec3<f32>(0.035, 0.03, 0.06);

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn tiers(z: f32) -> vec3<f32> {
    var c = array<vec3<f32>, 6>(
        vec3<f32>(0.95, 0.30, 0.25), vec3<f32>(0.95, 0.65, 0.20), vec3<f32>(0.85, 0.90, 0.30),
        vec3<f32>(0.30, 0.80, 0.40), vec3<f32>(0.25, 0.60, 0.95), vec3<f32>(0.70, 0.45, 0.95),
    );
    let at = z / f32(max(s.tile, 1));
    return c[i32(at) % 6] * (0.35 + 0.65 * fract(at));
}

// A texel, counted from the first page that is shown. Each page is three layers: see atlas.rs.
fn texel(t: vec2<i32>) -> vec3<f32> {
    let side = vec2<i32>(textureDimensions(pages));
    let cell = side + GAP;
    if t.x < 0 || t.y < 0 {
        return BEYOND;
    }
    let c = t / cell;
    let r = t - c * cell;
    let n = c.y * s.across + c.x;
    let page = (s.first + n) * 3;
    if c.x >= s.across || n >= s.count || r.x >= side.x || r.y >= side.y || page >= i32(textureNumLayers(pages)) {
        return BEYOND;
    }
    let a = textureLoad(pages, r, page, 0);
    if a.w == 0.0 {
        // Nothing here, in squares of 32 pixels.
        let odd = ((r.x / 32 + r.y / 32) & 1) == 1;
        return select(vec3<f32>(0.10, 0.09, 0.15), vec3<f32>(0.14, 0.13, 0.20), odd);
    }
    let b = textureLoad(pages, r, page + 1, 0);
    let d = textureLoad(pages, r, page + 2, 0);
    switch s.layer {
        case 1: {
            return select(vec3<f32>(0.8, 0.1, 0.1), vec3<f32>(a.z), a.w > 0.75);
        }
        case 2: {
            return b.xyz;
        }
        case 3: {
            return tiers(b.w * 255.0);
        }
        case 4: {
            return vec3<f32>(d.xy, 0.0);
        }
        case 5: {
            return vec3<f32>(d.z);
        }
        case 6: {
            return vec3<f32>(1.0, 0.85, 0.5) * min(d.w * 255.0 / f32(max(s.tile, 1)), 1.0);
        }
        default: {
            let ramp = i32(a.x * 255.0 + 0.5) + i32(a.y * 255.0 + 0.5) * 256;
            let step = select(7, i32(clamp(a.z * 6.0 + 0.5, 0.0, 6.0)), a.w > 0.75);
            return textureLoad(palette, vec2<i32>(step, ramp), 0).xyz;
        }
    }
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    let o = p - s.origin;
    var c = vec3<f32>(0.0);
    if s.down > 1 {
        // The mean of some of all that falls on this pixel.
        let n = min(s.down, 3);
        for (var y = 0; y < n; y++) {
            for (var x = 0; x < n; x++) {
                c += texel(o * s.down + vec2<i32>(x, y) * s.down / n);
            }
        }
        c /= f32(n * n);
    } else {
        // Rounded down before the first page too.
        c = texel(vec2<i32>(floor(vec2<f32>(o) / f32(s.up))));
    }
    if s.framed.z > s.framed.x {
        let low = s.framed.xy * s.up / s.down;
        let high = (s.framed.zw * s.up + s.down - 1) / s.down;
        let off = max(low - o, o - high + 1);
        let far = max(off.x, off.y);
        if far > 0 && far <= 4 {
            c = select(vec3<f32>(0.0), vec3<f32>(1.0, 0.89, 0.59), far <= 3);
        }
    }
    if s.scale > 0 {
        let q = p - s.at;
        let at = q / s.scale;
        if q.x >= 0 && q.y >= 0 && at.x < s.size.x && at.y < s.size.y {
            let t = textureLoad(overlay, at, 0);
            c = mix(c, t.xyz, t.w);
        }
    }
    if s.linear != 0 {
        c = select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
    }
    return vec4<f32>(c, 1.0);
}
