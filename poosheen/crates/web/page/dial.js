// What the settings of graphics and those of worlds have in common.
export const el = (name, props = {}, ...inside) => {
  const e = Object.assign(document.createElement(name), props);
  e.append(...inside);
  return e;
};

export const svg = (lines) => {
  const make = (name) => document.createElementNS("http://www.w3.org/2000/svg", name);
  const all = make("svg");
  all.setAttribute("viewBox", "0 0 24 24");
  const path = make("path");
  path.setAttribute("d", lines);
  all.append(path);
  return all;
};

/// One setting: its drawing, its name with a few more words, and what it is set with.
export const dial = (icon, name, more, ...hands) => {
  const words = el("span", {}, name);
  if (more) words.append(el("small", { textContent: more }));
  return el("div", { className: "dial" }, svg(icon), words, ...hands);
};

/// Puts a text where one can paste it from. Answers whether that went well.
export const copied = async (text) => {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // A frame may be refused that, but seldom the old way.
    const field = el("textarea", { value: text, className: "unseen" });
    document.body.append(field);
    field.select();
    let done = false;
    try { done = document.execCommand("copy"); } catch { /* Then not. */ }
    field.remove();
    return done;
  }
};
