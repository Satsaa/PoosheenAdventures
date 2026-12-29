// Views of what is there only after the light, laid over the finished picture: see views.rs, which has the words for
// each and the numbers of the cases here. Those of what the light works with are in views.wgsl.

struct Look {
    what: i32,
    // Whether anything spills over at all. If not, there is an older picture in that texture.
    bloom: i32,
    // Where in the picture the window begins.
    start: vec2<i32>,
    // Pixels per tile.
    tile: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
};
@group(0) @binding(0) var<uniform> l: Look;
@group(0) @binding(1) var depth: texture_2d<f32>;
@group(0) @binding(2) var shines: texture_2d<f32>;
@group(0) @binding(3) var bloom: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    var c = vec3<f32>(1.0, 0.0, 1.0);
    switch l.what {
        case 5: {
            let d = textureLoad(depth, p, 0).x;
            // As draw.wgsl writes it: sixteenths of a pixel of height.
            let near = (d * 1048576.0 - 131072.0) / 16.0 / max(l.tile, 1.0);
            c = select(vec3<f32>(0.0), vec3<f32>(0.1 + 0.9 * fract(near)), d > 0.0);
        }
        case 24: {
            c = textureLoad(shines, p, 0).xyz;
        }
        case 25: {
            c = textureLoad(bloom, p / 4, 0).xyz * f32(l.bloom);
        }
        default: {}
    }
    return vec4<f32>(c, 1.0);
}
