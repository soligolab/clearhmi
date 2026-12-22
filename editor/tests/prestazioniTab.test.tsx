/** Istanza → Prestazioni (26-10-2026, piano «dove se ne va il tempo»): una
 *  colonna per lato, ognuna legge il suo; il viewer si mostra in fasi «per
 *  fotogramma», e un viewer che non ha risposto lo dice invece di tacere. */
import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, beforeEach, vi } from "vitest";

const { prestazioni } = vi.hoisted(() => ({ prestazioni: vi.fn() }));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, prestazioni } };
});

import { PrestazioniTab, p95, etichettaLavoro } from "../src/config/schede/PrestazioniTab";
import { useAppStore } from "../src/store";
import type { Prestazioni, VocePrestazioni } from "../src/api/client";

const voce = (nome: string, n: number, somma_ms: number, max_ms: number, secchi: number[]): VocePrestazioni =>
  ({ nome, n, somma_ms, max_ms, secchi });

const CON_VIEWER: Prestazioni = {
  runtime: { intervallo_s: 2, voci: [voce("sorgente.plc1", 20, 100, 9, [0, 0, 10, 10, 0, 0, 0, 0])] },
  viewer: {
    intervallo_s: 2,
    voci: [
      voce("giro", 100, 1200, 30, [0, 0, 0, 0, 90, 10, 0, 0]),
      voce("display", 100, 800, 12, [0, 0, 0, 60, 40, 0, 0, 0]),
      voce("canvas.tubo.corpo", 50, 200, 9, [0, 0, 10, 40, 0, 0, 0, 0]),
    ],
  },
  viewer_eta_s: 1,
};

describe("Istanza → Prestazioni", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    prestazioni.mockImplementation((remoto: boolean) =>
      Promise.resolve(remoto ? CON_VIEWER : { ...CON_VIEWER, viewer: null, viewer_eta_s: null }));
  });

  it("senza pannello una colonna sola, che dice che il viewer non ha risposto", async () => {
    useAppStore.setState({ remoteConnected: false } as never);
    render(<PrestazioniTab />);
    await waitFor(() => expect(prestazioni).toHaveBeenCalledWith(false));
    expect(screen.queryByTestId("colonna-remota")).toBeNull();
    expect(await screen.findByText(/viewer LVGL ha risposto|LVGL viewer has answered/)).toBeTruthy();
    expect(await screen.findByTestId("lavoro-sorgente.plc1")).toBeTruthy();
  });

  it("col pannello due colonne, e il viewer in fasi per fotogramma", async () => {
    useAppStore.setState({ remoteConnected: true, remoteUrl: "https://pannello:7444" } as never);
    render(<PrestazioniTab />);
    await waitFor(() => expect(prestazioni).toHaveBeenCalledWith(true));
    expect(prestazioni).toHaveBeenCalledWith(false);
    // 100 fotogrammi in 2 s: 50 al secondo; il giro medio 12 ms.
    expect((await screen.findByTestId("fps")).textContent).toMatch(/50.*12/);
    // Il corpo del tubo: 200 ms su 100 fotogrammi = 2 ms per fotogramma.
    expect((await screen.findByTestId("fase-canvas.tubo.corpo")).textContent).toMatch(/2\.0 ms/);
    expect(screen.queryByTestId("fase-giro"), "il giro sta nella riga in alto, non fra le fasi").toBeNull();
  });

  it("la barra è piena a un fotogramma del progetto, non a 16 ms", async () => {
    // Without pannello.fps: 20 per second, 50 ms per frame.
    useAppStore.setState({ remoteConnected: true, remoteUrl: "https://pannello:7444", project: { pannello: {} } } as never);
    const { unmount } = render(<PrestazioniTab />);
    expect((await screen.findAllByText(/su 50 ms|out of 50 ms/)).length).toBeGreaterThan(0);
    // display: 800 ms over 100 frames = 8 ms, i.e. 16 % of 50 ms (was 50 % of 16 ms).
    const riga = await screen.findByTestId("fase-display");
    expect(riga.querySelector('[style*="width: 16%"]')).not.toBeNull();
    unmount();
    // pannello.fps = 10 -> 100 ms.
    useAppStore.setState({ project: { pannello: { fps: 10 } } } as never);
    render(<PrestazioniTab />);
    expect((await screen.findAllByText(/su 100 ms|out of 100 ms/)).length).toBeGreaterThan(0);
  });

  it("il 95° percentile per eccesso, come in hmi-core", () => {
    expect(p95(voce("x", 100, 0, 40, [0, 95, 0, 0, 0, 0, 5, 0]))).toBe(2);
    expect(p95(voce("x", 1, 90, 90, [0, 0, 0, 0, 0, 0, 0, 1]))).toBe(90);
    expect(p95(voce("x", 0, 0, 0, []))).toBe(0);
  });
});

describe("etichettaLavoro", () => {
  it("nomina una sorgente col thread su cui gira", () => {
    expect(etichettaLavoro("sorgente.modbus.linea1")).toBe("hmi-modbus · linea1");
    expect(etichettaLavoro("sorgente.opcua.plc-nord")).toBe("hmi-opcua · plc-nord");
    // L'id può contenere punti: tutto quello che segue il tipo è l'id.
    expect(etichettaLavoro("sorgente.mqtt.casa.piano.terra")).toBe("hmi-mqtt · casa.piano.terra");
  });

  it("lascia stare i lavori che non sono sorgenti", () => {
    for (const n of ["derivati", "allarmi", "ws.tags", "storico.anello", "storico.scrittura", "script.s1"]) {
      expect(etichettaLavoro(n)).toBe(n);
    }
  });
});
