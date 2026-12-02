// Fixed atlas wall art on polygonal faces. These are the TS counterparts of render/wall_tiles.rs.
import { hasCliffStrata, WALL_FRAME_COUNT } from '../bake/wallTiles';
import { cutContinues, onCutArm, wallMaterial } from '../wallMaterial';
import { levelsIn, lowOwner, lowsOf, type Field, type Low } from '../../core/shape';
import type { Frame } from '../bake/sheet';
import type { InstBuf } from './compose';
import type { WallContacts } from './wallContacts';
type Point = [number, number];
type Plane = [number, number, number];
type Face = [number, Plane];
interface Source {
  low: Low;
  planes: Face[];
  cut?: CutChart;
}
const square: Point[] = [
    [0, 0],
    [16, 0],
    [16, 16],
    [0, 16],
  ],
  eps = 1e-7;
const at = (a: Plane, p: Point) => a[0] * p[0] + a[1] * p[1] + a[2];
const minus = (a: Plane, b: Plane): Plane => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const reverse = (a: Plane): Plane => [-a[0], -a[1], -a[2]];
const constant = (v: number): Plane => [0, 0, v];
const equal = (a: Plane, b: Plane) => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2]) < eps;
const clamp = (v: number) => Math.min(1, Math.max(0, v));
const pair = (p: Point) => Math.round(clamp(p[0]) * 4095) | (Math.round(clamp(p[1]) * 4095) << 12);
const corner = (e: boolean, s: boolean) => (e ? (s ? 6 : 5) : s ? 7 : 8);
const quarter = (d: number) => (d === 1 || d === 6 ? 0 : d === 3 || d === 7 ? 1 : d === 2 || d === 8 ? 2 : 3);
function clip(poly: Point[], f: Plane): Point[] {
  const out: Point[] = [];
  if (!poly.length) return out;
  let a = poly[poly.length - 1],
    va = at(f, a);
  for (const b of poly) {
    const vb = at(f, b);
    if (va < -eps !== vb < -eps) {
      const t = va / (va - vb);
      out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
    }
    if (vb >= -eps) out.push(b);
    a = b;
    va = vb;
  }
  return out;
}
function source(low: Low, fit: Point, top: number): Source | null {
  const rx = low.rx * fit[0],
    ry = low.ry * fit[1],
    planes: Face[] = [[0, constant(low.Lq)]];
  for (const [axis, offset, run] of [
    [0, low.ox, rx],
    [1, low.oy, ry],
  ]) {
    if (!offset) continue;
    if (run < 0.25) return null;
    const sign = Math.sign(offset),
      k = (-sign * low.dL) / run,
      edge = sign > 0 ? offset : offset + 16;
    const d = axis === 0 ? (sign > 0 ? 4 : 3) : sign > 0 ? 1 : 2;
    planes.push([d, [axis === 0 ? k : 0, axis === 1 ? k : 0, low.Lq - k * edge]]);
  }
  if (low.cx !== undefined && low.cy !== undefined) {
    const sx = low.cx <= 0 ? 1 : -1,
      sy = low.cy <= 0 ? 1 : -1,
      k = low.dL / Math.max(0.25, rx + ry);
    planes.push([corner(low.cx > low.ox, low.cy > low.oy), [k * sx, k * sy, low.Lq - k * (sx * low.cx + sy * low.cy + 16)]]);
  }
  return planes.some(([, p]) => square.every((pt) => at(p, pt) >= top - eps)) ? null : { low, planes };
}
interface CutChart {
  material: number;
  frame: number;
  dir: number;
  ends: number;
  x: Plane;
  y: Plane;
  rx: number;
  ry: number;
  depth: number;
  levels: number;
}
interface Stamp {
  chart: CutChart;
  u: Plane;
  v: Plane;
  body: boolean;
  cell?: Point;
}
const affine = (a: Plane, scale: number, offset = 0): Plane => [scale * a[0], scale * a[1], scale * a[2] + offset];
const plus = (a: Plane, b: Plane): Plane => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];

function cutChart(field: Field, ground: Uint8Array, x: number, y: number, s: Source, fit: Point): CutChart | undefined {
  const q = s.low;
  if (q.cx === undefined || q.cy === undefined) return;
  const sx = q.cx > q.ox ? 1 : -1,
    sy = q.cy > q.oy ? 1 : -1;
  const ax = x + q.ox / 16,
    ay = y + q.oy / 16;
  const continues = (side: number) => cutContinues(field, ax, ay, sx, sy, q.Lq, side);
  const levels = levelsIn(q.dL),
    rx = q.rx * fit[0],
    ry = q.ry * fit[1];
  const dir = corner(sx > 0, sy > 0),
    ends = (continues(-1) ? 0 : 1) | (continues(1) ? 0 : 2);
  const tall = sy > 0 && ry > 16 * levels,
    joined = levels > 1;
  const frame = ends ? 12 + (ends - 1) * 4 + Number(tall) + 2 * Number(joined) : 1 + 4 * Number(tall) + 6 * Number(joined);
  // One crest owns the diagonal and both straight sectors of this cut.
  const material = wallMaterial(field, ground, x, y, q, dir);
  if (material === undefined) throw new Error('Cut wall has no source tile');
  return {
    material,
    frame,
    dir,
    ends,
    x: [sx, 0, sx > 0 ? -q.ox : q.ox + 16],
    y: [0, sy, sy > 0 ? -q.oy : q.oy + 16],
    rx,
    ry,
    levels,
    depth: tall ? 32 : 16,
  };
}

/** Split a convex polygon by a convex atlas footprint. Keep the outside pieces for the regular wall. */
function partition(poly: Point[], limits: Plane[]): [Point[], Point[][]] {
  const outside: Point[][] = [];
  for (const limit of limits) {
    if (poly.every((pt) => at(limit, pt) >= -eps)) continue;
    if (poly.every((pt) => at(limit, pt) <= eps)) return [[], [...outside, poly]];
    outside.push(clip(poly, reverse(limit)));
    poly = clip(poly, limit);
  }
  return [poly, outside];
}

function subtractLower(poly: Point[], s: Source, p: Plane, ownsTie: boolean): Point[][] {
  if (ownsTie && s.planes.some(([, v]) => equal(v, p))) return [poly];
  const out: Point[][] = [];
  for (const [, v] of s.planes) {
    if (equal(v, p)) continue;
    const d = minus(v, p);
    if (poly.every((pt) => at(d, pt) >= -eps)) {
      out.push(poly);
      return out;
    }
    if (poly.every((pt) => at(d, pt) <= eps)) continue;
    out.push(clip(poly, d));
    poly = clip(poly, reverse(d));
    if (poly.length < 3) break;
  }
  return out;
}
export function drawWallTiles(
  inst: InstBuf,
  atlas: Frame[][],
  ground: Uint8Array,
  field: Field,
  x: number,
  y: number,
  py: number,
  fit: Point,
  contacts: WallContacts,
) {
  const top = field.lift(y * field.w + x);
  const nativeGrid = (g: number) => (atlas[g]?.length ?? 0) >= WALL_FRAME_COUNT && hasCliffStrata(g);
  const src = lowsOf(field, x, y)
    .map((low) => source(low, fit, top))
    .filter((v): v is Source => !!v);
  src.sort(
    (a, b) =>
      Number(a.low.cx === undefined) - Number(b.low.cx === undefined) ||
      Math.abs(a.low.ox) + Math.abs(a.low.oy) - Math.abs(b.low.ox) - Math.abs(b.low.oy),
  );
  for (const s of src) s.cut = cutChart(field, ground, x, y, s, fit);
  const cuts = src.filter((s) => s.cut);
  let fog: Point;
  function polygon(
    poly: Point[],
    s: Source,
    dir: number,
    plane: Plane,
    shape: number,
    axes: Plane[],
    orient: number,
    stamp?: Stamp,
  ) {
    if (poly.length < 3) return;
    // The wedge and the diagonal form one stamp falling from the cut's crest.
    const owner = stamp?.chart.material ?? wallMaterial(field, ground, x, y, s.low, orient);
    if (owner === undefined) return;
    const strata = nativeGrid(owner);
    const center: Point = [poly.reduce((sum, p) => sum + p[0], 0) / poly.length,
      poly.reduce((sum, p) => sum + p[1], 0) / poly.length];
    const levels = levelsIn(s.low.dL);
    const storey = (axis: Plane) => Math.floor((at(axis, center) - s.low.Lq) * levels / s.low.dL);
    if (strata && shape >= 2 && levels > 1 && storey(axes[0]) !== storey(axes[1])) {
      shape = 0;
      orient = dir;
    }
    const gridCorner = strata && shape >= 2;
    const frames = atlas[owner] ?? [];
    if (!stamp && frames.length < 4) return;
    const low = s.low.Lq,
      rise = s.low.dL,
      rot = quarter(stamp?.chart.dir ?? orient),
      south = shape === 0 && dir === 1,
      tallSouth = stamp ? stamp.chart.depth === 32 : south && s.low.ry * fit[1] > 16 * levelsIn(rise) && frames.length > 4,
      tallCorner = gridCorner && (orient === 6 || orient === 7) && s.low.ry * fit[1] > 16 * levels && frames.length >= 28,
      variant = tallSouth ? 4 + shape : shape,
      joined = stamp ? stamp.chart.levels > 1 : levelsIn(rise) > 1 && frames.length > 6 + variant,
      ends = stamp?.chart.ends ?? 0,
      frameIndex = tallCorner ? 24 + (shape - 2) + 2 * (rot % 2) : stamp?.chart.frame ?? variant + (joined ? 6 : 0),
      frame = frames[frameIndex];
    if (stamp) {
      const expectedH = (16 + stamp.chart.depth) * (joined ? 2 : 1);
      if (frame?.w !== 32 || frame.h !== expectedH)
        throw new Error(`Cut terrain requires wall:${owner} frame ${frameIndex} to be 32×${expectedH}`);
    }
    const neighbor = (offset: number) => {
      const material = wallMaterial(field, ground, x, y, s.low, dir, offset);
      return material === undefined || material === owner ? undefined : atlas[material]?.[frameIndex];
    };
    const left = neighbor(-1),
      right = neighbor(1);
    const cell = stamp?.cell;
    const origin = (f: Frame | undefined): Point => f
      ? [f.x + (cell?.[0] ?? 0) * 16 * f.s, f.y + (cell?.[1] ?? 0) * 16 * f.s] : [0, 0];
    const [fx, fy] = origin(frame), [lx, ly] = origin(left), [rx, ry] = origin(right);
    // Keep each packed value exactly representable in a Float32 instance.
    const blend =
      (lx >>> 10) | ((ly >>> 10) << 3) | ((rx >>> 10) << 6) | ((ry >>> 10) << 9) | (left ? 4096 : 0) | (right ? 8192 : 0);
    const norm = (a: number) => clamp((a - low) / rise);
    // The sign selects the outdoor face depth while keeping the packed integer exact.
    const packed = Math.round(rise) | (dir << 16) | (rot << 20) | (shape << 22);
    const meta = tallSouth || tallCorner ? -packed : packed;
    function cornerUV(p: Point): Point {
      const u = 1 - (at(axes[0], p) - low) / rise * (s.low.rx * fit[0]) / 16;
      const v = 1 - (at(axes[1], p) - low) / rise * (s.low.ry * fit[1]) / (tallCorner ? 32 : 16);
      return rot % 2 === 0 ? [u, v] : [v, u];
    }
    const cornerOrigin = gridCorner ? cornerUV(center).map(Math.floor) : [0, 0];
    function uv(p: Point, f: number): Point {
      if (shape === 0) {
        const tangent = dir === 1 ? p[0] / 16 : dir === 2 ? 1 - p[0] / 16 : dir === 3 ? p[1] / 16 : 1 - p[1] / 16;
        const run = dir <= 2 ? s.low.ry * fit[1] : s.low.rx * fit[0];
        const panel = tallSouth ? 32 : 16;
        return [tangent, strata ? 1 - f * Math.min(1, run / (levelsIn(rise) * panel)) : 1 - f];
      }
      if (stamp) return [at(stamp.u, p) / 32, at(stamp.v, p) / (16 + stamp.chart.depth)];
      if (gridCorner) {
        const [u, v] = cornerUV(p);
        return [u - cornerOrigin[0], v - cornerOrigin[1]];
      }
      const u = 1 - norm(at(axes[0], p)),
        v = 1 - norm(at(axes[1], p));
      return rot % 2 === 0 ? [u, v] : [v, u];
    }
    for (let i = 1; i < poly.length - 1; i++) {
      const a = poly[0],
        b = poly[i],
        c = poly[i + 1];
      if (Math.abs((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) < 0.0001) continue;
      const tri = [a, b, c],
        pos = tri.map((p) => pair([p[0] / 16, p[1] / 16])),
        h = tri.map((p) => norm(at(plane, p)));
      const texture = tri.map((p, j) => pair(uv(p, h[j]))),
        hs = h.map((v) => Math.round(v * (stamp ? 4095 : 255)));
      // Four extra bits per chart vertex preserve the normal of clipped slivers on deep faces.
      const heights = stamp ? (hs[0] >> 4) | ((hs[1] >> 4) << 8) | ((hs[2] >> 4) << 16) : hs[0] | (hs[1] << 8) | (hs[2] << 16);
      const detail = stamp ? (hs[0] & 15) | ((hs[1] & 15) << 4) : 0;
      // Store vertices 0/1's low nibbles below the crest's 1/16-tile unit.
      // Vertex 2 uses the two unused high bits of each packed visibility coordinate.
      const ownerX = fog[0] + (rx & 1023) * 4096 + (stamp ? (hs[2] & 3) * 4194304 : 0);
      const ownerY = fog[1] + (ry & 1023) * 4096 + (stamp ? ((hs[2] >> 2) & 3) * 4194304 : 0);
      inst.push(
        x * 16,
        py,
        cell ? -1 - pos[0] : pos[0],
        pos[1],
        fx + (lx & 1023) * 8192,
        fy + (ly & 1023) * 8192,
        (strata && shape !== 1) || stamp?.body ? -1 - pos[2] : pos[2],
        joined ? -1 - heights : heights,
        top / 16 + detail / 4096,
        ownerX,
        ownerY,
        16777216 + blend * 2 + (ends << 15),
        texture[0],
        texture[1],
        texture[2],
        meta,
      );
    }
  }
  // Split a geological chart at each 16-pixel grid line. A half-storey can start
  // halfway through the screen tile containing it.
  function drawStamp(poly: Point[], source: Source, dir: number, plane: Plane, stamp: Stamp) {
    if (poly.length < 3) return;
    if (!nativeGrid(stamp.chart.material)) {
      polygon(poly, source, dir, plane, 1, [], dir, stamp);
      return;
    }
    const rows = 1 + stamp.chart.depth / 16;
    function cells(axis: Plane, count: number): Point {
      const coords = poly.map(p => at(axis, p) / 16);
      return [Math.max(0, Math.floor(Math.min(...coords) + eps)), Math.min(count, Math.ceil(Math.max(...coords) - eps))];
    }
    const [x0, x1] = cells(stamp.u, 2), [y0, y1] = cells(stamp.v, rows);
    for (let cy = y0; cy < y1; cy++) for (let cx = x0; cx < x1; cx++) {
      const left = affine(stamp.u, 1, -cx * 16), top = affine(stamp.v, 1, -cy * 16);
      let piece = poly;
      for (const edge of [left, affine(left, -1, 16), top, affine(top, -1, 16)])
        if (piece.some(p => at(edge, p) < -eps)) piece = clip(piece, edge);
      polygon(piece, source, dir, plane, 1, [], dir, { ...stamp, cell: [cx, cy + Number(stamp.body) * rows] });
    }
  }
  // Each storey is a fixed screen-space stamp. Only a fitted or narrow bank needs scaling
  // from its physical run to the canonical chart. Standard room and outdoor runs sample 1:1.
  // The cut chart's left side (wing 1) meets a south wall in SE coordinates.
  // Its right side (wing 2) meets an east wall. Wing 0 covers the diagonal polygon.
  function stampParts(parts: Point[][], s: Source, dir: number, plane: Plane, cut: CutChart, wing: number): Point[][] {
    const heightFraction = affine(plane, 1 / s.low.dL, -s.low.Lq / s.low.dL),
      levels = cut.levels;
    // Project any point down its physical slope to the cut's toe.
    const toeX = plus(cut.x, affine(heightFraction, cut.rx)),
      toeY = plus(cut.y, affine(heightFraction, cut.ry));
    const joined = levels > 1;
    const rest: Point[][] = [];
    for (const original of parts) {
      const heights = original.map((pt) => at(heightFraction, pt) * levels);
      const first = joined
        ? Math.max(0, Math.floor(Math.min(...heights) + 0.5))
        : Math.max(0, Math.floor(Math.min(...heights)));
      const last = joined
        ? Math.min(levels, Math.floor(Math.max(...heights) + 0.5))
        : Math.min(levels - 1, Math.floor(Math.max(...heights)));
      for (let storey = first; storey <= last; storey++) {
        const lower = joined ? Math.max(0, storey - 0.5) : storey,
          upper = joined ? Math.min(levels, storey + 0.5) : storey + 1;
        const toeLevel = joined ? Math.min(levels - 1, lower) : lower,
          body = joined && storey > 0 && storey < levels;
        const band = clip(clip(original, affine(heightFraction, levels, -lower)), affine(heightFraction, -levels, upper));
        if (band.length < 3) continue;
        // Shift from the whole cliff's toe to this panel's toe. On native runs
        // the height terms cancel, leaving only a reflection and integer translation.
        const native = nativeGrid(cut.material);
        const u = native ? affine(cut.x, 1, 16 + toeLevel * cut.rx / levels)
          : plus(toeX, affine(heightFraction, -16 * levels, 16 * (1 + toeLevel)));
        const v = native ? affine(cut.y, 1, cut.depth + toeLevel * cut.ry / levels)
          : plus(toeY, affine(heightFraction, -cut.depth * levels, cut.depth * (1 + toeLevel)));
        const limits = wing === 1 ? [reverse(toeX), u] : wing === 2 ? [reverse(toeY), v] : [];
        const [inside, outside] = partition(band, limits);
        rest.push(...outside);
        drawStamp(inside, s, dir, plane, { chart: cut, u, v, body });
      }
    }
    return rest;
  }
  for (const [i, s] of src.entries()) {
    // At a cut, the lower half shares visibility with its adjoining ground.
    fog = lowOwner(field, x, y, s.low);
    for (const [dir, p] of s.planes) {
      if (!dir) continue;
      let poly = clip(square, minus(constant(top), p));
      for (const [d, other] of s.planes) if (d !== dir) poly = clip(poly, minus(p, other));
      if (poly.length < 3) continue;
      let parts = [poly];
      for (const [j, other] of src.entries()) {
        if (i === j) continue;
        parts = parts.flatMap((part) => subtractLower(part, other, p, i < j));
        if (!parts.length) break;
      }
      if (dir >= 5) {
        for (const part of parts) {
          const area = part.reduce((sum, a, i) => {
            const b = part[(i + 1) % part.length];
            return sum + a[0] * b[1] - b[0] * a[1];
          }, 0);
          if (Math.abs(area) < 0.0001) continue;
          contacts.diagonal.add(y * field.w + x);
          for (let k = 0; k < part.length; k++) {
            const a = part[k],
              b = part[(k + 1) % part.length];
            for (const [level, upper] of [
              [s.low.Lq, false],
              [top, true],
            ] as const) {
              if (Math.abs(at(p, a) - level) < eps && Math.abs(at(p, b) - level) < eps)
                contacts.edge(x, y, dir, a, b, level, upper, hasCliffStrata(s.cut!.material));
            }
          }
          stampParts([part], s, dir, p, s.cut!, 0);
        }
        continue;
      }
      // A turn continues across the straight side of the miter. Find the cut with the same
      // physical toe and crown, even if an adjacent cardinal low owns the triangle.
      for (const joint of cuts) {
        const c = joint.cut!;
        if (!c.ends || joint.low.Lq !== s.low.Lq || joint.low.dL !== s.low.dL) continue;
        const south = c.dir === 6 || c.dir === 7,
          east = c.dir === 5 || c.dir === 6;
        const wing = dir === (south ? 1 : 2) ? 1 : dir === (east ? 4 : 3) ? 2 : 0;
        if (!(wing & c.ends)) continue;
        const axis = wing === 1 ? c.y : c.x,
          run = wing === 1 ? c.ry : c.rx;
        if (run < 0.25 || !equal(p, affine(axis, -s.low.dL / run, s.low.Lq + (16 * s.low.dL) / run))) continue;
        parts = stampParts(parts, s, dir, p, c, wing);
      }
      // The remainder of a cut arm continues as a straight wall beyond the fixed
      // stamp. A perpendicular low beyond the turn cannot start a second square corner.
      if (parts.length && onCutArm(field, x, y, s.low, dir)) {
        for (const part of parts) polygon(part, s, dir, p, 0, [], dir);
        continue;
      }
      const h = s.planes.find(([d]) => d === 3 || d === 4),
        v = s.planes.find(([d]) => d === 1 || d === 2);
      if (h && v && s.low.cx === undefined) {
        for (const part of parts) polygon(part, s, dir, p, 2, [h[1], v[1]], corner(h[0] === 4, v[0] === 1));
        continue;
      }
      for (const other of src) {
        if (other.low.cx !== undefined || other.low.Lq !== s.low.Lq || other.planes.length !== 2) continue;
        const [d, q] = other.planes[1];
        if (d >= 3 === dir >= 3) continue;
        const [hd, hp, vd, vp] = dir >= 3 ? ([dir, p, d, q] as const) : ([d, q, dir, p] as const);
        const edge = minus(constant(top), q),
          remain: Point[][] = [];
        for (const part of parts) {
          polygon(clip(part, edge), s, dir, p, 3, [hp, vp], corner(hd === 4, vd === 1));
          const rest = clip(part, reverse(edge));
          if (rest.length >= 3) remain.push(rest);
        }
        parts = remain;
        if (!parts.length) break;
      }
      for (const part of parts) polygon(part, s, dir, p, 0, [], dir);
    }
  }
}
