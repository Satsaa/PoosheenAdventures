// After the shadows and before near.wgsl: for each spot of a few pixels, in which colors of the mask there is any shadow,
// and in which there is anything else than the whole of one. Also how high it is there.

struct Near {
    // Where in the mask the corner of the picture is, pixels per spot of it, and how many layers hold shadows of things.
    mask: vec4<i32>,
    // So many of the spots below around a square it is asked what there is, for the blur of lamps and the shade in
    // corners. Then so many squares around, whether it is level, and pixels per tile.
    around: vec4<i32>,
    // How much paler a shadow is at its farthest, whether the mask holds shadows of the sun, and the row that the answers
    // of near.wgsl begin at. Last the widest blur.
    more: vec4<f32>,
    // How wide shadows are blurred at least, and how much more for each pixel that what throws them is off. How far they
    // reach at most, and how far those of land.
    soft: vec4<f32>,
};
@group(0) @binding(0) var<uniform> n: Near;
@group(0) @binding(1) var mask: texture_2d_array<f32>;
@group(0) @binding(2) var rest: texture_2d<f32>;

// Side of a spot, as in near.wgsl and render.rs.
const SPOT = 4;
// So much of a shadow counts as all: light.wgsl takes what differs less for the same.
const ALL = 0.9875;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// A bit for each color of the mask: where there is any, and where not all. Then the bits of the sun: 1 for any, 2 for not
// all, 4 for land, and from 256 on
// how wide any of its shadows is blurred at most, in quarters of a pixel. Last the highest pixel but for flames, as it is stored.
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<u32> {
    let corner = vec2<i32>(floor(pos.xy)) * SPOT;
    let size = vec2<i32>(textureDimensions(rest));
    let grain = n.mask.z;
    let across = vec2<i32>(textureDimensions(mask)) * grain;
    let land = i32(textureNumLayers(mask)) - 1;
    var some = 0u;
    var less = 0u;
    var sun = 0u;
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
            let g = textureLoad(mask, p / grain, land, 0).xy;
            var most = g.x;
            // As `kept` has it.
            var far = select(65536.0, (1.0 - g.y) * (1.0 - g.y) * n.soft.w, most > 0.0);
            sun |= select(0u, 4u, most > 0.0);
            for (var i = 0; i < n.mask.w; i++) {
                let v = textureLoad(mask, held, i, 0);
                var much = v * 1.6;
                if i == 0 && n.more.y > 0.0 {
                    much.x = min(v.x * 10.0, 1.0) * (1.0 - n.more.x);
                    most = max(most, much.x);
                    sun |= select(0u, 1u, v.x > 0.0);
                    let left = min((1.0 - v.x) / 0.9, 1.0);
                    far = select(far, min(far, left * left * n.soft.z), v.x > 0.0);
                }
                let bits = vec4<u32>(1u, 2u, 4u, 8u) << vec4<u32>(u32(i) * 4u);
                let a = select(vec4<u32>(0u), bits, v > vec4<f32>(0.0));
                let b = select(vec4<u32>(0u), bits, much < vec4<f32>(ALL));
                some |= a.x | a.y | a.z | a.w;
                less |= b.x | b.y | b.z | b.w;
            }
            if far < 65536.0 {
                wide = max(wide, min(n.soft.x + n.soft.y * far, n.more.w));
            }
            sun |= select(0u, 1u, most > 0.0) | select(0u, 2u, most < ALL);
        }
    }
    var high = 0u;
    for (var i = 0; i < SPOT * SPOT; i++) {
        let p = corner + vec2<i32>(i % SPOT, i / SPOT);
        if p.x < size.x && p.y < size.y {
            let r = textureLoad(rest, p, 0);
            if r.w < 0.5 {
                high = max(high, u32(r.x * 255.0 + 0.5) + u32(r.y * 255.0 + 0.5) * 256u);
            }
        }
    }
    return vec4<u32>(some, less, sun | (u32(ceil(wide * 4.0)) << 8u), high);
}
