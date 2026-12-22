import React, { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { copyFromLibrary, currentCompany, deleteFromLibrary, outdated, updateFromLibrary, useCompanyLibrary } from "@/symbols/library/companyLibrary";
import { AnteprimaLibreria } from "@/symbols/library/AnteprimaLibreria";
import { openNewSymbol, openSymbolEditorFor, openSymbolFile } from "@/symbols/editor/open";
import { ImgProgetto } from "@/canvas/ImmagineSvg";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import { findObjects } from "@/search/findObjects";
import { SvgCanvas } from "@/canvas/SvgCanvas";
import { findBrokenNavLinks, findOrphanPageIds } from "@/pageLayout";
import { resolvePageBackground } from "@/theme";
import { AlberoConfigurazione, FoglieConfigurazione, useSchedeVisibili } from "./AlberoConfigurazione";
import { AlberoTagLive } from "./AlberoTagLive";
import type { IdScheda } from "@/config/schede";
import { aggiungiOggetto, persistiFunzioni } from "./azioniEditor";
import { CampoRicerca, RisultatiRicerca } from "./RicercaGlobale";
import { BarraAttivita, useAttivita, type VoceAttivita } from "./BarraAttivita";
import { trascinaBordo } from "./bordoPannello";
import { IconaStrumento } from "./IconaStrumento";
import { GROUP_COLORS, groupVar } from "./iconeAttivita";
import { AnteprimaLib } from "@/symbols/lib/AnteprimaLib";
import { etichettaSimbolo, useManifestoLib, useSimboliProgetto } from "@/symbols/lib/libreria";
import type { SimboloLib } from "@/symbols/lib/manifest";
import { canConfigureProject, canEditProject } from "@/auth/permissions";
import { IntestazioneSezione, PREFISSO_MEMORIA, TitoloVista, useSezioneAperta, colonneGuide, guideAlbero } from "./stilePannelli";
import type { ObjectGroup, ScriptTriggerKind, SynopticObject, SynopticPage } from "@/types";
import { BOOT_TYPES, eBoot, paginePerNavigazione, pagineDiBoot } from "@/boot/tipi";
import { TRASCINA_FACEPLATE, eFaceplateDef, idFaceplate, pagineFaceplate, usiDelFaceplate } from "@/faceplate/modello";
import { MODELLI_CORNICE, idCornice, pagineCornice, type ModelloCornice } from "@/cornici/modello";
import { idNuovo, nuovaPlanimetria } from "@/planimetrie/modello";
import { impostaBootAbilitata } from "@/boot/abilitata";
import { useNomePagina } from "@/i18n/nomePagina";
import { discendentiDi, riconcilia, righe, spostaRispettoA, type ZonaRilascio } from "@/pageTree";
import { avviso, chiedi, conferma } from "@/finestraAvviso/finestraAvviso";
import { nuovoDaModello } from "@/logica/NuovoDaModello";
import { Icona } from "@/components/Icona";

// ── Shared styles ─────────────────────────────────────────────────────────────

const S = {
  panel: {
    background: "var(--brand-surface, #1e293b)",
    color: "var(--brand-text-2, #cbd5e1)",
    display: "flex" as const,
    flexDirection: "column" as const,
    width: 220,
    borderRight: "1px solid var(--brand-surface-2, #334155)",
    overflow: "hidden" as const,
    flexShrink: 0,
  },
  row: (active?: boolean): React.CSSProperties => ({
    display: "flex",
    alignItems: "center",
    gap: 6,
    padding: "3px 12px",
    cursor: "pointer",
    fontSize: 12,
    background: active ? "var(--brand-surface-2, #334155)" : "transparent",
    color: active ? "var(--brand-text, #e2e8f0)" : "var(--brand-text-muted, #94a3b8)",
  }),
  iconBtn: {
    background: "transparent",
    border: "none",
    color: "var(--brand-text-subtle, #94a3b8)",
    cursor: "pointer",
    fontSize: 12,
    padding: "0 2px",
    lineHeight: 1,
    flexShrink: 0,
  } as React.CSSProperties,
  objBtn: {
    background: "var(--brand-bg, #0f172a)",
    color: "var(--brand-text-2, #cbd5e1)",
    border: "1px solid var(--brand-surface-2, #334155)",
    borderRadius: 4,
    padding: "4px 6px",
    cursor: "pointer",
    fontSize: 12,
    textAlign: "left" as const,
    flex: "1 1 calc(50% - 4px)",
    minWidth: 0,
    whiteSpace: "nowrap" as const,
    overflow: "hidden" as const,
  } as React.CSSProperties,
};

/** Vero quando la sezione è **la** vista del pannello, non una delle sette
 *  fisarmoniche in colonna (T-56 passo 2). Cambia due cose: l'intestazione non
 *  si può chiudere — chiudere l'unica vista lascerebbe un pannello vuoto — e il
 *  corpo prende tutta l'altezza invece del suo tetto in pixel. */
const ModoVista = createContext(false);

/** Vero quando la sezione è un **ramo dell'albero unico** del pannello
 *  (25-09-2026: niente più colonna di icone). L'intestazione è quella dei rami
 *  di configurazione, e il corpo non ha tetto: scorre l'albero intero, non la
 *  singola sezione. */
const InAlbero = createContext(false);

/** L'altezza del corpo di una sezione.
 *
 *  In colonna ogni sezione ha il suo tetto (220, 300, 240… a seconda di quanto
 *  contenuto tipico ha), altrimenti una sola lista lunga spingerebbe le altre
 *  sei fuori dallo schermo. Come vista quei tetti sono il contrario di quel che
 *  serve: la lista deve arrivare in fondo al pannello. */
function useCorpo(tetto = 220): React.CSSProperties {
  const vista = useContext(ModoVista);
  const albero = useContext(InAlbero);
  if (albero) return { padding: "2px 0" };
  return vista
    ? { overflowY: "auto", padding: "4px 0", flex: 1, minHeight: 0 }
    : { overflowY: "auto", padding: "4px 0", maxHeight: tetto };
}

// ── Section accordion ─────────────────────────────────────────────────────────

function Section({
  title,
  children,
  defaultOpen = true,
  headerAction,
  memoria,
  icona,
}: {
  title: string;
  children: React.ReactNode;
  defaultOpen?: boolean;
  /** Optional extra control rendered in the header, before the chevron
   *  (e.g. a ⚙ settings button). Clicks on it don't toggle the section. */
  headerAction?: React.ReactNode;
  /** Chiave sotto cui ricordare aperta/chiusa (senza prefisso: lo mette
   *  `stilePannelli`). Fino al 2026-09-11 nessuna sezione di questo pannello
   *  ricordava niente: si ripartiva dai default a ogni montaggio, e i default
   *  aprivano Pagine, Oggetti e Cronologia insieme. */
  memoria?: string;
  /** Il glifo del ramo, quando la sezione sta nell'albero. */
  icona?: string;
}) {
  const vista = useContext(ModoVista);
  const albero = useContext(InAlbero);
  const [open, commuta] = useSezioneAperta(memoria, defaultOpen);
  if (albero) {
    return (
      <div style={{ padding: "0 8px" }}>
        <IntestazioneSezione titolo={title} icona={icona} aperta={open} onToggle={commuta} azione={headerAction} />
        {open && <div>{children}</div>}
      </div>
    );
  }
  if (vista) {
    return (
      <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
        <TitoloVista titolo={title} azione={headerAction} />
        <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column", overflow: "hidden" }}>
          {children}
        </div>
      </div>
    );
  }
  return (
    <div style={{ flexShrink: 0 }}>
      <IntestazioneSezione titolo={title} aperta={open} onToggle={commuta} azione={headerAction} rilievo />
      {open && <div>{children}</div>}
    </div>
  );
}

// ── Pages section ─────────────────────────────────────────────────────────────

const CHIAVE_ALBERO_CHIUSI = PREFISSO_MEMORIA + "sinistra.alberoChiusi";

/** Un ramo dell'albero per pagine e immagini di boot: stessa intestazione
 *  degli altri rami, apertura ricordata. */
function RamoPagine({ titolo, icona, memoria, azione, children }: {
  titolo: string; icona: string; memoria: string; azione?: React.ReactNode; children: React.ReactNode;
}) {
  const [aperto, commuta] = useSezioneAperta(memoria, true);
  return (
    <div style={{ padding: "0 8px" }}>
      <IntestazioneSezione titolo={titolo} icona={icona} aperta={aperto} onToggle={commuta} azione={azione} />
      {aperto && children}
    </div>
  );
}

function PagesSection() {
  const { t } = useTranslation();
  const nomePagina = useNomePagina();
  const tutte         = useAppStore((s) => s.pages);
  // L'elenco delle pagine del pannello: le pagine di boot hanno la loro sezione.
  const pages         = paginePerNavigazione(tutte);
  const bootPages     = pagineDiBoot(tutte);
  const addBootPage   = useAppStore((s) => s.addBootPage);
  const cornici       = pagineCornice(tutte);
  const addCornice    = useAppStore((s) => s.addCornice);
  const faceplatePages = pagineFaceplate(tutte);
  const addFaceplate  = useAppStore((s) => s.addFaceplate);
  // Dove si può mettere un faceplate: su una pagina o una cornice, non su un
  // altro faceplate né su un'immagine di boot.
  const paginaAccettaFaceplate = useAppStore((s) => {
    const p = s.pages.find((x) => x.id === s.currentPageId);
    return !!p && !p.locked && !eBoot(p) && !eFaceplateDef(p);
  });
  const corniceDefault = useAppStore((s) => s.project?.page_layout?.cornice_predefinita);
  // F8 — serve alla miniatura: il colore della pagina dipende dal tema, e
  // qui era l'unico punto dell'IDE che non lo risolveva.
  const themeMode     = useAppStore((s) => s.themeMode);
  const currentPageId = useAppStore((s) => s.currentPageId);
  const scegliPagina  = useAppStore((s) => s.setCurrentPage);
  // Dalla Configurazione (24-09-2026 il pannello è visibile anche lì) una
  // pagina scelta nell'albero riporta all'editor: è lì che la si guarda.
  const setCurrentPage = (id: string) => {
    scegliPagina(id);
    const st = useAppStore.getState();
    if (st.appMode === "config") st.setAppMode("edit");
  };
  const addPage       = useAppStore((s) => s.addPage);
  const deletePage    = useAppStore((s) => s.deletePage);
  const renamePage    = useAppStore((s) => s.renamePage);
  const impostaAlbero = useAppStore((s) => s.impostaAlberoPagine);
  const duplicatePage = useAppStore((s) => s.duplicatePage);
  const updatePageProps = useAppStore((s) => s.updatePageProps);
  const project       = useAppStore((s) => s.project);

  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingValue, setEditingValue] = useState("");
  const [draggedId, setDraggedId] = useState<string | null>(null);
  const [drop, setDrop] = useState<{ id: string; zona: ZonaRilascio } | null>(null);
  const [hoverId, setHoverId] = useState<string | null>(null);
  const [chiusi, setChiusi] = useState<Set<string>>(() => {
    try { return new Set(JSON.parse(localStorage.getItem(CHIAVE_ALBERO_CHIUSI) ?? "[]") as string[]); }
    catch { return new Set(); }
  });
  const ricordaChiusi = (n: Set<string>) => {
    setChiusi(n);
    try { localStorage.setItem(CHIAVE_ALBERO_CHIUSI, JSON.stringify([...n])); } catch { /* senza memoria si riparte tutto aperto */ }
  };
  const commutaNodo = (id: string) => {
    const n = new Set(chiusi);
    if (n.has(id)) n.delete(id); else n.add(id);
    ricordaChiusi(n);
  };
  const [linkReportOpen, setLinkReportOpen] = useState(false);
  const importInputRef = useRef<HTMLInputElement>(null);

  const homePageId = project?.page_layout?.home_page_id;
  const bootPageId = project?.page_layout?.boot_page_id;
  const orphanIds = findOrphanPageIds(tutte, homePageId, project?.page_layout?.page_tree, corniceDefault);
  const albero = riconcilia(project?.page_layout?.page_tree, pages.map((p) => p.id));
  const righeAlbero = righe(albero, chiusi);
  const perId = new Map(pages.map((p) => [p.id, p]));
  const discendentiTrascinata = draggedId ? new Set(discendentiDi(albero, draggedId)) : new Set<string>();

  // Single-page YAML export — calls the runtime endpoint, then triggers a
  // browser download using the filename it returned. Persisted page state
  // must be on disk for export to see it; the LeftPanel "Salva tutto"
  // button is the user's responsibility to click first.
  const handleExportPage = async (name: string) => {
    try {
      const { blob, filename } = await api.exportSynopticYaml(name);
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = filename;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
    } catch (e) {
      void avviso({ testo: t("editor.exportFailed", { err: e instanceof Error ? e.message : String(e) }), livello: "errore" });
    }
  };

  // Single-page YAML import — reads the chosen file, posts to the runtime
  // (which assigns a fresh id + filename), then reloads the project so the
  // newly-imported page appears in the editor.
  const handleImportPage = async (file: File) => {
    try {
      const text = await file.text();
      const res = await api.importSynopticYaml(text);
      const project = await api.getProject();
      useAppStore.getState().setProject(project);
      // Reload pages list — the store doesn't auto-refresh from /api/project.
      const pagesLoaded = await api.loadAllPages();
      useAppStore.getState().setPages(pagesLoaded);
      useAppStore.getState().setCurrentPage(res.id);
    } catch (e) {
      void avviso({ testo: t("editor.importFailed", { err: e instanceof Error ? e.message : String(e) }), livello: "errore" });
    }
  };

  const beginRename = (id: string, name: string) => {
    setEditingId(id);
    setEditingValue(name);
  };
  const commitRename = () => {
    if (editingId) {
      const v = editingValue.trim();
      if (v) renamePage(editingId, v);
    }
    setEditingId(null);
    setEditingValue("");
  };

  // Trascinamento sull'albero: ogni riga ha tre zone — il quarto alto (prima), il
  // quarto basso (dopo) e il mezzo (dentro: diventa figlia). Il calcolo della
  // posizione è in `pageTree.spostaRispettoA`, che rifiuta i cicli.
  const onRowDragStart = (e: React.DragEvent, id: string) => {
    setDraggedId(id);
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("application/x-sws-page", id);
  };
  const zonaDi = (e: React.DragEvent): ZonaRilascio => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const y = r.height > 0 ? (e.clientY - r.top) / r.height : 0.5;
    return y < 0.25 ? "prima" : y > 0.75 ? "dopo" : "dentro";
  };
  const onRowDragOver = (e: React.DragEvent, id: string) => {
    if (!draggedId || draggedId === id || discendentiTrascinata.has(id)) return;
    e.preventDefault();
    setDrop({ id, zona: zonaDi(e) });
  };
  const onRowDrop = (e: React.DragEvent, bersaglio: string) => {
    e.preventDefault();
    const zona = drop?.id === bersaglio ? drop.zona : zonaDi(e);
    const trascinata = draggedId;
    setDrop(null);
    setDraggedId(null);
    if (!trascinata) return;
    const nuovo = spostaRispettoA(albero, trascinata, bersaglio, zona);
    if (!nuovo) return;
    impostaAlbero(nuovo);
    // Rilasciata «dentro»: il bersaglio si apre, o la pagina sparirebbe alla vista.
    if (zona === "dentro" && chiusi.has(bersaglio)) { const n = new Set(chiusi); n.delete(bersaglio); ricordaChiusi(n); }
  };

  // Il corpo in due pezzi, uno per ramo dell'albero: pagine e immagini di boot.
  const corpoPagine = (
    <>
        {righeAlbero.map((r, iRiga) => {
          const p = perId.get(r.id);
          if (!p) return null;
          const mostraAzioni = hoverId === p.id || p.id === currentPageId;
          const zona = drop?.id === p.id ? drop.zona : null;
          return (
            <div
              key={p.id}
              data-pagina={p.name}
              data-livello={r.livello}
              draggable={editingId !== p.id}
              onDragStart={(e) => onRowDragStart(e, p.id)}
              onDragOver={(e) => onRowDragOver(e, p.id)}
              onDragLeave={() => setDrop((cur) => (cur?.id === p.id ? null : cur))}
              onDrop={(e) => onRowDrop(e, p.id)}
              onDragEnd={() => { setDraggedId(null); setDrop(null); }}
              onMouseEnter={() => setHoverId(p.id)}
              onMouseLeave={() => setHoverId((cur) => (cur === p.id ? null : cur))}
              style={{
                ...S.row(p.id === currentPageId), justifyContent: "space-between",
                gap: 4, paddingLeft: 6 + r.livello * 14, position: "relative",
                // La L che aggancia la pagina al suo genitore, più le
                // verticali dei livelli più in alto (25-09-2026). «Ultimo
                // figlio» si legge dalla riga dopo: se scende di livello (o
                // non c'è), dopo questa non ci sono sorelle.
                ...guideAlbero(colonneGuide(Math.max(0, r.livello - 1), 13), r.livello === 0 ? undefined : {
                  x: 13 + (r.livello - 1) * 14,
                  finoA: 18 + r.livello * 14,
                  ultimo: (righeAlbero[iRiga + 1]?.livello ?? -1) < r.livello,
                }),
                ...(zona === "prima" ? { boxShadow: "inset 0 2px 0 var(--brand-primary, #3b82f6)" } : {}),
                ...(zona === "dopo" ? { boxShadow: "inset 0 -2px 0 var(--brand-primary, #3b82f6)" } : {}),
                ...(zona === "dentro" ? { outline: "1px solid var(--brand-primary, #3b82f6)", outlineOffset: -1 } : {}),
                opacity: draggedId === p.id ? 0.5 : 1,
              }}
              onClick={() => editingId !== p.id && setCurrentPage(p.id)}
              onDoubleClick={() => !p.locked && beginRename(p.id, p.name)}
              title={t("editor.dblRename")}
            >
              {r.haFigli ? (
                <button
                  style={{ ...S.iconBtn, width: 14, flexShrink: 0, padding: 0 }}
                  title={r.aperto ? t("editor.treeCollapse") : t("editor.treeExpand")}
                  onClick={(e) => { e.stopPropagation(); commutaNodo(p.id); }}
                >{r.aperto ? "▾" : "▸"}</button>
              ) : (
                <span style={{ width: 14, flexShrink: 0 }} />
              )}
              <div style={{
                width: 28, height: 18, flexShrink: 0, borderRadius: 2, overflow: "hidden",
                // F8 — il colore lo dipinge il canvas, non questo contenitore: qui resta solo la
                // cornice (la miniatura risolve lo sfondo per il tema, come il resto dell'IDE).
                background: "var(--brand-bg, #0f172a)",
                border: "1px solid var(--brand-surface-2, #334155)",
                pointerEvents: "none",
              }}>
                {/* Anteprima di sola lettura, sempre in «rapporto» così la miniatura è un
                    ridimensionamento con bande, qualunque sia la modalità vera del progetto. */}
                <SvgCanvas
                  objects={p.objects}
                  background={resolvePageBackground(p.background, p.background_dark, themeMode)}
                  pageWidth={p.width || 1920}
                  pageHeight={p.height || 1080}
                  sizeMode="ratio"
                />
              </div>
              {editingId === p.id ? (
                <input
                  autoFocus
                  value={editingValue}
                  onChange={(e) => setEditingValue(e.target.value)}
                  onBlur={commitRename}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitRename();
                    else if (e.key === "Escape") { setEditingId(null); setEditingValue(""); }
                  }}
                  onClick={(e) => e.stopPropagation()}
                  style={{
                    flex: 1, minWidth: 0,
                    background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
                    border: "1px solid var(--brand-border, #475569)", borderRadius: 3, padding: "1px 4px", fontSize: 12,
                  }}
                />
              ) : (
                <>
                  {p.id === homePageId && <span title={t("editor.homePageTitle")} style={{ flexShrink: 0 }}><Icona emoji="🏠" /></span>}
                  {orphanIds.has(p.id) && <span title={t("editor.orphanPageTitle")} style={{ flexShrink: 0 }}>⚠️</span>}
                  {p.finestra && <span title={t("finestraPopup.segnoAlbero")} style={{ flexShrink: 0 }}><Icona emoji="🪟" /></span>}
                  {p.locked && !mostraAzioni && <span style={{ flexShrink: 0, fontSize: 10 }}><Icona emoji="🔒" /></span>}
                  <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", flex: 1, minWidth: 0 }}>
                    {nomePagina(p.name)}
                  </span>
                  {mostraAzioni && (
                    // Le azioni stanno sopra il nome, a destra (come negli alberi dei file): il
                    // nome resta intero finché non si passa col mouse, e non si accorcia mai.
                    <span style={{
                      position: "absolute", right: 2, top: 0, bottom: 0, display: "flex", alignItems: "center", gap: 1,
                      paddingLeft: 6, background: "var(--brand-surface-2, #334155)", borderRadius: 3,
                    }}>
                      <button style={S.iconBtn} title={p.locked ? t("editor.unlockPage") : t("editor.lockPage")}
                        onClick={(e) => { e.stopPropagation(); updatePageProps(p.id, { locked: !p.locked }); }}><Icona emoji={p.locked ? "🔒" : "🔓"} /></button>
                      <button style={S.iconBtn} title={t("editor.addChildPage")}
                        onClick={(e) => {
                          e.stopPropagation();
                          if (chiusi.has(p.id)) { const n = new Set(chiusi); n.delete(p.id); ricordaChiusi(n); }
                          addPage(p.id);
                        }}>＋</button>
                      <button style={S.iconBtn} title={t("editor.duplicatePage")}
                        onClick={(e) => { e.stopPropagation(); duplicatePage(p.id); }}>⧉</button>
                      <button style={S.iconBtn} title={t("editor.exportPage")}
                        onClick={(e) => { e.stopPropagation(); handleExportPage(p.name); }}><Icona emoji="⬇" /></button>
                      <button style={S.iconBtn} title={t("editor.rename")} disabled={p.locked}
                        onClick={(e) => { e.stopPropagation(); beginRename(p.id, p.name); }}><Icona emoji="✎" /></button>
                      {pages.length > 1 && (
                        <button style={S.iconBtn} title={t("editor.deletePage")}
                          onClick={async (e) => {
                            e.stopPropagation();
                            if (await conferma({ testo: t("editor.deletePageConfirm", { name: p.name }), si: t("editor.deletePage") })) deletePage(p.id);
                          }}>×</button>
                      )}
                    </span>
                  )}
                </>
              )}
            </div>
          );
        })}
        <div style={{ padding: "4px 8px", display: "flex", gap: 4 }}>
          <button
            onClick={() => addPage(null)}
            style={{ ...S.objBtn, flex: "1 1 auto", borderStyle: "dashed", color: "var(--brand-text-subtle, #64748b)" }}
          >
            {t("leftPanel.newPage")}
          </button>
          <button
            onClick={() => importInputRef.current?.click()}
            title={t("editor.importPage")}
            style={{ ...S.objBtn, flex: "0 0 auto", borderStyle: "dashed", color: "var(--brand-text-subtle, #64748b)", padding: "4px 8px" }}
          >
            <Icona emoji="⬆" /> YAML
          </button>
          <input
            ref={importInputRef}
            type="file"
            accept=".yaml,.yml,application/x-yaml,text/yaml"
            style={{ display: "none" }}
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) handleImportPage(f);
              e.target.value = ""; // allow re-selecting the same file
            }}
          />
        </div>
    </>
  );
  const corpoBoot = (
    <>
        {bootPages.map((p) => (
          <div
            key={p.id}
            style={{ ...S.row(p.id === currentPageId), justifyContent: "space-between", gap: 6 }}
            onClick={() => editingId !== p.id && setCurrentPage(p.id)}
            onDoubleClick={() => !p.locked && beginRename(p.id, p.name)}
            title={t("editor.dblRename")}
          >
            <span style={{ flexShrink: 0 }}><Icona emoji="🖼" /></span>
            {editingId === p.id ? (
              <input
                autoFocus
                value={editingValue}
                onChange={(e) => setEditingValue(e.target.value)}
                onBlur={commitRename}
                onKeyDown={(e) => {
                  if (e.key === "Enter") commitRename();
                  else if (e.key === "Escape") { setEditingId(null); setEditingValue(""); }
                }}
                onClick={(e) => e.stopPropagation()}
                style={{
                  flex: 1, background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
                  border: "1px solid var(--brand-border, #475569)", borderRadius: 3, padding: "1px 4px", fontSize: 12,
                }}
              />
            ) : (
              <>
                <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", flex: 1, minWidth: 0 }}>
                  {p.name}
                </span>
                <span style={{ display: "flex", gap: 2, flexShrink: 0, alignItems: "center" }}>
                  <label style={{ display: "flex", alignItems: "center", cursor: "pointer" }}
                         title={t("leftPanel.bootEnabledTitle")}
                         onClick={(e) => e.stopPropagation()}>
                    <input
                      type="radio"
                      name="boot-abilitata"
                      checked={bootPageId === p.id}
                      onChange={() => {
                        impostaBootAbilitata(p.id).catch((e) =>
                          void avviso({ testo: t("leftPanel.bootEnableFailed", { err: e instanceof Error ? e.message : String(e) }), livello: "errore" }));
                      }}
                    />
                    <span aria-hidden="true"><Icona emoji="⭐" /></span>
                  </label>
                  <button style={S.iconBtn} title={t("editor.rename")} disabled={p.locked}
                    onClick={(e) => { e.stopPropagation(); beginRename(p.id, p.name); }}><Icona emoji="✎" /></button>
                  <button style={S.iconBtn} title={t("editor.deletePage")}
                    onClick={async (e) => {
                      e.stopPropagation();
                      if (!(await conferma({ testo: t("editor.deletePageConfirm", { name: p.name }), si: t("editor.deletePage") }))) return;
                      deletePage(p.id);
                      // Eliminare la pagina abilitata azzera il puntatore: senza, il
                      // progetto punterebbe a una pagina che non esiste più.
                      if (bootPageId === p.id) impostaBootAbilitata(undefined).catch(() => {});
                    }}>×</button>
                </span>
              </>
            )}
          </div>
        ))}
        {bootPages.length === 0 && (
          <div style={{ padding: "2px 8px", fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>
            {t("leftPanel.noBootPages")}
          </div>
        )}
        <div style={{ padding: "4px 8px" }}>
          <button
            onClick={addBootPage}
            style={{ ...S.objBtn, width: "100%", borderStyle: "dashed", color: "var(--brand-text-subtle, #64748b)" }}
          >
            {t("leftPanel.newBootPage")}
          </button>
        </div>
    </>
  );
  // Le cornici (15-10-2026): testata e piede comuni alle pagine che le usano.
  // Si aprono sul canvas come una pagina; la stella segna la predefinita.
  const corpoCornici = (
    <>
        {cornici.map((p) => (
          <div
            key={p.id}
            data-testid={`cornice-${idCornice(p)}`}
            style={{ ...S.row(p.id === currentPageId), justifyContent: "space-between", gap: 6 }}
            onClick={() => setCurrentPage(p.id)}
          >
            {editingId === p.id ? (
              <input
                autoFocus
                value={editingValue}
                onChange={(e) => setEditingValue(e.target.value)}
                onBlur={commitRename}
                onKeyDown={(e) => {
                  if (e.key === "Enter") commitRename();
                  else if (e.key === "Escape") { setEditingId(null); setEditingValue(""); }
                }}
                onClick={(e) => e.stopPropagation()}
                style={{
                  flex: 1, background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
                  border: "1px solid var(--brand-border, #475569)", borderRadius: 3, padding: "1px 4px", fontSize: 12,
                }}
              />
            ) : (
              <>
                <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", flex: 1, minWidth: 0 }}>
                  {p.name}
                  {corniceDefault === idCornice(p) && (
                    <span title={t("cornici.predefinitaTitolo")} style={{ marginLeft: 4 }}><Icona emoji="⭐" /></span>
                  )}
                </span>
                <span style={{ display: "flex", gap: 2, flexShrink: 0, alignItems: "center" }}>
                  <button style={S.iconBtn} title={t("editor.rename")}
                    onClick={(e) => { e.stopPropagation(); beginRename(p.id, p.name); }}><Icona emoji="✎" /></button>
                  <button style={S.iconBtn} title={t("cornici.elimina")}
                    onClick={async (e) => {
                      e.stopPropagation();
                      if (!(await conferma({ testo: t("cornici.eliminaConferma", { name: p.name }), si: t("cornici.elimina") }))) return;
                      deletePage(p.id);
                    }}>×</button>
                </span>
              </>
            )}
          </div>
        ))}
        {cornici.length === 0 && (
          <div style={{ padding: "2px 8px", fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>
            {t("cornici.nessuna")}
          </div>
        )}
        <div style={{ padding: "4px 8px" }}>
          <select
            data-testid="nuova-cornice"
            value=""
            onChange={(e) => { if (e.target.value) addCornice(e.target.value as ModelloCornice); }}
            style={{ ...S.objBtn, width: "100%", borderStyle: "dashed", color: "var(--brand-text-subtle, #64748b)", cursor: "pointer" }}
          >
            <option value="">{t("cornici.nuova")}</option>
            {MODELLI_CORNICE.map((m) => <option key={m} value={m}>{t(`cornici.modello.${m}`)}</option>)}
          </select>
        </div>
    </>
  );
  // I faceplate (29-10-2026): si disegnano sul canvas come le cornici. Prima
  // erano una scheda della Configurazione, col disegno scritto in JSON.
  const corpoFaceplate = (
    <>
        {faceplatePages.map((p) => (
          <div
            key={p.id}
            data-testid={`faceplate-${idFaceplate(p)}`}
            style={{ ...S.row(p.id === currentPageId), justifyContent: "space-between", gap: 6, cursor: "grab" }}
            onClick={() => editingId !== p.id && setCurrentPage(p.id)}
            onDoubleClick={() => beginRename(p.id, p.name)}
            // Trascinato sul canvas mette un'istanza nella pagina aperta
            // (29-10-2026): è il modo di usarlo, al posto dello strumento.
            draggable={editingId !== p.id}
            onDragStart={(e) => {
              e.dataTransfer.setData(TRASCINA_FACEPLATE, idFaceplate(p));
              e.dataTransfer.effectAllowed = "copy";
            }}
            title={t("faceplate.rigaAiuto")}
          >
            <span style={{ flexShrink: 0, display: "flex", color: "var(--brand-text-subtle, #94a3b8)" }}>
              <IconaStrumento tipo="faceplate" px={14} />
            </span>
            {editingId === p.id ? (
              <input
                autoFocus
                value={editingValue}
                onChange={(e) => setEditingValue(e.target.value)}
                onBlur={commitRename}
                onKeyDown={(e) => {
                  if (e.key === "Enter") commitRename();
                  else if (e.key === "Escape") { setEditingId(null); setEditingValue(""); }
                }}
                onClick={(e) => e.stopPropagation()}
                style={{
                  flex: 1, background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
                  border: "1px solid var(--brand-border, #475569)", borderRadius: 3, padding: "1px 4px", fontSize: 12,
                }}
              />
            ) : (
              <>
                <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", flex: 1, minWidth: 0 }}>
                  {p.name}
                  {p.faceplate_predefinito && (
                    <span title={t(`faceplate.origine.${p.faceplate_predefinito}`)}
                      style={{ marginLeft: 4, fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" }}>
                      {p.faceplate_predefinito === "personalizzato" ? "◆" : "◇"}
                    </span>
                  )}
                </span>
                <span style={{ display: "flex", gap: 2, flexShrink: 0, alignItems: "center" }}>
                  {/* Lo stesso del trascinamento, al centro di ciò che si vede:
                      per chi non trascina, e sui pannelli a tocco. */}
                  <button style={S.iconBtn} data-testid={`faceplate-metti-${idFaceplate(p)}`}
                    title={paginaAccettaFaceplate ? t("faceplate.metti") : t("faceplate.mettiNo")}
                    disabled={!paginaAccettaFaceplate}
                    onClick={(e) => { e.stopPropagation(); aggiungiOggetto("faceplate", { faceplate_id: idFaceplate(p) }); }}>＋</button>
                  <button style={S.iconBtn} title={t("editor.rename")}
                    onClick={(e) => { e.stopPropagation(); beginRename(p.id, p.name); }}><Icona emoji="✎" /></button>
                  {/* Un predefinito non si elimina: lo porta il runtime. Si
                      ripristina dalle sue proprietà. */}
                  {!p.faceplate_predefinito && (
                    <button style={S.iconBtn} title={t("faceplate.elimina")}
                      onClick={async (e) => {
                        e.stopPropagation();
                        const u = usiDelFaceplate(tutte, idFaceplate(p));
                        const n = u.istanze + u.popup;
                        if (!(await conferma({
                          testo: n > 0
                            ? t("faceplate.eliminaConfermaUsato", { name: p.name, n })
                            : t("faceplate.eliminaConferma", { name: p.name }),
                          pericolo: n > 0,
                          si: t("faceplate.elimina"),
                        }))) return;
                        deletePage(p.id);
                      }}>×</button>
                  )}
                </span>
              </>
            )}
          </div>
        ))}
        <div style={{ padding: "4px 8px" }}>
          <button
            data-testid="nuovo-faceplate"
            onClick={addFaceplate}
            style={{ ...S.objBtn, width: "100%", borderStyle: "dashed", color: "var(--brand-text-subtle, #64748b)" }}
          >
            {t("faceplate.nuovo")}
          </button>
        </div>
    </>
  );
  const modale = (
    <>
      {linkReportOpen && (
        <LinkReportModal
          pages={pages}
          orphanIds={orphanIds}
          onClose={() => setLinkReportOpen(false)}
          onJumpTo={(pageId, objId) => {
            setCurrentPage(pageId);
            if (objId) useAppStore.getState().selectObject(objId);
            setLinkReportOpen(false);
          }}
        />
      )}
    </>
  );

  return (
    <>
      {modale}
      <div data-testid="albero-pagine">
        <RamoPagine titolo={t("editor.sectionPages")} icona="📄" memoria="albero.pagine"
          azione={<button style={S.iconBtn} title={t("editor.checkLinksTitle")} onClick={() => setLinkReportOpen(true)}><Icona emoji="🔗" /></button>}>
          {corpoPagine}
        </RamoPagine>
      </div>
      <RamoPagine titolo={t("cornici.titolo")} icona="▭" memoria="albero.cornici">
        {corpoCornici}
      </RamoPagine>
      <RamoPagine titolo={t("faceplate.titolo")} icona="🧩" memoria="albero.faceplate">
        {corpoFaceplate}
      </RamoPagine>
      <RamoPagine titolo={t("leftPanel.bootPagesHeading")} icona="🖼" memoria="albero.boot">
        {corpoBoot}
      </RamoPagine>
      <RamoPagine titolo={t("planimetrie.titolo")} icona="🏠" memoria="albero.planimetrie">
        <CorpoPlanimetrie />
      </RamoPagine>
    </>
  );
}

/** Le planimetrie del progetto (29-10-2026, piano
 *  `docs/archive/2026-10-25-planimetrie-3d.md`): una riga per pianta, e scelta
 *  si apre l'editor al posto del canvas. Non sono pagine — non hanno oggetti
 *  sinottici, hanno muri — quindi stanno fuori dallo store delle pagine e si
 *  leggono dal server quando il ramo si apre. */
export function CorpoPlanimetrie() {
  const { t } = useTranslation();
  const aperta = useAppStore((s) => s.planimetriaAperta);
  const apri = useAppStore((s) => s.apriPlanimetria);
  const progetto = useAppStore((s) => s.project?.meta?.name);
  const [elenco, setElenco] = useState<{ id: string; nome: string }[]>([]);
  const ricarica = useCallback(() => {
    api.planimetrie().then(setElenco).catch(() => setElenco([]));
  }, []);
  const rev = useAppStore((s) => s.floorPlansRev);
  // Si rilegge quando cambia il progetto e quando l'editor si chiude (un nome
  // cambiato, una pianta nuova) — and when a proposal of the assistant has
  // written one at Save.
  useEffect(ricarica, [ricarica, progetto, aperta, rev]);

  const nuova = async () => {
    const nome = (await chiedi({ testo: t("planimetrie.nomeNuova"), iniziale: t("planimetrie.nomePredefinito") }))?.trim();
    if (!nome) return;
    const base = nome.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "planimetria";
    // L'id viene dal nome («Casa — piano terra» → `casa-piano-terra`); se c'è
    // già, un numero in coda.
    const id = elenco.some((x) => x.id === base) ? idNuovo(`${base}-`, elenco.map((x) => x.id)) : base;
    await api.salvaPlanimetria(nuovaPlanimetria(id, nome));
    ricarica();
    apri(id);
  };

  return (
    <>
      {elenco.map((p) => (
        <div key={p.id} data-testid={`planimetria-${p.id}`}
          style={{ ...S.row(p.id === aperta), justifyContent: "space-between", gap: 6 }}
          onClick={() => apri(p.id)}>
          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", flex: 1, minWidth: 0 }}>{p.nome || p.id}</span>
          <button style={S.iconBtn} title={t("planimetrie.elimina")}
            onClick={async (e) => {
              e.stopPropagation();
              if (!(await conferma({ testo: t("planimetrie.eliminaConferma", { name: p.nome || p.id }), pericolo: true, si: t("planimetrie.elimina") }))) return;
              await api.eliminaPlanimetria(p.id);
              if (aperta === p.id) apri(null);
              ricarica();
            }}>×</button>
        </div>
      ))}
      <div style={{ padding: "4px 8px" }}>
        <button data-testid="nuova-planimetria" onClick={() => void nuova()}
          style={{ ...S.objBtn, width: "100%", borderStyle: "dashed", color: "var(--brand-text-subtle, #64748b)" }}>
          {t("planimetrie.nuova")}
        </button>
      </div>
    </>
  );
}

// ── Link report modal (broken navbutton targets + orphaned pages) ───────────
// Consolidates points "link rotti" + "pagine orfane" in one report, since both
// come from the same navbutton graph traversal.

function LinkReportModal({
  pages, orphanIds, onClose, onJumpTo,
}: {
  pages: SynopticPage[];
  orphanIds: Set<string>;
  onClose: () => void;
  onJumpTo: (pageId: string, objId?: string) => void;
}) {
  const { t } = useTranslation();
  const nomePagina = useNomePagina();
  const broken = findBrokenNavLinks(pages);
  const orphanPages = pages.filter((p) => orphanIds.has(p.id));

  return (
    <div style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,0.65)", display: "flex", alignItems: "center", justifyContent: "center", zIndex: 1000 }}
      onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div style={{ background: "var(--brand-surface, #1e293b)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 8, padding: 20, width: "min(90vw, 460px)", maxHeight: "80vh", display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
          <div style={{ fontWeight: 700, color: "var(--brand-text, #e2e8f0)" }}>{t("leftPanel.checkLinks")}</div>
          <button style={{ background: "transparent", border: "none", color: "var(--brand-text-subtle, #64748b)", cursor: "pointer", fontSize: 16 }} onClick={onClose}>✕</button>
        </div>

        <div style={{ overflow: "auto", flex: 1 }}>
          <div style={{ fontSize: 11, fontWeight: 700, color: "var(--brand-text-subtle, #64748b)", letterSpacing: 0.5, marginBottom: 6 }}>
            LINK ROTTI ({broken.length})
          </div>
          {broken.length === 0 ? (
            <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 14 }}>{t("leftPanel.noBrokenLinks")}</div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 4, marginBottom: 14 }}>
              {broken.map((b) => (
                <div key={`${b.pageId}:${b.objId}`} style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, background: "var(--hmi-danger-bg, #450a0a33)", border: "1px solid var(--hmi-danger-border, #991b1b)", borderRadius: 4, padding: "4px 8px" }}>
                  <span style={{ flex: 1, color: "var(--brand-danger-soft, #fca5a5)" }}>
                    <strong>{b.pageName}</strong> → "{b.objName}" {t("leftPanel.pointsToMissingPage")} ("{b.targetId}")
                  </span>
                  <button style={S.iconBtn} onClick={() => onJumpTo(b.pageId, b.objId)}>Vai</button>
                </div>
              ))}
            </div>
          )}

          <div style={{ fontSize: 11, fontWeight: 700, color: "var(--brand-text-subtle, #64748b)", letterSpacing: 0.5, marginBottom: 6 }}>
            PAGINE ORFANE ({orphanPages.length})
          </div>
          {orphanPages.length === 0 ? (
            <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>{t("leftPanel.noOrphanPages")}</div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              {orphanPages.map((p) => (
                <div key={p.id} style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, background: "var(--hmi-warning-bg, #78350f22)", border: "1px solid var(--hmi-warning-border, #92400e)", borderRadius: 4, padding: "4px 8px" }}>
                  <span style={{ flex: 1, color: "var(--brand-warning, #f59e0b)" }}>
                    "{nomePagina(p.name)}" {t("leftPanel.noLinkReachesItAnd")}
                  </span>
                  <button style={S.iconBtn} onClick={() => onJumpTo(p.id)}>Vai</button>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

// ── Objects palette section ───────────────────────────────────────────────────

/** Una voce della palette: solo il tipo. Il nome lo dà `editor.palette.item.<tipo>`
 *  (c'era anche un campo `label` in italiano, che non leggeva nessuno) e l'icona
 *  la dà `iconeStrumenti.ts` (14-10-2026). */
interface PaletteItem { type: SynopticObject["type"] }
/** A group of the palette. Its header colour is in `GROUP_COLORS`
 *  (iconeAttivita.ts), written by the theme as `--hmi-gruppo-<category>`. */
export interface PaletteGroup { category: string; defaultOpen?: boolean; items: PaletteItem[] }

/** Esportata perché è **l'elenco autorevole dei tipi piazzabili**: il test
 *  d'inventario dei campi (T-56) e chiunque debba iterare sui tipi deve
 *  leggerlo da qui, non riscriverlo — un secondo elenco diverge in silenzio.
 *
 *  Gerarchia del 14-10-2026 (piano docs/archive/2026-10-14-strumenti-simboli-comandi.md):
 *  prima c'erano cinque gruppi, e «Display» ne teneva 18 su 38 — non una
 *  categoria, il posto di tutto ciò che non era una forma né un controllo.
 *  Nessun tipo è cambiato: i gruppi sono nuovi, i tipi gli stessi. Le voci
 *  restano scritte `{ type: "…" }`: è la forma che leggono le guardie
 *  (`check_templates`, `check_demo_templates`, `check_i18n_ui`). */
export const PALETTE_GROUPS: PaletteGroup[] = [
  { category: "forme", defaultOpen: true,
    items: [{ type: "rect" }, { type: "ellipse" }, { type: "line" }, { type: "polyline" }, { type: "polygon" }] },
  { category: "testoImmagini",
    items: [{ type: "text" }, { type: "image" }] },
  { category: "comandi",
    items: [{ type: "button" }, { type: "checkbox" }, { type: "radio" }, { type: "slider" }, { type: "setpoint" }] },
  { category: "indicatori",
    items: [{ type: "led" }, { type: "state_lamp" }, { type: "gauge" }, { type: "progress_bar" }, { type: "kpi_tile" }, { type: "clock" }] },
  { category: "grafici",
    items: [{ type: "trend" }, { type: "sparkline" }, { type: "xy_plot" }, { type: "bar_chart" }, { type: "pie_chart" }, { type: "energy_view" }] },
  { category: "tabelle",
    items: [{ type: "table" }, { type: "data_log" }, { type: "text_list" }, { type: "recipe_panel" }] },
  { category: "allarmi",
    items: [{ type: "alarm_viewer" }, { type: "alarm_banner" }, { type: "alarm_bell" }, { type: "alarm_history" }] },
  { category: "navigazione",
    items: [{ type: "navbutton" }, { type: "page_navigator" }, { type: "lang_selector" }, { type: "lang_button" }] },
  { category: "impianto",
    // Il faceplate non è più uno strumento (29-10-2026): si trascina dal ramo
    // Faceplate dell'albero, già con la sua definizione.
    items: [{ type: "pipe" }, { type: "grid" }] },
  // I simboli: un gruppo con la voce generica (il riquadro di scelta) e, sotto,
  // la libreria per famiglia e tipologia (`RamoSimboli`).
  { category: "simboli",
    items: [{ type: "symbol" }] },
];

/** The group's accent colour: a variable the theme writes for the resolved
 *  theme and style (`applyAppearance`), so switching light/dark or colourful/sober
 *  repaints the headers without a re-render. The fallback is the dark-theme
 *  colour, for a page the theme has not painted yet. */
function coloreGruppo(group: PaletteGroup): string {
  return `var(${groupVar(group.category)}, ${GROUP_COLORS[group.category]?.[0] ?? "currentColor"})`;
}

/** Una riga di Strumenti: icona (o anteprima del simbolo), nome, e a destra
 *  quello che serve (il segno «L», il gruppo nei risultati del filtro). */
function RigaStrumento({ testid, icona, nome, sotto, nota, rientro, guide, onClick, titolo }: {
  testid: string; icona: React.ReactNode; nome: string; sotto?: string; nota?: React.ReactNode;
  rientro: number; guide: React.CSSProperties; onClick: () => void; titolo: string;
}) {
  return (
    <button type="button" data-testid={testid} onClick={onClick} title={titolo}
      style={{
        width: "100%", display: "flex", alignItems: "center", gap: 7, padding: `2px 8px 2px ${rientro}px`,
        border: "none", borderRadius: 4, background: "transparent", cursor: "pointer", textAlign: "left",
        fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", ...guide,
      }}>
      {icona}
      <span style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column" }}>
        <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{nome}</span>
        {/* Il gruppo sotto il nome, non accanto: nel pannello stretto di default
            accanto tagliava il nome a «Valvola …» (visto il 14-10-2026). */}
        {sotto && <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{sotto}</span>}
      </span>
      {nota}
    </button>
  );
}

/** Il segno «L» degli oggetti che anche il pannello LVGL sa disegnare. */
function SegnoLvgl() {
  const { t } = useTranslation();
  return (
    <span title={t("editor.paletteLvglBadgeTitle")} style={{
      flexShrink: 0, fontSize: 8, fontWeight: 700, lineHeight: 1,
      color: "var(--hmi-text, #0f172a)", background: "var(--hmi-border, #fbbf24)", borderRadius: 2, padding: "1px 3px",
    }}>L</span>
  );
}

/** Intestazione apribile di un gruppo (o di una famiglia, o di una tipologia). */
function IntestazioneGruppo({ testo, colore, aperto, commuta, rientro, guide, icona }: {
  testo: string; colore?: string; aperto: boolean; commuta: () => void; rientro: number;
  guide: React.CSSProperties; icona?: React.ReactNode;
}) {
  return (
    <button type="button" onClick={commuta} aria-expanded={aperto}
      style={{
        width: "100%", display: "flex", alignItems: "center", gap: 6, padding: `3px 8px 3px ${rientro}px`,
        border: "none", background: "transparent", cursor: "pointer", textAlign: "left", ...guide,
      }}>
      <span aria-hidden="true" style={{ fontSize: 9, width: 10, color: "var(--brand-text-subtle, #64748b)" }}>{aperto ? "▼" : "▶"}</span>
      {icona}
      <span style={{ fontSize: 11, fontWeight: 700, color: colore ?? "var(--brand-text-muted, #94a3b8)", letterSpacing: 0.5 }}>{testo}</span>
    </button>
  );
}

/** Una categoria della palette come sotto-ramo di Strumenti (25-09-2026): una
 *  riga per oggetto, con l'icona nel colore del gruppo. Il gruppo «simboli»
 *  porta sotto anche la libreria (14-10-2026). */
function GruppoStrumenti({ group, showLvglBadge, ultimo }: { group: PaletteGroup; showLvglBadge: boolean; ultimo: boolean }) {
  const { t } = useTranslation();
  const px = useAppStore((s) => s.misuraIcone);
  const [open, commuta] = useSezioneAperta(`strumenti.${group.category}`, group.defaultOpen ?? false);
  const colore = coloreGruppo(group);
  const simboli = group.category === "simboli";
  return (
    <div>
      <IntestazioneGruppo testo={t(`editor.palette.group.${group.category}`)} colore={colore} aperto={open}
        commuta={commuta} rientro={20} guide={guideAlbero([], { x: 13, finoA: 18, ultimo: ultimo && !open })} />
      {open && group.items.map(({ type }, iItem) => (
        <RigaStrumento key={type} testid={`strumento-${type}`}
          icona={<IconaStrumento tipo={type} px={px} colore={`var(--hmi-icone, ${colore})`} />}
          nome={simboli ? t("editor.palette.sfogliaSimboli") : t(`editor.palette.item.${type}`)}
          nota={showLvglBadge && LVGL_SUPPORTED_TYPES.has(type) ? <SegnoLvgl /> : undefined}
          rientro={36} titolo={t("leftPanel.strumentoAggiungi")} onClick={() => aggiungiOggetto(type)}
          guide={guideAlbero(ultimo ? [] : [13], { x: 27, finoA: 34, ultimo: !simboli && iItem === group.items.length - 1 })} />
      ))}
      {open && simboli && <RamoSimboli ultimoGruppo={ultimo} />}
    </div>
  );
}

/** I simboli di libreria come rami di Strumenti (14-10-2026, richiesta del
 *  maintainer: «il pulsante symbol è un pulsante chiave di uno SCADA»):
 *  famiglia ▸ tipologia ▸ simbolo, con l'anteprima al posto dell'icona. Un clic
 *  e il simbolo nasce già scelto, senza riquadro. I simboli del progetto in
 *  una famiglia a sé. */
function RamoSimboli({ ultimoGruppo }: { ultimoGruppo: boolean }) {
  const { t } = useTranslation();
  const manifesto = useManifestoLib();
  const custom = useAppStore((s) => s.customSymbols);
  const disegnati = useSimboliProgetto();
  const famiglie = famiglieSimboli(manifesto?.symbols ?? []);
  // The project family is always there, for the project's own symbols.
  void custom; void disegnati;
  // The company's library (plan 2026-11-21-simboli-fase-7-libreria-aziendale),
  // where the instance has one.
  const libreria = useCompanyLibrary();
  const voci = [...famiglie.map((f) => f.famiglia), "__progetto", ...(libreria ? ["__libreria"] : [])];
  const px = useAppStore((s) => s.misuraIcone);
  const esterne = ultimoGruppo ? [] : [13];
  const fileRef = useRef<HTMLInputElement>(null);
  return (
    <>
      {/* «+ New symbol» at the top of the branch, always in sight (symbol editor
          phase 2, 19-11-2026): at the bottom of the closed project family, the
          maintainer did not find it. */}
      <RigaStrumento testid="simbolo-nuovo" rientro={36} titolo={t("symbolEditor.newSymbolTitle")}
        icona={<span style={{ width: px, textAlign: "center", flexShrink: 0 }}>+</span>}
        nome={t("symbolEditor.newSymbol")} onClick={() => void openNewSymbol()}
        guide={guideAlbero(esterne, { x: 27, finoA: 34, ultimo: false })} />
      {/* A symbol from another project (`.swsym`) or a drawing (`.svg`), 20-11-2026. */}
      <RigaStrumento testid="simbolo-importa" rientro={36} titolo={t("symbolEditor.file.importTitle")}
        icona={<span style={{ width: px, textAlign: "center", flexShrink: 0 }}>↥</span>}
        nome={t("symbolEditor.file.import")} onClick={() => fileRef.current?.click()}
        guide={guideAlbero(esterne, { x: 27, finoA: 34, ultimo: false })} />
      <input ref={fileRef} type="file" accept=".swsym,.hmisym,.svg,image/svg+xml,application/json" style={{ display: "none" }}
        data-testid="simbolo-importa-file"
        onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) void openSymbolFile(f); }} />
      {voci.map((f, i) => (
        <FamigliaSimboli key={f} famiglia={f} tipologie={famiglie.find((x) => x.famiglia === f)?.tipologie ?? []}
          ultima={i === voci.length - 1} ultimoGruppo={ultimoGruppo}
          titolo={f === "__progetto" ? t("symbol.gruppoProgetto") : f === "__libreria" ? t("symbolLibrary.family") : t(`symbols.lib.famiglia.${f}`)} />
      ))}
    </>
  );
}

/** Le famiglie e le loro tipologie, nell'ordine del manifesto. */
export function famiglieSimboli(simboli: readonly SimboloLib[]): { famiglia: string; tipologie: { tipo: string; simboli: SimboloLib[] }[] }[] {
  const out: { famiglia: string; tipologie: { tipo: string; simboli: SimboloLib[] }[] }[] = [];
  for (const s of simboli) {
    let f = out.find((x) => x.famiglia === s.family);
    if (!f) { f = { famiglia: s.family, tipologie: [] }; out.push(f); }
    let k = f.tipologie.find((x) => x.tipo === s.kind);
    if (!k) { k = { tipo: s.kind, simboli: [] }; f.tipologie.push(k); }
    k.simboli.push(s);
  }
  return out;
}

function FamigliaSimboli({ famiglia, tipologie, titolo, ultima, ultimoGruppo }: {
  famiglia: string; tipologie: { tipo: string; simboli: SimboloLib[] }[]; titolo: string; ultima: boolean; ultimoGruppo: boolean;
}) {
  const { t, i18n } = useTranslation();
  const [aperta, commuta] = useSezioneAperta(`strumenti.simboli.${famiglia}`, false);
  const custom = useAppStore((s) => s.customSymbols);
  // I simboli disegnati nel progetto (`prj:`), dopo quelli importati: si
  // comportano come quelli di libreria, bocche e parti vive comprese.
  const disegnati = useSimboliProgetto();
  const px = useAppStore((s) => s.misuraIcone);
  const esterne = ultimoGruppo ? [] : [13];
  const nProgetto = custom.length + disegnati.length;
  const libreria = useCompanyLibrary();
  const progetto = useAppStore((s) => s.project?.simboli);
  const daAggiornare = libreria ? outdated(progetto ?? [], libreria) : [];
  const nLibreria = libreria?.length ?? 0;
  return (
    <div>
      <IntestazioneGruppo testo={titolo} aperto={aperta} commuta={commuta} rientro={36}
        guide={guideAlbero(esterne, { x: 27, finoA: 34, ultimo: ultima && !aperta })} />
      {aperta && famiglia === "__progetto" && custom.map((c, i) => (
        <RigaStrumento key={c.id} testid={`simbolo-custom:${c.id}`} rientro={52} titolo={t("leftPanel.strumentoAggiungi")}
          icona={<ImgProgetto src={c.url} alt="" draggable={false} style={{ width: px, height: px, objectFit: "contain", flexShrink: 0 }} />}
          nome={c.label} onClick={() => aggiungiOggetto("symbol", { symbol_id: `custom:${c.id}` })}
          guide={guideAlbero(ultima ? esterne : [...esterne, 27], { x: 43, finoA: 50, ultimo: i === nProgetto - 1 })} />
      ))}
      {aperta && famiglia === "__progetto" && disegnati.map((s, i) => (
        <RigaStrumento key={s.id} testid={`simbolo-${s.id}`} rientro={52} titolo={t("leftPanel.strumentoAggiungi")}
          icona={<AnteprimaLib sim={s} w={Math.round(px * 1.15)} h={px} />}
          nota={<span role="button" tabIndex={0} data-testid={`modifica-${s.id}`} title={t("symbolEditor.editSymbol")}
            style={{ flexShrink: 0, padding: "0 4px", cursor: "pointer" }}
            onClick={(e) => { e.stopPropagation(); void openSymbolEditorFor(s.id); }}
            onKeyDown={(e) => { if (e.key === "Enter") { e.stopPropagation(); void openSymbolEditorFor(s.id); } }}><Icona nome="pencil" emoji="✎" /></span>}
          nome={etichettaSimbolo(s, t, i18n.language)} onClick={() => aggiungiOggetto("symbol", { symbol_id: s.id })}
          guide={guideAlbero(ultima ? esterne : [...esterne, 27], { x: 43, finoA: 50, ultimo: custom.length + i === nProgetto - 1 })} />
      ))}
      {/* The copies the company's library has a newer version of: one click updates them all. */}
      {aperta && famiglia === "__progetto" && daAggiornare.length > 0 && (
        <RigaStrumento testid="simboli-aggiorna-da-libreria" rientro={52} titolo={t("symbolLibrary.updateTitle")}
          icona={<span style={{ width: px, textAlign: "center", flexShrink: 0 }}>↑</span>}
          nome={t("symbolLibrary.update", { n: daAggiornare.length })}
          onClick={() => void updateFromLibrary(daAggiornare)}
          guide={guideAlbero(ultima ? esterne : [...esterne, 27], { x: 43, finoA: 50, ultimo: true })} />
      )}
      {aperta && famiglia === "__libreria" && nLibreria === 0 && (
        <div style={{ paddingLeft: 52, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)" }}>{t("symbolLibrary.empty")}</div>
      )}
      {aperta && famiglia === "__libreria" && libreria?.map((e, i) => (
        <RigaStrumento key={e.slug} testid={`simbolo-libreria-${e.slug}`} rientro={52}
          titolo={t(e.symbol.overrides ? "symbolLibrary.useVariantTitle" : "symbolLibrary.useTitle")}
          icona={<AnteprimaLibreria entry={e} company={currentCompany()} w={Math.round(px * 1.15)} h={px} />}
          nota={<span role="button" tabIndex={0} data-testid={`libreria-elimina-${e.slug}`} title={t("symbolLibrary.delete")}
            style={{ flexShrink: 0, padding: "0 4px", cursor: "pointer" }}
            onClick={(ev) => { ev.stopPropagation(); void deleteFromLibrary(e); }}
            onKeyDown={(ev) => { if (ev.key === "Enter") { ev.stopPropagation(); void deleteFromLibrary(e); } }}>✕</span>}
          nome={i18n.language.startsWith("en") ? e.symbol.en : e.symbol.it}
          onClick={() => void copyFromLibrary(e).then((id) => {
            // A variant replaces a SWS symbol in the whole project: nothing to place.
            if (id && !e.symbol.overrides) aggiungiOggetto("symbol", { symbol_id: id });
          })}
          guide={guideAlbero(ultima ? esterne : [...esterne, 27], { x: 43, finoA: 50, ultimo: i === nLibreria - 1 })} />
      ))}
      {aperta && tipologie.map((k, i) => (
        <TipologiaSimboli key={k.tipo} famiglia={famiglia} tipo={k.tipo} simboli={k.simboli}
          ultima={i === tipologie.length - 1} esterne={ultima ? esterne : [...esterne, 27]} />
      ))}
    </div>
  );
}

function TipologiaSimboli({ famiglia, tipo, simboli, ultima, esterne }: {
  famiglia: string; tipo: string; simboli: SimboloLib[]; ultima: boolean; esterne: number[];
}) {
  const { t } = useTranslation();
  const [aperta, commuta] = useSezioneAperta(`strumenti.simboli.${famiglia}.${tipo}`, false);
  const px = useAppStore((s) => s.misuraIcone);
  return (
    <div>
      <IntestazioneGruppo testo={t(`symbols.lib.tipo.${tipo}`)} aperto={aperta} commuta={commuta} rientro={52}
        guide={guideAlbero(esterne, { x: 43, finoA: 50, ultimo: ultima && !aperta })} />
      {aperta && simboli.map((s, i) => (
        <RigaStrumento key={s.id} testid={`simbolo-${s.id}`} rientro={68} titolo={t("leftPanel.strumentoAggiungi")}
          icona={<AnteprimaLib sim={s} w={Math.round(px * 1.15)} h={px} />}
          nome={t(s.label)} onClick={() => aggiungiOggetto("symbol", { symbol_id: s.id })}
          guide={guideAlbero(ultima ? esterne : [...esterne, 43], { x: 59, finoA: 66, ultimo: i === simboli.length - 1 })} />
      ))}
    </div>
  );
}

// Sottoinsieme di tipi che il motore LVGL sa interpretare oggi (vedi
// hmi-lvgl-viewer/src/lvgl_render.rs SUPPORTED_TYPES — tenere allineati).
// Man mano che il motore cresce (Fase 6+), questo elenco cresce con lui.
const LVGL_SUPPORTED_TYPES = new Set<SynopticObject["type"]>([
  // 26-09-2026: polilinea e poligono, rasterizzati con resvg come gli SVG.
  "polyline", "polygon",
  // `image` dal 2026-08-26: il viewer LVGL rasterizza gli SVG con resvg
  // (D2). Vale per i `src` .svg — un png o un jpg mostrano il segnaposto.
  "image",
  // Gli ultimi tre, dal 2026-08-27: il motore LVGL copre ora tutti e 35 i tipi
  // della palette. `kpi_tile` è composto dai renderer esistenti; `data_log` e
  // `alarm_history` sono tabelle riempite una volta al disegno, come sul web.
  "kpi_tile",
  "data_log",
  // 15-10-2026: «Data e ora», un'etichetta rinfrescata ogni secondo.
  "clock",
  "alarm_history",
  // 15-12-2026: the object «Energy», without the flow (web only).
  "energy_view",
  "rect",
  "text",
  "button",
  "led",
  "slider",
  "progress_bar",
  "checkbox",
  "radio",
  "ellipse",
  "line",
  "gauge",
  "state_lamp",
  "table",
  "navbutton",
  "page_navigator",
  "trend",
  "alarm_viewer",
  "text_list",
  "bar_chart",
  "sparkline",
  "alarm_banner",
  "faceplate",
  "symbol",
  "grid",
  "pipe",
  "alarm_bell",
  "recipe_panel",
  "setpoint",
  "xy_plot",
  "pie_chart",
  "lang_button",
  "lang_selector",
]);

/** Per un progetto target LVGL, mostra solo gli oggetti che il motore sa
 *  già interpretare — evita di far piazzare qualcosa che poi nel viewer
 *  LVGL semplicemente non comparirà. Gruppi che restano senza item vengono
 *  nascosti del tutto invece di mostrare un accordion vuoto. */
export function paletteForTarget(isLvgl: boolean, paginaBoot = false, paginaFaceplate = false): PaletteGroup[] {
  // Una pagina di boot ammette solo gli oggetti statici: hanno la precedenza sul
  // motore di destinazione, perché il PNG lo produce il browser.
  if (paginaBoot) {
    return PALETTE_GROUPS
      .map((g) => ({ ...g, items: g.items.filter((i) => (BOOT_TYPES as readonly string[]).includes(i.type)) }))
      .filter((g) => g.items.length > 0);
  }
  // Su un faceplate tutto, meno il faceplate (29-10-2026): il pannello non
  // disegna un faceplate dentro un faceplate.
  const ammesso = (type: SynopticObject["type"]) => (!isLvgl || LVGL_SUPPORTED_TYPES.has(type)) && !(paginaFaceplate && type === "faceplate");
  if (!isLvgl && !paginaFaceplate) return PALETTE_GROUPS;
  return PALETTE_GROUPS
    .map((g) => ({ ...g, items: g.items.filter((i) => ammesso(i.type)) }))
    .filter((g) => g.items.length > 0);
}

/** Un risultato del filtro di Strumenti. */
export type RisultatoStrumento =
  | { kind: "tipo"; type: SynopticObject["type"]; nome: string; gruppo: string; category: string }
  | { kind: "simbolo"; sim: SimboloLib; nome: string; gruppo: string };

/** Il filtro di Strumenti (14-10-2026): cerca nei nomi **tradotti** — quelli che
 *  si vedono — di strumenti e simboli, e nei nomi dei gruppi, delle famiglie e
 *  delle tipologie. Puro, così si prova senza disegnare. Rispetta i gruppi già
 *  filtrati per contesto (boot, LVGL): i simboli ci sono solo se c'è il tipo. */
export function filtraStrumenti(
  testo: string,
  groups: readonly PaletteGroup[],
  simboli: readonly SimboloLib[],
  t: (k: string) => string,
): RisultatoStrumento[] {
  const q = testo.trim().toLocaleLowerCase();
  if (!q) return [];
  const passa = (...xs: string[]) => xs.some((x) => x.toLocaleLowerCase().includes(q));
  const out: RisultatoStrumento[] = [];
  for (const g of groups) {
    const gruppo = t(`editor.palette.group.${g.category}`);
    for (const { type } of g.items) {
      const nome = type === "symbol" ? t("editor.palette.sfogliaSimboli") : t(`editor.palette.item.${type}`);
      if (passa(nome, gruppo, type)) out.push({ kind: "tipo", type, nome, gruppo, category: g.category });
    }
  }
  if (groups.some((g) => g.items.some((i) => i.type === "symbol"))) {
    for (const sim of simboli) {
      const nome = t(sim.label);
      const famiglia = t(`symbols.lib.famiglia.${sim.family}`);
      const tipo = t(`symbols.lib.tipo.${sim.kind}`);
      if (passa(nome, famiglia, tipo)) out.push({ kind: "simbolo", sim, nome, gruppo: `${famiglia} › ${tipo}` });
    }
  }
  return out;
}

/** Il ramo «Strumenti» dell'albero (25-09-2026): la palette, che fino a
 *  ieri era una vista a sé (➕). Sta in cima all'albero, prima dei rami di
 *  configurazione, e c'è anche in Configurazione: un oggetto cliccato lì
 *  riporta all'editor e si aggiunge alla pagina corrente. Dal 14-10-2026 ha un
 *  filtro in cima: con del testo mostra un elenco piatto dei risultati. */
function RamoStrumenti() {
  const { t } = useTranslation();
  const targetKind = useAppStore((s) => s.project?.target?.kind);
  const isLvgl = targetKind === "lvgl_framebuffer" || targetKind === "lvgl_wayland";
  const paginaBoot = useAppStore((s) => eBoot(s.pages.find((p) => p.id === s.currentPageId)));
  const paginaFaceplate = useAppStore((s) => eFaceplateDef(s.pages.find((p) => p.id === s.currentPageId)));
  // Il manifesto resta sottoscritto anche senza il filtro: i gruppi della
  // palette mostrano i simboli, e senza l'iscrizione non si ridisegnano
  // quando arriva.
  useManifestoLib();
  const groups = paletteForTarget(isLvgl, paginaBoot, paginaFaceplate);
  const [aperto, commuta] = useSezioneAperta("config.strumenti", true);
  const nota = { fontSize: 11, color: "var(--brand-text-subtle, #64748b)", padding: "0 8px 6px 20px" };
  const vista = useContext(ModoVista);
  if (vista) {
    // Colonna della disposizione «Stile VS Code»: il titolo è della colonna,
    // e la palette non si chiude (chiuderla lascerebbe la colonna vuota).
    return (
      <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
        <TitoloVista titolo={t("leftPanel.strumenti")} />
        <div style={{ flex: 1, minHeight: 0, overflowY: "auto", padding: "4px 8px" }}>
          {paginaBoot && <div style={nota}>{t("leftPanel.paletteBootHint")}</div>}
          {!paginaBoot && isLvgl && <div style={nota}>{t("editor.paletteLvglHint")}</div>}
          {groups.map((group) => (
            <GruppoStrumenti key={group.category} group={group} showLvglBadge={!isLvgl}
              ultimo={group === groups[groups.length - 1]} />
          ))}
        </div>
      </div>
    );
  }
  return (
    <div style={{ padding: "0 8px" }}>
      <IntestazioneSezione titolo={t("leftPanel.strumenti")} icona="🧰" aperta={aperto} onToggle={commuta} />
      {aperto && (<>
        {paginaBoot && <div style={nota}>{t("leftPanel.paletteBootHint")}</div>}
        {!paginaBoot && isLvgl && <div style={nota}>{t("editor.paletteLvglHint")}</div>}
        {groups.map((group) => (
          <GruppoStrumenti key={group.category} group={group} showLvglBadge={!isLvgl}
            ultimo={group === groups[groups.length - 1]} />
        ))}
      </>)}
    </div>
  );
}

// ── Objects-on-page section ──────────────────────────────────────────────────

type TreeNode =
  | { kind: "group"; group: ObjectGroup; members: SynopticObject[] }
  | { kind: "object"; obj: SynopticObject };

// ── Drag & drop + context menu types ─────────────────────────────────────────
//
// Drag&drop: two draggable kinds (object rows + group rows). The drop target
// tells onDrop where the dragged item should land:
//   - "before" / "after": insert adjacent to the target (top half / bottom half
//     of the row, computed in onDragOver)
//   - "inside": for group rows, drop the dragged object inside that group
//   - "root": special "Senza gruppo" drop zone at the bottom of the tree
//
// Context menu: opens on right-click on object/group rows. Position is in
// viewport coords; menu auto-closes on click outside or Esc.

type DragItem =
  | { kind: "object"; id: string }
  | { kind: "group";  id: string };

type DropTarget =
  | { kind: "object"; id: string; place: "before" | "after" }
  | { kind: "group";  id: string; place: "before" | "after" | "inside" }
  | { kind: "root";   place: "after" };

type ContextMenuState =
  | { kind: "object"; id: string; x: number; y: number }
  | { kind: "group";  id: string; x: number; y: number };

function ObjectsSection() {
  const corpoPagina = useCorpo(280);
  const { t } = useTranslation();
  const nomePagina = useNomePagina();
  const pages               = useAppStore((s) => s.pages);
  const currentPageId       = useAppStore((s) => s.currentPageId);
  const selectedId          = useAppStore((s) => s.selectedObjectId);
  const selectedIds         = useAppStore((s) => s.selectedObjectIds);
  const selectObject        = useAppStore((s) => s.selectObject);
  const setGruppoAperto     = useAppStore((s) => s.setGruppoAperto);
  const selectMany          = useAppStore((s) => s.selectMany);
  const updateObject        = useAppStore((s) => s.updateObject);
  const duplicateObject     = useAppStore((s) => s.duplicateObject);
  const deleteObject        = useAppStore((s) => s.deleteObject);
  const groupObjects        = useAppStore((s) => s.groupObjects);
  const ungroupObjects      = useAppStore((s) => s.ungroupObjects);
  const renameGroup         = useAppStore((s) => s.renameGroup);
  const moveObjectAdjacent  = useAppStore((s) => s.moveObjectAdjacent);
  const moveObjectToGroupEnd = useAppStore((s) => s.moveObjectToGroupEnd);
  const moveGroupAdjacent   = useAppStore((s) => s.moveGroupAdjacent);
  const selectedCellChild    = useAppStore((s) => s.selectedCellChild);
  const setSelectedCell      = useAppStore((s) => s.setSelectedCell);
  const setSelectedCellChild = useAppStore((s) => s.setSelectedCellChild);
  // F8.3 — ricerca su tutte le pagine: serve navigare alla pagina del risultato
  // e conoscere i faceplate (i tag dei figli contano come tag dell'istanza).
  const setCurrentPage       = useAppStore((s) => s.setCurrentPage);
  const faceplates           = useAppStore((s) => s.faceplates);

  const project              = useAppStore((s) => s.project);
  // R3 (25-09-2026): gli oggetti di **tutte** le pagine, nell'ordine e nel
  // rientro del ramo Pagine. Nasce aperta solo la pagina corrente; le altre si
  // aprono a mano, e il loro elenco si calcola solo allora.
  const [pagineAperte, setPagineAperte] = useState<Set<string>>(() => new Set([currentPageId]));
  useEffect(() => {
    setPagineAperte((prev) => (prev.has(currentPageId) ? prev : new Set([...prev, currentPageId])));
  }, [currentPageId]);
  const commutaPagina = (id: string) =>
    setPagineAperte((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id); else next.add(id);
      return next;
    });
  const [renaming, setRenaming] = useState<string | null>(null);
  const [draft, setDraft]       = useState("");
  const [expandedGrids, setExpandedGrids] = useState<Set<string>>(new Set());
  const [expandedGroups, setExpandedGroups] = useState<Set<string>>(new Set());
  const [renamingGroup, setRenamingGroup] = useState<string | null>(null);
  const [groupDraft, setGroupDraft] = useState("");
  const [filter, setFilter]     = useState("");
  const [dragItem, setDragItem] = useState<DragItem | null>(null);
  const [dropTarget, setDropTarget] = useState<DropTarget | null>(null);
  const [menu, setMenu] = useState<ContextMenuState | null>(null);

  const currentPage = pages.find((p) => p.id === currentPageId);
  const allObjects = currentPage?.objects ?? [];
  const groups = currentPage?.groups ?? [];
  const fq = filter.trim().toLowerCase();
  // La ricerca è una sola, su tutte le pagine (nome, tipo, id, tag, testi):
  // prima c'erano un filtro sulla pagina e una casella «cerca in tutte le
  // pagine» con un elenco a parte. Ora filtra l'albero stesso.
  const hits = fq ? findObjects(pages, faceplates, fq) : [];
  const hitsByPage = new Map<string, typeof hits>();
  for (const hit of hits) {
    const arr = hitsByPage.get(hit.pageId) ?? [];
    if (!arr.some((h) => h.obj.id === hit.obj.id)) arr.push(hit);
    hitsByPage.set(hit.pageId, arr);
  }
  const filteredObjects = fq
    ? (hitsByPage.get(currentPageId) ?? []).map((h) => h.obj)
    : allObjects;

  const buildTree = (): TreeNode[] => {
    if (fq) {
      return filteredObjects.map((obj) => ({ kind: "object", obj }));
    }
    const tree: TreeNode[] = [];
    const grouped = new Map<string, SynopticObject[]>();
    for (const o of allObjects) {
      if (o.group_id && groups.some((g) => g.id === o.group_id)) {
        const arr = grouped.get(o.group_id) ?? [];
        arr.push(o);
        grouped.set(o.group_id, arr);
      }
    }
    const ungrouped = allObjects.filter(
      (o) => !o.group_id || !groups.some((g) => g.id === o.group_id)
    );
    for (const g of groups) {
      tree.push({ kind: "group", group: g, members: grouped.get(g.id) ?? [] });
    }
    for (const o of ungrouped) {
      tree.push({ kind: "object", obj: o });
    }
    return tree;
  };

  useEffect(() => {
    if (selectedCellChild) {
      setExpandedGrids((prev) =>
        prev.has(selectedCellChild.objectId)
          ? prev
          : new Set([...prev, selectedCellChild.objectId])
      );
    }
  }, [selectedCellChild?.objectId]);

  // Auto-expand group when a member is selected
  useEffect(() => {
    if (selectedId) {
      const obj = allObjects.find((o) => o.id === selectedId);
      if (obj?.group_id) {
        setExpandedGroups((prev) =>
          prev.has(obj.group_id!) ? prev : new Set([...prev, obj.group_id!])
        );
      }
    }
  }, [selectedId]);

  const toggleExpandGrid = (id: string) =>
    setExpandedGrids((prev) => {
      const next = new Set(prev);
      if (next.has(id)) { next.delete(id); } else { next.add(id); }
      return next;
    });

  const toggleExpandGroup = (id: string) =>
    setExpandedGroups((prev) => {
      const next = new Set(prev);
      if (next.has(id)) { next.delete(id); } else { next.add(id); }
      return next;
    });

  const startRename = (id: string, name: string) => {
    setRenaming(id);
    setDraft(name);
  };
  const commitRename = () => {
    if (renaming) {
      updateObject(renaming, { name: draft.trim() || undefined });
    }
    setRenaming(null);
    setDraft("");
  };

  const startRenameGroup = (id: string, name: string) => {
    setRenamingGroup(id);
    setGroupDraft(name);
  };
  const commitRenameGroup = () => {
    if (renamingGroup) {
      const v = groupDraft.trim();
      if (v) renameGroup(renamingGroup, v);
    }
    setRenamingGroup(null);
    setGroupDraft("");
  };

  // ── Drag & drop handlers ──
  // The dataTransfer is set to a marker string so dragging from outside the
  // tree (e.g. from desktop) is ignored. Hit-testing on row hover splits the
  // row into top half (place="before") and bottom half ("after"); for group
  // headers we also expose a center band ("inside") via top:25-75%.

  const computePlace = (e: React.DragEvent, allowInside: boolean): "before" | "after" | "inside" => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const y = e.clientY - r.top;
    const h = r.height;
    if (allowInside) {
      if (y < h * 0.25) return "before";
      if (y > h * 0.75) return "after";
      return "inside";
    }
    return y < h / 2 ? "before" : "after";
  };

  const onDragStartObject = (e: React.DragEvent, id: string) => {
    setDragItem({ kind: "object", id });
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("application/x-sws-tree", `obj:${id}`);
  };

  const onDragStartGroup = (e: React.DragEvent, id: string) => {
    setDragItem({ kind: "group", id });
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("application/x-sws-tree", `grp:${id}`);
  };

  const onDragOverObjectRow = (e: React.DragEvent, id: string) => {
    if (!dragItem) return;
    // Object → object reorder is always allowed; group → object isn't (groups
    // only reorder relative to other groups).
    if (dragItem.kind === "group") return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    const place = computePlace(e, false) as "before" | "after";
    setDropTarget({ kind: "object", id, place });
  };

  const onDragOverGroupRow = (e: React.DragEvent, id: string) => {
    if (!dragItem) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    if (dragItem.kind === "object") {
      // Dropping an object on a group → either insert before/after the header
      // (treated as before/after the group as a block — i.e. move into a
      // neighbouring group) or "inside" to put the object into this group.
      const place = computePlace(e, true);
      setDropTarget({ kind: "group", id, place });
    } else {
      // Group → group reorder (only before/after).
      const place = computePlace(e, false) as "before" | "after";
      setDropTarget({ kind: "group", id, place });
    }
  };

  const onDragOverRootZone = (e: React.DragEvent) => {
    if (!dragItem || dragItem.kind !== "object") return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    setDropTarget({ kind: "root", place: "after" });
  };

  const onDropObject = (e: React.DragEvent) => {
    e.preventDefault();
    if (!dragItem || !dropTarget) { setDragItem(null); setDropTarget(null); return; }
    // Object → object: adjacent insert inheriting the target's group.
    if (dragItem.kind === "object" && dropTarget.kind === "object") {
      moveObjectAdjacent(dragItem.id, dropTarget.id, dropTarget.place);
    }
    // Object → group: "inside" appends to the group's tail; before/after
    // moves the object just outside the group block.
    else if (dragItem.kind === "object" && dropTarget.kind === "group") {
      if (dropTarget.place === "inside") {
        moveObjectToGroupEnd(dragItem.id, dropTarget.id);
      } else {
        // Find the first / last member of the target group to anchor next to.
        const page = pages.find((p) => p.id === currentPageId);
        const members = (page?.objects ?? []).filter((o) => o.group_id === dropTarget.id);
        if (members.length === 0) {
          // empty group → just put obj at the end (ungrouped), keeps order
          moveObjectToGroupEnd(dragItem.id, null);
        } else {
          const anchor = dropTarget.place === "before" ? members[0] : members[members.length - 1];
          moveObjectAdjacent(dragItem.id, anchor.id, dropTarget.place);
        }
      }
    }
    // Object → root drop zone: move to ungrouped tail.
    else if (dragItem.kind === "object" && dropTarget.kind === "root") {
      moveObjectToGroupEnd(dragItem.id, null);
    }
    // Group → group reorder.
    else if (dragItem.kind === "group" && dropTarget.kind === "group") {
      moveGroupAdjacent(dragItem.id, dropTarget.id, dropTarget.place === "inside" ? "before" : dropTarget.place);
    }
    setDragItem(null);
    setDropTarget(null);
  };

  const indicatorFor = (kind: "object" | "group", id: string): React.CSSProperties => {
    if (!dropTarget || dropTarget.kind !== kind || dropTarget.id !== id) return {};
    if (dropTarget.place === "inside") {
      return { boxShadow: "inset 0 0 0 2px var(--hmi-select-border, #38bdf8)", background: "var(--hmi-select-bg, #1e3a5f)" };
    }
    return dropTarget.place === "before"
      ? { borderTop: "2px solid var(--hmi-select-border, #38bdf8)", marginTop: -2 }
      : { borderBottom: "2px solid var(--hmi-select-border, #38bdf8)", marginBottom: -2 };
  };

  const renderObjectRow = (o: SynopticObject, indent = 0, ultimo = false) => {
    const isSel = o.id === selectedId;
    const isRen = o.id === renaming;
    const label = o.name?.trim() || `${o.type}·${o.id.slice(-4)}`;
    const isGrid = o.type === "grid";
    const isExpanded = isGrid && expandedGrids.has(o.id);
    const cellsWithChildren = isGrid ? (o.grid_cells ?? []).filter((c) => !!c.child) : [];

    return (
      <React.Fragment key={o.id}>
        <div
          draggable={!isRen}
          onDragStart={(e) => onDragStartObject(e, o.id)}
          onDragOver={(e) => onDragOverObjectRow(e, o.id)}
          onDragEnd={() => { setDragItem(null); setDropTarget(null); }}
          onDrop={onDropObject}
          onContextMenu={(e) => { e.preventDefault(); setMenu({ kind: "object", id: o.id, x: e.clientX, y: e.clientY }); }}
          // Dall'elenco si sceglie il singolo: un oggetto di un gruppo apre il
          // gruppo, così sul canvas resta preso lui solo e si può spostare.
          onClick={() => { if (isRen) return; selectObject(o.id); setGruppoAperto(o.group_id ?? null); }}
          style={{
            ...S.row(isSel), gap: 4, paddingRight: 4, paddingLeft: 4 + indent,
            // Un oggetto sciolto è figlio del ramo; dentro un gruppo, figlio
            // del gruppo (`indent` vale 12 solo per i membri).
            ...guideAlbero(indent > 0 ? [13] : [], {
              x: indent > 0 ? 25 : 13, finoA: 6 + indent + 14, ultimo,
            }),
            ...indicatorFor("object", o.id),
          }}
        >
          {isGrid ? (
            <button
              style={{ ...S.iconBtn, width: 14, fontSize: 8, color: cellsWithChildren.length > 0 ? "var(--brand-text-muted, #94a3b8)" : "var(--brand-surface-2, #334155)", flexShrink: 0 }}
              title={isExpanded ? t("editor.collapse") : t("editor.expand")}
              onClick={(e) => { e.stopPropagation(); if (cellsWithChildren.length > 0) toggleExpandGrid(o.id); }}
            >
              {cellsWithChildren.length > 0 ? (isExpanded ? "▼" : "▶") : "·"}
            </button>
          ) : (
            <span style={{ width: 14, flexShrink: 0 }} />
          )}
          {/* Il lucchetto si mette da qui (11-11-2026): uno sfondo a tutta
              area si blocca senza doverlo prima selezionare sul canvas, che è
              proprio quello che il blocco serve a evitare. */}
          <button
            style={{ ...S.iconBtn, width: 14, fontSize: 10, flexShrink: 0, opacity: o.locked ? 0.8 : 0.25 }}
            title={o.locked ? t("editor.sblocca") : t("editor.blocca")}
            data-testid={`blocca-${o.id}`}
            onClick={(e) => { e.stopPropagation(); updateObject(o.id, { locked: o.locked ? undefined : true }); }}
          >
            <Icona emoji={o.locked ? "🔒" : "🔓"} />
          </button>
          <span style={{ fontSize: 9, color: "var(--brand-text-subtle, #94a3b8)", width: 34, flexShrink: 0, textTransform: "uppercase", letterSpacing: 0.5 }}>
            {o.type.slice(0, 5)}
          </span>
          {isRen ? (
            <input
              type="text" value={draft} autoFocus
              onClick={(e) => e.stopPropagation()}
              onChange={(e) => setDraft(e.target.value)}
              onBlur={commitRename}
              onKeyDown={(e) => {
                if (e.key === "Enter") commitRename();
                else if (e.key === "Escape") { setRenaming(null); setDraft(""); }
              }}
              style={{ flex: 1, minWidth: 0, background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3, padding: "1px 4px", fontSize: 11 }}
            />
          ) : (
            <span
              onDoubleClick={(e) => { e.stopPropagation(); startRename(o.id, o.name ?? ""); }}
              title={t("editor.dblRename")}
              style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontSize: 11 }}
            >
              {label}
            </span>
          )}
          <button style={S.iconBtn} title={t("editor.rename")} onClick={(e) => { e.stopPropagation(); startRename(o.id, o.name ?? ""); }}><Icona emoji="✎" /></button>
          <button style={S.iconBtn} title={t("editor.duplicate")} onClick={(e) => { e.stopPropagation(); duplicateObject(o.id); }}>⧉</button>
          <button style={{ ...S.iconBtn, color: "var(--brand-danger, #ef4444)" }} title={t("editor.delete")} onClick={(e) => { e.stopPropagation(); deleteObject(o.id); }}>×</button>
        </div>
        {isExpanded && cellsWithChildren.map((c) => {
          const isChildSel = selectedCellChild?.objectId === o.id && selectedCellChild.row === c.row && selectedCellChild.col === c.col;
          const childLabel = c.child!.type + (c.child!.name ? ` — ${c.child!.name}` : "");
          return (
            <div
              key={`${o.id}-${c.row}-${c.col}`}
              onClick={() => { selectObject(o.id); setSelectedCell({ objectId: o.id, row: c.row, col: c.col }); setSelectedCellChild({ objectId: o.id, row: c.row, col: c.col }); }}
              style={{
                ...S.row(isChildSel), paddingLeft: indent + 24, paddingRight: 4, gap: 4,
                color: isChildSel ? "var(--hmi-select-text, #5eead4)" : "var(--brand-text-subtle, #64748b)",
                background: isChildSel ? "var(--hmi-select-bg, #0f2922)" : "transparent",
                ...guideAlbero(indent > 0 ? [13, 25] : [13], {
                  x: (indent > 0 ? 25 : 13) + 12, finoA: indent + 24, ultimo: false,
                }),
              }}
              title={t("leftPanel.cella", { r: c.row + 1, c: c.col + 1 })}
            >
              <span style={{ fontSize: 10, flexShrink: 0, color: "var(--brand-text-subtle, #94a3b8)" }}>↳</span>
              <span style={{ fontSize: 9, color: "var(--brand-text-subtle, #94a3b8)", width: 34, flexShrink: 0, textTransform: "uppercase", letterSpacing: 0.5 }}>
                {c.child!.type.slice(0, 5)}
              </span>
              <span style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontSize: 11 }}>
                {childLabel}
              </span>
              <span style={{ fontSize: 9, color: "var(--brand-surface-2, #334155)", flexShrink: 0 }}>R{c.row + 1},{c.col + 1}</span>
            </div>
          );
        })}
      </React.Fragment>
    );
  };

  const tree = buildTree();
  const navigabili = paginePerNavigazione(pages);
  const perIdPagina = new Map(navigabili.map((p) => [p.id, p]));
  const righePagine = righe(riconcilia(project?.page_layout?.page_tree, navigabili.map((p) => p.id)), new Set());
  const totaleOggetti = navigabili.reduce((n, p) => n + p.objects.length, 0);

  // Una pagina che non è la corrente, in sola lettura: un clic su un oggetto
  // porta alla sua pagina e lo seleziona. Trascinare fra pagine è un'altra
  // funzione (piano R3); rinomina e menu valgono sulla pagina corrente.
  const corpoAltraPagina = (pg: SynopticPage, rientro: number) => {
    const risultati = fq ? hitsByPage.get(pg.id) ?? [] : null;
    const oggetti = risultati ? risultati.map((h) => h.obj) : pg.objects;
    if (oggetti.length === 0) {
      return (
        <p style={{ padding: `2px 8px 2px ${rientro + 18}px`, fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>
          {t("editor.noObjects")}
        </p>
      );
    }
    return oggetti.map((o) => {
      const hit = risultati?.find((h) => h.obj.id === o.id);
      return (
        <div
          key={`${pg.id}-${o.id}`}
          data-testid={`object-other-page-${o.id}`}
          onClick={() => { setCurrentPage(pg.id); selectObject(o.id); }}
          style={{ ...S.row(false), gap: 4, paddingRight: 4, paddingLeft: rientro + 18, cursor: "pointer" }}
          title={`${o.type} · ${o.id}`}
        >
          <span style={{ fontSize: 9, color: "var(--brand-text-subtle, #94a3b8)", width: 34, flexShrink: 0, textTransform: "uppercase", letterSpacing: 0.5 }}>
            {o.type.slice(0, 5)}
          </span>
          <span style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontSize: 11 }}>
            {o.name?.trim() || `${o.type}·${o.id.slice(-4)}`}
          </span>
          {hit && (
            <span style={{ fontSize: 9, flexShrink: 0, padding: "1px 4px", borderRadius: 3,
                           background: "var(--brand-surface-2, #334155)", color: "var(--brand-text-muted, #94a3b8)" }}>
              {hit.reason === "tag" ? `tag ${hit.detail}` : hit.reason === "type" ? hit.obj.type : t(`editor.match_${hit.reason}`)}
            </span>
          )}
        </div>
      );
    });
  };

  return (
    <Section title={`${t("editor.sectionPageObjects")} (${totaleOggetti})`} defaultOpen={false} memoria="sinistra.struttura" icona="🗂">
      <div style={{ padding: "4px 8px", borderBottom: "1px solid var(--brand-surface, #1e293b)" }}>
        <input
          type="text"
          placeholder={t("editor.searchAllPlaceholder")}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          style={{ width: "100%", boxSizing: "border-box", background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3, padding: "3px 6px", fontSize: 11 }}
        />
        {fq && (
          <div style={{ marginTop: 3, fontSize: 10, color: "var(--brand-text-subtle, #64748b)" }}>
            {t("editor.risultatiInPagine", { n: hits.length, pagine: hitsByPage.size })}
          </div>
        )}
      </div>
      {selectedIds.length >= 2 && (
        <div style={{ padding: "3px 8px", borderBottom: "1px solid var(--brand-surface, #1e293b)" }}>
          <button
            onClick={() => groupObjects(selectedIds)}
            style={{ ...S.objBtn, flex: "none", width: "100%", borderStyle: "dashed", color: "var(--hmi-select-text, #38bdf8)", borderColor: "var(--hmi-select-border, #0ea5e9)", fontSize: 11 }}
          >
            {t("editor.raggruppaSelezionati", { n: selectedIds.length })}
          </button>
        </div>
      )}
      <div style={corpoPagina}>
        {fq && hits.length === 0 && (
          <p style={{ padding: "8px 12px", fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>
            {t("editor.noMatch")}
          </p>
        )}
        {righePagine.map((r) => {
          const pg = perIdPagina.get(r.id);
          if (!pg) return null;
          if (fq && !hitsByPage.has(pg.id)) return null;
          const corrente = pg.id === currentPageId;
          const aperta = fq ? true : pagineAperte.has(pg.id);
          const rientro = r.livello * 12;
          return (
            <React.Fragment key={pg.id}>
              <div
                data-testid={`objects-page-${pg.id}`}
                style={{ ...S.row(false), gap: 4, paddingLeft: 4 + rientro, paddingRight: 4,
                         fontWeight: corrente ? 700 : 400,
                         color: corrente ? "var(--brand-text, #e2e8f0)" : "var(--brand-text-muted, #94a3b8)" }}
                onClick={() => commutaPagina(pg.id)}
                title={corrente ? t("editor.paginaCorrente") : t("editor.apriPagina")}
              >
                <span style={{ ...S.iconBtn, width: 14, fontSize: 8 }}>{aperta ? "▼" : "▶"}</span>
                <span style={{ fontSize: 11, flexShrink: 0 }}><Icona emoji="📄" /></span>
                <span
                  style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontSize: 11 }}
                  onDoubleClick={(e) => { e.stopPropagation(); setCurrentPage(pg.id); }}
                >
                  {nomePagina(pg.name)}
                </span>
                <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", flexShrink: 0 }}>
                  {fq ? hitsByPage.get(pg.id)?.length : pg.objects.length}
                </span>
              </div>
              {aperta && !corrente && corpoAltraPagina(pg, rientro)}
              {aperta && corrente && (
                <div style={{ paddingLeft: rientro + 8 }}>
        {tree.length === 0 && (
          <p style={{ padding: "8px 12px", fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>
            {fq ? t("editor.noMatch") : t("editor.noObjects")}
          </p>
        )}
        {dragItem?.kind === "object" && (
          <div
            onDragOver={onDragOverRootZone}
            onDrop={onDropObject}
            style={{
              padding: "6px 10px",
              fontSize: 10,
              color: "var(--brand-text-subtle, #64748b)",
              borderTop: "1px dashed var(--brand-surface-2, #334155)",
              borderBottom: "1px dashed var(--brand-surface-2, #334155)",
              background: dropTarget?.kind === "root" ? "var(--hmi-select-bg, #1e3a5f)" : "var(--brand-bg, #0f172a)",
              textAlign: "center" as const,
              fontStyle: "italic" as const,
            }}
          >
            {t("leftPanel.trascinaFuoriGruppo")}
          </div>
        )}
        {tree.map((node, iNodo) => {
          if (node.kind === "group") {
            const { group, members } = node;
            const isExpanded = expandedGroups.has(group.id);
            const allMembersSel = members.length > 0 && members.every((m) => selectedIds.includes(m.id));
            const isRenamingThis = renamingGroup === group.id;
            return (
              <React.Fragment key={group.id}>
                {/* Group row */}
                <div
                  draggable={!isRenamingThis}
                  onDragStart={(e) => onDragStartGroup(e, group.id)}
                  onDragOver={(e) => onDragOverGroupRow(e, group.id)}
                  onDragEnd={() => { setDragItem(null); setDropTarget(null); }}
                  onDrop={onDropObject}
                  onContextMenu={(e) => { e.preventDefault(); setMenu({ kind: "group", id: group.id, x: e.clientX, y: e.clientY }); }}
                  onClick={() => members.length > 0 && selectMany(members.map((m) => m.id))}
                  style={{
                    ...S.row(allMembersSel),
                    ...guideAlbero([], { x: 13, finoA: 18, ultimo: iNodo === tree.length - 1 && !isExpanded }),
                    gap: 4, paddingRight: 4,
                    background: allMembersSel ? "var(--hmi-select-bg, #1e3a5f)" : "var(--brand-bg, #172033)",
                    color: allMembersSel ? "var(--hmi-select-text, #93c5fd)" : "var(--brand-text-subtle, #64748b)",
                    borderBottom: "1px solid var(--brand-surface, #1e293b)",
                    ...indicatorFor("group", group.id),
                  }}
                  title={t("editor.groupSelectHint")}
                >
                  <button
                    style={{ ...S.iconBtn, width: 14, fontSize: 8, flexShrink: 0 }}
                    onClick={(e) => { e.stopPropagation(); toggleExpandGroup(group.id); }}
                    title={isExpanded ? t("editor.collapse") : t("editor.expand")}
                  >
                    {isExpanded ? "▼" : "▶"}
                  </button>
                  <span style={{ fontSize: 11, flexShrink: 0 }}><Icona emoji="📁" /></span>
                  {isRenamingThis ? (
                    <input
                      type="text" value={groupDraft} autoFocus
                      onClick={(e) => e.stopPropagation()}
                      onChange={(e) => setGroupDraft(e.target.value)}
                      onBlur={commitRenameGroup}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") commitRenameGroup();
                        else if (e.key === "Escape") { setRenamingGroup(null); setGroupDraft(""); }
                      }}
                      style={{ flex: 1, minWidth: 0, background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3, padding: "1px 4px", fontSize: 11 }}
                    />
                  ) : (
                    <span
                      onDoubleClick={(e) => { e.stopPropagation(); startRenameGroup(group.id, group.name); }}
                      title={t("editor.dblRename")}
                      style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontSize: 11 }}
                    >
                      {group.name} ({members.length})
                    </span>
                  )}
                  <button
                    style={S.iconBtn} title={t("editor.renameGroup")}
                    onClick={(e) => { e.stopPropagation(); startRenameGroup(group.id, group.name); }}
                  ><Icona emoji="✎" /></button>
                  <button
                    style={{ ...S.iconBtn, color: "var(--brand-warning, #f59e0b)" }} title={t("editor.ungroup")}
                    onClick={async (e) => {
                      e.stopPropagation();
                      if (await conferma({ testo: t("editor.ungroupConfirm", { name: group.name }), si: t("editor.ungroup") })) {
                        ungroupObjects(group.id);
                      }
                    }}
                  >⊔</button>
                </div>
                {/* Group members */}
                {isExpanded && members.map((o, i) => renderObjectRow(o, 12, i === members.length - 1))}
              </React.Fragment>
            );
          }
          return renderObjectRow(node.obj, 0, iNodo === tree.length - 1);
        })}
                </div>
              )}
            </React.Fragment>
          );
        })}
      </div>
      {menu && (
        <ObjectsContextMenu
          state={menu}
          onClose={() => setMenu(null)}
          actions={{
            renameObject: (id) => startRename(id, allObjects.find((o) => o.id === id)?.name ?? ""),
            duplicateObject,
            deleteObject,
            groupSelection: () => groupObjects(selectedIds),
            moveToGroup: (objId, gid) => {
              if (gid == null) {
                moveObjectToGroupEnd(objId, null);
              } else {
                moveObjectToGroupEnd(objId, gid);
              }
            },
            renameGroup: (id) => startRenameGroup(id, groups.find((g) => g.id === id)?.name ?? ""),
            ungroup: ungroupObjects,
          }}
          groups={groups}
          currentSelection={selectedIds}
        />
      )}
    </Section>
  );
}

// ── Context menu component ───────────────────────────────────────────────────

interface ContextMenuActions {
  renameObject: (id: string) => void;
  duplicateObject: (id: string) => void;
  deleteObject: (id: string) => void;
  groupSelection: () => void;
  moveToGroup: (objId: string, groupId: string | null) => void;
  renameGroup: (id: string) => void;
  ungroup: (id: string) => void;
}

function ObjectsContextMenu({
  state, onClose, actions, groups, currentSelection,
}: {
  state: ContextMenuState;
  onClose: () => void;
  actions: ContextMenuActions;
  groups: ObjectGroup[];
  currentSelection: string[];
}) {
  const { t } = useTranslation();
  // Close on outside click + Esc. Mounted in a fixed-position overlay so it
  // floats above the rest of the panel; no portal needed since z-index alone
  // wins inside this stacking context.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    const onClickAway = () => onClose();
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onClickAway);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onClickAway);
    };
  }, [onClose]);

  // Clamp menu inside viewport so it doesn't overflow when right-click happens
  // near the bottom/right edge of the screen.
  const W = 220, H = 260;
  const x = Math.min(state.x, window.innerWidth - W - 6);
  const y = Math.min(state.y, window.innerHeight - H - 6);

  const menuStyle: React.CSSProperties = {
    position: "fixed", left: x, top: y, zIndex: 1000,
    background: "var(--brand-bg, #0f172a)", color: "var(--brand-text-2, #cbd5e1)",
    border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4,
    boxShadow: "0 8px 24px rgba(0,0,0,0.5)",
    fontSize: 12, minWidth: 200,
    padding: "4px 0",
  };
  const item: React.CSSProperties = {
    padding: "5px 12px", cursor: "pointer",
    display: "flex", alignItems: "center", gap: 8,
  };
  const danger: React.CSSProperties = { ...item, color: "var(--brand-danger-soft, #fca5a5)" };
  const sep: React.CSSProperties = { borderTop: "1px solid var(--brand-surface, #1e293b)", margin: "4px 0" };
  const sub: React.CSSProperties = { padding: "3px 24px", fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" };

  const stop = (e: React.MouseEvent) => e.stopPropagation();

  const close = () => onClose();

  return (
    <div style={menuStyle} onMouseDown={stop} onClick={stop}>
      {state.kind === "object" ? (
        <>
          <div style={item} onClick={() => { actions.renameObject(state.id); close(); }}>
            <span style={{ width: 16 }}><Icona emoji="✎" /></span> {t("leftPanel.rinomina")}
          </div>
          <div style={item} onClick={() => { actions.duplicateObject(state.id); close(); }}>
            <span style={{ width: 16 }}>⧉</span> {t("leftPanel.duplica")}
          </div>
          {currentSelection.length >= 2 && currentSelection.includes(state.id) && (
            <div style={item} onClick={() => { actions.groupSelection(); close(); }}>
              <span style={{ width: 16 }}><Icona emoji="📁" /></span> {t("leftPanel.raggruppaSelezione", { n: currentSelection.length })}
            </div>
          )}
          <div style={sep} />
          <div style={{ ...item, color: "var(--brand-text-subtle, #64748b)", cursor: "default" }}>{t("editor.moveToGroup")}</div>
          {groups.length === 0 && (
            <div style={{ ...sub, color: "var(--brand-text-subtle, #94a3b8)", fontStyle: "italic" }}>{t("leftPanel.noGroup")}</div>
          )}
          {groups.map((g) => (
            <div key={g.id} style={sub} onClick={() => { actions.moveToGroup(state.id, g.id); close(); }}>
              <Icona emoji="📁" /> {g.name}
            </div>
          ))}
          <div style={sub} onClick={() => { actions.moveToGroup(state.id, null); close(); }}>
            {t("leftPanel.senzaGruppo")}
          </div>
          <div style={sep} />
          <div style={danger} onClick={() => { actions.deleteObject(state.id); close(); }}>
            <span style={{ width: 16 }}>×</span> {t("leftPanel.delete")}
          </div>
        </>
      ) : (
        <>
          <div style={item} onClick={() => { actions.renameGroup(state.id); close(); }}>
            <span style={{ width: 16 }}><Icona emoji="✎" /></span> {t("leftPanel.rinominaGruppo")}
          </div>
          <div style={sep} />
          <div style={danger} onClick={() => { actions.ungroup(state.id); close(); }}>
            <span style={{ width: 16 }}>⊔</span> {t("leftPanel.separaGruppo")}
          </div>
        </>
      )}
    </div>
  );
}

// ── La logica: funzioni, script e ricette ─────────────────────────────────────
//
// Un ramo solo (08-11-2026, piano della logica unificata, L1). Prima le
// funzioni stavano in cima all'albero, gli script in Configurazione → Python e
// le ricette in Configurazione → Ricette: tre posti per «il Python del
// progetto». Funzioni e script si aprono nello stesso editor al centro; le
// ricette restano la loro scheda, raggiunta da qui.
//
// Le funzioni si scrivono subito sul server a ogni aggiunta, copia o
// cancellazione (`onFunctionsChanged`), come prima. Gli script col Salva: uno
// script nuovo salvato da sé partirebbe sul runtime prima che lo si scriva.

function SezioneLogica({ onFunctionsChanged }: { onFunctionsChanged: () => void }) {
  const corpo = useCorpo(240);
  const { t } = useTranslation();
  const project          = useAppStore((s) => s.project);
  const selectedFnId     = useAppStore((s) => s.selectedFunctionId);
  const selectedScriptId = useAppStore((s) => s.selectedScriptId);
  const selectFunction   = useAppStore((s) => s.selectFunction);
  const selectScript     = useAppStore((s) => s.selectScript);
  const addFunction      = useAppStore((s) => s.addFunction);
  const duplicateFunction = useAppStore((s) => s.duplicateFunction);
  const renameFunction   = useAppStore((s) => s.renameFunction);
  const deleteFunction   = useAppStore((s) => s.deleteFunction);
  const addScript        = useAppStore((s) => s.addScript);
  const deleteScript     = useAppStore((s) => s.deleteScript);

  const [renaming, setRenaming] = useState<string | null>(null);
  const [draft, setDraft]       = useState("");

  const functions = project?.functions ?? [];
  const scripts = project?.global_scripts ?? [];

  const handleAdd = () => {
    addFunction();
    onFunctionsChanged();
  };
  const handleDuplicate = (id: string) => {
    duplicateFunction(id);
    onFunctionsChanged();
  };
  // Le cancellazioni chiedono (08-11-2026): una funzione se ne andava dal
  // disco al primo clic, senza dire niente.
  const handleDelete = async (id: string, nome: string) => {
    if (!(await conferma({ testo: t("logica.cancellaFunzione", { nome }), si: t("editor.delete"), pericolo: true }))) return;
    deleteFunction(id);
    onFunctionsChanged();
  };
  const aggiungiDaModello = useAppStore((s) => s.aggiungiDaModello);
  const daModello = async () => {
    const nuovi = await nuovoDaModello();
    if (!nuovi) return;
    aggiungiDaModello(nuovi);
    if (nuovi.funzioni.length > 0) onFunctionsChanged();
  };
  const cancellaScript = async (id: string) => {
    if (!(await conferma({ testo: t("logica.cancellaScript", { nome: id }), si: t("editor.delete"), pericolo: true }))) return;
    deleteScript(id);
  };
  const startRename = (id: string, name: string) => {
    setRenaming(id);
    setDraft(name);
  };
  const commitRename = () => {
    if (renaming) {
      const next = draft.trim();
      if (next && !functions.some((f) => f.id !== renaming && f.name === next)) renameFunction(renaming, next);
      onFunctionsChanged();
    }
    setRenaming(null);
    setDraft("");
  };
  const titoloGruppo: React.CSSProperties = {
    padding: "6px 12px 2px", fontSize: 10, fontWeight: 700, letterSpacing: 0.5,
    color: "var(--brand-text-subtle, #94a3b8)", textTransform: "uppercase",
  };
  const bottoneNuovo: React.CSSProperties = {
    ...S.objBtn, flex: "none", width: "100%", borderStyle: "dashed", color: "var(--brand-text-subtle, #64748b)",
  };

  return (
    <Section title={t("leftPanel.logica")} defaultOpen={false} memoria="sinistra.funzioni" icona="ƒ">
      <div style={corpo} data-testid="sezione-logica">
        <div style={titoloGruppo}>{t("logica.funzioni", { n: functions.length })}</div>
        {functions.length === 0 && (
          <p style={{ padding: "2px 12px 4px", fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>
            {t("leftPanel.noFunctionsCreateOneBelow")}
          </p>
        )}
        {functions.map((f) => {
          const isSel = f.id === selectedFnId;
          const isRen = f.id === renaming;
          return (
            <div
              key={f.id}
              data-testid={`logica-funzione-${f.name}`}
              onClick={() => !isRen && selectFunction(f.id)}
              style={{ ...S.row(isSel), gap: 4, paddingRight: 4,
                ...guideAlbero([], { x: 13, finoA: 20, ultimo: f === functions[functions.length - 1] }) }}
              title={f.description ?? f.name}
            >
              <span style={{
                fontSize: 9, color: "var(--brand-success, #22c55e)", width: 24, flexShrink: 0,
                textTransform: "uppercase", letterSpacing: 0.5,
              }}>
                fn
              </span>
              {isRen ? (
                <input
                  type="text"
                  value={draft}
                  autoFocus
                  onClick={(e) => e.stopPropagation()}
                  onChange={(e) => setDraft(e.target.value)}
                  onBlur={commitRename}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitRename();
                    else if (e.key === "Escape") { setRenaming(null); setDraft(""); }
                  }}
                  style={{
                    flex: 1, minWidth: 0,
                    background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
                    border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3,
                    padding: "1px 4px", fontSize: 11,
                  }}
                />
              ) : (
                <span
                  onDoubleClick={(e) => { e.stopPropagation(); startRename(f.id, f.name); }}
                  style={{
                    flex: 1, minWidth: 0,
                    overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap",
                    fontSize: 11,
                  }}
                >
                  {f.name}
                </span>
              )}
              <button
                style={S.iconBtn}
                title={t("editor.rename")}
                onClick={(e) => { e.stopPropagation(); startRename(f.id, f.name); }}
              ><Icona emoji="✎" /></button>
              <button
                style={S.iconBtn}
                title={t("editor.duplicate")}
                onClick={(e) => { e.stopPropagation(); handleDuplicate(f.id); }}
              >⧉</button>
              <button
                style={{ ...S.iconBtn, color: "var(--brand-danger, #ef4444)" }}
                title={t("editor.delete")}
                onClick={(e) => { e.stopPropagation(); void handleDelete(f.id, f.name); }}
              >×</button>
            </div>
          );
        })}
        <div style={{ padding: "4px 8px" }}>
          <button onClick={handleAdd} data-testid="logica-nuova-funzione" style={bottoneNuovo}>{t("leftPanel.newFunction")}</button>
        </div>

        <div style={titoloGruppo}>{t("logica.script", { n: scripts.length })}</div>
        {scripts.length === 0 && (
          <p style={{ padding: "2px 12px 4px", fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>
            {t("logica.nessunoScript")}
          </p>
        )}
        {scripts.map((g) => (
          <div
            key={g.id}
            data-testid={`logica-script-${g.id}`}
            onClick={() => selectScript(g.id)}
            style={{ ...S.row(g.id === selectedScriptId), gap: 4, paddingRight: 4,
              ...guideAlbero([], { x: 13, finoA: 20, ultimo: g === scripts[scripts.length - 1] }) }}
            title={g.description ?? g.id}
          >
            <span style={{
              fontSize: 9, width: 24, flexShrink: 0, textTransform: "uppercase", letterSpacing: 0.5,
              color: g.enabled ? "var(--brand-accent, #38bdf8)" : "var(--brand-text-subtle, #64748b)",
            }}>
              {g.enabled ? "py" : "off"}
            </span>
            <span style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontSize: 11 }}>
              {g.id}
            </span>
            <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", flexShrink: 0 }}>{etichettaTrigger(g.trigger, t)}</span>
            <button
              style={{ ...S.iconBtn, color: "var(--brand-danger, #ef4444)" }}
              title={t("editor.delete")}
              onClick={(e) => { e.stopPropagation(); void cancellaScript(g.id); }}
            >×</button>
          </div>
        ))}
        <div style={{ padding: "4px 8px" }}>
          <button onClick={() => addScript()} data-testid="logica-nuovo-script" style={bottoneNuovo}>{t("logica.nuovoScript")}</button>
        </div>
        {/* L3 (10-11-2026): funzioni e script che nascono da un modello, coi tag veri. */}
        <div style={{ padding: "0 8px 4px" }}>
          <button onClick={() => void daModello()} data-testid="logica-nuovo-da-modello" style={bottoneNuovo}>{t("logica.nuovoDaModello")}</button>
        </div>

        {/* Le ricette restano la loro scheda: un editor di setpoint, non di codice. */}
        <FoglieConfigurazione schede={["recipes"]} />
      </div>
    </Section>
  );
}

/** Quando parte uno script, in breve, per la riga dell'albero. */
function etichettaTrigger(tr: ScriptTriggerKind, t: TFunction): string {
  switch (tr.kind) {
    case "startup":    return t("logica.triggerAvvio");
    case "interval":   return tr.interval_ms ? `${tr.interval_ms} ms` : `${tr.interval_s} s`;
    case "cron":       return "cron";
    case "tag_change": return tr.tag || "tag";
  }
}

// ── Tags section ──────────────────────────────────────────────────────────────


// ── Sources section ───────────────────────────────────────────────────────────

// ── Main LeftPanel export ─────────────────────────────────────────────────────

// Resizable width, persisted across sessions (like other editor UI prefs
// such as sws.uiLang). Plain localStorage — this is layout-only, no other
// component needs to react to it, so no Zustand store entry is needed.
const LEFT_PANEL_WIDTH_KEY = "hmi.leftPanelWidth";
const LEFT_PANEL_MIN = 160;
const LEFT_PANEL_MAX = 480;

/** Il pannello sinistro è **un albero solo** (25-09-2026, richiesta del
 *  maintainer): pagine, immagini di boot, strumenti (la palette), oggetti della
 *  pagina, funzioni, tag, e i rami di configurazione. Ogni ramo si apre e si
 *  chiude, e lo ricorda; scorre l'albero intero.
 *
 *  La storia, perché ogni forma di prima ha avuto un motivo:
 *  - fino all'11-09-2026 sette fisarmoniche in colonna, con tetti di altezza
 *    diversi, che «si fondevano»;
 *  - T-56 (11-09) una vista per volta scelta da una colonna di icone;
 *  - 20-09 le pagine fisse in cima, perché sparivano aprendo la palette;
 *  - 24-09 la vista ⚙ con l'albero di configurazione, e il pannello anche in
 *    Configurazione;
 *  - 25-09 via le icone, via il pulsante Editor/Configurazione in testata, e
 *    tutto nell'albero. Il problema del 20-09 non torna: le pagine sono il
 *    primo ramo e restano aperte finché non le si chiude. */
export function LeftPanel() {
  const { t } = useTranslation();
  const setProject = useAppStore((s) => s.setProject);
  const authRole   = useAppStore((s) => s.authRole);
  const disposizione = useAppStore((s) => s.disposizioneIde);
  const puoConfigurare = canConfigureProject(authRole);
  const puoModificare  = canEditProject(authRole);

  const conPagine = puoModificare;
  const [ricerca, setRicerca] = useState("");
  // The view of the classic panel follows the mode (phase 2c).
  const appMode = useAppStore((s) => s.appMode);
  const [vista, setVista] = useState<"pagine" | "config">(appMode === "config" ? "config" : "pagine");
  useEffect(() => { setVista(appMode === "config" ? "config" : "pagine"); }, [appMode]);
  const sezioniPendenti = useAppStore((s) => Object.keys(s.pendingSections).length);

  const [panelWidth, setPanelWidth] = useState<number>(() => {
    const stored = Number(localStorage.getItem(LEFT_PANEL_WIDTH_KEY));
    return stored >= LEFT_PANEL_MIN && stored <= LEFT_PANEL_MAX ? stored : 220;
  });
  const colonna = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    api.getProject()
      .then((p) => setProject(p))
      .catch(() => {});
  }, []);

  // Il bordo come quello del pannello destro (31-10-2026): la larghezza va
  // sulla colonna durante il trascinamento, nello stato al rilascio.
  const onResizeStart = (e: React.MouseEvent) => trascinaBordo(e, {
    larghezza: panelWidth, min: LEFT_PANEL_MIN, max: LEFT_PANEL_MAX, verso: 1, contenuto: colonna.current,
    onFine: (l) => { setPanelWidth(l); localStorage.setItem(LEFT_PANEL_WIDTH_KEY, String(l)); },
  });
  const maniglia = (
    <div
      onMouseDown={onResizeStart}
      title={t("editor.dragToResize")}
      style={{ position: "absolute", top: 0, right: -3, bottom: 0, width: 6, cursor: "ew-resize", zIndex: 10 }}
    />
  );

  if (disposizione === "vscode") {
    return (
      <SinistraVscode larghezza={panelWidth} colonna={colonna} maniglia={maniglia}
        conPagine={conPagine} puoConfigurare={puoConfigurare} ricerca={ricerca} setRicerca={setRicerca} />
    );
  }

  return (
    <div style={{ display: "flex", flexShrink: 0, position: "relative" }}>
      <div ref={colonna} style={{ ...S.panel, width: panelWidth }}>
        <InAlbero.Provider value={true}>
          {/* La ricerca sta **fuori** dal contenitore che scorre: non e'
              appiccicata in alto, e' proprio in un posto che non scorre.
              Con del testo dentro prende il posto dell'albero, perche' due
              elenchi insieme nella stessa colonna non si leggono. */}
          <CampoRicerca testo={ricerca} onTesto={setRicerca} />
          {/* «Pages | Configuration» (phase 2c, board «Specifiche dell'editor»,
              section 6): the same panel, two views. It follows the mode, and
              a click changes only the view: a leaf opens its tab. */}
          {conPagine && (
            <div role="tablist" aria-label={t("leftPanel.viewSwitch")} data-testid="vista-pannello"
              style={{ display: "flex", margin: "6px 8px 2px", border: "1px solid var(--brand-border, #475569)", borderRadius: 6, overflow: "hidden", flexShrink: 0 }}>
              {(["pagine", "config"] as const).map((v, i) => (
                <button key={v} type="button" role="tab" aria-selected={vista === v} data-testid={`vista-${v}`}
                  onClick={() => setVista(v)}
                  style={{
                    flex: 1, height: 28, border: "none", cursor: "pointer", fontSize: 12,
                    borderLeft: i === 0 ? "none" : "1px solid var(--brand-border, #475569)",
                    background: vista === v ? "var(--brand-surface-2, #334155)" : "transparent",
                    color: vista === v ? "var(--brand-text, #e2e8f0)" : "var(--brand-text-muted, #94a3b8)",
                    fontWeight: vista === v ? 600 : 400,
                  }}>
                  {t(v === "pagine" ? "leftPanel.viewPages" : "leftPanel.viewConfig")}
                  {v === "config" && sezioniPendenti > 0 && (
                    <span aria-hidden style={{ display: "inline-block", width: 8, height: 8, borderRadius: "50%", marginLeft: 6, background: "var(--brand-warning, #f59e0b)" }} />
                  )}
                </button>
              ))}
            </div>
          )}
          <div data-testid="albero-pannello" style={{ flex: 1, minHeight: 0, overflowY: "auto", padding: "4px 0" }}>
            {ricerca.trim() ? <RisultatiRicerca testo={ricerca} onChiudi={() => setRicerca("")} /> : <>
            {conPagine && vista === "pagine" && <PagesSection />}
            {conPagine && vista === "pagine" && <RamoStrumenti />}
            {conPagine && vista === "pagine" && <ObjectsSection />}
            {conPagine && vista === "pagine" && <SezioneLogica onFunctionsChanged={persistiFunzioni} />}
            {/* Le variabili non hanno più un ramo loro: stanno sotto
                «Progetto › Variabili», dove si modificano (25-09-2026). Chi
                non può configurare vede quella foglia e basta. */}
            {(!conPagine || vista === "config") && <AlberoConfigurazione soloVariabili={!puoConfigurare} />}
            </>}
          </div>
        </InAlbero.Provider>
      </div>
      {maniglia}
    </div>
  );
}

/** Le voci della barra sinistra nella disposizione «Stile VS Code»
 *  (31-10-2026, scelta del maintainer: «più voci più dirette», tredici; dodici dal 02-11-2026, quando la ricerca è passata in testa a ogni colonna).
 *
 *  - `schede`: le schede di configurazione che la colonna mostra; ogni
 *    scheda del registro sta sotto una voce sola (lo prova il test).
 *  - `apre`: la scheda che si apre al centro insieme alla colonna. Solo dove
 *    la colonna da sola non basterebbe: per Tag, Comunicazione e Logica no —
 *    «per esempio i tag è comodo aprire l'elenco, vederli live ma continuare
 *    a vedere il sinottico fino a che non serve editarne qualcuno».
 *  - `disegno`: si lavora sulla pagina; dalla Configurazione si torna
 *    all'editor. */
export const VOCI_SINISTRA = [
  { id: "pagine", gruppo: "disegno", disegno: true, modifica: true },
  { id: "strumenti", gruppo: "disegno", disegno: true, modifica: true },
  { id: "oggetti", gruppo: "disegno", disegno: true, modifica: true },
  { id: "tag", gruppo: "dati", schede: ["tags", "types"] },
  { id: "comunicazione", gruppo: "dati", schede: ["protocols"] },
  { id: "allarmi", gruppo: "dati", schede: ["alarms", "notifications", "telegram", "telefono", "eventi"], apre: "alarms" },
  { id: "logica", gruppo: "dati", schede: ["scripts", "recipes"], modifica: true },
  { id: "report", gruppo: "dati", schede: ["reports", "energy"], apre: "reports" },
  { id: "utenti", gruppo: "fondo", inFondo: true, schede: ["users", "certificati"], apre: "users" },
  { id: "dispositivo", gruppo: "fondo", inFondo: true,
    schede: ["system", "runtime", "update", "firewall", "install", "container", "prestazioni", "resources", "backups", "devpackage"], apre: "system" },
  { id: "progetto", gruppo: "fondo", inFondo: true, schede: ["impostazioni", "stile", "languages", "git", "datastores"] },
  // Il menù IA (04-11-2026): la chat e la configurazione dei modelli.
  { id: "ia", gruppo: "fondo", inFondo: true, schede: ["ia_assistente", "ia_fornitori", "ia_scopi", "ia_spending", "ia_regole"], apre: "ia_assistente" },
  { id: "preferenze", gruppo: "fondo", inFondo: true, schede: ["ide"], apre: "ide" },
] as const satisfies readonly {
  id: string; gruppo: string; inFondo?: boolean; schede?: readonly IdScheda[]; apre?: IdScheda;
  disegno?: boolean; modifica?: boolean;
}[];
type VoceSinistra = (typeof VOCI_SINISTRA)[number];

/** Il pannello sinistro nella disposizione «Stile VS Code» (31-10-2026, piano
 *  docs/archive/2026-10-31-ide-stile-vscode.md): la barra di attività e una
 *  colonna con **una** voce. Le sezioni sono quelle dell'albero: Strumenti e
 *  Oggetti nella forma «vista» (`ModoVista`, scritta per il T-56), le altre
 *  col titolo della colonna sopra. */
function SinistraVscode({ larghezza, colonna, maniglia, conPagine, puoConfigurare, ricerca, setRicerca }: {
  larghezza: number;
  colonna: React.MutableRefObject<HTMLDivElement | null>;
  maniglia: React.ReactNode;
  conPagine: boolean;
  puoConfigurare: boolean;
  ricerca: string;
  setRicerca: (v: string) => void;
}) {
  const { t } = useTranslation();
  const appMode = useAppStore((s) => s.appMode);
  const configTab = useAppStore((s) => s.configTab);
  const setAppMode = useAppStore((s) => s.setAppMode);
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const visibili = useSchedeVisibili(VOCI_SINISTRA.flatMap((v) => ("schede" in v ? [...v.schede] : [])));

  // Una voce c'è se il ruolo la può usare: chi non modifica non disegna, chi
  // non configura vede i Tag (in sola lettura) e basta, e una voce di schede
  // ne deve avere almeno una visibile.
  const presente = (v: VoceSinistra) => {
    if ("modifica" in v && v.modifica && !conPagine) return false;
    if (!("schede" in v)) return true;
    if (!puoConfigurare) return v.id === "tag";
    return v.id === "logica" || v.schede.some((sc) => visibili.includes(sc));
  };
  const voci = VOCI_SINISTRA.filter(presente);
  const vociBarra: VoceAttivita[] = voci.map((v) => ({
    id: v.id, gruppo: v.gruppo, inFondo: "inFondo" in v && v.inFondo,
    titolo: t(`leftPanel.att.${v.id}`), spiegazione: t(`leftPanel.att.${v.id}Nota`),
  }));

  const att = useAttivita("hmi.ide.vscode.sinistra", conPagine ? "pagine" : "tag");
  const voce = voci.find((v) => v.id === att.voce) ?? voci[0];
  const scegli = (id: string) => {
    const v = voci.find((x) => x.id === id);
    const apre = v && !(id === voce.id && att.aperta);
    att.scegli(id);
    if (!v || !apre) return;
    if ("disegno" in v && v.disegno && appMode === "config") setAppMode("edit");
    if ("apre" in v && v.apre && visibili.includes(v.apre)) navigateToConfig(v.apre);
  };
  // Entrare in una scheda da un'altra strada (menu, un allarme da preparare)
  // mostra la voce che la contiene, se la colonna è aperta.
  useEffect(() => {
    if (appMode !== "config" || !att.aperta) return;
    const giusta = voci.find((v) => "schede" in v && (v.schede as readonly string[]).includes(configTab));
    if (giusta && giusta.id !== voce.id) att.scegli(giusta.id);
  }, [appMode, configTab]);

  const titolo = t(`leftPanel.att.${voce.id}`);
  const scorre = (corpo: React.ReactNode, azione?: React.ReactNode) => (
    <>
      <TitoloVista titolo={titolo} azione={azione} />
      <div style={{ flex: 1, minHeight: 0, overflowY: "auto", padding: "4px 0" }}>
        <InAlbero.Provider value={true}>{corpo}</InAlbero.Provider>
      </div>
    </>
  );
  const foglie = (v: VoceSinistra) => "schede" in v ? <FoglieConfigurazione schede={v.schede} /> : null;

  let corpo: React.ReactNode;
  switch (voce.id) {
    case "pagine": corpo = scorre(<PagesSection />); break;
    case "strumenti": corpo = <ModoVista.Provider value={true}><RamoStrumenti /></ModoVista.Provider>; break;
    case "oggetti": corpo = <ModoVista.Provider value={true}><ObjectsSection /></ModoVista.Provider>; break;
    case "tag":
      // I valori live col sinottico in vista: il clic su un tag ne mostra
      // gli usi (e porta all'oggetto), la modifica sta su ✎. Sopra, le due
      // foglie della voce (02-11-2026): Variabili (la tabella) e **Tipi**, che
      // dallo stile VS Code non si raggiungeva — «dove vedo ora le strutture
      // dati? non trovo più la voce dal menù dei tag».
      corpo = scorre(
        <>
          {foglie(voce)}
          {/* Il corpo del testo come nell'albero di configurazione, dove la
              stessa lista vive sotto la foglia Variabili. */}
          <div style={{ fontSize: 12 }}><AlberoTagLive rientro={12} puoAprire={puoConfigurare} esplora /></div>
        </>,
      );
      break;
    case "logica":
      // La sezione porta già script e ricette: le foglie della voce no.
      corpo = scorre(<SezioneLogica onFunctionsChanged={persistiFunzioni} />);
      break;
    default:
      corpo = scorre(foglie(voce));
  }

  return (
    <div style={{ display: "flex", flexShrink: 0, position: "relative" }} data-disposizione="vscode">
      <BarraAttivita voci={vociBarra} attiva={voce.id} aperta={att.aperta} lato="left" onScegli={scegli}
        etichetta={t("leftPanel.att.barra")} />
      {att.aperta && (
        <div style={{ display: "flex", flexShrink: 0, position: "relative" }}>
          <div ref={colonna} data-testid="colonna-sinistra"
            style={{ ...S.panel, width: larghezza, display: "flex", flexDirection: "column" }}>
            {/* La ricerca in testa a ogni voce (02-11-2026, il maintainer: «deve
                essere qualcosa di sempre raggiungibile e comodo»). Era una voce
                della barra a sé, e dalle altre non si vedeva. Scrivendo, i
                risultati prendono il posto della voce; svuotando, la voce torna. */}
            <CampoRicerca testo={ricerca} onTesto={setRicerca} />
            {ricerca.trim() ? (
              <div style={{ flex: 1, minHeight: 0, overflowY: "auto", padding: "4px 0" }}>
                <RisultatiRicerca testo={ricerca} onChiudi={() => setRicerca("")} />
              </div>
            ) : corpo}
          </div>
          {maniglia}
        </div>
      )}
    </div>
  );
}

