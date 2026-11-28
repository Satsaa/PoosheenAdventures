// Parity checkpoints. The generator and renderer call `trace` at the end of each stage; it does
// nothing unless a harness (parity/) installs a sink, and the data is only built when one is
// installed. The Rust engine emits the same checkpoints, so the first stage that differs is found.

type Sink = (stage: string, data: unknown) => void;
let sink: Sink | null = null;

/** Install (or remove, with null) the harness's sink. */
export function setTraceSink(s: Sink | null): void {
  sink = s;
}

/** Record a checkpoint. `data` is called only while a sink is installed. */
export function trace(stage: string, data: () => unknown): void {
  if (sink) sink(stage, data());
}
