// Second pass: light on the layers, one answer per pixel of the world.

struct Light {
    corner: vec2<i32>,
    size: vec2<i32>,
    sun: vec4<f32>,       // color, power
    toward: vec4<f32>,    // direction, ramp shift
    sky: vec4<f32>,       // color, power
    rim: vec4<f32>,       // color, power
    air: vec4<f32>,       // lamps, haze, soak, seconds
    // lamps on, shadows on, open sky, unused
    on: vec4<i32>,
};
@group(0) @binding(0) var<uniform> l: Light;
@group(0) @binding(1) var paint: texture_2d<f32>;
@group(0) @binding(2) var normals: texture_2d<f32>;
@group(0) @binding(3) var rest: texture_2d<f32>;
@group(0) @binding(4) var palette: texture_2d<f32>;
@group(0) @binding(5) var lamps: texture_2d<f32>;
@group(0) @binding(6) var heads: texture_2d<u32>;
@group(0) @binding(7) var list: texture_2d<u32>;

@vertex
fn vs(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(v & 1u) * 4.0 - 1.0, f32(v >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

const VIEWER = vec3<f32>(0.0, 0.7071, 0.7071);

fn height(p: vec2<i32>) -> i32 {
    let r = textureLoad(rest, p, 0);
    return i32(r.x * 255.0 + 0.5) + i32(r.y * 255.0 + 0.5) * 256 - 8192;
}

fn inside(p: vec2<i32>) -> bool {
    return p.x >= 0 && p.y >= 0 && p.x < l.size.x && p.y < l.size.y;
}

fn kind(p: vec2<i32>) -> i32 {
    return i32(textureLoad(paint, p, 0).w * 255.0 + 0.5);
}

// Whether something stands between a pixel and a light. `way` leads there in space (east, south, up) and is one
// pixel long on the picture's larger axis; a thing is taken to be about as deep as `THICK`, the land as endless.
const THICK = 14;
fn blocked(p: vec2<i32>, z: i32, way: vec3<f32>, steps: i32) -> bool {
    let q = vec3<f32>(f32(p.x) + 0.5, f32(p.y) + 0.5, f32(z));
    let d = vec3<f32>(way.x, way.y - way.z, way.z);
    for (var i = 2; i <= steps; i++) {
        let s = q + d * f32(i);
        let at = vec2<i32>(floor(s.xy));
        if !inside(at) {
            return false;
        }
        let k = kind(at);
        if k == 0 {
            continue;
        }
        let over = f32(height(at)) - s.z;
        // Flames throw light, not shadows.
        if over > 2.5 && (over < f32(THICK) || (k & 32) == 0) && textureLoad(rest, at, 0).w < 0.5 {
            return true;
        }
    }
    return false;
}

// The rules of light are those of `art::preview`, which models are judged by: light moves a pixel along its ramp by
// whole steps, shade is purple, edges turned away catch a cool light, shine adds steps where light would mirror, and
// lines keep their ink. Here the hour, many lamps and shadows come on top.

// Steps along the ramp for an amount of light. 0 is level ground in daylight.
fn band(light: f32) -> f32 {
    if light < 0.46 { return -2.0; }
    if light < 0.70 { return -1.0; }
    if light < 1.10 { return 0.0; }
    if light < 1.19 { return 1.0; }
    return 2.0;
}

fn mirror(n: vec3<f32>, to: vec3<f32>) -> f32 {
    return max(dot(n, normalize(to + VIEWER)), 0.0);
}

// A color under colored light. Real substances throw back something of any light, so a strong light of one color
// shows its own on what has none of it: grass under a red moon is dark red, not black.
fn stained(c: vec3<f32>, light: vec3<f32>, much: f32) -> vec3<f32> {
    let gray = dot(c, vec3<f32>(0.3, 0.59, 0.11));
    return c * light + (light * (gray + 0.06) * 1.5 - c * light) * much;
}

// Whether something rises from the ground right behind this pixel, which leaves it less open to the sky.
fn nook(p: vec2<i32>, z: i32) -> bool {
    for (var i = 0; i < 3; i++) {
        let q = p + select(vec2<i32>(i * 6 - 6, -1), vec2<i32>(0, -3), i == 1);
        if inside(q) && kind(q) != 0 {
            let up = height(q) - z;
            if up >= 2 && up < 12 {
                return true;
            }
        }
    }
    return false;
}

fn in_ramp(step: f32, ramp: i32) -> vec3<f32> {
    return textureLoad(palette, vec2<i32>(i32(clamp(floor(step + 0.5), 0.0, 6.0)), ramp), 0).xyz;
}

fn speck(p: vec2<i32>) -> f32 {
    var h = u32(p.x) * 374761393u + u32(p.y) * 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32((h ^ (h >> 16u)) & 255u) / 255.0;
}

fn billow(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(p));
    return mix(
        mix(speck(i), speck(i + vec2<i32>(1, 0)), f.x),
        mix(speck(i + vec2<i32>(0, 1)), speck(i + vec2<i32>(1, 1)), f.x),
        f.y,
    );
}

// The sky under floating land: far clouds in whole pixels and few steps, slower than the land when one looks around.
fn beyond(world: vec2<i32>, tint: vec3<f32>) -> vec3<f32> {
    let far = vec2<f32>(world / 2) + vec2<f32>(floor(l.air.w * 5.0), 0.0);
    let puff = billow(far / vec2<f32>(46.0, 17.0)) * 0.6 + billow(far / vec2<f32>(17.0, 8.0)) * 0.28
        + billow(far / vec2<f32>(6.0, 4.0)) * 0.12;
    let much = clamp(floor((puff - 0.42) * 12.0), 0.0, 3.0) / 3.0;
    let color = mix(vec3<f32>(0.36, 0.62, 0.90), vec3<f32>(0.90, 0.95, 1.0), much * 0.8);
    return stained(color, tint / max(max(tint.x, max(tint.y, tint.z)), 1.0), l.air.z);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    let a = textureLoad(paint, p, 0);
    let k = i32(a.w * 255.0 + 0.5);
    let world = p + l.corner;
    let filled = k != 0;
    let thing = (k & 32) != 0;
    let z = height(p);

    var n = vec3<f32>(0.0, 0.0, 1.0);
    var shine = 0.0;
    var polish = 0.0;
    var glow = 0.0;
    if filled {
        let b = textureLoad(normals, p, 0);
        let c = textureLoad(rest, p, 0);
        n = normalize(b.xyz * 255.0 - 128.0);
        shine = b.w;
        polish = c.z;
        glow = c.w;
    }

    // Eyes grow used to the hour: steps follow from how a pixel is lit compared with level ground, and how dark the
    // hour is follows from the color of its light. So night keeps all of a ramp's contrast.
    let level = l.sky.w + l.sun.w * max(l.toward.z, 0.0);
    var tint = l.sky.xyz * l.sky.w + l.sun.xyz * l.sun.w * max(l.toward.z, 0.0);
    let bright = clamp(dot(tint, vec3<f32>(0.3, 0.59, 0.11)) * 2.0 - 1.0, 0.0, 1.0);
    let scale = mix(0.76, 0.97, bright) / max(level, 0.01);
    var facing = max(dot(n, l.toward.xyz), 0.0);
    var shadowed = false;
    if filled && l.on.y != 0 && facing > 0.0 && l.sun.w > 0.02 {
        let along = max(abs(l.toward.x), max(abs(l.toward.y - l.toward.z), 0.35));
        shadowed = blocked(p, z, l.toward.xyz / along, 150);
        if shadowed {
            facing = 0.0;
        }
    }
    var light = (l.sky.w + l.sun.w * facing) * scale;
    var gleam = mirror(n, l.toward.xyz) * select(min(l.sun.w * 1.6, 1.0), 0.0, shadowed);
    if filled && !thing && n.z > 0.6 && nook(p, z) {
        light -= 0.28;
    }

    var haze = vec3<f32>(0.0);
    let hour = max(tint.x, max(tint.y, tint.z));
    var lamp_light = 0.0;
    var lamp_tint = vec3<f32>(0.0);
    var closest = 0.0;
    if l.on.x != 0 {
        let bin = p / 32;
        let head = textureLoad(heads, bin, 0).x;
        let start = i32(head >> 8u);
        let count = i32(head & 255u);
        // Where this pixel is in space; the row on the map plus its height is how far south it is.
        let here = vec3<f32>(f32(world.x) + 0.5, f32(world.y + z) + 0.5, f32(z));
        for (var i = 0; i < count; i++) {
            let e = start + i;
            let id = i32(textureLoad(list, vec2<i32>(e % 1024, e / 1024), 0).x);
            let at = vec2<i32>(id % 256 * 2, id / 256);
            let spot = textureLoad(lamps, at, 0);
            let what = textureLoad(lamps, at + vec2<i32>(1, 0), 0);
            let power = what.w * l.air.x;
            // The air around the lamp, as seen on the picture.
            let off = vec2<f32>(f32(world.x) + 0.5 - spot.x, f32(world.y) + 0.5 - (spot.y - spot.z));
            let away = 1.0 - length(off) / spot.w * 1.9;
            if away > 0.0 {
                haze += what.xyz * floor(away * away * 5.0 + 0.35) / 5.0 * power;
            }
            if !filled {
                continue;
            }
            let d = spot.xyz - here;
            let far = length(d);
            if far >= spot.w {
                continue;
            }
            // Rings of light, like the bands on the things it falls on.
            let near = ceil((1.0 - far / spot.w) * 5.0) / 5.0 * power;
            if l.on.y != 0 {
                let reach = max(max(abs(d.x), abs(d.y - d.z)), 1.0);
                // Close around the light is the body of the lamp itself, which does not shade its surroundings.
                let own = min(max(spot.w * 0.1, f32(THICK)) / max(length(d.xy), 0.001), 1.0);
                if blocked(p, z, d / reach, min(i32(reach * (1.0 - own)), 220)) {
                    continue;
                }
            }
            let to = d / max(far, 0.001);
            lamp_light += near * (0.35 + 0.65 * max(dot(n, to), 0.0)) * 0.9;
            gleam = max(gleam, mirror(n, to) * near);
            lamp_tint += what.xyz * near;
            closest = max(closest, near);
        }
        haze *= l.air.y;
    }
    // Many lamps on one spot make it no brighter than one close by, and keep their color.
    light += min(lamp_light, 0.8);
    // Beside a flame the blue of the night is no longer seen.
    tint = tint * (1.0 - 0.6 * min(closest, 1.0)) + lamp_tint;
    let most = max(tint.x, max(tint.y, tint.z));
    tint /= max(most / 1.12, 1.0);
    // What the hour alone does to colors gives way where lamps take over.
    let share = min(hour / max(most, 0.001), 1.0);
    // Fire stains a little too, or grass beside it would be a green that no flame shows.
    let soak = l.air.z * share * share + 0.22 * min(closest, 1.0);

    var color = vec3<f32>(0.051, 0.035, 0.094);
    if !filled && l.on.z != 0 {
        color = beyond(world, tint);
    }
    if filled {
        let ramp = i32(a.x * 255.0 + 0.5) + i32(a.y * 255.0 + 0.5) * 256;
        let own = a.z * 6.0;
        if (k & 64) == 0 {
            let ink = textureLoad(palette, vec2<i32>(7, ramp), 0).xyz;
            let soft = clamp(light - 0.7, 0.0, 0.5) * 0.35;
            color = mix(ink, in_ramp(1.0, ramp), soft) * (0.35 + 0.65 * tint);
        } else {
            var step = band(light);
            let shaded = step < 0.0;
            // Level ground stays readable as the same ground in shade and right under a lamp.
            if n.z > 0.9 && !thing {
                step = clamp(step, -1.0, 1.0);
            }
            // From behind, on the side the sun is not.
            let behind = normalize(vec3<f32>(clamp(-l.toward.x * 2.0, -0.62, 0.62), -0.62, 0.35));
            let rim = l.rim.w > 0.0 && dot(n, behind) > 0.80;
            if rim {
                step = max(step + 1.0, 0.0);
            }
            if shine > 0.1 && gleam > 0.86 + 0.11 * polish {
                step += 1.0 + floor(shine * 2.0 + 0.5);
            }
            color = in_ramp(own + step, ramp);
            if shaded && !rim {
                color *= vec3<f32>(0.90, 0.84, 1.04);
            }
            color = stained(color, tint, soak);
            if rim {
                color = mix(color, l.rim.xyz, l.rim.w * 0.3);
            }
        }
        if glow > 0.0 {
            // What shines by itself keeps its color in the dark.
            color = mix(color, in_ramp(own + glow, ramp), min(glow * 1.5, 1.0));
        }
    }
    color = min(color, vec3<f32>(1.0));
    color += haze * (vec3<f32>(1.0) - color) * 0.4;
    return vec4<f32>(color, 1.0);
}
