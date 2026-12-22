import { describe, expect, it } from "vitest";
import {
  cambiaColModulo, conParametro, conValoriDelModulo, descriviEsito, diversoDalModulo, haScritto, indirizzoScrittura,
  parametriSetup, righeLetturaSetup, valoreDelModulo, valoreDelRegistro,
} from "../src/config/sorgenti/setupModulo";
import type { VoceCatalogo } from "../src/types";

/** Il configuratore dei moduli (25-10-2026) dal lato dell'IDE: quali parametri
 *  si offrono, dove si scrivono, e il setup che ne esce. */
const voce = {
  id: "pixsys/mcm260x-5ad", marca: "Pixsys", modello: "MCM260X-5AD", origine: "prodotto",
  modbus: { setup_ritardato: { da: 2001, a: 2100, scostamento: 2000 } },
  registri: [
    { nome: "indirizzo_slave", indirizzo: 2, accesso: "rw", gruppo: "configurazione", setup: false },
    { nome: "compatibilita_mcm260", indirizzo: 3, accesso: "rw", gruppo: "configurazione" },
    { nome: "tipo_sensore_ai1", indirizzo: 2021, accesso: "rw", gruppo: "configurazione", valori: { "0": { it: "disabilitato", en: "disabled" }, "12": { it: "PTC1K", en: "PTC1K" } } },
    { nome: "ai1", indirizzo: 0, accesso: "r", gruppo: "ingressi" },
  ],
} as unknown as VoceCatalogo;

describe("il setup del modulo", () => {
  it("offre solo i parametri di configurazione scrivibili, non indirizzo e baud", () => {
    expect(parametriSetup(voce).map((r) => r.nome)).toEqual(["compatibilita_mcm260", "tipo_sensore_ai1"]);
  });
  it("non offre un parametro di due registri: il setup ne scrive uno solo", () => {
    const conF32 = {
      ...voce,
      registri: [
        ...voce.registri,
        { nome: "rapporto_tv", indirizzo: 8, accesso: "rw", gruppo: "configurazione", formato: "f32" },
        { nome: "offset", indirizzo: 12, accesso: "rw", gruppo: "configurazione", formato: "s16" },
      ],
    } as unknown as VoceCatalogo;
    expect(parametriSetup(conF32).map((r) => r.nome)).toEqual(["compatibilita_mcm260", "tipo_sensore_ai1", "offset"]);
  });
  it("sugli MCM260X l'area 2001-2100 si scrive 2000 più in là", () => {
    expect(indirizzoScrittura(voce, 2021)).toBe(4021);
    expect(indirizzoScrittura(voce, 3)).toBeUndefined();
  });
  it("fissa, cambia e toglie un parametro, nell'ordine del catalogo", () => {
    const [compat, ai1] = parametriSetup(voce);
    let s = conParametro(undefined, voce, ai1, 12);
    s = conParametro(s, voce, compat, 1);
    expect(s).toEqual([
      { nome: "compatibilita_mcm260", indirizzo: 3, valore: 1 },
      { nome: "tipo_sensore_ai1", indirizzo: 2021, valore: 12, indirizzo_scrittura: 4021 },
    ]);
    expect(conParametro(s, voce, ai1, undefined).map((p) => p.nome)).toEqual(["compatibilita_mcm260"]);
  });
});

/** «Leggi dal modulo» (17-12-2026, piano
 *  2026-12-17-moduli-modbus-setup-e-messa-in-servizio, fase 1). */
describe("la lettura del setup dal modulo", () => {
  it("legge ogni parametro dove si legge, un registro, senza scala", () => {
    const conS16 = [...parametriSetup(voce), { nome: "offset", indirizzo: 12, accesso: "rw", gruppo: "configurazione", formato: "s16" }];
    expect(righeLetturaSetup(conS16 as never)).toEqual([
      { area: "holding", address: 3, formato: "u16", scale: 1 },
      { area: "holding", address: 2021, formato: "u16", scale: 1 },
      { area: "holding", address: 12, formato: "i16", scale: 1 },
    ]);
  });
  it("il valore del modulo è un intero, o niente", () => {
    expect(valoreDelModulo({ value: 12 })).toBe(12);
    expect(valoreDelModulo({ value: 1.5 })).toBeUndefined();
    expect(valoreDelModulo({ value: "PTC1K" })).toBeUndefined();
    expect(valoreDelModulo({ error: "timeout" })).toBeUndefined();
    expect(valoreDelModulo(undefined)).toBeUndefined();
  });
  it("un parametro non gestito non è mai diverso", () => {
    expect(diversoDalModulo(12, 0)).toBe(true);
    expect(diversoDalModulo(12, 12)).toBe(false);
    expect(diversoDalModulo(undefined, 0)).toBe(false);
    expect(diversoDalModulo(12, undefined)).toBe(false);
  });
  it("confronta una parola di 16 bit, come il runtime", () => {
    // The runtime writes `valore as u16`: -1 and 65535 are the same word.
    expect(diversoDalModulo(65535, -1)).toBe(false);
    expect(diversoDalModulo(-1, 65535)).toBe(false);
    expect(diversoDalModulo(-2, -1)).toBe(true);
    const offset = { nome: "offset", indirizzo: 12, accesso: "rw" as const, gruppo: "configurazione", formato: "s16" };
    const conS16 = { ...voce, registri: [...voce.registri, offset] };
    const parametri = parametriSetup(conS16);
    const setup = conParametro(undefined, conS16, offset, 65535);
    const letti = parametri.map((r) => (r.nome === "offset" ? { value: -1 } : { error: "timeout" }));
    expect(cambiaColModulo(setup, conS16, parametri, letti), "la stessa parola: niente da copiare").toBe(false);
  });
  it("i valori del modulo entrano nei parametri gestiti, se il catalogo li conosce", () => {
    const parametri = parametriSetup(voce);
    const setup = conParametro(undefined, voce, parametri[1], 12);
    // compatibilita_mcm260 is not managed: it stays not managed (maintainer, 17-12-2026, choice B).
    expect(conValoriDelModulo(setup, voce, parametri, [{ value: 1 }, { value: 0 }])).toEqual([
      { nome: "tipo_sensore_ai1", indirizzo: 2021, valore: 0, indirizzo_scrittura: 4021 },
    ]);
    // Only a not-managed parameter differs: nothing to copy.
    expect(cambiaColModulo(setup, voce, parametri, [{ value: 1 }, { value: 12 }])).toBe(false);
    // A choice the catalog does not list, or a row not read, leaves the project value.
    expect(conValoriDelModulo(setup, voce, parametri, [{ error: "timeout" }, { value: 7 }])).toEqual(setup);
    expect(cambiaColModulo(setup, voce, parametri, [{ error: "timeout" }, { value: 7 }])).toBe(false);
    expect(cambiaColModulo(setup, voce, parametri, [{ error: "timeout" }, { value: 12 }])).toBe(false);
    expect(cambiaColModulo(setup, voce, parametri, [{ value: 1 }, { value: 0 }])).toBe(true);
  });
});

/** «Applica ora» (17-12-2026, phase 2): how each outcome shows. */
describe("l'esito di «Applica ora»", () => {
  it("dice cosa è successo a ogni parametro, col tono giusto", () => {
    expect(descriviEsito({ nome: "a", outcome: "written", old: 0, new: 12 }))
      .toEqual({ chiave: "cfg.modbusSetupEsitoScritto", da: 0, a: 12, tono: "ok" });
    expect(descriviEsito({ nome: "a", outcome: "written", old: null, new: 3 }).da).toBeUndefined();
    expect(descriviEsito({ nome: "a", outcome: "unchanged", value: 3 }).tono).toBe("neutro");
    expect(descriviEsito({ nome: "a", outcome: "refused", error: "x" }).chiave).toBe("cfg.modbusSetupEsitoRifiutato");
    expect(descriviEsito({ nome: "a", outcome: "no_answer" })).toEqual({ chiave: "cfg.modbusSetupEsitoMuto", tono: "errore" });
  });

  it("l'avviso dei 10 s vale solo se qualcosa è stato scritto", () => {
    expect(haScritto(null)).toBe(false);
    expect(haScritto([{ nome: "a", outcome: "unchanged", value: 1 }, { nome: "b", outcome: "no_answer" }])).toBe(false);
    expect(haScritto([{ nome: "a", outcome: "written", old: 0, new: 1 }])).toBe(true);
  });

  it("un s16 torna col segno, come lo scrive il progetto", () => {
    expect(valoreDelRegistro({ formato: "s16" }, 65531)).toBe(-5);
    expect(valoreDelRegistro({ formato: "s16" }, 12)).toBe(12);
    expect(valoreDelRegistro({ formato: "u16" }, 65531)).toBe(65531);
    expect(valoreDelRegistro({}, undefined)).toBeUndefined();
  });
});
