// Makes worlds beside the page, so that the picture never stops.
import init, { make } from "./view.js";

const ready = init();
onmessage = async ({ data }) => {
  await ready;
  const bytes = make(data, (word) => postMessage(word));
  postMessage(bytes, [bytes.buffer]);
};
