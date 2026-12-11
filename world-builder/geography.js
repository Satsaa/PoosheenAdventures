'use strict';

// Find the closest place to each territory's area centroid where the whole
// text box fits. Column heights let us check every pixel of the box in one
// scan of the image, including narrow necks, banks and holes.
function atlasLabelLayout(labels, triangles, cols, unit, width) {
  const offsetX = [0.5, 5/6, 0.5, 1/6], offsetY = [1/6, 0.5, 5/6, 0.5];
  for (const label of labels) {
    label.area = label.cx = label.cy = 0;
    label.distance = Infinity;
  }
  for (let j = 0; j < triangles.length; j++) {
    const id = triangles[j];
    if (id < 0) continue;
    const label = labels[id], i = j >> 2;
    label.area++;
    label.cx += (i % cols) + offsetX[j & 3];
    label.cy += Math.floor(i / cols) + offsetY[j & 3];
  }
  for (const label of labels) if (label.area) {
    label.cx = unit * label.cx / label.area;
    label.cy = unit * label.cy / label.area;
  }
  const previous = new Int32Array(width).fill(-1), height = new Uint16Array(width);
  return function scan(y, owners) {
    let run = -1, start = 0;
    for (let x = 0; x <= width; x++) {
      let id = -1;
      if (x < width) {
        id = owners[x];
        height[x] = previous[x] === id ? height[x] + 1 : 1;
        previous[x] = id;
        if (id >= 0 && height[x] < 2 * labels[id].halfHeight) id = -1;
      }
      if (id === run) continue;
      if (run >= 0) {
        const label = labels[run];
        const left = start + label.halfWidth, right = x - label.halfWidth;
        if (left <= right) {
          const cx = Math.max(left, Math.min(right, label.cx)), cy = y + 1 - label.halfHeight;
          const distance = (cx - label.cx) ** 2 + (cy - label.cy) ** 2;
          if (distance < label.distance) Object.assign(label, {x:cx, y:cy, distance});
        }
      }
      run = id;
      start = x;
    }
  };
}

function openGeography() {
  let builder;
  const $ = (id) => document.getElementById(id);
  const modes = ['Terrain', 'Regions', 'Subregions'];
  const earth = {
    tundra: [147, 158, 150],
    taiga: [77, 120, 115],
    meadow: [94, 133, 98],
    forest: [65, 110, 93],
    hills: [146, 137, 93],
    desert: [187, 150, 99],
    highland: [139, 133, 132],
    peak: [159, 164, 169],
    lake: [91, 140, 130],
    marsh: [106, 133, 105],
    coast: [178, 159, 113]
  };
  const relief = [
    [81, 113, 91],
    [109, 143, 109],
    [146, 155, 116],
    [169, 159, 133],
    [188, 175, 154],
    [210, 208, 183]
  ];
  const depth = [
    [64, 122, 127],
    [51, 110, 119],
    [44, 99, 110],
    [37, 88, 102],
    [32, 78, 94],
    [28, 69, 87],
    [25, 62, 81],
    [23, 57, 76],
    [21, 52, 71],
    [20, 48, 66]
  ];
  let mode = 0,
    map,
    revision = 0,
    imageURL;
  document.documentElement.dataset.geography = '';
  document.title = 'Poosheen Adventures · World geography';
  $('pageTitle').textContent = 'World geography';
  const picture = $('worldImage'),
    download = $('geoDownload'),
    status = $('geoSummary');
  const sheet = $('geoSheet'),
    zoom = $('geoZoom');
  const settingsKey = 'poosheen.geography.settings.v1';
  const fields = ['seed', 'mapWidth', 'mapHeight', 'regionSize', 'subregionSize'];
  function loadSettings() {
    try { return JSON.parse(localStorage.getItem(settingsKey)) || {}; }
    catch { return {}; }
  }
  function saveSettings() {
    const values = {...loadSettings(), mode, zoom: zoom.value};
    for (const id of fields) {
      const field = $(id);
      if (field.validity.valid && field.valueAsNumber > 0) values[id] = field.valueAsNumber;
    }
    try { localStorage.setItem(settingsKey, JSON.stringify(values)); } catch {}
  }
  function resizeImage(point) {
    const factor = Number(zoom.value);
    sheet.classList.toggle('magnified', !!factor);
    picture.style.width = factor ? Math.round(picture.naturalWidth * factor) + 'px' : '';
    if (point && factor) {
      sheet.scrollLeft = point.x * picture.clientWidth - sheet.clientWidth / 2;
      sheet.scrollTop = point.y * picture.clientHeight - sheet.clientHeight / 2;
    }
  }
  zoom.onchange = () => { resizeImage(); saveSettings(); };
  picture.onclick = (e) => {
    const rect = picture.getBoundingClientRect();
    const point = { x: (e.clientX - rect.left) / rect.width, y: (e.clientY - rect.top) / rect.height };
    zoom.value = zoom.value === '0' ? '1' : zoom.value === '1' ? '2' : '0';
    resizeImage(point);
    saveSettings();
  };
  picture.onload = () => resizeImage();
  const buttons = modes.map((name, i) => {
    const button = document.createElement('button');
    button.textContent = name;
    button.onclick = () => {
      if (i !== mode) {
        mode = i;
        saveSettings();
        if (map) render();
      }
    };
    $('steps').append(button);
    return button;
  });
  const pack = (r, g, b) => (255 << 24) | (Math.round(b) << 16) | (Math.round(g) << 8) | Math.round(r);
  const nextFrame = () => new Promise((resolve) => setTimeout(resolve, 0));

  // Compose the complete PNG in scanline strips so terrain and boundary layers
  // share one full-size image buffer.
  async function render() {
    const token = ++revision,
      layer = mode,
      world = map;
    buttons.forEach((b, i) => b.setAttribute('aria-pressed', String(i === layer)));
    const legend = $('legend');
    legend.replaceChildren();
    const entries = layer === 0 ? relief.map((rgb, i) => ['Tier ' + i, rgb]) : Object.entries(earth);
    for (const [name, rgb] of entries) {
      const item = document.createElement('span'),
        dot = document.createElement('i');
      dot.style.backgroundColor = 'rgb(' + rgb.join(',') + ')';
      item.append(dot, name[0].toUpperCase() + name.slice(1));
      legend.append(item);
    }
    const label =
      world.width.toLocaleString() +
      ' × ' +
      world.height.toLocaleString() +
      ' tiles · ' +
      world.regions.length.toLocaleString() +
      ' regions · ' +
      world.subs.length.toLocaleString() +
      ' subregions';
    download.hidden = true;
    picture.removeAttribute('src');
    picture.hidden = true;
    if (imageURL) {
      URL.revokeObjectURL(imageURL);
      imageURL = null;
    }
    status.textContent = label + ' · Rendering';
    await nextFrame();
    if (token !== revision) return;
    const px = Math.max(1, Math.min(8, Math.floor(8000 / world.width), Math.floor(6000 / world.height)));
    const w = world.width * px,
      h = world.height * px,
      canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const g = canvas.getContext('2d', { alpha: false, willReadFrequently: true });
    const { pitch, cols, rows, surface, regionTriangles, subTriangles, soundings } = world.grid;
    const shelves = world.shelves();
    const unit = pitch * px;
    const col = new Int32Array(w),
      across = new Int8Array(w),
      ax = new Float32Array(w);
    for (let x = 0; x < w; x++) {
      const gx = (x + 0.5) / unit,
        c = Math.floor(gx),
        dx = gx - c - 0.5;
      col[x] = c;
      ax[x] = Math.abs(dx);
      across[x] = Math.max(0, Math.min(cols - 1, c + Math.sign(dx))) - c;
    }
    const grain = new Int8Array(surface.length);
    const climateTint = new Int32Array(surface.length);
    for (let i = 0; i < grain.length; i++)
      if (surface[i]) {
        const x = ((i % cols) + 0.5) * pitch,
          y = (Math.floor(i / cols) + 0.5) * pitch;
        const warmth = world.grid.temperature[i] / 255 - 0.5;
        const damp = world.grid.dampness[i] / 255 - 0.5;
        climateTint[i] = Math.round(34 * warmth - 15 * damp) + 256 * Math.round(9 * damp)
          + 65536 * Math.round(14 * damp - 31 * warmth);
        grain[i] = Math.round((TD.fbm(x / 14, y / 14, world.seed, 3) - 0.5) * 11);
      }
    const ringSize = 2;
    const ring = Array.from({ length: ringSize }, () => ({
      y: -1,
      face: new Uint8Array(w),
      channel: new Uint8Array(w),
      height: new Int8Array(w),
      material: new Uint8Array(w),
      depth: new Uint8Array(w),
      grain: new Int8Array(w),
      tint: new Int32Array(w),
      region: new Int32Array(w),
      sub: new Int32Array(w)
    }));
    const facingCode = q => q.f + 1, fallCode = () => 9, wetCode = () => 1;
    function paintSpans(target, quads, line, value) {
      for (const q of quads || []) {
        if (line < q.y0 || line >= q.y1) continue;
        let left = Infinity,
          right = -Infinity;
        for (let k = 0; k < q.poly.length; k++) {
          const a = q.poly[k],
            b = q.poly[(k + 1) % q.poly.length];
          if (a[1] > line === b[1] > line) continue;
          const hit = a[0] + ((line - a[1]) * (b[0] - a[0])) / (b[1] - a[1]);
          left = Math.min(left, hit);
          right = Math.max(right, hit);
        }
        if (right > left)
          target.fill(value(q), Math.max(0, Math.ceil(px * left - 0.5)), Math.min(w, Math.ceil(px * right - 0.5)));
      }
    }
    function rowAt(y) {
      y = Math.max(0, Math.min(h - 1, y));
      const row = ring[y % ringSize];
      if (row.y === y) return row;
      row.y = y;
      const gy = (y + 0.5) / unit,
        cy = Math.floor(gy),
        dy = gy - cy - 0.5;
      const down = (Math.max(0, Math.min(rows - 1, cy + Math.sign(dy))) - cy) * cols;
      const start = cy * cols,
        ay = Math.abs(dy);
      const line = (y + 0.5) / px;
      row.face.fill(0);
      row.channel.fill(0);
      paintSpans(row.face, shelves.facesAtY(line), line, facingCode);
      paintSpans(row.face, shelves.fallsAtY(line), line, fallCode);
      paintSpans(row.channel, shelves.spillsAtY(line), line, wetCode);
      for (let x = 0; x < w; x++) {
        const i = start + col[x],
          dx = across[x];
        const ground = TD.cornerCell(surface, i, dx, down, ax[x], ay);
        const triangle = ay >= ax[x] ? (dy < 0 ? 0 : 2) : dx < 0 ? 3 : 1;
        const m = shelves.material[4 * i + triangle];
        row.height[x] = m ? (m - 1) % (TD.MAXT + 1) : -1;
        row.material[x] = (shelves.lakeBits[i] & (1 << triangle)) ? TD.MAXT + 2 : 0;
        row.tint[x] = climateTint[i];
        row.grain[x] = grain[ground];
        if (!m || row.material[x] || row.channel[x]) {
          const depths = m ? shelves.waterDepth : soundings;
          const north = depths[i] + ax[x] * (depths[i+dx] - depths[i]);
          const south = depths[i+down] + ax[x] * (depths[i+down+dx] - depths[i+down]);
          const depth = pitch * (north + ay * (south-north));
          row.depth[x] = m ? Math.min(20, Math.round(depth)) : Math.min(144, Math.round(16*depth));
        }
        row.region[x] = regionTriangles[4 * i + triangle];
        if (layer === 2) row.sub[x] = subTriangles[4 * i + triangle];
      }
      return row;
    }
    // A compact palette per biome, elevation and face. Neighbouring localities
    // also get a small colour difference, including when both are the same biome.
    const kinds = Object.keys(earth);
    const biomeIndex = world.regions.map((r) => kinds.indexOf(r.kind));
    const ocean = Array.from({ length: 145 }, (_, i) => {
      const d = i / 16,
        a = depth[Math.floor(d)],
        b = depth[Math.ceil(d)];
      return pack(...a.map((v, k) => v + (b[k] - v) * (d % 1)));
    });
    const rgbValue = (hex) => pack(...[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)));
    const walls = DRAW.wallColors.map(rgbValue),
      waterfall = rgbValue(DRAW.fallColor);
    const freshwater = Array.from({ length: 21 }, (_, n) => {
      const d = Math.min(1, Math.sqrt(n / 20));
      return pack(103 - 47 * d, 162 - 42 * d, 156 - 24 * d);
    });
    const border = pack(44, 55, 53),
      innerBorder = pack(76, 84, 75);
    const palette = kinds.map((kind) =>
      relief.map((base) => {
        const mix = layer ? 0.65 : 0;
        const tint = base.map((v, k) => v * (1 - mix) + earth[kind][k] * mix);
        return Array.from({ length: 88 }, (_, j) => pack(...tint.map((v) => Math.max(0, Math.min(255, v + j - 52)))));
      })
    );
    g.font = '500 14px Georgia, serif';
    g.textAlign = 'center';
    g.textBaseline = 'middle';
    const items = layer === 1 ? world.regions : layer === 2 ? world.subs : [];
    const metrics = new Map();
    const labels = items.map(item => {
      const name = layer === 2 ? item.name : item.kind === 'lake' ? 'Lake' : TD.KINDS[item.kind].label;
      if (!metrics.has(name)) metrics.set(name, g.measureText(name));
      const m = metrics.get(name);
      return {
        name, wet: item.kind === 'lake' || item.kind === 'lake water' || item.kind === 'waterway',
        halfWidth: Math.ceil(Math.max(m.width / 2, m.actualBoundingBoxLeft, m.actualBoundingBoxRight) + 2),
        halfHeight: Math.ceil(Math.max(m.actualBoundingBoxAscent, m.actualBoundingBoxDescent) + 2)
      };
    });
    const labelRow = new Int32Array(layer ? w : 0);
    const scanLabels = layer && atlasLabelLayout(labels, layer === 1 ? regionTriangles : subTriangles, cols, unit, w);
    const strips = g.createImageData(w, Math.min(64, h));
    const output = new Uint32Array(strips.data.buffer);
    for (let start = 0; start < h; start += strips.height) {
      const end = Math.min(start + strips.height, h);
      for (let y = start; y < end; y++) {
        const above = rowAt(y - 1),
          row = rowAt(y);
        if (layer) labelRow.fill(-1);
        for (let x = 0, j = (y - start) * w; x < w; x++, j++) {
          const tier = row.height[x];
          if (row.face[x]) {
            output[j] = row.face[x] === 9 ? waterfall : walls[row.face[x] - 1];
            continue;
          }
          if (tier < 0) {
            output[j] = ocean[row.depth[x]];
            continue;
          }
          const r = row.region[x],
            s = row.sub[x];
          const wet = row.channel[x] !== 0 || row.material[x] > TD.MAXT + 1;
          if (wet) output[j] = freshwater[row.depth[x]];
          else {
            const variation = layer === 2 && s >= 0 ? ((s * 11) % 19) - 9 : layer && r >= 0 ? ((r * 7) % 13) - 6 : 0;
            output[j] = palette[biomeIndex[r] ?? 0][tier][52 + variation + row.grain[x]] + row.tint[x];
          }
          if (layer && r >= 0) {
            const id = layer === 1 ? r : s;
            if (id >= 0 && wet === labels[id].wet) labelRow[x] = id;
            if ((x && row.region[x - 1] >= 0 && row.region[x - 1] !== r) || (above.region[x] >= 0 && above.region[x] !== r))
              output[j] = border;
            else if (
              layer === 2 &&
              ((x && row.region[x - 1] === r && row.sub[x - 1] !== s) || (above.region[x] === r && above.sub[x] !== s))
            )
              output[j] = innerBorder;
          }
        }
        if (layer) scanLabels(y, labelRow);
      }
      g.putImageData(strips, 0, start, 0, 0, w, end - start);
      if (start % 256 === 0) {
        status.textContent = label + ' · Rendering ' + Math.round((100 * end) / h) + '%';
        await nextFrame();
        if (token !== revision) return;
      }
    }
    // Draw the same mitred faces and facing colours as the terrain tiles.
    if (px >= 3) {
      // The tile painter puts strata on a south face only where the north
      // and south triangles of that tile are both wall.
      for (const face of shelves.faces) {
        if (face.f < 1 || face.f > 3) continue;
        for (let y = Math.floor(face.y0); y < face.y1; y++) {
          const hits = [],
            line = y + 0.8;
          for (let k = 0; k < 4; k++) {
            const a = face.poly[k],
              b = face.poly[(k + 1) % 4];
            if (a[1] > line !== b[1] > line) hits.push(a[0] + ((line - a[1]) * (b[0] - a[0])) / (b[1] - a[1]));
          }
          if (hits.length !== 2) continue;
          for (let x = Math.ceil(Math.min(...hits) - 0.5); x + 0.5 < Math.max(...hits); x++)
            if (shelves.wallAt(x + 0.5, y + 0.2)) DRAW.wallStrata(g, x, y, px);
        }
      }
    }
    g.strokeStyle = 'rgba(65,59,39,0.58)';
    g.lineWidth = Math.max(0.5, px / 6);
    for (let i = 0; i < shelves.faces.length; i++) {
      if (i % 256 === 0) g.beginPath();
      const p = shelves.faces[i].poly;
      g.moveTo(p[2][0] * px, p[2][1] * px);
      g.lineTo(p[3][0] * px, p[3][1] * px);
      if (i % 256 === 255 || i === shelves.faces.length - 1) g.stroke();
    }
    // Keep strata and the crest outline off the open lip of a spillway.
    g.fillStyle = DRAW.fallColor;
    for (const {drop} of shelves.crossings) {
      g.beginPath();
      g.moveTo(drop[0][0]*px,drop[0][1]*px);
      for (let k=1; k<4; k++) g.lineTo(drop[k][0]*px,drop[k][1]*px);
      g.closePath();
      g.fill();
    }
    g.lineJoin = 'round';
    g.lineWidth = 3;
    g.strokeStyle = '#283831';
    g.fillStyle = '#f3edda';
    for (const label of labels) {
      if (!Number.isFinite(label.distance)) continue;
      g.strokeText(label.name, label.x, label.y);
      g.fillText(label.name, label.x, label.y);
    }
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
    canvas.width = canvas.height = 1;
    if (token !== revision) return;
    if (!blob) {
      status.textContent = label + ' · PNG encoding failed';
      return;
    }
    imageURL = URL.createObjectURL(blob);
    picture.alt = modes[layer] + ' map of the entire ' + world.width + ' by ' + world.height + ' tile world, seed ' + world.seed;
    picture.src = imageURL;
    picture.hidden = false;
    download.href = imageURL;
    download.download =
      'world-' + world.seed + '-' + world.width + 'x' + world.height + '-' + modes[layer].toLowerCase() + '.png';
    download.hidden = false;
    status.textContent = label + ' · PNG ' + w.toLocaleString() + ' × ' + h.toLocaleString() + ' · ' + px + ' px/tile';
  }

  function build() {
    const dimension = (input, base) => {
      const n = Math.min(base * 50, Math.max(1, Math.trunc(input.valueAsNumber || base)));
      input.value = n;
      return n;
    };
    const w = dimension($('mapWidth'), TD.W),
      h = dimension($('mapHeight'), TD.H);
    const seed = Math.max(1, Math.trunc($('seed').valueAsNumber || 1));
    $('seed').value = seed;
    const sizes = {};
    for (const id of ['regionSize','subregionSize']) {
      const field = $(id);
      sizes[id] = field.valueAsNumber > 0 ? field.valueAsNumber : 1;
      field.value = sizes[id];
    }
    syncScale();
    saveSettings();
    ++revision;
    builder?.terminate();
    builder = null;
    map = null;
    download.hidden = true;
    status.textContent = 'Generating ' + w.toLocaleString() + ' × ' + h.toLocaleString() + ' tiles…';
    function local() {
      map = TD.generateMap(seed, w, h, sizes).map;
      render();
    }
    if (w*h <= 200000 || typeof Worker === 'undefined') { local(); return; }
    // A large export can take time to settle all its walls. Keep image zoom
    // and the form responsive, and cancel superseded builds rather than queueing them.
    const job = `
      onmessage = ({data: {seed, w, h, sizes}}) => {
        const {grid, regions, subs, shapes} = TD.generateMap(seed, w, h, sizes).map;
        const arrays = [grid.surface, grid.owner, grid.sub, grid.regionTriangles, grid.subTriangles, grid.soundings, grid.temperature, grid.dampness, shapes.material, shapes.waterDepth, shapes.lakeBits];
        postMessage({grid, regions, subs, shapes}, arrays.map(a => a.buffer));
      };`;
    const url = URL.createObjectURL(new Blob([$('generator').textContent, job], {type:'text/javascript'}));
    try {
      const worker = new Worker(url);
      builder = worker;
      worker.onmessage = ({data}) => {
        if (worker !== builder) return;
        worker.terminate(); builder=null;
        const {grid, regions, subs, shapes} = data;
        const geometry = TD.indexAtlasShelves(shapes,grid);
        map = {seed, width:w, height:h, grid, regions, subs, shelves:() => geometry};
        render();
      };
      worker.onerror = () => {
        if (worker !== builder) return;
        worker.terminate(); builder=null;
        local();
      };
      worker.postMessage({seed,w,h,sizes});
    } catch { local(); }
    finally { URL.revokeObjectURL(url); }

  }
  function applyScale(factor) {
    $('mapWidth').value = TD.W * factor;
    $('mapHeight').value = TD.H * factor;
  }
  function syncScale() {
    const n = $('mapWidth').valueAsNumber / TD.W;
    $('geoScale').value = Number.isInteger(n) && n >= 1 && n <= 50 && n === $('mapHeight').valueAsNumber / TD.H ? n : '';
  }
  const params = new URLSearchParams(location.search);
  {
    const saved = loadSettings();
    for (const id of fields) if (Number.isFinite(saved[id]) && saved[id] > 0) $(id).value = saved[id];
    if (Number.isInteger(saved.mode) && modes[saved.mode]) mode = saved.mode;
    if (['0','1','2','4'].includes(saved.zoom)) zoom.value = saved.zoom;
  }
  if (params.has('scale')) applyScale(Math.max(1, Math.min(50, parseInt(params.get('scale'), 10) || 1)));
  for (const [id, param] of [
    ['mapWidth', 'width'],
    ['mapHeight', 'height'],
    ['seed', 'seed'], ['regionSize','regionSize'], ['subregionSize','subregionSize']
  ])
    if (params.has(param)) $(id).value = params.get(param);
  $('mapWidth').oninput = $('mapHeight').oninput = syncScale;
  $('geoScale').oninput = (e) => {
    if (Number.isFinite(e.target.valueAsNumber)) applyScale(Math.max(1, Math.min(50, Math.trunc(e.target.valueAsNumber))));
  };
  for (const id of [...fields, 'geoScale']) $(id).addEventListener('input', saveSettings);
  for (const id of [...fields, 'geoScale'])
    $(id).onkeydown = (e) => {
      if (e.key === 'Enter') build();
    };
  $('go').onclick = build;
  $('next').onclick = () => {
    $('seed').value = Number($('seed').value) + 1;
    build();
  };
  build();
}

if (typeof module !== 'undefined') module.exports = { atlasLabelLayout };
