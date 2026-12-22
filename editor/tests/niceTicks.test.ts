import { describe, expect, it } from "vitest";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { niceAxis, niceStep, type NiceAxis } from "@/canvas/niceTicks";

// The same cases as `hmi-core/src/nice_ticks.rs` (phase B3 of the trend and
// bar chart plan). With HMI_RIGENERA_NICE_TICKS=1 the axes are written again
// from the inputs: look at the diff before the commit.
const path = resolve(__dirname, "../../tests/fixtures/nice-ticks.json");
const fx = JSON.parse(readFileSync(path, "utf8")) as {
  _comment: string;
  steps: [number, number, number][];
  cases: { name: string; input: { lo: number; hi: number; count: number; roundLo: boolean; roundHi: boolean }; axis: NiceAxis }[];
};

describe("nice ticks — the cases of the fixture", () => {
  if (process.env.HMI_RIGENERA_NICE_TICKS === "1") {
    it("writes the axes again", () => {
      fx.steps = fx.steps.map(([rough]) => { const s = niceStep(rough); return [rough, s.step, s.decimals]; });
      for (const k of fx.cases) {
        const i = k.input;
        k.axis = niceAxis(i.lo, i.hi, i.count, i.roundLo, i.roundHi);
      }
      writeFileSync(path, JSON.stringify(fx, null, 1) + "\n");
    });
    return;
  }

  it("the steps", () => {
    for (const [rough, step, decimals] of fx.steps) expect(niceStep(rough), `rough ${rough}`).toEqual({ step, decimals });
  });

  for (const k of fx.cases) {
    it(k.name, () => {
      const i = k.input;
      expect(JSON.parse(JSON.stringify(niceAxis(i.lo, i.hi, i.count, i.roundLo, i.roundHi)))).toEqual(k.axis);
    });
  }

  it("five ticks on 0..100 are 0, 25, 50, 75, 100", () => {
    expect(niceAxis(0, 100, 5, true, true).ticks.map((t) => t.text)).toEqual(["0", "25", "50", "75", "100"]);
    expect(niceStep(0.25)).toEqual({ step: 0.25, decimals: 2 });
  });

  it("explicit ends stay, and only round numbers have a tick", () => {
    const a = niceAxis(-8000, 8000, 5, false, false);
    expect([a.lo, a.hi]).toEqual([-8000, 8000]);
    expect(a.ticks.map((t) => t.text)).toEqual(["-5000", "0", "5000"]);
  });
});
