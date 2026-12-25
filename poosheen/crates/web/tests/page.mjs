import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

// Node may take the page's files for another kind of script, so they are handed over as what they are.
const address = async (name) => {
  const text = await readFile(new URL(`../page/${name}`, import.meta.url), "utf8");
  let whole = text.replaceAll("import.meta.url", '"http://localhost/"');
  for (const [said, other] of text.matchAll(/^import .* from "\.\/(.+)";$/gm)) {
    whole = whole.replace(said, said.replace(`./${other}`, await address(other)));
  }
  return `data:text/javascript;base64,${Buffer.from(whole).toString("base64")}`;
};
const load = async (name) => import(await address(name));
const { cover } = await load("cover.js");
const { alive } = await load("alive.js");

test("a cover stays while a hidden tab makes no pictures", () => {
  const c = cover(0);
  assert.equal(c.done(9, 16), false);
  assert.equal(c.done(9, 3600000), false);
  assert.equal(c.done(9, 3600016), false);
  assert.equal(c.done(0, 3600032), true);
});

test("a cover goes when nothing more comes", () => {
  const c = cover(0);
  let now = 0;
  while (!c.done(9, now) && now < 1e6) now += 100;
  assert.ok(now >= 20000 && now < 21000, `${now}`);
});

test("nothing missing at the very beginning means nothing", () => {
  const c = cover(0);
  assert.equal(c.done(0, 16), false);
  assert.equal(c.done(0, 516), true);
});

test("a stray error is no end of the picture", () => {
  let n = 0;
  const life = alive(() => n);
  assert.equal(life.look(0), null);
  life.doubt();
  assert.equal(life.look(10), null);
  n++;
  assert.equal(life.look(20), false);
  assert.equal(life.look(30), null);
});

test("a program that stopped is told of once", () => {
  const life = alive(() => 7);
  life.doubt();
  // An hour in a hidden tab proves nothing.
  assert.equal(life.look(0), null);
  assert.equal(life.look(3600000), null);
  let told = 0;
  for (let i = 1; i < 1000; i++) {
    life.doubt();
    if (life.look(3600000 + i * 16)) told++;
  }
  assert.equal(told, 1);
});

// As much of a browser as the book needs to be opened.
function element() {
  const e = {
    style: {}, dataset: {}, value: "", open: false, removed: false,
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false },
    append() {}, replaceChildren() {}, setAttribute() {}, addEventListener() {}, focus() {},
    querySelector: () => null, querySelectorAll: () => [],
    showModal() { e.open = true; },
    close() { e.open = false; },
    remove() { e.removed = true; },
  };
  return e;
}

test("a book whose worker dies says so and closes", async () => {
  const made = [];
  const create = (tag) => {
    const e = element();
    made.push([tag, e]);
    return e;
  };
  globalThis.matchMedia = () => ({ matches: false, addEventListener() {} });
  globalThis.addEventListener ??= () => {};
  globalThis.ResizeObserver = class { observe() {} };
  globalThis.document = {
    createElement: create,
    createElementNS: (_, tag) => create(tag),
    head: { append: (style) => style.onload() },
    body: element(),
    addEventListener() {},
  };
  const { make } = await load("book.js");
  let ended = false;
  const worker = { postMessage() {}, terminate() { ended = true; } };
  const told = [];
  const book = await make({
    hire: () => worker,
    program: null,
    made: () => 1,
    time: () => 0,
    world: () => new Uint8Array(),
    wish() {},
    broke: (e) => told.push(e.message),
  });
  const opened = book.open("");
  worker.onerror({ message: "out of memory", preventDefault() {} });
  await assert.rejects(opened, /out of memory/);
  assert.deepEqual(told, ["out of memory"]);
  book.end();
  const [, dialog] = made.find(([tag]) => tag === "dialog");
  assert.ok(ended && dialog.removed && !dialog.open);
});
