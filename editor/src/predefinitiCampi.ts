// Il valore che un campo NON-colore ha quando il progetto non lo dichiara, e il
// passo che scrive nel file i predefiniti fissi mancanti (colori compresi).
//
// Nasce il 30-09-2026: un `data_log` era scuro nell'editor e bianco sul pannello
// LVGL, e il campo mostrava solo il segnaposto `#0f172a`. Fuori dai colori non
// esisteva una tabella: ogni ripiego era un letterale in SvgCanvas e un altro in
// lvgl_render.rs, e il pannello ne mostrava un terzo. Scrivere il valore **nel
// file** chiude la divergenza alla radice: i due motori leggono lo stesso numero.
//
// **La fonte è `tests/fixtures/predefiniti-campi.json`** (stesso schema di
// `coloriPredefiniti.ts`: la tabella è scritta qui perché Vite non serve file
// fuori da `src/`, e `tests/predefinitiCampi.test.ts` la confronta voce per voce).
//
// Due regole:
//   - `{ valore }`: un predefinito fisso — scritto alla creazione e all'apertura;
//   - `{ vuoto }`: nessun valore nel file **per scelta** (la scala si adatta ai
//     dati, l'etichetta è il nome del tag…): il pannello lo dichiara.

import type { SynopticObject, GridCell, SubCellEntry } from "@/types";
import { PREDEFINITI, daProgetto } from "@/coloriPredefiniti";
import { governedFields, legacyFill, styleFields } from "@/objectStyle";

export type MotivoVuoto =
  | "adatta" | "nome_tag" | "nessuna" | "codice_lingua" | "tacche_predefinite" | "dal_passo" | "dal_tag";
export type RegolaCampo = { valore: number | string | boolean } | { vuoto: MotivoVuoto };

export const MOTIVI: MotivoVuoto[] = ["adatta", "nome_tag", "nessuna", "codice_lingua", "tacche_predefinite", "dal_passo", "dal_tag"];

export const CAMPI: Record<string, Record<string, RegolaCampo>> = {
  text:       { font_size: { valore: 14 } },
  text_list:  { font_size: { valore: 16 } },
  state_lamp: { font_size: { valore: 13 } },
  pipe:       { font_size: { valore: 12 } },
  // Dal 21-10-2026 la tabella usa `font_size` come tutti: `table_font_size`
  // resta letto come ripiego, ma non si scrive più.
  table:      { font_size: { valore: 11 } },
  button:     { label: { valore: "Button" }, font_size: { valore: 14 } },
  navbutton:  { label: { valore: "Go to page" }, font_size: { valore: 13 } },
  lang_button: { label: { vuoto: "codice_lingua" }, font_size: { valore: 13 } },
  checkbox:   { label: { vuoto: "nessuna" }, font_size: { valore: 13 } },
  radio:      { label: { vuoto: "nessuna" }, font_size: { valore: 13 }, label_font_size: { valore: 11 } },
  led:        { label: { vuoto: "nessuna" }, font_size: { valore: 11 } },
  gauge: { font_size: { valore: 20 }, label_font_size: { valore: 11 }, unit_font_size: { valore: 11 },
    label: { vuoto: "nessuna" },
    min: { valore: 0 }, max: { valore: 100 }, decimals: { vuoto: "dal_tag" },
    // No rule for `gauge_start_angle` and `gauge_end_angle` since phase 3 of
    // the gauge plan (13-12-2026): the style gives them (the arc −120/120,
    // the ring 0/360), and a value written in every gauge would hide it.
    gauge_ticks: { vuoto: "tacche_predefinite" },
  },
  progress_bar: {
    label: { vuoto: "nessuna" },
    font_size: { valore: 11 }, label_font_size: { valore: 11 },
    min: { valore: 0 }, max: { valore: 100 }, decimals: { vuoto: "dal_tag" },
  },
  slider: {
    label: { vuoto: "nessuna" },
    font_size: { valore: 12 }, label_font_size: { valore: 11 },
    min: { valore: 0 }, max: { valore: 100 }, step: { valore: 1 },
    decimals: { vuoto: "dal_passo" },
  },
  setpoint: {
    label: { vuoto: "nessuna" },
    // I tre corpi (22-10-2026). `font_size` governa il campo del valore e, due
    // punti sotto, la riga «Attuale:»; `button_font_size` i due pulsantini —
    // il ⌨ era 13 e passa a 12, l'unico pixel che cambia in tutto il giro.
    font_size: { valore: 12 }, label_font_size: { valore: 11 }, button_font_size: { valore: 12 },
    decimals: { vuoto: "dal_tag" }, step: { valore: 1 },
  },
  kpi_tile: { font_size: { valore: 26 }, label_font_size: { valore: 11 }, unit_font_size: { valore: 12 },
    label: { vuoto: "nome_tag" },
    spark_window_s: { valore: 3600 }, decimals: { vuoto: "dal_tag" },
  },
  data_log: { font_size: { valore: 11 }, label_font_size: { valore: 11 },
    label: { vuoto: "nessuna" },
    window_s: { valore: 3600 }, datalog_page_size: { valore: 25 }, decimals: { valore: 1 },
  },
  trend: {
    font_size: { valore: 10 },
    window_s: { valore: 60 },
    y_min: { vuoto: "adatta" }, y_max: { vuoto: "adatta" },
  },
  sparkline: { font_size: { valore: 9 },
    spark_window_s: { valore: 60 },
    y_min: { vuoto: "adatta" }, y_max: { vuoto: "adatta" },
  },
  xy_plot: {
    font_size: { valore: 10 },
    xy_trail_s: { valore: 30 }, xy_sample_ms: { valore: 200 },
    xy_x_min: { vuoto: "adatta" }, xy_x_max: { vuoto: "adatta" },
    xy_y_min: { vuoto: "adatta" }, xy_y_max: { vuoto: "adatta" },
  },
  bar_chart: {
    font_size: { valore: 10 },
    bar_gap: { valore: 0.2 }, decimals: { valore: 1 },
    min: { vuoto: "adatta" }, max: { vuoto: "adatta" },
  },
  pie_chart:    { font_size: { valore: 10 }, pie_inner_ratio: { valore: 0.5 }, decimals: { valore: 1 } },
  alarm_viewer: { font_size: { valore: 11 }, alarm_viewer_max_rows: { valore: 5 } },
  symbol:       { label_font_size: { valore: 11 }, symbol_spin_s: { valore: 2 } },
  page_navigator: { font_size: { valore: 13 } },
  clock: { font_size: { valore: 16 } },
  recipe_panel: { font_size: { valore: 11 } },
  alarm_history: { font_size: { valore: 11 } },
  alarm_bell: { font_size: { valore: 12 } },
  alarm_banner: { font_size: { valore: 13 } },
  lang_selector: { font_size: { valore: 13 } },
};

/** La regola di `campo` per un oggetto di `tipo`, o `undefined`. */
export function regolaCampo(tipo: string, campo: string): RegolaCampo | undefined {
  return CAMPI[tipo]?.[campo];
}

/** Il predefinito fisso di `campo`, o `undefined` (nessuna regola, o un vuoto voluto). */
export function valorePredefinito(tipo: string, campo: string): number | string | boolean | undefined {
  const r = regolaCampo(tipo, campo);
  return r && "valore" in r ? r.valore : undefined;
}

/** Ciò che `riempiPredefiniti` scrive per un tipo: i valori fissi di questa
 *  tabella e i colori `hex` **dichiarati per quel tipo** in `coloriPredefiniti`.
 *  Le voci `*` dei colori no: valgono per tipi che quel campo magari non lo
 *  usano affatto, e un file pieno di colori inerti non dice niente di vero. */
export function fissiDelTipo(tipo: string): Record<string, number | string | boolean> {
  const out = fixedDefaults(tipo);
  // The fields that a project object style governs are not written: a value
  // in the file would hide the style (`objectStyle.ts`).
  for (const campo of governedFields(tipo)) delete out[campo];
  return out;
}

/** The fixed defaults of a type, the governed fields included: what the type
 *  draws when neither the object nor the style says a value. */
export function fixedDefaults(tipo: string): Record<string, number | string | boolean> {
  const out: Record<string, number | string | boolean> = {};
  for (const [campo, r] of Object.entries(PREDEFINITI[tipo] ?? {})) {
    // I colori che seguono lo stile del progetto non si scrivono (Fase 4, M6).
    if ("hex" in r && !daProgetto(tipo, campo)) out[campo] = r.hex;
  }
  for (const [campo, r] of Object.entries(CAMPI[tipo] ?? {})) {
    if ("valore" in r) out[campo] = r.valore;
  }
  return out;
}

/** What the canvas draws: the fields of the project style, then the fixed
 *  default of today for a governed field that is still absent. The same
 *  reference when nothing changes. */
export function styleAndDefaults(obj: SynopticObject, style: string | undefined, dark: boolean): SynopticObject {
  const governed = governedFields(obj.type);
  if (governed.size === 0) return obj;
  const styled = styleFields(obj, style, dark);
  const rec = styled as unknown as Record<string, unknown>;
  const fixed = fixedDefaults(obj.type);
  let out: Record<string, unknown> | null = null;
  for (const campo of governed) {
    if (rec[campo] !== undefined && rec[campo] !== null) continue;
    if (!(campo in fixed) || skipsFixed(rec, campo)) continue;
    out ??= { ...rec };
    out[campo] = fixed[campo];
  }
  return (out ?? styled) as SynopticObject;
}

/** The two legacy cases where a fixed default must not be filled in (see
 *  `riempiPredefiniti`): an old `bg_color` that stands for `fill`, and a table
 *  that still has `table_font_size`. */
function skipsFixed(rec: Record<string, unknown>, campo: string): boolean {
  if (legacyFill(rec, campo)) return true;
  return campo === "font_size" && rec.type === "table"
    && rec.table_font_size !== undefined && rec.table_font_size !== null;
}

/** On open: removes the governed fields that hold the fixed default of today.
 *  `riempiPredefiniti` wrote them into every object, and while they stay in
 *  the file a project style never reaches them. The drawing does not change:
 *  the canvas and the panel fall back to the same default. The limit is the
 *  one of the symbol colours: a value chosen by hand and equal to the default
 *  follows the style. It reaches the children of the grid cells; the same
 *  reference when nothing changes. */
export function dropStyleDefaults(objs: SynopticObject[]): SynopticObject[] {
  let changed = false;
  const out = objs.map((o) => { const n = dropInObject(o); if (n !== o) changed = true; return n; });
  return changed ? out : objs;
}

function dropInObject(obj: SynopticObject): SynopticObject {
  const governed = governedFields(obj.type);
  let out = obj;
  if (governed.size > 0) {
    const fixed = fixedDefaults(obj.type);
    const rec = obj as unknown as Record<string, unknown>;
    let copy: Record<string, unknown> | null = null;
    for (const campo of governed) {
      // Not where the field covers a legacy one (`skipsFixed`): an old rect
      // with `bg_color` and `fill: "#4a90d9"` would take the `bg_color` colour.
      if (campo in fixed && !skipsFixed(rec, campo) && sameValue(rec[campo], fixed[campo])) { copy ??= { ...rec }; delete copy[campo]; }
    }
    if (copy) out = copy as unknown as SynopticObject;
  }
  const cells = out.grid_cells;
  if (!cells?.length) return out;
  let changed = false;
  const next = cells.map((c) => { const n = dropInCell(c); if (n !== c) changed = true; return n; });
  return changed ? { ...out, grid_cells: next } : out;
}

function dropInCell<T extends GridCell | SubCellEntry>(cell: T): T {
  let out = cell;
  if (cell.child) {
    const n = dropInObject(cell.child);
    if (n !== cell.child) out = { ...out, child: n };
  }
  if (cell.sub) {
    const a = cell.sub.a ? dropInCell(cell.sub.a) : cell.sub.a;
    const b = cell.sub.b ? dropInCell(cell.sub.b) : cell.sub.b;
    if (a !== cell.sub.a || b !== cell.sub.b) out = { ...out, sub: { ...cell.sub, a, b } };
  }
  return out;
}

function sameValue(a: unknown, b: number | string | boolean): boolean {
  if (typeof a === "string" && typeof b === "string") return a.trim().toLowerCase() === b.toLowerCase();
  return a === b;
}

/** Scrive nell'oggetto i predefiniti fissi che mancano. Stesso riferimento se
 *  non manca niente — è così che il sorvegliante «progetto cambiato» non scatta
 *  a vuoto (idioma di `normalizeTrendObjects`). */
export function riempiPredefiniti(obj: SynopticObject): SynopticObject {
  const fissi = fissiDelTipo(obj.type);
  const rec = obj as unknown as Record<string, unknown>;
  let out: Record<string, unknown> | null = null;
  for (const [campo, v] of Object.entries(fissi)) {
    // Rettangoli e bottoni vecchi col colore in `bg_color`: il web disegna
    // `fill ?? bg_color`, e riempire `fill` cambierebbe il loro colore.
    if (campo === "fill" && rec.bg_color !== undefined && rec.bg_color !== null) continue;
    // Stessa ragione, e stesso meccanismo, per la tabella (21-10-2026). Una
    // tabella che ha ancora `table_font_size` si disegna con quello —
    // `font_size ?? table_font_size ?? 11` nei due motori — ma scriverle
    // dentro il predefinito `font_size: 11` glielo farebbe **perdere**, perche'
    // `font_size` vince: una tabella a 16 si rimpicciolirebbe a 11 da sola, al
    // primo salvataggio, senza che nessuno abbia toccato quel campo.
    if (campo === "font_size" && rec.type === "table"
        && rec.table_font_size !== undefined && rec.table_font_size !== null) continue;
    if (rec[campo] === undefined || rec[campo] === null) {
      out ??= { ...rec };
      out[campo] = v;
    }
  }
  return (out ?? obj) as SynopticObject;
}

/** Un oggetto e **tutto ciò che contiene**: i figli delle celle di una griglia,
 *  e quelli delle sotto-celle, che annidano a loro volta.
 *
 *  Scoperto il 02-10-2026 su un progetto di collaudo con tutti i tipi: 234
 *  campi su 240 erano stati scritti, e i sei mancanti stavano tutti **dentro
 *  una griglia** (`g_led`, `g_rect`, `g_text`, `g_lamp`). Il riempimento
 *  guardava solo gli oggetti di primo livello della pagina, quindi un led in
 *  una cella restava senza `on_color`: e un valore che il file non dice è
 *  esattamente ciò che i due motori indovinano ciascuno a modo suo — il
 *  difetto che questa tabella esiste per chiudere.
 *
 *  Stesso percorso di `collectTagIds`, che le celle le visita già tutte: se un
 *  contenitore nuovo comparisse, va aggiunto in tutti e due. */
function riempiRicorsivo(obj: SynopticObject): SynopticObject {
  const dopo = riempiPredefiniti(obj);
  const celle = dopo.grid_cells;
  if (!celle?.length) return dopo;
  let cambiato = false;
  const nuove = celle.map((cella) => {
    const c = riempiCella(cella);
    if (c !== cella) cambiato = true;
    return c;
  });
  if (!cambiato) return dopo;
  return { ...dopo, grid_cells: nuove };
}

function riempiCella(cella: GridCell): GridCell {
  let out = cella;
  if (cella.child) {
    const n = riempiRicorsivo(cella.child);
    if (n !== cella.child) out = { ...out, child: n };
  }
  if (cella.sub) {
    const a = cella.sub.a ? riempiSottoCella(cella.sub.a) : cella.sub.a;
    const b = cella.sub.b ? riempiSottoCella(cella.sub.b) : cella.sub.b;
    if (a !== cella.sub.a || b !== cella.sub.b) out = { ...out, sub: { ...cella.sub, a, b } };
  }
  return out;
}

function riempiSottoCella(entry: SubCellEntry): SubCellEntry {
  let out = entry;
  if (entry.child) {
    const n = riempiRicorsivo(entry.child);
    if (n !== entry.child) out = { ...out, child: n };
  }
  if (entry.sub) {
    const a = entry.sub.a ? riempiSottoCella(entry.sub.a) : entry.sub.a;
    const b = entry.sub.b ? riempiSottoCella(entry.sub.b) : entry.sub.b;
    if (a !== entry.sub.a || b !== entry.sub.b) out = { ...out, sub: { ...entry.sub, a, b } };
  }
  return out;
}

export function riempiPredefinitiOggetti(objs: SynopticObject[]): SynopticObject[] {
  let cambiato = false;
  const out = objs.map((o) => {
    const n = riempiRicorsivo(o);
    if (n !== o) cambiato = true;
    return n;
  });
  return cambiato ? out : objs;
}
