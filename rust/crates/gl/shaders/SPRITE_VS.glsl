#version 300 es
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
}