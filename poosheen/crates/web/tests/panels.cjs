// Opens every panel of the built page as on a phone, and says what does not hold:
//   PW=<folder of playwright-core> CH=<chrome> node crates/web/tests/panels.cjs target/web [port]
const { chromium } = require(process.env.PW);
const [fs, http, path] = ["fs", "http", "path"].map(require);
const [root, port = 8499] = process.argv.slice(2);
const TYPES = { html: "text/html", js: "text/javascript", css: "text/css", wasm: "application/wasm" };

// Files that do not come for now.
const missing = new Set();
const server = http.createServer((ask, to) => {
  const name = path.normalize(ask.url.split("?")[0]).slice(1) || "index.html";
  fs.readFile(path.join(root, name), (wrong, bytes) => {
    if (wrong || missing.has(path.basename(name))) return to.writeHead(503).end();
    to.writeHead(200, { "content-type": TYPES[name.split(".").pop()] ?? "application/octet-stream" }).end(bytes);
  });
});

let faults = 0;
const holds = (what, yes) => {
  if (!yes) faults++;
  console.log(yes ? "ok   " : "FAULT", what);
};

(async () => {
  await new Promise((done) => server.listen(port, "127.0.0.1", done));
  const browser = await chromium.launch({
    executablePath: process.env.CH,
    args: ["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
  });
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const p = await context.newPage();
  p.setDefaultTimeout(60000);
  const is = (test, ...of) => p.waitForFunction(test, of, { timeout: 8000 }).then(() => true, () => false);
  const at = (where) => is(([w]) => !!document.activeElement.closest(w), where);

  // Before there is a world.
  await p.goto(`http://127.0.0.1:${port}/`);
  const thrown = [];
  p.on("pageerror", (e) => thrown.push(e.message));
  await p.waitForFunction(() => document.getElementById("notes").onclick);
  await p.evaluate(() => document.getElementById("notes").click());
  holds("a button does no harm before the program is there", !thrown.length);
  await p.waitForFunction(() => document.getElementById("graph").onclick && document.getElementById("book-open").onclick);
  await p.tap("#graph");
  holds("the graph says that there is no world yet", await is(() => /still being made/.test(document.getElementById("notice")?.innerText)));
  missing.add("book.css");
  await p.tap("#book-open");
  const bar = () => is(() => /encyclopedia/.test(document.querySelector("#failed.bar:not([hidden])")?.innerText));
  holds("a part that does not load is told of, and the page lives on", await bar());
  missing.clear();
  await p.reload();
  await p.waitForFunction(() => document.getElementById("book-open").onclick);
  await p.tap("#book-open");
  holds("the encyclopedia says that it waits for the world", await is(() => /still being made/.test(document.querySelector("#book .none")?.innerText)));
  missing.add("book-worker.js");
  await p.reload();
  await p.waitForFunction(() => document.getElementById("book-open").onclick);
  await p.tap("#book-open");
  holds("the encyclopedia says that it stopped", await bar());
  missing.clear();
  await p.tap("#dismiss");
  await p.tap("#book-open");
  await p.waitForSelector("#book [role=option]", { timeout: 120000 });
  holds("and opens again when asked to", await p.isHidden("#book .none"));

  // The encyclopedia.
  await p.tap('#book nav [data-kind="creature"]');
  await p.tap("#book [role=option]");
  await p.waitForSelector('#book [title="Turn left"]');
  holds("a page has the keys once it is open", await at("#book article"));
  await p.focus('#book [title="Turn left"]');
  const made = await p.evaluateHandle(() => document.activeElement);
  await p.keyboard.press("Enter");
  await p.waitForFunction((b) => !b.isConnected, made).catch(() => {});
  holds("a button of the stage keeps the keys", await is(() => document.activeElement.title === "Turn left"));
  await p.keyboard.press("Escape");
  holds("Escape goes back to the list", await is(() => !document.querySelector("#book.reading") && document.querySelector("#book").open));
  await p.click("#book [title=Close]");

  // The sheet and the card.
  await p.focus("#look");
  await p.keyboard.press("Enter");
  await p.waitForSelector("#singles .choices button");
  const small = await p.evaluate(() => [...document.querySelectorAll("header button, #sheet button:not(#more), #sheet input")]
    .filter((b) => b.checkVisibility()).map((b) => b.getBoundingClientRect()).filter((r) => r.width < 39.5 || r.height < 39.5).length);
  holds("all in the sheet is large enough for a finger", small === 0);
  await p.keyboard.press("Escape");
  holds("Escape shuts the sheet", await is(() => !document.querySelector("#sheet.open")));
  holds("and goes back to what opened it", await at("#look"));
  holds("the open sheet does not lie on the card", await p.evaluate(() => {
    const [card, sheet] = ["card", "sheet"].map((id) => document.getElementById(id));
    card.hidden = false;
    sheet.classList.add("open");
    const seen = card.checkVisibility();
    card.hidden = true;
    sheet.classList.remove("open");
    return !seen;
  }));

  holds("the picture of what something holds is beside its name", await p.evaluate(() => {
    const [card, list] = [document.getElementById("card"), document.querySelector("#card ol")];
    const was = [card.hidden, document.getElementById("holds").hidden];
    card.hidden = document.getElementById("holds").hidden = false;
    list.innerHTML = "<li><button><span><canvas width=18 height=18></canvas></span><b>Odd trinket</b><small>Treasure</small></button></li>";
    const [row, pic, name] = ["button", "canvas", "b"].map((n) => list.querySelector(n).getBoundingClientRect());
    list.replaceChildren();
    [card.hidden, document.getElementById("holds").hidden] = was;
    return pic.width === 18 && pic.left >= row.left && pic.right <= name.left && pic.top >= row.top && pic.bottom <= row.bottom;
  }));

  // The graph.
  await p.tap("#graph");
  await p.waitForSelector("#net-hand button");
  holds("nothing beneath the graph can be reached", await p.evaluate(() => document.querySelector("header").inert));
  await p.focus("#net-hand button");
  await p.keyboard.press("Enter");
  await p.waitForSelector("#net-side");
  holds("a chip keeps the keys", await at("#net-hand button"));
  await p.keyboard.press("Escape");
  holds("Escape shuts what the graph tells", await p.waitForSelector("#net-side", { state: "hidden", timeout: 3000 }).then(() => true, () => false));
  await p.keyboard.press("Escape");
  holds("and then the graph", await is(() => document.getElementById("net").hidden && !document.querySelector("header").inert));

  // Notes.
  await p.waitForFunction(() => !document.getElementById("notes").disabled);
  await p.tap("#notes");
  holds("notes open their panel", await is(() => !document.getElementById("noting").hidden));
  holds("which stays in the window", await p.evaluate(() => {
    const r = document.getElementById("noting").getBoundingClientRect();
    return r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight && document.documentElement.scrollWidth <= innerWidth;
  }));
  const save = "#noting .hands .main";
  holds("nothing picked is nothing to save", await p.isDisabled(save));
  await p.touchscreen.tap(195, 260);
  holds("a tap picks", await is(() => document.querySelectorAll("#noting > ul > li").length === 1));
  holds("and does nothing else", await p.isHidden("#card"));
  await p.tap("#noting .tags button");
  await p.fill("#noting textarea", 'Odd "hay" <b>');
  await p.tap(save);
  const kept = () => JSON.parse(localStorage.getItem("poosheen.notes.1") ?? "[]");
  holds("it is kept with where it was seen", await is(() => {
    const [n] = JSON.parse(localStorage.getItem("poosheen.notes.1") ?? "[]");
    return n?.text.startsWith("spot: area ") && n.text.includes("\nlook: ") && n.text.includes("\n- ") && n.words === 'Odd "hay" <b>' && n.tags.length === 1 && n.names.length === 1;
  }));
  await p.getByRole("button", { name: "Mark an area" }).tap();
  await p.mouse.move(60, 160);
  await p.mouse.down();
  await p.mouse.move(200, 300, { steps: 4 });
  await p.mouse.up();
  holds("a drawn area is picked", await is(() => document.querySelectorAll("#noting > ul > li").length === 1));
  await p.tap(save);
  await is(() => document.querySelectorAll("#noting ol > li").length === 2);
  holds("as a box", / box |^- box /m.test((await p.evaluate(kept))[1]?.text));
  await p.tap("#noting ol li button");
  holds("a saved note shows again what it picked", await is(() => document.querySelectorAll("#noting > ul > li").length === 1));
  await p.getByRole("button", { name: "Copy for Claude" }).tap();
  holds("all notes are one text", await is(() => /^poosheen notes[^]*\nnote 1: [^]*\nnote 2: /.test(document.querySelector("#noting .saved textarea").value)));
  await p.reload();
  await p.waitForFunction(() => document.getElementById("notes").onclick);
  holds("and are there after a reload", (await p.evaluate(kept)).length === 2);

  // The atlas.
  const act = (...of) => p.evaluate(async (of) => (await import(new URL("view.js", document.querySelector("script[src]").src))).act(...of), of);
  const told = () => p.evaluate(async () => JSON.parse((await import(new URL("view.js", document.querySelector("script[src]").src))).state() || "{}")).catch(() => ({}));
  const comes = async (test) => {
    for (let i = 0; i < 100; i++) {
      if (test(await told())) return true;
      await p.waitForTimeout(200);
    }
    return false;
  };
  await comes((s) => s.time);
  await p.keyboard.press("Escape");
  await act("set", "debug=atlas");
  holds("the atlas has a panel", await is(() => !document.getElementById("sheets").hidden));
  holds("which stays in the window", await p.evaluate(() => {
    const r = document.getElementById("sheets").getBoundingClientRect();
    return r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight && document.documentElement.scrollWidth <= innerWidth;
  }));
  holds("and is large enough for a finger", await p.evaluate(() => [...document.querySelectorAll("#sheets button, #sheets select")]
    .filter((b) => b.checkVisibility()).map((b) => b.getBoundingClientRect()).every((r) => r.width >= 39.5 && r.height >= 39.5)));
  holds("there are pictures on its pages", await comes((s) => s.sheets?.pictures > 0));
  const first = await told();
  await p.getByRole("button", { name: "Larger" }).tap();
  holds("the atlas gets larger", await comes((s) => s.sheets?.zoom > first.sheets.zoom));
  await p.mouse.move(195, 200);
  await p.mouse.wheel(0, -300);
  await p.waitForTimeout(600);
  const second = await told();
  holds("and the game does not", second.zoom === first.zoom);
  await p.locator("#sheets .pages button").nth(1).tap();
  holds("a page is shown alone", await comes((s) => s.sheets?.page === 0));
  await p.getByRole("button", { name: "Fit" }).tap();
  holds("and fits the window", await comes((s) => s.sheets?.fits));
  await p.selectOption("#sheets select", "2");
  holds("another layer is shown", await comes((s) => s.sheets?.layer === 2));
  // The first picture lies in the first corner of the page: tap from there on.
  for (let y = 70; y < 420 && !(await told()).sheets.picked; y += 14) {
    for (const x of [30, 90, 150]) await p.touchscreen.tap(x, y);
    await p.waitForTimeout(150);
  }
  holds("a tap says what a picture is", await is(() => document.querySelector("#sheets .picked b")?.checkVisibility() && document.querySelector("#sheets .picked b").textContent));
  await p.locator("#sheets").getByRole("button", { name: "Close" }).tap();
  holds("Close goes back to the world", await is(() => document.getElementById("sheets").hidden));

  await browser.close();
  console.log(faults ? `${faults} faults` : "all holds");
  process.exit(faults ? 1 : 0);
})().catch((e) => {
  console.log("FAULT", e.message);
  process.exit(1);
});
