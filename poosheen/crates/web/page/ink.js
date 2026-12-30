import { el } from "./dial.js";

export const plain = (line) => line?.text ?? line ?? "";

// Marks and page boundaries count UTF-16 units in the original line, just like slice.
export function ink(line, start = 0, end = plain(line).length) {
  const text = plain(line);
  if (!line?.marks) return text.slice(start, end);
  const part = document.createDocumentFragment();
  for (const [from, to] of line.marks) {
    const left = Math.max(start, from);
    const right = Math.min(end, to);
    if (left >= right) continue;
    if (left > start) part.append(text.slice(start, left));
    part.append(el("mark", {}, text.slice(left, right)));
    start = right;
  }
  if (start < end) part.append(text.slice(start, end));
  return part;
}

export const quote = (line) => el("li", {}, "“", ink(line), "”");
