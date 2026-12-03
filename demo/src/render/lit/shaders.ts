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
out float vWallFraction;
out float vWallTangent;
vec2 unpackPoint(float packedPoint) {
  int v = int(packedPoint);
  return vec2(v & 4095, v >> 12)/4095.0;
}
void main() {
  vec2 position = aCorner * iDst.zw;
  vLocal = position;
  vWallFraction = 0.0;
  vWallTangent = 0.0;
  if (iInst.w < 0.0) {
    // A ground contact uses an ordinary tile quad. Its size words carry the strip's origin.
    position = aCorner*16.0;
    vLocal = position;
    int dir = ((int(-iInst.w)-1) >> 9) & 3;
    vec2 tangent = vec2(dir == 0 || dir == 3 ? 1.0 : -1.0, dir < 2 ? 1.0 : -1.0)*0.70710678;
    vWallFraction = dot(iDst.xy+position,tangent);
  }
  float crest = iInst.x;
  if (iInst.w >= 16777216.0 && iInst.w < 16908288.0) {
    // The usual four-vertex strip becomes one triangle by repeating its last vertex.
    int i = aCorner.y > 0.5 ? 2 : aCorner.x > 0.5 ? 1 : 0;
    float third = iSrc.z < 0.0 ? -1.0-iSrc.z : iSrc.z;
    float first = iDst.z < 0.0 ? -1.0-iDst.z : iDst.z;
    position = 16.0*unpackPoint(i == 0 ? first : i == 1 ? iDst.w : third);
    vLocal = unpackPoint(iTint[i]);
    int chart = int(abs(iTint.a)), dir = (chart >> 16) & 15;
    int shape = chart >> 22;
    vWallTangent = shape == 0 ? vLocal.x : dir == 1 ? position.x/16.0 :
      dir == 2 ? 1.0-position.x/16.0 : dir == 3 ? position.y/16.0 : 1.0-position.y/16.0;
    int heights = int(iSrc.w);
    if (heights < 0) heights = -1-heights;
    int h = (heights >> (8*i)) & 255;
    vWallFraction = float(h)/255.0;
    if (shape == 1) {
      crest = floor(iInst.x*16.0)/16.0;
      // Two height nibbles share the unused fraction of the crest. The third spans
      // the high bits of the two visibility coordinates.
      int firstTwo = int(round((iInst.x-crest)*4096.0));
      int thirdNibble = (int(iInst.y) >> 22) | ((int(iInst.z) >> 22) << 2);
      int lowNibble = i == 2 ? thirdNibble : (firstTwo >> (4*i)) & 15;
      vWallFraction = float((h << 4) | lowNibble)/4095.0;
      if (dir >= 5) {
        float depth = iTint.a < 0.0 ? 32.0 : 16.0;
        vec2 map = vLocal*vec2(32.0,16.0+depth)-vec2(16.0,depth);
        float t = map.x/16.0 + (16.0-map.x-map.y)/(16.0+depth);
        vWallTangent = ((chart >> 20) & 1) == 0 ? t : 1.0-t;
      }
    }
  }
  vec2 p = (iDst.xy + position) * uK + uOff;
  gl_Position = vec4(p / uTarget * 2.0 - 1.0, 0.0, 1.0);
  vSrc = iSrc; vInst = vec4(crest,iInst.yzw); vTint = iTint; vSize = iDst.zw;
}`;

export const SPRITE_FS = HDR + `
uniform sampler2D uA, uN, uE;
uniform sampler2D uHB;           // terrain sheet: G = each ground texel's blend height (terrain draws only)
uniform int uOccOn;
void faceGeo(int dir, float frac, float dL, float run, inout vec4 oT, inout vec4 oE) {
  float dist = frac * run / 16.0;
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
in float vWallFraction;
in float vWallTangent;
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

// A one-cell route is a stroke through the midpoints it shares with its neighbours.
// A staircase's consecutive bends form one straight 45-degree line. Corner-only
// neighbours meet at their common vertex. At a junction each branch meets the centre.
bool pathAt(int mask, ivec2 q) { return (mask & (1 << ((q.y+2)*5+q.x+2))) != 0; }

float segmentDistance(vec2 p, vec2 a, vec2 b) {
  vec2 ab = b-a;
  return length(p-a-ab*clamp(dot(p-a,ab)/max(dot(ab,ab),0.0001),0.0,1.0));
}

float pathDistance(vec2 local, int mask) {
  vec2 p = local-8.0;
  ivec2 side = ivec2(p.x < 0.0 ? -1 : 1,p.y < 0.0 ? -1 : 1);
  // A filled 2x2 block has a solid interior between its four centres.
  if (pathAt(mask,ivec2(0)) && pathAt(mask,ivec2(side.x,0)) &&
      pathAt(mask,ivec2(0,side.y)) && pathAt(mask,side)) return 0.0;
  const ivec2 dirs[8] = ivec2[8](ivec2(0,-1),ivec2(1,0),ivec2(0,1),ivec2(-1,0),
                                   ivec2(1,-1),ivec2(1,1),ivec2(-1,1),ivec2(-1,-1));
  float d = 32.0;
  for (int iy=0;iy<2;iy++) for (int ix=0;ix<2;ix++) {
    ivec2 cell = side*ivec2(ix,iy);
    if (!pathAt(mask,cell)) continue;
    vec2 q = p-16.0*vec2(cell), a=vec2(0.0), b=vec2(0.0);
    int links=0;
    float branch=32.0;
    for (int k=0;k<8;k++) {
      ivec2 dir=dirs[k];
      if (!pathAt(mask,cell+dir)) continue;
      if (k>=4 && (pathAt(mask,cell+ivec2(dir.x,0)) || pathAt(mask,cell+ivec2(0,dir.y)))) continue;
      vec2 end=8.0*vec2(dir);
      if (links==0) a=end; else b=end;
      links++;
      branch=min(branch,segmentDistance(q,vec2(0.0),end));
    }
    d=min(d,links>2 ? branch : segmentDistance(q,a,b));
  }
  return d;
}

float terrainGrain(ivec2 cell) {
  uint h=uint(cell.x)*1597334677u ^ uint(cell.y)*3812015801u;
  h=(h^(h>>16))*2246822519u;
  return float(h>>16)/65535.0;
}

float terrainRelief(vec2 world) {
  // Sub-tile ledges and gravel are stationary across tile, chunk and atlas boundaries.
  vec2 v=world/3.5, f=fract(v); f=f*f*(3.0-2.0*f);
  ivec2 c=ivec2(floor(v));
  float ridge=mix(mix(terrainGrain(c),terrainGrain(c+ivec2(1,0)),f.x),
                  mix(terrainGrain(c+ivec2(0,1)),terrainGrain(c+ivec2(1,1)),f.x),f.y);
  return (ridge-0.5)*2.1+(terrainGrain(ivec2(floor(world)))-0.5)*0.55;
}

void main() {
  ivec2 lp = clamp(ivec2(floor(vLocal)), ivec2(0), ivec2(vSize) - 1);
  bool diagonalContact = vInst.w < 0.0;
  int strip = diagonalContact ? int(-vInst.w)-1 : 0;
  int flags = diagonalContact ? strip & 8388608 : int(vInst.w + 0.5);
  vec4 diagonalMask = vec4(0.0);
  bool upper = (strip & 2048) != 0;
  if (diagonalContact) {
    int dir = (strip >> 9) & 3;
    vec2 normal = vec2(dir < 2 ? -1.0 : 1.0, dir == 0 || dir == 3 ? 1.0 : -1.0)*0.70710678;
    vec2 delta = vLocal-(vec2(ivec2(vSize) & 1023)/16.0-16.0);
    float along = dot(delta,vec2(normal.y,-normal.x));
    float across = dot(delta,normal)*(upper ? 1.0 : -1.0);
    if (along < -0.0001 || along > float(strip & 511)*1.41421356/16.0+0.0001 || across < -0.0001 || across >= 16.0) discard;
    vec2 uv = vec2(mod(vWallFraction,16.0),max(0.0,across));
    diagonalMask = texelFetch(uA,(ivec2(vSize) >> 10)+ivec2(floor(uv*uS)),0);
    if (diagonalMask.a == 0.0) discard;
  }
  if (flags >= 16777216 && flags < 16908288) {
    // Rasterization interpolates the face UVs and height over the preselected triangle.
    // The facing normal follows the face plane. The atlas supplies its surface detail.
    bool tall = vTint.a < 0.0;
    int meta = int(abs(vTint.a));
    int dir = (meta >> 16) & 15, turns = (meta >> 20) & 3;
    float rise = float(meta & 65535), frac = clamp(vWallFraction,0.0,1.0);
    vec2 uv = vLocal;
    int shape = meta >> 22;
    float levels = max(1.0,floor(rise/6.4+0.2));
    float depth = 1.0-frac;
    float band = depth >= 1.0 ? 1.0 : fract(depth*levels);
    // A tall cliff keeps one crown and one toe. The centre panel repeats from
    // mid-level to mid-level, so storey boundaries pass through solid material.
    float progress = depth*levels;
    bool body = vSrc.w < 0.0 && progress >= 0.5 && progress < levels-0.5;
    if (body) band = fract(progress-0.5);
    if (shape == 0) uv.y = band;
    if (shape == 0 && vSrc.z < 0.0) {
      // The composer crops the native panel at the crown of a shallow bank.
      float panel = vLocal.y*levels;
      uv.y = body ? fract(panel-0.5) : vLocal.y >= 1.0 ? 1.0 : fract(panel);
    }
    // Map a whole level around the turn too. Crown and toe continue into the two
    // straight arms; the turn keeps its corner shape instead of repeating a 2-D grid.
    bool gridCorner = shape >= 2 && vSrc.z < 0.0;
    if (!gridCorner && levels > 1.0 && shape == 2) uv = 1.0-(1.0-uv)*(1.0-band)/max(1.0-depth,0.00001);
    if (!gridCorner && levels > 1.0 && shape == 3) uv *= band/max(depth,0.00001);
    float panelDepth = tall ? 32.0 : 16.0;
    // The full diagonal or turn is a fixed map-space tile, including the adjoining straight wedge.
    vec2 dimensions = shape == 1 ? vec2(32.0,16.0+panelDepth) : vec2(16.0,panelDepth);
    if (gridCorner && tall && (turns & 1) != 0) dimensions = dimensions.yx;
    ivec2 size = ivec2(dimensions*uS);
    ivec2 packedSrc = ivec2(vSrc.xy), packedOwner = ivec2(vInst.yz);
    ivec2 origin = packedSrc & 8191;
    ivec2 texel = clamp(ivec2(floor(uv*vec2(size))),ivec2(0),size-1);
    if (shape == 1 ? vSrc.z < 0.0 : body && !gridCorner) texel.y += size.y;
    // A native grid triangle carries the origin of its individual 16×16 tile.
    if (vSize.x < 0.0) texel %= int(16.0*uS);
    ivec2 st = origin+texel;
    int joins = (flags-16777216) >> 1;
    bool left = vWallTangent < 0.5;
    float edgeDistance = min(vWallTangent,1.0-vWallTangent)*16.0;
    if (edgeDistance < 4.0 && (joins & (left ? 4096 : 8192)) != 0) {
      int high = left ? joins : joins >> 6;
      ivec2 other = ((left ? packedSrc >> 13 : packedOwner >> 12) & 1023) | (ivec2(high & 7,(high >> 3) & 7) << 10);
      // The material's baked relief selects whole texels, including their normals and emission.
      // Shared low-frequency variation follows the seam through the complete height of the panel.
      float ownHeight = texelFetch(uHB,st,0).g, otherHeight = texelFetch(uHB,other+texel,0).g;
      float side = left ? -1.0 : 1.0;
      float shift = terrainRelief(vec2(0.0,depth*levels*panelDepth))*1.65*side;
      if ((otherHeight-ownHeight)*4.0 + shift*(1.0-edgeDistance/4.0) > edgeDistance) st = other+texel;
    }
    vec4 a = texelFetch(uA,st,0);
    if (a.a < 0.5) discard;
    if ((joins & (4096|8192|64)) == 64) {
      // No neighbouring wall blend. The left address holds a full tread tile.
      ivec2 origin = (packedSrc >> 13) | (ivec2(joins & 7, (joins >> 3) & 7) << 10);
      vec2 tread = fract(vec2(vWallTangent, depth * levels * (panelDepth/16.0)));
      a.rgb = texelFetch(uA, origin + ivec2(tread * 16.0*uS), 0).rgb;
    }
    vec3 n = texelFetch(uN,st,0).rgb*2.0-1.0;
    if (shape == 1) {
      n.xy *= vec2(turns == 1 || turns == 2 ? -1.0 : 1.0, turns >= 2 ? -1.0 : 1.0);
    } else {
      if (turns == 1) n.xy = vec2(-n.y,n.x);
      if (turns == 2) n.xy = -n.xy;
      if (turns == 3) n.xy = vec2(n.y,-n.x);
    }
    vec2 gradient = vec2(dFdx(vWallFraction),dFdy(vWallFraction))*uK;
    vec3 faceNormal = normalize(vec3(-rise*gradient,1.0));
    vec3 tangent = normalize(vec3(1.0,0.0,-faceNormal.x/max(faceNormal.z,0.001)));
    vec3 normal = normalize(tangent*n.x + cross(faceNormal,tangent)*n.y + faceNormal*n.z);
    float h = vInst.x - (1.0-frac)*rise/16.0;
    oA = vec4(a.rgb,1.0);
    oN = vec4(normal*0.5+0.5,clamp((h+1.0)*40.0/255.0,0.0,1.0));
    oE = texelFetch(uE,st,0);
    ivec2 owner = packedOwner & 4095;
    oT = vec4(float(owner.x & 255),float(owner.y & 255),float((owner.x>>8)+((owner.y>>8)*16)),0.0)/255.0;
    float run = 1.0/max(length(gradient),0.0001);
    faceGeo(dir,frac,rise,run,oT,oE);
    return;
  }
  bool flip = (flags & 128) != 0;
  // from here on in the sprite's own texels: a sprite baked finer than the tile grid has uS of them per px
  vec2 tLocal = vLocal * uS;
  ivec2 tSize = ivec2((diagonalContact ? vec2(16.0) : vSize) * uS + 0.5);
  lp = clamp(ivec2(floor(tLocal)), ivec2(0), tSize - 1);
  ivec2 lq = flip ? ivec2(tSize.x - 1 - lp.x, lp.y) : lp;
  ivec2 st = ivec2(vSrc.xy) + lq;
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
  if (uOccOn != 1) rimK = 0.0;
  vec3 rimMul = vec3(1.0 - rimK, 1.0 - rimK, 1.0 - rimK * 0.85);
  float fMip = uMip > 0.5 ? uS / uK : 1.0;
  float foot = max(fMip, uBlock);
  if (uBlock > 1.001 && uBlock >= fMip) {
    // sprite resolution below the bake: one texel stands for its whole block (crisp, not blurred)
    ivec2 q = clamp(ivec2(floor((floor(tLocal / uBlock) + 0.5) * uBlock)), ivec2(0), tSize - 1);
    lp = q;
    lq = flip ? ivec2(tSize.x - 1 - q.x, q.y) : q;
    st = ivec2(vSrc.xy) + lq;
    a = texelFetch(uA, st, 0);
  } else if (foot > 1.001) {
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
  bool foamTexel = false;
  int underLiquid = 0;
  bool ctm = vSrc.z <= -4.0;
  vec4 contact = vTint;
  if (ctm) {
    int aMask = int(-4.0-vSrc.z), bMask = int(vSrc.w);
    vec2 local = (vec2(lp)+0.5)/uS;
    vec2 center = local-8.0;
    int side = abs(center.y) >= abs(center.x) ? (center.y < 0.0 ? 0 : 2) : (center.x > 0.0 ? 1 : 3);
    if (((aMask >> 20) & (1 << side)) == 0) discard;
    ivec4 packedUV = ivec4(vTint);
    ivec2 underUV = ivec2((packedUV.r & 1023) | ((packedUV.g & 7) << 10), (packedUV.b & 1023) | ((packedUV.a & 7) << 10)) + lp;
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
    float upper = texelFetch(uHB,st,0).g, lower = texelFetch(uHB,underUV,0).g;
    float grain = terrainRelief(vInst.yz*16.0+local);
    if (bMask < 0) {
      int path = (aMask & 4095) | ((-1-bMask) << 12);
      if (pathDistance(local,path) > clamp(6.6+3.1*(upper-lower)+grain,4.0,7.85)) discard;
    } else {
      ivec3 rows = ivec3(aMask & 4095,bMask & 4095,bMask >> 12);
      float d = materialDistance(local,rows);
      float edge = clamp(1.55+3.8*(upper-lower)+grain,0.12,4.4);
      if (((aMask >> 12) & 3) != 0) {
        if (d > max(0.15,0.85+grain)) discard;
        foamTexel = true;
      } else if (d > edge) {
        if (underLiquid == 0 || d > edge+max(0.12,0.75+0.65*grain)) discard;
        foamTexel = true;
      }
    }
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
  if (foamTexel) {
    alb = vec3(178.0,198.0,208.0)/255.0 * (underLiquid == 2 ? vec3(1.0,0.55,0.2) : vec3(1.0));
    mat = 8; n = vec4(0.5,0.5,1.0,40.4/255.0); e.rgb = vec3(0.0);
  }
  // Flat connections share two alpha masks on the material beneath. Keep its relief and emission.
  bool connected = (flags & 8388608) != 0;
  if (connected) {
    vec4 foot = texelFetch(uA, ivec2(contact.rg) + lp, 0);
    vec4 cap = texelFetch(uA, ivec2(contact.ba) + lp, 0);
    alb = mix(alb, foot.r > 0.5 ? vec3(0.0) : alb * vec3(0.55, 0.57, 0.62), foot.a);
    alb = mix(alb, cap.r > 0.5 ? vec3(0.0) : min(alb * 1.23 + 0.04, vec3(1.0)), cap.a);
  }
  if (diagonalContact) {
    vec3 edge = diagonalMask.r > 0.5 ? vec3(0.0) : upper ? min(alb*1.23+0.04,vec3(1.0)) : alb*vec3(0.55,0.57,0.62);
    alb = mix(alb,edge,diagonalMask.a);
  }
  if (mat == 6) { if (!hBlend && !ctm && !connected) alb *= vTint.rgb; mat = 0; }
  else if ((flags & 32) != 0) alb *= vTint.rgb;
  float h = vInst.x + n.a * 255.0 / 40.0 - 1.0;
  vec3 nn = n.rgb * 2.0 - 1.0;
  if (flip) nn.x = -nn.x;
  // ---- autotiled raised edges (terrain tops): rims / coping on exposed edges, rounded or chamfered
  // outer corners, lit inner corners; and contact skirting where higher ground meets this tile
  if (vSrc.z > -1.5 && vSrc.z < -0.5) {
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
  oA = vec4(alb, 1.0);
  oN = vec4(nn * 0.5 + 0.5, clamp((h + 1.0) * 40.0 / 255.0, 0.0, 1.0));
  // (the material's high bit marks objects: chests, doors, characters)
  oE = vec4(e.rgb * (ctm || hBlend || connected ? 1.0 : vTint.a), float(mat + ((flags & 64) != 0 ? 128 : 0)) / 255.0);
  int tx = int(vInst.y + 0.5), ty = int(vInst.z + 0.5);
  // (the high bits of B: 128 a wall face, which shadows treat as the upright side of the ground above
  // it; 64 a fixture hung on the terrain, a torch, which is no ground at all for shadows)
  oT = vec4(float(tx & 255), float(ty & 255), float((tx >> 8) + (ty >> 8) * 16 + ((flags & 33554432) != 0 ? 64 : 0)), 0.0) / 255.0;
  // The map is a flat grid: ground is drawn where it is, whatever its height. Only what stands on
  // the ground is drawn higher up the screen, by its height above that ground: this is that height.
  oT.a = uOccOn == 1 ? clamp((h - vInst.x) * 40.0 / 255.0, 0.0, 1.0) : 0.0;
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
uniform sampler2D uStacks;  // upper and lower adjoining storeys of each native sector
uniform bool uStackOn;
uniform vec2 uSunXY;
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
  ivec4 tb = ivec4(texture(uT, uv) * 255.0 + 0.5);
  bool cliff = (tb.z & 192) == 192;   // a face of the baked terrain (ART_FS)
  if (!cliff && (tb.z & 64) != 0) discard;   // a torch on a wall is not ground: it would shadow the wall around it
  ivec2 t = ivec2(floor(uCastO + gl_FragCoord.xy / uCastR));
  ivec2 sz = textureSize(uLift, 0);
  float L = t.x >= 0 && t.y >= 0 && t.x < sz.x && t.y < sz.y ? texelFetch(uLift, t, 0).r * 255.0 / 16.0 : h;
  // only the level is scaled, not the texture's own small bumps (those would shadow their neighbours);
  // a pixel below its tile's level (the low half of a tile cut at 45 degrees, a bank) is scaled as low
  // as it is. A wall face is drawn inside its raised tile, but the wall stands upright at the tile's
  // edge: the ground there is the top's, and the terrain is solid boxes, for the sun and point lights.
  // A baked cliff face is drawn as a ramp over the ground it stands in front of, but it is upright
  // too, on its toe: the ground under the drawing is solid up to the face's crest, which is that many
  // px below its tile's lift (a tile can hold the faces of more than one storey).
  float g = cliff ? (L - float(tb.w & 31) / 16.0) * uDepth : (tb.z & 128) != 0 ? L * uDepth : h + (uDepth - 1.0) * min(L, h);
  float sunHeight = g;
  if (cliff && uStackOn) {
    vec2 uvStack = fract(uCastO + gl_FragCoord.xy / uCastR);
    int sector = uvStack.x >= uvStack.y ? (uvStack.x + uvStack.y >= 1.0 ? 1 : 0) : (uvStack.x + uvStack.y >= 1.0 ? 2 : 3);
    int stack = int(texelFetch(uStacks, t, 0)[sector] * 255.0 + 0.5);
    // Successive touching faces are the drawing of one upright cliff. Carry its
    // full crest out to the bottom toe; a walkable shelf ends the column.
    g += float(stack >> 4) * 0.4 * uDepth;

    // A cliff band occupies map cells to show its vertical face. At a junction its
    // drawn toe can step sideways even though the upper crest continues straight.
    // Only the silhouette facing away from the sun can cast from that extended toe.
    const vec2 outward[8] = vec2[8](vec2(0,1), vec2(0,-1), vec2(-1,0), vec2(1,0),
                                     vec2(1,-1), vec2(1,1), vec2(-1,1), vec2(-1,-1));
    float incidence = dot(normalize(outward[tb.w >> 5]), uSunXY / max(length(uSunXY), 0.001));
    sunHeight = mix(g, h * uDepth, smoothstep(-0.08, 0.08, incidence));
  }
  o = clamp(vec4(0.0, g, 0.0, sunHeight) * (20.0 / 255.0), 0.0, 1.0);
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
    vec4 ground = texture(uSrc, q / vec2(textureSize(uSrc, 0)));
    float g = uFirst != 0 ? ground.a : ground.g;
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
uniform sampler2D uStacks;  // upper and lower adjoining storeys of each native sector
uniform bool uStackOn;
uniform vec2 uOff;
uniform float uK;
uniform float uTop;
uniform vec2 uIS;
uniform vec3 uKeyDir, uKeyCol, uAmbTop, uAmbBot, uBg0, uBg1, uFogTint, uGhostTint;
uniform vec4 uLP[${MAX_LIGHTS}];
uniform vec4 uLC[${MAX_LIGHTS}];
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
uniform sampler2D uLift;   // per tile: R its ground's lift (px / 255), G its kind
out vec4 o;
// the lift texture by tile: R the ground's lift (px / 255), G its kind (the shape's KIND bits)
float liftAt(ivec2 t, ivec2 sz) { return texelFetch(uLift, clamp(t, ivec2(0), sz - 1), 0).r; }
int kindAt(ivec2 t, ivec2 sz) { return int(texelFetch(uLift, clamp(t, ivec2(0), sz - 1), 0).g * 255.0 + 0.5); }
bool cutAt(ivec2 t, ivec2 sz) { return (kindAt(t, sz) & 32) != 0; }
bool voidAt(ivec2 t, ivec2 sz) { return t.x < 0 || t.y < 0 || t.x >= sz.x || t.y >= sz.y || (kindAt(t, sz) & 3) == 1; }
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
// The caster map at world point q as it is, texel by texel: the terrain's boxes with their sides on
// the texels' edges (a tile's edge is one), for rays that run along a wall face close in front of it.
vec3 castBox(vec2 q) {
  vec2 uv = (q - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return vec3(-9.0, -9.0, 9.0);
  vec4 c = texelFetch(uCast, ivec2(uv), 0);
  return vec3(c.g, c.r, 1.0 - c.b) * 255.0 / ${CU}.0;
}
// Is P in the sun's shadow? m is a shadow map for one sun direction (SUNSHADOW_FS): for every point of
// the caster map, the highest ground and the span of what stands there as seen along the ray toward
// the sun, each lowered by how far the ray has climbed when it gets there.
float sunOcc(sampler2D m, vec3 P) {
  vec2 uv = (P.xy - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return 0.0;
  vec4 c = texelFetch(m, ivec2(uv), 0);
  // the ground read smoothly between texels, as castAt does
  float g = texture(m, uv / vec2(textureSize(m, 0))).g * 255.0 / ${CU}.0;
  float top = c.r * 255.0 / ${CU}.0, bot = (1.0 - c.b) * 255.0 / ${CU}.0;
  return (g * uTerrainSh > P.z + 0.03 || (top > P.z + 0.03 && bot <= P.z + 0.03)) ? 1.0 : 0.0;
}
// sunOcc for a point just in front of an upright face: the map texel by texel, as castBox reads the
// caster map (read smoothly, the face's own box would reach out over the point and shadow its face).
float sunOccBox(sampler2D m, vec3 P) {
  vec2 uv = (P.xy - uCastO) * uCastR;
  if (uv.x < 0.0 || uv.y < 0.0 || uv.x >= uCastSize.x || uv.y >= uCastSize.y) return 0.0;
  vec4 c = texelFetch(m, ivec2(uv), 0);
  float g = c.g * 255.0 / ${CU}.0, top = c.r * 255.0 / ${CU}.0, bot = (1.0 - c.b) * 255.0 / ${CU}.0;
  return (g * uTerrainSh > P.z + 0.03 || (top > P.z + 0.03 && bot <= P.z + 0.03)) ? 1.0 : 0.0;
}
// the way a face looks out along the ground, by its code (1..8): the four sides, then the diagonals
vec2 faceOut(int fdir) {
  return fdir == 1 ? vec2(0.0, 1.0) : fdir == 2 ? vec2(0.0, -1.0) : fdir == 3 ? vec2(-1.0, 0.0) : fdir == 4 ? vec2(1.0, 0.0)
       : fdir == 5 ? vec2(1.0, -1.0) : fdir == 6 ? vec2(1.0, 1.0) : fdir == 7 ? vec2(-1.0, 1.0) : vec2(-1.0, -1.0);
}
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

// Interpolate directions at tile centres. Keeping their magnitude lets a current die
// out naturally at a still pool or at an eddy where opposing directions meet.
vec2 flowVector(int code) {
  if (code == 1) return vec2(0,-1);
  if (code == 2) return vec2(1,0);
  if (code == 3) return vec2(0,1);
  if (code == 4) return vec2(-1,0);
  const float d = 0.70710678;
  if (code == 5) return vec2(d,-d);
  if (code == 6) return vec2(d,d);
  if (code == 7) return vec2(-d,d);
  return code == 8 ? vec2(-d,-d) : vec2(0);
}
vec2 flowSample(ivec2 cell) {
  ivec2 hi = textureSize(uMask, 0) - 1;
  vec4 mask = texelFetch(uMask, clamp(cell, ivec2(0), hi), 0);
  if ((int(mask.a * 255.0 + 0.5) & 15) != 3) return vec2(0);
  return flowVector(int(mask.b * 255.0 + 0.5) & 15);
}
vec2 waterVelocity(vec2 q) {
  ivec2 cell = ivec2(floor(q - 0.5));
  vec2 f = smoothstep(vec2(0), vec2(1), fract(q - 0.5));
  return mix(mix(flowSample(cell), flowSample(cell+ivec2(1,0)), f.x),
             mix(flowSample(cell+ivec2(0,1)), flowSample(cell+ivec2(1,1)), f.x), f.y);
}
// Short quadratic strokes, tapered at both ends. The anchors live in world
// coordinates so a line may cross a tile (or a chunk) without starting over.
float surfaceStrokes(vec2 q, vec2 dir, float strength, float t, bool rapids) {
  vec2 p = q * (rapids ? 1.25 : 0.95), cell = floor(p);
  vec2 normal = vec2(-dir.y,dir.x);
  float mark = 0.0;
  for (int j=0; j<2; ++j) for (int i=0; i<2; ++i) {
    vec2 id = cell + vec2(i,j);
    float seed = hash(id+3.1), bend = hash(id+11.7)-0.5;
    if (seed < 0.38) continue;
    vec2 delta = p-id-vec2(seed-0.5,bend)*0.43;
    float phase = fract(seed*31.7+t*(0.25+strength*0.35));
    float along = dot(delta,dir) - (phase-0.5)*0.44;
    float len = (0.19+0.22*seed) * (0.8+0.2*strength);
    float a = along/len;
    float across = dot(delta,normal) - (1.0-a*a)*bend*0.13;
    float width = (0.022+0.025*seed) * max(0.0,1.0-a*a);
    float fade = smoothstep(0.0,0.2,phase)*(1.0-smoothstep(0.75,1.0,phase));
    if (abs(a)<1.0 && abs(across)<width) mark = max(mark, fade * (a>0.3 ? 1.0 : 0.7));
  }
  return floor(mark*3.0+0.5)/3.0;
}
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
// Water type controls current and traversal. The distance from land controls its optics,
// continuously across the map grid, river mouths and the edge of the playable map.
float shoreDepthAt(ivec2 cell) {
  return float(int(texelFetch(uMask, cell, 0).a * 255.0 + 0.5) >> 4);
}
float shoreDepth(vec2 w) {
  ivec2 hi = textureSize(uMask, 0) - 1;
  vec2 centres = clamp(w - 0.5, vec2(0), vec2(hi));
  ivec2 c = ivec2(floor(centres)), d = min(c + 1, hi);
  vec2 f = fract(centres);
  float near = mix(mix(shoreDepthAt(c), shoreDepthAt(ivec2(d.x,c.y)), f.x),
                   mix(shoreDepthAt(ivec2(c.x,d.y)), shoreDepthAt(d), f.x), f.y);
  return near + length(w - 0.5 - centres);
}
vec3 waterSurface(vec2 w, float t, out vec3 n, out float glint) {
  vec2 q = floor(w * 16.0 * uTexS) / (16.0 * uTexS);
  float sw = swell(q,t), band = floor(sw * 1.4 + 0.5) / 1.4;
  float far = smoothstep(2.0, 8.0, shoreDepth(w));
  vec3 base = vec3(0.07,0.2,0.38) * (1.0 + band * 0.1) * mix(1.0,0.8,far);
  n = normalize(vec3(-swellGrad(q,t) * 0.18 * (1.0 - far * 0.5), 1.0));
  float detail = smoothstep(0.35,0.9,uK);
  glint = step(0.78*uGlintP.z, sw) * step(1.0 - 0.015*uGlintP.x, hash(floor(w*uGlintP.y))) * detail;
  float foam = foamStreak(w,t) * uFoamK * detail * (1.0 - far * 0.6);
  return mix(base,vec3(0.62,0.7,0.75),foam);
}

// Is the segment from world point P to point light Lp blocked? Both are in the world's own terms
// (tiles; z: height, the ground's level scaled by the layer's depth), the terms of the caster map:
// the terrain as solid boxes, a raised tile standing to its top over its whole footprint (its wall
// faces are the boxes' sides), and the span of every standing thing's column, read texel by texel
// (castBox): read smoothly between texels, a box would reach half a texel out over the ground in front
// of it and swallow a torch that hangs a few hundredths of a tile off its wall. P is off the surface
// by a caster texel along its normal, so it is outside the box it lies on even where the box's side
// is a diagonal (a corner cut at 45 degrees runs through texels as a staircase).
float lightOcc(vec3 P, vec3 Lp) {
  vec2 dxy = Lp.xy - P.xy;
  float len = length(dxy);
  // Step a fixed distance in the world from the lit point: every 0.1 tile, so a one-tile wall or a
  // pillar never falls between two samples, and the samples move smoothly with the point. (A fixed
  // number of steps per ray moved every sample at once wherever the count changed, and the edge of
  // a pillar's shadow came out in steps.)
  // A light carried by something standing (the boss, a wisp, a lit chest) is that thing's own glow:
  // it sits in or against that thing's column in the caster map, and the thing does not shadow its
  // own light. The map does not say what drew a texel, so the carrier is the run of standing columns
  // the light is in or against (within a sample of it), walking out along the ray from the light
  // until the ray leaves it; only that run is left out of the caster term.
  float own = 0.0;
  for (int k = 0; k <= 30; k++) {
    float s = float(k) * 0.1;
    if (s >= len) break;
    vec3 c = castBox(Lp.xy - dxy * (s / len));
    if (c.y <= c.z) {
      if (own > 0.0 || k >= 2) break;
      continue;
    }
    own = s + 0.1;
  }
  float occ = 0.0;
  for (int k = 1; k <= 96; k++) {
    float t = float(k) * 0.1;
    if (t >= len) break;
    float u = t / len;
    vec3 c = castBox(P.xy + dxy * u);
    float zr = mix(P.z, Lp.z, u);
    // the ray is blocked by ground above it, or by something standing there whose volume it passes through
    occ = max(occ, max(smoothstep(0.02, 0.05 + uLSSoft * 0.35, c.x * uTerrainSh - zr), smoothstep(0.02, 0.05 + uLSSoft * 0.35, c.y - zr) * step(c.z, zr + 0.03) * step(own, len - t)));
    if (occ >= 0.999) break;
  }
  return occ;
}
float toon(float x) { return smoothstep(0.02, 0.07, x) * 0.36 + smoothstep(0.28, 0.34, x) * 0.34 + smoothstep(0.6, 0.66, x) * 0.30; }
// How strong a point light is at distance \`dist\` (tiles) for one whose light reaches \`reach\`: the light
// of a small source falls off with the square of the distance, faded out to nothing at its reach
// (by (1 - t^4)^2, t = dist / reach, which leaves the near part as it is). A light's data give its
// colour and its reach, not its strength: it is as strong as makes it give half way out what the
// falloff these lights were made for, (1 - t)^2, gives there, so a light ends where it always did,
// the same for every light. Nearer than the size of a source (a flame, a wisp, a crystal: about a
// quarter of a tile across) the distance is that size, as light from inside its source.
const float SRC = 0.125;
const float HALF = 0.0711111;   // (1 - 1/2)^2 * (1/2)^2 / (1 - (1/2)^4)^2
float pointFalloff(float dist, float reach) {
  float t = max(dist, SRC) / reach, t2 = t * t;
  float win = 1.0 - t2 * t2;
  return win * win * HALF / t2;
}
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
      float outD = length(wq - cl - 0.5);
      if ((int(em.a * 255.0 + 0.5) & 15) != 0) {
        // Continue water wherever a wet reach meets the visible boundary.
        float glint;
        vec3 sa = waterSurface(wq,tt,sn,glint);
        float nlk = max(dot(sn, uKeyDir), 0.0);
        bg = sa * (mix(uAmbBot, uAmbTop, sn.z * 0.5 + 0.5) * uAmbK + uKeyCol * uSunK * toon(nlk));
        float lowK = 1.0 - smoothstep(0.25, 0.75, uKeyDir.z);
        bg += uKeyCol * glint * uGlintK * (0.12 + 0.3 * lowK * uGlintP.w);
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
  bool cliff = (tb.z & 192) == 192;   // a face of the baked terrain (ART_FS): both bits
  tb.z &= 63;   // (the two high bits mark wall faces and fixtures, for the caster map)
  ivec2 tile = ivec2(tb.x + (tb.z & 15) * 256, tb.y + (tb.z >> 4) * 256);
  vec4 M = texelFetch(uMask, tile, 0);
  float fog = M.r, fresh = M.g;
  if (face) mat = matRaw & 15;   // (a wall face keeps how far it is from its foot in the bits above)
  // The map is a flat grid: a pixel of ground is where it is drawn. What stands on the ground is
  // drawn higher up the screen by its height above that ground (hp); h is its height in the world.
  float hp = face ? 0.0 : Tt.a * 255.0 / 40.0;
  vec3 P = vec3(X, Ys + hp, h);
  float t = uTime * uMotion * uWaterK;
  int curtainDir = mat == 7 ? int(E.g * 255.0 + 0.5) : 0;
  bool curtain = curtainDir >= 1 && curtainDir <= 4;
  vec3 emi = (cliff || curtain) ? vec3(0.0) : E.rgb * 1.8;
  int flowC = int(M.b * 255.0 + 0.5), wk = int(M.a * 255.0 + 0.5) & 15;
  // CTM overlays can cross the logical shore. Open sea and still marsh pools retain
  // their optical material even when the map cell underneath is land or flowing water.
  if (mat == 9) { mat = 1; if (wk != 2) flowC = 16; wk = 2; }
  if (mat == 13) { mat = 1; wk = 3; }
  if (mat == 10) { mat = 1; wk = 0; flowC = 0; }
  bool rapid = mat == 11, impact = mat == 12;
  if (rapid) wk = 3;
  if (rapid || impact) mat = 1;
  float waterGlint = 0.0;
  float waterRelief = dot(A.rgb - uSeaAvg,vec3(0.299,0.587,0.114));
  if (mat == 1 || mat == 7) {
    vec3 surfaceNormal;
    vec3 surface = waterSurface(P.xy,t,surfaceNormal,waterGlint);
    // Native water bakes shore, stone and foam detail around one common albedo.
    // Generic sheet water gets its small-scale detail from the same world-space surface.
    float relief = (curtain || (matRaw & 15) >= 9) ? waterRelief : 0.0;
    A.rgb = surface + relief * vec3(0.62,0.76,0.84);
    if (mat == 1) N = surfaceNormal;
  }
  if (mat == 1) {
    vec2 q = floor(P.xy * 16.0 * uTexS) / (16.0 * uTexS);
    float zf = smoothstep(0.35, 0.9, uK);
    if (zf > 0.0) {
      float motion = floor(t * 8.0) / 8.0;
      if (wk == 3) {
        vec2 velocity = waterVelocity(q);
        float speed = length(velocity);
        if (speed > 0.04) {
          float stroke = surfaceStrokes(q, velocity / speed, speed, motion, rapid);
          float gain = (rapid ? 0.26 : 0.15) * smoothstep(0.04, 0.85, speed);
          A.rgb = mix(A.rgb, vec3(0.63,0.82,0.86), stroke * gain * zf * uFoamK);
        }
      }
      if (impact) {
        // The receiving edge has a foamy core which fades into the actual water surface.
        float churn = sin(q.x * 7.3 + q.y * 5.1 - motion * 2.5)
                    + 0.65 * sin(q.y * 12.7 - q.x * 3.2 + motion * 1.8);
        float edge = smoothstep(0.005,0.10,waterRelief);
        A.rgb = mix(A.rgb, vec3(0.82,0.92,0.92), edge * (0.14+0.18*smoothstep(-0.2,0.8,churn))*zf*uFoamK);
      }
    }
    if (uRock > 0.0) {
      // underground water: a soft, banded caustic glow
      float c = floor((0.5 + 0.5 * sin(q.x * 1.7 + t * 0.6) * sin(q.y * 1.4 - t * 0.7)) * 3.0) / 3.0;
      emi += vec3(0.03, 0.1, 0.14) * (0.6 + c);
    }
  } else if (mat == 7) {
    vec2 q = floor(P.xy*16.0*uTexS)/(16.0*uTexS);
    vec2 dir = flowVector(flowC >= 16 && wk != 2 ? flowC >> 4 : flowC);
    if (dot(dir,dir) < 0.5) dir = vec2(0,1);
    float along = dot(q,dir), across = dot(q,vec2(-dir.y,dir.x)), motion = floor(t * 8.0) / 8.0;
    // Ribbons share a world-space axis across all lanes and storeys. Slow lateral
    // undulation keeps each strand continuous, while highlights travel down its length.
    float strand = across * 2.5 + 0.16 * sin(across * 5.1) + 0.11 * sin(along * 2.1 + across * 3.2 - motion * 0.8);
    float lane = floor(strand), id = hash(vec2(lane,3.8));
    float phase = fract(along * (0.34 + 0.17 * id) - motion * (0.56 + 0.18 * id) + id * 7.0);
    float ribbon = abs(fract(strand) - 0.48);
    float detail = smoothstep(0.35,0.9,uK);
    float body = 1.0 - smoothstep(0.16,0.28,ribbon);
    float highlight = step(ribbon,0.07 + 0.055 * id) * smoothstep(0.48,0.80,phase) * (1.0 - smoothstep(0.89,1.0,phase));
    // Narrow descending strands catch the light; water between them keeps the common blue.
    A.rgb = mix(A.rgb, vec3(0.50,0.76,0.83), (0.075 * body + 0.26 * highlight) * detail * uFoamK);
    if (!cliff) N = normalize(vec3(0.0, 0.7, 0.7));
  } else if (mat == 8) {
    // surf: a thin foam line hugging the coast, breathing in and out (kept below the bloom threshold)
    A.rgb *= 0.78 + 0.2 * sin(t * 1.3 + floor(P.x * 4.0) * 0.9 + floor(P.y * 4.0) * 0.7);
  } else if (mat == 2) {
    vec2 q = floor(P.xy * 8.0) / 8.0;
    emi *= 0.75 + 0.35 * sin(t * 1.8 + q.x * 2.1 + q.y * 1.7) + 0.15 * sin(t * 3.7 + q.y * 5.0);
  } else if (mat == 3) {
    N = normalize(N + vec3(sin(P.y * 2.0 + t * 0.4), 0.0, 0.0) * 0.1);
  }
  // ---- The pixel as a point of the world, for point lights: where it is (W), the way its surface
  // faces (Ng), and that with the texture's relief on it (Np). Heights are the world's: the ground's
  // level scaled by the layer's depth (as the caster map and the lights have them), and what stands
  // on the ground by its own height above it.
  vec3 W, Ng, Np;
  int fcode = int(Tt.a * 255.0 + 0.5);
  float wallHeight = 0.5;
  bool upright = false;   // W is on a face that stands upright (the sun's shadows fall on it there)
  if (curtain) {
    vec2 s = flowVector(curtainDir);
    vec2 pixel = vec2(X, Ys);
    float distance = floor(E.b * 255.0 + 0.5) - dot(s, pixel - vec2(tile));
    W = vec3(pixel + s * distance, (E.r * 255.0 / 40.0 - 1.0) * uDepth);
    Ng = vec3(s, 0.0);
    Np = Ng;
    N = Ng;
    upright = true;
  } else if (cliff) {
    // A cliff face of the baked terrain. It is drawn as a ramp, toe to crest, over the ground behind
    // its toe, and is upright on its toe line as a built wall's face is on its foot: the pixel is on
    // the face straight out from where it is drawn, at its own height. The toe line passes through
    // corners of the tile grid, and the g-buffer has how far up the run the pixel is to half a unit,
    // which puts it on that line exactly. (A baked face has no relief of its own: its normal is up.)
    vec2 s = faceOut((fcode >> 5) + 1);
    vec2 S0 = vec2(X, Ys);
    float foot = floor(dot(s, S0) + float((matRaw >> 4) & 15) * 0.5 + 0.5);
    W = vec3(S0 + s * (foot - dot(s, S0)) / dot(s, s), h * uDepth);
    if (uStackOn) {
      vec2 uvStack = fract(S0);
      int sector = uvStack.x >= uvStack.y ? (uvStack.x + uvStack.y >= 1.0 ? 1 : 0) : (uvStack.x + uvStack.y >= 1.0 ? 2 : 3);
      int stack = int(texelFetch(uStacks, tile, 0)[sector] * 255.0 + 0.5);
      float below = float(stack & 15), above = float(stack >> 4);
      float depth = max(1.0, floor(E.g * 255.0 + 0.5));
      W.xy += s * (below * depth / dot(s, s));
      float crest = liftAt(tile, textureSize(uLift, 0)) * 255.0 / 16.0 - float(fcode & 31) / 16.0;
      wallHeight = clamp((below + 1.0 + (h - crest) / 0.4) / (1.0 + below + above), 0.0, 1.0);
    }
    Ng = vec3(normalize(s), 0.0);
    W.xy += vec2(-s.y, s.x) * ((floor(E.r * 255.0 + 0.5) - 128.0) / 48.0);
    Np = normalize(vec3(N.xy, 0.0));   // continuous across a straight-to-diagonal mitre
    upright = true;
  } else if (face && (fcode & 31) != 0) {
    upright = true;
    // A wall face is upright, along the foot of the raised ground (a tile edge, or a tile diagonal for
    // a corner cut at 45 degrees), and looks out along the ground (s). It is drawn as a ramp inside
    // the raised tile, rising back from its foot: the pixel is on the face straight back from where
    // it is drawn, at its own height. (The g-buffer has its distance from the foot to half a tile;
    // the foot is a line of whole tiles, which puts the pixel on it exactly.)
    int fdir = (fcode >> 5) + 1;
    float lean = float((fcode & 31) - 1) / 30.0 * 1.5707963;
    vec2 s = faceOut(fdir);
    vec2 nH = normalize(s);
    vec2 S0 = vec2(X, Ys);
    float foot = floor(dot(s, S0) + length(s) * float((matRaw >> 4) & 15) * 0.5 + 0.5);
    W = vec3(S0 + s * (foot - dot(s, S0)) / dot(s, s), h * uDepth);
    // The face stands only along the part of that line where the raised ground does end there: a
    // straight face where the tile behind the line is raised to the face's top and the tile in front is
    // lower; a cut where the tile behind is cut at 45 degrees on that side (its two tiles beside that
    // corner lower). The drawing carries a face a little past its ends (an inner corner's square shows
    // two faces meeting on a diagonal; a cut's ramp runs on into the tile beside it): there the pixel is
    // the face at its nearest end. The line is cut into whole tiles' sides or diagonals, between points
    // of the tile grid; this looks at the five pieces of it nearest the pixel.
    {
      ivec2 lsz = textureSize(uLift, 0);
      float Lself = liftAt(ivec2(floor(S0)), lsz);
      vec2 tg = vec2(-s.y, s.x);
      float u = dot(tg, W.xy) / dot(tg, tg);
      // (where along the line the grid's points are: a point of the grid on it, as u)
      float u0 = fdir <= 4 ? 0.0 : dot(tg, vec2(0.0, foot * s.y)) / 2.0;
      float base = u0 + floor(u - u0);
      float best = 0.0, bestD = 9.0;
      for (int m = -2; m <= 2; m++) {
        float c = base + float(m) + 0.5;   // the middle of a piece, m pieces over
        vec2 C = W.xy + tg * (c - u);
        bool stands;
        if (fdir <= 4) {
          stands = liftAt(ivec2(floor(C - s * 0.5)), lsz) >= Lself && liftAt(ivec2(floor(C + s * 0.5)), lsz) < Lself;
        } else {
          ivec2 q = ivec2(floor(C - s * 0.25)), sd = ivec2(s);
          float Lq = liftAt(q, lsz);
          float La = liftAt(q + ivec2(sd.x, 0), lsz), Lb = liftAt(q + ivec2(0, sd.y), lsz);
          stands = cutAt(q, lsz) && Lq >= Lself && max(La, Lb) < Lself && !voidAt(q + ivec2(sd.x, 0), lsz) && !voidAt(q + ivec2(0, sd.y), lsz);
        }
        float e = clamp(u, c - 0.5, c + 0.5) - u;   // how far along the line that piece's nearest point is
        if (stands && abs(e) < bestD) { bestD = abs(e); best = e; }
      }
      if (bestD < 9.0) W.xy += tg * best;
    }
    Ng = vec3(nH, 0.0);
    // the relief: the g-buffer's normal is the ramp's, leaning back by \`lean\`, with the texture's
    // relief added; the same relief on the upright face
    vec3 Gl = vec3(nH * sin(lean), cos(lean));
    Np = normalize(Ng + N / max(dot(N, Gl), 0.5) - Gl);
  } else {
    vec2 q = vec2(X, Ys + hp);
    ivec2 lsz = textureSize(uLift, 0);
    float Lt = texelFetch(uLift, clamp(ivec2(floor(q)), ivec2(0), lsz - 1), 0).r * 255.0 / 16.0;
    // (only the ground's level is scaled, not the relief of its texture, as in the caster map)
    float zb = h - hp;
    W = vec3(q, zb + (uDepth - 1.0) * min(Lt, zb) + hp);
    Ng = N;
    Np = N;
  }
  // key light with height-field shadow march toward the light
  float nl = dot((cliff || curtain) ? Np : N, uKeyDir);
  if (mat == 5 || mat == 3) nl = (nl + 0.4) / 1.4;
  float sh = 1.0;
  if (uShadowMode > 0.5 && uSun.z > 0.02) {
    float gS = 16.0 * uTexS;
    // the height of this pixel in the shadow maps' terms: the ground there as the caster map has it
    // (its level scaled by the layer's depth), and what stands on the ground at its own height above it
    float zs = castAt(P.xy).x + hp;
    vec3 Pg = vec3((floor(P.x * gS) + 0.5) / gS, (floor(P.y * gS) + 0.5) / gS, zs + 0.02);
    float occ0;
    if (upright) {
      // An upright face (a built wall's, a cliff's) receives the sun's shadows where it stands, not
      // where it is drawn: at the point of its foot straight below the pixel, at the pixel's own
      // height, a caster texel out from the face (so off the box the face is a side of). The map says
      // how high the shadow reaches over each point of the ground, so a shadow climbs a face as far as
      // its caster is tall, and a low caster shades only the foot. A face turned from the sun is in
      // the shadow of the ground it holds up, whatever the sun's height.
      vec2 outwards = cliff ? Np.xy : Ng.xy;
      vec2 so = outwards / max(abs(outwards.x), abs(outwards.y));
      vec3 Pf = vec3(W.xy + so / uCastR, W.z + 0.02);
      if (dot(outwards, uSun.xy) <= 0.0 && uTerrainSh > 0.5) occ0 = 1.0;
      else {
        occ0 = sunOccBox(uSh0, Pf);
        if (uShadowSoft > 0.0) occ0 = (occ0 * 2.0 + sunOccBox(uSh1, Pf) + sunOccBox(uSh2, Pf)) * 0.25;
      }
    } else {
      occ0 = sunOcc(uSh0, Pg);
      // soft edges: the sun a little to either side
      if (uShadowSoft > 0.0) occ0 = (occ0 * 2.0 + sunOcc(uSh1, Pg) + sunOcc(uSh2, Pg)) * 0.25;
    }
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
  vec3 amb = mix(uAmbBot, uAmbTop, (cliff || curtain) ? 0.85 : N.z * 0.5 + 0.5) * ao * uAmbK;
  // dynamic objects (chests, doors, NPCs, gates) get a lift + rim so they stay easy to spot
  float isObj = !face && matRaw >= 128 ? 1.0 : 0.0;   // (a wall face keeps its distance from its foot in the high bits)
  amb += vec3(0.3, 0.28, 0.34) * isObj;
  float direct = toon(max(nl, 0.0)) * sh;
  if (cliff || curtain) {
    // The stone bands already describe the rock. Diffuse sky and ground bounce
    // keep them visible in daylight, even on a face turned away from the sun.
    float fill = curtain ? 0.78 : mix(0.41, 0.52, wallHeight);
    direct = fill + (1.0 - fill) * max(nl, 0.0) * sh;
  }
  vec3 key = uKeyCol * uSunK * direct;
  vec3 V = vec3(0.0, 0.7071, 0.7071);
  bool shiny = mat == 1 || mat == 4;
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
  // where shadow rays start: a caster texel off the surface along its normal (see lightOcc)
  vec3 W0 = W + vec3((cliff ? Np.xy : Ng.xy) / uCastR, 0.03);
  for (int i = 0; i < ${MAX_LIGHTS}; i++) {
    if (i >= uNL) break;
    vec4 L = uLP[i];   // (in the world's terms, as W)
    vec3 d = L.xyz - W;
    float dist = length(d);
    if (dist >= L.w) continue;
    float att = pointFalloff(dist, L.w);
    vec3 l = d / max(dist, 1e-3);
    float nd = dot(Np, l);
    if (mat == 5 || mat == 3) nd = (nd + 0.4) / 1.4;
    if (nd <= 0.0) continue;
    float lo = (i < uLSN && uCastOn > 0.5) ? lightOcc(W0, L.xyz) * uLSK : 0.0;
    float pul = uLC[i].w > 0.0 ? 0.72 + 0.28 * sin(uTime * uMotion * uLC[i].w + L.x * 3.1 + L.y) : 1.0;
    pl += uLC[i].rgb * uPointK * smoothstep(0.0, 0.9, nd * att * 1.6) * pul * (1.0 - lo);
    if (shiny && mat != 1) {
      vec3 hv = normalize(l + V);
      spec += uLC[i].rgb * step(0.93, dot(Np, hv)) * att * 0.8 * pul * (1.0 - lo);
    }
    if (mat == 1) spec += uLC[i].rgb * waterGlint * att * 0.6 * pul * uGlintPL * (1.0 - lo);
  }
  if (fog > 0.5) { pl *= 0.25; spec *= 0.2; emi *= 0.35; }
  vec3 c = A.rgb * (amb + key + pl) + spec + emi;
  c += isObj * vec3(1.0, 0.85, 0.6) * pow(1.0 - clamp(dot(N, V), 0.0, 1.0), 3.0) * 0.35;
  if (fog > 0.5) {
    // unreachable: read the map from a flat, desaturated, cool version (independent of the mood's darkness)
    float l = dot(A.rgb * (0.55 + 0.45 * max(N.z, 0.0)) + ((cliff || curtain) ? vec3(0.0) : E.rgb * 0.25), vec3(0.3, 0.59, 0.11));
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
