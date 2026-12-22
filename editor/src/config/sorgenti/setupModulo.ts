// Il configuratore dei moduli (25-10-2026, piano
// `docs/archive/2026-10-04-configuratore-moduli.md`): il progetto dice com'è
// configurato ogni modulo, e il runtime, a ogni sessione, scrive solo le
// differenze. Qui le funzioni pure che l'IDE usa per compilare il setup dal
// catalogo: ogni voce del setup è completa (indirizzo di lettura e di
// scrittura), perché il runtime il catalogo non lo legge.
import type {
  EsitoParametroSetup, ModbusTestRow, ModbusTestRowResult, ParametroSetup, RegistroCatalogo, VoceCatalogo,
} from "@/types";

/** I parametri che il progetto può fissare: gruppo «configurazione»,
 *  scrivibili, non esclusi dal catalogo (`setup: false` su indirizzo, baud,
 *  parità: cambiarli dal progetto spezzerebbe la comunicazione), e di un solo
 *  registro: il runtime scrive il setup con un FC06, quindi un f32 o un u32
 *  resterebbe scritto a metà. */
export function parametriSetup(voce: VoceCatalogo): RegistroCatalogo[] {
  return voce.registri.filter(
    (r) =>
      r.gruppo === "configurazione" &&
      r.accesso === "rw" &&
      r.setup !== false &&
      !r.bit &&
      (r.formato === undefined || r.formato === "u16" || r.formato === "s16"),
  );
}

/** Dove si scrive un parametro letto a `indirizzo`: sugli MCM260X l'area
 *  2001-2100 si scrive 2000 più in là, che salva in memoria dopo 10 s invece
 *  che a ogni scrittura. `undefined` = dove si legge. */
export function indirizzoScrittura(voce: VoceCatalogo, indirizzo: number): number | undefined {
  const r = voce.modbus?.setup_ritardato;
  return r && indirizzo >= r.da && indirizzo <= r.a ? indirizzo + r.scostamento : undefined;
}

/** Il setup con un parametro fissato a `valore`, o tolto (`undefined` = non
 *  gestito: il modulo resta com'è). L'ordine segue quello del catalogo. */
export function conParametro(
  setup: readonly ParametroSetup[] | undefined,
  voce: VoceCatalogo,
  reg: RegistroCatalogo,
  valore: number | undefined,
): ParametroSetup[] {
  const altri = (setup ?? []).filter((p) => p.nome !== reg.nome);
  if (valore === undefined) return altri;
  const scrittura = indirizzoScrittura(voce, reg.indirizzo);
  const nuovo: ParametroSetup = { nome: reg.nome, indirizzo: reg.indirizzo, valore, ...(scrittura !== undefined ? { indirizzo_scrittura: scrittura } : {}) };
  const ordine = parametriSetup(voce).map((r) => r.nome);
  return [...altri, nuovo].sort((a, b) => ordine.indexOf(a.nome) - ordine.indexOf(b.nome));
}

// «Leggi dal modulo» (17-12-2026, plan
// docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 1):
// one test read of the setup parameters shows the value the module has now
// beside the value the project wants.

/** The test-read rows of the setup parameters, in the same order: one
 *  holding register each, read where the parameter is read (not where it is
 *  written), with no scale and no texts. */
export function righeLetturaSetup(parametri: readonly RegistroCatalogo[]): ModbusTestRow[] {
  return parametri.map((r) => ({
    area: "holding",
    address: r.indirizzo,
    formato: r.formato === "s16" || r.formato === "i16" ? "i16" : "u16",
    scale: 1,
  }));
}

/** The module value of a test-read result: an integer, or `undefined` when
 *  the row was not read or the answer is not a number. */
export function valoreDelModulo(risultato: ModbusTestRowResult | undefined): number | undefined {
  const v = risultato?.value;
  return typeof v === "number" && Number.isInteger(v) ? v : undefined;
}

/** The 16-bit word of a value, as the runtime writes it (`valore as u16`):
 *  -1 and 65535 are the same word. */
function parola16(v: number): number {
  return ((v % 0x10000) + 0x10000) % 0x10000;
}

/** The project value differs from the module value, compared as the runtime
 *  compares them: one 16-bit word each. A parameter that is not managed
 *  (`undefined`) never differs: the project leaves the module as it is. */
export function diversoDalModulo(progetto: number | undefined, modulo: number | undefined): boolean {
  return progetto !== undefined && modulo !== undefined && parola16(progetto) !== parola16(modulo);
}

/** The module value can go into the project: a known choice when the
 *  catalog lists the choices, any integer otherwise. */
function valoreAmmesso(reg: RegistroCatalogo, v: number): boolean {
  return !reg.valori || Object.prototype.hasOwnProperty.call(reg.valori, String(v));
}

/** The setup with the module values: every MANAGED parameter read with an
 *  accepted value takes the module value. A «not managed» parameter stays not
 *  managed (maintainer, 17-12-2026: the button aligns what the project already
 *  controls, it does not widen it; to manage one more parameter, choose it in
 *  its dropdown). `letti` has one result per parameter, in order. */
export function conValoriDelModulo(
  setup: readonly ParametroSetup[] | undefined,
  voce: VoceCatalogo,
  parametri: readonly RegistroCatalogo[],
  letti: readonly (ModbusTestRowResult | undefined)[],
): ParametroSetup[] {
  let nuovo = [...(setup ?? [])];
  parametri.forEach((reg, i) => {
    const v = valoreDelModulo(letti[i]);
    if (v === undefined || !valoreAmmesso(reg, v)) return;
    // The same word as the project value: nothing to change.
    const progetto = nuovo.find((p) => p.nome === reg.nome)?.valore;
    if (progetto === undefined || !diversoDalModulo(progetto, v)) return;
    nuovo = conParametro(nuovo, voce, reg, v);
  });
  return nuovo;
}

/** The module values would change the setup. */
export function cambiaColModulo(
  setup: readonly ParametroSetup[] | undefined,
  voce: VoceCatalogo,
  parametri: readonly RegistroCatalogo[],
  letti: readonly (ModbusTestRowResult | undefined)[],
): boolean {
  const prima = setup ?? [];
  const dopo = conValoriDelModulo(setup, voce, parametri, letti);
  return dopo.length !== prima.length
    || dopo.some((p) => prima.find((q) => q.nome === p.nome)?.valore !== p.valore);
}

// «Applica ora» (17-12-2026, plan
// docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 2).

/** How an outcome shows under its parameter: the i18n key, the values (the
 *  raw numbers; the card adds the catalogue text), and the tone. */
export function descriviEsito(e: EsitoParametroSetup): {
  chiave: string;
  da?: number;
  a?: number;
  tono: "ok" | "neutro" | "errore";
} {
  switch (e.outcome) {
    case "written":
      return { chiave: "cfg.modbusSetupEsitoScritto", da: e.old ?? undefined, a: e.new, tono: "ok" };
    case "unchanged":
      return { chiave: "cfg.modbusSetupEsitoUguale", tono: "neutro" };
    case "refused":
      return { chiave: "cfg.modbusSetupEsitoRifiutato", tono: "errore" };
    default:
      return { chiave: "cfg.modbusSetupEsitoMuto", tono: "errore" };
  }
}

/** A raw register of an outcome as the project writes it: an s16 parameter
 *  comes back as its two's complement (65531), the project has -5. */
export function valoreDelRegistro(r: Pick<RegistroCatalogo, "formato">, v: number | undefined): number | undefined {
  return v !== undefined && r.formato === "s16" && v > 32767 ? v - 65536 : v;
}

/** Something was written: on a module with a delayed save (MCM260X,
 *  `setup_ritardato`) the operator must not switch it off for 10 s. */
export function haScritto(esiti: readonly EsitoParametroSetup[] | null): boolean {
  return !!esiti?.some((e) => e.outcome === "written");
}
