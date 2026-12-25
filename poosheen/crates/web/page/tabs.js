// What the sheet shows below its first row: one tab at a time, each with a button in the header.
const $ = (id) => document.getElementById(id);

// By the button, what it opens.
const TABS = { places: "around", look: "graphics", create: "making-of" };

/// `open` opens and shuts the sheet. Answers with what has to hear whether it is open.
export function tabs(open) {
  let at = "places";
  let isOpen = false;
  const mark = (yes) => {
    isOpen = yes;
    for (const id in TABS) {
      $(id).setAttribute("aria-pressed", isOpen && id === at);
      $(TABS[id]).hidden = id !== at;
      $(id).toggleAttribute("data-last", id === at);
    }
  };
  for (const id in TABS) {
    $(id).onclick = () => {
      const there = isOpen && at === id;
      at = id;
      open(!there);
      if (there) return;
      if (id === "places") $("sorts").scrollIntoView({ block: "start" });
      else $("rest").scrollTop = 0;
    };
  }
  mark(false);
  return mark;
}
