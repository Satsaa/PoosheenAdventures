#version 300 es
precision highp float;
precision highp int;

// Baked terrain tiles (render/terrain_art.rs): each tile of the map is exactly its own unit square,
// drawn into a chunk's G-buffer below everything composed over it. The art is opaque and already
// shows the landform (faces included). Its info texture says what each texel is (pterrain
// art::info): its height, so a cliff face drawn across a tile rises from its toe to its crest texel
// by texel as drawn (the sun, contact shadows and point lights then follow the drawn landform, not a
// whole tile at one height), and whether it is water, and which.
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
  float s0 = float(info.x);
  float lo = floor(s0 * uLiftPx + 0.5), hi = floor((s0 + 1.0) * uLiftPx + 0.5);
  float lift = vInst.x * 16.0 - floor(vSrc.w * uLiftPx + 0.5) + mix(lo, hi, float(info.y & 31) / 32.0);
  oN = vec4(0.5, 0.5, 1.0, clamp((lift / 16.0 + 1.0) * 40.0 / 255.0, 0.0, 1.0));
  // still water calm (10), a river (1, its tile's flow), falls (7), the sea (9); land its ground's
  float mat = cls == 1 ? 10.0 : cls == 2 ? 1.0 : cls == 3 ? 7.0 : cls == 4 ? 9.0 :
              cls == 5 ? 11.0 : cls == 6 ? 12.0 : vTint.x;
  oE = vec4(0.0, 0.0, 0.0, mat / 255.0);
  int tx = int(vInst.y + 0.5), ty = int(vInst.z + 0.5);
  oT = vec4(float(tx & 255), float(ty & 255), float((tx >> 8) + (ty >> 8) * 16), 0.0) / 255.0;
  // A cliff face is drawn as a ramp, toe to crest, but for light it is upright on its toe line with
  // the raised ground solid behind it, as a built wall's face is. Each of the tile's four triangular
  // sectors is flat ground or one face (render::art_faces::face_code): which way it looks out, its
  // run, where the tile's corner is in that run, and how far its crest is below the tile's lift. A
  // texel of it says so in the bits a built face uses: both high bits of B (a baked face), in A the
  // way out and the crest's drop (px), and above the material how far up the run it is, in halves.
  // The toe line passes through corners of the tile grid, so that is enough to find it exactly.
  // (Only land is a face: water on a cliff's sector, pooled or falling, keeps its own material and
  // light. A texel of the sector in front of the toe or behind the crest is drawn flat too.)
  vec2 uv = (vec2(p) + 0.5) / float(size);
  int code = int((uv.x >= uv.y ? (uv.x + uv.y >= 1.0 ? vTint.y : vInst.w) : (uv.x + uv.y >= 1.0 ? vTint.z : vTint.w)) + 0.5);
  int fdir = code & 15;
  if (fdir != 0 && cls == 0 && mat < 15.5) {
    vec2 s = fdir == 1 ? vec2(0.0, 1.0) : fdir == 2 ? vec2(0.0, -1.0) : fdir == 3 ? vec2(-1.0, 0.0) : fdir == 4 ? vec2(1.0, 0.0)
           : fdir == 5 ? vec2(1.0, -1.0) : fdir == 6 ? vec2(1.0, 1.0) : fdir == 7 ? vec2(-1.0, 1.0) : vec2(-1.0, -1.0);
    float up = float(((code >> 8) & 31) - 4) - dot(s, uv);
    if (up >= 0.0 && up <= float((code >> 4) & 15)) {
      oT.b += 192.0 / 255.0;
      oT.a = float(((fdir - 1) << 5) | (code >> 13)) / 255.0;
      oE.a = (mat + 16.0 * floor(up * 2.0 + 0.5)) / 255.0;
    }
  }
}
