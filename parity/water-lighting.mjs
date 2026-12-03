// Final, lit pixels on the six-cell waterfall and the eastward rapids on the default seed.
// The albedo checks in terrain-browser.mjs run before light, gate effects and bloom.
import assert from 'node:assert/strict';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {LAUNCH, playwright} from './ts/views.mjs';

const args = process.argv.slice(2);
const cascade = args.includes('--cascade');
const [file = 'demo/dist/rust.html', screenshot] = args.filter(a => a !== '--cascade');
const target = cascade ? {x: 72.5, y: 95, scale: 62} : {x: 46, y: 92, scale: 40};
const browser = await playwright().chromium.launch({...LAUNCH, args: [...LAUNCH.args, '--disable-accelerated-2d-canvas']});
try {
  const page = await browser.newPage({viewport: {width: 1056, height: 768}, reducedMotion: cascade ? 'no-preference' : 'reduce'});
  const errors = [];
  page.on('pageerror', (err) => errors.push(err.message));
  await page.addInitScript((cascade) => {
    localStorage.setItem(
      'poosheen-worldgen-graphics',
      JSON.stringify({
        spriteResolution: 32,
        labels: false,
        pins: false,
        particles: cascade ? 1 : 0,
        animation: cascade,
        fogDarkness: 0,
        fogDesaturation: 0,
        pixelSnap: 'none',
        integerZoom: false,
        ambient: 1.08,
        exposure: 1,
        bloom: 0.6,
        pointLights: 0.85,
      }),
    );
    // Read the same world-to-screen transform the lighting pass uses.
    const gl = WebGL2RenderingContext.prototype,
      programs = new WeakMap(),
      slots = new WeakMap();
    const lookup = gl.getUniformLocation;
    gl.getUniformLocation = function (program, name) {
      const loc = lookup.call(this, program, name);
      if (loc) {
        if (!programs.has(program)) programs.set(program, {});
        const state = programs.get(program);
        slots.set(loc, [state, name]);
        if (name === 'uSeaAvg') window.lightingCamera = state;
      }
      return loc;
    };
    for (const method of ['uniform1f', 'uniform2f']) {
      const original = gl[method];
      gl[method] = function (loc, ...args) {
        const slot = slots.get(loc);
        if (slot) slot[0][slot[1]] = args;
        return original.call(this, loc, ...args);
      };
    }
  }, cascade);
  await page.goto(pathToFileURL(resolve(file)).href + '#1pk9tes');
  await page.waitForFunction(() => window.poosheenRust?.probe()[0] === 1, null, {timeout: 120000});
  await page.locator('#dimTabs button').filter({hasText: 'Overworld'}).click();
  await page.locator('#btnFit').click();
  for (const id of ['btnGhost', 'btnFog']) {
    const button = page.locator('#' + id);
    if ((await button.getAttribute('aria-pressed')) === 'true') await button.click();
  }
  if (cascade) {
    for (const [id, value] of [['sphere', '2'], ['hours', '16.75']]) {
      await page.locator('#' + id).evaluate((el, v) => {
        el.value = v;
        el.dispatchEvent(new Event('input', {bubbles: true}));
      }, value);
    }
  }
  await page.addStyleTag({
    content: `
    .viewport{position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;
      max-height:none!important;margin:0!important;z-index:50000!important;border-radius:0!important}
    .viewport>*:not(canvas){display:none!important}.viewport canvas{border:none!important}
    body{overflow:hidden!important}
  `,
  });
  await page.waitForFunction(() => window.lightingCamera?.uIS);
  async function camera() {
    return page.evaluate(() => {
      const u = window.lightingCamera,
        k = u.uK[0];
      const r = document.querySelector('#map').getBoundingClientRect();
      return {
        x: (u.uIS[0] / 2 - u.uOff[0]) / (16 * k),
        y: ((u.uIS[1] / 2 - u.uOff[1]) / k - u.uTop[0]) / 16,
        scale: (k * 16 * r.width) / u.uIS[0],
        w: r.width,
        h: r.height,
      };
    });
  }
  // At fit zoom, rounding to a device pixel can leave a fraction of a tile between the
  // requested centre and the camera. Zoom before trying to correct that last fraction.
  async function center() {
    for (let i = 0; i < 20; i++) {
      const c = await camera();
      const dx = (c.x - target.x) * c.scale, dy = (c.y - target.y) * c.scale;
      if (Math.hypot(dx, dy) < 2) return;
      const f = Math.min(1, 330 / Math.max(1, Math.abs(dx)), 260 / Math.max(1, Math.abs(dy)));
      await page.mouse.move(c.w / 2, c.h / 2);
      await page.mouse.down();
      await page.mouse.move(c.w / 2 + dx * f, c.h / 2 + dy * f, {steps: 2});
      await page.mouse.up();
      await page.waitForTimeout(600);
    }
  }
  await center();
  for (let i = 0; i < 16; i++) {
    const c = await camera();
    const delta = Math.max(-300, Math.min(300, -Math.log(target.scale / c.scale) / 0.0016));
    if (Math.abs(delta) < 3) break;
    await page.mouse.move(c.w / 2, c.h / 2);
    await page.mouse.wheel(0, delta);
    await page.waitForTimeout(600);
  }
  await center();
  const c = await camera();
  assert.ok(Math.hypot(c.x - target.x, c.y - target.y) < 0.1 && Math.abs(target.scale - c.scale) < 0.5, 'reference camera ' + JSON.stringify(c));
  await page.mouse.move(0, 0);
  await page.waitForFunction(() => window.poosheenRust.probe()[3] === 0, null, {timeout: 120000});
  await page.waitForTimeout(1200);
  await page.addStyleTag({content: '#map{opacity:0!important}'});
  // In the live cascade scene, a waterfall gate used to spray an additive particle
  // cluster on the face even with bloom off. Sample several frames with particles on.
  for (let frame = 0; frame < (cascade ? 4 : 1); frame++) {
    await page.waitForTimeout(cascade ? 350 : 0);
    const bytes = await page.locator('.viewport').screenshot({path: frame === 0 ? screenshot : undefined});
    const metrics = await page.evaluate(
      async ({c, png, cascade}) => {
        const bitmap = await createImageBitmap(await (await fetch('data:image/png;base64,' + png)).blob());
        const canvas = new OffscreenCanvas(bitmap.width, bitmap.height),
          ctx = canvas.getContext('2d');
        ctx.drawImage(bitmap, 0, 0);
        const {data} = ctx.getImageData(0, 0, bitmap.width, bitmap.height);
        if (!data[3]) throw new Error('Empty screenshot readback');
        const ix = (x) => Math.round(c.w / 2 + (x - c.x) * c.scale),
          iy = (y) => Math.round(c.h / 2 + (y - c.y) * c.scale);
        if (cascade) {
          let white = 0;
          for (let y = iy(93.7); y < iy(95.0); y++)
            for (let x = ix(71.0); x < ix(72.0); x++) {
              const i = (y * bitmap.width + x) * 4;
              if (Math.min(data[i], data[i + 1], data[i + 2]) >= 205) white++;
            }
          return {white};
        }
        // Drop the lip and impact rows. White water here used to mark each invisible gate.
        let bright = 0,
          area = 0;
        for (let y = iy(89); y < iy(93); y++)
          for (let x = ix(42); x < ix(44); x++) {
            const i = (y * bitmap.width + x) * 4;
            if (Math.min(data[i], data[i + 1], data[i + 2]) >= 205) bright++;
            area++;
          }
        // A repeating arc matched itself every half tile, with strong contrast a quarter tile away.
        function difference(tiles) {
          const offset = Math.round(c.scale * tiles) * 4;
          let total = 0,
            n = 0;
          for (let y = iy(97.1); y < iy(97.9); y++)
            for (let x = ix(45); x < ix(49); x++) {
              const i = (y * bitmap.width + x) * 4;
              for (let k = 0; k < 3; k++) total += Math.abs(data[i + k] - data[i + k + offset]);
              n += 3;
            }
          return total / n;
        }
        return {whiteFraction: bright / area, quarterTile: difference(0.25), halfTile: difference(0.5)};
      },
      {c, png: bytes.toString('base64'), cascade},
    );
    console.log(metrics);
    if (cascade) {
      assert.ok(metrics.white < 5, 'bright particle cluster at the mid-face traversal gate');
      continue;
    }
    assert.ok(metrics.quarterTile > 0.1, 'visible current on the rapids');
    assert.ok(metrics.whiteFraction < 0.01, 'white glare in the middle of the falls');
    assert.ok(
      metrics.quarterTile < 8 || metrics.halfTile > metrics.quarterTile * 0.5,
      'periodic high-contrast arcs across rapids',
    );
  }
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
