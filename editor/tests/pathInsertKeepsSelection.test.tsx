// The «+» of a pipe segment inserts a point and the pipe stays selected
// (maintainer, 04-12-2026, check T2 of the validator: after the «+» the pipe
// lost its handles and had to be selected again).
import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import "../src/i18n";
import { SvgCanvas } from "../src/canvas/SvgCanvas";
import type { SynopticObject } from "../src/types";

const pipe = {
  id: "t1", type: "pipe", x: 10, y: 10, width: 200, height: 0, routing: "straight",
  points: [{ x: 10, y: 10 }, { x: 210, y: 10 }],
} as SynopticObject;

describe("the «+» of a pipe segment", () => {
  it("inserts a point and does not clear the selection", () => {
    const onSelect = vi.fn();
    const onMove = vi.fn();
    const { getByTestId, container } = render(
      <SvgCanvas objects={[pipe]} tagValues={{}} pageWidth={400} pageHeight={300} selectedIds={["t1"]}
        onSelect={onSelect} onMove={onMove} />,
    );
    fireEvent.mouseDown(getByTestId("path-insert-0"));
    expect(onMove).toHaveBeenCalledTimes(1);
    expect((onMove.mock.calls[0][1] as { points: unknown[] }).points).toHaveLength(3);
    // The «+» is redrawn, so the browser sends the click of this press to the <svg>.
    fireEvent.click(container.querySelector("svg")!);
    expect(onSelect).not.toHaveBeenCalledWith(null);
    // The next click on the background clears the selection as always.
    fireEvent.click(container.querySelector("svg")!);
    expect(onSelect).toHaveBeenCalledWith(null);
  });
});
