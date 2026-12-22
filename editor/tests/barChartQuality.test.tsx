/** Phase B6 of the trend and bar chart plan: the quality of each bar, the
 *  colour of the negative values, the track, the order and the automatic
 *  colours. The positions are tested on the shared fixture
 *  (`barLayout.test.ts`); here which series are not known, the drawing in the
 *  browser and the controls of the properties panel. */
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../src/i18n";
import { BAR_COLORS, BAR_TRACK_OPACITY, BarChart, unknownSeries } from "@/canvas/barChart/BarChart";
import { AUTO_COLORS_DARK, AUTO_COLORS_LIGHT, autoPalette, autoSeriesColors } from "@/canvas/barChart/autoColors";
import { GRUPPI_PROPRIETA, GruppoAttivo, ObjectProps } from "../src/editor/EditorShell";
import type { SynopticObject, TagState } from "@/types";

const NOW = 1_800_000_000_000;
const chart = (extra: Partial<SynopticObject> = {}) => ({
  id: "b", type: "bar_chart", x: 0, y: 0, width: 480, height: 260, bar_show_values: true,
  bar_series: [
    { tag: "a", label: "House", color: "#ff0000", min: -100, max: 100, negative_color: "#0000ff" },
    { tag: "b", label: "Car", color: "#00ff00" },
    { tag: "c", label: "Fridge", color: "#ffff00" },
  ], ...extra,
}) as unknown as SynopticObject;
const tv = (value: number, quality: TagState["quality"] = "Good", ts = NOW): TagState =>
  ({ value, quality, timestamp_ms: ts }) as TagState;

describe("the series whose value is not known", () => {
  it("Bad and never received count; Uncertain with a time and a missing state do not", () => {
    const values = { a: tv(1, "Bad"), b: tv(0, "Uncertain", 0), c: tv(5, "Uncertain") };
    expect(unknownSeries(chart(), values, NOW)).toEqual([0, 1]);
    expect(unknownSeries(chart(), {}, NOW)).toEqual([]);
  });

  it("with bad_value_style none only the age counts", () => {
    const values = { a: tv(1, "Bad"), b: tv(2, "Good", NOW - 20_000), c: tv(3) };
    expect(unknownSeries(chart({ bad_value_style: "none" }), values, NOW)).toEqual([]);
    expect(unknownSeries(chart({ bad_value_style: "none", stale_after_s: 10 }), values, NOW)).toEqual([1]);
    expect(unknownSeries(chart({ stale_after_s: 10 }), values, NOW)).toEqual([0, 1]);
  });

  it("a time of 0 is not known, so it is not old (as on the panel)", () => {
    const values = { a: tv(1, "Good", 0), b: tv(0, "Uncertain", 0), c: tv(3) };
    expect(unknownSeries(chart({ bad_value_style: "none", stale_after_s: 10 }), values, NOW)).toEqual([]);
    expect(unknownSeries(chart({ stale_after_s: 10 }), values, NOW)).toEqual([1]);
  });
});

describe("the bar chart in the browser", () => {
  const values = { a: tv(-40), b: tv(60, "Bad"), c: tv(30) };

  it("a Bad bar is grey and dashed, with «?»; in the editor without the preview it is not", () => {
    const viewer = render(<svg><BarChart obj={chart()} tagValues={values} interactive effects /></svg>);
    const grey = viewer.container.querySelector('[data-bar-unknown="1"]')!;
    expect(grey.getAttribute("stroke-dasharray")).toBe("4,3");
    expect(grey.getAttribute("stroke")).toBe(BAR_COLORS.unknownStroke);
    const marks = [...viewer.container.querySelectorAll("text")].filter((t) => t.textContent === "?");
    expect(marks.map((t) => t.getAttribute("fill"))).toEqual([BAR_COLORS.unknownText]);
    viewer.unmount();
    const editor = render(<svg><BarChart obj={chart()} tagValues={values} interactive={false} effects={false} /></svg>);
    expect(editor.container.querySelector("[data-bar-unknown]")).toBeNull();
  });

  it("a negative value takes negative_color, the others their colour", () => {
    const { container } = render(<svg><BarChart obj={chart()} tagValues={values} interactive effects /></svg>);
    const fills = [...container.querySelectorAll("rect")].map((r) => r.getAttribute("fill"));
    expect(fills).toContain("#0000ff");
    expect(fills).not.toContain("#ff0000");
    expect(fills).toContain("#ffff00");
  });

  it("the track is the colour of the series, faint, behind each bar not known", () => {
    const { container } = render(<svg><BarChart obj={chart({ bar_track: true })} tagValues={values} interactive effects /></svg>);
    const tracks = [...container.querySelectorAll("rect")].filter((r) => r.getAttribute("fill-opacity") === String(BAR_TRACK_OPACITY)
      && !r.hasAttribute("data-bar-unknown"));
    expect(tracks.map((r) => r.getAttribute("fill"))).toEqual(["#ff0000", "#ffff00"]);
  });
});

describe("the automatic colours", () => {
  it("take the dark palette on a dark background and the light one on a light background", () => {
    expect(autoPalette("#0f172a")).toBe(AUTO_COLORS_DARK);
    expect(autoPalette("#ffffff")).toBe(AUTO_COLORS_LIGHT);
  });

  it("never give two neighbours the same colour", () => {
    const c = autoSeriesColors("#0f172a", 17);
    expect(c).toHaveLength(17);
    for (let i = 1; i < c.length; i++) expect(c[i]).not.toBe(c[i - 1]);
    expect(c[8]).toBe(c[0]);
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

/** The panel of `obj`, in the group that has the order of the bars. */
function panel(obj: SynopticObject, onChange = vi.fn()) {
  for (const g of GRUPPI_PROPRIETA) {
    const r = render(
      <GruppoAttivo.Provider value={g.id}>
        <ObjectProps obj={obj} pages={[]} functions={[]} onChange={onChange} onDelete={() => {}} />
      </GruppoAttivo.Provider>,
    );
    openAll();
    const sort = [...r.container.querySelectorAll("select")].find((s) => [...s.options].some((o) => o.value === "desc"));
    if (sort) {
      const track = [...r.container.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')]
        .find((c) => c.closest("div")?.textContent?.includes("Track behind the bars"))!;
      const auto = r.container.querySelector<HTMLButtonElement>('[data-action="bar-auto-colors"]')!;
      return { sort, track, auto, onChange };
    }
    r.unmount();
  }
  throw new Error("no group has the order of the bars");
}

describe("the properties panel", () => {
  it("the order, the track and the automatic colours write their fields", () => {
    const { sort, track, auto, onChange } = panel(chart());
    fireEvent.change(sort, { target: { value: "desc" } });
    expect(onChange).toHaveBeenLastCalledWith({ bar_sort: "desc" });
    fireEvent.change(sort, { target: { value: "none" } });
    expect(onChange).toHaveBeenLastCalledWith({ bar_sort: undefined });
    fireEvent.click(track);
    expect(onChange).toHaveBeenLastCalledWith({ bar_track: true });
    fireEvent.click(auto);
    const written = onChange.mock.lastCall![0].bar_series as { color: string; negative_color?: string }[];
    // The chart has no bg_color: the default background is dark.
    expect(written.map((s) => s.color)).toEqual(AUTO_COLORS_DARK.slice(0, 3));
    expect(written[0].negative_color).toBe("#0000ff");
  });

  it("stacked, the order and the track are off", () => {
    const { sort } = panel(chart({ bar_mode: "stacked" }));
    expect(sort.closest("fieldset")?.disabled).toBe(true);
  });
});
