// A model by itself, from any side, in the light of a dark room that turns with whoever looks: a warm key from the upper
// left, purple where it does not reach, and a thin cool rim from behind. Colors are those of its ramps, and light moves
// along them as it does in the world, only softly.

struct View {
    seen: mat4x4<f32>,
    // Where one looks from. Nothing below w is drawn.
    eye: vec4<f32>,
    // What is right, up and toward the viewer. With them how far along the clip is, the seconds, and nothing.
    right: vec4<f32>,
    up: vec4<f32>,
    toward: vec4<f32>,
    // A lamp and its reach, its color.
    lamp: vec4<f32>,
    shine: vec4<f32>,
    // The middle of the shadow on the ground, and how wide it is.
    foot: vec4<f32>,
};
@group(0) @binding(0) var<uniform> view: View;
// Seven to a bone: from its space to the world, the same for ways out, and where what is on it ends.
@group(0) @binding(1) var bones: texture_2d<f32>;
// A row to a skin: its ramp, the ink, then shine, polish, glow and sheer, then what flows over it. Below them the ramps of
// what flows.
@group(0) @binding(2) var skins: texture_2d<f32>;
@group(0) @binding(3) var worn: texture_2d<u32>;
@group(0) @binding(4) var grain: texture_2d<f32>;
@group(0) @binding(5) var smoothly: sampler;

struct Corner {
    @location(0) at: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) on: vec2<u32>,
    @location(3) bone: u32,
};
struct Skin {
    @invariant @builtin(position) pos: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) @interpolate(perspective, centroid) on: vec2<f32>,
    // How far beyond its end.
    @location(3) beyond: f32,
    @location(4) @interpolate(flat) bone: u32,
};

@vertex
fn body(c: Corner) -> Skin {
    let own = i32(c.bone & 0xfffu);
    let loose = (c.bone >> 31u) == 1u;
    var world = c.at;
    var normal = c.normal.xyz;
    if (!loose) {
        let p = vec4<f32>(c.at, 1.0);
        world = vec3<f32>(
            dot(textureLoad(bones, vec2<i32>(0, own), 0), p),
            dot(textureLoad(bones, vec2<i32>(1, own), 0), p),
            dot(textureLoad(bones, vec2<i32>(2, own), 0), p),
        );
        normal = out_of(own, normal);
    }
    let end = textureLoad(bones, vec2<i32>(6, i32((c.bone >> 12u) & 0xfffu)), 0);
    var out: Skin;
    out.pos = view.seen * vec4<f32>(world, 1.0);
    out.world = world;
    out.normal = vec4<f32>(normal, c.normal.w);
    out.on = vec2<f32>(c.on) * 0.5;
    out.beyond = dot(world, end.xyz) - end.w;
    out.bone = u32(own);
    return out;
}

fn out_of(bone: i32, way: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        dot(textureLoad(bones, vec2<i32>(3, bone), 0).xyz, way),
        dot(textureLoad(bones, vec2<i32>(4, bone), 0).xyz, way),
        dot(textureLoad(bones, vec2<i32>(5, bone), 0).xyz, way),
    );
}

// Between two steps of a ramp.
fn step_of(row: i32, step: f32) -> vec3<f32> {
    let s = clamp(step, 0.0, 6.0);
    let low = min(i32(s), 5);
    let a = textureLoad(skins, vec2<i32>(low, row), 0).rgb;
    let b = textureLoad(skins, vec2<i32>(low + 1, row), 0).rgb;
    return mix(a, b, s - f32(low));
}

struct Lit {
    // Steps along the ramp.
    step: f32,
    rim: f32,
    // Toward the key light and the lamp.
    mirror: f32,
    tint: vec3<f32>,
};

fn wears(skin: i32, tone: f32, lit: Lit, world: vec3<f32>) -> vec3<f32> {
    let has = textureLoad(skins, vec2<i32>(8, skin), 0);
    let flow = textureLoad(skins, vec2<i32>(9, skin), 0);
    var row = skin;
    var other = skin;
    var part = 1.0;
    if (flow.y > 0.0) {
        let along = (world.z + world.x * 0.5) * flow.z - view.right.w * flow.w;
        let n = i32(flow.y);
        let at = i32(floor(along));
        row = i32(flow.x) + ((at % n) + n) % n;
        other = i32(flow.x) + (((at - 1) % n) + n) % n;
        part = smoothstep(0.0, 0.16, fract(along));
    }
    let gleam = smoothstep(0.80 + 0.12 * has.y, 0.90 + 0.095 * has.y, lit.mirror);
    let more = select(0.0, gleam * (0.7 + has.x * 2.0), has.x > 0.1);
    let step = tone + lit.step + more;
    let bright = tone + has.z;
    var color = step_of(row, step);
    var own = step_of(row, bright);
    if (part < 1.0) {
        color = mix(step_of(other, step), color, part);
        own = mix(step_of(other, bright), own, part);
    }
    // What lies in shade is purple, what the light behind it touches is cool.
    color *= mix(vec3<f32>(1.0), vec3<f32>(0.80, 0.70, 1.0), clamp(-lit.step * 0.5, 0.0, 1.0));
    color = mix(color, color * vec3<f32>(0.92, 1.02, 1.16) + vec3<f32>(0.03, 0.04, 0.07), lit.rim);
    color *= lit.tint;
    return mix(color, own, has.z);
}

@fragment
fn skin(s: Skin) -> @location(0) vec4<f32> {
    if (s.beyond > 0.0) {
        discard;
    }
    if (s.world.z < view.eye.w) {
        discard;
    }
    let size = vec2<i32>(textureDimensions(grain));
    let relief = textureSampleLevel(grain, smoothly, s.on / vec2<f32>(size), 0.0);
    var normal = normalize(s.normal.xyz);
    let lean = (relief.xyz * 255.0 - 128.0) * 0.01;
    if (dot(lean, lean) > 0.0004) {
        normal = normalize(normal + out_of(i32(s.bone), lean));
    }
    let eye = normalize(view.eye.xyz - s.world);
    let key = normalize(view.up.xyz * 0.66 - view.right.xyz * 0.55 + view.toward.xyz * 0.52);
    let rim = normalize(view.right.xyz * 0.62 - view.toward.xyz * 0.62 + view.up.xyz * 0.35);
    var lit: Lit;
    lit.mirror = max(dot(normal, normalize(key + eye)), 0.0);
    lit.tint = vec3<f32>(0.98, 0.94, 0.95);
    let facing = dot(normal, key);
    // A little of it goes round, as from the walls of a room.
    var light = 0.36 + 0.86 * max(facing, 0.0) + 0.10 * facing;
    if (view.lamp.w > 0.0) {
        let way = view.lamp.xyz - s.world;
        let far = length(way);
        let near = max(1.0 - far / view.lamp.w, 0.0);
        let to = way / max(far, 0.001);
        let falls = near * (0.30 + 0.70 * max(dot(normal, to), 0.0));
        light += falls * 0.8;
        lit.tint += view.shine.rgb * falls * 0.9;
        lit.mirror = max(lit.mirror, max(dot(normal, normalize(to + eye)), 0.0) * near);
    }
    lit.tint = min(lit.tint, vec3<f32>(1.25));
    lit.step = clamp((light - 0.92) * 3.7, -2.3, 1.7) - (1.0 - s.normal.w) * 1.7;
    let grazing = 1.0 - max(dot(normal, eye), 0.0);
    lit.rim = smoothstep(0.45, 0.95, dot(normal, rim)) * smoothstep(0.35, 0.85, grazing);
    lit.step = mix(lit.step, max(lit.step + 1.0, 0.4), lit.rim);
    let tone = relief.a * 6.0;

    // Skins meet in a clean line, not in steps.
    let at = s.on - 0.5;
    let base = vec2<i32>(floor(at));
    let part = at - floor(at);
    let most = size - 1;
    let a = i32(textureLoad(worn, clamp(base, vec2<i32>(0), most), 0).x);
    let b = i32(textureLoad(worn, clamp(base + vec2<i32>(1, 0), vec2<i32>(0), most), 0).x);
    let c = i32(textureLoad(worn, clamp(base + vec2<i32>(0, 1), vec2<i32>(0), most), 0).x);
    let d = i32(textureLoad(worn, clamp(base + vec2<i32>(1, 1), vec2<i32>(0), most), 0).x);
    var color = wears(a, tone, lit, s.world);
    var sheer = textureLoad(skins, vec2<i32>(8, a), 0).w;
    if (a != b || a != c || a != d) {
        let cb = wears(b, tone, lit, s.world);
        let cc = wears(c, tone, lit, s.world);
        let cd = wears(d, tone, lit, s.world);
        color = mix(mix(color, cb, part.x), mix(cc, cd, part.x), part.y);
        sheer = min(sheer, textureLoad(skins, vec2<i32>(8, d), 0).w);
    }
    // Clear at the front and dense at its edges.
    let cover = clamp(1.0 - sheer + sheer * grazing * grazing * 0.8, 0.0, 1.0);
    return vec4<f32>(color * cover, cover);
}

// The shadow on the ground.
struct Shadow {
    @builtin(position) pos: vec4<f32>,
    @location(0) at: vec2<f32>,
};

@vertex
fn ground(@builtin(vertex_index) v: u32) -> Shadow {
    let at = vec2<f32>(f32(v & 1u), f32(v >> 1u)) * 2.0 - 1.0;
    var out: Shadow;
    out.at = at;
    out.pos = view.seen * vec4<f32>(view.foot.xy + at * view.foot.zw, 0.0, 1.0);
    return out;
}

@fragment
fn shade(s: Shadow) -> @location(0) vec4<f32> {
    let far = length(s.at);
    let much = 1.0 - smoothstep(0.15, 1.0, far);
    return vec4<f32>(0.0, 0.0, 0.0, much * 0.42);
}

// Small lights and smoke.
struct Dot {
    @location(0) at: vec3<f32>,
    // Half its width and its height.
    @location(1) half: vec2<f32>,
    // Which shape, which of its kind.
    @location(2) sort: vec2<f32>,
    @location(3) color: vec4<f32>,
    // 1 adds to what is behind it.
    @location(4) glow: f32,
};
struct Speck {
    @builtin(position) pos: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) sort: vec2<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) glow: f32,
};

@vertex
fn fly(@builtin(vertex_index) v: u32, d: Dot) -> Speck {
    let at = vec2<f32>(f32(v & 1u), f32(v >> 1u)) * 2.0 - 1.0;
    var up = view.up.xyz;
    if (d.sort.x > 2.5) {
        // What stands or falls does so from any side.
        up = vec3<f32>(0.0, 0.0, 1.0);
    }
    let world = d.at + view.right.xyz * at.x * d.half.x + up * at.y * d.half.y;
    var out: Speck;
    out.pos = view.seen * vec4<f32>(world, 1.0);
    out.at = at;
    out.sort = d.sort;
    out.color = d.color;
    out.glow = d.glow;
    return out;
}

fn speck(v: i32) -> f32 {
    var h = u32(v) * 374761393u + 668265263u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32((h ^ (h >> 16u)) & 255u) / 255.0;
}

@fragment
fn air(s: Speck) -> @location(0) vec4<f32> {
    var cover = s.color.a;
    var color = s.color.rgb;
    let far = length(s.at);
    let own = i32(s.sort.y);
    if (s.sort.x < 0.5) {
        cover *= 1.0 - smoothstep(0.55, 1.0, far);
    } else if (s.sort.x < 1.5) {
        // A light: a core with a halo.
        cover *= max(1.0 - smoothstep(0.15, 0.4, far), 0.35 * (1.0 - far) * (1.0 - far));
        cover *= step(far, 1.0);
    } else if (s.sort.x < 2.5) {
        // A billow: some balls side by side, lit from above.
        var deep = 0.0;
        var lit = 0.0;
        for (var i = 0; i < 6; i++) {
            let turn = (f32(i) + 0.7 * speck(own * 13 + i)) * 1.2566;
            var away = 0.42 + 0.14 * speck(own * 29 + i);
            var r = 0.32 + 0.16 * speck(own * 53 + i);
            if (i == 5) {
                away = 0.0;
                r = 0.52;
            }
            let q = (s.at - vec2<f32>(cos(turn), sin(turn)) * away) / r;
            let h = 1.0 - dot(q, q);
            if (h > 0.0) {
                let w = h * h * r;
                deep += w;
                lit += w * (0.7 * q.y - 0.4 * q.x + 0.59 * sqrt(h));
            }
        }
        color *= 0.68 + 0.42 * clamp(lit / max(deep, 0.001), 0.0, 1.0);
        cover = (0.2 + 0.5 * cover) * smoothstep((1.0 - cover) * 0.3, (1.0 - cover) * 0.3 + 0.22, deep);
    } else if (s.sort.x < 3.5) {
        // Light that rises.
        let up = s.at.y * 0.5 + 0.5;
        let side = abs(s.at.x) / (1.0 - 0.45 * up);
        let climbs = fract(up * 1.7 - view.up.w * 0.4 + sin(s.at.x * 9.0) * 0.3);
        let streak = 0.72 + 0.28 * smoothstep(0.0, 0.25, climbs) * (1.0 - smoothstep(0.45, 1.0, climbs));
        let core = max(1.0 - side * side, 0.0) * (1.0 - 0.5 * min(side, 1.0));
        cover *= core * (1.0 - up) * (1.0 - 0.7 * up) * smoothstep(0.0, 0.12, up) * streak;
    } else {
        // A streak, thin at its top.
        cover *= (1.0 - smoothstep(0.4, 1.0, abs(s.at.x))) * (0.5 - 0.5 * s.at.y);
    }
    if (cover <= 0.003) {
        discard;
    }
    return vec4<f32>(color * cover, cover * (1.0 - s.glow));
}
