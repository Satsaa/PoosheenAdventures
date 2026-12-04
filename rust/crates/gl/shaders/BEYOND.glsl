// ---- what shows where nothing is drawn (the map's background), by `content::map_edge` of the kind
// of map (uBeyond): 1 the surroundings (the sea and land past an outdoor map's edge, in main), 2 open
// sky, 3 the mass at the map's edge (drawn into the G-buffer as terrain, `render::edges::mass_beyond`,
// and lit as the rest of the scene: past its reach, the plain dark). (Spliced into LIGHT_FS.)
uniform float uBeyond;

// smooth value noise
float vnoise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  vec2 u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

// the light on flat ground facing up: ambient and the key
vec3 flatLight() { return mix(uAmbBot, uAmbTop, 1.0) * uAmbK + uKeyCol * uSunK * toon(max(uKeyDir.z, 0.0)); }

// How much cloud a bank far below has at q (layer px): over BANK is cloud.
const float BANK = 0.66;
float bank(vec2 q) { return vnoise(q / 92.0) * 0.62 + vnoise(q / 31.0) * 0.38; }

// Open sky: the sky's gradient lit as the air is, and banks of cloud drifting far below at two
// depths that move slower than the ground, in ground px. Each is drawn as flat tones with a lit top
// and a dusky underside, and the farther the bank the more of the sky's blue haze lies over it, so
// they read as far below the cloud land rather than as more of it.
vec3 skyBelow(vec3 bg, vec2 dp) {
  vec3 air = flatLight();
  vec3 sky = bg * (0.45 + 1.1 * air);
  for (int layer = 0; layer < 2; layer++) {
    float depth = layer == 0 ? 0.32 : 0.55;            // how fast it moves with the ground
    float haze = layer == 0 ? 0.74 : 0.58;             // how much sky lies over it
    vec2 q = floor(dp * depth) + vec2(uTime * uMotion * (layer == 0 ? 1.5 : 3.0), float(layer) * 517.0);
    float c = bank(q);
    if (c <= BANK) continue;
    float tone = c > BANK + 0.06 ? 0.92 : 0.8;
    if (bank(q - vec2(0.0, 3.0)) <= BANK) tone = 1.05;        // lit top
    else if (bank(q + vec2(0.0, 4.0)) <= BANK) tone = 0.62;   // underside
    vec3 col = vec3(0.78, 0.84, 0.96) * tone * (0.35 + 0.85 * air);
    sky = mix(sky, mix(col, sky, haze), 0.75);
  }
  return sky;
}
