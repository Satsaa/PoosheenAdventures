// Goes before the light in one pass and sorts its pixels by what they need: most lie on plain ground that no lamp gets to,
// and need little of all that light.wgsl knows. So there are several programs of it, each with only a part, and depth says
// which one has a pixel. The renderer names the parts that each has: see `PROGRAMS` in render.rs.

const PROGRAMS = array<u32, 1>(ALL);

// Whether any lamp of its square gets to a pixel or to the air before it, as light.wgsl has it.
fn shone_on(p: vec2<i32>, k: i32, z: i32) -> bool {
    let head = textureLoad(heads, p / 32, 0).x;
    let start = i32(head >> 8u);
    let count = i32(head & 255u);
    let what = sort_of(k);
    if count > 0 && ((what >= 1 && what <= 8) || what == OUTSIDE) {
        // Those are lit as something else is that is near.
        return true;
    }
    let world = p + l.corner;
    let here = vec3<f32>(f32(world.x) + 0.5, f32(world.y + z) + 0.5, f32(z));
    for (var i = 0; i < count; i++) {
        let e = start + i;
        let id = i32(textureLoad(list, vec2<i32>(e % 1024, e / 1024), 0).x);
        let spot = textureLoad(lamps, vec2<i32>(id % 256 * 3, id / 256), 0);
        let off = here.xy - vec2<f32>(0.0, here.z) - vec2<f32>(spot.x, spot.y - spot.z);
        if length(off) * (1.9 / l.k.haze_size) < spot.w || (k != 0 && length(spot.xyz - here) < spot.w) {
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
    var parts = 0u;
    let z = height(p);
    if l.on.x != 0 && shone_on(p, k, z) {
        parts |= LAMPS;
    }
    if l.veil.x > 0.0 {
        parts |= MAGIC;
    }
    if k == 0 {
        return parts;
    }
    if l.spell.x > 0.0 {
        let spell = aura_at(vec2<f32>(footing(p + l.corner, z).xy) + 0.5);
        if spell.much > 0.0 && spell_at(spell.kind, 0).w > 0.0 {
            parts |= MAGIC;
        }
    }
    let open = l.hue.w > 0.0;
    if is_water(what) || what == MELT || what == FALL || (open && l.soil.x > 0.0 && (what == DAMP || what == WET)) {
        parts |= WATERS;
    }
    // What water may stand around or wash over. A span looks for it further down.
    if l.sea.x != 0.0 && (what == SPAN || ((near.z & LIQUIDS) != 0u && (thing || what == 0 || what == EDGE))) {
        parts |= WATERS;
    }
    if open && l.soil.y > 0.0 && any(lies(p + l.corner) >= LEAST) {
        parts |= SNOWS;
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
