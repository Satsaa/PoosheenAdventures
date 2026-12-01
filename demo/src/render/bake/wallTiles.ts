import { tile, type FaceKind } from '../../content';
import floatingArt from '../../../assets/terrain/floating-rock.bmp';
import faceArt from '../../../assets/terrain/wall-faces.bmp';
import { MAT, Sprite } from './sheet';

// The source sheets are 24-bit, uncompressed Windows bitmaps (BGR, padded scanlines).
const layouts = new WeakMap<Uint8Array, { origin: number; step: number }>();

export function bitmapPixel(bitmap: Uint8Array, x: number, y: number): [number, number, number] {
  let layout = layouts.get(bitmap);
  if (!layout) {
    const view = new DataView(bitmap.buffer, bitmap.byteOffset, bitmap.byteLength);
    const width = view.getInt32(18, true), height = view.getInt32(22, true);
    const stride = (width * 3 + 3) & ~3;
    const offset = view.getUint32(10, true);
    layout = height > 0 ? { origin: offset + (height - 1) * stride, step: -stride } : { origin: offset, step: stride };
    layouts.set(bitmap, layout);
  }
  const i = layout.origin + y * layout.step + x * 3;
  return [bitmap[i + 2], bitmap[i + 1], bitmap[i]];
}

const ART_ROWS: Record<FaceKind, number> = {
  earth: 0, sandstone: 1, rock: 2, ice: 3, brick: 4, cave: 5, cloud: 6, wood: 7,
  water: 9, sea: 10, lava: 11,
};

export function wallTile(ground: number, shape: number, scale: number): Sprite {
  const face = tile(tile(ground).faceGround ?? ground).face;
  const row = ART_ROWS[face];
  const pixels = Array.from({ length: 256 }, (_, i) =>
    bitmapPixel(faceArt, shape * 16 + i % 16, row * 16 + Math.floor(i / 16)));
  const light = pixels.map(([r,g,b]) => (r + 2*g + b) / 1020);
  const material = face === 'water' ? MAT.FALL : face === 'sea' ? MAT.SEA :
    face === 'lava' ? MAT.LAVA : face === 'cloud' ? MAT.CLOUD : MAT.DIFFUSE;
  const sprite = new Sprite(16 * scale, 16 * scale, 0, 0);
  sprite.scale = scale;
  for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) {
    const i = 16 * y + x, color = pixels[i];
    const nx = light[y*16 + Math.max(0,x-1)] - light[y*16 + Math.min(15,x+1)];
    const ny = light[Math.max(0,y-1)*16 + x] - light[Math.min(15,y+1)*16 + x];
    const emit = face === 'lava' && color[0] >= 180 ? color : null;
    for (let dy = 0; dy < scale; dy++) for (let dx = 0; dx < scale; dx++) {
      sprite.set(x*scale+dx, y*scale+dy, color, nx, ny, 1, light[i] * 0.06, emit, material);
    }
  }
  return sprite;
}

// The second row paints relief. Exposed rock tapers down into the cavern beneath its top.
export function floatingRock(mask: number, scale: number): Sprite {
  const sprite = new Sprite(16 * scale, 16 * scale, 0, 0);
  sprite.scale = scale;
  for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) {
    const color = bitmapPixel(floatingArt, mask * 16 + x, y);
    if (color[0] === 255 && color[1] === 0 && color[2] === 255) continue;
    const level = bitmapPixel(floatingArt, mask * 16 + x, y + 16)[0] / 255;
    for (let dy = 0; dy < scale; dy++) for (let dx = 0; dx < scale; dx++) {
      sprite.set(x*scale+dx, y*scale+dy, color, 0, level < 1 ? 0.8 : 0, 1, (level - 1) * 0.75, null, MAT.DIFFUSE);
    }
  }
  return sprite;
}
