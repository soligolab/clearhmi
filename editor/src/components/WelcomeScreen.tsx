import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { IconaUI } from "@/ui/IconaUI";
import { filterColumns, formatSize, NO_FILTERS, screensOf, sortProjects, type ColumnFilters, type SortKey } from "@/components/benvenuto/projectTable";
import { clickSort, firstDir, useProjectList, writeProjectList, type EngineFilter } from "@/components/benvenuto/projectListPrefs";
import { AnteprimaProgetto } from "@/components/benvenuto/AnteprimaProgetto";
import { MARGINE_PAGINA_BENVENUTO, TEXT_SCALE, TOUCH_MIN, campoAmpio, pulsantePrimario, pulsanteSecondario, schedaCliccabile } from "@/ui/base";
import { VersioneRuntime } from "@/components/VersioneRuntime";
import { NewProjectModal, type NewProjectTab } from "@/components/benvenuto/NuovoProgetto";
import { InstallaRuntimeModal } from "@/components/benvenuto/InstallaRuntime";
import { api, dimenticaVersioneProgetto } from "@/api/client";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import type { ProjectListEntry } from "@/types";
import { BarraIdentita } from "@/components/BarraIdentita";
import { PairPanel } from "@/components/PairPanel";
import { takePairCode } from "@/pairLink";
import { ChangePasswordScreen } from "@/components/ChangePasswordScreen";
import { FONT_IDE, FONT_IDE_MONO } from "@/ui/fontIde";

// ── styles ────────────────────────────────────────────────────────────────────
//
// Le costanti locali di prima stanno in `ui/base.ts` dal 28-10-2026: questo file
// si spezza in cinque, e ognuno dei pezzi le usa. I nomi corti restano come
// alias perché le righe che li usano sono centinaia, e cambiarle tutte in un
// commit che sposta file renderebbe illeggibile proprio lo spostamento.
const CARD = schedaCliccabile;
const BTN_PRIMARY = pulsantePrimario;
const BTN_GHOST = pulsanteSecondario;
const INPUT = campoAmpio;

// ── helpers ───────────────────────────────────────────────────────────────────

function formatDate(ms: number | null): string {
  if (!ms) return "—";
  return new Date(ms).toLocaleDateString("it-IT", {
    day: "2-digit", month: "2-digit", year: "numeric",
    hour: "2-digit", minute: "2-digit",
  });
}

// Il modale «Nuovo progetto», il navigatore di cartelle e l'installazione di
// un runtime vivono in `components/benvenuto/` dal 28-10-2026.
type Sezione = "tutti" | "archiviati" | "cestino";

const distintivo: React.CSSProperties = {
  fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: 4, padding: "1px 6px", whiteSpace: "nowrap", fontFamily: FONT_IDE_MONO,
};

// ── WelcomeScreen ─────────────────────────────────────────────────────────────

interface WelcomeScreenProps {
  /** Called once a project has been opened and the user must log in. */
  onProjectOpened: () => void;
}

/** `rif` e l'indirizzo (`<azienda>/<nome>`), `name` serve solo a mostrarlo e
 *  a precompilare il campo: due aziende possono avere lo stesso nome, quindi
 *  la riga in lavorazione si identifica col riferimento. */
type EditingState = { rif: string; name: string; mode: "rename" | "duplicate"; value: string };

/** I byte in GB, come li legge una persona. */
function gb(n: number): string {
  return `${(n / 1_073_741_824).toFixed(1)} GB`;
}

/** A size that reads (18-12-2026): «0.0 GB» said nothing to a new account with
 *  a few hundred kilobytes. MB under 1 GB, KB under 1 MB, 1024 per step like
 *  the server's refusal (`projects::misura_leggibile`). */
export function spazioLeggibile(n: number): string {
  if (n >= 1_073_741_824) return gb(n);
  if (n >= 1_048_576) return `${Math.round(n / 1_048_576)} MB`;
  return `${Math.max(0, Math.round(n / 1024))} KB`;
}

/** Days a project stays in the trash: the server's `trash::RETENTION_DAYS`. */
export const GIORNI_CESTINO = 30;

/** Whole days left before a trashed project is deleted; 0 on its last day. */
export function giorniAllaCancellazione(scadeMs: number, oraMs: number): number {
  return Math.max(0, Math.ceil((scadeMs - oraMs) / (24 * 3600 * 1000)));
}


/** A block of the list: your projects, then those of the other companies. */
export type Gruppo = { altra: boolean; elenco: ProjectListEntry[] };

/** The list in two blocks: the projects of your companies, then those of the
 *  others. The split stays: it is the line that says «from here down it is not
 *  yours» to who runs the platform (choice of the maintainer, 07-10-2026). The
 *  groups by technology and resolution and the company headings are gone
 *  (13-12-2026): the company is a column you can sort. */
export function senzaRaggruppare(progetti: ProjectListEntry[]): Gruppo[] {
  const mie = progetti.filter((p) => p.altra_azienda !== true);
  const altrui = progetti.filter((p) => p.altra_azienda === true);
  const out: Gruppo[] = [];
  if (mie.length) out.push({ altra: false, elenco: mie });
  if (altrui.length) out.push({ altra: true, elenco: altrui });
  return out;
}

/** Search by name or company, and filter by engine. The order is `sortProjects`. */
export function filtraProgetti(
  progetti: ProjectListEntry[],
  query: string,
  motore: EngineFilter,
): ProjectListEntry[] {
  const q = query.trim().toLowerCase();
  return progetti.filter((p) =>
    (motore === "tutti" || p.motore === motore) &&
    (!q || p.name.toLowerCase().includes(q) || (p.azienda ?? "").toLowerCase().includes(q)));
}

/** The company column shows only when the list has more than one company. */
export function piuAziende(progetti: ProjectListEntry[]): boolean {
  return new Set(progetti.map((p) => p.azienda ?? "")).size > 1;
}

/** The window width, to pick the layout (inline styles have no media query). */
function useMisuraFinestra(): { larghezza: number; altezza: number } {
  const leggi = () => (typeof window === "undefined"
    ? { larghezza: 1280, altezza: 800 }
    : { larghezza: window.innerWidth, altezza: window.innerHeight });
  const [m, setM] = useState(leggi);
  useEffect(() => {
    const on = () => setM(leggi());
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  return m;
}

/** Below this width the sidebar becomes a row and the table loses its columns. */
const LARGHEZZA_COLONNE = 1240;
/** The grid of the table; the company column only when there is more than one. */
function colonneTabella(conAzienda: boolean): string {
  return `128px minmax(0,1fr) ${conAzienda ? "110px " : ""}120px 120px 66px 58px 92px 46px 52px 68px ${TOUCH_MIN * 4 + 6}px`;
}

/** The orders of the narrow list: the three columns it can show. */
const ORDINI_STRETTI = ["name", "saved", "opened"] as const;

export function WelcomeScreen({ onProjectOpened }: WelcomeScreenProps) {
  const { t } = useTranslation();
  const { larghezza, altezza } = useMisuraFinestra();
  const stretto = larghezza < 640;
  // A short window (a 800×480 panel): the title block gives its room to the list.
  const basso = altezza < 700;
  const [query, setQuery] = useState("");
  // The order and the engine filter are saved (13-12-2026): in the account,
  // and in this browser. One sort for the table and for the narrow list.
  const { sort, engine: filtroMotore } = useProjectList();
  const setFiltroMotore = (engine: EngineFilter) => writeProjectList({ engine });
  const [sezione, setSezione] = useState<Sezione>("tutti");
  const [filters, setFilters] = useState<ColumnFilters>(NO_FILTERS);
  const [projects, setProjects]   = useState<ProjectListEntry[]>([]);
  const [loading, setLoading]     = useState(true);
  const [openingName, setOpening] = useState<string | null>(null);
  const [error, setError]         = useState<string | null>(null);
  const [showNew, setShowNew]     = useState(false);
  const [newTab, setNewTab]       = useState<NewProjectTab>("empty");
  const [showInstalla, setShowInstalla] = useState(false);
  // «Abbina un pannello» with no project: `""` = opened from the menu,
  // a code = opened from the panel QR link.
  const [pairing, setPairing] = useState<string | null>(null);
  const [editing, setEditing]     = useState<EditingState | null>(null);
  const [actionBusy, setActionBusy] = useState<string | null>(null);
  // Il cambio password volontario, chiesto dal menu della barra. Riusa la
  // schermata del cambio OBBLIGATO invece di una seconda copia del modulo:
  // due punti che scrivono la stessa password sono due punti che divergono.
  const [cambioPassword, setCambioPassword] = useState(false);
  // L'avviso di spazio, in cima all'elenco (decisione del maintainer,
  // 08-10-2026: avvisa prima, rifiuta al limite). Qui, perche e la schermata
  // da cui si crea un progetto — cioe il gesto che verrebbe rifiutato.
  const [spazio, setSpazio] = useState<
    { nome: string | null; usato_byte: number; max_byte: number; vicina: boolean; piena: boolean; applicata?: boolean }[]
  >([]);
  useEffect(() => {
    api.spazioMio().then(setSpazio).catch(() => setSpazio([]));
  }, []);
  const loadProjects = async () => {
    setLoading(true);
    try {
      const list = await api.listProjects();
      setProjects(list);
    } catch (e: any) {
      setError(e?.message ?? t("welcome.loadListError"));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => { loadProjects(); }, []);

  // Nel cloud ogni progetto ha il suo container: aprirlo vuol dire **andarci**,
  // non cambiare il progetto attivo di questo processo — che nel gateway non
  // esiste nemmeno, perché il gateway non apre progetti, li smista.
  const [gateway, setGateway] = useState(false);
  useEffect(() => {
    let vivo = true;
    api.identitaStato()
      .then((st) => {
        if (!vivo) return;
        setGateway(!!st.gateway);
        // Arrived from a panel QR (`#pair=…`, kept through the login).
        const code = st.gateway ? takePairCode() : null;
        if (code) setPairing(code);
      })
      .catch(() => { /* runtime vecchio: si continua col modello a istanza singola */ });
    return () => { vivo = false; };
  }, []);

  // Si apre per **riferimento**: `nome` resta solo per i messaggi.
  const handleOpen = async (rif: string, nome: string) => {
    setOpening(rif); setError(null);
    const name = nome;
    if (gateway) {
      // Con la barra finale: è la radice del progetto, e tutto quello che la
      // pagina costruisce da `location.pathname` (il watcher della build, le
      // chiamate con prefisso) deve partire da dentro, non dal livello sopra.
      // Each part encoded: a '#' or a '?' in a name cut the address (review
      // of 25-11-2026).
      window.location.assign(`/p/${rif.split("/").map(encodeURIComponent).join("/")}/`);
      return;
    }
    try {
      await api.openProject(rif);
      // Q30: la versione vista è quella del progetto di **prima**. Tenerla
      // farebbe rifiutare il primo salvataggio su quello nuovo con un 409 che
      // non ha nessuna corsa dietro — un conflitto inventato insegna a
      // ignorare i conflitti veri.
      dimenticaVersioneProgetto();
      onProjectOpened();
    } catch (e: any) {
      setError(t("welcome.errOpen", { name, err: e?.message ?? e }));
    } finally {
      setOpening(null);
    }
  };

  const handleCreated = async (rif: string, nome: string) => {
    setShowNew(false);
    await loadProjects();
    await handleOpen(rif, nome);
  };

  // The X moves a project to the trash (13-11-2026): deleted for good after
  // 30 days. An external project is only taken off the list, as before.
  const handleTrash = async (p: ProjectListEntry) => {
    if (p.external) return handleDelete(p);
    if (!(await conferma(t("welcome.confermaCestino", { name: p.name, n: GIORNI_CESTINO })))) return;
    setActionBusy(p.riferimento); setError(null);
    try {
      await api.trashProject(p.riferimento);
      await loadProjects();
    } catch (e: any) {
      setError(t("welcome.errCestino", { name: p.name, err: e?.message ?? e }));
    } finally {
      setActionBusy(null);
    }
  };
  const handleUntrash = async (p: ProjectListEntry) => {
    setActionBusy(p.riferimento); setError(null);
    try {
      await api.untrashProject(p.riferimento);
      await loadProjects();
    } catch (e: any) {
      setError(t("welcome.errCestino", { name: p.name, err: e?.message ?? e }));
    } finally {
      setActionBusy(null);
    }
  };
  const nelCestino = projects.filter((p) => p.cestino);
  // The live list: not archived, not in the trash, then search + filter + sort.
  const vivi = projects.filter((p) => !p.archiviato && !p.cestino);
  const visibili = filtraProgetti(vivi, query, filtroMotore);

  const handleDelete = async (p: ProjectListEntry) => {
    const confirmMsg = p.external
      ? t("welcome.confirmRemoveExternal", { name: p.name })
      : t("welcome.confirmDelete", { name: p.name });
    // Eliminare è per sempre; togliere un esterno dall'elenco lascia i file dove sono.
    if (!(await conferma({
      testo: confirmMsg,
      pericolo: !p.external,
      si: p.external ? t("welcome.removeFromList") : t("common.delete"),
    }))) return;
    setActionBusy(p.riferimento); setError(null);
    try {
      await api.deleteProject(p.riferimento);
      await loadProjects();
    } catch (e: any) {
      setError(t(p.external ? "welcome.errRemove" : "welcome.errDelete", { name: p.name, err: e?.message ?? e }));
    } finally {
      setActionBusy(null);
    }
  };

  // L'archivio (18-10-2026): il progetto resta al suo posto, nascosto e non
  // apribile, e continua a contare nella quota di spazio.
  const archiviati = projects.filter((p) => p.archiviato && !p.cestino);
  const handleArchivia = async (p: ProjectListEntry, archivia: boolean) => {
    if (archivia && !(await conferma(t("welcome.confermaArchivia", { name: p.name })))) return;
    setActionBusy(p.riferimento); setError(null);
    try {
      await (archivia ? api.archiveProject(p.riferimento) : api.unarchiveProject(p.riferimento));
      await loadProjects();
    } catch (e: any) {
      setError(t("welcome.errArchivia", { name: p.name, err: e?.message ?? e }));
    } finally {
      setActionBusy(null);
    }
  };

  const commitRename = async () => {
    if (!editing || editing.mode !== "rename") return;
    const { rif, name, value } = editing;
    const newName = value.trim();
    if (!newName || newName === name) { setEditing(null); return; }
    setActionBusy(rif); setEditing(null); setError(null);
    try {
      await api.renameProject(rif, newName);
      await loadProjects();
    } catch (e: any) {
      setError(t("welcome.errRename", { name, err: e?.message ?? e }));
    } finally {
      setActionBusy(null);
    }
  };

  const commitDuplicate = async () => {
    if (!editing || editing.mode !== "duplicate") return;
    const { rif, name, value } = editing;
    const newName = value.trim();
    if (!newName) { setEditing(null); return; }
    setActionBusy(rif); setEditing(null); setError(null);
    try {
      await api.duplicateProject(rif, newName);
      await loadProjects();
    } catch (e: any) {
      setError(t("welcome.errDuplicate", { name, err: e?.message ?? e }));
    } finally {
      setActionBusy(null);
    }
  };

  // Il cambio password volontario prende tutta la schermata, come quello
  // obbligato: e lo stesso modulo, e mostrarlo in due vesti diverse a seconda
  // di come ci si arriva sarebbe la stessa cosa detta due volte.
  if (cambioPassword) {
    return <ChangePasswordScreen onAnnulla={() => setCambioPassword(false)} />;
  }

  const linea = "1px solid var(--brand-surface-2, #334155)";
  const tenue = "var(--brand-text-muted, #94a3b8)";
  const colonne = larghezza >= LARGHEZZA_COLONNE;
  // The column filters exist only where the columns do.
  const conAzienda = piuAziende(vivi);
  const COLONNE = colonneTabella(conAzienda);
  const shown = sortProjects(colonne ? filterColumns(visibili, filters, formatDate) : visibili, sort);
  const clearFilters = () => { setQuery(""); setFiltroMotore("tutti"); setFilters(NO_FILTERS); };
  const filtering = !!query || filtroMotore !== "tutti" || (colonne && Object.values(filters).some((v) => v.trim()));

  const header = (key: SortKey, text: string) => {
    const on = sort.key === key;
    return (
      <button type="button" data-testid={`sort-${key}`} aria-pressed={on}
        onClick={() => writeProjectList({ sort: clickSort(sort, key) })}
        style={{ background: "none", border: "none", padding: 0, cursor: "pointer", textAlign: "left", font: "inherit", textTransform: "inherit", letterSpacing: "inherit", color: on ? "var(--brand-text, #e2e8f0)" : "inherit", whiteSpace: "nowrap" }}>
        {text}{on ? (sort.dir === "asc" ? " ▴" : " ▾") : ""}
      </button>
    );
  };
  const campoFiltro: React.CSSProperties = { ...INPUT, width: "100%", minWidth: 0, boxSizing: "border-box", padding: "4px 6px", fontSize: 12 };
  const filtro = (key: keyof ColumnFilters, label: string, placeholder = "") => (
    <input data-testid={`filter-${key}`} aria-label={label} placeholder={placeholder} style={campoFiltro}
      value={filters[key]} onChange={(e) => setFilters({ ...filters, [key]: e.target.value })} />
  );
  const laterale = larghezza >= 760;

  const voceVista = (id: Sezione, testo: string, n: number, testid?: string) => (
    <button type="button" data-testid={testid} aria-pressed={sezione === id} onClick={() => setSezione(id)}
      style={{
        display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10, minHeight: TOUCH_MIN, padding: "0 12px",
        borderRadius: 6, border: "none", cursor: "pointer", fontSize: 14, textAlign: "left", color: "inherit",
        background: sezione === id ? "var(--brand-surface-2, #334155)" : "transparent", fontWeight: sezione === id ? 600 : 400,
      }}>
      <span>{testo}</span><span style={{ color: tenue, fontSize: 12 }}>{n}</span>
    </button>
  );
  const voceAzione = (testo: string, onClick: () => void) => (
    <button type="button" onClick={onClick} style={{
      minHeight: TOUCH_MIN, padding: "0 12px", border: "none", background: "transparent", color: "inherit",
      cursor: "pointer", fontSize: 14, textAlign: "left", borderRadius: 6,
    }}>{testo}</button>
  );
  const vuoto = (testo: string, extra?: React.ReactNode) => (
    <div style={{ textAlign: "center", color: tenue, padding: 40, border: linea, borderRadius: 8, background: "var(--brand-surface, #1e293b)" }}>
      <div>{testo}</div>{extra}
    </div>
  );

  const riga = (p: ProjectListEntry) => {
    const isOpening  = openingName === p.riferimento;
    const isBusy     = actionBusy  === p.riferimento;
    const isEditing  = editing?.rif === p.riferimento;
    const isRenaming = isEditing && editing?.mode === "rename";
    const isDuping   = isEditing && editing?.mode === "duplicate";
    const dimmed     = (openingName || actionBusy) && !isOpening && !isBusy;
    const apri = () => { if (!openingName && !actionBusy && !isEditing) handleOpen(p.riferimento, p.name); };

    const nome = isRenaming ? (
      <input autoFocus style={{ ...INPUT, padding: "3px 8px", fontSize: 14, width: "100%" }}
        value={editing?.value ?? ""}
        onChange={(e) => setEditing({ ...editing!, value: e.target.value })}
        onKeyDown={(e) => {
          if (e.key === "Enter")  { e.preventDefault(); commitRename(); }
          if (e.key === "Escape") setEditing(null);
        }}
        onBlur={commitRename}
        onClick={(e) => e.stopPropagation()} />
    ) : (
      <span style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
        <span style={{ fontWeight: 600, fontSize: TEXT_SCALE.row, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{p.name}</span>
        {p.external && <span style={distintivo}>{t("welcome.externalBadge")}</span>}
      </span>
    );
    const salvato = isOpening ? t("welcome.opening") : isBusy ? "…" : formatDate(p.last_modified_ms);

    // The actions are buttons on the row (09-12-2026). Before, «Open →» and a
    // «⋯» menu held them; the maintainer: «Open non ha senso perché basta
    // premere qualsiasi punto della riga per aprire il progetto».
    const azione = (testo: string, icona: "matita" | "duplica" | "archivio" | "cestino" | "chiudi", testid: string, onClick: () => void, pericolo = false) => (
      <button type="button" data-testid={testid} onClick={onClick} disabled={!!openingName || !!actionBusy}
        title={testo} aria-label={`${testo}: ${p.name}`}
        style={{
          width: TOUCH_MIN, height: TOUCH_MIN, display: "flex", alignItems: "center", justifyContent: "center", padding: 0,
          border: "none", borderRadius: 6, background: "transparent", cursor: "pointer",
          color: pericolo ? "var(--brand-danger-soft, #fca5a5)" : tenue,
        }}>
        <IconaUI nome={icona} px={18} />
      </button>
    );

    return (
      <div key={p.riferimento}>
        <div data-testid="scheda-progetto" title={p.path} onClick={apri}
          style={{
            display: "grid", gridTemplateColumns: colonne ? COLONNE : "128px minmax(0,1fr) auto", gap: 12,
            alignItems: "center", padding: "8px 16px", borderBottom: linea, opacity: dimmed ? 0.45 : 1,
            cursor: openingName || actionBusy || isEditing ? "default" : "pointer",
          }}>
          <AnteprimaProgetto riferimento={p.riferimento} ms={p.anteprima_ms} riga />
          {colonne ? (
            <>
              {nome}
              {conAzienda && <span style={{ color: tenue, fontSize: 13, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{p.azienda ?? ""}</span>}
              <span style={{ color: tenue, fontSize: 13, fontVariantNumeric: "tabular-nums" }}>{salvato}</span>
              <span data-testid="aperto" style={{ color: tenue, fontSize: 13, fontVariantNumeric: "tabular-nums" }}>{p.last_opened_ms ? formatDate(p.last_opened_ms) : "—"}</span>
              <span style={{ fontFamily: FONT_IDE_MONO, fontSize: TEXT_SCALE.mono }}>{p.version ? `v${p.version}` : "—"}</span>
              <span>{p.motore ? <span style={distintivo}>{p.motore.toUpperCase()}</span> : null}</span>
              <span style={{ color: tenue, fontSize: 13 }}>{p.risoluzione ?? "—"}</span>
              <span style={{ fontSize: 13, textAlign: "right" }}>{p.tag_count ?? "—"}</span>
              <span style={{ fontSize: 13, textAlign: "right" }}>{p.source_count ?? "—"}</span>
              <span style={{ fontSize: 13, textAlign: "right", whiteSpace: "nowrap" }}>{formatSize(p.size_bytes)}</span>
            </>
          ) : (
            <div style={{ minWidth: 0 }}>
              {nome}
              <div style={{ color: tenue, fontSize: 12, marginTop: 2 }}>
                {[sort.key === "opened" && p.last_opened_ms ? `${t("welcome.colAperto")} ${formatDate(p.last_opened_ms)}` : salvato,
                  p.version ? `v${p.version}` : null, p.motore?.toUpperCase(), conAzienda ? p.azienda : null].filter(Boolean).join(" · ")}
                <br />
                {[p.tag_count !== undefined ? `${p.tag_count} ${t("welcome.colTag")}` : null,
                  p.source_count !== undefined ? `${p.source_count} ${t("welcome.colDriver")}` : null,
                  p.size_bytes !== undefined ? formatSize(p.size_bytes) : null].filter(Boolean).join(" · ")}
              </div>
            </div>
          )}
          <div style={{ display: "flex", justifyContent: "flex-end", gap: 2 }} onClick={(e) => e.stopPropagation()}>
            {azione(t("editor.rename"), "matita", `rename-${p.riferimento}`,
              () => setEditing({ rif: p.riferimento, name: p.name, mode: "rename", value: p.name }))}
            {azione(t("editor.duplicate"), "duplica", `duplicate-${p.riferimento}`,
              () => setEditing({ rif: p.riferimento, name: p.name, mode: "duplicate", value: `${p.name} ${t("common.copiaSuffisso")}` }))}
            {!p.external && azione(t("welcome.archivia"), "archivio", `archive-${p.riferimento}`, () => handleArchivia(p, true))}
            {p.external
              ? azione(t("welcome.removeFromList"), "chiudi", `trash-${p.riferimento}`, () => handleTrash(p), true)
              : azione(t("welcome.spostaNelCestino"), "cestino", `trash-${p.riferimento}`, () => handleTrash(p), true)}
          </div>
        </div>

        {isDuping && (
          <div style={{ display: "flex", gap: 8, alignItems: "center", padding: "8px 16px", borderBottom: linea }}>
            <span style={{ fontSize: 12, color: tenue, whiteSpace: "nowrap" }}>{t("welcome.copyName")}</span>
            <input autoFocus style={{ ...INPUT, padding: "4px 8px", fontSize: 13, flex: 1, minWidth: 0 }}
              value={editing?.value ?? ""}
              onChange={(e) => setEditing({ ...editing!, value: e.target.value })}
              onKeyDown={(e) => {
                if (e.key === "Enter")  { e.preventDefault(); commitDuplicate(); }
                if (e.key === "Escape") setEditing(null);
              }} />
            <button style={{ ...BTN_PRIMARY, padding: "4px 12px", fontSize: 13 }}
              onClick={commitDuplicate} title={t("common.conferma")}><IconaUI nome="conferma" titolo={t("common.conferma")} /></button>
            <button style={{ ...BTN_GHOST, padding: "4px 10px", fontSize: 13 }}
              onClick={() => setEditing(null)} title={t("common.annulla")}><IconaUI nome="chiudi" titolo={t("common.annulla")} /></button>
          </div>
        )}
      </div>
    );
  };

  return (
    <div style={{
      // The page does not scroll as a whole: `index-admin.html` hides the
      // overflow of the document. Only the list scrolls; the toolbar and the
      // sidebar stay in view whatever the number of projects.
      display: "flex", flexDirection: "column", height: "100vh", overflow: "hidden", boxSizing: "border-box",
      background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
      fontFamily: FONT_IDE,
    }}>
      {showNew && (
        <NewProjectModal onClose={() => setShowNew(false)} onCreate={handleCreated} initialTab={newTab} />
      )}
      {showInstalla && <InstallaRuntimeModal gateway={gateway} onClose={() => setShowInstalla(false)} />}
      {pairing !== null && <PairPanel initialCode={pairing} onClose={() => setPairing(null)} />}

      {/* `flex: none`: in a column of fixed height the bar would shrink. The
          padding gives back the room that the bar's negative margin cancels
          (see `BarraIdentita`, same constant). */}
      <div style={{ flex: "none", paddingTop: MARGINE_PAGINA_BENVENUTO, marginBottom: -28 }}>
        <BarraIdentita
          onCambiaPassword={() => setCambioPassword(true)}
          onPairPanel={gateway ? () => setPairing("") : undefined}
        />
      </div>

      {/* Solo chi e vicino o oltre: un avviso che c'e sempre non e un
          avviso. Con la quota spenta sul gateway (`applicata: false`,
          18-12-2026) niente avviso: direbbe «non puoi salvare», e non è vero.
          Il numero resta nella riga «Spazio» della colonna. */}
      {spazio.filter((a) => a.vicina && a.applicata !== false).map((a) => (
        <div key={a.nome ?? ""} style={{
          flex: "none", padding: "10px 20px", fontSize: 13, lineHeight: 1.5,
          color: a.piena ? "var(--brand-danger-soft, #fca5a5)" : "var(--brand-warning-soft, #fbbf24)",
          background: a.piena ? "var(--hmi-danger-bg, #7f1d1d33)" : "var(--hmi-warning-bg, #78350f33)",
          borderBottom: linea,
        }}>
          <IconaUI nome={a.piena ? "chiudi" : "avviso"} px={14} />{" "}
          {t(a.piena ? "welcome.spazioEsaurito" : "welcome.spazioQuasiEsaurito", {
            azienda: a.nome ?? t("welcome.aziendaQuestaInstallazione"),
            usato: gb(a.usato_byte),
            massimo: gb(a.max_byte),
          })}
        </div>
      ))}

      <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: laterale ? "row" : "column" }}>
        <nav aria-label={t("welcome.viste")} style={{
          flex: "none", display: "flex", flexDirection: laterale ? "column" : "row", flexWrap: laterale ? "nowrap" : "wrap",
          gap: 4, width: laterale ? 220 : "auto", padding: laterale ? "16px 12px" : "6px 12px", boxSizing: "border-box",
          background: "var(--brand-surface, #1e293b)", borderRight: laterale ? linea : "none", borderBottom: laterale ? "none" : linea,
        }}>
          {voceVista("tutti", t("welcome.vistaTutti"), vivi.length)}
          {voceVista("archiviati", t("welcome.vistaArchiviati"), archiviati.length, "archiviati-toggle")}
          {voceVista("cestino", t("welcome.vistaCestino"), nelCestino.length, "cestino-toggle")}
          {laterale && <div style={{ borderTop: linea, margin: "10px 0" }} />}
          {gateway && voceAzione(t("welcome.abbinaPannello"), () => setPairing(""))}
          {voceAzione(t("welcome.installRuntime"), () => setShowInstalla(true))}
          {laterale && <div style={{ flex: 1 }} />}
          {/* The space of the account, always (18-12-2026): the 1 GB of the
              Free profile is a real quota, and a limit is read before it
              arrives. One line per company with a limit; the colored notice
              above stays for near and over. */}
          {spazio.map((a) => (
            <div key={`spazio-${a.nome ?? ""}`} data-testid="spazio-usato"
              title={t("welcome.spazioUsatoTitolo", { azienda: a.nome ?? t("welcome.aziendaQuestaInstallazione") })}
              style={{ padding: laterale ? "0 12px 8px" : "0 12px", alignSelf: laterale ? "stretch" : "center", fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
              {t("welcome.spazioUsato", { usato: spazioLeggibile(a.usato_byte), massimo: spazioLeggibile(a.max_byte) })}
              {spazio.length > 1 && a.nome ? ` · ${a.nome}` : ""}
            </div>
          ))}
          {laterale && <div style={{ padding: "0 12px" }}><VersioneRuntime /></div>}
        </nav>

        <main style={{ flex: 1, minWidth: 0, minHeight: 0, display: "flex", flexDirection: "column" }}>
          <div data-testid="barra-strumenti" style={{
            flex: "none", display: "flex", flexWrap: "wrap", alignItems: "center", gap: 8,
            padding: stretto ? "8px 12px" : "12px 24px", borderBottom: linea,
          }}>
            {!basso && <h1 style={{ margin: 0, fontSize: TEXT_SCALE.pageTitle, marginRight: "auto" }}>{t(sezione === "tutti" ? "welcome.titolo" : sezione === "archiviati" ? "welcome.vistaArchiviati" : "welcome.vistaCestino")}</h1>}
            {sezione === "tutti" && projects.length > 0 && !colonne && (
              <>
                <input type="search" data-testid="cerca-progetti" value={query} onChange={(e) => setQuery(e.target.value)}
                  placeholder={t("welcome.cerca")} aria-label={t("welcome.cerca")}
                  style={{ ...INPUT, flex: stretto ? "1 1 100%" : "0 1 280px", padding: "7px 10px", fontSize: 14 }} />
                <div style={{ display: "flex", border: linea, borderRadius: 6, overflow: "hidden" }}>
                  {(["tutti", "web", "lvgl"] as const).map((m) => (
                    <button key={m} type="button" aria-pressed={filtroMotore === m} onClick={() => setFiltroMotore(m)}
                      style={{ background: filtroMotore === m ? "var(--brand-surface-2, #334155)" : "transparent", color: "inherit", border: "none", minHeight: TOUCH_MIN, padding: "0 12px", cursor: "pointer", fontSize: 13 }}>
                      {m === "tutti" ? t("welcome.tutti") : m.toUpperCase()}
                    </button>
                  ))}
                </div>
                <select data-testid="ordine-progetti" value={(ORDINI_STRETTI as readonly string[]).includes(sort.key) ? sort.key : ""}
                  aria-label={t("welcome.ordine")} title={t("welcome.ordine")}
                  onChange={(e) => {
                    const key = e.target.value as SortKey;
                    if (key) writeProjectList({ sort: { key, dir: firstDir(key) } });
                  }}
                  style={{ ...INPUT, width: "auto", padding: "6px 8px", fontSize: 13 }}>
                  {/* A sort chosen on a column of the wide table that this list does not show. */}
                  {!(ORDINI_STRETTI as readonly string[]).includes(sort.key) && <option value="">{t("welcome.ordineAltro")}</option>}
                  <option value="name">{t("welcome.ordineNome")}</option>
                  <option value="saved">{t("welcome.ordineModifica")}</option>
                  <option value="opened">{t("welcome.ordineApertura")}</option>
                </select>
              </>
            )}
            <button type="button" disabled={!!openingName} title={t("welcome.openFromZipTitle")}
              onClick={() => { setNewTab("zip"); setShowNew(true); }}
              style={{ ...BTN_GHOST, padding: "7px 14px", fontSize: 14, color: "var(--brand-text, #e2e8f0)" }}>
              {t("welcome.openFromZip")}
            </button>
            <button type="button" disabled={!!openingName} onClick={() => { setNewTab("empty"); setShowNew(true); }}
              style={{ ...BTN_PRIMARY, padding: "8px 16px", fontSize: 14 }}>
              {t("welcome.newProjectBtn")}
            </button>
          </div>

          <div style={{ flex: 1, minHeight: 0, overflowY: "auto", padding: stretto ? 12 : "20px 24px" }}>
            {error && (
              <div role="alert" style={{ color: "var(--brand-danger-soft, #fca5a5)", background: "var(--hmi-danger-bg, #7f1d1d33)", borderRadius: 6, padding: "10px 14px", marginBottom: 12, fontSize: 13 }}>{error}</div>
            )}
            {loading && vuoto(t("welcome.loading"))}

            {!loading && sezione === "tutti" && projects.length === 0 && (
              // The first access (07-12-2026): the three ways to start, each one
              // a button that opens the new-project window on the right tab.
              <div data-testid="primo-accesso" style={{ textAlign: "center", padding: 40, border: linea, borderRadius: 8, background: "var(--brand-surface, #1e293b)" }}>
                <div style={{ fontSize: 18, fontWeight: 600 }}>{t("welcome.primoAccessoTitolo")}</div>
                <div style={{ color: tenue, fontSize: 13, margin: "6px 0 18px" }}>{t("welcome.noProjects")}</div>
                <div style={{ display: "flex", gap: 10, justifyContent: "center", flexWrap: "wrap" }}>
                  {([
                    ["empty", "welcome.primoVuoto", "welcome.primoVuotoHint"],
                    ["template", "welcome.primoModello", "welcome.primoModelloHint"],
                    ["zip", "welcome.primoZip", "welcome.primoZipHint"],
                  ] as const).map(([tab, titolo, aiuto]) => (
                    <button key={tab} type="button" data-testid={`primo-${tab}`}
                      onClick={() => { setNewTab(tab); setShowNew(true); }}
                      style={{ ...CARD, flexDirection: "column", alignItems: "flex-start", gap: 4, width: 220, textAlign: "left", cursor: "pointer", color: "inherit", background: "var(--brand-bg, #0f172a)" }}>
                      <span style={{ fontWeight: 600, fontSize: 14 }}>{t(titolo)}</span>
                      <span style={{ fontSize: 12, color: tenue }}>{t(aiuto)}</span>
                    </button>
                  ))}
                </div>
              </div>
            )}

            {!loading && sezione === "tutti" && !colonne && projects.length > 0 && shown.length === 0 && vuoto(t("welcome.nessunRisultato"), (
              <button type="button" onClick={clearFilters} style={{ ...BTN_GHOST, marginTop: 14, padding: "7px 14px", fontSize: 14 }}>
                {t("welcome.togliFiltri")}
              </button>
            ))}

            {!loading && sezione === "tutti" && vivi.length > 0 && (colonne || shown.length > 0) && (
              <div style={{ border: linea, borderRadius: 8, background: "var(--brand-surface, #1e293b)" }}>
                {colonne && (
                  // The header and the filters stay in view while the rows scroll.
                  <div style={{ position: "sticky", top: stretto ? -12 : -20, zIndex: 10, background: "var(--brand-surface, #1e293b)", borderBottom: linea, borderRadius: "8px 8px 0 0" }}>
                    <div style={{ display: "grid", gridTemplateColumns: COLONNE, gap: 12, padding: "10px 16px 6px", fontSize: 11, textTransform: "uppercase", letterSpacing: 0.8, color: tenue }}>
                      <span />{header("name", t("welcome.colNome"))}{conAzienda && header("company", t("welcome.colAzienda"))}
                      {header("saved", t("welcome.colSalvato"))}{header("opened", t("welcome.colAperto"))}{header("version", t("welcome.colVersione"))}
                      {header("engine", t("welcome.colMotore"))}{header("screen", t("welcome.colSchermo"))}{header("tags", t("welcome.colTag"))}
                      {header("sources", t("welcome.colDriver"))}{header("size", t("welcome.colDimensione"))}<span />
                    </div>
                    <div style={{ display: "grid", gridTemplateColumns: COLONNE, gap: 12, padding: "0 16px 8px", alignItems: "center" }}>
                      <span />
                      <input type="search" data-testid="cerca-progetti" value={query} onChange={(e) => setQuery(e.target.value)}
                        placeholder={t("welcome.cerca")} aria-label={t("welcome.cerca")} style={campoFiltro} />
                      {conAzienda && filtro("company", t("welcome.colAzienda"))}
                      {filtro("saved", t("welcome.colSalvato"))}
                      {filtro("opened", t("welcome.colAperto"))}
                      {filtro("version", t("welcome.colVersione"))}
                      <select data-testid="filter-engine" aria-label={t("welcome.colMotore")} value={filtroMotore}
                        onChange={(e) => setFiltroMotore(e.target.value as EngineFilter)} style={{ ...campoFiltro, padding: "3px 2px" }}>
                        <option value="tutti">{t("welcome.tutti")}</option><option value="web">WEB</option><option value="lvgl">LVGL</option>
                      </select>
                      <select data-testid="filter-screen" aria-label={t("welcome.colSchermo")} value={filters.screen}
                        onChange={(e) => setFilters({ ...filters, screen: e.target.value })} style={{ ...campoFiltro, padding: "3px 2px" }}>
                        <option value="">{t("welcome.tutti")}</option>
                        {screensOf(vivi).map((r) => <option key={r} value={r}>{r}</option>)}
                      </select>
                      {filtro("tags", t("welcome.colTag"), "≥")}
                      {filtro("sources", t("welcome.colDriver"), "≥")}
                      {filtro("size", t("welcome.filtroMB"), "≥ MB")}
                      {filtering
                        ? <button type="button" data-testid="clear-filters" onClick={clearFilters} style={{ ...BTN_GHOST, padding: "4px 8px", fontSize: 12 }}>{t("welcome.togliFiltriBreve")}</button>
                        : <span />}
                    </div>
                  </div>
                )}
                {colonne && shown.length === 0 && (
                  <div style={{ padding: 32, textAlign: "center", color: tenue }}>{t("welcome.nessunRisultato")}</div>
                )}
                {/* Before the first company that is not yours there is one
                    notice, said once and not on every row (07-10-2026). */}
                {senzaRaggruppare(shown).map((g, i, tutti) => (
                  <div key={g.altra ? "1" : "0"}>
                    {g.altra && !tutti[i - 1]?.altra && (
                      <div style={{ display: "flex", alignItems: "center", gap: 8, padding: "14px 16px 6px", borderBottom: linea, fontSize: 11, color: tenue }}>
                        <IconaUI nome="bandiera" px={13} /><span>{t("welcome.altreAziende")}</span>
                      </div>
                    )}
                    {g.elenco.map(riga)}
                  </div>
                ))}
              </div>
            )}

            {/* L'archivio: il progetto resta al suo posto, per riprenderlo o
                spostarlo nel cestino. */}
            {!loading && sezione === "archiviati" && archiviati.length === 0 && vuoto(t("welcome.nessunArchiviato"))}
            {!loading && sezione === "archiviati" && archiviati.map((p) => (
              <div key={p.riferimento} data-testid={`archiviato-${p.riferimento}`} style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 10, padding: "10px 14px", marginBottom: 8, border: linea, borderRadius: 8, background: "var(--brand-surface, #1e293b)" }}>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ fontSize: TEXT_SCALE.row, fontWeight: 600 }}>{p.name}{p.azienda ? ` · ${p.azienda}` : ""}</div>
                  <div style={{ fontSize: 12, color: tenue }}>
                    {t("welcome.archiviatoIl", { date: formatDate(p.archiviato?.quando_ms ?? null), da: p.archiviato?.da || "?" })}
                  </div>
                </div>
                <button type="button" data-testid={`unarchive-${p.riferimento}`} disabled={actionBusy === p.riferimento}
                  style={{ ...BTN_GHOST, padding: "6px 12px", fontSize: 13 }} onClick={() => handleArchivia(p, false)}>{t("welcome.ripristina")}</button>
                <button type="button" title={t("editor.delete")} disabled={actionBusy === p.riferimento}
                  style={{ ...BTN_GHOST, padding: "6px 10px" }} onClick={() => handleTrash(p)}><IconaUI nome="chiudi" titolo={t("editor.delete")} /></button>
              </div>
            ))}

            {/* The trash (13-11-2026), with the days left. */}
            {!loading && sezione === "cestino" && (
              <div data-testid="cestino-titolo" style={{ fontSize: 13, marginBottom: 4 }}>
                {t("welcome.cestino", { n: nelCestino.length, giorni: GIORNI_CESTINO })}
              </div>
            )}
            {!loading && sezione === "cestino" && <div style={{ fontSize: 12, color: tenue, marginBottom: 12 }}>{t("welcome.cestinoNota")}</div>}
            {!loading && sezione === "cestino" && nelCestino.length === 0 && vuoto(t("welcome.cestinoVuoto"))}
            {!loading && sezione === "cestino" && nelCestino.map((p) => {
              const giorni = giorniAllaCancellazione(p.cestino!.scade_ms, Date.now());
              return (
                <div key={p.riferimento} data-testid={`cestino-${p.riferimento}`} style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 10, padding: "10px 14px", marginBottom: 8, border: linea, borderRadius: 8, background: "var(--brand-surface, #1e293b)" }}>
                  <div data-testid={`cestino-giorni-${p.riferimento}`}
                    title={t("welcome.cestinoScade", { date: formatDate(p.cestino!.scade_ms) })}
                    style={{
                      width: 52, flexShrink: 0, textAlign: "center", padding: "4px 0", borderRadius: 6,
                      background: giorni <= 3 ? "var(--hmi-danger-bg, #7f1d1d55)" : "var(--brand-bg, #0f172a)",
                      color: giorni <= 3 ? "var(--brand-danger-soft, #fca5a5)" : "var(--brand-text-2, #cbd5e1)",
                    }}>
                    <div style={{ fontSize: 18, fontWeight: 700, lineHeight: 1.1 }}>{giorni}</div>
                    <div style={{ fontSize: 10 }}>{t("welcome.cestinoGiorni", { count: giorni })}</div>
                  </div>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontSize: TEXT_SCALE.row, fontWeight: 600 }}>{p.name}{p.azienda ? ` · ${p.azienda}` : ""}</div>
                    <div style={{ fontSize: 12, color: tenue }}>
                      {t("welcome.cestinoIl", { date: formatDate(p.cestino!.quando_ms), da: p.cestino!.da || "?" })}
                    </div>
                  </div>
                  <button type="button" data-testid={`untrash-${p.riferimento}`} disabled={actionBusy === p.riferimento}
                    style={{ ...BTN_GHOST, padding: "6px 12px", fontSize: 13 }} onClick={() => handleUntrash(p)}>{t("welcome.ripristina")}</button>
                  <button type="button" data-testid={`delete-now-${p.riferimento}`} disabled={actionBusy === p.riferimento}
                    style={{ ...BTN_GHOST, padding: "6px 12px", fontSize: 13 }} onClick={() => handleDelete(p)}>{t("welcome.eliminaOra")}</button>
                </div>
              );
            })}
          </div>
        </main>
      </div>
    </div>
  );
}
