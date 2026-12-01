#version 300 es
precision highp float;
precision highp int;

uniform sampler2D uA, uN, uE;
uniform sampler2D uOcc;          // terrain tile ids of the screen (copied)
uniform sampler2D uHB;           // terrain sheet: G = each ground texel's blend height (terrain draws only)
uniform int uOccOn;

uniform sampler2D uLift;
uniform sampler2D uFace;          // terrain sheet: the face each texel of a baked wall piece shows (bake walls.rs face_code)
uniform vec4 uWallP, uWallL;
uniform float uFloor;             // lift (px) of the lowest ground on the map: no face is deeper than the step down to it
// The loaded tile and how far around it lower ground can shape it. Its neighbours are read from the
// lift texture where they are needed: held in arrays (15 x 15 of them at the widest), they cost every
// fragment of every draw this program makes, the props and characters drawn each frame included, the
// memory of the largest case.
ivec2 nbT;
float nbL0, nbK0;
vec2 nbFit;
int nbR;                          // how many tiles away lower ground can still shape the loaded tile
// the tile (i, j) from the loaded one: its lift (px) and its kind; off the map, no ground (void)
vec2 nb(int i, int j) {
  ivec2 q = nbT + ivec2(i, j), sz = textureSize(uLift, 0);
  if (q.x < 0 || q.y < 0 || q.x >= sz.x || q.y >= sz.y) return vec2(0.0, 1.0);
  vec4 v = texelFetch(uLift, q, 0);
  return vec2(v.r * 255.0, floor(v.g * 255.0 + 0.5));
}
// how many levels a step of dL px spans, as its face counts them: at least one (levels_in in core/shape)
float levelsIn(float dL) { return max(1.0, floor(dL / 6.4 + 0.2)); }
// the run of a face toward ground dL px lower: the wall table's run per level times the levels of the
// step (a lip is a bevel: the same whatever the step), or a bank's into liquid on its own level
float runOf(bool sideways, bool south, float kq, float dL, bool lip, bool walk) {
  if (kq > 1.5 && dL <= 4.0) return 4.0;   // a bank into water or lava on its own level
  if (walk) return 0.0;
  vec4 W = lip ? uWallL : uWallP;
  float per = sideways ? W.w : south ? W.x : W.z;
  return lip ? per : per * levelsIn(dL);
}
// how many tiles away lower ground can shape a tile whose top is at L (WallPatterns::reach)
int reachOf(float L) {
  float d = L - uFloor;
  if (d <= 0.0) return 0;
  float deepest = max(max(max(max(uWallP.x, uWallP.z), uWallP.w) * levelsIn(d), max(max(uWallL.x, uWallL.z), uWallL.w)), 4.0);
  return min(int(ceil(deepest / 16.0 - 1e-6)), 6);
}
void loadNb(ivec2 t) {
  ivec2 sz = textureSize(uLift, 0);
  vec4 c0 = texelFetch(uLift, clamp(t, ivec2(0), sz - 1), 0);
  nbT = t;
  nbFit = c0.ba;
  nbL0 = c0.r * 255.0; nbK0 = floor(c0.g * 255.0 + 0.5);
  bool walk = mod(nbK0, 32.0) >= 15.5;
  // (walkable ground only banks into liquid, a bank's run from it)
  nbR = mod(nbK0, 4.0) > 0.5 ? 0 : walk ? 1 : reachOf(nbL0);
}
// Surface lift (px) at point p (px, relative to the centre tile's corner) of the loaded tile.
// dir: 0 top, 1 faces south, 2 faces north, 3 faces west, 4 faces east, 5..8 a 45 degree cut that
// faces NE, SE, SW, NW; lowL: the ground it rises from.
// (the twin of over() in core/shape. How much a tile's faces are scaled so that a top is always
// left is worked out there, once per tile, and arrives in the lift texture.)
float terrH(vec2 p, out int dir, out float lowL, out float run) {
  float L = nbL0, K = nbK0;
  dir = 0; lowL = L; run = 0.0;
  if (mod(K, 4.0) > 0.5) return L;
  bool walk = mod(K, 32.0) >= 15.5;   // walkable ground: only banks into liquid beside it
  bool lip = mod(K, 8.0) >= 3.5;
  float sx = nbFit.x, sy = nbFit.y;
  float h = L;
  // the faces down to each lower tile around
  for (int j = -nbR; j <= nbR; j++) for (int i = -nbR; i <= nbR; i++) {
    if (i == 0 && j == 0) continue;
    vec2 q = nb(i, j);
    float Lq = q.x;
    if (Lq >= L) continue;
    float kq = mod(q.y, 4.0);
    if (kq > 0.5 && kq < 1.5) continue;
    float dL = L - Lq;
    if (walk && (kq < 1.5 || dL > 4.0)) continue;
    if (i != 0 && j != 0) {
      // past two tiles cut at 45 degrees: the wall there is their diagonal, not a square corner
      vec2 a = nb(i, j - (j > 0 ? 1 : -1)), b = nb(i - (i > 0 ? 1 : -1), j);
      if (a.y >= 31.5 && b.y >= 31.5 && a.x >= L && b.x >= L) continue;
    }
    float ox = float(i) * 16.0, oy = float(j) * 16.0;
    float gx = max(max(ox - p.x, p.x - (ox + 16.0)), 0.0);
    float gy = max(max(oy - p.y, p.y - (oy + 16.0)), 0.0);
    float rx = runOf(true, false, kq, dL, lip, walk) * sx;
    float ry = runOf(false, j > 0, kq, dL, lip, walk) * sy;
    float dx = gx <= 0.0 ? 0.0 : (rx < 0.25 ? 9.0 : gx / rx);
    float dy = gy <= 0.0 ? 0.0 : (ry < 0.25 ? 9.0 : gy / ry);
    float hq = Lq + dL * min(max(dx, dy), 1.0);
    if (hq < h) {
      h = hq; lowL = Lq;
      if (dx >= dy) { dir = i < 0 ? 3 : 4; run = rx; } else { dir = j > 0 ? 1 : 2; run = ry; }
    }
  }
  // the cut halves of tiles cut at 45 degrees around, as low as the higher of the two tiles beside
  // the cut corner (the twin of cutsOf() and the cut lows of lowsOf() in core/shape)
  for (int j = -nbR; j <= nbR; j++) for (int i = -nbR; i <= nbR; i++) {
    vec2 q = nb(i, j);
    if (q.y < 31.5 || mod(q.y, 4.0) > 0.5 || q.x < L) continue;
    float top = q.x;
    for (int c = 0; c < 4; c++) {
      int ex = c < 2 ? 1 : -1, ey = (c == 1 || c == 2) ? 1 : -1;
      vec2 a = nb(i + ex, j), b = nb(i, j + ey);
      float ka = mod(a.y, 4.0), kb = mod(b.y, 4.0);
      if ((ka > 0.5 && ka < 1.5) || (kb > 0.5 && kb < 1.5) || a.x >= top || b.x >= top) continue;
      float Lc = max(a.x, b.x);
      bool bank = (ka > 1.5 || kb > 1.5) && top - Lc <= 4.0;
      if (Lc >= L || (walk && !bank)) continue;
      float kc = bank ? 2.0 : 0.0;
      vec2 o = vec2(float(i), float(j)) * 16.0;
      vec2 C = o + vec2(ex > 0 ? 16.0 : 0.0, ey > 0 ? 16.0 : 0.0);
      float gx = max(max(o.x - p.x, p.x - (o.x + 16.0)), 0.0);
      float gy = max(max(o.y - p.y, p.y - (o.y + 16.0)), 0.0);
      float rx = runOf(true, false, kc, L - Lc, lip, walk) * sx, ry = runOf(false, ey > 0, kc, L - Lc, lip, walk) * sy;
      float dx = gx <= 0.0 ? 0.0 : (rx < 0.25 ? 9.0 : gx / rx);
      float dy = gy <= 0.0 ? 0.0 : (ry < 0.25 ? 9.0 : gy / ry);
      float rd = rx + ry, past = abs(p.x - C.x) + abs(p.y - C.y) - 16.0;
      float dd = past <= 0.0 ? 0.0 : (rd < 0.25 ? 9.0 : past / rd);
      float d = max(max(dx, dy), dd);
      float hq = Lc + (L - Lc) * min(d, 1.0);
      if (hq < h) {
        h = hq; lowL = Lc;
        if (dd >= max(dx, dy)) { dir = 5 + c; run = rd * 0.354; }
        else if (dx >= dy) { dir = o.x < 0.0 ? 3 : 4; run = rx; } else { dir = o.y > 0.0 ? 1 : 2; run = ry; }
      }
    }
  }
  return h;
}

// What the g-buffer keeps of a wall-face texel's geometry, for point lights (LIGHT_FS): the face
// is upright, and lights see it there, not as the ramp it is drawn as.
//   T.a, bits 5-7: which way the face looks (dir - 1, dir as terrH gives it); bits 0-4: 1 + how far
//     the drawn ramp leans back from upright, atan(dL / run) in 30 steps of a right angle (the normal
//     in N.rgb leans with the ramp: the sun lights the face as it is drawn). 0 there: no face recorded.
//   E.a, bits 4-7: how far the texel is from the face's foot along the ground, in half tiles (the foot
//     runs along tile edges or tile diagonals, so LIGHT_FS puts the texel back on it exactly)
// frac: how far up the face the texel is (0 at its foot); dL, run: the face's rise and its run on
// screen (px). For a cut, terrH's run is 0.354 of its run across the diagonal. (A baked wall piece
// has these from its bake, the same numbers made the same way: bake walls.rs face_code.)
void faceGeo(int dir, float frac, float dL, float run, inout vec4 oT, inout vec4 oE) {
  float dist = frac * (dir >= 5 ? run / (0.354 * 1.41421356) : run) / 16.0;
  int lean = clamp(int(floor(atan(dL, max(run, 0.01)) / 1.5707963 * 30.0 + 0.5)), 0, 30) + 1;
  oT.b = float(int(oT.b * 255.0 + 0.5) | 128) / 255.0;
  oT.a = float((dir - 1) * 32 + lean) / 255.0;
  int m = int(oE.a * 255.0 + 0.5) & 15;
  oE.a = float(m + clamp(int(floor(dist * 2.0 + 0.5)), 0, 15) * 16) / 255.0;
}

uniform float uFade;             // detail fade (dithered)
uniform float uMip;              // 1: average the texels under a screen pixel when zoomed out
uniform float uBlock;            // texels of the sprite per drawn sprite pixel (1 = as baked)
uniform float uS;                // texels per px of the sprites in this draw (terrain pieces: 1)
uniform float uK;
uniform float uDepthOn;
uniform vec3 uOutline;          // rim strength: creatures, objects, props
in vec2 vLocal;
flat in vec4 vSrc;
flat in vec4 vInst;
flat in vec4 vTint;
flat in vec2 vSize;
layout(location=0) out vec4 oA;
layout(location=1) out vec4 oN;
layout(location=2) out vec4 oE;
layout(location=3) out vec4 oT;

// Distance to the north-facing triangle (centre to the two north corners). Reflecting x
// makes its nearest sloping edge the segment (0,0)..(8,-8). The other edge is horizontal.
float wedgeDistance(vec2 p) {
  p.x = abs(p.x);
  if (p.y >= -8.0 && p.y <= -p.x) return 0.0;
  float t = clamp((p.x-p.y)*0.5, 0.0, 8.0);
  return min(length(p-vec2(t,-t)), length(vec2(max(p.x-8.0,0.0),p.y+8.0)));
}

float materialDistance(vec2 local, ivec3 rows) {
  vec2 p = local-8.0;
  ivec2 side = ivec2(p.x < 0.0 ? -1 : 1, p.y < 0.0 ? -1 : 1);
  float d = 8.0;
  // Only these four cells can be within a blend width of this texel.
  for (int iy=0; iy<2; iy++) for (int ix=0; ix<2; ix++) {
    ivec2 cell = side*ivec2(ix,iy);
    int bits = (rows[cell.y+1] >> (4*(cell.x+1))) & 15;
    if (bits == 0) continue;
    vec2 q = p-16.0*vec2(cell);
    float boxD = length(max(abs(q)-8.0,0.0));
    if (boxD >= d) continue;
    if (bits == 15) d = boxD;
    else {
      if ((bits & 1) != 0) d = min(d, wedgeDistance(q));
      if ((bits & 2) != 0) d = min(d, wedgeDistance(vec2(q.y,-q.x)));
      if ((bits & 4) != 0) d = min(d, wedgeDistance(-q));
      if ((bits & 8) != 0) d = min(d, wedgeDistance(vec2(q.y,q.x)));
    }
  }
  return d;
}

void main() {
  ivec2 lp = clamp(ivec2(floor(vLocal)), ivec2(0), ivec2(vSize) - 1);
  int flags = int(vInst.w + 0.5);
  if (vSrc.z == -3.0) {
    // ---- the wall faces of raised ground. The map is a flat grid: this instance covers its own
    // tile, and each pixel shows the surface right there (the top itself is the tile's own sprite).
    loadNb(ivec2(int(vInst.y + 0.5), int(vInst.z + 0.5)));
    float L = nbL0;
    // (px of the tile grid, with the texel's own sub-px position when the terrain is baked finer)
    vec2 tc = (floor(vLocal * uS) + 0.5) / uS;
    float px = tc.x, ys = tc.y - L;
    int dir = 0; float lowL = L, run = 0.0;
    float hh = terrH(tc, dir, lowL, run);
    if (hh >= L - 0.3) discard;
    float dL = max(L - lowL, 0.01);
    float frac = clamp((hh - lowL) / dL, 0.0, 1.0);
    // the cut half of a tile cut at 45 degrees is the lower ground itself: that ground is drawn
    // under this tile, and shows where the wall has come all the way down
    if (dir >= 5 && frac < 0.02) discard;
    // how long the face is on screen, to lay the texture down it at an even scale
    int cutDir = dir;                              // 5 NE, 6 SE, 7 SW, 8 NW: laid out like the south or north face they lean toward
    if (dir >= 5) dir = (dir == 6 || dir == 7) ? 1 : 2;
    float ext = max(run, 2.0);
    float down = (1.0 - frac) * ext;
    float py2 = tc.y;
    float along = (cutDir == 5 || cutDir == 7) ? px + py2 : (cutDir == 6 || cutDir == 8) ? px - py2 : (dir <= 2 ? px : py2);
    float uF = mod(along, 16.0);
    float levels = max(1.0, floor(dL / 6.4 + 0.2));
    float vF = fract(min((1.0-frac)*levels, levels-0.00001)) * 16.0;
    ivec2 st2 = ivec2(vSrc.xy) + ivec2(floor(vec2(uF, vF) * uS));
    vec4 a2 = texelFetch(uA, st2, 0);
    vec4 n2 = texelFetch(uN, st2, 0);
    vec4 e2 = texelFetch(uE, st2, 0);
    vec3 alb2 = a2.rgb;
    if (down < 1.5) alb2 = min(alb2 * 1.35 + 0.06, 1.0);          // the coping along the top edge
    else if (down < 2.5 && ext > 6.0) alb2 *= 0.7;
    if (frac * ext < 1.5) alb2 *= 0.72;                           // where it meets the floor
    vec3 pn = dir == 1 ? vec3(0.0, dL, run) : dir == 2 ? vec3(0.0, -dL, run) : dir == 3 ? vec3(-dL, 0.0, run) : vec3(dL, 0.0, run);
    if (cutDir >= 5) pn = vec3((cutDir <= 6 ? 0.707 : -0.707) * dL, ((cutDir == 6 || cutDir == 7) ? 0.707 : -0.707) * dL, run);
    vec3 det = (n2.rgb * 2.0 - 1.0) - vec3(0.0, 1.0, 0.0);
    if (cutDir >= 5) {
      vec2 outward = vec2(cutDir <= 6 ? 1.0 : -1.0, (cutDir == 6 || cutDir == 7) ? 1.0 : -1.0);
      vec2 tangent = vec2(1.0, (cutDir == 5 || cutDir == 7) ? 1.0 : -1.0);
      det.xy = 0.707 * (tangent*det.x + outward*det.y);
    } else det = dir == 1 ? det : dir == 2 ? vec3(-det.x, -det.y, det.z) : dir == 3 ? vec3(-det.y, det.x, det.z) : vec3(det.y, -det.x, det.z);
    vec3 nn2 = normalize(normalize(pn) + det * 0.6);
    oA = vec4(alb2, 1.0);
    oN = vec4(nn2 * 0.5 + 0.5, clamp((hh / 16.0 + 1.0) * 40.0 / 255.0, 0.0, 1.0));
    oE = vec4(e2.rgb, e2.a);
    int tx2 = int(vInst.y + 0.5), ty2 = int(vInst.z + 0.5);
    oT = vec4(float(tx2 & 255), float(ty2 & 255), float((tx2 >> 8) + (ty2 >> 8) * 16), 0.0) / 255.0;
    faceGeo(cutDir, frac, dL, run, oT, oE);
    return;
  }
  bool face = (flags & 1) != 0;
  bool flip = (flags & 128) != 0;
  // from here on in the sprite's own texels: a sprite baked finer than the tile grid has uS of them per px
  vec2 tLocal = vLocal * uS;
  ivec2 tSize = ivec2(vSize * uS + 0.5);
  lp = clamp(ivec2(floor(tLocal)), ivec2(0), tSize - 1);
  if ((flags & 16) != 0 && !face) {
    // the top of a tile with sloped sides: only where the surface really is at the top
    loadNb(ivec2(int(vInst.y + 0.5), int(vInst.z + 0.5)));
    int d3; float l3, r3;
    if (terrH((floor(vLocal * uS) + 0.5) / uS, d3, l3, r3) < nbL0 - 0.3) discard;
  }
  ivec2 lq = flip ? ivec2(tSize.x - 1 - lp.x, lp.y) : lp;
  ivec2 st = ivec2(vSrc.xy) + lq;
  int iS = int(uS + 0.5);
  if (face && lp.y >= 48 * iS) st = ivec2(vSrc.xy) + ivec2(lp.x, 4 * iS + (lp.y - 4 * iS) % (44 * iS));
  vec4 a = texelFetch(uA, st, 0);
  // Mipmapping for sprites, on all three of their textures (colour, normal + height, emission).
  // A sheet's stock mipmaps would bleed neighbouring sprites into each other, so each screen
  // pixel averages the texels of ITS sprite that fall on it: the same result as a mip level
  // made for that sprite alone. Only texels that are part of the sprite count.
  // The area averaged is whichever is larger: what one screen pixel covers when zoomed out, or
  // one block of the sprite's own grid when the sprite resolution is set below what it was baked at.
  bool mipd = false; vec4 nM = vec4(0.0); vec4 eM = vec4(0.0);
  // Silhouette rim: the bake marks a sprite's edge texels (albedo alpha below full), one px of the
  // tile grid wide at any resolution. They are darkened as they are read, so the mip average below
  // is taken of the finished, outlined sprite.
  float rimK = (flags & 512) != 0 ? uOutline.x : (flags & 1024) != 0 ? uOutline.y : (flags & 2048) != 0 ? uOutline.z : 0.0;
  if (face || uOccOn != 1) rimK = 0.0;
  vec3 rimMul = vec3(1.0 - rimK, 1.0 - rimK, 1.0 - rimK * 0.85);
  float fMip = uMip > 0.5 ? uS / uK : 1.0;
  float foot = max(fMip, uBlock);
  if (uBlock > 1.001 && uBlock >= fMip && !face) {
    // sprite resolution below the bake: one texel stands for its whole block (crisp, not blurred)
    ivec2 q = clamp(ivec2(floor((floor(tLocal / uBlock) + 0.5) * uBlock)), ivec2(0), tSize - 1);
    lp = q;
    lq = flip ? ivec2(tSize.x - 1 - q.x, q.y) : q;
    st = ivec2(vSrc.xy) + lq;
    a = texelFetch(uA, st, 0);
  } else if (foot > 1.001 && !face) {
    vec2 org = tLocal - 0.5 * foot;
    int nS = foot > 3.3 ? 4 : foot > 2.2 ? 3 : 2;
    vec3 sum = vec3(0.0); float cov = 0.0; bool gotMat = false;
    for (int sy = 0; sy < 4; sy++) for (int sx = 0; sx < 4; sx++) {
      if (sx >= nS || sy >= nS) continue;
      ivec2 q = clamp(ivec2(floor(org + (vec2(float(sx), float(sy)) + 0.5) / float(nS) * foot)), ivec2(0), tSize - 1);
      if (flip) q.x = tSize.x - 1 - q.x;
      ivec2 sq = ivec2(vSrc.xy) + q;
      vec4 t = texelFetch(uA, sq, 0);
      if (t.a < 0.5) continue;
      if (t.a < 0.9) t.rgb *= rimMul;
      vec4 tn = texelFetch(uN, sq, 0), te = texelFetch(uE, sq, 0);
      sum += t.rgb; nM += tn; eM.rgb += te.rgb; cov += 1.0;
      if (!gotMat) { eM.a = te.a; gotMat = true; }   // a material id cannot be averaged: the first texel's stands
    }
    if (cov < float(nS * nS) * 0.34) discard;
    a = vec4(sum / cov, 1.0);
    nM /= cov; eM.rgb /= cov;
    mipd = true;
  }
  if (a.a < 0.5) discard;
  if (!mipd && a.a < 0.9) a.rgb *= rimMul;
  float fadeA = uFade * (vSrc.z == -2.0 ? vSrc.w : 1.0);   // per-instance fade (hidden / done changes)
  if (fadeA < 1.0) {
    ivec2 p = ivec2(gl_FragCoord.xy);
    int m[16] = int[16](0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5);
    if ((float(m[(p.y & 3) * 4 + (p.x & 3)]) + 0.5) / 16.0 >= fadeA) discard;
  }
  int myRow = int(vInst.z + 0.5);
  if (uDepthOn > 0.5) gl_FragDepth = 1.0 - (float(myRow) * 2.0 + ((flags & 64) != 0 ? 1.0 : 0.0) + 2.0) / 16384.0;
  // A blend of a neighbouring ground over this tile: the mask's alpha is the neighbour's weight. With
  // a height blend (the tint's blue is negative and its red and green hold this tile's own ground
  // frame) each texel shows whichever ground stands higher there once the weights are added, so
  // stones and tufts of one ground poke out over the other; otherwise the mask is cut at one half.
  int shore = 0, underLiquid = 0;
  bool ctm = vSrc.z <= -4.0;
  float coverage = 1.0, surfCoverage = 1.0;
  ivec2 underUV = ivec2(0);
  vec4 contact = vTint;
  if (ctm) {
    int aMask = int(-4.0-vSrc.z), bMask = int(vSrc.w);
    ivec3 rows = ivec3(aMask & 4095, bMask & 4095, bMask >> 12);
    vec2 local = (vec2(lp)+0.5)/uS;
    vec2 center = local-8.0;
    int side = abs(center.y) >= abs(center.x) ? (center.y < 0.0 ? 0 : 2) : (center.x > 0.0 ? 1 : 3);
    if (((aMask >> 20) & (1 << side)) == 0) discard;
    ivec4 packedUV = ivec4(vTint);
    underUV = ivec2((packedUV.r & 1023) | ((packedUV.g & 7) << 10), (packedUV.b & 1023) | ((packedUV.a & 7) << 10)) + lp;
    underLiquid = (packedUV.g >> 3) & 3;
    contact = vec4(packedUV.r >> 10, packedUV.g >> 5, packedUV.b >> 10, packedUV.a >> 3);
    int clip = (aMask >> 14) & 63;
    if ((clip & 15) != 0) {
      int corner = local.y < 8.0 ? (local.x < 8.0 ? 0 : 1) : (local.x < 8.0 ? 3 : 2);
      if ((clip & (1 << corner)) != 0) {
        vec2 uv = min(local, 16.0-local);
        float r = (clip >> 4) == 2 ? 5.0 : 3.0;
        if (max(uv.x,uv.y) < r && ((clip >> 4) == 1 ? uv.x+uv.y < r : length(vec2(r)-uv) > r)) discard;
      }
    }
    float d = materialDistance(local,rows);
    shore = (aMask >> 12) & 3;
    vec2 world = vInst.yz*16.0 + local;
    // The width varies in world space. A higher material pushes its textured edge out a
    // little farther where the incoming texel is raised (grass tussocks, pebbles, sand ridges).
    float wave = 0.35*sin(dot(world,vec2(0.30,0.19))) + 0.22*sin(dot(world,vec2(-0.15,0.37)));
    float relief = texelFetch(uHB,st,0).g;
    float width = max(1.25, 1.25 + 1.6*relief + wave);
    surfCoverage = 1.0 - smoothstep(2.5+wave,3.8+wave,d);
    coverage = shore != 0 ? surfCoverage : 1.0-smoothstep(width-1.25,width+1.25,d);
    if (coverage <= 0.0) discard;
  }
  bool hBlend = vSrc.z >= 0.0 && vTint.b < 0.0;
  if (hBlend) {
    float wgt = texelFetch(uA, ivec2(vSrc.zw) + lq, 0).a;
    if (wgt <= 0.0) discard;
    ivec2 lo = vTint.b < -1.5 ? ivec2(tSize.x - 1 - lp.x, lp.y) : lp;   // this tile's own ground, as it is flipped
    float hn = texelFetch(uHB, st, 0).g, ho = texelFetch(uHB, ivec2(vTint.rg) + lo, 0).g;
    if ((hn - ho) * 0.9 + wgt * 2.0 - 1.0 <= 0.0) discard;
  } else if (vSrc.z >= 0.0 && texelFetch(uA, ivec2(vSrc.zw) + lq, 0).a < 0.5) discard;
  vec4 n = texelFetch(uN, st, 0);
  vec4 e = texelFetch(uE, st, 0);
  if (mipd) { n = nM; e = eM; }
  int mat = int(e.a * 255.0 + 0.5);
  vec3 alb = a.rgb;
  if (ctm) {
    vec3 foam = vec3(178.0,198.0,208.0)/255.0 * (underLiquid == 2 ? vec3(1.0,0.55,0.2) : vec3(1.0));
    vec4 foamN = vec4(0.5,0.5,1.0,40.4/255.0);
    if (shore != 0) { alb = foam; mat = 8; n = foamN; e.rgb = vec3(0.0); }
    if (coverage < 1.0) {
      vec3 lowerA = texelFetch(uA,underUV,0).rgb;
      vec4 lowerN = texelFetch(uN,underUV,0), lowerE = texelFetch(uE,underUV,0);
      int lowerMat = int(lowerE.a*255.0+0.5);
      if (shore == 0 && underLiquid != 0) {
        lowerA = mix(lowerA,foam,surfCoverage);
        lowerN = mix(lowerN,foamN,surfCoverage);
        lowerE.rgb *= 1.0-surfCoverage;
        if (surfCoverage >= 0.5) lowerMat = 8;
      }
      alb = mix(lowerA,alb,coverage);
      n = mix(lowerN,n,coverage);
      n.rgb = normalize(n.rgb*2.0-1.0)*0.5+0.5;
      e.rgb = mix(lowerE.rgb,e.rgb,coverage);
      if (coverage < 0.5) mat = lowerMat;
    }
  }
  // Flat connections share two alpha masks on the material beneath. Keep its relief and emission.
  bool connected = (flags & 8388608) != 0;
  if (connected) {
    float foot = texelFetch(uA, ivec2(contact.rg) + lp, 0).a;
    float cap = texelFetch(uA, ivec2(contact.ba) + lp, 0).a;
    alb = mix(alb, alb * vec3(0.55, 0.57, 0.62), foot);
    alb = mix(alb, min(alb * 1.23 + 0.04, vec3(1.0)), cap);
  }
  if (mat == 6) { if (!hBlend && !ctm && !connected) alb *= vTint.rgb; mat = 0; }
  else if ((flags & 32) != 0) alb *= vTint.rgb;
  float h = face ? vInst.x - (float(lp.y) + 0.5) / (16.0 * uS) + 0.5 / 16.0 : vInst.x + n.a * 255.0 / 40.0 - 1.0;
  vec3 nn = n.rgb * 2.0 - 1.0;
  if (flip) nn.x = -nn.x;
  // ---- autotiled raised edges (terrain tops): rims / coping on exposed edges, rounded or chamfered
  // outer corners, lit inner corners; and contact skirting where higher ground meets this tile
  if (!face && vSrc.z > -1.5 && vSrc.z < -0.5) {
    float cr = vSrc.w;
    bool chamfer = cr >= 15.5;
    if (chamfer) cr -= 16.0;
    float rw = cr > 0.0 ? (chamfer ? 3.0 : 2.0) : 1.0;
    vec2 pc = vLocal;
    float dLit = 99.0, dDark = 99.0;
    if ((flags & 2) != 0) dLit = min(dLit, pc.y);
    if ((flags & 4) != 0) dLit = min(dLit, pc.x);
    if ((flags & 8) != 0) dDark = min(dDark, 16.0 - pc.x);
    for (int c = 0; c < 2; c++) {
      if ((flags & (c == 0 ? 16384 : 32768)) == 0 || cr <= 0.0) continue;
      vec2 q = vec2(c == 0 ? pc.x : 16.0 - pc.x, pc.y);
      if (q.x >= cr || q.y >= cr) continue;
      float inside = chamfer ? (q.x + q.y - cr) * 0.7071 : cr - length(vec2(cr) - q);
      if (inside < 0.0) discard;
      // the rim follows the cut: replace the straight edges by the distance to the arc / mitre
      dLit = min(dLit, max(inside, 0.0));
      if (c == 1) dDark = 99.0;
      nn = normalize(nn + vec3(c == 0 ? -0.5 : 0.5, -0.5, 0.3));
    }
    if (dLit >= rw && dLit < rw + 1.0 && chamfer) alb *= 0.62;   // coping groove inside the rim (walls)
    if (dLit < rw) { alb = min(alb * 1.6 + 0.12, 1.0); nn = normalize(nn + vec3((flags & 4) != 0 && pc.x < rw ? -0.7 : 0.0, (flags & 2) != 0 && pc.y < rw ? -0.7 : 0.0, 0.3)); }
    else if (dDark < 1.0) alb *= 0.55;
    // inner corners: the rim turns the corner (diagonal neighbour lower)
    if ((flags & 65536) != 0 && pc.x < rw && pc.y < rw) alb = min(alb * 1.5 + 0.07, 1.0);
    if ((flags & 131072) != 0 && pc.x > 16.0 - rw && pc.y < rw) alb = min(alb * 1.2 + 0.03, 1.0);
    // contact skirting at the foot of higher ground, with matching inner / outer corners
    float sk = 0.0;
    if ((flags & 262144) != 0) sk = max(sk, 1.0 - pc.y / 3.0);
    if ((flags & 1048576) != 0) sk = max(sk, 1.0 - pc.x / 2.5);
    if ((flags & 524288) != 0) sk = max(sk, 1.0 - (16.0 - pc.x) / 2.5);
    if ((flags & 2097152) != 0) sk = max(sk, 1.0 - length(pc) / 3.0);
    if ((flags & 4194304) != 0) sk = max(sk, 1.0 - length(vec2(16.0 - pc.x, pc.y)) / 3.0);
    alb *= 1.0 - clamp(sk, 0.0, 1.0) * 0.4;
  }
  if (face) {
    // face end returns: lit west edge, shaded east edge where the face turns a corner
    if ((flags & 4096) != 0 && int(vLocal.x) == 0) { alb = min(alb * 1.3 + 0.03, 1.0); nn = normalize(nn + vec3(-0.9, 0.0, 0.0)); }
    if ((flags & 8192) != 0 && int(vLocal.x) >= int(vSize.x) - 2) { alb *= int(vLocal.x) == int(vSize.x) - 1 ? 0.5 : 0.75; nn = normalize(nn + vec3(0.9, 0.0, 0.0)); }
  }
  oA = vec4(alb, 1.0);
  oN = vec4(nn * 0.5 + 0.5, clamp((h + 1.0) * 40.0 / 255.0, 0.0, 1.0));
  // (the material's high bit marks objects: chests, doors, characters)
  oE = vec4(e.rgb * (ctm || hBlend || connected ? 1.0 : vTint.a), float(mat + ((flags & 64) != 0 ? 128 : 0)) / 255.0);
  int tx = int(vInst.y + 0.5), ty = int(vInst.z + 0.5);
  // (the high bits of B: 128 a wall face, which shadows treat as the upright side of the ground above
  // it; 64 a fixture hung on the terrain, a torch, which is no ground at all for shadows)
  oT = vec4(float(tx & 255), float(ty & 255), float((tx >> 8) + (ty >> 8) * 16 + ((flags & 16777216) != 0 ? 128 : 0) + ((flags & 33554432) != 0 ? 64 : 0)), 0.0) / 255.0;
  // The map is a flat grid: ground is drawn where it is, whatever its height. Only what stands on
  // the ground is drawn higher up the screen, by its height above that ground: this is that height.
  oT.a = uOccOn == 1 && !face ? clamp((h - vInst.x) * 40.0 / 255.0, 0.0, 1.0) : 0.0;
  if ((flags & 16777216) != 0) {
    // a baked wall piece: the face this texel shows, as its bake recorded it (what faceGeo writes)
    ivec2 fb = ivec2(texelFetch(uFace, st, 0).rg * 255.0 + 0.5);
    if ((fb.y & 1) != 0) {
      oT.a = float(fb.x) / 255.0;
      oE.a = float((int(oE.a * 255.0 + 0.5) & 15) + (fb.y & 240)) / 255.0;
    }
  }
}