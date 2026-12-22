import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  CHIAVI_MESSA_IN_SERVIZIO, DIP_MAX, avvisoConflitto, codiceBaud, codiceParita, compilaRicetta, conflittoIndirizzo, daSalvare,
  descriviPasso, dipDelModo, dipDopo, esitoProva, fermata, inUsoDalProgetto, messaInServizioDisponibile, modoTemporaneo, nomeProva, passiDellaRicetta,
  provaPossibile, richiestaProva, stessaSeriale, testoSeriale, type InUso, type RicettaMessaInServizio,
} from "@/config/sorgenti/messaInServizio";
import type {
  DispositivoModbus, EsitoPassoMessaInServizio, MessaInServizio, ModbusRtuSource, ModbusTcpSource, RegistroCatalogo, VoceCatalogo,
} from "@/types";
import it_ from "../src/i18n/it.json";
import en from "../src/i18n/en.json";

// The commissioning recipe (17-12-2026, plan
// docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phases
// 3-4), compiled from the real catalog file of the Pixsys 2000.35.021.
const voce = JSON.parse(
  readFileSync(resolve(__dirname, "../../catalogo/dispositivi/pixsys/2000-35-021.json"), "utf8"),
) as VoceCatalogo;
const blocco = voce.modbus!.messa_in_servizio!;

const modulo: DispositivoModbus = { unit_id: 2, nome: "analizzatore", modello: "pixsys/2000-35-021@1", registers: [] };
const altro: DispositivoModbus = { unit_id: 1, nome: "termoregolatore", registers: [] };

function busRtu(p: Partial<ModbusRtuSource> = {}): ModbusRtuSource {
  return {
    kind: "modbus_rtu", id: "rs485", device: "/dev/ttyCOM2", baud_rate: 9600, parity: "N", data_bits: 8, stop_bits: 1,
    poll_interval_ms: 1000, devices: [modulo], ...p,
  };
}

function ricetta(d: DispositivoModbus, bus: ModbusRtuSource, modo: string): RicettaMessaInServizio {
  const e = compilaRicetta(voce, d, bus, modo);
  if (!e.ok) throw new Error(JSON.stringify(e.errori));
  return e.ricetta;
}

function ricetta2(d: DispositivoModbus, bus: ModbusRtuSource, modo: string, inUso: InUso): RicettaMessaInServizio {
  const e = compilaRicetta(voce, d, bus, modo, inUso);
  if (!e.ok) throw new Error(JSON.stringify(e.errori));
  return e.ricetta;
}

describe("the catalog block", () => {
  it("the 2000.35.021 declares it as in the plan", () => {
    expect(blocco.registri).toEqual({ indirizzo: "indirizzo_modbus", baud: "baudrate", parita: "parita" });
    expect(blocco.effetto).toBe("riaccensione");
    expect(blocco.modi.map((m) => m.id)).toEqual(["dip_1_0", "dip_1_1", "attuali"]);
    expect(blocco.dopo?.it).toBeTruthy();
    expect(blocco.dopo?.en).toBeTruthy();
  });

  it("applies only on a serial bus", () => {
    const tcp = { kind: "modbus_tcp", id: "t", host: "h", port: 502 } as unknown as ModbusTcpSource;
    expect(messaInServizioDisponibile(voce, busRtu())).toBe(true);
    expect(messaInServizioDisponibile(voce, tcp)).toBe(false);
    expect(messaInServizioDisponibile({ ...voce, modbus: { trasporto: "rtu" } }, busRtu())).toBe(false);
    expect(messaInServizioDisponibile(null, busRtu())).toBe(false);
  });
});

describe("the codes", () => {
  it("baud and parity map to the module codes", () => {
    expect(codiceBaud(blocco, 9600)).toBe(3);
    expect(codiceBaud(blocco, 38400)).toBe(5);
    expect(codiceBaud(blocco, 14400)).toBeUndefined();
    expect(codiceParita(blocco, "N", 1)).toBe(0);
    expect(codiceParita(blocco, "O", 1)).toBe(1);
    expect(codiceParita(blocco, "E", 1)).toBe(2);
    // A code without stop bits means one stop bit.
    expect(codiceParita(blocco, "N", 2)).toBeUndefined();
  });

  it("a code with stop bits matches only those stop bits", () => {
    const m: MessaInServizio = { ...blocco, codifica_parita: { "0": { parity: "N" }, "3": { parity: "N", stop_bits: 2 } } };
    expect(codiceParita(m, "N", 1)).toBe(0);
    expect(codiceParita(m, "N", 2)).toBe(3);
  });
});

describe("the recipe", () => {
  it("dip 1-0: the module answers at 1, 9600; the project values are written in order", () => {
    const r = ricetta(modulo, busRtu({ baud_rate: 19200, parity: "E" }), "dip_1_0");
    expect(r.modo).toBe("dip_1_0");
    expect(r.attuale).toEqual({ unit_id: 1, seriale: { baud_rate: 9600, parity: "N", data_bits: 8, stop_bits: 1 } });
    expect(r.seriale_del_bus).toBe(false);
    // Address 2, baud 19200 = code 4, parity E = code 2; register 3 is never written.
    expect(r.scritture).toEqual([
      { nome: "indirizzo_modbus", indirizzo: 2, valore: 2 },
      { nome: "baudrate", indirizzo: 4, valore: 4 },
      { nome: "parita", indirizzo: 5, valore: 2 },
    ]);
    expect(r.salva).toEqual([{ nome: "comando", indirizzo: 251, valore: 49600 }]);
    expect(r.identita).toEqual({ nome: "id_macchina", indirizzo: 0, area: "holding", valore: 7 });
    expect(r.effetto).toBe("riaccensione");
    expect(r.nuovo).toEqual({ unit_id: 2, seriale: { baud_rate: 19200, parity: "E", data_bits: 8, stop_bits: 1 } });
  });

  it("dip 1-1: the module answers at 1, 38400", () => {
    const r = ricetta(modulo, busRtu(), "dip_1_1");
    expect(r.attuale.unit_id).toBe(1);
    expect(r.attuale.seriale.baud_rate).toBe(38400);
    expect(r.seriale_del_bus).toBe(false);
  });

  it("dip 1-0 on a bus at 9600 8N1 runs at the bus serial", () => {
    expect(ricetta(modulo, busRtu(), "dip_1_0").seriale_del_bus).toBe(true);
  });

  it("«attuali»: the current address and serial are the device and the bus", () => {
    const bus = busRtu({ baud_rate: 19200 });
    const r = ricetta(modulo, bus, "attuali");
    expect(r.attuale).toEqual({ unit_id: 2, seriale: { baud_rate: 19200, parity: "N", data_bits: 8, stop_bits: 1 } });
    expect(r.seriale_del_bus).toBe(true);
    expect(r.scritture.map((s) => s.valore)).toEqual([2, 4, 0]);
  });

  it("refuses a bus baud without a code", () => {
    const e = compilaRicetta(voce, modulo, busRtu({ baud_rate: 14400 }), "dip_1_0");
    expect(e).toEqual({ ok: false, errori: [{ chiave: "messaInServizio.erroreBaud", valori: { baud: 14400 } }] });
  });

  it("refuses a bus parity without a code", () => {
    const e = compilaRicetta(voce, modulo, busRtu({ stop_bits: 2 }), "dip_1_0");
    expect(e).toEqual({ ok: false, errori: [{ chiave: "messaInServizio.erroreParita", valori: { parita: "N", stop: 2 } }] });
  });

  it("refuses a device address outside 1-247, once", () => {
    for (const unit_id of [0, 248]) {
      for (const modo of ["dip_1_0", "attuali"]) {
        const e = compilaRicetta(voce, { ...modulo, unit_id }, busRtu(), modo);
        expect(e).toEqual({ ok: false, errori: [{ chiave: "messaInServizio.erroreIndirizzo", valori: { unit: unit_id } }] });
      }
    }
  });

  it("refuses a mode address outside 1-247", () => {
    const v: VoceCatalogo = {
      ...voce,
      modbus: { ...voce.modbus, messa_in_servizio: { ...blocco, modi: [{ ...blocco.modi[0], unit_id: 0 }] } },
    };
    const e = compilaRicetta(v, modulo, busRtu(), "dip_1_0");
    expect(e).toEqual({ ok: false, errori: [{ chiave: "messaInServizio.erroreIndirizzo", valori: { unit: 0 } }] });
  });

  it("refuses an unknown or incomplete mode", () => {
    expect(compilaRicetta(voce, modulo, busRtu(), "dip_0_1")).toEqual({
      ok: false, errori: [{ chiave: "messaInServizio.erroreModo", valori: { modo: "dip_0_1" } }],
    });
    const v: VoceCatalogo = {
      ...voce,
      modbus: { ...voce.modbus, messa_in_servizio: { ...blocco, modi: [{ id: "dip_1_0", unit_id: 1 }] } },
    };
    expect(compilaRicetta(v, modulo, busRtu(), "dip_1_0").ok).toBe(false);
  });

  it("refuses a register the catalog names but does not have", () => {
    const v: VoceCatalogo = { ...voce, registri: voce.registri.filter((r) => r.nome !== "comando") };
    expect(compilaRicetta(v, modulo, busRtu(), "dip_1_0")).toEqual({
      ok: false, errori: [{ chiave: "messaInServizio.erroreRegistro", valori: { nome: "comando" } }],
    });
  });

  it("refuses without the block or on a TCP bus", () => {
    const tcp = { kind: "modbus_tcp", id: "t", host: "h", port: 502 } as unknown as ModbusTcpSource;
    const no = { ok: false, errori: [{ chiave: "messaInServizio.erroreNonDisponibile" }] };
    expect(compilaRicetta(voce, modulo, tcp, "attuali")).toEqual(no);
    expect(compilaRicetta({ ...voce, modbus: { trasporto: "rtu" } }, modulo, busRtu(), "attuali")).toEqual(no);
  });

  it("a block without baud and parity registers writes only the address", () => {
    const v: VoceCatalogo = {
      ...voce,
      modbus: {
        ...voce.modbus,
        messa_in_servizio: { registri: { indirizzo: "indirizzo_modbus" }, effetto: "automatico", modi: [{ id: "attuali" }] },
      },
    };
    // The bus baud has no code, and no code is needed.
    const e = compilaRicetta(v, modulo, busRtu({ baud_rate: 14400 }), "attuali");
    expect(e.ok && e.ricetta.scritture).toEqual([{ nome: "indirizzo_modbus", indirizzo: 2, valore: 2 }]);
    expect(e.ok && e.ricetta.salva).toEqual([]);
    expect(e.ok && e.ricetta.identita).toBeUndefined();
  });
});

describe("the module in use and a user catalog", () => {
  const in9600: InUso = { unit_id: 1, seriale: { baud_rate: 9600, parity: "N", data_bits: 8, stop_bits: 1 } };

  it("«attuali» reads and writes where the running project has the module, and writes the draft values", () => {
    // Deployed at 1, 9600 8N1; the draft moves it to 2, 19200 E.
    const bus = busRtu({ baud_rate: 19200, parity: "E" });
    const r = ricetta2(modulo, bus, "attuali", in9600);
    expect(r.attuale).toEqual(in9600);
    // The session runs at the deployed serial: the job runs inside it.
    expect(r.seriale_del_bus).toBe(true);
    expect(r.scritture.map((s) => s.valore)).toEqual([2, 4, 2]);
    expect(r.nuovo).toEqual({ unit_id: 2, seriale: { baud_rate: 19200, parity: "E", data_bits: 8, stop_bits: 1 } });
  });

  it("a dip mode compares its serial with the running bus, not with the draft", () => {
    const r = ricetta2(modulo, busRtu({ baud_rate: 19200 }), "dip_1_0", in9600);
    expect(r.attuale.unit_id).toBe(1);
    expect(r.seriale_del_bus).toBe(true);
  });

  it("refuses a running address outside 1-247 in «attuali»", () => {
    const e = compilaRicetta(voce, modulo, busRtu(), "attuali", { ...in9600, unit_id: 0 });
    expect(e).toEqual({ ok: false, errori: [{ chiave: "messaInServizio.erroreIndirizzo", valori: { unit: 0 } }] });
  });

  function conRegistro(nome: string, p: Partial<RegistroCatalogo>): VoceCatalogo {
    return { ...voce, registri: voce.registri.map((r) => (r.nome === nome ? { ...r, ...p } : r)) };
  }

  it("refuses a register that one FC06 cannot write", () => {
    for (const p of [{ accesso: "r" as const }, { area: "input" as const }, { formato: "f32" }, { bit: [{ bit: 0, nome: "x" }] }]) {
      const e = compilaRicetta(conRegistro("baudrate", p as Partial<RegistroCatalogo>), modulo, busRtu(), "dip_1_0");
      expect(e, JSON.stringify(p)).toEqual({
        ok: false, errori: [{ chiave: "messaInServizio.erroreRegistroScrittura", valori: { nome: "baudrate" } }],
      });
    }
    // i16 is a 16-bit register too.
    expect(compilaRicetta(conRegistro("baudrate", { formato: "i16" }), modulo, busRtu(), "dip_1_0").ok).toBe(true);
    // The save register follows the same rule.
    expect(compilaRicetta(conRegistro("comando", { accesso: "r" }), modulo, busRtu(), "dip_1_0")).toEqual({
      ok: false, errori: [{ chiave: "messaInServizio.erroreRegistroScrittura", valori: { nome: "comando" } }],
    });
  });

  it("refuses an identity register that is a coil", () => {
    const e = compilaRicetta(conRegistro("id_macchina", { area: "coil" }), modulo, busRtu(), "dip_1_0");
    expect(e).toEqual({ ok: false, errori: [{ chiave: "messaInServizio.erroreIdentita", valori: { nome: "id_macchina" } }] });
    // An input register is fine.
    const r = compilaRicetta(conRegistro("id_macchina", { area: "input" }), modulo, busRtu(), "dip_1_0");
    expect(r.ok && r.ricetta.identita?.area).toBe("input");
  });

  it("refuses a save value outside 0-65535", () => {
    const v: VoceCatalogo = {
      ...voce,
      modbus: { ...voce.modbus, messa_in_servizio: { ...blocco, salva: [{ registro: "comando", valore: 70000 }] } },
    };
    expect(compilaRicetta(v, modulo, busRtu(), "dip_1_0")).toEqual({
      ok: false, errori: [{ chiave: "messaInServizio.erroreValore", valori: { nome: "comando", valore: "70000" } }],
    });
  });

  it("ignores code keys that are not 0-65535", () => {
    const m: MessaInServizio = { ...blocco, codifica_baud: { x: 9600, "70000": 9600, "9": 9600 } };
    expect(codiceBaud(m, 9600)).toBe(9);
    expect(codiceBaud({ ...blocco, codifica_baud: { x: 9600 } }, 9600)).toBeUndefined();
  });
});

describe("the address conflict", () => {
  it("another device at the current address on the same serial is a conflict", () => {
    const bus = busRtu({ devices: [altro, modulo] });
    const r = ricetta(modulo, bus, "dip_1_0");
    expect(conflittoIndirizzo(bus, modulo, r)).toBe(altro);
    expect(avvisoConflitto(altro)).toEqual({
      chiave: "messaInServizio.conflittoIndirizzo", valori: { nome: "termoregolatore", unit: 1 },
    });
    expect(avvisoConflitto({ ...altro, nome: undefined }).valori).toEqual({ nome: "1", unit: 1 });
  });

  it("with a temporary serial there is no conflict", () => {
    const bus = busRtu({ devices: [altro, modulo] });
    expect(conflittoIndirizzo(bus, modulo, ricetta(modulo, bus, "dip_1_1"))).toBeUndefined();
  });

  it("the device itself is never a conflict", () => {
    const bus = busRtu({ devices: [altro, modulo] });
    expect(conflittoIndirizzo(bus, modulo, ricetta(modulo, bus, "attuali"))).toBeUndefined();
    const uno = { ...modulo, unit_id: 1 };
    const solo = busRtu({ devices: [uno] });
    expect(conflittoIndirizzo(solo, uno, ricetta(uno, solo, "dip_1_0"))).toBeUndefined();
  });

  it("a second device at the device address is a conflict in «attuali»", () => {
    const doppio = { ...altro, unit_id: 2 };
    const bus = busRtu({ devices: [modulo, doppio] });
    expect(conflittoIndirizzo(bus, modulo, ricetta(modulo, bus, "attuali"))).toBe(doppio);
  });

  it("a copy of the device is still the device", () => {
    const bus = busRtu({ devices: [altro, modulo] });
    const copia = { ...modulo };
    expect(conflittoIndirizzo(bus, copia, ricetta(copia, bus, "attuali"))).toBeUndefined();
  });

  it("a free address is no conflict", () => {
    const bus = busRtu({ devices: [{ ...altro, unit_id: 5 }, modulo] });
    expect(conflittoIndirizzo(bus, modulo, ricetta(modulo, bus, "dip_1_0"))).toBeUndefined();
  });
});

describe("the window helpers", () => {
  const s9600 = { baud_rate: 9600, parity: "N", data_bits: 8, stop_bits: 1 };

  it("the module in use is the saved device: by name, else by address", () => {
    const salvato = busRtu({ devices: [{ ...modulo, unit_id: 1 }, altro] });
    // The draft moved «analizzatore» to 2: the saved one is still at 1.
    expect(inUsoDalProgetto(salvato, modulo)).toEqual({ unit_id: 1, seriale: s9600 });
    const senzaNome = { unit_id: 5, registers: [] };
    expect(inUsoDalProgetto(busRtu({ devices: [senzaNome] }), senzaNome)).toEqual({ unit_id: 5, seriale: s9600 });
    // Not saved, or no saved bus, or a TCP bus: nothing in use.
    expect(inUsoDalProgetto(busRtu({ devices: [altro] }), { ...modulo, unit_id: 9 })).toBeUndefined();
    expect(inUsoDalProgetto(undefined, modulo)).toBeUndefined();
    expect(inUsoDalProgetto({ kind: "modbus_tcp", id: "t", host: "h", port: 502 } as unknown as ModbusTcpSource, modulo)).toBeUndefined();
  });

  it("the dip modes are temporary, «attuali» is not", () => {
    expect(modoTemporaneo(blocco, "dip_1_0")).toBe(true);
    expect(modoTemporaneo(blocco, "dip_1_1")).toBe(true);
    expect(modoTemporaneo(blocco, "attuali")).toBe(false);
    expect(modoTemporaneo(blocco, "nessuno")).toBe(false);
  });

  it("the probe reads the identity at the current place, the verify at the new one", () => {
    const bus = busRtu({ baud_rate: 19200, parity: "E" });
    const r = ricetta2(modulo, bus, "dip_1_1", { unit_id: 2, seriale: s9600 });
    expect(provaPossibile(r)).toBe(false);
    expect(nomeProva(r)).toBe("id_macchina");
    expect(richiestaProva(bus, r, "attuale", 800)).toEqual({
      source: { ...bus, baud_rate: 38400, parity: "N", data_bits: 8, stop_bits: 1 }, unit_id: 1, timeout_ms: 800,
      rows: [{ area: "holding", address: 0, formato: "u16", scale: 1 }],
    });
    const v = richiestaProva(bus, r, "nuovo");
    expect(v.unit_id).toBe(2);
    expect(v.source).toMatchObject({ baud_rate: 19200, parity: "E" });
    expect(v).not.toHaveProperty("timeout_ms");
    expect(testoSeriale(r.attuale.seriale)).toBe("38400 N 8 1");
  });

  it("without identity the probe reads the address register", () => {
    const r: RicettaMessaInServizio = { ...ricetta(modulo, busRtu(), "dip_1_0"), identita: undefined };
    expect(richiestaProva(busRtu(), r, "attuale").rows).toEqual([{ area: "holding", address: 2, formato: "u16", scale: 1 }]);
    expect(nomeProva(r)).toBe("indirizzo_modbus");
    expect(esitoProva(r, { rows: [{ value: 99 }] })).toEqual({ stato: "ok", valore: 99 });
  });

  it("the answer: the right model, another model, or silence", () => {
    const r = ricetta(modulo, busRtu(), "dip_1_0");
    expect(esitoProva(r, { rows: [{ value: 7 }] })).toEqual({ stato: "ok", valore: 7 });
    expect(esitoProva(r, { rows: [{ value: 3 }] })).toEqual({ stato: "diverso", valore: 3, atteso: 7 });
    expect(esitoProva(r, { error: "port busy" })).toEqual({ stato: "muto", errore: "port busy" });
    expect(esitoProva(r, { rows: [{ error: "timeout" }] })).toEqual({ stato: "muto", errore: "timeout" });
    expect(esitoProva(r, { rows: [] })).toEqual({ stato: "muto", errore: "" });
  });

  it("the steps are listed in the order of the runtime", () => {
    const r = ricetta(modulo, busRtu(), "dip_1_0");
    expect(passiDellaRicetta(r)).toEqual([
      { step: "identity", nome: "id_macchina", valore: 7 },
      { step: "write", nome: "indirizzo_modbus", valore: 2 },
      { step: "write", nome: "baudrate", valore: 3 },
      { step: "write", nome: "parita", valore: 0 },
      { step: "save", nome: "comando", valore: 49600 },
    ]);
  });

  it("each outcome has a key and a tone", () => {
    const base = { step: "write" as const, nome: "x", indirizzo: 2 };
    expect(descriviPasso({ ...base, outcome: "done", value: 2 })).toEqual({ chiave: "messaInServizio.esitoPasso.done", valori: { valore: 2 }, tono: "ok" });
    expect(descriviPasso({ ...base, outcome: "mismatch", expected: 7, value: 3 }).tono).toBe("errore");
    expect(descriviPasso({ ...base, outcome: "refused", error: "illegal" }).valori).toEqual({ errore: "illegal" });
    expect(descriviPasso({ ...base, outcome: "no_answer" }).tono).toBe("errore");
    expect(descriviPasso({ ...base, outcome: "connection_lost", error: "eof" }).tono).toBe("errore");
    expect(descriviPasso({ ...base, outcome: "not_done" }).tono).toBe("neutro");
  });

  it("what the saved project still lacks after the write", () => {
    const r = ricetta(modulo, busRtu(), "dip_1_0");
    expect(daSalvare(r, { unit_id: 2, seriale: s9600 })).toBeUndefined();
    expect(daSalvare(r, { unit_id: 1, seriale: s9600 })).toBe("indirizzo");
    expect(daSalvare(r, { unit_id: 2, seriale: { ...s9600, baud_rate: 19200 } })).toBe("seriale");
    expect(daSalvare(r, undefined)).toBe("nuovo");
  });
});

describe("the review of the window (17-12-2026)", () => {
  const s9600 = { baud_rate: 9600, parity: "N", data_bits: 8, stop_bits: 1 };

  it("refuses a module that takes the new values at once, as the runtime does", () => {
    const v: VoceCatalogo = { ...voce, modbus: { ...voce.modbus, messa_in_servizio: { ...blocco, effetto: "subito" } } };
    const e = compilaRicetta(v, modulo, busRtu(), "attuali");
    expect(e.ok).toBe(false);
    expect(!e.ok && e.errori).toContainEqual({ chiave: "messaInServizio.erroreEffetto" });
  });

  it("compares serials as the port opens them", () => {
    expect(stessaSeriale({ ...s9600, parity: "" }, s9600)).toBe(true);
    expect(stessaSeriale({ ...s9600, parity: "e" }, { ...s9600, parity: "E" })).toBe(true);
    expect(stessaSeriale(s9600, { ...s9600, parity: "E" })).toBe(false);
    expect(stessaSeriale(s9600, { ...s9600, baud_rate: 19200 })).toBe(false);
    // A bus saved with an empty parity runs at N: dip 1-0 (9600 N) is its serial.
    expect(ricetta2(modulo, busRtu(), "dip_1_0", { unit_id: 2, seriale: { ...s9600, parity: "" } }).seriale_del_bus).toBe(true);
  });

  it("no probe through a saved bus at another serial, also for a device not saved yet", () => {
    // The draft bus is at 9600 like dip 1-0, the saved bus runs at 19200, and
    // the device is new: the recipe compares with the draft only.
    const r = ricetta(modulo, busRtu(), "dip_1_0");
    expect(r.seriale_del_bus).toBe(true);
    expect(provaPossibile(r)).toBe(true);
    expect(provaPossibile(r, s9600)).toBe(true);
    expect(provaPossibile(r, { ...s9600, baud_rate: 19200 })).toBe(false);
  });

  it("where a sequence stopped", () => {
    const p = (step: EsitoPassoMessaInServizio["step"], outcome: string, extra: object = {}) =>
      ({ step, nome: "x", indirizzo: 0, outcome, ...extra }) as EsitoPassoMessaInServizio;
    const ok = (step: EsitoPassoMessaInServizio["step"]) => p(step, "done", { value: 1 });
    // Nothing reached the module: identity, or a write refused with an exception.
    expect(fermata([p("identity", "mismatch", { value: 3, expected: 7 }), p("write", "not_done"), p("save", "not_done")])).toBe("prima");
    expect(fermata([ok("identity"), p("write", "refused", { error: "illegal" }), p("save", "not_done")])).toBe("prima");
    // A write without an answer can have reached the module.
    expect(fermata([ok("identity"), p("write", "no_answer"), p("save", "not_done")])).toBe("durante");
    expect(fermata([ok("identity"), ok("write"), p("write", "refused", { error: "x" }), p("save", "not_done")])).toBe("durante");
    // Every write done, the save silent: maybe saved.
    expect(fermata([ok("identity"), ok("write"), ok("write"), p("save", "no_answer")])).toBe("salvataggio");
    expect(fermata([ok("write"), p("save", "connection_lost", { error: "eof" })])).toBe("salvataggio");
    // The save refused: not saved.
    expect(fermata([ok("write"), p("save", "refused", { error: "x" })])).toBe("durante");
  });
});

/** The DIP positions of the catalog (18-12-2026, phase D5). */
describe("the DIP positions", () => {
  it("the 2000.35.021: Addr and Baud, 1-0 and 1-1 in setup, 0-0 after", () => {
    expect(dipDelModo(blocco, "dip_1_0")).toEqual({ posizioni: [true, false], nomi: ["Addr", "Baud"] });
    expect(dipDelModo(blocco, "dip_1_1")).toEqual({ posizioni: [true, true], nomi: ["Addr", "Baud"] });
    expect(dipDopo(blocco)).toEqual({ posizioni: [false, false], nomi: ["Addr", "Baud"] });
  });

  it("«attuali», an unknown mode and a block without the keys draw nothing", () => {
    expect(dipDelModo(blocco, "attuali")).toBeUndefined();
    expect(dipDelModo({ ...blocco, modi: [...blocco.modi.slice(0, 2), { id: "attuali", dip: [0, 0] }] }, "attuali")).toBeUndefined();
    expect(dipDelModo(blocco, "nessuno")).toBeUndefined();
    const vecchio: MessaInServizio = { ...blocco, dip_dopo: undefined, modi: blocco.modi.map(({ dip: _dip, ...x }) => x) };
    expect(dipDelModo(vecchio, "dip_1_0")).toBeUndefined();
    expect(dipDopo(vecchio)).toBeUndefined();
  });

  it("a user file with wrong values draws nothing, wrong names are left out", () => {
    const con = (dip: unknown, dip_nomi?: unknown) => ({ ...blocco, dip_dopo: dip, dip_nomi } as unknown as MessaInServizio);
    for (const dip of [[], [1, 2], [true, false], "10", Array(DIP_MAX + 1).fill(0)]) {
      expect(dipDopo(con(dip)), JSON.stringify(dip)).toBeUndefined();
    }
    expect(dipDopo(con(Array(DIP_MAX).fill(1)))?.posizioni).toHaveLength(DIP_MAX);
    expect(dipDopo(con([1, 0], ["Addr"]))).toEqual({ posizioni: [true, false] });
    expect(dipDopo(con([1, 0], ["Addr", " "]))).toEqual({ posizioni: [true, false] });
    expect(dipDopo(con([1, 0], " Addr ,Baud".split(",")))).toEqual({ posizioni: [true, false], nomi: ["Addr", "Baud"] });
  });
});

describe("the i18n keys", () => {
  function testo(o: unknown, chiave: string): unknown {
    return chiave.split(".").reduce<unknown>((x, k) => (x as Record<string, unknown> | undefined)?.[k], o);
  }
  it("every key the recipe returns exists in Italian and in English", () => {
    for (const k of [...CHIAVI_MESSA_IN_SERVIZIO, "messaInServizio.dip.didascalia", "messaInServizio.dip.leva", "messaInServizio.dip.levaNome"]) {
      expect(typeof testo(it_, k), k).toBe("string");
      expect(typeof testo(en, k), k).toBe("string");
    }
  });
});
