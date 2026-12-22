/** The gauge: the font, the menus with previews, the presets (plan
 *  docs/plans/2026-12-13-gauge-anteprime-e-preset.md). */
import { fireEvent, render, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n";
import { Gauge } from "../src/canvas/gauge/Gauge";
import { GaugeThumb, sampleValue } from "../src/canvas/gauge/GaugeThumb";
import {
  applyGaugePreset, GAUGE_ACCENT_CUSTOM, GAUGE_ACCENTS, gaugeAccentOf, gaugeAccentPatch, GAUGE_PRESET_CUSTOM, GAUGE_PRESET_FIELDS, GAUGE_PRESETS,
  gaugePresetOf,
} from "../src/canvas/gauge/gaugePresets";
import { useAppStore } from "../src/store";
import { GruppoAttivo, ObjectProps } from "../src/editor/EditorShell";
import type { SynopticObject } from "@/types";

const gauge = (extra: Partial<SynopticObject> = {}) => ({
  id: "g", type: "gauge", x: 0, y: 0, width: 160, height: 140, tag: "t", min: 0, max: 100, label: "Flow", ...extra,
}) as unknown as SynopticObject;

function panel(obj: SynopticObject, onChange = vi.fn()) {
  const r = render(
    <GruppoAttivo.Provider value="tutti">
      <ObjectProps obj={obj} pages={[]} functions={[]} onChange={onChange} onDelete={() => {}} />
    </GruppoAttivo.Provider>,
  );
  return { r, onChange };
}

describe("part 1: the gauge reads font_family", () => {
  it("the texts take the family of the object", () => {
    const { container } = render(<svg><Gauge obj={gauge({ font_family: "mono" })} tagValues={{}} /></svg>);
    const g = container.querySelector("g")!;
    expect(g.getAttribute("font-family")).toContain("HMI Mono");
    expect(container.querySelectorAll("text").length).toBeGreaterThan(0);
  });

  it("without font_family the texts take the font of the page", () => {
    const { container } = render(<svg><Gauge obj={gauge()} tagValues={{}} /></svg>);
    expect(container.querySelector("g")!.getAttribute("font-family")).toBeNull();
  });

  it("the panel of the gauge has the «Font» field", () => {
    const { r, onChange } = panel(gauge());
    const select = r.container.querySelector<HTMLSelectElement>("[data-testid=prop-font-family]");
    expect(select).not.toBeNull();
    expect(r.container.textContent).toContain(i18n.t("props.fontFamily"));
    select!.value = "serif";
    select!.dispatchEvent(new Event("change", { bubbles: true }));
    expect(onChange).toHaveBeenLastCalledWith({ font_family: "serif" });
  });
});

describe("part 2: the menus with previews", () => {
  const open = (r: ReturnType<typeof render>, id: string) => {
    fireEvent.click(within(r.container).getByTestId(id));
    return within(document.body).getByRole("listbox");
  };

  it("the style menu shows a preview for each style, and a choice writes the change of style", () => {
    const { r, onChange } = panel(gauge({ gauge_start_angle: -135, gauge_end_angle: 135 }));
    const list = open(r, "gauge-style");
    const options = within(list).getAllByRole("option");
    expect(options.map((o) => o.getAttribute("data-testid"))).toEqual(
      ["gauge-style-classic", "gauge-style-arc", "gauge-style-ring", "gauge-style-instrument", "gauge-style-isa"]);
    for (const o of options) expect(o.querySelector("svg")).not.toBeNull();
    fireEvent.mouseDown(within(list).getByTestId("gauge-style-ring"));
    expect(onChange).toHaveBeenLastCalledWith({ gauge_start_angle: undefined, gauge_end_angle: undefined, gauge_style: "ring" });
  });

  it("the needle menu: the default of the style is absent and in italic, another shape is written", () => {
    const { r, onChange } = panel(gauge());
    const button = within(r.container).getByTestId("gauge-needle");
    expect(button.getAttribute("data-value")).toBe("line");
    expect(button.querySelector("span[style*=italic]")).not.toBeNull();
    const list = open(r, "gauge-needle");
    expect(within(list).getAllByRole("option")).toHaveLength(4);
    fireEvent.mouseDown(within(list).getByTestId("gauge-needle-tapered"));
    expect(onChange).toHaveBeenLastCalledWith({ gauge_needle_shape: "tapered" });
    fireEvent.click(button);
    fireEvent.mouseDown(within(document.body).getByTestId("gauge-needle-line"));
    expect(onChange).toHaveBeenLastCalledWith({ gauge_needle_shape: undefined });
  });

  it("the preview is the drawing of the gauge, on the background of the page", () => {
    const { container } = render(<GaugeThumb obj={gauge({ gauge_style: "arc" })} background="#ffffff" />);
    const svg = container.querySelector("svg")!;
    expect(svg.getAttribute("width")).toBe("64");
    expect(svg.style.background).toMatch(/255, 255, 255|#ffffff/);
    // A gauge without a value shows 62 % of the scale.
    expect(sampleValue(0, 100)).toBeCloseTo(62);
    expect(svg.querySelectorAll("path").length).toBeGreaterThan(0);
    // The value follows the tone of the page, not the text colour of the IDE.
    expect(svg.style.getPropertyValue("--synoptic-text")).toBe("#0f172a");
  });
});

describe("part 3: the presets", () => {
  const preset = (id: string) => GAUGE_PRESETS.find((p) => p.id === id)!;
  const applied = (obj: SynopticObject, id: string) => ({ ...obj, ...applyGaugePreset(obj, preset(id)) }) as SynopticObject;

  it("a preset starts clean: the owned fields go, the scale, thresholds and texts stay", () => {
    const obj = gauge({
      gauge_style: "instrument", gauge_track_thickness: 9, gauge_dial_color: "#123456", stroke: "#ff0000", color: "#00ff00",
      font_family: "serif", warn_high: 70, alarm_high: 90, unit: "bar", font_size: 18, gauge_zones: [{ from: 0, to: 10, color: "#22c55e" }],
    });
    const patch = applyGaugePreset(obj, preset("modern_arc"));
    for (const f of GAUGE_PRESET_FIELDS) expect(f in patch).toBe(true);
    expect(patch).toMatchObject({ gauge_style: "arc", font_family: "sans", stroke: undefined, color: undefined });
    // The colour of the arc is the accent: a new form keeps it.
    expect("fill" in patch).toBe(false);
    expect(patch.gauge_track_thickness).toBeUndefined();
    expect(patch.gauge_dial_color).toBeUndefined();
    for (const k of ["warn_high", "alarm_high", "unit", "font_size", "gauge_zones", "label", "min", "max", "tag"]) {
      expect(k in patch).toBe(false);
    }
  });

  it("a drawing field equal to the default of the style stays absent (grey in the panel)", () => {
    const patch = applyGaugePreset(gauge(), { id: "x", style: "isa", fields: { gauge_needle_shape: "triangle", gauge_needle_length: 70 } });
    expect(patch.gauge_needle_shape).toBeUndefined();
    expect(patch.gauge_needle_length).toBe(70);
  });

  it("the light instrument writes dark numbers: they stay legible on its white dial on the two engines", () => {
    const patch = applyGaugePreset(gauge(), preset("instrument_light"));
    expect(patch.gauge_number_color).toBe("#475569");
    expect(patch.gauge_tick_color).toBe("#475569");
  });

  it("the panel knows the preset, and says «Custom» when a field changes", () => {
    for (const p of GAUGE_PRESETS) expect(gaugePresetOf(applied(gauge({ fill: "#abcdef" }), p.id))).toBe(p.id);
    expect(gaugePresetOf(gauge())).toBe("classic");
    const arc = applied(gauge(), "modern_arc");
    expect(gaugePresetOf({ ...arc, stroke: "#ff0000" })).toBe(GAUGE_PRESET_CUSTOM);
    // The accent is not the form.
    expect(gaugePresetOf({ ...arc, fill: "#ff0000" })).toBe("modern_arc");
    // A change out of the owned fields keeps the preset.
    expect(gaugePresetOf({ ...arc, warn_high: 80, width: 300 })).toBe("modern_arc");
    // The colours that a load writes (the defaults) do not make it «Custom».
    expect(gaugePresetOf({ ...arc, gauge_sp_color: "#f59e0b" })).toBe("modern_arc");
    expect(gaugePresetOf({ ...applied(gauge(), "classic"), fill: "#22c55e", gauge_sp_color: "#F59E0B" })).toBe("classic");
  });

  it("the preset menu: one preview for each preset, a choice is a step of its own", () => {
    const { r, onChange } = panel(gauge());
    const button = within(r.container).getByTestId("gauge-preset");
    expect(button.getAttribute("data-value")).toBe("classic");
    fireEvent.click(button);
    const list = within(document.body).getByRole("listbox");
    const options = within(list).getAllByRole("option");
    expect(options).toHaveLength(GAUGE_PRESETS.length);
    expect(GAUGE_PRESETS).toHaveLength(18);
    for (const o of options) expect(o.querySelector("svg")).not.toBeNull();
    fireEvent.mouseDown(within(list).getByTestId("gauge-preset-digital_ring"));
    const [patch, opts] = onChange.mock.lastCall!;
    expect(patch).toMatchObject({ gauge_style: "ring", font_family: "mono" });
    expect(opts).toEqual({ separate: true, label: "history.applyPreset" });
  });
});

describe("part 3b: the accent, beside the presets", () => {
  it("the accent of a gauge: an absent fill is green, a colour out of the list is «Custom»", () => {
    expect(gaugeAccentOf(gauge())).toBe("green");
    expect(gaugeAccentOf(gauge({ fill: "#3B82F6" }))).toBe("blue");
    expect(gaugeAccentOf(gauge({ fill: "#123456" }))).toBe(GAUGE_ACCENT_CUSTOM);
    expect(gaugeAccentPatch("violet")).toEqual({ fill: "#8b5cf6" });
    // No colour of the thresholds among the accents.
    for (const a of GAUGE_ACCENTS) expect(["#eab308", "#f59e0b", "#f97316", "#ef4444"]).not.toContain(a.color);
  });

  it("a new form keeps the accent", () => {
    const blue = gauge({ fill: "#3b82f6" });
    const p = GAUGE_PRESETS.find((x) => x.id === "ring_kpi")!;
    expect(gaugeAccentOf({ ...blue, ...applyGaugePreset(blue, p) } as SynopticObject)).toBe("blue");
  });

  it("the two menus are on the same line; the accent writes fill as a step of its own", () => {
    const { r, onChange } = panel(gauge({ gauge_style: "arc" }));
    const presetButton = within(r.container).getByTestId("gauge-preset");
    const accentButton = within(r.container).getByTestId("gauge-accent");
    // The same grid of two columns holds the two fields.
    const row = presetButton.closest("div[style*='grid-template-columns']");
    expect(row).not.toBeNull();
    expect(row!.contains(accentButton)).toBe(true);
    expect(accentButton.getAttribute("data-value")).toBe("green");
    fireEvent.click(accentButton);
    const list = within(document.body).getByRole("listbox");
    expect(within(list).getAllByRole("option")).toHaveLength(GAUGE_ACCENTS.length);
    expect(within(list).getByText(i18n.t("props.gaugeAccentOther"))).toBeTruthy();
    fireEvent.mouseDown(within(list).getByTestId("gauge-accent-cyan"));
    const [patch, opts] = onChange.mock.lastCall!;
    expect(patch).toEqual({ fill: "#06b6d4" });
    expect(opts).toEqual({ separate: true, label: "history.applyAccent" });
  });

  it("the instrument and ISA have no accent: the preset takes the whole line", () => {
    for (const st of ["instrument", "isa"] as const) {
      const { r } = panel(gauge({ gauge_style: st, fill: "#22c55e" }));
      expect(within(r.container).queryByTestId("gauge-accent")).toBeNull();
      expect(within(r.container).getByTestId("gauge-preset")).toBeTruthy();
      r.unmount();
    }
  });
});

describe("part 3: Ctrl+Z goes back to the gauge of before the preset", () => {
  const s = useAppStore.getState;
  const start = gauge({ gauge_style: "instrument", stroke: "#ff0000", font_family: "serif" });
  const now = () => s().pages[0].objects[0];
  const choose = (id: string) => s().updateObject("g", applyGaugePreset(now(), GAUGE_PRESETS.find((p) => p.id === id)!),
    { separate: true, label: "history.applyPreset" });
  // The object as the store keeps it, with the colours of the load.
  let before: SynopticObject;
  beforeEach(() => {
    vi.useFakeTimers();
    s().setPages([{ id: "p1", name: "P1", objects: [start] }], "p1");
    useAppStore.setState({ past: [], future: [] });
    before = now();
  });
  afterEach(() => vi.useRealTimers());

  it("one preset: undo gives back the same object, redo the preset", () => {
    choose("modern_arc");
    expect(now().gauge_style).toBe("arc");
    expect(s().past.at(-1)!.label).toBe("history.applyPreset");
    s().undo();
    expect(now()).toEqual(before);
    s().redo();
    expect(now().gauge_style).toBe("arc");
    expect(now().font_family).toBe("sans");
  });

  it("two presets in a row are two steps, also within the merge time", () => {
    choose("modern_arc");
    choose("digital_ring");
    expect(s().past).toHaveLength(2);
    s().undo();
    expect(gaugePresetOf(now())).toBe("modern_arc");
    s().undo();
    expect(now()).toEqual(before);
  });

  it("a field changed after the preset does not merge into it", () => {
    choose("modern_arc");
    s().updateObject("g", { stroke: "#ff0000" });
    s().undo();
    expect(gaugePresetOf(now())).toBe("modern_arc");
  });
});
