// Where two dumps differ. Dump both sides with --keep first:
//   node parity/run.mjs <tier> --case <id> --keep [--deep]
//   node parity/compare.mjs <tier> <case> <stage> [max=20]
// Prints the first differences by path; typed arrays are compared element by element (big ones
// from their side files).
import { readFileSync, existsSync } from 'node:fs';

const [tier, caseId, stage, maxArg] = process.argv.slice(2);
const max = Number(maxArg ?? 20);
const load = (side) => JSON.parse(readFileSync(`parity/out/${side}/${tier}/${caseId}/${stage}.json`, 'utf8'));
const a = load('ts'), b = load('rs');
const W = { u8: 1, u8c: 1, i8: 1, u16: 2, i16: 2, u32: 4, i32: 4, f32: 4, f64: 8 };
const elems = (t, side) => {
  const bytes = t.b64 !== undefined ? Buffer.from(t.b64, 'base64') : existsSync(`parity/out/${side}/${tier}/big/${t.sha256}.bin`) ? readFileSync(`parity/out/${side}/${tier}/big/${t.sha256}.bin`) : null;
  if (!bytes) return null;
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength), w = W[t.$ta], out = [];
  for (let i = 0; i < t.n; i++) {
    const o = i * w;
    out.push({ u8: () => dv.getUint8(o), u8c: () => dv.getUint8(o), i8: () => dv.getInt8(o), u16: () => dv.getUint16(o, true), i16: () => dv.getInt16(o, true), u32: () => dv.getUint32(o, true), i32: () => dv.getInt32(o, true), f32: () => dv.getFloat32(o, true), f64: () => dv.getFloat64(o, true) }[t.$ta]());
  }
  return out;
};
let found = 0;
const report = (path, x, y) => { if (found++ < max) console.log(`${path}: ts ${JSON.stringify(x)?.slice(0, 120)}  rs ${JSON.stringify(y)?.slice(0, 120)}`); };
const walk = (x, y, path) => {
  if (found >= max) return;
  if (x && y && typeof x === 'object' && typeof y === 'object' && x.$ta && y.$ta) {
    if (x.$ta !== y.$ta || x.n !== y.n) return report(path, `${x.$ta}[${x.n}]`, `${y.$ta}[${y.n}]`);
    if (x.b64 === y.b64 && x.sha256 === y.sha256) return;
    const ex = elems(x, 'ts'), ey = elems(y, 'rs');
    if (!ex || !ey) return report(path, x.sha256 ?? 'bytes', y.sha256 ?? 'bytes');
    for (let i = 0; i < ex.length && found < max; i++) if (!Object.is(ex[i], ey[i])) report(`${path}[${i}]`, ex[i], ey[i]);
    return;
  }
  if (Array.isArray(x) && Array.isArray(y)) {
    if (x.length !== y.length) report(`${path}.length`, x.length, y.length);
    for (let i = 0; i < Math.min(x.length, y.length); i++) walk(x[i], y[i], `${path}[${i}]`);
    return;
  }
  if (x && y && typeof x === 'object' && typeof y === 'object') {
    for (const k of new Set([...Object.keys(x), ...Object.keys(y)])) {
      if (!(k in x)) report(`${path}.${k}`, '(none)', y[k]);
      else if (!(k in y)) report(`${path}.${k}`, x[k], '(none)');
      else walk(x[k], y[k], `${path}.${k}`);
    }
    return;
  }
  if (!Object.is(x, y)) report(path, x, y);
};
walk(a, b, '$');
console.log(found ? `${found}${found >= max ? '+' : ''} differences` : 'no differences');
