// Run after building the Rust page. Captures the waterfall tile from the real
// G-buffer after both terrain and gameplay geometry have drawn into the chunk.
// Requires Playwright/Chromium as for parity/gl.mjs.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {LAUNCH, playwright} from './ts/views.mjs';

const fixture = JSON.parse(readFileSync(new URL('../rust/crates/gen/tests/data/playground-terrain.json', import.meta.url)));
const [file = 'demo/dist/rust.html', pixels = '16', blend = '3', sampleName = 'south falls'] = process.argv.slice(2);
const tile = fixture.samples.find(sample => sample.name === sampleName);
assert.ok(tile, `missing playground reference for ${sampleName}`);
const size = Number(pixels), mode = Number(blend);
const expected = tile.pixels[[16, 32, 64, 128].indexOf(size)][mode];
const browser = await playwright().chromium.launch({...LAUNCH, args: [...LAUNCH.args, '--disable-accelerated-2d-canvas']});
try {
  const page = await browser.newPage({viewport: {width: 860, height: 620}});
  if (process.env.NO_WORKERS === '1') {
    await page.addInitScript(() => { window.Worker = undefined; });
  }
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  // Capture before lighting so time of day, screen resolution and shadows cannot
  // hide a replacement ground texture in the composed map.
  await page.addInitScript(({size, mode, tile, mapWidth, mapHeight}) => {
    localStorage.setItem('poosheen-worldgen-graphics', JSON.stringify({
      spriteResolution: size, terrainBlend: mode, animation: false, particles: 0,
      labels: false, pins: false, detailDistance: 4, detailFade: 1
    }));
    const probe = window.terrainProbe = {albedo: [], camera: {}, inspection: {}};
    // Inspect the tile in the very overview canvas that the map draws for each view.
    const draw = CanvasRenderingContext2D.prototype.drawImage;
    CanvasRenderingContext2D.prototype.drawImage = function(source, ...args) {
      const result = draw.call(this, source, ...args);
      const view = probe.currentView;
      if (view && probe.inspection[view] === undefined && args.length === 4
        && args[2] === mapWidth && args[3] === mapHeight
        && source.width === mapWidth * 16 && source.height === mapHeight * 16) {
        const bytes = source.getContext('2d').getImageData(tile.x*16, tile.y*16, 16, 16).data;
        let hash = 2166136261;
        for (const byte of bytes) hash = Math.imul(hash ^ byte, 16777619) >>> 0;
        probe.inspection[view] = hash;
      }
      return result;
    };
    const p = WebGL2RenderingContext.prototype;
    const uniforms = new WeakMap(), programs = new WeakMap();
    let active, instances, at;
    const tileBytes = new Uint8Array(size * size * 4), seen = new Uint8Array(size * size);
    function observe(name, handler) {
      const original = p[name];
      p[name] = function(...args) { return handler.call(this, original.bind(this), ...args); };
    }
    observe('getUniformLocation', (call, program, name) => {
      const loc = call(program, name);
      if (loc) {
        if (!programs.has(program)) programs.set(program, {});
        const state = programs.get(program);
        uniforms.set(loc, [state, name]);
        if (name === 'uSeaAvg') probe.camera = state;
        if (name === 'uArt') state.art = true;
      }
      return loc;
    });
    for (const name of ['uniform1f', 'uniform2f']) {
      observe(name, (call, loc, ...values) => {
        const entry = uniforms.get(loc);
        if (entry) entry[0][entry[1]] = values;
        return call(loc, ...values);
      });
    }
    observe('useProgram', (call, program) => { active = program; return call(program); });
    observe('bufferData', (call, ...args) => {
      if (programs.get(active)?.art && args[1] instanceof Float32Array) instances = args[1];
      return call(...args);
    });
    observe('drawArraysInstanced', (call, ...args) => {
      const result = call(...args), state = programs.get(active);
      if (state?.art && instances) {
        for (let i = 0; i < args[3]; i++) {
          const j = i * 16;
          if ((instances[j+9] & 4095) !== tile.x || (instances[j+10] & 4095) !== tile.y) continue;
          const x = Math.round(instances[j] * state.uK[0] + state.uOff[0]);
          const y = Math.round(instances[j+1] * state.uK[0] + state.uOff[1]);
          const x0 = Math.max(0, x), y0 = Math.max(0, y);
          const w = Math.min(state.uTarget[0], x + size) - x0;
          const h = Math.min(state.uTarget[1], y + size) - y0;
          if (w > 0 && h > 0) at = {x0,y0,w,h,dx:x0-x,dy:y0-y};
        }
      }
      return result;
    });
    observe('bindFramebuffer', function(call, target, fb) {
      if (at && !fb && target === this.FRAMEBUFFER) {
        // The fall straddles a chunk boundary. Reassemble the final RGB rows
        // from the two actual framebuffer draws before comparing to one JS tile.
        const {x0,y0,w,h,dx,dy} = at, bytes = new Uint8Array(w*h*4);
        this.readPixels(x0,y0,w,h,this.RGBA,this.UNSIGNED_BYTE,bytes);
        for (let j = 0; j < h; j++) {
          const start = (dy+j)*size+dx;
          tileBytes.set(bytes.subarray(j*w*4,(j+1)*w*4), start*4);
          seen.fill(1,start,start+w);
        }
        if (seen.every(Boolean)) {
          let hash = 2166136261;
          for (const byte of tileBytes) hash = Math.imul(hash ^ byte,16777619) >>> 0;
          probe.albedo.push(hash);
        }
        at = null;
      }
      return call(target, fb);
    });
  }, {size, mode, tile, mapWidth: fixture.width, mapHeight: fixture.height});
  await page.goto(pathToFileURL(resolve(file)).href + '#' + fixture.seed);
  await page.waitForFunction(() => window.poosheenRust?.probe()[0] === 1, null, {timeout: 120000});
  await page.getByRole('button', {name: 'Overworld', exact: true}).or(page.getByRole('tab', {name:'Overworld'})).first().click();
  await page.locator('#btnFit').click();
  const map = page.locator('#map');
  await map.scrollIntoViewIfNeeded();
  await page.waitForFunction(() => window.terrainProbe.camera.uIS);
  for (let n = 0; n < 28; n++) {
    if (await page.evaluate(() => window.terrainProbe.albedo.length)) break;
    const {x,y,s} = await page.evaluate(() => {
      const u = window.terrainProbe.camera, k = u.uK[0], r = document.querySelector('#map').getBoundingClientRect();
      return {x:(u.uIS[0]/2-u.uOff[0])/k/16, y:((u.uIS[1]/2-u.uOff[1])/k-u.uTop[0])/16, s:k*16*r.width/u.uIS[0]};
    });
    const bb = await map.boundingBox();
    const cx = bb.x+bb.width/2, cy = bb.y+bb.height/2;
    await page.mouse.move(cx, cy);
    const dx = (x-tile.x-.5)*s, dy = (y-tile.y-.5)*s;
    if (Math.hypot(dx,dy) > 4) {
      const f = Math.min(1, .34*bb.width/Math.max(1,Math.abs(dx)), .34*bb.height/Math.max(1,Math.abs(dy)));
      await page.mouse.down(); await page.mouse.move(cx+dx*f,cy+dy*f,{steps:2}); await page.mouse.up();
    } else if (s < 32) await page.mouse.wheel(0,-320);
    await page.waitForTimeout(300);
  }
  await page.waitForFunction(() => window.terrainProbe.albedo.length, null, {timeout: 30000});
  const hashes = await page.evaluate(() => window.terrainProbe.albedo);
  assert.ok(hashes.includes(expected), `composited (${tile.x},${tile.y}) at ${size}px blend ${mode} produced ${hashes}, expected ${expected}`);
  const regions = page.locator('#btnRegions'), rivers = page.locator('#btnRivers');
  assert.ok(await regions.isEnabled() && await rivers.isEnabled(), 'overworld inspection');
  async function checkView(button, name) {
    await button.click();
    await page.evaluate(name => { window.terrainProbe.currentView = name; }, name);
    await page.waitForFunction(name => window.terrainProbe.inspection[name] !== undefined, name);
    const hash = await page.evaluate(name => window.terrainProbe.inspection[name], name);
    assert.equal(hash, tile.inspection[name], `${name} map pixels at (${tile.x},${tile.y})`);
    await page.evaluate(() => { window.terrainProbe.currentView = null; });
  }
  await checkView(regions, 'Regions');
  assert.equal(await regions.getAttribute('aria-pressed'), 'true');
  await checkView(rivers, 'Rivers');
  assert.equal(await rivers.getAttribute('aria-pressed'), 'true');
  assert.equal(await regions.getAttribute('aria-pressed'), 'false');
  await rivers.click();
  assert.equal(await rivers.getAttribute('aria-pressed'), 'false');
  await page.getByRole('button', {name:'Underworld', exact:true}).or(page.getByRole('tab', {name:'Underworld'})).first().click();
  await page.waitForFunction(() => document.getElementById('btnRegions').disabled && document.getElementById('btnRivers').disabled);
  assert.deepEqual(errors, []);
  console.log(`Rust WebGL ${sampleName} matches the playground at ${size}px, blend ${mode}`);
} finally { await browser.close(); }
