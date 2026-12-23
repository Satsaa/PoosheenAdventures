// Makes worlds beside the page, so that the picture never stops. The program comes first, compiled, perhaps long before
// anybody knows which world is wanted, and perhaps twice; then a seed.
import { initSync, make, warm } from "./view.js";

let ready = false;
// Says that workers can be had here.
postMessage("");
onmessage = ({ data }) => {
  if (typeof data !== "string") {
    if (!ready) initSync({ module: data });
    ready = true;
    warm();
    return;
  }
  const bytes = make(data, (word, share) => postMessage([word, share]));
  postMessage(bytes, [bytes.buffer]);
};
