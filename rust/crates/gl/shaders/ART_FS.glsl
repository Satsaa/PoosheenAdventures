#version 300 es
precision highp float;
precision highp int;

// Baked terrain tiles (render/terrain_art.rs): each tile of the map is exactly its own unit square,
// drawn into a chunk's G-buffer below everything composed over it. The art is opaque and already
// shows the landform (faces included). Its info texture says what each texel is (pterrain
// art::info): its height, so a cliff face drawn across a tile rises from its toe to its crest texel
// by texel as drawn (the sun, contact shadows and point lights then follow the drawn landform, not a
// whole tile at one height), and whether it is water, and which.
uniform bool uOpeningRockOnly;
uniform sampler2D uArt, uArtInfo;
uniform float uLiftPx;   // px of lift a storey (shape's LIFT_PX)
in vec2 vLocal;          // px within the tile, 0..16
flat in vec4 vSrc;       // atlas texel origin of the tile's recipe, texels per side of a recipe, its top storey
flat in vec4 vInst;      // the tile's lift (tiles), tile x, tile y, its north sector's face
flat in vec4 vTint;      // material id of its land, its east, south and west sectors' faces
layout(location=0) out vec4 oA;
layout(location=1) out vec4 oN;
layout(location=2) out vec4 oE;
layout(location=3) out vec4 oT;
// A vertical projection at a mitre ends at the intersection of both toe lines. Projecting
// each face separately to its nearest point on its own line splits one seam into two receivers.
void jointVertex(int join, vec2 vertex, float weight, vec2 s, float offset, float depth,
                 inout vec2 normal, inout float tangentShift) {
  if (join == 0) return;
  vec2 tangent = vec2(-s.y, s.x);
  float side = (join & 1) == 0 ? 1.0 : -1.0;
  vec2 other = sign(s + side * tangent);
  float otherDepth = 1.0 + float((join - 1) >> 1);
  float up = offset - dot(s, vertex);
  vec2 nearest = s * up / dot(s, s);
  float shift = (up * otherDepth / depth - dot(other, nearest)) / dot(other, tangent);
  tangentShift += weight * shift;
  normal += weight * (normalize(normalize(other) + normalize(s)) - normalize(s));
}
void main() {
  int size = int(vSrc.z + 0.5);
  ivec2 p = clamp(ivec2(floor(vLocal / 16.0 * float(size))), ivec2(0), ivec2(size - 1));
  ivec2 at = ivec2(vSrc.xy + 0.5) + p;
  oA = vec4(texelFetch(uArt, at, 0).rgb, 1.0);
  ivec2 info = ivec2(texelFetch(uArtInfo, at, 0).rg * 255.0 + 0.5);
  int cls = info.y >> 5;
  // A storey's lift in whole px, as the map's tiles have it (shape's lift_of), so ground drawn here
  // at a storey is exactly as high as a tile of that storey beside it (a step of a fraction of a px
  // between them would cast a line of shadow); a face between storeys runs between their lifts.
  // The tile's own lift stands for its top storey.
  bool cap = cls == 7 && (info.x & 128) != 0;
  float s0 = float(cls == 7 ? info.x & 15 : info.x);
  float lo = floor(s0 * uLiftPx + 0.5), hi = floor((s0 + 1.0) * uLiftPx + 0.5);
  float lift = vInst.x * 16.0 - floor(float(int(vSrc.w) & 255) * uLiftPx + 0.5) + mix(lo, hi, float(info.y & 31) / 32.0);
  oN = vec4(0.5, 0.5, 1.0, clamp((lift / 16.0 + 1.0) * 40.0 / 255.0, 0.0, 1.0));
  // still water calm (10), a river (1, its tile's flow), falls (7), the sea (9); land its ground's
  float mat = cls == 1 ? 10.0 : cls == 2 ? 13.0 : cls == 3 ? 7.0 : cls == 4 ? 9.0 :
              cls == 5 ? 11.0 : cls == 6 ? 12.0 : cls == 7 ? (cap ? 14.0 : 15.0) : float(int(vTint.x) & 15);
  oE = vec4(0.0, 0.0, 0.0, mat / 255.0);
  int tx = int(vInst.y) & 4095, ty = int(vInst.z) & 4095;
  oT = vec4(float(tx & 255), float(ty & 255), float((tx >> 8) + (ty >> 8) * 16), 0.0) / 255.0;
  if (cap) {
    const vec2 outDir[8] = vec2[8](vec2(0,1), vec2(0,-1), vec2(-1,0), vec2(1,0),
                                     vec2(1,-1), vec2(1,1), vec2(-1,1), vec2(-1,-1));
    oN.rgb = vec3(normalize(outDir[(info.x >> 4) & 7]), 0.0) * 0.5 + 0.5;
  }
  // A cliff face is drawn as a ramp, toe to crest, but for light it is upright on its toe line with
  // the raised ground solid behind it, as a built wall's face is. Each of the tile's four triangular
  // sectors is flat ground or one face (render::art_faces::face_code): which way it looks out, its
  // run, where the tile's corner is in that run, and how far its crest is below the tile's lift. A
  // texel of it says so in the bits a built face uses: both high bits of B (a baked face), in A the
  // way out and the crest's drop (px), and above the material how far up the run it is, in halves.
  // The toe line passes through corners of the tile grid, so that is enough to find it exactly.
  // Falling water stands on the face too. Water pooled on the landing remains level.
  vec2 uv = (vec2(p) + 0.5) / float(size);
  int k = uv.x >= uv.y ? (uv.x + uv.y >= 1.0 ? 1 : 0) : (uv.x + uv.y >= 1.0 ? 2 : 3);
  int code = int(k == 0 ? vInst.w : vTint[k]);
  int fdir = code & 15;
  if (uOpeningRockOnly && (fdir == 0 || (cls == 7 && !cap))) discard;
  if (fdir != 0 && (cls == 0 || cls == 3 || cls == 7) && mat < 15.5) {
    vec2 s = fdir == 1 ? vec2(0.0, 1.0) : fdir == 2 ? vec2(0.0, -1.0) : fdir == 3 ? vec2(-1.0, 0.0) : fdir == 4 ? vec2(1.0, 0.0)
           : fdir == 5 ? vec2(1.0, -1.0) : fdir == 6 ? vec2(1.0, 1.0) : fdir == 7 ? vec2(-1.0, 1.0) : vec2(-1.0, -1.0);
    float offset = float(((code >> 5) & 31) - 4), depth = float(1 + ((code >> 4) & 1));
    float up = offset - dot(s, uv);
    if (cls == 7) {
      // A walkable opening follows the height of the cut as a slope; it casts and receives
      // light at its own position, including at the boundary with the adjoining level ground.
      if (!cap && up > 0.0 && up < depth) {
        float t = up / depth;
        // Hermite endpoints meet a landing horizontally and carry the grade across adjoining storeys.
        float m0 = (info.x & 16) != 0 ? 1.0 : 0.0, m1 = (info.x & 32) != 0 ? 1.0 : 0.0;
        float grade = 6.0 * t * (1.0 - t) + m0 * (1.0 - t) * (1.0 - 3.0*t) + m1 * t * (3.0*t - 2.0);
        oN.rgb = normalize(vec3(s * grade * (hi - lo) / (16.0 * depth), 1.0)) * 0.5 + 0.5;
      }
    } else if (up >= 0.0 && up <= depth) {
      vec2 normal = normalize(s);
      float correction = 0.0;
      if ((code >> 15) != 0) {
        const vec2 corners[4] = vec2[4](vec2(0,0), vec2(1,0), vec2(1,1), vec2(0,1));
        vec2 a = corners[k], b = corners[(k + 1) & 3];
        float wc = 1.0 - 2.0 * max(abs(uv.x - 0.5), abs(uv.y - 0.5));
        float wb = dot(uv - a, b - a) - 0.5 * wc;
        jointVertex((code >> 15) & 7, a, 1.0 - wb - wc, s, offset, depth, normal, correction);
        jointVertex((code >> 18) & 7, b, wb, s, offset, depth, normal, correction);
        jointVertex((code >> 21) & 7, vec2(0.5), wc, s, offset, depth, normal, correction);
      }
      // A concave corner can be wider at its crest than at its foot. Clamp the
      // receiver to the physical length of its toe, including triangular end pieces.
      vec2 tangent = vec2(-s.y, s.x);
      float along = dot(uv, tangent);
      float foot = along + correction * dot(s, s);
      int lo = (int(vTint.x) >> (4 + 3*k)) & 7, hi = (int(vSrc.w) >> (8 + 3*k)) & 7;
      if (lo != 0) foot = max(foot, float(lo - 3));
      if (hi != 0) foot = min(foot, float(4 - hi));
      correction = (foot - along) / dot(s, s);
      oN.rgb = vec3(normalize(normal), 0.0) * 0.5 + 0.5;
      // The terrain is non-emissive. R carries the signed correction along (-s.y,s.x).
      oE.r = (128.0 + round(correction * 48.0)) / 255.0;
      oE.g = depth / 255.0;
      oT.b += 192.0 / 255.0;
      oT.a = float(((fdir - 1) << 5) | ((code >> 10) & 31)) / 255.0;
      oE.a = (mat + 16.0 * floor(up * 2.0 + 0.5)) / 255.0;
    }
  }
  // The face bits above still describe the solid rock for the caster pass. The falling water
  // in front of it receives light on a single upright sheet, including above inset shelves.
  int curtain = int(vInst.y) >> 12, dir = curtain & 7;
  if (cls == 3 && dir != 0) {
    float along = dir == 1 ? 1.0-uv.y : dir == 2 ? uv.x : dir == 3 ? uv.y : 1.0-uv.x;
    float height = mix(float(int(vInst.z) >> 12), float(int(vTint.x) >> 16), along) / 32.0;
    float base = floor(height);
    float z = mix(floor(base*uLiftPx+0.5), floor((base+1.0)*uLiftPx+0.5), height-base);
    z += vInst.x*16.0 - floor(float(int(vSrc.w) & 255)*uLiftPx+0.5);
    oE.rgb = vec3(clamp((z/16.0+1.0)*40.0,0.0,255.0), float(dir), float(curtain >> 3)) / 255.0;
  }

}
