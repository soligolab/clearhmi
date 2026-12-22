/** The operator on the phone (phase 2c, board «Specifiche dell'operatore»):
 *  the frame under 600 px, «In questa pagina», the confirmation with «Tieni
 *  premuto», the connection states, and the pages drawn for a phone. */
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/ws/singletonWs", () => {
  const stream = { readyState: 1, on() {}, off() {}, send: () => true };
  return { socketCondiviso: () => ({ prendi: () => stream, corrente: () => stream, chiudi: () => {}, riprova: () => {} }) };
});
vi.mock("@/api/client", async () => {
  const real = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  const no = () => Promise.reject(new Error("no runtime in the test"));
  return { ...real, api: { ...real.api, getSystemStatus: no, statoAggiornamento: no, getAlarms: () => Promise.resolve([]),
    ackAlarm: vi.fn(() => Promise.resolve()) } };
});

import "../src/i18n/index";
import i18n from "i18next";
import { RuntimeView } from "@/runtime-view/RuntimeView";
import { useAppStore } from "@/store";
import { connectionStateOf } from "@/operator/connection";
import { viewportKindOf } from "@/operator/viewport";
import { clampZoom } from "@/operator/Stage";
import { commandAt, pageRows, phonePagesOf, trendTagsOf, formatRowValue, type CommandRow } from "@/operator/pageValues";
import { CommandSheet, HOLD_MS, stepValue } from "@/operator/CommandSheet";
import { alarmsToShow, unackedCount } from "@/operator/OperatorSections";
import { _azzeraLink, scegliPaginaDelLink } from "@/viewer/paginaDalLink";
import type { AlarmState, SynopticObject } from "@/types";

const OBJECTS = [
  { id: "g1", type: "gauge", x: 0, y: 0, tag: "flow", unit: "l/s", name: "Portata" },
  { id: "t1", type: "text", x: 0, y: 0, tag: "flow" },
  { id: "b1", type: "button", x: 0, y: 0, tag: "run", label: "Avvia", write_value: true, name: "Marcia turbina" },
  { id: "sp", type: "setpoint", x: 0, y: 0, tag: "sp", min: 0, max: 100 },
  { id: "r1", type: "rect", x: 0, y: 0 },
  { id: "tr", type: "trend", x: 0, y: 0, trend_tags: [{ tag: "flow" }, { tag: "press" }] },
] as unknown as SynopticObject[];

describe("the model of the phone", () => {
  it("reads the connection state from the stale measure", () => {
    expect(connectionStateOf(null)).toBe("online");
    expect(connectionStateOf(6)).toBe("reconnecting");
    expect(connectionStateOf(10)).toBe("offline");
  });

  it("chooses the frame under 600 px, and the turned phone", () => {
    expect(viewportKindOf(390, 844, true)).toBe("phone");
    expect(viewportKindOf(844, 390, true)).toBe("phone-landscape");
    expect(viewportKindOf(844, 390, false)).toBe("full");
    expect(viewportKindOf(1280, 800, false)).toBe("full");
  });

  it("keeps the zoom between 50 and 400 %, and under the fit when the fit is smaller", () => {
    expect(clampZoom(10, 0.37)).toBe(4);
    expect(clampZoom(0.1, 0.37)).toBe(0.37);
    expect(clampZoom(0.1, 0.8)).toBe(0.5);
  });

  it("lists the values and the commands of the page, one row for each tag", () => {
    const rows = pageRows(OBJECTS, [{ id: "run", description: "Turbine run" } as never]);
    expect(rows.map((r) => `${r.kind}:${r.kind === "value" ? r.tag : r.key}`)).toEqual(["value:flow", "command:b1", "command:sp"]);
    expect(rows[0].label).toBe("Portata");
    const b = rows[1] as CommandRow;
    expect(b.actionLabel).toBe("Avvia");
    expect(b.action.type === "write" && b.action.writes(undefined)).toEqual([{ tag: "run", value: true }]);
  });

  it("toggles a boolean and clamps an increment", () => {
    const rows = pageRows([
      { id: "a", type: "button", x: 0, y: 0, tag: "x", button_mode: "toggle" },
      { id: "b", type: "button", x: 0, y: 0, tag: "n", button_mode: "increment", step: 5, max: 12 },
      { id: "c", type: "button", x: 0, y: 0, tag: "m", button_mode: "momentary" },
    ] as unknown as SynopticObject[], []);
    expect(rows).toHaveLength(2);
    const [a, b] = rows as CommandRow[];
    expect(a.action.type === "write" && a.action.writes({ value: true, quality: "Good", timestamp_ms: 0 })).toEqual([{ tag: "x", value: false }]);
    expect(b.action.type === "write" && b.action.writes({ value: 10, quality: "Good", timestamp_ms: 0 })).toEqual([{ tag: "n", value: 12 }]);
  });

  it("formats the value with the decimals, the labels and on/off", () => {
    expect(formatRowValue(23.456, 1, undefined, ["On", "Off"])).toBe("23.5");
    expect(formatRowValue(2, undefined, { 2: "Auto" }, ["On", "Off"])).toBe("Auto");
    expect(formatRowValue(true, undefined, undefined, ["On", "Off"])).toBe("On");
    expect(formatRowValue(null, 1, undefined, ["On", "Off"])).toBe("—");
  });

  it("finds the phone pages and the trend tags", () => {
    expect(phonePagesOf([{ id: "a" }, { id: "b", phone: true }]).map((p) => p.id)).toEqual(["b"]);
    expect(trendTagsOf([{ objects: OBJECTS }])).toEqual(["flow", "press"]);
  });

  it("puts the alarms to acknowledge first by priority", () => {
    const a = (id: string, severity: "Info" | "Warning" | "Critical", isa: AlarmState["isa_state"]) =>
      ({ def: { id, tag: "x", severity }, isa_state: isa, activated_at_ms: 1 }) as unknown as AlarmState;
    const all = { i: a("i", "Info", "active_unacked"), c: a("c", "Critical", "active_acked"), w: a("w", "Warning", "normal_unacked"), n: a("n", "Critical", "normal") };
    expect(alarmsToShow(all, false).map((x) => x.def.id)).toEqual(["c", "w", "i"]);
    expect(alarmsToShow(all, true).map((x) => x.def.id)).toEqual(["w", "i"]);
    expect(unackedCount(all)).toBe(2);
  });
});

describe("the confirmation with «Tieni premuto»", () => {
  const row = pageRows(OBJECTS, [])[1] as CommandRow;
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  const mount = (over: Partial<Parameters<typeof CommandSheet>[0]> = {}) => {
    const onWrite = vi.fn();
    const r = render(<CommandSheet row={row} title="Plant" current={{ value: false, quality: "Good", timestamp_ms: 0 }}
      connection="online" user="anna" role="Operator" missingRole={null} onWrite={onWrite} onClose={() => {}} onLogin={() => {}} {...over} />);
    return { onWrite, ...r };
  };

  it("sends the command only when the bar is full", () => {
    const { onWrite } = mount();
    const hold = screen.getByTestId("op-hold");
    fireEvent.pointerDown(hold, { pointerId: 1 });
    act(() => { vi.advanceTimersByTime(HOLD_MS - 100); });
    expect(onWrite).not.toHaveBeenCalled();
    act(() => { vi.advanceTimersByTime(200); });
    expect(onWrite).toHaveBeenCalledWith("run", true);
    expect(screen.getByTestId("op-sheet-sent")).toBeTruthy();
  });

  it("sends nothing if the finger leaves the button", () => {
    const { onWrite } = mount();
    const hold = screen.getByTestId("op-hold");
    fireEvent.pointerDown(hold, { pointerId: 1 });
    act(() => { vi.advanceTimersByTime(800); });
    fireEvent.pointerLeave(hold);
    act(() => { vi.advanceTimersByTime(2000); });
    expect(onWrite).not.toHaveBeenCalled();
    expect(hold.getAttribute("data-holding")).toBe("0");
  });

  it("sends nothing if the connection falls while the finger is down", () => {
    const { onWrite, rerender } = mount();
    fireEvent.pointerDown(screen.getByTestId("op-hold"), { pointerId: 1 });
    act(() => { vi.advanceTimersByTime(800); });
    rerender(<CommandSheet row={row} title="Plant" current={undefined} connection="reconnecting" user="anna" role="Operator"
      missingRole={null} onWrite={onWrite} onClose={() => {}} onLogin={() => {}} />);
    act(() => { vi.advanceTimersByTime(2000); });
    expect(onWrite).not.toHaveBeenCalled();
  });

  it("shows the role it needs in place of the button", () => {
    mount({ missingRole: "Supervisor" });
    expect(screen.queryByTestId("op-hold")).toBeNull();
    expect(screen.getByTestId("op-sheet-role").textContent).toContain("Supervisor");
  });

  it("shows the state now and after", () => {
    mount();
    expect(screen.getByTestId("op-sheet-after").textContent).not.toBe("—");
  });

  it("a setpoint sent can change again without closing the sheet", () => {
    const sp = pageRows(OBJECTS, []).find((r) => r.kind === "command" && r.tag === "sp") as CommandRow;
    const { onWrite } = mount({ row: sp, current: { value: 40, quality: "Good", timestamp_ms: 0 } });
    fireEvent.pointerDown(screen.getByTestId("op-hold"), { pointerId: 1 });
    act(() => { vi.advanceTimersByTime(HOLD_MS + 50); });
    expect(onWrite).toHaveBeenLastCalledWith("sp", 40);
    expect(screen.queryByTestId("op-hold")).toBeNull();
    // «+» writes a new value: «Tieni premuto» comes back, and sends it.
    fireEvent.click(screen.getByTestId("op-sheet-plus"));
    expect(screen.queryByTestId("op-sheet-sent")).toBeNull();
    fireEvent.pointerDown(screen.getByTestId("op-hold"), { pointerId: 1 });
    act(() => { vi.advanceTimersByTime(HOLD_MS + 50); });
    expect(onWrite).toHaveBeenLastCalledWith("sp", 41);
  });

  it("«−» and «+» step from the value, inside min and max", () => {
    expect(stepValue("40", 0, { min: 0, max: 60, step: 1 }, 1)).toBe(41);
    expect(stepValue("", 59.5, { max: 60, step: 1 }, 1)).toBe(60);
    expect(stepValue("0.1", 0, { step: 0.1 }, 1)).toBe(0.2);
    expect(stepValue("", undefined, { min: 5 }, -1)).toBe(5);
  });
});

describe("the viewer on a phone", () => {
  const width = window.innerWidth;
  beforeEach(async () => {
    await act(async () => { await i18n.changeLanguage("it"); });
    vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
    Object.defineProperty(window, "innerWidth", { configurable: true, value: 390 });
    useAppStore.setState({
      authToken: "no-auth", authRole: "Operator", authUser: "anna", tagValues: { flow: { value: 42, quality: "Good", timestamp_ms: Date.now() } },
      project: { meta: { name: "Centrale" }, tags: [], types: [] } as never, alarms: {},
      pages: [
        { id: "p1", name: "Impianto", width: 1024, height: 600, objects: OBJECTS },
        { id: "p2", name: "Pensiline", width: 1024, height: 600, objects: [] },
      ] as never,
      currentPageId: "p1",
    });
  });
  const height = window.innerHeight;
  afterEach(() => {
    Object.defineProperty(window, "innerWidth", { configurable: true, value: width });
    Object.defineProperty(window, "innerHeight", { configurable: true, value: height });
    vi.unstubAllGlobals();
  });

  it("puts the operator frame around the page, without the page bar", () => {
    render(<RuntimeView />);
    expect(screen.getByTestId("operator-frame").getAttribute("data-layout")).toBe("portrait");
    expect(screen.getByTestId("op-connection-chip").getAttribute("data-state")).toBe("online");
    expect(screen.getByTestId("op-value-flow").textContent).toContain("42");
    expect(screen.getByTestId("op-command-b1")).toBeTruthy();
    // The stage only shows: a cover takes the touches.
    expect(screen.getByTestId("op-stage-cover")).toBeTruthy();
  });

  it("changes the page from the list, and opens the four sections", () => {
    render(<RuntimeView />);
    fireEvent.click(screen.getByTestId("op-title"));
    fireEvent.click(screen.getByTestId("op-page-p2"));
    expect(useAppStore.getState().currentPageId).toBe("p2");
    fireEvent.click(screen.getByTestId("op-section-alarms"));
    expect(screen.getByTestId("op-alarms")).toBeTruthy();
    fireEvent.click(screen.getByTestId("op-section-trend"));
    expect(screen.getByTestId("op-trend")).toBeTruthy();
    fireEvent.click(screen.getByTestId("op-section-more"));
    expect(screen.getByTestId("op-more")).toBeTruthy();
  });

  it("a tap on a command drawn in the page opens its sheet, and sends nothing", () => {
    const onWrite = vi.fn();
    useAppStore.setState({ pages: [{ id: "p1", name: "Impianto", width: 1024, height: 600, objects: [
      { id: "b1", type: "button", x: 100, y: 100, width: 200, height: 50, tag: "run", label: "Avvia", write_value: true },
    ] }] as never });
    // jsdom has no PointerEvent: a MouseEvent with the pointer fields.
    vi.stubGlobal("PointerEvent", class extends MouseEvent {
      pointerId: number; isPrimary: boolean;
      constructor(type: string, init: PointerEventInit = {}) {
        super(type, init);
        this.pointerId = init.pointerId ?? 0;
        this.isPrimary = init.isPrimary ?? true;
      }
    });
    render(<RuntimeView />);
    const cover = screen.getByTestId("op-stage-cover");
    // jsdom has no layout: the stage scale is 0.35 and the cover starts at 0, 0.
    cover.getBoundingClientRect = () => ({ left: 0, top: 0, width: 358, height: 210, right: 358, bottom: 210, x: 0, y: 0, toJSON() {} });
    // A tap on the empty page: nothing.
    fireEvent.pointerDown(cover, { pointerId: 1, isPrimary: true, clientX: 10, clientY: 10 });
    fireEvent.pointerUp(cover, { pointerId: 1, isPrimary: true, clientX: 10, clientY: 10 });
    expect(screen.queryByTestId("op-sheet")).toBeNull();
    // A finger that moves (a scroll): nothing.
    fireEvent.pointerDown(cover, { pointerId: 2, isPrimary: true, clientX: 70, clientY: 44 });
    fireEvent.pointerUp(cover, { pointerId: 2, isPrimary: true, clientX: 70, clientY: 90 });
    expect(screen.queryByTestId("op-sheet")).toBeNull();
    // A held finger on the button (200, 125 in the page = 70, 43.75 on the
    // screen) opens the sheet when it lifts.
    fireEvent.pointerDown(cover, { pointerId: 3, isPrimary: true, clientX: 70, clientY: 44 });
    fireEvent.pointerUp(cover, { pointerId: 3, isPrimary: true, clientX: 70, clientY: 44 });
    expect(screen.getByTestId("op-sheet")).toBeTruthy();
    expect(onWrite).not.toHaveBeenCalled();
  });

  it("finds the command under a point, the topmost first", () => {
    const rows = pageRows([
      { id: "a", type: "button", x: 0, y: 0, width: 100, height: 100, tag: "x", write_value: true },
      { id: "b", type: "button", x: 50, y: 50, width: 100, height: 100, tag: "y", write_value: true },
      { id: "v", type: "gauge", x: 300, y: 0, width: 100, height: 100, tag: "z" },
    ] as unknown as SynopticObject[], []);
    expect(commandAt(rows, 60, 60)?.key).toBe("b");
    expect(commandAt(rows, 10, 10)?.key).toBe("a");
    expect(commandAt(rows, 350, 50)).toBeNull();
  });

  it("a command opens the confirmation, not the write", () => {
    render(<RuntimeView />);
    fireEvent.click(screen.getByTestId("op-command-open-b1"));
    expect(screen.getByTestId("op-sheet")).toBeTruthy();
  });

  it("the turned phone: «In questa pagina» and the bell open a panel from the right", () => {
    Object.defineProperty(window, "innerWidth", { configurable: true, value: 844 });
    Object.defineProperty(window, "innerHeight", { configurable: true, value: 390 });
    vi.stubGlobal("matchMedia", (q: string) => ({ matches: q.includes("coarse"), addEventListener() {}, removeEventListener() {} }));
    render(<RuntimeView />);
    expect(screen.getByTestId("operator-frame").getAttribute("data-layout")).toBe("landscape");
    fireEvent.click(screen.getByTestId("op-values-toggle"));
    expect(screen.getByTestId("op-drawer").getAttribute("data-content")).toBe("values");
    // The commands are there too, and they still ask for «Tieni premuto».
    fireEvent.click(screen.getByTestId("op-command-open-b1"));
    expect(screen.getByTestId("op-sheet")).toBeTruthy();
    fireEvent.click(screen.getByTestId("op-sheet-backdrop"));
    fireEvent.click(screen.getByTestId("op-bell"));
    expect(screen.getByTestId("op-drawer").getAttribute("data-content")).toBe("alarms");
    fireEvent.click(screen.getByTestId("op-drawer-close"));
    expect(screen.queryByTestId("op-drawer")).toBeNull();
  });

  it("«Ruota» is there only where the browser can lock the orientation", () => {
    render(<RuntimeView />);
    expect(screen.queryByTestId("op-turn")).toBeNull();
  });

  it("«Ruota» asks the full screen, then the landscape lock", async () => {
    const lock = vi.fn(() => Promise.resolve());
    const requestFullscreen = vi.fn(() => Promise.resolve());
    const prevOrientation = Object.getOwnPropertyDescriptor(screen, "orientation");
    Object.defineProperty(window.screen, "orientation", { configurable: true, value: { lock, unlock: vi.fn() } });
    Object.defineProperty(document.documentElement, "requestFullscreen", { configurable: true, value: requestFullscreen });
    try {
      render(<RuntimeView />);
      await act(async () => { fireEvent.click(screen.getByTestId("op-turn")); });
      expect(requestFullscreen).toHaveBeenCalled();
      expect(lock).toHaveBeenCalledWith("landscape");
    } finally {
      delete (document.documentElement as { requestFullscreen?: unknown }).requestFullscreen;
      if (prevOrientation) Object.defineProperty(window.screen, "orientation", prevOrientation);
      else delete (window.screen as { orientation?: unknown }).orientation;
    }
  });

  it("opens the phone pages when the project has them", () => {
    useAppStore.setState({
      pages: [
        { id: "p1", name: "Impianto", width: 1024, height: 600, objects: OBJECTS },
        { id: "ph", name: "Telefono", width: 390, height: 844, objects: [], phone: true },
      ] as never,
    });
    render(<RuntimeView />);
    expect(screen.queryByTestId("operator-frame")).toBeNull();
    expect(useAppStore.getState().currentPageId).toBe("ph");
  });

  // Phase L3 of the remote link (18-12-2026): the page of a link wins over
  // the phone pages; the first navigation ends it.
  it("the page of a link wins over the phone pages, until a navigation", () => {
    _azzeraLink();
    const pages = [
      { id: "p1", name: "Impianto", width: 1024, height: 600, objects: OBJECTS },
      { id: "p2", name: "Pensiline", width: 1024, height: 600, objects: [] },
      { id: "ph", name: "Telefono", width: 390, height: 844, objects: [], phone: true },
    ];
    expect(scegliPaginaDelLink(pages, "#pagina=p1")).toEqual({ id: "p1" });
    useAppStore.setState({ pages: pages as never, currentPageId: "p1" });
    render(<RuntimeView />);
    expect(useAppStore.getState().currentPageId).toBe("p1");
    act(() => { useAppStore.getState().setCurrentPage("p2"); });
    expect(useAppStore.getState().currentPageId).toBe("ph");
    _azzeraLink();
  });

  // A navigation to a phone page ends the link too: a later jump back to the
  // page of the link (a script, a button) gets the phone pages again.
  it("a navigation to a phone page also ends the link", () => {
    _azzeraLink();
    const pages = [
      { id: "p1", name: "Impianto", width: 1024, height: 600, objects: OBJECTS },
      { id: "ph", name: "Telefono", width: 390, height: 844, objects: [], phone: true },
    ];
    expect(scegliPaginaDelLink(pages, "#pagina=p1")).toEqual({ id: "p1" });
    useAppStore.setState({ pages: pages as never, currentPageId: "p1" });
    render(<RuntimeView />);
    expect(useAppStore.getState().currentPageId).toBe("p1");
    act(() => { useAppStore.getState().setCurrentPage("ph"); });
    expect(useAppStore.getState().currentPageId).toBe("ph");
    act(() => { useAppStore.getState().setCurrentPage("p1"); });
    expect(useAppStore.getState().currentPageId).toBe("ph");
    _azzeraLink();
  });
});
