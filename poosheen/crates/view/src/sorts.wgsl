// Goes before the light in one pass and sorts its pixels by what they need: most lie on plain ground that no lamp gets to,
// and need little of all that light.wgsl knows. So there are several programs of it, each with only a part, and depth says
// which one has a pixel. The renderer names the parts that each has: see `PROGRAMS` in render.rs.

const PROGRAMS = array<u32, 1>(ALL);

// Whether light of lamps shows on a pixel or in the air before it, as light.wgsl has it. That goes in steps, so what stays
// below the first of them is nothing, however many lamps get there. It is reckoned as if nothing stood in their way.
fn shone_on(p: vec2<i32>, k: i32, z: i32, parts: u32) -> bool {
    let head = textureLoad(heads, p / 32, 0).x;
    let start = i32(head >> 8u);
    let count = i32(head & 255u);
    if count == 0 {
        return false;
    }
    let what = sort_of(k);
    if k != 0 && what == OUTSIDE {
        // That is lit as the wall before it.
        return true;
    }
    // Rock may be taken to be up to a tile higher than it is drawn, see `on_wall`.
    let rock = what >= 1 && what <= 8;
    let slack = select(0.0, 1.5 * l.soil.w, rock);
    let world = p + l.corner;
    let here = vec3<f32>(f32(world.x) + 0.5, f32(world.y + z) + 0.5, f32(z));
    let n = normalize(textureLoad(normals, p, 0).xyz * 255.0 - 128.0);
    // How far the borders of steps may be off at most, see `ragged`.
    let own = textureLoad(paint, p, 0).z * 6.0;
    let off = (0.6 + max(own - 3.0, 0.0) * 0.14) * l.k.fine_ragged;
    let least = 0.499 / (l.k.lamp_steps * (1.0 + off));
    var fire = 0.0;
    var fog = 0.0;
    for (var i = 0; i < count; i++) {
        let e = start + i;
        let id = i32(textureLoad(list, vec2<i32>(e % 1024, e / 1024), 0).x);
        let at = vec2<i32>(id % 256 * 3, id / 256);
        let spot = textureLoad(lamps, at, 0);
        let d = spot.xyz - here;
        let far = length(d);
        let away = 1.0 - length(here.xy - vec2<f32>(0.0, here.z) - vec2<f32>(spot.x, spot.y - spot.z)) / spot.w * (1.9 / l.k.haze_size);
        let left = select(0.0, 1.0 - max(far - slack, 0.0) / spot.w, k != 0);
        if away <= 0.0 && left <= 0.0 {
            continue;
        }
        // Water mirrors the flame itself.
        if (parts & WATERS) != 0u {
            return true;
        }
        let power = textureLoad(lamps, at + vec2<i32>(1, 0), 0).w * l.air.x;
        fog += max(away, 0.0) * max(away, 0.0) * power;
        // Snow lies another way than what is under it, and rock may be bent.
        let meets = select(max(dot(n, d / max(far, 0.001)), 0.0), 1.0, rock || (parts & SNOWS) != 0u);
        if left > 0.0 {
            fire += left * (1.0 - l.k.lamp_fall + l.k.lamp_fall * left) * power * (0.45 + 0.55 * meets);
        }
        if fire * 2.0 >= least || fog >= least {
            return true;
        }
    }
    return false;
}

// Which parts a pixel needs. It may be more than it does.
fn parts_of(p: vec2<i32>, k: i32) -> u32 {
    let what = sort_of(k);
    let thing = (k & 32) != 0;
    let near = nearby(p);
    let open = l.hue.w > 0.0;
    var parts = 0u;
    let z = height(p);
    if l.veil.x > 0.0 {
        parts |= MAGIC;
    }
    if k != 0 {
        if l.spell.x > 0.0 {
            let spell = aura_at(vec2<f32>(footing(p + l.corner, z).xy) + 0.5);
            if spell.much > 0.0 && spell_at(spell.kind, 0).w > 0.0 {
                parts |= MAGIC;
            }
        }
        if is_water(what) || what == MELT || what == FALL {
            parts |= WATERS;
            // As far as `to_bank` and `bank_in` look.
            if (near.z & BANKS) != 0u {
                parts |= SHORES;
            }
        }
        if open && l.soil.x > 0.0 && (what == DAMP || what == WET) && puddle(vec2<f32>(p + l.corner), what) > -SHORE {
            parts |= WATERS | SHORES;
        }
        // What water may stand around or wash over. A span looks for it further down.
        if l.sea.x != 0.0 && (what == SPAN || ((near.z & LIQUIDS) != 0u && (thing || what == 0 || what == EDGE))) {
            parts |= WATERS | SHORES;
        }
        // Thin snow lies in patches, and most ground between them has none.
        if open && l.soil.y > 0.0 && snowy(p, k, near.z) {
            parts |= SNOWS;
        }
    }
    if l.on.x != 0 && shone_on(p, k, z, parts) {
        parts |= LAMPS;
    }
    return parts;
}

@fragment
fn fs_sort(@builtin(position) pos: vec4<f32>) -> @builtin(frag_depth) f32 {
    let p = vec2<i32>(floor(pos.xy));
    let k = kind(p);
    let parts = parts_of(p, k);
    // Around what is looked at only what shines counts, and most of it does not: metal, flames and snow may.
    if parts == 0u && !(all(p >= l.eye.xy) && all(p < l.eye.xy + l.eye.zw)) {
        let metal = (k & 32) != 0 && textureLoad(normals, p, 0).w > 0.65;
        if k == 0 || (!metal && textureLoad(rest, p, 0).w <= 0.0) {
            return 0.0;
        }
    }
    // The first that has them all: those with less come first.
    var all_of = PROGRAMS;
    var i = 0;
    while (parts & ~all_of[i]) != 0u {
        i++;
    }
    return f32(i + 1) / 16.0;
}
