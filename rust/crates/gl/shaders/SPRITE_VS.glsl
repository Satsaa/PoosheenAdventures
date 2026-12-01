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
  if (iInst.w >= 16777216.0 && iInst.w < 16809984.0) {
    // The usual four-vertex strip becomes one triangle by repeating its last vertex.
    int i = aCorner.y > 0.5 ? 2 : aCorner.x > 0.5 ? 1 : 0;
    position = 16.0*unpackPoint(i == 0 ? iDst.z : i == 1 ? iDst.w : iSrc.z);
    vLocal = unpackPoint(iTint[i]);
    int chart = int(abs(iTint.a)), dir = (chart >> 16) & 15;
    vWallTangent = (chart >> 22) < 2 ? vLocal.x : dir == 1 ? position.x/16.0 :
      dir == 2 ? 1.0-position.x/16.0 : dir == 3 ? position.y/16.0 : 1.0-position.y/16.0;
    int heights = int(iSrc.w);
    if (heights < 0) heights = -1-heights;
    // A diagonal's spare UV component carries a 12-bit height for deep, finely baked cuts.
    vWallFraction = (int(abs(iTint.a)) >> 22) == 1 ? vLocal.y : float((heights >> (8*i)) & 255)/255.0;
  }
  vec2 p = (iDst.xy + position) * uK + uOff;
  gl_Position = vec4(p / uTarget * 2.0 - 1.0, 0.0, 1.0);
  vSrc = iSrc; vInst = iInst; vTint = iTint; vSize = iDst.zw;
}