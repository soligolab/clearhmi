/** The live values of a Modbus device before its tags exist (plan
 *  docs/plans/2026-12-05-valori-live-dei-dispositivi.md, phase 2). */
import { render, screen, fireEvent, act, renderHook } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const m = vi.hoisted(() => ({ modbusTestRead: vi.fn() }));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, ...m } };
});

import "../src/i18n/index";
import i18n from "../src/i18n/index";
import { TabellaRegistriModbus } from "../src/config/sorgenti/TabellaRegistriModbus";
import { testRow, useTestRead, TEST_READ_EVERY_MS } from "../src/config/sorgenti/useTestRead";
import type { DispositivoModbus, RegisterMapping } from "../src/types";

const reg = (o: Partial<RegisterMapping>): RegisterMapping => ({ tag: "x", address: 0, scale: 1, ...o });
const device = (registers: RegisterMapping[]) => ({ unit_id: 1, registers } as unknown as DispositivoModbus);

describe("testRow", () => {
  it("sends the wire format: a bit, a declared format, or the type of the tag", () => {
    expect(testRow(reg({ bit: 3 }), null)).toMatchObject({ bit: 3 });
    expect(testRow(reg({ formato: "f32", scale: 0.1 }), null)).toMatchObject({ formato: "f32", scale: 0.1 });
    const project = { tags: [{ id: "t", data_type: "i32" }], types: [] } as never;
    expect(testRow(reg({ tag: "t" }), project)).toMatchObject({ formato: "i32", area: "holding" });
    // A tag that does not exist yet: one register.
    expect(testRow(reg({ tag: "new.one" }), project)).toMatchObject({ formato: "u16" });
  });
});

describe("useTestRead", () => {
  beforeEach(() => { vi.useFakeTimers(); m.modbusTestRead.mockReset(); });
  afterEach(() => vi.useRealTimers());

  it("reads every 2 s, one request at a time, and stops with the button", async () => {
    let answer: (v: unknown) => void = () => {};
    m.modbusTestRead.mockImplementation(() => new Promise((r) => { answer = r; }));
    const d = device([reg({ formato: "u16" })]);
    const { result } = renderHook(() => useTestRead({ id: "bus", kind: "modbus_rtu" }, d, null));
    expect(m.modbusTestRead).toHaveBeenCalledTimes(1);
    // No answer yet: no second request, however long it takes.
    await act(async () => { await vi.advanceTimersByTimeAsync(TEST_READ_EVERY_MS * 3); });
    expect(m.modbusTestRead).toHaveBeenCalledTimes(1);
    await act(async () => { answer({ rows: [{ value: 42 }] }); });
    expect(result.current.results).toEqual([{ value: 42 }]);
    await act(async () => { await vi.advanceTimersByTimeAsync(TEST_READ_EVERY_MS); });
    expect(m.modbusTestRead).toHaveBeenCalledTimes(2);
    await act(async () => { answer({ rows: [{ value: 43 }] }); });
    act(() => result.current.setRunning(false));
    await act(async () => { await vi.advanceTimersByTimeAsync(TEST_READ_EVERY_MS * 5); });
    expect(m.modbusTestRead).toHaveBeenCalledTimes(2);
  });

  it("paused from outside (the commissioning window), it sends nothing and starts again after", async () => {
    m.modbusTestRead.mockResolvedValue({ rows: [{ value: 1 }] });
    const d = device([reg({ formato: "u16" })]);
    const { rerender } = renderHook(({ paused }) => useTestRead({ id: "bus" }, d, null, paused), { initialProps: { paused: true } });
    await act(async () => { await vi.advanceTimersByTimeAsync(TEST_READ_EVERY_MS * 5); });
    expect(m.modbusTestRead).not.toHaveBeenCalled();
    rerender({ paused: false });
    await act(async () => {});
    expect(m.modbusTestRead).toHaveBeenCalledTimes(1);
    rerender({ paused: true });
    await act(async () => { await vi.advanceTimersByTimeAsync(TEST_READ_EVERY_MS * 5); });
    expect(m.modbusTestRead).toHaveBeenCalledTimes(1);
  });

  it("a device that cannot be read says why", async () => {
    m.modbusTestRead.mockResolvedValue({ error: "apertura di /dev/ttyS1: busy" });
    const { result } = renderHook(() => useTestRead({ id: "bus" }, device([reg({})]), null));
    await act(async () => {});
    expect(result.current.error).toBe("apertura di /dev/ttyS1: busy");
  });
});

describe("the Value column", () => {
  it("green when read, the reason when not, and the button stops it", () => {
    const setRunning = vi.fn();
    render(<TabellaRegistriModbus registri={[reg({ tag: "a", formato: "f32" }), reg({ tag: "b", address: 40 })]}
      setRegister={() => {}} removeRegister={() => {}} onQuickCreate={() => {}}
      live={{ results: [{ value: 23.5 }, { error: "Illegal data address" }], error: null, running: true, setRunning }} />);
    const cells = screen.getAllByTestId("modbus-live-value");
    expect(cells[0].textContent).toBe("23.5");
    expect(cells[1].getAttribute("title")).toBe("Illegal data address");
    fireEvent.click(screen.getByTestId("modbus-live-toggle"));
    expect(setRunning).toHaveBeenCalledWith(false);
  });

  it("the error of the whole device is said above the table", () => {
    render(<TabellaRegistriModbus registri={[reg({})]} setRegister={() => {}} removeRegister={() => {}} onQuickCreate={() => {}}
      live={{ results: null, error: "no panel", running: true, setRunning: () => {} }} />);
    expect(screen.getByTestId("modbus-live-error").textContent).toBe(i18n.t("cfg.modbusLiveNotRead", { reason: "no panel" }));
  });
});
