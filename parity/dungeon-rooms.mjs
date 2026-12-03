// Run after building the Rust page. Use the same buttons, door hit targets and camera
// gestures as a player. Coordinates below are from the shared floor plan for poosheen.
import assert from 'node:assert/strict';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {LAUNCH, playwright} from './ts/views.mjs';

const file = process.argv[2] || 'demo/dist/rust.html';
const browser = await playwright().chromium.launch(LAUNCH);
try {
  const page = await browser.newPage({viewport: {width: 1056, height: 768}, reducedMotion: 'reduce'});
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  await page.addInitScript(integerZoom => {
    localStorage.setItem('poosheen-worldgen-graphics', JSON.stringify({
      integerZoom, spriteResolution: 32, pins: false, labels: false
    }));
  }, process.env.INTEGER_ZOOM === '1');
  await page.goto(pathToFileURL(resolve(file)).href + '#poosheen');
  await page.waitForFunction(() => window.poosheenRust?.probe?.()[0] > 0, null, {timeout: 120000});
  await page.getByRole('tab', {name: 'Hierarchy', exact: true}).click();
  const map = page.locator('#map');
  const current = page.locator('#dimTabs [aria-selected=true]');
  const selected = id => page.waitForFunction(id =>
    document.querySelector('#dimTabs [aria-selected=true]')?.dataset.dim === id, id);
  async function visit(place, location, dimension, kind = 'dungeon') {
    const node = page.locator('.pa-tname').filter({hasText: place}).filter({has: page.locator('.pa-tsub', {hasText: kind})}).first();
    await node.locator('..').locator('.pa-tw').evaluate(b => b.click());
    await page.locator('.pa-trow[data-node="' + location + '"] .pa-tname').first().evaluate(b => b.click());
    await selected(dimension);
  }
  async function door(width, height, x, y, action, destination) {
    await page.locator('#btnFit').evaluate(b => b.click());
    await map.scrollIntoViewIfNeeded();
    const box = await map.boundingBox();
    const scale = Math.min(box.width / width, box.height / height);
    const cx = box.x + box.width / 2, cy = box.y + box.height / 2;
    // Pull back from room-fit and use the door at its new position.
    await page.mouse.move(cx, cy);
    await map.dispatchEvent('wheel', {clientX: cx, clientY: cy, deltaY: 300, deltaMode: 0});
    const zoomed = scale * Math.exp(-300 * 0.0016);
    const dx = -70, dy = 45;
    await page.mouse.down();
    await page.mouse.move(cx + dx, cy + dy, {steps: 3});
    await page.mouse.up();
    await map.click({position: {x: box.width / 2 + dx + (x + .5 - width / 2) * zoomed,
      y: box.height / 2 + dy + (y + .4 - height / 2) * zoomed}});
    await page.getByRole('button', {name: action, exact: true}).click();
    await page.waitForFunction(id =>
      document.querySelector('#dimTabs [aria-selected=true]')?.dataset.dim === id, destination);
    assert.equal(await current.count(), 1);
  }
  await visit('Temple of Naps', 'over6.d1.r22', 'over6.d1');
  // The west neighbour starts 18 tiles to the left on the generated floor.
  // The foreground fog conceals adjacent rooms at room scale, then clears to reveal WebGL.
  await page.locator('#btnFit').evaluate(b => b.click());
  await map.scrollIntoViewIfNeeded();
  const box = await map.boundingBox();
  const cx = box.x + box.width / 2, cy = box.y + box.height / 2;
  const wheel = (x, y, delta) => map.dispatchEvent('wheel', {clientX: x, clientY: y, deltaY: delta, deltaMode: 0});
  const fit = Math.min(box.width / 12, box.height / 11);
  const out = fit * Math.exp(-0.96);
  const entryLabel = await map.getAttribute('aria-label');
  const labelChanges = label => page.waitForFunction(label => document.querySelector('#map').getAttribute('aria-label') !== label, label);
  const alphaAt = ([x,y,opaque]) => {
    const c = document.querySelector('#map'), b = c.getBoundingClientRect();
    const alpha = c.getContext('2d').getImageData((x-b.left)*c.width/b.width, (y-b.top)*c.height/b.height, 1, 1).data[3];
    return opaque ? alpha === 255 : alpha === 0;
  };
  const margin = box.width > 12 * fit + 2 ? [box.x+1, cy] : [cx, box.y+1];
  await page.waitForFunction(alphaAt, [...margin, true]);
  await wheel(cx, cy, 300);
  await wheel(cx, cy, 300);
  const westX = cx - 16 * out, westY = cy - out;
  await page.waitForFunction(alphaAt, [westX, westY, false]);
  await page.waitForFunction(() => window.poosheenRust.probe()[3] === 0);
  // Sample the composited game page. A transparent overlay alone would also pass over a blank floor.
  const west = await page.screenshot({clip: {x: westX-20, y: westY-20, width: 40, height: 40}});
  const detail = await page.evaluate(async encoded => {
    const image = new Image();
    image.src = 'data:image/png;base64,' + encoded;
    await image.decode();
    const ctx = document.createElement('canvas').getContext('2d');
    ctx.drawImage(image, 0, 0);
    const pixels = ctx.getImageData(0, 0, 40, 40).data;
    const colours = new Set();
    for (let i=0; i<pixels.length; i+=4) colours.add((pixels[i]<<16) | (pixels[i+1]<<8) | pixels[i+2]);
    return colours.size;
  }, west.toString('base64'));
  assert.ok(detail > 12, 'neighbouring chamber has lit terrain detail');
  if (process.env.FLOOR_SCREENSHOT) await page.locator('.viewport').screenshot({path: process.env.FLOOR_SCREENSHOT});
  await wheel(westX, westY, -300);
  await wheel(westX, westY, -300);
  await selected('over6.d1');
  await labelChanges(entryLabel);
  // At room fit, a drag must leave the threshold in place.
  await page.locator('#btnFit').evaluate(b => b.click());
  await page.mouse.move(cx, cy);
  await page.mouse.down();
  await page.mouse.move(cx - 100, cy + 70, {steps: 3});
  await page.mouse.up();
  const locked = Math.min(box.width / 16, box.height / 9);
  await map.click({position: {x: box.width / 2 + 6.5 * locked, y: box.height / 2 - .1 * locked}});
  await page.getByRole('button', {name: 'Go through', exact: true}).click();
  await selected('over6.d1');
  assert.equal(await map.getAttribute('aria-label'), entryLabel);
  await door(12, 11, 1, 4, 'Go through', 'over6.d1');
  await labelChanges(entryLabel);
  await door(16, 9, 14, 4, 'Go through', 'over6.d1');
  await visit('Catacomb of Crumbs', 'over10.d4.r13', 'over10.d4');
  await page.locator('#btnFit').evaluate(b => b.click());
  await page.locator('#btnDepth').evaluate(b => b.click());
  await map.scrollIntoViewIfNeeded();
  await page.mouse.move(0, 0);
  // Chamber 5 has a rectangular perimeter with a west, east and south door.
  // Across each face, samples at the door must match the next masonry tile.
  await page.waitForFunction(() => {
    const canvas = document.querySelector('#map');
    const ctx = canvas.getContext('2d');
    const {width, height} = canvas;
    const scale = Math.min(width / 13, height / 9);
    const pixel = (x, y) => Array.from(ctx.getImageData(
      width / 2 + (x - 6.5) * scale, height / 2 + (y - 4.5) * scale, 1, 1).data).join(',');
    const profile = (x, y, horizontal) => [0.19, 0.44, 0.69, 0.94].map(t =>
      pixel(x + (horizontal ? t : 0.55), y + (horizontal ? 0.55 : t)));
    return [[1, 4, 1, 3, true], [11, 4, 11, 5, true], [6, 7, 7, 7, false]].every(([x,y,a,b,h]) => {
      const door = profile(x,y,h), wall = profile(a,b,h);
      return new Set(wall).size > 1 && door.every((colour, i) => colour === wall[i]);
    });
  });
  if (process.env.DOOR_DEPTH_SCREENSHOT) await page.locator('.viewport').screenshot({path: process.env.DOOR_DEPTH_SCREENSHOT});
  await page.locator('#btnDepth').evaluate(b => b.click());
  await page.locator('.pa-trow[data-node="over10.d4.r12"] .pa-tname').first().evaluate(b => b.click());
  await door(12, 12, 1, 6, 'Go downstairs', 'over10.d4.f1');
  assert.equal(await current.textContent(), 'B1');
  await door(12, 12, 1, 6, 'Go upstairs', 'over10.d4');
  assert.equal(await current.textContent(), '1F');
  await page.locator('#sphere').evaluate(slider => {
    slider.value = slider.max;
    slider.dispatchEvent(new Event('input', {bubbles: true}));
  });
  await visit('Tunnel, Gnawwood Thicket to Stonepaw Crags 10', 'over6.tunnel1.r1', 'over6.tunnel1', 'tunnel');
  if (process.env.ROOM_SCREENSHOT) {
    await page.locator('#btnFit').evaluate(b => b.click());
    await map.scrollIntoViewIfNeeded();
    await page.mouse.move(0, 0);
    await page.waitForFunction(() => window.poosheenRust.probe()[3] === 0);
    await page.locator('.viewport').screenshot({path: process.env.ROOM_SCREENSHOT});
  }
  await door(16, 13, 1, 6, 'Go downstairs', 'over6.tunnel1');
  await door(14, 13, 12, 6, 'Go upstairs', 'over6.tunnel1');
  await door(16, 13, 7, 11, 'Go through', 'over');
  // Test two-finger pullback in a narrow viewport using touch contacts.
  await page.setViewportSize({width: 430, height: 850});
  const roomNode = page.locator('.pa-trow[data-node="over6.d1.r22"] .pa-tname').first();
  await roomNode.evaluate(b => b.click());
  await selected('over6.d1');
  await page.locator('#btnFit').evaluate(b => b.click());
  await map.scrollIntoViewIfNeeded();
  const mobile = await map.boundingBox();
  const mx = mobile.x + mobile.width / 2, my = mobile.y + mobile.height / 2;
  const touch = await page.context().newCDPSession(page);
  await touch.send('Emulation.setTouchEmulationEnabled', {enabled: true, maxTouchPoints: 2});
  const contacts = radius => [{id: 1, x: mx - radius, y: my}, {id: 2, x: mx + radius, y: my}];
  await touch.send('Input.dispatchTouchEvent', {type: 'touchStart', touchPoints: contacts(80)});
  for (const radius of [65, 50, 35, 20]) {
    await touch.send('Input.dispatchTouchEvent', {type: 'touchMove', touchPoints: contacts(radius)});
  }
  await touch.send('Input.dispatchTouchEvent', {type: 'touchEnd', touchPoints: []});
  const tapScale = 0.25 * Math.min(mobile.width / 12, mobile.height / 11);
  const target = [{x: mx - 16 * tapScale, y: my - tapScale}];
  await touch.send('Input.dispatchTouchEvent', {type: 'touchStart', touchPoints: target});
  await touch.send('Input.dispatchTouchEvent', {type: 'touchEnd', touchPoints: []});
  await selected('over6.d1');
  await labelChanges(entryLabel);
  assert.deepEqual(errors, []);
  console.log('Room lock, free floor panning, wheel and touch inspection, and door round trips passed.');
} finally {
  await browser.close();
}
