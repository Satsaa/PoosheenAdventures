import { T, tile, type FaceKind } from '../../content';
import { hashN, rgb } from './sdf';
import { cutStrata, straightStrata } from './cliffStrata';
import { pnoise } from './ground';
import { MAT, Sprite, type Frame } from './sheet';

const mod = (v: number, period: number) => ((v % period) + period) % period;
const saturate = (v: number) => Math.max(0, Math.min(1, v));
const distanceToJoint = (v: number, period: number) => Math.abs(mod(v + period / 2, period) - period / 2);

/** Relief in wall coordinates. All features repeat across a panel's sides and through its connector. */
function faceRelief(face: FaceKind, along: number, down: number, height: number, seed: number, cut: boolean): number {
  const x = mod(along, 16), y = mod(down, height);
  const broad = pnoise(x, y * 16 / height, 4, seed);
  const grain = pnoise(x, y, 1, seed + 7);
  const course = Math.floor(y / 4);
  // A diagonal spans about 23 design pixels. Fit three masonry blocks across two
  // courses instead of stretching the straight wall's two-block bond.
  const length = cut ? 24 : 16, run = x * length / 16;
  let relief: number;
  switch (face) {
    case 'brick': {
      const offsetX = run + (course % 2) * 4;
      const mortar = Math.min(distanceToJoint(offsetX, 8), distanceToJoint(y, 4));
      const block = hashN(Math.floor(offsetX / 8) % (length / 8), course, seed);
      relief = 0.13 + saturate((mortar - 0.1) / 0.85) * (0.32 + 0.21 * block) + 0.13 * broad;
      break;
    }
    case 'stairs':
      relief = 0.18 + 0.62 * saturate((3.5 - mod(y, 4)) / 1.8) + 0.07 * broad;
      break;
    case 'wood': {
      const annualRing = Math.sin(Math.PI * (run + 0.8 * broad));
      relief = 0.27 + 0.32 * saturate(distanceToJoint(run, 8)) + 0.10 * annualRing;
      break;
    }
    case 'cloud':
      relief = 0.22 + 0.62 * broad + 0.08 * Math.cos(Math.PI * (run / 4 + y / 8));
      break;
    case 'water': case 'sea': case 'lava': case 'ice': {
      const frequency = face === 'ice' ? 0.5 : 1;
      const streak = 0.5 + 0.5 * Math.cos(Math.PI * frequency * run + 5.2 * broad);
      relief = 0.15 + 0.42 * broad + 0.37 * streak * streak;
      break;
    }
    default:
      throw new Error('Natural cliff relief comes from the geological tiles');
  }
  return relief + 0.12 * (grain - 0.5);
}

const TALL_CORNERS = [24, 25, 26, 27];
export const WALL_FRAME_COUNT = 24 + TALL_CORNERS.length;
export const WALL_PACKED_VARIANTS = [6, 7, 8, 9, 10, 11, 14, 15, 18, 19, 22, 23, ...TALL_CORNERS];
function wallVariant(v: number): [number, number, boolean] {
  if (v < 12) return [v % 6, 0, v >= 6];
  const join = v - 12;
  return [join % 2 === 0 ? 1 : 5, 1 + Math.floor(join / 4), (join & 2) !== 0];
}

/** A single-storey cap is the first panel of the corresponding multi-storey tile. */
export function wallFrames(packed: Frame[]): Frame[] {
  const caps = Array.from({ length: TALL_CORNERS[0] }, (_, v) => {
    const index = v < 12 ? v % 6 : 6 + Math.floor((v - 12) / 4) * 2 + v % 2;
    const frame = packed[index];
    return wallVariant(v)[2] ? frame : { ...frame, h: frame.h / 2 };
  });
  return caps.concat(packed.slice(12));
}

function strataFace(face: FaceKind) {
  return face === 'earth' || face === 'rock' || face === 'sandstone' || face === 'cave';
}

export function hasCliffStrata(ground: number) {
  return strataFace(tile(tile(ground).faceGround ?? ground).face);
}

function materialHeight(face: FaceKind, along: number, depth: number, panel: number, seed: number, body: boolean, cut = false) {
  if (strataFace(face)) return straightStrata(along, depth, panel, body);
  const edge = body ? 0 : 0.22 * saturate(1 - depth / 1.3) - 0.30 * saturate(1 - (panel - depth) / 1.8);
  return saturate(faceRelief(face, along, depth + (body ? panel / 2 : 0), panel, seed, cut) + edge);
}

/** Map-space SE cut, with toe from (0,16) to (16,0) and crown displaced (-16,-d).
 * Bit 0 turns into the south wall, bit 1 into the east wall. Neighboring runs translate by (16,-16). */
function cutSurface(x: number, y: number, d: number, ends: number, seed: number, face: FaceKind, body: boolean, margin: number): [number, boolean] {
  const f = (16 - x - y) / (16 + d), t = x / 16 + f;
  const left = (ends & 1) !== 0, right = (ends & 2) !== 0;
  // Body panels start half a storey up the slope. Keep their cardinal arms
  // registered to the straight wall's map-space grain as the chart origin moves.
  const southAlong = x - (body ? 8 : 0), eastAlong = -y + (body ? d / 2 : 0);
  let height: number, level = f;
  if (left && t <= 0) {
    level = (16 - y) / d;
    height = materialHeight(face, southAlong, (1 - level) * d, d, seed, body);
  } else if (right && t >= 1) {
    level = (16 - x) / 16;
    height = materialHeight(face, eastAlong, (1 - level) * 16, 16, seed, body);
  } else if (strataFace(face)) {
    height = cutStrata(x, y, d, ends, body);
  } else {
    const depth = (1 - f) * d;
    const run = materialHeight(face, t * 16, depth, d, seed, body, true);
    let arm = run, distance = 1;
    if (left && t < 0.5) { arm = materialHeight(face, southAlong, depth, d, seed, body); distance = 2 * t; }
    else if (right && t > 0.5) { arm = materialHeight(face, eastAlong, (1 - f) * 16, 16, seed, body); distance = 2 * (1 - t); }
    // Both material fields continue into the miter, preserving their strata at each end.
    const blend = saturate(distance);
    height = arm + (run - arm) * (blend * blend * (3 - 2 * blend));
  }
  const inside = level >= -margin / 16 && level <= 1 + margin / 16 &&
    (left || t >= -margin / 16) && (right || t <= 1 + margin / 16);
  return [height, inside];
}

export function wallTile(ground: number, variant: number, scale: number): Sprite {
  const g = tile(ground).faceGround ?? ground, face = tile(g).face;
  const ramp = (tile(face === 'earth' ? T.DIRT : g).ramp ?? tile(T.STONE).ramp!).map(rgb);
  const material = face === 'water' ? MAT.FALL : face === 'sea' ? MAT.SEA :
    face === 'lava' ? MAT.LAVA : face === 'cloud' ? MAT.CLOUD : MAT.DIFFUSE;
  const tallCorner = TALL_CORNERS.includes(variant);
  const [shape, ends, joined] = tallCorner ? [2 + variant % 2, 0, false] as const : wallVariant(variant);
  const panel = shape >= 4 || (tallCorner && variant < 26) ? 32 : 16;
  const diagonal = shape === 1 || shape === 5;
  const width = diagonal || (tallCorner && variant >= 26) ? 32 : 16;
  const w = width * scale, panelH = (diagonal ? panel + 16 : panel) * scale;
  const h = panelH * (joined ? 2 : 1), seed = g * 73 + 5;
  const relief = new Float64Array(w * h), coverage = new Uint8Array(w * h);
  for (let ty = 0; ty < h; ty++) for (let tx = 0; tx < w; tx++) {
    const x = (tx + 0.5) / scale, y = ((ty % panelH) + 0.5) / scale, body = ty >= panelH;
    const i = ty * w + tx;
    if (diagonal) {
      const [z, inside] = cutSurface(x - 16, y - panel, panel, ends, seed, face, body, 0.75 / scale);
      relief[i] = z; coverage[i] = Number(inside);
    } else {
      const across = x * panel / width;
      const side = (shape === 2 && y > across) || (shape === 3 && across > y);
      relief[i] = materialHeight(face, side ? 16 - y : x, side ? x : y, side ? width : panel, seed, body);
      coverage[i] = 1;
    }
  }
  const sprite = new Sprite(w, h, 0, 0);
  sprite.scale = scale;
  for (let ty = 0; ty < h; ty++) {
    const start = ty >= panelH ? panelH : 0, y = ty - start;
    const corner = shape === 2 || shape === 3;
    const sample = (x: number, v: number) => {
      if (diagonal && (x < 0 || x >= w || v < 0 || v >= panelH)) {
        return cutSurface((x+0.5)/scale-16, (v+0.5)/scale-panel, panel, ends, seed, face, start > 0, 0)[0];
      }
      const column = diagonal || corner ? Math.max(0, Math.min(w - 1, x)) : mod(x, w);
      const row = diagonal || (start > 0 && !corner) ? mod(v, panelH) : Math.max(0, Math.min(panelH - 1, v));
      return relief[(start + row) * w + column];
    };
    for (let tx = 0; tx < w; tx++) {
      const i = ty * w + tx, z = relief[i];
      if (!coverage[i]) continue;
      const nx = (sample(tx - 1, y) - sample(tx + 1, y)) * scale;
      const ny = (sample(tx, y - 1) - sample(tx, y + 1)) * scale;
      const value = saturate((z - 0.12) * 1.4) * (ramp.length - 1), lo = Math.floor(value);
      const a = ramp[lo], b = ramp[Math.min(lo + 1, ramp.length - 1)];
      const color = a.map((v, k) => v + (b[k] - v) * (value - lo));
      sprite.set(tx, ty, color, nx, ny, 1, z * 0.08, face === 'lava' && z > 0.53 ? color : null, material);
      const span = 2 * scale;
      const localMean = (sample(tx - span, y) + sample(tx + span, y) + sample(tx, y - span) + sample(tx, y + span)) * 0.25;
      sprite.top[2 * i + 1] = Math.round(saturate(0.5 + (z - localMean) * 2) * 255);
    }
  }
  return sprite;
}
