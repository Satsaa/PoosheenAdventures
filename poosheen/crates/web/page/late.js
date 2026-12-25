// What the parts of the page need that are only fetched when somebody opens them.

/// Fetches one more sheet of styles. Fails where it does not come.
export const style = (name) => new Promise((done, fail) => {
  const link = document.createElement("link");
  link.rel = "stylesheet";
  link.href = new URL(name, import.meta.url).href;
  // The page itself stands without it; see index.html.
  link.dataset.late = "";
  link.onload = done;
  link.onerror = () => {
    link.remove();
    fail(new Error(`${name} did not load`));
  };
  document.head.append(link);
});

/// Says for a while why something that was asked for does not come.
let gone;
export const tell = (words) => {
  const notice = document.getElementById("notice");
  notice.textContent = words;
  notice.hidden = false;
  clearTimeout(gone);
  gone = setTimeout(() => { notice.hidden = true; }, 6000);
};
