// After spots.wgsl and before near.wgsl: what of shadows there is in all spots of a square, so that near.wgsl asks for them
// one by one only where they are not alike. It goes to what rays.wgsl left free in what it told of the square.

@group(0) @binding(0) var spots: texture_2d<u32>;

// As in near.wgsl.
const SPOTS = 2;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// The colors of the mask with any shadow, then 65536 where there is any of land and 131072 where that is nowhere whole.
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<u32> {
    let first = vec2<i32>(floor(pos.xy)) * SPOTS;
    var some = 0u;
    var land = 0u;
    var open = 2u;
    for (var i = 0; i < SPOTS * SPOTS; i++) {
        let s = textureLoad(spots, first + vec2<i32>(i % SPOTS, i / SPOTS), 0);
        some |= s.x;
        land |= s.z & 1u;
        open &= s.z;
    }
    return vec4<u32>(0u, 0u, 0u, some | (land << 16u) | (open << 16u));
}
