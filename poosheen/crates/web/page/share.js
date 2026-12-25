// Settings as text: a row in each tab that copies those of the tab, and takes in such a text. What is in it and how it
// is read is the program's business (export.rs).
import { check, written } from "./view.js";
import { copied, el } from "./dial.js";

// Where a page may keep nothing it may save nothing either, and is not told so.
const saves = globalThis.origin !== "null";

/// Fills one row. `wish` is the page's, `recipe()` the text of the world that is chosen and `world()` chooses one.
export function share(to, { wish, recipe, world }) {
  const of = to.dataset.share;
  const said = el("p");
  said.setAttribute("role", "status");
  const box = el("textarea", { rows: 7, spellcheck: false, autocapitalize: "off" });
  const use = el("button", { type: "button", textContent: "Use these", className: "main" });
  const save = el("button", { type: "button", textContent: "Save as a file" });
  const shut = el("button", { type: "button", textContent: "Close" });
  const open = el("div", { className: "open", hidden: true }, said, box, el("div", { className: "hands" }, use, save, shut));
  const copy = el("button", { type: "button", textContent: "Copy settings" });
  const paste = el("button", { type: "button", textContent: "Paste settings" });
  to.className = "share";
  to.append(el("div", { className: "row" }, copy, paste), open);

  let mode = "";
  const show = (now) => {
    mode = now;
    open.hidden = !now;
    copy.setAttribute("aria-expanded", now === "copy");
    paste.setAttribute("aria-expanded", now === "paste");
    use.hidden = now !== "paste";
    save.hidden = now !== "copy" || !saves;
    box.readOnly = now === "copy";
    box.setAttribute("aria-label", now === "copy" ? `Settings of ${of} as text` : "Settings to take in");
    box.placeholder = now === "paste" ? "Paste the text here, or drop a file" : "";
  };
  const say = (...lines) => said.replaceChildren(...lines.flatMap((l, i) => (i ? [el("br"), l] : [l])));

  copy.onclick = async () => {
    const text = written(of, recipe());
    show("copy");
    box.value = text;
    const done = await copied(text);
    box.focus();
    box.select();
    box.scrollTop = 0;
    say(done ? "Copied. Paste it wherever you like." : "This page may not copy by itself. The text is selected: copy it by hand.");
  };
  paste.onclick = () => {
    if (mode === "paste") return show("");
    show("paste");
    box.value = "";
    say("Whatever it does not say stays as it is.");
    box.focus();
  };
  use.onclick = () => {
    const got = JSON.parse(check(box.value, recipe()));
    if (got.drawn) wish("take", box.value);
    if (got.world) world(got.world);
    const next = got.world && of !== "world" ? ["The world is chosen under Make a world, and not made yet."] : [];
    say(`${got.sum}.`, ...next, ...got.remarks);
  };
  save.onclick = () => {
    const url = URL.createObjectURL(new Blob([box.value], { type: "text/plain" }));
    el("a", { href: url, download: `poosheen-${of}.txt` }).click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
  };
  shut.onclick = () => {
    const from = mode === "copy" ? copy : paste;
    show("");
    from.focus();
  };
  open.onkeydown = (e) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    shut.onclick();
  };
  box.ondragover = (e) => { if (mode === "paste") e.preventDefault(); };
  box.ondrop = async (e) => {
    const [file] = e.dataTransfer.files;
    if (mode !== "paste" || !file) return;
    e.preventDefault();
    box.value = await file.slice(0, 100000).text();
  };
  show("");
}
