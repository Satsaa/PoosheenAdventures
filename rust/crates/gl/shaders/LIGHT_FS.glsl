#version 300 es
precision highp float;
precision highp int;

uniform sampler2D gA, gN, gE, gT, uMask, uGhost;
uniform vec2 uOff;
uniform float uK;
uniform float uTop;
uniform vec2 uIS;
uniform vec3 uKeyDir, uKeyCol, uAmbTop, uAmbBot, uBg0, uBg1, uFogTint, uGhostTint;
uniform vec4 uLP[32];
uniform vec4 uLC[32];
uniform int uNL;
uniform float uTime, uFresh, uMotion, uHdr, uRock, uShadowLen;
uniform sampler2D uCast;
uniform sampler2D uSh0, uSh1, uSh2;   // sun shadow maps: the sun, and a little to either side of it (soft edges)
uniform vec2 uCastO;      // caster map origin (world tiles)
uniform float uCastR;     // caster px per tile
uniform vec2 uCastSize;
uniform vec3 uSeaAvg;     // average colour of the deep-water tile texture
uniform vec3 uSun;        // direction toward the sun (x east, y south, z up), normalized
uniform float uDepth;      // the layer's depth: how many tiles of height a tile of ground lift counts as, for sun shadows
uniform float uShadowMode, uShadowStr, uShadowSoft, uTerrainSh, uContact, uAmbK, uSunK, uPointK, uSea;
uniform float uFogDark, uFogDesat, uWaterK, uFoamK, uGlintK, uGlintPL;
uniform float uTexS;   // texels per px of the tile grid (texture resolution / 16): lighting, shadows and water keep to that grid
uniform vec4 uGlintP; // water speculars: density, cells per tile, crest focus, low-sun boost
uniform sampler2D uOvA;
uniform float uOvP, uOvTop;
uniform vec2 uOvSize;
uniform int uLSN;          // how many of the first (strongest) lights cast shadows
uniform float uCastOn;     // 1: the caster map was drawn this frame
uniform float uLSK, uLSSoft;
uniform vec4 uGhost0;   // on, ghost top (dim px), ghost overview px per dim px
uniform vec2 uGhostSize;
out vec4 o;
float dh(vec4 n) { return n.a * 255.0 / 40.0 - 1.0; }
// what is over world point q: (terrain height, top of what stands there, its underside), in tiles
vec3 castAt(vec2 q) {
  vec2 uv = (q - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return vec3(-9.0, -9.0, 9.0);
  vec4 c = texelFetch(uCast, ivec2(uv), 0);
  // the ground's height is read smoothly between the map's texels: read texel by texel, a ray that
  // skims a slope is over it on one texel and under it on the next, and the shadow comes out hatched
  float g = texture(uCast, uv / vec2(textureSize(uCast, 0))).g;
  return vec3(g, c.r, 1.0 - c.b) * 255.0 / 20.0;
}
// Is P in the sun's shadow? m is a shadow map for one sun direction (SUNSHADOW_FS): for every point of
// the caster map, the highest ground and the span of what stands there as seen along the ray toward
// the sun, each lowered by how far the ray has climbed when it gets there.
// What is over world point q for point lights (tiles, the ground's level scaled by the layer's depth
// as for the sun): the ground with wall faces as their slope (a torch hangs on a face and lights the
// face itself), and the top and underside of what stands there.
vec3 castLit(vec2 q) {
  vec2 uv = (q - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return vec3(-9.0, -9.0, 9.0);
  vec4 c = texelFetch(uCast, ivec2(uv), 0) * 255.0 / 20.0;
  float g = texture(uCast, uv / vec2(textureSize(uCast, 0))).a * 255.0 / 20.0;
  return vec3(g, c.r, 255.0 / 20.0 - c.b);
}
float sunOcc(sampler2D m, vec3 P) {
  vec2 uv = (P.xy - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return 0.0;
  vec4 c = texelFetch(m, ivec2(uv), 0);
  // the ground read smoothly between texels, as castAt does
  float g = texture(m, uv / vec2(textureSize(m, 0))).g * 255.0 / 20.0;
  float top = c.r * 255.0 / 20.0, bot = (1.0 - c.b) * 255.0 / 20.0;
  return (g * uTerrainSh > P.z + 0.03 || (top > P.z + 0.03 && bot <= P.z + 0.03)) ? 1.0 : 0.0;
}
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
// ---- water: broad slow swells (world space, a few tiles long), rare drifting foam streaks
float swell(vec2 w, float t) {
  return sin(w.x * 0.55 + w.y * 0.32 - t * 0.45) * 0.6 + sin(w.x * 0.21 - w.y * 0.62 + t * 0.31) * 0.4;
}
vec2 swellGrad(vec2 w, float t) {
  return vec2(cos(w.x * 0.55 + w.y * 0.32 - t * 0.45) * 0.33 + cos(w.x * 0.21 - w.y * 0.62 + t * 0.31) * 0.084,
              cos(w.x * 0.55 + w.y * 0.32 - t * 0.45) * 0.19 - cos(w.x * 0.21 - w.y * 0.62 + t * 0.31) * 0.25);
}
// a few short 1 px foam streaks per screen that drift and fade in and out (never a per-pixel hash)
float foamStreak(vec2 w, float t) {
  vec2 cs = vec2(3.0, 1.5);
  vec2 g = (w + vec2(t * 0.12, 0.0)) / cs;
  vec2 id = floor(g), f = fract(g);
  float h = hash(id);
  if (h > 0.3) return 0.0;
  float life = sin(t * 0.45 + h * 40.0);
  if (life < 0.35) return 0.0;
  float y0 = 0.25 + hash(id + 3.1) * 0.5, x0 = 0.1 + hash(id + 7.7) * 0.4, len = 0.18 + hash(id + 1.3) * 0.25;
  float row = abs(floor(f.y * cs.y * 16.0) - floor(y0 * cs.y * 16.0));
  return step(row, 0.5) * step(x0, f.x) * step(f.x, x0 + len) * (life - 0.35) / 0.65;
}
// deep-sea albedo and normal at world point w (shared by sea tiles and the sea past the map edge)
vec3 seaAlbedo(vec2 w, float dist, float t, out vec3 n) {
  vec2 q = floor(w * 16.0 * uTexS) / (16.0 * uTexS);   // stay on the pixel grid
  float sw = swell(q, t);
  float band = floor(sw * 1.4 + 0.5) / 1.4;
  float far = smoothstep(2.0, 8.0, dist);
  vec3 base = vec3(0.07, 0.2, 0.38) * (1.0 + band * 0.1) * mix(1.0, 0.8, far);
  vec2 gr = swellGrad(q, t) * 0.18 * (1.0 - far * 0.5);
  n = normalize(vec3(-gr, 1.0));
  return base;
}

// occlusion of the segment from surface point P to point light Lp over the world height map
float lightOcc(vec3 P, vec3 Lp) {
  vec2 dxy = Lp.xy - P.xy;
  float len = length(dxy);
  if (len < 0.3) return 0.0;
  // Step a fixed distance in the world from the lit point: every 0.1 tile, so a one-tile wall or a
  // pillar never falls between two samples, and the samples move smoothly with the point. (A fixed
  // number of steps per ray moved every sample at once wherever the count changed, and the edge of
  // a pillar's shadow came out in steps.)
  // A light carried by something standing (the boss, a wisp, a lit chest) sits in or on that thing's
  // own column in the caster map, and every ray from beyond it to the light passes through it: it
  // would shadow its own light over everything behind it, ending in a hard line at its row. The map
  // does not say what drew a texel, so the light's carrier is what stands at the light, walking out
  // along the ray until the ray leaves it; the ray is not shadowed by that part of it.
  float own = 0.0;
  for (int k = 0; k <= 30; k++) {
    float s = float(k) * 0.1;
    if (s >= len) break;
    vec3 c = castLit(Lp.xy - dxy * (s / len));
    if (c.y <= c.z) {
      if (own > 0.0 || k >= 2) break;
      continue;
    }
    own = s + 0.1;
  }
  float occ = 0.0;
  for (int k = 1; k <= 96; k++) {
    float t = float(k) * 0.1;
    // Only the light's own fixture is exempt (a torch bracket, a crystal). This used to skip
    // 0.55 tile, which is most of the wall a torch hangs on, and let its light through that wall.
    if (len - t < 0.22) break;
    float u = t / len;
    vec3 c = castLit(P.xy + dxy * u);
    float zr = mix(P.z, Lp.z, u);
    // the ray is blocked by ground above it, or by something standing there whose volume it passes through
    occ = max(occ, max(smoothstep(0.02, 0.05 + uLSSoft * 0.35, c.x * uTerrainSh - zr), smoothstep(0.02, 0.05 + uLSSoft * 0.35, c.y - zr) * step(c.z, zr + 0.03) * step(own, len - t)));
    if (occ >= 0.999) break;
  }
  return occ;
}
float toon(float x) { return smoothstep(0.02, 0.07, x) * 0.36 + smoothstep(0.28, 0.34, x) * 0.34 + smoothstep(0.6, 0.66, x) * 0.30; }
// Point lights: the same bands near the light, but the first one fades in over the whole outer part of
// the light's reach instead of switching on at once. (With the sun's curve, a torch half a tile
// above the floor ended in a hard line three tiles out, stepped along the floor's blocks.)
float toonPoint(float x) { return smoothstep(0.0, 0.07, x) * 0.36 + smoothstep(0.28, 0.34, x) * 0.34 + smoothstep(0.6, 0.66, x) * 0.30; }
void main() {
  ivec2 fc = ivec2(gl_FragCoord.xy);
  vec4 A = texelFetch(gA, fc, 0);
  vec2 dp = (gl_FragCoord.xy - uOff) / uK;
  vec2 sp = uK > uTexS ? (floor(dp * uTexS) + 0.5) / uTexS : dp;
  float X = sp.x / 16.0, Ys = (sp.y - uTop) / 16.0;
  if (A.a < 0.5) {
    vec3 bg = mix(uBg0, uBg1, gl_FragCoord.y / uIS.y);
    if (uSea > 0.0) {
      // open sea continuing past the map edge: the same model as the deep-water tiles, no seam
      float tt = uTime * uMotion * uWaterK;
      vec2 wq = vec2(sp.x, sp.y - uTop) / 16.0;
      vec3 sn;
      // distance to land continues the in-map value across the boundary, so there is no seam
      ivec2 msz = textureSize(uMask, 0);
      vec2 cl = clamp(floor(wq), vec2(0.0), vec2(msz) - 1.0);
      vec4 em = texelFetch(uMask, ivec2(cl), 0);
      int ec = int(em.b * 255.0 + 0.5);
      float edist = (int(em.a * 255.0 + 0.5) == 2 && ec >= 16) ? float(ec - 16) : 15.0;
      float outD = length(wq - cl - 0.5);
      if (int(em.a * 255.0 + 0.5) == 2) {
        // beyond a sea edge: open sea
        vec3 sa = seaAlbedo(wq, edist + outD, tt, sn);
        float fo = foamStreak(wq, tt) * uFoamK * 0.4 * smoothstep(0.35, 0.9, uK);
        sa = mix(sa, vec3(0.62, 0.7, 0.75), fo);
        float nlk = max(dot(sn, uKeyDir), 0.0);
        bg = sa * (mix(uAmbBot, uAmbTop, sn.z * 0.5 + 0.5) * uAmbK + uKeyCol * uSunK * toon(nlk));
      } else {
        // beyond a land edge (mountain range, thicket, wastes): continue the edge's terrain as chunky
        // pixel noise in its own colours, dimmed with distance
        vec2 ouv = (vec2(cl.x + 0.5, cl.y + 0.5 + uOvTop) * uOvP) / uOvSize;
        vec3 ec0 = textureLod(uOvA, ouv, 3.0).rgb;   // blurred edge colour: no stripes from single edge pixels
        vec2 g2 = floor(wq * 4.0);
        float nb = hash(floor(wq * 0.7)) * 0.5 + hash(floor(wq * 1.6)) * 0.3 + hash(g2) * 0.2;
        vec3 la = ec0 * (0.7 + nb * 0.55);
        float lift = step(0.62, hash(floor(wq * 1.6) + 7.0));
        vec3 ln = normalize(vec3(hash(g2 + 1.0) - 0.5, hash(g2 + 2.0) - 0.5 - lift * 0.4, 1.0));
        float dim2 = mix(1.0, 0.45, 1.0 - exp(-outD / 14.0));
        bg = la * dim2 * (mix(uAmbBot, uAmbTop, ln.z * 0.5 + 0.5) * uAmbK + uKeyCol * uSunK * toon(max(dot(ln, uKeyDir), 0.0)));
      }
      if (em.r > 0.5) {
        float l = dot(bg, vec3(0.3, 0.59, 0.11));
        bg = mix(bg * (1.0 - uFogDark), vec3(l) * uFogTint * (1.0 - uFogDark) * 1.6, uFogDesat);
      }
    }
    if (uRock > 0.0) {
      float n = hash(floor(dp / 5.0)) * 0.45 + hash(floor(dp / 23.0)) * 0.55;
      bg *= 0.55 + n * 0.9;
    }
    if (uGhost0.x > 0.0) {
      vec2 guv = vec2(dp.x, dp.y - uTop + uGhost0.y) * uGhost0.z / uGhostSize;
      if (guv.x > 0.0 && guv.y > 0.0 && guv.x < 1.0 && guv.y < 1.0) {
        vec4 g = textureLod(uGhost, guv, uGhost0.w) * 0.5 + textureLod(uGhost, guv, uGhost0.w + 1.0) * 0.5;
        float gl2 = dot(g.rgb, vec3(0.3, 0.59, 0.11));
        bg = mix(bg, mix(vec3(gl2), g.rgb, 0.5) * uGhostTint, clamp(g.a * 1.2, 0.0, 1.0) * 0.4);
      }
    }
    o = vec4(bg * uHdr, 1.0);
    return;
  }
  vec4 Nn = texelFetch(gN, fc, 0);
  vec3 N = normalize(Nn.rgb * 2.0 - 1.0);
  float h = dh(Nn);
  vec4 E = texelFetch(gE, fc, 0);
  int matRaw = int(E.a * 255.0 + 0.5);
  int mat = matRaw >= 128 ? matRaw - 128 : matRaw;
  vec4 Tt = texelFetch(gT, fc, 0);
  ivec3 tb = ivec3(Tt.rgb * 255.0 + 0.5);
  bool face = (tb.z & 128) != 0;
  tb.z &= 63;   // (the two high bits mark wall faces and fixtures, for the caster map)
  ivec2 tile = ivec2(tb.x + (tb.z & 15) * 256, tb.y + (tb.z >> 4) * 256);
  vec4 M = texelFetch(uMask, tile, 0);
  float fog = M.r, fresh = M.g;
  // The map is a flat grid: a pixel of ground is where it is drawn. What stands on the ground is
  // drawn higher up the screen by its height above that ground (hp); h is its height in the world.
  float hp = Tt.a * 255.0 / 40.0;
  vec3 P = vec3(X, Ys + hp, h);
  float t = uTime * uMotion * uWaterK;
  vec3 emi = E.rgb * 1.8;
  int flowC = int(M.b * 255.0 + 0.5), wk = int(M.a * 255.0 + 0.5);
  float waterGlint = 0.0;
  if (mat == 1) {
    vec2 q = floor(P.xy * 16.0 * uTexS) / (16.0 * uTexS);
    float zf = smoothstep(0.35, 0.9, uK);   // fine detail fades out when zoomed out (no moire)
    if (wk == 2) {
      // deep sea: dark readable blue, broad slow swells, rare foam streaks; darker far from land
      float dist = flowC >= 16 ? float(flowC - 16) : 0.0;
      vec3 sn;
      // the tile's own texture carries the detail; the swell model sets tone and shading, the same
      // as for the open sea past the map's edge (whose flat colour is this texture's average)
      A.rgb = A.rgb / max(uSeaAvg, vec3(0.004)) * seaAlbedo(P.xy, dist, t, sn);
      N = sn;
      float fo = foamStreak(P.xy, t) * uFoamK * zf * (1.0 - smoothstep(2.0, 10.0, dist) * 0.6);
      A.rgb = mix(A.rgb, vec3(0.62, 0.7, 0.75), fo);
      waterGlint = step(0.78 * uGlintP.z, swell(q, t)) * step(1.0 - 0.015 * uGlintP.x, hash(floor(P.xy * uGlintP.y))) * zf;
    } else {
      // swimmable water: lighter, clearer and calmer
      float sw = swell(q * 1.3, t * 0.7);
      A.rgb *= 1.0 + floor(sw * 1.2 + 0.5) / 1.2 * 0.05;
      N = normalize(vec3(-swellGrad(q * 1.3, t * 0.7) * 0.06, 1.0));
      if (flowC > 0 && flowC < 16) {
        // river: a few long, soft streaks drifting downstream
        vec2 fd = flowC == 1 ? vec2(0.0, -1.0) : flowC == 2 ? vec2(1.0, 0.0) : flowC == 3 ? vec2(0.0, 1.0) : vec2(-1.0, 0.0);
        float along = dot(q, fd), across = dot(q, vec2(-fd.y, fd.x));
        float lane = floor(across * 16.0 / 3.0);
        float st = fract(along * 0.35 - t * 0.35 + hash(vec2(lane, 1.0)) * 7.0);
        emi += vec3(0.1, 0.14, 0.17) * smoothstep(0.7, 0.95, st) * (1.0 - smoothstep(0.95, 1.0, st)) * step(0.72, hash(vec2(lane, 2.0))) * zf * uFoamK;
      }
      waterGlint = step(0.85 * uGlintP.z, sw) * step(1.0 - 0.008 * uGlintP.x, hash(floor(P.xy * uGlintP.y))) * zf;
    }
    if (uRock > 0.0) {
      // underground water: a soft, banded caustic glow
      float c = floor((0.5 + 0.5 * sin(q.x * 1.7 + t * 0.6) * sin(q.y * 1.4 - t * 0.7)) * 3.0) / 3.0;
      emi += vec3(0.03, 0.1, 0.14) * (0.6 + c);
    }
  } else if (mat == 7) {
    // falling water: bright streaks scrolling down the face, per texel column
    float col = floor(dp.x);
    float r = hash(vec2(col, 3.0));
    float v = fract(dp.y / 16.0 * 0.8 - t * (0.9 + r * 0.6) + r * 7.0);
    emi += (vec3(0.22, 0.3, 0.34) * smoothstep(0.6, 0.95, v) * step(0.55, r) * (uMotion > 0.0 ? 1.0 : 0.4) + vec3(0.04, 0.08, 0.12)) * smoothstep(0.35, 0.9, uK);
    N = normalize(vec3(0.0, 0.7, 0.7));
  } else if (mat == 8) {
    // surf: a thin foam line hugging the coast, breathing in and out (kept below the bloom threshold)
    A.rgb *= 0.78 + 0.2 * sin(t * 1.3 + floor(P.x * 4.0) * 0.9 + floor(P.y * 4.0) * 0.7);
  } else if (mat == 2) {
    vec2 q = floor(P.xy * 8.0) / 8.0;
    emi *= 0.75 + 0.35 * sin(t * 1.8 + q.x * 2.1 + q.y * 1.7) + 0.15 * sin(t * 3.7 + q.y * 5.0);
  } else if (mat == 3) {
    N = normalize(N + vec3(sin(P.y * 2.0 + t * 0.4), 0.0, 0.0) * 0.1);
  }
  // key light with height-field shadow march toward the light
  float nl = dot(N, uKeyDir);
  if (mat == 5 || mat == 3) nl = (nl + 0.4) / 1.4;
  float sh = 1.0;
  if (uShadowMode > 0.5 && uSun.z > 0.02) {
    float gS = 16.0 * uTexS;
    // the height of this pixel in the shadow maps' terms: the ground there as the caster map has it
    // (its level scaled by the layer's depth; a wall face as high as the top it falls from), and
    // what stands on the ground at its own height above it
    float zs = castAt(P.xy).x + hp;
    vec3 Pg = vec3((floor(P.x * gS) + 0.5) / gS, (floor(P.y * gS) + 0.5) / gS, zs + 0.02);
    float occ0 = sunOcc(uSh0, Pg);
    // soft edges: the sun a little to either side
    if (uShadowSoft > 0.0) occ0 = (occ0 * 2.0 + sunOcc(uSh1, Pg) + sunOcc(uSh2, Pg)) * 0.25;
    sh = 1.0 - occ0 * uShadowStr;
  }
  // contact occlusion from nearby higher pixels
  float occ = 0.0;
  float r1 = 5.0 * uK;
  occ += clamp(dh(texelFetch(gN, clamp(fc + ivec2(-int(r1), 0), ivec2(0), ivec2(uIS) - 1), 0)) - h, 0.0, 0.6);
  occ += clamp(dh(texelFetch(gN, clamp(fc + ivec2(int(r1), 0), ivec2(0), ivec2(uIS) - 1), 0)) - h, 0.0, 0.6);
  occ += clamp(dh(texelFetch(gN, clamp(fc + ivec2(0, -int(r1)), ivec2(0), ivec2(uIS) - 1), 0)) - h, 0.0, 0.6);
  occ += clamp(dh(texelFetch(gN, clamp(fc + ivec2(0, -int(r1 * 2.0)), ivec2(0), ivec2(uIS) - 1), 0)) - h, 0.0, 0.6);
  if (N.z < 0.5) occ *= 0.25; // walls facing the camera: only contact shadow from what is in front
  float ao = 1.0 - min(occ * 0.55, 0.6) * uContact / 0.6;
  vec3 amb = mix(uAmbBot, uAmbTop, N.z * 0.5 + 0.5) * ao * uAmbK;
  // dynamic objects (chests, doors, NPCs, gates) get a lift + rim so they stay easy to spot
  float isObj = matRaw >= 128 ? 1.0 : 0.0;
  amb += vec3(0.3, 0.28, 0.34) * isObj;
  vec3 key = uKeyCol * uSunK * toon(max(nl, 0.0)) * sh;
  vec3 V = vec3(0.0, 0.7071, 0.7071);
  bool shiny = mat == 1 || mat == 4 || mat == 7;
  vec3 spec = vec3(0.0);
  if (mat == 1) {
    // sparse glints on swell crests, mostly when the sun or moon is low
    float lowK = 1.0 - smoothstep(0.25, 0.75, uKeyDir.z);
    spec += uKeyCol * waterGlint * sh * uGlintK * (0.12 + 0.3 * lowK * uGlintP.w);
  } else if (shiny) {
    vec3 hv = normalize(uKeyDir + V);
    spec += uKeyCol * step(0.965, dot(N, hv)) * sh * 0.6;
  }
  vec3 pl = vec3(0.0);
  // heights for point lights, the same as for the sun: the ground's level scaled by the layer's depth
  // (a room's walls stand two tiles tall on screen; unscaled they were lower than the torches on
  // them, and torchlight went over them onto the tops of walls beyond)
  float zl = uCastOn > 0.5 ? castLit(P.xy).x + hp : P.z;
  for (int i = 0; i < 32; i++) {
    if (i >= uNL) break;
    vec4 L = uLP[i];
    vec3 d = L.xyz - P;
    float dist = length(d);
    float att = clamp(1.0 - dist / L.w, 0.0, 1.0);
    if (att <= 0.0) continue;
    att *= att;
    vec3 l = d / max(dist, 1e-3);
    float nd = dot(N, l);
    // the light's height in those terms (it hangs above the ground under it by what it always did)
    float lz = uCastOn > 0.5 ? L.z + castLit(L.xy).x * (1.0 - 1.0 / uDepth) : L.z;
    // A surface above the light and facing up (wall tops, cliff tops) gets nothing from it. A wall
    // face leans back (its normal points well up) but is not a top: the face a light hangs on or
    // stands in front of is lit above the light as well as below it. A face's pixels carry the tile
    // its foot stands on, so that face is the one with its foot on the light's row or the row
    // behind it, and the part of it drawn up the screen from the light; the faces of walls further
    // back stay dark, and the walls beside it fade out below the light rather than end in a line.
    if (zl > lz + 0.04 && N.z > 0.6) {
      float front = L.y - float(tile.y);
      if (!face || front < -0.25 || front > 1.25) continue;
      att *= smoothstep(L.y + 0.6, L.y, P.y);
      if (att <= 0.0) continue;
    }
    float lo = (i < uLSN) ? lightOcc(vec3(P.xy, zl + 0.03), vec3(L.xy, lz)) * uLSK : 0.0;
    if (mat == 5 || mat == 3) nd = (nd + 0.4) / 1.4;
    float pul = uLC[i].w > 0.0 ? 0.72 + 0.28 * sin(uTime * uMotion * uLC[i].w + L.x * 3.1 + L.y) : 1.0;
    pl += uLC[i].rgb * uPointK * toonPoint(max(nd, 0.0) * att * 1.6) * pul * (1.0 - lo);
    if (shiny && mat != 1) {
      vec3 hv = normalize(l + V);
      spec += uLC[i].rgb * step(0.93, dot(N, hv)) * att * 0.8 * pul;
    }
    if (mat == 1) spec += uLC[i].rgb * waterGlint * att * 0.6 * pul * uGlintPL;
  }
  if (fog > 0.5) { pl *= 0.25; spec *= 0.2; emi *= 0.35; }
  vec3 c = A.rgb * (amb + key + pl) + spec + emi;
  c += isObj * vec3(1.0, 0.85, 0.6) * pow(1.0 - clamp(dot(N, V), 0.0, 1.0), 3.0) * 0.35;
  if (fog > 0.5) {
    // unreachable: read the map from a flat, desaturated, cool version (independent of the mood's darkness)
    float l = dot(A.rgb * (0.55 + 0.45 * max(N.z, 0.0)) + E.rgb * 0.25, vec3(0.3, 0.59, 0.11));
    vec3 grey = vec3(l) * uFogTint * (1.0 - uFogDark) * 1.6;
    c = mix(c * (1.0 - uFogDark), grey, uFogDesat);
  }
  c += fresh * uFresh * (A.rgb * vec3(1.3, 0.8, 0.35) + vec3(0.35, 0.17, 0.04));
  o = vec4(c * uHdr, 1.0);
}