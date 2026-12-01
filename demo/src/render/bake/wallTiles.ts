import { T, tile, type FaceKind } from '../../content';
import { hashN, rgb } from './sdf';
import { pnoise } from './ground';
import { MAT, Sprite } from './sheet';

const mod = (v: number, period: number) => ((v % period) + period) % period;
const saturate = (v: number) => Math.max(0, Math.min(1, v));
const distanceToJoint = (v: number, period: number) => Math.abs(mod(v + period / 2, period) - period / 2);

/** Relief in wall coordinates. All features repeat across a panel's sides and through its connector. */
function faceRelief(face: FaceKind | 'stairs', along: number, down: number, height: number, seed: number): number {
  const x = mod(along, 16), y = mod(down, height);
  const broad = pnoise(x, y * 16 / height, 4, seed);
  const grain = pnoise(x, y, 1, seed + 7);
  const course = Math.floor(y / 4);
  let relief: number;
  switch (face) {
    case 'brick': {
      const offsetX = x + (course % 2) * 4;
      const mortar = Math.min(distanceToJoint(offsetX, 8), distanceToJoint(y, 4));
      const block = hashN(Math.floor(offsetX / 8) % 2, course, seed);
      relief = 0.13 + saturate((mortar - 0.1) / 0.85) * (0.32 + 0.21 * block) + 0.13 * broad;
      break;
    }
    case 'stairs':
      relief = 0.18 + 0.62 * saturate((3.5 - mod(y, 4)) / 1.8) + 0.07 * broad;
      break;
    case 'wood': {
      const annualRing = Math.sin(Math.PI * (x + 0.8 * broad));
      relief = 0.27 + 0.32 * saturate(distanceToJoint(x, 8)) + 0.10 * annualRing;
      break;
    }
    case 'cloud':
      relief = 0.22 + 0.62 * broad + 0.08 * Math.cos(Math.PI * (x / 4 + y / 8));
      break;
    case 'water': case 'sea': case 'lava': case 'ice': {
      const frequency = face === 'ice' ? 0.5 : 1;
      const streak = 0.5 + 0.5 * Math.cos(Math.PI * frequency * x + 5.2 * broad);
      relief = 0.15 + 0.42 * broad + 0.37 * streak * streak;
      break;
    }
    default: {
      // Strata change thickness and wander laterally. Narrow vertical fissures cross the beds.
      const tilt = face === 'rock' || face === 'cave' ? 0.25 : 0;
      const bed = mod(y + x * tilt + 2.8 * broad, 4);
      const ledge = saturate(bed / 0.65) * saturate((4 - bed) / 1.75);
      const fissure = saturate(1 - distanceToJoint(x + 2.5 * broad + course * 2, 8) / 0.55);
      relief = 0.14 + 0.35 * ledge + 0.35 * broad - 0.20 * fissure * ledge;
    }
  }
  return relief + 0.12 * (grain - 0.5);
}

export function wallTile(ground: number, variant: number, scale: number): Sprite {
  const g = tile(ground).faceGround ?? ground, face = tile(g).face;
  const ramp = (tile(face === 'earth' ? T.DIRT : g).ramp ?? tile(T.STONE).ramp!).map(rgb);
  const material = face === 'water' ? MAT.FALL : face === 'sea' ? MAT.SEA :
    face === 'lava' ? MAT.LAVA : face === 'cloud' ? MAT.CLOUD : MAT.DIFFUSE;
  const shape = variant % 6, panel = shape >= 4 ? 32 : 16;
  const w = 16 * scale, panelH = panel * scale, h = panelH * (variant >= 6 ? 2 : 1);
  const relief = new Float64Array(w * h);
  const diagonal = shape === 1 || shape === 5;
  for (let ty = 0; ty < h; ty++) for (let tx = 0; tx < w; tx++) {
    const x = (tx + 0.5) / scale, y = ((ty % panelH) + 0.5) / scale;
    let along = x, down = y;
    if (diagonal) { along = 8 + x - y; down = mod(x + y - 0.5 / scale, panel); }
    else if ((shape === 2 && y > x) || (shape === 3 && x > y)) { along = 16 - y; down = x; }
    const body = ty >= panelH;
    // The connector begins on the centre stratum and returns to it without a lip or a toe.
    const z = body ? down + panel / 2 : down;
    const edge = body ? 0 : 0.22 * saturate(1 - down / 1.3) - 0.30 * saturate(1 - (panel - down) / 1.8);
    relief[ty * w + tx] = saturate(faceRelief(face, along, z, panel, g * 73 + 5) + edge);
  }
  const sprite = new Sprite(w, h, 0, 0);
  sprite.scale = scale;
  for (let ty = 0; ty < h; ty++) {
    const start = ty >= panelH ? panelH : 0, y = ty - start;
    const corner = shape === 2 || shape === 3;
    const sample = (x: number, v: number) => {
      if (diagonal && (x < 0 || x >= w)) v += w;
      const column = corner ? Math.max(0, Math.min(w - 1, x)) : mod(x, w);
      const row = diagonal || (start > 0 && !corner) ? mod(v, panelH) : Math.max(0, Math.min(panelH - 1, v));
      return relief[(start + row) * w + column];
    };
    for (let tx = 0; tx < w; tx++) {
      const i = ty * w + tx, z = relief[i];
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
