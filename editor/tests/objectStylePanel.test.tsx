/** S4 of the project object style (docs/plans/2026-10-30-stile-grafico-di-progetto.md):
 *  an absent field that the project style governs shows, in the properties
 *  panel, the value that the canvas draws (`styleAndDefaults`), not the fixed
 *  default of today. Without a style the panel does not change. */
import { act, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n";
import { GruppoAttivo, ObjectProps } from "../src/editor/EditorShell";
import { useAppStore } from "../src/store";
import type { SynopticObject } from "../src/types";

const led = { id: "l", type: "led", x: 0, y: 0, width: 24, height: 24, tag: "t" } as unknown as SynopticObject;
const button = { id: "b", type: "button", x: 0, y: 0, width: 120, height: 40, label: "Go" } as unknown as SynopticObject;

function withStyle(name: string | undefined) {
  act(() => useAppStore.getState().setProject({ name: "p", tags: [], object_style: name ? { name } : undefined } as never));
}
afterEach(() => withStyle(undefined));

/** The panel on an object that takes its changes, as the store does. */
function Harness({ start, onChange }: { start: SynopticObject; onChange: (p: Partial<SynopticObject>) => void }) {
  const [obj, setObj] = useState(start);
  return (
    <GruppoAttivo.Provider value="tutti">
      <ObjectProps obj={obj} pages={[]} functions={[]} onDelete={() => {}}
        onChange={(p) => { onChange(p); setObj((o) => ({ ...o, ...p })); }} />
    </GruppoAttivo.Provider>
  );
}

function panel(obj: SynopticObject, onChange = vi.fn()) {
  const r = render(<Harness start={obj} onChange={onChange} />);
  for (let g = 0; g < 8; g++) {
    const closed = screen.queryAllByRole("button", { expanded: false });
    if (!closed.length) break;
    closed.forEach((b) => fireEvent.click(b));
  }
  /** The control of the row with this label (`RigaProprieta`). */
  const row = (labelKey: string) => {
    const label = [...r.container.querySelectorAll("div")].find((d) => d.textContent === i18n.t(labelKey) && d.children.length === 0);
    expect(label, labelKey).toBeTruthy();
    return label!.parentElement!;
  };
  return { r, row, onChange };
}

describe("the properties panel follows the project object style", () => {
  it("a led in isa101 shows the colour of the style, with «style»", () => {
    withStyle("isa101");
    const { row } = panel(led);
    const on = row("props.colorOn");
    // The default page is dark: the lit led of isa101 is light.
    expect((on.querySelector('input[type="color"]') as HTMLInputElement).value).toBe("#e2e8f0");
    expect((on.querySelector('input[type="text"]') as HTMLInputElement).value).toBe("#e2e8f0");
    expect(on.textContent).toContain(i18n.t("props.colorDalloStile"));
  });

  it("a button in home shows the corner radius of the style; typing it writes «absent»", () => {
    withStyle("home");
    const { row, onChange } = panel(button);
    const radius = row("props.cornerRadius").querySelector("input") as HTMLInputElement;
    expect(radius.value).toBe("20");
    expect(radius.title).toBe(i18n.t("props.valoreDalloStile"));
    fireEvent.change(radius, { target: { value: "8" } });
    expect(onChange).toHaveBeenLastCalledWith({ corner_radius: 8 });
    fireEvent.change(radius, { target: { value: "20" } });
    expect(onChange).toHaveBeenLastCalledWith({ corner_radius: undefined });
  });

  it("a value in the object wins over the style", () => {
    withStyle("isa101");
    const { row } = panel({ ...led, on_color: "#ff0000" } as SynopticObject);
    const on = row("props.colorOn");
    expect((on.querySelector('input[type="text"]') as HTMLInputElement).value).toBe("#ff0000");
    expect(on.textContent).not.toContain(i18n.t("props.colorDalloStile"));
  });

  it("without a style nothing changes", () => {
    withStyle(undefined);
    const { row, onChange } = panel(led);
    const on = row("props.colorOn");
    expect((on.querySelector('input[type="color"]') as HTMLInputElement).value).toBe("#22c55e");
    expect(on.textContent).not.toContain(i18n.t("props.colorDalloStile"));
    const b = panel(button, onChange);
    const radius = b.row("props.cornerRadius").querySelector("input") as HTMLInputElement;
    expect(radius.value).toBe("6");
    expect(radius.title).toBe(i18n.t("props.valoreNonSalvato"));
    // Without a style, typing the fallback writes the value, as before.
    fireEvent.change(radius, { target: { value: "8" } });
    fireEvent.change(radius, { target: { value: "6" } });
    expect(onChange).toHaveBeenLastCalledWith({ corner_radius: 6 });
  });
});
