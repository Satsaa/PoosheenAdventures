// Makes worlds beside the page, so that the picture never stops. The program comes first, compiled; then a seed.
import { initSync, make } from "./view.js";

let ready = false;
onmessage = ({ data }) => {
  if (!ready) {
    initSync({ module: data });
    ready = true;
    return;
  }
  const bytes = make(data, (word) => postMessage(word));
  postMessage(bytes, [bytes.buffer]);
};
