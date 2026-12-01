// Look up a wall panel on the crest of its actual face. Its screen tiles may span several materials.
import { cutsOf, KIND, type Field, type Low } from '../core/shape';
import { T } from '../core/types';
import { tile } from '../content';

const NORMAL = [
  [0, 0],
  [0, 1],
  [0, -1],
  [-1, 0],
  [1, 0],
  [1, -1],
  [1, 1],
  [-1, 1],
  [-1, -1],
];

/** Offset follows the frame's tangent: -1 and +1 select adjoining panels for relief blending. */
export function wallMaterial(
  field: Field,
  ground: Uint8Array,
  x: number,
  y: number,
  q: Low,
  dir: number,
  offset = 0,
): number | undefined {
  const [nx, ny] = NORMAL[dir];
  const slope = nx !== 0 && ny !== 0,
    top = q.Lq + q.dL;
  const ax = (nx ? x + q.ox / 16 : x) + offset * ny;
  const ay = (ny ? y + q.oy / 16 : y) - offset * nx;
  const index = (x: number, y: number) => (x >= 0 && y >= 0 && x < field.w && y < field.h ? y * field.w + x : -1);
  const anchor = index(ax, ay);
  if (anchor < 0) return;
  if (offset) {
    if (slope) {
      if (
        !(field.kind(anchor) & KIND.CUT) ||
        !cutsOf(field, ax, ay).some(([sx, sy, low]) => sx === nx && sy === ny && low === q.Lq)
      )
        return;
    } else {
      const high = index(ax - nx, ay - ny);
      if (field.lift(anchor) !== q.Lq || high < 0 || field.lift(high) !== top) return;
    }
  }
  const toeX = ax + 0.5 - (slope ? 0 : nx * 0.5);
  const toeY = ay + 0.5 - (slope ? 0 : ny * 0.5);
  const runX = (nx * q.rx) / 16,
    runY = (ny * q.ry) / 16;
  const steps = Math.max(1, Math.ceil(Math.max(Math.abs(runX), Math.abs(runY))));
  // Sample just inside the crest, then back toward the toe if this face meets another height.
  for (let k = steps; k >= 0; k--) {
    const t = Math.max(0.00001, k / steps - 0.00001);
    const i = index(Math.floor(toeX - runX * t), Math.floor(toeY - runY * t));
    if (i >= 0 && field.lift(i) === top && ground[i] !== T.VOID) {
      const g = ground[i];
      return tile(g).faceGround ?? g;
    }
  }
  if (!offset) {
    const g = ground[y * field.w + x];
    return tile(g).faceGround ?? g;
  }
}
