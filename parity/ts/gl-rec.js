// GL call recorder, injected (Playwright addInitScript) into both the TS page and the Rust page, so
// both engines' WebGL2 call streams are written down by the same code.
//
// Every WebGL2RenderingContext method call becomes one line `method(arg, ...)`, with each argument as
// WebGL receives it after WebIDL conversion: numbers of float parameters rounded to f32, of integer
// parameters truncated; GL objects by kind and creation order (T3 = the fourth texture); uniform
// locations as L(P2,uK); typed arrays as type:bytes:sha256 (uniform arrays as their f32 values);
// shader sources by hash. Setting the GL canvas's width / height is recorded too.
//
// Calls are grouped into events: begin(label) .. end() (one renderer API call each). drain() hands
// the finished events to the harness: { label, n, sha, text, pixels? }.
(() => {
  // ---------------------------------------------------------------- sha-256 (sync)
  const K = new Uint32Array([
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
  ]);
  const W = new Uint32Array(64);
  function sha256(bytes) {
    const h = new Uint32Array([0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]);
    const n = bytes.length, full = n - (n % 64);
    const block = (b, o) => {
      for (let i = 0; i < 16; i++) W[i] = (b[o + i * 4] << 24) | (b[o + i * 4 + 1] << 16) | (b[o + i * 4 + 2] << 8) | b[o + i * 4 + 3];
      for (let i = 16; i < 64; i++) {
        const a = W[i - 15], c = W[i - 2];
        const s0 = ((a >>> 7) | (a << 25)) ^ ((a >>> 18) | (a << 14)) ^ (a >>> 3);
        const s1 = ((c >>> 17) | (c << 15)) ^ ((c >>> 19) | (c << 13)) ^ (c >>> 10);
        W[i] = (W[i - 16] + s0 + W[i - 7] + s1) | 0;
      }
      let A = h[0], B = h[1], C = h[2], D = h[3], E = h[4], F = h[5], G = h[6], H = h[7];
      for (let i = 0; i < 64; i++) {
        const S1 = ((E >>> 6) | (E << 26)) ^ ((E >>> 11) | (E << 21)) ^ ((E >>> 25) | (E << 7));
        const t1 = (H + S1 + ((E & F) ^ (~E & G)) + K[i] + W[i]) | 0;
        const S0 = ((A >>> 2) | (A << 30)) ^ ((A >>> 13) | (A << 19)) ^ ((A >>> 22) | (A << 10));
        const t2 = (S0 + ((A & B) ^ (A & C) ^ (B & C))) | 0;
        H = G; G = F; F = E; E = (D + t1) | 0; D = C; C = B; B = A; A = (t1 + t2) | 0;
      }
      h[0] += A; h[1] += B; h[2] += C; h[3] += D; h[4] += E; h[5] += F; h[6] += G; h[7] += H;
    };
    for (let o = 0; o < full; o += 64) block(bytes, o);
    const tail = new Uint8Array(n % 64 < 56 ? 64 : 128);
    tail.set(bytes.subarray(full));
    tail[n % 64] = 0x80;
    const bits = n * 8;
    const dv = new DataView(tail.buffer);
    dv.setUint32(tail.length - 8, Math.floor(bits / 2 ** 32));
    dv.setUint32(tail.length - 4, bits >>> 0);
    for (let o = 0; o < tail.length; o += 64) block(tail, o);
    return Array.from(h, (x) => x.toString(16).padStart(8, '0')).join('');
  }
  const bytesOf = (v) => new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
  const textSha = (s) => sha256(new TextEncoder().encode(s));

  // ---------------------------------------------------------------- arguments
  const names = new WeakMap();
  const counts = {};
  const name = (o, kind) => {
    let s = names.get(o);
    if (!s) { counts[kind] = (counts[kind] ?? 0) + 1; s = kind + (counts[kind] - 1); names.set(o, s); }
    return s;
  };
  const KIND = [['WebGLTexture', 'T'], ['WebGLFramebuffer', 'F'], ['WebGLBuffer', 'B'], ['WebGLProgram', 'P'], ['WebGLShader', 'S'],
    ['WebGLVertexArrayObject', 'V'], ['WebGLRenderbuffer', 'R'], ['WebGLQuery', 'Q'], ['WebGLSampler', 'M'], ['WebGLSync', 'Y'], ['WebGLTransformFeedback', 'X']];
  const FLOAT_METHODS = /^(uniform[1-4]f|uniformMatrix|clearColor|clearDepth|blendColor|depthRange|lineWidth|polygonOffset|sampleCoverage|texParameterf|vertexAttrib[1-4]f|clearBufferf)/;
  const UNIFORM_ARRAY = /^uniform([1-4](f|i|ui)v|Matrix)/;
  function arg(v, m) {
    if (v === null || v === undefined) return 'null';
    switch (typeof v) {
      case 'number': {
        if (FLOAT_METHODS.test(m)) return String(Math.fround(v));
        return String(Number.isFinite(v) ? Math.trunc(v) : 0);
      }
      case 'boolean': return v ? 'true' : 'false';
      case 'string': return v.length > 64 ? `str:${v.length}:${textSha(v).slice(0, 16)}` : JSON.stringify(v);
    }
    if (ArrayBuffer.isView(v)) {
      if (UNIFORM_ARRAY.test(m)) {
        const f = /i|ui/.test(m.slice(7, 9)) ? Int32Array.from(v) : Float32Array.from(v);
        return f.length <= 16 ? `[${Array.from(f).join(',')}]` : `f32[${f.length}]:${sha256(bytesOf(f)).slice(0, 16)}`;
      }
      return `${v.constructor.name}:${v.byteLength}:${sha256(bytesOf(v)).slice(0, 16)}`;
    }
    if (Array.isArray(v)) {
      if (UNIFORM_ARRAY.test(m)) return arg(/i|ui/.test(m.slice(7, 9)) ? Int32Array.from(v) : Float32Array.from(v), m);
      return `[${v.map((x) => arg(x, m)).join(',')}]`;
    }
    if (v instanceof WebGLUniformLocation) return names.get(v) ?? 'L(?)';
    for (const [c, k] of KIND) if (typeof window[c] === 'function' && v instanceof window[c]) return names.get(v) ?? `${k}?`;
    // plain objects (context attributes): sorted keys
    if (v.constructor === Object) return '{' + Object.keys(v).sort().map((k) => `${k}:${arg(v[k], m)}`).join(',') + '}';
    return `<${v.constructor?.name ?? typeof v}>`;
  }

  // ---------------------------------------------------------------- events
  let cur = null;
  const done = [];
  const stray = [];
  const put = (line) => (cur ? cur.calls.push(line) : stray.push(line));
  const proto = WebGL2RenderingContext.prototype;
  const orig = {};
  for (const m of Object.getOwnPropertyNames(proto)) {
    const d = Object.getOwnPropertyDescriptor(proto, m);
    if (!d || typeof d.value !== 'function' || m === 'constructor') continue;
    orig[m] = d.value;
    proto[m] = function (...a) {
      const line = `${m}(${a.map((x) => arg(x, m)).join(',')})`;
      const r = orig[m].apply(this, a);
      if (m === 'getUniformLocation' && r) names.set(r, `L(${names.get(a[0])},${a[1]})`);
      else if (m.startsWith('create') && r && typeof r === 'object') name(r, KIND.find(([c]) => r instanceof window[c])?.[1] ?? '?');
      put(line);
      return r;
    };
  }
  const glCanvases = new WeakSet();
  const getContext = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function (type, attrs) {
    const r = getContext.call(this, type, attrs);
    if (type === 'webgl2') { glCanvases.add(this); put(`canvas.getContext(${arg(type, '')},${arg(attrs ?? null, '')})`); }
    return r;
  };
  for (const p of ['width', 'height']) {
    const d = Object.getOwnPropertyDescriptor(HTMLCanvasElement.prototype, p);
    Object.defineProperty(HTMLCanvasElement.prototype, p, {
      ...d,
      set(v) { if (glCanvases.has(this)) put(`canvas.${p}=${arg(v, '')}`); d.set.call(this, v); },
    });
  }

  window.__glrec = {
    sha256,
    begin(label) { if (cur) throw new Error(`glrec: ${label} inside ${cur.label}`); cur = { label, calls: [] }; },
    end() {
      const e = cur;
      cur = null;
      const text = e.calls.join('\n');
      const ev = { label: e.label, n: e.calls.length, sha: textSha(text), text };
      done.push(ev);
      return ev;
    },
    /** hash of the canvas's pixels (the default framebuffer, as the frame left it) */
    pixels(gl) {
      const w = gl.drawingBufferWidth, h = gl.drawingBufferHeight;
      const buf = new Uint8Array(w * h * 4);
      orig.readPixels.call(gl, 0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, buf);
      return `${w}x${h}:${sha256(buf)}`;
    },
    drain() { const out = done.splice(0); return out; },
    stray() { return stray.splice(0); },
  };
})();
