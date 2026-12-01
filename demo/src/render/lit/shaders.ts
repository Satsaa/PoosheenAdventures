// GLSL for the lit pipeline. Convention: every offscreen buffer is "y-down": gl_FragCoord.y == pixel row.
// Only the final composite flips to the canvas.

export const MAX_LIGHTS = 32;

const HDR = `#version 300 es
precision highp float;
precision highp int;
`;
/**
 * Heights in the shadow caster map and the sun shadow maps, per tile (a byte holds 255 / CU tiles).
 * Lower than the G-buffer's 40: ground scaled up for light (the layer's depth) and a tree on a hill
 * reach about 9 tiles.
 */
export const CU = 20;

export const FULL_VS = `#version 300 es
void main() {
  vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  gl_Position = vec4(p, 0.0, 1.0);
}`;

// ---------------------------------------------------------------- the shape of raised ground
// Walls and cliffs are not boxes: toward lower ground they slope, with a run that depends on the
// side. Under this renderer's projection (a point at height z is drawn z further up the screen) a
// slope that rises away from the viewer shows a long face, one that rises toward the viewer a short
// one, and with the right runs every side of a room shows its wall. The same function shapes the
// drawn terrain and the height map that shadows are cast over, so light and picture agree.
//   uLift: R = lift of the tile in px, G = kind (0 ground, 1 void, 2 liquid; +4 lip; +8 has slopes; +16 walkable; +32 corner cut at 45 degrees),
//          B, A = how much the tile's faces are scaled sideways / up-down so a top is always left
//   uWallP / uWallL: the pattern and its "lip" variant: (south, unused, north, sideways), how far
//   into the raised ground each face reaches, in px.
const TERRAIN_SHAPE = `
uniform sampler2D uLift;
uniform vec4 uWallP, uWallL;
// the 7 x 7 tiles around the loaded one (index j * 7 + i, the tile itself is 24)
float nbL[49];
float nbK[49];
vec2 nbFit;
// cut halves of tiles cut at 45 degrees near the loaded one: rect origin (px), corner point (px), low level, runs
vec2 cgO[10]; vec2 cgC[10]; float cgL[10]; vec2 cgR[10]; float cgS[10];
int cgN;
float runOf(bool sideways, bool south, float kq, float dL, bool lip, bool walk) {
  if (kq > 1.5 && dL <= 4.0) return 4.0;   // a bank into water or lava on its own level
  if (walk) return 0.0;
  vec4 W = lip ? uWallL : uWallP;
  return min(48.0, sideways ? W.w : south ? W.x : W.z);
}
void loadNb(ivec2 t) {
  ivec2 sz = textureSize(uLift, 0);
  nbFit = texelFetch(uLift, clamp(t, ivec2(0), sz - 1), 0).ba;
  for (int j = 0; j < 7; j++) for (int i = 0; i < 7; i++) {
    ivec2 q = t + ivec2(i - 3, j - 3);
    float L = 0.0, K = 1.0;
    if (q.x >= 0 && q.y >= 0 && q.x < sz.x && q.y < sz.y) { vec4 v = texelFetch(uLift, q, 0); L = v.r * 255.0; K = floor(v.g * 255.0 + 0.5); }
    nbL[j * 7 + i] = L; nbK[j * 7 + i] = K;
  }
  // (the twin of cutsOf() and the cut lows of lowsOf() in core/shape.ts)
  cgN = 0;
  float L = nbL[24], K = nbK[24];
  if (mod(K, 4.0) > 0.5) return;
  bool walk = mod(K, 32.0) >= 15.5, lip = mod(K, 8.0) >= 3.5;
  for (int j = 1; j < 6; j++) for (int i = 1; i < 6; i++) {
    int n = j * 7 + i;
    if (nbK[n] < 31.5 || mod(nbK[n], 4.0) > 0.5 || nbL[n] < L) continue;
    float top = nbL[n];
    for (int c = 0; c < 4; c++) {
      int sx = c < 2 ? 1 : -1, sy = (c == 1 || c == 2) ? 1 : -1;
      int na = n + sx, nb = n + sy * 7;
      float ka = mod(nbK[na], 4.0), kb = mod(nbK[nb], 4.0);
      if ((ka > 0.5 && ka < 1.5) || (kb > 0.5 && kb < 1.5) || nbL[na] >= top || nbL[nb] >= top) continue;
      float Lc = max(nbL[na], nbL[nb]);
      bool bank = (ka > 1.5 || kb > 1.5) && top - Lc <= 4.0;
      if (Lc >= L || (walk && !bank) || cgN >= 10) continue;
      float kc = bank ? 2.0 : 0.0;
      vec2 o = vec2(float(i - 3), float(j - 3)) * 16.0;
      cgO[cgN] = o; cgC[cgN] = o + vec2(sx > 0 ? 16.0 : 0.0, sy > 0 ? 16.0 : 0.0); cgL[cgN] = Lc;
      cgR[cgN] = vec2(runOf(true, false, kc, L - Lc, lip, walk), runOf(false, sy > 0, kc, L - Lc, lip, walk));
      cgS[cgN] = float(c);
      cgN++;
    }
  }
}
// Surface lift (px) at point p (px, relative to the centre tile's corner) of the loaded tile.
// dir: 0 top, 1 faces south, 2 faces north, 3 faces west, 4 faces east, 5..8 a 45 degree cut that
// faces NE, SE, SW, NW; lowL: the ground it rises from.
// (the twin of over() in core/shape.ts. How much a tile's faces are scaled so that a top
// is always left is worked out there, once per tile, and arrives in the lift texture.)
float terrH(vec2 p, out int dir, out float lowL, out float run) {
  float L = nbL[24], K = nbK[24];
  dir = 0; lowL = L; run = 0.0;
  if (mod(K, 4.0) > 0.5) return L;
  bool walk = mod(K, 32.0) >= 15.5;   // walkable ground: only banks into liquid beside it
  bool lip = mod(K, 8.0) >= 3.5;
  float sx = nbFit.x, sy = nbFit.y;
  float h = L;
  for (int j = 0; j < 7; j++) for (int i = 0; i < 7; i++) {
    int n = j * 7 + i;
    if (n == 24) continue;
    float Lq = nbL[n];
    if (Lq >= L) continue;
    float kq = mod(nbK[n], 4.0);
    if (kq > 0.5 && kq < 1.5) continue;
    float dL = L - Lq;
    if (walk && (kq < 1.5 || dL > 4.0)) continue;
    if (i != 3 && j != 3) {
      // past two tiles cut at 45 degrees: the wall there is their diagonal, not a square corner
      int na = n - (j > 3 ? 7 : -7), nb = n - (i > 3 ? 1 : -1);
      if (nbK[na] >= 31.5 && nbK[nb] >= 31.5 && nbL[na] >= L && nbL[nb] >= L) continue;
    }
    float ox = float(i - 3) * 16.0, oy = float(j - 3) * 16.0;
    float gx = max(max(ox - p.x, p.x - (ox + 16.0)), 0.0);
    float gy = max(max(oy - p.y, p.y - (oy + 16.0)), 0.0);
    float rx = runOf(true, false, kq, dL, lip, walk) * sx;
    float ry = runOf(false, j > 3, kq, dL, lip, walk) * sy;
    float dx = gx <= 0.0 ? 0.0 : (rx < 0.25 ? 9.0 : gx / rx);
    float dy = gy <= 0.0 ? 0.0 : (ry < 0.25 ? 9.0 : gy / ry);
    float hq = Lq + dL * min(max(dx, dy), 1.0);
    if (hq < h) {
      h = hq; lowL = Lq;
      if (dx >= dy) { dir = i < 3 ? 3 : 4; run = rx; } else { dir = j > 3 ? 1 : 2; run = ry; }
    }
  }
  for (int c = 0; c < 10; c++) {
    if (c >= cgN) break;
    vec2 o = cgO[c];
    float gx = max(max(o.x - p.x, p.x - (o.x + 16.0)), 0.0);
    float gy = max(max(o.y - p.y, p.y - (o.y + 16.0)), 0.0);
    float rx = cgR[c].x * sx, ry = cgR[c].y * sy;
    float dx = gx <= 0.0 ? 0.0 : (rx < 0.25 ? 9.0 : gx / rx);
    float dy = gy <= 0.0 ? 0.0 : (ry < 0.25 ? 9.0 : gy / ry);
    float rd = rx + ry, past = abs(p.x - cgC[c].x) + abs(p.y - cgC[c].y) - 16.0;
    float dd = past <= 0.0 ? 0.0 : (rd < 0.25 ? 9.0 : past / rd);
    float d = max(max(dx, dy), dd);
    float hq = cgL[c] + (L - cgL[c]) * min(d, 1.0);
    if (hq < h) {
      h = hq; lowL = cgL[c];
      if (dd >= max(dx, dy)) { dir = 5 + int(cgS[c]); run = rd * 0.354; }
      else if (dx >= dy) { dir = cgO[c].x < 0.0 ? 3 : 4; run = rx; } else { dir = cgO[c].y > 0.0 ? 1 : 2; run = ry; }
    }
  }
  return h;
}
`;

// ---------------------------------------------------------------- sprite instances -> G-buffer
export const SPRITE_VS = `#version 300 es
layout(location=0) in vec2 aCorner;
layout(location=1) in vec4 iDst;   // x, y, w, h (source px)
layout(location=2) in vec4 iSrc;   // atlas x, y, mask x, mask y (mask x < 0: none)
layout(location=3) in vec4 iInst;  // zBase, tileX, tileY, flags
layout(location=4) in vec4 iTint;
uniform vec2 uOff;    // target px = src px * uK + uOff
uniform float uK;
uniform vec2 uTarget;
out vec2 vLocal;
flat out vec4 vSrc;
flat out vec4 vInst;
flat out vec4 vTint;
flat out vec2 vSize;
void main() {
  vec2 p = (iDst.xy + aCorner * iDst.zw) * uK + uOff;
  gl_Position = vec4(p / uTarget * 2.0 - 1.0, 0.0, 1.0);
  vLocal = aCorner * iDst.zw;
  vSrc = iSrc; vInst = iInst; vTint = iTint; vSize = iDst.zw;
}`;

export const SPRITE_FS = HDR + `
uniform sampler2D uA, uN, uE;
uniform sampler2D uOcc;          // terrain tile ids of the screen (copied)
uniform sampler2D uHB;           // terrain sheet: G = each ground texel's blend height (terrain draws only)
uniform int uOccOn;
` + TERRAIN_SHAPE + `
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
    float L = nbL[24];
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
    if (terrH((floor(vLocal * uS) + 0.5) / uS, d3, l3, r3) < nbL[24] - 0.3) discard;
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
}`;

// ---------------------------------------------------------------- world-space shadow caster height map
// R = top of props / characters (height in tiles * 40 / 255), B = 1 - their underside, G = terrain lift.
// What stands on the ground is a volume between an underside and a top, not a solid column: the
// space under a tree's crown or under something that flies lets light through. Instances use SPRITE_VS
// with dst in ground px (16 per tile), mapped into the caster map.
export const CASTER_FS = HDR + `
uniform sampler2D uTop, uA;
uniform float uDepth;   // how many tiles of height a tile of ground lift counts as, for light (the layer's depth)
uniform float uS;   // texels per px of the sprites in this draw
in vec2 vLocal;
flat in vec4 vSrc;
flat in vec4 vInst;
flat in vec4 vTint;
flat in vec2 vSize;
out vec4 o;
void main() {
  int flags = int(vInst.w + 0.5);
  bool flip = (flags & 128) != 0;
  ivec2 tSize = ivec2(vSize * uS + 0.5);
  ivec2 lp = clamp(ivec2(floor(vLocal * uS)), ivec2(0), tSize - 1);
  int lx = flip ? tSize.x - 1 - lp.x : lp.x;
  float hh, hb = 0.0;
  if ((flags & 256) != 0) {
    // flat card: the silhouette column above this base pixel, as a vertical card
    int oy = int(vSrc.z * uS + 0.5);
    int r = 0;
    for (; r < 1280; r++) { if (r >= oy || texelFetch(uA, ivec2(vSrc.xy) + ivec2(lx, r), 0).a > 0.5) break; }
    if (r >= oy) discard;
    hh = float(oy - r) / (16.0 * uS);
  } else {
    vec2 tb = texelFetch(uTop, ivec2(vSrc.xy) + ivec2(lx, lp.y), 0).rg * 255.0;
    if (tb.r < 0.5) discard;
    hh = (tb.r - 1.0) / 40.0;
    hb = tb.g / 40.0;
  }
  // R: the highest point of what stands here; B: one minus its lowest point (the blend keeps the
  // maximum of each, so where several things overlap the volume runs from the lowest to the highest)
  // (the ground it stands on is scaled by the layer's depth, as the ground in the map is; its own height is not)
  float g0 = vInst.x * uDepth;
  o = vec4(clamp((g0 + hh) * ${CU}.0 / 255.0, 0.0, 1.0), 0.0, 1.0 - clamp((g0 + hb) * ${CU}.0 / 255.0, 0.0, 1.0), 0.0);
}`;

// Terrain heights for the shadow caster map, copied from a composed chunk. Ground keeps its height;
// a wall face stands at the height of the top it falls from, so raised ground is a block whose
// sides drop at the foot of its faces (the face is the wall seen from the front, not a ramp), and
// a tile cut at 45 degrees keeps its lower half low. All of it scaled by the layer's depth.
export const CASTBLIT_FS = HDR + `
uniform sampler2D uA, uN, uT, uLift;
uniform vec2 uOff;
uniform float uK;
uniform vec2 uTex;
uniform vec2 uCastO;    // world tile of caster texel (0, 0)
uniform float uCastR;   // caster texels per tile
uniform float uDepth;
out vec4 o;
void main() {
  vec2 uv = (gl_FragCoord.xy - uOff) / uK / uTex;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= 1.0 || uv.y >= 1.0) discard;
  if (texture(uA, uv).a < 0.5) discard;
  float h = texture(uN, uv).a * 255.0 / 40.0 - 1.0;
  ivec3 tb = ivec3(texture(uT, uv).rgb * 255.0 + 0.5);
  if ((tb.z & 64) != 0) discard;   // a torch on a wall is not ground: it would shadow the wall around it
  ivec2 t = ivec2(floor(uCastO + gl_FragCoord.xy / uCastR));
  ivec2 sz = textureSize(uLift, 0);
  float L = t.x >= 0 && t.y >= 0 && t.x < sz.x && t.y < sz.y ? texelFetch(uLift, t, 0).r * 255.0 / 16.0 : h;
  // only the level is scaled, not the texture's own small bumps (those would shadow their neighbours);
  // a pixel below its tile's level (the low half of a tile cut at 45 degrees, a bank) is scaled as low as it is
  float g = (tb.z & 128) != 0 ? L * uDepth : h + (uDepth - 1.0) * min(L, h);
  // A, for point lights: the same, but a wall face as its slope (a torch hangs on a face, below the
  // top of its wall, and lights the face itself)
  float gl = h + (uDepth - 1.0) * min(L, h);
  o = vec4(0.0, clamp(max(g, 0.0) * ${CU}.0 / 255.0, 0.0, 1.0), 0.0, clamp(max(gl, 0.0) * ${CU}.0 / 255.0, 0.0, 1.0));
}`;

// Sun shadows over the caster map, without marching a ray from every pixel on screen. For one sun
// direction (d across the map, rising tanE tiles per tile), the shadow at p is what lies along the
// ray p + d t, each thing lowered by t tanE: ground G' = max(G(p + d t) - t tanE), and of what
// stands there the highest top R' and lowest underside (B' = 1 - underside) over the same ray.
// Built by doubling: the first pass takes the caster map one step along (t = one texel), and each
// further pass with offset c takes the max of a texel and the one c further along lowered by c tanE,
// so the reach doubles every pass: about 9 passes of two reads each cover 9 tiles.
export const SUNSHADOW_FS = HDR + `
uniform sampler2D uSrc;
uniform vec2 uStep;     // offset along the ray, in texels of the map
uniform float uDrop;    // how far the ray climbs over that offset (CU per tile / 255)
uniform int uFirst;     // 1: uSrc is the caster map itself (a texel does not shadow itself)
uniform vec2 uSize;     // the part of the map in use, in texels
out vec4 o;
void main() {
  vec2 q = gl_FragCoord.xy + uStep;
  vec4 s = vec4(0.0);
  if (q.x >= 0.0 && q.y >= 0.0 && q.x < uSize.x && q.y < uSize.y) {
    vec4 c = texelFetch(uSrc, ivec2(q), 0);
    // the ground read smoothly between texels: read texel by texel, a ray skimming a slope is over
    // it on one texel and under it on the next, and the shadow comes out hatched
    float g = texture(uSrc, q / vec2(textureSize(uSrc, 0))).g;
    float top = c.r - uDrop;
    s = vec4(max(top, 0.0), max(g - uDrop, 0.0), top > 0.0 ? min(c.b + uDrop, 1.0) : 0.0, 0.0);
  }
  if (uFirst == 0) s = max(s, texelFetch(uSrc, ivec2(gl_FragCoord.xy), 0));
  o = s;
}`;

// ---------------------------------------------------------------- static terrain layers (overview or chunk) -> screen G-buffer
export const QUAD_VS = `#version 300 es
uniform vec2 uOff;   // screen px of texture origin
uniform float uK;    // screen px per texture px
uniform vec2 uTex;   // texture size
uniform vec2 uTarget;
void main() {
  vec2 c = vec2(gl_VertexID == 1 || gl_VertexID == 3 ? 1.0 : 0.0, gl_VertexID >= 2 ? 1.0 : 0.0);
  vec2 p = uOff + c * uTex * uK;
  gl_Position = vec4(p / uTarget * 2.0 - 1.0, 0.0, 1.0);
}`;

export const BLIT_FS = HDR + `
uniform sampler2D uA, uN, uE, uT;
uniform vec2 uOff;
uniform float uK;
uniform vec2 uTex;
uniform float uFade;
layout(location=0) out vec4 oA;
layout(location=1) out vec4 oN;
layout(location=2) out vec4 oE;
layout(location=3) out vec4 oT;
float bayer(ivec2 p) {
  int m[16] = int[16](0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5);
  return (float(m[(p.y & 3) * 4 + (p.x & 3)]) + 0.5) / 16.0;
}
void main() {
  if (uFade < 1.0 && bayer(ivec2(gl_FragCoord.xy)) >= uFade) discard;
  vec2 dp = (gl_FragCoord.xy - uOff) / uK;
  if (dp.x < 0.0 || dp.y < 0.0 || dp.x >= uTex.x || dp.y >= uTex.y) discard;
  vec2 uv = dp / uTex;
  ivec2 ip = ivec2(dp);
  vec4 a = texture(uA, uv);
  if (a.a < 0.5) discard;
  vec4 n = texture(uN, uv);
  vec4 e = texture(uE, uv);
  oA = vec4(a.rgb / a.a, 1.0);
  oN = vec4(normalize(n.rgb * 2.0 - 1.0) * 0.5 + 0.5, n.a);
  oE = vec4(e.rgb, texelFetch(uE, ip, 0).a);
  oT = texelFetch(uT, ip, 0);
}`;

// ---------------------------------------------------------------- lighting
export const LIGHT_FS = HDR + `
uniform sampler2D gA, gN, gE, gT, uMask, uGhost;
uniform vec2 uOff;
uniform float uK;
uniform float uTop;
uniform vec2 uIS;
uniform vec3 uKeyDir, uKeyCol, uAmbTop, uAmbBot, uBg0, uBg1, uFogTint, uGhostTint;
uniform vec4 uLP[${32}];
uniform vec4 uLC[${32}];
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
  return vec3(g, c.r, 1.0 - c.b) * 255.0 / ${CU}.0;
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
  vec4 c = texelFetch(uCast, ivec2(uv), 0) * 255.0 / ${CU}.0;
  float g = texture(uCast, uv / vec2(textureSize(uCast, 0))).a * 255.0 / ${CU}.0;
  return vec3(g, c.r, 255.0 / ${CU}.0 - c.b);
}
float sunOcc(sampler2D m, vec3 P) {
  vec2 uv = (P.xy - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return 0.0;
  vec4 c = texelFetch(m, ivec2(uv), 0);
  // the ground read smoothly between texels, as castAt does
  float g = texture(m, uv / vec2(textureSize(m, 0))).g * 255.0 / ${CU}.0;
  float top = c.r * 255.0 / ${CU}.0, bot = (1.0 - c.b) * 255.0 / ${CU}.0;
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
    occ = max(occ, max(smoothstep(0.02, 0.05 + uLSSoft * 0.35, c.x * uTerrainSh - zr), smoothstep(0.02, 0.05 + uLSSoft * 0.35, c.y - zr) * step(c.z, zr + 0.03)));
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
  // CTM overlays can cross the logical shore. Open sea and still marsh pools retain
  // their optical material even when the map cell underneath is land or flowing water.
  if (mat == 9) { mat = 1; wk = 2; }
  if (mat == 10) { mat = 1; wk = 0; flowC = 0; }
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
  for (int i = 0; i < ${32}; i++) {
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
    // a surface above the light and facing up (wall tops, cliff tops) gets nothing from it
    if (zl > lz + 0.04 && N.z > 0.6) continue;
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
}`;

// ---------------------------------------------------------------- particles (additive points)
export const POINT_VS = `#version 300 es
layout(location=0) in vec4 aP;   // x, y (target px), size px, alpha
layout(location=1) in vec3 aC;
uniform vec2 uTarget;
out vec4 vC;
void main() {
  gl_Position = vec4(aP.xy / uTarget * 2.0 - 1.0, 0.0, 1.0);
  gl_PointSize = aP.z;
  vC = vec4(aC, aP.w);
}`;
export const POINT_FS = HDR + `
in vec4 vC;
uniform float uHdr;
out vec4 o;
void main() {
  vec2 q = gl_PointCoord * 2.0 - 1.0;
  float d = length(q);
  if (d > 1.0) discard;
  float core = d < 0.35 ? 1.6 : 0.55 * (1.0 - d);
  o = vec4(vC.rgb * vC.a * core * uHdr, 1.0);
}`;

// ---------------------------------------------------------------- bloom + composite
export const BRIGHT_FS = HDR + `
uniform sampler2D uSrc;
uniform vec2 uSrcSize;
uniform float uThr, uHdr, uExp;
uniform float uBd;   // source pixels per bloom pixel
out vec4 o;
void main() {
  vec2 uv = gl_FragCoord.xy * uBd / uSrcSize;
  vec2 px = 1.0 / uSrcSize;
  vec3 c = (texture(uSrc, uv + px * vec2(-1.0, -1.0)).rgb + texture(uSrc, uv + px * vec2(1.0, -1.0)).rgb +
            texture(uSrc, uv + px * vec2(-1.0, 1.0)).rgb + texture(uSrc, uv + px * vec2(1.0, 1.0)).rgb) * 0.25 / uHdr * uExp;
  float l = max(c.r, max(c.g, c.b));
  o = vec4(c * smoothstep(uThr, uThr + 0.35, l), 1.0);
}`;

export const BLUR_FS = HDR + `
uniform sampler2D uSrc;
uniform vec2 uDir;
uniform vec2 uSize;
out vec4 o;
void main() {
  vec2 uv = gl_FragCoord.xy / uSize;
  vec2 d = uDir / uSize;
  vec3 c = texture(uSrc, uv).rgb * 0.227;
  c += (texture(uSrc, uv + d * 1.385).rgb + texture(uSrc, uv - d * 1.385).rgb) * 0.316;
  c += (texture(uSrc, uv + d * 3.231).rgb + texture(uSrc, uv - d * 3.231).rgb) * 0.070;
  o = vec4(c, 1.0);
}`;

export const COMPOSITE_FS = HDR + `
uniform sampler2D uLit, uB1, uB2;
uniform vec2 uOut;      // canvas size
uniform vec2 uIn;       // frame size (one pixel per texel when zoomed in)
uniform vec3 uMap;      // canvas px -> frame px: frame = canvas * x + (y, z)
uniform float uHdr, uBloom, uSat, uContrast, uVig, uTime, uMotion, uHaze, uExp;
uniform int uTone;
uniform vec3 uShadowTint, uHighTint, uHazeCol;
out vec4 o;
void main() {
  ivec2 op = ivec2(int(gl_FragCoord.x), int(uOut.y) - 1 - int(gl_FragCoord.y));
  vec2 uv = (vec2(op) + 0.5) / uOut;
  vec2 fp = (vec2(op) + 0.5) * uMap.x + uMap.yz;
  ivec2 ip = clamp(ivec2(floor(fp)), ivec2(0), ivec2(uIn) - 1);
  vec3 c = texelFetch(uLit, ip, 0).rgb / uHdr * uExp;
  vec2 fuv = fp / uIn;
  vec3 b = texture(uB1, fuv).rgb + texture(uB2, fuv).rgb * 0.8;
  c += b * uBloom;
  if (uHaze > 0.0) {
    float n = sin(uv.x * 5.0 + uv.y * 2.0 + uTime * uMotion * 0.05) * sin(uv.y * 4.0 - uTime * uMotion * 0.04 + uv.x * 1.3);
    float shaft = smoothstep(0.2, 1.0, n) * (1.0 - uv.y * 0.6);
    c += uHazeCol * shaft * uHaze;
  }
  if (uTone == 0) {
    // filmic (ACES fit): soft shoulder so bright skies do not clip
    vec3 x = c * 0.9;
    c = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
    c = pow(c, vec3(0.92));
  } else if (uTone == 1) c = c / (1.0 + c);
  else if (uTone == 2) c = c / (1.0 + c * 0.22);
  float l = dot(c, vec3(0.299, 0.587, 0.114));
  c = mix(vec3(l), c, uSat);
  c += uShadowTint * (1.0 - smoothstep(0.0, 0.42, l)) * 0.09;
  c *= mix(vec3(1.0), uHighTint, smoothstep(0.45, 1.0, l));
  c = (c - 0.5) * uContrast + 0.5;
  vec2 q = uv - 0.5;
  c *= 1.0 - dot(q, q) * uVig;
  o = vec4(clamp(c, 0.0, 1.0), 1.0);
}`;
