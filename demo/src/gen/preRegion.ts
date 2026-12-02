// The blueprint samples this terrain by screen. The finished map samples it by tile.
import { childSeed, Rng, valueNoise } from '../core/rng';
import { patternsFor } from '../core/shape';
import { SW, SH, type Rect } from './spatial';

interface Terrace {
  level: number;
  corners: number[];
  rx: number;
  ry: number;
  inset: number[];
  shelf: boolean;
}
interface Patch { x: number; y: number; terrace: Terrace }

const width = 216;
const faces = patternsFor('overworld').main;
const run = (face: number, rise: number) => Math.ceil(faces[face] * Math.max(1, rise) / 16 - 1e-6);
function terrace(base: number, level: number, bevel: number): Terrace {
  return {
    level, corners: Array(4).fill(bevel), inset: [0, 0, 0, 0], shelf: false,
    rx: run(3, level - base) + bevel + 2,
    ry: Math.max(run(0, level - base), run(2, level - base)) + bevel + 2,
  };
}

function addUpland(patches: Patch[], x: number, y: number, outer: Terrace, shelf: boolean, rng: Rng) {
  patches.push({ x, y, terrace: outer });
  if (!shelf || outer.level < 4) return;
  const summit = terrace(3, outer.level, 2);
  outer.rx = Math.max(outer.rx, summit.rx + run(3, 1) + 3);
  outer.ry = Math.max(outer.ry, summit.ry + run(0, 1) + 3) + rng.range(1, 5);
  const flank = rng.range(0, 3);
  outer.inset = [3, 3, 2, 0].map((face, i) => {
    const margin = i < 2 ? outer.rx - summit.rx : outer.ry - summit.ry;
    return i === flank && rng.chance(0.7) ? margin : rng.range(0, Math.max(0, margin - run(face, 1) - 3));
  });
  outer.level = 3;
  outer.shelf = true;
  patches.push({ x, y, terrace: summit });
}

function uplands(seed: number) {
  const shelves = new Rng(childSeed(seed, 'upland-shelves')), shape = new Rng(childSeed(seed, 'terraces'));
  const noise = childSeed(seed, 'uplands');
  const patches: Patch[] = [];
  let height = 0;
  for (let band = 0; band < 4; band++) {
    const bandPatches: Patch[] = [];
    for (const [boundary, outerStation, innerStation] of [[0, 4, 43], [width - 1, 211, 173]]) {
      const outer = outerStation + shape.range(-4, 4), inner = innerStation + shape.range(-4, 4);
      const y = shape.range(0, 6), stationY = band * 46 + 19 + y;
      const levelAt = (x: number) => {
        const north = 1 - stationY / 183;
        const edge = Math.max(Math.abs(2 * x / (width - 1) - 1), Math.abs(2 * (stationY / 183) - 1));
        const relief = valueNoise(noise, x * 0.034, stationY * 0.029);
        return 2 + Math.max(0, Math.round(3.8 * (relief + 0.38 * north + 0.30 * edge - 0.30)));
      };
      const edgeLevel = levelAt(outer), inlandLevel = levelAt(inner);
      if (edgeLevel >= inlandLevel && inlandLevel > 2 && shape.chance(0.85)) {
        const headland = terrace(2, inlandLevel, shape.range(3, 5));
        headland.rx += Math.abs(boundary - inner);
        bandPatches.push({ x: boundary, y, terrace: headland });
        if (edgeLevel > inlandLevel) {
          const summit = terrace(inlandLevel, edgeLevel, 3);
          headland.ry += summit.ry;
          headland.shelf = true;
          const inset = shelves.range(0, Math.max(0, headland.ry - summit.ry - run(0, inlandLevel - 2) - 1));
          headland.inset[shelves.range(2, 3)] = inset;
          bandPatches.push({ x: outer, y, terrace: summit });
        }
      } else {
        for (const [x, level] of [[outer, edgeLevel], [inner, inlandLevel]]) {
          if (level <= 2) continue;
          const t = terrace(2, level, shape.range(2, 5));
          t.rx += shape.range(0, 4);
          addUpland(bandPatches, x, y, t, shelves.chance(0.75), shelves);
        }
      }
    }
    const margin = Math.max(0, ...bandPatches.map(p => p.terrace.ry)) + 2;
    for (const patch of bandPatches) {
      const t = patch.terrace;
      if (t.shelf) {
        const xRoom = t.rx - Math.max(t.inset[0], t.inset[1]) - run(3, t.level - 2) - 2;
        const yRoom = t.ry - Math.max(t.inset[2], t.inset[3]) - run(0, t.level - 2) - 2;
        t.corners = t.corners.map(() => shelves.range(1, Math.max(1, Math.min(xRoom, yRoom))));
      }
      patches.push({ ...patch, y: height + margin + patch.y });
    }
    height += 2 * margin + 7;
  }
  return { patches, height };
}

function bareTerrain(seed: number) {
  const { patches, height } = uplands(seed);
  const grid = new Int8Array(width * height).fill(1);
  const water = new Rng(childSeed(seed, 'channel')), shelves = new Rng(childSeed(seed, 'bank-shelves'));
  const interrupted = [shelves.chance(0.48), shelves.chance(0.48)];
  const setback = (side: number) => interrupted[side] && shelves.chance(0.32) ? 1 : shelves.range(8, 24);
  const banks = [101, 111, 101 - setback(0), 111 + setback(1)];
  let targets = banks.slice(), remaining = 0;
  for (let y = 0; y < height; y++) {
    if (!remaining) {
      const center = water.range(98, 118), half = water.range(3, y + 32 >= height ? 16 : 11);
      const left = center - half, right = center + half;
      targets = [left, right, Math.max(62, left - setback(0)), Math.min(153, right + setback(1))];
      remaining = Math.max(...banks.map((b, i) => Math.abs(b - targets[i]))) + run(0, 2) + run(2, 2) + 2 + water.range(2, 10);
    }
    remaining--;
    for (let i = 0; i < banks.length; i++) banks[i] += Math.sign(targets[i] - banks[i]);
    const [left, right, cliffLeft, cliffRight] = banks, row = y * width;
    grid.fill(2, row, row + cliffLeft + 1);
    grid.fill(2, row + cliffRight, row + width);
    grid.fill(0, row + left, row + right + 1);
  }
  return { grid, height, patches };
}

function projected(seed: number, w: number, h: number): Int8Array {
  const { grid: source, height, patches } = bareTerrain(seed);
  const vw = Math.max(w, width),
    vh = Math.max(h, height);
  const rng = new Rng(childSeed(seed, 'terrain-window'));
  const ox = rng.range(0, vw - w),
    oy = rng.range(0, vh - h);
  const grid = new Int8Array(w * h),
    banks = [0, 0, 0, 0];
  for (let y = 0; y < h; y++) {
    const sy = Math.floor(((y + oy) * height) / vh);
    const row = source.subarray(sy * width, (sy + 1) * width);
    const target = [
      row.findIndex((z) => z !== 2),
      row.indexOf(0),
      row.lastIndexOf(0) + 1,
      Math.max(row.lastIndexOf(0), row.lastIndexOf(1)) + 1,
    ].map((x) => Math.ceil((x * vw) / width) - ox);
    for (let i = 0; i < 4; i++) banks[i] = y === 0 ? target[i] : banks[i] + Math.sign(target[i] - banks[i]);
    const [a, b, c, d] = banks.map((x) => Math.max(0, Math.min(w, x)));
    grid.fill(2, y * w, y * w + a);
    grid.fill(1, y * w + a, y * w + b);
    grid.fill(1, y * w + c, y * w + d);
    grid.fill(2, y * w + d, (y + 1) * w);
  }
  const sx = (v: number) => Math.sign(v) * Math.round((Math.abs(v) * vw) / width) - ox;
  const sy = (v: number) => Math.sign(v) * Math.round((Math.abs(v) * vh) / height) - oy;
  const scale = Math.min(vw / width, vh / height);
  for (const { x, y, terrace: t } of patches) {
    const left = sx(x - t.rx + t.inset[0]),
      right = sx(x + t.rx - t.inset[1] + 1) - 1;
    const top = sy(y - t.ry + t.inset[2]),
      bottom = sy(y + t.ry - t.inset[3] + 1) - 1;
    const [nw, ne, se, sw] = t.corners.map((c) => Math.round(c * scale));
    for (let row = Math.max(0, top); row <= Math.min(h - 1, bottom); row++) {
      const a = Math.max(0, left + Math.max(0, nw - (row - top), sw - (bottom - row)));
      const b = Math.min(w - 1, right - Math.max(0, ne - (row - top), se - (bottom - row)));
      if (a <= b) grid.fill(t.level, row * w + a, row * w + b + 1);
    }
  }
  return grid;
}

export function tileLevels(
  seed: number,
  w: number,
  h: number,
  left: number,
  top: number,
  landW: number,
  landH: number,
  under: boolean,
): Int8Array {
  const grid = projected(seed, landW, landH),
    shift = Number(under);
  return Int8Array.from({ length: w * h }, (_, i) => {
    const x = Math.min(landW - 1, Math.max(0, (i % w) + shift - left));
    const y = Math.min(landH - 1, Math.max(0, Math.floor(i / w) + shift - top));
    return grid[y * landW + x] + Number(!under);
  });
}

export function screenLevels(seed: number, gw: number, gh: number, rect: Rect, under = false): Int8Array {
  const width = (rect.x1 + 1 - rect.x0) * SW, height = (rect.y1 + 1 - rect.y0) * SH;
  const stride = gw * SW;
  const grid = tileLevels(seed, stride, gh * SH, rect.x0 * SW, rect.y0 * SH, width, height, under);
  return Int8Array.from({ length: gw * gh }, (_, sc) => {
    const start = Math.floor(sc / gw) * SH * stride + (sc % gw) * SW;
    let sum = 0;
    for (let dy = 0; dy < SH; dy++) for (let dx = 0; dx < SW; dx++) sum += grid[start + dy * stride + dx];
    return Math.round(sum / (SW * SH));
  });
}
