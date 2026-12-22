/** La «Configurazione del modulo» nella card del dispositivo (25-10-2026): si
 *  vede per un dispositivo nato dal catalogo, offre solo i parametri da fissare,
 *  e la scelta finisce nel setup del dispositivo (e da lì al runtime).
 *  Dal 17-12-2026 (piano 2026-12-17-moduli-modbus-setup-e-messa-in-servizio,
 *  fase 1) legge anche il modulo: una volta all'apertura e a «Rileggi».
 *  Fase 2: «Applica ora» scrive la bozza nel modulo, solo per Admin. */
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import "../src/i18n";
import i18n from "../src/i18n";

const { voceCatalogo, statoSorgenti, modbusTestRead, modbusApplySetup, updateSources } = vi.hoisted(() => ({
  statoSorgenti: vi.fn().mockResolvedValue({}),
  modbusTestRead: vi.fn(),
  modbusApplySetup: vi.fn(),
  updateSources: vi.fn().mockResolvedValue(undefined),
  voceCatalogo: vi.fn().mockResolvedValue({
    id: "pixsys/mcm260x-5ad", marca: "Pixsys", modello: "MCM260X-5AD", origine: "prodotto",
    modbus: { setup_ritardato: { da: 2001, a: 2100, scostamento: 2000 } },
    registri: [
      { nome: "indirizzo_slave", indirizzo: 2, accesso: "rw", gruppo: "configurazione", setup: false },
      { nome: "tipo_sensore_ai1", indirizzo: 2021, accesso: "rw", gruppo: "configurazione",
        valori: { "0": { it: "disabilitato", en: "disabled" }, "12": { it: "PTC1K", en: "PTC1K" } } },
      { nome: "filtro_ai1", indirizzo: 2022, accesso: "rw", gruppo: "configurazione" },
      { nome: "rapporto_tv", indirizzo: 8, accesso: "rw", gruppo: "configurazione", formato: "f32" },
    ],
  }),
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, voceCatalogo, statoSorgenti, modbusTestRead, modbusApplySetup, updateSources } };
});

import { ProtocolsTab } from "../src/config/schede/ProtocolsTab";
import { useAppStore } from "../src/store";
import type { ParametroSetup } from "../src/types";

function apri(setup?: ParametroSetup[], authRole: "Admin" | "Supervisor" | null = null) {
  useAppStore.setState({
    authRole,
    project: { meta: { name: "p", version: "0.1.0" }, tags: [], types: [], alarms: [], functions: [], sources: [{
      kind: "modbus_rtu", id: "linea", device: "/dev/ttyS1", baud_rate: 19200, parity: "N", data_bits: 8, stop_bits: 1, poll_interval_ms: 1000,
      devices: [{ unit_id: 1, modello: "pixsys/mcm260x-5ad@1", registers: [], ...(setup ? { setup } : {}) }],
    }] } as never,
    configTab: "protocols", configFocus: "linea/1", elenchiConfig: {},
  });
  render(<ProtocolsTab />);
}

const valore = (id: string) => (screen.getByTestId(id) as HTMLSelectElement | HTMLInputElement).value;

describe("la configurazione del modulo", () => {
  beforeEach(async () => {
    await i18n.changeLanguage("it");
    modbusTestRead.mockReset();
    updateSources.mockClear();
    modbusTestRead.mockResolvedValue({ rows: [{ value: 0 }, { value: 5 }] });
  });

  it("offre i parametri del catalogo e la scelta entra nel setup", async () => {
    apri();
    const scelta = await screen.findByTestId("setup-tipo_sensore_ai1");
    expect(voceCatalogo).toHaveBeenCalledWith("pixsys/mcm260x-5ad");
    expect(screen.queryByTestId("setup-indirizzo_slave"), "indirizzo e baud non si fissano dal progetto").toBeNull();
    fireEvent.change(scelta, { target: { value: "12" } });
    await waitFor(() => expect(valore("setup-tipo_sensore_ai1")).toBe("12"));
    expect(useAppStore.getState().elenchiConfig.protocols![0].modificato).toBe(true);
  });

  it("all'apertura legge una volta il modulo, con le righe dei parametri", async () => {
    apri();
    await screen.findByTestId("setup-modulo-tipo_sensore_ai1");
    expect(modbusTestRead).toHaveBeenCalledTimes(1);
    const req = modbusTestRead.mock.calls[0][0];
    expect(req.unit_id).toBe(1);
    expect(req.source).toMatchObject({ id: "linea", baud_rate: 19200 });
    // Where the parameter is read (2021), not where it is written (4021); the f32 stays out.
    expect(req.rows).toEqual([
      { area: "holding", address: 2021, formato: "u16", scale: 1 },
      { area: "holding", address: 2022, formato: "u16", scale: 1 },
    ]);
    expect(screen.getByTestId("setup-modulo-tipo_sensore_ai1").textContent).toContain("0 — disabilitato");
    expect(screen.getByTestId("setup-modulo-filtro_ai1").textContent).toContain("5");
    // No polling: after a while it is still one read.
    await new Promise((r) => setTimeout(r, 50));
    expect(modbusTestRead).toHaveBeenCalledTimes(1);
  });

  it("segna dove il modulo è diverso dal progetto, non dove il parametro non è gestito", async () => {
    apri([{ nome: "tipo_sensore_ai1", indirizzo: 2021, valore: 12, indirizzo_scrittura: 4021 }]);
    await screen.findByTestId("setup-diverso-tipo_sensore_ai1");
    expect(screen.queryByTestId("setup-diverso-filtro_ai1"), "non gestito: nessun segno").toBeNull();
    expect(valore("setup-tipo_sensore_ai1"), "la tendina mostra il valore del progetto").toBe("12");
  });

  it("«Usa i valori del modulo» cambia solo la bozza", async () => {
    apri([{ nome: "tipo_sensore_ai1", indirizzo: 2021, valore: 12, indirizzo_scrittura: 4021 }]);
    fireEvent.click(await screen.findByTestId("setup-usa-modulo"));
    await waitFor(() => expect(valore("setup-tipo_sensore_ai1")).toBe("0"));
    // filtro_ai1 is not managed: it stays not managed (maintainer, 17-12-2026, choice B).
    expect(valore("setup-filtro_ai1")).toBe("");
    expect(screen.queryByTestId("setup-diverso-tipo_sensore_ai1")).toBeNull();
    expect(screen.queryByTestId("setup-usa-modulo"), "niente da copiare: il pulsante esce").toBeNull();
    expect(useAppStore.getState().elenchiConfig.protocols![0].modificato).toBe(true);
    // The saved project is untouched: the single Save persists.
    const salvato = useAppStore.getState().project!.sources![0] as unknown as { devices: { setup?: ParametroSetup[] }[] };
    expect(salvato.devices[0].setup).toEqual([{ nome: "tipo_sensore_ai1", indirizzo: 2021, valore: 12, indirizzo_scrittura: 4021 }]);
    expect(updateSources).not.toHaveBeenCalled();
  });

  it("«Rileggi» legge di nuovo", async () => {
    apri();
    await screen.findByTestId("setup-modulo-tipo_sensore_ai1");
    modbusTestRead.mockResolvedValue({ rows: [{ value: 12 }, { value: 5 }] });
    fireEvent.click(screen.getByTestId("setup-rileggi"));
    await waitFor(() => expect(screen.getByTestId("setup-modulo-tipo_sensore_ai1").textContent).toContain("12 — PTC1K"));
    expect(modbusTestRead).toHaveBeenCalledTimes(2);
  });

  it("senza pannello dice una riga quieta, e non segna niente", async () => {
    modbusTestRead.mockRejectedValue(new Error("Nessun pannello collegato"));
    apri([{ nome: "tipo_sensore_ai1", indirizzo: 2021, valore: 12, indirizzo_scrittura: 4021 }]);
    const riga = await screen.findByTestId("setup-lettura-errore");
    expect(riga.textContent).toContain("Nessun pannello collegato");
    expect(screen.queryByTestId("setup-modulo-tipo_sensore_ai1")).toBeNull();
    expect(screen.queryByTestId("setup-usa-modulo")).toBeNull();
  });

  it("un bus che non si legge e un parametro non letto", async () => {
    modbusTestRead.mockResolvedValue({ error: "port busy" });
    apri();
    expect((await screen.findByTestId("setup-lettura-errore")).textContent).toContain("port busy");
    modbusTestRead.mockResolvedValue({ rows: [{ error: "illegal address" }, { value: 5 }] });
    fireEvent.click(screen.getByTestId("setup-rileggi"));
    const riga = await screen.findByTestId("setup-modulo-tipo_sensore_ai1");
    expect(riga.textContent).toContain("non letto");
    expect(riga.getAttribute("title")).toBe("illegal address");
    expect(screen.queryByTestId("setup-lettura-errore")).toBeNull();
  });
});

describe("«Applica ora»", () => {
  const ai1: ParametroSetup = { nome: "tipo_sensore_ai1", indirizzo: 2021, valore: 12, indirizzo_scrittura: 4021 };
  const filtro: ParametroSetup = { nome: "filtro_ai1", indirizzo: 2022, valore: 9 };

  beforeEach(async () => {
    await i18n.changeLanguage("it");
    modbusTestRead.mockReset();
    modbusApplySetup.mockReset();
    modbusTestRead.mockResolvedValue({ rows: [{ value: 0 }, { value: 5 }] });
  });

  it("si vede solo per un Admin", async () => {
    apri([ai1], "Supervisor");
    await screen.findByTestId("setup-modulo-tipo_sensore_ai1");
    expect(screen.queryByTestId("setup-applica")).toBeNull();
  });

  it("senza parametri gestiti non scrive niente", async () => {
    apri(undefined, "Admin");
    const b = await screen.findByTestId("setup-applica");
    expect((b as HTMLButtonElement).disabled).toBe(true);
  });

  it("manda il setup della bozza col bus della bozza, e mostra l'esito sotto ogni parametro", async () => {
    modbusApplySetup.mockResolvedValue({ results: [
      { nome: "tipo_sensore_ai1", outcome: "written", old: 0, new: 12 },
      { nome: "filtro_ai1", outcome: "refused", error: "Illegal data value" },
    ] });
    apri([filtro], "Admin");
    // The draft changes first: «Applica ora» sends the draft, not the saved project.
    fireEvent.change(await screen.findByTestId("setup-tipo_sensore_ai1"), { target: { value: "12" } });
    await waitFor(() => expect(valore("setup-tipo_sensore_ai1")).toBe("12"));
    fireEvent.click(screen.getByTestId("setup-applica"));
    const scritto = await screen.findByTestId("setup-esito-tipo_sensore_ai1");
    expect(modbusApplySetup).toHaveBeenCalledTimes(1);
    const req = modbusApplySetup.mock.calls[0][0];
    expect(req.unit_id).toBe(1);
    expect(req.source).toMatchObject({ id: "linea", baud_rate: 19200 });
    expect(req.setup).toEqual([ai1, filtro]);
    expect(scritto.textContent).toBe("Scritto: da 0 — disabilitato a 12 — PTC1K");
    const rifiutato = screen.getByTestId("setup-esito-filtro_ai1");
    expect(rifiutato.textContent).toBe("Il modulo rifiuta il parametro");
    expect(rifiutato.getAttribute("title")).toBe("Illegal data value");
    // The project is not saved: the single Save stays the one that persists.
    expect(updateSources).not.toHaveBeenCalled();
  });

  it("sugli MCM260X avvisa di non spegnere il modulo per 10 s, e non rilegge subito", async () => {
    modbusApplySetup.mockResolvedValue({ results: [{ nome: "tipo_sensore_ai1", outcome: "written", old: 0, new: 12 }] });
    apri([ai1], "Admin");
    await screen.findByTestId("setup-modulo-tipo_sensore_ai1");
    fireEvent.click(screen.getByTestId("setup-applica"));
    expect((await screen.findByTestId("setup-ritardato-avviso")).textContent).toContain("10 s");
    expect(modbusTestRead).toHaveBeenCalledTimes(1);
  });

  it("un modulo senza salvataggio ritardato si rilegge dopo la scrittura, e l'avviso non c'è", async () => {
    voceCatalogo.mockResolvedValueOnce({
      id: "acme/modulo", marca: "Acme", modello: "Modulo", origine: "prodotto",
      registri: [{ nome: "tipo_sensore_ai1", indirizzo: 2021, accesso: "rw", gruppo: "configurazione" }],
    });
    modbusTestRead.mockResolvedValue({ rows: [{ value: 0 }] });
    modbusApplySetup.mockResolvedValue({ results: [{ nome: "tipo_sensore_ai1", outcome: "written", old: 0, new: 12 }] });
    apri([{ nome: "tipo_sensore_ai1", indirizzo: 2021, valore: 12 }], "Admin");
    await screen.findByTestId("setup-modulo-tipo_sensore_ai1");
    modbusTestRead.mockResolvedValue({ rows: [{ value: 12 }] });
    fireEvent.click(screen.getByTestId("setup-applica"));
    await waitFor(() => expect(screen.getByTestId("setup-modulo-tipo_sensore_ai1").textContent).toContain("12"));
    expect(modbusTestRead).toHaveBeenCalledTimes(2);
    expect(screen.getByTestId("setup-esito-tipo_sensore_ai1").textContent).toBe("Scritto: da 0 a 12");
    expect(screen.queryByTestId("setup-ritardato-avviso")).toBeNull();
  });

  it("già uguale, nessuna risposta, e l'esito sparisce quando la bozza cambia", async () => {
    modbusApplySetup.mockResolvedValue({ results: [
      { nome: "tipo_sensore_ai1", outcome: "unchanged", value: 12 },
      { nome: "filtro_ai1", outcome: "no_answer" },
    ] });
    apri([ai1, filtro], "Admin");
    await screen.findByTestId("setup-modulo-tipo_sensore_ai1");
    fireEvent.click(screen.getByTestId("setup-applica"));
    expect((await screen.findByTestId("setup-esito-tipo_sensore_ai1")).textContent).toBe("Già uguale, non scritto");
    expect(screen.getByTestId("setup-esito-filtro_ai1").textContent).toBe("Nessuna risposta");
    expect(screen.queryByTestId("setup-ritardato-avviso"), "niente scritto: niente avviso").toBeNull();
    fireEvent.change(screen.getByTestId("setup-tipo_sensore_ai1"), { target: { value: "0" } });
    await waitFor(() => expect(screen.queryByTestId("setup-esito-tipo_sensore_ai1")).toBeNull());
  });

  it("un rifiuto della richiesta dice il motivo", async () => {
    modbusApplySetup.mockRejectedValue(new Error("Un'altra scrittura dei moduli è in corso su questa linea."));
    apri([ai1], "Admin");
    await screen.findByTestId("setup-modulo-tipo_sensore_ai1");
    fireEvent.click(screen.getByTestId("setup-applica"));
    expect((await screen.findByTestId("setup-applica-errore")).textContent).toContain("in corso su questa linea");
    expect(screen.queryByTestId("setup-esito-tipo_sensore_ai1")).toBeNull();
  });

  it("un bus che non si raggiunge dice il motivo", async () => {
    modbusApplySetup.mockResolvedValue({ error: "apertura di /dev/ttyS1: busy" });
    apri([ai1], "Admin");
    await screen.findByTestId("setup-modulo-tipo_sensore_ai1");
    fireEvent.click(screen.getByTestId("setup-applica"));
    expect((await screen.findByTestId("setup-applica-errore")).textContent).toBe("Il setup non è stato scritto: apertura di /dev/ttyS1: busy");
  });
});
