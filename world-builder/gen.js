'use strict';
// Top-down world generator: plan -> terrain -> regions & links -> subregions & separators
// -> contents -> object interiors -> underground and sky on demand.
const TD = (function () {
  const Steps = typeof module!=='undefined' ? require('./steps.js') : GenerationSteps;
  const kernels=typeof module!=='undefined' ? require('./rust-core.js') :
    typeof BuilderCore!=='undefined' ? BuilderCore : null;
  const W = 160, H = 120, NT = W * H;
  const DIRS = [[1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]];
  const C4 = [[1, 0], [0, 1], [-1, 0], [0, -1]];
  const PLAN_MAXT = 5; // Fixed adventure plan, independent of atlas relief.
  // Material bytes encode sea as 0 and reserve a second band for water.
  // This is the storage layout. Each atlas builds only its actual tiers.
  const MAXT = 126;

  // ------------------------------------------------------------------ random
  function Rng(seed) {
    let a = (seed ^ 0xA5A5A5A5) >>> 0, b = (Math.imul(seed | 0, 0x2C1B3C6D) >>> 0) || 0x1234567, c = 0x9E3779B9;
    function f() {
      a ^= a << 13; a >>>= 0; a ^= a >>> 17; a ^= a << 5; a >>>= 0;
      b = (Math.imul(b, 1664525) + 1013904223) >>> 0;
      c = (c + 0x6D2B79F5) >>> 0;
      return (((a + b) ^ c) >>> 0) / 4294967296;
    }
    for (let i = 0; i < 8; i++) f();
    return {
      f, int: (lo, hi) => lo + Math.floor(f() * (hi - lo + 1)),
      pick: arr => arr[Math.floor(f() * arr.length)], chance: p => f() < p,
      shuffle(arr) { for (let i = arr.length - 1; i > 0; i--) { const j = Math.floor(f() * (i + 1)); const t = arr[i]; arr[i] = arr[j]; arr[j] = t; } return arr; }
    };
  }
  function hseed(...xs) { let h = 0x811c9dc5; for (const x of xs) { h ^= x | 0; h = Math.imul(h, 0x01000193); h ^= h >>> 15; } return h >>> 0; }
  function hash2(ix, iy, s) {
    let h = Math.imul(ix, 374761393) + Math.imul(iy, 668265263) + Math.imul(s, 982451653);
    h = Math.imul(h ^ (h >>> 13), 1274126177); h ^= h >>> 16; return (h >>> 0) / 4294967296;
  }
  function vnoise(x, y, s) {
    const ix = Math.floor(x), iy = Math.floor(y), fx = x - ix, fy = y - iy;
    const u = fx * fx * (3 - 2 * fx), v = fy * fy * (3 - 2 * fy);
    const a = hash2(ix, iy, s), b = hash2(ix + 1, iy, s), c = hash2(ix, iy + 1, s), d = hash2(ix + 1, iy + 1, s);
    return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
  }
  function fbm(x, y, s, oct) { let t = 0, amp = 1, sum = 0, f = 1; for (let o = 0; o < oct; o++) { t += amp * vnoise(x * f, y * f, s + o * 101); sum += amp; amp *= 0.5; f *= 2; } return t / sum; }

  // ------------------------------------------------------------- corner sets
  // A corner set marks tile corners. A tile with 4 corners in is full, with 3 in it is the
  // half on the diagonal opposite the missing corner, otherwise it is out. Each tile has four
  // triangles meeting at its centre: 0 N, 1 E, 2 S, 3 W.
  function CS(w, h) { return { w, h, cw: w + 1, ch: h + 1, a: new Uint8Array((w + 1) * (h + 1)) }; }
  function csCopy(S) { return { w: S.w, h: S.h, cw: S.cw, ch: S.ch, a: S.a.slice() }; }
  function cg(S, x, y) { return (x < 0 || y < 0 || x >= S.cw || y >= S.ch) ? 0 : S.a[y * S.cw + x]; }
  function cs1(S, x, y, v) { if (x >= 0 && y >= 0 && x < S.cw && y < S.ch) S.a[y * S.cw + x] = v; }
  function tileN(S, x, y) { const c = S.cw, i = y * c + x, a = S.a; return a[i] + a[i + 1] + a[i + c] + a[i + c + 1]; }
  const TE = [[0, 0, 1, 0], [1, 0, 1, 1], [0, 1, 1, 1], [0, 0, 0, 1]];
  function triIn(S, x, y, k) {
    if (x < 0 || y < 0 || x >= S.w || y >= S.h) return 0;
    if (tileN(S, x, y) < 3) return 0;
    const e = TE[k]; return cg(S, x + e[0], y + e[1]) & cg(S, x + e[2], y + e[3]);
  }
  function ptIn(S, px, py) {
    const x = Math.floor(px), y = Math.floor(py), dx = px - x - 0.5, dy = py - y - 0.5;
    const k = Math.abs(dy) >= Math.abs(dx) ? (dy < 0 ? 0 : 2) : (dx > 0 ? 1 : 3);
    return triIn(S, x, y, k);
  }
  // The wall rule, applied to a toe: the crest is the toe pulled in by the wall steps, and a toe
  // corner no crest corner reaches is not part of any wall, so it is taken out. Both turn repairs
  // can remove corners, so this repeats until the two agree.
  function settle(S) {
    if(kernels?.active) {
      const crest=CS(S.w,S.h);
      kernels.settle(S.cw,S.a,crest.a,K_OVER,cornerActions);
      return crest;
    }
    let cr = null;
    for (let it = 0; it < 40; it++) {
      cr = morph(S, K_OVER, true); repair(cr, csCopy(cr)); removeSmall(cr, 3);
      const reach = morph(cr, K_OVER, false), allow = csCopy(S);
      let cut = 0;
      for (let i = 0; i < S.a.length; i++) if (S.a[i] && !reach.a[i]) { S.a[i] = 0; cut++; }
      // The next crest depends only on the toe. If nothing was cut, or
      // repair restored every cut, another iteration gives the same crest.
      if (!cut) return cr;
      repair(S, allow);
      let i = 0;
      while (i < S.a.length && S.a[i] === allow.a[i]) i++;
      if (i === S.a.length) return cr;
    }
    return cr;
  }
  function morph(S, offs, erode) {
    const O = CS(S.w, S.h);
    // Inside the frame, offsets are constant and need no bounds tests.
    const delta = offs.map(([x,y]) => (x + y*S.cw) * (erode ? 1 : -1));
    const rx = Math.max(...offs.map(o => Math.abs(o[0])));
    const ry = Math.max(...offs.map(o => Math.abs(o[1])));
    for (let y = 0; y < S.ch; y++) for (let x = 0; x < S.cw; x++) {
      if (x >= rx && x < S.cw-rx && y >= ry && y < S.ch-ry) {
        const i = y*S.cw+x;
        let k = 0;
        if (erode) {
          while (k < delta.length && S.a[i+delta[k]]) k++;
          O.a[i] = +(k === delta.length);
        } else {
          while (k < delta.length && !S.a[i+delta[k]]) k++;
          O.a[i] = +(k < delta.length);
        }
        continue;
      }
      if (erode) {
        if (!S.a[y * S.cw + x]) continue;
        let ok = 1; for (const o of offs) if (!cg(S, x + o[0], y + o[1])) { ok = 0; break; }
        O.a[y * S.cw + x] = ok;
      } else {
        let any = 0; for (const o of offs) if (cg(S, x - o[0], y - o[1])) { any = 1; break; }
        O.a[y * S.cw + x] = any;
      }
    }
    return O;
  }
  function csAnd(A, B) { for (let i = 0; i < A.a.length; i++) A.a[i] &= B.a[i]; return A; }
  function csOr(A, B) { for (let i = 0; i < A.a.length; i++) A.a[i] |= B.a[i]; return A; }
  function octOffsets(r) {
    const c = Math.round(r * 0.4142), o = [];
    for (let dy = -r; dy <= r; dy++) for (let dx = -r; dx <= r; dx++) if (Math.abs(dx) + Math.abs(dy) <= r + c) o.push([dx, dy]);
    return o;
  }
  function stampOct(S, cx, cy, r) {
    const c = Math.round(r * 0.4142);
    for (let dy = -r; dy <= r; dy++) for (let dx = -r; dx <= r; dx++) {
      if (Math.abs(dx) + Math.abs(dy) > r + c) continue;
      const x = cx + dx, y = cy + dy;
      if (x < 1 || y < 1 || x >= S.cw - 1 || y >= S.ch - 1) continue;
      S.a[y * S.cw + x] = 1;
    }
  }
  // Overworld wall shape: the crest is the toe eroded by this shape, so a wall is 2 deep where it
  // faces S, SE or SW and 1 deep elsewhere, and walls of neighbouring facings meet on a mitre from
  // toe corner to crest corner along a tile edge or diagonal.
  const K_OVER = [[0, 0], [1, 0], [1, 1], [0, 1], [0, 2], [-1, 1], [-1, 0], [0, -1]];
  // Simple terrain (interiors, caves): 1 deep every way.
  const K_SIMPLE = [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]];
  const SQ1 = [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [1, -1], [-1, 1], [-1, -1]];

  // Wedges around a corner: wedge j lies between direction j and j+1 (E, SE, S, SW, W, NW, N, NE).
  function coverage(S, x, y) {
    if (!cg(S, x, y)) return 0;
    let cov = 0;
    for (let q = 0; q < 4; q++) {
      const j = 2 * q, a = DIRS[j], c = DIRS[j + 1], b = DIRS[(j + 2) & 7];
      const ia = cg(S, x + a[0], y + a[1]), ic = cg(S, x + c[0], y + c[1]), ib = cg(S, x + b[0], y + b[1]);
      const n = 1 + ia + ic + ib;
      if (n < 3) continue;
      if (n === 4 || !ic) cov |= 3 << j; else if (!ia) cov |= 1 << (j + 1); else cov |= 1 << j;
    }
    return cov;
  }
  function popc(v) { let k = 0; while (v) { k += v & 1; v >>= 1; } return k; }
  // 'in' interior, 'ok' straight or 45° turn, 'dead' no area, 'pinch' two outlines meet,
  // 'sharpX' convex turn over 45°, 'sharpV' concave turn over 45°.
  function classify(cov) {
    if (cov === 0) return 'dead';
    if (cov === 255) return 'in';
    let arcs = 0, k = 0;
    for (let i = 0; i < 8; i++) { const c = (cov >> i) & 1, p = (cov >> ((i + 7) & 7)) & 1; if (c) k++; if (c && !p) arcs++; }
    if (arcs > 1) return 'pinch';
    if (k <= 2) return 'sharpX';
    if (k >= 6) return 'sharpV';
    return 'ok';
  }
  // Directions inside uncovered gaps; with skipLargest, the largest gap is left alone.
  function gapDirs(cov, skipLargest) {
    const gaps = []; let i0 = -1;
    for (let i = 0; i < 8; i++) if (((cov >> i) & 1) && !((cov >> ((i + 1) & 7)) & 1)) { i0 = (i + 1) & 7; break; }
    if (i0 < 0) return [];
    let cur = null;
    for (let s = 0; s < 8; s++) {
      const w = (i0 + s) & 7;
      if (!((cov >> w) & 1)) { if (!cur) { cur = []; gaps.push(cur); } cur.push(w); } else cur = null;
    }
    let largest = -1;
    if (skipLargest) { let m = -1; gaps.forEach((g, gi) => { if (g.length > m) { m = g.length; largest = gi; } }); }
    const out = [];
    gaps.forEach((g, gi) => { if (gi === largest) return; for (let t = 1; t < g.length; t++) out.push(g[t]); });
    return out;
  }
  function violations(S) {
    let n = 0;
    for (let y = 0; y < S.ch; y++) for (let x = 0; x < S.cw; x++) {
      if (!S.a[y * S.cw + x]) continue;
      const c = classify(coverage(S, x, y));
      if (c !== 'in' && c !== 'ok') n++;
    }
    return n;
  }
  // Precompute the existing corner rule for each possible neighbourhood.
  const cornerCoverage = Uint8Array.from({length:256}, (_,mask) => {
    const s = CS(2,2);
    s.a[4] = 1;
    DIRS.forEach(([x,y],k) => { s.a[4+x+3*y] = (mask>>k)&1; });
    return coverage(s,1,1);
  });
  const cornerClass = Array.from({length:256}, (_,cov) => classify(cov));
  // Compile the existing angular rule for the native scanner. An action
  // is a mask of neighbours to fill, zero to remove or 256 to keep.
  const cornerActions=Uint32Array.from(cornerCoverage,cov=>{
    const c=cornerClass[cov];
    if(c==='in' || c==='ok') return 256;
    if(c==='dead' || c==='sharpX' || c==='pinch' && popc(cov)<5) return 0;
    return gapDirs(cov,c==='pinch').reduce((bits,d)=>bits | (1<<d),0);
  });
  // Repair outline turns in place: remove corners at sharp convex turns, add corners at sharp
  // concave turns (only where allow says so; otherwise remove).
  function repair(S, allow, maxPass) {
    maxPass = maxPass || 80;
    if(kernels?.active) return kernels.repair(S.cw,S.a,allow?.a,maxPass,cornerActions);
    const a = S.a, w = S.cw;
    let left=0, right=w, top=0, bottom=S.ch;
    for (let pass = 0; pass < maxPass; pass++) {
      let minX=w, maxX=-1, minY=S.ch, maxY=-1;
      for (let y = top; y < bottom; y++) for (let x = left; x < right; x++) {
        const i = y * S.cw + x;
        if (!S.a[i]) continue;
        const cov = x && y && x<S.w && y<S.h ? cornerCoverage[
          a[i+1] | (a[i+w+1]<<1) | (a[i+w]<<2) | (a[i+w-1]<<3) |
          (a[i-1]<<4) | (a[i-w-1]<<5) | (a[i-w]<<6) | (a[i-w+1]<<7)
        ] : coverage(S,x,y);
        const c = cornerClass[cov];
        if (c === 'in' || c === 'ok') continue;
        // Changes can propagate forward during this very pass. Extend
        // its scan as well as the next pass to retain row-major order.
        minX=Math.min(minX,x); maxX=Math.max(maxX,x);
        minY=Math.min(minY,y); maxY=Math.max(maxY,y);
        left=Math.max(0,Math.min(left,x-2));
        right=Math.min(w,Math.max(right,x+3));
        bottom=Math.min(S.ch,Math.max(bottom,y+3));
        if (c === 'dead' || c === 'sharpX' || (c === 'pinch' && popc(cov) < 5)) { S.a[i] = 0; continue; }
        const dirs = gapDirs(cov, c === 'pinch');
        const ok = dirs.length > 0 && dirs.every(d => {
          const nx = x + DIRS[d][0], ny = y + DIRS[d][1];
          return nx > 0 && ny > 0 && nx < S.cw - 1 && ny < S.ch - 1 && (!allow || allow.a[ny * S.cw + nx]);
        });
        if (ok) for (const d of dirs) S.a[(y + DIRS[d][1]) * S.cw + x + DIRS[d][0]] = 1;
        else S.a[i] = 0;
      }
      if (maxX<0) return true;
      // A repair may change an adjacent corner, whose own neighbours
      // are the farthest places that can require reconsideration.
      left=Math.max(0,minX-2); right=Math.min(w,maxX+3);
      top=Math.max(0,minY-2); bottom=Math.min(S.ch,maxY+3);
    }
    return false;
  }
  function components(S) {
    const seen = new Uint8Array(S.a.length), comps = [];
    for (let i = 0; i < S.a.length; i++) {
      if (!S.a[i] || seen[i]) continue;
      const list = [i]; seen[i] = 1;
      for (let h = 0; h < list.length; h++) {
        const p = list[h], x = p % S.cw, y = (p / S.cw) | 0;
        for (const d of DIRS) {
          const nx = x + d[0], ny = y + d[1];
          if (nx < 0 || ny < 0 || nx >= S.cw || ny >= S.ch) continue;
          const q = ny * S.cw + nx;
          if (S.a[q] && !seen[q]) { seen[q] = 1; list.push(q); }
        }
      }
      comps.push(list);
    }
    return comps;
  }
  function removeSmall(S, min) { for (const c of components(S)) if (c.length < min) for (const p of c) S.a[p] = 0; }
  function keepLargest(S) {
    const cc = components(S); if (!cc.length) return;
    let best = cc[0]; for (const c of cc) if (c.length > best.length) best = c;
    for (const c of cc) if (c !== best) for (const p of c) S.a[p] = 0;
  }
  function fillHoles(S) {
    const seen = new Uint8Array(S.a.length), st = [];
    for (let x = 0; x < S.cw; x++) { st.push(x, (S.ch - 1) * S.cw + x); }
    for (let y = 0; y < S.ch; y++) { st.push(y * S.cw, y * S.cw + S.cw - 1); }
    while (st.length) {
      const p = st.pop(); if (seen[p] || S.a[p]) continue; seen[p] = 1;
      const x = p % S.cw, y = (p / S.cw) | 0;
      for (const d of C4) { const nx = x + d[0], ny = y + d[1]; if (nx >= 0 && ny >= 0 && nx < S.cw && ny < S.ch) st.push(ny * S.cw + nx); }
    }
    for (let i = 0; i < S.a.length; i++) if (!S.a[i] && !seen[i]) S.a[i] = 1;
  }
  // Distance in tiles from each tile to the nearest tile outside mask (or the grid edge).
  function distT(mask, w, h, includeFrame = true) {
    const D = new Float32Array(w * h), BIG = 1e9;
    for (let i = 0; i < w * h; i++) D[i] = mask[i] ? BIG : 0;
    const at = (x, y) => (x < 0 || y < 0 || x >= w || y >= h) ? (includeFrame ? 0 : BIG) : D[y * w + x];
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const i = y * w + x; if (!D[i]) continue;
      D[i] = Math.min(D[i], at(x - 1, y) + 1, at(x, y - 1) + 1, at(x - 1, y - 1) + 1.414, at(x + 1, y - 1) + 1.414);
    }
    for (let y = h - 1; y >= 0; y--) for (let x = w - 1; x >= 0; x--) {
      const i = y * w + x; if (!D[i]) continue;
      D[i] = Math.min(D[i], at(x + 1, y) + 1, at(x, y + 1) + 1, at(x + 1, y + 1) + 1.414, at(x - 1, y + 1) + 1.414);
    }
    return D;
  }
  // Cover a tile mask with octagons placed on a jittered lattice; gives long straight edges in
  // the 8 directions. Corners deep inside the mask are filled so no holes are left.
  function octCover(mask, w, h, R, spacing, rmin, rmax) {
    const D = distT(mask, w, h), S = CS(w, h);
    const dAt = (x, y) => (x < 0 || y < 0 || x >= w || y >= h) ? 0 : D[y * w + x];
    const cd = (x, y) => Math.min(dAt(x - 1, y - 1), dAt(x, y - 1), dAt(x - 1, y), dAt(x, y));
    const off = R.int(0, spacing - 1);
    for (let gy = off; gy <= h; gy += spacing) for (let gx = off; gx <= w; gx += spacing) {
      const cx = Math.max(1, Math.min(w - 1, gx + R.int(-1, 1))), cy = Math.max(1, Math.min(h - 1, gy + R.int(-1, 1)));
      const r = Math.min(rmax, Math.floor(cd(cx, cy) - 0.5));
      if (r >= rmin) stampOct(S, cx, cy, r);
    }
    for (let y = 1; y < h; y++) for (let x = 1; x < w; x++) if (cd(x, y) >= rmin + 1.5) S.a[y * S.cw + x] = 1;
    return S;
  }
  // Corners whose four tiles are all in the tile mask.
  function cornersOf(mask, w, h) {
    const S = CS(w, h);
    for (let y = 1; y < h; y++) for (let x = 1; x < w; x++)
      if (mask[(y - 1) * w + x - 1] && mask[(y - 1) * w + x] && mask[y * w + x - 1] && mask[y * w + x]) S.a[y * S.cw + x] = 1;
    return S;
  }

  // ------------------------------------------------------------------ heap
  function Heap() { const k = [], v = []; return {
    size: () => k.length,
    push(key, val) { k.push(key); v.push(val); let i = k.length - 1; while (i > 0) { const p = (i - 1) >> 1; if (k[p] <= k[i]) break; [k[p], k[i]] = [k[i], k[p]]; [v[p], v[i]] = [v[i], v[p]]; i = p; } },
    pop() { const top = v[0], tk = k[0]; const lk = k.pop(), lv = v.pop(); if (k.length) { k[0] = lk; v[0] = lv; let i = 0; for (;;) { const l = 2 * i + 1, r = l + 1; let m = i; if (l < k.length && k[l] < k[m]) m = l; if (r < k.length && k[r] < k[m]) m = r; if (m === i) break; [k[m], k[i]] = [k[i], k[m]]; [v[m], v[i]] = [v[i], v[m]]; i = m; } } return [tk, top]; }
  }; }

  // =================================================================== 1 PLAN
  const KINDS = {
    taiga: { tiers: [1, 2], sep: 'tree', label: 'Taiga' },
    tundra: { tiers: [1, 2], sep: 'rock', label: 'Tundra' },
    meadow: { tiers: [1, 1], sep: 'hedge', label: 'Meadow' },
    forest: { tiers: [1, 2], sep: 'tree', label: 'Forest' },
    coast: { tiers: [1, 1], sep: 'rock', label: 'Coast' },
    lake: { tiers: [1, 1], sep: 'tree', label: 'Lakeland' },
    marsh: { tiers: [1, 1], sep: 'tree', label: 'Marsh' },
    hills: { tiers: [2, 2], sep: 'rock', label: 'Hills' },
    desert: { tiers: [1, 2], sep: 'rock', label: 'Desert' },
    highland: { tiers: [2, 3], sep: 'rock', label: 'Highland' },
    peak: { tiers: [3, 3], sep: 'rock', label: 'Mountain' },
  };
  const ITEMS = [
    { item: 'bombs', gate: 'cracked rock' }, { item: 'power glove', gate: 'heavy boulder' },
    { item: 'hookshot', gate: 'chasm' }, { item: 'flippers', gate: 'deep water' }, { item: 'feather', gate: 'gap' },
  ];

  function regionPlan(R, width, height) {
    const n = R.int(8, 10);
    const cx = width / 2, cy = height / 2, rx = width * 0.36, ry = height * 0.33;
    const sites = [];
    for (let i = 0; i < n; i++) {
      let best = null, bd = -1;
      for (let c = 0; c < 40; c++) {
        const a = R.f() * Math.PI * 2, r = Math.sqrt(R.f());
        const x = cx + Math.cos(a) * rx * r, y = cy + Math.sin(a) * ry * r;
        let md = 1e9; for (const s of sites) md = Math.min(md, Math.hypot(s.x - x, s.y - y));
        if (md > bd) { bd = md; best = { x, y }; }
      }
      sites.push(best);
    }
    let start = 0; sites.forEach((s, i) => { if (s.y > sites[start].y) start = i; });
    // the peak is far from the start and has room around it: its nearest neighbour counts double
    const nn = i => Math.min(...sites.map((q, j) => j === i ? 1e9 : Math.hypot(q.x - sites[i].x, q.y - sites[i].y)));
    const peakScore = i => i === start ? -1e9 : Math.hypot(sites[i].x - sites[start].x, sites[i].y - sites[start].y) + 2 * nn(i);
    let peak = 0; for (let i = 1; i < n; i++) if (peakScore(i) > peakScore(peak)) peak = i;
    // the peak climbs four tiers above the sea, so its site keeps well clear of the coast
    { const s = sites[peak], ex = (s.x - cx) / rx, ey = (s.y - cy) / ry, e = Math.hypot(ex, ey), lim = 0.5;
      if (e > lim) { s.x = cx + ex / e * lim * rx; s.y = cy + ey / e * lim * ry; }
      // and its neighbours stand back, so its cell is wide enough for the summit
      const D = 34 * Math.min(width / W, height / H);
      sites.forEach((q, i) => {
        if (i === peak) return;
        const d = Math.hypot(q.x - s.x, q.y - s.y); if (d >= D) return;
        const ux = d > 0.01 ? (q.x - s.x) / d : 1, uy = d > 0.01 ? (q.y - s.y) / d : 0;
        let nx = s.x + ux * D, ny = s.y + uy * D;
        const qe = Math.hypot((nx - cx) / rx, (ny - cy) / ry); if (qe > 1) { nx = cx + (nx - cx) / qe; ny = cy + (ny - cy) / qe; }
        q.x = nx; q.y = ny;
      }); }
    const regions = sites.map((s, i) => ({ id: i, x: s.x, y: s.y, kind: null, tier: 1, top: 1 }));
    regions[start].kind = 'meadow'; regions[peak].kind = 'peak';
    const rest = regions.filter(r => !r.kind).sort((a, b) => Math.hypot(a.x - sites[peak].x, a.y - sites[peak].y) - Math.hypot(b.x - sites[peak].x, b.y - sites[peak].y));
    if (rest.length) rest.shift().kind = 'highland';
    const pool = R.shuffle(['lake', 'forest', 'hills', 'desert', 'marsh', 'forest', 'meadow', 'hills']);
    pool.splice(pool.indexOf('lake'), 1); pool.unshift('lake');
    R.shuffle(rest).forEach((r, i) => { r.kind = pool[i % pool.length]; });
    for (const r of regions) { const t = KINDS[r.kind].tiers; r.tier = R.int(t[0], t[1]); r.top = r.kind === 'peak' ? r.tier + 2 : r.tier; }

    return { n, cx, cy, rx, ry, regions, start, peak };
  }
  function makePlan(seed) {
    const R = Rng(hseed(seed, 1));
    const { n, cx, cy, rx, ry, regions, start, peak } = regionPlan(R, W, H);
    // adjacency from a plain Voronoi on a coarse grid
    const adj = new Map(), key = (a, b) => a < b ? a + ',' + b : b + ',' + a;
    const step = 2, gw = Math.ceil(W / step), gh = Math.ceil(H / step), own = new Int16Array(gw * gh).fill(-1);
    for (let gy = 0; gy < gh; gy++) for (let gx = 0; gx < gw; gx++) {
      const x = gx * step + 1, y = gy * step + 1, ex = (x - cx) / (W * 0.44), ey = (y - cy) / (H * 0.42);
      if (ex * ex + ey * ey > 1) continue;
      const [wx, wy] = warpFor(seed)(x + 0.5, y + 0.5);
      let b = 0, bd = 1e9; regions.forEach((r, i) => { const d = Math.hypot(r.x - wx, r.y - wy); if (d < bd) { bd = d; b = i; } });
      own[gy * gw + gx] = b;
    }
    for (let gy = 0; gy < gh; gy++) for (let gx = 0; gx < gw; gx++) {
      const a = own[gy * gw + gx]; if (a < 0) continue;
      for (const [dx, dy] of [[1, 0], [0, 1]]) {
        if (gx + dx >= gw || gy + dy >= gh) continue;
        const b = own[(gy + dy) * gw + gx + dx]; if (b < 0 || b === a) continue;
        adj.set(key(a, b), (adj.get(key(a, b)) || 0) + 1);
      }
    }
    const pairs = [...adj.entries()].filter(([, c]) => c >= 6).map(([k]) => k.split(',').map(Number));

    // spanning tree by Prim from start, then loops
    const inT = new Set([start]), links = [], parent = new Array(n).fill(-1);
    while (inT.size < n) {
      let best = null, bw = 1e9;
      for (const [a, b] of pairs) {
        if (inT.has(a) === inT.has(b)) continue;
        const w = Math.hypot(regions[a].x - regions[b].x, regions[a].y - regions[b].y) * (0.8 + 0.5 * R.f())
          + 12 * Math.abs(regions[a].tier - regions[b].tier);
        if (w < bw) { bw = w; best = inT.has(a) ? [a, b] : [b, a]; }
      }
      if (!best) break;
      inT.add(best[1]); parent[best[1]] = best[0];
      links.push({ a: best[0], b: best[1], tree: true, gate: null });
    }
    const children = regions.map(() => []);
    for (const l of links) children[l.a].push(l.b);

    // zones: a gated tree link starts a new zone; its item comes from a dungeon (or a cave)
    // in a zone opened earlier
    const zone = new Array(n).fill(0), zoneSize = [1], zoneGate = [-1], gates = [];
    const order = [start];
    for (let h = 0; h < order.length; h++) for (const c of R.shuffle(children[order[h]].slice())) order.push(c);
    const maxGates = Math.min(4, n - 4), items = R.shuffle(ITEMS.slice());
    for (const r of order) {
      if (r === start) continue;
      const p = parent[r];
      if (gates.length < maxGates && zoneSize[zone[p]] >= 2 && R.f() < 0.7) {
        const g = gates.length;
        gates.push({ a: p, b: r, item: items[g].item, kind: items[g].gate, index: g });
        zone[r] = zoneSize.length; zoneSize.push(1); zoneGate.push(g);
        links.find(l => l.a === p && l.b === r).gate = g;
      } else { zone[r] = zone[p]; zoneSize[zone[p]]++; }
    }
    // loops: same requirement as the harder side
    const extra = R.shuffle(pairs.filter(([a, b]) => !links.some(l => (l.a === a && l.b === b) || (l.a === b && l.b === a))));
    for (const [a, b] of extra.slice(0, R.int(1, 2))) {
      const ga = zoneGate[zone[a]], gb = zoneGate[zone[b]], g = Math.max(ga, gb);
      const [lo, hi] = ga <= gb ? [a, b] : [b, a];
      links.push({ a: lo, b: hi, tree: false, gate: g >= 0 && ga !== gb ? g : null });
    }
    for (const r of regions) r.zone = zone[r.id];

    // dungeons and the progression item cave
    const used = new Set([start]);
    const dungeons = [], caves = [];
    const itemCave = gates.length >= 2 && R.chance(0.5) ? 0 : -1;
    for (const g of gates) {
      const zA = zone[g.a];
      // candidate regions: zones opened before this gate
      const cands = regions.filter(r => zoneGate[zone[r.id]] < g.index && !used.has(r.id))
        .sort((p, q) => (Math.abs(zone[q.id] - zA) - Math.abs(zone[p.id] - zA)) || (p.id - q.id)).reverse();
      const pickR = cands.length ? cands[0].id : g.a;
      if (g.index === itemCave) caves.push({ id: caves.length, region: pickR, kind: 'item', item: g.item, pair: -1 });
      else { dungeons.push({ id: dungeons.length, region: pickR, item: g.item, final: false }); used.add(pickR); }
    }
    let maxZ = 0; regions.forEach(r => { maxZ = Math.max(maxZ, r.zone); });
    const lastZone = regions.filter(r => r.zone === maxZ && !used.has(r.id));
    const fin = lastZone.find(r => r.id === peak) || lastZone[0] || regions.filter(r => !used.has(r.id)).pop();
    if (fin) { dungeons.push({ id: dungeons.length, region: fin.id, item: 'triforce shard', final: true }); used.add(fin.id); }

    const towns = [{ region: start, name: 'Village' }];
    const tc = regions.filter(r => !used.has(r.id) && r.id !== start && r.kind !== 'peak' && r.kind !== 'lake' && r.kind !== 'marsh');
    if (tc.length) towns.push({ region: tc.sort((p, q) => (p.zone - q.zone) || (p.id - q.id))[0].id, name: 'Town' });

    // a heart cave: a small interior behind a mouth
    const hr = R.pick(regions.filter(r => r.kind === 'hills' || r.kind === 'highland' || r.kind === 'desert') || regions);
    if (hr) caves.push({ id: caves.length, region: hr.id, kind: 'heart', item: 'heart container', pair: -1 });

    // the underworld: its own layer joining two linked regions of one zone through stairs down,
    // with a gated branch that holds its reward
    const gateItem = gates.length ? gates[0].item : null;
    const tl = R.shuffle(links.filter(l => l.gate === null && zone[l.a] === zone[l.b]));
    const peakSite = regions[peak];
    const skyPoint = { region: peak, node: 0, x: Math.round(peakSite.x + 4), y: Math.round(peakSite.y), tier: peakSite.top };
    // Place paired stairs on the same side of all progression gates. Favour open land
    // inside each region and leave its centre free for settlements and buildings.
    const warp = warpFor(seed);
    const surfacePoints = region => {
      const r = regions[region], points = [];
      for (const [dx, dy] of [[0, 0], ...DIRS]) {
        const x = Math.round(r.x + 9 * dx), y = Math.round(r.y + 9 * dy);
        const [wx, wy] = warp(x, y);
        const margin = Math.min(...regions.filter(q => q !== r).map(q => Math.hypot(wx - q.x, wy - q.y))) - Math.hypot(wx - r.x, wy - r.y);
        if (x < 12 || y < 12 || x >= W - 12 || y >= H - 12 || margin < 4 || Math.hypot(x - skyPoint.x, y - skyPoint.y) < 10) continue;
        const inland = 1 - Math.hypot((x - cx) / rx, (y - cy) / ry);
        points.push({ region, x, y, tier: r.top, score: Math.min(margin, 16) + 10 * inland - (dx || dy ? 0 : 6) });
      }
      return points;
    };
    let bestPair = [], bestScore = -Infinity;
    const candidates = regions.map(r => surfacePoints(r.id));
    for (const l of tl) for (const a of candidates[l.a]) for (const b of candidates[l.b]) {
      const gap = Math.hypot(a.x - b.x, a.y - b.y);
      if (gap < LAYER_APART) continue;
      const score = a.score + b.score + Math.min(gap, 60) / 5;
      if (score > bestScore) { bestPair = [a, b]; bestScore = score; }
    }
    const under = layerPlan(R, ['cavern', 'crypt', 'flooded', 'mine'], bestPair.length, gateItem, 'piece of heart');
    under.entrances = bestPair.map(({ x, y, tier, region }, node) => ({ node, x, y, tier, region }));
    const needs = gates.some(g => g.item === 'feather') ? 'feather' : null;
    const skyItem = gates.map(g => g.item).filter(i => i !== needs).pop() || null;
    const sky = Object.assign(layerPlan(R, ['garden', 'ruins', 'cloudfield'], 1, skyItem, 'piece of heart'), { region: peak, needs, entrances: [skyPoint] });
    const plan = { seed, n, regions, links, gates, dungeons, caves, towns, under, sky, start, peak, zoneGate };
    plan.solvable = planSolvable(plan);
    return plan;
  }

  // A layer's plan: fixed nodes first (its meeting points with the surface), a chain of nodes from
  // the first fixed node (through to the second when there are two), and a branch off the chain whose
  // first link is gated and whose last node holds the reward.
  function layerPlan(R, kinds, fixed, gateItem, reward) {
    const nodes = [], links = [];
    if (!fixed) return { nodes, links, gate: null, rewardNode: -1, reward: null };
    const add = () => { nodes.push({ id: nodes.length, kind: R.pick(kinds) }); return nodes.length - 1; };
    for (let i = 0; i < fixed; i++) add();
    const chain = [0]; let prev = 0;
    for (let i = 0, m = R.int(1, 2); i < m; i++) { const id = add(); links.push({ a: prev, b: id, gate: null }); chain.push(id); prev = id; }
    if (fixed > 1) links.push({ a: prev, b: 1, gate: null });
    let p = R.pick(chain.slice(1));
    for (let j = 0, b = R.int(1, 2); j < b; j++) { const id = add(); links.push({ a: p, b: id, gate: j === 0 ? gateItem : null }); p = id; }
    return { nodes, links, gate: gateItem, rewardNode: p, reward };
  }
  function planSolvable(plan) {
    const have = new Set(), reach = new Set([plan.start]);
    for (let it = 0; it < 20; it++) {
      let grew = true;
      while (grew) {
        grew = false;
        for (const l of plan.links) {
          const ok = l.gate === null || have.has(plan.gates[l.gate].item);
          if (!ok) continue;
          if (reach.has(l.a) && !reach.has(l.b)) { reach.add(l.b); grew = true; }
          if (reach.has(l.b) && !reach.has(l.a)) { reach.add(l.a); grew = true; }
        }
      }
      const before = have.size;
      for (const d of plan.dungeons) if (reach.has(d.region)) have.add(d.item);
      for (const c of plan.caves) if (c.item && reach.has(c.region)) have.add(c.item);
      if (have.size === before) break;
    }
    return reach.size === plan.n && plan.dungeons.every(d => reach.has(d.region));
  }

  // ================================================================ 2 TERRAIN
  // Triangle kinds and tile kinds.
  const TK = { SEA: 0, GROUND: 1, WALL: 2, WATER: 3, FALL: 4, STAIR: 5, BRIDGE: 6, DOOR: 7 };
  const TL = { SEA: 0, GROUND: 1, WALL: 2, WATER: 3, MIXED: 4, STAIR: 5, BRIDGE: 6, DOOR: 7 };

  function warpFor(seed) {
    const s1 = hseed(seed, 11), s2 = hseed(seed, 12);
    return (x, y) => [x + (fbm(x * 0.045, y * 0.045, s1, 3) - 0.5) * 20, y + (fbm(x * 0.045, y * 0.045, s2, 3) - 0.5) * 20];
  }
  function coastField(seed, width, height) {
    const noise = hseed(seed, 13), coastRng = Rng(hseed(seed, 14));
    const lobes = Array.from({ length: 4 }, (_, n) => ({
      frequency: n + 2, phase: coastRng.f() * Math.PI * 2, amplitude: coastRng.f() * 0.13 + 0.04
    }));
    return (px, py) => {
      const ex = (px - width / 2) / (width * 0.47), ey = (py - height / 2) / (height * 0.45);
      const angle = Math.atan2(ey, ex);
      const bays = lobes.reduce((sum, l) => sum + l.amplitude * Math.sin(l.frequency * angle + l.phase), 0);
      const broad = fbm(px * W / width * 0.055, py * H / height * 0.055, noise, 3) - 0.5;
      return 0.86 + bays - ex * ex - ey * ey - broad * 0.9;
    };
  }
  function provisional(plan, seed) {
    const owner = new Int16Array(NT), land = new Uint8Array(NT);
    const warp = warpFor(seed), coast = coastField(seed, W, H);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const px = x + 0.5, py = y + 0.5, [wx, wy] = warp(px, py);
      let b = 0, bd = 1e9;
      for (const r of plan.regions) { const d = (r.x - wx) ** 2 + (r.y - wy) ** 2; if (d < bd) { bd = d; b = r.id; } }
      owner[y * W + x] = b;
      land[y * W + x] = +(coast(px, py) > 0 && x >= 5 && y >= 5 && x < W - 5 && y < H - 5);
    }
    for (const r of plan.regions) for (let y = Math.floor(r.y - 10); y <= r.y + 10; y++) for (let x = Math.floor(r.x - 10); x <= r.x + 10; x++)
      if (x >= 5 && y >= 5 && x < W - 5 && y < H - 5 && Math.hypot(x + 0.5 - r.x, y + 0.5 - r.y) <= 10) land[y * W + x] = 1;
    return { owner, land, warp };
  }

  // The main hall and its side wings share a middle course. Their front and
  // rear setbacks define the same occupied cells for walking, drawing and doors.
  function buildingPlan(R, x, y, w, h, region, aisleDepth = 1) {
    const cells = new Uint8Array(w * h), middle = Math.floor(h / 2);
    const hallLeft = R.int(0, Math.max(0, Math.floor(w / 2) - 1));
    const hallRight = R.int(Math.max(hallLeft + 1, Math.floor(w / 2)), w - 1);
    const doorX = R.int(hallLeft, hallRight);
    for (let col = 0; col < w;) {
      const hall = col === hallLeft;
      const end = hall ? hallRight + 1 : Math.min(col < hallLeft ? hallLeft : w, col + R.int(1, 3));
      const top = hall ? R.int(0, Math.max(0, middle - 1)) : R.int(0, Math.max(0, middle + 1 - aisleDepth));
      const bottom = hall ? h - 1 : R.int(middle, h - 1);
      for (let cy = top; cy <= bottom; cy++) cells.fill(1, cy * w + col, cy * w + end);
      col = end;
    }
    return { x, y, w, h, region, cells, door: (y + h - 1) * W + x + doorX };
  }
  function blockBuilding(T, f) {
    for (let i = 0; i < f.cells.length; i++) if (f.cells[i]) T.block[(f.y + Math.floor(i / f.w)) * W + f.x + i % f.w] = 1;
  }
  function buildTerrain(plan) {
    const seed = plan.seed, R = Rng(hseed(seed, 2));
    const T = { W, H };
    const P = provisional(plan, seed);
    T.prov = P.owner; T.warp = P.warp;
    // coast
    const L = octCover(P.land, W, H, R, 4, 2, 10);
    const landings = [...plan.under.entrances, ...plan.sky.entrances];
    const supportRadius = (e, tier) => 4 + 3 * (e.tier - tier);
    for (const e of landings) stampOct(L, e.x, e.y, supportRadius(e, 1));
    repair(L, null); keepLargest(L); fillHoles(L); repair(L, null);
    T.coast = L;
    T.toe = [null, L]; T.crest = [null, L];
    // shelves, tier by tier; each sits at least one corner step inside the crest below
    T.notes = [];
    // a raised town's flat square is centred near its site where the land below holds the whole of it
    const townBox = plan.towns.map(tw => plan.regions[tw.region]).filter(r => r.tier >= 2).map(r => {
      let best = null, bs = -1;
      for (let cy = Math.round(r.y) - 10; cy <= r.y + 10; cy++) for (let cx = Math.round(r.x) - 10; cx <= r.x + 10; cx++) {
        let n = 0;
        for (let y = cy - 9; y <= cy + 9; y++) for (let x = cx - 12; x <= cx + 12; x++) if (x >= 0 && y >= 0 && x < W && y < H && tileN(T.crest[1], x, y) === 4) n++;
        const sc = n - 0.01 * Math.hypot(cx - r.x, cy - r.y);
        if (sc > bs) { bs = sc; best = { x: cx, y: cy, tier: r.tier }; }
      }
      return best;
    });
    // Build the level ground a raised settlement needs, with a progressively
    // wider base under each tier. Keep the two summit destinations side by side.
    const lots = townBox.map(b => ({ ...b, hx: 8, hy: 6 }));
    if (plan.dungeons.some(d => d.region === plan.peak)) {
      const r = plan.regions[plan.peak];
      lots.push({ x: Math.round(r.x - 4), y: Math.round(r.y), tier: r.top, hx: 5, hy: 5 });
    }
    function stampLot(shape, lot, t) {
      const margin = (lot.tier - t) * 3;
      const hx = lot.hx + margin, hy = lot.hy + margin;
      chamferRect(shape, lot.x - hx, lot.y - hy, 2 * hx + 1, 2 * hy + 1, [3, 3, 3, 3]);
    }
    for (const lot of lots) stampLot(L, lot, 1);
    repair(L, null);
    const shelfOwner = new Int16Array(NT);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const i = y * W + x, r = plan.regions[P.owner[i]];
      const margin = Math.min(1, Math.max(0, (Math.hypot(x - r.x, y - r.y) - 10) / 9));
      const dx = (fbm(x * 0.065, y * 0.065, seed + 341, 2) - 0.5) * 22 * margin;
      const dy = (fbm(x * 0.065, y * 0.065, seed + 743, 2) - 0.5) * 22 * margin;
      const sx = Math.max(0, Math.min(W - 1, Math.round(x + dx))), sy = Math.max(0, Math.min(H - 1, Math.round(y + dy)));
      const displaced = P.owner[sy * W + sx];
      // The mountain carries nested shelves up to its fixed summit landing.
      shelfOwner[i] = displaced === plan.peak || r.id === plan.peak ? r.id : displaced;
    }
    // A summit follows the regional high ground. Lower terraces reach toward
    // the neighbouring upland, while the crown tapers and bends off that axis.
    const summit = plan.regions[plan.peak], upland = plan.regions.find(r => r.kind === 'highland');
    const ridgeAngle = Math.atan2(upland.y - summit.y, upland.x - summit.x);
    const vx = Math.cos(ridgeAngle), vy = Math.sin(ridgeAngle);
    const bend = Rng(hseed(seed, 85)).f() * 1.4 - 0.7;
    for (let t = 2; t <= PLAN_MAXT; t++) {
      const allow = morph(T.crest[t - 1], t === 2 ? octOffsets(2) : SQ1, true);
      const mask = new Uint8Array(NT);
      for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
        const r = plan.regions[shelfOwner[y * W + x]];
        let want = r.tier >= t;
        if (!want && r.top >= t) {
          const depth = r.top - t, dx = x + 0.5 - r.x, dy = y + 0.5 - r.y;
          const along = dx * vx + dy * vy, across = dy * vx - dx * vy;
          const ridgeLength = along < 0 ? 13 + depth * 2 : 16 + depth * 10;
          const progress = along / ridgeLength;
          const width = (10 + 3 * depth) * (1 - 0.55 * Math.min(1, Math.abs(progress)));
          const centre = bend * along * progress + depth * 2;
          want = Math.abs(progress) < 1 && Math.abs(across - centre) <= width;
        }
        // a town needs a flat square of its own tier around its site, whatever the cell's shape
        if (!want) for (const tb of townBox) if (tb.tier >= t && Math.abs(x - tb.x) <= 12 && Math.abs(y - tb.y) <= 9) want = true;
        if (want && tileN(allow, x, y) === 4) mask[y * W + x] = 1;
      }
      const S = octCover(mask, W, H, R, 4, 2, 10);
      for (const e of landings) if (t <= e.tier) stampOct(S, e.x, e.y, supportRadius(e, t));
      for (const lot of lots) {
        if (t <= lot.tier) stampLot(S, lot, t);
        else if (t === lot.tier + 1) {
          for (let y = lot.y - lot.hy; y <= lot.y + lot.hy; y++)
            for (let x = lot.x - lot.hx; x <= lot.x + lot.hx; x++) cs1(S, x, y, 0);
        }
      }
      csAnd(S, allow); repair(S, allow); removeSmall(S, 14); repair(S, allow);
      const cr = settle(S);
      T.toe[t] = S; T.crest[t] = cr; dropTopless(T, t);
    }
    T.water = CS(W, H);
    classifyTris(T);
    squareCrossings(plan, T);

    // lakes: open water inside each lake region, on its own tier
    for (const r of plan.regions) if (r.kind === 'lake') {
      const m = new Uint8Array(NT);
      for (let i = 0; i < NT; i++) {
        const x = i % W, y = (i / W) | 0;
        if (landings.every(e => Math.hypot(x - e.x, y - e.y) > 5) && P.owner[i] === r.id && T.tileK[i] === TL.GROUND && T.tileT[i] === r.tier && Math.hypot(x + 0.5 - r.x, y + 0.5 - r.y) < 13) m[i] = 1;
      }
      const D = distT(m, W, H); for (let i = 0; i < NT; i++) if (D[i] < 3) m[i] = 0;
      const lake = octCover(m, W, H, R, 3, 2, 7); csAnd(lake, cornersOf(m, W, H));
      repair(lake, cornersOf(m, W, H)); removeSmall(lake, 10);
      csOr(T.water, lake);
    }
    classifyTris(T);

    // reserve a crossing for every planned link before rivers, so no river can cut it off
    T.resv = new Uint8Array(NT);
    T.cutFix = [];
    const pre = cutRegions(plan, T);
    {
      makeWorldGrid(T); T.regionOf = pre; T.fpMask = new Int16Array(NT).fill(-1);
      const anchors = plan.regions.map(r => anchorOf(T, pre, r));
      for (const l of plan.links) {
        const A = anchors[l.a], B = anchors[l.b]; if (A < 0 || B < 0) continue;
        const mine = v => pre[v] === l.a || pre[v] === l.b;
        let res = route(T, A, B, v => mine(v) ? 1 + (T.resv[v] ? -0.4 : 0) : Infinity);
        if (!res) {
          // Repair the cut: the cheapest crossing through other regions is handed, three tiles
          // wide, to the linked region it leaves from or arrives in on the same tier.
          T.regionOf = null;
          res = route(T, A, B, v => 1 + (mine(v) ? 0 : 40));
          T.regionOf = pre;
          if (!res) continue;
          handOver(T, pre, l, res);
        }
        for (const i of res.tiles) if (!T.resv[i]) T.resv[i] = 1;
        for (const m of res.moves) for (const i of m.tiles.concat([m.from, m.to])) {
          T.resv[i] = 2; const x = i % W, y = (i / W) | 0;
          for (const d of SQ1) { const nx = x + d[0], ny = y + d[1]; if (nx >= 0 && ny >= 0 && nx < W && ny < H && !T.resv[ny * W + nx]) T.resv[ny * W + nx] = 2; }
        }
      }
      T.fpMask = null;
    }
    // reserved footprints for towns, dungeons and the updraft, before rivers; each keeps its
    // margin and the ground in front of it clear of the next
    T.footprints = []; T.fpMask = new Int16Array(NT).fill(-1);
    const taken = new Uint8Array(NT);
    const place = (f, extra) => {
      if (!f) return;
      const fi = T.footprints.length;
      if (extra.kind === 'dungeon') Object.assign(f, buildingPlan(Rng(hseed(seed, 74, extra.dungeon)), f.x, f.y, f.w, f.h, extra.region));
      T.footprints.push(Object.assign(f, extra));
      for (let y = f.y - 1; y <= f.y + f.h + 1; y++) for (let x = f.x - 1; x <= f.x + f.w; x++) if (x >= 0 && y >= 0 && x < W && y < H) taken[y * W + x] = 1;
      for (let y = f.y; y < f.y + f.h; y++) for (let x = f.x; x < f.x + f.w; x++) if (!f.cells || f.cells[(y - f.y) * f.w + x - f.x]) T.fpMask[y * W + x] = fi;
    };
    for (const [layer, kind, half] of [[plan.under, 'stairsDown', 0], [plan.sky, 'updraft', 1]]) {
      for (const e of layer.entrances) {
        place({ x: e.x - half, y: e.y - half, w: 2 * half + 1, h: 2 * half + 1 },
          { kind, region: e.region, node: e.node });
      }
    }
    for (const tw of plan.towns) {
      const r = plan.regions[tw.region];
      place(findRect(T, pre, r, [[18, 12], [15, 10], [12, 8]], r.tier, taken) || findRect(T, pre, r, [[15, 10], [12, 8], [10, 7], [9, 6]], -1, taken), { kind: 'town', region: r.id, name: tw.name });
    }
    for (const d of plan.dungeons) {
      const r = plan.regions[d.region];
      place(findRect(T, pre, r, [[7, 5], [6, 4], [5, 4]], d.final && r.top > r.tier ? r.top : r.tier, taken) || findRect(T, pre, r, [[6, 4], [5, 4]], -1, taken), { kind: 'dungeon', region: r.id, dungeon: d.id });
    }
    // Preserve each destination's approach while shaping the surrounding ground.
    // Buildings already occupy their footprints when the approach is measured.
    for (const f of T.footprints) if (f.kind === 'dungeon') blockBuilding(T, f);
    const hubs = plan.regions.map(r => anchorOf(T, pre, r));
    for (const f of T.footprints) {
      const centreX = f.x + (f.w >> 1);
      const entryY = f.kind === 'dungeon' ? f.y + f.h : f.y + (f.h >> 1);
      if (hubs[f.region] < 0) continue;
      const path = route(T, hubs[f.region], (f.kind === 'dungeon' ? f.door + W : entryY * W + centreX), v => pre[v] === f.region ? 1 : Infinity);
      if (!path) continue;
      for (const u of path.tiles.concat(path.side)) T.resv[u] = 2;
      for (const m of path.moves) for (const u of [m.from, m.to, ...m.tiles]) {
        for (const [dx, dy] of SQ1) T.resv[u + dx + dy * W] = 2;
      }
    }

    const mainLake = csCopy(T.water);
    shapeRegionInteriors(plan, T, pre, taken);

    // rivers: from the foot of the mountain's summit downhill to a lake, and from the lake to the sea
    T.rivers = [];
    const peakR = plan.regions[plan.peak];
    const lakeR = plan.regions.find(r => r.kind === 'lake');
    const lakeCorners = mainLake.a.some(v => v);
    const src = riverSource(T, P.owner, peakR, R);
    if (src >= 0) {
      const toLake = lakeCorners && lakeR && lakeR.tier <= tierAtC(T, src % (W + 1), (src / (W + 1)) | 0);
      const path = routeRiver(T, src, toLake ? 'water' : 'sea', seed, mainLake);
      if (path) T.rivers.push(path);
      if (toLake) {
        // outflow from the lake edge to the sea
        let best = -1, bd = 1e9;
        for (let i = 0; i < T.water.a.length; i++) if (mainLake.a[i]) {
          const x = i % (W + 1), y = (i / (W + 1)) | 0;
          const d = Math.min(x, y, W - x, H - y) + 4 * hash2(x, y, seed);
          if (d < bd) { bd = d; best = i; }
        }
        if (best >= 0) { const p2 = routeRiver(T, best, 'sea', seed + 1); if (p2) T.rivers.push(p2); }
      }
    }
    if (T.rivers.length) {
      const rv = CS(W, H);
      // the bed is a diamond two corners out from the course at every step: two tiles wide on the
      // straight, and round enough that its banks never turn more than 45 degrees
      const bed = [];
      for (let dy = -2; dy <= 2; dy++) for (let dx = -2; dx <= 2; dx++) if (Math.abs(dx) + Math.abs(dy) <= 2) bed.push([dx, dy]);
      for (const path of T.rivers) for (const p of path) {
        const x = p % (W + 1), y = (p / (W + 1)) | 0;
        for (const o of bed) cs1(rv, x + o[0], y + o[1], 1);
      }
      const allowR = CS(W, H);
      for (let y = 1; y < H; y++) for (let x = 1; x < W; x++) {
        let ok = cg(L, x, y);
        for (let dy = -1; dy <= 0 && ok; dy++) for (let dx = -1; dx <= 0; dx++) if (T.fpMask[(y + dy) * W + x + dx] >= 0) ok = 0;
        allowR.a[y * (W + 1) + x] = ok;
      }
      csAnd(rv, allowR); repair(rv, allowR);
      // the river ends in the sea: extend it across the coast
      for (const path of T.rivers) for (const p of path) { const x = p % (W + 1), y = (p / (W + 1)) | 0; if (!cg(L, x, y)) for (const o of SQ1) cs1(rv, x + o[0], y + o[1], 1); }
      repair(rv, null);
      csOr(T.water, rv);
    }
    classifyTris(T);
    computeFacings(T);
    T.snap2 = T.triK.slice();
    return T;
  }

  // Fit relief to uninterrupted ground between the planned routes and footprints.
  // An octagonal brush follows a short spine. Its width and bend distinguish ridges,
  // mesas, knolls and pools while all changes still go through the same wall rules.
  function shapeRegionInteriors(plan, T, owner, taken) {
    const R = Rng(hseed(plan.seed, 73));
    T.landforms = [];
    T.reliefAt = new Int32Array(NT).fill(-1);
    const altered = new Set();
    let lowland;
    for (const r of plan.regions) {
      if (r.kind === 'peak') continue;
      const mask = new Uint8Array(NT), level = new Uint8Array(NT);
      for (let i = 0; i < NT; i++) {
        if (T.tileK[i] !== TL.GROUND || T.tileT[i] !== r.tier || T.reliefAt[i] >= 0) continue;
        level[i] = 1;
        if (owner[i] === r.id && !taken[i] && !T.resv[i]) mask[i] = 1;
      }
      // A neighbouring cliff needs room for its wall and the terrace between
      // walls. A road on the same level needs only its existing walking space.
      const cliffDistance = distT(level, W, H);
      const area = mask.reduce((a, b) => a + b, 0);
      for (let n = 0; n < Math.ceil(area / 420); n++) {
        const clear = distT(mask, W, H);
        let centre = -1, best = -Infinity;
        for (let i = 0; i < NT; i++) {
          const score = clear[i] + hash2(i % W, Math.floor(i / W), plan.seed) * 0.75;
          if (clear[i] >= 8.25 && cliffDistance[i] >= 10.5 && score > best) { best = score; centre = i; }
        }
        if (centre < 0) break;
        const x = centre % W, y = Math.floor(centre / W);
        const basinChance = r.kind === 'hills' || r.kind === 'desert' ? 0.14 : 0.05;
        const basin = hash2(x, y, hseed(plan.seed, 748)) < basinChance;
        const wet = !basin && (r.kind === 'marsh' || r.kind === 'lake');
        const kind = basin ? 'basin' : wet ? 'pool' : r.kind === 'highland' ? 'ridge' : r.kind === 'desert' ? 'mesa' : 'knoll';
        const radius = Math.max(4, Math.min(kind === 'mesa' ? 9 : 7, Math.min(Math.floor((Math.min(clear[centre] - 2, cliffDistance[centre] - 4.5)) / 1.3), Math.floor(clear[centre] * R.f() * 0.25 + 3))));
        const length = R.int(7, kind === 'knoll' ? 13 : 22);
        const stamp = CS(W, H);
        stampOct(stamp, x, y, radius);
        // Follow the available ground. Each arm can turn by an eighth turn at a
        // time and narrows as it approaches a reserved crossing or another cliff.
        const roomAt = (cx, cy) => {
          if (cx < 0 || cy < 0 || cx >= W || cy >= H) return 0;
          const i = cy * W + cx;
          return Math.min(clear[i] - 2, cliffDistance[i] - 4.5);
        };
        // Choose a spine that fits its surroundings. An elongated ridge can
        // run diagonally along the coast or turn around a neighbouring shelf.
        let heading = 0, bestAxis = -Infinity;
        for (let d = 0; d < 4; d++) {
          const [dx, dy] = DIRS[d];
          const reach = roomAt(x + dx * 6, y + dy * 6) + roomAt(x - dx * 6, y - dy * 6) + R.f() * 4;
          if (reach > bestAxis) { bestAxis = reach; heading = d; }
        }
        for (const sign of [0, 4]) {
          let cx = x, cy = y, dir = (heading + sign) & 7;
          const budget = length * (0.5 + 0.5 * R.f());
          for (let k = 0; k < budget; k += 2) {
            let step = null;
            for (const turn of (k < 3 ? [0] : [-1, 0, 1])) {
              const d = (dir + turn + 8) & 7, [dx, dy] = DIRS[d];
              const nx = cx + 2 * dx, ny = cy + 2 * dy;
              const room = roomAt(nx, ny);
              const width = Math.min(radius + R.int(-1, 1), Math.floor(room / 1.25));
              if (width < 3) continue;
              const score = Math.min(roomAt(nx + dx * 2, ny + dy * 2), 14) + R.f() * 4 - Math.abs(turn) * 2;
              if (!step || score > step.score) step = { nx, ny, d, width, score };
            }
            if (!step) break;
            cx = step.nx; cy = step.ny; dir = step.d;
            stampOct(stamp, cx, cy, step.width);
          }
        }
        // Keep short cardinal landings at the centre for two accessible stairs.
        // Leave the ends and diagonal shoulders free to follow the spine.
        const alongX = heading === 0 || ((heading & 1) && roomAt(x + 4, y) > roomAt(x, y + 4));
        const reach = radius + length + 4;
        for (let along = -4; along <= 4; along++) for (let across = -reach; across <= reach; across++) {
          cs1(stamp, x + (alongX ? along : across), y + (alongX ? across : along), Math.abs(across) <= radius ? 1 : 0);
        }
        repair(stamp, null);
        const tier = basin ? r.tier - 1 : wet ? r.tier : r.tier + 1;
        const shelf = basin ? r.tier : tier;
        if (basin) {
          if (shelf === 1 && !lowland) {
            lowland = CS(W, H);
            chamferRect(lowland, 1, 1, W - 2, H - 2, [4, 4, 4, 4]);
          }
          const target = shelf === 1 ? lowland : T.toe[shelf];
          for (let i = 0; i < stamp.a.length; i++) if (stamp.a[i]) target.a[i] = 0;
        } else csOr(wet ? T.water : T.toe[shelf], stamp);
        if (!wet) for (let i = 0; i < NT; i++) if (tileN(stamp, i % W, Math.floor(i / W))) T.cutFix.push([i, r.id]);
        if (!wet) altered.add(shelf);
        const margin = morph(stamp, octOffsets(4), false);
        for (let i = 0; i < NT; i++) if (tileN(margin, i % W, Math.floor(i / W))) {
          mask[i] = 0;
          if (!wet && !T.resv[i]) T.resv[i] = 2;
          if (!wet) T.reliefAt[i] = centre;
        }
        T.landforms.push({ kind, region: r.id, tile: centre, tier, radius, length });
      }
    }
    if (lowland) {
      // Only the inland rim needs a cliff. The outer coast stays at sea level's edge.
      repair(lowland, null);
      const crest = settle(lowland);
      T.toe[1] = csCopy(T.coast); T.crest[1] = csCopy(T.coast);
      for (let y = 2; y < H - 2; y++) for (let x = 2; x < W - 2; x++) {
        const i = y * (W + 1) + x;
        if (!T.coast.a[i] || T.reliefAt[y * W + x] < 0) continue;
        T.toe[1].a[i] = lowland.a[i]; T.crest[1].a[i] = crest.a[i];
      }
      altered.delete(1);
    }
    for (const tier of [...altered].sort((a, b) => a - b)) {
      const toe = T.toe[tier], allow = morph(T.crest[tier - 1], SQ1, true);
      csAnd(toe, allow); repair(toe, allow); T.crest[tier] = settle(toe);
    }
    classifyTris(T);
  }

  // Repair of the region cut: tiles of other regions on a link's crossing are handed, three tiles
  // wide, to the linked region the crossing leaves from or arrives in on the same tier.
  function handOver(T, pre, l, res) {
    const mine = v => pre[v] === l.a || pre[v] === l.b;
    const seq = res.tiles, give = [];
    for (let n = 0; n < seq.length; n++) {
      if (mine(seq[n])) continue;
      let o = -1, bd = 1e9;
      for (let m = 0; m < seq.length; m++) if (mine(seq[m]) && T.tileT[seq[m]] === T.tileT[seq[n]] && Math.abs(m - n) < bd) { bd = Math.abs(m - n); o = pre[seq[m]]; }
      if (o < 0) for (let m = 0; m < seq.length; m++) if (mine(seq[m]) && Math.abs(m - n) < bd) { bd = Math.abs(m - n); o = pre[seq[m]]; }
      give.push([seq[n], o]);
    }
    const gm = new Map(give);
    const endOwner = i => mine(i) ? pre[i] : gm.has(i) ? gm.get(i) : -1;
    for (const m of res.moves) { const o = endOwner(m.to) >= 0 ? endOwner(m.to) : endOwner(m.from); for (const i of m.tiles) give.push([i, o]); }
    const wide = [];
    for (const [i, o] of give) {
      const x = i % W, y = (i / W) | 0;
      for (const d of SQ1) { const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue; const j = ny * W + nx; if (!mine(j) && pre[j] === pre[i] && T.tileT[j] === T.tileT[i]) wide.push([j, o]); }
    }
    for (const [i, o] of give.concat(wide)) if (o >= 0) { pre[i] = o; T.cutFix.push([i, o]); }
  }
  // A piece of shelf too thin to have ground on top is all wall; it is taken out.
  function dropTopless(T, t) {
    for (const c of components(T.toe[t])) if (!c.some(p => T.crest[t].a[p])) for (const p of c) T.toe[t].a[p] = 0;
  }
  // Shelves above tier t are rebuilt to sit inside the crest below them, as when first built.
  function reshelf(T, t) {
    for (let u = t; u <= PLAN_MAXT; u++) {
      if (u > t) { const allow = morph(T.crest[u - 1], u === 2 ? octOffsets(2) : SQ1, true); csAnd(T.toe[u], allow); repair(T.toe[u], allow); removeSmall(T.toe[u], 14); }
      const cr = settle(T.toe[u]);
      T.crest[u] = cr; dropTopless(T, u);
    }
  }
  // A planned link must be able to climb between its two regions. Stairs need a straight face, so
  // where the shared border is a diagonal cliff with no straight face, a stepped notch is cut into
  // the higher shelf: a face square to one axis, a short run along the diagonal, and a face square
  // to the other axis, every turn 45 degrees.
  function squareCrossings(plan, T) {
    const landings = [...plan.under.entrances, ...plan.sky.entrances];
    const K = 6, M = 2, J = Math.ceil((K + M) / 2) + 1;
    const pre = cutRegions(plan, T);
    makeWorldGrid(T); T.regionOf = pre; T.fpMask = null; T.resv = null;
    const anchors = plan.regions.map(r => anchorOf(T, pre, r));
    const cuts = [];
    for (const l of plan.links) {
      const ra = plan.regions[l.a], rb = plan.regions[l.b];
      const lo = Math.min(ra.tier, rb.tier), hi = Math.max(ra.tier, rb.tier);
      if (lo === hi) continue;
      const A = anchors[l.a], B = anchors[l.b]; if (A < 0 || B < 0) continue;
      if (route(T, A, B, v => (pre[v] === l.a || pre[v] === l.b) ? 1 : Infinity)) continue;
      const mx = (A % W + B % W) / 2, my = (((A / W) | 0) + ((B / W) | 0)) / 2;
      const ownAt = (x, y) => (x < 0 || y < 0 || x >= W || y >= H) ? -1 : pre[y * W + x];
      for (let t = lo + 1; t <= hi; t++) {
        const S = T.toe[t]; let best = null, bs = -1e9;
        for (let y = J + 2; y < H - J - 2; y++) for (let x = J + 2; x < W - J - 2; x++) {
          if (!cg(S, x, y)) continue;
          for (const sx of [1, -1]) for (const sy of [1, -1]) {
            if (cg(S, x + sx, y) || cg(S, x, y + sy)) continue;
            // the edge runs on this diagonal, give or take half a step, for the whole stretch
            let lo2 = 1e9, hi2 = -1e9;
            for (let j = -J; j <= J; j++) {
              const px = x + j * sx, py = y - j * sy; let e = -1e9;
              for (let k = -3; k <= 3; k++) for (const o of [0, 1]) { const qx = px + k * sx + o * sx, qy = py + k * sy; if (cg(S, qx, qy)) e = Math.max(e, sx * qx + sy * qy); }
              lo2 = Math.min(lo2, e); hi2 = Math.max(hi2, e);
            }
            if (hi2 - lo2 > 2 || lo2 < -1e8) continue;
            const c0 = hi2;
            // low side and high side of this stretch must belong to the two linked regions
            const lowO = ownAt(x + 3 * sx, y + 3 * sy), highO = ownAt(x - 4 * sx, y - 4 * sy);
            if (!((lowO === l.a || lowO === l.b) && (highO === l.a || highO === l.b))) continue;
            if (landings.some(e => e.tier >= t && Math.hypot(e.x - x, e.y - y) < K + M + 4 + 3 * (e.tier - t))) continue;
            const sc = -Math.hypot(x - mx, y - my);
            if (sc > bs) { bs = sc; best = { x, y, sx, sy, c0 }; }
          }
        }
        if (best) cuts.push(Object.assign(best, { t }));
      }
    }
    if (!cuts.length) return;
    T.notches = cuts;
    const tmin = Math.min(...cuts.map(c => c.t));
    for (const c of cuts) {
      const { sx, sy } = c, h = (K + M) / 2;
      const c0 = c.c0, x1 = c.x - h * sx, y1 = sy * (c0 - sx * x1);
      for (let u = c.t; u <= PLAN_MAXT; u++) {
        const S = T.toe[u];
        for (let y = 0; y < S.ch; y++) for (let x = 0; x < S.cw; x++) {
          if (!S.a[y * S.cw + x]) continue;
          const sv = sx * x + sy * y;
          if (sv > c0 - K && sv <= c0 + 1 && sx * x > sx * x1 && sy * y > sy * y1 - K - M) S.a[y * S.cw + x] = 0;
        }
      }
    }
    for (let u = tmin; u <= PLAN_MAXT; u++) { const allow = u === 2 ? morph(T.crest[1], octOffsets(2), true) : morph(T.crest[u - 1], SQ1, true); repair(T.toe[u], allow); }
    reshelf(T, tmin);
    classifyTris(T);
  }

  function tierAtC(T, x, y) { for (let t = PLAN_MAXT; t >= 1; t--) if (cg(T.toe[t], x, y)) return t; return 0; }

  // Per-triangle kind, tier; per-tile kind, tier.
  function classifyTris(T) {
    const n = NT * 4;
    T.triK = T.triK || new Uint8Array(n); T.triT = T.triT || new Int8Array(n);
    T.tileK = T.tileK || new Uint8Array(NT); T.tileT = T.tileT || new Int8Array(NT);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) for (let k = 0; k < 4; k++) {
      const j = (y * W + x) * 4 + k;
      let t = 0; for (let s = PLAN_MAXT; s >= 1; s--) if (triIn(T.toe[s], x, y, k)) { t = s; break; }
      let kind;
      if (t === 0) kind = triIn(T.coast, x, y, k) ? TK.GROUND : TK.SEA;
      else if (!triIn(T.crest[t], x, y, k)) kind = TK.WALL;
      else kind = TK.GROUND;
      if (triIn(T.water, x, y, k) && t > 0) kind = kind === TK.WALL ? TK.FALL : TK.WATER;
      T.triK[j] = kind; T.triT[j] = t;
    }
    for (let i = 0; i < NT; i++) setTile(T, i);
  }
  function setTile(T, i) {
    const b = i * 4, k = [T.triK[b], T.triK[b + 1], T.triK[b + 2], T.triK[b + 3]], t = T.triT[b];
    const same = T.triT[b + 1] === t && T.triT[b + 2] === t && T.triT[b + 3] === t;
    let K = TL.MIXED, tt = -1;
    if (k.every(v => v === TK.SEA)) K = TL.SEA;
    else if (same && k.every(v => v === TK.GROUND)) { K = TL.GROUND; tt = t; }
    else if (same && k.every(v => v === TK.WALL)) { K = TL.WALL; tt = t; }
    else if (same && k.every(v => v === TK.WATER)) { K = TL.WATER; tt = t; }
    else if (k.every(v => v === TK.STAIR)) K = TL.STAIR;
    else if (k.every(v => v === TK.BRIDGE)) K = TL.BRIDGE;
    else if (k.every(v => v === TK.DOOR)) K = TL.DOOR;
    else {
      // mixed: region tier from its non-wall triangles when they agree
      let tv = -1, ok = true;
      for (let q = 0; q < 4; q++) if (k[q] === TK.GROUND || k[q] === TK.WATER) { if (tv < 0) tv = T.triT[b + q]; else if (tv !== T.triT[b + q]) ok = false; }
      tt = ok ? tv : -1;
    }
    if (K === TL.STAIR || K === TL.BRIDGE || K === TL.DOOR) tt = T.tileT[i];
    T.tileK[i] = K; T.tileT[i] = tt;
  }

  // Facing of each wall triangle: the direction in which the toe is left soonest.
  // Closed outlines of a corner set through tile corners (doubled coordinates, tile centres odd),
  // wound with the inside to the right of travel; collinear steps are merged into edges.
  function outlinesOf(S) {
    const W = S.w, H = S.h;
    const inn = (x, y, k) => x >= 0 && y >= 0 && x < W && y < H && triIn(S, x, y, k);
    const out = new Map(), seg = (a, b) => { const k = a[0] + ',' + a[1]; if (out.has(k)) out.get(k).push(b); else out.set(k, [b]); };
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const n = tileN(S, x, y);
      if (n < 3 || (n === 4 && x > 0 && x+1 < W && y > 0 && y+1 < H &&
          tileN(S,x-1,y)===4 && tileN(S,x+1,y)===4 && tileN(S,x,y-1)===4 && tileN(S,x,y+1)===4)) continue;
      for (let k = 0; k < 4; k++) {
        if (!inn(x, y, k)) continue;
        const c = [2 * x + 1, 2 * y + 1], v = [[2 * x, 2 * y], [2 * x + 2, 2 * y], [2 * x + 2, 2 * y + 2], [2 * x, 2 * y + 2]], a = v[k], b = v[(k + 1) & 3];
        const nb = k === 0 ? [x, y - 1, 2] : k === 1 ? [x + 1, y, 3] : k === 2 ? [x, y + 1, 0] : [x - 1, y, 1];
        if (!inn(nb[0], nb[1], nb[2])) seg(a, b);
        if (!inn(x, y, (k + 1) & 3)) seg(b, c);
        if (!inn(x, y, (k + 3) & 3)) seg(c, a);
      }
    }
    const dirOf = (dx, dy) => DIRS.findIndex(d => d[0] === Math.sign(dx) && d[1] === Math.sign(dy));
    const loops = [];
    while (out.size) {
      const k0 = out.keys().next().value; let cur = k0.split(',').map(Number); const pts = [cur];
      for (let g = 0; g < 1e6; g++) {
        const kk = cur[0] + ',' + cur[1], l = out.get(kk); if (!l) break;
        const nx = l.pop(); if (!l.length) out.delete(kk);
        if (nx[0] === pts[0][0] && nx[1] === pts[0][1]) break;
        pts.push(nx); cur = nx;
      }
      const n = pts.length, vs = [];
      for (let i = 0; i < n; i++) { const p = pts[(i + n - 1) % n], q = pts[i], r = pts[(i + 1) % n]; if (dirOf(q[0] - p[0], q[1] - p[1]) !== dirOf(r[0] - q[0], r[1] - q[1])) vs.push(q); }
      if (vs.length >= 3) loops.push(vs);
    }
    return loops.map(vs => vs.map((p, i) => { const q = vs[(i + 1) % vs.length], d = dirOf(q[0] - p[0], q[1] - p[1]); return { p, q, d, f: (d + 6) & 7 }; }));
  }
  // The face of a toe edge: its toe edge, the crest edge pulled in by its depth, and the two mitre
  // lines joining their ends, toe corner to crest corner. Every wall triangle inside it faces the same way.
  function faceQuads(T, t, unmatched) {
    const TO = outlinesOf(T.toe[t]), CR = outlinesOf(T.crest[t]), used = new Set(), quads = [];
    const shiftOf = (te, ce) => { const [dx, dy] = DIRS[te.d]; return dx === 0 ? (ce.p[0] - te.p[0]) / 2 : (ce.p[1] + (te.p[0] - ce.p[0]) * dy / dx - te.p[1]) / 2; };
    const wantS = f => f === 0 ? -1 : f === 4 ? 1 : (f >= 1 && f <= 3) ? -2 : 1;
    for (const te of TO) {
      let best = null;
      CR.forEach((ce, ci) => {
        if (used.has(ci) || ce.length !== te.length) return;
        for (let rot = 0; rot < ce.length; rot++) {
          let ok = true;
          for (let i = 0; i < te.length && ok; i++) { const c = ce[(i + rot) % ce.length]; if (c.d !== te[i].d || Math.abs(shiftOf(te[i], c) - wantS(te[i].f)) > 1e-6) ok = false; }
          if (ok) { best = { ci, rot }; return; }
        }
      });
      if (!best) { unmatched?.push(te); continue; }
      used.add(best.ci); const ce = CR[best.ci], n = te.length;
      for (let i = 0; i < n; i++) {
        const c0 = ce[(i + best.rot) % n], c1 = ce[(i + 1 + best.rot) % n];
        const poly = [te[i].p, te[i].q, c1.p, c0.p].map(p => [p[0] / 2, p[1] / 2]);
        let x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9; for (const q of poly) { x0 = Math.min(x0, q[0]); y0 = Math.min(y0, q[1]); x1 = Math.max(x1, q[0]); y1 = Math.max(y1, q[1]); }
        quads.push({ f: te[i].f, poly, x0, y0, x1, y1 });
      }
    }
    return quads;
  }
  function inQuad(px, py, q) {
    if (px < q.x0 || px > q.x1 || py < q.y0 || py > q.y1) return false;
    let c = false; const poly = q.poly;
    for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) { const [xi, yi] = poly[i], [xj, yj] = poly[j]; if ((yi > py) !== (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi) c = !c; }
    return c;
  }
  function computeFacings(T) {
    T.triF = new Int8Array(NT * 4).fill(-1); const quadsOf = [];
    const cen = [[0.5, 0.2], [0.8, 0.5], [0.5, 0.8], [0.2, 0.5]];
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) for (let k = 0; k < 4; k++) {
      const j = (y * W + x) * 4 + k, kind = T.triK[j];
      if (kind !== TK.WALL && kind !== TK.FALL) continue;
      const t = T.triT[j], px = x + cen[k][0], py = y + cen[k][1];
      if (t >= 1) { const qs = quadsOf[t] || (quadsOf[t] = faceQuads(T, t)); const q = qs.find(q => inQuad(px, py, q)); if (q) { T.triF[j] = q.f; continue; } }
      let best = -1, bs = 1e9;
      for (let d = 0; d < 8; d++) {
        const len = Math.hypot(DIRS[d][0], DIRS[d][1]), ux = DIRS[d][0] / len, uy = DIRS[d][1] / len;
        for (let s = 0.1; s < 3.2 && s < bs; s += 0.1) if (!ptIn(T.toe[t], px + ux * s, py + uy * s)) { if (s < bs) { bs = s; best = d; } break; }
      }
      T.triF[j] = best;
    }
  }

  function findRect(T, owner, r, sizes, tier, avoid) {
    const ok = new Uint8Array(NT);
    for (let i = 0; i < NT; i++) ok[i] = owner[i] === r.id && T.tileK[i] === TL.GROUND && (tier < 0 || T.tileT[i] === tier) && (!avoid || !avoid[i]) && (!T.resv || T.resv[i] !== 2) ? 1 : 0;
    const D = distT(ok, W, H);
    const sat = new Int32Array((W + 1) * (H + 1));
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) sat[(y + 1) * (W + 1) + x + 1] = ok[y * W + x] + sat[y * (W + 1) + x + 1] + sat[(y + 1) * (W + 1) + x] - sat[y * (W + 1) + x];
    const sum = (x0, y0, x1, y1) => sat[y1 * (W + 1) + x1] - sat[y0 * (W + 1) + x1] - sat[y1 * (W + 1) + x0] + sat[y0 * (W + 1) + x0];
    for (const [w, h] of sizes) {
      let best = null, bs = -1e9;
      for (let y = 1; y + h + 1 < H; y++) for (let x = 1; x + w + 1 < W; x++) {
        if (sum(x - 1, y, x + w + 1, y + h + 2) !== (w + 2) * (h + 2)) continue; // ground at the sides and two rows in front; the back may stand against a wall
        const c = D[(y + (h >> 1)) * W + x + (w >> 1)];
        const s = Math.min(c, 12) - 0.12 * Math.hypot(x + w / 2 - r.x, y + h / 2 - r.y);
        if (s > bs) { bs = s; best = { x, y, w, h }; }
      }
      if (best) return best;
    }
    return null;
  }

  function riverSource(T, owner, r, R) {
    const cands = [];
    for (let y = 2; y < H - 1; y++) for (let x = 2; x < W - 1; x++) {
      const i = y * W + x;
      if (owner[i] !== r.id || T.tileK[i] !== TL.GROUND || T.tileT[i] !== r.tier) continue;
      if (T.fpMask && T.fpMask[i] >= 0) continue;
      const d = Math.hypot(x - r.x, y - r.y); if (d > 14) continue;
      cands.push(y * (W + 1) + x);
    }
    return cands.length ? R.pick(cands) : -1;
  }
  function routeRiver(T, src, target, seed, lake) {
    const NC = (W + 1) * (H + 1), dist = new Float64Array(NC).fill(Infinity), prev = new Int32Array(NC).fill(-1);
    const hp = Heap(); dist[src] = 0; hp.push(0, src);
    const ns = hseed(seed, 77);
    const blocked = (x, y) => {
      for (let dy = -2; dy <= 1; dy++) for (let dx = -2; dx <= 1; dx++) {
        const tx = x + dx, ty = y + dy; if (tx < 0 || ty < 0 || tx >= W || ty >= H) continue;
        if (T.fpMask[ty * W + tx] >= 0 || T.resv[ty * W + tx] === 2) return true;
      }
      return false;
    };
    const isT = (x, y) => target === 'sea' ? !cg(T.coast, x, y) : (cg(lake, x, y) && !(Math.abs(x - src % (W + 1)) + Math.abs(y - ((src / (W + 1)) | 0)) < 6));
    while (hp.size()) {
      const [d, p] = hp.pop(); if (d > dist[p]) continue;
      const x = p % (W + 1), y = (p / (W + 1)) | 0;
      if (p !== src && isT(x, y)) {
        const path = []; for (let q = p; q >= 0; q = prev[q]) path.push(q); return path.reverse();
      }
      const tp = tierAtC(T, x, y);
      for (const dd of DIRS) {
        const nx = x + dd[0], ny = y + dd[1];
        if (nx < 1 || ny < 1 || nx >= W || ny >= H) continue;
        const tq = tierAtC(T, nx, ny); if (tq > tp) continue;
        if (blocked(nx, ny)) continue;
        const wall = tq > 0 && !cg(T.crest[tq], nx, ny);
        const tl = Math.min(H - 1, ny) * W + Math.min(W - 1, nx);
        // the river keeps off the foot of the cliff above it, so ground is left on both banks for a bridge
        let foot = false;
        for (let oy = -3; oy <= 3 && !foot; oy++) for (let ox = -3; ox <= 3; ox++) { const fx = nx + ox, fy = ny + oy; if (fx >= 0 && fy >= 0 && fx <= W && fy <= H && tierAtC(T, fx, fy) > tq) { foot = true; break; } }
        const c = (dd[0] && dd[1] ? 1.414 : 1) * (1 + 4 * fbm(nx * 0.09, ny * 0.09, ns, 2) + (wall ? 2 : 0) + (foot && !wall ? 3 : 0) + (T.resv[tl] === 1 ? 6 : 0));
        const q = ny * (W + 1) + nx;
        if (d + c < dist[q]) { dist[q] = d + c; prev[q] = p; hp.push(d + c, q); }
      }
    }
    return null;
  }

  // ======================================================= 3 REGIONS & LINKS
  function cutRegions(plan, T) {
    const owner = new Int16Array(NT).fill(-1);
    const isFlat = i => T.tileT[i] >= 0 && (T.tileK[i] === TL.GROUND || T.tileK[i] === TL.WATER || T.tileK[i] === TL.MIXED);
    const seen = new Uint8Array(NT), comps = [];
    for (let i = 0; i < NT; i++) {
      if (!isFlat(i) || seen[i]) continue;
      const list = [i], t = T.tileT[i]; seen[i] = 1;
      for (let h = 0; h < list.length; h++) {
        const p = list[h], x = p % W, y = (p / W) | 0;
        for (const d of C4) {
          const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
          const q = ny * W + nx; if (!seen[q] && isFlat(q) && T.tileT[q] === t) { seen[q] = 1; list.push(q); }
        }
      }
      comps.push(list);
    }
    // A tile keeps its provisional owner when that region spans the tile's tier. A tile lower
    // than its owner's plan (beach or terrace) stays with it unless a region that spans the tier
    // owns flat ground within 4 tiles; a tile higher than its owner's plan goes to the nearest
    // region that spans its tier.
    const spans = (id, t) => { const r = plan.regions[id]; return t >= r.tier && t <= r.top; };
    const near = new Int16Array(NT).fill(-1), nd = new Int16Array(NT).fill(9999), q = [];
    for (let i = 0; i < NT; i++) if (isFlat(i) && spans(T.prov[i], T.tileT[i])) { near[i] = T.prov[i]; nd[i] = 0; q.push(i); }
    for (let h = 0; h < q.length; h++) {
      const u = q[h], x = u % W, y = (u / W) | 0;
      for (const d of C4) {
        const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
        const v = ny * W + nx; if (!isFlat(v) || T.tileT[v] !== T.tileT[u] || nd[v] <= nd[u] + 1) continue;
        nd[v] = nd[u] + 1; near[v] = near[u]; q.push(v);
      }
    }
    for (let i = 0; i < NT; i++) {
      if (!isFlat(i)) continue;
      const p = T.prov[i], t = T.tileT[i], r = plan.regions[p];
      if (spans(p, t)) owner[i] = p;
      else if (t < r.tier) owner[i] = near[i] >= 0 && nd[i] <= 4 ? near[i] : p;
      else owner[i] = near[i] >= 0 ? near[i] : p;
    }
    for (const list of comps) {
      const area = list.length;
      const counts = new Map();
      for (const u of list) counts.set(owner[u], (counts.get(owner[u]) || 0) + 1);
      if (counts.size < 2) continue;
      const [dominant, share] = [...counts].sort((a, b) => b[1] - a[1])[0];
      if (area > NT / plan.n / 4 || share < 0.8 * area) continue;
      const holdsSite = list.some(u => {
        const r = plan.regions[owner[u]];
        return owner[u] !== dominant && Math.hypot(u % W - r.x, Math.floor(u / W) - r.y) < 8;
      });
      if (!holdsSite) for (const u of list) owner[u] = dominant;
    }
    // walls and the rest take the owner of the higher neighbouring ground
    for (let pass = 0; pass < 6; pass++) {
      for (let i = 0; i < NT; i++) {
        if (owner[i] >= 0 || T.tileK[i] === TL.SEA) continue;
        const x = i % W, y = (i / W) | 0; let best = -1, bt = -1;
        for (const d of DIRS) {
          const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
          const q = ny * W + nx; if (owner[q] >= 0 && isFlat(q) && T.tileT[q] > bt) { bt = T.tileT[q]; best = owner[q]; }
        }
        if (best < 0) for (const d of DIRS) {
          const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
          if (owner[ny * W + nx] >= 0) { best = owner[ny * W + nx]; break; }
        }
        if (best >= 0) owner[i] = best;
      }
    }
    for (let i = 0; i < NT; i++) if (owner[i] < 0 && T.tileK[i] !== TL.SEA) owner[i] = T.prov[i];
    if (T.cutFix) for (const [i, o] of T.cutFix) owner[i] = o;
    return owner;
  }

  // Keep the main body of each mainland region. Cliffs can leave small
  // fragments across a rival region; assign these from the adjoining mainland.
  function joinRegionFragments(owner, n) {
    const seen = new Uint8Array(NT), largest = Array.from({length: n}, () => []);
    function neighbours(u, visit) {
      const x = u % W;
      if (x > 0) visit(u - 1);
      if (x < W - 1) visit(u + 1);
      if (u >= W) visit(u - W);
      if (u + W < NT) visit(u + W);
    }
    for (let u = 0; u < NT; u++) {
      const r = owner[u];
      if (seen[u] || r < 0) continue;
      const piece = [u];
      seen[u] = 1;
      for (let h = 0; h < piece.length; h++) neighbours(piece[h], v => {
        if (owner[v] === r && !seen[v]) { seen[v] = 1; piece.push(v); }
      });
      if (piece.length > largest[r].length) largest[r] = piece;
    }
    seen.fill(0);
    const queue = [];
    for (const piece of largest) for (const u of piece) { seen[u] = 1; queue.push(u); }
    for (let h = 0; h < queue.length; h++) {
      const u = queue[h];
      neighbours(u, v => {
        if (seen[v] || owner[v] < 0) return;
        owner[v] = owner[u]; seen[v] = 1; queue.push(v);
      });
    }
  }

  // Walking rules shared by routing and the progression check.
  function makeWorldGrid(T) {
    T.axis = new Int8Array(NT); T.low = new Int8Array(NT); T.high = new Int8Array(NT); T.grp = new Int32Array(NT).fill(-1);
    T.block = new Uint8Array(NT); T.gateAt = new Int16Array(NT).fill(-1);
    T.path = new Uint8Array(NT);
    T.trails = [];
    T.nGrp = 0;
  }
  function walkable(T, i) { const k = T.tileK[i]; return (k === TL.GROUND || k === TL.STAIR || k === TL.BRIDGE) && !T.block[i]; }
  function canStep(T, u, v, dx, dy, open) {
    const okV = walkable(T, v) || (T.gateAt[v] >= 0 && open && open(T.gateAt[v]) && T.tileK[v] !== TL.WALL);
    if (!okV) return false;
    const ku = T.tileK[u], kv = T.tileK[v];
    if (ku === TL.GROUND && kv === TL.GROUND) {
      if (T.tileT[u] !== T.tileT[v]) return false;
      if (dx && dy) {
        const a = u + dx, b = u + dy * W;
        if (!(walkable(T, a) && walkable(T, b) && T.tileK[a] === TL.GROUND && T.tileK[b] === TL.GROUND && T.tileT[a] === T.tileT[u] && T.tileT[b] === T.tileT[u])) return false;
      }
      return true;
    }
    if (dx && dy) return false;
    const spec = k => k === TL.STAIR || k === TL.BRIDGE;
    const along = i => T.axis[i] === 1 ? dx === 0 : dy === 0;
    if (spec(ku) && spec(kv)) return T.grp[u] === T.grp[v];
    if (spec(ku)) return kv === TL.GROUND && along(u) && (T.tileT[v] === T.low[u] || T.tileT[v] === T.high[u]);
    if (spec(kv)) return ku === TL.GROUND && along(v) && (T.tileT[u] === T.low[v] || T.tileT[u] === T.high[v]);
    return false;
  }
  const isGround = (T, i) => T.tileK[i] === TL.GROUND && !T.block[i];
  // Crossing a wall in a straight line, two tiles wide: a flight of stairs to be carved.
  function tryStair(T, u, d) {
    const [dx, dy] = C4[d], ux = u % W, uy = (u / W) | 0, t = T.tileT[u];
    const px = dx ? 0 : 1, py = dx ? 1 : 0;
    for (const t2 of [t + 1, t - 1]) {
      if (t2 < 0) continue;
      const up = t2 > t, L = up ? (dy === -1 ? 2 : 1) : (dy === 1 ? 2 : 1), wt = up ? t2 : t;
      const tiles = []; let ok = true;
      for (let s = 0; s < 2 && ok; s++) {
        const sx = ux + px * s, sy = uy + py * s;
        const ex = sx + dx * (L + 1), ey = sy + dy * (L + 1);
        if (ex < 0 || ey < 0 || ex >= W || ey >= H || sx >= W || sy >= H) { ok = false; break; }
        const si = sy * W + sx, ei = ey * W + ex;
        if (!isGround(T, si) || T.tileT[si] !== t || !isGround(T, ei) || T.tileT[ei] !== t2) { ok = false; break; }
        for (let k = 1; k <= L; k++) {
          const wi = (sy + dy * k) * W + sx + dx * k;
          if (T.tileK[wi] !== TL.WALL || T.tileT[wi] !== wt) { ok = false; break; }
          tiles.push(wi);
        }
        // the face continues on both sides, so the flight sits in a straight wall
        if (ok && (s === 0 || s === 1)) {
          const ox = sx + (s === 0 ? -px : px), oy = sy + (s === 0 ? -py : py), wi = (oy + dy) * W + ox + dx;
          if (ox < 0 || oy < 0 || ox >= W || oy >= H || T.tileK[wi] !== TL.WALL) ok = false;
        }
      }
      if (ok) return { kind: 'stair', end: (uy + dy * (L + 1)) * W + ux + dx * (L + 1), tiles, axis: dx ? 2 : 1, low: Math.min(t, t2), high: Math.max(t, t2), cost: 8 + 2 * L };
    }
    return null;
  }
  // A bridge deck may cover open water and the water's edge: any tile whose triangles are water or
  // ground of one tier, with at least one water triangle.
  function deckable(T, i, t) {
    const k = T.tileK[i];
    if (k === TL.WATER) return T.tileT[i] === t;
    if (k !== TL.MIXED || T.block[i]) return false;
    let water = false;
    for (let q = 0; q < 4; q++) { const kk = T.triK[i * 4 + q]; if (T.triT[i * 4 + q] !== t || (kk !== TK.WATER && kk !== TK.GROUND)) return false; if (kk === TK.WATER) water = true; }
    return water;
  }
  // Crossing water in a straight line, two tiles wide. The deck may also run over bank tiles, so a
  // river that runs on the diagonal can still be bridged square-on.
  function tryBridge(T, u, d) {
    const [dx, dy] = C4[d], ux = u % W, uy = (u / W) | 0, t = T.tileT[u];
    const px = dx ? 0 : 1, py = dx ? 1 : 0;
    const at = (s, k) => { const x = ux + px * s + dx * k, y = uy + py * s + dy * k; return x < 0 || y < 0 || x >= W || y >= H ? -1 : y * W + x; };
    const bank = i => i >= 0 && isGround(T, i) && T.tileT[i] === t;
    if (!bank(at(0, 0)) || !bank(at(1, 0))) return null;
    if (!(deckable(T, at(0, 1), t) || deckable(T, at(1, 1), t))) return null; // starts at the water's edge
    const wet = [false, false];
    for (let L = 1; L <= 7; L++) {
      for (let s = 0; s < 2; s++) { const i = at(s, L); if (i < 0 || !(deckable(T, i, t) || bank(i))) return null; if (deckable(T, i, t)) wet[s] = true; }
      if (!wet[0] || !wet[1]) continue;
      const e0 = at(0, L + 1), e1 = at(1, L + 1);
      if (!bank(e0) || !bank(e1)) continue;
      const tiles = [];
      for (let s = 0; s < 2; s++) for (let k = 1; k <= L; k++) tiles.push(at(s, k));
      return { kind: 'bridge', end: e0, tiles, axis: dx ? 2 : 1, low: t, high: t, cost: 6 + 2 * L };
    }
    return null;
  }

  function route(T, from, to, costFn) {
    const regionOf = T.regionOf;
    const dist = new Float64Array(NT).fill(Infinity), prev = new Int32Array(NT).fill(-1), mv = new Array(NT);
    const hp = Heap(); dist[from] = 0; hp.push(0, from);
    while (hp.size()) {
      const [d, u] = hp.pop(); if (d > dist[u]) continue;
      if (u === to) break;
      const ux = u % W, uy = (u / W) | 0;
      for (const dd of DIRS) {
        const nx = ux + dd[0], ny = uy + dd[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
        const v = ny * W + nx;
        if (!canStep(T, u, v, dd[0], dd[1], null)) continue;
        if (dd[0] && dd[1] && regionOf) { const ro = regionOf[u]; if (regionOf[v] !== ro || regionOf[u + dd[0]] !== ro || regionOf[u + dd[1] * W] !== ro) continue; }
        const c = costFn(v) * (dd[0] && dd[1] ? 1.414 : 1);
        if (!isFinite(c)) continue;
        if (d + c < dist[v]) { dist[v] = d + c; prev[v] = u; mv[v] = null; hp.push(d + c, v); }
      }
      if (T.tileK[u] !== TL.GROUND) continue;
      for (let k = 0; k < 4; k++) for (const m of [tryStair(T, u, k), tryBridge(T, u, k)]) {
        if (!m) continue;
        const v = m.end, c = m.cost + costFn(v);
        // a flight or deck is used only where every tile of it may be walked
        if (!isFinite(c) || m.tiles.some(i => !isFinite(costFn(i)))) continue;
        if (d + c < dist[v]) { dist[v] = d + c; prev[v] = u; mv[v] = m; hp.push(d + c, v); }
      }
    }
    if (!isFinite(dist[to])) return null;
    const tiles = [], moves = [], side = [];
    for (let v = to; v >= 0; v = prev[v]) {
      const u = prev[v];
      if (u >= 0 && !mv[v]) { const dx = v % W - u % W, dy = ((v / W) | 0) - ((u / W) | 0); if (dx && dy) side.push(u + dx, u + dy * W); }
      tiles.push(v);
      if (mv[v]) { moves.push(Object.assign({ from: prev[v], to: v }, mv[v])); const col0 = mv[v].tiles.slice(0, mv[v].tiles.length / 2); for (let q = col0.length - 1; q >= 0; q--) tiles.push(col0[q]); }
      if (v === from) break;
    }
    return { tiles: tiles.reverse(), moves, side };
  }
  function markTrail(T, tiles, clearance = []) {
    if (!tiles.length) return;
    T.trails.push(tiles);
    for (const i of tiles) T.path[i] = 1;
    for (const i of clearance) T.path[i] = 1;
  }
  function carve(T, m) {
    if (m.tiles.some(i => T.grp[i] >= 0)) return; // already carved
    const g = T.nGrp++;
    for (const i of m.tiles) {
      for (let k = 0; k < 4; k++) T.triK[i * 4 + k] = m.kind === 'stair' ? TK.STAIR : TK.BRIDGE;
      T.tileK[i] = m.kind === 'stair' ? TL.STAIR : TL.BRIDGE;
      T.tileT[i] = m.low; T.axis[i] = m.axis; T.low[i] = m.low; T.high[i] = m.high; T.grp[i] = g;
    }
  }
  function anchorOf(T, owner, r) {
    const m = new Uint8Array(NT); for (let i = 0; i < NT; i++) m[i] = T.tileK[i] === TL.GROUND && !T.block[i] ? 1 : 0;
    const D = distT(m, W, H);
    // the anchor sits in the region's largest stretch of walkable ground on its own tier
    const comp = new Int32Array(NT).fill(-1), size = [];
    for (let i = 0; i < NT; i++) {
      if (comp[i] >= 0 || owner[i] !== r.id || !m[i] || T.tileT[i] !== r.tier) continue;
      const id = size.length, list = [i]; comp[i] = id;
      for (let h = 0; h < list.length; h++) {
        const u = list[h], x = u % W, y = (u / W) | 0;
        for (const d of C4) { const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue; const v = ny * W + nx; if (comp[v] < 0 && owner[v] === r.id && m[v] && T.tileT[v] === r.tier) { comp[v] = id; list.push(v); } }
      }
      size.push(list.length);
    }
    const big = size.length ? size.indexOf(Math.max(...size)) : -1;
    let best = -1, bs = -1e9;
    for (const pass of [0, 1]) {
      for (let i = 0; i < NT; i++) {
        if (owner[i] !== r.id || !m[i] || (T.fpMask && T.fpMask[i] >= 0)) continue;
        if (pass === 0 && comp[i] !== big) continue;
        const s = Math.min(D[i], 5) - 0.08 * Math.hypot(i % W + 0.5 - r.x, ((i / W) | 0) + 0.5 - r.y);
        if (s > bs) { bs = s; best = i; }
      }
      if (best >= 0) break;
    }
    return best;
  }

  function buildLinks(plan, T, owner) {
    makeWorldGrid(T);
    T.regionOf = owner;
    for (const f of T.footprints) if (f.kind === 'dungeon') blockBuilding(T, f);
    for (const f of T.landforms) {
      if (f.kind === 'pool') continue;
      const x = f.tile % W, y = Math.floor(f.tile / W), limit = f.radius + f.length + 4;
      const inside = new Uint8Array(NT), queue = [f.tile];
      inside[f.tile] = 1;
      for (let h = 0; h < queue.length; h++) for (const [dx, dy] of C4) {
        const v = queue[h] + dx + dy * W;
        if (inside[v] || owner[v] !== f.region || !isGround(T, v) || T.tileT[v] !== f.tier) continue;
        inside[v] = 1; queue.push(v);
      }
      const candidates = [];
      for (let cy = Math.max(1, y - limit); cy <= Math.min(H - 2, y + limit); cy++)
        for (let cx = Math.max(1, x - limit); cx <= Math.min(W - 2, x + limit); cx++) {
          const u = cy * W + cx;
          if (!inside[u]) continue;
          for (let dir = 0; dir < 4; dir++) {
            const m = tryStair(T, u, dir);
            if (!m || T.tileT[m.end] !== plan.regions[f.region].tier || owner[m.end] !== f.region || !m.tiles.every(i => owner[i] === f.region && T.reliefAt[i] === f.tile)) continue;
            candidates.push({ ...m, from: u, to: m.end });
          }
        }
      f.stairs = [];
      const dist = (a, b) => Math.hypot(a % W - b % W, Math.floor(a / W) - Math.floor(b / W));
      candidates.sort((a, b) => dist(a.from, f.tile) - dist(b.from, f.tile));
      let pair = candidates.slice(0, 1);
      for (const a of candidates) {
        const others = candidates.filter(b => dist(a.to, b.to) >= 3 && !a.tiles.some(t => b.tiles.includes(t)));
        if (!others.length) continue;
        others.sort((b, c) => dist(c.to, a.to) - dist(b.to, a.to));
        pair = [a, others[0]]; break;
      }
      for (const m of pair) {
        carve(T, m); f.stairs.push(m);
        const approach = route(T, f.tile, m.from, v => owner[v] === f.region && T.tileT[v] === f.tier ? 1 : Infinity);
        if (approach) markTrail(T, approach.tiles, approach.side);
        for (const i of [m.from, m.to, ...m.tiles]) T.path[i] = 1;
      }
    }
    const anchors = plan.regions.map(r => anchorOf(T, owner, r));
    const links = [];
    const nearWall = new Uint8Array(NT);
    for (let i = 0; i < NT; i++) { const x = i % W, y = (i / W) | 0; for (const d of DIRS) { const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue; if (T.tileK[ny * W + nx] !== TL.GROUND) { nearWall[i] = 1; break; } } }
    // paths keep off borders with unlinked regions on the same tier, so separators fit between
    const linkedSet = new Set(plan.links.map(l => Math.min(l.a, l.b) + ',' + Math.max(l.a, l.b)));
    const hug = v => {
      const x = v % W, y = (v / W) | 0, o = owner[v];
      for (const d of DIRS) { const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue; const j = ny * W + nx, q = owner[j]; if (q >= 0 && q !== o && T.tileT[j] === T.tileT[v] && !linkedSet.has(Math.min(o, q) + ',' + Math.max(o, q))) return 3; }
      return 0;
    };
    T.hug = hug;
    // gated links first, each gate placed at once, so later routes never share a gated crossing
    const order = [...plan.links.keys()].sort((p, q) => (plan.links[p].gate === null) - (plan.links[q].gate === null) || p - q);
    const recs = new Array(plan.links.length);
    for (const n of order) {
      const l = plan.links[n];
      const A = anchors[l.a], B = anchors[l.b];
      let res = null, through = false;
      if (A >= 0 && B >= 0) {
        const base = v => 1 + (nearWall[v] ? 0.8 : 0) + (T.path[v] ? -0.5 : 0) + (T.resv[v] ? -0.5 : 0) + (T.fpMask[v] >= 0 ? 4 : 0) + hug(v);
        const own = v => owner[v] === l.a || owner[v] === l.b;
        const gatedNoShare = v => l.gate !== null && T.path[v] ? 40 : 0;
        res = route(T, A, B, v => own(v) ? base(v) + gatedNoShare(v) : Infinity);
        if (!res) {
          T.regionOf = null;
          const r2 = route(T, A, B, v => base(v) + gatedNoShare(v) + (own(v) ? 0 : 40));
          T.regionOf = owner;
          if (r2) { handOver(T, owner, l, r2); res = route(T, A, B, v => own(v) ? base(v) + gatedNoShare(v) : Infinity); }
          if (!res) { res = route(T, A, B, v => base(v) + gatedNoShare(v) + (own(v) ? 0 : 300)); through = !!res; }
        }
      }
      const rec = { a: l.a, b: l.b, gate: l.gate, ok: !!res, through, tiles: res ? res.tiles : [], moves: res ? res.moves : [], gateTiles: [] };
      if (res) {
        for (const m of res.moves) {
          carve(T, m);
          // a stair or bridge belongs to the regions it joins, never to a third one it brushes
          const ab = v => owner[v] === l.a || owner[v] === l.b, o = ab(m.to) ? owner[m.to] : owner[m.from];
          for (const i of m.tiles) if (!ab(i)) owner[i] = o;
        }
        if (l.gate !== null) placeGate(plan, T, owner, rec, anchors);
        markTrail(T, res.tiles, res.side);
      }
      recs[n] = rec;
    }
    links.push(...recs);
    T.snap3 = T.triK.slice();
    return { anchors, links };
  }

  function placeGate(plan, T, owner, rec, anchors) {
    const g = plan.gates[rec.gate];
    const into = g.b === rec.b || g.b === rec.a ? g.b : rec.b;
    const from = into === rec.a ? rec.b : rec.a;
    const cross = rec.moves.find(m => owner[m.from] !== owner[m.to] && (owner[m.to] === into || owner[m.from] === into));
    let tiles;
    if (cross) tiles = cross.tiles.slice();
    else {
      const seq = into === rec.b ? rec.tiles : rec.tiles.slice().reverse();
      const k = seq.findIndex((i, n) => n > 0 && owner[i] === into && owner[seq[n - 1]] === from);
      // the gate stands on the first tile across the border, or the last before it if that is a hub
      tiles = [];
      if (k > 0) {
        const crossing = [seq[k], seq[k - 1]];
        const fresh = crossing.find(i => !anchors.includes(i) && !T.path[i]);
        tiles.push(fresh ?? crossing.find(i => !anchors.includes(i)) ?? seq[k]);
      }
    }
    rec.gateTiles = tiles; rec.gateKind = g.kind; rec.gateItem = g.item;
    for (const i of tiles) { T.gateAt[i] = rec.gate; T.block[i] = 1; }
  }

  // ============================================== 4 SUBREGIONS & SEPARATORS
  // Measure exposure on the finished island. Sea, freshwater and dry tier-zero
  // ground are distinct here, even when they share an elevation.
  function designateCoast(regions, start, frontage, rng) {
    const eligible = regions.filter(r => r.tier === 1 && r.id !== start && r.kind !== 'lake' && frontage(r.id) >= 30);
    if (eligible.length && rng.chance(0.35)) {
      eligible.sort((a, b) => frontage(b.id) - frontage(a.id));
      eligible[0].kind = 'coast';
    }
  }
  function coastalGeography(plan, T, owner) {
    const distance = distT(Uint8Array.from(T.tileK, k => k !== TL.SEA), W, H);
    const edges = plan.regions.map(() => []);
    for (let i = 0; i < NT; i++) {
      if (owner[i] >= 0 && distance[i] <= 2 && T.tileK[i] === TL.GROUND && T.tileT[i] === 1 && T.fpMask[i] < 0)
        edges[owner[i]].push(i);
    }
    const rng = Rng(hseed(plan.seed, 875));
    designateCoast(plan.regions, plan.start, id => edges[id].length, rng);
    const seeds = [];
    for (const r of plan.regions) {
      if (edges[r.id].length < 12 || !rng.chance(r.kind === 'coast' ? 0.78 : 0.08)) continue;
      seeds.push({region: r.id, tile: rng.pick(edges[r.id]), kind: 'shore'});
    }
    return {distance, seeds};
  }
  function buildSubregions(plan, T, owner, L) {
    const R = Rng(hseed(plan.seed, 4));
    const pois = []; // {region, tile, kind, ref}
    // town and dungeon entrances
    for (const f of T.footprints) {
      if (f.kind === 'town') pois.push({ region: f.region, tile: (f.y + (f.h >> 1)) * W + f.x + (f.w >> 1), kind: 'town', ref: f });
      if (f.kind === 'dungeon') pois.push({ region: f.region, tile: f.door + W, kind: 'dungeon', ref: f });
      if (f.kind === 'stairsDown') pois.push({ region: f.region, tile: f.y * W + f.x, kind: f.kind, ref: f });
      if (f.kind === 'updraft') pois.push({ region: f.region, tile: (f.y + 1) * W + f.x + 1, kind: 'updraft', ref: f });
    }
    for (const f of T.landforms) if (f.kind !== 'pool') pois.push({ region: f.region, tile: f.tile, kind: f.kind, ref: f });
    // cave mouths cut into a straight wall face, ground in front
    const mouths = [];
    const poiCost = p => v => owner[v] === p.region ? (T.path[v] ? 0.5 : 1) + (T.fpMask[v] >= 0 && T.footprints[T.fpMask[v]].kind === 'town' ? 1 : 0) + T.hug(v) : Infinity;
    const early = new Map();
    for (const c of plan.caves) {
      const r = plan.regions[c.region], A = L.anchors[r.id];
      for (const spot of caveSpot(T, owner, r, A, R).slice(0, 40)) {
        const old = [T.tileK[spot.door], T.triK.slice(spot.door * 4, spot.door * 4 + 4)];
        T.tileK[spot.door] = TL.DOOR; for (let k = 0; k < 4; k++) T.triK[spot.door * 4 + k] = TK.DOOR;
        const p = { region: r.id, tile: spot.front, kind: 'cave' };
        const res = A >= 0 ? route(T, A, spot.front, poiCost(p)) : null;
        if (!res) { T.tileK[spot.door] = old[0]; T.triK.set(old[1], spot.door * 4); continue; }
        for (const m of res.moves) carve(T, m);
        markTrail(T, res.tiles, res.side);
        const m = { cave: c.id, region: r.id, door: spot.door, front: spot.front, facing: spot.facing, hatch: !!spot.hatch, kind: c.kind, item: c.item };
        p.ref = m; mouths.push(m); pois.push(p); early.set(p, { poi: p, ok: true, tiles: res.tiles });
        break;
      }
    }
    // paths from each point of interest to its region's hub
    const nets = [];
    for (const p of pois) {
      if (early.has(p)) { nets.push(early.get(p)); continue; }
      const A = L.anchors[p.region];
      if (A < 0) { nets.push({ poi: p, ok: false }); continue; }
      if (p.kind === 'town') T.block[p.tile] = 0;
      const res = route(T, A, p.tile, poiCost(p));
      if (res) { for (const m of res.moves) carve(T, m); markTrail(T, res.tiles, res.side); }
      nets.push({ poi: p, ok: !!res, tiles: res ? res.tiles : [] });
    }
    // subregions: geodesic split of each region around its hub and points of interest
    const sub = new Int32Array(NT).fill(-1), subs = [];
    const dist = new Float64Array(NT).fill(Infinity), frontier = Heap();
    const coast = coastalGeography(plan, T, owner);
    const seeds = [...coast.seeds];
    plan.regions.forEach(r => { if (L.anchors[r.id] >= 0) seeds.push({ region: r.id, tile: L.anchors[r.id], kind: 'hub' }); });
    for (const p of pois) seeds.push({ region: p.region, tile: p.tile, kind: p.kind });
    for (const rec of L.links) for (let n = 1; n < rec.tiles.length; n++) {
      const a = rec.tiles[n - 1], b = rec.tiles[n];
      if (owner[a] !== owner[b] && owner[b] >= 0 && T.tileK[b] === TL.GROUND) seeds.push({ region: owner[b], tile: b, kind: 'entry' });
      if (owner[a] !== owner[b] && owner[a] >= 0 && T.tileK[a] === TL.GROUND) seeds.push({ region: owner[a], tile: a, kind: 'entry' });
    }
    // Prioritise physical landmarks before hubs. A town or a ridge next to
    // the hub remains identifiable as its own locality.
    const forms = new Map(T.landforms.map(f => [f.tile, f]));
    const priority = s => s.kind === 'town' ? 0 : forms.has(s.tile) ? 1 : s.kind === 'hub' ? 2 : 3;
    const kept = [];
    for (const s of seeds.sort((a, b) => priority(a) - priority(b))) {
      if (owner[s.tile] !== s.region) continue;
      if (kept.some(k => k.region === s.region && (s.tile === k.tile ||
          T.tileT[k.tile] === T.tileT[s.tile] && Math.hypot(k.tile % W - s.tile % W, Math.floor(k.tile / W) - Math.floor(s.tile / W)) < 11))) continue;
      kept.push(s);
    }
    const addSeed = s => {
      const id = subs.length, r = plan.regions[s.region];
      const kind = forms.get(s.tile)?.kind || (s.kind === 'town' ? 'town' : subKind(r.kind, s.kind));
      subs.push({ id, region: s.region, seed: s.tile, kind, size: 0 });
      sub[s.tile] = id; dist[s.tile] = 0; frontier.push(0, s.tile);
    };
    kept.forEach(addSeed);
    // Reserve the entire town as a set of sources rather than repainting tiles
    // afterwards. This keeps competing subregions connected to their own seeds.
    for (const f of T.footprints) if (f.kind === 'town') {
      const town = subs.find(s => s.region === f.region && s.kind === 'town');
      if (!town) continue;
      for (let y = f.y; y < f.y + f.h; y++) for (let x = f.x; x < f.x + f.w; x++) {
        const u = y * W + x;
        if (owner[u] !== town.region) continue;
        sub[u] = town.id; dist[u] = 0; frontier.push(0, u);
      }
    }
    const barrier = k => k === TL.WALL || k === TL.MIXED || k === TL.WATER;
    const grow = () => {
      while (frontier.size()) {
        const [cost, u] = frontier.pop();
        if (cost !== dist[u]) continue;
        for (const [dx, dy] of C4) {
          const x = u % W + dx, y = Math.floor(u / W) + dy, v = y * W + x;
          if (x < 0 || y < 0 || x >= W || y >= H || owner[v] !== owner[u] || T.tileK[v] === TL.SEA) continue;
          const shore = subs[sub[u]].kind === 'shore';
          if (shore && (coast.distance[v] > 6 || T.tileT[v] > 1 || T.tileK[v] === TL.WATER)) continue;
          let step = shore ? 0.8 : 1;
          if (barrier(T.tileK[u]) !== barrier(T.tileK[v])) step += 7;
          if (T.tileT[u] >= 0 && T.tileT[v] >= 0) step += 8 * Math.abs(T.tileT[u] - T.tileT[v]);
          if (T.tileK[u] === TL.WATER && T.tileK[v] !== TL.WATER) step += 5;
          if (cost + step >= dist[v]) continue;
          sub[v] = sub[u]; dist[v] = cost + step; frontier.push(dist[v], v);
        }
      }
    };
    grow();
    // Disconnected pieces of the regional cut receive a local seed of their
    // own. Every land tile has one parent region and one connected subregion.
    for (let u = 0; u < NT; u++) {
      if (owner[u] < 0 || T.tileK[u] === TL.SEA || sub[u] >= 0) continue;
      addSeed({ region: owner[u], tile: u, kind: 'entry' }); grow();
    }
    for (const id of sub) if (id >= 0) subs[id].size++;

    // separators
    const objs = [];
    const occ = new Int32Array(NT).fill(-1);
    const put = (i, kind, extra) => { if (occ[i] >= 0) return; const o = Object.assign({ id: objs.length, kind, tile: i, x: i % W, y: (i / W) | 0 }, extra || {}); objs.push(o); occ[i] = o.id; if (BLOCKS[kind]) T.block[i] = 1; return o; };
    const buffer = new Uint8Array(NT);
    for (let i = 0; i < NT; i++) if (T.path[i]) { const x = i % W, y = (i / W) | 0; for (const d of SQ1) { const nx = x + d[0], ny = y + d[1]; if (nx >= 0 && ny >= 0 && nx < W && ny < H) buffer[ny * W + nx] = 1; } }
    // openings: tiles around ungated same-tier crossings
    const opening = new Uint8Array(NT);
    for (const rec of L.links) for (let n = 1; n < rec.tiles.length; n++) {
      const a = rec.tiles[n - 1], b = rec.tiles[n];
      if (owner[a] === owner[b]) continue;
      const gated = rec.gateTiles.length > 0;
      for (const c of [a, b]) {
        opening[c] = 1;
        if (gated) continue;
        const x = c % W, y = (c / W) | 0;
        for (const d of SQ1) { const nx = x + d[0], ny = y + d[1]; if (nx >= 0 && ny >= 0 && nx < W && ny < H) opening[ny * W + nx] = 1; }
      }
    }
    const openPair = new Set(L.links.filter(rec => !rec.gateTiles.length).map(rec => Math.min(rec.a, rec.b) + ',' + Math.max(rec.a, rec.b)));
    T.sepCount = { region: 0, sub: 0 };
    const sn = hseed(plan.seed, 41);
    for (let i = 0; i < NT; i++) {
      if (!isGround(T, i) || T.path[i] || T.fpMask[i] >= 0 || T.gateAt[i] >= 0) continue;
      const x = i % W, y = (i / W) | 0, r = owner[i];
      let other = false, otherSub = false;
      for (const d of DIRS) {
        const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
        const j = ny * W + nx;
        if ((T.tileK[j] !== TL.GROUND && T.tileK[j] !== TL.STAIR && T.tileK[j] !== TL.BRIDGE) || T.tileT[j] !== T.tileT[i]) continue;
        if (owner[j] !== r) { if (!opening[i] || !openPair.has(Math.min(r, owner[j]) + ',' + Math.max(r, owner[j]))) other = true; }
        else if (sub[j] !== sub[i] && sub[j] >= 0) otherSub = true;
      }
      const kind = KINDS[plan.regions[r].kind].sep;
      if (other) { put(i, kind, { sep: 'region' }); T.sepCount.region++; }
      else if (otherSub && !buffer[i] && !opening[i] && sub[i] >= 0 && fbm(x * 0.14, y * 0.14, sn, 2) > 0.62) {
        const biome = plan.regions[r].kind;
        put(i, biome === 'marsh' || biome === 'lake' ? 'reed' : biome === 'meadow' ? 'flower' : 'tuft', { sep: 'sub' });
        T.sepCount.sub++;
      }
    }
    for (const rec of L.links) if (rec.gateTiles.length) for (const i of rec.gateTiles) {
      const o = { id: objs.length, kind: 'gate', tile: i, x: i % W, y: (i / W) | 0, gate: rec.gateKind, item: rec.gateItem };
      objs.push(o); occ[i] = o.id;
    }
    return { pois, mouths, nets, sub, subs, objs, occ, buffer, opening, seaDistance: coast.distance };
  }
  function subKind(kind, seedKind) {
    if (seedKind === 'shore') return 'shore';
    if (seedKind === 'dungeon') return 'grounds';
    if (seedKind === 'cave') return 'rocks';
    if (seedKind === 'updraft') return 'summit';
    return { tundra: 'heath', taiga: 'conifer woods', meadow: 'field', forest: seedKind === 'hub' ? 'clearing' : 'woods', lake: 'lowland', coast: 'coastal plain', marsh: 'bog', hills: 'downs', desert: 'dunes', highland: 'scree', peak: 'slopes' }[kind] || 'field';
  }
  // Tiles of a region that can be reached from its hub without leaving it, counting stairs and
  // bridges that could still be carved.
  function regionReach(T, owner, id, A) {
    const seen = new Uint8Array(NT); if (A < 0) return seen;
    const q = [A]; seen[A] = 1;
    for (let h = 0; h < q.length; h++) {
      const u = q[h], ux = u % W, uy = (u / W) | 0, nxt = [];
      for (const dd of DIRS) {
        const nx = ux + dd[0], ny = uy + dd[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
        const v = ny * W + nx;
        if (dd[0] && dd[1] && (owner[v] !== id || owner[u + dd[0]] !== id || owner[u + dd[1] * W] !== id)) continue;
        if (canStep(T, u, v, dd[0], dd[1], null)) nxt.push(v);
      }
      if (T.tileK[u] === TL.GROUND) for (let k = 0; k < 4; k++) for (const m of [tryStair(T, u, k), tryBridge(T, u, k)]) if (m) nxt.push(m.end);
      for (const v of nxt) if (!seen[v] && owner[v] === id) { seen[v] = 1; q.push(v); }
    }
    return seen;
  }
  function caveSpot(T, owner, r, anchor, R) {
    const ax = anchor % W, ay = (anchor / W) | 0;
    const reach = regionReach(T, owner, r.id, anchor);
    const cands = [];
    for (let y = 2; y < H - 2; y++) for (let x = 2; x < W - 2; x++) {
      const f = y * W + x;
      if (owner[f] !== r.id || !reach[f] || !isGround(T, f) || T.path[f] || T.fpMask[f] >= 0) continue;
      for (let d = 0; d < 4; d++) {
        const [dx, dy] = C4[d], door = (y + dy) * W + x + dx;
        // the wall rises from the ground in front; it may be a neighbouring region's cliff
        if (T.tileK[door] !== TL.WALL || T.grp[door] >= 0 || T.tileT[door] !== T.tileT[f] + 1) continue;
        // the door's neighbours along the face are wall too
        const px = dx ? 0 : 1, py = dx ? 1 : 0;
        const s1 = door + px + py * W, s2 = door - px - py * W;
        if (T.tileK[s1] !== TL.WALL || T.tileK[s2] !== TL.WALL) continue;
        const facingS = dy === -1; // wall to the north of the ground faces south
        const s = (facingS ? 6 : 0) + Math.min(14, Math.hypot(x - ax, y - ay)) * 0.4 + R.f();
        cands.push({ s, door, front: f, facing: ['W', 'N', 'E', 'S'][d] });
      }
    }
    cands.sort((p, q) => q.s - p.s);
    const hatches = [];
    // stairs down through a hatch in open ground, ground all round
    for (let y = 2; y < H - 3; y++) for (let x = 2; x < W - 2; x++) {
      const h = y * W + x;
      if (owner[h] !== r.id || !reach[h + W] || T.path[h] || T.fpMask[h] >= 0) continue;
      let clear = true;
      for (const d of SQ1) { const j = (y + d[1]) * W + x + d[0]; if (!isGround(T, j) || T.tileT[j] !== T.tileT[h] || T.path[j] && d[1] <= 0 || T.fpMask[j] >= 0) { clear = false; break; } }
      if (!clear) continue;
      const s = -Math.abs(Math.hypot(x - ax, y - ay) - 10) + R.f();
      hatches.push({ s, door: h, front: h + W, facing: 'S', hatch: true });
    }
    // a mouth in a cliff is preferred; a hatch only where no cliff mouth can be reached
    return cands.slice(0, 30).concat(hatches.sort((p, q) => q.s - p.s).slice(0, 10));
  }
  const BLOCKS = { tree: 1, pine: 1, rock: 1, bush: 1, hedge: 1, fence: 1, cactus: 1, house: 1, well: 1, boulder: 1, stump: 1 };

  // ================================================================ 5 CONTENTS
  function buildContents(plan, T, owner, L, S) {
    const R = Rng(hseed(plan.seed, 5));
    const { objs, occ } = S;
    const put = (i, kind, extra) => { if (occ[i] >= 0) return null; const o = Object.assign({ id: objs.length, kind, tile: i, x: i % W, y: (i / W) | 0 }, extra || {}); objs.push(o); occ[i] = o.id; if (BLOCKS[kind]) T.block[i] = 1; return o; };
    const houses = [];
    // towns: a street across the footprint, houses facing it, a well in the square
    for (const f of T.footprints) if (f.kind === 'town') {
      const midY = f.y + (f.h >> 1), midX = f.x + (f.w >> 1);
      markTrail(T, Array.from({length: f.w}, (_, i) => midY * W + f.x + i));
      markTrail(T, Array.from({length: f.h}, (_, i) => (f.y + i) * W + midX));
      const lots = Rng(hseed(plan.seed, 501, f.region));
      for (const [front, back] of [[midY - 1, f.y + 1], [f.y + f.h - 2, midY + 1]]) {
        for (const [left, right] of [[f.x + 1, midX - 1], [midX + 1, f.x + f.w - 2]]) {
          for (let x = left; x + 2 <= right; x++) {
            const hMax = Math.min(front - back + 1, lots.int(3, 5));
            let w = 0, h = hMax;
            const desired = lots.int(3, 6);
            for (let xx = x; xx <= right && w < desired; xx++) {
              let depth = 0;
              for (let y = front; depth < h && y >= back; y--) {
                const i = y * W + xx;
                if (!isGround(T, i) || T.path[i] || occ[i] >= 0) break;
                depth++;
              }
              if (depth < 2) break;
              h = depth; w++;
            }
            if (w < 3) continue;
            const house = buildingPlan(lots, x, front + 1 - h, w, h, f.region);
            house.id = houses.length; houses.push(house);
            const first = house.cells.indexOf(1);
            for (let i = 0; i < house.cells.length; i++) if (house.cells[i]) {
              const tile = (house.y + Math.floor(i / w)) * W + x + i % w;
              put(tile, 'house', { house: house.id, root: i === first, door: tile === house.door });
            }
            const drive = [house.door + W];
            let u = drive[0];
            while (!T.path[u] && Math.floor(u / W) < f.y + f.h - 1) { u += W; drive.push(u); }
            while (!T.path[u] && u % W !== midX) { u += Math.sign(midX - u % W); drive.push(u); }
            markTrail(T, drive);
            x += w;
          }
        }
      }
      // the well stands at the crossing, beside the main street
      put((midY - 1) * W + midX + 1, 'well');
      // fence on the footprint edge where no path enters
      for (let y = f.y; y < f.y + f.h; y++) for (let x = f.x; x < f.x + f.w; x++) {
        if (y !== f.y && y !== f.y + f.h - 1 && x !== f.x && x !== f.x + f.w - 1) continue;
        const i = y * W + x; if (T.path[i] || occ[i] >= 0) continue;
        let nearPath = false; for (const d of C4) { const j = (y + d[1]) * W + x + d[0]; if (T.path[j]) nearPath = true; }
        if (!nearPath) put(i, 'fence');
      }
    }
    // dungeon buildings and the updraft
    for (const f of T.footprints) if (f.kind === 'dungeon') {
      const i = f.cells.indexOf(1);
      put((f.y + Math.floor(i / f.w)) * W + f.x + i % f.w, 'dungeon', { footprint: f, dungeon: f.dungeon, w: f.w, h: f.h, door: f.door });
    }
    for (const f of T.footprints) if (f.kind === 'updraft' || f.kind === 'stairsDown') put(f.y * W + f.x, f.kind, { footprint: f, w: f.w, h: f.h });
    for (const m of S.mouths) put(m.door, 'cave', { mouth: m });
    // scatter per subregion kind
    const DENS = {
      field: [['bush', 0.03], ['tree', 0.015], ['flower', 0.05], ['tuft', 0.06], ['rock', 0.006]],
      clearing: [['flower', 0.05], ['tuft', 0.05], ['tree', 0.03]],
      woods: [['tree', 0.2], ['bush', 0.03], ['stump', 0.01], ['tuft', 0.03]],
      shore: [['reed', 0.05], ['tree', 0.03], ['tuft', 0.04]],
      bog: [['reed', 0.1], ['tree', 0.04], ['bush', 0.02]],
      downs: [['rock', 0.03], ['bush', 0.03], ['tree', 0.02], ['tuft', 0.05]],
      dunes: [['cactus', 0.03], ['rock', 0.02], ['bones', 0.006]],
      scree: [['rock', 0.06], ['pine', 0.03], ['boulder', 0.01]],
      slopes: [['rock', 0.05], ['pine', 0.04]],
      summit: [['rock', 0.03]],
      grounds: [['rock', 0.02], ['tuft', 0.04]],
      rocks: [['rock', 0.05], ['tuft', 0.02]],
      town: [['flower', 0.06]],
    };
    const ns = hseed(plan.seed, 51);
    for (let i = 0; i < NT; i++) {
      if (!isGround(T, i) || T.path[i] || S.buffer[i] || S.opening[i] || occ[i] >= 0 || T.fpMask[i] >= 0) continue;
      const sb = S.sub[i]; if (sb < 0) continue;
      const list = DENS[S.subs[sb].kind] || DENS.field;
      const x = i % W, y = (i / W) | 0, cl = 0.35 + 1.3 * fbm(x * 0.12, y * 0.12, ns, 2);
      const roll = R.f(); let acc = 0;
      for (const [k, p] of list) { acc += p * cl; if (roll < acc) { put(i, k); break; } }
    }
    // reachable tiles from each hub, for chests, signs and enemies
    const reach = reachFrom(T, L.anchors.filter(a => a >= 0), null);
    const chests = [];
    plan.regions.forEach(r => {
      const A = L.anchors[r.id]; if (A < 0) return;
      let best = -1, bs = -1;
      for (let i = 0; i < NT; i++) {
        if (owner[i] !== r.id || !reach[i] || occ[i] >= 0 || T.path[i] || T.tileK[i] !== TL.GROUND) continue;
        const d = Math.hypot(i % W - A % W, ((i / W) | 0) - ((A / W) | 0)) + 6 * hash2(i, r.id, plan.seed);
        if (d > bs && d < 30) { bs = d; best = i; }
      }
      if (best >= 0) chests.push(put(best, 'chest', { region: r.id, item: 'rupees' }));
      // a sign beside the hub, a few enemies
      const ax = A % W, ay = (A / W) | 0;
      for (const d of DIRS) { const i = (ay + d[1] * 2) * W + ax + d[0] * 2; if (reach[i] && occ[i] < 0 && !T.path[i] && T.tileK[i] === TL.GROUND) { put(i, 'sign', { region: r.id }); break; } }
      let n = 0;
      for (let tries = 0; tries < 300 && n < 4; tries++) {
        const i = (Math.max(1, Math.min(H - 2, ay + R.int(-18, 18)))) * W + Math.max(1, Math.min(W - 2, ax + R.int(-18, 18)));
        if (owner[i] === r.id && reach[i] && occ[i] < 0 && !T.path[i] && T.tileK[i] === TL.GROUND) { put(i, 'enemy', { region: r.id, sort: enemyFor(r.kind, R) }); n++; }
      }
    });
    return { houses, chests };
  }
  function enemyFor(kind, R) { return R.pick({ meadow: ['octorok', 'slime'], forest: ['moblin', 'bat'], lake: ['zora', 'crab'], marsh: ['leever', 'bog slime'], hills: ['tektite', 'moblin'], desert: ['leever', 'scorpion'], highland: ['lynel', 'tektite'], peak: ['lynel', 'hawk'] }[kind] || ['slime']); }

  function reachFrom(T, starts, open) {
    const seen = new Uint8Array(NT), q = [];
    for (const s of starts) { seen[s] = 1; q.push(s); }
    for (let h = 0; h < q.length; h++) {
      const u = q[h], ux = u % W, uy = (u / W) | 0;
      for (const d of DIRS) {
        const nx = ux + d[0], ny = uy + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
        const v = ny * W + nx; if (seen[v]) continue;
        if (!canStep(T, u, v, d[0], d[1], open)) continue;
        seen[v] = 1; q.push(v);
      }
    }
    return seen;
  }

  // ======================================================= 6 OBJECT INTERIORS
  function simpleWalls(outer) { const floor = morph(outer, K_SIMPLE, true); return floor; }
  function chamferRect(S, x0, y0, w, h, cuts) {
    // corners x0..x0+w, y0..y0+h with the four corners cut along diagonals by cuts[i]
    for (let y = y0; y <= y0 + h; y++) for (let x = x0; x <= x0 + w; x++) {
      const dx0 = x - x0, dx1 = x0 + w - x, dy0 = y - y0, dy1 = y0 + h - y;
      if (dx0 + dy0 < cuts[0] || dx1 + dy0 < cuts[1] || dx1 + dy1 < cuts[2] || dx0 + dy1 < cuts[3]) continue;
      cs1(S, x, y, 1);
    }
  }
  function stampBuilding(outer, shape, x0, y0, scale) {
    for (let y = 0; y < shape.h; y++) for (let x = 0; x < shape.w; x++) {
      if (!shape.cells[y * shape.w + x]) continue;
      for (let dy = 0; dy <= scale; dy++) for (let dx = 0; dx <= scale; dx++) {
        cs1(outer, x0 + x * scale + dx, y0 + y * scale + dy, 1);
      }
    }
  }

  // Fit each object to usable floor, reserving its whole footprint and the
  // walking aisle. Large pieces are placed first so small props fill the gaps.
  function furnish(floor, R, objs, occupied, bounds, kind, w = 1, h = 1, extra = {}) {
    const stride = floor.w, { x0, y0, x1, y1 } = bounds;
    let best = null, score = -Infinity;
    for (let y = y0; y + h <= y1; y++) for (let x = x0; x + w <= x1; x++) {
      let fits = true;
      for (let dy = 0; dy < h && fits; dy++) for (let dx = 0; dx < w; dx++) {
        if (occupied[(y + dy) * stride + x + dx] || tileN(floor, x + dx, y + dy) !== 4) { fits = false; break; }
      }
      if (!fits) continue;
      const weight = R.f();
      if (weight > score) { best = { x, y }; score = weight; }
    }
    if (!best) return null;
    const o = { ...best, kind, w, h, ...extra };
    for (let y = o.y; y < o.y + h; y++) occupied.fill(1, y * stride + o.x, y * stride + o.x + w);
    objs.push(o); return o;
  }

  function houseInterior(world, house) {
    const R = Rng(hseed(world.seed, 600, house.id)), scale = 4;
    const w = house.w * scale, h = house.h * scale, outer = CS(w, h);
    stampBuilding(outer, house, 0, 0, scale);
    const floor = simpleWalls(outer);
    const doorX = (house.door % W - house.x) * scale + (scale >> 1);
    const objs = [], occupied = new Uint8Array(w * h);
    for (let x = doorX - 1; x <= doorX + 1; x++) cs1(floor, x, h, 1);
    const aisle = Math.floor(house.h / 2) * scale + (scale >> 1);
    occupied.fill(1, aisle * w, (aisle + 1) * w);
    for (let y = aisle; y < h; y++) occupied[y * w + doorX] = 1;
    const bounds = { x0: 0, y0: 0, x1: w, y1: h };
    const place = (...args) => furnish(floor, R, objs, occupied, bounds, ...args);
    place('bed', 2, 3); place('table', 3, 2);
    if (R.chance(0.5)) place('chest');
    for (let i = 0, count = R.int(1, 3); i < count; i++) place('pot');
    place('person');
    return { kind: 'house', w, h, outer, floor, objs, title: 'House ' + (house.id + 1) };
  }
  function dungeonInterior(world, d) {
    const R = Rng(hseed(world.seed, 700, d.id));
    const gw = R.int(4, 6), gh = R.int(3, 5), rw = R.int(18, 24), rh = R.int(16, 22);
    const nRooms = R.int(7, 11);
    const cells = new Map(), key = (x, y) => x + ',' + y;
    const start = { x: R.int(1, gw - 2), y: gh - 1 };
    const rooms = [{ id: 0, x: start.x, y: start.y, depth: 0, parent: -1 }]; cells.set(key(start.x, start.y), 0);
    const edges = [];
    while (rooms.length < nRooms) {
      const frontier = [];
      for (const r of rooms) for (const [dx, dy] of C4) {
        const nx = r.x + dx, ny = r.y + dy;
        if (nx >= 0 && ny >= 0 && nx < gw && ny < gh && !cells.has(key(nx, ny))) frontier.push({r, nx, ny});
      }
      if (!frontier.length) break;
      const { r, nx, ny } = R.pick(frontier);
      const id = rooms.length; rooms.push({ id, x: nx, y: ny, depth: r.depth + 1, parent: r.id }); cells.set(key(nx, ny), id);
      edges.push({ a: r.id, b: id, lock: null });
    }
    // one loop if two non-linked rooms touch
    for (const r of rooms) for (const [dx, dy] of [[1, 0], [0, 1]]) {
      const o = cells.get(key(r.x + dx, r.y + dy));
      if (o === undefined || edges.some(e => (e.a === r.id && e.b === o) || (e.a === o && e.b === r.id))) continue;
      if (R.chance(0.25)) edges.push({ a: r.id, b: o, lock: null, loop: true });
    }
    const boss = rooms.reduce((m, r) => r.depth > m.depth ? r : m, rooms[0]);
    const itemRoom = rooms.filter(r => r !== boss && r.id !== 0).reduce((m, r) => (!m || r.depth > m.depth) ? r : m, null);
    // locks: the door into the boss room and into the item room; keys before them
    const lockInto = (room, tag) => { const e = edges.find(e => !e.loop && e.b === room.id); if (e) e.lock = tag; };
    lockInto(boss, 'boss'); if (itemRoom) lockInto(itemRoom, 'key');
    // a loop that bypasses a lock gets the same lock
    for (const e of edges) if (e.loop && (e.a === boss.id || e.b === boss.id)) e.lock = 'boss';
    for (const e of edges) if (e.loop && !e.lock && itemRoom && (e.a === itemRoom.id || e.b === itemRoom.id)) e.lock = 'key';
    const reachRooms = (keys) => {
      const seen = new Set([0]); let grew = true;
      while (grew) { grew = false; for (const e of edges) { if (e.lock === 'key' && !keys.key) continue; if (e.lock === 'boss' && !keys.boss) continue; if (seen.has(e.a) && !seen.has(e.b)) { seen.add(e.b); grew = true; } if (seen.has(e.b) && !seen.has(e.a)) { seen.add(e.a); grew = true; } } }
      return seen;
    };
    const free = [...reachRooms({})].filter(id => id !== 0);
    const keyRoom = free.length ? R.pick(free) : 0;
    const afterKey = [...reachRooms({ key: true })].filter(id => id !== 0 && id !== keyRoom && id !== boss.id);
    const bossKeyRoom = itemRoom && afterKey.includes(itemRoom.id) ? itemRoom.id : (afterKey.length ? R.pick(afterKey) : keyRoom);
    const solvable = reachRooms({ key: true, boss: true }).has(boss.id) && reachRooms({}).has(keyRoom) && reachRooms({ key: true }).has(bossKeyRoom);
    // Each chamber grows its own hall and wings inside its plot. Leave solid
    // space between neighbouring chambers, then cut only the planned passages.
    const left = Math.min(...rooms.map(r => r.x)), top = Math.min(...rooms.map(r => r.y));
    for (const r of rooms) { r.x -= left; r.y -= top; }
    const mw = (1 + Math.max(...rooms.map(r => r.x))) * rw, mh = (gh - top) * rh;
    const outer = CS(mw, mh), objs = [];
    const occupied = new Uint8Array(mw * mh);
    for (const r of rooms) {
      const shape = buildingPlan(R, 0, 0, R.int(4, (rw - 4) >> 1), R.int(4, (rh - 4) >> 1), r.id, 2);
      r.cx = r.x * rw + (rw >> 1); r.cy = r.y * rh + (rh >> 1);
      const x0 = r.cx - shape.w, y0 = r.cy - 2 * Math.floor(shape.h / 2) - 1;
      stampBuilding(outer, shape, x0, y0, 2);
      r.bounds = { x0, y0, x1: x0 + shape.w * 2, y1: y0 + shape.h * 2 };
    }
    const corridor = (ax, ay, bx, by) => {
      chamferRect(outer, Math.min(ax, bx) - 2, Math.min(ay, by) - 2,
        Math.abs(bx - ax) + 4, Math.abs(by - ay) + 4, [0, 0, 0, 0]);
      for (let y = Math.min(ay, by); y <= Math.max(ay, by); y++)
        for (let x = Math.min(ax, bx); x <= Math.max(ax, bx); x++) occupied[y * mw + x] = 1;
    };
    for (const e of edges) {
      const a = rooms[e.a], b = rooms[e.b];
      corridor(a.cx, a.cy, b.cx, b.cy);
      const horizontal = a.y === b.y;
      objs.push({ kind: 'door', lock: e.lock,
        x: horizontal ? Math.max(a.x, b.x) * rw : a.cx - 1,
        y: horizontal ? a.cy - 1 : Math.max(a.y, b.y) * rh,
        w: horizontal ? 1 : 2, h: horizontal ? 2 : 1 });
    }
    corridor(rooms[0].cx, rooms[0].cy, rooms[0].cx, mh - 1);
    const floor = simpleWalls(outer);
    for (let x = rooms[0].cx - 1; x <= rooms[0].cx + 1; x++) cs1(floor, x, mh, 1);
    for (const r of rooms) {
      const place = (...args) => furnish(floor, R, objs, occupied, r.bounds, ...args);
      for (const [id, kind] of [[keyRoom, 'key'], [bossKeyRoom, 'bigkey']]) {
        if (r.id !== id) continue;
        const key = place(kind);
        if (!key) continue;
        const target = key.y * mw + key.x, start = r.cy * mw + r.cx;
        const prev = new Int32Array(mw * mh).fill(-1), q = [start];
        prev[start] = start;
        for (let h = 0; h < q.length && prev[target] < 0; h++) {
          const u = q[h];
          for (const [dx, dy] of C4) {
            const x = u % mw + dx, y = Math.floor(u / mw) + dy, v = y * mw + x;
            if (x < r.bounds.x0 || x >= r.bounds.x1 || y < r.bounds.y0 || y >= r.bounds.y1 ||
                prev[v] !== -1 || tileN(floor, x, y) !== 4) continue;
            prev[v] = u; q.push(v);
          }
        }
        for (let v = target; v >= 0 && v !== start; v = prev[v]) occupied[v] = 1;
      }
      if (r === boss) place('boss', 2, 2);
      else if (r === itemRoom) place('chest', 1, 1, { item: d.item });
      else if (r.id === 0) { place('torch'); place('torch'); }
      else {
        const kind = R.pick(['block', 'pit', 'enemy']);
        for (let i = 0, count = R.int(1, 3); i < count; i++)
          place(kind, kind === 'pit' ? R.int(2, 3) : 1, kind === 'pit' ? 2 : 1);
      }
    }
    return { kind: 'dungeon', entry: (mh - 1) * mw + rooms[0].cx - 1, w: mw, h: mh, outer, floor, objs, rooms, edges, solvable, title: (d.final ? 'Final dungeon' : 'Dungeon ' + (d.id + 1)) + ' (' + d.item + ')' };
  }

  // ================================================ 7 UNDERWORLD AND SKY
  // Each layer has its own plan (nodes, links, one gate, a reward) and is built through the same
  // steps as the surface: terrain, regions, links and gates, subregions, contents. It shares the
  // surface's coordinates, and its entrances are fixed meeting points on the surface: the stairs
  // down for the underworld, the updraft for the sky. Terrain follows the interior rules:
  // octagonal shapes, walls 1 deep, square turns allowed.
  const LAYER_APART = 22;
  const LAYER_KINDS = {
    cavern: { label: 'Cavern', tint: '#b59a78', foe: 'enemy' }, crypt: { label: 'Crypt', tint: '#9a94a8', foe: 'enemy' },
    flooded: { label: 'Flooded cave', tint: '#7fa3a8', foe: 'enemy' }, mine: { label: 'Mine', tint: '#a8865c', foe: 'enemy' },
    garden: { label: 'Sky garden', tint: '#9fcf7a', foe: 'enemy' }, ruins: { label: 'Sky ruins', tint: '#c9c2a8', foe: 'enemy' },
    cloudfield: { label: 'Cloud field', tint: '#d8ecf7', foe: 'enemy' },
  };
  const SQR = r => { const o = []; for (let dy = -r; dy <= r; dy++) for (let dx = -r; dx <= r; dx++) o.push([dx, dy]); return o; };
  function segDist(ax, ay, bx, by, px, py) {
    const vx = bx - ax, vy = by - ay, L2 = vx * vx + vy * vy || 1, t = Math.max(0, Math.min(1, ((px - ax) * vx + (py - ay) * vy) / L2));
    return Math.hypot(ax + t * vx - px, ay + t * vy - py);
  }
  function segCross(ax, ay, bx, by, cx, cy, dx, dy) {
    const o = (px, py, qx, qy, rx, ry) => Math.sign((qx - px) * (ry - py) - (qy - py) * (rx - px));
    return o(ax, ay, bx, by, cx, cy) !== o(ax, ay, bx, by, dx, dy) && o(cx, cy, dx, dy, ax, ay) !== o(cx, cy, dx, dy, bx, by);
  }
  function layerHops(lp) {
    const N = lp.nodes.length, hop = [];
    for (let s = 0; s < N; s++) {
      const d = new Array(N).fill(Infinity); d[s] = 0; const q = [s];
      for (let h = 0; h < q.length; h++) for (const l of lp.links) {
        const o = l.a === q[h] ? l.b : l.b === q[h] ? l.a : -1;
        if (o >= 0 && d[o] === Infinity) { d[o] = d[q[h]] + 1; q.push(o); }
      }
      hop.push(d);
    }
    return hop;
  }
  // corner-grid route between two points; corners in block are not entered
  function layerRoute(x0, y0, x1, y1, s, block) {
    const CW = W + 1, N = CW * (H + 1), dist = new Float64Array(N).fill(Infinity), prev = new Int32Array(N).fill(-1), hp = Heap();
    const a = y0 * CW + x0, b = y1 * CW + x1; dist[a] = 0; hp.push(0, a);
    while (hp.size()) {
      const [d, p] = hp.pop(); if (d > dist[p]) continue; if (p === b) break;
      const x = p % CW, y = (p / CW) | 0;
      for (const dd of DIRS) {
        const nx = x + dd[0], ny = y + dd[1]; if (nx < 4 || ny < 4 || nx > W - 4 || ny > H - 4) continue;
        const q = ny * CW + nx; if (block[q] && q !== b) continue;
        const c = (dd[0] && dd[1] ? 1.414 : 1) * (1 + 1.5 * fbm(nx * 0.08, ny * 0.08, s, 2));
        if (d + c < dist[q]) { dist[q] = d + c; prev[q] = p; hp.push(d + c, q); }
      }
    }
    const out = []; if (!isFinite(dist[b])) return out;
    for (let p = b; p >= 0; p = prev[p]) out.push([p % CW, (p / CW) | 0]);
    return out.reverse();
  }
  function buildLayer(world, lp, anchors, style, tag, title) {
    const R = Rng(hseed(world.seed, tag));
    const N = lp.nodes.length, hop = layerHops(lp);
    const L = { kind: style, w: W, h: H, title, plan: lp, nodes: [], links: [], objs: [], anchors: [], subs: [] };
    if (!N) { L.outer = CS(W, H); L.floor = CS(W, H); L.walk = new Uint8Array(NT); L.owner = new Int32Array(NT).fill(-1); L.sub = new Int32Array(NT).fill(-1); L.blocked = new Int32Array(NT).fill(-1); return L; }
    // ---- terrain: node centres. Fixed nodes sit on their meeting points; the others are placed
    // so their distance to each placed node matches the number of links between them.
    // a fixed node holds its meeting point inside it; its centre moves off the point, away from the
    // other fixed nodes, as far as its size allows
    const rad = lp.nodes.map(() => R.int(6, 8)), pos = new Array(N).fill(null);
    // a room reaches past its radius by its side octagons
    const ext = i => Math.ceil(rad[i] * 1.5) - 1;
    for (const a of anchors) for (const b of anchors) if (a !== b) {
      const d = Math.hypot(a.x - b.x, a.y - b.y);
      while (ext(a.node) + ext(b.node) + 5 > d + 2 * (rad[a.node] - 4) && rad[a.node] > 4) rad[a.node]--;
    }
    for (const a of anchors) {
      let vx = 0, vy = 0;
      for (const b of anchors) if (b !== a) { const d = Math.hypot(a.x - b.x, a.y - b.y) || 1; vx += (a.x - b.x) / d; vy += (a.y - b.y) / d; }
      vx += (a.x < W / 2 ? 1 : -1) * 0.3; vy += (a.y < H / 2 ? 1 : -1) * 0.3;
      const k = Math.hypot(vx, vy) || 1, off = Math.max(0, rad[a.node] - 4);
      pos[a.node] = [Math.round(a.x + vx / k * off), Math.round(a.y + vy / k * off)];
    }
    const STEP = 26, order = [], pr = style === 'under' ? 3 : 2;
    { const seen = new Set(anchors.map(a => a.node)), q = [...seen];
      for (let h = 0; h < q.length; h++) for (const l of lp.links) { const o = l.a === q[h] ? l.b : l.b === q[h] ? l.a : -1; if (o >= 0 && !seen.has(o)) { seen.add(o); q.push(o); order.push(o); } } }
    for (const n of order) {
      let best = null;
      for (let t = 0; t < 400; t++) {
        // half the tries on a ring around a placed neighbour, half anywhere
        const r = rad[n], e = Math.ceil(r * 1.5) - 1, nb = lp.links.map(l => l.a === n ? l.b : l.b === n ? l.a : -1).filter(o => o >= 0 && pos[o]);
        let x = R.int(e + 5, W - e - 6), y = R.int(e + 5, H - e - 6);
        if (t & 1 && nb.length) { const o = R.pick(nb), a = R.f() * 6.283, d = STEP + R.int(-4, 6); x = Math.round(pos[o][0] + Math.cos(a) * d); y = Math.round(pos[o][1] + Math.sin(a) * d); if (x < e + 5 || y < e + 5 || x > W - e - 6 || y > H - e - 6) continue; }
        let cost = 0, ok = true;
        for (let o = 0; o < N && ok; o++) {
          if (!pos[o]) continue;
          const d = Math.hypot(pos[o][0] - x, pos[o][1] - y);
          if (d < Math.ceil(r * 1.5) - 1 + ext(o) + 5) ok = false;
          else if (hop[n][o] < Infinity) cost += Math.abs(d - STEP * hop[n][o]) / hop[n][o];
        }
        // a link should run clear of other rooms and not cross another link, so its passage can be laid
        if (ok) for (const l of lp.links) {
          const o = l.a === n ? l.b : l.b === n ? l.a : -1; if (o < 0 || !pos[o]) continue;
          for (let k = 0; k < N; k++) if (k !== n && k !== o && pos[k] && segDist(x, y, pos[o][0], pos[o][1], pos[k][0], pos[k][1]) < ext(k) + pr + 4) cost += 100;
          for (const m of lp.links) if (m !== l && pos[m.a] && pos[m.b] && m.a !== n && m.b !== n && m.a !== o && m.b !== o && segCross(x, y, pos[o][0], pos[o][1], pos[m.a][0], pos[m.a][1], pos[m.b][0], pos[m.b][1])) cost += 100;
        }
        if (ok && (!best || cost < best.cost)) best = { x, y, cost };
      }
      if (!best) { rad[n] = 4; best = { x: R.int(10, W - 10), y: R.int(10, H - 10) }; }
      pos[n] = [best.x, best.y];
    }
    // node shapes: one octagon at the centre with two or three smaller ones overlapping its rim
    const blob = lp.nodes.map((_, i) => {
      const S = CS(W, H), [cx, cy] = pos[i], r = rad[i];
      stampOct(S, cx, cy, r - 1);
      for (let k = 0, m = R.int(2, 3); k < m; k++) {
        const a = R.f() * 6.283, d = r * 0.5, rr = R.int(Math.max(2, r >> 1), r - 2);
        stampOct(S, Math.round(cx + Math.cos(a) * d), Math.round(cy + Math.sin(a) * d), rr);
      }
      return S;
    });
    // links: a passage routed around every other node and every passage already laid
    const CW = W + 1, used = new Uint8Array(CW * (H + 1)), route = [];
    // the ground around each room where passages ending in it may meet
    const collar = blob.map(S => morph(S, SQR(pr + 1), false).a);
    const M = 2 * pr + 3;
    lp.links.forEach((l, li) => {
      const block = new Uint8Array(CW * (H + 1));
      for (let y = 0; y <= H; y++) for (let x = 0; x <= W; x++) {
        const q = y * CW + x;
        for (let o = 0; o < N; o++) if (o !== l.a && o !== l.b && Math.hypot(pos[o][0] - x, pos[o][1] - y) < ext(o) + pr + 3) block[q] = 1;
        if (used[q] && used[q] !== li + 1 && !collar[l.a][q] && !collar[l.b][q]) block[q] = 1;
      }
      const path = layerRoute(pos[l.a][0], pos[l.a][1], pos[l.b][0], pos[l.b][1], hseed(world.seed, tag, li), block);
      route.push(path);
      // keep later passages clear of this one by its width and a margin
      // only the stretch of passage outside its rooms' collars keeps others away
      for (const [x, y] of path.filter(([x, y]) => !collar[l.a][y * CW + x] && !collar[l.b][y * CW + x])) for (let dy = -M; dy <= M; dy++) for (let dx = -M; dx <= M; dx++) {
        const nx = x + dx, ny = y + dy; if (nx < 0 || ny < 0 || nx > W || ny > H) continue;
        const q = ny * CW + nx;
        if (!used[q] && !collar[l.a][q] && !collar[l.b][q]) used[q] = li + 1;
      }
      L.links.push({ a: l.a, b: l.b, gate: l.gate, ok: path.length > 0, tiles: [] });
    });
    const land = CS(W, H), pass = CS(W, H);
    for (const S of blob) csOr(land, S);
    for (const path of route) for (const [x, y] of path) stampOct(pass, x, y, pr);
    if (style === 'under') {
      const outer = csOr(csCopy(land), pass); repair(outer, null); removeSmall(outer, 12);
      L.outer = outer; L.floor = morph(outer, K_SIMPLE, true);
    } else {
      repair(land, null);
      const all = csOr(csCopy(land), pass); repair(all, null); removeSmall(all, 12);
      L.island = csAnd(land, all); L.cloud = all; L.outer = all; L.floor = all;
    }
    const walk = new Uint8Array(NT);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (tileN(L.floor, x, y) === 4) walk[y * W + x] = 1;
    L.walk = walk;
    // ---- regions: each walkable tile goes to the nearest node centre along the floor
    const owner = new Int32Array(NT).fill(-1), q = [];
    const seedTile = i => { const [cx, cy] = pos[i]; let b = -1, bd = Infinity;
      for (let y = cy - 4; y <= cy + 4; y++) for (let x = cx - 4; x <= cx + 4; x++) if (x >= 0 && y >= 0 && x < W && y < H && walk[y * W + x]) { const d = Math.hypot(x + 0.5 - cx, y + 0.5 - cy); if (d < bd) { bd = d; b = y * W + x; } }
      return b; };
    // every room tile belongs to its node; passages are shared out from the rooms' edges
    lp.nodes.forEach((nd, i) => {
      const t = seedTile(i); L.nodes.push({ id: i, kind: nd.kind, x: pos[i][0], y: pos[i][1], r: rad[i], tile: t });
      for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) { const u = y * W + x; if (walk[u] && owner[u] < 0 && tileN(blob[i], x, y) === 4) { owner[u] = i; q.push(u); } }
      if (t >= 0 && owner[t] < 0) { owner[t] = i; q.push(t); }
    });
    // each passage's near half belongs to the room it leaves; what is left is shared out after
    route.forEach((path, li) => {
      const l = lp.links[li], n = path.length;
      path.forEach(([px, py], k) => {
        const o = 2 * k < n ? l.a : l.b;
        for (let dy = -pr - 1; dy <= pr; dy++) for (let dx = -pr - 1; dx <= pr; dx++) {
          const x = px + dx, y = py + dy; if (x < 0 || y < 0 || x >= W || y >= H) continue;
          const u = y * W + x; if (walk[u] && owner[u] < 0) { owner[u] = o; q.push(u); }
        }
      });
    });
    for (let h = 0; h < q.length; h++) {
      const u = q[h], x = u % W, y = (u / W) | 0;
      for (const [dx, dy] of C4) { const nx = x + dx, ny = y + dy; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue; const v = ny * W + nx; if (walk[v] && owner[v] < 0) { owner[v] = owner[u]; q.push(v); } }
    }
    L.owner = owner;
    for (const a of anchors) { const t = a.y * W + a.x; L.anchors.push({ node: a.node, tile: t, ok: walk[t] === 1 && owner[t] === a.node }); }
    // ---- links and gates: a gated link is closed across its crossing on the far side
    const blocked = new Int32Array(NT).fill(-1);
    L.links.forEach((l, li) => {
      for (let u = 0; u < NT; u++) {
        if (owner[u] !== l.b) continue;
        const x = u % W, y = (u / W) | 0;
        if (C4.some(([dx, dy]) => { const nx = x + dx, ny = y + dy; return nx >= 0 && ny >= 0 && nx < W && ny < H && owner[ny * W + nx] === l.a; })) l.tiles.push(u);
      }
      if (l.gate) for (const u of l.tiles) { blocked[u] = li; L.objs.push({ kind: 'lockgate', x: u % W, y: (u / W) | 0, item: l.gate, style }); }
    });
    // Two floor seeds grow contiguous subregions within the same room. Their shared
    // edge can carry scattered floor details without changing where the player can walk.
    const distance = (a, b) => Math.hypot(a % W - b % W, Math.floor(a / W) - Math.floor(b / W));
    const sub = new Int32Array(NT).fill(-1), decor = new Uint8Array(NT);
    const keep = new Set(L.anchors.map(a => a.tile)); for (const l of L.links) for (const u of l.tiles) keep.add(u);
    for (const nd of L.nodes) {
      const tiles = [];
      for (let u = 0; u < NT; u++) if (owner[u] === nd.id) tiles.push(u);
      nd.area = tiles.length;
      const seeds = [nd.tile];
      if (tiles.length >= 110) {
        const room = [nd.tile], seen = new Set(room);
        for (let i = 0; i < room.length; i++) for (const [dx, dy] of C4) {
          const u = room[i] + dx + dy * W;
          if (owner[u] !== nd.id || blocked[u] >= 0 || seen.has(u) ||
              Math.hypot(u % W - nd.x, Math.floor(u / W) - nd.y) > nd.r) continue;
          seen.add(u); room.push(u);
        }
        const far = room.reduce((a, b) => distance(b, nd.tile) > distance(a, nd.tile) ? b : a, nd.tile);
        if (far !== nd.tile) seeds.push(far);
      }
      const queue = seeds.slice();
      for (const tile of seeds) {
        const id = L.subs.length;
        L.subs.push({ id, node: nd.id, tile });
        sub[tile] = id;
      }
      for (let i = 0; i < queue.length; i++) {
        const u = queue[i];
        for (const [dx, dy] of C4) {
          const v = u + dx + dy * W;
          if (owner[v] !== nd.id || sub[v] >= 0) continue;
          sub[v] = sub[u]; queue.push(v);
        }
      }
      for (const u of tiles) {
        if (keep.has(u) || sub[u] !== sub[seeds[0]] || !C4.some(([dx, dy]) => {
          const v = u + dx + dy * W;
          return owner[v] === nd.id && sub[v] !== sub[u];
        })) continue;
        if (hash2(u % W, Math.floor(u / W), world.seed) < 0.26) {
          decor[u] = 1;
          L.objs.push({ kind: 'sep', x: u % W, y: Math.floor(u / W), style });
        }
      }
    }
    L.sub = sub; L.blocked = blocked;
    // ---- contents, by subregion: the entrances, the reward, foes and pots on free floor
    const taken = new Uint8Array(NT);
    for (const u of keep) taken[u] = 1;
    const put = (u, o) => { taken[u] = 1; L.objs.push(Object.assign({ x: u % W, y: (u / W) | 0 }, o)); };
    for (const a of L.anchors) {
      if (style === 'under') put(a.tile, { kind: 'ladder', node: a.node });
      else { L.objs.push({ kind: 'updraft', x: a.tile % W - 1, y: ((a.tile / W) | 0) - 1, w: 3, h: 3 }); for (let dy = -2; dy <= 2; dy++) for (let dx = -2; dx <= 2; dx++) taken[a.tile + dy * W + dx] = 1; }
    }
    const free = s => { const out = []; for (let u = 0; u < NT; u++) if (sub[u] === s && walk[u] && !taken[u] && !decor[u] && blocked[u] < 0) out.push(u); return out; };
    if (lp.rewardNode >= 0) {
      const nd = L.nodes[lp.rewardNode], f = L.subs.filter(t => t.node === nd.id).map(t => free(t.id)).reduce((p, q) => q.length > p.length ? q : p, []).sort((p, r) => Math.hypot(p % W - nd.x, ((p / W) | 0) - nd.y) - Math.hypot(r % W - nd.x, ((r / W) | 0) - nd.y));
      if (f.length) { put(f[0], { kind: 'chest', item: lp.reward }); L.reward = f[0]; }
    }
    for (const s of L.subs) {
      const f = R.shuffle(free(s.id)), nd = L.nodes[s.node], kd = LAYER_KINDS[nd.kind];
      const nFoe = Math.min(f.length >> 4, 1 + (f.length / 70 | 0));
      for (let i = 0; i < nFoe; i++) put(f.pop(), { kind: kd.foe });
      if (style === 'under') {
        const edge = f.filter(u => !taken[u] && C4.some(([dx, dy]) => !walk[u + dy * W + dx]));
        for (let i = 0; i < Math.min(2, edge.length); i++) put(edge[i], { kind: R.chance(0.5) ? 'pot' : 'torch' });
      }
    }
    return L;
  }
  // Tiles reachable in a layer from its given anchors; a gate opens when its item is held.
  function layerReach(L, starts, have) {
    const seen = new Uint8Array(NT), q = [];
    for (const t of starts) if (t >= 0 && L.walk[t]) { seen[t] = 1; q.push(t); }
    for (let h = 0; h < q.length; h++) {
      const u = q[h], x = u % W, y = (u / W) | 0;
      for (const [dx, dy] of C4) {
        const nx = x + dx, ny = y + dy; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
        const v = ny * W + nx; if (seen[v] || !L.walk[v]) continue;
        if (L.blocked[v] >= 0 && !(have && have.has(L.links[L.blocked[v]].gate))) continue;
        seen[v] = 1; q.push(v);
      }
    }
    return seen;
  }
  function underworld(world) {
    if (world._under) return world._under;
    const lp = world.plan.under;
    world._under = buildLayer(world, lp, lp.entrances, 'under', 800, 'Underworld');
    return world._under;
  }
  function skyLayer(world) {
    if (world._sky) return world._sky;
    const lp = world.plan.sky;
    world._sky = buildLayer(world, lp, lp.entrances, 'sky', 900, 'Sky');
    return world._sky;
  }
  function layerChecks(world, L, name, have) {
    const out = [], add = (n, ok, d) => out.push({ name: name + ': ' + n, ok, detail: d || '' });
    const lp = L.plan; if (!lp.nodes.length) return out;
    const footprintKind = L.kind === 'under' ? 'stairsDown' : 'updraft';
    const badA = lp.entrances.filter(e => {
      const tile = e.y * W + e.x;
      const f = world.T.footprints.find(f => f.kind === footprintKind && f.node === e.node);
      return !f || f.x + (f.w >> 1) !== e.x || f.y + (f.h >> 1) !== e.y ||
        world.owner[tile] !== e.region || world.T.tileT[tile] !== e.tier || !walkable(world.T, tile) ||
        !L.anchors.some(a => a.node === e.node && a.tile === tile && a.ok);
    });
    add('both ends meet at the planned tile', !badA.length && lp.entrances.length === L.anchors.length, badA.map(e => e.x + ',' + e.y).join(' / '));
    const badL = L.links.filter(l => !l.ok || !l.tiles.length);
    add('every link has a passage', !badL.length, badL.map(l => l.a + '–' + l.b).join(', '));
    const linked = new Set(L.links.map(l => Math.min(l.a, l.b) + ',' + Math.max(l.a, l.b))), lk = new Set();
    for (let u = 0; u < NT; u++) {
      if (L.owner[u] < 0) continue; const x = u % W, y = (u / W) | 0;
      for (const [dx, dy] of [[1, 0], [0, 1]]) { if (x + dx >= W || y + dy >= H) continue; const o = L.owner[u + dy * W + dx];
        if (o >= 0 && o !== L.owner[u] && !linked.has(Math.min(o, L.owner[u]) + ',' + Math.max(o, L.owner[u]))) lk.add(Math.min(o, L.owner[u]) + '–' + Math.max(o, L.owner[u])); }
    }
    add('regions meet only along links', !lk.size, [...lk].join(', '));
    const starts = L.anchors.map(a => a.tile), all = new Set(lp.links.map(l => l.gate).filter(Boolean));
    const full = layerReach(L, starts, all);
    const lostS = L.subs.filter(s => s.tile < 0 || !full[s.tile]).length;
    add('every region and subregion can be reached', lostS === 0, lostS ? lostS + ' subregions cut off' : '');
    const freeFloor = new Uint8Array(NT);
    for (const nd of L.nodes) {
      const room = L.subs.filter(s => s.node === nd.id);
      if (!room.length) continue;
      const start = room[0].tile, queue = [start];
      freeFloor[start] = 1;
      for (let h = 0; h < queue.length; h++) {
        const u = queue[h];
        for (const [dx, dy] of C4) {
          const v = u + dx + dy * W;
          if (L.owner[v] !== nd.id || !L.walk[v] || L.blocked[v] >= 0 || freeFloor[v]) continue;
          freeFloor[v] = 1; queue.push(v);
        }
      }
    }
    const lockedSubs = L.subs.filter(s => !freeFloor[s.tile]);
    add('subregions connect within their own region without keys', !lockedSubs.length, lockedSubs.map(s => s.id).join(', '));
    if (lp.reward) {
      const without = layerReach(L, starts, new Set()), withHave = layerReach(L, starts, have);
      add('the reward is placed', L.reward !== undefined);
      if (lp.gate) add('the gate holds back the reward until ' + lp.gate, L.reward !== undefined && !without[L.reward] && full[L.reward]);
      add('the reward can be won with items from the surface', L.reward !== undefined && !!withHave[L.reward]);
    }
    if (L.anchors.length > 1) {
      const r0 = layerReach(L, [L.anchors[0].tile], new Set());
      add('joins its two stairs without items', L.anchors.every(a => r0[a.tile]));
    }
    return out;
  }
  // Small cave interiors behind item and heart cave mouths.
  function caveInterior(world, m) {
    const R = Rng(hseed(world.seed, 650, m.door));
    const w = 18, h = 14, mask = new Uint8Array(w * h);
    const cx = w / 2, cy = h / 2 - 0.5;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const dx = (x + 0.5 - cx) / (w / 2 - 1.5), dy = (y + 0.5 - cy) / (h / 2 - 1.5);
      if (dx * dx + dy * dy <= 1 + 0.25 * fbm(x * 0.3, y * 0.3, hseed(world.seed, 651, m.door), 2) - 0.12) mask[y * w + x] = 1;
    }
    const outer = octCover(mask, w, h, R, 3, 2, 3);
    // the way in from the mouth at the bottom middle
    for (let y = Math.floor(cy); y <= h; y++) for (let x = (w >> 1) - 2; x <= (w >> 1) + 2; x++) cs1(outer, x, y, 1);
    repair(outer, null);
    const floor = morph(outer, K_SIMPLE, true);
    for (let x = (w >> 1) - 1; x <= (w >> 1) + 1; x++) { cs1(floor, x, h, 1); cs1(floor, x, h - 1, 1); cs1(outer, x, h, 1); }
    // the chest stands on the floor tile farthest from the way in; torches flank the way in
    const fl = (x, y) => x >= 0 && y >= 0 && x < w && y < h && tileN(floor, x, y) === 4;
    const dist = new Int32Array(w * h).fill(-1), q = [(h - 1) * w + (w >> 1)]; dist[q[0]] = 0; let far = q[0];
    for (let i = 0; i < q.length; i++) { const u = q[i], x = u % w, y = (u / w) | 0; if (dist[u] > dist[far]) far = u;
      for (const [dx, dy] of C4) { const nx = x + dx, ny = y + dy; if (fl(nx, ny) && dist[ny * w + nx] < 0) { dist[ny * w + nx] = dist[u] + 1; q.push(ny * w + nx); } } }
    const objs = [{ kind: 'chest', x: far % w, y: (far / w) | 0, item: m.item }];
    for (const dx of [-3, 3]) for (let y = h - 3; y > 1; y--) if (fl((w >> 1) + dx, y)) { objs.push({ kind: 'torch', x: (w >> 1) + dx, y }); break; }
    return { kind: 'cave', w, h, outer, floor, objs, title: (m.kind === 'heart' ? 'Heart cave' : 'Item cave') + (m.item ? ' (' + m.item + ')' : '') };
  }

  // ================================================================ checks
  function progression(world) {
    const { plan, T, L, S } = world;
    const have = new Set(), got = { dungeons: new Set(), caves: new Set(), sky: false };
    const startTile = L.anchors[plan.start];
    if (startTile < 0) return { ok: false, detail: 'no start' };
    let reach = null;
    const extraStarts = new Set([startTile]);
    for (let it = 0; it < 12; it++) {
      reach = reachFrom(T, [...extraStarts], g => have.has(plan.gates[g].item));
      const before = have.size + got.dungeons.size + extraStarts.size;
      for (const f of T.footprints) if (f.kind === 'dungeon' && reach[f.door + W]) { got.dungeons.add(f.dungeon); have.add(plan.dungeons[f.dungeon].item); }
      for (const m of S.mouths) if (reach[m.front]) {
        got.caves.add(m.cave); if (m.item) have.add(m.item);
      }
      for (const f of T.footprints) if (f.kind === 'updraft' && reach[(f.y + 1) * W + f.x + 1] && (!plan.sky.needs || have.has(plan.sky.needs))) got.sky = true;
      if (have.size + got.dungeons.size + extraStarts.size === before) break;
    }
    const missingR = plan.regions.filter(r => L.anchors[r.id] < 0 || !reach[L.anchors[r.id]]).map(r => r.id);
    const missingD = plan.dungeons.filter(d => !got.dungeons.has(d.id)).map(d => d.id);
    return { ok: !missingR.length && !missingD.length, missingR, missingD, items: [...have], sky: got.sky };
  }
  // Moves between regions that are not along a planned link.
  function leaks(world) {
    const { plan, T, owner } = world;
    const linked = new Set(plan.links.map(l => Math.min(l.a, l.b) + ',' + Math.max(l.a, l.b)));
    const bad = new Set();
    for (let u = 0; u < NT; u++) {
      if (!walkable(T, u)) continue;
      const x = u % W, y = (u / W) | 0;
      for (const d of DIRS) {
        const nx = x + d[0], ny = y + d[1]; if (nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
        const v = ny * W + nx; if (owner[v] === owner[u] || owner[v] < 0) continue;
        if (!canStep(T, u, v, d[0], d[1], null)) continue;
        const k = Math.min(owner[u], owner[v]) + ',' + Math.max(owner[u], owner[v]);
        if (!linked.has(k)) bad.add(k);
      }
    }
    return [...bad];
  }
  function runChecks(world) {
    const { plan, T, L, S } = world;
    const out = [];
    const add = (name, ok, detail) => out.push({ name, ok, detail: detail || '' });
    add('Plan can be completed', plan.solvable);
    let tv = 0; const tdet = [];
    for (let t = 1; t <= PLAN_MAXT; t++) { const a = violations(T.toe[t]), b = violations(T.crest[t]); tv += a + b; if (a + b) tdet.push('tier ' + t + ': ' + a + ' toe, ' + b + ' crest'); }
    add('Edges turn 45° at most', tv === 0, tdet.join('; '));
    let nest = 0;
    for (let t = 2; t <= PLAN_MAXT; t++) { const allow = morph(T.crest[t - 1], SQ1, true); for (let i = 0; i < allow.a.length; i++) if (T.toe[t].a[i] && !allow.a[i]) nest++; }
    add('Each shelf sits inside the one below', nest === 0, nest ? nest + ' corners outside' : '');
    let thin = 0; for (let t = 2; t <= PLAN_MAXT; t++) for (const c of components(T.toe[t])) if (!c.some(p => T.crest[t].a[p])) thin++;
    { // the wall rule: a crest corner has its toe corner 1 up, 2 down, 1 left or right, or one diagonal step down-left or down-right
      let lost = 0, extra = 0, loose = 0;
      const inland = morph(T.coast, octOffsets(3), true);
      for (let t = 1; t <= PLAN_MAXT; t++) {
        if (!T.toe[t]) continue;
        const er = morph(T.toe[t], K_OVER, true), reach = morph(T.crest[t], K_OVER, false);
        for (let i = 0; i < er.a.length; i++) { if (t === 1 && !inland.a[i]) continue; if (er.a[i] && !T.crest[t].a[i]) lost++; if (T.crest[t].a[i] && !er.a[i]) extra++; if (T.toe[t].a[i] && !reach.a[i]) loose++; }
      }
      add('Every wall is exactly the rule: 1 up, 2 down, 1 sideways, diagonal below', lost + extra + loose === 0, lost + extra + loose ? `${lost} crest corners missing, ${extra} not backed by a toe, ${loose} toe corners with no crest` : '');
    }
    add('Every shelf has ground on top', thin === 0, thin ? thin + ' shelves with no top' : '');
    const missTier = plan.regions.filter(r => { let n = 0; for (let i = 0; i < NT; i++) if (world.owner[i] === r.id && T.tileT[i] === r.tier) n++; return n < 40; }).map(r => r.id);
    add('Regions reach their planned height', !missTier.length, missTier.length ? 'regions ' + missTier.join(', ') : '');
    const visited = new Uint8Array(NT);
    let brokenAreas = 0;
    for (const area of S.subs) {
      if (S.sub[area.seed] !== area.id) { brokenAreas++; continue; }
      const tiles = [area.seed];
      visited[area.seed] = 1;
      for (let h = 0; h < tiles.length; h++) {
        const u = tiles[h], x = u % W, y = Math.floor(u / W);
        for (const [dx,dy] of C4) {
          const nx = x + dx, ny = y + dy, v = ny * W + nx;
          if (nx < 0 || nx >= W || ny < 0 || ny >= H || visited[v] || S.sub[v] !== area.id) continue;
          visited[v] = 1; tiles.push(v);
        }
      }
      if (tiles.length !== area.size) brokenAreas++;
    }
    const misplaced = S.sub.reduce((n,id,i) => {
      const wrong = T.tileK[i] === TL.SEA ? id >= 0 : !visited[i] || S.subs[id]?.region !== world.owner[i];
      return n + Number(wrong);
    }, 0);
    add('Every land tile belongs to a connected subregion', !brokenAreas && !misplaced,
      brokenAreas || misplaced ? brokenAreas + ' broken areas, ' + misplaced + ' misplaced tiles' : '');
    add('Subregion markers can be walked across', S.objs.every(o => o.sep !== 'sub' || !BLOCKS[o.kind]));
    const landingsCount = plan.under.entrances.length + plan.sky.entrances.length;
    const fpWant = plan.towns.length + plan.dungeons.length + landingsCount;
    add('Towns, dungeons and updraft have room', T.footprints.length === fpWant, T.footprints.length + ' of ' + fpWant + ' placed');
    { const bare = T.footprints.filter(f => f.kind === 'town' && !world.C.houses.some(h => h.x >= f.x && h.x < f.x + f.w && h.y >= f.y && h.y < f.y + f.h)).length;
      add('Every town has houses', bare === 0, bare ? bare + ' towns without houses' : ''); }
    const badL = L.links.filter(l => !l.ok), thr = L.links.filter(l => l.through);
    add('Every planned link has a route', !badL.length, badL.map(l => l.a + '–' + l.b).join(', '));
    add('Routes stay in their two regions', !thr.length, thr.map(l => l.a + '–' + l.b).join(', '));
    const gm = L.links.filter(l => l.gate !== null && l.ok && !l.gateTiles.length);
    add('Every gate sits on its route', !gm.length, gm.map(l => l.a + '–' + l.b).join(', '));
    const lk = leaks(world);
    add('No way between unlinked regions', !lk.length, lk.join('; '));
    const caveMiss = plan.caves.length - S.mouths.length;
    add('Every planned cave has a mouth', caveMiss === 0, caveMiss ? caveMiss + ' missing' : '');
    const stairMiss = plan.under.entrances.length - T.footprints.filter(f => f.kind === 'stairsDown').length;
    add('Every stair down to the underworld is cut', stairMiss === 0, stairMiss ? stairMiss + ' missing' : '');
    const nb = S.nets.filter(n => !n.ok);
    add('Every entrance has a path', !nb.length, nb.map(n => n.poi.kind + ' in ' + n.poi.region).join(', '));
    const pr = progression(world);
    add('World can be completed on foot', pr.ok, (pr.missingR && pr.missingR.length ? 'regions ' + pr.missingR.join(', ') + ' ' : '') + (pr.missingD && pr.missingD.length ? 'dungeons ' + pr.missingD.join(', ') : ''));
    const reach = reachFrom(T, L.anchors.filter(a => a >= 0), () => true);
    const badForms = T.landforms.filter(f => {
      if (f.kind === 'pool') return T.tileK[f.tile] !== TL.WATER;
      return world.owner[f.tile] !== f.region || T.tileT[f.tile] !== f.tier ||
        !reach[f.tile] || f.stairs.length < 2 || f.stairs.some(m => !reach[m.from] || !reach[m.to]);
    });
    add('Landforms have open water or two walkable stairways', !badForms.length,
      badForms.map(f => f.kind + ' in ' + f.region).join(', '));
    const lostDoors = world.C.houses.filter(h => !reach[h.door + W]).length;
    add('Every house door can be reached', lostDoors === 0, lostDoors ? lostDoors + ' doors' : '');
    const lostCh = world.C.chests.filter(c => c && !reach[c.tile]).length;
    add('Every chest can be reached', lostCh === 0, lostCh ? lostCh + ' chests' : '');
    return out;
  }
  function dungeonWalkable(m) {
    const {w, h} = m, terrain = new Uint8Array(w * h);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++)
      if (tileN(m.floor, x, y) === 4) terrain[y * w + x] = 1;
    const keys = new Map(), goals = [];
    for (const o of m.objs) {
      const door = o.kind === 'door', item = o.kind === 'key' || o.kind === 'bigkey';
      const code = door && o.lock ? (o.lock === 'key' ? 2 : 3) : o.kind === 'pit' || o.kind === 'block' ? 0 : 1;
      for (let y = o.y; y < o.y + o.h; y++) for (let x = o.x; x < o.x + o.w; x++) {
        const i = y * w + x;
        if (!terrain[i]) return false;
        if (code !== 1) terrain[i] = code;
      }
      if (item) keys.set(o.kind, o.y * w + o.x);
      if (o.kind === 'boss' || o.kind === 'chest') goals.push(o.y * w + o.x);
    }
    function walk(access) {
      const q = [m.entry], seen = new Uint8Array(w * h); seen[m.entry] = 1;
      for (let i = 0; i < q.length; i++) {
        const u = q[i], x = u % w, y = Math.floor(u / w);
        for (const [dx, dy] of C4) {
          const v = u + dx + dy * w;
          if (x + dx < 0 || x + dx >= w || y + dy < 0 || y + dy >= h || seen[v] || !terrain[v] || terrain[v] > access) continue;
          seen[v] = 1; q.push(v);
        }
      }
      return seen;
    }
    if (!walk(1)[keys.get('key')] || !walk(2)[keys.get('bigkey')]) return false;
    const reached = walk(3);
    return goals.length === 2 && goals.every(i => reached[i]) && m.rooms.every(r => reached[r.cy * w + r.cx]);
  }
  function deepChecks(world) {
    const out = [];
    const dun = world.plan.dungeons.map(d => dungeonInterior(world, d));
    const badDungeons = dun.filter(d => !d.solvable || !dungeonWalkable(d));
    out.push({ name: 'Dungeon keys and rewards can be reached on foot', ok: !badDungeons.length, detail: badDungeons.map(d => d.title).join(', ') });
    // progression across layers: what the surface gives, then each layer with those items
    const pr = progression(world), have = new Set(pr.items);
    const caves = world.sub.mouths.map(m => caveInterior(world, m));
    const badC = caves.filter(c => !c.objs.some(o => o.kind === 'chest' && tileN(c.floor, o.x, o.y) === 4));
    out.push({ name: 'Every cave has its chest on the floor', ok: !badC.length, detail: badC.map(c => c.title).join(', ') });
    const U = underworld(world);
    out.push(...layerChecks(world, U, 'Underworld', have));
    const surfaceReach = reachFrom(world.T, [world.L.anchors[world.plan.start]], g => have.has(world.plan.gates[g].item));
    const stairsReached = U.anchors.every(a => surfaceReach[a.tile]);
    if (U.anchors.length) out.push({ name: 'Underworld: its stairs can be reached on foot', ok: stairsReached, detail: '' });
    const K = skyLayer(world);
    out.push(...layerChecks(world, K, 'Sky', have));
    out.push({ name: 'Sky: the updraft can be used on foot', ok: !!pr.sky, detail: world.plan.sky.needs ? 'needs ' + world.plan.sky.needs : '' });
    return out;
  }

  // ================================================================= world
  const STAGES = ['Plan', 'Terrain', 'Regions and links', 'Subregions and separators', 'Contents', 'Objects', 'Underworld and sky'];
  function generateIsland(seed) {
    const plan = makePlan(seed),
      T = buildTerrain(plan),
      owner = cutRegions(plan, T);
    const L = buildLinks(plan, T, owner);
    joinRegionFragments(owner, plan.n);
    const S = buildSubregions(plan, T, owner, L);
    const terrain = T.snap2.slice();
    for (const f of T.landforms)
      for (const stair of f.stairs || []) {
        for (const tile of stair.tiles) terrain.fill(TK.STAIR, tile * 4, tile * 4 + 4);
      }
    return { seed, W, H, plan, T, owner, L, S, sub: S, terrain };
  }

  // Cut the corner of a territory where both adjacent cells belong to its
  // neighbour. The same test defines point ownership and the exported image.
  function cornerCell(ids, i, across, down, ax, ay) {
    if (ax + ay <= 0.5 || ids[i + across] === ids[i] ||
        ids[i + across] !== ids[i + down] || ids[i + across + down] === ids[i]) return i;
    return i + (ax > ay ? across : down);
  }

  // Fit each arc of the original contour with a straight run and a 45° run,
  // in whichever order follows the arc more closely. Retain the biggest bend
  // and subdivide if either fit would stray too far from the original terrain.
  function straightContour(loop, tolerance) {
    const points = loop.map(({p}) => [p[0] / 2, p[1] / 2]);
    const n = points.length, result = [];
    // Keep the extremities of the landform in all eight directions. This
    // protects narrow ridges from collapsing into a single diagonal line.
    const anchors = new Set();
    for (const [dx, dy] of DIRS) {
      let best = -Infinity, index = 0;
      for (let i = 0; i < n; i++) {
        const [x,y] = points[i];
        const score = x*dx + y*dy + (y*dx - x*dy) * (Math.SQRT2 - 1);
        if (score > best) { best = score; index = i; }
      }
      anchors.add(index);
    }
    if (anchors.size < 3) return points;
    const stops = [...anchors].sort((a,b) => a-b);
    stops.push(stops[0]+n);
    function fit(start, end) {
      const a = points[start % n], b = points[end % n];
      if (end === start + 1) { result.push(a); return; }
      const u = Math.abs(b[0]-a[0]) >= Math.abs(b[1]-a[1]) ? 0 : 1, v = 1-u;
      const length = Math.abs(b[u]-a[u]), rise = Math.abs(b[v]-a[v]);
      const du = Math.sign(b[u]-a[u]), dv = Math.sign(b[v]-a[v]) || 1;
      let firstError = 0, lastError = 0, firstSplit, lastSplit;
      for (let i = start+1; i < end; i++) {
        const p = points[i % n];
        const x = (p[u]-a[u])*du, y = (p[v]-a[v])*dv;
        const overhang = Math.max(-x, x-length, 0);
        const first = Math.max(overhang, Math.abs(y-Math.min(rise, Math.max(0,x))));
        const last = Math.max(overhang, Math.abs(y-Math.max(0, Math.min(rise,x-length+rise))));
        if (first > firstError) { firstError = first; firstSplit = i; }
        if (last > lastError) { lastError = last; lastSplit = i; }
      }
      const diagonalFirst = firstError < lastError;
      // Fractional settings change the chance of keeping a bend. A given
      // arc keeps its draw as the slider moves and consumes no world RNG.
      const limit = tolerance + hash2(a[0], a[1], hseed(b[0], b[1]));
      if (Math.min(firstError, lastError) > limit) {
        const split = diagonalFirst ? firstSplit : lastSplit;
        fit(start,split);
        fit(split,end);
        return;
      }
      result.push(a);
      if (rise && length > rise) {
        const turn = [0,0];
        turn[u] = a[u] + du*(diagonalFirst ? rise : length-rise);
        turn[v] = diagonalFirst ? b[v] : a[v];
        result.push(turn);
      }
    }
    for (let i = 1; i < stops.length; i++) fit(stops[i-1],stops[i]);
    return result;
  }

  // Repair leaves a minimal 45° bevel at a sharp turn. Between long
  // slopes that can look like a spike. Extend the bevel along both slopes,
  // leaving room on each for the next turn and for narrow landforms.
  function softenTurns(mask, tolerance, allow) {
    if (tolerance < 1) return;
    let changed = false;
    const contours = outlinesOf(mask).map(loop => {
      const corners = loop.map(({p}) => [p[0] / 2, p[1] / 2]);
      // The outside edge of the lowland mask is a temporary frame.
      if (corners.some(([x,y]) => x === 0 || y === 0 || x === mask.w || y === mask.h)) return corners;
      const lengths = loop.map(({p,q}) => Math.max(Math.abs(q[0]-p[0]), Math.abs(q[1]-p[1])) / 2);
      for (let i = 0; i < loop.length; i++) {
        const prev = (i + loop.length - 1) % loop.length, next = (i + 1) % loop.length;
        const turn = (loop[i].d - loop[prev].d + 8) % 8;
        if ((turn !== 1 && turn !== 7) || (loop[next].d - loop[i].d + 8) % 8 !== turn) continue;

        // Only widen a short edge between two turns of the same sign.
        // Pulling back one step on each side adds two cells to an axial
        // bevel, or one diagonal step between horizontal and vertical sides.
        const room = Math.min(lengths[prev], lengths[next]);
        const diagonal = loop[i].d % 2;
        const target = Math.min(1.6 * tolerance, 0.8 * room) / (diagonal ? Math.SQRT2 : 1);
        const trim = Math.min(Math.floor((room - 1) / 2),
          Math.round((target - lengths[i]) / (diagonal ? 1 : 2)));
        if (trim < 1) continue;
        for (let k = 0; k < 2; k++) {
          corners[i][k] -= trim * DIRS[loop[prev].d][k];
          corners[next][k] += trim * DIRS[loop[next].d][k];
        }
        changed = true;
      }
      return corners;
    });
    if (!changed) return;
    fillContours(mask, contours);
    if (allow) csAnd(mask, allow);
    repair(mask, allow);
  }

  function straightenContours(mask, tolerance) {
    if (!tolerance) return;
    fillContours(mask, outlinesOf(mask).map(loop => {
      // On a small knoll the mainland fitting tolerance would leave only
      // the eight compass extremes. Let short contours keep more of their
      // original spurs and hollows, with a different draw per contour.
      const perimeter = loop.reduce((sum,{p,q}) => sum + Math.hypot(p[0]-q[0],p[1]-q[1])/2,0);
      const [x,y] = loop[0].p;
      const local = perimeter / (35 + 100 * hash2(x,y,463));
      const limit = Math.min(tolerance, local ** 2);
      return straightContour(loop,limit);
    }));
  }

  function fillContours(mask, contours) {
    const crossings = Array.from({length:mask.ch}, () => []);
    mask.a.fill(0);
    for (const points of contours) {
      for (let i = 0; i < points.length; i++) {
        const [x,y] = points[i], [u,v] = points[(i+1) % points.length];
        // Include corners on the contour. Count each crossing once, including
        // on the rims of holes, so that depressions stay hollow.
        const dx = Math.sign(u-x), dy = Math.sign(v-y);
        const steps = Math.max(Math.abs(u-x), Math.abs(v-y));
        for (let k = 0; k < steps; k++) {
          const xx = x+k*dx, yy = y+k*dy;
          mask.a[yy*mask.cw+xx] = 1;
          if (dy > 0) crossings[yy].push(xx);
          if (dy < 0) crossings[yy-1].push(xx+dx);
        }
      }
    }
    for (let y = 0; y < mask.ch; y++) {
      const xs = crossings[y].sort((a,b) => a-b);
      for (let j = 1; j < xs.length; j += 2)
        mask.a.fill(1,y*mask.cw+xs[j-1],y*mask.cw+xs[j]+1);
    }
  }

  // The fitted coastline is shared by climate sampling, the climate
  // preview and all later wall passes. It depends only on land coverage.
  function atlasCoast(cols,rows,land) {
    const coast=CS(cols,rows),a=coast.a;
    for (let i=0;i<land.length;i++) if (land[i]) {
      const j=i+Math.floor(i/cols);
      a[j]++; a[j+1]++; a[j+coast.cw]++; a[j+coast.cw+1]++;
    }
    for (let j=0;j<a.length;j++) a[j]=+(a[j]>=2);
    repair(coast,null);
    return coast;
  }

  // The atlas uses the overworld's corner sets, settled toes and crest-to-toe
  // face polygons. Survey spacing affects the length of an edge, never its wall depth.
  function atlasShelves(grid, tolerance = 0, seed = 0, coast = atlasCoast(grid.cols,grid.rows,grid.surface)) {
    const { cols, rows, pitch, surface } = grid;
    const material = new Uint8Array(cols * rows * 4);
    const faces = [],
      waterMask = CS(cols, rows);
    const hasBasin = surface.includes(1);
    // On coarse surveys a single cell can hold several native wall faces.
    const inset = pitch > 1 ? new Uint8Array(coast.a.length) : null;
    const toes = [],
      crests = [];
    let top = 1;
    for (const m of surface) if (m) top = Math.max(top, (m-1) % (MAXT+1));
    for (let tier = 1; tier <= top; tier++) toes[tier] = CS(cols, rows);
    for (let y = 0; y <= rows; y++)
      for (let x = 0; x <= cols; x++) {
        const i = y * coast.cw + x;
        let dry = 0,
          wet = 0,
          height = 0;
        for (let yy = Math.max(0, y - 1); yy < Math.min(rows, y + 1); yy++)
          for (let xx = Math.max(0, x - 1); xx < Math.min(cols, x + 1); xx++) {
            const m = surface[yy * cols + xx];
            if (m) {
              dry++;
              height += (m - 1) % (MAXT + 1);
            }
            if (m > MAXT + 1) wet++;
          }
        waterMask.a[i] = +(wet > 0);
        const z = dry ? height / dry : 0;
        toes[1].a[i] = +(!dry || z >= 0.5);
        for (let t = 2; t <= top; t++) toes[t].a[i] = +(dry >= 2 && z >= t - 0.5);
      }
    for (let t = 1; t <= top; t++) {
      const toe = toes[t];
      if (t === 1 && !hasBasin) {
        toes[t] = crests[t] = coast;
        continue;
      }
      if (!toe.a.includes(1)) {
        crests[t] = toe;
        continue;
      }
      // An elevated coast can meet the water directly. Its first wall
      // sits inside the fitted shore, still clear of any inland hollow.
      const allow = t === 1 ? null : t === 2 && crests[1] === coast
        ? coast : morph(crests[t - 1], SQ1, true);
      if (t===2 && allow!==coast) csAnd(allow,coast);
      // Usually leave walkable ground between ledges. Where a steep slope
      // reaches the previous crest, a shared draw along the rock face can
      // let the next toe meet it. Keep each upper tier within the crest below.
      if (t >= 3 && pitch === 1) {
        const lower = crests[t-1].a;
        for (let i=0; i<allow.a.length; i++) {
          if (!lower[i] || allow.a[i]) continue;
          if (fbm((i % toe.cw)/23, Math.floor(i/toe.cw)/23, seed+585, 2) > 0.63)
            allow.a[i] = 1;
        }
      }
      straightenContours(toe, tolerance);
      const requested = inset && t >= 3 ? toe.a.slice() : null;
      if (allow) csAnd(toe, allow);
      repair(toe, allow);
      softenTurns(toe, tolerance, allow);
      if (t === 1) {
        // A basin's wall extends out from the hollow. Keep its full depth
        // plus a strip of ground inside the newly fitted shoreline.
        const inland = distT(coast.a, coast.cw, coast.ch);
        for (let i = 0; i < inland.length; i++)
          if (inland[i] <= 4) toe.a[i] = 1;
        repair(toe, null);
      }
      // At coarse pitch, fit a steep outcrop as one footprint. Only
      // carry a contour upward if the next tier covers much of it. Each
      // extra face uses one native wall depth of the available inset.
      if (inset && t >= 3) {
        const lower = toes[t-1];
        for (const group of components(lower)) {
          const base = group[0], offset = inset[base]+1;
          let above = 0;
          for (const i of group) above += requested[i];
          const chance = (offset === 1 ? 0.10 : 0.38) * (above/group.length)**4;
          const stack = offset < pitch && hash2(base,seed,585+t) < chance;
          for (const i of group) {
            inset[i] = stack ? offset : 0;
            if (stack) toe.a[i] = 1;
          }
        }
      }
      // Two ridges can meet at the toe while their crests remain
      // separate. Retry just the unmatched contour one cell farther in,
      // so a pinched neck never removes an entire ring of wall faces.
      let quads;
      while (true) {
        crests[t] = settle(toe);
        const unmatched=[];
        quads=faceQuads({toe:toes,crest:crests},t,unmatched);
        let cut=false;
        for (const loop of unmatched) {
          if (t===1 && loop.some(({p:[x,y]})=>!x || !y || x===2*cols || y===2*rows)) continue;
          for (const {p,q,d} of loop) {
            const [dx,dy]=DIRS[d];
            for (let x=p[0],y=p[1]; x!==q[0] || y!==q[1]; x+=dx,y+=dy) {
              if ((x|y)&1) continue;
              const j=(y/2)*toe.cw+x/2;
              if (toe.a[j]) { toe.a[j]=0; cut=true; }
            }
          }
        }
        if (!cut) break;
        repair(toe,csCopy(toe));
      }
      for (const q of quads) {
        const [a, b, c, d] = q.poly;
        // The exterior rim of the temporary lowland mask is offshore.
        if (
          t === 1 &&
          (q.x0 <= 3 || q.y0 <= 3 || q.x1 >= cols - 3 || q.y1 >= rows - 3) &&
          !surface[Math.min(rows - 1, Math.floor((a[1] + b[1]) / 2)) * cols + Math.min(cols - 1, Math.floor((a[0] + b[0]) / 2))]
        )
          continue;
        const offset = inset ? inset[a[1]*toe.cw+a[0]] : 0;
        const along = (p, q, n) => [p[0]*pitch + n*(q[0]-p[0]), p[1]*pitch + n*(q[1]-p[1])];
        faces.push({
          f: q.f,
          tier: t,
          poly: [
            along(a,d,offset), along(b,c,offset),
            along(b,c,offset+1), along(a,d,offset+1)
          ]
        });
      }
    }
    for (let y = 0; y < rows; y++)
      for (let x = 0; x < cols; x++)
        for (let k = 0; k < 4; k++) {
          if (!triIn(coast, x, y, k)) continue;
          let t = top;
          while (t && !triIn(toes[t], x, y, k)) t--;
          material[(y * cols + x) * 4 + k] = 1 + t + (triIn(waterMask, x, y, k) ? MAXT + 1 : 0);
        }
    return {material, faces};
  }

  // River footprints live on the native tile lattice, even if a large
  // world uses a coarser survey. The four bits are N, E, S, W in triIn order.
  // The only nonempty shapes are a square or a pair of adjacent triangles.
  function atlasRiverTiles(grid, level, material, walls) {
    const {cols, rows, pitch} = grid;
    const stride = cols * pitch, height = rows * pitch;
    const tiles = new Uint8Array(stride * height);
    const centreTiles=new Set(), spill=new Set();
    const half = bits => bits === 3 || bits === 6 || bits === 12 || bits === 9;
    function put(x, y, bits) {
      const i = y * stride + x;
      const merged = tiles[i] | bits;
      tiles[i] = half(merged) ? merged : 15;
    }
    function available(x, y, tier) {
      if (x < 0 || y < 0 || x >= stride || y >= height) return 0;
      const i = Math.floor(y/pitch) * cols + Math.floor(x/pitch);
      if (level[i]) return level[i] === tier ? 15 : 0;
      // A wall or the coast can pass through this survey cell. Resolve
      // its actual tile halves before allocating any extra width.
      let bits = 0;
      for (let k=0; k<4; k++) {
        const [dx,dy] = DIRS[(k*2+6)&7];
        const px = x + 0.5 + dx/3, py = y + 0.5 + dy/3;
        const u = px/pitch - i%cols - 0.5, v = py/pitch - Math.floor(i/cols) - 0.5;
        const side = Math.abs(v) >= Math.abs(u) ? (v < 0 ? 0 : 2) : u < 0 ? 3 : 1;
        if (material[4*i+side] === tier && !walls.at(px,py)) bits |= 1<<k;
      }
      return bits === 15 || half(bits) ? bits : 0;
    }
    function paint(x, y, tier, shape) {
      const room = available(x,y,tier);
      // A single common triangle cannot support a diagonal bank.
      if ((room & shape) === shape) put(x,y,shape);
      else if (shape === 15 && room) put(x,y,room);
    }
    // Resolve the coastline on the native grid. A coarse diagonal cell
    // contains land tiles, sea tiles and a row of exact diagonal halves.
    function seaMask(x,y) {
      if (x<0 || y<0 || x>=stride || y>=height) return 0;
      const i=Math.floor(y/pitch)*cols+Math.floor(x/pitch);
      if (level[i] || !material.length) return 0;
      const j=4*i;
      let bits=0;
      for(let k=0;k<4;k++) if (!material[j+k]) bits|=1<<k;
      return nativeMask(bits,x,y);
    }
    function nativeMask(mask,x,y) {
      if (!mask || mask===15) return mask;
      const u=x%pitch, v=y%pitch;
      const inside = mask===3 ? u-v : mask===12 ? v-u :
        mask===6 ? u+v+1-pitch : pitch-1-u-v;
      return inside>0 ? 15 : inside===0 ? mask : 0;
    }
    function outlet(from,to,width) {
      line(from,to,width);
      node(to).ocean=true;
    }
    // All banks use lattice vertices. A cross section spans whole lanes.
    // Turns, forks and drops are bounded by the same four pairs of planes
    // (horizontal, vertical and both diagonals).
    function polygon(points,tier,clip) {
      const xs=points.map(p=>p[0]), ys=points.map(p=>p[1]);
      const sum=points.map(([x,y])=>x+y), diff=points.map(([x,y])=>x-y);
      const lo=Math.min(...sum), hi=Math.max(...sum), left=Math.min(...diff), right=Math.max(...diff);
      const [x0,y0,x1,y1]=clip || [0,0,stride,height];
      const startX=Math.max(x0,Math.min(...xs)), startY=Math.max(y0,Math.min(...ys));
      const endX=Math.min(x1,Math.max(...xs)), endY=Math.min(y1,Math.max(...ys));
      const inside=(x,y)=>x+y>=lo && x+y<=hi && x-y>=left && x-y<=right;
      for (let y=startY;y<endY;y++)
        for (let x=startX;x<endX;x++) {
          const a=inside(x,y), b=inside(x+1,y), c=inside(x+1,y+1), d=inside(x,y+1);
          if (a+b+c+d<3) continue;
          const bits=!a ? 6 : !b ? 12 : !c ? 9 : !d ? 3 : 15;
          if (tier) paint(x,y,tier,bits);
          else { spill.add(y*stride+x); put(x,y,bits); }
        }
      return ([x,y])=>x>=startX && x<=endX && y>=startY && y<=endY && inside(x,y);
    }

    // Keep the route graph until all incoming and outgoing widths are
    // known. Only a simple continuation can be folded into a longer run.
    const nodes=new Map();
    function node([x,y]) {
      const id=(2*stride+1)*2*y+2*x;
      if (!nodes.has(id)) nodes.set(id,{x,y,links:[],banks:[]});
      return nodes.get(id);
    }
    function line(from,to,width) {
      const tier=level[Math.floor(from[1]/pitch)*cols+Math.floor(from[0]/pitch)];
      const a=node(from), b=node(to);
      const dx=b.x-a.x, dy=b.y-a.y;
      if (!dx && !dy) return paint(Math.floor(a.x),Math.floor(a.y),tier,15);
      const edge={a,b,dx,dy,width,tier};
      a.links.push(edge);
      b.links.push(edge);
    }
    function reaches() {
      const starts=[];
      for (const n of nodes.values()) {
        if (!n.drop && n.links.length===2) {
          const [a,b]=n.links;
          const straight=a.dx*b.dy===a.dy*b.dx && a.dx*b.dx+a.dy*b.dy>0;
          if (straight && a.width===b.width && a.tier===b.tier) {
            if (a.b===n && b.a===n) { a.next=b; continue; }
            if (b.b===n && a.a===n) { b.next=a; continue; }
          }
        }
        for (const e of n.links) if (e.a===n) starts.push(e);
      }
      return starts.map(edge=>{
        let end=edge;
        while (end.next) end=end.next;
        return {a:edge.a,b:end.b,width:edge.width,tier:edge.tier};
      });
    }
    function sweep(steps=Steps.idle,preview=()=>{}) {
      const runs=steps.run('reaches',()=>{
        const runs=reaches();
        steps.indicator('reaches',runs.length);
        steps.snapshot('reaches',()=>runs.map(({a,b,width,tier})=>({
          from:[a.x,a.y],to:[b.x,b.y],width,tier
        })));
        return runs;
      });
      steps.run('banks',()=>{
        for (const {a,b,width,tier} of runs) strip(a,b,width,tier);
        preview(tiles);
      });
      steps.run('junctions',()=>{
        let count=0;
        for (const n of nodes.values()) if (!n.ocean && n.banks.length) {
          polygon(n.banks,n.drop || n.links[0].tier);
          count++;
        }
        steps.indicator('junctions',count);
        preview(tiles);
      });
      nodes.clear();
      return tiles;
    }
    function strip(a,b,width,tier) {
      let x=Math.floor(a.x), y=Math.floor(a.y), ex=Math.floor(b.x), ey=Math.floor(b.y);
      const dx=Math.sign(ex-x), dy=Math.sign(ey-y);
      // A survey point on a vertex is shared by four tiles. Choose
      // the interior endpoints of an odd diagonal, and straddle the
      // vertex symmetrically for an even width.
      if ([a.x,a.y,b.x,b.y].every(Number.isInteger)) {
        if (width%2===0) {
          if (dy>0) { x--; ex--; }
          if (dx<0) { y--; ey--; }
        } else if (dx && dy) {
          x-=Number(dx<0); y-=Number(dy<0);
          ex-=Number(dx>0); ey-=Number(dy>0);
        }
      }
      const sections=[];
      while (x!==ex || y!==ey) {
        const u=Math.sign(ex-x), v=Math.sign(ey-y);
        // Offsets are measured along the flow normal (-v,u).
        // Adjacent diagonal lanes share a tile between their centres.
        function fits(d) {
          const p=x-v*d, q=y+u*d;
          if (available(p,q,tier)!==15 || available(p+u,q+v,tier)!==15)
            return !!(seaMask(p,q) || seaMask(p+u,q+v));
          if (!u || !v) return true;
          return (d*u*v>0 ? available(p+u,q,tier) : available(p,q+v,tier))===15;
        }
        let left=0, right=0;
        while (left<width-1 && fits(-left-1)) left++;
        while (right<width-1 && fits(right+1)) right++;
        const size=Math.min(width,left+right+1);
        sections.push({x,y,u,v,size,min:-left,max:right-size+1});
        x+=u; y+=v;
      }
      // Propagate clearances back from obstacles, then carry the chosen
      // bank forwards. Stay centred where possible, moving one lane per
      // tile approaching a constriction instead of switching banks at it.
      for (let i=sections.length-2;i>=0;i--) {
        const s=sections[i], next=sections[i+1];
        s.min=Math.min(s.max,Math.max(s.min,next.min-1));
        s.max=Math.max(s.min,Math.min(s.max,next.max+1));
      }
      const preferred=-Math.floor(width/2);
      let offset=preferred;
      for (const s of sections) {
        offset=Math.max(s.min,Math.min(s.max,offset+Math.sign(preferred-offset)));
        s.start=offset;
        s.end=offset+s.size-1;
        // An outlet opens where the actual bank meets the sea. Never
        // transfer a blocked shore corner to the opposite bank.
        if (b.ocean) {
          const shore=d=>{
            const p=s.x-s.v*d, q=s.y+s.u*d;
            return available(p,q,tier) && seaMask(p+s.u,q+s.v);
          };
          if (shore(s.start-1)) { s.start--; s.flare=true; }
          if (shore(s.end+1)) { s.end++; s.flare=true; }
        }
      }
      // The seam shared by two sections is a single diagonal whenever
      // their bank positions differ by one. Both arms use that same seam.
      for (let k=0;k<sections.length;k++) {
        const {x,y,u,v,start,end,flare}=sections[k];
        const direction=u ? (u>0?2:8) : (v>0?4:1);
        const normal=u ? (u>0?4:1) : (v>0?8:2);
        function seam(d,other,side) {
          if (!d || (u && v)) return 15;
          if (!other && !flare) return 15;
          if (d===start && (!other || d<other.start)) return side|normal;
          if (d===end && (!other || d>other.end)) return side|(normal<4 ? normal<<2 : normal>>2);
          return 15;
        }
        const reverse=direction<4 ? direction<<2 : direction>>2;
        for (let d=start;d<=end;d++) {
          const p=x-v*d, q=y+u*d;
          paint(p,q,tier,seam(d,sections[k-1],direction));
          paint(p+u,q+v,tier,seam(d,sections[k+1],reverse));
          if (!d) {
            centreTiles.add(q*stride+p);
            centreTiles.add((q+v)*stride+p+u);
          }
          if (u && v) {
            const side=(u>0?8:2)|(v>0?4:1);
            paint(p+u,q,tier,side);
            paint(p,q+v,tier,15^side);
          }
        }
        function join(n,x,y) {
          if (!n.drop && n.links.length<2) return;
          for (const d of [start,end]) {
            const p=x-v*d, q=y+u*d;
            n.banks.push([p,q],[p+1,q],[p,q+1],[p+1,q+1]);
          }
        }
        if (!k) join(a,x,y);
        if (k===sections.length-1) join(b,x+u,y+v);
      }
    }
    function spring([cx,cy], strength, seed) {
      // Grow a connected pool from the seep, favouring one side of it.
      // Each accepted tile must touch the pool along a full edge.
      const x = Math.floor(cx), y = Math.floor(cy);
      const tier = level[Math.floor(y/pitch)*cols+Math.floor(x/pitch)];
      const rng = Rng(seed), angle = rng.f()*Math.PI*2;
      const c = Math.cos(angle), s = Math.sin(angle);
      const length = 1 + Math.sqrt(strength)*(0.5 + rng.f());
      const breadth = length*(0.5 + rng.f()*0.45);
      const pool = new Set([y*stride+x]);
      for (const i of pool) for (const [dx,dy] of C4) {
        const a = i%stride + dx, b = Math.floor(i/stride) + dy;
        const j = b*stride + a;
        if (pool.has(j) || available(a,b,tier) !== 15) continue;
        const u = ((a-x)*c + (b-y)*s) / length - 0.4;
        const v = ((b-y)*c - (a-x)*s) / breadth;
        if (u*u + v*v < 0.65 + 0.7*hash2(a,b,seed)) pool.add(j);
      }
      if (pool.size < 2) return false;
      for (const i of pool) {
        let links = 0;
        if (pool.has(i-stride)) links |= 1;
        if (pool.has(i+1)) links |= 2;
        if (pool.has(i+stride)) links |= 4;
        if (pool.has(i-1)) links |= 8;
        put(i%stride,Math.floor(i/stride),half(links) ? links : 15);
      }
      return true;
    }
    // Extract the inner and outer banks from the union. Stage changes
    // so the order of tributaries and the scan direction do not matter.
    function finish(lakeBits,steps,preview) {
      sweep(steps,preview);
      const sides=[-stride,1,stride,-1];
      function lake(i) {
        if (!lakeBits) return 0;
        const x=i%stride, y=Math.floor(i/stride);
        return nativeMask(lakeBits[Math.floor(y/pitch)*cols+Math.floor(x/pitch)],x,y);
      }
      const wet=i=>tiles[i]===15 ? 15 : tiles[i]|lake(i);
      const contacts=i=>((wet(i-stride)&4)>>2)|((wet(i+1)&8)>>2)|
        ((wet(i+stride)&1)<<2)|((wet(i-1)&2)<<2);
      function terrace(i) {
        const x=i%stride, y=Math.floor(i/stride);
        const cell=Math.floor(y/pitch)*cols+Math.floor(x/pitch);
        if (level[cell]) return level[cell];
        const u=x%pitch+0.5-pitch/2, v=y%pitch+0.5-pitch/2;
        const side=Math.abs(v)>=Math.abs(u) ? (v<0 ? 0 : 2) : u<0 ? 3 : 1;
        return material[4*cell+side];
      }
      // A sliver with no other standing-water neighbour carries the
      // incoming stream. This leaves the underlying basin untouched.
      function submerged(i,bits) {
        let flowing=false;
        for (let k=0;k<4;k++) if (bits&(1<<k)) {
          const n=i+sides[k], opposite=1<<((k+2)%4);
          if (!(lake(n)&opposite)) continue;
          if (!(tiles[n]&opposite)) return false;
          flowing=true;
        }
        return flowing;
      }
      // Trace a straight bank across short recesses with a continuous
      // wet row behind them. This also handles opposing half tiles.
      function straight(i,along,inside) {
        if (wet(i+inside)!==15) return false;
        const enclosed=wet(i-inside)===15;
        function distance(step) {
          const bit=step===1 ? 2 : step===-1 ? 8 : step>0 ? 4 : 1;
          for (let j=i,n=1;n<=3;n++,j+=step) {
            if (enclosed && (wet(j)&bit)) return n;
            if (wet(j+step)===15) {
              if (enclosed || (wet(j+step+inside)===15 && wet(j+2*step)===15)) return n;
              break;
            }
            if (wet(j+step+inside)!==15) break;
          }
          return Infinity;
        }
        return distance(along)+distance(-along)<=4;
      }
      const changes=[];
      for (let i=stride;i<tiles.length-stride;i++) {
        const mask=tiles[i];
        if (mask===15 || !(mask || tiles[i-1] || tiles[i+1] || tiles[i-stride] || tiles[i+stride])) continue;
        const near=contacts(i);
        const basin=lake(i);
        if ((basin&~mask) && submerged(i,basin)) changes.push(i,basin|mask);
        if ((mask|basin)===15 || !near) continue;
        const x=i%stride, y=Math.floor(i/stride), tier=terrace(i);
        const full=tier && available(x,y,tier)===15;
        if (full && ((near|mask|basin)===15 || [7,11,13,14].includes(near) ||
            sides.some(d=>straight(i,Math.abs(d)===1 ? stride : 1,d)))) {
          changes.push(i,15);
          continue;
        }
        if (mask || basin || !(near&5) || !(near&10)) continue;
        // Only the two arms on this terrace contribute to a bend.
        for (const h of [-1,1]) for (const v of [-stride,stride]) {
          if (tiles[i+h]!==15 || tiles[i+v]!==15) continue;
          const t=terrace(i+h), shape=(h>0?2:8)|(v>0?4:1);
          if (!t || available(x+h,y,t)!==15 || available(x,y+v/stride,t)!==15) continue;
          const space=available(x,y,t);
          if (space===shape || (space===15 && (tiles[i+h-v]===shape || tiles[i-h+v]===shape ||
              (tiles[i+h+v]===15 && (tiles[i+2*h]===15 || tiles[i+2*v]===15)))))
            changes.push(i,shape);
        }
      }
      for (let j=0;j<changes.length;j+=2) {
        const mask=changes[j+1];
        tiles[changes[j]]=half(mask)?mask:15;
      }
      // Resolve exposed corners from the completed bank. Only free
      // corners with two full contacts can surrender half a tile.
      changes.length=0;
      for (let i=stride;i<tiles.length-stride;i++) {
        if (tiles[i]!==15 || centreTiles.has(i) || spill.has(i)) continue;
        const near=contacts(i);
        if (!half(near)) continue;
        const h=near&2 ? 1 : -1, v=near&4 ? stride : -stride;
        if (wet(i+h)===15 && wet(i+v)===15 && wet(i+h+v)===15 &&
            !tiles[i-h] && !tiles[i-v]) changes.push(i,near);
      }
      for (let j=0;j<changes.length;j+=2) tiles[changes[j]]=changes[j+1];
      return tiles;
    }
    function waterfall({poly,drop},upper,lower) {
      // Clip the two approaches at the banks of the receiving reaches.
      // Always reserve the drop and its lip on both terraces.
      const bounds=[];
      for (const k of [0,1]) {
        const axis=drop.map(p=>p[k]);
        bounds[k]=Math.floor(Math.min(upper[k],lower[k],Math.min(...axis)-0.5));
        bounds[k+2]=Math.ceil(Math.max(upper[k],lower[k],Math.max(...axis)+0.5));
      }
      const inside=polygon(poly,0,bounds);
      // A drop contributes its actual transverse edge to each junction.
      // A short, off-centre approach has no independent heading or width.
      for (const [p,a,b] of [[upper,poly[2],poly[3]],[lower,poly[0],poly[1]]]) {
        const n=node(p), x=Math.floor(p[0]), y=Math.floor(p[1]);
        n.drop=level[Math.floor(y/pitch)*cols+Math.floor(x/pitch)];
        for (const q of [a,b]) n.banks.push(q.map((v,k)=>Math.max(bounds[k],Math.min(bounds[k+2],v))));
        if (!inside(p)) n.banks.push([x,y],[x+1,y],[x,y+1],[x+1,y+1]);
      }
    }
    function clearCorner(i, dx, dy) {
      // The walls may cover part of either flanking survey cell while
      // leaving an open diagonal passage at their common corner.
      const x = (i%cols + Number(dx>0))*pitch;
      const y = (Math.floor(i/cols) + Number(dy>0))*pitch;
      const a = x - Number(dx<0), b = y - Number(dy<0);
      return available(a,b-dy,level[i]) === 15 && available(a-dx,b,level[i]) === 15;
    }
    return {get tiles(){ return nodes.size ? sweep() : tiles; }, line, outlet, waterfall, spring, finish, clearCorner};
  }

  // Plan the drainage on the already settled terraces. Each graph vertex is
  // a survey-cell centre. Flat links join neighbours and spill links cross
  // one straight cliff face from its upper terrace to its lower terrace.
  function routeAtlasRivers(seed, grid, shapes, lakes, altitude, moisture, walls, setting, fill, steps) {
    const { cols, rows, pitch } = grid,
      count = cols * rows,
      { material } = shapes;
    const band = MAXT + 1,
      level = new Uint8Array(count),
      sea = new Uint8Array(count);
    const offsets = DIRS.map(([dx, dy]) => dy * cols + dx);
    const centre = (i) => [((i % cols) + 0.5) * pitch, (Math.floor(i / cols) + 0.5) * pitch];
    const cellAt = ([x, y]) => Math.floor(y / pitch) * cols + Math.floor(x / pitch);
    for (let i = 0; i < count; i++) {
      let code = 0,
        mixed = false;
      for (let k = 0; k < 4; k++) {
        const m = material[4 * i + k];
        if (!m) {
          sea[i] |= 1 << k;
          continue;
        }
        const t = 1 + ((m - 1) % band);
        if (code && code !== t) mixed = true;
        code = t;
      }
      if (!mixed && !sea[i]) level[i] = code;
    }
    // Reserve every cell whose interior the face actually covers. Scanning
    // horizontal slabs keeps long diagonal walls as cheap as vertical ones.
    for (const face of shapes.faces) {
      for (let y = Math.floor(face.y0 / pitch); y < Math.ceil(face.y1 / pitch); y++) {
        const top = y * pitch,
          bottom = top + pitch;
        let left = Infinity,
          right = -Infinity;
        for (let k = 0; k < 4; k++) {
          const a = face.poly[k],
            b = face.poly[(k + 1) % 4];
          if (a[1] >= top && a[1] <= bottom) {
            left = Math.min(left, a[0]);
            right = Math.max(right, a[0]);
          }
          for (const bound of [top, bottom]) {
            if (a[1] < bound === b[1] < bound) continue;
            const x = a[0] + ((b[0] - a[0]) * (bound - a[1])) / (b[1] - a[1]);
            left = Math.min(left, x);
            right = Math.max(right, x);
          }
        }
        if (right > left)
          level.fill(0, y * cols + Math.floor(left / pitch), y * cols + Math.ceil(right / pitch));
      }
    }

    // Only the connected surviving core of an actual pond supplies lake
    // water. Clipping the outline after drawing could create extra ponds.
    const seenLake = new Uint8Array(count),
      retained = new Uint8Array(count);
    const lakeId = new Int32Array(count).fill(-1),
      bodies = [];
    steps.run('lake-basins',()=>{
      for (let start = 0; start < count; start++)
        if (lakes[start] && !seenLake[start]) {
          const body = [start];
          seenLake[start] = 1;
          for (let h = 0; h < body.length; h++)
            for (let d = 0; d < 8; d += 2) {
              const v = body[h] + offsets[d];
              if (lakes[v] && !seenLake[v]) {
                seenLake[v] = 1;
                body.push(v);
              }
            }
          let largest = [];
          for (const i of body)
            if (level[i] && seenLake[i] === 1) {
              const part = [i];
              seenLake[i] = 2;
              for (let h = 0; h < part.length; h++)
                for (let d = 0; d < 8; d += 2) {
                  const v = part[h] + offsets[d];
                  if (level[v] === level[i] && lakes[v] && seenLake[v] === 1) {
                    seenLake[v] = 2;
                    part.push(v);
                  }
                }
              if (part.length > largest.length) largest = part;
            }
          if (largest.length) {
            const id=bodies.length;
            bodies.push({cells:largest,start,outlet:-1});
            for (const i of largest) lakeId[i]=id;
          }
        }
      steps.output('bodies',bodies);
    });
    // Vary the distribution of areas about its mean without giving
    // every pond the same radius. Grow through connected, level cells
    // only, keeping a bank between separate basins and along the sea.
    steps.run('lake-growth',()=>{
      const mean=bodies.reduce((sum,b)=>sum+b.cells.length,0)/(bodies.length || 1);
      const areaScales=new Map();
      for (const [id,body] of bodies.entries()) {
        const {cells,start}=body;
        const variation=Math.min(3,setting('waterBodySizeVariability',start));
        // Compare against the same population for each profile. Changing
        // variation in one biome must not resize lakes in another.
        if (!areaScales.has(variation)) {
          const sum=variation===1 ? 1 : bodies.reduce((n,b)=>n+(b.cells.length/mean)**variation,0);
          areaScales.set(variation,mean*bodies.length/sum);
        }
        const area=variation===1 ? cells.length : areaScales.get(variation)*(cells.length/mean)**variation;
        const target=Math.max(1,Math.round(area*setting('waterBodySize',start)));
        if (target<cells.length) {
          let bottom=cells[0];
          for (const i of cells) if (altitude[i]<altitude[bottom]) bottom=i;
          const part=[bottom];
          retained[bottom]=1;
          for (let h=0;h<part.length && part.length<target;h++) {
            const i=part[h];
            for (let d=0;d<8 && part.length<target;d+=2) {
              const v=i+offsets[d];
              if (lakeId[v]!==id || retained[v]) continue;
              part.push(v); retained[v]=1;
            }
          }
          for (const i of cells) if (!retained[i]) lakeId[i]=-1;
          body.cells=part;
        } else {
          for (const i of cells) retained[i]=1;
          for (let h=0;h<cells.length && cells.length<target;h++) {
            const i=cells[h];
            for (let d=0;d<8 && cells.length<target;d+=2) {
              const v=i+offsets[d];
              if (level[v]!==level[i] || lakeId[v]>=0 || offsets.some(o=>
                sea[v+o] || (lakeId[v+o]>=0 && lakeId[v+o]!==id))) continue;
              cells.push(v); lakeId[v]=id; retained[v]=1;
            }
          }
        }
        // Expanded cells share the source basin's water surface.
        const surfaceLevel=fill[start];
        for (const i of body.cells) fill[i]=surfaceLevel;
        body.area=body.cells.length*pitch*pitch;
        const closed=0.65*Math.exp(-body.area/140);
        body.open=hash2(start,seed,449)<1-closed**setting('rivers',start);
      }
      lakes.set(retained);
      steps.output('lakes',lakes);
      steps.output('bodies',bodies);
    });
    const corners = CS(cols, rows),
      lakeBits = new Uint8Array(count);
    for (let i = 0; i < count; i++)
      if (lakes[i]) {
        const j = i + Math.floor(i / cols);
        corners.a[j] = corners.a[j + 1] = corners.a[j + corners.cw] = corners.a[j + corners.cw + 1] = 1;
      }
    const sides = [-cols, 1, cols, -1];
    for (let i = 0; i < count; i++) {
      let bits = 0,
        joins = 0;
      for (let k = 0; k < 4; k++) {
        const j = 4 * i + k;
        if (material[j] > band) material[j] -= band;
        if (!material[j]) continue;
        if (triIn(corners, i % cols, Math.floor(i / cols), k)) bits |= 1 << k;
        if (lakes[i + sides[k]] && level[i + sides[k]] === material[j]) joins |= 1 << k;
      }
      if (level[i]) {
        if (lakes[i] || bits & joins) lakeBits[i] = bits;
      } else if (bits & joins) {
        // A wall blocks routing through this cell, but the lake can still
        // occupy its lower half up to the diagonal toe.
        const joined = bits & joins;
        for (let k=0; k<4; k++) {
          const next = (k+1)%4;
          if (joined === ((1<<k)|(1<<next)) && material[4*i+k] === material[4*i+next])
            lakeBits[i] = joined;
        }
      }
    }

    // At a convex shore corner the outside half of a lake cell is
    // optional. Keep both inward links and the wet diagonal behind
    // them, so even small ponds retain a connected interior.
    for (const body of bodies) for (const i of body.cells) {
      if (lakeBits[i] !== 15) continue;
      let links = 0;
      for (let k=0; k<4; k++)
        if (lakeBits[i+sides[k]] & (1<<((k+2)%4))) links |= 1<<k;
      for (let k=0; k<4; k++) {
        const next = (k+1)%4;
        if (links !== ((1<<k)|(1<<next))) continue;
        if (lakeId[i+sides[k]+sides[next]] !== lakeId[i]) continue;
        const chance = 0.62 + 0.34 * Math.exp(-body.area/100);
        if (hash2(i,seed,471) < chance) lakeBits[i] = links;
      }
    }

    const upstreamSpills = new Map(),
      downstreamSpills = new Map(),
      spillways = [];
    for (const face of shapes.faces) {
      const [a, b, c, d] = face.poly,
        [nx, ny] = DIRS[face.f],
        [tx, ty] = DIRS[(face.f + 2) & 7];
      const unit = nx * nx + ny * ny;
      const along = (p) => ((p[0] - a[0]) * tx + (p[1] - a[1]) * ty) / unit;
      const crest = ((d[0] - a[0]) * nx + (d[1] - a[1]) * ny) / unit;
      const point = (u, v) => [a[0] + u * tx + v * nx, a[1] + u * ty + v * ny];
      const first = Math.max(0, along(d)),
        end = Math.min(along(b), along(c));
      const spacing = Math.max(3, pitch),
        slots = 1 + Math.floor((end - first - 2) / spacing);
      for (let slot = 0; slot < slots; slot++) {
        const u = (first + end + (2 * slot + 1 - slots) * spacing) / 2;
        function approach(upper) {
          const tier = face.tier + (upper ? 1 : 0),
            sign = upper ? -1 : 1,
            edge = upper ? crest : 0;
          for (let depth = 0.25; depth <= 2 * pitch + 2; depth += 0.5) {
            for (const side of [-0.49, 0, 0.49]) {
              const p = point(u + side, edge + sign * depth),
                i = cellAt(p);
              const dx = p[0] / pitch - Math.floor(p[0] / pitch) - 0.5,
                dy = p[1] / pitch - Math.floor(p[1] / pitch) - 0.5;
              const k = Math.abs(dy) >= Math.abs(dx) ? (dy < 0 ? 0 : 2) : dx < 0 ? 3 : 1;
              if (walls.at(...p) || material[4 * i + k] !== tier) return;
            }
            const i = cellAt(point(u, edge + sign * depth));
            if (depth >= 1.25 && level[i] === tier && !sea[i]) return { i, v: edge + sign * depth };
          }
        }
        const upper = approach(true);
        if (!upper) continue;
        const lower = approach(false);
        if (!lower) continue;
        // Planning uses the original face slot. Fit its central lane
        // between two consecutive wall corners before growing it sideways.
        const lane = Math.max(Math.ceil(first), Math.min(Math.floor(end)-1, Math.floor(u)));
        const strip = (top, bottom) => [
          point(lane, bottom),
          point(lane+1, bottom),
          point(lane+1, top),
          point(lane, top)
        ];
        const id = spillways.length;
        spillways.push({
          from: upper.i,
          to: lower.i,
          f: face.f,
          tier: face.tier,
          leftRoom: u - first,
          rightRoom: end - u,
          leftTiles: lane - Math.ceil(first),
          rightTiles: Math.floor(end) - lane - 1,
          poly: strip(Math.round(upper.v), Math.round(lower.v)),
          drop: strip(crest, 0)
        });
        if (!upstreamSpills.has(lower.i)) upstreamSpills.set(lower.i, []);
        upstreamSpills.get(lower.i).push(id);
        if (!downstreamSpills.has(upper.i)) downstreamSpills.set(upper.i, []);
        downstreamSpills.get(upper.i).push(id);
      }
    }
    // A coastal receiver must belong to open sea. Enclosed gaps in the
    // mainland outline also have sea material, but cannot drain to the ocean.
    const ocean = new Uint8Array(count),
      seaQueue = new Int32Array(count);
    let seaTail = 0;
    function visitSea(i) {
      if (sea[i] === 15 && !ocean[i]) {
        ocean[i] = 1;
        seaQueue[seaTail++] = i;
      }
    }
    for (let x = 0; x < cols; x++) {
      visitSea(x);
      visitSea((rows - 1) * cols + x);
    }
    for (let y = 0; y < rows; y++) {
      visitSea(y * cols);
      visitSea((y + 1) * cols - 1);
    }
    for (let head = 0; head < seaTail; head++) {
      const i = seaQueue[head],
        x = i % cols;
      if (x > 0) visitSea(i - 1);
      if (x + 1 < cols) visitSea(i + 1);
      if (i >= cols) visitSea(i - cols);
      if (i + cols < count) visitSea(i + cols);
    }
    function coastalReceiver(i, x, y) {
      // The coast normally lies on terrace 1 (material 2). A depression
      // reaching the sea can also open directly onto the shoreline.
      if (level[i] > 2 || !offsets.some((offset) => sea[i + offset])) return -1;
      const col = i % cols,
        row = Math.floor(i / cols);
      let nearest = -1,
        shortest = Infinity;
      for (const [dx, dy] of DIRS) {
        // The settled coastline may run diagonally through a survey cell.
        // Follow the channel across that cell to a fully marine receiver.
        for (let step = 1; step <= 2; step++) {
          const cx = col + step * dx,
            cy = row + step * dy;
          if (cx < 0 || cy < 0 || cx >= cols || cy >= rows) break;
          const v = cy * cols + cx,
            length = step * Math.hypot(dx, dy);
          if (!ocean[v] || length >= shortest) continue;
          let inSea = false,
            open = true;
          const samples = Math.ceil(length * pitch * 4);
          for (let j = 1; j <= samples; j++) {
            const t = (step * pitch * j) / samples,
              px = x + dx * t,
              py = y + dy * t;
            const gx = px / pitch,
              gy = py / pitch,
              xx = Math.floor(gx),
              yy = Math.floor(gy);
            const ax = gx - xx - 0.5,
              ay = gy - yy - 0.5;
            const k = Math.abs(ay) >= Math.abs(ax) ? (ay < 0 ? 0 : 2) : ax < 0 ? 3 : 1;
            const m = material[4 * (yy * cols + xx) + k];
            if (walls.at(px, py) || (m && (inSea || m !== level[i]))) {
              open = false;
              break;
            }
            if (!m) inSea = true;
          }
          if (open) {
            nearest = v;
            shortest = length;
          }
          break;
        }
      }
      return nearest;
    }
    const distance = new Int32Array(count).fill(2147483647),
      parent = new Int32Array(count).fill(-1);
    const portal = new Int32Array(count).fill(-1),
      mouth = new Int32Array(count).fill(-1);
    const order = new Int32Array(count),
      routes = [[]],
      friction = new Uint8Array(count);
    const bed = new Float32Array(count), run = new Uint8Array(count);
    const drainageSeed = hseed(seed, 493);
    let written = 0;
    for (let i = 0; i < count; i++)
      if (level[i]) {
        const [x, y] = centre(i);
        friction[i] = 3 + Math.round(22 * fbm(x / 18, y / 18, hseed(seed, 417), 3));
        // Small valleys within a fitted terrace affect drainage only.
        // The visible heights and legal crossings still come from the tiles.
        const channel = fbm(x / 11, y / 11, drainageSeed, 2) - 0.5;
        bed[i] = 0.55*Math.tanh(altitude[i] - (level[i]-0.5)) + 0.85*channel;
        mouth[i] = coastalReceiver(i, x, y);
        if ((lakes[i] && !bodies[lakeId[i]].open) || mouth[i] >= 0) {
          distance[i] = 0;
          routes[0].push(i);
        }
      }
    const river = atlasRiverTiles(grid, level, material, walls);
    function flat(i, d) {
      const v = i + offsets[d];
      if (level[v] !== level[i]) return false;
      if (d % 2) {
        if (sea[i] || sea[v]) return false;
        if (level[i + offsets[(d + 7) & 7]] === level[i] &&
            level[i + offsets[(d + 1) & 7]] === level[i]) return true;
        return pitch > 1 && river.clearCorner(i,DIRS[d][0],DIRS[d][1]);
      }
      const k = (d / 2 + 1) % 4;
      return !(sea[i] & (1 << k)) && !(sea[v] & (1 << ((k + 2) % 4)));
    }
    function relax(from, to, weight, spill) {
      const cost = distance[to] + weight;
      if (cost >= distance[from]) return;
      distance[from] = cost;
      parent[from] = to;
      portal[from] = spill;
      (routes[cost] ||= []).push(from);
    }
    // Reverse drainage search. Reversing the selected links gives each
    // source a strictly ordered path all the way to a lake or sea outlet.
    const done = new Uint8Array(count);
    // Keep an outgoing compass direction at both ends of a waterfall.
    // The survey centres can sit off-axis from the actual lip.
    const exit = new Int8Array(count).fill(-1);
    const turn = (a,b) => Math.min(Math.abs(a-b),8-Math.abs(a-b));
    const bendCost = [0,0.12,3.8,8,12];
    function direction(i,v) {
      const dx=Math.sign(v%cols-i%cols), dy=Math.sign(Math.floor(v/cols)-Math.floor(i/cols));
      return DIRS.findIndex(([x,y])=>x===dx && y===dy);
    }
    function drain(start) {
      for (let cost = start; cost < routes.length; cost++) {
        const bucket = routes[cost];
        if (!bucket) continue;
        for (const i of bucket) {
          if (distance[i] !== cost || done[i]) continue;
          done[i] = 1;
          const body = bodies[lakeId[i]];
          if (body && body.open && body.outlet < 0) {
            body.outlet = i;
            // A lake is a reservoir. Its different inflows share one attainable
            // outlet, regardless of where they enter its shoreline.
            for (const v of body.cells)
              if (v !== i) {
                distance[v] = cost + 1;
                parent[v] = i;
                portal[v] = -1;
                (routes[cost + 1] ||= []).push(v);
              }
          }
          order[written++] = i;
          const v = parent[i];
          if (!body) {
            if (portal[i]>=0) exit[i]=spillways[portal[i]].f;
            else if (v>=0) exit[i]=direction(i,v);
            else if (mouth[i]>=0) exit[i]=direction(i,mouth[i]);
          }
          const heading=exit[i];
          if (heading>=0) run[i]=Math.min(255,pitch+(v>=0 && exit[v]===heading ? run[v] : 0));
          for (let d = 0; d < 8; d++)
            if (flat(i, d)) {
              const v = i + offsets[d];
              if (body && lakeId[v] === lakeId[i]) continue;
              const rise = Math.max(0, bed[i] - bed[v]);
              // Give a new heading room to develop, then increasingly
              // favour a gentle turn over continuing in a straight line.
              let bend = 0;
              if (heading>=0 && lakeId[v]<0) {
                const angle=turn((d+4)&7,heading);
                bend=angle ? bendCost[angle]+1.2/(1+(run[i]/2)**2)
                  : 0.65 * run[i]**2 / (144 + run[i]**2);
                if (mouth[i]>=0 && angle===1) bend*=0.18;
              }
              relax(
                v,
                i,
                Math.round((d % 2 ? Math.SQRT2 : 1) * (friction[v] + friction[i]) / 2 +
                  125 * rise + friction[i] * bend / Math.sqrt(pitch)),
                -1
              );
            }
          for (const id of upstreamSpills.get(i) || []) {
            const q = spillways[id];
            relax(
              q.from,
              i,
              // A straight, roomy lip offers less resistance than a narrow notch.
              16 +
                (heading<0 ? 0 : Math.round(friction[i]*bendCost[turn(q.f,heading)])) +
                Math.ceil((8 * friction[i] * (1 / q.leftRoom + 1 / q.rightRoom)) / pitch) +
                Math.ceil(
                  Math.hypot((q.from % cols) - (i % cols), Math.floor(q.from / cols) - Math.floor(i / cols)) *
                    friction[i]
                ),
              id
            );
          }
        }
        routes[cost] = null;
      }
    }
    steps.run('drainage',()=>{
      drain(0);
      // Closed basins with no downhill connection to the sea receive water.
      const inlandStart = routes.length;
      for (const body of bodies)
        if (body.open && body.outlet < 0) {
          body.open = false;
          for (const v of body.cells) {
            distance[v] = inlandStart;
            (routes[inlandStart] ||= []).push(v);
          }
        }
      drain(inlandStart);

      steps.indicator('reachable',written);
      steps.output('downstream',parent);
      steps.output('direction',exit);
    });
    const sources = [],
      edges = [],
      mouths = [],
      lakeInlets = [],
      crossings = [];
    const flux = new Float64Array(count),
      incomingX = new Float64Array(count),
      incomingY = new Float64Array(count);
    const momentum = new Float64Array(count);
    const forkDistance = new Uint8Array(count).fill(255);
    const targetWidth = q => Math.max(1, Math.round(1.2 * Math.sqrt(q)));
    function sizeWaterfall(candidate, width) {
      const {from, to, f, tier, poly, drop} = candidate;
      const [tx,ty] = DIRS[(f+2)&7];
      // The centre lane was checked when the route was planned. Each
      // additional lane needs a clear strip on both sides of this face.
      function fits(lane) {
        for (const [j,code] of [[0,tier],[3,tier+1]]) {
          const vx = poly[j][0] - drop[j][0], vy = poly[j][1] - drop[j][1];
          const steps = Math.ceil(Math.hypot(vx,vy) * 4);
          for (const offset of [0.125,0.5,0.875]) for (let h=1; h<=steps; h++) {
            const x = drop[j][0] + tx*(lane+offset) + vx*h/steps;
            const y = drop[j][1] + ty*(lane+offset) + vy*h/steps;
            const cx = x/pitch - Math.floor(x/pitch) - 0.5;
            const cy = y/pitch - Math.floor(y/pitch) - 0.5;
            const quadrant = Math.abs(cy) >= Math.abs(cx) ? (cy < 0 ? 0 : 2) : cx < 0 ? 3 : 1;
            if (material[cellAt([x,y])*4+quadrant] !== code || walls.at(x,y)) return false;
          }
        }
        return true;
      }
      let left = 0, right = 0, remaining = width-1;
      let l = true, r = true;
      while (remaining && (l || r)) {
        if (l) {
          l = left < candidate.leftTiles && fits(-left-1);
          if (l) { left++; remaining--; }
        }
        if (r && remaining) {
          r = right < candidate.rightTiles && fits(right+1);
          if (r) { right++; remaining--; }
        }
      }
      const resize = quad => quad.map(([x,y],j) => {
        const shift = j === 0 || j === 3 ? -left : right;
        return [x+tx*shift, y+ty*shift];
      });
      return {from, to, f, tier, width: 1+left+right, poly: resize(poly), drop: resize(drop)};
    }
    function emit(i, v, q, spill) {
      const a = centre(i),
        b = centre(v),
        dx = b[0] - a[0],
        dy = b[1] - a[1],
        length = Math.hypot(dx, dy);
      const reservoir = lakeId[i] >= 0 && lakeId[i] === lakeId[v];
      const grade = (level[i] - level[v]) / length;
      const speed = reservoir
        ? 1
        : 1 + (momentum[i] / flux[i]) * Math.exp(-length / 6) + Math.min(1.5, 3 * grade);
      const strength = q * speed;
      flux[v] += q;
      forkDistance[v] = Math.min(forkDistance[v], forkDistance[i] + Math.ceil(length));
      momentum[v] += q * (speed - 1);
      incomingX[v] += (q * dx) / length;
      incomingY[v] += (q * dy) / length;
      edges.push({
        from: i,
        to: v,
        flow: q,
        speed,
        strength,
        width: targetWidth(strength),
        reservoir,
        spill: spill < 0 ? -1 : crossings.length
      });
      if (reservoir) return;
      // Only a channel entering the lake carries fresh sediment. Internal
      // reservoir links can span the whole lake to reach its outlet.
      if (lakeId[v]>=0) lakeInlets.push({from:i,to:v,flow:q});
      if (spill >= 0) crossings.push(sizeWaterfall(spillways[spill], targetWidth(strength)));
    }
    // Measure the room between the prospective reaches, in native tiles.
    // Closely parallel outlets and forks that immediately turn back into
    // the main stream are possible but unlikely compared to open deltas.
    function forkChance(a,b,width) {
      const reach = 16 + width * 2, main = [];
      for (let d=0; a>=0 && d<reach; d+=pitch, a=parent[a]) main.push(a);
      let span = 0, length = 0;
      for (; b>=0 && length<reach; length+=pitch, b=parent[b]) {
        let gap = Infinity;
        for (const i of main) gap = Math.min(gap,
          Math.hypot(i%cols-b%cols, Math.floor(i/cols)-Math.floor(b/cols))*pitch);
        if (!gap) break;
        span = Math.max(span,gap);
      }
      const space = span / (width + 3);
      return (1 - Math.exp(-space*space)) * (0.01 + 0.99 * Math.min(1,length/reach) ** 2);
    }
    // Scale discharge once per source. Width still follows the square
    // root of combined flow and speed through junctions and waterfalls.
    function discharge(i,base) {
      const variability=setting('riverSizeVariability',i);
      const size=setting('riverSize',i);
      if (variability===1) return base*size*size;
      const varied=variability<1 ? 1+(base-1)*variability :
        base*Math.exp(Math.min(1,variability-1)*1.7*(2*hash2(i,seed,647)-1));
      return varied*size*size;
    }
    function springRate(i) {
      // Sample the fitted ground a few tiles around a possible seep. A
      // higher shelf nearby suggests a cliff foot. On level ground, look
      // for small hollows in the same drainage field used by the route.
      const reach = Math.ceil(3/pitch);
      let higher = 0, hollow = 0;
      for (const offset of offsets) {
        const v = i + reach*offset;
        const m = material[4*v+2];
        if (m > level[i]) higher++;
        if (level[v] === level[i]) hollow += bed[v]-bed[i];
      }
      const slope = 1 - Math.exp(-0.7*higher);
      const basin = Math.tanh(Math.max(0,hollow)*0.7);
      const wet = moisture[i];
      const supply = (0.16 + 2.8*wet*wet) * (0.6 + 0.18*(level[i]-1));
      return supply * (0.49 + 2.25*slope + 1.3*basin) / 1850;
    }
    function springFits(i) {
      if (hash2(i,seed,453) >= -Math.expm1(-pitch*pitch*springRate(i)*setting('rivers',i))) return false;
      // A seep right beside a lake, channel or outlet usually drains
      // directly into it. Give longer independent headwaters better odds.
      if (flux[i]) return true;
      let reach = -5*Math.log1p(-hash2(i,seed,497));
      for (let v=i; reach>0; v=parent[v]) {
        if (parent[v]<0 || lakes[v] || flux[v]) return false;
        reach -= pitch;
      }
      return true;
    }
    steps.run('flow',()=>{
      for (let k = written - 1; k >= 0; k--) {
        const i = order[k];
        let to = parent[i];
        const body = bodies[lakeId[i]];
        if (body && body.outlet === i) {
          const strength = discharge(i,(0.45 + moisture[i]) * Math.sqrt(body.area / 50) * (0.4 + hash2(i,seed,451) * 1.2));
          sources.push({ cell: i, strength, kind: 'lake', lakeArea: body.area });
          flux[i] += strength;
        }
        if (to < 0) {
          if (flux[i] && mouth[i] >= 0 && (!body || body.open)) {
            const seaCell = mouth[i];
            const width = targetWidth(flux[i] + momentum[i]);
            mouths.push({ from: i, seaCell, flow: flux[i], width });
          }
          continue;
        } else if (!body && springFits(i)) {
          const strength = discharge(i,(0.22 + 3.1*hash2(i,seed,495)**2.8) * (0.55 + moisture[i]));
          const poolChance = -Math.expm1(-0.16*strength*moisture[i]*Math.exp(-bed[i])*setting('waterBodies',i));
          const pool = !flux[i] && hash2(i,seed,455) < poolChance;
          sources.push({ cell: i, strength, kind: 'spring', pool });
          flux[i] += strength;
        }
        if (!flux[i]) continue;
        // Nearby flow can capture this reach. Only consider lower-cost
        // downstream neighbours on the same connected terrace.
        if (!body && portal[i] < 0 && !flux[to]) {
          let best = 0;
          for (let d=0; d<8; d++) {
            const v = i + offsets[d];
            if (distance[v] >= distance[i] || !flat(i,d)) continue;
            // A tributary can also join one step ahead. Follow the actual
            // downstream link, so a nearby stream behind a wall cannot pull it.
            const receiver = flux[v] ? v : parent[v];
            const flow = flux[v] || (portal[v] < 0 && receiver >= 0 ? 0.55*flux[receiver] : 0);
            if (!flow) continue;
            const gain = (distance[i]-distance[v]) / (distance[i]-distance[parent[i]]);
            const separation = Math.min(forkDistance[i],forkDistance[receiver]);
            const attraction = (1 - Math.exp(-2*gain * Math.sqrt(flow))) * (1 - Math.exp(-separation/14)) ** 2;
            // A confluence can otherwise undo the bend preferences from
            // drainage, leaving a hook one step before the receiving river.
            const heading=Math.hypot(incomingX[i],incomingY[i]);
            const [dx,dy]=DIRS[d];
            const aligned=heading ? (dx*incomingX[i]+dy*incomingY[i])/(heading*Math.hypot(dx,dy)) : 1;
            const angle=exit[v]<0 ? 0 : turn(d,exit[v]);
            const penalty=0.25*bendCost[angle]+1.5*Math.max(0,0.65-aligned);
            const score = attraction*Math.exp(-penalty) - hash2(i,v,seed);
            if (score > best) { best = score; to = v; }
          }
        }
        // When a spill feeds a bend, prefer an intermediate diagonal to a
        // sudden right angle. Check both this step and the one after it.
        if (!body && portal[i]<0 && !flux[to]) {
          const speed=Math.hypot(incomingX[i],incomingY[i]);
          if (speed) {
            const alignment=d=>(incomingX[i]*DIRS[d][0]+incomingY[i]*DIRS[d][1])/
              (speed*Math.hypot(...DIRS[d]));
            const current=alignment(direction(i,to));
            if (current<0.45) {
              let best=0;
              for (let d=0;d<8;d++) {
                const v=i+offsets[d];
                if (alignment(d)<0.6 || !flat(i,d) || distance[v]>=distance[i]) continue;
                if (exit[v]>=0 && turn(d,exit[v])>1) continue;
                const gain=(distance[i]-distance[v])/(distance[i]-distance[parent[i]]);
                const score=alignment(d)-current+0.35*gain-0.6*hash2(i,v,seed+619);
                if (score>best) { best=score; to=v; }
              }
            }
          }
        }
        let secondary = 0;
        // Sample locally so a new tributary cannot reshuffle unrelated forks.
        // Try more outlets, with the space between branches deciding which last.
        if (!body && hash2(i,seed,499) < -Math.expm1((-pitch * flux[i]) / (36 + 22 * flux[i]))) {
          const a = centre(i),
            heading = Math.hypot(incomingX[i], incomingY[i]);
          const score = (v) => {
            const b = centre(v),
              dx = b[0] - a[0],
              dy = b[1] - a[1];
            const alignment = heading
              ? (incomingX[i] * dx + incomingY[i] * dy) / (heading * Math.hypot(dx, dy))
              : 0;
            return alignment + 1.4 * (level[i] - level[v]);
          };
          let alternate = -1,
            otherPortal = -1,
            best = -Infinity;
          function consider(v, id) {
            if (v === to || distance[v] >= distance[i]) return;
            if (hash2(i,v,seed+461) >= forkChance(to,v,targetWidth(flux[i]))) return;
            const weight = score(v) + hash2(i,v,seed+501) * 2;
            if (weight > best) {
              best = weight;
              alternate = v;
              otherPortal = id;
            }
          }
          for (let d = 0; d < 8; d++) if (flat(i, d)) consider(i + offsets[d], -1);
          for (const id of downstreamSpills.get(i) || []) consider(spillways[id].to, id);
          if (alternate >= 0) {
            const odds = score(alternate) - score(to) + 2.4 * (hash2(i,seed,503) - 0.5);
            secondary = flux[i] / (1 + Math.exp(-odds));
            forkDistance[i] = 0;
            emit(i, alternate, secondary, otherPortal);
          }
        }
        emit(i, to, flux[i] - secondary, portal[i]);
      }
      steps.output('sources',sources);
      steps.output('edges',edges);
      steps.output('mouths',mouths);
      if (steps.selected) for (const {cell,strength,kind} of sources) {
        const [x,y]=centre(cell);
        steps.mark('source',{x,y,strength,type:kind});
      }
    });
    // Finish routing before committing any tiles. Mouths can now see
    // every incoming lane, regardless of the order of the drainage walk.
    const riverTiles = steps.value('channels',()=>{
      for (const source of sources) if (source.pool) {
        const {cell,strength}=source;
        source.pool=river.spring(centre(cell),strength,hseed(seed,cell,457));
      }
      for (const {from,to,width,spill,reservoir} of edges) {
        if (reservoir) continue;
        const a=centre(from), b=centre(to);
        if (spill<0) river.line(a,b,width);
        else river.waterfall(crossings[spill],a,b);
      }
      for (const {from,seaCell,width} of mouths) river.outlet(centre(from),centre(seaCell),width);
      const preview=tiles=>steps.result('terrain',()=>terrainResult({grid,shapes:{
        ...shapes,lakeBits,riverTiles:tiles,crossings,rivers:{mouths}
      }}));
      const tiles=river.finish(lakeBits,steps,preview);
      preview(tiles);
      return tiles;
    });
    return { ocean, lakeBits, riverTiles, crossings, rivers: { sources, edges, mouths, lakeInlets } };
  }

  function indexAtlasPolygons(polygons, grid) {
    const block = 16, stride = Math.ceil(grid.cols * grid.pitch / block);
    const buckets = new Map(), bands = [];
    for (const q of polygons) {
      q.x0 = Math.min(...q.poly.map(p => p[0])); q.x1 = Math.max(...q.poly.map(p => p[0]));
      q.y0 = Math.min(...q.poly.map(p => p[1])); q.y1 = Math.max(...q.poly.map(p => p[1]));
      for (let by = Math.floor(q.y0/block); by < Math.ceil(q.y1/block); by++) {
        (bands[by] ||= []).push(q);
        for (let bx = Math.floor(q.x0/block); bx < Math.ceil(q.x1/block); bx++) {
          const key = by*stride + bx;
          if (!buckets.has(key)) buckets.set(key, []);
          buckets.get(key).push(q);
        }
      }
    }
    return {
      at(x,y) {
        const bucket = buckets.get(Math.floor(y/block)*stride + Math.floor(x/block));
        return bucket?.find(q => inQuad(x,y,q));
      },
      atY: y => bands[Math.floor(y/block)]
    };
  }
  function indexAtlasShelves(shapes, grid, walls = indexAtlasPolygons(shapes.faces, grid)) {
    const stride = grid.cols * grid.pitch;
    function spillAt(x,y) {
      const col = Math.floor(x), row = Math.floor(y);
      const index = row*stride + col, tiles = shapes.riverTiles;
      const bits = tiles[index];
      // At a shared vertex any wet corner can carry the directed line
      // through. A half tile includes all corners except the one it cuts off.
      if (x === col && y === row) {
        const left = col && tiles[index-1], above = row && tiles[index-stride];
        const prev = col && row && tiles[index-stride-1];
        return !!((bits && bits !== 6) || (left && left !== 12) ||
          (above && above !== 3) || (prev && prev !== 9));
      }
      if (!bits || bits === 15) return !!bits;
      const dx = x-col-0.5, dy = y-row-0.5;
      const k = Math.abs(dy) >= Math.abs(dx) ? (dy < 0 ? 0 : 2) : dx < 0 ? 3 : 1;
      return !!(bits & (1<<k));
    }
    const falls = indexAtlasPolygons((shapes.crossings || []).map(q => ({poly:q.drop, f:q.f, tier:q.tier})), grid);
    return {...shapes, wallAt:walls.at, facesAtY:walls.atY, bankAt:walls.at,
      spillAt, fallAt:falls.at, fallsAtY:falls.atY};
  }

  // Even a single triangle can leave a notch where a border meets a wall.
  // Change territory ownership only. Each tip has at most one connection
  // to its old owner and both adjacent triangles belong to the new owner.
  function removeBorderTeeth(ids, sites, material, lakeBits, dist) {
    const band = MAXT + 1;
    for (let base = 0; base < ids.length; base += 4) {
      const first = ids[base];
      if (first < 0 || lakeBits[base >> 2] ||
          (first === ids[base+1] && first === ids[base+2] && first === ids[base+3])) continue;
      for (let k = 0; k < 4; k++) {
        const tip = base+k, from = ids[tip], to = ids[base+((k+1)&3)];
        if (from === to || from < 0 || to < 0 || dist[tip] === 0) continue;
        if (ids[base+((k+2)&3)] !== to || ids[base+((k+3)&3)] !== to) continue;
        if (sites[from].region !== sites[to].region) continue;
        // A diagonal cliff divides the tile into two pairs. The tip
        // can join the triangle beside it on its own terrace.
        const tier = (material[tip]-1) % band;
        if ((material[base+((k+1)&3)]-1) % band !== tier &&
            (material[base+((k+3)&3)]-1) % band !== tier) continue;
        ids[tip] = to;
        break;
      }
    }
  }

  // Cut a spike where a shared border doubles back across water.
  // Only a leaf of the territory can move. A through link, a site,
  // the edge of a lake region and a change of tier all stay put.
  function trimWaterCorners(ids, sites, material, cols, isSite, shoreAllowed) {
    const across = [2-4*cols,6,4*cols-2,-6], band = MAXT+1;
    const pending = [];
    function trim(b) {
      if (ids[b]<0 || (ids[b]===ids[b+1] && ids[b]===ids[b+2] && ids[b]===ids[b+3])) return;
      const tier = (material[b]-1)%band;
      for (let k=1; k<4; k++) if ((material[b+k]-1)%band!==tier) return;
      for (let k=0; k<4; k++) {
        const j=b+k, next=b+((k+1)&3), prev=b+((k+3)&3), opposite=b+((k+2)&3);
        const from=ids[j], to=ids[prev];
        if (from<0 || to<0 || from===to || ids[opposite]!==to || isSite(j)) continue;
        const pair=ids[next]===from;
        if (pair ? isSite(next) : ids[next]!==to) continue;
        if (sites[from].region!==sites[to].region || sites[from].kind==='lake' || sites[to].kind==='lake') continue;
        if (sites[to].kind==='shore' && (!shoreAllowed(j) || (pair && !shoreAllowed(next)))) continue;
        const outer=j+across[k], other=next+across[next&3];
        if (ids[outer]!==from && ids[outer]!==to) continue;
        if (pair && ids[other] !== (ids[outer]===to ? from : to)) continue;
        if (material[j]<=band && material[next]<=band && material[prev]<=band &&
            material[opposite]<=band && material[outer]<=band && material[other]<=band) continue;
        if ((material[outer]-1)%band!==tier || (material[other]-1)%band!==tier) continue;
        ids[j]=to;
        if (pair) ids[next]=to;
        // Revisit the old neighbour. Each move shortens the perimeter.
        if (ids[outer]===from) pending.push(outer&~3);
        else if (pair) pending.push(other&~3);
        break;
      }
    }
    for (let b=0; b<ids.length; b+=4) trim(b);
    while (pending.length) trim(pending.pop());
  }

  // Fit the border to a nearby ledge, even when the land between them
  // opens onto a much larger plain. A minimum cut trades the length of
  // exposed border against the area changing hands. Both are measured
  // in world tiles, so a long but shallow strip can move as a unit.
  function fitLedgeBorders(ids, sites, material, dist, cols, pitch, shoreAllowed, seed) {
    const across = [2-4*cols,6,4*cols-2,-6], band = MAXT+1;
    const adjacent = (j,e) => e===0 ? j+across[j&3] : (j&~3)+((j+e*2-1)&3);
    const tier = j => (material[j]-1)%band;
    const eligible = (a,b) => b>=0 && a!==b && sites[a].region===sites[b].region &&
      sites[a].kind!=='lake' && sites[b].kind!=='lake';
    // Search only the fringe of contested ground. Never use a waterline
    // as a stop here. It would leave strips between the bank and wall.
    const fringe = new Uint8Array(ids.length), queue = new Int32Array(ids.length);
    let count=0;
    for (let j=0; j<ids.length; j++) {
      if (ids[j]<0 || !dist[j]) continue;
      for (let e=0; e<3; e++) {
        const n=adjacent(j,e);
        if (eligible(ids[j],ids[n]) && tier(j)===tier(n)) {
          fringe[j]=1;
          queue[count++]=j;
          break;
        }
      }
    }
    const depth = Math.ceil(24/pitch);
    for (let h=0; h<count; h++) {
      const j=queue[h];
      if (fringe[j]>=depth) break;
      for (let e=0; e<3; e++) {
        const n=adjacent(j,e);
        if (!fringe[n] && dist[n] && ids[n]===ids[j] && tier(j)===tier(n)) {
          fringe[n]=fringe[j]+1;
          queue[count++]=n;
        }
      }
    }
    const index = new Int32Array(ids.length);
    const proposals = [];
    const wallWeight = 0.14;
    const edgeLength = [1, Math.SQRT1_2, Math.SQRT1_2];
    for (let q=0; q<count; q++) {
      const start=queue[q];
      if (!fringe[start]) continue;
      const from=ids[start], cells=[start];
      fringe[start]=0;
      index[start]=1;
      let crosses=false;
      for (let h=0; h<cells.length; h++) {
        const j=cells[h];
        for (let e=0; e<3; e++) {
          const n=adjacent(j,e);
          if (ids[n]!==from) continue;
          if (tier(n)!==tier(j)) crosses=true;
          else if (fringe[n]) {
            fringe[n]=0;
            index[n]=cells.push(n);
          }
        }
      }
      if (crosses) {
        // One seeded preference for this stretch, never per triangle.
        const width=1.5+8*Math.sqrt(hash2(start,seed,547));
        // Four triangles per cell. Divide through by pitch so the
        // edge weights are expressed in cell lengths.
        const cost=0.25*pitch/width;
        const graph=Array.from({length:cells.length+2},()=>[]);
        const sink=graph.length-1;
        function link(a,b,forward,back=0) {
          const u={to:b,cap:forward,rev:graph[b].length};
          const v={to:a,cap:back,rev:graph[a].length};
          graph[a].push(u);
          graph[b].push(v);
        }
        for (const j of cells) {
          let keep=cost, give=0;
          for (let e=0; e<3; e++) {
            const n=adjacent(j,e), len=edgeLength[e];
            if (index[n]) {
              if (n>j) link(index[j],index[n],len,len);
            } else if (ids[n]===from) keep+=tier(n)===tier(j) ? len : wallWeight*len;
            else if (tier(n)===tier(j) && eligible(from,ids[n])) give+=len;
          }
          link(index[j],sink,keep);
          if (give) link(0,index[j],give);
        }
        // A cut can reach several neighbours. Each connected piece
        // must pay for itself against a single recipient's shared edge.
        const chosen=sourceSide(graph,sink);
        for (const first of cells) {
          if (chosen[index[first]]<=0) continue;
          const part=[first];
          chosen[index[first]]=0;
          for (const j of part) for (let e=0; e<3; e++) {
            const n=adjacent(j,e);
            if (chosen[index[n]]) {
              chosen[index[n]]=0;
              part.push(n);
            }
          }
          const proposal={part,from,cost};
          const saving=evaluate(proposal,false);
          if (saving>0) proposals.push({...proposal,saving});
        }
      }
      for (const j of cells) index[j]=0;
    }

    // Opposite sides of a wedge may compete. Prefer the larger saving
    // and recheck each cut against the neighbours that are still there.
    proposals.sort((a,b)=>b.saving-a.saving);
    for (const proposal of proposals) evaluate(proposal,true);

    function evaluate({part,from,cost},apply) {
      const contacts=new Map(), anchors=new Set();
      let cliff=0, flat=0, to=-1, best=0;
      // Use the fringe array as a temporary membership mask once
      // these triangles have left the search queue.
      for (const j of part) fringe[j]=255;
      for (const j of part) for (let e=0; e<3; e++) {
        const n=adjacent(j,e), len=edgeLength[e];
        if (fringe[n]===255) continue;
        if (ids[n]===from) {
          anchors.add(n);
          if (tier(j)===tier(n)) flat+=len;
          else cliff+=len;
        } else if (tier(n)===tier(j) && eligible(from,ids[n])) {
          const total=(contacts.get(ids[n])||0)+len;
          contacts.set(ids[n],total);
          if (total>best) { best=total; to=ids[n]; }
        }
      }
      const saving=cliff ? best-flat-wallWeight*cliff-part.length*cost : 0;
      if (apply && saving>0 && (sites[to].kind!=='shore' || part.every(shoreAllowed))) {
        // All the old owner's contacts must still connect without this strip.
        const reached=new Set([anchors.values().next().value]);
        for (const j of reached) {
          anchors.delete(j);
          if (!anchors.size || reached.size>8*part.length+32) break;
          for (let e=0; e<3; e++) {
            const n=adjacent(j,e);
            if (ids[n]===from && fringe[n]!==255) reached.add(n);
          }
        }
        if (!anchors.size) for (const j of part) ids[j]=to;
      }
      for (const j of part) fringe[j]=0;
      return saving;
    }
  }

  // Dinic's algorithm. Once no flow reaches the sink, the residual
  // source component is the ground on the far side of the cheapest cut.
  function sourceSide(graph,sink) {
    const level=new Int32Array(graph.length), next=new Int32Array(graph.length);
    function push(u,amount) {
      if (u===sink) return amount;
      for (; next[u]<graph[u].length; next[u]++) {
        const edge=graph[u][next[u]];
        if (edge.cap<=1e-8 || level[edge.to]!==level[u]+1) continue;
        const sent=push(edge.to,Math.min(amount,edge.cap));
        if (sent>0) {
          edge.cap-=sent;
          graph[edge.to][edge.rev].cap+=sent;
          return sent;
        }
      }
      return 0;
    }
    while (true) {
      const q=[0];
      level.fill(0);
      level[0]=1;
      for (const u of q) for (const edge of graph[u]) {
        if (edge.cap>1e-8 && !level[edge.to]) {
          level[edge.to]=level[u]+1;
          q.push(edge.to);
        }
      }
      if (!level[sink]) {
        level[0]=0; // zero is also the sentinel for ground outside this cut
        return level;
      }
      next.fill(0);
      while (push(0,Infinity)>0) {}
    }
  }

  // On a dry outcrop bounded by water or ledges, prefer moving a short
  // cut to the rim over leaving a small slice in another territory.
  // Search from contested ground only, and keep broad plains splittable.
  function fitOutcrops(ids, sites, material, dist, cols, pitch, shoreAllowed, seed) {
    const across=[2-4*cols,6,4*cols-2,-6], band=MAXT+1;
    const adjacent=(j,e)=>e===0 ? j+across[j&3] : (j&~3)+((j+2*e-1)&3);
    const seen=new Uint8Array(ids.length);
    for(let start=0;start<ids.length;start++) {
      const m=material[start], a=ids[start];
      if (!m || m>band || a<0 || seen[start]) continue;
      const far=adjacent(start,0), next=adjacent(start,1);
      if ((material[far]!==m || ids[far]===a) && (material[next]!==m || ids[next]===a)) continue;
      const cells=[start];
      seen[start]=1;
      let first=0, b=-1, fixed=-1, rim=0, safe=true;
      for(let h=0;h<cells.length;h++) {
        const j=cells[h], id=ids[j];
        if (id===a) first++;
        else if (b<0) b=id;
        else if (id!==b) safe=false;
        if (!dist[j]) {
          if (fixed>=0 && fixed!==id) safe=false;
          fixed=id;
        }
        for(let e=0;e<3;e++) {
          const n=adjacent(j,e);
          if (material[n]!==m || ids[n]<0 || sites[ids[n]].region!==sites[a].region) {
            rim+=e===0 ? 1 : Math.SQRT1_2;
          } else if (!seen[n]) {
            cells.push(n);
            seen[n]=1;
          }
        }
      }
      if (!safe || b<0 || sites[a].kind==='lake' || sites[b].kind==='lake') continue;
      const area=cells.length*pitch*pitch/4;
      const compact=Math.min(1,Math.PI*cells.length/(rim*rim));
      const share=Math.min(first,cells.length-first)/cells.length;
      const chance=(0.99-0.18*share)/(1+(area/(160*(0.5+compact)))**2);
      if (hash2(start,seed,617)>=chance) continue;
      const to=fixed>=0 ? fixed : first*2>=cells.length ? a : b;
      const from=to===a ? b : a;
      if (sites[to].kind==='shore' && !cells.every(shoreAllowed)) continue;
      // Preserve bridges. The old owner's remaining contacts must still
      // connect outside the patch, without crossing someone else's land.
      const contacts=new Set();
      for (const j of cells) {
        seen[j]=2;
        if (ids[j]!==from) continue;
        for(let e=0;e<3;e++) {
          const n=adjacent(j,e);
          if (material[n]!==m && ids[n]===from) contacts.add(n);
        }
      }
      // A raised centre or hollow wholly inside the patch can move
      // with it. Otherwise its contact with the rim looks like a bridge
      // to distant ground. Stop at water, other owners or a fixed site.
      if (contacts.size>1 && sites[to].kind!=='shore') {
        const checked=new Set(), interior=[];
        for (const root of contacts) {
          if (material[root]>band || checked.has(root)) continue;
          const part=new Set([root]);
          let enclosed=true;
          for (const j of part) {
            checked.add(j);
            if (!dist[j] || part.size>cells.length || material[j]===m ||
                !material[j] || material[j]>band || ids[j]!==from) {
              enclosed=false;
              break;
            }
            for(let e=0;e<3;e++) {
              const n=adjacent(j,e);
              if (seen[n]!==2) part.add(n);
            }
          }
          if (enclosed) for (const j of part) {
            contacts.delete(j);
            interior.push(j);
          }
        }
        for (const j of interior) cells.push(j);
      }
      let connected=true;
      if (contacts.size>1) {
        const reached=new Set([contacts.values().next().value]);
        for (const j of reached) {
          contacts.delete(j);
          if (!contacts.size || reached.size>8*cells.length+32) break;
          for(let e=0;e<3;e++) {
            const n=adjacent(j,e);
            if (seen[n]!==2 && ids[n]===from) reached.add(n);
          }
        }
        connected=!contacts.size;
      }
      for(const j of cells) {
        seen[j]=1;
        if (connected) ids[j]=to;
      }
    }
  }

  // A territory can spill over a cliff and occupy only a tiny corner
  // of the next terrace. Follow the toe instead when the whole pocket
  // has one neighbour on level ground and no site or water of its own.
  function settleLedgePockets(ids, sites, material, dist, cols, pitch, shoreAllowed, seed = 0) {
    const seen = new Uint8Array(ids.length), across = [2-4*cols, 6, 4*cols-2, -6];
    const band = MAXT+1;
    function neighbours(j) {
      return [j+across[j&3], (j&~3)+((j+1)&3), (j&~3)+((j+3)&3)];
    }
    for (let start=0; start<ids.length; start++) {
      const from = ids[start], m = material[start];
      if (from<0 || !m || m>band || seen[start]) continue;
      const far = start+across[start&3], side = (start&~3)+((start+1)&3);
      if ((ids[far]!==from || material[far]===m) && (ids[side]!==from || material[side]===m)) continue;
      // Larger footholds are progressively more likely to stay.
      // Draw once per pocket and measure its area in native tiles.
      const limit = -24 * Math.log1p(-hash2(start,seed,527)) * 4/(pitch*pitch);
      const pocket = [start], anchors = new Set();
      seen[start] = 1;
      let to = -1, safe = true;
      for (let h=0; h<pocket.length && pocket.length<=limit; h++) {
        const j = pocket[h];
        if (!dist[j]) safe = false;
        for (const n of neighbours(j)) {
          if (!material[n] || material[n]>band || ids[n]<0) safe = false;
          else if (material[n]!==m) {
            if (ids[n]===from) anchors.add(n);
          } else if (ids[n]!==from) {
            if (to>=0 && ids[n]!==to) safe = false;
            to = ids[n];
          } else if (!seen[n]) {
            seen[n] = 1;
            pocket.push(n);
          } else if (seen[n]===2) safe = false;
        }
      }
      for (const j of pocket) seen[j] = 2;
      if (!safe || pocket.length>limit || to<0 || sites[from].region!==sites[to].region ||
          (sites[to].kind==='shore' && !pocket.every(shoreAllowed))) continue;
      // Do not remove a bridge. The old owner's contacts must still
      // connect through the neighbouring wall without using the pocket.
      if (anchors.size>1) {
        const first = anchors.values().next().value;
        const reached = new Set([first]);
        for (const j of reached) {
          anchors.delete(j);
          if (!anchors.size || reached.size>4*limit) break;
          for (const n of neighbours(j))
            if (ids[n]===from && material[n]===material[first]) reached.add(n);
        }
        if (anchors.size) continue;
      }
      for (const j of pocket) ids[j] = to;
    }
  }

  // Shorten a shared edge inside a small square where exactly two territories
  // meet. The two perimeter crossings stay fixed. All replacements use actual
  // tile sides and diagonals, so both owners and the renderer see the same cut.
  function settleTerritories(ids, cols, rows, locked, sites, shoreAllowed = () => true, material) {
    for (const size of material ? [12, 8, 6, 4, 2] : [6, 4, 2]) {
      const offsets = [], rim = [], vertices = [];
      const stride = 4 * size;
      for (let y = 0; y < size; y++) for (let x = 0; x < size; x++)
        for (let k = 0; k < 4; k++) offsets.push(4 * (y * cols + x) + k);
      function side(x, y, tile, k) {
        vertices.push([x, y]);
        rim.push(tile * 4 + k);
      }
      for (let i = 0; i < size; i++) side(i, 0, i, 0);
      for (let i = 0; i < size; i++) side(size, i, (i + 1) * size - 1, 1);
      for (let i = 0; i < size; i++) side(size - i, size, size * size - i - 1, 2);
      for (let i = 0; i < size; i++) side(0, size - i, (size - i - 1) * size, 3);

      const cache = new Map();
      function shortcuts(start, end) {
        const key = start * rim.length + end;
        if (cache.has(key)) return cache.get(key);
        const result = [];
        cache.set(key, result);
        const [px, py] = vertices[start], [qx, qy] = vertices[end];
        const dx = qx - px, dy = qy - py, steep = Math.abs(dy) > Math.abs(dx);
        const diagonal = Math.min(Math.abs(dx), Math.abs(dy));
        const straight = Math.max(Math.abs(dx), Math.abs(dy)) - diagonal;
        const xSign = Math.sign(dx) || 1, ySign = Math.sign(dy) || 1;
        const cx = [0.5, 5/6, 0.5, 1/6], cy = [1/6, 0.5, 5/6, 0.5];
        for (let lead = 0; lead <= (diagonal ? straight : 0); lead++) {
          const mask = new Uint8Array(offsets.length);
          for (let j = 0; j < mask.length; j++) {
            const x = (((j >> 2) % size) + cx[j & 3] - px) * xSign;
            const y = (Math.floor(j / stride) + cy[j & 3] - py) * ySign;
            mask[j] = (steep ? x : y) > Math.min(diagonal, Math.max(0, (steep ? y : x) - lead));
          }
          if (!mask[rim[start]]) for (let j = 0; j < mask.length; j++) mask[j] ^= 1;
          if (rim.every((j, k) => mask[j] === Number(k >= start && k < end))) result.push(mask);
        }
        return result;
      }

      const step = size / 2;
      for (let y = 0; y <= rows - size; y += step) for (let x = 0; x <= cols - size; x += step) {
        const base = 4 * (y * cols + x);
        let last = ids[base + offsets[rim[rim.length - 1]]], start = -1, end = -1;
        for (let k = 0; k < rim.length; k++) {
          const id = ids[base + offsets[rim[k]]];
          if (id < 0) { start = -1; break; }
          if (id !== last) {
            if (start < 0) start = k;
            else if (end < 0) end = k;
            else { start = -1; break; }
          }
          last = id;
        }
        if (start < 0 || end < 0) continue;
        const a = ids[base + offsets[rim[start]]], b = ids[base + offsets[rim[end]]];
        if (sites[a].region !== sites[b].region) continue;
        let length = 0, water = false;
        for (let j = 0; j < offsets.length; j++) {
          if (material && material[base + offsets[j]] > MAXT+1) water = true;
          const tile = j & ~3, k = j & 3, id = ids[base + offsets[j]];
          if (id !== a && id !== b) { length = 0; break; }
          if (id !== ids[base + offsets[tile + ((k + 1) & 3)]]) length += Math.SQRT1_2;
          if (k === 1 && j % stride < stride - 4 && id !== ids[base + offsets[j + 6]]) length++;
          if (k === 2 && j + stride < offsets.length && id !== ids[base + offsets[j + stride - 2]]) length++;
        }
        const dx = Math.abs(vertices[start][0] - vertices[end][0]), dy = Math.abs(vertices[start][1] - vertices[end][1]);
        // Fit a longer chord across shared water, including an
        // equal-length path with unnecessary bends along the bank.
        if (!length || (!water && size>6)) continue;
        const shortest = Math.max(dx, dy) + (Math.SQRT2 - 1) * Math.min(dx, dy);
        if (!water && length <= shortest + 1e-6) continue;
        const candidates = shortcuts(start, end);
        let best, fewest = water ? size*size + 1 : size*3 + 1;
        for (const cut of candidates) {
          let changes = 0;
          for (let j = 0; j < cut.length; j++) {
            const v = base + offsets[j];
            const next = cut[j] ? a : b;
            if (ids[v] === next) continue;
            if (locked[v] || (sites[next].kind === 'shore' && !shoreAllowed(v)) ||
                ++changes >= fewest) { changes = Infinity; break; }
          }
          if (changes < fewest) { fewest = changes; best = cut; }
        }
        if (best) for (let j = 0; j < best.length; j++) ids[base + offsets[j]] = best[j] ? a : b;
      }
    }
    cutTerritorySteps(ids,cols,sites,shoreAllowed,j=>locked[j]);
  }

  function cutTerritorySteps(ids,cols,sites,shoreAllowed,locked) {
    // Narrow strips between a cliff and the sea can have no clear
    // fitting window. Cut the corners of consecutive full-cell steps
    // on one side of the border, leaving the opposite bank untouched.
    const side = [-cols,1,cols,-1];
    for (let k=0; k<4; k++) {
      const l = (k+1)%4, along = 4*(side[k]-side[l]);
      const facing = 4*side[k]+(k+2)%4, other = 4*side[l]+(l+2)%4;
      function step(b,a,c) {
        return ids[b]===a && ids[b+1]===a && ids[b+2]===a && ids[b+3]===a &&
          ids[b+facing]===c && ids[b+other]===c && !locked(b+k) && !locked(b+l) &&
          (sites[c].kind !== 'shore' || (shoreAllowed(b+k) && shoreAllowed(b+l)));
      }
      for (let b=4*cols; b<ids.length-4*cols; b+=4) {
        const a = ids[b], c = ids[b+facing];
        if (a===c || a<0 || c<0 || sites[a].region !== sites[c].region || !step(b,a,c)) continue;
        if (!step(b+along,a,c)) continue;
        for (let v=b; step(v,a,c); v+=along) ids[v+k] = ids[v+l] = c;
      }
    }
  }

  const regionTypes = require('./regions.json');

  // World values are multipliers. Region and locality overrides multiply
  // the inherited value, so a change at the root reaches all descendants.
  const waterKeys = ['waterBodies','waterBodySize','waterBodySizeVariability',
    'rivers','riverSize','riverSizeVariability'];
  const physicalKeys = ['hilliness',...waterKeys];
  function regionProfiles(overrides,waterDepth) {
    if (!Number.isFinite(waterDepth) || waterDepth<=0 || waterDepth>3) throw new RangeError('Invalid waterDepth');
    const types = {}, depths = {};
    let needsPlan=false;
    for (const [kind,config] of Object.entries(regionTypes)) {
      const edit=overrides[kind];
      const settings={...config.settings,...edit?.settings};
      function profile(values,local) {
        const keys=local ? [...physicalKeys,'subregionSize','subregionSizeVariability'] :
          [...physicalKeys,'regionSize','regionSizeVariability','subregionSize','subregionSizeVariability'];
        const result={};
        for (const key of keys) {
          const n=values[key] ?? 1;
          if (!Number.isFinite(n) || n<0 || n>3 || (key.endsWith('Size') && !n))
            throw new RangeError('Invalid '+kind+' '+key);
          result[key]=n;
          if (n!==1 && !key.startsWith('subregion')) needsPlan=true;
        }
        return result;
      }
      // Depth is applied to the final territories. It must never trigger
      // the preliminary region pass that reshapes hills and drainage.
      function multiplier(n=1) {
        if (!Number.isFinite(n) || n<=0 || n>3) throw new RangeError('Invalid '+kind+' waterDepth');
        return n;
      }
      const base=multiplier(settings.waterDepth);
      depths[kind]={base};
      const region=profile(settings,false), children={};
      for (const [name,child] of Object.entries(config.subregions)) {
        const local={...child.settings,...edit?.subregions?.[name]?.settings};
        depths[kind][name]=base*multiplier(local.waterDepth);
        const values=profile(local,true);
        for (const key of Object.keys(values)) values[key]*=region[key];
        children[name]=values;
      }
      types[kind]={region,children};
    }
    return {types,needsPlan,depths:{profiles:depths,scale:waterDepth}};
  }

  function nameLocalities(subs, regions, seed) {
    const prefixes = ['Silver', 'Amber', 'Blue', 'Copper', 'Grey', 'Golden', 'Dawn', 'Dusk', 'Pale', 'Quiet', 'Mist', 'Shadow'];
    const syllables = ['al', 'bel', 'cor', 'den', 'el', 'fen', 'gal', 'ir', 'kel', 'lor', 'mar', 'nor', 'or', 'ren', 'sil', 'var'];
    const used = new Map();
    for (const sub of subs) {
      if (!used.has(sub.region)) used.set(sub.region, new Set());
      const names = used.get(sub.region), nouns = regionTypes[regions[sub.region].kind].subregions[sub.kind].names;
      const rng = Rng(hseed(seed, sub.site, 439));
      const noun = rng.int(0, nouns.length - 1), prefix = rng.int(0, prefixes.length - 1);
      let attempt = 0, name;
      do {
        const row = Math.floor(attempt / nouns.length);
        name = nouns[(noun + attempt) % nouns.length];
        if (row > 0 && row <= prefixes.length) name = prefixes[(prefix + row - 1) % prefixes.length] + ' ' + name;
        else if (row > prefixes.length) {
          // A productive place name also works in unusually large merged regions.
          let n = row - prefixes.length, place = '';
          do {
            n--;
            place = syllables[n % syllables.length] + place;
            n = Math.floor(n / syllables.length);
          } while (n);
          name = place[0].toUpperCase() + place.slice(1) + ' ' + name;
        }
        attempt++;
      } while (names.has(name));
      names.add(name);
      sub.name = name;
    }
  }

  // Measure the settled terraces within each proposed territory. A connected
  // summit contributes once, however wide its top or long its cliff edge.
  function reliefBiomeWeights(owners, material, regionCount, cols, pitch) {
    const band = MAXT + 1;
    const profiles = Array.from({length: regionCount}, () => ({area: 0, sum: 0, squares: 0, crests: 0}));
    const across = [2 - 4 * cols, 6, 4 * cols - 2, -6];
    if (kernels?.active) kernels.relief(owners,material,profiles,cols,pitch,band);
    else measure();
    function measure() {
      const seen = new Uint8Array(owners.length), queue = [];
      for (let start = 0; start < owners.length; start++) {
        const owner = owners[start];
        if (seen[start] || owner < 0 || !material[start]) continue;
        const tier = (material[start] - 1) % band;
        let dryArea = 0, uphill = false, downhillInside = false;
        queue.length = 0;
        queue.push(start);
        seen[start] = 1;
        for (let head = 0; head < queue.length; head++) {
          const j = queue[head], side = j & 3, cell = j - side;
          if (material[j] <= band) dryArea++;
          for (const n of [cell + ((side + 1) & 3), cell + ((side + 3) & 3), j + across[side]]) {
            if (!material[n]) continue;
            const otherTier = (material[n] - 1) % band;
            if (otherTier > tier) uphill = true;
            if (owners[n] !== owner) continue;
            if (otherTier < tier && material[n] <= band) downhillInside = true;
            if (otherTier === tier && !seen[n]) {
              seen[n] = 1;
              queue.push(n);
            }
          }
        }
        const p = profiles[owner];
        p.area += dryArea;
        p.sum += tier * dryArea;
        p.squares += tier * tier * dryArea;
        if (!uphill && downhillInside) {
          const tiles = dryArea * pitch * pitch / 4;
          p.crests += tiles / (tiles + 4);
        }
      }
    }
    return profiles.map(p => {
      const mean = p.sum / Math.max(1, p.area);
      const variance = Math.max(0, p.squares / Math.max(1, p.area) - mean * mean);
      const relief = variance / (variance + 0.12);
      const repeated = 1 - Math.exp(-Math.max(0, p.crests - 1));
      return {
        meadow: 1.5 / (1 + 8 * Math.max(0, mean - 1) ** 2),
        hills: 0.015 + relief * (0.12 + 0.25 * Math.min(1, p.crests) + 6 * repeated)
      };
    });
  }

  // Sample the air masses in the same warped space used to blend them.
  // Areas with more land have better odds of drawing a centre on land.
  // Offshore air can still reach a coast or cross a strait.
  function atlasClimate({config,inputs,steps}) {
    const {seed,width,height,cols,rows,pitch,count}=config;
    const {coast}=inputs.base;
    const spacing=Math.max(22,Math.min(110,Math.min(width,height)/4));
    const stride=Math.ceil(width/spacing)+6;
    const rng=Rng(hseed(seed,591)), warp=hseed(seed,593);
    const centres=[];
    for (let y=-3; y<Math.ceil(height/spacing)+3; y++) {
      for (let x=-3; x<stride-3; x++) {
        centres.push({cx:x+0.12+0.76*rng.f(),cy:y+0.12+0.76*rng.f(),
          anomaly:0.58*(rng.f()-0.5),reach:1.28+0.42*rng.f(),area:0,site:-1});
      }
    }
    const u=new Float32Array(count),v=new Float32Array(count);
    const cumulative=new Float64Array(rows+1);
    steps.run('sample-land',()=>{
      if(kernels?.active) kernels.warp(cols,pitch,spacing,warp,u,v);
      for (let i=0;i<count;i++) {
        const col=i%cols,row=Math.floor(i/cols);
        if(!kernels?.active) {
          const x=(col+0.5)*pitch/spacing,y=(row+0.5)*pitch/spacing;
          u[i]=x+0.72*(fbm(x,y,warp,3)-0.5);
          v[i]=y+0.72*(fbm(x,y,warp+1,3)-0.5);
        }
        const corners=tileN(coast,col,row);
        if (corners<3) continue;
        const area=corners===4 ? 1 : 0.5;
        cumulative[row+1]+=area;
        const c=centres[(Math.floor(v[i])+3)*stride+Math.floor(u[i])+3];
        c.area+=area;
        // Weighted reservoir sampling keeps just one candidate per mass.
        if (hash2(i,seed,595)*c.area<area) c.site=i;
      }
      for (let y=1;y<=rows;y++) cumulative[y]+=cumulative[y-1];
      steps.output('landArea',cumulative[rows]*pitch*pitch);
    });
    steps.run('air-masses',()=>{
      let anchored=0;
      for (const [id,c] of centres.entries()) {
        const fraction=c.area*(pitch/spacing)**2;
        const onLand=c.site>=0 && hash2(id,seed,597)<-Math.expm1(-6*fraction);
        let y=c.cy*spacing/pitch;
        if (onLand) {
          c.cx=u[c.site]; c.cy=v[c.site];
          y=Math.floor(c.site/cols)+0.5;
          anchored++;
        }
        // Blend geographic latitude with the fraction of land to the
        // north. Broad oceans and distant islets needn't consume a zone.
        const row=Math.min(rows-1,Math.max(0,Math.floor(y)));
        const t=Math.max(0,Math.min(1,y-row));
        const north=cumulative[row]+t*(cumulative[row+1]-cumulative[row]);
        const latitude=y*pitch/height;
        const position=cumulative[rows] ? 0.4*latitude+0.6*north/cumulative[rows] : latitude;
        const south=1/(1+Math.exp(7*(0.5-position)));
        c.warmth=0.52+0.64*(south-0.5)+c.anomaly;
        if (steps.selected && onLand) steps.mark('point',{type:'air-mass',
          x:(c.site%cols+0.5)*pitch,y:y*pitch,warmth:c.warmth});
      }
      steps.indicator('anchored',anchored);
      steps.output('centres',centres);
    });
    const field=new Uint8Array(count);
    if(kernels?.active) kernels.climate(stride,centres,u,v,field);
    else for (let i=0;i<count;i++) {
      const first=(Math.floor(v[i])+1)*stride+Math.floor(u[i])+1;
      let sum=0,total=0;
      for (let dy=0;dy<5;dy++) for (let dx=0;dx<5;dx++) {
        const c=centres[first+dy*stride+dx];
        const d2=(u[i]-c.cx)**2+(v[i]-c.cy)**2;
        if (d2>=c.reach*c.reach) continue;
        const w=(1-d2/(c.reach*c.reach))**4;
        sum+=w*c.warmth;
        total+=w;
      }
      const warmth=total ? sum/total : centres[first+2*stride+2].warmth;
      field[i]=Math.round(255*Math.max(0,Math.min(1,warmth)));
    }
    return {cols,rows,pitch,coast,baseClimate:steps.output('climate',field)};
  }

  // A short crossing can support a distinct offshore region, while
  // isolation favours independence again farther out. Area and neighbours
  // add independent chances, with diminishing returns.
  function islandRegionChance(area,gap,pieces,regionSize) {
    const near=0.95*Math.exp(-gap/5);
    const remote=1.8/(1+(28/gap)**2);
    const weight=0.06+near+remote+area/170+0.95*(pieces-1);
    return -Math.expm1(-weight/Math.sqrt(regionSize));
  }

  // Fit the complete height field, including detached land, before fitting
  // any walls or routing water. Use a single scale for both axes. Coordinates
  // here are cell centres in survey space, heights stay in their original units.
  function fitHeightMap(cols,rows,width,height,pitch,land,altitude,moisture,dryHollow,features) {
    let left=cols, right=-1, top=rows, bottom=-1;
    for (let i=0; i<land.length; i++) if (land[i]) {
      const x=i%cols, y=Math.floor(i/cols);
      left=Math.min(left,x); right=Math.max(right,x);
      top=Math.min(top,y); bottom=Math.max(bottom,y);
    }
    if (right<0) return;
    // Reserve five percent of each dimension on each side. Round inward
    // on the survey lattice, including the last partial cell of a wide map.
    const inset=n=>Math.max(2,Math.ceil(n/(20*pitch)));
    const loX=inset(width), loY=inset(height);
    const hiX=Math.min(cols-2,Math.floor(19*width/(20*pitch)));
    const hiY=Math.min(rows-2,Math.floor(19*height/(20*pitch)));
    const w=loX+hiX, h=loY+hiY;
    const scale=Math.min((hiX-loX)/(right-left+1),(hiY-loY)/(bottom-top+1));
    const cx=(left+right)/2, cy=(top+bottom)/2;
    const mask=land.slice(), z=altitude.slice(), rain=moisture.slice(), hollow=dryHollow.slice();
    land.fill(0); altitude.fill(0); moisture.fill(0); dryHollow.fill(0);
    for (let y=0;y<rows;y++) {
      const v=Math.max(0,Math.min(rows-1,cy+(y+0.5-h/2)/scale));
      const row=Math.floor(v), fy=v-row;
      for (let x=0;x<cols;x++) {
        const u=Math.max(0,Math.min(cols-1,cx+(x+0.5-w/2)/scale));
        const col=Math.floor(u), fx=u-col, i=y*cols+x;
        const a=row*cols+col, b=col+1<cols ? a+1 : a, c=row+1<rows ? a+cols : a, d=c+(b-a);
        const nw=(1-fx)*(1-fy),ne=fx*(1-fy),sw=(1-fx)*fy,se=fx*fy;
        const wa=nw*mask[a], wb=ne*mask[b], wc=sw*mask[c], wd=se*mask[d];
        const cover=wa+wb+wc+wd;
        // Only land samples contribute to a fitted coastal height.
        if (cover<0.5 || x<loX || x>=hiX || y<loY || y>=hiY ||
            u<left-0.5 || u>=right+0.5 || v<top-0.5 || v>=bottom+0.5) {
          continue;
        }
        land[i]=1;
        altitude[i]=(wa*z[a]+wb*z[b]+wc*z[c]+wd*z[d])/cover;
        moisture[i]=(wa*rain[a]+wb*rain[b]+wc*rain[c]+wd*rain[d])/cover;
        dryHollow[i]=hollow[Math.round(v)*cols+Math.round(u)];
      }
    }
    for (const f of features) {
      const x=Math.floor(w/2+(f.site%cols-cx)*scale);
      const y=Math.floor(h/2+(Math.floor(f.site/cols)-cy)*scale);
      f.site=y*cols+x;
      f.x=Math.floor((x+0.5)*pitch);
      f.y=Math.floor((y+0.5)*pitch);
    }
  }

  // Underwater terraces use the same three-corner rule as the land. On
  // coarse surveys interpolate the four native tile corners before cutting
  // blocks, so a contour still follows whole tiles and diagonal halves.
  function waterBlocks(corners,stride,pitch,x,y,side) {
    const u=x%pitch, v=y%pitch, j=(y-v)/pitch*stride+(x-u)/pitch;
    const a=corners[j], b=corners[j+1], c=corners[j+stride+1], d=corners[j+stride];
    let nw=a,ne=b,se=c,sw=d;
    if (pitch>1) {
      const left=a+(d-a)*v/pitch, right=b+(c-b)*v/pitch;
      const bottomLeft=left+(d-a)/pitch, bottomRight=right+(c-b)/pitch;
      nw=left+(right-left)*u/pitch;
      ne=nw+(right-left)/pitch;
      sw=bottomLeft+(bottomRight-bottomLeft)*u/pitch;
      se=sw+(bottomRight-bottomLeft)/pitch;
    }
    const edge=side===0 ? Math.min(nw,ne,Math.max(sw,se)) :
      side===1 ? Math.min(ne,se,Math.max(nw,sw)) :
      side===2 ? Math.min(sw,se,Math.max(nw,ne)) : Math.min(nw,sw,Math.max(ne,se));
    return Math.max(1,Math.round(edge));
  }

  // Fit the block contours to steep underwater slopes. Share excess
  // elevation between two wet corners. A dry corner can never set a
  // depth, so a deep basin may run right up to a cliff.
  function fitDepthContours(corners,stride,pitch,links) {
    const pending=[], queued=new Uint8Array(corners.length);
    function revisit(i) {
      if (!queued[i]) {
        queued[i]=1;
        pending.push(i);
      }
    }
    function balance(i,j) {
      const a=corners[i], b=corners[j];
      if (!b || Math.abs(a-b)<=pitch) return;
      // Leave some slack so the neighbours can settle without repeatedly
      // trading a rounding error. Each adjustment conserves total depth.
      const shift=(a-b-Math.sign(a-b)*0.9*pitch)*0.5;
      corners[i]=a-shift;
      corners[j]=b+shift;
      revisit(i);
      revisit(j);
    }
    for (let i=0;i<corners.length;i++) if (corners[i]) {
      if (links[i]&8) balance(i,i-1);
      if (links[i]&1) balance(i,i-stride);
    }
    while (pending.length) {
      const i=pending.pop();
      queued[i]=0;
      if (links[i]&8) balance(i,i-1);
      if (links[i]&2) balance(i,i+1);
      if (links[i]&1) balance(i,i-stride);
      if (links[i]&4) balance(i,i+stride);
    }
  }

  // Overlapping shoals and hollows. Draw their centres at a rate per
  // wet tile, with their own orientation, length and curvature. A small
  // lake can miss them entirely. Keep the two water systems separate.
  function bedRelief(cols,rows,pitch,wet,lakeBits,seed) {
    const events=Rng(hseed(seed,733)), relief=new Float32Array(wet.length);
    const interval=()=>-Math.log(1-events.f())*720/(pitch*pitch);
    // Across the whole map, reject dry centres without moving the next
    // draw. Editing one lake should never move distant ocean shoals.
    for (let n=0,next=interval();next<wet.length;n++,next+=interval()) {
      const i=Math.floor(next);
      if (!wet[i]) continue;
      const rng=Rng(hseed(seed,739,n));
      const x=i%cols,y=Math.floor(i/cols),lake=!!lakeBits[i];
      const angle=rng.f()*Math.PI, c=Math.cos(angle),s=Math.sin(angle);
      const width=(7+10*rng.f())*(lake ? 0.6 : 1);
      const length=width*(1.15+1.9*rng.f()), bend=rng.f()-0.5;
      const height=(rng.chance(0.5) ? -1 : 1)*(0.55+1.25*rng.f());
      const radius=Math.ceil((length+width)/pitch);
      for (let v=Math.max(0,y-radius);v<=Math.min(rows-1,y+radius);v++) {
        for (let u=Math.max(0,x-radius);u<=Math.min(cols-1,x+radius);u++) {
          const j=v*cols+u;
          if (!wet[j] || !!lakeBits[j]!==lake) continue;
          const a=((u-x)*c+(v-y)*s)*pitch/length;
          if (Math.abs(a)>=1) continue;
          const b=((v-y)*c-(u-x)*s)*pitch/width+bend*Math.sin(3*a);
          const t=1-a*a-b*b;
          if (t>0) relief[j]+=height*t*t;
        }
      }
    }
    return relief;
  }

  // A one-tile sliver at the tip of a basin can become a separate
  // contour after rounding. Open and close the continuous depth field
  // with a diamond, keeping diagonal slopes and ignoring dry corners.
  function trimDepthSlivers(corners,stride,pitch,links) {
    const radius=Math.ceil(2/pitch);
    const scratch=new Float32Array(corners.length);
    const filtered=new Float32Array(corners.length);
    let src=corners, dst=scratch;
    for (let pass=0;pass<4*radius;pass++) {
      const lower=pass<radius || pass>=3*radius;
      for (let i=0;i<src.length;i++) {
        const z=src[i];
        if (!z) continue;
        const m=links ? links[i] : 5 | (i%stride ? 8 : 0) | (i%stride<stride-1 ? 2 : 0);
        const a=m&8 ? src[i-1] || z : z;
        const b=m&2 ? src[i+1] || z : z;
        const c=m&1 ? src[i-stride] || z : z, d=m&4 ? src[i+stride] || z : z;
        dst[i]=lower ? Math.min(z,a,b,c,d) : Math.max(z,a,b,c,d);
      }
      src=dst;
      dst=src===scratch ? filtered : scratch;
    }
    // A contour running into a bank is a legitimate edge, including
    // in narrow lakes. Only trim where water surrounds the corner.
    for (let i=stride;i<corners.length-stride;i++) {
      if (links && links[i]!==15) continue;
      if (i%stride && i%stride<stride-1 && corners[i-1] && corners[i+1] &&
          corners[i-stride] && corners[i+stride]) corners[i]=filtered[i];
    }
  }

  // Integrate a spatially varying slope starting at every water's edge.
  // The upwind Eikonal update uses the two shallower neighbours on
  // perpendicular axes. This lets fronts meet in straits without a seam
  // and avoids counting a diagonal as two full steps.
  function propagateDepth(depth,links,cost,cols,rows) {
    if(kernels?.active) return kernels.propagateDepth(depth,links,cost,cols);
    let changed;
    do {
      changed=false;
      for (const dy of [1,-1]) for (const dx of [1,-1]) {
        for (let y=dy>0 ? 0 : rows-1;y>=0 && y<rows;y+=dy) {
          const end=y*cols+(dx>0 ? cols : -1);
          for (let i=y*cols+(dx>0 ? 0 : cols-1);i!==end;i+=dx) {
            const m=links[i];
            if (!m || depth[i]<=cost[i]*Math.SQRT1_2) continue;
            const a=Math.min(m&8 ? depth[i-1] : Infinity,m&2 ? depth[i+1] : Infinity);
            const b=Math.min(m&1 ? depth[i-cols] : Infinity,m&4 ? depth[i+cols] : Infinity);
            const low=Math.min(a,b);
            if (low>=depth[i]) continue;
            const s=cost[i], delta=Math.abs(a-b);
            const z=Math.fround(delta>=s ? low+s : (a+b+Math.sqrt(2*s*s-delta*delta))/2);
            if (z<depth[i]) {
              depth[i]=z;
              changed=true;
            }
          }
        }
      }
    } while (changed);
  }

  function bathymetry(grid,shapes,regions,subs,{profiles,scale},elevation,fill,seed=0) {
    const {cols,rows,pitch,regionTriangles,subTriangles}=grid;
    const {material,lakeBits}=shapes;
    const count=cols*rows;
    const local=subs.map(s=>profiles[regions[s.region].kind][s.kind]);
    function profile(j) {
      return local[subTriangles[j]] ?? (regionTriangles[j]>=0 ? profiles[regions[regionTriangles[j]].kind].base : 1);
    }
    const wet=new Uint8Array(count), links=new Uint8Array(count);
    const depth=new Float32Array(count), slope=new Float32Array(count);
    const order=new Int32Array(count), distance=new Int32Array(count).fill(-1);
    const coast=hseed(seed,709), shelf=hseed(seed,719), floor=hseed(seed,727);
    const offsets=[-cols,1,cols,-1], dx=[0,1,0,-1], dy=[-1,0,1,0];
    let tail=0;
    for (let i=0;i<count;i++) {
      wet[i]=lakeBits[i];
      if (!wet[i]) for (let k=0;k<4;k++) if (!material[4*i+k]) wet[i]|=1<<k;
    }

    // Only dry ground contributes elevation. Measure the rise inland
    // relative to the water surface, including high, level lake shores.
    function bank(i,j,k,u,v) {
      const lake=!!lakeBits[i], step=Math.hypot(u,v)*pitch;
      const level=lake ? fill[i] || (material[4*i+(k+2)%4]-1)%(MAXT+1) : 1;
      const bias=profile(4*j+k);
      let grade=0;
      for (let d=0;d*step<=7;d++) {
        const x=j%cols+d*u,y=Math.floor(j/cols)+d*v;
        if (x<0 || y<0 || x>=cols || y>=rows) break;
        const p=y*cols+x;
        if (wet[p] & (1<<k)) break;
        const tier=(material[4*p+k]-1)%(MAXT+1);
        const height=wet[p] ? tier : Math.max(tier,elevation[p]-0.15);
        grade=Math.max(grade,(height-level)/((d+1)*step));
      }
      // A correlated draw can give a sheltered shelf below a cliff or
      // an abrupt drop along an otherwise gentle coast.
      const rock=vnoise((i%cols)*pitch/19,Math.floor(i/cols)*pitch/19,coast);
      const drop=1/(1+Math.exp(4.2-8*grade/(grade+0.32)-8.5*(rock-0.5)-2*Math.log(bias)));
      return (0.115+0.61*drop)*bias**0.8;
    }

    for (let i=0;i<count;i++) if (wet[i]) {
      const x=i%cols,y=Math.floor(i/cols);
      let sum=0,n=0;
      for (let k=0;k<4;k++) {
        if (!(wet[i] & (1<<k))) continue;
        const next=(k+1)%4, opposite=(k+2)%4;
        if (wet[i]!==15 && (wet[i] & (1<<next))) {
          sum+=bank(i,i,opposite,-dx[k]-dx[next],-dy[k]-dy[next]);
          n++;
        }
        if (x+dx[k]<0 || x+dx[k]>=cols || y+dy[k]<0 || y+dy[k]>=rows) continue;
        const j=i+offsets[k];
        if ((wet[j] & (1<<opposite)) && !!lakeBits[i]===!!lakeBits[j]) {
          links[i]|=1<<k;
        } else {
          sum+=bank(i,j,opposite,dx[k],dy[k]);
          n++;
        }
      }
      if (n) {
        slope[i]=sum/n;
        distance[i]=0;
        order[tail++]=i;
      }
    }

    // Extend the inclination through connected water only. Blend banks
    // where they meet before integrating, so a change of nearest bank
    // can never reset the depth accumulated along a slope.
    const banks=tail;
    for (let h=0;h<tail;h++) {
      const i=order[h];
      let sum=0,n=0;
      for (let k=0;k<4;k++) if (links[i] & (1<<k)) {
        const j=i+offsets[k];
        if (distance[j]<0) {
          distance[j]=distance[i]+1;
          order[tail++]=j;
        } else if (distance[j]<distance[i]) {
          sum+=slope[j];
          n++;
        }
      }
      if (n) slope[i]=sum/n;
    }
    // Average in both directions across a front, including narrow channels.
    for (const direction of [1,-1,1,-1]) {
      for (let h=0;h<tail;h++) {
        const i=order[direction>0 ? h : tail-1-h];
        let sum=2*slope[i],n=2;
        for (let k=0;k<4;k++) if (links[i] & (1<<k)) {
          sum+=slope[i+offsets[k]];
          n++;
        }
        slope[i]=sum/n;
      }
    }
    const terrain=bedRelief(cols,rows,pitch,wet,lakeBits,seed);
    for (let h=0;h<tail;h++) {
      const i=order[h],x=(i%cols)*pitch,y=Math.floor(i/cols)*pitch;
      const variation=fbm(x/26,y/26,shelf,3);
      const d=distance[i]*pitch;
      const t=d/(7+13*variation);
      const ocean=0.23*Math.exp(3.4*(variation-0.5));
      let grade=ocean+(slope[i]-ocean)/(1+t*t);
      if (lakeBits[i]) {
        // Lake regions and their water subregions also shape the bed.
        let sum=0,n=0;
        for (let k=0;k<4;k++) if (wet[i] & (1<<k)) {
          sum+=profile(4*i+k);
          n++;
        }
        grade*=1.6*Math.sqrt(sum/n);
      }
      // Neighbouring stretches of the same bank can have very
      // different shelf widths, even on a long straight coast.
      const rough=vnoise((0.8*x+0.6*y)/13,(0.8*y-0.6*x)/13,shelf+17)-0.5;
      const rate=scale*grade*Math.exp(1.95*rough+0.85*(variation-0.5)+0.4*terrain[i]);
      slope[i]=pitch*Math.min(0.95,rate);
      // A steep bank may already be submerged by a block or two at
      // the waterline. Diagonal banks cross the centre of their cell.
      const drop=1.8*rate*rate/(1+rate*rate);
      depth[i]=h<banks ? drop+(wet[i]===15 ? 0.5*slope[i] : 0) : Infinity;
    }
    propagateDepth(depth,links,slope,cols,rows);
    for (let i=0;i<count;i++) if (wet[i]) {
      // The deep ocean flattens gradually. Broad, independent folds can
      // still form offshore shoals without tracing the coastline.
      const z=10*Math.log1p(depth[i]/10);
      const relief=fbm((i%cols)*pitch/58,Math.floor(i/cols)*pitch/58,floor,3)-0.5;
      // Vary the bed itself as well as the rate of descent. Limit the
      // amplitude by available depth to keep shallow banks submerged.
      const feature=Math.tanh(terrain[i]);
      depth[i]=1+z+11*relief*z*z/(48+z*z)+4.8*feature*z/(7+z);
    }

    // As the current spreads into standing water, sediment raises a fan
    // of bed in the direction of flow. Leave the first block submerged.
    // Reuse the shore flood's scratch space now that depths are integrated.
    function deposit(from,to,flow) {
      if (!wet[to] || !(flow>0)) return;
      const x=to%cols, y=Math.floor(to/cols);
      const vx=x-from%cols, vy=y-Math.floor(from/cols);
      const unit=pitch/Math.hypot(vx,vy);
      const rng=Rng(hseed(seed,743,from,to));
      const load=Math.log1p(Math.sqrt(flow));
      const reach=(4+10*load)*(0.72+0.6*rng.f())*(lakeBits[to] ? 0.75 : 1);
      const spread=0.32+0.32*rng.f(), drift=0.5*(rng.f()-0.5);
      const fillFraction=(0.68+0.3*rng.f())*(1-Math.exp(-4*load));
      let end=1;
      order[0]=to;
      distance[to]=-2;
      for (let h=0;h<end;h++) {
        const i=order[h], u=i%cols-x, v=Math.floor(i/cols)-y;
        const along=unit*(u*vx+v*vy), across=unit*(v*vx-u*vy);
        const t=Math.max(0,along)/reach;
        const width=1.5+load+spread*reach*Math.sqrt(t);
        const r2=(along/(along<0 ? 1.5+load : reach))**2+((across-drift*along)/width)**2;
        if (r2>=1) continue;
        depth[i]-=(depth[i]-1)*fillFraction*(1-r2)**2;
        // Walk only shared wet sides, outward from this mouth. A narrow
        // spit or a dry diagonal must shelter the water on its far side.
        for (let k=0;k<4;k++) if (links[i] & (1<<k)) {
          const j=i+offsets[k];
          if (distance[j]===-2 || u*dx[k]+v*dy[k]<0) continue;
          distance[j]=-2;
          order[end++]=j;
        }
      }
      for (let h=0;h<end;h++) distance[order[h]]=0;
    }
    for (const {from,seaCell,flow} of shapes.rivers?.mouths ?? []) deposit(from,seaCell,flow);
    for (const {from,to,flow} of shapes.rivers?.lakeInlets ?? []) deposit(from,to,flow);

    const corners=new Float32Array((cols+1)*(rows+1));
    const cornerLinks=new Uint8Array(corners.length);
    for (let y=0;y<=rows;y++) {
      const a=Math.max(0,y-1)*cols,b=Math.min(rows-1,y)*cols;
      for (let x=0;x<=cols;x++) {
        const l=Math.max(0,x-1),r=Math.min(cols-1,x);
        const nw=depth[a+l],ne=depth[a+r],sw=depth[b+l],se=depth[b+r];
        const wet=(nw>0)+(ne>0)+(sw>0)+(se>0);
        if (!wet) continue;
        const i=y*(cols+1)+x;
        corners[i]=(nw+ne+sw+se)/wet;
        // Opposite edges of a one-tile spit both have wet corners.
        // Filter and fit only across edges backed by a wet cell.
        cornerLinks[i]=(y && (nw || ne) ? 1 : 0) | (x<cols && (ne || se) ? 2 : 0) |
          (y<rows && (sw || se) ? 4 : 0) | (x && (nw || sw) ? 8 : 0);
      }
    }
    trimDepthSlivers(corners,cols+1,pitch,cornerLinks);
    fitDepthContours(corners,cols+1,pitch,cornerLinks);
    return corners;
  }

  // Natural geography and the world builder use one set of executable
  // passes. Keys describe only direct settings. The scheduler propagates
  // changes through dependencies and skips disabled planning branches.
  // Drawing projection shared by published terrain and intermediate cuts.
  // Empty fields represent operations which have not run at this point.
  function terrainResult({grid,shapes}) {
    const {pitch,cols,rows,surface,temperature,dampness}=grid;
    const {material,lakeBits,riverTiles,channelShade,faces,crossings,rivers}=shapes;
    return {pitch,cols,rows,surface,temperature,dampness,
      shapes:{material,lakeBits,riverTiles,channelShade,faces,crossings:crossings || [],rivers:{mouths:rivers?.mouths || []}}};
  }
  function atlasStages() {
    const regional=c=>[c.regionGrammar,c.regionSize,c.regionSizeVariability];
    const local=c=>[c.subregionSize,c.subregionSizeVariability,c.types];
    const influenced=c=>c.regionInfluence>0;
    const terrainSteps=[
      {id:'base',key:c=>[c.seed,c.width,c.height,c.straightness,c.islandiness],run:buildLand,
        preview:{title:'Rough terrain',renderer:'height',parent:'terrain'},
        project:({cols,rows,pitch,coast,altitude})=>({cols,rows,pitch,coast,altitude})},
      {id:'climate',needs:['base'],preview:{title:'Climate',renderer:'climate',parent:'terrain'},
        run:atlasClimate,project:({baseClimate})=>({baseClimate})},
      {id:'draft',needs:['base','climate'],when:influenced,reason:'Region influence is zero',
        key:c=>[regional(c),c.world],
        run(ctx) {
          const terrain=cutTerrain(ctx,true);
          const plan=ctx.steps.run('regions',()=>territories(ctx,terrain,{draft:true}));
          ctx.steps.result('ownership',()=>({cols:ctx.config.cols,rows:ctx.config.rows,pitch:ctx.config.pitch,owners:plan.owner}));
          return ctx.steps.output('plan',plan);
        }},
      {id:'influence',needs:['base','draft'],when:influenced,reason:'Region influence is zero',
        key:c=>c.regionInfluence,run:applyInfluence},
      {id:'local-plan',needs:['base','climate','influence'],when:c=>c.needsPlan,reason:'No local overrides',
        key:c=>[regional(c),local(c),c.world],run:planLocalSettings},
      {id:'terrain',traceKey:'relief',reportChange:true,needs:['base','climate','influence','local-plan'],key:c=>c.world,
        preview:{title:'Terrain',detail:'Relief',renderer:'terrain',inputs:[]},
        run:ctx=>cutTerrain(ctx),
        project:terrainResult},
    ];
    return [
      ...terrainSteps.map(step=>({...step,group:'atlas/terrain'})),
      {id:'regions',group:'atlas/regions',traceKey:'territories',reportChange:true,needs:['base','terrain'],key:regional,
        preview:{title:'Regions',detail:'Region boundaries',renderer:'regions',inputs:['terrain']},
        run:ctx=>territories(ctx,ctx.inputs.terrain),
        project:({regions,owner,regionTriangles})=>({regions,owner,regionTriangles})},
      {id:'subregions',group:'atlas/regions',reportChange:true,needs:['base','terrain','regions'],key:local,
        preview:{title:'Subregions',renderer:'subregions',parent:'regions',inputs:['regions']},
        run:ctx=>territories(ctx,ctx.inputs.terrain,{parents:ctx.inputs.regions}),
        project:({subs,subTriangles})=>({subs,subTriangles})},
      {id:'depth',reportChange:true,needs:['terrain','regions','subregions'],key:c=>c.depths,
        preview:{title:'Water depth',renderer:'terrain',inputs:['subregions']},
        run({config:{seed,depths},inputs,steps}) {
          const {terrain,regions:{regions,regionTriangles},subregions:{subs,subTriangles}}=inputs;
          const {shapes,elevation,fill}=terrain;
          const grid={...terrain.grid,regionTriangles,subTriangles};
          const depthCorners=bathymetry(grid,shapes,regions,subs,depths,elevation,fill,seed);
          return {depthCorners:steps.output('depthCorners',depthCorners)};
        }},
      {id:'map',needs:['terrain','regions','subregions','depth'],run:finishAtlas}
    ].map(step=>({group:'atlas',...step}));
  }
  function createAtlasBuilder(steps=Steps.idle) {
    const program=Steps.program(atlasStages());
    return (seed,width,height,options)=>{
      program.configure(atlasOptions(seed,width,height,options));
      const {changed}=program.run(steps,program.defaults);
      return {map:program.read('map'),changed};
    };
  }
  function generateMap(seed,width,height,options) {
    const {map}=createAtlasBuilder()(seed,width,height,options);
    return {seed,W:width,H:height,plan:{n:map.regions.length,regions:map.regions},S:{subs:map.subs},map};
  }
  function atlasOptions(seed, width, height, {
    regionSize=1, subregionSize=1, straightness=0, regionInfluence=0, islandiness=0, regionGrammar=false,
    regionSizeVariability=1, subregionSizeVariability=1, hilliness=1, waterDepth=1, regionSettings={},
    waterBodies=1, waterBodySize=1, waterBodySizeVariability=1,
    rivers=1, riverSize=1, riverSizeVariability=1
  } = {}) {
    const world={waterBodies,waterBodySize,waterBodySizeVariability,rivers,riverSize,riverSizeVariability,hilliness};
    if (typeof regionGrammar!=='boolean') throw new TypeError('Expected boolean regionGrammar');
    for (const [key,value] of Object.entries({...world,regionSizeVariability,subregionSizeVariability})) {
      if (!Number.isFinite(value) || value<0 || value>3 || (key.endsWith('Size') && !value))
        throw new RangeError('Invalid '+key);
    }
    const {types,needsPlan,depths}=regionProfiles(regionSettings,waterDepth);
    if (!Number.isFinite(islandiness) || islandiness < 0 || islandiness > 100)
      throw new RangeError('Islandiness must be between 0 and 100');
    if (!Number.isFinite(regionInfluence) || regionInfluence < 0 || regionInfluence > 100)
      throw new RangeError('Region influence must be between 0 and 100');
    if (!Number.isFinite(straightness) || straightness < 0 || straightness > 100)
      throw new RangeError('Straightness must be between 0 and 100');
    if (![regionSize, subregionSize].every(n => Number.isFinite(n) && n > 0))
      throw new RangeError('Region size multipliers must be positive finite numbers');
    if (!Number.isInteger(width) || width < 1 || width > W * 50 || !Number.isInteger(height) || height < 1 || height > H * 50)
      throw new RangeError('Map dimensions must be whole tile counts within 8000 × 6000');
    // The survey covers the entire image. Cell coordinates are expressed in world tiles.
    const pitch = Math.max(1, Math.ceil(Math.max(width / 1400, height / 1050)));
    const cols = Math.ceil(width / pitch),
      rows = Math.ceil(height / pitch),
      count = cols * rows;
    return {seed,width,height,pitch,cols,rows,count,world,types,needsPlan,depths,straightness,islandiness,
      regionSize,subregionSize,regionSizeVariability,subregionSizeVariability,regionInfluence,regionGrammar};
  }
  function buildLand({config,steps}) {
    const {seed,width,height,pitch,cols,rows,count,straightness,islandiness}=config;
    const land = new Uint8Array(count), seaDistance = new Uint16Array(count);
    const features = [];
    const atX = (i) => Math.floor(((i % cols) * pitch + Math.min(width, ((i % cols) + 1) * pitch)) / 2);
    const atY = (i) => Math.floor((Math.floor(i / cols) * pitch + Math.min(height, (Math.floor(i / cols) + 1) * pitch)) / 2);
    const noiseSeed = hseed(seed, 382);
    const dx4 = [1, 0, -1, 0],
      dy4 = [0, 1, 0, -1];
    const seaQueue = new Int32Array(count);
    const outline = Rng(hseed(seed, 414)),
      phase = outline.f() * Math.PI * 2,
      bend = outline.f() * Math.PI * 2;
    const margin = Math.max(2 * pitch, Math.min(8, Math.min(width, height) * 0.07));
    const rx = Math.max(0.5, width / 2 - margin),
      ry = Math.max(0.5, height / 2 - margin);
    let altitude = new Float32Array(count);
    const coastline = coastField(seed, width, height);
    const span = Math.max(1, Math.min(width / W, height / H));
    const continental = 1 - 1 / span;
    // Keep an octave when its wavelength is large enough to resolve in tiles.
    const octaves = Math.max(1, Math.ceil(Math.log2(Math.min(width, height) / 18)));
    const coastNoise = hseed(seed, 421);
    const coastalWavelength = Math.sqrt(Math.min(width, height) * 11);
    const split = (islandiness / 100) ** 0.7;
    const shelfSeed = hseed(seed, 631);
    const shelfWidth = Math.min(115, coastalWavelength * 0.62);
    const bearing = 2*Math.PI*hash2(seed,0,shelfSeed);
    const east = Math.cos(bearing)/shelfWidth, north = Math.sin(bearing)/shelfWidth;
    const showHeight=(field=altitude)=>steps.result('height',()=>({cols,rows,pitch,land,altitude:field}));
    steps.run('land', () => {
      for (let i = 0; i < count; i++) {
        const x = atX(i) + 0.5,
          y = atY(i) + 0.5,
          ex = (x - width / 2) / rx,
          ey = (y - height / 2) / ry;
        const angle = Math.atan2(ey, ex);
        const envelope = 0.93 + 0.045 * Math.sin(3 * angle + phase) + 0.025 * Math.cos(5 * angle + bend);
        // A separate shoreline field carves bays and peninsulas inside the envelope.
        const radius = Math.hypot(ex, ey) / envelope;
        if (width<=2*margin || height<=2*margin || radius>=1) continue;
        const shoulder = Math.max(0, radius - 0.72);
        const stretch = shoulder ? 1 + shoulder*shoulder/(1-radius) : 1;
        const local = coastline(width / 2 + (x - width / 2) * stretch, height / 2 + (y - height / 2) * stretch);
        const rim=radius**4/(1-radius);
        let footprint=local;
        if (continental) {
          // Sample a folded two-dimensional land field. A coast can turn back
          // inside a gulf, or wrap around both sides of a long peninsula.
          const u = 1.6 * ex + 0.8 * ey, v = 1.6 * ey - 0.8 * ex;
          const wx = u + 1.6 * (fbm(u * 0.7, v * 0.7, coastNoise, 3) - 0.5);
          const wy = v + 1.6 * (fbm(u * 0.7, v * 0.7, coastNoise + 1, 3) - 0.5);
          const shelf = fbm(wx, wy, coastNoise + 2, octaves) - 0.5;
          // Regional channels keep their own wavelength as a continent grows.
          // Where one reaches the sea the coastline can fold deep into the land.
          const inletField = fbm(x / coastalWavelength + wx, y / coastalWavelength + wy, coastNoise + 3, 3);
          const inlet = Math.max(0, 1 - 4.5 * Math.abs(inletField - 0.49));
          const incised = inlet ** 2 * Math.min(1, radius * 1.5);
          const continent = 0.56 - 0.7 * radius * radius + 3.25 * shelf - 0.65 * incised;
          const uplift = 3.4 * Math.max(0, 0.34 - radius);
          const blend = 1 - 1 / (span * span);
          footprint = (1 - blend) * Math.max(-2, local) + blend * (continent - 0.035*rim + uplift);
        }
        if (split) {
          // A common drowned shelf makes neighbouring islands related.
          // Keep its valleys in place as the slider changes, so shallow
          // saddles become straits while broad ridges stay together.
          const u=x*east+y*north, v=y*east-x*north;
          const a=u+0.95*(fbm(u*0.8,v*0.8,shelfSeed,3)-0.5);
          const b=v+0.95*(fbm(u*0.8,v*0.8,shelfSeed+1,3)-0.5);
          const ridge=fbm(a,b*1.25,shelfSeed+2,4)-0.5;
          const bank=fbm(a*0.41,b*0.41,shelfSeed+3,3)-0.5;
          const shelf=2.6*ridge+1.25*bank-0.18;
          footprint=(1-0.72*split)*footprint/(0.6+Math.abs(footprint)) + split*(shelf-0.045*rim);
        }
        land[i] = +(footprint > 0);
      }
      steps.output('land',land);
      showHeight();
    });
    const islands = new Uint8Array(count);
    function measureMainland() {
      seaDistance.fill(0);
      // Keep every landmass. Track detached ground for assigning small
      // islands missed by the regular region and subregion draws.
      islands.set(land);
      const middle = Math.floor(rows / 2) * cols + Math.floor(cols / 2);
      let tail = 0;
      // With straits through the centre even the middle tile can be
      // an isolated islet. Include it in the unclaimed land search.
      if (!split && land[middle]) {
        islands[middle] = 0;
        seaQueue[tail++] = middle;
      }
      for (let head = 0; head < tail; head++) {
        const i = seaQueue[head],
          x = i % cols,
          y = Math.floor(i / cols);
        for (let d = 0; d < 4; d++) {
          const xx = x + dx4[d],
            yy = y + dy4[d],
            v = yy * cols + xx;
          if (xx < 0 || xx >= cols || yy < 0 || yy >= rows || !islands[v]) continue;
          islands[v] = 0;
          seaQueue[tail++] = v;
        }
      }
      tail = 0;
      for (let i = 0; i < count; i++) {
        if (!land[i]) seaQueue[tail++] = i;
        else if (i < cols || i >= count - cols || i % cols === 0 || i % cols === cols - 1) {
          seaDistance[i] = 1;
          seaQueue[tail++] = i;
        }
      }
      for (let head = 0; head < tail; head++) {
        const i = seaQueue[head],
          x = i % cols,
          y = Math.floor(i / cols);
        for (let d = 0; d < 4; d++) {
          const nx = x + dx4[d],
            ny = y + dy4[d],
            v = ny * cols + nx;
          if (nx < 0 || nx >= cols || ny < 0 || ny >= rows || !land[v] || seaDistance[v]) continue;
          seaDistance[v] = seaDistance[i] + 1;
          seaQueue[tail++] = v;
        }
      }

    }
    steps.run('coast-distance',()=>{ measureMainland(); steps.output('distance',seaDistance); showHeight(seaDistance); });
    // Draw relief candidates from the original island. Moving the coast must
    // not reshuffle the placement of hills and depressions across the map.
    const interior = [];
    for (let i = 0; i < count; i++)
      if ((seaDistance[i] - 1) * pitch >= 3) interior.push(i);
    const tolerance = (straightness / 100) ** 1.4 * Math.min(9, Math.sqrt(Math.min(cols, rows)) * 0.6);
    if (tolerance) steps.run('straighten-coast',()=>{
      const shoreline = {a:land,w:cols-1,h:rows-1,cw:cols,ch:rows};
      straightenContours(shoreline, tolerance);
      if (tolerance >= 1) {
        repair(shoreline, null);
        softenTurns(shoreline, tolerance, null);
      }
      measureMainland();
      steps.output('land',land);
      showHeight();
    });
    else steps.skip('straighten-coast','Straightness is zero');
    // A homogeneous Poisson process over tile area. Each event chooses a
    // suitable location. Independent streams keep the different rates separate.
    function scatter(tag, meanArea, cells, place) {
      if (!cells.length) return;
      const rng = Rng(hseed(seed, tag)),
        area = width * height;
      const available = cells.slice();
      let arrival = 0;
      while (available.length && (arrival += -Math.log(1 - rng.f()) * meanArea) < area) {
        const slot = rng.int(0, available.length - 1),
          site = available[slot];
        available[slot] = available[available.length - 1];
        available.pop();
        place(site, rng);
      }
    }
    // A warped belt of upland has a crest, branching spurs and a low side.
    // Sample it in tile coordinates before any region or subregion exists.
    let moisture = new Float32Array(count);
    const geology = Rng(hseed(seed, 404)),
      direction = geology.f() * Math.PI;
    const co = Math.cos(direction),
      si = Math.sin(direction);
    const wavelength = Math.max(45, Math.min(190, Math.min(width, height) * 0.55));
    function geologicalHeight(x,y,inland,i) {
      const along = (x * co + y * si) / wavelength,
        cross = (y * co - x * si) / wavelength;
      const bend = fbm(along * 0.68, cross * 0.43, noiseSeed + 2, 3) - 0.5;
      const belt = cross * 0.73 + bend * 1.6 + 0.16;
      const folds = continental ? fbm(along * 0.45, cross * 0.45, noiseSeed + 23, 3) - 0.5 : 0;
      const ridge = Math.abs(Math.sin(Math.PI * (belt + 4.5 * continental * folds)));
      const mass = fbm(along * 0.88, cross * 0.91, noiseSeed + 3, 3);
      const spur = fbm(along * 2.7 + bend, cross * 2.1, noiseSeed + 4, 3);
      const crest = Math.max(0, 1 - ridge);
      // Vary the uplift over whole stretches of the belt. The broadest,
      // strongest sections can carry several nested terraces above a spur.
      const uplift = fbm(along * 0.7, cross * 0.7, noiseSeed + 29, 3);
      moisture[i] = fbm(x / 54 + bend, y / 54, noiseSeed + 5, 3);
      return 1.01 + 0.16 * spur + inland * (0.25 + 2.3 * mass * mass + crest ** 1.25 * (1.3 + 2.7 * spur)
          + 0.6 * (spur - 0.5) + 11 * uplift ** 2.5 * crest ** 1.6);
    }
    steps.run('geology', () => {
      for (let i=0;i<count;i++) if (land[i]) {
        const x = atX(i) - width / 2, y = atY(i) - height / 2;
        // Neighbouring headlands share the same draw. In rocky stretches
        // let the existing geology continue to the water instead of always
        // tapering to a low beach. High ridges then make likelier cliffs.
        const distance=(seaDistance[i]-1)*pitch;
        const taper=Math.min(1,distance/Math.min(32,wavelength*0.32));
        const rock=taper<1 ? fbm(x/49,y/49,noiseSeed+667,3) : 0;
        const exposure=Math.min(1,Math.max(0,(rock-0.545)*5));
        const inland=taper+(1-taper)*exposure*exposure;
        altitude[i]=geologicalHeight(x,y,inland,i);
      }
      steps.output('altitude',altitude); steps.output('moisture',moisture);
      showHeight();
    });

    // Local relief deforms the same height field. An elongated spur can merge
    // with an existing ridge, and a depression can intercept its drainage.
    const dryHollow = new Uint8Array(count);
    steps.run('relief', () => {
      scatter(393, 1550, interior, (site, rng) => {
        const roll = rng.f();
        const hollow = roll < 0.14,
          pool = !hollow && roll < 0.26;
        const low = hollow || pool;
        const score = (i) => !land[i] ? -Infinity : (low ? -1 : 1) * altitude[i] + (pool ? moisture[i] : 0);
        for (let k = 0; k < 4; k++) {
          const candidate = rng.pick(interior);
          if (score(candidate) > score(site)) site = candidate;
        }
        const x0 = atX(site),
          y0 = atY(site);
        const length = rng.int(9, 25),
          breadth = rng.int(4, 10);
        const turn = direction + (rng.f() - 0.5) * 1.8,
          cos = Math.cos(turn),
          sin = Math.sin(turn);
        const amplitude = (low ? -1 : 1 + 1.5 * hash2(site,seed,487)**2) * (0.5 + rng.f() * 0.95);
        const flank = low ? straightness/100 * (hash2(site,seed,467) - 0.5) : 0;
        if (!land[site]) return;
        const cx = site % cols,
          cy = Math.floor(site / cols),
          extent = Math.ceil((1.3 * length) / pitch);
        for (let y = Math.max(0, cy - extent); y <= Math.min(rows - 1, cy + extent); y++)
          for (let x = Math.max(0, cx - extent); x <= Math.min(cols - 1, cx + extent); x++) {
            const i = y * cols + x;
            if (!land[i] || seaDistance[i] === 1) continue;
            const dx = atX(i) - x0,
              dy = atY(i) - y0;
            const u = (dx * cos + dy * sin) / length,
              v = (dy * cos - dx * sin) / breadth + 0.4 * Math.sin(3 * u);
            const falloff = Math.max(0, 1 - u * u - v * v / (1 + flank * Math.sin(5*u)) ** 2);
            altitude[i] += amplitude * falloff * falloff;
            if (hollow && falloff > 0.25) dryHollow[i] = 1;
          }
        features.push({ kind: hollow ? 'basin' : pool ? 'pool' : length > 2 * breadth ? 'ridge' : 'knoll', site, x: x0, y: y0 });
      });
      steps.output('altitude',altitude);
      steps.output('features',features);
      showHeight();
      if (steps.selected) for (const f of features) steps.mark('point',{x:f.x,y:f.y,type:f.kind});
    });

    steps.run('fit-height-map', () => {
      fitHeightMap(cols,rows,width,height,pitch,land,altitude,moisture,dryHollow,features);
      measureMainland();
      steps.output('altitude',altitude); steps.output('land',land);
      showHeight();
    });
    const travelCost = new Uint8Array(count);
    for (let i = 0; i < count; i++)
      if (land[i]) {
        const x = atX(i),
          y = atY(i);
        travelCost[i] = 2 + Math.floor(8 * fbm(x / 18, y / 18, noiseSeed, 2));
      }
    const landCells = [],
      coastCells = [];
    for (let i = 0; i < count; i++)
      if (land[i]) {
        landCells.push(i);
        if (seaDistance[i] === 1) coastCells.push(i);
      }

    steps.output('land',land);
    steps.output('altitude',altitude);
    steps.output('moisture',moisture);
    const coast=steps.value('coast',()=>{
      const coast=atlasCoast(cols,rows,land);
      steps.result('height',()=>({cols,rows,pitch,altitude,coast}));
      return coast;
    });
    return {cols,rows,pitch,coast,land,seaDistance,features,atX,atY,noiseSeed,dx4,dy4,
      altitude,islands,tolerance,scatter,moisture,direction,dryHollow,travelCost,landCells,coastCells};
  }
  function applyInfluence({config,inputs,steps}) {
    const {regionInfluence,seed,cols,rows,pitch,count}=config;
    const {base,draft:plan}=inputs;
    const {landCells,direction,atX,atY,land,seaDistance,travelCost,noiseSeed}=base;
    const altitude=base.altitude.slice(),moisture=base.moisture.slice();
    const heat = new Float32Array(count);
    const slopes = new Float32Array(count);
    const inside = new Uint8Array(count);
    for (const i of landCells) {
      const id = plan.owner[i];
      inside[i] = id >= 0 && plan.owner[i-1] === id && plan.owner[i+1] === id &&
        plan.owner[i-cols] === id && plan.owner[i+cols] === id;
    }
    const depth = distT(inside,cols,rows);
    // Give narrow territories a core too. A fixed seven-tile fade left
    // some ridges at a fraction of the requested influence throughout.
    const radius = new Float32Array(plan.regions.length);
    for (const i of landCells) {
      const id = plan.owner[i];
      if (id >= 0) radius[id] = Math.max(radius[id],depth[i]+0.5);
    }
    const t = regionInfluence/100;
    // The blend approaches full coverage early. The upper half of the
    // slider continues to increase relief and climate contrast without
    // overshooting the target heights of plains and marshes.
    const strength = 1 - (1-t)**3;
    const contrast = 1 + 1.6*t*t;
    const profiles = plan.regions.map(r => {
      const roll = hash2(r.site, seed, 477);
      const angle = direction + (roll - 0.5) * 1.8;
      return {kind:r.kind, amount:strength * (0.9 + 0.1*hash2(r.site,seed,479)),
        fade:Math.min((5-1.5*t)/pitch,Math.max(1.5,radius[r.id])),
        cos:Math.cos(angle), sin:Math.sin(angle), noise:hseed(seed,r.site,481)};
    });
    for (const i of landCells) {
      const profile = profiles[plan.owner[i]];
      if (!profile) continue;
      const {kind,amount,cos,sin,noise} = profile;
      // Fade the bias near a boundary so the outline of a territory
      // does not become a cliff. Reach full strength towards the core.
      const blend = Math.min(1, (depth[i]+0.5)/profile.fade);
      const weight = amount * (kind==='meadow' ? Math.sqrt(blend) : blend * (1.5 - 0.5*blend));
      const x = atX(i), y = atY(i), z = altitude[i];
      const u = x*cos + y*sin, v = y*cos - x*sin;
      const roll = fbm(u/14,v/12,noise,3) - 0.5;
      let dz = 0, rain = 0, warmth = 0;
      switch (kind) {
        case 'peak': {
          const ridge = 1 - Math.abs(2*fbm(u/46,v/22+roll*0.5,noise+7,3)-1);
          const lift = 7.5*ridge**2 - 0.9 + 2.2*roll;
          dz = 0.5 * lift * (lift > 0 ? contrast : 1 + 0.4*t);
          break;
        }
        // Uplift tapers on already high plateaus, keeping the strongest
        // contrast between the highlands and their neighbouring peaks.
        case 'highland': dz = 1.05 + t + (2.2+0.8*t)*roll - 0.65*Math.max(0,z-4); break;
        case 'hills': {
          const rise = fbm(u/24,v/20,noise+11,3) - 0.5;
          dz = (2.1+0.9*t*t)*Math.tanh((2.5 + 3*t)*roll) + (4+10*t)*Math.max(0,rise) + 0.55*(3.25-z);
          break;
        }
        case 'meadow': dz = 1.06-z + 0.42*roll; break;
        case 'marsh': dz = 1.04-z + 1.1*roll; rain = 0.58; break;
        case 'lake': dz = (-0.7 + 0.4*roll)*contrast; rain = 0.42; break;
        case 'coast': dz = 1.23-z + 0.38*roll; rain = 0.2; break;
        case 'forest': dz = (1.1+t)*roll; rain = 0.38; break;
        case 'taiga': dz = (1.1+t)*roll; rain = 0.32; warmth = -0.26; break;
        case 'tundra': dz = (0.7+0.6*t)*roll; rain = -0.2; warmth = -0.34; break;
        case 'desert': dz = (1.75+1.6*t)*roll; rain = -0.52; warmth = 0.33; break;
      }
      const inland = Math.min(1,(seaDistance[i]-1)*pitch/(6-2*t));
      const change = weight*inland*dz;
      altitude[i] += change;
      if (change > 0 && (kind === 'peak' || kind === 'hills'))
        slopes[i] = altitude[i] - 0.45;
      const climateWeight = weight * (1 + 0.75*t);
      moisture[i] = Math.min(1,Math.max(0,moisture[i] + climateWeight*rain));
      heat[i] = climateWeight*warmth;
    }
    // Narrow ridges lose their upper tiers when the walls are fitted.
    // Spread their flanks across nearby ground, with less reach across
    // rough terrain. Work in tile distances so coarse surveys don't grow
    // mountain ranges across entire neighbouring regions.
    for (const step of [1,-1]) {
      for (let k=0; k<landCells.length; k++) {
        const i = landCells[step === 1 ? k : landCells.length-1-k];
        const prev = i-step*cols;
        const grade = pitch * (0.18 + 0.032*travelCost[i]);
        slopes[i] = Math.max(slopes[i],
          Math.max(slopes[i-step],slopes[prev]) - grade,
          Math.max(slopes[prev-step],slopes[prev+step]) - Math.SQRT2*grade);
      }
    }
    for (const i of landCells) {
      if (!slopes[i]) continue;
      const support = Math.min(slopes[i], 1 + (seaDistance[i]-1)*pitch*0.4);
      const kind = profiles[plan.owner[i]]?.kind;
      const lowland = kind === 'meadow' || kind === 'coast' || kind === 'marsh' || kind === 'lake';
      // Keep foothills from lifting an entire neighbouring plain when
      // the summit is very high. Only the local part of the slope crosses.
      const flank = lowland ? 0.18 / (1 + depth[i]*pitch) : 0.9;
      altitude[i] += flank*strength*Math.max(0,support-altitude[i]);
    }
    // Blend across land borders before fitting tiers and routing water.
    // Nearby stretches share a draw, from an abrupt escarpment to broad
    // foothills. The coast alone should never trigger a transition.
    inside.fill(1);
    for (const i of landCells) {
      const id = plan.owner[i];
      if (id < 0) continue;
      for (const j of [i+1,i+cols])
        if (plan.owner[j] >= 0 && plan.owner[j] !== id) inside[i] = inside[j] = 0;
    }
    const transition = distT(inside,cols,rows,false);
    const scale = Math.sqrt(pitch);
    for (const i of landCells) {
      const d = transition[i]*scale;
      const roll = fbm(atX(i)/36,atY(i)/36,noiseSeed+37,2);
      const soft = 1 / (1 + Math.exp(16*(0.26-roll)));
      const a = Math.max(0,1-d/(6+11*roll));
      transition[i] = strength*soft*a*a*(3-2*a);
    }
    // A series of weighted averages gives the nearest ground the most
    // influence. Never count ocean as low, dry or cold land.
    const scratch = slopes, work = new Float32Array(count);
    function blendEdges(field, elevation) {
      // Bias the mean toward the valley floor so the climb spreads
      // into the hills without raising a meadow into a plateau.
      const bias = 0.42;
      for (const i of landCells) work[i] = elevation ? Math.exp(-bias*field[i]) : field[i];
      for (let step=1;step<=Math.round(5/scale);step++) {
        for (const i of landCells) {
          const x = i%cols, a = i-step, b = i+step;
          scratch[i] = (2*work[i] + (x>=step && land[a]?work[a]:work[i]) +
            (x+step<cols && land[b]?work[b]:work[i]))/4;
        }
        const dy = step*cols;
        for (const i of landCells) {
          const a = i-dy, b = i+dy;
          work[i] = (2*scratch[i] + (land[a]?scratch[a]:scratch[i]) + (land[b]?scratch[b]:scratch[i]))/4;
        }
      }
      for (const i of landCells) {
        const z = field[i];
        const delta = (elevation ? -Math.log(work[i])/bias : work[i])-z;
        let amount = transition[i];
        if (elevation) {
          amount *= Math.min(1,(seaDistance[i]-1)*pitch/5);
          if (delta > 0) amount *= Math.min(1,Math.max(0.17,(z-1.5)/3));
          else amount *= 1 - 0.4*Math.max(0,Math.min(1,(z-6)/4));
        }
        field[i] += amount*delta;
      }
    }
    blendEdges(altitude,true);
    blendEdges(moisture,false);
    blendEdges(heat,false);
    steps.indicator('strength',regionInfluence);
    steps.output('altitude',altitude); steps.output('moisture',moisture);
    steps.output('heat',heat);
    steps.result('height',()=>({cols,rows,pitch,coast:base.coast,altitude}));
    return {altitude,moisture,heat,plan};
  }

  // Local multipliers depend on provisional ownership. These private
  // passes use the same operations without publishing speculative layers.
  function planLocalSettings(ctx) {
    const {steps,config:{types}}=ctx, sites={};
    const terrain=steps.run('terrain',()=>cutTerrain(ctx));
    const parents=steps.run('regions',()=>territories(ctx,terrain,{sites}));
    const {subs,sub}=steps.run('subregions',()=>territories(ctx,terrain,{parents}));
    steps.result('ownership',()=>({cols:ctx.config.cols,rows:ctx.config.rows,pitch:ctx.config.pitch,owners:sub}));
    const {regions,owner}=parents;
    const hosts=regions.map(r=>types[r.kind].region);
    const children=subs.map(s=>types[regions[s.region].kind].children[s.kind]);
    const changed=p=>Object.keys(p).some(key=>!key.startsWith('subregion') && p[key]!==1);
    if (!hosts.some(changed) && !children.some(changed)) return;
    steps.output('sites',sites);
    return {plan:sites,localAt:i=>children[sub[i]] || hosts[owner[i]]};
  }

  function cutTerrain({config,steps,inputs},draft=false) {
    const {world,types,seed,count,pitch,cols,rows,straightness}=config;
    const {hilliness}=world;
    const {base,influence}=inputs, local=inputs['local-plan'];
    const {altitude,moisture,heat}=influence || base;
    const {baseClimate}=inputs.climate;
    const {landCells,coastCells,land,dx4,dy4,dryHollow,tolerance}=base;
    const localAt=local?.localAt,plan=local?.plan || influence?.plan;
    const features=base.features.map(f=>({...f}));
    const seaQueue=new Int32Array(count);
    const setting=(key,i)=>world[key]*(localAt?.(i)?.[key] ?? 1);
    // Scale only relief above the coastal plain. Keep natural hollows
    // and the land mask independent of the hilliness control.
    const elevation = steps.run('hilliness', () => {
      const elevation = hilliness===1 && !localAt ? altitude : altitude.slice();
      if (elevation!==altitude) {
        // Blend the multiplier across borders before terraces are cut.
        // Leave the original height field and tile geometry intact.
        let relief;
        if (localAt && hilliness && Object.values(types).some(t=>t.region.hilliness!==1 ||
            Object.values(t.children).some(c=>c.hilliness!==1))) {
          relief=new Float32Array(count);
          for (const i of landCells) relief[i]=setting('hilliness',i);
          const temp=new Float32Array(count);
          for (let pass=0; pass<3; pass++) {
            for (const i of landCells) temp[i]=((land[i-1]?relief[i-1]:relief[i])+2*relief[i]+(land[i+1]?relief[i+1]:relief[i]))/4;
            for (const i of landCells) relief[i]=((land[i-cols]?temp[i-cols]:temp[i])+2*temp[i]+(land[i+cols]?temp[i+cols]:temp[i]))/4;
          }
        }
        for (const i of landCells) if (elevation[i]>1)
          elevation[i]=Math.min(MAXT,1+(elevation[i]-1)*(relief ? relief[i] : hilliness));
      }
      steps.result('height',()=>({cols,rows,pitch,coast:base.coast,altitude:elevation}));
      return steps.output('elevation',elevation);
    });
    const levels = new Uint8Array(count), water = new Uint8Array(count);
    steps.run('tiers', () => {
      for (const i of landCells) levels[i] = Math.max(0, Math.floor(elevation[i]));

      // At coarse spacing, marginal dips all collapse to the same minimum
      // bevelled pit. Shallow, compact hollows are more likely to stay as
      // relief within one tier. Deep or expansive basins usually keep a wall.
      if (tolerance) {
        const seen = new Uint8Array(count);
        for (const start of landCells) if (!levels[start] && !seen[start]) {
          let n = 1, volume = 0;
          seaQueue[0] = start;
          seen[start] = 1;
          for (let h=0; h<n; h++) {
            const i = seaQueue[h];
            volume += 1-elevation[i];
            for (const v of [i-1,i+1,i-cols,i+cols]) if (land[v] && !levels[v] && !seen[v]) {
              seaQueue[n++] = v;
              seen[v] = 1;
            }
          }
          const chance = (straightness/100) ** 0.5 * Math.exp(-volume/6);
          if (hash2(start,seed,469) < chance)
            for (let h=0; h<n; h++) levels[seaQueue[h]] = 1;
        }
      }
      steps.result('height',()=>({cols,rows,pitch,coast:base.coast,altitude:levels}));
      steps.output('levels',levels);
    });

    // Fill depressions from the coast to locate actual standing water.
    const fill = steps.run('basins', () => {
      const visited = new Uint8Array(count), fill = new Float32Array(count), buckets = [[]];
      for (const i of coastCells) { visited[i] = 1; buckets[0].push(i); }
      for (let z=0; z<buckets.length; z++) {
        const bucket=buckets[z];
        if (!bucket) continue;
        for (const i of bucket) {
          const x=i%cols, y=Math.floor(i/cols);
          for (const [dx,dy] of DIRS) {
            const xx=x+dx, yy=y+dy, v=yy*cols+xx;
            if (xx<0 || xx>=cols || yy<0 || yy>=rows || !land[v] || visited[v]) continue;
            const next=Math.max(z,Math.round(256*elevation[v]));
            visited[v]=1; fill[v]=next/256;
            (buckets[next] ||= []).push(v);
          }
        }
      }
      const ponded = Uint8Array.from(fill, (z, i) => +(land[i] && z - elevation[i] > 0.035));
      for (const start of landCells)
        if (ponded[start]) {
          let n = 1,
            deepest = start;
          seaQueue[0] = start;
          ponded[start] = 0;
          for (let j = 0; j < n; j++) {
            const i = seaQueue[j],
              x = i % cols,
              y = Math.floor(i / cols);
            if (elevation[i] < elevation[deepest]) deepest = i;
            for (let d = 0; d < 4; d++) {
              const xx = x + dx4[d],
                yy = y + dy4[d],
                v = yy * cols + xx;
              if (xx < 0 || xx >= cols || yy < 0 || yy >= rows || !ponded[v] || fill[v] !== fill[start]) continue;
              ponded[v] = 0;
              seaQueue[n++] = v;
            }
          }
          const frequency=setting('waterBodies',deepest);
          const suitability=Math.max(1,Math.sqrt(frequency));
          if (dryHollow[deepest] || hash2(deepest,seed,641)>=frequency ||
              fill[start]-elevation[deepest]<0.16/suitability || moisture[deepest]<0.43/suitability) continue;
          for (let j = 0; j < n; j++) {
            const i = seaQueue[j];
            levels[i] = Math.max(0, Math.floor(fill[start]));
            water[i] = 1;
          }
        }
      steps.result('height',()=>({cols,rows,pitch,coast:base.coast,altitude:levels,water}));
      steps.output('water',water); return steps.output('fill',fill);
    });
    const lakes = water.slice(), band = MAXT + 1;
    const temperature = new Uint8Array(count), dampness = new Uint8Array(count);
    const surface = Uint8Array.from(levels, (t,i) => land[i] ? 1+t+(lakes[i]?band:0) : 0);
    const grid = {pitch,cols,rows,surface,baseClimate,temperature,dampness};
    const shapes = steps.run('walls',()=>{
      const result=atlasShelves(grid,tolerance,seed,base.coast);
      steps.output('faces',result.faces);
      steps.output('material',result.material);
      steps.result('terrain',()=>terrainResult({grid,shapes:result}));
      return result;
    });
    // Site tiers and the survey should follow a shifted ledge too. Sample
    // the same south triangle as the centre tie rule used for region sites.
    for (const i of landCells) {
      const centre = shapes.material[4*i+2];
      if (centre) levels[i] = (centre-1) % band;
    }
    const walls = steps.run('index-walls',()=>{
      const index=indexAtlasPolygons(shapes.faces,grid);
      steps.output('faces',shapes.faces);
      return index;
    });
    steps.run('rivers', () => {
      Object.assign(shapes, routeAtlasRivers(seed,grid,shapes,lakes,elevation,moisture,walls,setting,fill,steps));
      for (const [key,data] of Object.entries(shapes.rivers)) steps.output(key,data);
      steps.output('crossings',shapes.crossings);
      steps.result('terrain',()=>terrainResult({grid,shapes}));
    });
    const shelves = steps.run('index-shelves',()=>{
      const index=indexAtlasShelves(shapes,grid,walls);
      steps.output('crossings',shapes.crossings);
      return index;
    });
    const {material,lakeBits} = shapes;
    const sampleX = [0.5,5/6,0.5,1/6], sampleY = [1/6,0.5,5/6,0.5];
    // Region growth samples the same water geometry used by survey and PNG.
    steps.run('surface', () => {
      water.fill(0);
      for (let i=0; i<count; i++) {
        if (!land[i]) continue;
        for (let k=0; k<4; k++) {
          const j=4*i+k;
          if (!material[j]) continue;
          const x=((i%cols)+sampleX[k])*pitch, y=(Math.floor(i/cols)+sampleY[k])*pitch;
          if ((lakeBits[i] & (1<<k)) || shelves.spillAt(x,y)) {
            material[j]+=band;
            water[i]=1;
          }
        }

      }
      for (const edge of shapes.rivers.edges) water[edge.from]=water[edge.to]=1;
      for (let i=0; i<count; i++) if (land[i]) surface[i]=1+levels[i]+(water[i]?band:0);
      if (!draft) {
        // River colour follows the directed flow graph, independent of banks.
        const channelShade=shelves.channelShade=shapes.channelShade=new Float32Array(count);
        for (const edge of shapes.rivers.edges) if (!edge.reservoir) {
          const shade=Math.sqrt(edge.strength);
          channelShade[edge.from]=Math.max(channelShade[edge.from],shade);
          channelShade[edge.to]=Math.max(channelShade[edge.to],shade);
        }
      }
      // A pool event may drain instead of making standing water.
      if (!draft) for (const f of features) {
        f.tier = levels[f.site];
        if (f.kind === 'pool' && !water[f.site]) f.kind = 'basin';
      }
      steps.output('surface',surface); steps.output('water',water);
      steps.result('terrain',()=>terrainResult({grid,shapes}));
    });
    // Rainfall drives drainage above. Once lakes and rivers have outlets,
    // their banks and the seacoast contribute to local ground dampness.
    steps.run('local-climate', () => {
      const distanceToWater = distT(Uint8Array.from(land, (onLand, i) => onLand && !water[i]), cols, rows);
      const fraction = (v) => Math.max(0, Math.min(1, v));
      for (const i of landCells) {
        const rain = moisture[i];
        const warmth = baseClimate[i] / 255 - 0.048 * (elevation[i] - 1) + 0.15 * (rain - 0.5) + (heat ? heat[i] : 0);
        const wet = 0.66 * rain + 0.43 * Math.exp(-Math.max(0, distanceToWater[i] - 0.5) * pitch / 13);
        temperature[i] = Math.round(255 * fraction(warmth));
        dampness[i] = Math.round(255 * fraction(wet));
      }
      steps.output('temperature',temperature); steps.output('dampness',dampness);
      steps.result('terrain',()=>terrainResult({grid,shapes}));
    });
    steps.result('terrain',()=>terrainResult({grid,shapes}));
    steps.output('grid',grid);
    return {grid,shapes,shelves,features,water,levels,elevation,fill,plan,localAt};
  }

  // Each ownership pass allocates its own output. Region triangles and
  // lake claims are read-only inputs when partitioning localities.
  function territories({config,inputs,steps},terrain,{draft=false,parents,sites}={}) {
    const {seed,count,pitch,cols,rows,types,regionGrammar,regionInfluence,
      regionSize,regionSizeVariability,subregionSize,subregionSizeVariability}=config;
    const regionRules=typeof module!=='undefined' ? require('./region-grammar.js') : RegionGrammar;
    const {noiseSeed,atX,atY,land,landCells,coastCells,seaDistance,travelCost,islands,scatter,dx4,dy4}=inputs.base;
    const {levels,water,elevation,shapes,localAt,plan}=terrain;
    const {temperature,dampness}=terrain.grid;
    const {material,lakeBits}=shapes,band=MAXT+1;
    const regions=parents?.regions || [],owner=parents?.owner || new Int32Array(count).fill(-1);
    const subs=[],sub=parents && new Int32Array(count).fill(-1);
    const grid={regionTriangles:parents?.regionTriangles};
    const seaQueue=new Int32Array(count);
    const showOwners=triangles=>steps.result('ownership',()=>({cols,rows,pitch,triangles}));
    function biomeWeights(i, terrain) {
      const z = elevation[i], wet = dampness[i] / 255, warm = temperature[i] / 255;
      const cold = 1 - warm, dry = 1 - wet, low = 1 / (1 + (z - 1) ** 2);
      const weights = [
        ['tundra', 11 * cold ** 5 * dry], ['taiga', 10 * cold ** 4 * wet],
        ['forest', 2.8 * wet ** 2], ['meadow', terrain.meadow],
        ['desert', 30 * warm ** 3 * dry ** 5], ['marsh', 6 * wet ** 4 * low],
        ['highland', 0.55 * Math.max(0, z - 1) ** 2], ['hills', terrain.hills]
      ];
      return weights;
    }
    function biome(i, draw, neighbours, terrain) {
      const weights=biomeWeights(i,terrain);
      // A boundary is more likely to separate unlike terrain. Equal neighbours
      // still have a chance to coalesce into one biome.
      for (const item of weights) if (neighbours.has(item[0])) item[1] *= 0.18;
      draw *= weights.reduce((sum, item) => sum + item[1], 0);
      for (const [kind, weight] of weights) {
        draw -= weight;
        if (draw < 0) return kind;
      }
      return 'meadow';
    }
    const anchor = new Int32Array(count).fill(-1);
    for (let i = 0; i < count; i++) {
      const first = 4 * i;
      // The centre belongs to the south triangle under the sampling tie rule.
      for (let k = 0; k < 4; k++) {
        const j = first + ((k + 2) & 3);
        if (material[j]) {
          anchor[i] = j;
          break;
        }
      }
    }

    function lakeTriangle(j) {
      return !!(lakeBits[j >> 2] & (1 << (j & 3)));
    }
    const claimedLake = parents?.claimedLake || new Int32Array(material.length).fill(-1);
    const acrossTriangle = [2-4*cols, 6, 4*cols-2, -6];
    function claimLake(start, id) {
      const queue = [start];
      claimedLake[start] = id;
      for (let head = 0; head < queue.length; head++) {
        const j = queue[head], k = j & 3, cell = j - k;
        for (const v of [cell + ((k+1)&3), cell + ((k+3)&3), j + acrossTriangle[k]]) {
          if (claimedLake[v] !== -1 || !lakeTriangle(v)) continue;
          claimedLake[v] = id;
          queue.push(v);
        }
      }
    }

    // A shared river or lake usually offers little resistance to
    // the boundary. Give stretches of bank a common, seeded draw,
    // so some still make good natural dividing lines.
    // Leave the initial terrain plan alone. This is a final border
    // preference, shared by regions and their localities.
    const resistance = draft ? null : new Uint8Array(count);
    if (!draft) for (let i=0; i<count; i++) {
      const j=4*i;
      if (material[j]<=band && material[j+1]<=band && material[j+2]<=band && material[j+3]<=band) continue;
      const roll = fbm(atX(i)/38,atY(i)/38,noiseSeed+541,2);
      resistance[i] = Math.round(200 / (1 + Math.exp(16*(0.72-roll))));
    }

    // Grow on the three edges of each terrain triangle. Crossing
    // ledges and waterlines has a finite cost in native tiles.
    function partition(sites,cellIds,parents,measured) {
      return steps.run('partition',()=>{
        steps.indicator('sites',sites.length);
        steps.indicator('remeasured',!!measured);
        const ids=grow(sites,cellIds,parents,measured);
        showOwners(ids);
        return steps.output('triangles',ids);
      });
    }
    function grow(sites, cellIds, parents, measured) {
      // With less variation, let small territories catch up based on
      // their first pass area. With more, vary the growth cost per site.
      const areaKey=parents ? 'subregionSize' : 'regionSize';
      const spread=parents ? subregionSizeVariability : regionSizeVariability;
      const profiles=sites.map(site=>parents ? types[regions[site.region].kind].children[site.kind] :
        localAt ? types[site.kind].region : null);
      const variability=profiles.map(p=>spread*(p?.[areaKey+'Variability'] ?? 1));
      const remeasure=!measured && variability.some(v=>v<1);
      const mean=measured && measured.reduce((a,b)=>a+b,0)/measured.length;
      const costs=sites.map((site,id)=>{
        const size=profiles[id]?.[areaKey] ?? 1;
        const v=variability[id];
        const bias=v>1 ? Math.exp((hash2(site.site,seed,parents?653:651)-0.5)*Math.min(2,v-1)*2.4) :
          measured && mean ? (Math.max(0.1,measured[id]/mean))**(0.24*(1-v)) : 1;
        return bias/Math.sqrt(size);
      });
      const ids = new Int32Array(material.length).fill(-1);
      const dist = new Int32Array(material.length).fill(2147483647);
      // Unseen, surveyed, or reserved for the first arrival.
      const shelfState = new Uint8Array(material.length);
      // With region influence, lowland sites have less pull across
      // an uphill ledge. An uncontested hill is still reachable.
      const climb = sites.map(site => {
        const low = ['meadow','marsh','coast'].includes(site.kind);
        return low && plan && !parents ? Math.round(220 * regionInfluence/(100*pitch)) : 0;
      });
      const buckets = [[]],
        neighbourCell = [-cols, 1, cols, -1];
      const band = MAXT + 1;
      const cliffCost = Math.round(510 / pitch),
        bankCost = Math.round(200 / pitch);
      const shoreAllowed = j => (seaDistance[j>>2]-1)*pitch <= 5 && material[j] === 2;

      // The first arrival on a shelf can claim the whole continuous
      // floor. Work on triangles so a diagonal ledge closes a basin too.
      // An existing site, dedicated lake or parent border must survive.
      function claimTerrace(start) {
        const id = ids[start], tier = (material[start]-1)%band;
        const shore = sites[id].kind==='shore';
        const cells = [start];
        shelfState[start] = 1;
        let walls=0, rim=0, dry=0, eligible=true;
        for (let h=0; h<cells.length; h++) {
          const j=cells[h], k=j&3, base=j-k;
          if (dist[j]===0 && ids[j]!==id) eligible=false;
          if (shore && !shoreAllowed(j)) eligible=false;
          if (material[j]<=band) dry++;
          for (let e=0; e<3; e++) {
            const v=e===0 ? j+acrossTriangle[k] : base+((k+(e===1?1:3))&3);
            const cliff=material[v] && (material[v]-1)%band!==tier;
            if (cliff || !material[v] || (parents ? parents[v]!==parents[j] : claimedLake[v]!==claimedLake[j])) {
              const length=e===0 ? 1 : Math.SQRT1_2;
              rim+=length;
              if (cliff) walls+=length;
            } else if (!shelfState[v]) {
              shelfState[v]=1;
              cells.push(v);
            }
          }
        }
        if (!eligible || !walls || !dry) return;
        // The odds fall with area and perimeter. A long, open strip
        // is much easier to split than a small, round hilltop.
        const area=cells.length*pitch*pitch/4;
        const compactness=Math.min(1,Math.PI*cells.length/(rim*rim));
        const scale=parents ? 120*subregionSize : 375*regionSize;
        const chance=0.98 * (walls/rim) * (0.8+0.2*compactness) /
          (1+(area/(scale*(0.5+compactness)))**1.6);
        if (hash2(start,seed,parents ? 523 : 521)>=chance) return;
        for (const j of cells) {
          shelfState[j]=2;
          // Reserve the floor, then let its owner travel across it at
          // ordinary cost. A long plateau cannot serve as a shortcut.
          if (ids[j]!==id) dist[j]=2147483647;
          ids[j]=id;
        }
      }

      if (kernels?.active) kernels.grow({
        cols,pitch,band,seed,draft,parents,claimedLake,scale:parents ? 120*subregionSize : 375*regionSize,
        material,lakeBits,travelCost,resistance,seaDistance,
        sites,anchor,costs,climb,ids,dist,shelfState
      });
      else {
        for (const site of sites) {
          const j = anchor[site.site];
          ids[j] = site.id;
          dist[j] = 0;
          buckets[0].push(j);
        }
        for (let cost = 0; cost < buckets.length; cost++) {
          const bucket = buckets[cost];
          if (!bucket) continue;
          for (const j of bucket) {
            if (dist[j] !== cost) continue;
            if (!draft && !shelfState[j]) claimTerrace(j);
            const i = j >> 2,
              k = j & 3,
              m = material[j];
            const shore = parents && sites[ids[j]].kind === 'shore';
            for (let edge = 0; edge < 3; edge++) {
              // The coast has a sea margin, including on narrow grids.
              const v = edge === 0 ? 4 * (i + neighbourCell[k]) + ((k + 2) & 3) : 4 * i + ((k + (edge === 1 ? 1 : 3)) & 3);
              const n = material[v];
              if ((shelfState[v]===2 && ids[v]!==ids[j]) || !n || (parents ? parents[j] !== parents[v] : claimedLake[j] !== claimedLake[v])) continue;
              const cell = v >> 2,
                tier = (n - 1) % band;
              if (shore && !shoreAllowed(v)) continue;
              const reach = m > band && n > band && !lakeBits[i] && !lakeBits[cell];
              const bank = draft ? bankCost : Math.round(resistance[m>band ? i : cell]/pitch);
              const channel = reach ? 1-0.52*bank/bankCost : 1;
              const travel = Math.round((travelCost[i] + travelCost[cell]) * (edge === 0 ? 0.7 : 0.5) * channel);
              const rise = tier - (m-1)%band;
              const crossing = cliffCost * Math.abs(rise) + climb[ids[j]]*Math.max(0,rise) +
                bank * Number(m > band !== n > band);
              const costFactor=costs[ids[j]];
              const next = cost + (costFactor===1 ? travel+crossing : Math.max(1,Math.round((travel+crossing)*costFactor)));
              if (next >= dist[v]) continue;
              ids[v] = ids[j];
              dist[v] = next;
              (buckets[next] ||= []).push(v);
            }
          }
          buckets[cost] = null;
        }
      }
      if (remeasure) {
        const area=new Uint32Array(sites.length);
        for (const id of ids) if (id>=0) area[id]++;
        return partition(sites,cellIds,parents,area);
      }
      function adjust(key,work) {
        steps.run(key,()=>{ work(); steps.output('triangles',ids); showOwners(ids); });
      }
      if (!draft) adjust('ledges',()=>fitLedgeBorders(ids,sites,material,dist,cols,pitch,shoreAllowed,seed));
      // Reuse the survey flags as a mask for the border fitter.
      const locked = shelfState;
      for (let j = 0; j < ids.length; j++) {
        const i = j >> 2, k = j & 3;
        const across = 4 * (i + neighbourCell[k]) + ((k + 2) & 3);
        // The channel is sampled more finely than these cells. Treating
        // every wet/dry sample as a fixed vertex locks in a staircase.
        // Allow a shortcut through shared water and the indent on
        // either bank. Preserve dedicated lake regions and ledges.
        const tier = (material[j] - 1) % band;
        const divides = v => tier !== (material[v] - 1) % band ||
          (!lakeTriangle(j) && lakeTriangle(v) && (draft || claimedLake[v]>=0 || resistance[v>>2]>100));
        locked[j] = locked[j]===2 || dist[j] === 0 || (!parents && claimedLake[j] >= 0) || divides(across) ||
          divides(4 * i + ((k + 1) & 3)) || divides(4 * i + ((k + 3) & 3));
      }
      adjust('diagonals',()=>removeBorderTeeth(ids, sites, material, lakeBits, dist));
      adjust('territories',()=>settleTerritories(ids, cols, rows, locked, sites, shoreAllowed, draft ? null : material));
      if (!draft) {
        adjust('pockets',()=>settleLedgePockets(ids,sites,material,dist,cols,pitch,shoreAllowed,seed));
        adjust('outcrops',()=>fitOutcrops(ids,sites,material,dist,cols,pitch,shoreAllowed,seed));
        if (parents) adjust('water-corners',()=>trimWaterCorners(ids,sites,material,cols,j=>dist[j]===0,shoreAllowed));
      }
      for (let i = 0; i < count; i++) cellIds[i] = anchor[i] < 0 ? -1 : ids[anchor[i]];
      return ids;
    }
    function region(i, kind) {
      if (owner[i] >= 0 || anchor[i] < 0) return;
      const id = regions.length;
      owner[i] = id;
      regions.push({ id, site: i, kind, tier: levels[i], x: atX(i), y: atY(i) });
    }
    const biomeDraws=new Map();
    return parents ? growSubregions() : growRegions();

    function growRegions() {
      if (plan) {
        // Retain the sampled sites and kinds. When a bank moves over a site,
        // use the nearest suitable ground in that same provisional territory.
        const nearest = new Int32Array(plan.regions.length).fill(-1);
        const distance = new Float64Array(nearest.length).fill(Infinity);
        for (const i of landCells) {
          const id = plan.owner[i], j = anchor[i];
          if (id < 0 || j < 0) continue;
          const r = plan.regions[id];
          if (r.kind === 'lake' ? !lakeTriangle(j) : material[j] > band) continue;
          const d = (atX(i)-r.x)**2 + (atY(i)-r.y)**2;
          if (d < distance[id]) {
            nearest[id] = i;
            distance[id] = d;
          }
        }
        for (const r of plan.regions) {
          const i = nearest[r.id];
          if (i < 0) continue;
          if (r.kind === 'lake') {
            if (claimedLake[anchor[i]] >= 0) continue;
            region(i,'lake');
            claimLake(anchor[i],owner[i]);
          } else region(i,r.kind);
        }
      } else {
        const drySites = landCells.filter(i => anchor[i] >= 0 && material[anchor[i]] <= band);
        scatter(389, (regionGrammar ? 1510 : 2350) * regionSize, landCells, (i, rng) => {
          const draw = rng.f(), j = anchor[i];
          if (j < 0 || owner[i] >= 0) return;
          if (lakeTriangle(j)) {
            // A region event in this lake claims the whole body. Without an
            // event, the existing finite bank cost lets shore regions share it.
            if (claimedLake[j] < 0) {
              region(i, 'lake');
              claimLake(j, owner[i]);
            }
            return;
          }
          if (material[j] > band) {
            if (!drySites.length) return;
            i = drySites[Math.floor(hash2(i, seed, 431) * drySites.length)];
            if (owner[i] >= 0) return;
          }
          biomeDraws.set(i, draw);
          region(i, 'meadow');
        });
        const uplands = drySites.filter(i => owner[i] < 0 &&
          hash2(i,seed,491) < 1 / (1 + Math.exp(1.7 * (5 - levels[i]))));
        scatter(405, 38000 * regionSize, uplands, (i) => region(i, 'peak'));
        scatter(
          388,
          62000 * regionSize,
          coastCells.filter(i => owner[i] < 0 && anchor[i] >= 0 && material[anchor[i]] <= band),
          i => region(i, 'coast')
        );
      }
      // Even a very small map can miss every mainland draw. Give its
      // first patch the same biome choices as other graph anchors.
      if (regionGrammar && !regions.length && landCells.length) {
        const valid=landCells.filter(i=>anchor[i]>=0 && material[anchor[i]]<=band);
        if (valid.length) {
          const i=valid[Math.floor(hash2(seed,0,699)*valid.length)];
          biomeDraws.set(i,hash2(i,seed,701));
          region(i,'meadow');
        }
      }
      // A lake may surround an island. Grow from the ordinary sites first so
      // a region seeded on the island keeps its territory.
      // Remaining enclosed islands belong to their lake. If a lake blocks off
      // mainland instead, move its region event ashore and share that water.
      function partitionRegions() {
        if (!regions.some(r => r.kind === 'lake')) return partition(regions, owner, null);
        const occupied = new Set(regions.map(r => r.site));
        while (true) {
          const ids = partition(regions, owner, null);
          const opened = new Set();
          for (let j = 0; j < ids.length; j++) {
            if (!material[j] || ids[j] !== -1) continue;
            const pocket = [j];
            let coast = false, bank = -1, drySite = -1;
            ids[j] = -2;
            for (let h = 0; h < pocket.length; h++) {
              const v = pocket[h], k = v & 3, cell = v >> 2;
              if (anchor[cell] === v && material[v] <= band && !occupied.has(cell)) drySite = cell;
              for (const n of [4*cell + ((k+1)&3), 4*cell + ((k+3)&3), v + acrossTriangle[k]]) {
                if (!material[n]) coast = true;
                else if (claimedLake[n] >= 0) bank = claimedLake[n];
                else if (ids[n] === -1) { ids[n] = -2; pocket.push(n); }
              }
            }
            if (bank < 0) continue;
            if (coast && drySite >= 0 && !opened.has(bank)) {
              const r = regions[bank];
              occupied.delete(r.site);
              occupied.add(drySite);
              biomeDraws.set(drySite, hash2(r.site, seed, 437));
              Object.assign(r, {kind:'meadow', site:drySite, tier:levels[drySite], x:atX(drySite), y:atY(drySite)});
              opened.add(bank);
            } else {
              for (const v of pocket) ids[v] = bank;
            }
          }
          if (!opened.size) {
            for (let j = 0; j < ids.length; j++) if (ids[j] === -2) ids[j] = -1;
            for (let i = 0; i < count; i++) owner[i] = anchor[i] >= 0 ? ids[anchor[i]] : -1;
            return ids;
          }
          for (let j = 0; j < claimedLake.length; j++) if (opened.has(claimedLake[j])) claimedLake[j] = -1;
        }
      }
      grid.regionTriangles = steps.value('growth',()=>{
        const ids=partitionRegions();
        showOwners(ids);
        return ids;
      });
      if (islands.includes(1)) coverIslands(grid.regionTriangles,false);
      // Two samples of the same biome describe one region when their territories
      // share an edge. A point contact at a tile corner has no shared edge.
      const territories = grid.regionTriangles;
      const roots = Int32Array.from(regions, r => r.id);
      function root(id) {
        while (roots[id] !== id) {
          roots[id] = roots[roots[id]];
          id = roots[id];
        }
        return id;
      }
      const showBiomes=()=>steps.result('regions',()=>({
        ...terrainResult(terrain),regions,owner,regionTriangles:territories
      }));
      const neighbours = steps.run('biomes', () => {
        showBiomes();
        const terrainWeights = biomeDraws.size && reliefBiomeWeights(territories, material, regions.length, cols, pitch);
        if (regionGrammar) return steps.run('region-grammar',()=>{
          showBiomes();
          return regionRules.partition({
            sites:regions,ids:territories,material,band,cols,pitch,steps,size:2350*regionSize,
            random:n=>biomeDraws.get(n.site) ?? hash2(n.site,seed,701),
            weights:r=>biomeDraws.has(r.site) ? new Map(biomeWeights(r.site,terrainWeights[r.id])) : null
          });
        });
        const neighbours = regions.map(() => new Set());
        function touch(a, b) {
          if (a === b || a < 0 || b < 0) return;
          neighbours[a].add(b);
          neighbours[b].add(a);
        }
        for (let i = 0; i < count; i++) {
          const first = 4 * i;
          for (let k = 0; k < 4; k++) touch(territories[first + k], territories[first + ((k + 1) & 3)]);
          if (i % cols + 1 < cols) touch(territories[first + 1], territories[first + 7]);
          if (i + cols < count) touch(territories[first + 2], territories[first + 4 * cols]);
        }
        for (const r of regions) {
          if (!biomeDraws.has(r.site)) continue;
          const adjacent = new Set();
          for (const j of neighbours[r.id]) {
            if (j < r.id || !biomeDraws.has(regions[j].site)) adjacent.add(regions[j].kind);
          }
          r.kind = biome(r.site, biomeDraws.get(r.site), adjacent, terrainWeights[r.id]);
        }
        steps.output('regions',regions); return neighbours;
      });
      showBiomes();
      if (draft) return steps.output('draft',{regions,owner});
      // Preserve the sites before adjacent regions of one kind merge.
      // Otherwise editing one biome can erase unrelated localities.
      if (sites) {
        sites.regions=regions.map(r=>({...r}));
        sites.owner=owner.slice();
      }
      const mergedSites = steps.run('merge', () => {
        for (const r of regions) for (const j of neighbours[r.id]) {
          if (j > r.id || r.kind !== regions[j].kind) continue;
          const a = root(r.id), b = root(j);
          roots[Math.max(a, b)] = Math.min(a, b);
        }
        const original = regions.slice(), mergedSites = [], merged = new Set();
        const regionId = new Int32Array(roots.length);
        regions.length = 0;
        for (let i = 0; i < original.length; i++) {
          const group = root(i);
          if (group === i) {
            regionId[i] = regions.length;
            original[i].id = regions.length;
            regions.push(original[i]);
          } else {
            regionId[i] = regionId[group];
            merged.add(group);
          }
        }
        for (let i = 0; i < original.length; i++) if (merged.has(root(i))) mergedSites.push(original[i].site);
        for (let j = 0; j < territories.length; j++) if (territories[j] >= 0) territories[j] = regionId[territories[j]];
        // A three-way meeting can become a spike when two neighbours
        // merge. Keep every original site, including future localities.
        const fixedSites = new Set(original.map(r => anchor[r.site]));
        trimWaterCorners(territories,regions,material,cols,j=>fixedSites.has(j));
        for (let i = 0; i < count; i++) if (anchor[i]>=0) owner[i] = territories[anchor[i]];
        showBiomes();
        steps.indicator('merged',original.length-regions.length); steps.output('triangles',territories);
        return mergedSites;
      });
      steps.output('regions',regions);
      steps.output('triangles',territories);
      return {regions,owner,regionTriangles:territories,mergedSites,claimedLake};
    }
    // Keep ordinary sites on large islands. Islands missed by the regular
    // area draws can form a region together or join a nearby shore.
    // Carry their decisions into the relief pass without a second draw.
    function coverIslands(ids,local) {
      steps.run('islands',()=>{
        const sites=local ? subs : regions;
        const before=sites.length;
        assignIslands(ids,local);
        steps.indicator('added',sites.length-before);
        showOwners(ids);
        steps.output('triangles',ids);
      });
    }
    function assignIslands(ids, local) {
      const parts=[];
      const planned=new Map();
      if (plan && !local) for (const r of regions) planned.set(plan.owner[r.site],r.id);
      function assign(part,target) {
        for (const j of part) {
          ids[j]=target;
          if (anchor[j>>2]===j) (local ? sub : owner)[j>>2]=target;
        }
      }
      let nearest, distance;
      function measureShores() {
        nearest = new Int32Array(count).fill(-1);
        distance = new Int32Array(count);
        let tail=0;
        for (const i of landCells) {
          const r=owner[i];
          if (r<0 || regions[r].kind==='lake') continue;
          nearest[i]=r;
          seaQueue[tail++]=i;
        }
        for (let h=0; h<tail; h++) {
          const i=seaQueue[h], x=i%cols;
          for (let d=0; d<4; d++) {
            const v=i+dx4[d]+dy4[d]*cols;
            if (x+dx4[d]<0 || x+dx4[d]>=cols || v<0 || v>=count || nearest[v]>=0) continue;
            nearest[v]=nearest[i];
            distance[v]=distance[i]+1;
            seaQueue[tail++]=v;
          }
        }
      }
      // A grammar patch can be split by a diagonal border even on
      // the mainland. Resolve its isolated pieces within their host.
      const includeMainland=local && regionGrammar;
      for (let start=0; start<ids.length; start++) {
        if ((!includeMainland && !islands[start>>2]) || !material[start] || ids[start]!==-1) continue;
        if (!local && !nearest) measureShores();
        const part=[start], parent=local ? grid.regionTriangles[start] : -1;
        ids[start]=-2;
        let site=-1, target=-1, best=Infinity;
        for (const j of part) {
          const i=j>>2, k=j&3, b=j-k;
          if ((includeMainland || islands[i]) && anchor[i]===j && (local || material[j]<=band) &&
              (site<0 || seaDistance[i]>seaDistance[site])) site=i;
          if (!local && nearest[i]>=0 && distance[i]<best) {
            best=distance[i];
            target=nearest[i];
          }
          for (const n of [j+acrossTriangle[k],b+((k+1)&3),b+((k+3)&3)]) {
            if (!material[n] || ids[n]!==-1 || (local && grid.regionTriangles[n]!==parent)) continue;
            ids[n]=-2;
            part.push(n);
          }
        }
        if (local) {
          if (site>=0 && parent>=0) locality(site,false);
          // A diagonal sliver can have no centre sample at all.
          // Use the nearest locality on its own side of the border.
          if (site<0 && parent>=0) {
            for (const candidate of subs) if (candidate.region===parent) {
              const d=(candidate.x-atX(start>>2))**2+(candidate.y-atY(start>>2))**2;
              if (d<best) { target=candidate.id; best=d; }
            }
          }
          assign(part,site>=0 ? sub[site] : target);
        } else if (plan && site>=0 && planned.has(plan.owner[site])) {
          assign(part,planned.get(plan.owner[site]));
        } else parts.push({part,site,target,best});
      }
      if (!parts.length) return;
      // Let nearby islands meet across short straits. Search from the
      // entire shore, so elongated islands can group at either end.
      const roots=parts.map((_,i)=>i);
      function group(i) {
        while (roots[i]!==i) i=roots[i]=roots[roots[i]];
        return i;
      }
      let tail=0;
      nearest.fill(-1);
      for (const [id,p] of parts.entries()) for (const j of p.part) {
        const i=j>>2;
        if (nearest[i]>=0) continue;
        nearest[i]=id;
        distance[i]=0;
        seaQueue[tail++]=i;
      }
      for (let h=0;h<tail;h++) {
        const i=seaQueue[h], x=i%cols;
        for (let d=0;d<4;d++) {
          const v=i+dx4[d]+dy4[d]*cols;
          if (x+dx4[d]<0 || x+dx4[d]>=cols || v<0 || v>=count) continue;
          if (nearest[v]<0) {
            if (land[v] || distance[i]*pitch>=12) continue;
            nearest[v]=nearest[i];
            distance[v]=distance[i]+1;
            seaQueue[tail++]=v;
            continue;
          }
          const a=Math.min(nearest[i],nearest[v]), b=Math.max(nearest[i],nearest[v]);
          if (a===b || group(a)===group(b)) continue;
          const gap=(distance[i]+distance[v])*pitch;
          if (hash2(parts[a].site,parts[b].site,seed+599)<Math.exp(-(gap*gap)/144))
            roots[group(b)]=group(a);
        }
      }
      const groups=new Map();
      for (const [id,p] of parts.entries()) {
        const key=group(id);
        if (!groups.has(key)) groups.set(key,[]);
        groups.get(key).push(p);
      }
      for (const pieces of groups.values()) {
        const shore=pieces.reduce((a,b)=>a.best<=b.best?a:b);
        const largest=pieces.reduce((a,b)=>b.site>=0 && (a.site<0 || b.part.length>a.part.length)?b:a);
        const site=largest.site;
        const area=pieces.reduce((sum,p)=>sum+p.part.length,0)*pitch*pitch/4;
        const gap=Math.max(0,shore.best-1)*pitch;
        let target=shore.target;
        if (site>=0 && (target<0 || hash2(site,seed,601)<islandRegionChance(area,gap,pieces.length,regionSize))) {
          biomeDraws.set(site,hash2(site,seed,607));
          region(site,'meadow');
          target=owner[site];
        }
        for (const p of pieces) assign(p.part,target);
      }
    }
    function localityKind(site,shore) {
      const r=regions[owner[site]];
      if (lakeTriangle(anchor[site])) return 'lake water';
      if (material[anchor[site]] > band) return 'waterway';
      if (shore) return 'shore';
      if (levels[site] > r.tier) return 'upland';
      if (levels[site] < r.tier) return 'valley';
      return regionTypes[r.kind].defaultSubregion;
    }
    // Keep the special shoreline growth limits and the actual channel
    // anchors. Dry localities compete on the measured surroundings of
    // their seed, including both sides of a pass or spur.
    function localityChoices(site,kind) {
      const host=regionTypes[regions[owner[site]].kind];
      if (kind==='shore' || kind==='waterway' || kind==='lake water') return new Map([[kind,1]]);
      const radius=Math.max(1,Math.round(6/pitch));
      let above=0,below=0,samples=0;
      const x=site%cols,y=Math.floor(site/cols);
      for(const dx of [-radius,0,radius]) for(const dy of [-radius,0,radius]) {
        if(!(dx||dy) || x+dx<0 || x+dx>=cols || y+dy<0 || y+dy>=rows) continue;
        const j=site+dx+cols*dy;
        if(!land[j]) continue;
        samples++;
        above+=Number(levels[j]>levels[site]);
        below+=Number(levels[j]<levels[site]);
      }
      const relief=(above+below)/(samples||1);
      const delta=(below-above)/(samples||1);
      const damp=dampness[site]/255,warm=temperature[site]/255;
      const features={rough:relief,flat:1-relief,high:.5+.5*delta,low:.5-.5*delta,
        wet:damp,damp,dry:1-damp,warm,cold:1-warm,sea:Math.exp(-seaDistance[site]*pitch/12)};
      const weights=new Map([[kind,1]]);
      if(kind!==host.defaultSubregion) weights.set(host.defaultSubregion,.32);
      for(const [name,local] of Object.entries(host.subregions)) if(local.habitat) {
        let fit=1;
        for(const [key,power] of Object.entries(local.habitat)) fit*=features[key]**power;
        if(fit) weights.set(name,fit*1.35);
      }
      return weights;
    }
    function chooseLocality(site,shore) {
      const kind=localityKind(site,shore);
      if(regionGrammar) return kind;
      const choices=localityChoices(site,kind);
      let draw=hash2(site,seed,709)*Array.from(choices.values()).reduce((a,b)=>a+b,0);
      for(const [name,weight] of choices) if((draw-=weight)<0) return name;
      return kind;
    }
    function locality(site, shore) {
      const r = regions[owner[site]];
      if (!r || sub[site] >= 0) return;
      const id = subs.length, kind=chooseLocality(site,shore);
      sub[site] = id;
      subs.push({ id, region: r.id, site, x: atX(site), y: atY(site), kind });
    }
    function growSubregions() {
      const {mergedSites}=parents;
      // A common growth cost cancels inside a parent. Also vary the
      // intensity of site arrivals so a whole biome can have finer
      // or coarser subdivisions, even with no competing types.
      let minimum=1;
      for (const kind of new Set(regions.map(r=>r.kind))) {
        for (const p of Object.values(types[kind].children)) minimum=Math.min(minimum,p.subregionSize);
      }
      function relativeSize(i,shore) {
        const r=regions[owner[i]];
        return r ? types[r.kind].children[chooseLocality(i,shore)].subregionSize : 1;
      }
      function sample(i,shore) {
        if (hash2(i,seed,shore?661:659)<minimum/relativeSize(i,shore)) locality(i,shore);
      }
      scatter(397,(regionGrammar ? 480 : 730)*subregionSize*minimum,landCells,i=>sample(i,false));
      scatter(398,29000*subregionSize*minimum,
        coastCells.filter(i=>!water[i] && sub[i]<0 && owner[i]>=0),i=>sample(i,true));
      for (const site of mergedSites)
        if (hash2(site,seed,447)<1/(subregionSize*relativeSize(site,false))) locality(site,false);
      if (regionGrammar) {
        // Each host needs a growth source, including small territories
        // missed by the area draw and coasts with only a shore seed.
        const seeded=new Set(subs.filter(s=>s.kind!=='shore').map(s=>s.region));
        for (const r of regions) if (!seeded.has(r.id) && owner[r.site]===r.id) locality(r.site,false);
      }
      grid.subTriangles = steps.value('growth',()=>{
        const ids=partition(subs,sub,grid.regionTriangles);
        showOwners(ids);
        return ids;
      });
      if (regionGrammar || islands.includes(1)) {
        const firstNew=subs.length;
        coverIslands(grid.subTriangles,true);
        // A shore site may have reached its inland limit before the
        // island interior got a locality. Fit that new boundary too.
        if (subs.length>firstNew) {
          const ids=grid.subTriangles;
          cutTerritorySteps(ids,cols,subs,()=>false,j=>{
            const id=ids[j], i=j>>2;
            if (subs[id].kind!=='shore' || subs[id].site===i) return true;
            const next=ids[j+acrossTriangle[j&3]];
            return next<firstNew || material[j]!==material[j+acrossTriangle[j&3]];
          });
          for (let i=0;i<count;i++) if (anchor[i]>=0) sub[i]=ids[anchor[i]];
        }
      }
      if (regionGrammar) steps.run('subregion-grammar',()=>{
        regionRules.partition({sites:subs,ids:grid.subTriangles,material,band,cols,pitch,steps,regions,
          size:730*subregionSize,random:n=>hash2(n.site,seed,709),
          weights:s=>localityChoices(s.site,s.kind)
        });
        for (let i=0;i<count;i++) sub[i]=anchor[i]>=0 ? grid.subTriangles[anchor[i]] : -1;
        showOwners(grid.subTriangles);
        steps.output('triangles',grid.subTriangles);
      });
      const showNames=()=>steps.result('subregions',()=>({
        ...terrainResult(terrain),regions,owner,subs,regionTriangles:parents.regionTriangles,subTriangles:grid.subTriangles
      }));
      steps.run('names',()=>{
        nameLocalities(subs,regions,seed);
        steps.output('subs',subs);
        showNames();
      });
      showNames();
      steps.output('subs',subs); steps.output('triangles',grid.subTriangles);
      return {subs,sub,subTriangles:grid.subTriangles};
    }
  }

  function finishAtlas({config,inputs,steps}) {
    const {seed,width,height,cols,pitch}=config;
    const {terrain,regions:{regions,owner,regionTriangles},subregions:{subs,sub,subTriangles}}=inputs;
    const {shapes,shelves}=terrain;
    const {lakeBits}=shapes;
    const grid={...terrain.grid,owner,sub,regionTriangles,subTriangles};
    const {temperature,dampness}=grid;
    const features=terrain.features.map(f=>({...f,region:owner[f.site]}));
    grid.depthCorners=inputs.depth.depthCorners;
    steps.result('terrain',()=>({}),'depth');
    steps.output('grid',grid);
    function survey(x, y) {
      const gx = x / pitch,
        gy = y / pitch,
        col = Math.floor(gx),
        row = Math.floor(gy);
      const i = row * cols + col,
        dx = gx - col - 0.5,
        dy = gy - row - 0.5;
      const ax = Math.abs(dx), ay = Math.abs(dy);
      const built = map.shelves();
      const triangle = ay >= ax ? (dy < 0 ? 0 : 2) : dx < 0 ? 3 : 1;
      const m = built.material[4 * i + triangle],
        wall = built.wallAt(x, y),
        spill = built.spillAt(x, y),
        wet = !!spill || !!(lakeBits[i] & (1 << triangle));
      const tx=Math.floor(x), ty=Math.floor(y);
      const u=x-tx-0.5, v=y-ty-0.5;
      const side=u>=Math.abs(v) ? 1 : -u>Math.abs(v) ? 3 : v<0 ? 0 : 2;
      return {
        tier: wall?.tier ?? (m ? (m - 1) % (MAXT + 1) : 0),
        facing: wall?.f ?? -1,
        kind: wall ? (spill && built.fallAt(x,y)?.f === wall.f ? TK.FALL : TK.WALL) : !m ? TK.SEA : wet ? TK.WATER : TK.GROUND,
        depth: wall ? 0 : !m || (lakeBits[i] & (1<<triangle))
          ? waterBlocks(grid.depthCorners,cols+1,pitch,tx,ty,side)
          : spill ? 1 : 0,
        temperature: temperature[i] / 255, dampness: dampness[i] / 255,
        region: grid.regionTriangles[4 * i + triangle],
        sub: grid.subTriangles[4 * i + triangle]
      };
    }
    const map = { seed, width, height, regions, subs, features, grid, shapes, rivers:shapes.rivers, survey, shelves: () => shelves };
    return map;
  }
  function generateGeography(seed, scale = 1, options) {
    if (!Number.isInteger(scale) || scale < 1 || scale > 50) throw new RangeError('Scale must be an integer from 1 to 50');
    const world = generateMap(seed, W * scale, H * scale, options);
    world.map.scale = scale;
    return world;
  }
  function generate(seed) {
    const t0 = Date.now(), world = generateIsland(seed);
    world.C = buildContents(world.plan, world.T, world.owner, world.L, world.S);
    world.checks = runChecks(world);
    world.ms = Date.now() - t0;
    return world;
  }
  function interiorFor(world, obj) {
    if (obj.kind === 'house') return houseInterior(world, world.C.houses[obj.house]);
    if (obj.kind === 'dungeon') return dungeonInterior(world, world.plan.dungeons[obj.dungeon]);
    if (obj.kind === 'cave' && obj.mouth) return caveInterior(world, obj.mouth);
    return null;
  }

  return { Steps, _dbg: { bathymetry, trimDepthSlivers, fitOutcrops, fitHeightMap, islandRegionChance, fitLedgeBorders, atlasRiverTiles, removeBorderTeeth, trimWaterCorners, settleLedgePockets, settleTerritories, reliefBiomeWeights, layerReach: (...a) => layerReach(...a), octCover: (...a) => octCover(...a), Rng: (...a) => Rng(...a), ptIn: (...a) => ptIn(...a), route: (...a) => route(...a), walkable: (...a) => walkable(...a), reachFrom: (...a) => reachFrom(...a), canStep: (...a) => canStep(...a), progression: (...a) => progression(...a) }, waterBlocks, W, H, MAXT, TK, TL, DIRS, STAGES, KINDS, regionTypes, makePlan, cornerCell, atlasShelves, indexAtlasShelves, atlasStages, atlasOptions, createAtlasBuilder, generateMap, generateGeography, generate, interiorFor, underworld, skyLayer, LAYER_KINDS, deepChecks, triIn, tileN, cg, Rng, hash2, vnoise, fbm };
})();
if (typeof module !== 'undefined') module.exports = TD;
