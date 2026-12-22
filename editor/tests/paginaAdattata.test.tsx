/** A page opens fitted to the editor area (maintainer, 09-12-2026): «quando si
 *  apre una pagina fai in modo che sia aperta in modo da essere fit nello
 *  spazio dell'editor così da vederla subito tutta». Before, every page opened
 *  at zoom 1, and a 1920×1080 page showed only its top left corner. */
import { render, act } from "@testing-library/react";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import "../src/i18n/index";
import { SvgCanvas } from "../src/canvas/SvgCanvas";
import { useAppStore } from "../src/store";

// jsdom gives every element a size of 0: the editor area here is 1000×600.
const W = Object.getOwnPropertyDescriptor(Element.prototype, "clientWidth");
const H = Object.getOwnPropertyDescriptor(Element.prototype, "clientHeight");
beforeAll(() => {
  Object.defineProperty(Element.prototype, "clientWidth", { configurable: true, get: () => 1000 });
  Object.defineProperty(Element.prototype, "clientHeight", { configurable: true, get: () => 600 });
});
afterAll(() => {
  if (W) Object.defineProperty(Element.prototype, "clientWidth", W);
  if (H) Object.defineProperty(Element.prototype, "clientHeight", H);
});
beforeEach(() => {
  act(() => useAppStore.setState({ project: { tags: [], types: [] } as never, authRole: null, showRulers: false }));
});

// fitPage: 24 px of margin per side, so (1000 - 48) / 1920 and (600 - 48) / 1080.
const FIT_1920 = Math.min(952 / 1920, 552 / 1080);
const FIT_800 = Math.min(952 / 1280, 552 / 800);

describe("a page opens fitted", () => {
  it("the whole page is visible when it opens", () => {
    const zoom = vi.fn();
    render(<SvgCanvas objects={[]} onMove={() => {}} pageId="p1" onZoomChange={zoom}
                      fitPageSize={{ width: 1920, height: 1080 }} />);
    expect(zoom).toHaveBeenLastCalledWith(FIT_1920);
  });

  it("another page fits again, with its own size", () => {
    const zoom = vi.fn();
    const { rerender } = render(<SvgCanvas objects={[]} onMove={() => {}} pageId="p1" onZoomChange={zoom}
                                           fitPageSize={{ width: 1920, height: 1080 }} />);
    rerender(<SvgCanvas objects={[]} onMove={() => {}} pageId="p2" onZoomChange={zoom}
                        fitPageSize={{ width: 1280, height: 800 }} />);
    expect(zoom).toHaveBeenLastCalledWith(FIT_800);
  });

  it("the runtime view does not move", () => {
    const zoom = vi.fn();
    render(<SvgCanvas objects={[]} pageId="p1" onZoomChange={zoom} fitPageSize={{ width: 1920, height: 1080 }} />);
    expect(zoom).not.toHaveBeenCalled();
  });
});
