import { useEffect, useMemo, useRef, useState } from "react";
import { TendinaFluttuante } from "@/components/TendinaFluttuante";
import { useTranslation } from "react-i18next";
import { useAppStore } from "@/store";
import { tagCatalog } from "@/tagCatalog";
import { ePercorsoDiUnaRadice, eSegnaposto } from "@/tag/riconciliaTag";
import { QuickCreateTagModal } from "./QuickCreateTagModal";
import type { TagDataType } from "@/types";
import i18n from "i18next";
import { Icona } from "@/components/Icona";
import { FONT_IDE_MONO } from "@/ui/fontIde";

interface TagInputProps {
  value: string;
  onChange: (next: string) => void;
  placeholder?: string;
  style?: React.CSSProperties;
  /** Il tipo che chi ospita l'input lascia intuire (la mappatura, l'oggetto):
   *  precompila il modale «definisci», non impone niente. */
  tipoSuggerito?: TagDataType;
}

/** Lo stato di un id rispetto al progetto (Fase 0b). `dichiarato` non si
 *  segnala: è la normalità. `in-attesa` = ha già una definizione che il Salva
 *  creerà; `nuovo` = non dichiarato: il Salva lo creerà con il tipo dedotto,
 *  a meno che non lo si definisca da qui. I segnaposto dei faceplate e le
 *  stringhe vuote non hanno stato. */
export type StatoTag = "dichiarato" | "in-attesa" | "nuovo" | null;

/** Indentazione di una voce dell'albero, in pixel. */
const RIENTRO = 12;

/** Quante voci al massimo suggerisce il completamento. Sta sotto un campo del
 *  pannello destro, non in una pagina: un elenco lungo copre il resto. */
const MAX_SUGGERIMENTI = 10;

/** Le voci del catalogo che **completano** ciò che si sta digitando.
 *
 *  Serve alle variabili composite (Fase 2): scrivere `motore1` a mano e poi
 *  indovinare come si chiamano le sue foglie non è un lavoro da fare a
 *  memoria. Prefisso, non sottostringa — il ▾ resta il posto per cercare — e
 *  l'id già completo non si suggerisce da solo. */
export function suggerimentiPer<T extends { id: string }>(
  value: string,
  tags: readonly T[],
  max = MAX_SUGGERIMENTI,
): T[] {
  const v = value.trim();
  if (v === "" || eSegnaposto(v)) return [];
  const low = v.toLowerCase();
  return tags.filter((x) => x.id !== v && x.id.toLowerCase().startsWith(low)).slice(0, max);
}

/** Un tag che il runtime scrive da sé per una sorgente — `<id>.disponibile`,
 *  `<id>.diagnostics.*` e `<id>.expected_absence` (17-12-2026) — esiste senza
 *  essere dichiarato: offrirne la creazione col «＋» diceva il falso (tutorial
 *  T07, 03-11-2026). `expected_absence` c'è solo per una sorgente con
 *  l'assenza prevista; qui basta l'id, come per `diagnostics`. */
export function eTagImplicito(id: string, sorgenti: readonly string[]): boolean {
  return sorgenti.some((s) => id === `${s}.disponibile` || id === `${s}.expected_absence`
    || id.startsWith(`${s}.diagnostics.`));
}

export function statoTag(
  id: string,
  dichiarati: ReadonlySet<string>,
  inAttesa: ReadonlySet<string>,
  /** Le radici composite: un percorso dentro una di queste è dichiarato
   *  quanto il suo id (Fase 1b), e non va offerto per la creazione. */
  radici: readonly string[] = [],
  /** Gli id delle sorgenti: i loro tag impliciti non sono «nuovi». */
  sorgenti: readonly string[] = [],
): StatoTag {
  const t = id.trim();
  if (t === "" || eSegnaposto(t)) return null;
  if (dichiarati.has(t)) return "dichiarato";
  if (ePercorsoDiUnaRadice(t, radici)) return "dichiarato";
  if (eTagImplicito(t, sorgenti)) return "dichiarato";
  if (inAttesa.has(t)) return "in-attesa";
  return "nuovo";
}

/**
 * Text input with a ▾ button that opens a filterable tag-picker dropdown.
 * Free-text entry is always allowed.
 */
/** Quanto può allargarsi un elenco a tendina oltre il campo che lo apre: un id
 * come `host.TemperatureSensor.value` deve leggersi per intero (12-10-2026). Dal
 * 17-10-2026 la tendina esce dal flusso (`TendinaFluttuante`): prima era
 * `position: absolute` e il pannello proprietà la ritagliava, lasciando vedere
 * solo il tipo `i32` e mai il nome. */
const LARGHEZZA_MAX_TENDINA = 520;
const ALTEZZA_MAX_TENDINA = 260;

export function TagInput({ value, onChange, placeholder, style, tipoSuggerito }: TagInputProps) {
  const { t } = useTranslation();
  // Non solo `project.tags`: in molti progetti le variabili nascono dalle
  // mappature delle sorgenti (topic MQTT, registri Modbus, nodi OPC-UA) e non
  // vengono dichiarate a mano — guardando solo i tag dichiarati il selettore
  // risultava vuoto proprio nei progetti più realistici.
  const project = useAppStore((s) => s.project);
  const tags    = useMemo(() => tagCatalog(project), [project]);
  const inAttesa = useAppStore((s) => s.tagInAttesa);
  const aggiungiTagInAttesa = useAppStore((s) => s.aggiungiTagInAttesa);
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const dichiarati = useMemo(() => new Set((project?.tags ?? []).map((x) => x.id)), [project]);
  const idsInAttesa = useMemo(() => new Set(inAttesa.map((x) => x.id)), [inAttesa]);
  // A catalogue import that waits for the Save is a root too (05-12-2026):
  // its rows are paths of a variable the Save creates.
  const catalogImports = useAppStore((s) => s.catalogImports);
  const radiciComposite = useMemo(
    () => [
      ...(project?.tags ?? []).filter((x) => x.type_ref || x.array).map((x) => x.id),
      ...catalogImports.map((i) => i.tag.id),
    ],
    [project, catalogImports],
  );
  const idSorgenti = useMemo(() => (project?.sources ?? []).map((x) => x.id), [project]);
  const stato = statoTag(value, dichiarati, idsInAttesa, radiciComposite, idSorgenti);
  const [definisci, setDefinisci] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef     = useRef<HTMLInputElement>(null);
  const filterRef    = useRef<HTMLInputElement>(null);
  // Le tendine stanno in un portal fuori dal campo: i clic dentro di loro non
  // sono «fuori» anche se il contenitore non le contiene.
  const tendinaRef   = useRef<HTMLDivElement>(null);
  const [open, setOpen]     = useState(false);
  const [filter, setFilter] = useState("");
  // Il completamento mentre si digita: vive solo fra un tasto e l'altro, e
  // sparisce appena il campo perde il fuoco o si apre il selettore col ▾.
  const [digita, setDigita] = useState(false);
  const [evidenziato, setEvidenziato] = useState(0);
  const suggerimenti = useMemo(() => (digita && !open ? suggerimentiPer(value, tags) : []), [digita, open, value, tags]);

  // Close when focus leaves the component entirely.
  useEffect(() => {
    if (!open) return;
    const handler = (e: MouseEvent) => {
      const dove = e.target as Node;
      if (!containerRef.current?.contains(dove) && !tendinaRef.current?.contains(dove)) setOpen(false);
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [open]);

  // Focus the filter input after the dropdown mounts (avoids autoFocus blur race).
  useEffect(() => {
    if (open) filterRef.current?.focus();
  }, [open]);

  const q = filter.trim().toLowerCase();
  const filtered = tags.filter(
    (t) => !q || t.id.toLowerCase().includes(q)
              || (t.description ?? "").toLowerCase().includes(q)
              || (t.source ?? "").toLowerCase().includes(q)
  );

  const select = (id: string) => {
    onChange(id);
    setOpen(false);
    setFilter("");
    setDigita(false);
    inputRef.current?.focus();
  };

  // ↑/↓ scorrono, Invio e Tab accettano, Esc chiude senza toccare il testo.
  // Senza suggerimenti nessun tasto cambia comportamento: il campo resta un
  // campo di testo libero, come è sempre stato.
  const tasti = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (suggerimenti.length === 0) {
      if (e.key === "ArrowDown" && value.trim() !== "") setDigita(true);
      return;
    }
    if (e.key === "ArrowDown")      { e.preventDefault(); setEvidenziato((i) => (i + 1) % suggerimenti.length); }
    else if (e.key === "ArrowUp")   { e.preventDefault(); setEvidenziato((i) => (i <= 0 ? suggerimenti.length : i) - 1); }
    else if (e.key === "Enter" || e.key === "Tab") {
      // Con un id già esatto e nessuna freccia premuta (evidenziato = -1) si
      // tiene quello scritto: prima `livello` + Tab diventava `livello_opcua`,
      // il primo suggerimento (tutorial T08, 03-11-2026).
      const scelto = suggerimenti[evidenziato];
      if (scelto) { e.preventDefault(); select(scelto.id); }
      else setDigita(false);
    } else if (e.key === "Escape")  { e.preventDefault(); setDigita(false); }
  };

  return (
    <div ref={containerRef} style={{ position: "relative", display: "flex", gap: 2 }}>
      <input
        ref={inputRef}
        type="text"
        style={{ ...style, flex: 1, minWidth: 0 }}
        placeholder={placeholder}
        value={value}
        onChange={(e) => { onChange(e.target.value); setDigita(true); setEvidenziato(tags.some((x) => x.id === e.target.value.trim()) ? -1 : 0); }}
        onKeyDown={tasti}
        onBlur={() => setDigita(false)}
        spellCheck={false}
        autoComplete="off"
      />
      {(
        <button
          type="button"
          style={{
            flexShrink: 0,
            background: "var(--brand-surface, #1e293b)",
            border: "1px solid var(--brand-border, #475569)",
            borderRadius: 4,
            color: "var(--brand-text-muted, #94a3b8)",
            cursor: "pointer",
            padding: "0 6px",
            fontSize: 11,
            lineHeight: 1,
          }}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => { setFilter(""); setDigita(false); setOpen((o) => !o); }}
          tabIndex={-1}
          title={t("tagInput.select")}
        >
          ▾
        </button>
      )}
      {/* Lo stato dell'id (Fase 0b): «nuovo» apre il modale per definirlo
          prima che il Salva lo crei col tipo dedotto; «in attesa» dice che la
          definizione c'è già. Un id dichiarato non mostra niente. */}
      {stato === "nuovo" && (
        <button
          type="button"
          style={{ flexShrink: 0, background: "transparent", border: "1px dashed var(--brand-warning, #f59e0b)", borderRadius: 4,
                   color: "var(--brand-warning, #f59e0b)", cursor: "pointer", padding: "0 5px", fontSize: 11, lineHeight: 1 }}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => setDefinisci(true)}
          tabIndex={-1}
          title={t("tagInput.nuovoHint")}
          aria-label={t("tagInput.nuovoHint")}
        >
          ＋
        </button>
      )}
      {stato === "in-attesa" && (
        <span style={{ flexShrink: 0, alignSelf: "center", fontSize: 11, color: "var(--brand-text-muted, #94a3b8)" }}
              title={t("tagInput.inAttesaHint")} aria-label={t("tagInput.inAttesaHint")}><Icona emoji="⏳" /></span>
      )}
      {/* **La freccia che porta alla riga della variabile** (richiesta del
          maintainer, 26-10-2026). Sotto non c'è niente di nuovo: la scheda
          Variabili legge già `configFocus`, risolve una foglia sulla sua
          radice e porta la riga al centro dello schermo. Mancava solo il modo
          di arrivarci da dove la variabile si nomina, che sono diciotto punti
          diversi — e passano tutti di qui.

          Solo per un id **dichiarato**: per uno nuovo la riga non esiste
          ancora, e c'è già il ＋ che lo definisce. */}
      {stato === "dichiarato" && (
        <button
          type="button"
          style={{ flexShrink: 0, background: "var(--brand-surface, #1e293b)", border: "1px solid var(--brand-border, #475569)",
                   borderRadius: 4, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer", padding: "0 5px", fontSize: 11, lineHeight: 1 }}
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => navigateToConfig("tags", value.trim())}
          tabIndex={-1}
          title={t("tagInput.vaiAllaVariabile")}
          aria-label={t("tagInput.vaiAllaVariabile")}
          data-testid="vai-alla-variabile"
        >
          →
        </button>
      )}
      {/* Il completamento del percorso: stesso elenco del selettore, ma
          governato dalla tastiera e ancorato a ciò che si sta scrivendo. */}
      {suggerimenti.length > 0 && (
        <TendinaFluttuante
          role="listbox"
          ancora={containerRef}
          rif={tendinaRef}
          altezzaMax={ALTEZZA_MAX_TENDINA}
          larghezzaMax={LARGHEZZA_MAX_TENDINA}
          stile={{
            background: "var(--brand-bg, #0f172a)",
            border: "1px solid var(--brand-surface-2, #334155)",
            borderRadius: 4,
            boxShadow: "0 4px 16px rgba(0,0,0,0.5)",
          }}
        >
          {suggerimenti.map((sg, i) => (
            <div
              key={sg.id}
              role="option"
              aria-selected={i === evidenziato}
              style={{
                padding: "4px 8px", cursor: "pointer", display: "flex", gap: 8, alignItems: "baseline",
                background: i === evidenziato ? "var(--brand-surface, #1e293b)" : "",
              }}
              onMouseEnter={() => setEvidenziato(i)}
              onMouseDown={(e) => { e.preventDefault(); select(sg.id); }}
            >
              <span style={{ color: "var(--brand-text, #e2e8f0)", fontFamily: FONT_IDE_MONO, fontSize: 12, flexShrink: 0 }}>
                <span style={{ color: "var(--brand-text-subtle, #64748b)" }}>{sg.id.slice(0, value.trim().length)}</span>
                {sg.id.slice(value.trim().length)}
              </span>
              {sg.tipo && (
                <span style={{ marginLeft: "auto", flexShrink: 0, fontSize: 10, color: "var(--brand-text-subtle, #64748b)", fontFamily: FONT_IDE_MONO }}>
                  {sg.tipo}
                </span>
              )}
            </div>
          ))}
        </TendinaFluttuante>
      )}
      {definisci && (
        <QuickCreateTagModal
          initialId={value}
          tipoSuggerito={tipoSuggerito}
          onConfirm={(def) => { aggiungiTagInAttesa(def); if (def.id !== value) onChange(def.id); }}
          onClose={() => setDefinisci(false)}
        />
      )}
      {open && (
        <TendinaFluttuante
          ancora={containerRef}
          rif={tendinaRef}
          altezzaMax={ALTEZZA_MAX_TENDINA}
          larghezzaMax={LARGHEZZA_MAX_TENDINA}
          data-testid="tendina-tag"
          stile={{
            background: "var(--brand-bg, #0f172a)",
            border: "1px solid var(--brand-surface-2, #334155)",
            borderRadius: 4,
            boxShadow: "0 4px 16px rgba(0,0,0,0.5)",
          }}
        >
          <input
            ref={filterRef}
            type="text"
            placeholder={t("tagInput.filterPlaceholder")}
            style={{
              width: "100%",
              background: "var(--brand-surface, #1e293b)",
              border: "none",
              borderBottom: "1px solid var(--brand-surface-2, #334155)",
              color: "var(--brand-text, #e2e8f0)",
              padding: "5px 8px",
              fontSize: 11,
              boxSizing: "border-box",
              outline: "none",
            }}
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Escape") setOpen(false); }}
          />
          {filtered.map((t) => (
            <div
              key={t.id}
              // Fase 2: le foglie di un'istanza rientrano sotto la loro
              // radice, così `motore1.velocita` si legge come un figlio e non
              // come un id piatto che comincia per caso allo stesso modo.
              style={{ padding: "5px 8px", paddingLeft: 8 + (t.livello ?? 0) * RIENTRO, cursor: "pointer", display: "flex", gap: 8, alignItems: "baseline" }}
              onMouseEnter={(e) => { (e.currentTarget as HTMLDivElement).style.background = "var(--brand-surface, #1e293b)"; }}
              onMouseLeave={(e) => { (e.currentTarget as HTMLDivElement).style.background = ""; }}
              onMouseDown={() => select(t.id)}
            >
              {/* Il nome non si stringe: quando la tendina tocca il suo tetto
                  di larghezza, a cedere deve essere la descrizione — che ha i
                  puntini — e non l'identificativo, che e' quello che si sta
                  leggendo per scegliere. */}
              <span style={{ color: "var(--brand-text, #e2e8f0)", fontFamily: FONT_IDE_MONO, fontSize: 12, flexShrink: 0 }}>
                {t.radice ? t.id.slice(t.radice.length) : t.id}
              </span>
              {t.description && (
                <span style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: 11, flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {t.description}
                </span>
              )}
              {t.tipo && (
                <span style={{ marginLeft: t.description ? 0 : "auto", flexShrink: 0, fontSize: 10, color: "var(--brand-text-subtle, #64748b)", fontFamily: FONT_IDE_MONO }}>
                  {t.tipo}
                </span>
              )}
              {t.origin === "source" && (
                <span style={{ marginLeft: "auto", flexShrink: 0, fontSize: 10, color: "var(--brand-text-subtle, #64748b)" }}
                  title={i18n.t("tagInputMsg.variableInferredFromThisSource")}>
                  ↗ {t.source}
                </span>
              )}
            </div>
          ))}
          {filtered.length === 0 && (
            <div style={{ padding: "8px", fontSize: 11, color: "var(--brand-text-subtle, #64748b)", lineHeight: 1.5 }}>
              {tags.length === 0 ? t("tagInput.noTagsInProject") : t("tagInput.noTags")}
            </div>
          )}
        </TendinaFluttuante>
      )}
    </div>
  );
}
