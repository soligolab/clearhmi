/** The commissioning window of a Modbus module (17-12-2026, plan
 *  docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 5):
 *  the six steps, the refusals, the window that does not close during the
 *  write, the button only for Admin, and the live read paused while the
 *  window is open. The catalog entry is the real file of the 2000.35.021. */
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import "../src/i18n";
import i18n from "../src/i18n";
import type {
  DispositivoModbus, ModbusMessaInServizioResponse, ModbusRtuSource, ModbusTestReadRequest, VoceCatalogo,
} from "../src/types";

const voce = JSON.parse(
  readFileSync(resolve(__dirname, "../../catalogo/dispositivi/pixsys/2000-35-021.json"), "utf8"),
) as VoceCatalogo;

const m = vi.hoisted(() => ({
  voceCatalogo: vi.fn(),
  statoSorgenti: vi.fn().mockResolvedValue({}),
  modbusTestRead: vi.fn(),
  modbusApplySetup: vi.fn(),
  modbusMessaInServizio: vi.fn(),
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, ...m } };
});

import { MessaInServizioModal } from "../src/config/sorgenti/MessaInServizioModal";
import { ProtocolsTab } from "../src/config/schede/ProtocolsTab";
import { useAppStore } from "../src/store";

const modulo: DispositivoModbus = { unit_id: 2, nome: "analizzatore", modello: "pixsys/2000-35-021@1", registers: [] };

function busRtu(p: Partial<ModbusRtuSource> = {}): ModbusRtuSource {
  return {
    kind: "modbus_rtu", id: "rs485", device: "/dev/ttyCOM2", baud_rate: 9600, parity: "N", data_bits: 8, stop_bits: 1,
    poll_interval_ms: 1000, devices: [modulo], ...p,
  };
}

/** The saved project: the bus as given (the draft is the same, unless a test says otherwise). */
function progetto(salvato: ModbusRtuSource, authRole: "Admin" | "Supervisor" | null = "Admin") {
  useAppStore.setState({
    authRole,
    project: { meta: { name: "p", version: "0.1.0" }, tags: [], types: [], alarms: [], functions: [], sources: [salvato] } as never,
  });
}

function apri(bus = busRtu(), d: DispositivoModbus = modulo) {
  const onClose = vi.fn();
  render(<MessaInServizioModal bus={bus} dispositivo={d} voce={voce} onClose={onClose} />);
  return onClose;
}

const passo = () => screen.getByTestId("mis-modal").getAttribute("data-passo");
const avanti = () => screen.getByTestId("mis-avanti") as HTMLButtonElement;
const lettureProva = () => m.modbusTestRead.mock.calls.map((c) => c[0] as ModbusTestReadRequest);

beforeEach(async () => {
  await i18n.changeLanguage("it");
  for (const f of [m.modbusTestRead, m.modbusMessaInServizio, m.modbusApplySetup]) f.mockReset();
  m.voceCatalogo.mockReset();
  m.voceCatalogo.mockResolvedValue(voce);
  m.modbusTestRead.mockResolvedValue({ rows: [{ value: 7 }] });
});

describe("the steps", () => {
  it("dip 1-0 on a bus at 9600: mode, before, identity, write, after, verify", async () => {
    progetto(busRtu());
    const done: ModbusMessaInServizioResponse = {
      completed: true,
      steps: [
        { step: "identity", nome: "id_macchina", indirizzo: 0, outcome: "done", value: 7 },
        { step: "write", nome: "indirizzo_modbus", indirizzo: 2, outcome: "done", value: 2 },
        { step: "write", nome: "baudrate", indirizzo: 4, outcome: "done", value: 3 },
        { step: "write", nome: "parita", indirizzo: 5, outcome: "done", value: 0 },
        { step: "save", nome: "comando", indirizzo: 251, outcome: "done", value: 49600 },
      ],
    };
    m.modbusMessaInServizio.mockResolvedValue(done);
    apri();

    // 1. The mode: the values to write come from the project, read-only.
    expect(passo()).toBe("modo");
    expect(screen.getByTestId("mis-valori").textContent).toBe("Indirizzo 2, seriale 9600 N 8 1");
    expect(screen.queryByRole("spinbutton"), "no field changes the values here").toBeNull();
    // A temporary address asks the confirmation first.
    expect(avanti().disabled).toBe(true);
    fireEvent.click(screen.getByTestId("mis-conferma-solo"));
    expect(avanti().disabled).toBe(false);
    fireEvent.click(avanti());

    // 2. The instruction «before» from the catalog.
    expect(passo()).toBe("prima");
    expect(screen.getByTestId("mis-istruzione").textContent).toBe("Spegni il modulo, metti i dip a 1-0 e riaccendilo");
    expect(m.modbusTestRead).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId("mis-fatto"));

    // 3. The identity probe at 1, 9600.
    expect(passo()).toBe("identita");
    await screen.findByTestId("mis-identita-ok");
    expect(lettureProva()).toEqual([{
      source: expect.objectContaining({ id: "rs485", baud_rate: 9600 }), unit_id: 1, timeout_ms: 1000,
      rows: [{ area: "holding", address: 0, formato: "u16", scale: 1 }],
    }]);
    fireEvent.click(avanti());

    // 4. The write: the steps listed before, the outcomes after.
    expect(passo()).toBe("scrittura");
    expect(screen.getByTestId("mis-passo-1").textContent).toContain("Scrivi 2 in «indirizzo_modbus»");
    expect(screen.getByTestId("mis-esito-1").textContent).toBe("—");
    fireEvent.click(screen.getByTestId("mis-scrivi"));
    await screen.findByTestId("mis-scritto");
    const req = m.modbusMessaInServizio.mock.calls[0][0];
    expect(req.dispositivo).toBe("analizzatore");
    expect(req.ricetta.modo).toBe("dip_1_0");
    expect(req.ricetta.attuale).toEqual({ unit_id: 1, seriale: { baud_rate: 9600, parity: "N", data_bits: 8, stop_bits: 1 } });
    expect(req.ricetta.scritture.map((s: { valore: number }) => s.valore)).toEqual([2, 3, 0]);
    expect(screen.getByTestId("mis-esito-4").textContent).toBe("fatto (49600)");
    fireEvent.click(avanti());

    // 5. The instruction «after».
    expect(passo()).toBe("dopo");
    expect(screen.getByTestId("mis-istruzione").textContent).toBe("Spegni il modulo, metti i dip a 0-0 e riaccendilo");
    // The DIP bank back in the working position (phase D5).
    expect(screen.getByTestId("mis-dip-dopo").getAttribute("aria-label")).toBe("dip 1 (Addr) OFF, dip 2 (Baud) OFF");
    fireEvent.click(screen.getByTestId("mis-fatto"));

    // 6. The verify at the new address.
    expect(passo()).toBe("verifica");
    await screen.findByTestId("mis-verifica-ok");
    const v = lettureProva().at(-1)!;
    expect(v.unit_id).toBe(2);
    expect(v.source).toMatchObject({ baud_rate: 9600 });
    // The saved project has the module at 2 already: nothing to save.
    expect(screen.queryByTestId(/^mis-salva-/)).toBeNull();
  });

  it("«attuali» has no instruction before and no confirmation", async () => {
    progetto(busRtu());
    apri();
    fireEvent.click(screen.getByTestId("mis-modo-attuali"));
    expect(screen.queryByTestId("mis-conferma-solo")).toBeNull();
    fireEvent.click(avanti());
    expect(passo()).toBe("identita");
    await screen.findByTestId("mis-identita-ok");
    expect(lettureProva()[0].unit_id).toBe(2);
  });

  it("a temporary serial other than the bus: no probe through the bus, the write checks the identity", async () => {
    progetto(busRtu());
    apri();
    fireEvent.click(screen.getByTestId("mis-modo-dip_1_1"));
    fireEvent.click(screen.getByTestId("mis-conferma-solo"));
    fireEvent.click(avanti());
    fireEvent.click(screen.getByTestId("mis-fatto"));
    expect(passo()).toBe("identita");
    expect(screen.getByTestId("mis-identita-dopo").textContent).toContain("38400 N 8 1");
    expect(m.modbusTestRead).not.toHaveBeenCalled();
    expect(avanti().disabled).toBe(false);
  });

  it("another model at the probe: no way forward, «Riprova» reads again", async () => {
    progetto(busRtu());
    m.modbusTestRead.mockResolvedValue({ rows: [{ value: 3 }] });
    apri();
    fireEvent.click(screen.getByTestId("mis-modo-attuali"));
    fireEvent.click(avanti());
    expect((await screen.findByTestId("mis-identita-diverso")).textContent).toContain("vale 3, il catalogo dice 7");
    expect(avanti().disabled).toBe(true);
    m.modbusTestRead.mockResolvedValue({ rows: [{ value: 7 }] });
    fireEvent.click(screen.getByTestId("mis-riprova"));
    await screen.findByTestId("mis-identita-ok");
    expect(m.modbusTestRead).toHaveBeenCalledTimes(2);
    expect(avanti().disabled).toBe(false);
  });

  it("a sequence that stops shows the step in error and offers «Riprova»", async () => {
    progetto(busRtu());
    m.modbusMessaInServizio.mockResolvedValue({
      completed: false,
      steps: [
        { step: "identity", nome: "id_macchina", indirizzo: 0, outcome: "done", value: 7 },
        { step: "write", nome: "indirizzo_modbus", indirizzo: 2, outcome: "done", value: 2 },
        { step: "write", nome: "baudrate", indirizzo: 4, outcome: "no_answer" },
        { step: "write", nome: "parita", indirizzo: 5, outcome: "not_done" },
        { step: "save", nome: "comando", indirizzo: 251, outcome: "not_done" },
      ],
    });
    apri();
    fireEvent.click(screen.getByTestId("mis-modo-attuali"));
    fireEvent.click(avanti());
    await screen.findByTestId("mis-identita-ok");
    fireEvent.click(avanti());
    fireEvent.click(screen.getByTestId("mis-scrivi"));
    await screen.findByTestId("mis-fermata");
    expect(screen.getByTestId("mis-fermata").getAttribute("data-dove")).toBe("durante");
    expect(screen.getByTestId("mis-fermata").textContent).toContain("durante le scritture");
    expect(screen.getByTestId("mis-chiudi").textContent).toBe("Chiudi");
    expect(screen.getByTestId("mis-esito-2").textContent).toBe("nessuna risposta");
    expect(screen.getByTestId("mis-esito-3").textContent).toBe("non fatto");
    expect(screen.queryByTestId("mis-avanti"), "no way to the next step").toBeNull();
    expect(screen.getByTestId("mis-scrivi").textContent).toBe("Riprova");
  });

  it("a refusal of the runtime (409) shows its text and writes nothing more", async () => {
    progetto(busRtu());
    m.modbusMessaInServizio.mockRejectedValue(new Error("La porta /dev/ttyCOM2 è occupata"));
    apri();
    fireEvent.click(screen.getByTestId("mis-modo-attuali"));
    fireEvent.click(avanti());
    await screen.findByTestId("mis-identita-ok");
    fireEvent.click(avanti());
    fireEvent.click(screen.getByTestId("mis-scrivi"));
    expect((await screen.findByTestId("mis-errore")).textContent).toContain("occupata");
    expect(m.modbusMessaInServizio).toHaveBeenCalledTimes(1);
  });

  it("after the write a draft address not saved yet asks for the Save", async () => {
    // Saved at 1; the draft moves the module to 2.
    progetto(busRtu({ devices: [{ ...modulo, unit_id: 1 }] }));
    m.modbusMessaInServizio.mockResolvedValue({ completed: true, steps: [] });
    apri();
    fireEvent.click(screen.getByTestId("mis-modo-attuali"));
    expect(screen.getByTestId("mis-modo-attuali").parentElement!.textContent).toContain("indirizzo 1, 9600 N 8 1");
    fireEvent.click(avanti());
    await screen.findByTestId("mis-identita-ok");
    // The probe reads where the running project has the module.
    expect(lettureProva()[0].unit_id).toBe(1);
    fireEvent.click(avanti());
    fireEvent.click(screen.getByTestId("mis-scrivi"));
    await screen.findByTestId("mis-scritto");
    fireEvent.click(avanti());
    fireEvent.click(screen.getByTestId("mis-fatto"));
    await screen.findByTestId("mis-verifica-ok");
    expect(screen.getByTestId("mis-salva-indirizzo").textContent).toContain("all'indirizzo 1");
  });
});

describe("the review of the window (17-12-2026)", () => {
  /** Mode «attuali», probe ok, then the write step. */
  async function finoAllaScrittura() {
    fireEvent.click(screen.getByTestId("mis-modo-attuali"));
    fireEvent.click(avanti());
    await screen.findByTestId("mis-identita-ok");
    fireEvent.click(avanti());
    expect(passo()).toBe("scrittura");
  }

  it("a first write without an answer does not say that the module did not change", async () => {
    progetto(busRtu());
    m.modbusMessaInServizio.mockResolvedValue({
      completed: false,
      steps: [
        { step: "identity", nome: "id_macchina", indirizzo: 0, outcome: "done", value: 7 },
        { step: "write", nome: "indirizzo_modbus", indirizzo: 2, outcome: "no_answer" },
        { step: "write", nome: "baudrate", indirizzo: 4, outcome: "not_done" },
        { step: "write", nome: "parita", indirizzo: 5, outcome: "not_done" },
        { step: "save", nome: "comando", indirizzo: 251, outcome: "not_done" },
      ],
    });
    apri();
    await finoAllaScrittura();
    fireEvent.click(screen.getByTestId("mis-scrivi"));
    const f = await screen.findByTestId("mis-fermata");
    expect(f.getAttribute("data-dove")).toBe("durante");
    expect(f.textContent).not.toContain("non è cambiato");
  });

  it("an identity that stops the sequence says that the module did not change", async () => {
    progetto(busRtu());
    m.modbusMessaInServizio.mockResolvedValue({
      completed: false,
      steps: [
        { step: "identity", nome: "id_macchina", indirizzo: 0, outcome: "mismatch", value: 3, expected: 7 },
        { step: "write", nome: "indirizzo_modbus", indirizzo: 2, outcome: "not_done" },
      ],
    });
    apri();
    await finoAllaScrittura();
    fireEvent.click(screen.getByTestId("mis-scrivi"));
    const f = await screen.findByTestId("mis-fermata");
    expect(f.getAttribute("data-dove")).toBe("prima");
    expect(f.textContent).toContain("non è cambiato");
    expect(screen.getByTestId("mis-chiudi").textContent).toBe("Annulla");
  });

  it("a silent save after every write lets the operator go on to the verify", async () => {
    progetto(busRtu());
    m.modbusMessaInServizio.mockResolvedValue({
      completed: false,
      steps: [
        { step: "identity", nome: "id_macchina", indirizzo: 0, outcome: "done", value: 7 },
        { step: "write", nome: "indirizzo_modbus", indirizzo: 2, outcome: "done", value: 2 },
        { step: "write", nome: "baudrate", indirizzo: 4, outcome: "done", value: 3 },
        { step: "write", nome: "parita", indirizzo: 5, outcome: "done", value: 0 },
        { step: "save", nome: "comando", indirizzo: 251, outcome: "no_answer" },
      ],
    });
    apri();
    await finoAllaScrittura();
    fireEvent.click(screen.getByTestId("mis-scrivi"));
    const f = await screen.findByTestId("mis-fermata");
    expect(f.getAttribute("data-dove")).toBe("salvataggio");
    expect(screen.getByTestId("mis-scrivi").textContent).toBe("Riprova");
    fireEvent.click(avanti());
    expect(passo()).toBe("dopo");
  });

  it("a device not saved yet on a saved bus at another serial: no probe through that bus", () => {
    // The saved bus runs at 19200 with another device; the draft is at 9600
    // like dip 1-0, and has the new module.
    progetto(busRtu({ baud_rate: 19200, devices: [{ unit_id: 9, nome: "altro", registers: [] }] }));
    apri();
    fireEvent.click(screen.getByTestId("mis-conferma-solo"));
    fireEvent.click(avanti());
    fireEvent.click(screen.getByTestId("mis-fatto"));
    expect(passo()).toBe("identita");
    expect(screen.getByTestId("mis-identita-dopo")).toBeTruthy();
    expect(m.modbusTestRead).not.toHaveBeenCalled();
    expect(avanti().disabled).toBe(false);
  });

  it("a double click on «Scrivi e salva» sends one request", async () => {
    progetto(busRtu());
    m.modbusMessaInServizio.mockResolvedValue({ completed: true, steps: [] });
    apri();
    await finoAllaScrittura();
    const b = screen.getByTestId("mis-scrivi");
    await act(async () => {
      b.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      b.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    });
    await screen.findByTestId("mis-scritto");
    expect(m.modbusMessaInServizio).toHaveBeenCalledTimes(1);
  });

  it("Escape reaches the window only: the editor under it does not see it", () => {
    progetto(busRtu());
    const sotto = vi.fn();
    window.addEventListener("keydown", sotto);
    try {
      const onClose = apri();
      fireEvent.keyDown(window, { key: "Escape" });
      expect(onClose).toHaveBeenCalledTimes(1);
      expect(sotto).not.toHaveBeenCalled();
      // Other keys pass.
      fireEvent.keyDown(window, { key: "a" });
      expect(sotto).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener("keydown", sotto);
    }
  });
});

/** The DIP bank drawn as the product manual shows it (18-12-2026, phase D5). */
describe("the DIP drawing", () => {
  const leve = (id: string) => [1, 2].map((n) => screen.getByTestId(`${id}-lever-${n}`).getAttribute("data-on"));

  it("the modes with DIP positions show their bank, «attuali» does not", () => {
    progetto(busRtu());
    apri();
    expect(screen.getByTestId("mis-dip-dip_1_0").getAttribute("aria-label")).toBe("dip 1 (Addr) ON, dip 2 (Baud) OFF");
    expect(leve("mis-dip-dip_1_0")).toEqual(["1", "0"]);
    expect(leve("mis-dip-dip_1_1")).toEqual(["1", "1"]);
    expect(screen.queryByTestId("mis-dip-attuali")).toBeNull();
    expect(screen.getAllByRole("img")).toHaveLength(2);
  });

  it("the step «before» draws the bank of the chosen mode", () => {
    progetto(busRtu());
    apri();
    fireEvent.click(screen.getByTestId("mis-modo-dip_1_1"));
    fireEvent.click(screen.getByTestId("mis-conferma-solo"));
    fireEvent.click(avanti());
    expect(passo()).toBe("prima");
    const dip = screen.getByTestId("mis-dip-prima");
    expect(dip.getAttribute("aria-label")).toBe("dip 1 (Addr) ON, dip 2 (Baud) ON");
    expect(dip.querySelector("title")?.textContent).toBe("dip 1 (Addr) ON, dip 2 (Baud) ON");
    expect(leve("mis-dip-prima")).toEqual(["1", "1"]);
  });

  it("in English the description keeps the switch names and ON/OFF", async () => {
    await i18n.changeLanguage("en");
    progetto(busRtu());
    apri();
    expect(screen.getByTestId("mis-dip-dip_1_0").getAttribute("aria-label")).toBe("dip 1 (Addr) ON, dip 2 (Baud) OFF");
  });

  it("a mode with DIP positions and no text still has the step «before», with the drawing", () => {
    const b = voce.modbus!.messa_in_servizio!;
    const senzaTesto: VoceCatalogo = {
      ...voce,
      modbus: { ...voce.modbus, messa_in_servizio: { ...b, modi: b.modi.map(({ prima: _prima, ...x }) => x) } },
    };
    progetto(busRtu());
    render(<MessaInServizioModal bus={busRtu()} dispositivo={modulo} voce={senzaTesto} onClose={vi.fn()} />);
    fireEvent.click(screen.getByTestId("mis-conferma-solo"));
    fireEvent.click(avanti());
    expect(passo()).toBe("prima");
    expect(screen.queryByTestId("mis-istruzione")).toBeNull();
    expect(screen.getByTestId("mis-dip-prima").getAttribute("aria-label")).toBe("dip 1 (Addr) ON, dip 2 (Baud) OFF");
    fireEvent.click(screen.getByTestId("mis-fatto"));
    expect(passo()).toBe("identita");
    fireEvent.click(screen.getByTestId("mis-indietro"));
    expect(passo()).toBe("prima");
  });

  it("a catalog without DIP positions shows the text only (the key is optional)", () => {
    const b = voce.modbus!.messa_in_servizio!;
    const vecchia: VoceCatalogo = {
      ...voce,
      modbus: {
        ...voce.modbus,
        messa_in_servizio: { ...b, dip_dopo: undefined, dip_nomi: undefined, modi: b.modi.map(({ dip: _dip, ...x }) => x) },
      },
    };
    progetto(busRtu());
    render(<MessaInServizioModal bus={busRtu()} dispositivo={modulo} voce={vecchia} onClose={vi.fn()} />);
    expect(screen.queryAllByRole("img")).toHaveLength(0);
    fireEvent.click(screen.getByTestId("mis-conferma-solo"));
    fireEvent.click(avanti());
    expect(screen.getByTestId("mis-istruzione").textContent).toBe("Spegni il modulo, metti i dip a 1-0 e riaccendilo");
    expect(screen.queryByTestId("mis-dip-prima")).toBeNull();
  });
});

describe("the refusals", () => {
  it("a bus baud without a code stops at the first step", () => {
    const bus = busRtu({ baud_rate: 14400 });
    progetto(bus);
    apri(bus);
    fireEvent.click(screen.getByTestId("mis-modo-attuali"));
    expect(screen.getAllByTestId("mis-rifiuto").map((x) => x.textContent)).toContain("Il modulo non sa usare 14400 baud. Cambia il baud del bus.");
    expect(avanti().disabled).toBe(true);
  });

  it("another device at the current address on the same serial stops at the first step", () => {
    const bus = busRtu({ devices: [modulo, { unit_id: 1, nome: "termoregolatore", registers: [] }] });
    progetto(bus);
    apri(bus);
    fireEvent.click(screen.getByTestId("mis-conferma-solo"));
    expect(screen.getByTestId("mis-rifiuto").textContent).toContain("«termoregolatore» all'indirizzo 1");
    expect(avanti().disabled).toBe(true);
  });
});

describe("closing", () => {
  it("«Annulla» at the first step writes nothing", () => {
    progetto(busRtu());
    const onClose = apri();
    fireEvent.click(screen.getByTestId("mis-chiudi"));
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(m.modbusMessaInServizio).not.toHaveBeenCalled();
    expect(m.modbusTestRead).not.toHaveBeenCalled();
  });

  it("Escape and a click outside close it, except while the write runs", async () => {
    progetto(busRtu());
    let risposta: (v: ModbusMessaInServizioResponse) => void = () => {};
    m.modbusMessaInServizio.mockImplementation(() => new Promise((r) => { risposta = r; }));
    const onClose = apri();
    fireEvent.click(screen.getByTestId("mis-modo-attuali"));
    fireEvent.click(avanti());
    await screen.findByTestId("mis-identita-ok");
    fireEvent.click(avanti());
    fireEvent.click(screen.getByTestId("mis-scrivi"));
    expect(screen.getByTestId("mis-scrivendo")).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.mouseDown(screen.getByTestId("mis-sfondo"));
    expect((screen.getByTestId("mis-chiudi") as HTMLButtonElement).disabled).toBe(true);
    expect(onClose).not.toHaveBeenCalled();
    await act(async () => { risposta({ completed: true, steps: [] }); });
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
    fireEvent.mouseDown(screen.getByTestId("mis-sfondo"));
    expect(onClose).toHaveBeenCalledTimes(2);
  });
});

describe("the verify", () => {
  afterEach(() => vi.useRealTimers());

  it("reads every 2 s for at most 2 minutes, then waits for «Riprova»", async () => {
    vi.useFakeTimers();
    progetto(busRtu());
    m.modbusMessaInServizio.mockResolvedValue({ completed: true, steps: [] });
    apri();
    fireEvent.click(screen.getByTestId("mis-modo-attuali"));
    fireEvent.click(avanti());
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    fireEvent.click(avanti());
    fireEvent.click(screen.getByTestId("mis-scrivi"));
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    fireEvent.click(avanti());
    m.modbusTestRead.mockReset();
    m.modbusTestRead.mockResolvedValue({ rows: [{ error: "timeout" }] });
    fireEvent.click(screen.getByTestId("mis-fatto"));
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    expect(m.modbusTestRead).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("mis-verifica-attesa")).toBeTruthy();
    await act(async () => { await vi.advanceTimersByTimeAsync(2000); });
    expect(m.modbusTestRead).toHaveBeenCalledTimes(2);
    await act(async () => { await vi.advanceTimersByTimeAsync(120_000); });
    expect(screen.getByTestId("mis-verifica-scaduta")).toBeTruthy();
    const n = m.modbusTestRead.mock.calls.length;
    expect(n).toBeGreaterThanOrEqual(59);
    expect(n).toBeLessThanOrEqual(61);
    // Stopped: no more reads.
    await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
    expect(m.modbusTestRead).toHaveBeenCalledTimes(n);
    // «Riprova» starts again; the module answers.
    m.modbusTestRead.mockResolvedValue({ rows: [{ value: 7 }] });
    fireEvent.click(screen.getByTestId("mis-riprova"));
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    expect(screen.getByTestId("mis-verifica-ok")).toBeTruthy();
  });
});

describe("in the device card", () => {
  function scheda(bus: unknown, authRole: "Admin" | "Supervisor" | null) {
    useAppStore.setState({
      authRole,
      project: { meta: { name: "p", version: "0.1.0" }, tags: [], types: [], alarms: [], functions: [], sources: [bus] } as never,
      configTab: "protocols", configFocus: "rs485/2", elenchiConfig: {},
    });
    return render(<ProtocolsTab />);
  }
  const conRegistri = { ...modulo, registers: [{ tag: "x", area: "holding" as const, address: 100, formato: "u16", scale: 1 }] };

  it("the button shows only for Admin, with the catalog block, on a serial bus", async () => {
    const r = scheda(busRtu(), "Admin");
    await screen.findByTestId("modbus-dev-commission-rs485-2");
    r.unmount();
    const r2 = scheda(busRtu(), "Supervisor");
    await screen.findByTestId("setup-modulo");
    expect(screen.queryByTestId("modbus-dev-commission-rs485-2")).toBeNull();
    r2.unmount();
    // A model without the block: no button.
    m.voceCatalogo.mockResolvedValue({ ...voce, modbus: { ...voce.modbus, messa_in_servizio: undefined } });
    scheda(busRtu(), "Admin");
    await screen.findByTestId("setup-modulo");
    expect(screen.queryByTestId("modbus-dev-commission-rs485-2")).toBeNull();
  });

  it("the button is not on a TCP bus", async () => {
    scheda({ kind: "modbus_tcp", id: "rs485", host: "10.0.0.5", port: 502, poll_interval_ms: 1000, devices: [modulo] }, "Admin");
    await screen.findByTestId("setup-modulo");
    expect(screen.queryByTestId("modbus-dev-commission-rs485-2")).toBeNull();
  });

  it("the live read of the table pauses while the window is open", async () => {
    vi.useFakeTimers();
    try {
      m.modbusTestRead.mockImplementation(async (req: ModbusTestReadRequest) => ({ rows: req.rows.map(() => ({ value: 7 })) }));
      scheda(busRtu({ devices: [conRegistri] }), "Admin");
      const live = () => lettureProva().filter((r) => r.rows[0]?.address === 100).length;
      await act(async () => { await vi.advanceTimersByTimeAsync(0); });
      expect(live()).toBe(1);
      await act(async () => { await vi.advanceTimersByTimeAsync(2000); });
      expect(live()).toBe(2);
      fireEvent.click(screen.getByTestId("modbus-dev-commission-rs485-2"));
      expect(screen.getByTestId("mis-modal")).toBeTruthy();
      await act(async () => { await vi.advanceTimersByTimeAsync(10_000); });
      expect(live(), "no live read while the window is open").toBe(2);
      fireEvent.click(screen.getByTestId("mis-chiudi"));
      await act(async () => { await vi.advanceTimersByTimeAsync(0); });
      expect(live(), "the live read starts again").toBe(3);
    } finally {
      vi.useRealTimers();
    }
  });
});
