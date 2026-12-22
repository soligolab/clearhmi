/** The writable cell of the table (11-12-2026, PowerCycleBench on a PLX800):
 *  the box keeps the dark colours of the table also when the app theme is
 *  light, and an empty string shows an empty box, not «0». */
import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import "../src/i18n/index";
import { SvgCanvas } from "@/canvas/SvgCanvas";
import type { SynopticObject, TagState } from "@/types";

const good = (value: unknown): TagState => ({ value, quality: "Good", timestamp_ms: 1_000 }) as TagState;
const table = [{
  id: "tab", type: "table", x: 0, y: 0, width: 300, height: 120,
  table_rows: [{ tag: "ip", label: "IP", writable: true }], table_columns: ["value"],
}] as SynopticObject[];
const box = (c: HTMLElement) => c.querySelector("[data-table-input]") as HTMLInputElement;

describe("the writable cell of the table", () => {
  it("has a dark box that does not follow the app theme", () => {
    const { container } = render(<SvgCanvas objects={table} tagValues={{ ip: good("10.0.60.5") }} />);
    const input = box(container);
    expect(input.style.background).not.toContain("var(");
    expect(input.style.border).not.toContain("var(");
    expect(input.value).toBe("10.0.60.5");
  });

  it("shows an empty string as an empty box", () => {
    const { container } = render(<SvgCanvas objects={table} tagValues={{ ip: good("") }} />);
    expect(box(container).value).toBe("");
  });
});
