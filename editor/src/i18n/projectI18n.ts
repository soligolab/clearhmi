// ── Lingua dei CONTENUTI di progetto (T-40) ─────────────────────────────────
//
// Asse indipendente dalla lingua UI (react-i18next, vedi src/i18n/index.ts).
// L'autore scrive nei campi testo degli oggetti dei riferimenti `{{token}}`;
// la tabella lingue del progetto (project.languages) mappa token → traduzioni
// per codice lingua. Il viewer (e l'anteprima editor) risolvono i token nella
// lingua corrente prima di rendere gli oggetti.

import { testoSistemaPerNome } from "@/i18n/testiSistema";
import type { LanguageTable, SynopticObject } from "@/types";

const STORAGE_KEY = "hmi.projectLang";

export function getStoredProjectLang(): string {
  try { return localStorage.getItem(STORAGE_KEY) ?? ""; } catch { return ""; }
}
export function setStoredProjectLang(code: string): void {
  try { localStorage.setItem(STORAGE_KEY, code); } catch { /* ignore */ }
}

// Lingua di ANTEPRIMA dell'editor: in quale lingua il canvas dell'IDE risolve i
// token degli oggetti. Indipendente sia dalla lingua UI sia da projectLang (che
// è la lingua attiva del viewer). Impostata dal tab Configurazione → Lingue.
const EDITOR_PREVIEW_KEY = "hmi.editorPreviewLang";

export function getStoredEditorPreviewLang(): string {
  try { return localStorage.getItem(EDITOR_PREVIEW_KEY) ?? ""; } catch { return ""; }
}
export function setStoredEditorPreviewLang(code: string): void {
  try { localStorage.setItem(EDITOR_PREVIEW_KEY, code); } catch { /* ignore */ }
}

/** Lingua effettiva: preferenza salvata (se valida) → default della tabella. */
export function effectiveProjectLang(table?: LanguageTable | null): string {
  const stored = getStoredProjectLang();
  if (stored && table?.langs?.includes(stored)) return stored;
  return table?.default ?? "";
}

const TOKEN_RE = /\{\{\s*([^}\s]+)\s*\}\}/g;

// ── Who is signed in, for `{{user.*}}` (22-11-2026) ─────────────────────────
//
// «Benvenuto {{user.name}} — ultimo accesso {{user.last_login}}». The user is
// a fact of this screen, not of the project: it is set here by the store when
// the session changes, and every text resolves it like a `{{sys:…}}` word,
// also without a language table. Nobody signed in: empty. Twin of
// `resolve_msg` in the LVGL viewer; cases in `tests/fixtures/risoluzione-token.json`.

export interface UtenteDeiTesti {
  username: string;
  name?: string | null;
  role?: string | null;
  lastLoginMs?: number | null;
}
let utenteDeiTesti: UtenteDeiTesti | null = null;

export function impostaUtenteDeiTesti(u: UtenteDeiTesti | null): void {
  utenteDeiTesti = u && u.username ? u : null;
}

const RUOLI: Record<string, string> = {
  Viewer: "role_viewer", Operator: "role_operator", Supervisor: "role_supervisor", Admin: "role_admin",
};

/** `DD-MM-YYYY HH:MM` in local time: one form for both engines. */
export function dataOraAccesso(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(d.getDate())}-${p(d.getMonth() + 1)}-${d.getFullYear()} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** The value of `{{user.<field>}}`, or `null` for a field that doesn't exist. */
export function campoUtente(field: string, lang: string, u: UtenteDeiTesti | null = utenteDeiTesti): string | null {
  switch (field) {
    case "name": return u ? (u.name?.trim() || u.username) : "";
    case "username": return u?.username ?? "";
    case "role": {
      const k = u?.role ? RUOLI[u.role] : undefined;
      return k ? testoSistemaPerNome(k, lang) ?? u!.role! : "";
    }
    case "last_login": return u?.lastLoginMs ? dataOraAccesso(u.lastLoginMs) : "";
    default: return null;
  }
}

function mentionsUser(v: unknown): boolean {
  return typeof v === "string" && v.indexOf("{{user.") >= 0;
}

/** Sostituisce le occorrenze `{{token}}` in `str` con la traduzione per `lang`
 *  (fallback: default della tabella → token grezzo tra graffe se sconosciuto).
 *  Testo senza token passa invariato.
 *
 *  **Ciò che non si risolve resta un token**, graffe comprese, in tutti i casi:
 *  chiave assente dalla tabella, oppure presente ma senza nessun valore utile.
 *  Fino al 15-09-2026 il secondo caso ripiegava sul nome nudo della chiave, che
 *  su un pannello si legge come testo vero — un `{{vuota}}` non tradotto
 *  diventava la parola «vuota» sotto gli occhi dell'operatore, invece di
 *  dichiararsi non tradotto. Il viewer LVGL faceva già la cosa giusta: i casi
 *  condivisi stanno in `tests/fixtures/risoluzione-token.json`, che entrambi i
 *  motori leggono. */
export function resolveMsg(str: string, lang: string, table?: LanguageTable | null): string {
  if (!str || str.indexOf("{{") < 0) return str;
  return str.replace(TOKEN_RE, (m, key: string) => {
    // `{{sys:nome}}`: una parola di sistema, nella lingua dei contenuti, anche
    // in un progetto senza tabella (i faceplate di sistema, 12-11-2026).
    if (key.startsWith("sys:")) return testoSistemaPerNome(key.slice(4), lang) ?? m;
    if (key.startsWith("user.")) return campoUtente(key.slice(5), lang) ?? m;
    if (!table) return m;
    const entry = table.entries.find((e) => e.key === key);
    const v = entry?.values[lang] ?? entry?.values[table.default] ?? `{{${key}}}`;
    // A translated text may carry `{{user.*}}` («Benvenuto {{user.name}}»
    // typed in the field became a key): one more pass, for those only.
    return v.indexOf("{{user.") >= 0
      ? v.replace(TOKEN_RE, (mm, k: string) => (k.startsWith("user.") ? campoUtente(k.slice(5), lang) ?? mm : mm))
      : v;
  });
}

/** I campi di un oggetto che contengono testo letto dall'operatore, e che
 *  quindi passano dalla tabella lingue. **Esportato** perché è anche l'elenco
 *  dei campi in cui il pannello proprietà crea le chiavi da solo (Fase 3): due
 *  elenchi diversi vorrebbero dire un campo che si tokenizza scrivendo e non si
 *  risolve disegnando, o viceversa. `scripts/check_i18n_parita.sh` lo confronta
 *  con quello del viewer LVGL. */
export const TEXT_FIELDS: (keyof SynopticObject)[] = [
  "label", "text", "unit", "bar_y_label", "pie_center_text", "text_list_default",
  // F1.3: anche i formati possono portare testo attorno al segnaposto
  // (es. "{value:.1f} {{gradi}}") e vanno risolti come ogni altro testo.
  "format", "pie_center_format",
  // F3.2: il messaggio di conferma comando è testo che l'operatore legge.
  "confirm_message",
  // 15-09-2026: testo visibile che non traduceva NESSUNO dei due motori — non
  // una divergenza, quindi il confronto fra le due liste non poteva vederlo, e
  // un debito che nessuno conta cresce. Ora `check_i18n_parita.sh` lo conta.
  "table_label_header", "xy_x_label", "xy_y_label", "pie_group_label",
];

function hasToken(v: unknown): v is string {
  return typeof v === "string" && v.indexOf("{{") >= 0;
}

/** Ritorna un clone dell'oggetto con i token risolti nei campi testo noti
 *  (inclusi options[].label, table_rows[].label, text_list_entries[].label).
 *  Non tocca tag, colori, id o altri dati. Se nessun token è presente ritorna
 *  l'oggetto originale (identità → nessun re-render inutile). */
export function localizeObject(obj: SynopticObject, lang: string, table?: LanguageTable | null): SynopticObject {
  // Without a language table only `{{user.*}}` can resolve: the plain text
  // fields are looked at for it, the rest stays as it is.
  if (!table || !lang) {
    if (!TEXT_FIELDS.some((f) => mentionsUser(obj[f]))) return obj;
    const out = { ...obj } as unknown as Record<string, unknown>;
    for (const f of TEXT_FIELDS) {
      const v = obj[f];
      if (mentionsUser(v)) out[f] = resolveMsg(v as string, lang, table);
    }
    return out as unknown as SynopticObject;
  }
  let out: SynopticObject | null = null;
  const ensure = () => (out ??= { ...obj });

  for (const f of TEXT_FIELDS) {
    const v = obj[f];
    if (hasToken(v)) (ensure() as unknown as Record<string, unknown>)[f] = resolveMsg(v, lang, table);
  }
  if (obj.options?.some((o) => hasToken(o.label))) {
    ensure().options = obj.options.map((o) => (hasToken(o.label) ? { ...o, label: resolveMsg(o.label, lang, table) } : o));
  }
  if (obj.table_rows?.some((r) => hasToken(r.label))) {
    ensure().table_rows = obj.table_rows.map((r) => (hasToken(r.label) ? { ...r, label: resolveMsg(r.label, lang, table) } : r));
  }
  if (obj.text_list_entries?.some((e) => hasToken(e.label))) {
    ensure().text_list_entries = obj.text_list_entries.map((e) => (hasToken(e.label) ? { ...e, label: resolveMsg(e.label, lang, table) } : e));
  }
  // F1.3: label delle serie bar/pie — erano gli unici testi visibili esclusi.
  if (obj.bar_series?.some((s) => hasToken(s.label))) {
    ensure().bar_series = obj.bar_series.map((s) => (hasToken(s.label) ? { ...s, label: resolveMsg(s.label, lang, table) } : s));
  }
  if (obj.pie_slices?.some((s) => hasToken(s.label))) {
    ensure().pie_slices = obj.pie_slices.map((s) => (hasToken(s.label) ? { ...s, label: resolveMsg(s.label, lang, table) } : s));
  }
  // 15-09-2026: le tre etichette annidate che restavano fuori. Il viewer LVGL
  // non le può tradurre perché il suo modello non ha nemmeno il campo
  // (`TableRow.unit`, `XySeries.label`, `TrendTrace.label` esistono solo qui):
  // è un buco del modello, non della traduzione, e lo dichiara
  // `check_i18n_parita.sh`.
  if (obj.table_rows?.some((r) => hasToken(r.unit))) {
    ensure().table_rows = (out ?? obj).table_rows!.map((r) => (hasToken(r.unit) ? { ...r, unit: resolveMsg(r.unit, lang, table) } : r));
  }
  if (obj.xy_series?.some((s) => hasToken(s.label))) {
    ensure().xy_series = obj.xy_series.map((s) => (hasToken(s.label) ? { ...s, label: resolveMsg(s.label, lang, table) } : s));
  }
  if (obj.trend_tags?.some((s) => hasToken(s.label))) {
    ensure().trend_tags = obj.trend_tags.map((s) => (hasToken(s.label) ? { ...s, label: resolveMsg(s.label, lang, table) } : s));
  }
  // Phase B3 (02-12-2026): the text and the format of each pipe label.
  if (obj.pipe_labels?.some((l) => hasToken(l.text) || hasToken(l.format))) {
    ensure().pipe_labels = obj.pipe_labels.map((l) => ({
      ...l,
      ...(hasToken(l.text) ? { text: resolveMsg(l.text, lang, table) } : {}),
      ...(hasToken(l.format) ? { format: resolveMsg(l.format, lang, table) } : {}),
    }));
  }
  if (obj.symbol_states?.some((e) => hasToken(e.label))) {
    ensure().symbol_states = obj.symbol_states.map((e) => (hasToken(e.label) ? { ...e, label: resolveMsg(e.label, lang, table) } : e));
  }
  return out ?? obj;
}

/** F1.3: risolve i token nel nome pagina (nav del viewer). */
export function localizePageName(name: string, lang: string, table?: LanguageTable | null): string {
  return resolveMsg(name, lang, table);
}

// `localizeObjects` viveva qui: localizzava l'array di primo livello di una
// pagina, e i chiamanti passavano oggetti già risolti. È stata tolta il
// 15-09-2026 perché **saltava i figli** di `grid` e `faceplate`, che nascono
// dentro `SvgObject` e non da quell'array. La localizzazione ora sta
// nell'imbuto (`SvgObject`, via `@/i18n/linguaContenuti`), dove passano tutti
// gli oggetti; tenerla anche qui vorrebbe dire due strade per la stessa cosa,
// di cui una sbagliata. `scripts/check_i18n_parita.sh` vieta che ritorni.
