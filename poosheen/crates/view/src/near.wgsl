// After spots.wgsl and before the light: what there is in each square of the picture and as far around it as any of its
// pixels looks. Where that is no shadow at all, or nothing but shadow, `light.wgsl` has nothing to blur, and where nothing
// is higher no corner to darken. It never says less than there is: without it all would look the same.

struct Near {
    // As in spots.wgsl.
    mask: vec4<i32>,
    around: vec4<i32>,
    more: vec4<f32>,
};
@group(0) @binding(0) var<uniform> n: Near;
@group(0) @binding(1) var spots: texture_2d<u32>;
@group(0) @binding(2) var tops: texture_2d<u32>;

// How many spots of spots.wgsl are along a square of tops.wgsl.
const SPOTS = 2;
// So many spots around, or twenty pixels, light.wgsl may take what it blurs from.
const FAR = 5;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// The colors of the mask with any shadow nearby and those with less than a whole one, by bits, and the highest pixel. Third
// of the sun: 1 for any shadow, 2 for less than a whole one, 4 for that of land and 8 for that of things a little farther
// around, 16 where all is level ground.
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<u32> {
    let at = vec2<i32>(floor(pos.xy)) - vec2<i32>(0, i32(n.more.z));
    let most = vec2<i32>(textureDimensions(spots));
    let wide = max(FAR, max(n.around.x, n.around.z));
    var out = vec4<u32>(0u);
    for (var y = -wide; y < SPOTS + wide; y++) {
        for (var x = -wide; x < SPOTS + wide; x++) {
            let q = at * SPOTS + vec2<i32>(x, y);
            if any(q < vec2<i32>(0)) || any(q >= most) {
                continue;
            }
            let s = textureLoad(spots, q, 0);
            // How far from the square that is.
            let off = max(max(-x, x - SPOTS + 1), max(-y, y - SPOTS + 1));
            if off <= n.around.y {
                out.x |= s.x;
                out.y |= s.y;
            }
            if off <= n.around.x {
                out.z |= s.z & 3u;
            }
            if off <= FAR {
                out.z |= s.z & 4u;
                out.z |= select(0u, 8u, n.more.y > 0.0 && (s.x & 1u) != 0u);
            }
            if off <= n.around.z {
                out.w = max(out.w, s.w);
            }
        }
    }
    var high = 0u;
    var low = 65535u;
    var level = true;
    let squares = vec2<i32>(textureDimensions(tops));
    for (var y = -n.around.w; y <= n.around.w; y++) {
        for (var x = -n.around.w; x <= n.around.w; x++) {
            let q = at + vec2<i32>(x, y);
            if any(q < vec2<i32>(0)) || any(q >= squares) {
                continue;
            }
            let t = textureLoad(tops, q, 0);
            high = max(high, t.x);
            low = min(low, t.y);
            level = level && (t.z & 16u) == 0u;
        }
    }
    // See `together` in light.wgsl.
    if level && high >= low && high - low <= 4u {
        out.z |= 16u;
    }
    return out;
}
