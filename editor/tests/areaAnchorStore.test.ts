/** Area anchor (16-12-2026): when the frame changes, the store offers to move
 *  the objects of the pages that use it, in one history step. */
import { beforeEach, describe, expect, it } from "vitest";
import { pagesUsingFrame, useAppStore } from "../src/store";
import type { SynopticObject, SynopticPage } from "../src/types";

const rect = (x: Partial<SynopticObject>) => ({ type: "rect", x: 100, y: 100, width: 200, height: 80, ...x }) as SynopticObject;

const frame: SynopticPage = {
  id: "cornice:base", name: "Base", kind: "cornice", width: 1280, height: 800, objects: [],
  cornice_testata: { altezza: 56 }, cornice_piede: { altezza: 60 },
};
const withFrame: SynopticPage = {
  id: "p1", name: "P1", width: 1280, height: 800,
  objects: [rect({ id: "free" }), rect({ id: "low", y: 600, area_anchor: ["bottom"] })],
};
const noFrame: SynopticPage = { id: "p2", name: "P2", cornice: null, objects: [rect({ id: "other" })] };
const popup: SynopticPage = { id: "p3", name: "P3", finestra: { larghezza: 400, altezza: 300 } as never, objects: [rect({ id: "pop" })] };

const y = (page: string, id: string) =>
  useAppStore.getState().pages.find((p) => p.id === page)!.objects.find((o) => o.id === id)!.y;

describe("adaptPagesToFrame", () => {
  beforeEach(() => {
    useAppStore.setState({
      pages: [frame, withFrame, noFrame, popup], past: [], future: [], frameAreaBaseline: {},
      project: { ...(useAppStore.getState().project ?? {}), page_layout: { size_mode: "fixed", cornice_predefinita: "base" } } as never,
    });
  });

  it("only the pages that show the frame are counted", () => {
    const s = useAppStore.getState();
    expect(pagesUsingFrame(s.pages, frame, "base").map((p) => p.id)).toEqual(["p1"]);
  });

  it("a change of the header records the area of before, one time", () => {
    const s = useAppStore.getState();
    s.updatePageProps(frame.id, { cornice_testata: { altezza: 70 } });
    s.updatePageProps(frame.id, { cornice_testata: { altezza: 80 } });
    expect(useAppStore.getState().frameAreaBaseline[frame.id]).toEqual({ x: 0, y: 56, w: 1280, h: 684 });
    // The pages do not move until the user says so.
    expect(y("p1", "free")).toBe(100);
  });

  it("adapt moves the objects by their anchors, and undo puts them back", () => {
    const s = useAppStore.getState();
    s.updatePageProps(frame.id, { cornice_testata: { altezza: 80 } });
    s.updatePageProps(frame.id, { cornice_piede: { altezza: 100 } });
    s.adaptPagesToFrame(frame.id);
    expect(y("p1", "free")).toBe(124);
    expect(y("p1", "low")).toBe(560);
    expect(y("p2", "other")).toBe(100);
    expect(y("p3", "pop")).toBe(100);
    expect(useAppStore.getState().frameAreaBaseline[frame.id]).toBeUndefined();
    useAppStore.getState().undo();
    expect(y("p1", "free")).toBe(100);
    expect(y("p1", "low")).toBe(600);
  });

  it("dismiss keeps the pages and forgets the area", () => {
    const s = useAppStore.getState();
    s.updatePageProps(frame.id, { cornice_testata: { altezza: 80 } });
    s.dismissFrameAdapt(frame.id);
    expect(useAppStore.getState().frameAreaBaseline[frame.id]).toBeUndefined();
    expect(y("p1", "free")).toBe(100);
  });

  it("a change of a page that is not a frame records nothing", () => {
    useAppStore.getState().updatePageProps("p1", { name: "Other" });
    expect(useAppStore.getState().frameAreaBaseline).toEqual({});
  });
});
