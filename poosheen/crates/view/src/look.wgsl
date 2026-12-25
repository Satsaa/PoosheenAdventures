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
@group(0) @binding(4) var pages: texture_2d_array<f32>;
@group(0) @binding(5) var palette: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// The pages of the atlas side by side, each three layers of it: see atlas.rs.
fn sheet(at: vec2<i32>) -> vec3<f32> {
    let side = vec2<i32>(textureDimensions(pages));
    let page = at.x / side.x;
    if at.x < 0 || at.y < 0 || at.y >= side.y || page * 3 >= i32(textureNumLayers(pages)) {
        return vec3<f32>(0.0);
    }
    let a = textureLoad(pages, vec2<i32>(at.x % side.x, at.y), page * 3, 0);
    if a.w == 0.0 {
        // Room, in squares of 32 pixels.
        let odd = ((at.x / 32 + at.y / 32) & 1) == 1;
        return select(vec3<f32>(0.10, 0.09, 0.15), vec3<f32>(0.14, 0.13, 0.20), odd);
    }
    let ramp = i32(a.x * 255.0 + 0.5) + i32(a.y * 255.0 + 0.5) * 256;
    let step = select(7, i32(clamp(a.z * 6.0 + 0.5, 0.0, 6.0)), a.w > 0.75);
    return textureLoad(palette, vec2<i32>(step, ramp), 0).xyz;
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
        case 26: {
            c = sheet(p - l.start);
        }
        default: {}
    }
    return vec4<f32>(c, 1.0);
}
