/** The tone of a clock from the surface under it (`tone_from_surface`, plan
 *  2026-10-30-stile-grafico-di-progetto): on a light page, a clock on a dark
 *  frame band takes the dark member of its `bg_color` pair, on the canvas and
 *  with the text ink of its own box. */
import { render, act, fireEvent, screen } from "@testing-library/react";
import { describe, it, expect, beforeEach } from "vitest";
import i18n from "../src/i18n";
import { SvgCanvas } from "../src/canvas/SvgCanvas";
import { GruppoAttivo, ObjectProps } from "../src/editor/EditorShell";
import { useAppStore } from "../src/store";
import type { SynopticObject } from "../src/types";

const band = { id: "cornice:base:_testata", type: "rect", x: 0, y: 0, width: 1280, height: 56, fill: "#1e293b" } as SynopticObject;
const clock = { id: "orologio", type: "clock", x: 1060, y: 10, width: 200, height: 36 } as SynopticObject;

const boxOf = (c: HTMLElement) => [...c.querySelectorAll("rect")].find((r) => r.getAttribute("x") === "1060" && r.getAttribute("fill")?.startsWith("#"));

beforeEach(() => {
  act(() => useAppStore.setState({ project: { tags: [], types: [], object_style: { name: "isa101" } } as never, authRole: null }));
});

describe("the clock takes the tone of the surface under it", () => {
  it("on a dark band of the frame (drawn under the page): dark box, light text", () => {
    const { container } = render(
      <SvgCanvas objects={[clock]} sottofondo={[band]} background="#f8fafc" onMove={() => {}} pageWidth={1280} pageHeight={800} />,
    );
    expect(boxOf(container)?.getAttribute("fill")).toBe("#1e293b");
    expect(container.querySelector("text")?.getAttribute("fill")).toBe("#e2e8f0");
  });

  it("on a faceplate definition (surfaceRule false): the page tone, as its children at run time", () => {
    const { container } = render(
      <SvgCanvas objects={[band, clock]} background="#f8fafc" onMove={() => {}} pageWidth={1280} pageHeight={800} surfaceRule={false} />,
    );
    expect(boxOf(container)?.getAttribute("fill")).toBe("#e2e8f0");
  });

  it("with nothing under it: the light member of the page", () => {
    const { container } = render(<SvgCanvas objects={[clock]} background="#f8fafc" pageWidth={1280} pageHeight={800} />);
    expect(boxOf(container)?.getAttribute("fill")).toBe("#e2e8f0");
    expect(container.querySelector("text")?.getAttribute("fill")).toBe("#0f172a");
  });
});

/** The properties panel shows the same style value as the canvas
 *  (`useSurfaceTone`, WYSIWYG of docs/regole/editor-ui.md). */
describe("the panel of a clock reads the same surface as the canvas", () => {
  function bgOfPanel(objects: SynopticObject[]) {
    act(() => useAppStore.setState({
      pages: [{ id: "p", name: "p", background: "#f8fafc", objects }] as never, currentPageId: "p",
    }));
    const r = render(
      <GruppoAttivo.Provider value="tutti">
        <ObjectProps obj={clock} pages={[]} functions={[]} onDelete={() => {}} onChange={() => {}} />
      </GruppoAttivo.Provider>,
    );
    for (let g = 0; g < 8; g++) {
      const closed = screen.queryAllByRole("button", { expanded: false });
      if (!closed.length) break;
      closed.forEach((b) => fireEvent.click(b));
    }
    const label = [...r.container.querySelectorAll("div")].find((d) => d.textContent === i18n.t("props.bgColor") && d.children.length === 0);
    return (label!.parentElement!.querySelector('input[type="text"]') as HTMLInputElement).value;
  }

  it("on a dark band of the page: the dark member", () => {
    expect(bgOfPanel([band, clock])).toBe("#1e293b");
  });

  it("with nothing under it: the light member", () => {
    expect(bgOfPanel([clock])).toBe("#e2e8f0");
  });
});
