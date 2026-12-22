'use strict';
(function () {
  if (new URLSearchParams(location.search).get('view') !== 'all') {
    openGeography();
    return;
  }
  const $ = id => document.getElementById(id);
  const S = 6, W = TD.W, H = TD.H;
  const NOTES = [
    'The plan sets the region links, gates and rewards. On the surface, the rings mark the planned stair and updraft tiles.',
    'Whole-tier shelves form knolls, ridges, mesas and occasional dry basins. Lakes, marsh pools and rivers share the surface with reserved entrances and building sites.',
    'Regions cut along the terrain. Each planned link gets a route; stairs are carved where a route climbs a wall and bridges where it crosses water. Gold routes are gated.',
    'Subregions around each hub and entrance. Unlinked region borders are closed with trees, hedges or rocks; subregion borders get partial walls.',
    'Contents: town houses and well, scatter by subregion kind, chests, signs and enemies.',
    'Objects with interiors are highlighted. Click one to build its inside.',
    'The underworld and the sky are layers of their own, each with its own regions, links, gate, subregions and reward. They are built when you open them, from the stairs and updraft fixed in the plan. Caves are small interiors: click a cave mouth.',
  ];
  let world = null, stage = 4, surfaceStage = 4, layer = 'surface';
  const layerImages = new Map(), pending = new Map();
  let workerURL;
  function requestLayer(name) {
    if (pending.has(name)) return;
    const source = world;
    const buildMap = () => name === 'under' ? TD.underworld(source) : TD.skyLayer(source);
    function ready(image) {
      if (world !== source) { image.close?.(); return; }
      pending.delete(name); layerImages.set(name, image);
      if (stage === 6 && layer === name) draw();
    }
    function local() {
      if (world !== source) return;
      const canvas = document.createElement('canvas');
      canvas.width = W * S; canvas.height = H * S;
      DRAW.layerMap(canvas.getContext('2d'), buildMap(), S);
      ready(canvas);
    }
    try {
      if (!workerURL) workerURL = URL.createObjectURL(new Blob([$('generator').textContent, '\n', $('drawing').textContent,
        `
onmessage = ({data}) => {
          const map = data.name === 'under' ? TD.underworld(data) : TD.skyLayer(data);
          const canvas = new OffscreenCanvas(TD.W * data.scale, TD.H * data.scale);
          DRAW.layerMap(canvas.getContext('2d'), map, data.scale);
          const image = canvas.transferToImageBitmap();
          postMessage(image, [image]);
        };`], {type:'text/javascript'}));
      const worker = new Worker(workerURL);
      pending.set(name, worker);
      worker.onmessage = e => { worker.terminate(); ready(e.data); };
      worker.onerror = e => { e.preventDefault(); worker.terminate(); local(); };
      worker.postMessage({seed: source.seed, plan: source.plan, scale: S, name});
    } catch {
      pending.set(name, null); requestAnimationFrame(() => setTimeout(local, 0));
    }
  }
  const theme = () => { const cs = getComputedStyle(document.documentElement); return { sea: cs.getPropertyValue('--sea').trim(), land: cs.getPropertyValue('--land').trim(), ink: cs.getPropertyValue('--ink').trim(), card: cs.getPropertyValue('--card').trim() }; };

  const steps = $('steps');
  TD.STAGES.forEach((name, i) => {
    const b = document.createElement('button'); b.id = 'step' + i; b.innerHTML = `<b>${i + 1}</b>${name}`;
    b.addEventListener('click', () => { stage = i;
      if (i === 6 && layer === 'surface') layer = 'under';
      if (i !== 6 && i !== 0) { surfaceStage = i; layer = 'surface'; }
      draw(); });
    steps.appendChild(b);
  });
  function setLayer(l) {
    layer = l;
    if (stage !== 0) stage = l === 'surface' ? surfaceStage : 6;
    draw();
  }
  $('lSurface').onclick = () => setLayer('surface');
  $('lUnder').onclick = () => setLayer('under');
  $('lSky').onclick = () => setLayer('sky');

  function build() {
    const seed = Math.max(1, parseInt($('seed').value, 10) || 1);
    for (const job of pending.values()) job?.terminate();
    for (const image of layerImages.values()) image.close?.();
    pending.clear(); layerImages.clear();
    world = TD.generate(seed);
    showChecks(world.checks);
    $('interior').hidden = true; $('intInfo').textContent = ''; $('intTitle').textContent = 'Interiors';
    $('intHint').hidden = false;
    draw();
  }
  function showChecks(list) {
    const scope = list === world.checks ? 'surface' : 'surface, interiors and layers';
    const ul = $('checks'); ul.innerHTML = '';
    const bad = list.filter(c => !c.ok).length;
    $('summary').textContent = `seed ${world.seed} · ${world.plan.n} regions · built in ${world.ms} ms · ${scope} · ${bad ? bad + ' failing' : 'all passing'}`;
    for (const c of list) {
      const li = document.createElement('li'); if (!c.ok) li.className = 'bad';
      li.innerHTML = `<span>${c.name}${c.detail ? `<small>${c.detail}</small>` : ''}</span>`;
      ul.appendChild(li);
    }
  }
  function draw() {
    if (!world) return;
    [...steps.children].forEach((b, i) => b.setAttribute('aria-pressed', i === stage ? 'true' : 'false'));
    $('stageNote').textContent = NOTES[stage];
    $('map').setAttribute('aria-busy', 'false');
    if (layer !== 'surface' || stage < 5) {
      $('interior').hidden = true; $('intHint').hidden = false;
      $('intTitle').textContent = 'Interiors'; $('intInfo').textContent = '';
    }
    ['lSurface', 'lUnder', 'lSky'].forEach((id, n) => $(id).setAttribute('aria-pressed', ['surface', 'under', 'sky'][n] === layer ? 'true' : 'false'));
    const cv = $('map'), ctx = cv.getContext('2d');
    cv.width = W * S; cv.height = H * S;
    ctx.clearRect(0, 0, cv.width, cv.height);
    const T = world.T;
    if (stage === 0) {
      if (layer === 'surface') {
        DRAW.planView(ctx, world, S, theme());
        legend([['#ab693c', 'stairs down'], ['#51bbff', 'updraft']]);
      } else {
        DRAW.layerPlanView(ctx, world.plan[layer], layer, S, theme());
        legend([['#bd890e', 'link requiring the named item']]);
      }
      return;
    }
    if (stage === 6 && layer !== 'surface') {
      const title = layer === 'under' ? 'Underworld' : 'Sky', image = layerImages.get(layer);
      if (!image) {
        $('stageNote').textContent = 'Building the ' + title.toLowerCase() + '…';
        cv.setAttribute('aria-busy', 'true');
        DRAW.layerPlanView(ctx, world.plan[layer], layer, S, theme());
        legend([]); requestLayer(layer); return;
      }
      ctx.drawImage(image, 0, 0);
      $('stageNote').textContent = title + ' · seed ' + world.seed;
      legend(layer === 'under'
        ? [['#a88f72','floor'], ['#6d5a48','wall'], ['#c69a62','stairs up'], ['#ffcf3d','gate']]
        : [['#9fcf7a','island'], ['#ffffff','cloud bridge'], ['#8b6a48','island edge'], ['#ffcf3d','gate']]);
      return;
    }
    const kinds = stage === 1 ? T.snap2 : stage === 2 ? T.snap3 : T.triK;
    DRAW.terrain(ctx, world, S, kinds, stage >= 2 ? 'biome' : 'tier');
    if (stage === 1) { DRAW.footprints(ctx, world, S); legend(BASE); return; }
    if (stage === 2) { DRAW.regionOverlay(ctx, world, S, 0.22); DRAW.linkRoutes(ctx, world, S); legend(BASE.concat([['#ffffff', 'link route'], ['#ffcf3d', 'gated route']])); return; }
    DRAW.paths(ctx, world, S);
    if (stage === 3) { DRAW.objects(ctx, world, S, o => !!o.sep || o.kind === 'gate' || o.kind === 'cave' || o.kind === 'stairsDown'); DRAW.subOverlay(ctx, world, S); legend(BASE.concat([['#ded092', 'path']])); return; }
    DRAW.objects(ctx, world, S);
    if (stage >= 5) {
      ctx.fillStyle = 'rgba(10,14,10,0.45)'; ctx.fillRect(0, 0, cv.width, cv.height);
      ctx.strokeStyle = '#ffe08a'; ctx.lineWidth = 2;
      for (const o of world.S.objs) {
        if (o.kind === 'house' && o.root) DRAW.building(ctx, world.C.houses[o.house], S, false, true);
        if (o.kind === 'dungeon') DRAW.building(ctx, o.footprint, S, true, true);
        if (o.kind === 'updraft' || o.kind === 'stairsDown') ctx.strokeRect(o.x * S - 1, o.y * S - 1, o.w * S + 2, o.h * S + 2);
        if (o.kind === 'cave') ctx.strokeRect(o.x * S - 1, o.y * S - 1, S + 2, S + 2);
      }
    }
    legend(BASE.concat([['#ded092', 'path'], ['#b6553d', 'house'], ['#6e6a78', 'dungeon'], ['#7b4a1e', 'chest'], ['#d6312b', 'enemy']]));
  }
  const BASE = [['#8cc063', 'ground'], ['#a17a51', 'wall facing south, 2 deep'], ['#7c5c3d', 'east or west, 1 deep'], ['#5a4330', 'north, 1 deep'], ['#4b92cc', 'water'], ['#cfeaf8', 'waterfall'], ['#cdb58c', 'stairs']];
  function legend(items) { $('legend').innerHTML = items.map(([c, t]) => `<span><i style="background:${c}"></i>${t}</span>`).join(''); }

  $('map').addEventListener('click', e => {
    if (!world) return;
    const r = e.target.getBoundingClientRect();
    const x = Math.floor((e.clientX - r.left) / r.width * W), y = Math.floor((e.clientY - r.top) / r.height * H);
    if (stage === 6 && layer === 'surface') {
      for (const o of world.S.objs) {
        if (o.kind === 'stairsDown' && o.x === x && o.y === y) { setLayer('under'); return; }
        if (o.kind === 'updraft' && x >= o.x && y >= o.y && x < o.x + o.w && y < o.y + o.h) { setLayer('sky'); return; }
      }
    }
    if (stage < 5 || layer !== 'surface') return;
    const i = world.S.occ[y * W + x];
    let o = i >= 0 ? world.S.objs[i] : null;
    const footprint = world.T.footprints[world.T.fpMask[y * W + x]];
    if (footprint && ['dungeon', 'updraft', 'stairsDown'].includes(footprint.kind)) {
      o = world.S.objs.find(q => q.footprint === footprint);
    }
    if (!o) return;
    if (o.kind === 'stairsDown') { stage = 6; setLayer('under'); return; }
    if (o.kind === 'updraft') { stage = 6; setLayer('sky'); return; }
    const m = TD.interiorFor(world, o); if (!m) return;
    const cv = $('interior'), ctx = cv.getContext('2d'), s = Math.floor(Math.min(340 / m.w, 300 / m.h));
    cv.width = m.w * s; cv.height = m.h * s; cv.hidden = false; $('intHint').hidden = true;
    DRAW.simpleMap(ctx, m, s, m.kind === 'house' ? { void: '#2a1f17', wall: '#8a6a4a', floor: '#d9c29a', grid: 'rgba(0,0,0,0.07)' } : { void: '#0d0c12', wall: '#5b5868', floor: '#9b97a6', grid: 'rgba(0,0,0,0.1)' });
    DRAW.interiorObjects(ctx, m, s);
    $('intTitle').textContent = m.title;
    $('intInfo').textContent = m.kind === 'cave' ? 'A cave: one room, walls 1 deep, its chest at the back.' : m.kind === 'dungeon' ? `${m.rooms.length} rooms · small key and boss key placed before their doors · ${m.solvable ? 'can be completed' : 'cannot be completed'}` : 'Walls 1 deep; corners may be square or cut on the diagonal.';
  });

  $('checkSeed').onclick = () => showChecks(world.checks.concat(TD.deepChecks(world)));
  $('go').onclick = build;
  $('next').onclick = () => { $('seed').value = (parseInt($('seed').value, 10) || 0) + 1; build(); };
  $('seed').addEventListener('keydown', e => { if (e.key === 'Enter') build(); });
  $('sweep').onclick = () => {
    const out = $('sweepOut'); out.hidden = false; out.textContent = 'Checking…';
    setTimeout(() => {
      const base = parseInt($('seed').value, 10) || 1, fails = {}; let ok = 0;
      for (let s = base; s < base + 40; s++) {
        const w = TD.generate(s), bad = w.checks.concat(TD.deepChecks(w)).filter(c => !c.ok);
        if (!bad.length) ok++;
        for (const b of bad) (fails[b.name] = fails[b.name] || []).push(s);
      }
      out.textContent = `Seeds ${base}–${base + 39}: ${ok} of 40 pass every check.\n` + Object.entries(fails).map(([k, v]) => `${k}: ${v.length} (seeds ${v.slice(0, 8).join(', ')}${v.length > 8 ? '…' : ''})`).join('\n');
    }, 30);
  };
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', draw);
  build();
})();
