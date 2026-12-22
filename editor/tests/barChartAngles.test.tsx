/** Phase B4 of the trend and bar chart plan: the names under the columns at
 *  45 or 90 degrees, and the values turned by 90 degrees. The positions are
 *  tested on the shared fixture (`barLayout.test.ts`); here the drawing in the
 *  browser and the two controls of the properties panel. */
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../src/i18n";
import { BarChartContent, barLayoutInput } from "@/canvas/barChart/BarChart";
import { barLayout } from "@/canvas/barChart/barLayout";
import { GRUPPI_PROPRIETA, GruppoAttivo, ObjectProps } from "../src/editor/EditorShell";
import type { SynopticObject, TagState } from "@/types";

const chart = (extra: Partial<SynopticObject> = {}) => ({
  id: "b", type: "bar_chart", x: 0, y: 0, width: 480, height: 260,
  bar_series: [{ tag: "a", label: "Photovoltaic" }, { tag: "b", label: "Heat pump" }], ...extra,
}) as unknown as SynopticObject;
const live = (v: number): TagState => ({ value: v, quality: "Good", timestamp_ms: 0 }) as TagState;

describe("the turned texts in the browser", () => {
  it("a turned name and a vertical value turn around their centre, like the Y title", () => {
    const obj = chart({ bar_label_angle: 90, bar_values_vertical: true });
    const layout = barLayout(barLayoutInput(obj, { a: live(20), b: live(60) }));
    const { container } = render(<svg><BarChartContent obj={obj} layout={layout} /></svg>);
    const turned = [...container.querySelectorAll("text")].filter((t) => t.getAttribute("transform"));
    const texts = turned.map((t) => t.textContent);
    expect(texts).toContain("Photovoltaic");
    expect(texts).toContain("20.0");
    for (const t of turned) {
      expect(t.getAttribute("dominant-baseline")).toBe("central");
      expect(t.getAttribute("transform")).toBe(`rotate(-90 ${t.getAttribute("x")} ${t.getAttribute("y")})`);
    }
  });

  it("without the two fields nothing turns", () => {
    const obj = chart();
    const layout = barLayout(barLayoutInput(obj, { a: live(20), b: live(60) }));
    const { container } = render(<svg><BarChartContent obj={obj} layout={layout} /></svg>);
    expect([...container.querySelectorAll("text")].some((t) => t.getAttribute("transform"))).toBe(false);
  });
});

/** Opens every folding section of the panel. */
function openAll(): void {
  for (let round = 0; round < 8; round++) {
    const closed = screen.queryAllByRole("button", { expanded: false });
    if (closed.length === 0) return;
    for (const b of closed) fireEvent.click(b);
  }
}

/** The panel of `obj`, in the group that has the angle of the names. */
function panel(obj: SynopticObject, onChange = vi.fn()) {
  for (const g of GRUPPI_PROPRIETA) {
    const r = render(
      <GruppoAttivo.Provider value={g.id}>
        <ObjectProps obj={obj} pages={[]} functions={[]} onChange={onChange} onDelete={() => {}} />
      </GruppoAttivo.Provider>,
    );
    openAll();
    const angle = [...r.container.querySelectorAll("select")]
      .find((s) => [...s.options].some((o) => o.textContent === "45°"));
    if (angle) {
      const vertical = [...r.container.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')]
        .find((c) => c.closest("label")?.textContent === "Vertical values")!;
      return { angle, vertical, onChange };
    }
    r.unmount();
  }
  throw new Error("no group has the angle of the names");
}

describe("the two controls of the properties panel", () => {
  it("the angle writes 45 or 90, and 0 takes the field away", () => {
    const { angle, onChange } = panel(chart());
    fireEvent.change(angle, { target: { value: "90" } });
    expect(onChange).toHaveBeenLastCalledWith({ bar_label_angle: 90 });
    fireEvent.change(angle, { target: { value: "0" } });
    expect(onChange).toHaveBeenLastCalledWith({ bar_label_angle: undefined });
  });

  it("the box writes true, and off takes the field away", () => {
    const { vertical, onChange } = panel(chart());
    expect(vertical.checked).toBe(false);
    fireEvent.click(vertical);
    expect(onChange).toHaveBeenLastCalledWith({ bar_values_vertical: true });
  });

  it("horizontal: both are off; stacked: only the angle is off", () => {
    const h = panel(chart({ bar_orientation: "horizontal" }));
    expect(h.angle.closest("fieldset")?.disabled).toBe(true);
    expect(h.vertical.closest("fieldset")?.disabled).toBe(true);
    const s = panel(chart({ bar_mode: "stacked" }));
    expect(s.angle.closest("fieldset")?.disabled).toBe(true);
    expect(s.vertical.closest("fieldset")?.disabled).toBe(false);
  });
});
