// Final, lit pixels on the waterfall, rapids, river mouth and cliff junctions beside the pond on seed 1pk9tes.
// The albedo checks in terrain-browser.mjs run before light, gate effects and bloom.
import assert from 'node:assert/strict';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {LAUNCH, playwright} from './ts/views.mjs';

const args = process.argv.slice(2);
const cascade = args.includes('--cascade');
const junctions = args.includes('--junctions');
const continuity = args.includes('--continuity');
const [file = 'demo/dist/rust.html', screenshot] = args.filter(a => !a.startsWith('--'));
const target = junctions ? {x: 64, y: 42, scale: 46} : continuity ? {x: 59.5, y: 98.5, scale: 28} : cascade ? {x: 72.5, y: 95, scale: 62} : {x: 46, y: 92, scale: 40};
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
    if (cascade) {
      // Read the actual sampler used by LIGHT_FS on this draw. The bank links in
      // the gameplay graph point inward, but all seven visible currents run south.
      const draw = gl.drawArrays;
      gl.drawArrays = function (...args) {
        const result = draw.apply(this, args);
        if (!window.requestWaterCurrent) return result;
        const program = this.getParameter(this.CURRENT_PROGRAM);
        if (!program || programs.get(program) !== window.lightingCamera) return result;
        const unit = this.getUniform(program, lookup.call(this, program, 'uMask'));
        const previousUnit = this.getParameter(this.ACTIVE_TEXTURE);
        this.activeTexture(this.TEXTURE0 + unit);
        const mask = this.getParameter(this.TEXTURE_BINDING_2D);
        this.activeTexture(previousUnit);
        const previous = this.getParameter(this.READ_FRAMEBUFFER_BINDING);
        const framebuffer = this.createFramebuffer();
        this.bindFramebuffer(this.READ_FRAMEBUFFER, framebuffer);
        this.framebufferTexture2D(this.READ_FRAMEBUFFER, this.COLOR_ATTACHMENT0, this.TEXTURE_2D, mask, 0);
        const bytes = new Uint8Array(7 * 3 * 4);
        this.readPixels(68, 88, 7, 3, this.RGBA, this.UNSIGNED_BYTE, bytes);
        this.bindFramebuffer(this.READ_FRAMEBUFFER, previous);
        this.deleteFramebuffer(framebuffer);
        window.waterCurrent = Array.from({length: 21}, (_, i) => [bytes[4*i+2] & 15, bytes[4*i+3] & 15]);
        window.requestWaterCurrent = false;
        return result;
      };
    }
    for (const method of ['uniform1f', 'uniform2f']) {
      const original = gl[method];
      gl[method] = function (loc, ...args) {
        const slot = slots.get(loc);
        if (slot?.[0] === window.lightingCamera && slot?.[1] === 'uTerrainSh' && window.disableTerrainShadow) args = [0];
        if (slot) slot[0][slot[1]] = args;
        return original.call(this, loc, ...args);
      };
    }
  }, cascade);
  const url = /^https?:/.test(file) ? file : pathToFileURL(resolve(file)).href;
  await page.goto(url + '#1pk9tes');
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
  if (junctions) {
    // At 10:00 the sun is northeast. These two triangles of dry floor
    // are east of the cliff where a lower storey peels away from the stack.
    // In the afternoon the same terrain casts across them from the west.
    for (const hours of [10, 16]) {
      await page.locator('#hours').evaluate((el, h) => {
        el.value = h; el.dispatchEvent(new Event('input', {bubbles:true}));
      }, hours);
      const frames = [];
      for (const disable of [false, true]) {
        await page.evaluate(value => { window.disableTerrainShadow = value; }, disable);
        await page.waitForTimeout(600);
        const frame = await page.locator('.viewport').screenshot({path: !disable && hours === 10 ? screenshot : undefined});
        frames.push(frame.toString('base64'));
      }
      const darkening = await page.evaluate(async ({frames, c}) => {
        const [lit, control] = await Promise.all(frames.map(async png => {
          const image = await createImageBitmap(await (await fetch('data:image/png;base64,' + png)).blob());
          const ctx = new OffscreenCanvas(image.width, image.height).getContext('2d');
          ctx.drawImage(image, 0, 0);
          return ctx.getImageData(0, 0, image.width, image.height).data;
        }));
        return [[64,43], [63,48]].map(([x,y]) => {
          const samples = [];
          for (let dx = 0.08; dx <= 0.25; dx += 0.04) for (let dy = 0.59; dy <= 0.9; dy += 0.05) {
            const px = Math.floor(c.w/2 + (x+dx-c.x)*c.scale);
            const py = Math.floor(c.h/2 + (y+dy-c.y)*c.scale);
            const i = 4*(py*c.w + px);
            samples.push(control[i] - lit[i]);
          }
          return samples.sort((a,b) => a-b)[samples.length >> 1];
        });
      }, {frames, c});
      console.log(hours, 'terrain shadow at the two cliff junctions', darkening);
      for (const difference of darkening) {
        if (hours === 10) assert.ok(Math.abs(difference) < 5, 'sun-facing ground has a phantom cliff shadow');
        else assert.ok(difference > 15, 'the same ground receives the west cliff shadow after the sun turns');
      }
    }
  }
  if (continuity) {
    // All four reaches are visible together, at their real generated coordinates.
    // Sample the final framebuffer as seen by the player, with the production light,
    // compositing and current effects. Repeat under different sun positions.
    for (const hours of [12, 15 + 34/60]) {
      await page.locator('#hours').evaluate((el, h) => {
        el.value = h; el.dispatchEvent(new Event('input', {bubbles:true}));
      }, hours);
      await page.waitForTimeout(600);
      const bytes = await page.locator('.viewport').screenshot({path: hours > 15 ? screenshot : undefined});
      const result = await page.evaluate(async ({png,c}) => {
        const bitmap = await createImageBitmap(await (await fetch('data:image/png;base64,'+png)).blob());
        const ctx = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d');
        ctx.drawImage(bitmap,0,0);
        const {data} = ctx.getImageData(0,0,bitmap.width,bitmap.height);
        const sample = (x,y) => {
          const X = Math.floor(c.w/2+(x-c.x)*c.scale), Y = Math.floor(c.h/2+(y-c.y)*c.scale);
          return Array.from(data.slice((Y*bitmap.width+X)*4,(Y*bitmap.width+X)*4+3));
        };
        const median = values => values.sort((a,b)=>a-b)[values.length>>1];
        const patch = (x,y) => {
          const channels = [[],[],[]];
          for(let j=0;j<9;j++) for(let i=0;i<9;i++)
            sample(x+(i-4)/18,y+(j-4)/18).forEach((v,k)=>channels[k].push(v));
          return channels.map(median);
        };
        const reaches = {
          sea:patch(73.5,106.4), mouth:patch(73.5,104.45),
          river:patch(42.4,86.8), pond:patch(54.25,99.5),
          southFall:patch(43.1,90.5), eastFall:patch(51.5,97.6),
        };
        // At this reach an old sharp sea/river optical seam cut straight across
        // y=105. Compare adjacent rows over a full tile around the physical boundary.
        const rowChange=[];
        for(let x=72.6;x<=74.6;x+=1/12) {
          let peak=0;
          for(let y=104.5;y<105.5;y+=1/c.scale) {
            const a=sample(x,y), b=sample(x,y+1/c.scale);
            peak=Math.max(peak,...a.map((v,k)=>Math.abs(v-b[k])));
          }
          rowChange.push(peak);
        }
        return {reaches, mouthSeam:median(rowChange)};
      }, {png:bytes.toString('base64'),c});
      console.log(hours, result);
      assert.ok(result.mouthSeam < 28, 'visible rectangular seam at the river mouth');
      const {sea, mouth, river, pond, southFall, eastFall} = result.reaches;
      const difference = (a,b) => Math.max(...a.map((v,k)=>Math.abs(v-b[k])));
      assert.ok(difference(sea,mouth)<25 && difference(sea,river)<42 && difference(sea,pond)<42, 'open pond, river and sea share a water palette');
      assert.ok(difference(southFall,river)<28 && difference(eastFall,pond)<30,
        'the two falling sheets retain the colour of the upstream river and receiving basin');
    }
    target.x = 112; target.y = 132;
    await center();
    const edgeCamera = await camera();
    assert.ok(Math.abs(edgeCamera.y-target.y)<0.15, 'southern ocean edge is visible');
    await page.waitForTimeout(500);
    const edgePng = await page.locator('.viewport').screenshot();
    const edgeDifference = await page.evaluate(async ({png,c}) => {
      const bitmap = await createImageBitmap(await (await fetch('data:image/png;base64,'+png)).blob());
      const ctx = new OffscreenCanvas(bitmap.width,bitmap.height).getContext('2d');
      ctx.drawImage(bitmap,0,0);
      const {data} = ctx.getImageData(0,0,bitmap.width,bitmap.height);
      const y=Math.round(c.h/2+(132-c.y)*c.scale);
      const across = [];
      for(let x=Math.round(c.w/2-2*c.scale);x<c.w/2+2*c.scale;x++) {
        const a=((y-2)*bitmap.width+x)*4,b=((y+2)*bitmap.width+x)*4;
        across.push(Math.max(...[0,1,2].map(k=>Math.abs(data[a+k]-data[b+k]))));
      }
      return across.sort((a,b)=>a-b)[across.length>>1];
    },{png:edgePng.toString('base64'),c:edgeCamera});
    console.log({edgeDifference});
    assert.ok(edgeDifference<14, 'water inside the map continues into off-map ocean');
  }
  // In the live cascade scene, a waterfall gate used to spray an additive particle
  // cluster on the face even with bloom off. Sample several frames with particles on.
  for (let frame = 0; frame < (continuity || junctions ? 0 : cascade ? 4 : 1); frame++) {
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
  if (cascade) {
    await page.evaluate(() => { window.requestWaterCurrent = true; });
    await page.waitForFunction(() => window.waterCurrent);
    const current = await page.evaluate(() => window.waterCurrent);
    assert.deepEqual(current, Array.from({length: 21}, () => [3, 3]), 'south-running water across the full width in the lighting sampler');
    // Use the ordinary map interaction to descend all four storeys. The landing
    // must be on the pool, even though its receiving edge is one tile narrower.
    await page.addStyleTag({content: '#info:not([hidden]){display:block!important;position:fixed;top:8px;left:8px;z-index:50001;background:#141824}'});
    const descend = page.getByRole('button', {name: 'Descend waterfall'});
    for (let x = 71; x <= 74; x++) {
      await page.mouse.click(c.w / 2 + (x + 0.5 - c.x) * c.scale,
                            c.h / 2 + (91.5 - c.y) * c.scale);
      if (await descend.isVisible()) break;
    }
    await descend.click({timeout: 3000});
    await page.waitForFunction(() => {
      const u = window.lightingCamera, k = 16 * u.uK[0];
      const x = (u.uIS[0] / 2 - u.uOff[0]) / k;
      const y = ((u.uIS[1] / 2 - u.uOff[1]) / u.uK[0] - u.uTop[0]) / 16;
      return x >= 72.4 && x <= 74.6 && Math.abs(y - 100.5) < 0.1;
    }, null, {timeout: 10000});
  }
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
