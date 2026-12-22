// Makes pictures beside the page. The program comes first, compiled; then orders, answered in turn. An empty answer
// says that it is ready.
import { initSync, Baker } from "./view.js";

let baker;
onmessage = ({ data }) => {
  if (!baker) {
    initSync({ module: data });
    baker = new Baker();
    postMessage(new Uint8Array());
    return;
  }
  const made = baker.take(data);
  if (made) postMessage(made, [made.buffer]);
};
