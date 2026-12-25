// node --test crates/web/tests/pixels.test.mjs

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (name) => readFileSync(new URL(`../page/${name}`, import.meta.url), "utf8");
const { whole } = await import(`data:text/javascript,${encodeURIComponent(read("pixels.js"))}`);
// As the encyclopedia has it.
const body = read("book.js").match(/^function paint\([^]*?^}/m)[0];

test("every pixel of a picture is as large as the next", () => {
  for (const dots of [1, 1.1, 1.25, 1.5, 1.75, 2, 2.625, 3]) {
    const paint = new Function("whole", "devicePixelRatio", `return ${body}`)(whole, dots);
    for (let side = 1; side <= 200; side++) {
      for (const [box, most] of [[48, 3 * dots], [600, 8 * dots]]) {
        const canvas = { style: {}, getContext: () => ({ putImageData() {} }) };
        paint(canvas, { w: side, h: side }, box, box, most);
        const times = parseFloat(canvas.style.width) * dots / side;
        assert.ok(times > 0.99 && Math.abs(times - Math.round(times)) < 1e-6, `${side} at ${dots}: ${times}`);
      }
    }
  }
});
