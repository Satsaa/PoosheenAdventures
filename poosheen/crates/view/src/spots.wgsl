// After the shadows and before near.wgsl: for each spot of a few pixels, in which colors of the mask there is any shadow,
// and whether that of land is anything else than whole.

struct Near {
    // Where in the mask the corner of the picture is, pixels per spot of it, and how many layers hold shadows of things.
    mask: vec4<i32>,
    // So many of the spots below around a square it is asked what there is, for the blur of lamps and the shade in
    // corners. Then so many squares around, whether it is level, and pixels per tile.
    around: vec4<i32>,
    // In the second whether the mask holds shadows of the sun, and the row that the answers
    // of near.wgsl begin at. Last the widest blur.
    more: vec4<f32>,
    // How wide shadows are blurred at least, and how much more for each pixel that what throws them is off. Last how far
    // those of land reach.
    soft: vec4<f32>,
};
@group(0) @binding(0) var<uniform> n: Near;
@group(0) @binding(1) var mask: texture_2d_array<f32>;
// The second picture of rays.wgsl.
@group(0) @binding(2) var told: texture_2d<u32>;
// For its size.
@group(0) @binding(3) var rest: texture_2d<f32>;

// Side of a spot, as in near.wgsl and render.rs, and of a square of tops.wgsl.
const SPOT = 4;
const SQUARE = 8;
// So much of a shadow counts as all: light.wgsl takes what differs less for the same.
const ALL = 0.9875;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// A bit for each color of the mask where there is any. Third of the shadow of land: 1 for any, 2 for not all, and from 256
// on how wide any of it is blurred at most, in quarters of a pixel.
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<u32> {
    let corner = vec2<i32>(floor(pos.xy)) * SPOT;
    let size = vec2<i32>(textureDimensions(rest));
    let grain = n.mask.z;
    let across = vec2<i32>(textureDimensions(mask)) * grain;
    let land = i32(textureNumLayers(mask)) - 1;
    // Where nothing is in the way there is no shadow of land: land.wgsl has not even looked.
    let way = (textureLoad(told, corner / SQUARE, 0).z & 0xffffu) != 0u;
    var some = 0u;
    var sun = select(2u, 0u, way);
    if !way && n.mask.w == 0 {
        return vec4<u32>(0u, 0u, sun, 0u);
    }
    var wide = 0.0;
    for (var y = 0; y < SPOT; y += grain) {
        for (var x = 0; x < SPOT; x += grain) {
            let p = corner + vec2<i32>(x, y);
            if p.x >= size.x || p.y >= size.y {
                continue;
            }
            // See `in_mask` and `kept` in light.wgsl.
            let at = p + n.mask.xy;
            let held = select(at, at - across, at >= across) / grain;
            for (var i = 0; i < n.mask.w; i++) {
                let bits = vec4<u32>(1u, 2u, 4u, 8u) << vec4<u32>(u32(i) * 4u);
                let a = select(vec4<u32>(0u), bits, textureLoad(mask, held, i, 0) > vec4<f32>(0.0));
                some |= a.x | a.y | a.z | a.w;
            }
            if !way {
                continue;
            }
            let g = textureLoad(mask, p / grain, land, 0).xy;
            sun |= select(0u, 1u, g.x > 0.0) | select(0u, 2u, g.x < ALL);
            if g.x > 0.0 {
                // As `kept` has it.
                let far = (1.0 - g.y) * (1.0 - g.y) * n.soft.w;
                wide = max(wide, min(n.soft.x + n.soft.y * far, n.more.w));
            }
        }
    }
    return vec4<u32>(some, 0u, sun | (u32(ceil(wide * 4.0)) << 8u), 0u);
}
