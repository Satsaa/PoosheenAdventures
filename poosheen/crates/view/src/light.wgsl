// Second pass: light on the layers, one answer per pixel of the world. Light is counted in bands: it moves a pixel
// along its ramp in whole steps, then the color of that light stains the result.

struct Light {
    corner: vec2<i32>,
    size: vec2<i32>,
    sun: vec4<f32>,       // color, power
    toward: vec4<f32>,    // direction, ramp shift
    sky: vec4<f32>,       // color, power
    rim: vec4<f32>,       // color, power
    air: vec4<f32>,       // lamps, haze, soak, unused
    // lamps on, shadows on, bins across, steps of the picture's lamps row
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

const VIEWER = vec3<f32>(0.0, 0.55, 0.835);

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
        if over > 2.5 && (over < f32(THICK) || (k & 32) == 0) {
            return true;
        }
    }
    return false;
}

fn band(v: f32, n: f32) -> f32 {
    return floor(v * n + 0.5) / n;
}

// How strongly a surface throws light back at the viewer: 0, a little, or a lot.
fn gleam(n: vec3<f32>, to: vec3<f32>, shine: f32, polish: f32) -> f32 {
    let h = normalize(to + VIEWER);
    let s = pow(max(dot(n, h), 0.0), mix(6.0, 70.0, polish)) * shine;
    return floor(s * 3.0 + 0.45);
}

// A color under colored light. Real substances throw back something of any light, so strong light of one color
// shows its own color even on what has none of it: grass under a red moon is dark red, not black.
fn stained(c: vec3<f32>, hue: vec3<f32>, much: f32) -> vec3<f32> {
    let gray = dot(c, vec3<f32>(0.3, 0.59, 0.11));
    return mix(c, mix(c * hue, hue * gray * 1.7, 0.62 * much), much);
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

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    let a = textureLoad(paint, p, 0);
    let k = i32(a.w * 255.0 + 0.5);
    let world = p + l.corner;
    var color = vec3<f32>(0.0);
    var haze = vec3<f32>(0.0);
    let z = height(p);
    let filled = k != 0;

    var n = vec3<f32>(0.0, 0.0, 1.0);
    var shine = 0.0;
    var polish = 0.0;
    var glow = 0.0;
    if filled {
        let b = textureLoad(normals, p, 0);
        let c = textureLoad(rest, p, 0);
        n = b.xyz * 255.0 - 128.0;
        n = n / max(length(n), 1.0);
        shine = b.w;
        polish = c.z;
        glow = c.w;
    }

    // The open sky reaches what faces up, and light thrown back by the ground what faces the viewer.
    var sky = l.sky.w * band(0.7 + 0.36 * dot(n, VIEWER), 8.0);
    if filled && (k & 32) == 0 && n.z > 0.6 && nook(p, z) {
        sky *= 0.6;
    }
    var sun = l.sun.w * band(max(dot(n, l.toward.xyz), 0.0), 6.0);
    // Light passes through the thin air of a lamp's surroundings whichever way a surface turns, so it is not
    // part of what the ramp answers to.
    var got = l.sky.xyz * sky;
    var power = sky;
    var bright = 0.0;
    var bright_color = l.sun.xyz;

    if filled && sun > 0.0 {
        if l.on.y != 0 && l.toward.z < 0.995 {
            let flat_way = max(abs(l.toward.x), max(abs(l.toward.y - l.toward.z), 0.35));
            let way = l.toward.xyz / flat_way;
            if blocked(p, z, way, 150) {
                sun = 0.0;
            }
        }
        if sun > 0.0 {
            got += l.sun.xyz * sun;
            power += sun;
            bright = gleam(n, l.toward.xyz, shine, polish) * min(l.sun.w * 1.6, 1.0);
        }
    }

    // Light of the hour alone: what lamps add colors things less than what lies over everything.
    let hour = power;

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
            let where_ = textureLoad(lamps, at, 0);
            let what = textureLoad(lamps, at + vec2<i32>(1, 0), 0);
            let on_screen = vec2<f32>(f32(world.x) + 0.5 - where_.x, f32(world.y) + 0.5 - (where_.y - where_.z));
            let away = length(on_screen) / where_.w * 1.9;
            if away < 1.0 {
                haze += what.xyz * floor((1.0 - away) * (1.0 - away) * 5.0 * what.w + 0.35) / 5.0;
            }
            if !filled {
                continue;
            }
            let d = where_.xyz - here;
            let r = length(d) / where_.w;
            if r >= 1.0 {
                continue;
            }
            let to = d / max(length(d), 0.001);
            let fade = (1.0 - r * r) * (1.0 - r * r);
            let turn = clamp((dot(n, to) + 0.55) / 1.3, 0.0, 1.0);
            var v = band(fade * turn * what.w, 7.0);
            if v <= 0.0 {
                continue;
            }
            if l.on.y != 0 {
                let reach = max(max(abs(d.x), abs(d.y - d.z)), 1.0);
                // Close around the light is the body of the lamp itself, which does not shade its surroundings.
                let own = where_.w * 0.1 / max(length(d.xy), 0.001);
                if blocked(p, z, d / reach, min(i32(reach * (1.0 - own)), 220)) {
                    continue;
                }
            }
            v *= l.air.x;
            got += what.xyz * v * 1.25;
            power += v * 1.25;
            let g = gleam(n, to, shine, polish) * fade * min(what.w * l.air.x, 1.0);
            if g > bright {
                bright = g;
                bright_color = what.xyz;
            }
        }
        haze *= l.air.y * l.air.x;
    }

    if filled {
        let ramp = i32(a.x * 255.0 + 0.5) + i32(a.y * 255.0 + 0.5) * 256;
        let own = a.z * 6.0;
        let line = (k & 64) == 0;
        // Doubling the light is two steps up; what the ramp cannot say any more is said by dimming.
        let moved = log2(max(power, 0.02)) * 1.55 + l.toward.w;
        let step = own + clamp(moved, -1.6, 1.7) + floor(bright + 0.5);
        let at = clamp(i32(floor(step + 0.5)), 0, 6);
        let dark = clamp(band(1.0 + (moved + 1.0) * 0.24, 12.0), 0.13, 1.0);
        let hue = got / max(max(got.x, max(got.y, got.z)), 0.001);
        let soak = l.air.z * mix(0.6, 1.0, hour / max(power, 0.001));

        if line {
            color = stained(textureLoad(palette, vec2<i32>(7, ramp), 0).xyz, hue, soak) * dark;
        } else {
            color = stained(textureLoad(palette, vec2<i32>(at, ramp), 0).xyz, hue, soak) * dark;
            if bright >= 0.5 {
                color = min(color + bright_color * 0.13 * floor(bright + 0.5), vec3<f32>(1.0));
            }
            // An edge with nothing right behind it catches the light from behind.
            let side = select(1, -1, l.toward.x < 0.0);
            var edge = 0.0;
            for (var i = 0; i < 2; i++) {
                let q = p + select(vec2<i32>(0, -2), vec2<i32>(side * 2, 0), i == 1);
                if inside(q) && kind(q) != 0 && z - height(q) > 5 {
                    edge = max(edge, select(1.0, 0.6, i == 1));
                }
            }
            if edge > 0.0 && n.y < 0.75 {
                let lit = textureLoad(palette, vec2<i32>(min(at + 2, 6), ramp), 0).xyz;
                color = mix(color, lit * mix(vec3<f32>(1.0), l.rim.xyz, 0.5) * 0.7 + l.rim.xyz * 0.3, edge * l.rim.w * 0.75);
            }
        }
        if glow > 0.0 {
            let own_light = textureLoad(palette, vec2<i32>(clamp(i32(floor(own + 1.5)), 0, 6), ramp), 0).xyz;
            color = mix(color, own_light, band(glow, 4.0));
        }
    }
    color += haze * (vec3<f32>(1.0) - color) * 0.5;
    return vec4<f32>(color, 1.0);
}
