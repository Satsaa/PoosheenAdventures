// Fixed atlas wall art on polygonal faces. These are the TS counterparts of render/wall_tiles.rs.
import { wallMaterial } from '../wallMaterial';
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
export function drawWallTiles(inst: InstBuf, atlas: Frame[][], ground: Uint8Array, field: Field, x: number, y: number, py: number, fit: Point, contacts: WallContacts) {

  const top = field.lift(y * field.w + x);
  const src = lowsOf(field, x, y)
    .map((low) => source(low, fit, top))
    .filter((v): v is Source => !!v);
  src.sort(
    (a, b) =>
      Number(a.low.cx === undefined) - Number(b.low.cx === undefined) ||
      Math.abs(a.low.ox) + Math.abs(a.low.oy) - Math.abs(b.low.ox) - Math.abs(b.low.oy),
  );
  let fog: Point;
  function polygon(poly: Point[], s: Source, dir: number, plane: Plane, shape: number, axes: Plane[], orient: number) {
    if (poly.length < 3) return;
    const owner = wallMaterial(field,ground,x,y,s.low,orient);
    const frames = owner === undefined ? undefined : atlas[owner];
    if (!frames || frames.length < 4) return;
    const low = s.low.Lq,
      rise = s.low.dL,
      rot = quarter(orient),
      south = (shape === 0 && dir === 1) || (shape === 1 && (dir === 6 || dir === 7)),
      tallSouth = south && s.low.ry * fit[1] > 16 * levelsIn(rise) && frames.length > 4 + shape,
      variant = tallSouth ? 4 + shape : shape,
      joined = levelsIn(rise) > 1 && frames.length > 6 + variant,
      frameIndex = variant + (joined ? 6 : 0),
      frame = frames[frameIndex];
    const neighbor = (offset: number) => {

      const material = wallMaterial(field,ground,x,y,s.low,dir,offset);
      return material === undefined || material === owner ? undefined : atlas[material]?.[frameIndex];
    };
    const left = neighbor(-1), right = neighbor(1);
    const lx = left?.x ?? 0, ly = left?.y ?? 0, rx = right?.x ?? 0, ry = right?.y ?? 0;
    // Keep each packed value exactly representable in a Float32 instance.
    const blend = (lx >>> 10) | ((ly >>> 10) << 3) | ((rx >>> 10) << 6) | ((ry >>> 10) << 9) |
      (left ? 4096 : 0) | (right ? 8192 : 0);
    const norm = (a: number) => clamp((a - low) / rise);
    // The sign selects the 32-row atlas frame without sacrificing any packed integer bits.
    const packed = Math.round(rise) | (dir << 16) | (rot << 20) | (shape << 22);
    const meta = tallSouth ? -packed : packed;
    function uv(p: Point, f: number): Point {
      if (shape === 0) return [dir === 1 ? p[0] / 16 : dir === 2 ? 1 - p[0] / 16 : dir === 3 ? p[1] / 16 : 1 - p[1] / 16, 1 - f];
      if (shape === 1) {
        const shift = (orient === 5 || orient === 6 ? 1 : -1) * s.low.rx * fit[0] * f;
        let t = clamp((p[0] - s.low.ox + shift) / 16);
        if (orient !== 6 && orient !== 7) t = 1 - t;
        return [t, f];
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
        hs = h.map((v) => Math.round(v * 255)),
        heights = hs[0] | (hs[1] << 8) | (hs[2] << 16);
      inst.push(
        x * 16,
        py,
        pos[0],
        pos[1],
        frame.x + (lx & 1023) * 8192,
        frame.y + (ly & 1023) * 8192,
        pos[2],
        joined ? -1 - heights : heights,
        top / 16,
        fog[0] + (rx & 1023) * 4096,
        fog[1] + (ry & 1023) * 4096,
        16777216 + blend * 2,
        texture[0],
        texture[1],
        texture[2],
        meta,
      );
    }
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
          const area = part.reduce((sum,a,i) => {
            const b = part[(i+1)%part.length];
            return sum+a[0]*b[1]-b[0]*a[1];
          },0);
          if (Math.abs(area) < 0.0001) continue;
          contacts.diagonal.add(y*field.w+x);
          for (let k=0; k<part.length; k++) {
            const a = part[k], b = part[(k+1)%part.length];
            for (const [level,upper] of [[s.low.Lq,false],[top,true]] as const) {
              if (Math.abs(at(p,a)-level) < eps && Math.abs(at(p,b)-level) < eps)
                contacts.edge(x,y,dir,a,b,level,upper);
            }
          }
          polygon(part, s, dir, p, 1, [], dir);
        }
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
