// The commissioning of a Modbus module (17-12-2026, plan
// docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phases 3-4).
//
// The catalog says how a module takes a new address, baud and parity
// (`modbus.messa_in_servizio`, registers named by `nome`). The runtime does not
// read the catalog: the IDE compiles a self-contained recipe with numeric
// addresses and values, as it does for the module setup (`setupModulo.ts`).
// The values to write always come from the project: the device `unit_id`, and
// the baud and parity of the bus.
import type {
  DispositivoModbus, EsitoPassoMessaInServizio, IdentitaRicetta, MessaInServizio, ModbusRtuSource, ModbusTestReadRequest,
  ModbusTestReadResponse, ModbusTestRow, ParametroSetup, RegistroCatalogo, RicettaMessaInServizio, SerialeModbus, SourceDef,
  VoceCatalogo,
} from "@/types";
import type { Avviso } from "./daCatalogo";
import { dispositiviDi, type BusModbus } from "./modbusDispositivi";

/** The mode that takes address and serial from the project. */
export const MODO_ATTUALI = "attuali";

// The recipe types live in `@/types`: the API client sends them too.
export type { IdentitaRicetta, RicettaMessaInServizio };

/** The valid Modbus slave addresses. */
const UNIT_MIN = 1;
const UNIT_MAX = 247;

export type EsitoRicetta =
  | { ok: true; ricetta: RicettaMessaInServizio }
  | { ok: false; errori: Avviso[] };

/** The commissioning block of a catalog entry, if the model has one. */
export function messaInServizioDi(voce: VoceCatalogo | null | undefined): MessaInServizio | undefined {
  return voce?.modbus?.messa_in_servizio;
}

/** The commissioning applies: the model has the block and the bus is serial. */
export function messaInServizioDisponibile(voce: VoceCatalogo | null | undefined, bus: BusModbus): boolean {
  return !!messaInServizioDi(voce) && bus.kind === "modbus_rtu";
}

/** The serial settings of a bus. */
export function serialeDelBus(bus: ModbusRtuSource): SerialeModbus {
  return { baud_rate: bus.baud_rate, parity: bus.parity, data_bits: bus.data_bits, stop_bits: bus.stop_bits };
}

/** The settings the port really opens with, as the runtime reads them
 *  (`Seriale::effective`): a parity other than E or O is none, 7 data bits
 *  or 8, 2 stop bits or 1. A bus saved with an empty parity runs at N. */
function effettiva(s: SerialeModbus): [number, string, number, number] {
  const p = (s.parity ?? "").toUpperCase();
  return [s.baud_rate, p === "E" || p === "O" ? p : "N", s.data_bits === 7 ? 7 : 8, s.stop_bits === 2 ? 2 : 1];
}

/** The same line settings, as the port opens them. */
export function stessaSeriale(a: SerialeModbus, b: SerialeModbus): boolean {
  const [x, y] = [effettiva(a), effettiva(b)];
  return x.every((v, i) => v === y[i]);
}

/** A value that fits one FC06 write. */
function intero16(v: unknown): v is number {
  return typeof v === "number" && Number.isInteger(v) && v >= 0 && v <= 65535;
}

/** A code key of the catalog as a number; `undefined` when it is not 0-65535.
 *  `scripts/check_catalogo.sh` checks the product catalog only: a user file
 *  can have any key. */
function codice(k: string): number | undefined {
  if (!/^\d+$/.test(k)) return undefined;
  const n = Number(k);
  return intero16(n) ? n : undefined;
}

/** The code the module wants for `baud`, or `undefined` when it has none. */
export function codiceBaud(m: MessaInServizio, baud: number): number | undefined {
  for (const [k, bps] of Object.entries(m.codifica_baud ?? {})) {
    const c = codice(k);
    if (bps === baud && c !== undefined) return c;
  }
  return undefined;
}

/** The code the module wants for a parity and stop bits, or `undefined`.
 *  A code without `stop_bits` means one stop bit. */
export function codiceParita(m: MessaInServizio, parity: string, stopBits: number): number | undefined {
  for (const [k, v] of Object.entries(m.codifica_parita ?? {})) {
    const c = codice(k);
    if (v?.parity === parity && (v.stop_bits ?? 1) === stopBits && c !== undefined) return c;
  }
  return undefined;
}

/** The register takes one FC06 write: holding, 16 bit, `rw`, not a bit field. */
function scrivibileFc06(r: RegistroCatalogo): boolean {
  return r.accesso === "rw" && (r.area ?? "holding") === "holding" && !r.bit
    && (r.formato === undefined || r.formato === "u16" || r.formato === "i16");
}

/** Where the module answers now with the running project: the address of the
 *  saved device and the serial of the saved bus. The «attuali» mode uses it. */
export interface InUso {
  unit_id: number;
  seriale: SerialeModbus;
}

function unitValido(u: number): boolean {
  return Number.isInteger(u) && u >= UNIT_MIN && u <= UNIT_MAX;
}

/** Compiles the recipe for `device` on `bus` (the draft: the values to write)
 *  with the mode `modo`. `inUso` is where the module answers now with the
 *  running project; absent = `device` and `bus`. With «attuali» the module
 *  answers there, and the draft gives the new values: a draft address 2 on a
 *  module deployed at 1 reads and writes at 1. Errors are i18n keys with their
 *  values; nothing is compiled when one exists. */
export function compilaRicetta(
  voce: VoceCatalogo,
  device: DispositivoModbus,
  bus: BusModbus,
  modo: string,
  inUso?: InUso,
): EsitoRicetta {
  const m = messaInServizioDi(voce);
  if (!m || bus.kind !== "modbus_rtu") return { ok: false, errori: [{ chiave: "messaInServizio.erroreNonDisponibile" }] };
  const errori: Avviso[] = [];
  // The runtime refuses it (`messa_in_servizio::check`): the writes after the
  // first one would go to an address the module has left.
  if (m.effetto === "subito") errori.push({ chiave: "messaInServizio.erroreEffetto" });
  const busSeriale = serialeDelBus(bus);
  // The serial the bus session runs at now.
  const serialeInUso = inUso ? { ...inUso.seriale } : busSeriale;

  // Where the module answers now.
  const mo = m.modi.find((x) => x.id === modo);
  let attuale: { unit_id: number; seriale: SerialeModbus } | undefined;
  if (!mo) {
    errori.push({ chiave: "messaInServizio.erroreModo", valori: { modo } });
  } else if (mo.id === MODO_ATTUALI) {
    attuale = { unit_id: inUso?.unit_id ?? device.unit_id, seriale: serialeInUso };
  } else if (mo.unit_id === undefined || !mo.seriale) {
    errori.push({ chiave: "messaInServizio.erroreModo", valori: { modo } });
  } else {
    attuale = { unit_id: mo.unit_id, seriale: { ...mo.seriale } };
  }
  // Without `inUso`, «attuali» answers at the device address, checked below.
  if (attuale && (mo?.id !== MODO_ATTUALI || inUso) && !unitValido(attuale.unit_id)) {
    errori.push({ chiave: "messaInServizio.erroreIndirizzo", valori: { unit: attuale.unit_id } });
  }

  // What to write: always the project values.
  if (!unitValido(device.unit_id)) {
    errori.push({ chiave: "messaInServizio.erroreIndirizzo", valori: { unit: device.unit_id } });
  }
  const registro = (nome: string): RegistroCatalogo | undefined => {
    const r = voce.registri.find((x) => x.nome === nome);
    if (!r) errori.push({ chiave: "messaInServizio.erroreRegistro", valori: { nome } });
    return r;
  };
  // A user catalog is not checked by `check_catalogo.sh`: a read-only, input,
  // 32-bit or bit register would get a wrong FC06 on a real module.
  const daScrivere = (nome: string): RegistroCatalogo | undefined => {
    const r = registro(nome);
    if (r && !scrivibileFc06(r)) {
      errori.push({ chiave: "messaInServizio.erroreRegistroScrittura", valori: { nome } });
      return undefined;
    }
    return r;
  };
  const scritture: ParametroSetup[] = [];
  const scrivi = (nome: string | undefined, valore: number | undefined) => {
    if (nome === undefined) return;
    const r = daScrivere(nome);
    if (r && valore !== undefined) scritture.push({ nome: r.nome, indirizzo: r.indirizzo, valore });
  };
  scrivi(m.registri.indirizzo, device.unit_id);
  if (m.registri.baud !== undefined) {
    const c = codiceBaud(m, bus.baud_rate);
    if (c === undefined) errori.push({ chiave: "messaInServizio.erroreBaud", valori: { baud: bus.baud_rate } });
    scrivi(m.registri.baud, c);
  }
  if (m.registri.parita !== undefined) {
    const c = codiceParita(m, bus.parity, bus.stop_bits);
    if (c === undefined) {
      errori.push({ chiave: "messaInServizio.erroreParita", valori: { parita: bus.parity, stop: bus.stop_bits } });
    }
    scrivi(m.registri.parita, c);
  }
  const salva: ParametroSetup[] = [];
  for (const s of m.salva ?? []) {
    const r = daScrivere(s.registro);
    if (r && !intero16(s.valore)) {
      errori.push({ chiave: "messaInServizio.erroreValore", valori: { nome: r.nome, valore: String(s.valore) } });
    } else if (r) {
      salva.push({ nome: r.nome, indirizzo: r.indirizzo, valore: s.valore });
    }
  }
  let identita: IdentitaRicetta | undefined;
  if (m.identita) {
    const r = registro(m.identita.registro);
    const area = r?.area ?? "holding";
    if (r && (r.bit || (area !== "holding" && area !== "input"))) {
      errori.push({ chiave: "messaInServizio.erroreIdentita", valori: { nome: r.nome } });
    } else if (r) {
      identita = {
        nome: r.nome,
        indirizzo: r.indirizzo,
        area: area === "input" ? "input" : "holding",
        ...(m.identita.valore !== undefined ? { valore: m.identita.valore } : {}),
      };
    }
  }

  if (errori.length > 0 || !mo || !attuale) return { ok: false, errori };
  return {
    ok: true,
    ricetta: {
      modo: mo.id,
      attuale,
      seriale_del_bus: stessaSeriale(attuale.seriale, serialeInUso),
      ...(identita ? { identita } : {}),
      scritture,
      salva,
      effetto: m.effetto,
      nuovo: { unit_id: device.unit_id, seriale: busSeriale },
    },
  };
}

/** Another device of the project that would answer the recipe too: same bus,
 *  same serial, at the address where the module answers now. `undefined` =
 *  no conflict. The device being commissioned is never a conflict: in the
 *  project it is the module itself. Only that one entry is skipped: a second
 *  device at the same address is a conflict. With a temporary serial the
 *  other devices do not understand the frames, and the IDE cannot know what
 *  else is wired: the window asks the operator to confirm. */
export function conflittoIndirizzo(
  bus: BusModbus,
  device: DispositivoModbus,
  ricetta: RicettaMessaInServizio,
): DispositivoModbus | undefined {
  if (!ricetta.seriale_del_bus) return undefined;
  const lista = dispositiviDi(bus);
  // `dispositiviDi` can return copies: then the device is the entry with
  // its address and name.
  let io = lista.indexOf(device);
  if (io < 0) io = lista.findIndex((d) => d.unit_id === device.unit_id && (d.nome ?? "") === (device.nome ?? ""));
  return lista.find((d, i) => i !== io && d.unit_id === ricetta.attuale.unit_id);
}

/** The conflict as a message for the window. */
export function avvisoConflitto(altro: DispositivoModbus): Avviso {
  return {
    chiave: "messaInServizio.conflittoIndirizzo",
    valori: { nome: altro.nome?.trim() || String(altro.unit_id), unit: altro.unit_id },
  };
}

// ── The window (phase 5) ──────────────────────────────────────────────────

/** The verify step reads the new address this often... */
export const VERIFICA_OGNI_MS = 2000;
/** ...for at most this long, then it waits for «Riprova». */
export const VERIFICA_MAX_MS = 120_000;

/** A serial as one short text: «9600 N 8 1». */
export function testoSeriale(s: SerialeModbus): string {
  return `${s.baud_rate} ${s.parity || "N"} ${s.data_bits} ${s.stop_bits}`;
}

/** Where the module answers with the saved project: the saved device that
 *  is `device` (the same name, else the same address) on the saved bus.
 *  `undefined` when the bus or the device is not saved yet. */
export function inUsoDalProgetto(salvato: SourceDef | undefined, device: DispositivoModbus): InUso | undefined {
  if (!salvato || salvato.kind !== "modbus_rtu") return undefined;
  const lista = dispositiviDi(salvato);
  const nome = device.nome?.trim();
  const io = (nome ? lista.find((x) => x.nome?.trim() === nome) : undefined) ?? lista.find((x) => x.unit_id === device.unit_id);
  return io ? { unit_id: io.unit_id, seriale: serialeDelBus(salvato) } : undefined;
}

/** The mode uses a temporary address and serial (dip switches): the
 *  operator confirms that only the new module is in setup. */
export function modoTemporaneo(m: MessaInServizio, modo: string): boolean {
  const mo = m.modi.find((x) => x.id === modo);
  return !!mo && mo.id !== MODO_ATTUALI && mo.unit_id !== undefined;
}

/** The most switches a DIP bank drawing takes (`scripts/check_catalogo.sh` uses the same limit). */
export const DIP_MAX = 12;

/** A DIP bank to draw: one position per switch (switch 1 first, `true` = ON),
 *  and the names printed on the device when the catalog gives them. */
export interface PosizioneDip {
  posizioni: boolean[];
  nomi?: string[];
}

/** The positions of the catalog as booleans; `undefined` when they are not a
 *  list of 1-12 values 0 or 1. `scripts/check_catalogo.sh` checks the product
 *  catalog only: a user file can have anything, and then nothing is drawn. */
function posizioniDip(v: unknown): boolean[] | undefined {
  if (!Array.isArray(v) || v.length === 0 || v.length > DIP_MAX) return undefined;
  if (!v.every((x) => x === 0 || x === 1)) return undefined;
  return v.map((x) => x === 1);
}

function conNomi(m: MessaInServizio, posizioni: boolean[] | undefined): PosizioneDip | undefined {
  if (!posizioni) return undefined;
  const n = m.dip_nomi;
  // Names that do not match the switches one by one are left out: the drawing still shows the positions.
  const validi = Array.isArray(n) && n.length === posizioni.length && n.every((x) => typeof x === "string" && x.trim() !== "");
  return validi ? { posizioni, nomi: n.map((x) => x.trim()) } : { posizioni };
}

/** The DIP positions of a mode (`modi[].dip`), or `undefined`: no drawing.
 *  The mode «attuali» has none: the module is in its working position. */
export function dipDelModo(m: MessaInServizio, modo: string): PosizioneDip | undefined {
  const mo = m.modi.find((x) => x.id === modo);
  if (!mo || mo.id === MODO_ATTUALI) return undefined;
  return conNomi(m, posizioniDip(mo.dip));
}

/** The DIP positions for the step «after» (`dip_dopo`), or `undefined`. */
export function dipDopo(m: MessaInServizio): PosizioneDip | undefined {
  return conNomi(m, posizioniDip(m.dip_dopo));
}

/** The identity probe can go through the test read: the module answers at
 *  the serial the bus runs at. At another serial a running bus would read
 *  at its own serial, and maybe another device: the identity read then runs
 *  only at the start of the commissioning, before any write.
 *  `inEsercizio` = the serial of the saved bus, when it is saved: a device
 *  not saved yet has no `InUso`, and the recipe then compares with the
 *  draft, but the bus that runs is the saved one. */
export function provaPossibile(r: RicettaMessaInServizio, inEsercizio?: SerialeModbus): boolean {
  return r.seriale_del_bus && (!inEsercizio || stessaSeriale(r.attuale.seriale, inEsercizio));
}

/** The register the probe and the verify read: the identity, else the
 *  address register (the first write). */
function rigaProva(r: RicettaMessaInServizio): ModbusTestRow {
  if (r.identita) return { area: r.identita.area, address: r.identita.indirizzo, formato: "u16", scale: 1 };
  return { area: "holding", address: r.scritture[0]?.indirizzo ?? 0, formato: "u16", scale: 1 };
}

/** The name of the register the probe reads. */
export function nomeProva(r: RicettaMessaInServizio): string {
  return r.identita?.nome ?? r.scritture[0]?.nome ?? "";
}

/** The test read of the probe (`dove = "attuale"`, before the write) or of
 *  the verify (`"nuovo"`, after the power cycle): the bus of the draft with
 *  the serial of that place, the address of that place, one register. */
export function richiestaProva(
  bus: ModbusRtuSource,
  r: RicettaMessaInServizio,
  dove: "attuale" | "nuovo",
  timeout_ms?: number,
): ModbusTestReadRequest {
  const qui = r[dove];
  return {
    source: { ...bus, ...qui.seriale },
    unit_id: qui.unit_id,
    ...(timeout_ms !== undefined ? { timeout_ms } : {}),
    rows: [rigaProva(r)],
  };
}

/** What a probe or verify read says. */
export type EsitoProva =
  | { stato: "ok"; valore: number }
  | { stato: "diverso"; valore: number; atteso: number }
  | { stato: "muto"; errore: string };

/** The answer of a probe or verify read. With an identity value, another
 *  value is another model: «diverso». */
export function esitoProva(r: RicettaMessaInServizio, risposta: ModbusTestReadResponse): EsitoProva {
  if (risposta.error) return { stato: "muto", errore: risposta.error };
  const riga = risposta.rows?.[0];
  if (!riga || riga.error !== undefined || typeof riga.value !== "number") {
    return { stato: "muto", errore: riga?.error ?? "" };
  }
  const atteso = r.identita?.valore;
  if (atteso !== undefined && riga.value !== atteso) return { stato: "diverso", valore: riga.value, atteso };
  return { stato: "ok", valore: riga.value };
}

/** One step of the recipe as the window lists it, before and after the
 *  write: the order of the runtime (`messa_in_servizio::plan`). */
export interface PassoElenco {
  step: EsitoPassoMessaInServizio["step"];
  nome: string;
  /** The value written; for the identity, the value expected (if any). */
  valore?: number;
}

export function passiDellaRicetta(r: RicettaMessaInServizio): PassoElenco[] {
  const out: PassoElenco[] = [];
  if (r.identita) out.push({ step: "identity", nome: r.identita.nome, ...(r.identita.valore !== undefined ? { valore: r.identita.valore } : {}) });
  for (const p of r.scritture) out.push({ step: "write", nome: p.nome, valore: p.valore });
  for (const p of r.salva) out.push({ step: "save", nome: p.nome, valore: p.valore });
  return out;
}

/** The outcome of one step as an i18n key, its values and a tone. */
export function descriviPasso(e: EsitoPassoMessaInServizio): { chiave: string; valori: Record<string, string | number>; tono: "ok" | "neutro" | "errore" } {
  const chiave = `messaInServizio.esitoPasso.${e.outcome}`;
  switch (e.outcome) {
    case "done": return { chiave, valori: { valore: e.value }, tono: "ok" };
    case "mismatch": return { chiave, valori: { valore: e.value, atteso: e.expected }, tono: "errore" };
    case "refused": return { chiave, valori: { errore: e.error }, tono: "errore" };
    case "connection_lost": return { chiave, valori: { errore: e.error }, tono: "errore" };
    case "no_answer": return { chiave, valori: {}, tono: "errore" };
    case "not_done": return { chiave, valori: {}, tono: "neutro" };
  }
}

/** Where a sequence that did not complete stopped:
 *  - «prima»: nothing reached the module (the identity, or a write the
 *    module refused with an exception);
 *  - «salvataggio»: every write is done, and the save got no answer. A
 *    module that restarts on the save does not answer: the save can be done,
 *    and the verify tells;
 *  - «durante»: a write or the save can have reached the module. */
export function fermata(esiti: readonly EsitoPassoMessaInServizio[]): "prima" | "durante" | "salvataggio" {
  const forse = (e: EsitoPassoMessaInServizio) => e.step !== "identity" && e.outcome !== "not_done" && e.outcome !== "refused";
  if (!esiti.some(forse)) return "prima";
  const ko = esiti.find((e) => e.outcome !== "done");
  const scritture = esiti.filter((e) => e.step === "write");
  if (ko?.step === "save" && (ko.outcome === "no_answer" || ko.outcome === "connection_lost")
    && scritture.length > 0 && scritture.every((e) => e.outcome === "done")) {
    return "salvataggio";
  }
  return "durante";
}

/** The project after the write, when the saved project does not have the
 *  new values yet: «seriale» = the bus still runs at another serial, and the
 *  verify succeeds only after the Save; «indirizzo» = only the address is
 *  new; «nuovo» = the device is not saved at all. `undefined` = the saved
 *  project already has them. */
export function daSalvare(r: RicettaMessaInServizio, inUso: InUso | undefined): "seriale" | "indirizzo" | "nuovo" | undefined {
  if (!inUso) return "nuovo";
  if (!stessaSeriale(inUso.seriale, r.nuovo.seriale)) return "seriale";
  if (inUso.unit_id !== r.nuovo.unit_id) return "indirizzo";
  return undefined;
}

/** Every i18n key this module can return (the tests check both languages). */
export const CHIAVI_MESSA_IN_SERVIZIO = [
  "messaInServizio.erroreNonDisponibile",
  "messaInServizio.erroreModo",
  "messaInServizio.erroreIndirizzo",
  "messaInServizio.erroreRegistro",
  "messaInServizio.erroreRegistroScrittura",
  "messaInServizio.erroreIdentita",
  "messaInServizio.erroreValore",
  "messaInServizio.erroreBaud",
  "messaInServizio.erroreParita",
  "messaInServizio.conflittoIndirizzo",
  "messaInServizio.erroreEffetto",
  "messaInServizio.esitoPasso.done",
  "messaInServizio.esitoPasso.mismatch",
  "messaInServizio.esitoPasso.refused",
  "messaInServizio.esitoPasso.no_answer",
  "messaInServizio.esitoPasso.connection_lost",
  "messaInServizio.esitoPasso.not_done",
] as const;
