// Between the first pass and the light: what there is in each square of the picture, so that whoever looks along a line
// of pixels need not ask each of them. `light.wgsl` skips squares of which it knows that nothing in them counts.

@group(0) @binding(0) var paint: texture_2d<f32>;
@group(0) @binding(1) var rest: texture_2d<f32>;

// Side of a square, as in light.wgsl and render.rs.
const SQUARE = 8;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// The highest pixel, the lowest, both as they are stored, and which of the sorts of light.wgsl there are, with 16 for any
// thing or nothing at all, 32 for all but open ground, 64 for what was built, and from 256 on a bit for each way that rock
// faces, and the highest that is no thing. Where there is nothing at all the highest is lower than the lowest.
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<u32> {
    let corner = vec2<i32>(floor(pos.xy)) * SQUARE;
    let size = vec2<i32>(textureDimensions(paint));
    var high = 0u;
    var low = 65535u;
    var land = 0u;
    var sorts = 0u;
    for (var y = 0; y < SQUARE; y++) {
        for (var x = 0; x < SQUARE; x++) {
            let p = corner + vec2<i32>(x, y);
            if p.x >= size.x || p.y >= size.y {
                continue;
            }
            let k = u32(textureLoad(paint, p, 0).w * 255.0 + 0.5);
            if k == 0u {
                sorts |= 48u;
                continue;
            }
            let r = textureLoad(rest, p, 0);
            let z = u32(r.x * 255.0 + 0.5) + u32(r.y * 255.0 + 0.5) * 256u;
            high = max(high, z);
            low = min(low, z);
            if (k & 32u) == 0u {
                land = max(land, z);
            } else {
                sorts |= 16u;
            }
            // The numbers are those of `tiles::Surface`, as in light.wgsl: water, melt, edge, span and mire.
            // Things have a number of their own there, for snow, and so has what is built.
            let s = select(k & 31u, 0u, (k & 32u) != 0u || (k & 31u) == 19u);
            if (k & 32u) != 0u || s == 0u || s == 17u {
                sorts |= 1u;
            }
            // What water can end at: an edge, a cliff, a house.
            if (k & 32u) == 0u && ((s >= 1u && s <= 8u) || s == 12u || (k & 31u) == 19u) {
                sorts |= 8u;
            }
            if (k & 32u) != 0u || s < 13u || s > 15u {
                sorts |= 32u;
            }
            if (k & 32u) == 0u && ((k & 31u) == 17u || (k & 31u) == 19u) {
                sorts |= 64u;
            }
            if s >= 1u && s <= 8u {
                sorts |= 128u << s;
            }
            if s == 9u || s == 18u {
                sorts |= 2u;
            } else if s != 10u && s != 12u {
                sorts |= 4u;
            }
        }
    }
    return vec4<u32>(high, low, sorts, land);
}
