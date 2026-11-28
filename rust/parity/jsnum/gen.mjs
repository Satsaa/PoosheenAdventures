// Differential-fuzz vectors for the `jsnum` crate: runs inputs through V8 (this Node) and writes
// the inputs and V8's outputs to `vectors.bin` next to this script (gitignored, ~150 MB).
//
//   node rust/parity/jsnum/gen.mjs [--scale N] [--seed S] && cargo test -p jsnum --release
//
// `--scale` multiplies the random-vector counts (default 1: ~27M vectors, ~480 MB); `--seed`
// picks another random stream (default 1). Deterministic: same Node, same flags, same file.
//
// Format (little endian):
//   "JSNUMV1\n", then sections until EOF:
//     u8 name_len, name (utf8), u8 n_in, n_in type chars, u8 out type char, u32 count, records
//   type chars: 'd' = f64 (8 bytes), 's' = string (u32 byte length + utf8)
//   a record is the inputs in order, then the output.

import { writeFileSync, openSync, writeSync, closeSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const outPath = join(here, 'vectors.bin');
const scaleArg = process.argv.indexOf('--scale');
const SCALE = scaleArg > 0 ? Number(process.argv[scaleArg + 1]) : 1;
const seedArg = process.argv.indexOf('--seed');
const SEED = seedArg > 0 ? Number(process.argv[seedArg + 1]) : 1;

// ---------------------------------------------------------------- deterministic randomness
let s0 = 0x9e3779b9, s1 = 0x243f6a88, s2 = 0xb7e15162, s3 = SEED;
function u32() { // sfc32
  s0 >>>= 0; s1 >>>= 0; s2 >>>= 0; s3 >>>= 0;
  let t = (s0 + s1) | 0;
  s0 = s1 ^ (s1 >>> 9);
  s1 = (s2 + (s2 << 3)) | 0;
  s2 = (s2 << 21) | (s2 >>> 11);
  s3 = (s3 + 1) | 0;
  t = (t + s3) | 0;
  s2 = (s2 + t) | 0;
  return t >>> 0;
}
for (let i = 0; i < 32; i++) u32();
const rnd = () => u32() / 4294967296;
const rint = (n) => Math.floor(rnd() * n);
const pick = (a) => a[rint(a.length)];

const cvt = new DataView(new ArrayBuffer(8));
const fromWords = (hi, lo) => { cvt.setUint32(0, hi >>> 0); cvt.setUint32(4, lo >>> 0); return cvt.getFloat64(0); };
const hiWord = (x) => { cvt.setFloat64(0, x); return cvt.getUint32(0); };
const loWord = (x) => { cvt.setFloat64(0, x); return cvt.getUint32(4); };
const randBits = () => fromWords(u32(), u32());
function nextUp(x) {
  if (Number.isNaN(x) || x === Infinity) return x;
  if (x === 0) return Number.MIN_VALUE;
  let hi = hiWord(x), lo = loWord(x);
  if (x > 0) { lo = (lo + 1) >>> 0; if (lo === 0) hi++; } else { if (lo === 0) hi--; lo = (lo - 1) >>> 0; }
  return fromWords(hi, lo);
}
function nextDown(x) { return -nextUp(-x); }
function ulps(x, n) { const out = [x]; let u = x, d = x; for (let i = 0; i < n; i++) { u = nextUp(u); d = nextDown(d); out.push(u, d); } return out; }
const uniform = (a, b) => a + (b - a) * rnd();
// random sign, exponent uniform in [emin, emax], random mantissa
function expUniform(emin = -1074, emax = 1023) {
  const e = emin + rint(emax - emin + 1);
  const m = 1 + rnd();
  const x = m * 2 ** e;
  return u32() & 1 ? -x : x;
}

// ---------------------------------------------------------------- input pools
const edge = [];
{
  const specials = [0, -0, Infinity, -Infinity, NaN, Number.MIN_VALUE, -Number.MIN_VALUE, Number.MAX_VALUE, -Number.MAX_VALUE,
    Number.EPSILON, 2 ** -1022, -(2 ** -1022), fromWords(0x000fffff, 0xffffffff), -fromWords(0x000fffff, 0xffffffff),
    1, -1, 2, -2, 0.5, -0.5, 1.5, -1.5, 2.5, -2.5, 3.5, -3.5, 0.49999999999999994, -0.49999999999999994,
    0.5000000000000001, -0.5000000000000001, 4503599627370495.5, -4503599627370495.5, 4503599627370496, 4503599627370497,
    9007199254740991, 9007199254740992, 9007199254740993, Math.PI, -Math.PI, Math.E, Math.LN2, Math.SQRT2, 1e21, 1e-7,
    709.782712893384, -745.1332191019411, 709.7822265625, 710.4758600739439, 22, -22, 0.34657359027997264, 1.0397207708399179,
    2 ** 31, -(2 ** 31), 2 ** 32, -(2 ** 32), 2 ** 31 - 1, 2 ** 32 - 1, 2 ** 53, 2 ** 63, 2 ** 64, 2 ** 84, 2 ** 85, 2 ** 1023,
    255, 255.5, 256, -1.5, 127.5, 128, -128, 32767, 32768, -32768, 65535, 65536];
  for (const s of specials) edge.push(...ulps(s, 3));
  for (let e = -1074; e <= 1023; e++) { const p = 2 ** e; edge.push(p, -p, nextUp(p), nextDown(p), -nextUp(p), -nextDown(p)); }
  for (let k = 0; k <= 4000; k++) { const v = (k * Math.PI) / 4; edge.push(...ulps(v, 2), ...ulps(-v, 1)); }
  for (let i = 0; i < 4000; i++) { const k = rint(2 ** 30); const v = (k * Math.PI) / 2; edge.push(...ulps(v, 1), -v); }
  for (let i = 0; i < 2000; i++) { const k = rint(2 ** 52); const v = k * (Math.PI / 2); edge.push(v, -v); }
  for (let k = -2000; k <= 2000; k++) edge.push(k, k + 0.5, nextUp(k + 0.5), nextDown(k + 0.5), k + 0.25, k + 0.75);
  // fdlibm branch thresholds: high words at and around each, with assorted low words
  const hws = [0x3FE921FB, 0x4002D97C, 0x413921FB, 0x3FF921FB, 0x400921FB, 0x4012D97C, 0x3E400000, 0x3E300000, 0x3FD33333,
    0x3FE90000, 0x3FE59428, 0x3FE00000, 0x3FF00000, 0x3C600000, 0x3FEF3333, 0x44100000, 0x3FDC0000, 0x3FF30000, 0x3FE60000,
    0x40038000, 0x40862E42, 0x3FD62E42, 0x3FF0A2B2, 0x3C900000, 0x4043687A, 0x3FDA827A, 0x3E200000, 0x43400000, 0x00100000,
    0x41B00000, 0x40000000, 0x3FD62E43, 0x40360000, 0x3C800000, 0x41e00000, 0x43f00000, 0x3fefffff, 0x40900000, 0x4090cc00,
    0x7FEFFFFF, 0x7FF00000, 0x3FDFFFFF, 0x3E3FFFFF, 0xBFD2BEC4, 0x3FE6A09E, 0x3FF6A09E, 0x3FE3988E, 0x3FF3988E, 0x3FFBB67A];
  for (const hw of hws) for (const d of [-1, 0, 1]) for (const lw of [0, 1, 0xffffffff, 0x80000000, u32(), u32()]) {
    const x = fromWords((hw + d) & 0x7fffffff, lw); edge.push(x, -x);
  }
}
console.log(`edge pool: ${edge.length}`);

const N = Math.round(60000 * SCALE);
function pool(ranges, n = N) {
  const out = edge.slice();
  for (let i = 0; i < n; i++) out.push(randBits());
  for (let i = 0; i < n; i++) out.push(expUniform());
  for (const [a, b, m = 1] of ranges) for (let i = 0; i < n * m; i++) out.push(uniform(a, b));
  return out;
}
const appRanges = [[-10, 10], [-1000, 1000], [0, 1], [0, 2 * Math.PI], [-1e5, 1e5]];

// ---------------------------------------------------------------- output
const fd = openSync(outPath, 'w');
writeSync(fd, Buffer.from('JSNUMV1\n'));
const counts = {};
function header(name, sig, out, count) {
  const nb = Buffer.from(name);
  const h = Buffer.alloc(1 + nb.length + 1 + sig.length + 1 + 4);
  let o = h.writeUInt8(nb.length, 0); nb.copy(h, o); o += nb.length;
  o = h.writeUInt8(sig.length, o); o += h.write(sig, o); o = h.writeUInt8(out.charCodeAt(0), o);
  h.writeUInt32LE(count, o);
  writeSync(fd, h);
  counts[name] = count;
}
function numSection(name, arity, inputs, f) {
  // inputs: flat array, arity values per record
  const count = inputs.length / arity;
  const rec = arity + 1;
  const arr = new Float64Array(count * rec);
  for (let i = 0; i < count; i++) {
    for (let j = 0; j < arity; j++) arr[i * rec + j] = inputs[i * arity + j];
    arr[i * rec + arity] = f(inputs, i * arity);
  }
  header(name, 'd'.repeat(arity), 'd', count);
  writeSync(fd, new Uint8Array(arr.buffer));
}
const unary = (name, inputs, f) => numSection(name, 1, inputs, (a, i) => f(a[i]));
const binary = (name, xs, ys, f) => {
  const flat = new Array(xs.length * 2);
  for (let i = 0; i < xs.length; i++) { flat[2 * i] = xs[i]; flat[2 * i + 1] = ys[i]; }
  numSection(name, 2, flat, (a, i) => f(a[i], a[i + 1]));
};
function strSection(name, sig, out, records) { // records: arrays of values matching sig + out
  header(name, sig, out, records.length);
  const parts = [];
  let size = 0;
  for (const r of records) {
    for (let j = 0; j < r.length; j++) {
      const t = j < sig.length ? sig[j] : out;
      let b;
      if (t === 'd') { b = Buffer.alloc(8); b.writeDoubleLE(r[j]); } else { const s = Buffer.from(r[j]); b = Buffer.alloc(4 + s.length); b.writeUInt32LE(s.length); s.copy(b, 4); }
      parts.push(b); size += b.length;
    }
    if (size > 1 << 22) { writeSync(fd, Buffer.concat(parts)); parts.length = 0; size = 0; }
  }
  if (parts.length) writeSync(fd, Buffer.concat(parts));
}

// ---------------------------------------------------------------- Math, unary
const near1 = (n) => Array.from({ length: n }, () => 1 + uniform(-1e-5, 1e-5));
const trigPool = pool([...appRanges, [-1e6, 1e6], [-1e9, 1e9], [-4, 4, 2]]);
unary('sin', trigPool, (x) => Math.sin(x));
unary('cos', trigPool, (x) => Math.cos(x));
unary('tan', trigPool, (x) => Math.tan(x));
const unitPool = pool([[-1, 1, 3], [0.97, 1], [-1, -0.97], [-0.5, 0.5]]);
unary('asin', unitPool, (x) => Math.asin(x));
unary('acos', unitPool, (x) => Math.acos(x));
unary('atanh', unitPool, (x) => Math.atanh(x));
const wide = pool([...appRanges, [-3, 3, 2]]);
unary('atan', wide, (x) => Math.atan(x));
unary('asinh', wide, (x) => Math.asinh(x));
unary('acosh', pool([[1, 3, 2], [1, 1e10]]), (x) => Math.acosh(x));
const expPool = pool([[-750, 750, 2], [-1, 1], [-40, 40], [-0.5, 0.5], [700, 712], [-746, -700]]);
unary('exp', expPool, (x) => Math.exp(x));
unary('expm1', expPool, (x) => Math.expm1(x));
const hypPool = pool([[-30, 30, 2], [-720, 720], [-1, 1]]);
unary('sinh', hypPool, (x) => Math.sinh(x));
unary('cosh', hypPool, (x) => Math.cosh(x));
unary('tanh', hypPool, (x) => Math.tanh(x));
const logPool = pool([[0, 10, 2], [0, 1e6], [0.5, 2, 2], [-1, 0]]).concat(near1(N));
unary('log', logPool, (x) => Math.log(x));
unary('log1p', logPool.concat(Array.from({ length: N }, () => uniform(-1, 1))), (x) => Math.log1p(x));
unary('log2', logPool, (x) => Math.log2(x));
unary('log10', logPool, (x) => Math.log10(x));
unary('cbrt', wide, (x) => Math.cbrt(x));
const roundPool = pool([[-1e3, 1e3, 2], [-3, 3, 2], [-1e16, 1e16]]);
unary('round', roundPool, (x) => Math.round(x));
unary('floor', roundPool, (x) => Math.floor(x));
unary('ceil', roundPool, (x) => Math.ceil(x));
unary('trunc', roundPool, (x) => Math.trunc(x));
unary('sign', roundPool, (x) => Math.sign(x));
unary('abs', roundPool, (x) => Math.abs(x));
unary('sqrt', wide, (x) => Math.sqrt(x));
unary('fround', wide.concat(pool([[-3.4e38, 3.4e38], [-1e-38, 1e-38], [-1e-45, 1e-45]], N / 2)), (x) => Math.fround(x));
unary('clz32', roundPool, (x) => Math.clz32(x));

// ---------------------------------------------------------------- Math, binary and n-ary
function pairs(gx, gy, n) { const xs = [], ys = []; for (let i = 0; i < n; i++) { xs.push(gx()); ys.push(gy()); } return [xs, ys]; }
function cat(...ps) { return [ps.flatMap((p) => p[0]), ps.flatMap((p) => p[1])]; }
const smallEdge = [0, -0, Infinity, -Infinity, NaN, 1, -1, 0.5, -0.5, 2, -2, 3, -3, 1.5, Number.MIN_VALUE, -Number.MIN_VALUE,
  Number.MAX_VALUE, 2 ** -1022, 1e300, -1e300, 1e-300, nextUp(1), nextDown(1), -nextUp(1), 2 ** 31, 2 ** 53, 2 ** 64, 0.3, 10, 1 / 3];
const cross = (() => { const xs = [], ys = []; for (const a of smallEdge) for (const b of smallEdge) { xs.push(a); ys.push(b); } return [xs, ys]; })();
const pe = () => pick(edge);
const ER = () => expUniform();

const powPairs = cat(cross,
  pairs(pe, pe, N), pairs(ER, ER, N), pairs(randBits, randBits, N),
  pairs(() => uniform(0, 10), () => uniform(-10, 10), N), pairs(() => uniform(0, 2), () => uniform(-100, 100), N),
  pairs(() => -uniform(0, 10), () => rint(41) - 20, N), pairs(ER, () => rint(65) - 32, N), pairs(() => 2, () => rint(2200) - 1100, 4000),
  pairs(() => uniform(-1000, 1000), () => pick([2, 3, 0.5, -1, -2, 1 / 3]), N),
  pairs(() => 1 + uniform(-1e-6, 1e-6), () => expUniform(20, 70), N), pairs(() => pick(edge), () => rint(200) - 100, N),
  pairs(() => uniform(0, 1), () => uniform(0, 8), N), pairs(ER, () => uniform(-2, 2), N));
binary('pow', powPairs[0], powPairs[1], (x, y) => x ** y);
binary('pow_fn', powPairs[0], powPairs[1], (x, y) => Math.pow(x, y));

const atan2Pairs = cat(cross, pairs(pe, pe, N), pairs(ER, ER, N), pairs(randBits, randBits, N),
  pairs(() => uniform(-10, 10), () => uniform(-10, 10), 2 * N), pairs(() => uniform(-1, 1), () => uniform(-1, 1), N),
  pairs(ER, () => pick([1, -1, 0, -0]), N / 4));
binary('atan2', atan2Pairs[0], atan2Pairs[1], (y, x) => Math.atan2(y, x));

const mmPairs = cat(cross, pairs(pe, pe, N), pairs(() => pick(smallEdge), () => pick(smallEdge), N / 4));
binary('max', mmPairs[0], mmPairs[1], (a, b) => Math.max(a, b));
binary('min', mmPairs[0], mmPairs[1], (a, b) => Math.min(a, b));

const hypotGen = () => pick([pe, ER, randBits, () => uniform(-10, 10), () => uniform(-1000, 1000), () => uniform(0, 1), () => pick(smallEdge)])();
for (const k of [0, 1, 2, 3, 4, 5]) {
  const n = k === 0 ? 1 : k === 2 || k === 3 ? 3 * N : N;
  const flat = [];
  for (let i = 0; i < n; i++) for (let j = 0; j < k; j++) flat.push(hypotGen());
  if (k === 2) for (const a of smallEdge) for (const b of smallEdge) flat.push(a, b);
  if (k === 0) { header('hypot0', '', 'd', 1); writeSync(fd, new Uint8Array(new Float64Array([Math.hypot()]).buffer)); } // one record, no inputs
  else numSection(`hypot${k}`, k, flat, (a, i) => Math.hypot(...a.slice(i, i + k)));
}
{ // hypot with exact arity call sites (the 2- and 3-arg forms the app uses)
  const flat = []; for (let i = 0; i < N; i++) flat.push(hypotGen(), hypotGen());
  numSection('hypot2_direct', 2, flat, (a, i) => Math.hypot(a[i], a[i + 1]));
  const flat3 = []; for (let i = 0; i < N; i++) flat3.push(hypotGen(), hypotGen(), hypotGen());
  numSection('hypot3_direct', 3, flat3, (a, i) => Math.hypot(a[i], a[i + 1], a[i + 2]));
}

// ---------------------------------------------------------------- conversions
const convPool = pool([[-1e3, 1e3], [-300, 300, 2], [-1e10, 1e10], [-1e20, 1e20], [-0.5, 256.5, 2]]);
const ta = (C) => { const a = new C(1); return (x) => { a[0] = x; return a[0]; }; };
unary('to_i32', convPool, (x) => x | 0);
unary('to_u32', convPool, (x) => x >>> 0);
unary('to_u8', convPool, ta(Uint8Array));
unary('to_u8_clamped', convPool, ta(Uint8ClampedArray));
unary('to_i8', convPool, ta(Int8Array));
unary('to_i16', convPool, ta(Int16Array));
unary('to_u16', convPool, ta(Uint16Array));
unary('to_i32_store', convPool, ta(Int32Array));
unary('to_u32_store', convPool, ta(Uint32Array));
unary('f32_store', convPool, ta(Float32Array));
const intish = () => pick([() => rint(2 ** 32) - 2 ** 31, () => uniform(-1e12, 1e12), pe, () => rint(64), () => -rint(64), randBits])();
const bitPairs = cat(cross, pairs(intish, intish, 2 * N), pairs(intish, () => rint(100) - 30, N));
binary('imul', bitPairs[0], bitPairs[1], (a, b) => Math.imul(a, b));
binary('shl', bitPairs[0], bitPairs[1], (a, b) => a << b);
binary('shr', bitPairs[0], bitPairs[1], (a, b) => a >> b);
binary('ushr', bitPairs[0], bitPairs[1], (a, b) => a >>> b);
const remPairs = cat(cross, pairs(pe, pe, N), pairs(ER, ER, N), pairs(randBits, randBits, N),
  pairs(() => uniform(-1000, 1000), () => uniform(-10, 10), N), pairs(() => rint(1e6) - 5e5, () => rint(100) - 50, N));
binary('rem', remPairs[0], remPairs[1], (a, b) => a % b);

// ---------------------------------------------------------------- strings
{
  const xs = pool([[-10, 10], [-1e6, 1e6], [0, 1]], N / 2);
  for (let e = -30; e <= 30; e++) for (let i = 0; i < 200; i++) xs.push(uniform(1, 10) * 10 ** e, Number((uniform(1, 10) * 10 ** e).toPrecision(1 + rint(17))));
  for (let i = 0; i < N; i++) xs.push(rint(2 ** 31) * pick([1, 0.5, 0.25, 0.1, 0.01, 1e-3, 1e5, 1e10, 1e15, 1e20]));
  // short dyadic fractions m * 2^-n: where exact halfway ties between shortest candidates live
  for (let n = 1; n <= 30; n++) for (let i = 0; i < 3000; i++) {
    const m = (rint(2 ** 21) * 2 ** 32 + u32()) * 2 + 1; xs.push(m * 2 ** -n, (m % 2 ** (20 + rint(33))) * 2 ** -n);
  }
  strSection('to_js_string', 'd', 's', xs.map((x) => [x, String(x)]));
  // template literal and concatenation take the same path; checked on a sample
  strSection('to_js_string_tpl', 'd', 's', xs.slice(0, 20000).map((x) => [x, `${x}`]));
}
function randNumStr() {
  const r = rnd();
  const ws = pick(['', '', ' ', '\t\n', ' ', '﻿', '  ', '　']);
  const sign = pick(['', '', '-', '+']);
  let body;
  if (r < 0.3) body = String(expUniform(-1074, 1023));
  else if (r < 0.5) body = String(rint(1e9)) + pick(['', '.', '.5', '.123e5', 'e', 'e+', 'e-3', 'E7', 'x', 'abc', '_1']);
  else if (r < 0.6) body = pick(['Infinity', 'Infinityx', 'infinity', 'NaN', '', '.', '.e1', 'e5', '0x1f', '0X1F', '0b11', '0o17', '00012', '-', '+-1', '1e1000', '1e-1000', '.5', '5.', '0.0000001']);
  else if (r < 0.8) { let d = ''; const n = 1 + rint(40); for (let i = 0; i < n; i++) d += rint(10); body = d + (rnd() < 0.5 ? '.' + rint(1e6) : '') + (rnd() < 0.3 ? 'e' + (rint(700) - 350) : ''); }
  else { let d = ''; const n = 1 + rint(30); for (let i = 0; i < n; i++) d += '0123456789abcdefghijklmnopqrstuvwxyzABCDEF'[rint(42)]; body = pick(['', '0x', '0', '0X']) + d; }
  return ws + sign + body + pick(['', '', ' ', 'z', '.', '..1']);
}
{
  const strs = Array.from({ length: N }, randNumStr);
  strSection('parse_float', 's', 'd', strs.map((s) => [s, parseFloat(s)]));
  const recs = [];
  for (const s of strs) recs.push([s, 0, parseInt(s)], [s, 10, parseInt(s, 10)], [s, 16, parseInt(s, 16)]);
  for (let i = 0; i < N; i++) { const s = randNumStr(); const r = pick([2, 3, 7, 8, 12, 16, 32, 36, 1, 37, -1, 4.5, NaN, 0]); recs.push([s, r, parseInt(s, r)]); }
  strSection('parse_int', 'sd', 'd', recs);
}

closeSync(fd);
const total = Object.values(counts).reduce((a, b) => a + b, 0);
writeFileSync(join(here, 'vectors.counts.json'), JSON.stringify({ node: process.version, v8: process.versions.v8, total, counts }, null, 1));
console.log(`wrote ${total} vectors in ${Object.keys(counts).length} sections to ${outPath}`);
