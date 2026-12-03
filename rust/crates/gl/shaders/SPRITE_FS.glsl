#version 300 es
precision highp float;
precision highp int;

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
}