/** Phase 4 of docs/plans/2026-12-05-valori-live-dei-dispositivi.md
 *  (09-12-2026): the rows of a Modbus device edit their variable, and the
 *  «Value» column is the variable, or its preview while it does not exist.
 *  The drafts of the variables and of the types are in the store: the Tags
 *  tab sees a change made from a row, and the Save writes it also when the
 *  Tags tab never opened. */
import { fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  chiamate: [] as string[],
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return {
    ...actual,
    api: {
      ...actual.api,
      getProjectFingerprint: vi.fn(async () => ({ sha256: "IMPRONTA", computed_at_ms: 0 })),
      updateTypes: vi.fn(async () => { m.chiamate.push("types"); }),
      updateTags: vi.fn(async () => { m.chiamate.push("tags"); }),
      updateSources: vi.fn(async () => { m.chiamate.push("sources"); }),
      saveSynoptic: vi.fn(async () => {}),
      projectFindings: vi.fn(async () => []),
    },
  };
});

import "../src/i18n";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import { TabellaRegistriModbus } from "@/config/sorgenti/TabellaRegistriModbus";
import { TagsTab } from "@/config/schede/TagsTab";
import type { ProjectInfo, RegisterMapping } from "@/types";

const progetto = {
  meta: { name: "prova", version: "0.1.0" },
  tags: [{ id: "temperatura", description: "", data_type: "f32", decimals: 1, unit: "°C" }],
  types: [], sources: [], alarms: [], functions: [],
} as unknown as ProjectInfo;

const reg = (o: Partial<RegisterMapping>): RegisterMapping => ({ tag: "x", address: 0, scale: 1, ...o });
const tabella = (registri: RegisterMapping[], results: { value?: unknown }[] = []) => (
  <TabellaRegistriModbus registri={registri} setRegister={() => {}} removeRegister={() => {}} onQuickCreate={() => {}}
    live={{ results, error: null, running: true, setRunning: () => {} }} />
);

beforeEach(() => {
  m.chiamate.length = 0;
  vi.clearAllMocks();
  useAppStore.setState({
    project: structuredClone(progetto), tagsDraft: null, typesDraft: null, tagInAttesa: [], catalogImports: [],
    pendingSections: {}, tagValues: {}, configTab: "tags", configFocus: null, authRole: "Admin", saveStatus: "idle",
  });
});

describe("the Value column", () => {
  it("is the variable when it is on the panel, with the decimals and the unit of the draft", () => {
    useAppStore.setState({ tagValues: { temperatura: { value: 21.456, quality: "Good", timestamp_ms: 5 } } });
    render(tabella([reg({ tag: "temperatura", formato: "f32" })], [{ value: 99 }]));
    const cell = screen.getByTestId("modbus-live-value");
    expect(cell.dataset.source).toBe("tag");
    expect(cell.textContent).toBe("21.5 °C");
    // Decimals are for the display only: the change shows on the tag at once.
    fireEvent.click(screen.getByTestId("modbus-row-meta-0"));
    fireEvent.click(screen.getByTestId("meta-unit-temperatura"));
    fireEvent.mouseDown(screen.getByTestId("meta-unit-temperatura-opt-K"));
    expect(screen.getByTestId("modbus-live-value").textContent).toBe("21.5 K");
    expect(useAppStore.getState().tagsDraft?.rows[0].unit).toBe("K");
  });

  it("is a preview while the variable does not exist: the read value with the scaling of the draft", () => {
    useAppStore.getState().aggiungiTagInAttesa({
      id: "livello", description: "", data_type: "f32", raw_min: 0, raw_max: 27648, eng_min: 0, eng_max: 100, decimals: 0, unit: "%",
    });
    render(tabella([reg({ tag: "livello", formato: "f32" })], [{ value: 13824 }]));
    const cell = screen.getByTestId("modbus-live-value");
    expect(cell.dataset.source).toBe("preview");
    expect(cell.style.fontStyle).toBe("italic");
    expect(cell.textContent).toBe("50 %");
  });

  it("is a preview when the draft changes the scaling: the tag on the panel has the old one", () => {
    useAppStore.setState({ tagValues: { temperatura: { value: 20, quality: "Good", timestamp_ms: 5 } } });
    useAppStore.getState().putTagsDraft([{ ...progetto.tags[0], raw_min: 0, raw_max: 100, eng_min: 0, eng_max: 10 }]);
    render(tabella([reg({ tag: "temperatura", formato: "f32" })], [{ value: 50 }]));
    const cell = screen.getByTestId("modbus-live-value");
    expect(cell.dataset.source).toBe("preview");
    expect(cell.textContent).toBe("5.0 °C");
  });
});

describe("the buttons of a row", () => {
  it("a name declared nowhere: the description makes a waiting variable of the type of the row", () => {
    render(tabella([reg({ tag: "pompa.giri" })]));
    fireEvent.change(screen.getByTestId("modbus-row-description-0"), { target: { value: "Giri della pompa" } });
    expect(useAppStore.getState().tagInAttesa).toEqual([
      expect.objectContaining({ id: "pompa.giri", description: "Giri della pompa", data_type: "i16" }),
    ]);
  });

  it("λ only for a flat variable; the panel says that the device writes it too", () => {
    useAppStore.getState().putTagsDraft([{ ...progetto.tags[0], expression: "1" }]);
    render(tabella([reg({ tag: "temperatura", formato: "f32" })]));
    fireEvent.click(screen.getByTestId("modbus-row-expr-0"));
    expect(screen.getByTestId("expr-driver-temperatura")).toBeTruthy();
  });

  it("the Tags tab opened later sees the change made from the row", () => {
    render(tabella([reg({ tag: "temperatura", formato: "f32" })]));
    fireEvent.change(screen.getByTestId("modbus-row-description-0"), { target: { value: "Aria" } });
    const vista = render(<TagsTab scheda="tags" />);
    expect(within(vista.container).getByTestId("descrizione-0").textContent).toBe("Aria");
    expect(useAppStore.getState().tagsDraft?.rows[0].description).toBe("Aria");
  });
});

describe("the Save", () => {
  it("writes the drafts with the Tags tab never opened: types, then tags, then sources", async () => {
    // The Protocols tab registers first: the order still puts it last.
    useAppStore.getState().registerPendingSection("sources", async () => { await api.updateSources([]); });
    useAppStore.getState().putTagsDraft([{ ...progetto.tags[0], unit: "K" }]);
    useAppStore.getState().putTypesDraft([{ id: "pompa", description: "", members: [{ name: "giri", data_type: "i16" }] }]);
    await useAppStore.getState().saveAll();
    expect(m.chiamate).toEqual(["types", "tags", "sources"]);
    expect((api.updateTags as ReturnType<typeof vi.fn>).mock.calls[0][0][0]).toMatchObject({ id: "temperatura", unit: "K" });
    expect(useAppStore.getState().tagsDraft).toBeNull();
    expect(useAppStore.getState().typesDraft).toBeNull();
    expect(useAppStore.getState().project?.tags[0].unit).toBe("K");
  });
});
