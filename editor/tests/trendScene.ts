/** The calls that make the trend visible now, from the calls a fake 2D context
 *  recorded (plan 2026-12-12, the panel slow on the charts).
 *
 *  The trend draws in two passes. The background pass (on a canvas out of the
 *  page) starts by filling the background at (0, 0). Each reading pass starts
 *  with `drawImage(background, 0, 0, …)` and draws the reading over it. A move
 *  of the pointer runs only a reading pass, so the scene is the last background
 *  pass plus the last reading pass, not everything after the background. */
export function trendScene<C extends { fn: string; args: unknown[] }>(calls: C[]): C[] {
  let base = 0;
  calls.forEach((c, i) => {
    if (c.fn === "fillRect" && c.args[0] === 0 && c.args[1] === 0) base = i;
  });
  const isReadingStart = (c: C) => c.fn === "drawImage" && c.args[1] === 0 && c.args[2] === 0;
  const firstReading = calls.findIndex((c, i) => i > base && isReadingStart(c));
  if (firstReading < 0) return calls.slice(base);
  let lastReading = firstReading;
  calls.forEach((c, i) => {
    if (i > firstReading && isReadingStart(c)) lastReading = i;
  });
  return [...calls.slice(base, firstReading), ...calls.slice(lastReading)];
}
