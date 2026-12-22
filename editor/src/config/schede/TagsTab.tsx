import type { IdScheda } from "@/config/schede";
import React, { useMemo, useRef, useState } from "react";
import { AiutoTestata, AzioniTestata } from "@/config/slotTestata";
import { Trans, useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { Tenuta } from "@/components/Tenuta";
import { RinominaTagModal } from "@/components/RinominaTagModal";
import { OpzioniTipo } from "@/components/OpzioniTipo";
import { TipiTab } from "@/config/schede/TipiTab";
import { csvVariabiliETipi } from "@/tag/csvTag";
import { normalizzaTipo } from "@/tag/tipiScalari";
import { foglieDiTolleranti } from "@/tag/forma";
import { liveText, rememberLiveMode, rememberedLiveMode, type LiveMode } from "@/tag/liveValue";
import { leafHistory, leafHistoryDefault, relativePath, setLeafHistory } from "@/tag/memberHistory";
import { WRITE_ROLES, setLeafWriteRole } from "@/tag/memberWriteRoles";
import type { GeneratorSpec, TagDataType, TagDef } from "@/types";
import { buildTagUsage, usiDiUnTag } from "@/search/tagUsage";
import { UsiDelTag } from "@/editor/RigaTagLive";
import { radiceDi } from "@/tagCatalog";
import { useAppStore } from "@/store";
import { sourceTagIds } from "@/tagCatalog";
import { tagSorgenteSenzaVariabile } from "@/tag/riconciliaTag";
import { TRANS_COMP, AvvisoTestata, BarraConflittoSezione, S } from "@/config/comuni";
import { draftConflict, isFromDisk, patchRow } from "@/tag/tagsDraft";
import { CampoNumero } from "@/components/CampoNumero";
import { Icona } from "@/components/Icona";
import { TagExpressionPanel } from "@/tag/TagExpressionPanel";
import { TagMetaPanel, hasMeta } from "@/tag/TagMetaPanel";
import { ingressiMancanti } from "@/tag/ingressiMancanti";
import { FONT_IDE_MONO } from "@/ui/fontIde";
import { InlineText } from "@/config/InlineText";
import { LiveValue } from "@/config/LiveValue";

/** The leaves listed under an open variable (01-12-2026): an array of a PLC
 *  can have thousands, and the tab must stay usable; the filter by name finds
 *  the others. */
const MAX_FOGLIE_VISIBILI = 200;

// ── TAG tab ───────────────────────────────────────────────────────────────────

type TagSortCol = "id" | "description" | "data_type" | "history" | "datastore_id" | "value";

/** No rows = one empty row to fill (see the comment in `TagsTab`). */
const conRigaVuota = (v: TagDef[]): TagDef[] =>
  v.length ? v : [{ id: "", description: "", data_type: "float" }];

/** The style of a detail button of a tag row (λ, ⚙, ∿; 27-11-2026). A
 *  section with data has a tinted button; an open section has the accent
 *  border. The tokens are the ones every style sets (colourful dark and
 *  light, sober), so the mark reads in all of them. */
export function bottoneDettaglio(hasData: boolean, open: boolean): React.CSSProperties {
  return {
    ...S.btn("ghost"),
    fontWeight: "bold",
    ...(hasData ? {
      background: "var(--hmi-select-bg, #172554)",
      color: "var(--hmi-select-text, #93c5fd)",
      borderColor: "var(--hmi-select-border, #1e40af)",
    } : { color: "var(--brand-text-subtle, #94a3b8)" }),
    ...(open ? { boxShadow: "inset 0 -2px 0 var(--brand-primary, #3b82f6)" } : {}),
  };
}

export function TagsTab({ scheda }: { scheda: IdScheda }) {
  const { t } = useTranslation();
  const storeProject        = useAppStore((s) => s.project);
  const updateProjectTags   = useAppStore((s) => s.updateProjectTags);
  const updateProjectTypes  = useAppStore((s) => s.updateProjectTypes);
  const tagValues           = useAppStore((s) => s.tagValues);
  const datastoreIds        = storeProject?.datastores?.map((d) => ({ id: d.id, label: d.label })) ?? [];
  const setCurrentPage      = useAppStore((s) => s.setCurrentPage);
  const setConfigTab        = useAppStore((s) => s.setConfigTab);
  const navigateToConfig    = useAppStore((s) => s.navigateToConfig);
  const setConfigFocus      = useAppStore((s) => s.setConfigFocus);
  const configFocus         = useAppStore((s) => s.configFocus);
  const inQuestaScheda      = useAppStore((s) => s.configTab === "tags");
  /** La variabile scelta nell'albero. Una foglia (`motore1.velocita`)
   *  evidenzia la sua **radice**, che è la riga che la tabella ha davvero.
   *
   *  La radice non si ricava spezzando sul primo punto: un id piatto può
   *  contenerne (`host.Temeprature1` è un tag intero, non un'istanza), e così
   *  si evidenziava una riga «host» che non esiste — difetto trovato dal
   *  maintainer al primo collaudo, 25-09-2026. Si guarda invece quali id
   *  esistono davvero, e si prende il più lungo che sia prefisso del focus. */
  const radiceScelta = useMemo(
    () => (inQuestaScheda && configFocus
      ? radiceDi(configFocus, (storeProject?.tags ?? []).map((x) => x.id))
      : null),
    [inQuestaScheda, configFocus, storeProject?.tags],
  );
  const rigaScelta = useRef<HTMLTableRowElement | null>(null);
  React.useEffect(() => {
    rigaScelta.current?.scrollIntoView({ block: "center", behavior: "smooth" });
  }, [radiceScelta]);

  // Una scheda vuota mostrava solo la riga dei filtri, e il maintainer — il
  // 18-09-2026 — ci ha scritto dentro la variabile che voleva creare. Quindi:
  // niente righe = una riga vuota da compilare, come se «+ Aggiungi variabile»
  // fosse già premuto. Sta NELLO STATO e non in un effetto: il primo tentativo
  // era un `useEffect` su `tags.length`, e il `setTags([])` della
  // sincronizzazione dallo store, nello stesso giro di render, lo vinceva —
  // React tiene l'ultimo `set`, e a lunghezza invariata l'effetto non ripartiva.
  // `handleSave` scarta comunque le righe con id vuoto.
  // (`conRigaVuota` is at the top of the file.)
  // The draft is in the store since 09-12-2026 (`tagsDraft`, phase 4 of
  // docs/plans/2026-12-05-valori-live-dei-dispositivi.md): the device card of a
  // Modbus bus edits the same tags. Without a draft the tab shows the project.
  const tagsDraft      = useAppStore((s) => s.tagsDraft);
  const clearTagsDraft = useAppStore((s) => s.clearTagsDraft);
  const keepTagsDraft  = useAppStore((s) => s.keepTagsDraft);
  const clearTypesDraft = useAppStore((s) => s.clearTypesDraft);
  const tags = useMemo(
    () => tagsDraft?.rows ?? conRigaVuota(storeProject?.tags ?? []),
    [tagsDraft, storeProject?.tags],
  );
  /** Every change goes through here: it reads the rows of now from the store,
   *  so two changes in the same render do not lose the first. */
  const setTags = (fn: (prev: TagDef[]) => TagDef[]) => {
    const s = useAppStore.getState();
    s.putTagsDraft(fn(s.tagsDraft?.rows ?? conRigaVuota(s.project?.tags ?? [])));
  };
  const [exprOpen, setExprOpen] = useState<Set<number>>(new Set());
  const [liveMode, setLiveMode] = useState<LiveMode>(rememberedLiveMode);
  // F1: riga espandibile "⚙" con unità/decimali/scaling/range/limiti per tag.
  const [metaOpen, setMetaOpen] = useState<Set<number>>(new Set());
  // Le variabili strutturate aperte (02-11-2026): si vede da cosa sono fatte,
  // con le unità dei membri. Per id, così un riordino non apre la riga sbagliata.
  const [aperte, setAperte] = useState<Set<string>>(new Set());
  const apriChiudi = (id: string) => setAperte((a) => {
    const n = new Set(a);
    if (n.has(id)) n.delete(id); else n.add(id);
    return n;
  });
  // T-69 Fase D: riga espandibile "∿" con la forma d'onda generata.
  const [genOpen, setGenOpen] = useState<Set<number>>(new Set());
  // Sort + filtri per colonna e vista "non usate". L'ordinamento agisce su
  // una vista derivata [{tag, origIdx}]: lo stato `tags` NON viene riordinato
  // (le righe editano per indice, e su disco l'ordine resta quello originale).
  const [sort, setSort] = useState<{ col: TagSortCol; dir: 1 | -1 } | null>(null);
  const [fltId, setFltId] = useState("");
  const [fltDesc, setFltDesc] = useState("");
  const [fltType, setFltType] = useState("");
  const [fltHist, setFltHist] = useState("");
  const [fltUse, setFltUse] = useState("");
  const allPages = useAppStore((s) => s.pages);
  const allFaceplates = useAppStore((s) => s.faceplates);
  const [showImport, setShowImport] = useState(false);
  // Quale delle due viste si vede: la sceglie l'albero della Configurazione,
  // dove «Tipi» è una foglia sua (24-09-2026) ospitata da questa scheda.
  // L'altra resta montata (`Tenuta`), o cambiando vista si perderebbe la
  // bozza — lo stesso motivo per cui le schede di Configurazione non si
  // smontano dal 22-09-2026.
  const vista: "variabili" | "tipi" = scheda === "types" ? "tipi" : "variabili";
  const [revTipi, setRevTipi] = useState(0);
  const [importText, setImportText] = useState("");
  const [importMsg, setImportMsg]   = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  // «Modified» tracks the INTENT of the user, not a difference between draft
  // and project: a draft exists only after a change the user made.
  //
  // This tab was out of «Save all» from 2026-07-28, after a structural
  // compare draft-vs-store had written to disk a draft out of step for a
  // moment: audit `{"count": 0, "what": "tags"}` on a project with 16
  // variables on disk. The defect was the criterion, not the registration:
  // «different from the store» can be true while nobody touched anything.
  const touched = tagsDraft !== null;

  // The project changed under the draft (another tab saved, an import, the
  // assistant): the tab asks before it overwrites (`useSezioneSincronizzata`
  // explains the rule). The test reads the store, so it holds also for a
  // change made from the device card before this tab opened.
  const conflitto = useMemo(() => draftConflict(tagsDraft, storeProject?.tags), [tagsDraft, storeProject?.tags]);
  const sync = { conflitto, mantieni: keepTagsDraft, ricarica: clearTagsDraft };

  const addTag = () => setTags((prev) => [...prev, { id: "", description: "", data_type: "float" }]);

  // The rows that come from the disk: their id does not change in the field
  // (`isFromDisk`, `tag/tagsDraft.ts`).
  const righeDelDisco = useMemo(() => new Set<TagDef>(storeProject?.tags ?? []), [storeProject?.tags]);
  const vieneDalDisco = (tag: TagDef) => isFromDisk(tag, righeDelDisco);

  const updateTag = (idx: number, patch: Partial<TagDef>) =>
    setTags((prev) => prev.map((t, i) => (i === idx ? patchRow(t, patch, righeDelDisco) : t)));

  const removeTag = (idx: number) => setTags((prev) => conRigaVuota(prev.filter((_, i) => i !== idx)));

  // Fase 0c: rinomina ovunque, con anteprima; la scheda la offre solo per gli
  // id già dichiarati sul disco (la bozza si rinomina scrivendo nel campo).
  const [rinominaDi, setRinominaDi] = useState<string | null>(null);
  const [esitoRinomina, setEsitoRinomina] = useState<string | null>(null);
  const dichiaratiSalvati = useMemo(() => new Set((storeProject?.tags ?? []).map((x) => x.id)), [storeProject]);

  const toggleExpr = (idx: number) =>
    setExprOpen((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });

  const toggleMeta = (idx: number) =>
    setMetaOpen((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });

  const toggleGen = (idx: number) =>
    setGenOpen((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });

  const DEFAULT_GENERATOR: GeneratorSpec = { shape: "ramp", period_ms: 1000, min: 0, max: 100, enabled: true };

  /** Aggiorna il generatore del tag `idx`, riempiendo i campi assenti coi default. */
  const patchGenerator = (idx: number, tag: TagDef, patch: Partial<GeneratorSpec>) =>
    updateTag(idx, { generator: { ...DEFAULT_GENERATOR, ...tag.generator, ...patch } });

  /** The variables a source writes: the λ panel warns on them (09-12-2026). */
  const sorgentiDeiTag = useMemo(() => sourceTagIds(storeProject), [storeProject]);

  // Tag → dove è usato (pagine via collectTagIds, allarmi, espressioni di
  // altri tag, script globali). Ricette e funzioni Python restano fuori
  // (tag potenzialmente dinamici): "non usata" = candidata, da verificare.
  // F8.3 — logica spostata in @/search/tagUsage: la stessa risposta serve alla
  // ricerca dell'editor, e due copie divergerebbero alla prima aggiunta.
  const usedTagInfo = useMemo(
    () => buildTagUsage({
      pages: allPages, faceplates: allFaceplates,
      alarms: storeProject?.alarms, tags, globalScripts: storeProject?.global_scripts,
      functions: storeProject?.functions,
    }),
    [allPages, allFaceplates, storeProject?.alarms, storeProject?.global_scripts, storeProject?.functions, tags],
  );

  // The derived tags that read by name a tag that does not exist (04-12-2026):
  // Bad on the panel, a warning of the validator, an icon on the row here.
  const mancantiPerTag = useMemo(
    () => ingressiMancanti(tags, storeProject?.types ?? []),
    [tags, storeProject?.types],
  );

  // Vista derivata: filtro → sort; ogni riga conserva origIdx per l'editing.
  const { rows: view, leafHits } = useMemo(() => {
    let rows = tags.map((tag, origIdx) => ({ tag, origIdx }));
    const has = (v: string | undefined, q: string) => (v ?? "").toLowerCase().includes(q.toLowerCase());
    // A structured variable also matches by the path of a leaf
    // (`mcm280x_1.ingressi.ai1`), and then it opens on the leaves that match
    // (test of the 2.28.0-dev.13 on the WP630, 30-11-2026: nothing came up).
    const leafHits = new Map<string, Set<string>>();
    if (fltId) {
      rows = rows.filter((r) => {
        if (has(r.tag.id, fltId)) return true;
        const hits = foglieDiTolleranti(r.tag, storeProject?.types ?? [])
          .filter((f) => has(f.percorso, fltId)).map((f) => f.percorso);
        if (hits.length) leafHits.set(r.tag.id, new Set(hits));
        return hits.length > 0;
      });
    }
    if (fltDesc) rows = rows.filter((r) => has(r.tag.description, fltDesc));
    if (fltType) rows = rows.filter((r) => normalizzaTipo(r.tag.data_type) === fltType);
    if (fltHist) rows = rows.filter((r) => (r.tag.history ? "yes" : "no") === fltHist);
    if (fltUse) {
      rows = rows.filter((r) => {
        const usato = usiDiUnTag(r.tag, usedTagInfo, storeProject?.types ?? []).length > 0;
        return (usato ? "used" : "unused") === fltUse;
      });
    }
    if (sort) {
      const { col, dir } = sort;
      const key = (r: { tag: TagDef }): string | number | boolean => {
        switch (col) {
          case "history": return r.tag.history ?? false;
          case "datastore_id": return r.tag.datastore_id ?? "";
          case "value": {
            const v = tagValues[r.tag.id]?.value;
            return v === undefined ? "" : (v as string | number | boolean);
          }
          default: return (r.tag[col] ?? "") as string;
        }
      };
      rows = [...rows].sort((a, b) => {
        const va = key(a); const vb = key(b);
        if (col === "value") {
          // i tag senza valore live in fondo, qualunque direzione
          if (va === "" && vb !== "") return 1;
          if (vb === "" && va !== "") return -1;
          const na = Number(va); const nb = Number(vb);
          if (Number.isFinite(na) && Number.isFinite(nb)) return (na - nb) * dir;
        }
        if (typeof va === "boolean" && typeof vb === "boolean") {
          return (va === vb ? 0 : va ? 1 : -1) * dir;
        }
        return String(va).localeCompare(String(vb), undefined, { sensitivity: "base", numeric: true }) * dir;
      });
    }
    return { rows, leafHits };
  }, [tags, sort, fltId, fltDesc, fltType, fltHist, fltUse, usedTagInfo, tagValues, storeProject?.types]);

  const filtersActive = !!(fltId || fltDesc || fltType || fltHist || fltUse);
  const clearFilters = () => { setFltId(""); setFltDesc(""); setFltType(""); setFltHist(""); setFltUse(""); };
  const clickSort = (col: TagSortCol) =>
    setSort((prev) => (prev?.col !== col ? { col, dir: 1 } : prev.dir === 1 ? { col, dir: -1 } : null));
  const sortMark = (col: TagSortCol) => (sort?.col === col ? (sort.dir === 1 ? " ▲" : " ▼") : "");

  const handleExportCsv = () => {
    // Un file solo per variabili **e** tipi (22-09-2026): il perché e il
    // formato stanno in `tag/csvTag.ts`.
    const csv = csvVariabiliETipi(tags, storeProject?.types ?? []);
    const blob = new Blob([csv], { type: "text/csv;charset=utf-8;" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url; a.download = "variabili-e-tipi.csv"; a.click();
    URL.revokeObjectURL(url);
  };

  const handleImportSubmit = async () => {
    setImportMsg(null);
    try {
      const result = await api.importTagsCsv(importText);
      setImportMsg(t("cfgUi.tagsImported", { count: result.imported, tipi: result.tipi ?? 0 }));
      // Refresh from server
      const proj = await api.getProject();
      // The import has just written to the server: a draft of the variables
      // or of the types is out of date, and goes.
      clearTagsDraft();
      clearTypesDraft();
      if (proj.tags) updateProjectTags(proj.tags);
      if (proj.types) updateProjectTypes(proj.types);
      // The Types sub-tab mounts again: its selection starts from the new list.
      setRevTipi((n) => n + 1);
      setImportText("");
      // The import writes to the server without `saveAll`: the warnings in
      // the header are asked again here (defect 16 of sws-validator, 03-12-2026).
      void useAppStore.getState().aggiornaRilievi();
    } catch (e: unknown) {
      setImportMsg(t("cfgUi.errorMsg", { message: e instanceof Error ? e.message : t("cfgUi.importFailed") }));
    }
  };

  return (
    <div style={S.section}>
      {/* The store registers the draft among the pending sections
          (`putTagsDraft`, 09-12-2026): the tab shows only its notice. */}
      <AvvisoTestata notice={esitoRinomina} />
      {rinominaDi !== null && (
        <RinominaTagModal
          vecchio={rinominaDi}
          onDone={(e) => {
            // The rename wrote the project: the tab shows it, and says what happened.
            clearTagsDraft();
            const n = e.punti.reduce((a, p) => a + p.n, 0);
            setEsitoRinomina(t("rinomina.fatto", { n }));
            setTimeout(() => setEsitoRinomina(null), 6000);
          }}
          onClose={() => setRinominaDi(null)}
        />
      )}
      {showImport && (
        <div style={{
          position: "fixed", inset: 0, zIndex: 8000,
          background: "rgba(0,0,0,0.6)",
          display: "flex", alignItems: "center", justifyContent: "center",
        }}
          onClick={(e) => { if (e.target === e.currentTarget) setShowImport(false); }}
        >
          <div style={{ background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 8, width: 560, display: "flex", flexDirection: "column", gap: 10, padding: 16 }}>
            <div style={{ fontSize: 13, fontWeight: 700, color: "var(--brand-text-2, #cbd5e1)" }}>{t("cfgUi.importTagsFromCsv")}</div>
            <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>
              {t("cfgUi.firstRowHeaderRequiredColumns")} <code>id</code>. Opzionali: <code>kind</code>, <code>owner</code>, <code>data_type</code>, <code>type_ref</code>, <code>array</code>, <code>description</code>, <code>unit</code>, <code>decimals</code>, <code>history</code>, <code>member_history</code> (<code>a.b=true;c=false</code>), <code>member_write_roles</code> (<code>a.b=Viewer;c=Admin</code>), <code>expression</code>, <code>write_min_role</code>, <code>raw_min</code>/<code>raw_max</code>, <code>eng_min</code>/<code>eng_max</code>, <code>range_lo</code>/<code>range_hi</code>, <code>limit_*</code>.
              {" "}{t("cfgUi.csvKind")}
              {" "}{t("cfgUi.csvColonneAssenti")}
            </div>
            <input
              ref={fileRef}
              type="file"
              accept=".csv,text/csv"
              style={{ display: "none" }}
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (!file) return;
                const reader = new FileReader();
                reader.onload = (ev) => setImportText(ev.target?.result as string ?? "");
                reader.readAsText(file);
              }}
            />
            <button onClick={() => fileRef.current?.click()} style={{ ...S.btn("ghost"), alignSelf: "flex-start" }}>
              {t("cfgUi.scegliCsv")}
            </button>
            <textarea
              value={importText}
              onChange={(e) => setImportText(e.target.value)}
              placeholder={t("cfgUi.idDataTypeDescriptionHistory")}
              rows={8}
              style={{ ...S.input, fontFamily: FONT_IDE_MONO, fontSize: 11, resize: "vertical" }}
            />
            {importMsg && (
              <div style={{ fontSize: 12, color: importMsg.startsWith("✓") ? "var(--brand-success, #22c55e)" : "var(--brand-danger, #ef4444)" }}>
                {importMsg}
              </div>
            )}
            <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
              <button style={S.btn("ghost")} onClick={() => { setShowImport(false); setImportMsg(null); setImportText(""); }}>{t("common.cancel")}</button>
              <button style={S.btn("primary")} onClick={handleImportSubmit} disabled={!importText.trim()}>
                {t("cfgUi.import")}
              </button>
            </div>
          </div>
        </div>
      )}
      {/* Variabili e Tipi in una scheda sola (22-09-2026, scelta del
          maintainer): un tipo esiste solo per essere istanziato da una
          variabile, e tenerli in due schede separate rendeva possibile
          esportare le variabili senza i loro tipi — un file che non si può
          reimportare. Il Salva è uno (quello del progetto) e l'import/export
          CSV copre entrambe, quindi sta sopra tutte e due le viste. Il
          selettore fra le due è diventato l'albero (24-09-2026). */}
      {/* In the fixed header since 25-11-2026 (UI rule 4): the blue help text
          on the left, Export CSV and Import CSV on the right, next to the
          Save. The rows scroll under the header, not under the buttons. */}
      {vista === "variabili" && (
        <AiutoTestata>
          <Trans i18nKey="cfgUi.variablesNotice" values={{ tab: t("config.tabs.protocols") }} components={TRANS_COMP} />
        </AiutoTestata>
      )}
      <AzioniTestata>
        <div style={{ display: "flex", gap: 8, marginLeft: "auto" }}>
          <button style={S.btn("ghost")} onClick={handleExportCsv} title={t("cfg.downloadTagsCsv")}>{t("cfgUi.exportCsv")}</button>
          <button style={S.btn("ghost")} onClick={() => setShowImport(true)} title={t("cfg.importTagsCsv")}>{t("cfgUi.importCsv")}</button>
        </div>
      </AzioniTestata>

      <Tenuta attiva={vista === "tipi"}>
        <TipiTab key={revTipi} incorporata variabiliToccate={touched}
          onIstanzaCreata={(id) => { setConfigTab("tags"); setConfigFocus(id); }} />
      </Tenuta>
      <Tenuta attiva={vista === "variabili"}>

      <table style={S.table}>
        {/* The header stays while the rows scroll (phase 2c). */}
        <thead style={{ position: "sticky", top: -24, zIndex: 2, background: "var(--brand-bg, #0f172a)" }}>
          <tr>
            <th style={{ ...S.th, width: 18 }} title={t("cfg.unusedLegend")}>●</th>
            <th style={{ ...S.th, width: "21%", cursor: "pointer", userSelect: "none" }} onClick={() => clickSort("id")}>{t("cfg.tagId")}{sortMark("id")}</th>
            <th style={{ ...S.th, width: "24%", cursor: "pointer", userSelect: "none" }} onClick={() => clickSort("description")}>{t("cfg.description")}{sortMark("description")}</th>
            <th style={{ ...S.th, width: "9%", cursor: "pointer", userSelect: "none" }} onClick={() => clickSort("data_type")}>{t("cfg.type")}{sortMark("data_type")}</th>
            <th style={{ ...S.th, width: "6%", textAlign: "center", cursor: "pointer", userSelect: "none" }} onClick={() => clickSort("history")}>{t("cfg.history")}{sortMark("history")}</th>
            <th style={{ ...S.th, width: "15%", cursor: "pointer", userSelect: "none" }} onClick={() => clickSort("datastore_id")}>{t("cfg.datastore")}{sortMark("datastore_id")}</th>
            <th style={{ ...S.th, width: "12%", cursor: "pointer", userSelect: "none" }} onClick={() => clickSort("value")}>
              {t("cfg.liveValue")}{sortMark("value")}
              {/* Phase C1: raw or formatted, for the whole table, remembered. */}
              <button type="button" data-testid="live-mode"
                title={t(liveMode === "raw" ? "cfg.liveRawHint" : "cfg.liveFormattedHint")}
                onClick={(e) => {
                  e.stopPropagation();
                  const m: LiveMode = liveMode === "raw" ? "formatted" : "raw";
                  rememberLiveMode(m);
                  setLiveMode(m);
                }}
                style={{ ...S.btn("ghost"), fontSize: 10, padding: "0 4px", marginLeft: 4 }}>
                {t(liveMode === "raw" ? "cfg.liveRaw" : "cfg.liveFormatted")}
              </button>
            </th>
            <th style={S.th} />
          </tr>
          {/* riga filtri per colonna — con sfondo ed etichetta, perché a scheda
              vuota è l'unica riga che si vede e somigliava a una riga da compilare */}
          <tr style={{ background: "rgba(148, 163, 184, 0.10)" }}>
            <td style={{ ...S.td, fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", whiteSpace: "nowrap", fontStyle: "italic" }}>
              <Icona emoji="🔍" /> {t("cfg.filterRowLabel")}
            </td>
            <td style={S.td}>
              <input style={{ ...S.input, fontSize: 11 }} placeholder={t("cfg.filterPh")} value={fltId}
                onChange={(e) => setFltId(e.target.value)} spellCheck={false} />
            </td>
            <td style={S.td}>
              <input style={{ ...S.input, fontSize: 11 }} placeholder={t("cfg.filterPh")} value={fltDesc}
                onChange={(e) => setFltDesc(e.target.value)} spellCheck={false} />
            </td>
            <td style={S.td}>
              <select style={{ ...S.input, fontSize: 11, cursor: "pointer" }} value={fltType} onChange={(e) => setFltType(e.target.value)}>
                <option value="">—</option>
                <OpzioniTipo />
              </select>
            </td>
            <td style={S.td}>
              <select style={{ ...S.input, fontSize: 11, cursor: "pointer" }} value={fltHist} onChange={(e) => setFltHist(e.target.value)}>
                <option value="">—</option>
                <option value="yes">{t("common.yes")}</option>
                <option value="no">{t("common.no")}</option>
              </select>
            </td>
            <td style={S.td}>
              <select style={{ ...S.input, fontSize: 11, cursor: "pointer" }} value={fltUse} onChange={(e) => setFltUse(e.target.value)}>
                <option value="">{t("cfg.useAll")}</option>
                <option value="unused">{t("cfg.useUnused")}</option>
                <option value="used">{t("cfg.useUsed")}</option>
              </select>
            </td>
            <td style={S.td} colSpan={2}>
              {filtersActive && (
                <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", whiteSpace: "nowrap" }}>
                  {view.length}/{tags.length}{" "}
                  <button onClick={clearFilters} title={t("cfg.filterClear")}
                    style={{ background: "transparent", border: "none", color: "var(--brand-danger-soft, #fca5a5)", cursor: "pointer", fontSize: 11 }}>✕</button>
                </span>
              )}
            </td>
          </tr>
        </thead>
        <tbody>
          {view.map(({ tag, origIdx: i }: { tag: TagDef; origIdx: number }) => {
            const tv = tagValues[tag.id];
            // Le foglie contano: un oggetto si lega a `motore1.velocita`, non
            // a `motore1`. Senza, l'istanza risultava «non usata» e si poteva
            // cancellare lasciando la pagina legata al nulla.
            const usiTag = usiDiUnTag(tag, usedTagInfo, storeProject?.types ?? []);
            const uses = usiTag.length > 0 ? usiTag : undefined;
            const unused = tag.id.trim() !== "" && !uses;
            // La variabile scelta nell'albero: qui si legge il suo dettaglio,
            // perché il riquadro dentro l'albero «creava confusione»
            // (maintainer, 25-09-2026). Una foglia evidenzia la sua radice.
            const scelta = radiceScelta !== null && tag.id === radiceScelta;
            const hits = leafHits.get(tag.id);
            const tutte = foglieDiTolleranti(tag, storeProject?.types ?? []);
            const foglie = hits && !aperte.has(tag.id) ? tutte.filter((f) => hits.has(f.percorso)) : tutte;
            const aperta = foglie.length > 0 && (aperte.has(tag.id) || !!hits);
            // The detail rows (meta, expression, generator) belong to the
            // variable above them (27-11-2026, the maintainer: «sembra un pezzo
            // scollegato dalla variabile»). They take the background of their
            // row, an accent bar on the left joins them to it, and there is no
            // line between the variable and its details: the line comes after
            // the last detail.
            const rowBg = scelta ? "var(--brand-surface, #1e293b)" : unused ? "rgba(245,158,11,0.07)" : i % 2 === 0 ? "transparent" : "var(--brand-bg, #0f172a)";
            const showMeta = metaOpen.has(i);
            // Every detail opens and closes with its button, with or without
            // data (27-11-2026, the maintainer). Before, a tag with an
            // expression or a generator kept that row open for good.
            const showExpr = exprOpen.has(i);
            const showGen = genOpen.has(i);
            const lastDetail = showGen ? "gen" : showExpr ? "expr" : showMeta ? "meta" : null;
            const detailJoined = lastDetail !== null && !aperta && !scelta;
            const tdRow = detailJoined ? { ...S.td, borderBottom: "none" } : S.td;
            // The first cell of a detail row is empty and carries the accent
            // bar; the content starts in the Tag ID column, aligned with the
            // left edge of the name field (27-11-2026, the maintainer).
            const detailTd = (which: "meta" | "expr" | "gen"): React.CSSProperties => ({
              ...S.td,
              ...(which === lastDetail ? {} : { borderBottom: "none" }),
            });
            const detailBar = (which: "meta" | "expr" | "gen") => (
              <td style={{ ...detailTd(which), boxShadow: "inset 3px 0 0 var(--brand-primary, #3b82f6)" }} />
            );
            return (
              <React.Fragment key={i}>
              <tr
                ref={scelta ? rigaScelta : undefined}
                style={{
                  background: rowBg,
                  outline: scelta ? "1px solid var(--brand-primary, #3b82f6)" : undefined,
                }}
              >
                <td style={{ ...tdRow, textAlign: "center", ...(detailJoined ? { boxShadow: "inset 3px 0 0 var(--brand-primary, #3b82f6)" } : {}) }}
                  title={unused ? t("cfg.unusedHint") : uses ? `${t("cfg.usedIn")}: ${uses.slice(0, 4).map((u) => u.where).join(", ")}${uses.length > 4 ? "…" : ""}` : ""}>
                  {unused
                    ? <span style={{ color: "var(--brand-warning, #f59e0b)", fontSize: 12 }}>●</span>
                    : uses
                      ? <span style={{ color: "var(--brand-surface-2, #334155)", fontSize: 12 }}>●</span>
                      : null}
                </td>
                <td style={tdRow}>
                  <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
                    {foglie.length > 0 && (
                      <button type="button" data-testid={`espandi-${tag.id}`} onClick={() => apriChiudi(tag.id)}
                        title={t(aperta ? "cfg.tagComprimi" : "cfg.tagEspandi", { n: foglie.length })}
                        style={{ ...S.btn("ghost"), padding: "0 4px", width: 20 }}>
                        {aperta ? "▾" : "▸"}
                      </button>
                    )}
                    {vieneDalDisco(tag) ? (
                      // A saved ID is text in Mono (phase 2c): it changes only
                      // with «Rename», which updates every use.
                      <span
                        data-testid={`id-salvato-${tag.id}`}
                        title={t("cfg.savedTagIdLocked")}
                        style={{ fontFamily: FONT_IDE_MONO, fontSize: 12, padding: "2px 8px", color: "var(--brand-text, #e2e8f0)",
                                 whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis", userSelect: "text" }}
                      >{tag.id}</span>
                    ) : (
                      <input
                        style={S.input}
                        placeholder="es. pump1.speed"
                        value={tag.id}
                        onChange={(e) => updateTag(i, { id: e.target.value })}
                        spellCheck={false}
                      />
                    )}
                  </div>
                </td>
                <td style={tdRow}>
                  <InlineText
                    testid={`descrizione-${i}`}
                    placeholder={t("cfg.descriptionOptional")}
                    value={tag.description ?? ""}
                    onChange={(v) => updateTag(i, { description: v })}
                  />
                </td>
                <td style={tdRow}>
                  {/* Mostra il nome canonico (`int` → i64) ma scrive nel file solo
                      quando l'utente cambia: gli alias sopravvivono finché si vuole. */}
                  <select
                    style={{ ...S.input, cursor: "pointer" }}
                    value={tag.type_ref ? `@${tag.type_ref}` : (normalizzaTipo(tag.data_type) ?? "f64")}
                    onChange={(e) => {
                      const v = e.target.value;
                      // Fase 2: scegliendo un tipo struttura la variabile
                      // diventa un'**istanza**, e le sue parti si raggiungono
                      // per percorso. `data_type` resta com'è: non conta più,
                      // e riportarlo indietro non deve perdere niente.
                      updateTag(i, v.startsWith("@")
                        ? { type_ref: v.slice(1) }
                        : { data_type: v as TagDataType, type_ref: undefined });
                    }}
                  >
                    <OpzioniTipo />
                    {(storeProject?.types ?? []).length > 0 && (
                      <optgroup label={t("cfg.tagTipiProgetto")}>
                        {(storeProject?.types ?? []).map((td) => (
                          <option key={td.id} value={`@${td.id}`}>{td.id}</option>
                        ))}
                      </optgroup>
                    )}
                  </select>
                </td>
                <td style={{ ...tdRow, textAlign: "center" }}>
                  <input
                    type="checkbox"
                    checked={tag.history ?? false}
                    onChange={(e) => updateTag(i, { history: e.target.checked })}
                    style={{ cursor: "pointer" }}
                  />
                </td>
                <td style={tdRow}>
                  {datastoreIds.length > 0 ? (
                    <select
                      style={{ ...S.input, cursor: "pointer" }}
                      value={tag.datastore_id ?? ""}
                      onChange={(e) => updateTag(i, { datastore_id: e.target.value || undefined })}
                      disabled={!tag.history}
                    >
                      <option value="">(default)</option>
                      {datastoreIds.map((d) => (
                        <option key={d.id} value={d.id}>{d.label}</option>
                      ))}
                    </select>
                  ) : (
                    <span style={{ color: "var(--brand-text-subtle, #94a3b8)", fontSize: 11 }}>—</span>
                  )}
                </td>
                <td style={{ ...tdRow, textAlign: "right" }}>
                  {tv == null && tutte.length > 0 ? (() => {
                    // A structured variable has no value of its own on the wire:
                    // only its leaves arrive. Show how many leaves are Good, in the
                    // colour of the worst one (06-12-2026), not a grey dash.
                    const q = tutte.map((f) => tagValues[f.percorso]?.quality);
                    const peggiore = q.includes("Bad") ? "Bad" : q.some((x) => x === undefined || x !== "Good") ? "Uncertain" : "Good";
                    const vive = q.some((x) => x !== undefined);
                    return (
                      <span style={{
                        fontSize: 12,
                        color: !vive ? "var(--brand-surface-2, #334155)"
                          : peggiore === "Good" ? "var(--brand-success, #22c55e)"
                          : peggiore === "Bad" ? "var(--brand-danger, #ef4444)" : "var(--brand-warning, #eab308)",
                      }}>
                        {vive ? t("cfg.tagFoglieStato", { good: q.filter((x) => x === "Good").length, n: tutte.length }) : "—"}
                      </span>
                    );
                  })() : tv != null ? (
                    <LiveValue state={tv} text={liveText(tv.value, tag, liveMode)} />
                  ) : (
                    <span style={{ color: "var(--brand-surface-2, #334155)", fontSize: 12 }}>—</span>
                  )}
                </td>
                <td style={{ ...tdRow, textAlign: "right" }}>
                  {/* One line of buttons of the same height (27-11-2026). */}
                  <div style={{ display: "flex", gap: 4, justifyContent: "flex-end", alignItems: "center", flexWrap: "nowrap" }}>
                  <button
                    data-testid={`dettaglio-expr-${i}`}
                    aria-pressed={showExpr}
                    style={{ ...bottoneDettaglio(!!tag.expression, showExpr), fontFamily: FONT_IDE_MONO }}
                    title={t("cfg.computedExpr")}
                    onClick={() => toggleExpr(i)}
                  >
                    λ
                  </button>
                  {mancantiPerTag.has(tag.id) && (
                    <button
                      data-testid={`ingressi-mancanti-${i}`}
                      style={{ ...bottoneDettaglio(true, false), color: "var(--brand-warning, #eab308)" }}
                      title={t("cfgUi.missingInputs", {
                        n: mancantiPerTag.get(tag.id)!.length,
                        names: mancantiPerTag.get(tag.id)!.join(", "),
                      })}
                      onClick={() => { if (!showExpr) toggleExpr(i); }}
                    >
                      <Icona emoji="⚠" />
                    </button>
                  )}
                  <button
                    data-testid={`dettaglio-meta-${i}`}
                    aria-pressed={showMeta}
                    style={bottoneDettaglio(hasMeta(tag), showMeta)}
                    title={t("cfg.tagMeta")}
                    onClick={() => toggleMeta(i)}
                  >
                    <Icona emoji="⚙" />
                  </button>
                  <button
                    data-testid={`dettaglio-gen-${i}`}
                    aria-pressed={showGen}
                    style={bottoneDettaglio(!!tag.generator, showGen)}
                    title={t("cfg.tagGenerator")}
                    onClick={() => toggleGen(i)}
                  >
                    ∿
                  </button>
                  {dichiaratiSalvati.has(tag.id) && (
                    <button style={S.btn("ghost")} title={t("cfg.renameTag")} onClick={() => setRinominaDi(tag.id)}><Icona emoji="✎" /></button>
                  )}
                  {/* Fase 0c: una variabile usata non si cancella — al salvataggio
                      rinascerebbe (regola 0b). Prima si tolgono i riferimenti. */}
                  <button style={{ ...S.btn("danger"), ...(uses ? { opacity: 0.4, cursor: "not-allowed" } : {}) }}
                          disabled={!!uses}
                          title={uses ? t("cfg.deleteUsedHint", { n: uses.length, dove: uses.slice(0, 3).map((u) => u.where).join(", ") }) : undefined}
                          onClick={() => { if (!uses) removeTag(i); }}>✕</button>
                  </div>
                </td>
              </tr>
              {/* Le foglie di una variabile strutturata, in sola lettura: unità,
                  decimali e intervallo stanno nei membri del tipo, e si cambiano
                  lì (una sezione per dato). */}
              {aperta && foglie.slice(0, MAX_FOGLIE_VISIBILI).map((f) => {
                const v = tagValues[f.percorso];
                const m = f.membro;
                const intervallo = m?.range_lo !== undefined || m?.range_hi !== undefined
                  ? `${m?.range_lo ?? "…"}..${m?.range_hi ?? "…"}` : "";
                return (
                  <tr key={f.percorso} data-testid={`foglia-${f.percorso}`} style={{ fontSize: 12, color: "var(--brand-text-2, #cbd5e1)" }}>
                    <td style={S.td} />
                    <td style={{ ...S.td, fontFamily: FONT_IDE_MONO, paddingLeft: 30 }}>{f.percorso.slice(tag.id.length)}</td>
                    <td style={{ ...S.td, color: "var(--brand-text-subtle, #94a3b8)" }}>{m?.description ?? ""}</td>
                    <td style={{ ...S.td, fontFamily: FONT_IDE_MONO }}>{f.tipo}</td>
                    <td style={{ ...S.td, textAlign: "center" }}>
                      {/* The history of this leaf, for this instance only (phase
                          C2): the member in the type gives the default. */}
                      {(() => {
                        const rel = relativePath(tag.id, f.percorso);
                        const own = tag.member_history?.[rel] !== undefined;
                        return (
                          <input type="checkbox" data-testid={`storico-${f.percorso}`}
                            checked={leafHistory(tag, rel, m)}
                            title={t(own ? "cfg.leafHistoryOwn" : "cfg.leafHistoryDefault",
                              { stato: t(leafHistoryDefault(tag, m) ? "cfg.leafHistoryOn" : "cfg.leafHistoryOff") })}
                            style={own ? { outline: "1px solid var(--brand-primary, #3b82f6)" } : undefined}
                            onChange={(e) => updateTag(i, { member_history: setLeafHistory(tag, rel, e.target.checked, m) })} />
                        );
                      })()}
                    </td>
                    <td style={S.td}>
                      {[m?.unit, m?.decimals !== undefined ? t("cfg.tagFogliaDecimali", { n: m.decimals }) : "", intervallo]
                        .filter(Boolean).join(" · ")}
                    </td>
                    <td style={{ ...S.td, textAlign: "center" }}>
                      {v != null ? liveText(v.value, m, liveMode) : "—"}
                    </td>
                    <td style={S.td}>
                      {/* Il ruolo di scrittura della foglia (03-11-2026): sta nel
                          membro del tipo, e da qui non si vedeva — sembrava che
                          l'opzione mancasse. Il clic apre il tipo su quel membro,
                          anche quando il membro sta in un tipo annidato. */}
                      {m && (
                        <button type="button" data-testid={`ruolo-${f.percorso}`}
                          title={t("cfg.tagFogliaApriMembro")}
                          onClick={() => {
                            const tipo = (storeProject?.types ?? []).find((td) => td.members.includes(m))?.id ?? tag.type_ref;
                            if (tipo) navigateToConfig("types", `${tipo}#${m.name}`);
                          }}
                          style={{ ...S.btn("ghost"), fontSize: 11, padding: "2px 6px",
                            color: m.write_min_role ? "var(--brand-text-2, #cbd5e1)" : "var(--brand-text-subtle, #94a3b8)" }}>
                          {m.write_min_role
                            ? t("cfg.tagFogliaScrive", { ruolo: m.write_min_role })
                            : t("cfg.tagFogliaScrivePredefinito")}
                        </button>
                      )}
                      {/* Phase C3: the role of this leaf for this instance only.
                          It wins over the member above and over the root. */}
                      <select data-testid={`ruolo-istanza-${f.percorso}`}
                        title={t("cfg.leafRoleHint")}
                        value={tag.member_write_roles?.[relativePath(tag.id, f.percorso)] ?? ""}
                        onChange={(e) => updateTag(i, {
                          member_write_roles: setLeafWriteRole(tag, relativePath(tag.id, f.percorso), e.target.value),
                        })}
                        style={{ ...S.input, width: "auto", fontSize: 11, padding: "1px 4px", marginLeft: 4 }}>
                        <option value="">{t("cfg.leafRoleFromType")}</option>
                        {WRITE_ROLES.map((r) => <option key={r} value={r}>{r}</option>)}
                      </select>
                    </td>
                  </tr>
                );
              })}
              {aperta && foglie.length > MAX_FOGLIE_VISIBILI && (
                <tr data-testid={`foglie-altre-${tag.id}`}>
                  <td style={S.td} />
                  <td colSpan={7} style={{ ...S.td, fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)", paddingLeft: 30 }}>
                    {t("cfg.tagFoglieAltre", { n: foglie.length - MAX_FOGLIE_VISIBILI })}
                  </td>
                </tr>
              )}
              {/* Il dettaglio della variabile scelta dall'albero: dove è
                  usata, raggruppato. Qui c'è la larghezza per leggerlo. */}
              {scelta && (
                <tr style={{ background: "var(--brand-surface, #1e293b)" }}>
                  <td colSpan={8} style={{ ...S.td, paddingTop: 4, paddingBottom: 8 }}>
                    <UsiDelTag usi={usiTag} onVaiAPagina={setCurrentPage} />
                  </td>
                </tr>
              )}
              {showMeta && (
                <tr style={{ background: rowBg }}>
                  {detailBar("meta")}
                  <td colSpan={7} style={{ ...detailTd("meta"), paddingTop: 6, paddingBottom: 8 }}>
                    <TagMetaPanel id={tag.id} value={tag} onChange={(p) => updateTag(i, p as Partial<TagDef>)} />
                  </td>
                </tr>
              )}
              {showExpr && (
                <tr style={{ background: rowBg }}>
                  {detailBar("expr")}
                  <td colSpan={7} style={{ ...detailTd("expr"), paddingTop: 4, paddingBottom: 6 }}>
                    <TagExpressionPanel tag={tag} onChange={(p) => updateTag(i, p)} liveValue={tv?.value}
                      tagIds={tags.map((x) => x.id).filter((id) => id !== tag.id)}
                      writtenBySource={sorgentiDeiTag.has(tag.id)} />
                  </td>
                </tr>
              )}
              {showGen && (
                <tr style={{ background: rowBg }}>
                  {detailBar("gen")}
                  <td colSpan={7} style={{ ...detailTd("gen"), paddingTop: 6, paddingBottom: 8 }}>
                    <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "flex-end" }}>
                      <span style={{ fontSize: 11, color: "var(--hmi-success-text, #34d399)", width: 90, fontFamily: FONT_IDE_MONO }}>
                        ∿ {t("cfg.tagGenerator")}
                      </span>
                      <label style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 10, color: "var(--brand-text-subtle, #64748b)" }}>
                        <input
                          type="checkbox"
                          checked={tag.generator?.enabled ?? false}
                          onChange={(e) => patchGenerator(i, tag, { enabled: e.target.checked })}
                        />
                        {t("cfg.tagGeneratorEnabled")}
                      </label>
                      <label style={{ display: "flex", flexDirection: "column", gap: 2, fontSize: 10, color: "var(--brand-text-subtle, #64748b)", width: 100 }}>
                        {t("cfg.tagGeneratorShape")}
                        <select
                          style={{ ...S.input, fontSize: 12, cursor: "pointer" }}
                          value={tag.generator?.shape ?? "ramp"}
                          onChange={(e) => patchGenerator(i, tag, { shape: e.target.value as GeneratorSpec["shape"] })}
                        >
                          <option value="ramp">Ramp</option>
                          <option value="triangle">Triangle</option>
                          <option value="square">Square</option>
                        </select>
                      </label>
                      <label style={{ display: "flex", flexDirection: "column", gap: 2, fontSize: 10, color: "var(--brand-text-subtle, #64748b)", width: 90 }}>
                        {t("cfg.tagGeneratorPeriod")}
                        <CampoNumero
                          style={{ ...S.input, fontSize: 12 }}
                          min={50}
                          value={tag.generator?.period_ms ?? 1000}
                          onTesto={(e) => patchGenerator(i, tag, { period_ms: Number(e) })}
                        />
                      </label>
                      <label style={{ display: "flex", flexDirection: "column", gap: 2, fontSize: 10, color: "var(--brand-text-subtle, #64748b)", width: 90 }}>
                        Min
                        <CampoNumero
                          style={{ ...S.input, fontSize: 12 }}
                          value={tag.generator?.min ?? 0}
                          onTesto={(e) => patchGenerator(i, tag, { min: Number(e) })}
                        />
                      </label>
                      <label style={{ display: "flex", flexDirection: "column", gap: 2, fontSize: 10, color: "var(--brand-text-subtle, #64748b)", width: 90 }}>
                        Max
                        <CampoNumero
                          style={{ ...S.input, fontSize: 12 }}
                          value={tag.generator?.max ?? 100}
                          onTesto={(e) => patchGenerator(i, tag, { max: Number(e) })}
                        />
                      </label>
                      <button
                        style={{ ...S.btn("ghost"), fontSize: 11 }}
                        onClick={() => updateTag(i, { generator: undefined })}
                      >
                        {t("cfg.tagGeneratorRemove")}
                      </button>
                    </div>
                    <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 6 }}>
                      {t("cfg.tagGeneratorHint")}
                    </div>
                  </td>
                </tr>
              )}
              </React.Fragment>
            );
          })}
        </tbody>
      </table>

      <BarraConflittoSezione sync={sync} t={t} />

      <div style={{ marginTop: 10, display: "flex", gap: 8, flexWrap: "wrap" }}>
        <button style={S.btn("ghost")} onClick={addTag}>{t("cfgUi.addVariable")}</button>
      </div>

      {/* Orphan source tags — present in protocol sources but missing from project.tags */}
      {(() => {
        const orphanIds = tagSorgenteSenzaVariabile(sourceTagIds(storeProject).keys(), tags);
        if (orphanIds.length === 0) return null;
        return (
          <div style={{ marginTop: 16, borderTop: "1px solid var(--brand-surface, #1e293b)", paddingTop: 12 }}>
            <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", fontWeight: 700, letterSpacing: 0.5, marginBottom: 4 }}>
              {t("cfgUi.tagsFromSourcesNotYet")}
            </div>
            <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", marginBottom: 8 }}>
              <Trans i18nKey="cfgUi.orphanTagsNotice" components={TRANS_COMP} />
            </div>
            {orphanIds.map((id) => (
              <div key={id} style={{ display: "flex", alignItems: "center", gap: 8,
                                     padding: "5px 8px", background: "var(--brand-bg, #0f172a)",
                                     border: "1px solid var(--brand-surface, #1e293b)", borderRadius: 4, marginBottom: 2 }}>
                <span style={{ flex: 1, fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", fontFamily: FONT_IDE_MONO }}>{id}</span>
                <span style={{ fontSize: 10, color: "var(--brand-surface-2, #334155)", padding: "1px 5px",
                               border: "1px solid var(--brand-surface, #1e293b)", borderRadius: 3 }}>{t("cfgUi.fromSource")}</span>
                <button
                  title={t("cfg.addTagWithHistory")}
                  style={{ fontSize: 11, padding: "2px 8px", background: "var(--hmi-select-bg, #1e3a5f)",
                           color: "var(--hmi-select-text, #93c5fd)", border: "1px solid var(--hmi-select-border, #1e40af)", borderRadius: 3, cursor: "pointer" }}
                  onClick={() => setTags(prev => [...prev, {
                    id, data_type: "float" as TagDataType, description: "", history: true,
                    datastore_id: datastoreIds[0]?.id,
                  }])}
                >
                  {t("cfgUi.enableHistory")}
                </button>
                <button
                  title={t("cfg.addTagNoHistory")}
                  style={{ fontSize: 11, padding: "2px 8px", background: "var(--brand-surface-2, #334155)",
                           color: "var(--brand-text-2, #cbd5e1)", border: "1px solid var(--brand-border, #475569)", borderRadius: 3, cursor: "pointer" }}
                  onClick={() => setTags(prev => [...prev, {
                    id, data_type: "float" as TagDataType, description: "", history: false,
                  }])}
                >
                  +
                </button>
              </div>
            ))}
          </div>
        );
      })()}
      </Tenuta>
    </div>
  );
}
