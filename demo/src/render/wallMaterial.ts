// Look up a wall panel on the crest of its actual face. Its screen tiles may span several materials.
import { cutsOf, runOf, KIND, type Field, type Low } from '../core/shape';
import { T } from '../core/types';
import { isStairs, tile } from '../content';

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

/** Whether the same cut continues through a toe endpoint instead of turning onto a cardinal face. */
export function cutContinues(field: Field, ax: number, ay: number, sx: number, sy: number, low: number, side: number) {
  const x = ax + side * sx,
    y = ay - side * sy;
  return (
    x >= 0 &&
    y >= 0 &&
    x < field.w &&
    y < field.h &&
    field.lift(y * field.w + x) === field.lift(ay * field.w + ax) &&
    cutsOf(field, x, y).some(([dx, dy, z]) => dx === sx && dy === sy && z === low)
  );
}

type Crest = [toeX: number, toeY: number, runX: number, runY: number];
/** A turn's cardinal arm shares the cut crest up to its physical endpoint, across all atlas panels. */
function cutCrest(field: Field, ax: number, ay: number, nx: number, ny: number, q: Low, localKind: number): Crest | undefined {
  const top = q.Lq + q.dL,
    horizontal = ny !== 0;
  if (field.lift(ay * field.w + ax) !== q.Lq) return;
  const lip = !!(localKind & KIND.LIP),
    walk = !!(localKind & KIND.WALK);
  for (const sign of [-1, 1]) {
    const sx = horizontal ? sign : nx,
      sy = horizontal ? ny : sign;
    const run = (sideways: boolean, bank: boolean) =>
      runOf(field, lip, sideways, sy > 0, bank ? KIND.LIQUID : KIND.GROUND, q.dL, walk);
    const reach = Math.ceil(run(horizontal, false) / 16);
    for (let d = 1; d <= reach; d++) {
      const fx = ax + (horizontal ? d * sign : 0),
        fy = ay + (horizontal ? 0 : d * sign);
      const x = fx - nx,
        y = fy - ny;
      if (
        x < 0 ||
        y < 0 ||
        x >= field.w ||
        y >= field.h ||
        field.lift(y * field.w + x) !== top ||
        field.lift(fy * field.w + fx) !== q.Lq
      )
        break;
      const cut = cutsOf(field, x, y).find(([dx, dy, z]) => dx === sx && dy === sy && z === q.Lq);
      if (!cut) continue;
      const bank = cut[3];
      if ((d - 0.5) * 16 >= run(horizontal, bank) || cutContinues(field, x, y, sx, sy, q.Lq, horizontal ? -1 : 1)) continue;
      return [x + 0.5, y + 0.5, (sx * run(true, bank)) / 16, (sy * run(false, bank)) / 16];
    }
  }
}

/** Straight sectors under a cut crest can extend beyond its fixed atlas footprint. */
export function onCutArm(field: Field, x: number, y: number, q: Low, dir: number): boolean {
  const [nx, ny] = NORMAL[dir];
  return !!cutCrest(field, x + (nx ? q.ox / 16 : 0), y + (ny ? q.oy / 16 : 0), nx, ny, q, field.kind(y * field.w + x));
}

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
  const local = ground[y * field.w + x];
  if (isStairs(local)) return offset === 0 ? local : undefined;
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
  const turn = !slope ? cutCrest(field, ax, ay, nx, ny, q, field.kind(y * field.w + x)) : undefined;
  const [toeX, toeY, runX, runY] = turn ?? [
    ax + 0.5 - (slope ? 0 : nx * 0.5),
    ay + 0.5 - (slope ? 0 : ny * 0.5),
    (nx * q.rx) / 16,
    (ny * q.ry) / 16,
  ];
  const steps = Math.max(1, Math.ceil(Math.max(Math.abs(runX), Math.abs(runY))));
  // Sample just inside the crest, then back toward the toe if this face meets another height.
  for (let k = steps; k >= 0; k--) {
    const t = Math.max(0.00001, k / steps - 0.00001);
    const i = index(Math.floor(toeX - runX * t), Math.floor(toeY - runY * t));
    if (i >= 0 && field.lift(i) === top && ground[i] !== T.VOID) {
      const g = ground[i];
      if (isStairs(g)) {
        if (offset) return;
        continue;
      }
      return tile(g).faceGround ?? g;
    }
  }
  if (!offset) {
    const g = ground[y * field.w + x];
    return tile(g).faceGround ?? g;
  }
}
