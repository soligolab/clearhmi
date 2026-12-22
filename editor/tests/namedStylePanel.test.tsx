/** S4 of the project object style (docs/plans/2026-10-30-stile-grafico-di-progetto.md):
 *  the named styles of gauge, slider and pipe in the properties panel. An
 *  absent field shows the value of the project style, marked «from the
 *  style»; a choice equal to it clears the field, another one is written,
 *  also the value that «absent» drew before the project style. The gauge
 *  presets and the accent start from the same effective style. */
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n";
import { GruppoAttivo, ObjectProps } from "../src/editor/EditorShell";
import { namedStyleOf, namedStyleWrite } from "../src/editor/namedStyle";
import {
  applyGaugePreset, GAUGE_PRESETS, gaugeAccentOf, gaugeAccentPatch, gaugePresetOf,
} from "../src/canvas/gauge/gaugePresets";
import { useAppStore } from "../src/store";
import type { SynopticObject } from "../src/types";

const gauge = (extra: Partial<SynopticObject> = {}) => ({
  id: "g", type: "gauge", x: 0, y: 0, width: 160, height: 140, tag: "t", min: 0, max: 100, ...extra,
}) as unknown as SynopticObject;
const slider = (extra: Partial<SynopticObject> = {}) => ({
  id: "s", type: "slider", x: 0, y: 0, width: 200, height: 60, tag: "t", min: 0, max: 100, ...extra,
}) as unknown as SynopticObject;
const pipe = (extra: Partial<SynopticObject> = {}) => ({
  id: "p", type: "pipe", x: 0, y: 0, points: [{ x: 0, y: 0 }, { x: 100, y: 0 }], ...extra,
}) as unknown as SynopticObject;

function withStyle(name: string | undefined) {
  act(() => useAppStore.getState().setProject({ name: "p", tags: [], object_style: name ? { name } : undefined } as never));
}
afterEach(() => withStyle(undefined));

function panel(obj: SynopticObject, onChange = vi.fn(), expand = obj.type !== "gauge") {
  const r = render(
    <GruppoAttivo.Provider value="tutti">
      <ObjectProps obj={obj} pages={[]} functions={[]} onChange={onChange} onDelete={() => {}} />
    </GruppoAttivo.Provider>,
  );
  // Opens the closed sections. Not on the gauge: its menus are buttons with
  // `aria-expanded` too, and the style section is open there.
  for (let g = 0; expand && g < 8; g++) {
    const closed = screen.queryAllByRole("button", { expanded: false });
    if (!closed.length) break;
    closed.forEach((b) => fireEvent.click(b));
  }
  return { r, onChange };
}

function gaugeStyleMenu(r: ReturnType<typeof render>) {
  const button = within(r.container).getByTestId("gauge-style");
  return {
    button,
    choose(v: string) {
      fireEvent.click(button);
      fireEvent.mouseDown(within(document.body).getByTestId(`gauge-style-${v}`));
    },
  };
}

const fromStyle = () => i18n.t("props.fromObjectStyle");

describe("the effective named style", () => {
  it("field, else style, else the value of before", () => {
    expect(namedStyleOf(gauge(), "gauge_style", "isa101", true)).toEqual({ value: "isa", base: "isa", styleValue: "isa", fromStyle: true });
    expect(namedStyleOf(gauge({ gauge_style: "arc" }), "gauge_style", "isa101", true).value).toBe("arc");
    expect(namedStyleOf(gauge(), "gauge_style", undefined, true)).toEqual({ value: "classic", base: "classic", styleValue: undefined, fromStyle: false });
    expect(namedStyleOf(slider(), "slider_style", "home", true).value).toBe("pillola");
    expect(namedStyleOf(pipe(), "pipe_style", "industrial", false).value).toBe("metallo");
    // `classic` has no named style: absent is the drawing of before.
    expect(namedStyleOf(pipe(), "pipe_style", "classic", true).value).toBe("flat");
  });

  it("the value of the style clears, another one is written, the old «absent» too", () => {
    const ns = namedStyleOf(pipe(), "pipe_style", "isa101", true);
    expect(ns.value).toBe("flat");
    expect(namedStyleWrite("flat", ns)).toBeUndefined();
    const home = namedStyleOf(pipe(), "pipe_style", "home", true);
    expect(namedStyleWrite("flat", home)).toBe("flat");
    expect(namedStyleWrite("tube", home)).toBeUndefined();
  });
});

describe("the gauge with the project style", () => {
  it("isa101 and no gauge_style: the panel shows isa, from the style, and the defaults of isa", () => {
    withStyle("isa101");
    const { r } = panel(gauge());
    const menu = gaugeStyleMenu(r);
    expect(menu.button.getAttribute("data-value")).toBe("isa");
    expect(menu.button.textContent).toContain(i18n.t("props.gaugeStyleIsa"));
    expect(menu.button.textContent).toContain(fromStyle());
    // The needle of ISA-101 is the triangle: the defaults follow the style.
    expect(within(r.container).getByTestId("gauge-needle").getAttribute("data-value")).toBe("triangle");
    // ISA has no value arc: no accent.
    expect(within(r.container).queryByTestId("gauge-accent")).toBeNull();
  });

  it("choosing isa clears the field; choosing classic writes «classic»", () => {
    withStyle("isa101");
    const own = panel(gauge({ gauge_style: "arc" }));
    gaugeStyleMenu(own.r).choose("isa");
    expect(own.onChange.mock.lastCall![0]).toMatchObject({ gauge_style: undefined });
    expect("gauge_style" in own.onChange.mock.lastCall![0]).toBe(true);
    own.r.unmount();
    const absent = panel(gauge());
    expect(gaugeStyleMenu(absent.r).button.textContent).not.toContain(i18n.t("props.gaugeStyleClassic") + " " + fromStyle());
    gaugeStyleMenu(absent.r).choose("classic");
    expect(absent.onChange.mock.lastCall![0]).toMatchObject({ gauge_style: "classic" });
  });

  it("a change of style starts from the effective old style", () => {
    withStyle("isa101");
    // The track of 2 px is the default of isa: it is not chosen by hand.
    const { r, onChange } = panel(gauge({ gauge_track_thickness: 2 }));
    gaugeStyleMenu(r).choose("arc");
    expect(onChange.mock.lastCall![0]).toEqual({ gauge_track_thickness: undefined, gauge_style: "arc" });
  });

  it("the presets know the style: isa101 is the preset of an absent field, classic is written", () => {
    const preset = (id: string) => GAUGE_PRESETS.find((p) => p.id === id)!;
    const isa = applyGaugePreset(gauge({ gauge_style: "arc" }), preset("isa101"), "isa");
    expect("gauge_style" in isa && isa.gauge_style === undefined).toBe(true);
    expect(applyGaugePreset(gauge(), preset("classic"), "isa").gauge_style).toBe("classic");
    expect(gaugePresetOf({ ...gauge(), ...isa } as SynopticObject, "isa")).toBe("isa101");
    expect(gaugePresetOf(gauge({ font_family: "sans" }), "isa")).toBe("isa101");
    expect(gaugePresetOf(gauge(), "isa")).not.toBe("classic");
    // Without a style nothing changes.
    expect(applyGaugePreset(gauge(), preset("classic")).gauge_style).toBeUndefined();
  });

  it("the accent: an absent fill is the colour of the style, choosing it clears", () => {
    expect(gaugeAccentOf(gauge(), "#14b8a6")).toBe("teal");
    expect(gaugeAccentPatch("teal", "#14B8A6")).toEqual({ fill: undefined });
    expect(gaugeAccentPatch("green", "#14b8a6")).toEqual({ fill: "#22c55e" });
    expect(gaugeAccentPatch("green")).toEqual({ fill: "#22c55e" });
  });
});

describe("the slider and the pipe with the project style", () => {
  it("a slider in home shows pillola, from the style, and its value position", () => {
    withStyle("home");
    const { r, onChange } = panel(slider());
    const select = within(r.container).getByTestId<HTMLSelectElement>("slider-style");
    expect(select.value).toBe("pillola");
    expect(select.selectedOptions[0].textContent).toContain(fromStyle());
    expect(select.style.fontStyle).toBe("italic");
    expect(within(r.container).getByTestId<HTMLSelectElement>("slider-value-position").value).toBe("sotto");
    fireEvent.change(select, { target: { value: "classico" } });
    expect(onChange).toHaveBeenLastCalledWith({ slider_style: "classico" });
    fireEvent.change(select, { target: { value: "pillola" } });
    expect(onChange).toHaveBeenLastCalledWith({ slider_style: undefined });
  });

  it("without a style the slider shows classico, not in italic", () => {
    const { r } = panel(slider());
    const select = within(r.container).getByTestId<HTMLSelectElement>("slider-style");
    expect(select.value).toBe("classico");
    expect(select.selectedOptions[0].textContent).not.toContain(fromStyle());
    expect(select.style.fontStyle).toBe("");
  });

  it("a pipe in isa101 shows flat from the style; tube is written", () => {
    withStyle("isa101");
    const { r, onChange } = panel(pipe());
    const select = within(r.container).getByTestId<HTMLSelectElement>("pipe-style");
    expect(select.value).toBe("flat");
    expect(select.selectedOptions[0].textContent).toContain(fromStyle());
    fireEvent.change(select, { target: { value: "tube" } });
    expect(onChange).toHaveBeenLastCalledWith({ pipe_style: "tube" });
  });

  it("a pipe in industrial: flat is written, metallo clears", () => {
    withStyle("industrial");
    const { r, onChange } = panel(pipe({ pipe_style: "tube" }));
    const select = within(r.container).getByTestId<HTMLSelectElement>("pipe-style");
    fireEvent.change(select, { target: { value: "flat" } });
    expect(onChange).toHaveBeenLastCalledWith({ pipe_style: "flat" });
    fireEvent.change(select, { target: { value: "metallo" } });
    expect(onChange).toHaveBeenLastCalledWith({ pipe_style: undefined });
  });
});

describe("the previews follow the project style (WYSIWYG)", () => {
  it("the gauge preview draws the gauge_style of the style for an absent field", async () => {
    const { GaugeThumb } = await import("../src/canvas/gauge/GaugeThumb");
    const html = (o: SynopticObject) => {
      const r = render(<GaugeThumb obj={o} background="#0f172a" />);
      const out = r.container.innerHTML;
      r.unmount();
      return out;
    };
    const before = html(gauge());
    withStyle("isa101");
    const styled = html(gauge());
    expect(styled).not.toBe(before);
    expect(styled).toBe(html(gauge({ gauge_style: "isa" })));
    expect(html(gauge({ gauge_style: "classic" }))).toBe(before);
  });

  it("the pipe preview draws the pipe_style of the style for an absent field", async () => {
    const { AnteprimaTubo } = await import("../src/editor/AnteprimaTubo");
    const none = render(<AnteprimaTubo obj={pipe()} />);
    expect(none.container.querySelector("[data-testid='anteprima-tubo']")).toBeNull();
    none.unmount();
    withStyle("industrial");
    const styled = render(<AnteprimaTubo obj={pipe()} />);
    expect(styled.container.querySelector("[data-testid='anteprima-tubo']")).not.toBeNull();
    styled.unmount();
    const flat = render(<AnteprimaTubo obj={pipe({ pipe_style: "flat" })} />);
    expect(flat.container.querySelector("[data-testid='anteprima-tubo']")).toBeNull();
  });
});
