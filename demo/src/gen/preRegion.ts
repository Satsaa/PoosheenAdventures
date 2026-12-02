// Screen-resolution view of the same bare terrace and channel plan as gen::pre_region.
// The blueprint only needs heights. Classification of individual walkable tiles comes later.
import { childSeed, Rng, valueNoise } from '../core/rng';
import { patternsFor } from '../core/shape';
import type { Rect } from './spatial';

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

export function screenLevels(seed: number, gw: number, gh: number, rect: Rect): Int8Array {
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
  for (const { x, y, terrace: t } of patches) {
    const left = x - t.rx + t.inset[0], right = x + t.rx - t.inset[1];
    const top = y - t.ry + t.inset[2], bottom = y + t.ry - t.inset[3];
    for (let row = Math.max(0, top); row <= Math.min(height - 1, bottom); row++) {
      const dy = row - top, by = bottom - row;
      const x0 = Math.max(0, left, left + t.corners[0] - dy, left + t.corners[3] - by);
      const x1 = Math.min(width - 1, right, right - t.corners[1] + dy, right - t.corners[2] + by);
      if (x0 <= x1) grid.fill(t.level, row * width + x0, row * width + x1 + 1);
    }
  }
  const levels = new Int8Array(gw * gh).fill(1);
  const cols = rect.x1 - rect.x0 + 1, rows = rect.y1 - rect.y0 + 1;
  for (let y = 0; y < rows; y++) {
    const y0 = Math.floor(y * height / rows), y1 = Math.max(y0 + 1, Math.floor((y + 1) * height / rows));
    for (let x = 0; x < cols; x++) {
      const x0 = Math.floor(x * width / cols), x1 = Math.max(x0 + 1, Math.floor((x + 1) * width / cols));
      let sum = 0;
      for (let j = y0; j < y1; j++) for (let i = x0; i < x1; i++) sum += grid[j * width + i];
      levels[(rect.y0 + y) * gw + rect.x0 + x] = Math.max(1, Math.round(sum / ((y1 - y0) * (x1 - x0))));
    }
  }
  return levels;
}
