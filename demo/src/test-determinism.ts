import { generateWorld } from './gen/index';
import { useSmallDefaults } from './core/settings';
import { screenLevels } from './gen/preRegion';

// Shared with the Rust generator test. Ocean padding surrounds the six mainland rows.
const terrain = screenLevels(2026, 12, 8, { x0: 1, y0: 1, x1: 10, y1: 6 });
const expected = [
  '111111111111',
  '144321123431',
  '133321122221',
  '155321122331',
  '133221122441',
  '122221112231',
  '132221122231',
  '111111111111',
].join('');
if (terrain.join('') !== expected) throw new Error('Regional elevations diverged from the shared terrain fixture');

useSmallDefaults();
const strip = (w: unknown) => JSON.stringify(w, (k, v) => (k === 'stats' ? undefined : ArrayBuffer.isView(v) ? Array.from(v as unknown as number[]) : v));
let diff = 0;
for (let i = 0; i < 25; i++) if (strip(generateWorld('det' + i)) !== strip(generateWorld('det' + i))) diff++;
console.log('DETERMINISM', diff === 0 ? 'ok: 25 seeds generated twice, byte-identical' : `FAILED on ${diff} seeds`);
process.exit(diff ? 1 : 0);
