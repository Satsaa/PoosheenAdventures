// Canonical encoding of any value the engine produces, written identically by the TS and the Rust
// engine, so that two dumps are equal exactly when the values are. JSON with these rules:
//  - object keys sorted (code unit order); `undefined` fields left out; functions are an error
//  - numbers as JS writes them (shortest round trip); -0, NaN and the infinities as strings
//  - typed arrays as {"$ta": kind, "n": length, "b64": little-endian bytes}; over BIG bytes, as
//    {"$ta": kind, "n": length, "sha256": hex of the bytes} instead (the bytes go to `big`, if given)
//  - Map as {"$map": [[k, v], ...]} and Set as {"$set": [...]}, in insertion order
//  - class instances like plain objects (their own enumerable fields)
//  - a value reached twice is written twice; a cycle (a back-reference to an object being written)
//    as {"$up": n}: the object n containers above this one (counting arrays, maps and sets too)

import { createHash } from 'node:crypto';

const TA: [string, Function][] = [
  ['u8', Uint8Array], ['u8c', Uint8ClampedArray], ['i8', Int8Array], ['u16', Uint16Array], ['i16', Int16Array],
  ['u32', Uint32Array], ['i32', Int32Array], ['f32', Float32Array], ['f64', Float64Array],
];

function b64(u8: Uint8Array): string {
  return Buffer.from(u8.buffer, u8.byteOffset, u8.byteLength).toString('base64');
}

function num(x: number): string {
  if (Number.isNaN(x)) return '"NaN"';
  if (x === Infinity) return '"Infinity"';
  if (x === -Infinity) return '"-Infinity"';
  if (Object.is(x, -0)) return '"-0"';
  return String(x);
}

export const BIG = 1 << 20;

export function canon(v: unknown, big?: (sha: string, bytes: Uint8Array) => void): string {
  const out: string[] = [];
  const stack: object[] = [];
  const walk = (x: unknown, path: string): void => {
    if (x === null || x === undefined) { out.push('null'); return; }
    switch (typeof x) {
      case 'number': out.push(num(x)); return;
      case 'boolean': out.push(x ? 'true' : 'false'); return;
      case 'string': out.push(JSON.stringify(x)); return;
      case 'bigint': out.push(JSON.stringify(x.toString())); return;
      case 'function': throw new Error(`canon: function at ${path}`);
    }
    const o = x as object;
    const at = stack.lastIndexOf(o);
    if (at >= 0) { out.push(`{"$up":${stack.length - at}}`); return; }
    for (const [k, C] of TA) {
      if (o instanceof (C as never)) {
        const a = o as unknown as { length: number; buffer: ArrayBuffer; byteOffset: number; byteLength: number };
        const bytes = new Uint8Array(a.buffer, a.byteOffset, a.byteLength);
        if (bytes.length > BIG) {
          const sha = createHash('sha256').update(bytes).digest('hex');
          big?.(sha, bytes);
          out.push(`{"$ta":"${k}","n":${a.length},"sha256":"${sha}"}`);
        } else out.push(`{"$ta":"${k}","n":${a.length},"b64":"${b64(bytes)}"}`);
        return;
      }
    }
    stack.push(o);
    if (Array.isArray(o)) {
      out.push('[');
      for (let i = 0; i < o.length; i++) { if (i) out.push(','); walk(o[i], `${path}[${i}]`); }
      out.push(']');
    } else if (o instanceof Map) {
      out.push('{"$map":[');
      let i = 0;
      for (const [k, val] of o) { if (i) out.push(','); out.push('['); walk(k, `${path}<key ${i}>`); out.push(','); walk(val, `${path}<${String(k)}>`); out.push(']'); i++; }
      out.push(']}');
    } else if (o instanceof Set) {
      out.push('{"$set":[');
      let i = 0;
      for (const val of o) { if (i) out.push(','); walk(val, `${path}{${i}}`); i++; }
      out.push(']}');
    } else {
      const keys = Object.keys(o).filter((k) => (o as Record<string, unknown>)[k] !== undefined && typeof (o as Record<string, unknown>)[k] !== 'function').sort();
      out.push('{');
      keys.forEach((k, i) => { if (i) out.push(','); out.push(JSON.stringify(k), ':'); walk((o as Record<string, unknown>)[k], `${path}.${k}`); });
      out.push('}');
    }
    stack.pop();
  };
  walk(v, '$');
  return out.join('');
}
