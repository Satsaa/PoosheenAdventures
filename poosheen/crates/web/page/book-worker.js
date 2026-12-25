// Has the book of a world open beside the page. The program comes first, compiled; then questions, each with a number,
// the name of what `Book` can do and what it needs, answered in turn. A canvas may come as well, for bodies to be drawn on.
import { initSync, Book, Screen } from "./view.js";

let book;
let screen;
const answer = (n, what, of) => {
  let made = null;
  try {
    made = (what === "solid" ? book.solid(screen, ...of) : book[what](...of)) ?? null;
  } catch (e) {
    postMessage([n, null, String(e)]);
    throw e;
  }
  postMessage([n, made], made?.buffer ? [made.buffer] : []);
};
onmessage = ({ data }) => {
  if (!book) {
    initSync({ module: data });
    book = new Book();
    return;
  }
  const [n, what, of] = data;
  if (what !== "screen") return answer(n, what, of);
  Screen.on(of[0]).then((s) => {
    screen = s;
    postMessage([n, s.name()]);
  }, (e) => postMessage([n, null, String(e)]));
};
