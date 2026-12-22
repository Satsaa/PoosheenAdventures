// Makes worlds beside the page, so that the picture never stops. The program comes first, compiled; then a seed.
import { initSync, make } from "./view.js";

let ready = false;
// Says that workers can be had here.
postMessage("");
onmessage = ({ data }) => {
  if (!ready) {
    initSync({ module: data });
    ready = true;
    return;
  }
  const bytes = make(data, (word, share) => postMessage([word, share]));
  postMessage(bytes, [bytes.buffer]);
};
