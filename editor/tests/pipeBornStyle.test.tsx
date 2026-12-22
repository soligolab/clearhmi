/** The `pipe_style` of a pipe drawn in the editor (S3 of the project object
 *  style, plan `docs/plans/2026-10-30-stile-grafico-di-progetto.md`).
 *
 *  A pipe is born `metallo`, unless the project object style gives its
 *  `pipe_style`: a value written at birth would hide the style. */
import { fireEvent, render } from "@testing-library/react";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("@/objectStyle", async (orig) => {
  const real = await orig<typeof import("@/objectStyle")>();
  return {
    ...real,
    // A style "governs" that gives the pipe style, whatever the real tables say.
    objectStyleValue: (style: string | undefined, type: string, field: string, dark: boolean) =>
      style === "governs" && type === "pipe" && field === "pipe_style" ? "tube" : real.objectStyleValue(style, type, field, dark),
  };
});

import "../src/i18n/index";
import { SvgCanvas } from "@/canvas/SvgCanvas";
import { useAppStore } from "@/store";
import type { ProjectInfo } from "@/types";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
});
afterAll(() => {
  vi.unstubAllGlobals();
});

function drawFirstPoint(style: string | undefined): Record<string, unknown> {
  const addObject = vi.fn();
  useAppStore.setState({
    project: { object_style: style ? { name: style } : undefined } as unknown as ProjectInfo,
    polilineaInDisegno: "nuova", tipoInDisegno: "pipe",
    addObject, setPolilineaInDisegno: vi.fn(),
  });
  const { container } = render(<SvgCanvas objects={[]} tagValues={{}} onMove={() => {}} />);
  fireEvent.mouseDown(container.querySelector("svg")!, { button: 0, detail: 1, clientX: 40, clientY: 40 });
  expect(addObject).toHaveBeenCalledTimes(1);
  return addObject.mock.calls[0][0] as Record<string, unknown>;
}

describe("the pipe_style of a new pipe", () => {
  it("is metallo without a project style that gives it", () => {
    expect(drawFirstPoint(undefined).pipe_style).toBe("metallo");
    expect(drawFirstPoint("classic").pipe_style).toBe("metallo");
  });

  it("is left absent when the project style gives it", () => {
    const o = drawFirstPoint("governs");
    expect(o.type).toBe("pipe");
    expect("pipe_style" in o).toBe(false);
  });
});
