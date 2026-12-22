// The pipe label in hand: its card in the properties panel and its handle on
// the canvas are marked together (maintainer, 04-12-2026, check T4).
import { act, fireEvent, render } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../src/i18n";
import { useAppStore } from "../src/store";
import { SvgCanvas } from "../src/canvas/SvgCanvas";
import { PipeLabelsEditor } from "../src/editor/proprieta/PipeLabelsEditor";
import type { SynopticObject } from "../src/types";

const pipe = {
  id: "t1", type: "pipe", x: 10, y: 10, width: 200, height: 0, routing: "straight",
  points: [{ x: 10, y: 10 }, { x: 210, y: 10 }],
  pipe_labels: [{ text: "A", position: 0.2 }, { tag: "p3.flow", position: 0.8 }],
} as SynopticObject;

beforeEach(() => useAppStore.setState({ selectedPipeLabel: null }));

describe("the pipe label in hand", () => {
  it("the handle pressed on the canvas marks its card", () => {
    const canvas = render(
      <SvgCanvas objects={[pipe]} tagValues={{}} pageWidth={400} pageHeight={300} selectedIds={["t1"]}
        onSelect={vi.fn()} onMove={vi.fn()} />,
    );
    const panel = render(<PipeLabelsEditor obj={pipe} onChange={vi.fn()} />);
    expect(panel.getByTestId("pipe-label-1").getAttribute("data-selected")).toBeNull();
    act(() => { fireEvent.mouseDown(canvas.getByTestId("pipe-label-handle-1"), { button: 0 }); });
    expect(useAppStore.getState().selectedPipeLabel).toEqual({ objectId: "t1", index: 1 });
    expect(panel.getByTestId("pipe-label-1").getAttribute("data-selected")).toBe("true");
    expect(panel.getByTestId("pipe-label-0").getAttribute("data-selected")).toBeNull();
    expect(canvas.getByTestId("pipe-label-handle-1").getAttribute("data-selected")).toBe("true");
  });

  it("a field of a card marks the handle of that label; a different pipe has no mark", () => {
    const panel = render(<PipeLabelsEditor obj={pipe} onChange={vi.fn()} />);
    act(() => { fireEvent.focus(panel.getByTestId("pipe-label-0").querySelector("input")!); });
    expect(useAppStore.getState().selectedPipeLabel).toEqual({ objectId: "t1", index: 0 });
    const other = render(<PipeLabelsEditor obj={{ ...pipe, id: "t2" }} onChange={vi.fn()} />);
    expect(other.getAllByTestId("pipe-label-0")[1]?.getAttribute("data-selected") ?? null).toBeNull();
  });
});
