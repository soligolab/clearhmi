/** Configurazione → Energia (05-12-2026, plan docs/plans/2026-11-01-gestione-energia.md,
 *  phase 1): the tree of the consumers, the counter proposed for a power, the save. */
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

const m = vi.hoisted(() => ({ saveEnergy: vi.fn(), energyStatus: vi.fn() }));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, ...m } };
});

import "../src/i18n/index";
import i18n from "../src/i18n/index";
import { useAppStore } from "../src/store";
import { EnergyTab } from "../src/config/schede/EnergyTab";
import {
  counterFor, flatten, idFrom, indentNode, moveNode, outdentNode, removeNode,
} from "../src/config/energia/energyModel";
import type { EnergyNode } from "../src/types";

const tree: EnergyNode[] = [
  { id: "garage", name: "Garage", children: [{ id: "printer", power_tag: "printer_plug.power" }] },
  { id: "tv", power_tag: "plug.tv.power" },
  { id: "hob", power_tag: "plug.hob.power" },
];
const project = {
  meta: { name: "casa", version: "0.1.0" },
  tags: [{ id: "plug.tv", type_ref: "smart_plug" }, { id: "printer_plug.power", data_type: "f64" },
    { id: "printer_plug.energy_total", data_type: "f64" }, { id: "printer_plug.energy_today", data_type: "f64" }],
  types: [{ id: "smart_plug", members: [{ name: "power", data_type: "f64", unit: "W" }, { name: "energy", data_type: "f64", unit: "kWh" }] }],
  sources: [], alarms: [], functions: [],
} as never;

describe("energyModel", () => {
  it("ids from names, never twice", () => {
    expect(idFrom("Piano cottura", new Set())).toBe("piano_cottura");
    expect(idFrom("TV", new Set(["tv"]))).toBe("tv_2");
  });

  it("the tree moves: up, into the node above, out of it, away", () => {
    expect(moveNode(tree, [2], -1).map((n) => n.id)).toEqual(["garage", "hob", "tv"]);
    const inside = indentNode(tree, [1]); // tv into garage
    expect(inside.map((n) => n.id)).toEqual(["garage", "hob"]);
    expect(inside[0].children!.map((n) => n.id)).toEqual(["printer", "tv"]);
    const out = outdentNode(tree, [0, 0]); // printer out of garage
    expect(out.map((n) => n.id)).toEqual(["garage", "printer", "tv", "hob"]);
    expect(flatten(removeNode(tree, [0])).map((p) => p.node.id)).toEqual(["tv", "hob"]);
  });

  it("proposes the counter of the same device, the plain one first", () => {
    expect(counterFor("plug.tv.power", project)).toEqual(["plug.tv.energy"]);
    expect(counterFor("printer_plug.power", project)[0]).toBe("printer_plug.energy_total");
    expect(counterFor("plug.hob.power", project)).toEqual([]);
    // Two devices that share a prefix: no proposal.
    const flat = { ...(project as object), tags: [{ id: "p10.heater_w", data_type: "f64" }, { id: "p10.lamp_kwh", data_type: "f64" }] } as never;
    expect(counterFor("p10.heater_w", flat)).toEqual([]);
  });
});

describe("EnergyTab", () => {
  beforeEach(() => {
    m.saveEnergy.mockReset().mockResolvedValue(undefined);
    m.energyStatus.mockReset().mockResolvedValue({ elements: [], minute_days: 365 });
    useAppStore.setState({ project: { ...(project as object), energy: { consumers: tree } } as never, tagValues: {} });
  });

  it("proposes the counter, and the save writes the section", async () => {
    render(<EnergyTab />);
    fireEvent.click(screen.getByTestId("energy-tv-propose"));
    expect(screen.queryByTestId("energy-tv-propose")).toBeNull();
    fireEvent.click(screen.getByTestId("energy-add-grid"));
    const flush = useAppStore.getState().pendingSections.energy;
    expect(flush).toBeTruthy();
    await flush!();
    await waitFor(() => expect(m.saveEnergy).toHaveBeenCalled());
    const saved = m.saveEnergy.mock.calls[0][0];
    expect(saved.grid.id).toBe("grid");
    expect(saved.consumers[1]).toMatchObject({ id: "tv", counter_tag: "plug.tv.energy" });
  });

  it("shows the power and today of a node when the engine writes them", () => {
    useAppStore.setState({ tagValues: {
      "energy.tv.power": { value: 412, quality: "Good", timestamp_ms: 1 },
      "energy.tv.today": { value: 1.234, quality: "Good", timestamp_ms: 1 },
    } } as never);
    render(<EnergyTab />);
    expect(screen.getByTestId("energy-live-tv").textContent).toContain("412 W");
    expect(screen.getByTestId("energy-live-tv").textContent).toContain("1.23");
  });

  it("an empty section saves as nothing", async () => {
    useAppStore.setState({ project: { ...(project as object), energy: { consumers: [{ id: "item" }] } } as never });
    render(<EnergyTab />);
    fireEvent.click(screen.getAllByTitle(i18n.t("energyTab.remove")).at(-1)!);
    await useAppStore.getState().pendingSections.energy!();
    expect(m.saveEnergy).toHaveBeenCalledWith(null);
  });
});
