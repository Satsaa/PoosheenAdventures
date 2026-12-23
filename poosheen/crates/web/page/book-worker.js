// Has the book of a world open beside the page. The program comes first, compiled; then questions, each with a number,
// the name of what `Book` can do and what it needs, answered in turn.
import { initSync, Book } from "./view.js";

let book;
onmessage = ({ data }) => {
  if (!book) {
    initSync({ module: data });
    book = new Book();
    return;
  }
  const [n, what, of] = data;
  let made = null;
  try {
    made = book[what](...of) ?? null;
  } catch (e) {
    postMessage([n, null, String(e)]);
    throw e;
  }
  postMessage([n, made], made?.buffer ? [made.buffer] : []);
};
