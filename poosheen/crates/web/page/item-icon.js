// Share the encyclopedia's worker. Repeated slots and redraws can await the same picture.
let getBook;
export function itemArt(source) {
  getBook = source;
}

const pictures = new Map();
const waiting = new Map();
let queued = false;
let loading = false;
let source;

function draw(canvas, data) {
  source ??= document.createElement("canvas");
  source.width = data.width;
  source.height = data.height;
  source.getContext("2d").putImageData(data, 0, 0);
  // Keep the transparent outline sharp, including when CSS blacks out an unknown item.
  const side = canvas.width;
  const fit = side / Math.max(data.width, data.height);
  const scale = Math.floor(fit) || fit;
  const w = Math.max(1, Math.round(data.width * scale));
  const h = Math.max(1, Math.round(data.height * scale));
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(source, Math.floor((side - w) / 2), Math.floor((side - h) / 2), w, h);
}

// Wait for the caller to attach the new page. Drop old slots even while the worker is busy.
function schedule() {
  if (queued) return;
  queued = true;
  queueMicrotask(() => {
    queued = false;
    // The selected item's large portrait goes first, even with a full pack.
    let first, largest = 0;
    for (const [id, slots] of waiting) {
      for (const c of slots) {
        if (!c.isConnected || c.closest("dialog:not([open])")) slots.delete(c);
        else if (c.width > largest) {
          first = id;
          largest = c.width;
        }
      }
      if (!slots.size) waiting.delete(id);
    }
    if (!loading && first) next(first);
  });
}

// Only one request reaches the book at a time, even when paging through a long catalogue.
async function next(id) {
  loading = true;
  const slots = waiting.get(id);
  const still = () => waiting.get(id) === slots;
  try {
    const book = await getBook();
    const data = await book.item(id, still);
    if (!data || !still()) return;
    pictures.set(id, data);
    if (pictures.size > 96) pictures.delete(pictures.keys().next().value);
    for (const canvas of slots) draw(canvas, data);
  } catch {
    // A later draw may have a new worker.
  } finally {
    if (still()) waiting.delete(id);
    loading = false;
    if (waiting.size) schedule();
  }
}

function request(id, canvas) {
  if (!waiting.has(id)) waiting.set(id, new Set());
  waiting.get(id).add(canvas);
  schedule();
}

// The Guide and the pack can be open while the viewer adjusts its graphics.
export function redrawItems() {
  pictures.clear();
  waiting.clear();
  for (const canvas of document.querySelectorAll("canvas[data-item-art]")) {
    canvas.getContext("2d").clearRect(0, 0, canvas.width, canvas.height);
    request(canvas.dataset.itemArt, canvas);
  }
}

export function itemIcon(id, size) {
  const canvas = document.createElement("canvas");
  const side = Math.round(size * (devicePixelRatio || 1));
  canvas.width = canvas.height = side;
  canvas.style.width = canvas.style.height = `${size}px`;
  canvas.style.imageRendering = "pixelated";
  canvas.setAttribute("aria-hidden", "true");
  canvas.dataset.itemArt = id;

  const picture = pictures.get(id);
  if (picture) {
    pictures.delete(id);
    pictures.set(id, picture);
    draw(canvas, picture);
  } else request(id, canvas);
  return canvas;
}
