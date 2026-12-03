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
  await page.addInitScript(() => {
    localStorage.setItem('poosheen-worldgen-graphics', JSON.stringify({
      integerZoom: false, spriteResolution: 32, pins: false, labels: false
    }));
  });
  await page.goto(pathToFileURL(resolve(file)).href + '#poosheen');
  await page.waitForFunction(() => window.poosheenRust?.probe?.()[0] > 0, null, {timeout: 120000});
  await page.getByRole('tab', {name: 'Hierarchy', exact: true}).click();
  const map = page.locator('#map');
  const current = page.locator('#dimTabs [data-room][aria-selected=true]');
  const selected = id => page.waitForFunction(id =>
    document.querySelector('#dimTabs [data-room][aria-selected=true]')?.dataset.dim === id, id);
  async function visit(place, location, dimension) {
    const node = page.locator('.pa-tname').filter({hasText: place}).filter({has: page.locator('.pa-tsub', {hasText: 'dungeon'})}).first();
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
    // At room-fit there is no more floor to pan into or zoom out to reveal.
    await page.mouse.move(cx, cy);
    await page.mouse.wheel(0, 1200);
    await page.mouse.down();
    await page.mouse.move(cx - 110, cy + 90, {steps: 3});
    await page.mouse.up();
    await map.click({position: {x: box.width / 2 + (x + .5 - width / 2) * scale,
      y: box.height / 2 + (y + .4 - height / 2) * scale}});
    await page.getByRole('button', {name: action, exact: true}).click();
    await selected(destination);
    assert.equal(await current.count(), 1);
    assert.equal(await page.locator('#dimTabs [data-room]').count(), 1);
  }
  await visit('Temple of Naps', 'over6.d1.r22', 'over6.d1');
  await door(12, 11, 1, 4, 'Go through', 'over6.d1.r21');
  await door(16, 9, 14, 4, 'Go through', 'over6.d1');
  await visit('Catacomb of Crumbs', 'over10.d4.r12', 'over10.d4.r12');
  await door(12, 12, 1, 6, 'Go downstairs', 'over10.d4.f1');
  assert.equal(await current.textContent(), 'B1');
  await door(12, 12, 1, 6, 'Go upstairs', 'over10.d4.r12');
  assert.equal(await current.textContent(), '1F');
  assert.deepEqual(errors, []);
  console.log('Dungeon camera, same-floor doors, downstairs and upstairs passed.');
} finally {
  await browser.close();
}
