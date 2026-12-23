// Makes pictures beside the page. The program comes first, compiled; then handfuls to make, answered in turn. The first
// of them is empty: it only gets ready, and says so.
import { initSync, Baker } from "./view.js";

let baker;
onmessage = ({ data }) => {
  if (!baker) {
    initSync({ module: data });
    baker = new Baker();
    return;
  }
  const made = baker.take(data);
  postMessage(made, [made.buffer]);
};
