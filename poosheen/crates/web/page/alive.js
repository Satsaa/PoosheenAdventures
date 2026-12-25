// Whether the picture goes on after something went wrong in a script. `turns` counts what the program does; `look` is
// called for each picture of the screen and answers true once when the program has stopped, false when it goes on.
const PATIENCE = 4000;

export function alive(turns) {
  let from = null;
  let at = 0;
  let waited = 0;
  return {
    doubt() {
      if (from !== null) return;
      from = turns();
      at = Infinity;
      waited = 0;
    },
    look(now) {
      if (from === null) return null;
      if (turns() !== from) {
        from = null;
        return false;
      }
      // A hidden tab has no pictures, so only a little of the time between two of them counts.
      const before = waited;
      waited += Math.max(0, Math.min(now - at, 100));
      at = now;
      return before < PATIENCE && waited >= PATIENCE ? true : null;
    },
  };
}
