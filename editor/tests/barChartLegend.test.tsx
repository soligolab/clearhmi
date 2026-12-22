/** Phase B5 of the trend and bar chart plan: the legend. The positions are
 *  tested on the shared fixture (`barLayout.test.ts`); here the tap on an
 *  entry in the browser and the controls of the properties panel. */
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../src/i18n";
import { BAR_COLORS, BarChart } from "@/canvas/barChart/BarChart";
import { GRUPPI_PROPRIETA, GruppoAttivo, ObjectProps } from "../src/editor/EditorShell";
import type { SynopticObject, TagState } from "@/types";

const chart = (extra: Partial<SynopticObject> = {}) => ({
  id: "b", type: "bar_chart", x: 0, y: 0, width: 480, height: 260, bar_show_legend: true,
  bar_series: [
    { tag: "a", label: "House", color: "#ff0000" },
    { tag: "b", label: "Car", color: "#00ff00" },
  ], ...extra,
}) as unknown as SynopticObject;
const live = (v: number): TagState => ({ value: v, quality: "Good", timestamp_ms: 0 }) as TagState;
const values = { a: live(40), b: live(60) };

/** The bar of a series: the rect with its colour, not the legend swatch (rx 1). */
const bar = (c: HTMLElement, color: string) =>
  [...c.querySelectorAll("rect")].find((r) => r.getAttribute("fill") === color && r.getAttribute("rx") !== "1");

describe("a tap on the legend", () => {
  it("in the viewer hides the bar and greys the entry; a second tap shows it", () => {
    const { container } = render(<svg><BarChart obj={chart()} tagValues={values} interactive effects /></svg>);
    expect(Number(bar(container, "#00ff00")!.getAttribute("height"))).toBeGreaterThan(0);
    const entry = container.querySelector('[data-legend-entry="1"]')!;
    fireEvent.click(entry);
    expect(Number(bar(container, "#00ff00")!.getAttribute("height"))).toBe(0);
    const swatches = [...container.querySelectorAll('rect[rx="1"]')].map((r) => r.getAttribute("fill"));
    expect(swatches).toEqual(["#ff0000", BAR_COLORS.hiddenSwatch]);
    // The name under the column stays as it is; the one in the legend is grey.
    const cars = [...container.querySelectorAll("text")].filter((t) => t.textContent === "Car").map((t) => t.getAttribute("fill"));
    expect(cars).toEqual([BAR_COLORS.label, BAR_COLORS.hiddenText]);
    fireEvent.click(entry);
    expect(Number(bar(container, "#00ff00")!.getAttribute("height"))).toBeGreaterThan(0);
  });

  it("in the editor the entries do not react", () => {
    const { container } = render(<svg><BarChart obj={chart()} tagValues={values} interactive={false} effects={false} /></svg>);
    expect(container.querySelector("[data-legend-entry]")).toBeNull();
  });

  it("the value is beside the name when asked", () => {
    const { container } = render(<svg><BarChart obj={chart({ bar_legend_values: true, unit: " W", decimals: 0 })} tagValues={values} interactive effects /></svg>);
    const texts = [...container.querySelectorAll("text")].map((t) => t.textContent);
    // The value over the bar and the value in the legend.
    expect(texts.filter((t) => t === "60 W")).toHaveLength(2);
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

/** The panel of `obj`, in the group that has the position of the legend. */
function panel(obj: SynopticObject, onChange = vi.fn()) {
  for (const g of GRUPPI_PROPRIETA) {
    const r = render(
      <GruppoAttivo.Provider value={g.id}>
        <ObjectProps obj={obj} pages={[]} functions={[]} onChange={onChange} onDelete={() => {}} />
      </GruppoAttivo.Provider>,
    );
    openAll();
    const selects = [...r.container.querySelectorAll("select")];
    const position = selects.find((s) => [...s.options].some((o) => o.value === "right"));
    if (position) {
      const order = selects.find((s) => [...s.options].some((o) => o.value === "columns"))!;
      const columns = selects.find((s) => [...s.options].some((o) => o.textContent === "As many as fit"))!;
      const valuesBox = [...r.container.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')]
        .find((c) => c.closest("label")?.textContent === "Values in the legend")!;
      return { position, order, columns, valuesBox, onChange };
    }
    r.unmount();
  }
  throw new Error("no group has the position of the legend");
}

describe("the legend in the properties panel", () => {
  it("each control writes its field, and the default takes it away", () => {
    const { position, order, columns, valuesBox, onChange } = panel(chart());
    fireEvent.change(position, { target: { value: "top" } });
    expect(onChange).toHaveBeenLastCalledWith({ bar_legend_position: "top" });
    fireEvent.change(position, { target: { value: "bottom" } });
    expect(onChange).toHaveBeenLastCalledWith({ bar_legend_position: undefined });
    fireEvent.change(order, { target: { value: "columns" } });
    expect(onChange).toHaveBeenLastCalledWith({ bar_legend_order: "columns" });
    fireEvent.change(columns, { target: { value: "0" } });
    expect(onChange).toHaveBeenLastCalledWith({ bar_legend_columns: 0 });
    fireEvent.change(columns, { target: { value: "" } });
    expect(onChange).toHaveBeenLastCalledWith({ bar_legend_columns: undefined });
    fireEvent.click(valuesBox);
    expect(onChange).toHaveBeenLastCalledWith({ bar_legend_values: true });
  });

  it("without the legend the fields are off", () => {
    const { position } = panel(chart({ bar_show_legend: false }));
    expect(position.closest("fieldset")?.disabled).toBe(true);
  });
});
