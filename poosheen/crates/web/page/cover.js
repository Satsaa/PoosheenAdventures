// When the cover over a place that nobody has seen yet may go. Only time in which pictures are made counts: a hidden tab
// makes none.
const STUCK = 20000;
const LONGEST = 180000;

export function cover(now) {
  let at = now;
  let took = 0;
  let idle = 0;
  let left = Infinity;
  const c = {
    most: 0,
    // Whether it may go, with so many pictures still missing.
    done(waiting, now) {
      const step = Math.min(now - at, 1000);
      at = now;
      took += step;
      // Something was done if fewer are missing, or if more came to be known of.
      idle = waiting === left ? idle + step : 0;
      left = waiting;
      c.most = Math.max(c.most, waiting);
      // Nothing missing right at the beginning may only mean that nothing was asked for yet.
      const whole = waiting === 0 && (c.most > 0 || took > 500);
      return whole || idle > STUCK || took > LONGEST;
    },
  };
  return c;
}
