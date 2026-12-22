/** A setpoint on a tag that nobody has written yet shows «—» and an empty
 *  field, not the 0 that the runtime seeds (collaudo of sws-validator, page
 *  v_p6, 02-12-2026). Twin of LVGL: `mai_ricevuto` in `render_setpoint`. */
import { render } from "@testing-library/react";
import { describe, it, expect } from "vitest";
import "../src/i18n/index";
import { SvgObject } from "../src/canvas/SvgCanvas";
import type { SynopticObject, TagState } from "../src/types";

const sp = {
  id: "sp", type: "setpoint", x: 0, y: 0, width: 268, height: 62,
  tag: "p.sp", unit: "bar", decimals: 1, label: "Pressure",
} as unknown as SynopticObject;

const draw = (state: TagState) => (
  <svg>
    <SvgObject obj={sp} objects={[sp]} tagValues={{ "p.sp": state }} selected={false} isEditMode={false}
      customSymbols={[]} faceplates={[]} />
  </svg>
);

describe("setpoint on a tag never received", () => {
  it("shows «—» and an empty field", () => {
    const { container } = render(draw({ value: 0, quality: "Uncertain", timestamp_ms: 0 } as unknown as TagState));
    expect(container.textContent).toContain("—");
    expect(container.textContent).not.toContain("0.0 bar");
    expect((container.querySelector("input") as HTMLInputElement).value).toBe("");
  });

  it("shows the value once the tag is written", () => {
    const { container } = render(draw({ value: 5, quality: "Good", timestamp_ms: 1 } as unknown as TagState));
    expect(container.textContent).toContain("5.0 bar");
    expect((container.querySelector("input") as HTMLInputElement).value).toBe("5");
  });
});
