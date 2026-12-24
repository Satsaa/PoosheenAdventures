// How workers are to be had: from their own files, or, in a frame that counts as nobody's, from a copy of them. Where
// nothing works there is no answer, and the page does everything by itself.

const FILES = ["worker.js", "bake.js", "keep.js", "book-worker.js"];

const own = async () => (name) => new Worker(new URL(name, import.meta.url), { type: "module" });

// Such a frame may not begin modules from copies, though it may begin plain scripts. So program and worker are put
// together, without the words that only modules know.
async function plain() {
  const text = async (name) => (await fetch(new URL(name, import.meta.url))).text();
  const program = (await text("view.js"))
    .replace(/^export \{.*$/gm, "")
    .replace(/^export (?:default )?/gm, "")
    .replaceAll("import.meta.url", '""');
  const all = await Promise.all(FILES.map(text));
  return all.map((code) => `"use strict";\n${program}\n${code.replace(/^import .*$/m, "")}`);
}
const from = (urls) => (name) => new Worker(urls[FILES.indexOf(name)]);
const asBlobs = async () =>
  from((await plain()).map((code) => URL.createObjectURL(new Blob([code], { type: "text/javascript" }))));
// Where not even that is allowed.
const asData = async () => from((await plain()).map((code) => `data:text/javascript,${encodeURIComponent(code)}`));

const works = (hire) => new Promise((done) => {
  const w = hire(FILES[0]);
  const late = setTimeout(() => end(false), 5000);
  const end = (yes) => {
    clearTimeout(late);
    w.onmessage = w.onerror = null;
    if (!yes) w.terminate();
    done(yes ? w : null);
  };
  w.onmessage = () => end(true);
  w.onerror = (e) => { e.preventDefault(); end(false); };
});

export async function workers(compiled) {
  for (const way of [own, asBlobs, asData]) {
    try {
      const hire = await way();
      let first = await works(hire);
      if (!first) continue;
      // The one that was tried makes the first world, and gets ready for it meanwhile.
      first.postMessage(await compiled);
      return (name) => {
        const w = name === FILES[0] && first ? first : hire(name);
        if (w === first) first = null;
        // Whoever hired it hears of its end and goes on without it. Unheld, the page would take it for its own.
        w.addEventListener("error", (e) => e.preventDefault());
        return w;
      };
    } catch {
      // Not this way.
    }
  }
}
