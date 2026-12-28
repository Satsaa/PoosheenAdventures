// Between the first pass and the light: what there is in each square of the picture, so that whoever looks along a line
// of pixels need not ask each of them. `light.wgsl` skips squares of which it knows that nothing in them counts.

struct Rays {
    // As in rays.wgsl.
    way: vec4<f32>,
    high: vec4<f32>,
    turn: vec4<i32>,
    there: vec4<i32>,
};
@group(0) @binding(0) var<uniform> r: Rays;
@group(0) @binding(1) var paint: texture_2d<f32>;
@group(0) @binding(2) var rest: texture_2d<f32>;

// Side of a square, as in light.wgsl and render.rs.
const SQUARE = 8;

// So many squares are along a box, as those of held.rs.
const BOX = 2;

// Only boxes in which something changed or came into view: all others hold what is still true. What is known stays with its
// place in the world when the view moves.
@vertex
fn vs(@builtin(vertex_index) v: u32, @location(0) at: vec2<i32>) -> @builtin(position) vec4<f32> {
    let c = vec2<f32>((at + vec2<i32>(i32(v & 1u), i32(v >> 1u))) * BOX) / vec2<f32>(r.turn.zw) * 2.0 - 1.0;
    return vec4<f32>(c.x, -c.y, 0.0, 1.0);
}

// Pixels of a square are asked together for what sorts of ground there are, a bit for each number of `tiles::Surface`, as
// `paint` has them: 9 water, 10 melt, 12 edge, 17 span, 18 mire and 19 what is built. 1 to 8 are the ways that rock faces.
const ROCK = 0x1feu;

struct Known {
    // The highest pixel, the lowest, both as they are stored, and which of the sorts of light.wgsl there are, with 16 for
    // any thing or nothing at all, 32 for all but open ground, 64 for what was built, and from 256 on a bit for each way
    // that rock faces, and the highest that is no thing. Where there is nothing at all the highest is lower than the lowest.
    @location(0) all: vec4<u32>,
    // The highest pixel but for flames in each spot of spots.wgsl, line by line. Panes count, whether they are lit or not.
    @location(1) highs: vec4<u32>,
    // The lowest pixel of open ground in each of them, all that `contact` in light.wgsl may darken, or as high as can be.
    @location(2) lows: vec4<u32>,
};

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> Known {
    let own = vec2<i32>(floor(pos.xy)) - r.turn.xy;
    let corner = select(own, own + r.turn.zw, own < vec2<i32>(0)) * SQUARE;
    let size = min(vec2<i32>(textureDimensions(paint)) - corner, vec2<i32>(SQUARE));
    var high = 0u;
    var low = 65535u;
    var land = 0u;
    var highs = vec4<u32>(0u);
    var lows = vec4<u32>(65535u);
    var grounds = 0u;
    var things = false;
    var gaps = false;
    for (var y = 0; y < size.y; y++) {
        for (var x = 0; x < size.x; x++) {
            let p = corner + vec2<i32>(x, y);
            let k = u32(textureLoad(paint, p, 0).w * 255.0 + 0.5);
            if k == 0u {
                gaps = true;
                continue;
            }
            let c = textureLoad(rest, p, 0);
            let z = u32(c.x * 255.0 + 0.5) + u32(c.y * 255.0 + 0.5) * 256u;
            high = max(high, z);
            low = min(low, z);
            let here = vec4<i32>((x >> 2u) + (y >> 2u) * 2) == vec4<i32>(0, 1, 2, 3);
            if (k & 32u) == 0u {
                let sort = 1u << (k & 31u);
                land = max(land, z);
                grounds |= sort;
                if (sort & (ROCK | (1u << 10u))) == 0u {
                    lows = min(lows, select(vec4<u32>(65535u), vec4<u32>(z), here));
                }
            } else {
                things = true;
            }
            if (k & 32u) == 0u || c.w < 0.5 {
                highs = max(highs, select(vec4<u32>(0u), vec4<u32>(z), here));
            }
        }
    }
    let any_of = vec4<u32>(grounds) & vec4<u32>(
        // What stands, and what water can end at: an edge, a cliff, a house.
        (1u << 0u) | (1u << 17u) | (1u << 19u),
        ROCK | (1u << 12u) | (1u << 19u),
        ~(7u << 13u),
        (1u << 17u) | (1u << 19u),
    );
    let water = (1u << 9u) | (1u << 18u);
    let sorts = select(vec4<u32>(0u), vec4<u32>(1u, 8u, 32u, 64u), any_of != vec4<u32>(0u));
    var all = sorts.x | sorts.y | sorts.z | sorts.w | ((grounds & ROCK) << 7u);
    all |= select(0u, 2u, (grounds & water) != 0u);
    all |= select(0u, 4u, (grounds & ~(water | (1u << 10u) | (1u << 12u))) != 0u);
    all |= select(0u, 53u, things) | select(0u, 48u, gaps);
    return Known(vec4<u32>(high, low, all, land), highs, lows);
}
