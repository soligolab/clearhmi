/** Configurazione → Report (P3, 26-10-2026). */
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, expect, it, beforeEach, vi } from "vitest";
import "../src/i18n";

const { reports, generaReport, saveReports, previewReport, listProjectImages } = vi.hoisted(() => ({
  previewReport: vi.fn(),
  listProjectImages: vi.fn(),
  reports: vi.fn(),
  generaReport: vi.fn().mockResolvedValue([{ nome: "giorno-20261026-0600.pdf", dimensione: 2048, quando_ms: 0 }]),
  saveReports: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, reports, generaReport, saveReports, previewReport, listProjectImages } };
});

import { ReportsTab } from "../src/config/schede/ReportsTab";
import { useAppStore } from "../src/store";

const giorno = { id: "giorno", periodo: "giorno" as const, tags: ["temp"] };

// The Save is in the fixed header: the tab registers its draft in the store.
// The tests take the registered function and call it.
let saver: (() => Promise<void>) | null = null;
const save = async () => {
  await waitFor(() => expect(saver).not.toBeNull());
  await saver!();
};

describe("i report programmati nell'IDE", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    saver = null;
    previewReport.mockResolvedValue(new Blob(["%PDF-1.4"], { type: "application/pdf" }));
    listProjectImages.mockResolvedValue([{ name: "logo.png", size_bytes: 10 }, { name: "icon.svg", size_bytes: 10 }]);
    // jsdom has no object URLs.
    URL.createObjectURL = vi.fn(() => "blob:preview");
    URL.revokeObjectURL = vi.fn();
    reports.mockResolvedValue([{ ...giorno, programmati: false, file: [{ nome: "giorno-20261025-0600.pdf", dimensione: 4096, quando_ms: 0 }] }]);
    useAppStore.setState({
      project: { meta: { name: "p", version: "1" }, tags: [{ id: "temp", data_type: "f32" }], sources: [], alarms: [], functions: [], reports: [giorno] } as never,
      remoteConnected: true, remoteUrl: "https://sws.soligo.net/dev/tc620",
      registerPendingSection: (_k: string, fn: (() => Promise<void>) | null) => { saver = fn; },
    });
  });

  it("con un pannello collegato mostra i suoi file e «Genera ora» parla con lui", async () => {
    render(<ReportsTab />);
    expect(await screen.findByText("giorno-20261025-0600.pdf")).toBeTruthy();
    expect(reports).toHaveBeenCalledWith(true);
    fireEvent.click(screen.getByTestId("report-genera"));
    await waitFor(() => expect(generaReport).toHaveBeenCalledWith(true, "giorno"));
  });

  it("una modifica non salvata spegne «Genera ora», e un report nuovo ha il suo id", async () => {
    render(<ReportsTab />);
    fireEvent.click(screen.getByTestId("report-nuovo"));
    expect(await screen.findByTestId("report-report_2")).toBeTruthy();
    expect((screen.getByTestId("report-genera") as HTMLButtonElement).disabled).toBe(true);
  });

  // Phase R4 (15-12-2026): sections, look, preview.
  it("«Change to sections» moves the tags, the step and the alarms into three sections", async () => {
    render(<ReportsTab />);
    expect(screen.getByTestId("report-tags")).toBeTruthy();
    fireEvent.click(screen.getByTestId("report-to-sections"));
    expect(screen.getByTestId("section-0").getAttribute("data-type")).toBe("statistics");
    expect(screen.getByTestId("section-1").getAttribute("data-type")).toBe("table");
    expect(screen.getByTestId("section-2").getAttribute("data-type")).toBe("alarms");
    // One place for each datum: the old fields are not there any more.
    expect(screen.queryByTestId("report-tags")).toBeNull();
    await save();
    expect(saveReports).toHaveBeenCalled();
    expect(saveReports.mock.calls[0][0][0]).toEqual({
      id: "giorno", periodo: "giorno", tags: [],
      sections: [{ type: "statistics", tags: ["temp"] }, { type: "table", tags: ["temp"] }, { type: "alarms" }],
    });
  });

  it("a section is added, moved and removed; without sections the simple form comes back", async () => {
    useAppStore.setState((s) => ({ project: { ...s.project!, reports: [{ ...giorno, tags: [], sections: [{ type: "alarms" as const }] }] } }));
    render(<ReportsTab />);
    fireEvent.change(screen.getByTestId("section-type"), { target: { value: "summary" } });
    fireEvent.click(screen.getByTestId("section-add"));
    expect(screen.getByTestId("section-1").getAttribute("data-type")).toBe("summary");
    fireEvent.click(screen.getByTestId("summary-add-row"));
    expect(screen.getByTestId("summary-row-0")).toBeTruthy();
    fireEvent.click(screen.getByTestId("section-up-1"));
    expect(screen.getByTestId("section-0").getAttribute("data-type")).toBe("summary");
    fireEvent.click(screen.getByTestId("section-remove-0"));
    fireEvent.click(screen.getByTestId("section-remove-0"));
    expect(screen.getByTestId("report-tags")).toBeTruthy();
  });

  it("the look lists only the PNG and JPEG images, and an empty look is not saved", async () => {
    render(<ReportsTab />);
    const logo = screen.getByTestId("report-logo") as HTMLSelectElement;
    await waitFor(() => expect(logo.options.length).toBe(2));
    fireEvent.change(logo, { target: { value: "images/logo.png" } });
    fireEvent.change(screen.getByTestId("report-orientation"), { target: { value: "portrait" } });
    fireEvent.change(logo, { target: { value: "" } });
    fireEvent.change(screen.getByTestId("report-orientation"), { target: { value: "landscape" } });
    await save();
    expect(saveReports).toHaveBeenCalled();
    expect(saveReports.mock.calls[0][0][0].look).toBeUndefined();
  });

  it("«PDF preview» sends the form as it is, not saved, and shows the PDF in a frame", async () => {
    render(<ReportsTab />);
    fireEvent.click(screen.getByTestId("report-to-sections"));
    fireEvent.click(screen.getByTestId("report-preview"));
    const frame = await screen.findByTestId("report-preview-frame");
    expect(previewReport).toHaveBeenCalledWith(true, expect.objectContaining({ id: "giorno", sections: expect.any(Array) }));
    expect(frame.querySelector("iframe")?.getAttribute("src")).toBe("blob:preview");
    expect(saveReports).not.toHaveBeenCalled();
  });
});
