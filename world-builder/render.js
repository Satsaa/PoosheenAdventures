'use strict';
// Canvas drawing for the generator: tiles as four triangles, diagonal halves as cut shapes.
const DRAW = (function () {
  const { W, H, TK, DIRS } = TD;
  const BIOME = {
    coast: [211, 195, 141], meadow: [140, 192, 99], forest: [104, 160, 76], lake: [128, 186, 104], marsh: [122, 152, 88],
    hills: [158, 180, 98], desert: [222, 200, 138], highland: [164, 164, 118], peak: [182, 178, 164],
  };
  const PLAIN = [128, 178, 96];
  const WALLC = { S: '#a17a51', SE: '#93704a', SW: '#93704a', E: '#7c5c3d', W: '#7c5c3d', N: '#5a4330', NE: '#5a4330', NW: '#5a4330' };
  const FN = ['E', 'SE', 'S', 'SW', 'W', 'NW', 'N', 'NE'];
  const rgb = (c, f) => `rgb(${Math.min(255, Math.round(c[0] * f))},${Math.min(255, Math.round(c[1] * f))},${Math.min(255, Math.round(c[2] * f))})`;
  function regionColor(id) { const h = (id * 137.5) % 360; return `hsl(${h} 70% 55%)`; }

  function triPath(p, x, y, k, s) {
    const x0 = x * s, y0 = y * s, x1 = x0 + s, y1 = y0 + s, cx = x0 + s / 2, cy = y0 + s / 2;
    if (k === 0) { p.moveTo(x0, y0); p.lineTo(x1, y0); }
    else if (k === 1) { p.moveTo(x1, y0); p.lineTo(x1, y1); }
    else if (k === 2) { p.moveTo(x1, y1); p.lineTo(x0, y1); }
    else { p.moveTo(x0, y1); p.lineTo(x0, y0); }
    p.lineTo(cx, cy); p.closePath();
  }

  const TILE_COLORS = { [TK.SEA]: '#3a74b0', [TK.WATER]: '#4b92cc', [TK.FALL]: '#cfeaf8',
    [TK.STAIR]: '#cdb58c', [TK.BRIDGE]: '#a8743f', [TK.DOOR]: '#1b120c' };
  function wallStrata(ctx, x, y, s) {
    ctx.fillStyle = 'rgba(40,25,10,0.22)';
    ctx.fillRect(x*s, y*s+Math.round(s*0.55), s, 1);
  }
  // Draws terrain triangles. kinds: triangle kind array to use (stage snapshot).
  function terrain(ctx, world, s, kinds, colorBy, relief) {
    const W = world.w ?? world.W ?? TD.W, H = world.h ?? world.H ?? TD.H;
    const T = world.T, plan = world.plan, groups = new Map();
    function pathFor(style) {
      if (!groups.has(style)) groups.set(style, new Path2D());
      return groups.get(style);
    }
    const palette = new Map();
    function color(j) {
      const kind = kinds[j], tier = T.triT[j];
      if (relief && kind === TK.GROUND) return relief.ground(tier, j >> 2);
      if (relief && kind === TK.SEA) return relief.sea[j >> 2];
      if (relief && kind === TK.WALL) return relief.walls[T.triF[j]] || '#776647';
      if (relief && kind === TK.WATER) return relief.water[j >> 2];
      if (kind === TK.GROUND) {
        const owner = colorBy === 'biome' ? world.owner[j >> 2] : -1;
        const key = owner + ',' + tier;
        if (!palette.has(key)) {
          const base = owner >= 0 ? BIOME[plan.regions[owner].kind] : PLAIN;
          palette.set(key, rgb(base, 0.67 + tier * 0.095));
        }
        return palette.get(key);
      }
      if (kind === TK.WALL) return WALLC[FN[T.triF[j]]] || '#6b5037';
      return TILE_COLORS[kind];
    }
    // Long horizontal runs cover the flat part of the map with one rectangle.
    // Only tiles cut by a bank or a cliff need four separate triangle paths.
    for (let y = 0; y < H; y++) {
      let run = null, start = 0;
      for (let x = 0; x <= W; x++) {
        const j = (y * W + x) * 4;
        const first = x < W ? color(j) : null;
        const solid = first && color(j + 1) === first && color(j + 2) === first && color(j + 3) === first ? first : null;
        if (solid !== run) {
          if (run) pathFor(run).rect(start * s, y * s, (x - start) * s, s);
          start = x; run = solid;
        }
        if (x < W && !solid) for (let k = 0; k < 4; k++) triPath(pathFor(color(j + k)), x, y, k, s);
      }
    }
    for (const [style, path] of groups) {
      ctx.fillStyle = style; ctx.fill(path); ctx.strokeStyle = style; ctx.lineWidth = 0.6; ctx.stroke(path);
    }
    // texture: speckles on ground, strata on south faces, ripples on water, treads on stairs
    ctx.save();
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const i = y * W + x, j = i * 4, kind = kinds[j], hsh = TD.hash2(x, y, 5);
      if (kind === TK.GROUND && kinds[j + 1] === TK.GROUND && kinds[j + 2] === TK.GROUND && kinds[j + 3] === TK.GROUND && hsh < 0.35) {
        ctx.fillStyle = 'rgba(0,0,0,0.10)'; ctx.fillRect(x * s + Math.floor(hsh * 13) % s, y * s + Math.floor(hsh * 29) % s, 1, 1);
      } else if (kind === TK.WALL && kinds[j + 2] === TK.WALL) {
        const f = FN[T.triF[j + 2]];
        if (f === 'S' || f === 'SE' || f === 'SW') wallStrata(ctx, x, y, s);
      } else if ((kind === TK.WATER || kind === TK.SEA) && hsh < 0.12) {
        ctx.fillStyle = 'rgba(255,255,255,0.35)'; ctx.fillRect(x * s + 1, y * s + (s >> 1), Math.max(2, s - 3), 1);
      } else if (kind === TK.STAIR) {
        ctx.fillStyle = 'rgba(60,40,20,0.45)';
        if (T.axis[i] === 1) for (let q = 1; q < s; q += 2) ctx.fillRect(x * s, y * s + q, s, 1);
        else for (let q = 1; q < s; q += 2) ctx.fillRect(x * s + q, y * s, 1, s);
      } else if (kind === TK.BRIDGE) {
        ctx.fillStyle = 'rgba(50,25,5,0.5)';
        if (T.axis[i] === 1) for (let q = 1; q < s; q += 2) ctx.fillRect(x * s, y * s + q, s, 1);
        else for (let q = 1; q < s; q += 2) ctx.fillRect(x * s + q, y * s, 1, s);
      }
    }
    ctx.restore();
    // crest lines: the top edge of every wall
    ctx.beginPath();
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) for (let k = 0; k < 4; k++) {
      const j = (y * W + x) * 4 + k; if (kinds[j] !== TK.GROUND) continue;
      const t = T.triT[j];
      // across the outer edge
      const nb = k === 0 ? [x, y - 1, 2] : k === 1 ? [x + 1, y, 3] : k === 2 ? [x, y + 1, 0] : [x - 1, y, 1];
      if (nb[0] >= 0 && nb[1] >= 0 && nb[0] < W && nb[1] < H) {
        const q = (nb[1] * W + nb[0]) * 4 + nb[2];
        if (kinds[q] === TK.WALL && T.triT[q] === t) edgeLine(ctx, x, y, k, s);
      }
      // across the diagonal of a half tile
      for (const k2 of [(k + 1) & 3, (k + 3) & 3]) {
        const q = (y * W + x) * 4 + k2;
        if (kinds[q] === TK.WALL && T.triT[q] === t) innerLine(ctx, x, y, k, k2, s);
      }
    }
    ctx.strokeStyle = relief ? 'rgba(65,59,39,0.58)' : 'rgba(48,30,14,0.85)'; ctx.lineWidth = Math.max(1, s / 6); ctx.stroke();
  }
  function edgeLine(ctx, x, y, k, s) {
    const x0 = x * s, y0 = y * s, x1 = x0 + s, y1 = y0 + s;
    if (k === 0) { ctx.moveTo(x0, y0); ctx.lineTo(x1, y0); } else if (k === 1) { ctx.moveTo(x1, y0); ctx.lineTo(x1, y1); }
    else if (k === 2) { ctx.moveTo(x0, y1); ctx.lineTo(x1, y1); } else { ctx.moveTo(x0, y0); ctx.lineTo(x0, y1); }
  }
  function innerLine(ctx, x, y, k, k2, s) {
    // shared side of triangles k and k2: from the centre to the corner between them
    const cx = x * s + s / 2, cy = y * s + s / 2;
    const pair = [Math.min(k, k2), Math.max(k, k2)].join('');
    const corner = { '01': [1, 0], '12': [1, 1], '23': [0, 1], '03': [0, 0] }[pair];
    ctx.moveTo(cx, cy); ctx.lineTo((x + corner[0]) * s, (y + corner[1]) * s);
  }

  function building(ctx, f, scale, stone, outline = false) {
    const has = (x, y) => x >= 0 && x < f.w && y >= 0 && y < f.h && f.cells[y * f.w + x];
    ctx.beginPath();
    for (let y = 0; y < f.h; y++) for (let x = 0; x < f.w; x++) {
      if (!has(x, y)) continue;
      const px = (f.x + x) * scale, py = (f.y + y) * scale;
      if (!outline) {
        const front = !has(x, y + 1);
        ctx.fillStyle = stone ? (front ? '#65586a' : '#908697') : (front ? '#e5cda9' : '#a74f39');
        ctx.fillRect(px, py, scale, scale);
        if (!front) {
          ctx.fillStyle = stone ? '#756e80' : '#853f31'; ctx.fillRect(px, py + scale / 2, scale, 1);
        }
      }
      if (!has(x - 1, y)) { ctx.moveTo(px, py); ctx.lineTo(px, py + scale); }
      if (!has(x + 1, y)) { ctx.moveTo(px + scale, py); ctx.lineTo(px + scale, py + scale); }
      if (!has(x, y - 1)) { ctx.moveTo(px, py); ctx.lineTo(px + scale, py); }
      if (!has(x, y + 1)) { ctx.moveTo(px, py + scale); ctx.lineTo(px + scale, py + scale); }
    }
    ctx.lineWidth = outline ? 2 : 1;
    ctx.strokeStyle = outline ? '#ffe08a' : '#493932'; ctx.stroke();
    if (!outline) {
      ctx.fillStyle = '#281d19';
      ctx.fillRect((f.door % W + 0.2) * scale, (Math.floor(f.door / W) + 0.15) * scale, scale * 0.6, scale * 0.85);
    }
  }

  function objects(ctx, world, s, filter) {
    const objs = world.S.objs;
    for (const o of objs) {
      if (filter && !filter(o)) continue;
      const x = o.x * s, y = o.y * s, c = s / 2;
      switch (o.kind) {
        case 'tree': ball(ctx, x + c, y + c, s * 0.62, '#2f6b2a', '#4f9440'); break;
        case 'pine': ctx.fillStyle = '#2c5a35'; tri(ctx, x + c, y - s * 0.1, x + s * 0.95, y + s, x + s * 0.05, y + s); break;
        case 'bush': ball(ctx, x + c, y + c, s * 0.42, '#3f7d31', '#69ad4f'); break;
        case 'hedge': ctx.fillStyle = '#356d2c'; ctx.fillRect(x, y + s * 0.1, s, s * 0.8); ctx.fillStyle = '#4f8f3e'; ctx.fillRect(x, y + s * 0.1, s, s * 0.3); break;
        case 'rock': case 'boulder': ball(ctx, x + c, y + c, s * (o.kind === 'boulder' ? 0.6 : 0.45), '#6f6c66', '#a7a39b'); break;
        case 'stump': ball(ctx, x + c, y + c, s * 0.3, '#6b4a2b', '#9a7046'); break;
        case 'cactus': ctx.fillStyle = '#3e8a4a'; ctx.fillRect(x + s * 0.38, y + s * 0.1, s * 0.24, s * 0.85); ctx.fillRect(x + s * 0.15, y + s * 0.35, s * 0.7, s * 0.18); break;
        case 'fence': ctx.fillStyle = '#8b6640'; ctx.fillRect(x, y + s * 0.4, s, s * 0.2); ctx.fillRect(x + s * 0.4, y + s * 0.15, s * 0.2, s * 0.7); break;
        case 'flower': ctx.fillStyle = TD.hash2(o.x, o.y, 2) < 0.5 ? '#f4e36b' : '#f39ab8'; ctx.fillRect(x + c - 1, y + c - 1, 2, 2); break;
        case 'tuft': ctx.fillStyle = 'rgba(30,70,20,0.55)'; ctx.fillRect(x + c - 1, y + c, 1, 2); ctx.fillRect(x + c + 1, y + c - 1, 1, 3); break;
        case 'reed': ctx.fillStyle = '#56713a'; ctx.fillRect(x + c - 1, y + 1, 1, s - 2); ctx.fillRect(x + c + 1, y + 2, 1, s - 3); break;
        case 'bones': ctx.fillStyle = '#efe8d6'; ctx.fillRect(x + 1, y + c, s - 2, 1); break;
        case 'house': if (o.root) building(ctx, world.C.houses[o.house], s, false); break;
        case 'well': ball(ctx, x + s, y + s, s * 0.9, '#7c7a76', '#b3b0a8'); ctx.fillStyle = '#244e7a'; ctx.beginPath(); ctx.arc(x + s, y + s, s * 0.45, 0, 7); ctx.fill(); break;
        case 'dungeon': building(ctx, o.footprint, s, true); break;
        case 'updraft': ctx.strokeStyle = '#e8f6ff'; ctx.lineWidth = 1.5; for (let r = 1; r <= 3; r++) { ctx.beginPath(); ctx.arc(x + 1.5 * s, y + 1.5 * s, r * s * 0.45, 0, 7); ctx.stroke(); } break;
        case 'stairsDown': { ctx.fillStyle = '#0d0907'; ctx.fillRect(x + 1, y + 1, s - 2, s - 2); ctx.fillStyle = '#8c7a62'; for (let q = 0; q < 3; q++) ctx.fillRect(x + 1, y + 2 + q * (s / 3.2), s - 2, 1.2); break; }
        case 'cave':
          ctx.fillStyle = '#0d0907'; ctx.beginPath(); ctx.arc(x + c, y + s * 0.7, s * 0.45, Math.PI, 0); ctx.lineTo(x + s * 0.95, y + s); ctx.lineTo(x + s * 0.05, y + s); ctx.fill(); break;
        case 'chest': ctx.fillStyle = '#7b4a1e'; ctx.fillRect(x + 1, y + s * 0.25, s - 2, s * 0.6); ctx.fillStyle = '#f0c24b'; ctx.fillRect(x + c - 1, y + s * 0.45, 2, 2); break;
        case 'sign': ctx.fillStyle = '#8b6640'; ctx.fillRect(x + c - 0.5, y + c, 1.5, s / 2); ctx.fillStyle = '#c69a62'; ctx.fillRect(x + 1, y + 1, s - 2, s * 0.45); break;
        case 'enemy': ctx.fillStyle = '#d6312b'; ctx.beginPath(); ctx.arc(x + c, y + c, s * 0.3, 0, 7); ctx.fill(); ctx.fillStyle = '#fff'; ctx.fillRect(x + c - 1, y + c - 1, 1, 1); break;
        case 'gate': gate(ctx, o, x, y, s); break;
      }
    }
  }
  function gate(ctx, o, x, y, s) {
    const c = s / 2;
    if (o.gate === 'cracked rock') { ball(ctx, x + c, y + c, s * 0.55, '#5f5a52', '#8e887d'); ctx.strokeStyle = '#2a2622'; ctx.lineWidth = 1; ctx.beginPath(); ctx.moveTo(x + c - 2, y + 2); ctx.lineTo(x + c, y + c); ctx.lineTo(x + c - 1, y + s - 2); ctx.stroke(); }
    else if (o.gate === 'heavy boulder') ball(ctx, x + c, y + c, s * 0.62, '#4a4744', '#6f6a63');
    else if (o.gate === 'chasm') { ctx.fillStyle = '#0b0b10'; ctx.fillRect(x, y, s, s); ctx.fillStyle = '#7a6a55'; ctx.fillRect(x + c - 1, y, 2, s); }
    else if (o.gate === 'deep water') { ctx.fillStyle = '#1d4f87'; ctx.fillRect(x, y, s, s); ctx.fillStyle = '#9cc8ee'; ctx.fillRect(x + 1, y + c, s - 2, 1); }
    else { ctx.fillStyle = '#2b2116'; ctx.fillRect(x, y + s * 0.3, s, s * 0.4); }
    ctx.strokeStyle = '#ffd34d'; ctx.lineWidth = 1; ctx.strokeRect(x + 0.5, y + 0.5, s - 1, s - 1);
  }
  function ball(ctx, x, y, r, dark, light) { ctx.fillStyle = dark; ctx.beginPath(); ctx.arc(x, y, r, 0, 7); ctx.fill(); ctx.fillStyle = light; ctx.beginPath(); ctx.arc(x - r * 0.25, y - r * 0.3, r * 0.5, 0, 7); ctx.fill(); }
  function tri(ctx, ax, ay, bx, by, cx, cy) { ctx.beginPath(); ctx.moveTo(ax, ay); ctx.lineTo(bx, by); ctx.lineTo(cx, cy); ctx.closePath(); ctx.fill(); }

  function paths(ctx, world, s) {
    const T = world.T;
    ctx.save(); ctx.lineJoin = 'round'; ctx.lineCap = 'round';
    const trails = new Path2D();
    for (const tiles of T.trails) {
      let previous = -1;
      for (const u of tiles) {
        const x = (u % W + 0.5) * s, y = (Math.floor(u / W) + 0.5) * s;
        if (previous >= 0) {
          const px = (previous % W + 0.5) * s, py = (Math.floor(previous / W) + 0.5) * s;
          const groundA = T.tileK[previous] === TD.TL.GROUND, groundB = T.tileK[u] === TD.TL.GROUND;
          if (groundA || groundB) {
            trails.moveTo(groundA ? px : (px + x) / 2, groundA ? py : (py + y) / 2);
            trails.lineTo(groundB ? x : (px + x) / 2, groundB ? y : (py + y) / 2);
          }
        }
        previous = u;
      }
    }
    ctx.lineWidth = s * 0.85; ctx.strokeStyle = '#a99569'; ctx.stroke(trails);
    ctx.lineWidth = s * 0.65; ctx.strokeStyle = '#dfc992'; ctx.stroke(trails); ctx.restore();
  }
  function regionOverlay(ctx, world, s, alpha) {
    const o = world.owner;
    for (let i = 0; i < W * H; i++) { if (o[i] < 0) continue; ctx.fillStyle = regionColor(o[i]).replace(')', ` / ${alpha})`); ctx.fillRect((i % W) * s, ((i / W) | 0) * s, s, s); }
    ctx.strokeStyle = 'rgba(20,20,30,0.9)'; ctx.lineWidth = Math.max(1, s / 4); ctx.beginPath();
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const a = o[y * W + x];
      if (x + 1 < W && o[y * W + x + 1] !== a) { ctx.moveTo((x + 1) * s, y * s); ctx.lineTo((x + 1) * s, (y + 1) * s); }
      if (y + 1 < H && o[(y + 1) * W + x] !== a) { ctx.moveTo(x * s, (y + 1) * s); ctx.lineTo((x + 1) * s, (y + 1) * s); }
    }
    ctx.stroke();
  }
  function subOverlay(ctx, world, s) {
    const sub = world.S.sub, subs = world.S.subs;
    for (let i = 0; i < W * H; i++) {
      if (sub[i] < 0) continue;
      const h = (sub[i] * 83.3) % 360; ctx.fillStyle = `hsl(${h} 60% 50% / 0.16)`; ctx.fillRect((i % W) * s, ((i / W) | 0) * s, s, s);
    }
    ctx.strokeStyle = 'rgba(255,255,255,0.75)'; ctx.setLineDash([s / 2, s / 2]); ctx.lineWidth = 1; ctx.beginPath();
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const a = sub[y * W + x]; if (a < 0) continue;
      if (x + 1 < W && sub[y * W + x + 1] !== a && sub[y * W + x + 1] >= 0 && world.owner[y * W + x + 1] === world.owner[y * W + x]) { ctx.moveTo((x + 1) * s, y * s); ctx.lineTo((x + 1) * s, (y + 1) * s); }
      if (y + 1 < H && sub[(y + 1) * W + x] !== a && sub[(y + 1) * W + x] >= 0 && world.owner[(y + 1) * W + x] === world.owner[y * W + x]) { ctx.moveTo(x * s, (y + 1) * s); ctx.lineTo((x + 1) * s, (y + 1) * s); }
    }
    ctx.stroke(); ctx.setLineDash([]);
    ctx.font = `${Math.max(9, s * 1.6)}px "IBM Plex Mono", monospace`; ctx.textAlign = 'center';
    for (const sb of subs) { const x = (sb.seed % W) * s, y = ((sb.seed / W) | 0) * s; label(ctx, sb.kind, x, y - s); }
  }
  function label(ctx, text, x, y) { ctx.lineWidth = 3; ctx.strokeStyle = 'rgba(0,0,0,0.65)'; ctx.strokeText(text, x, y); ctx.fillStyle = '#fff'; ctx.fillText(text, x, y); }
  function footprints(ctx, world, s) {
    ctx.setLineDash([3, 2]); ctx.lineWidth = 1.5;
    for (const f of world.T.footprints) {
      ctx.strokeStyle = f.kind === 'town' ? '#ffe08a' : f.kind === 'dungeon' ? '#e6d6ff' : '#e8f6ff';
      ctx.strokeRect(f.x * s, f.y * s, f.w * s, f.h * s);
    }
    ctx.setLineDash([]);
  }
  function linkRoutes(ctx, world, s) {
    for (const l of world.L.links) {
      if (!l.ok) continue;
      ctx.strokeStyle = l.gate !== null ? '#ffcf3d' : '#ffffff'; ctx.lineWidth = Math.max(1.5, s / 3); ctx.beginPath();
      l.tiles.forEach((i, n) => { const x = (i % W + 0.5) * s, y = (((i / W) | 0) + 0.5) * s; n ? ctx.lineTo(x, y) : ctx.moveTo(x, y); });
      ctx.stroke();
    }
    ctx.font = `700 ${Math.max(10, s * 2)}px "IBM Plex Sans", sans-serif`; ctx.textAlign = 'center';
    world.L.anchors.forEach((a, id) => { if (a < 0) return; const x = (a % W + 0.5) * s, y = (((a / W) | 0) + 0.5) * s; ctx.fillStyle = '#fff'; ctx.strokeStyle = '#000'; ctx.beginPath(); ctx.arc(x, y, s * 0.9, 0, 7); ctx.fill(); ctx.stroke(); label(ctx, String(id) + ' ' + TD.KINDS[world.plan.regions[id].kind].label.toLowerCase() + ' t' + world.plan.regions[id].tier, x, y - s * 1.4); });
  }

  function planView(ctx, world, s, theme) {
    const plan = world.plan;
    ctx.fillStyle = theme.sea; ctx.fillRect(0, 0, W * s, H * s);
    ctx.fillStyle = theme.land; ctx.beginPath(); ctx.ellipse(W / 2 * s, H / 2 * s, W * 0.42 * s, H * 0.4 * s, 0, 0, 7); ctx.fill();
    for (const l of plan.links) {
      const a = plan.regions[l.a], b = plan.regions[l.b];
      ctx.strokeStyle = l.gate !== null ? '#c98a00' : theme.ink; ctx.lineWidth = l.gate !== null ? 3 : 2;
      ctx.setLineDash(l.tree ? [] : [6, 4]);
      ctx.beginPath(); ctx.moveTo(a.x * s, a.y * s); ctx.lineTo(b.x * s, b.y * s); ctx.stroke();
      if (l.gate !== null) { const g = plan.gates[l.gate]; ctx.font = `600 ${s * 1.7}px "IBM Plex Sans", sans-serif`; ctx.textAlign = 'center'; tag(ctx, g.kind + ' · ' + g.item, (a.x + b.x) / 2 * s, (a.y + b.y) / 2 * s, '#ffe9a8', '#5a3d00'); }
    }
    ctx.setLineDash([]);
    for (const r of plan.regions) {
      const x = r.x * s, y = r.y * s;
      ctx.fillStyle = rgb(BIOME[r.kind], 1); ctx.strokeStyle = theme.ink; ctx.lineWidth = 2;
      ctx.beginPath(); ctx.arc(x, y, s * 4.2, 0, 7); ctx.fill(); ctx.stroke();
      ctx.fillStyle = '#1c1a17'; ctx.font = `700 ${s * 2}px "IBM Plex Sans", sans-serif`; ctx.textAlign = 'center';
      ctx.fillText(r.id, x, y + s * 0.7);
      ctx.font = `500 ${s * 1.6}px "IBM Plex Sans", sans-serif`;
      const icons = [];
      if (r.id === plan.start) icons.push('start');
      for (const t of plan.towns) if (t.region === r.id) icons.push(t.name.toLowerCase());
      for (const d of plan.dungeons) if (d.region === r.id) icons.push((d.final ? 'final dungeon' : 'dungeon ' + (d.id + 1)) + ' → ' + d.item);
      for (const c of plan.caves) if (c.region === r.id) icons.push(c.kind + ' cave' + (c.item ? ' → ' + c.item : ''));
      for (const e of plan.under.entrances) if (e.region === r.id) icons.push('stairs down to the underworld');
      if (plan.sky.region === r.id) icons.push('updraft to sky');
      tag(ctx, KINDS_LABEL(r.kind) + ' · tier ' + r.tier + (r.top > r.tier ? '–' + r.top : '') + ' · zone ' + r.zone, x, y + s * 6.3, theme.card, theme.ink);
      icons.forEach((t, n) => tag(ctx, t, x, y + s * (8.6 + n * 2.2), theme.card, theme.ink));
    }
    for (const [layer, color] of [[plan.under, '#ab693c'], [plan.sky, '#51bbff']]) {
      for (const e of layer.entrances) {
        ctx.beginPath(); ctx.arc((e.x + 0.5) * s, (e.y + 0.5) * s, s, 0, 2 * Math.PI);
        ctx.strokeStyle = theme.ink; ctx.lineWidth = 3; ctx.stroke();
        ctx.strokeStyle = color; ctx.lineWidth = 2; ctx.stroke();
      }
    }
  }
  function layerPlanView(ctx, plan, style, s, theme) {
    ctx.fillStyle = theme.card; ctx.fillRect(0, 0, W * s, H * s);
    if (!plan.nodes.length) return;
    const depth = new Map([[0, 0]]), queue = [0], rows = [];
    for (let i = 0; i < queue.length; i++) {
      const node = queue[i], level = depth.get(node);
      (rows[level] ||= []).push(node);
      for (const link of plan.links) {
        const next = link.a === node ? link.b : link.b === node ? link.a : -1;
        if (next < 0 || depth.has(next)) continue;
        depth.set(next, level + 1); queue.push(next);
      }
    }
    const pos = [];
    rows.forEach((row, level) => row.forEach((node, i) => {
      pos[node] = [(level + 0.5) * W * s / rows.length, (i + 1) * H * s / (row.length + 1)];
    }));
    ctx.textAlign = 'center'; ctx.font = '14px "IBM Plex Sans", sans-serif';
    for (const link of plan.links) {
      const [x, y] = pos[link.a], [xx, yy] = pos[link.b];
      ctx.strokeStyle = link.gate ? '#bd890e' : theme.ink; ctx.lineWidth = link.gate ? 4 : 2;
      ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(xx, yy); ctx.stroke();
      if (link.gate) tag(ctx, link.gate, (x + xx) / 2, (y + yy) / 2, '#ffe9a8', '#5a3d00');
    }
    for (const node of plan.nodes) {
      const [x, y] = pos[node.id], entrance = plan.entrances.find(e => e.node === node.id);
      tag(ctx, TD.LAYER_KINDS[node.kind].label, x, y, theme.land, theme.ink);
      if (entrance) tag(ctx, (style === 'under' ? 'Stairs' : 'Updraft') + ' (' + entrance.x + ', ' + entrance.y + ')',
        x, y + 23, theme.card, theme.ink);
      if (node.id === plan.rewardNode) tag(ctx, plan.reward, x, y + 23, theme.card, theme.ink);
    }
  }
  const KINDS_LABEL = k => TD.KINDS[k].label;
  function tag(ctx, text, x, y, bg, fg) {
    const w = ctx.measureText(text).width + 8, h = parseFloat(ctx.font.match(/(\d+(\.\d+)?)px/)[1]) + 4;
    ctx.fillStyle = bg; ctx.fillRect(x - w / 2, y - h + 3, w, h); ctx.fillStyle = fg; ctx.fillText(text, x, y);
  }

  // Simple-terrain maps: interiors, caves. outer: corner set of the room outline; floor: inside.
  function simpleMap(ctx, m, s, pal) {
    ctx.fillStyle = pal.void; ctx.fillRect(0, 0, m.w * s, m.h * s);
    const pf = new Path2D(), pw = new Path2D();
    for (let y = 0; y < m.h; y++) for (let x = 0; x < m.w; x++) for (let k = 0; k < 4; k++) {
      if (TD.triIn(m.floor, x, y, k)) triPath(pf, x, y, k, s);
      else if (TD.triIn(m.outer, x, y, k)) triPath(pw, x, y, k, s);
    }
    ctx.fillStyle = pal.wall; ctx.fill(pw); ctx.strokeStyle = pal.wall; ctx.lineWidth = 0.6; ctx.stroke(pw);
    ctx.fillStyle = pal.floor; ctx.fill(pf); ctx.strokeStyle = pal.floor; ctx.stroke(pf);
    ctx.strokeStyle = pal.grid; ctx.lineWidth = 1; ctx.beginPath();
    for (let y = 0; y < m.h; y++) for (let x = 0; x < m.w; x++) if (TD.tileN(m.floor, x, y) === 4 && (x + y) % 2 === 0) { ctx.rect(x * s + 1.5, y * s + 1.5, s - 3, s - 3); }
    ctx.stroke();
  }
  function interiorObjects(ctx, m, s) {
    for (const o of m.objs) {
      const x = o.x * s, y = o.y * s, c = s / 2;
      switch (o.kind) {
        case 'bed': ctx.fillStyle = '#7d5a3a'; ctx.fillRect(x, y, s * 2, s * 3); ctx.fillStyle = '#e8e2d6'; ctx.fillRect(x + 2, y + 2, s * 2 - 4, s - 2); ctx.fillStyle = '#4f78b8'; ctx.fillRect(x + 2, y + s + 1, s * 2 - 4, s * 2 - 3); break;
        case 'table': ctx.fillStyle = '#8a6239'; ctx.fillRect(x, y, s * 3, s * 2); break;
        case 'pot': ball(ctx, x + c, y + c, s * 0.4, '#7a4b2c', '#b07a4c'); break;
        case 'person': ctx.fillStyle = '#e0b48a'; ctx.beginPath(); ctx.arc(x + c, y + c * 0.7, s * 0.3, 0, 7); ctx.fill(); ctx.fillStyle = '#3f7a5a'; ctx.fillRect(x + s * 0.2, y + c, s * 0.6, s * 0.5); break;
        case 'chest': ctx.fillStyle = '#7b4a1e'; ctx.fillRect(x + 1, y + 2, s - 2, s - 3); ctx.fillStyle = '#f0c24b'; ctx.fillRect(x + c - 1, y + c, 3, 3); break;
        case 'key': ctx.fillStyle = '#f0c24b'; ctx.fillRect(x + c - 1, y + 2, 2, s - 4); ctx.fillRect(x + c - 3, y + 2, 6, 3); break;
        case 'bigkey': ctx.fillStyle = '#ff9d2e'; ctx.fillRect(x + c - 2, y + 1, 4, s - 2); ctx.fillRect(x + c - 4, y + 1, 8, 4); break;
        case 'block': ctx.fillStyle = '#5d6170'; ctx.fillRect(x, y, s, s); ctx.fillStyle = '#7d8292'; ctx.fillRect(x + 1, y + 1, s - 3, s - 3); break;
        case 'pit': ctx.fillStyle = '#050507'; ctx.fillRect(x, y, s * o.w, s * o.h); break;
        case 'enemy': ctx.fillStyle = '#d6312b'; ctx.beginPath(); ctx.arc(x + c, y + c, s * 0.35, 0, 7); ctx.fill(); break;
        case 'boss': ctx.fillStyle = '#8f1d4a'; ctx.beginPath(); ctx.arc(x + s, y + s, s * 1.2, 0, 7); ctx.fill(); ctx.fillStyle = '#fff'; ctx.fillRect(x + s * 0.6, y + s * 0.7, 2, 2); ctx.fillRect(x + s * 1.3, y + s * 0.7, 2, 2); break;
        case 'torch': ctx.fillStyle = '#5a4a3a'; ctx.fillRect(x + c - 1, y + c, 2, c); ctx.fillStyle = '#ffb02e'; ctx.beginPath(); ctx.arc(x + c, y + c - 1, s * 0.25, 0, 7); ctx.fill(); break;
        case 'door':
          if (o.lock) { ctx.fillStyle = o.lock === 'boss' ? '#ff9d2e' : '#f0c24b'; ctx.fillRect(x, y, o.w * s, o.h * s); ctx.fillStyle = '#2b1d0e'; ctx.fillRect(x + o.w * s / 2 - 1, y + o.h * s / 2 - 1, 2, 2); }
          break;
        case 'ladder': ctx.fillStyle = '#c69a62'; ctx.fillRect(x + 2, y, 1.5, s); ctx.fillRect(x + s - 3, y, 1.5, s); for (let q = 1; q < s; q += 3) ctx.fillRect(x + 2, y + q, s - 4, 1); break;
        case 'lockgate': ctx.fillStyle = '#ffcf3d'; ctx.fillRect(x, y, s, s); ctx.fillStyle = '#5a4300'; ctx.fillRect(x + 1, y + c - 1, s - 2, 2); break;
        case 'sep':
          ctx.fillStyle = o.style === 'sky' ? '#f5e1a1' : '#746551';
          ctx.fillRect(x + 1, y + c, 2, 1); ctx.fillRect(x + c, y + 1, 1, 2);
          break;
        case 'updraft': ctx.strokeStyle = '#ffffff'; ctx.lineWidth = 1.5; for (let r = 1; r <= 3; r++) { ctx.beginPath(); ctx.arc(x + 1.5 * s, y + 1.5 * s, r * s * 0.45, 0, 7); ctx.stroke(); } break;
      }
    }
  }
  function sky(ctx, m, s) {
    const g = ctx.createLinearGradient(0, 0, 0, m.h * s); g.addColorStop(0, '#7fb6e8'); g.addColorStop(1, '#cfe6f7');
    ctx.fillStyle = g; ctx.fillRect(0, 0, m.w * s, m.h * s);
    const pc = new Path2D(), pi = new Path2D(), pe = new Path2D();
    for (let y = 0; y < m.h; y++) for (let x = 0; x < m.w; x++) for (let k = 0; k < 4; k++) {
      if (TD.triIn(m.island, x, y, k)) { triPath(pi, x, y, k, s); if (!TD.triIn(m.island, x, y + 1, k) && !TD.triIn(m.island, x, y + 1, 0)) triPath(pe, x, y + 1, k, s); }
      else if (TD.triIn(m.cloud, x, y, k)) triPath(pc, x, y, k, s);
    }
    ctx.fillStyle = '#8b6a48'; ctx.fill(pe);
    ctx.fillStyle = '#ffffff'; ctx.fill(pc); ctx.strokeStyle = '#ffffff'; ctx.lineWidth = 0.6; ctx.stroke(pc);
    ctx.fillStyle = '#9fcf7a'; ctx.fill(pi); ctx.strokeStyle = '#9fcf7a'; ctx.stroke(pi);
  }

  // Layer regions: a light tint per region, outlines between regions, and each region's name.
  function layerOverlay(ctx, L, s, kinds) {
    for (let i = 0; i < W * H; i++) { const o = L.owner[i]; if (o < 0) continue; ctx.fillStyle = regionColor(o).replace(')', ' / 0.16)'); ctx.fillRect((i % W) * s, ((i / W) | 0) * s, s, s); }
    ctx.strokeStyle = 'rgba(20,20,30,0.7)'; ctx.lineWidth = Math.max(1, s / 4); ctx.beginPath();
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const a = L.owner[y * W + x]; if (a < 0) continue;
      if (x + 1 < W && L.owner[y * W + x + 1] >= 0 && L.owner[y * W + x + 1] !== a) { ctx.moveTo((x + 1) * s, y * s); ctx.lineTo((x + 1) * s, (y + 1) * s); }
      if (y + 1 < H && L.owner[(y + 1) * W + x] >= 0 && L.owner[(y + 1) * W + x] !== a) { ctx.moveTo(x * s, (y + 1) * s); ctx.lineTo((x + 1) * s, (y + 1) * s); }
    }
    ctx.stroke();
    ctx.font = `600 ${s * 2}px "IBM Plex Sans", sans-serif`; ctx.textAlign = 'center';
    for (const n of L.nodes) label(ctx, n.id + ' · ' + kinds[n.kind].label, n.x * s, (n.y - n.r - 1) * s);
  }
  function layerMap(ctx, map, scale) {
    if (map.kind === 'under') simpleMap(ctx, map, scale, { void: '#1a1512', wall: '#6d5a48', floor: '#a88f72', grid: 'rgba(0,0,0,0.08)' });
    else sky(ctx, map, scale);
    layerOverlay(ctx, map, scale, TD.LAYER_KINDS);
    interiorObjects(ctx, map, scale);
    ctx.font = '12px monospace'; ctx.textAlign = 'center';
    for (const o of map.objs) if (o.kind === 'ladder') label(ctx, 'stairs up', o.x * scale, o.y * scale - 6);
  }
  return { wallStrata, wallColors: FN.map(f => WALLC[f]), fallColor: TILE_COLORS[TK.FALL], building, layerMap, layerPlanView, layerOverlay, terrain, objects, paths, regionOverlay, subOverlay, footprints, linkRoutes, planView, simpleMap, interiorObjects, sky, regionColor, label };
})();
