import { avviso, chiedi, conferma } from "@/finestraAvviso/finestraAvviso";
import { flatten as flattenEnergy } from "../config/energia/energyModel";
import { SymbolEditorHost } from "@/symbols/editor/SymbolEditor";
import { openSymbolEditorFor } from "@/symbols/editor/open";
import { createContext, Fragment, lazy, Suspense, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { AnteprimaImmagine, ImgProgetto } from "@/canvas/ImmagineSvg";
import { ProprietaFinestra } from "@/finestre/ProprietaFinestra";
import { azioneDi, righeDalRegistro } from "@/scorciatoie/registro";
import { FAMIGLIE, cssFamiglia, famigliaDi } from "@/font/famiglie";
import { ProprietaFasce, SceltaCornice } from "@/cornici/ProprietaCornice";
import { corniceDellaPagina, eCornice, idCornice, oggettiComposti, oggettoSfondoArea, paginaACornice } from "@/cornici/modello";
import { CampoSfondoArea } from "@/editor/CampoSfondoArea";
import { espandiAlGruppo, gruppoIntero } from "@/editor/gruppiSelezione";
import { useTranslation } from "react-i18next";
import i18n from "i18next";
import { api } from "@/api/client";
import { QDOT_BUILTIN_TYPES, SvgCanvas, faceplateDefBBox, normalizeFaceplateParams, substituteFaceplateParams, type CanvasViewApi } from "@/canvas/SvgCanvas";
import { PALETTE } from "@/canvas/TrendCanvas";
import { isDarkPage, resolvePageBackground, sfondoPagina } from "@/theme";
import { EditorToolbar } from "@/editor/EditorToolbar";
import { aggiungiOggetto, centroVista, registraAggiunta, type Preimpostato } from "@/editor/azioniEditor";
import { PageTabs } from "@/editor/PageTabs";
/** L'editor Python si carica **quando si apre una funzione**, non prima.
 *
 *  Si porta dietro CodeMirror: **358 kB**, il chunk più grosso del progetto,
 *  più di tutta la libreria di React. Ma per disegnare un sinottico non serve,
 *  e chi apre l'IDE per spostare un pulsante non scrive Python — lo pagava
 *  comunque, a ogni caricamento, sul dispositivo e sul PC.
 *
 *  Il ramo che lo rende è già isolato — `if (selectedFn) return (…)` — quindi il
 *  differimento non cambia niente di quel che si vede: quando serve, il pezzo
 *  arriva dallo stesso server che ha appena servito la pagina. */
const LogicaEditor = lazy(() =>
  import("@/editor/LogicaEditor").then((m) => ({ default: m.LogicaEditor })));
// L'editor delle planimetrie (29-10-2026): chunk suo, come quello delle funzioni.
const PlanimetriaEditor = lazy(() =>
  import("@/planimetrie/PlanimetriaEditor").then((m) => ({ default: m.PlanimetriaEditor })));
import { TagInput } from "@/components/TagInput";
import { Collegamenti, RimandoCollegamenti, VaiACampo } from "./proprieta/Collegamenti";
import { simboloLibHa } from "./proprieta/slotTag";
import { applicaFiltro, CampoFiltro } from "./proprieta/filtro";
import { EditorAssegnazioni } from "@/editor/EditorAssegnazioni";
import { CapoTubo } from "@/editor/CapoTubo";
import { ScegliEstremita } from "@/editor/ScegliEstremita";
import { AnteprimaTubo } from "@/editor/AnteprimaTubo";
import { ESTREMITA_TUBO, STILI_TUBO, stileTubo } from "@/canvas/stiliTubo";
import { BindableInput } from "@/components/BindableInput";
import { ImageBrowser } from "@/components/ImageBrowser";
import { editorFitSize, effectiveSizeMode, getDevicePresets, isOffPage, referenceResolutionFor, SFONDO_PREDEFINITO, STANDARD_DEVICE_PRESETS, translateObject } from "@/pageLayout";
import { getBrand, type DevicePreset } from "@/branding";
import { genId } from "@/id";
import { faceplateDallaSelezione } from "@/editor/faceplateDaSelezione";
import { eFaceplateDef, faceplateAPagina, anteprimaParametri } from "@/faceplate/modello";
import { ProprietaFaceplate } from "@/faceplate/ProprietaFaceplate";
import type { SimboloLib } from "@/symbols/lib/manifest";
import { etichettaSimbolo, symbolKind, trovaSimboloLib, useManifestoLib, useSimboliProgetto, useSimboloLib } from "@/symbols/lib/libreria";
import { AnteprimaLib } from "@/symbols/lib/AnteprimaLib";
import { CONTORNO_DISEGNO, useStileProgetto } from "@/symbols/stileProgetto";
import { NOMI_ICONE_SLIDER } from "@/canvas/slider/icone";
import { aspettoStile } from "@/canvas/slider/geometria";
import { namedStyleOf, namedStyleWrite, styleText, useProjectObjectStyle, type NamedStyle } from "./namedStyle";
import { gaugeMinorDefault, gaugeRadius } from "@/canvas/gauge/Gauge";
import { GAUGE_STYLES, gaugeStyleChangePatch, gaugeStyleDefaults, gaugeStyleName } from "@/canvas/gauge/gaugeStyle";
import { GaugeThumb } from "@/canvas/gauge/GaugeThumb";
import {
  applyGaugePreset, GAUGE_ACCENT_CUSTOM, GAUGE_ACCENTS, gaugeAccentOf, gaugeAccentPatch, GAUGE_PRESET_CUSTOM, GAUGE_PRESETS,
  gaugePresetOf,
} from "@/canvas/gauge/gaugePresets";
import { MenuConAnteprima } from "@/components/MenuConAnteprima";
import { AREA_EDGES, DEFAULT_ANCHOR, anchorEdges } from "@/cornici/areaAnchor";
import type { AreaEdge } from "@/types";
import { useAppStore } from "@/store";
import { useSurfaceTone } from "./surfaceTone";
import { clockTextColor } from "@/canvas/widgetInks";
import { coloreAuto, estraiHex, normalizzaColore, predefinito, regola, coloreDaProgetto, daProgetto } from "@/coloriPredefiniti";
import { autoSeriesColors } from "@/canvas/barChart/autoColors";
import { oggettoNuovo } from "./oggettiNuovi";
import { CampoColore, SelettoreColore } from "./CampoColore";
import { trascinaBordo } from "./bordoPannello";
import { BarraAttivita, type VoceAttivita } from "./BarraAttivita";
import { regolaCampo, riempiPredefiniti, valorePredefinito, type MotivoVuoto } from "@/predefinitiCampi";
import { isGoverned, legacyFill, objectStyleValue } from "@/objectStyle";
import { placedSize } from "@/images/place";
import { UploadImage } from "@/images/UploadImage";
import { IntestazioneSezione, PREFISSO_MEMORIA, RigaProprieta, SPAZIO, TESTO, TitoloVista, migraMemorieVecchie, useSezioneAperta } from "./stilePannelli";
import { cosaCancella, eliminaWaypoint, percorsoDaSalvare, puntiMovimento } from "@/canvas/percorsoMovimento";
import { mergePipeSegment, mergeSegment, removePipePoint } from "@/canvas/pathEditing";
import { withFaceplateChildren } from "@/canvas/faceplateChildren";
import { LinguaContenutiProvider } from "@/i18n/linguaContenuti";
import { TEXT_FIELDS } from "@/i18n/projectI18n";
import { useNomePagina } from "@/i18n/nomePagina";
import { NavigatorProperties } from "./NavigatorProperties";
import { CampoTestoTradotto } from "@/editor/CampoTestoTradotto";
import { UnitField } from "@/components/UnitField";
import { CampoFormato } from "@/components/CampoFormato";
import { AiFieldButton } from "@/components/AiFieldButton";
import type { AlignMode, ObjectEditOptions } from "@/store";
import type { AlarmSeverity, ButtonAction, FunctionDef, GridCell, PageSizeMode, ProjectTargetKind, RadioOption, SubCellEntry, SubGrid, SynopticObject, SynopticPage, TableRow, TagDef, TypeDef, TextListEntry, TrendTrace, XySeries } from "@/types";
import { eBoot, paginePerNavigazione } from "@/boot/tipi";
import { aggiornaPagina } from "@/formatoProgettoAzioni";
import { dalTag, descrizioniDeiTag } from "@/tag/forma";
import { seguePredefinito } from "@/formatoProgetto";
import { impostaBootAbilitata } from "@/boot/abilitata";
import { Icona } from "@/components/Icona";
import { AnteprimaPng } from "@/boot/AnteprimaPng";
import { PermessoTagNota } from "@/editor/PermessoTagNota";
import { rangoRuolo, sogliaEreditata } from "@/auth/permessoScrittura";
import { CampoNumero } from "@/components/CampoNumero";
import { PipeLabelsEditor } from "./proprieta/PipeLabelsEditor";
import { FONT_IDE_MONO } from "@/ui/fontIde";
import { useHeaderSize } from "@/components/headerStyles";

// ── Shared styles ─────────────────────────────────────────────────────────────

/** I colori del pannello destro. Aveva anche `display`, `gap`, `padding` e
 *  `overflowY`, quando era un'unica colonna che scorreva: dall'11-09-2026
 *  quella disposizione sta dove serve — l'intestazione ferma fuori dalla zona
 *  che scorre, la spaziatura sul contenitore interno — e qui restano i due
 *  valori che davvero appartengono al pannello. */
const PANEL: React.CSSProperties = {
  background: "var(--brand-surface, #1e293b)",
  color: "var(--brand-text-2, #cbd5e1)",
};
const RIGHT_PANEL_WIDTH_KEY = "hmi.rightPanelWidth";
/** Sotto il prefisso unico di `stilePannelli`, come la vista del pannello
 *  sinistro: le memorie dei due pannelli si azzerano insieme. */
/** L'ultimo ramo aperto del pannello destro, per **id** (26-09-2026: la
 *  fisarmonica è passata dalle sezioni ai rami). */
const CHIAVE_RAMO_DESTRA = PREFISSO_MEMORIA + "destra.ramo";
/** Il ramo scelto sulla pagina senza selezione (05-11-2026), a parte da quello
 *  degli oggetti: scegliere «Sfondo» sulla pagina non deve far perdere
 *  «Aspetto» al prossimo oggetto. */
const CHIAVE_RAMO_PAGINA = PREFISSO_MEMORIA + "destra.ramoPagina";
const CHIAVE_COLONNA_DESTRA_CHIUSA = PREFISSO_MEMORIA + "destra.vscodeChiusa";
/** I rami appuntati 📌: restano aperti insieme a quello scelto. */
const CHIAVE_RAMI_APPUNTATI = PREFISSO_MEMORIA + "destra.ramiAppuntati";
const RIGHT_PANEL_MIN = 220;
const RIGHT_PANEL_MAX = 560;

export const LABEL: React.CSSProperties = { fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 2 };
/** Tre campi numerici in fila, che vanno a capo quando il pannello è stretto.
 *
 *  Con `1fr 1fr 1fr` fisse il difetto era visibile (segnalato il 23-09-2026):
 *  al campo restavano una quarantina di pixel, e gli spinner se li prendevano
 *  tutti — perché dal 23-08-2026 una regola in `index.html` li tiene **sempre
 *  visibili e larghi 20px**, per richiesta del maintainer, dato che quelli
 *  nativi di Chromium erano un bersaglio troppo piccolo. Le due richieste
 *  stanno insieme solo se il campo ha lo spazio: `auto-fit` con un minimo
 *  tiene le tre colonne quando il pannello è largo e passa a due quando non
 *  ci stanno, invece di stringere all'infinito. */
const GRIGLIA_NUMERICA: React.CSSProperties = {
  display: "grid",
  gridTemplateColumns: "repeat(auto-fit, minmax(96px, 1fr))",
  gap: 6,
};

/** Quanto deve restare largo un campo numerico, qualunque cosa gli stia
 *  accanto: tre o quattro cifre **più** i 20px dello spinner, che dal
 *  23-08-2026 e' sempre visibile per richiesta del maintainer. Sotto questa
 *  soglia il campo c'e' ma non si usa. */
const LARGHEZZA_MIN_NUMERO = 64;

/** La riga «campo + chip del valore vuoto».
 *
 *  `flexWrap` e' il punto: quando il chip non ci sta accanto al campo scende
 *  sotto, invece di schiacciarlo. Vale per tutti i widget che hanno un campo
 *  con un vuoto voluto — trend, xy_plot, sparkline, bar_chart — perche' passano
 *  tutti da `numInput`/`textInput`. */
const RIGA_CON_CHIP: React.CSSProperties = {
  display: "flex",
  gap: 6,
  rowGap: 2,
  alignItems: "center",
  flexWrap: "wrap",
};

/** The names of the styles and of the needles of the gauge in the menus. */
const GAUGE_STYLE_NAMES: Record<string, string> = {
  classic: "props.gaugeStyleClassic", arc: "props.gaugeStyleArc", ring: "props.gaugeStyleRing",
  instrument: "props.gaugeStyleInstrument", isa: "props.gaugeStyleIsa",
};
const GAUGE_NEEDLES = ["line", "tapered", "triangle", "none"] as const;
const GAUGE_NEEDLE_NAMES: Record<string, string> = {
  line: "props.gaugeNeedleLine", tapered: "props.gaugeNeedleTapered",
  triangle: "props.gaugeNeedleTriangle", none: "props.gaugeNeedleNone",
};

export const INPUT: React.CSSProperties = {
  width: "100%",
  background: "var(--brand-bg, #0f172a)",
  color: "var(--brand-text, #e2e8f0)",
  border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: 4,
  padding: "3px 6px",
  fontSize: 13,
  boxSizing: "border-box",
};

/** Il comando con cui nasce un simbolo della famiglia «Comandi» (21-10-2026).
 *
 *  Un pulsante che al clic non fa niente è la cosa che quella famiglia esiste
 *  per togliere di mezzo: una levetta deve commutare, un fungo deve scrivere,
 *  un pulsante deve durare quanto la pressione. Il tag lo mette chi disegna —
 *  qui si dà solo il **modo**, che è la parte che dipende dall'oggetto e non
 *  dall'impianto.
 *
 *  Sta qui e non nel manifesto apposta: il manifesto descrive il **disegno**,
 *  e un comando non è una cosa che si disegna. Gli altri 138 simboli non
 *  compaiono in questa tabella e continuano a nascere muti.
 *
 *  Fuori: il selettore a tre posizioni, il rotativo a cinque e il manipolatore,
 *  che si comandano con le **assegnazioni** (una variabile per posizione) e non
 *  con un modo solo. Nascono senza, perché indovinare quali variabili non si
 *  può.  */
const COMANDO_DI_PARTENZA: Record<string, NonNullable<SynopticObject["button_mode"]>> = {
  "lib:controls/push-button": "momentary",
  "lib:controls/lit-push-button": "momentary",
  "lib:controls/push-button-twin": "momentary",
  "lib:controls/foot-switch": "momentary",
  "lib:controls/hold-to-run": "momentary",
  "lib:controls/emergency-stop-twist": "set",
  "lib:controls/pull-cord-stop": "set",
  "lib:controls/toggle-switch": "toggle",
  "lib:controls/key-switch": "toggle",
  "lib:controls/rocker-switch": "toggle",
  "lib:controls/knife-switch": "toggle",
  "lib:controls/knife-switch-3p": "toggle",
};

/** Un simbolo nuovo: uno di libreria nasce con le proporzioni del suo disegno.
 *  I colori di stato non si scrivono: seguono lo stile del progetto (M6). Lo
 *  usano il riquadro di scelta e il ramo «Simboli» di Strumenti. */
/** I campi del corpo del testo dei tipi del terzo giro (25-10-2026): quale
 *  campo, con quale etichetta. Gli altri tipi li offrono nel loro ramo. */
const CORPI_DEL_TIPO: Record<string, [keyof SynopticObject, string][]> = {
  gauge: [["font_size", "props.valueFontSize"], ["unit_font_size", "props.unitFontSize"], ["label_font_size", "props.labelFontSize"]],
  kpi_tile: [["font_size", "props.valueFontSize"], ["unit_font_size", "props.unitFontSize"], ["label_font_size", "props.labelFontSize"]],
  data_log: [["font_size", "props.fontSize"], ["label_font_size", "props.labelFontSize"]],
  sparkline: [["font_size", "props.fontSize"]],
  symbol: [["label_font_size", "props.labelFontSize"]],
  lang_selector: [["font_size", "props.fontSize"]],
  alarm_viewer: [["font_size", "props.fontSize"]],
  alarm_banner: [["font_size", "props.fontSize"]],
  alarm_bell: [["font_size", "props.fontSize"]],
  alarm_history: [["font_size", "props.fontSize"]],
  energy_view: [["font_size", "props.fontSize"]],
  recipe_panel: [["font_size", "props.fontSize"]],
};

export function oggettoSimbolo(symbolId: string, x: number, y: number): Omit<SynopticObject, "id"> {
  const lib = trovaSimboloLib(symbolId);
  const modo = COMANDO_DI_PARTENZA[symbolId];
  return {
    type: "symbol", x, y,
    width: lib ? lib.viewBox[0] : 80,
    height: lib ? lib.viewBox[1] : 80,
    symbol_id: symbolId as SynopticObject["symbol_id"],
    ...(modo ? { button_mode: modo } : {}),
  } as Omit<SynopticObject, "id">;
}

// ── EditSymbolButton ──────────────────────────────────────────────────────────

/** «Edit symbol»: opens the symbol editor on the symbol of the object (plan
 *  2026-11-18-editor-dei-simboli). A library symbol is edited as a project
 *  variant; an imported SVG cannot be edited (yet). */
function EditSymbolButton({ symbolId, objectId }: { symbolId: string; objectId: string }) {
  const { t } = useTranslation();
  if (symbolId.startsWith("custom:")) return null;
  return (
    <button type="button" data-testid="edit-symbol" style={{
      marginTop: 4, padding: "4px 8px", fontSize: 12, borderRadius: 4, cursor: "pointer",
      border: "1px solid var(--brand-border, #334155)", background: "transparent", color: "var(--brand-text, #e2e8f0)",
    }} onClick={async () => {
      const why = await openSymbolEditorFor(symbolId, objectId).catch((e) => String(e?.message ?? e));
      if (why) await avviso({ livello: "errore", testo: why });
    }}>{t("symbolEditor.editSymbol")}</button>
  );
}

// ── SymbolGallery ─────────────────────────────────────────────────────────────
// Visual grid picker — shows a mini SVG preview for built-in symbols and an
// <img> for vendored/custom SVG files. Replaces the old plain <select>.

type GalleryTile =
  | { kind: "custom"; id: string; label: string; url: string }
  /** `sim` is what the tile draws: the project variant of a library symbol, when there is one
   *  (`modified`); `replaces` is the old alias of the library symbol, for the selection. */
  | { kind: "lib"; id: string; label: string; sim: SimboloLib; replaces?: string; modified?: boolean };

/** The symbols the gallery offers. Without `onlyKindOf` (the picker at insertion) the whole library;
 *  with it (the properties panel, 19-11-2026) only the symbols of the same kind as that id: a pump
 *  offers pumps — first the project's own of that kind, then the library's, a library symbol with a
 *  project variant drawn as the variant, which is what the project draws anyway. */
export function SymbolGallery({ value, onChange, onlyKindOf }: { value: string; onChange: (v: string) => void; onlyKindOf?: string }) {
  const { t, i18n: lingua } = useTranslation();
  const customSymbols = useAppStore((s) => s.customSymbols);
  const manifestoLib = useManifestoLib();
  const prj = useSimboliProgetto();
  const [cerca, setCerca] = useState("");

  // Fase 3 del piano dei simboli di libreria: la libreria per famiglia e
  // tipologia, poi i simboli classici, poi quelli del progetto; la ricerca
  // guarda etichetta, tipologia e id.
  const q = cerca.trim().toLowerCase();
  const passa = (...testi: string[]) => !q || testi.some((x) => x.toLowerCase().includes(q));
  const gruppi: { chiave: string; titolo: string; sotto?: string; tiles: GalleryTile[] }[] = [];
  const kind = onlyKindOf !== undefined && manifestoLib ? symbolKind(manifestoLib, onlyKindOf, prj) : null;
  if (kind === "custom") {
    const tiles = customSymbols.filter((s) => passa(s.label, s.id))
      .map((s) => ({ kind: "custom" as const, id: `custom:${s.id}`, label: s.label, url: s.url }));
    if (tiles.length) gruppi.push({ chiave: "custom", titolo: t("symbol.gruppoProgetto"), tiles });
  } else if (kind) {
    const titolo = t(`symbols.lib.tipo.${kind}`, { defaultValue: kind });
    const tiles: GalleryTile[] = [];
    for (const s of prj) {
      if (s.overrides || s.kind !== kind) continue;
      const label = etichettaSimbolo(s, t, lingua.language);
      if (passa(label, s.id)) tiles.push({ kind: "lib", id: s.id, label, sim: s });
    }
    for (const sim of manifestoLib?.symbols ?? []) {
      if (sim.kind !== kind) continue;
      const label = t(sim.label);
      if (!passa(label, sim.id)) continue;
      const variant = prj.find((s) => s.overrides === sim.id);
      tiles.push({ kind: "lib", id: sim.id, label, sim: variant ?? sim, replaces: sim.replaces, modified: !!variant });
    }
    if (tiles.length) gruppi.push({ chiave: kind, titolo, tiles });
  }
  for (const sim of kind ? [] : manifestoLib?.symbols ?? []) {
    const famiglia = t(`symbols.lib.famiglia.${sim.family}`);
    const tipo = t(`symbols.lib.tipo.${sim.kind}`);
    const label = t(sim.label);
    if (!passa(label, tipo, famiglia, sim.id)) continue;
    const chiave = `${sim.family}/${sim.kind}`;
    let g = gruppi.find((x) => x.chiave === chiave);
    if (!g) { g = { chiave, titolo: famiglia, sotto: tipo, tiles: [] }; gruppi.push(g); }
    g.tiles.push({ kind: "lib", id: sim.id, label, sim, replaces: sim.replaces });
  }
  const progetto = kind ? [] : customSymbols.filter((s) => passa(s.label, s.id))
    .map((s) => ({ kind: "custom" as const, id: `custom:${s.id}`, label: s.label, url: s.url }));
  if (progetto.length) gruppi.push({ chiave: "custom", titolo: t("symbol.gruppoProgetto"), tiles: progetto });

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      <input type="search" style={{ ...INPUT, width: "100%" }} placeholder={t("symbol.cerca")}
        value={cerca} onChange={(e) => setCerca(e.target.value)} aria-label={t("symbol.cerca")} />
      <div style={{ maxHeight: 320, overflowY: "auto", padding: 2, display: "flex", flexDirection: "column", gap: 6 }}>
        {gruppi.length === 0 && q && (
          <p style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", padding: 6, margin: 0 }}>{t("symbol.nessuno", { q: cerca })}</p>
        )}
        {gruppi.map((g, i) => (
          <div key={g.chiave}>
            {(i === 0 || gruppi[i - 1].titolo !== g.titolo) && (
              <h4 style={{ fontSize: 10, fontWeight: 700, letterSpacing: 0.5, textTransform: "uppercase",
                color: "var(--brand-text-muted, #94a3b8)", margin: "4px 0 2px" }}>{g.titolo}</h4>
            )}
            {g.sotto && <h5 style={{ fontSize: 10, fontWeight: 400, color: "var(--brand-text-subtle, #64748b)", margin: "0 0 2px" }}>{g.sotto}</h5>}
            <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 4 }}>
              {g.tiles.map((tile) => (
                <TesseraSimbolo key={tile.id} tile={tile} onChange={onChange}
                  sel={value === tile.id || (tile.kind === "lib" && (tile.replaces === value || tile.sim.id === value))} />
              ))}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

function TesseraSimbolo({ tile, sel, onChange }: { tile: GalleryTile; sel: boolean; onChange: (v: string) => void }) {
  const { t } = useTranslation();
  const modified = tile.kind === "lib" && tile.modified;
  return (
    <button
      title={modified ? `${tile.label} — ${t("symbol.modifiedInProject")}` : tile.label}
      data-testid={`symbol-tile-${tile.id}`}
      onClick={() => onChange(tile.id)}
      style={{
        position: "relative",
        background: sel ? "var(--hmi-select-bg, #1e3a5f)" : "var(--brand-bg, #0f172a)",
        border: `2px solid ${sel ? "var(--brand-warning-soft, #facc15)" : "var(--brand-surface-2, #334155)"}`,
        borderRadius: 4,
        cursor: "pointer",
        padding: "4px 2px 3px",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        gap: 2,
        overflow: "hidden",
        minWidth: 0,
      }}
    >
      {modified && (
        <span aria-label={t("symbol.modifiedInProject")} style={{ position: "absolute", top: 1, right: 3, fontSize: 9,
          color: "var(--brand-warning-soft, #facc15)" }}>✎</span>
      )}
      <div style={{ width: 44, height: 38, display: "flex", alignItems: "center", justifyContent: "center" }}>
        {tile.kind === "lib" ? (
          <AnteprimaLib sim={tile.sim} />
        ) : (
          <ImgProgetto src={tile.url} style={{ width: 36, height: 34, objectFit: "contain" }} draggable={false} />
        )}
      </div>
      <span style={{
        fontSize: 8,
        color: sel ? "var(--brand-warning-soft, #facc15)" : "var(--brand-text-subtle, #64748b)",
        lineHeight: 1.1,
        textAlign: "center",
        maxWidth: "100%",
        overflow: "hidden",
        textOverflow: "ellipsis",
        whiteSpace: "nowrap",
        padding: "0 2px",
      }}>
        {tile.label}
      </span>
    </button>
  );
}

// ── SymbolPickerModal ─────────────────────────────────────────────────────────
// Full-screen overlay that lets the user choose a symbol at placement time.

function SymbolPickerModal({ onPick, onCancel }: {
  onPick: (symbolId: string) => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const [selected, setSelected] = useState("lib:process/centrifugal-pump");

  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
      if (e.key === "Enter") onPick(selected);
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [selected, onPick, onCancel]);

  return (
    <div
      style={{
        position: "fixed", inset: 0, zIndex: 9998,
        background: "rgba(0,0,0,0.7)",
        display: "flex", alignItems: "center", justifyContent: "center",
      }}
      onClick={(e) => { if (e.target === e.currentTarget) onCancel(); }}
    >
      <div style={{
        background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 8,
        width: 420, maxHeight: "80vh",
        display: "flex", flexDirection: "column", overflow: "hidden",
      }}>
        <div style={{ padding: "10px 14px", borderBottom: "1px solid var(--brand-surface, #1e293b)", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span style={{ fontSize: 13, color: "var(--brand-text-2, #cbd5e1)", fontWeight: 600 }}>{t("symbol.choose")}</span>
          <button onClick={onCancel} style={{ background: "transparent", border: "none", color: "var(--brand-text-subtle, #64748b)", cursor: "pointer", fontSize: 16 }}>✕</button>
        </div>
        <div style={{ overflowY: "auto", padding: 12, flex: 1 }}>
          <SymbolGallery value={selected} onChange={setSelected} />
        </div>
        <div style={{ padding: "8px 14px", borderTop: "1px solid var(--brand-surface, #1e293b)", display: "flex", justifyContent: "flex-end", gap: 8 }}>
          <button onClick={onCancel} style={{ padding: "4px 14px", fontSize: 12, background: "var(--brand-surface, #1e293b)", border: "1px solid var(--brand-surface-2, #334155)", color: "var(--brand-text-muted, #94a3b8)", borderRadius: 4, cursor: "pointer" }}>{t("common.cancel")}</button>
          <button onClick={() => onPick(selected)} style={{ padding: "4px 14px", fontSize: 12, background: "var(--hmi-select-bg, #1e3a5f)", border: "1px solid var(--brand-primary, #3b82f6)", color: "var(--hmi-select-text, #93c5fd)", borderRadius: 4, cursor: "pointer" }}>{t("symbol.insert")}</button>
        </div>
      </div>
    </div>
  );
}

/** Object types that support rotation/flip/opacity in the canvas.
 *  Keep in sync with the `applyTransform()` call sites in SvgCanvas.tsx —
 *  `lang_button`/`lang_selector` were rendered with it there but missing
 *  here, so their transform panel was unreachable in the properties UI. */
const SUPPORTS_TRANSFORM = new Set([
  "rect", "ellipse", "text", "image", "polygon",
  "gauge", "led", "progress_bar", "table",
  "button", "navbutton", "symbol",
  "lang_button", "lang_selector", "page_navigator",
]);

// ── Multi-selection helpers ───────────────────────────────────────────────────

/** Fields that are identical across all objects; mixed fields → undefined. */
function mergeObjects(objs: SynopticObject[]): Partial<SynopticObject> {
  if (objs.length === 0) return {};
  const keys = new Set(objs.flatMap((o) => Object.keys(o))) as Set<keyof SynopticObject>;
  const out: Partial<SynopticObject> = {};
  for (const k of keys) {
    const vals = objs.map((o) => (o as unknown as Record<string, unknown>)[k as string]);
    if (vals.every((v) => v === vals[0])) (out as Record<string, unknown>)[k as string] = vals[0];
  }
  return out;
}

/** Keys present in any object whose values differ across the selection. */
function buildMixedKeys(objs: SynopticObject[]): Set<keyof SynopticObject> {
  const result = new Set<keyof SynopticObject>();
  if (objs.length < 2) return result;
  const allKeys = new Set(objs.flatMap((o) => Object.keys(o))) as Set<keyof SynopticObject>;
  for (const k of allKeys) {
    const vals = objs.map((o) => (o as unknown as Record<string, unknown>)[k as string]);
    if (!vals.every((v) => v === vals[0])) result.add(k);
  }
  return result;
}

// ── EditorShell ───────────────────────────────────────────────────────────────

/** I preset del brand divisi per gruppo, nell'ordine in cui il brand li
 *  dichiara — che per Pixsys è per pollici crescenti, non per numero di
 *  modello: chi cerca sa che schermo ha davanti, non il codice. Le voci senza
 *  `group` stanno insieme sotto il nome del brand, com'era prima che i gruppi
 *  esistessero. */
function presetPerGruppo(): [string, DevicePreset[]][] {
  const brand = getBrand();
  const gruppi: [string, DevicePreset[]][] = [];
  for (const p of brand.devicePresets) {
    const nome = p.group ?? brand.shortName;
    const esistente = gruppi.find(([g]) => g === nome);
    if (esistente) esistente[1].push(p);
    else gruppi.push([nome, [p]]);
  }
  return gruppi;
}

/** Preset di dispositivo + misure: la coppia che ora si ripete in due punti
 *  della stessa sezione — le dimensioni della pagina e il formato predefinito
 *  del progetto (21-10-2026, richiesta del maintainer).
 *
 *  Larghezza e altezza **compaiono solo quando servono**: quando la misura non
 *  e quella di nessun preset, o quando si sceglie «Personalizzato...». Il caso
 *  normale e scegliere il proprio pannello dall'elenco, e li due campi numerici
 *  sono due righe di pannello spese per non dire niente. Prima il menu mostrava
 *  sempre «Personalizzato...» anche su una pagina da 1280x800: non diceva quale
 *  pannello si stesse disegnando, perche il suo `value` era fisso a stringa
 *  vuota. */
export function SceltaMisura({ width, height, disabled, chiave, segnaposto, onChange }: {
  width?: number;
  height?: number;
  disabled?: boolean;
  /** Cambia quando cambia l'oggetto misurato (la pagina aperta): riporta
   *  «Personalizzato...» allo stato che descrive la misura nuova. */
  chiave?: string;
  segnaposto?: string;
  /** `dispositivo`: l'etichetta del preset scelto, `undefined` se la misura è
   *  scritta a mano. */
  onChange: (m: { width: number | undefined; height: number | undefined; dispositivo?: string }) => void;
}) {
  const { t } = useTranslation();
  // Più preset hanno la stessa misura (un WP630 e «Full HD 16:9»): vince quello
  // scelto per il progetto, se combacia (08-11-2026). Prima vinceva il primo
  // dell'elenco, e un WP630 riaperto diventava «Full HD 16:9».
  const scelto = useAppStore((s) => s.project?.page_layout?.dispositivo);
  const presets = getDevicePresets();
  const combacia = (d: DevicePreset) => d.width === width && d.height === height;
  const preset = presets.find((d) => d.label === scelto && combacia(d)) ?? presets.find(combacia);
  // Scelta esplicita di «Personalizzato...»: tiene i campi aperti anche se la
  // misura che si sta scrivendo passa per caso sopra un preset.
  const [manuale, setManuale] = useState(false);
  useEffect(() => { setManuale(false); }, [chiave]);
  return (
    <>
      <div style={{ marginBottom: 6 }}>
        <div style={LABEL}>{t("shell.devicePreset")}</div>
        <select
          disabled={disabled}
          style={{ ...INPUT, cursor: disabled ? "default" : "pointer" }}
          value={manuale ? "" : (preset?.label ?? "")}
          onChange={(e) => {
            const voce = presets.find((d) => d.label === e.target.value);
            if (voce) { setManuale(false); onChange({ width: voce.width, height: voce.height, dispositivo: voce.label }); }
            else setManuale(true);
          }}
        >
          <option value="">{t("shell.customSize")}</option>
          <optgroup label="Standard">
            {STANDARD_DEVICE_PRESETS.map((d) => <option key={d.label} value={d.label}>{d.label}</option>)}
          </optgroup>
          {/* Un gruppo per linea di prodotto. Dal 02-10-2026 i modelli
              Pixsys sono quaranta - WebPanel e TouchController, quattro
              touch per cinque schermi - e in un elenco piatto non si
              trovava piu il proprio pannello. Un brand che non dichiara
              `group` continua ad avere un gruppo solo col suo nome. */}
          {presetPerGruppo().map(([gruppo, voci]) => (
            <optgroup key={gruppo} label={gruppo}>
              {voci.map((d) => <option key={d.label} value={d.label}>{d.label}</option>)}
            </optgroup>
          ))}
        </select>
      </div>
      {(manuale || !preset) && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "0 6px" }}>
          <div>
            <div style={LABEL}>{t("props.widthPx")}</div>
            <CampoNumero
              style={INPUT}
              disabled={disabled}
              placeholder={segnaposto ?? t("props.fluid")}
              value={width ?? ""}
              onTesto={(e) => onChange({ width: e ? Number(e) : undefined, height })}
            />
          </div>
          <div>
            <div style={LABEL}>{t("props.heightPx")}</div>
            <CampoNumero
              style={INPUT}
              disabled={disabled}
              placeholder={segnaposto ?? t("props.fluid")}
              value={height ?? ""}
              onTesto={(e) => onChange({ width, height: e ? Number(e) : undefined })}
            />
          </div>
        </div>
      )}
    </>
  );
}



/** Il canvas dell'editor coi valori vivi (piano «viewer leggero», passo 5a).
 *  È l'unico pezzo dell'editor iscritto alla mappa dei valori: prima la
 *  prendeva `EditorShell`, e a ogni messaggio dei tag si ridisegnavano anche
 *  pannello proprietà, barre e linguette. Lo sfondo da variabile della pagina
 *  si legge qui per lo stesso motivo. */
function CanvasVivo({ pagina, ...props }: Omit<React.ComponentProps<typeof SvgCanvas>, "tagValues" | "background"> & {
  pagina: SynopticPage | undefined;
}) {
  const tagValues = useAppStore((s) => s.tagValues);
  const themeMode = useAppStore((s) => s.themeMode);
  return <SvgCanvas {...props} tagValues={tagValues} background={sfondoPagina(pagina, themeMode, tagValues)} />;
}

export function EditorShell() {
  useImpostazioneIniziale();
  const { t } = useTranslation();
  // Panels over the sheet (phase 2c, board «Specifiche dell'editor», section
  // 4): «Focused» opens the tree and the properties over the sheet; «Automatic»
  // does it for the properties under 1280 px, in every layout. Esc closes.
  const layoutIde = useAppStore((s) => s.disposizioneIde);
  const headerSize = useHeaderSize();
  const panelsOver = layoutIde === "concentrata" || headerSize === "md" || headerSize === "sm";
  const overPanels = useAppStore((s) => s.overPanels);
  const toggleOverPanel = useAppStore((s) => s.toggleOverPanel);
  const closeOverPanels = useAppStore((s) => s.closeOverPanels);
  const anyOverPanel = overPanels.tree || overPanels.properties;
  useEffect(() => {
    if (!anyOverPanel) return;
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") closeOverPanels(); };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [anyOverPanel, closeOverPanels]);
  useMaterializzaRatio(); // Q38 — vedi il commento sulla funzione
  // Una volta per montaggio, non per render: sposta le memorie delle sezioni
  // scritte prima del 2026-09-11 sotto il prefisso unico (T-56 passo 1). Dopo
  // la prima volta non trova più niente e costa un giro di localStorage.
  useEffect(() => { migraMemorieVecchie(); }, []);
  const pages           = useAppStore((s) => s.pages);
  const currentPageId   = useAppStore((s) => s.currentPageId);
  const selectedId      = useAppStore((s) => s.selectedObjectId);
  const selectedIds     = useAppStore((s) => s.selectedObjectIds);
  const selectedFnId    = useAppStore((s) => s.selectedFunctionId);
  const planimetriaAperta = useAppStore((s) => s.planimetriaAperta);
  const project         = useAppStore((s) => s.project);
  const customSymbols   = useAppStore((s) => s.customSymbols);
  const faceplates      = useAppStore((s) => s.faceplates);
  // La mappa dei valori la prende solo `CanvasVivo` (piano «viewer leggero»,
  // passo 5a): qui ridisegnerebbe pannello proprietà e barre a ogni messaggio.
  const gridSize        = useAppStore((s) => s.gridSize);
  const snapEnabled     = useAppStore((s) => s.snapEnabled);
  const gridColor       = useAppStore((s) => s.gridColor);
  const editorPreviewLang = useAppStore((s) => s.editorPreviewLang);
  const addObject       = useAppStore((s) => s.addObject);
  const updateObject    = useAppStore((s) => s.updateObject);
  const deleteObject    = useAppStore((s) => s.deleteObject);
  const deleteSelection = useAppStore((s) => s.deleteSelection);
  const reorderObject   = useAppStore((s) => s.reorderObject);
  const selectObject    = useAppStore((s) => s.selectObject);
  const toggleSelection = useAppStore((s) => s.toggleSelection);
  const duplicateSelection = useAppStore((s) => s.duplicateSelection);
  const sostituisciSelezione = useAppStore((s) => s.sostituisciSelezione);
  const selectMany      = useAppStore((s) => s.selectMany);
  const copySelection   = useAppStore((s) => s.copySelection);
  const pasteClipboard  = useAppStore((s) => s.pasteClipboard);
  const setClipboard    = useAppStore((s) => s.setClipboard);
  const alignSelection  = useAppStore((s) => s.alignSelection);
  const groupObjects    = useAppStore((s) => s.groupObjects);
  const ungroupObjects  = useAppStore((s) => s.ungroupObjects);
  const gruppoAperto    = useAppStore((s) => s.gruppoAperto);
  const setGruppoAperto = useAppStore((s) => s.setGruppoAperto);
  const undo            = useAppStore((s) => s.undo);
  const redo            = useAppStore((s) => s.redo);
  const updateObjects    = useAppStore((s) => s.updateObjects);
  const updateGridCell      = useAppStore((s) => s.updateGridCell);
  const selectedCell        = useAppStore((s) => s.selectedCell);
  const selectedCellChild   = useAppStore((s) => s.selectedCellChild);
  const selectedCellRange   = useAppStore((s) => s.selectedCellRange);
  const selectedSubCell     = useAppStore((s) => s.selectedSubCell);
  const setSelectedCell     = useAppStore((s) => s.setSelectedCell);
  const setSelectedCellChild = useAppStore((s) => s.setSelectedCellChild);
  const setSelectedCellRange = useAppStore((s) => s.setSelectedCellRange);
  const setSelectedSubCell  = useAppStore((s) => s.setSelectedSubCell);
  const mergeCellRange      = useAppStore((s) => s.mergeCellRange);
  const unmergeCell         = useAppStore((s) => s.unmergeCell);
  const splitCell           = useAppStore((s) => s.splitCell);
  const joinSplitCell       = useAppStore((s) => s.joinSplitCell);
  const updateSubCellAt     = useAppStore((s) => s.updateSubCellAt);

  const currentPage = pages.find((p) => p.id === currentPageId);
  // La cornice della pagina aperta, composta come la compone il runtime, da
  // disegnare sotto attenuata (15-10-2026). Dalle pagine dello store: così una
  // modifica alla cornice non ancora salvata si vede già sotto le pagine.
  const sottofondo = useMemo(() => {
    if (!currentPage) return undefined;
    const id = corniceDellaPagina(currentPage, project?.page_layout?.cornice_predefinita);
    const pc = id ? pages.find((p) => eCornice(p) && idCornice(p) === id) : undefined;
    if (!pc) return undefined;
    return oggettiComposti(paginaACornice(pc), {
      paginaNome: currentPage.name, paginaId: currentPage.id, progettoNome: project?.meta?.name ?? "",
    });
  }, [currentPage, pages, project?.page_layout?.cornice_predefinita, project?.meta?.name]);
  // L'immagine dell'area attiva, come la compone il server (25-10-2026).
  const sfondoArea = useMemo(() => {
    if (!currentPage || eCornice(currentPage)) return undefined;
    const id = corniceDellaPagina(currentPage, project?.page_layout?.cornice_predefinita);
    const pc = id ? pages.find((p) => eCornice(p) && idCornice(p) === id) : undefined;
    return oggettoSfondoArea(currentPage, pc ? paginaACornice(pc) : undefined);
  }, [currentPage, pages, project?.page_layout?.cornice_predefinita]);
  // La cornice della pagina aperta, per segnarne le fasce in modifica e
  // colorare in arancio chi ci entra (10-11-2026): testata e piede sono suoi.
  const corniceDellaPaginaAperta = useMemo(() => {
    if (!currentPage || eCornice(currentPage)) return undefined;
    const id = corniceDellaPagina(currentPage, project?.page_layout?.cornice_predefinita);
    const pc = id ? pages.find((p) => eCornice(p) && idCornice(p) === id) : undefined;
    return pc ? paginaACornice(pc) : undefined;
  }, [currentPage, pages, project?.page_layout?.cornice_predefinita]);
  const fasceCornice = currentPage && eCornice(currentPage)
    ? {
        testata: currentPage.cornice_testata?.altezza ?? 0, piede: currentPage.cornice_piede?.altezza ?? 0,
        sfondoTestata: currentPage.cornice_testata?.sfondo, sfondoPiede: currentPage.cornice_piede?.sfondo,
      }
    : undefined;
  const objects     = currentPage?.objects ?? [];
  // Un faceplate aperto si vede coi parametri sostituiti (29-10-2026): il
  // predefinito, o il nome del parametro — `{label}` scritto si legge
  // «label». Lo store resta coi riferimenti, e il pannello proprietà li
  // mostra: si disegna quello che si vedrà, si scrive quello che servirà.
  const paginaFaceplate = eFaceplateDef(currentPage);
  const parametriFaceplate = currentPage?.faceplate_parametri;
  const objectsSulCanvas = useMemo(() => {
    if (!paginaFaceplate) return objects;
    const anteprima = anteprimaParametri(parametriFaceplate);
    return objects.map((o) => substituteFaceplateParams(o, anteprima));
  }, [paginaFaceplate, parametriFaceplate, objects]);

  // Canvas viewport: the transform itself lives inside SvgCanvas (pan writes
  // at mousemove rate), we only mirror the zoom *factor* for the toolbar
  // readout — SvgCanvas reports it only when it actually changes.
  const viewApi = useRef<CanvasViewApi | null>(null);
  const [zoom, setZoom] = useState(1);
  const fitPageSize = useMemo(
    () => editorFitSize(currentPage, project?.page_layout),
    [currentPage?.width, currentPage?.height, project?.page_layout],
  );
  // Il canvas mostra i messaggi {{token}} risolti nella lingua di ANTEPRIMA
  // scelta nel tab Configurazione → Lingue (store `editorPreviewLang`); il
  // pannello proprietà lavora su `objects` grezzi così l'autore vede/edita i
  // token (T-40). Fallback al default della tabella se la lingua scelta non
  // esiste nel progetto corrente (regge il cambio progetto).
  const projLangs   = project?.languages?.langs ?? [];
  const previewLang = projLangs.includes(editorPreviewLang)
    ? editorPreviewLang
    : (project?.languages?.default ?? "");
  // Non si localizza qui: si dichiara la lingua, e ogni `SvgObject` la prende
  // dal contesto — figli di griglie e faceplate compresi, che questa
  // localizzazione di primo livello non ha mai raggiunto.
  const linguaAnteprima = useMemo(
    () => ({ lang: previewLang, table: project?.languages }),
    [previewLang, project?.languages],
  );
  const selected    = objects.find((o) => o.id === selectedId) ?? null;
  const multi       = selectedIds.length > 1;

  // «Crea faceplate dalla selezione» (P2, 25-10-2026): la selezione diventa la
  // prima istanza di un faceplate nuovo. Dal 29-10-2026 il faceplate nasce
  // come pagina nello store, nello stesso passo di cronologia, e si salva col
  // Salva di tutto il resto — prima si scriveva subito sul disco.
  const creaFaceplate = async () => {
    const scelti = (useAppStore.getState().pages.find((p) => p.id === useAppStore.getState().currentPageId)?.objects ?? [])
      .filter((o) => selectedIds.includes(o.id));
    if (scelti.length === 0) return;
    const nome = (await chiedi({ testo: t("shell.creaFaceplatePrompt"), iniziale: t("shell.creaFaceplateNome") }))?.trim();
    if (!nome) return;
    // Lo store di adesso, non quello di prima della domanda: intanto può
    // essere nato un altro faceplate.
    const st = useAppStore.getState();
    const esistenti = new Set(st.faceplates.map((f) => f.id));
    const base = nome.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "") || "faceplate";
    let id = base;
    for (let n = 2; esistenti.has(id); n++) id = `${base}_${n}`;
    const { def, istanza } = faceplateDallaSelezione(scelti, id, nome, genId());
    sostituisciSelezione(istanza, faceplateAPagina(def));
  };

  // Il tipo che conta è quello del FIGLIO quando se ne sta editando uno
  // dentro una griglia (una cella o una sotto-cella) — non quello della
  // griglia stessa, altrimenti un `text` annidato perderebbe la sezione
  // "Testo" perché "grid" non ce l'ha. Vedi `figlioProprietaAttivo`.
  const figlioAttivo = figlioProprietaAttivo(selected, selectedCellChild, selectedSubCell);
  const tipoVisto = figlioAttivo?.type ?? selected?.type;
  const paginaBoot = eBoot(currentPage);
  // Senza selezione il pannello mostra la pagina aperta, coi suoi rami
  // (05-11-2026): si vedono quelli che hanno sezioni per quel genere di pagina.
  const senzaSelezione = !multi && !selected;
  const gruppiVisibili = senzaSelezione ? GRUPPI_PAGINA : gruppiPerTipo(tipoVisto ?? "", paginaBoot);
  const mostraGruppiOggetto = barraGruppiVisibile(selected, multi, {
    cella: selectedCell?.objectId,
    intervallo: selectedCellRange?.objectId,
    sottoCella: selectedSubCell?.objectId,
    figlio: figlioAttivo ? selected?.id : undefined,
  });
  const functions   = project?.functions ?? [];
  const selectedFn  = functions.find((f) => f.id === selectedFnId) ?? null;
  const selectedScriptId = useAppStore((s) => s.selectedScriptId);
  const selectedScript = (project?.global_scripts ?? []).find((g) => g.id === selectedScriptId) ?? null;

  // Multi-selection derived state
  const selectedObjects = useMemo(
    () => objects.filter((o) => selectedIds.includes(o.id)),
    [objects, selectedIds],
  );
  const mergedProps = useMemo(
    () => (multi ? mergeObjects(selectedObjects) : {}),
    [multi, selectedObjects],
  );
  const mixedKeys = useMemo(
    () => (multi ? buildMixedKeys(selectedObjects) : new Set<keyof SynopticObject>()),
    [multi, selectedObjects],
  );
  const allSameType = multi &&
    selectedObjects.length > 0 &&
    selectedObjects.every((o) => o.type === selectedObjects[0].type);
  const batchChange = useCallback(
    (patch: Partial<SynopticObject>, opts?: ObjectEditOptions) => updateObjects(selectedIds, patch, opts),
    [selectedIds, updateObjects],
  );


  const [helpOpen, setHelpOpen] = useState(false);
  const [symbolPickPos, setSymbolPickPos] = useState<{ x: number; y: number } | null>(null);
  const [pendingImagePos, setPendingImagePos] = useState<{ x: number; y: number } | null>(null);
  // Image files dropped on the canvas or pasted (19-11-2026): uploaded with
  // the card of the library, then placed where they were dropped.
  const [droppedImages, setDroppedImages] = useState<{ files: File[]; point: { x: number; y: number }; taken: string[] | null } | null>(null);
  // The clipboard of the system may be newer than the one of the editor: the
  // window lost the focus (something was copied elsewhere) after the last copy.
  const appuntiEsterni = useRef(false);
  const incollaInAttesa = useRef<number | null>(null);
  useEffect(() => {
    const lasciata = () => { appuntiEsterni.current = true; };
    const incolla = (e: ClipboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable)) return;
      const files = [...(e.clipboardData?.files ?? [])].filter((f) => /^image\/(png|jpeg|gif|svg\+xml|webp)$/.test(f.type));
      if (!files.length) {
        // No image: the objects of the editor, now instead of a moment later.
        if (incollaInAttesa.current !== null) {
          window.clearTimeout(incollaInAttesa.current);
          incollaInAttesa.current = null;
          if (useAppStore.getState().clipboard.length > 0) useAppStore.getState().pasteClipboard();
        }
        return;
      }
      e.preventDefault();
      if (incollaInAttesa.current !== null) { window.clearTimeout(incollaInAttesa.current); incollaInAttesa.current = null; }
      appuntiEsterni.current = false;
      // A pasted picture is called «image.png» by the browser: a name of its own.
      const stamp = new Date().toISOString().replace(/[-:]/g, "").replace("T", "-").slice(0, 15);
      const named = files.map((f, i) => new File([f], `pasted-${stamp}${i ? `-${i + 1}` : ""}.${f.type === "image/jpeg" ? "jpg" : f.type.split("/")[1].replace("svg+xml", "svg")}`, { type: f.type }));
      aggiungiOggetto("image", { files: named });
    };
    window.addEventListener("blur", lasciata);
    document.addEventListener("paste", incolla);
    return () => { window.removeEventListener("blur", lasciata); document.removeEventListener("paste", incolla); };
  }, []);

  // Right (properties) panel resizable width, persisted like the left panel's.
  // The <aside> sits at the far right of the layout, so its resize handle is
  // on its LEFT border and dragging left/right maps to width the opposite way
  // around from LeftPanel's own handle (on its right border).
  const [rightPanelWidth, setRightPanelWidth] = useState<number>(() => {
    const stored = Number(localStorage.getItem(RIGHT_PANEL_WIDTH_KEY));
    return stored >= RIGHT_PANEL_MIN && stored <= RIGHT_PANEL_MAX ? stored : 280;
  });
  const onRightResizeStart = (e: React.MouseEvent) => trascinaBordo(e, {
    larghezza: rightPanelWidth, min: RIGHT_PANEL_MIN, max: RIGHT_PANEL_MAX, verso: -1,
    onFine: (l) => { setRightPanelWidth(l); localStorage.setItem(RIGHT_PANEL_WIDTH_KEY, String(l)); },
  });

  // Il canvas seleziona per gruppi (piano 2026-11-11-selezione-e-gruppi): un
  // clic su un membro prende tutto il gruppo, tranne in quello aperto col
  // doppio clic; un clic fuori dal gruppo aperto lo chiude. L'elenco Oggetti
  // non passa di qui: lì si sceglie il singolo.
  const handleSelect = (id: string | null, shift?: boolean) => {
    const st = useAppStore.getState();
    const oggetti = st.pages.find((p) => p.id === st.currentPageId)?.objects ?? [];
    if (id === null) { selectObject(null); setGruppoAperto(null); return; }
    const membri = espandiAlGruppo([id], oggetti, st.gruppoAperto);
    if (st.gruppoAperto && oggetti.find((o) => o.id === id)?.group_id !== st.gruppoAperto) {
      setGruppoAperto(null);
    }
    if (membri.length === 1) {
      if (shift) toggleSelection(id);
      else       selectObject(id);
      return;
    }
    if (!shift) { selectMany(membri); return; }
    const gia = st.selectedObjectIds;
    const tutti = membri.every((m) => gia.includes(m));
    selectMany(tutti ? gia.filter((x) => !membri.includes(x)) : [...gia, ...membri.filter((m) => !gia.includes(m))]);
  };
  const handleSelectMany = (ids: string[], aggiungi?: boolean) => {
    if (!aggiungi) { selectMany(ids); return; }
    const gia = useAppStore.getState().selectedObjectIds;
    selectMany([...gia, ...ids.filter((x) => !gia.includes(x))]);
  };
  const apriGruppo = (id: string) => {
    const st = useAppStore.getState();
    const g = st.pages.find((p) => p.id === st.currentPageId)?.objects.find((o) => o.id === id)?.group_id;
    if (!g) return;
    setGruppoAperto(g);
    selectObject(id);
  };

  // Document-level keyboard shortcuts. Skipped when typing in a form field
  // so renaming an object doesn't trigger delete-on-backspace.
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName ?? "";
      const inField = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
      if (inField) return;
      const ctrl = e.ctrlKey || e.metaKey;
      const ids  = useAppStore.getState().selectedObjectIds;
      // Le scorciatoie dal registro (18-10-2026): la combinazione si legge lì,
      // e la può cambiare l'utente nelle Preferenze IDE. Restano scritte qui
      // solo le frecce, che sono un gesto e non una combinazione.
      const az = azioneDi(e, "editor");
      // Esc chiude il gruppo aperto, se c'è; il resto di Esc non cambia.
      if (e.key === "Escape" && useAppStore.getState().gruppoAperto) {
        useAppStore.getState().setGruppoAperto(null);
      }
      if (az === "elimina" || az === "eliminaAlt") {
        if (cancellaWaypointScelto() || deleteChosenSegment()) { e.preventDefault(); return; }
        if (ids.length === 0) return;
        e.preventDefault(); deleteSelection();
      } else if (az === "annulla") {
        e.preventDefault(); undo();
      } else if (az === "ripeti" || az === "ripetiAlt") {
        e.preventDefault(); redo();
      } else if (az === "copia" && ids.length > 0) {
        e.preventDefault(); copySelection(); appuntiEsterni.current = false;
      } else if (az === "taglia") {
        e.preventDefault();
        const cell = useAppStore.getState().selectedCell;
        if (cell) {
          // Cut cell child to clipboard if the selected cell has one.
          const state = useAppStore.getState();
          const page = state.pages.find((p) => p.id === state.currentPageId);
          const gridObj = page?.objects.find((o) => o.id === cell.objectId);
          const cellDef = (gridObj?.grid_cells as GridCell[] | undefined)
            ?.find((c) => c.row === cell.row && c.col === cell.col);
          if (cellDef?.child) {
            setClipboard([cellDef.child], state.currentPageId);
            state.updateGridCell(state.currentPageId, cell.objectId,
              { ...cellDef, child: undefined });
            return;
          }
        }
        const subCell = useAppStore.getState().selectedSubCell;
        if (subCell) {
          const state = useAppStore.getState();
          const page = state.pages.find((p) => p.id === state.currentPageId);
          const gridObj = page?.objects.find((o) => o.id === subCell.objectId);
          const topCell = (gridObj?.grid_cells as GridCell[] | undefined)
            ?.find((c) => c.row === subCell.row && c.col === subCell.col);
          const entry = resolveSubCellEntry(topCell, subCell.path);
          if (entry?.child) {
            setClipboard([entry.child], state.currentPageId);
            state.updateSubCellAt(
              state.currentPageId,
              subCell.objectId,
              subCell.row, subCell.col,
              subCell.path,
              { child: undefined },
            );
            return;
          }
        }
        // Fall back to cutting the page-level selection.
        if (ids.length > 0) { copySelection(); deleteSelection(); }
      } else if (az === "incolla") {
        const cell = useAppStore.getState().selectedCell;
        const subCell = useAppStore.getState().selectedSubCell;
        // The system clipboard may hold an image (19-11-2026): when the editor's
        // clipboard is empty, or the window was left after the last copy, the
        // browser's `paste` event decides (an image is uploaded and placed;
        // otherwise the objects of the editor are pasted). preventDefault here
        // would cancel that event; without it (a browser that doesn't send it
        // here) the objects are pasted anyway, a moment later.
        if (!cell && !subCell && (useAppStore.getState().clipboard.length === 0 || appuntiEsterni.current)) {
          incollaInAttesa.current = window.setTimeout(() => {
            incollaInAttesa.current = null;
            if (useAppStore.getState().clipboard.length > 0) pasteClipboard();
          }, 80);
          return;
        }
        e.preventDefault();
        if (cell) {
          // Paste first clipboard item as a child of the selected cell.
          const state = useAppStore.getState();
          const { clipboard } = state;
          if (clipboard.length > 0) {
            const page = state.pages.find((p) => p.id === state.currentPageId);
            const gridObj = page?.objects.find((o) => o.id === cell.objectId);
            const cellDef = (gridObj?.grid_cells as GridCell[] | undefined)
              ?.find((c) => c.row === cell.row && c.col === cell.col)
              ?? { row: cell.row, col: cell.col };
            state.updateGridCell(state.currentPageId, cell.objectId,
              { ...cellDef, child: { ...clipboard[0] } });
          }
        } else {
          if (subCell) {
            const state = useAppStore.getState();
            if (state.clipboard.length > 0) {
              state.updateSubCellAt(
                state.currentPageId,
                subCell.objectId,
                subCell.row, subCell.col,
                subCell.path,
                { child: { ...state.clipboard[0] } },
              );
            }
          } else {
            pasteClipboard();
          }
        }
      } else if (az === "duplica" && ids.length > 0) {
        e.preventDefault(); duplicateSelection();
      } else if (az === "selezionaTutto") {
        e.preventDefault();
        const state = useAppStore.getState();
        const page = state.pages.find((p) => p.id === state.currentPageId);
        // I bloccati restano fuori, come dal riquadro: uno sfondo bloccato
        // non deve entrare in un «seleziona tutto» seguito da un trascinamento.
        if (page && page.objects.length > 0) selectMany(page.objects.filter((o) => !o.locked).map((o) => o.id));
      } else if (az === "raggruppa") {
        // Sempre, anche con meno di due oggetti: Ctrl+G nel browser è «trova
        // successivo», e apriva la barra di ricerca sopra l'editor (11-11-2026).
        e.preventDefault();
        if (ids.length >= 2) groupObjects(ids);
      } else if ((az === "avanti" || az === "inPrimoPiano") && ids.length === 1) {
        e.preventDefault(); reorderObject(ids[0], az === "inPrimoPiano" ? "front" : "forward");
      } else if ((az === "indietro" || az === "inFondo") && ids.length === 1) {
        e.preventDefault(); reorderObject(ids[0], az === "inFondo" ? "back" : "backward");
      } else if (az === "paginaSuccessiva" || az === "paginaPrecedente") {
        // Fra le pagine dell'albero (finestre comprese: nell'editor si
        // modificano), nell'ordine in cui le mostra.
        e.preventDefault();
        const state = useAppStore.getState();
        const elenco = paginePerNavigazione(state.pages);
        const i = elenco.findIndex((p) => p.id === state.currentPageId);
        if (elenco.length > 1 && i >= 0) {
          const j = (i + (az === "paginaSuccessiva" ? 1 : elenco.length - 1)) % elenco.length;
          state.setCurrentPage(elenco[j].id);
        }
      } else if (!ctrl && ids.length > 0 &&
                 (e.key === "ArrowLeft" || e.key === "ArrowRight" ||
                  e.key === "ArrowUp"   || e.key === "ArrowDown")) {
        e.preventDefault();
        const state = useAppStore.getState();
        const step = e.shiftKey ? (state.snapEnabled && state.gridSize > 0 ? state.gridSize : 10) : 1;
        const dx = e.key === "ArrowLeft" ? -step : e.key === "ArrowRight" ? step : 0;
        const dy = e.key === "ArrowUp"   ? -step : e.key === "ArrowDown"  ? step : 0;
        const page = state.pages.find((p) => p.id === state.currentPageId);
        if (page) {
          ids.forEach((id) => {
            const obj = page.objects.find((o) => o.id === id);
            if (!obj) return;
            // F6 — la traslazione sta in `translateObject` e non qui: una pipe
            // disegna dai `points`, e il ramo che mancava la lasciava ferma
            // mentre le si cambiavano `x`/`y` sotto, cioè due campi che per lei
            // non sono la geometria.
            state.updateObject(id, translateObject(obj, dx, dy));
          });
        }
      } else if (az === "guida") {
        setHelpOpen((v) => !v);
      }
    };
    document.addEventListener("keydown", handler);
    return () => document.removeEventListener("keydown", handler);
  }, [deleteSelection, undo, redo, copySelection, pasteClipboard, duplicateSelection, setClipboard, selectMany, reorderObject, groupObjects]);

  /** L'oggetto appena creato, spostato così che il suo centro stia dove stava
   *  il suo angolo. Senza larghezza o altezza non c'è niente da centrare. */
  const centraSulPunto = (o: Omit<SynopticObject, "id">): Omit<SynopticObject, "id"> => {
    const w = typeof o.width === "number" ? o.width : 0;
    const h = typeof o.height === "number" ? o.height : 0;
    if (w === 0 && h === 0) return o;
    return { ...o, x: Math.round((o.x ?? 0) - w / 2), y: Math.round((o.y ?? 0) - h / 2) };
  };

  /** Dove nasce un oggetto aggiunto dalla palette.
   *
   *  Al **centro di ciò che si vede**, non in cima alla pagina: con lo zoom
   *  dentro e la vista spostata, (60, 60) è quasi sempre fuori schermo, e
   *  l'oggetto nuovo si trovava solo rimpicciolendo tutto (maintainer,
   *  20-10-2026). Una cascatina resta, se no due oggetti aggiunti di fila
   *  finiscono esattamente uno sopra l'altro; è piccola e gira su sei passi,
   *  così non si allontana dal centro. Senza canvas montato (si aggiunge anche
   *  dalla Configurazione) si torna alla cascata di prima. */
  const nextPos = () => {
    const n = objects.length;
    const scarto = (n % 6) * 12;
    const c = centroVista();
    return c
      ? { x: Math.round(c.x) + scarto, y: Math.round(c.y) + scarto }
      : { x: 60 + (n % 6) * 25, y: 60 + Math.floor(n / 6) * 25 };
  };

  const handleAddObject = (type: SynopticObject["type"], pre?: Preimpostato) => {
    const { x, y } = pre?.punto ?? nextPos();
    // Un faceplate trascinato dal suo ramo (29-10-2026) nasce già con la sua
    // definizione e la sua misura, centrato dove lo si è lasciato. Prima lo
    // strumento faceva un riquadro tratteggiato di 120×80, e quale faceplate
    // fosse lo si sceglieva dopo, nelle proprietà.
    if (type === "faceplate" && pre?.faceplate_id) {
      const def = faceplates.find((f) => f.id === pre.faceplate_id);
      if (!def) return;
      const box = faceplateDefBBox(def);
      addObject(centraSulPunto({ type, x, y, faceplate_id: def.id, width: box.w, height: box.h }));
      return;
    }
    // Un simbolo già scelto (ramo «Simboli» di Strumenti) nasce subito.
    if (type === "symbol" && pre?.symbol_id) { addObject(oggettoSimbolo(pre.symbol_id, x, y)); return; }
    // Due tipi chiedono prima qualcosa all'utente e si creano dopo la scelta.
    if (type === "image" && pre?.files?.length) {
      setDroppedImages({ files: pre.files, point: { x, y }, taken: null });
      api.listProjectImages()
        .then((l) => setDroppedImages((d) => (d ? { ...d, taken: l.map((im) => im.name) } : d)))
        .catch(() => setDroppedImages((d) => (d ? { ...d, taken: [] } : d)));
      return;
    }
    if (type === "image") { setPendingImagePos({ x, y }); return; }
    if (type === "symbol") { setSymbolPickPos({ x, y }); return; }
    // La polilinea si disegna a clic (26-09-2026, scelta del maintainer): la
    // palette accende la modalità, e il canvas crea l'oggetto al primo clic.
    // Dal 20-10-2026 anche il tubo: nasceva con tre punti fissi a «L» che poi
    // andavano riadattati a mano ogni volta.
    if (type === "polyline" || type === "pipe") {
      useAppStore.getState().setPolilineaInDisegno("nuova", type);
      return;
    }
    const o = oggettoNuovo(type, x, y);
    // Centrato sul punto, non con l'angolo lì: `oggettoNuovo` decide le misure,
    // quindi lo si sposta dopo. Chi non ha misure (i tipi senza riquadro) resta
    // dov'è.
    if (o) addObject(centraSulPunto(o));
  };

  // La palette del pannello sinistro (che sta in App.tsx) aggiunge da qui.
  // Senza dipendenze: `handleAddObject` chiude sugli oggetti della pagina,
  // quindi va ri-registrata a ogni disegno.
  useEffect(() => {
    registraAggiunta(handleAddObject);
  });
  useEffect(() => () => registraAggiunta(null), []);

  // Una funzione o uno script aperti prendono tutta l'area centrale con
  // l'editor della logica (L1, 08-11-2026). Il pannello sinistro resta, per
  // passare dall'uno all'altro; tela e proprietà spariscono.

  if (planimetriaAperta) {
    return (
      <div style={{ display: "flex", flex: 1, overflow: "hidden" }}>
        <Suspense fallback={<div style={{ flex: 1, padding: 24, color: "var(--brand-text-subtle, #94a3b8)", fontSize: 13 }}>{t("planimetrie.caricamento")}</div>}>
          <PlanimetriaEditor key={planimetriaAperta} id={planimetriaAperta} />
        </Suspense>
      </div>
    );
  }

  if (selectedFn || selectedScript) {
    return (
      <div style={{ display: "flex", flex: 1, overflow: "hidden" }}>
        <Suspense fallback={
          <div style={{ flex: 1, padding: 24, color: "var(--brand-text-subtle, #94a3b8)", fontSize: 13 }}>
            {t("editor.loadingPythonEditor")}
          </div>
        }>
          <LogicaEditor
            voce={selectedFn ? { tipo: "funzione", fn: selectedFn } : { tipo: "script", script: selectedScript! }}
            onClose={() => { const st = useAppStore.getState(); st.selectFunction(null); st.selectScript(null); }}
          />
        </Suspense>
      </div>
    );
  }

  return (
    // Column: contextual toolbar, page tabs, then the panels row. minWidth 0
    // matters — <main> is a flex row and the canvas would otherwise squeeze
    // the two strips.
    <div style={{ display: "flex", flexDirection: "column", flex: 1, minWidth: 0, overflow: "hidden" }}>
      <SymbolEditorHost />
      <EditorToolbar viewApi={viewApi} zoom={zoom} canFitPage={fitPageSize !== null}
        properties={panelsOver ? {
          open: overPanels.properties,
          onToggle: () => toggleOverPanel("properties"),
        } : undefined}
        tree={layoutIde === "concentrata" ? {
          open: overPanels.tree,
          onToggle: () => toggleOverPanel("tree"),
        } : undefined} />
      <PageTabs />
      <div style={{ display: "flex", flex: 1, overflow: "hidden", position: "relative" }}>
      {droppedImages?.taken && (
        <UploadImage files={droppedImages.files} taken={droppedImages.taken}
          onCancel={() => setDroppedImages(null)}
          onDone={(up) => {
            const { point } = droppedImages;
            up.forEach((u, i) => addObject(centraSulPunto(riempiPredefiniti({
              type: "image", x: point.x + i * 16, y: point.y + i * 16,
              ...placedSize(u.width && u.height ? { width: u.width, height: u.height } : undefined),
              src: u.url, image_fit: "contain",
            } as SynopticObject) as Omit<SynopticObject, "id">)));
            setDroppedImages(null);
          }} />
      )}
      {pendingImagePos && (
        <ImageBrowser
          mode="place"
          onSelect={(path, size) => {
            // With the proportions of the picture, centred where it was asked,
            // `contain`, and the defaults of every new object (19-11-2026).
            addObject(centraSulPunto(riempiPredefiniti({
              type: "image", x: pendingImagePos.x, y: pendingImagePos.y, ...placedSize(size), src: path, image_fit: "contain",
            } as SynopticObject) as Omit<SynopticObject, "id">));
            setPendingImagePos(null);
          }}
          onClose={() => setPendingImagePos(null)}
        />
      )}
      {symbolPickPos && (
        <SymbolPickerModal
          onPick={(symbolId) => {
            addObject(oggettoSimbolo(symbolId, symbolPickPos.x, symbolPickPos.y));
            setSymbolPickPos(null);
          }}
          onCancel={() => setSymbolPickPos(null)}
        />
      )}
      {/* Il pannello sinistro sta in App.tsx dal 24-09-2026: resta visibile
          anche in Configurazione. La palette arriva qui da `azioniEditor`. */}

      {/* Canvas */}
      <div style={{ flex: 1, overflow: "hidden" }}>
        <LinguaContenutiProvider value={linguaAnteprima}>
        <CanvasVivo
          pagina={currentPage}
          objects={objectsSulCanvas}
          selectedId={selectedId}
          selectedIds={selectedIds}
          gridSize={gridSize}
          snapEnabled={snapEnabled}
          gridColor={gridColor}
          customSymbols={customSymbols}
          faceplates={faceplates}
          pageWidth={currentPage?.width}
          pageHeight={currentPage?.height}
          pageId={currentPageId}
          selectedCell={selectedCell}
          selectedCellChild={selectedCellChild}
          selectedCellRange={selectedCellRange}
          selectedSubCell={selectedSubCell}
          onSelect={handleSelect}
          onSelectMany={handleSelectMany}
          gruppoAperto={gruppoAperto}
          gruppi={currentPage?.groups}
          onApriGruppo={apriGruppo}
          onMove={currentPage?.locked ? () => {} : (id, patch) => updateObject(id, patch)}
          onSelectCell={(objectId, row, col) => setSelectedCell({ objectId, row, col })}
          onSelectCellChild={(objectId, row, col) => setSelectedCellChild({ objectId, row, col })}
          onSelectCellRange={(objectId, r1, c1, r2, c2) =>
            setSelectedCellRange({ objectId, r1, c1, r2, c2 })}
          onSelectSubCell={(objectId, row, col, path) =>
            setSelectedSubCell({ objectId, row, col, path })}
          viewApi={viewApi}
          onZoomChange={setZoom}
          fitPageSize={fitPageSize}
          sottofondo={sottofondo}
          fasceCornice={fasceCornice}
          corniceDellaPagina={corniceDellaPaginaAperta}
          sfondoArea={sfondoArea}
          // Un faceplate si lascia su una pagina o una cornice; non su un
          // altro faceplate né su un'immagine di boot.
          accettaFaceplate={!!currentPage && !currentPage.locked && !paginaBoot && !paginaFaceplate}
          surfaceRule={!paginaFaceplate}
        />
        </LinguaContenutiProvider>
      </div>

      {/* Properties panel — context-sensitive:
            multi-select  → MultiSelectionProps
            child selected → ObjectProps for the child
            cell selected  → GridCellEditor for the cell
            grid selected  → ObjectProps for the grid
            nothing        → PageProps                   */}
      {(!panelsOver || overPanels.properties) && (
      <div data-testid={panelsOver ? "properties-over" : undefined} style={panelsOver ? {
        position: "absolute", top: 0, right: 0, bottom: 0, zIndex: 20, display: "flex",
        boxShadow: "var(--brand-ombra-livello, 0 8px 24px rgba(0,0,0,.45))",
      } : { display: "contents" }}>
      <PannelloDestro
        larghezza={rightPanelWidth}
        onRidimensiona={onRightResizeStart}
        titolo={t("props.panelTitle")}
        tipo={tipoVisto ?? ""}
        gruppiVisibili={gruppiVisibili}
        aSezioni={senzaSelezione || mostraGruppiOggetto}
        chiaveOggetto={senzaSelezione ? `pagina:${currentPageId}` : `${selected?.id ?? ""}|${figlioAttivo?.id ?? ""}`}
        bloccato={!!currentPage?.locked}
        paginaBoot={paginaBoot}
        voceSingola={multi || !!selected ? "selezione" : "pagina"}
        piede={senzaSelezione
          ? <RiepilogoProgetto boot={paginaBoot} pageWidth={currentPage?.width} pageHeight={currentPage?.height} />
          : undefined}
      >
        {multi ? (
          <>
            <MultiSelectionProps
              count={selectedIds.length}
              selectedObjects={selectedObjects}
              mergedProps={mergedProps}
              mixedKeys={mixedKeys}
              allSameType={allSameType}
              pages={paginePerNavigazione(pages).filter((p) => p.id !== currentPageId)}
              functions={functions}
              onAlign={alignSelection}
              onDuplicate={duplicateSelection}
              onDelete={deleteSelection}
              onBatchChange={batchChange}
              onCreaFaceplate={creaFaceplate}
              gruppo={gruppoIntero(selectedIds, currentPage?.objects ?? [])}
              onRaggruppa={() => groupObjects(selectedIds)}
              onSepara={(g) => { ungroupObjects(g); if (gruppoAperto === g) setGruppoAperto(null); }}
            />
          </>
        ) : selected ? (() => {
          const otherPages = paginePerNavigazione(pages).filter((p) => p.id !== currentPageId);

          // ── Sub-cell (slot of a split cell) selected ───────────────────
          if (selected.type === "grid" && selectedSubCell?.objectId === selected.id
              && selectedSubCell.path.length > 0) {
            const cells = (selected.grid_cells ?? []) as GridCell[];
            const cellDef = cells.find(
              (c) => c.row === selectedSubCell.row && c.col === selectedSubCell.col,
            );
            // Walk the path through cellDef.sub to find the entry the user
            // clicked. Bail to the regular cell branch if the path is no
            // longer valid (e.g., the user unsplit while it was selected).
            const path = selectedSubCell.path;
            const entry = resolveSubCellEntry(cellDef, path);
            const parentSub = resolveParentSubGrid(cellDef, path);
            if (cellDef && entry !== null && parentSub) {
              const gridLabel = selected.name?.trim() || `${t("shell.griglia")}·${selected.id.slice(-4)}`;
              const isSplit = !!entry.sub;
              const pathLabel = path.map((s) => s.toUpperCase()).join("→");
              const updateSub = (patch: Partial<typeof entry>) =>
                updateSubCellAt(currentPageId, selected.id,
                  selectedSubCell.row, selectedSubCell.col, path, patch);
              const child = entry.child;
              return (
                <>
                  <PanelBreadcrumb
                    parts={[
                      { label: gridLabel, onClick: () => { setSelectedCell(null); setSelectedSubCell(null); } },
                      { label: `R${selectedSubCell.row + 1} C${selectedSubCell.col + 1}`, onClick: () => setSelectedSubCell(null) },
                      `slot ${pathLabel}`,
                    ]}
                  />
                  <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginBottom: 6 }}>
                    Sub-cella interna ({parentSub.orientation === "rows" ? "alto/basso" : "sinistra/destra"}).
                  </div>
                  <CellStructureActions
                    isMerged={false}
                    isSplit={isSplit}
                    onUnmerge={() => {}}
                    onSplitRows={() => splitCell(currentPageId, selected.id,
                      selectedSubCell.row, selectedSubCell.col, "rows", path)}
                    onSplitCols={() => splitCell(currentPageId, selected.id,
                      selectedSubCell.row, selectedSubCell.col, "cols", path)}
                    onJoinSplit={() => joinSplitCell(currentPageId, selected.id,
                      selectedSubCell.row, selectedSubCell.col, path)}
                  />
                  <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", alignItems: "center", gap: 6, marginBottom: 8 }}>
                    {t("shell.coloreSfondo")}
                    <SelettoreColore value={estraiHex(entry.bg_color) ?? "#1e293b" /* fixed-colour */}
                      onColore={(e) => updateSub({ bg_color: e })}
                      style={{ width: 28, height: 22, border: "1px solid var(--brand-surface-2, #334155)", background: "transparent", cursor: "pointer" }} />
                    {entry.bg_color && (
                      <button onClick={() => updateSub({ bg_color: undefined })}
                        style={{ background: "transparent", border: "1px solid var(--brand-surface-2, #334155)", color: "var(--brand-text-muted, #94a3b8)", borderRadius: 4, padding: "1px 8px", fontSize: 10, cursor: "pointer" }}>
                        reset
                      </button>
                    )}
                  </label>
                  <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", alignItems: "center", gap: 6, marginBottom: 8 }}>
                    {t("shell.coloreBordo")}
                    <SelettoreColore value={estraiHex(entry.border_color) ?? "#64748b" /* fixed-colour */}
                      onColore={(e) => updateSub({ border_color: e })}
                      style={{ width: 28, height: 22, border: "1px solid var(--brand-surface-2, #334155)", background: "transparent", cursor: "pointer" }} />
                    {entry.border_color && (
                      <button onClick={() => updateSub({ border_color: undefined })}
                        style={{ background: "transparent", border: "1px solid var(--brand-surface-2, #334155)", color: "var(--brand-text-muted, #94a3b8)", borderRadius: 4, padding: "1px 8px", fontSize: 10, cursor: "pointer" }}>
                        reset
                      </button>
                    )}
                  </label>
                  {isSplit ? (
                    <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", marginTop: 8 }}>
                      {t("shell.thisSubCellIsNow")}
                    </div>
                  ) : child ? (
                    <ObjectProps
                      obj={child}
                      pages={otherPages}
                      functions={functions}
                      onChange={(patch) => updateSub({ child: { ...child, ...patch } })}
                      onDelete={() => updateSub({ child: undefined })}
                    />
                  ) : (
                    <SubCellAddChild
                      onAdd={(type) => updateSub({ child: makeDefaultChild(type) })}
                    />
                  )}
                </>
              );
            }
          }

          // ── Child sub-selected ──────────────────────────────────────────
          if (selected.type === "grid" && selectedCellChild?.objectId === selected.id) {
            const cells = (selected.grid_cells ?? []) as GridCell[];
            const cellDef = cells.find(
              (c) => c.row === selectedCellChild.row && c.col === selectedCellChild.col,
            );
            const child = cellDef?.child;
            if (child) {
              const gridLabel = selected.name?.trim() || `${t("shell.griglia")}·${selected.id.slice(-4)}`;
              const childLabel = child.name?.trim() || child.type;
              return (
                <>
                  <PanelBreadcrumb
                    parts={[
                      { label: gridLabel, onClick: () => { setSelectedCell(null); setSelectedCellChild(null); } },
                      { label: `R${selectedCellChild.row + 1} C${selectedCellChild.col + 1}`, onClick: () => setSelectedCellChild(null) },
                      childLabel,
                    ]}
                  />
                  <ObjectProps
                    obj={child}
                    pages={otherPages}
                    functions={functions}
                    onChange={(patch) =>
                      updateGridCell(currentPageId, selected.id, {
                        ...cellDef!,
                        child: { ...child, ...patch },
                      })
                    }
                    onDelete={() =>
                      updateGridCell(currentPageId, selected.id, { ...cellDef!, child: undefined })
                    }
                  />
                </>
              );
            }
          }

          // ── Cell range selected (multi-cell, for merge) ────────────────
          if (selected.type === "grid" && selectedCellRange?.objectId === selected.id) {
            const { r1, c1, r2, c2 } = selectedCellRange;
            const rows = r2 - r1 + 1;
            const cols = c2 - c1 + 1;
            const gridLabel = selected.name?.trim() || `${t("shell.griglia")}·${selected.id.slice(-4)}`;
            return (
              <>
                <PanelBreadcrumb
                  parts={[
                    { label: gridLabel, onClick: () => setSelectedCellRange(null) },
                    t("shell.celleSelezionate", { rows, cols, r1: r1 + 1, r2: r2 + 1, c1: c1 + 1, c2: c2 + 1 }),
                  ]}
                />
                <CellRangeMergeActions
                  onMerge={() => {
                    const err = mergeCellRange(currentPageId, selected.id, r1, c1, r2, c2);
                    if (err) void avviso({ testo: t(err.key, err.args), livello: "errore" });
                  }}
                  onCancel={() => setSelectedCellRange(null)}
                />
              </>
            );
          }

          // ── Cell selected (no child sub-selected) ──────────────────────
          if (selected.type === "grid" && selectedCell?.objectId === selected.id) {
            const cells = (selected.grid_cells ?? []) as GridCell[];
            const cellDef = cells.find(
              (c) => c.row === selectedCell.row && c.col === selectedCell.col,
            ) ?? { row: selectedCell.row, col: selectedCell.col };
            const gridLabel = selected.name?.trim() || `${t("shell.griglia")}·${selected.id.slice(-4)}`;
            const isMerged = (cellDef.rowspan ?? 1) > 1 || (cellDef.colspan ?? 1) > 1;
            const isSplit = !!cellDef.sub;
            return (
              <>
                <PanelBreadcrumb
                  parts={[
                    { label: gridLabel, onClick: () => setSelectedCell(null) },
                    `R${selectedCell.row + 1} C${selectedCell.col + 1}`,
                  ]}
                />
                <CellStructureActions
                  isMerged={isMerged}
                  isSplit={isSplit}
                  onUnmerge={() => unmergeCell(currentPageId, selected.id, selectedCell.row, selectedCell.col)}
                  onSplitRows={() => splitCell(currentPageId, selected.id, selectedCell.row, selectedCell.col, "rows")}
                  onSplitCols={() => splitCell(currentPageId, selected.id, selectedCell.row, selectedCell.col, "cols")}
                  onJoinSplit={() => joinSplitCell(currentPageId, selected.id, selectedCell.row, selectedCell.col)}
                />
                <GridCellEditor
                  cell={cellDef}
                  functions={functions}
                  onChange={(patch) =>
                    updateGridCell(currentPageId, selected.id, { ...cellDef, ...patch })
                  }
                />
              </>
            );
          }

          // ── Regular object (or grid with no cell selected) ─────────────
          return (
            <>
              <ObjectProps
                ordineLivelli={<ZOrderBar id={selected.id} objectCount={objects.length} onReorder={reorderObject} />}
                obj={selected}
                pages={otherPages}
                functions={functions}
                onChange={(patch, opts) => updateObject(selected.id, patch, opts)}
                onDelete={() => deleteObject(selected.id)}
              />
            </>
          );
        })() : (
          <>
            <PageProps
              name={currentPage?.name ?? ""}
              background={currentPage?.background ?? SFONDO_PREDEFINITO}
              background_dark={currentPage?.background_dark}
              background_tag={currentPage?.background_tag}
              sfondo_immagine={currentPage?.sfondo_immagine}
              width={currentPage?.width}
              height={currentPage?.height}
              auto_rotate_skip={currentPage?.auto_rotate_skip}
              phone={currentPage?.phone}
              zones={currentPage?.zones}
              locked={currentPage?.locked}
              sizeMode={paginaBoot || paginaFaceplate ? "fixed" : effectiveSizeMode(project?.page_layout)}
              boot={paginaBoot}
              // Un faceplate, come una cornice, ha solo nome e misura: il resto
              // della pagina non si salva in `faceplates/`.
              cornice={eCornice(currentPage) || paginaFaceplate}
              pageId={currentPageId}
              offPageCount={(currentPage?.objects ?? []).filter(
                (o) => isOffPage(o, currentPage?.width, currentPage?.height)).length}
              onChange={(patch) => eCornice(currentPage) || paginaFaceplate
                ? useAppStore.getState().updatePageProps(currentPageId, patch)
                : aggiornaPagina(currentPageId, patch)}
              segueIlPredefinito={!!currentPage && seguePredefinito(currentPage, project?.page_layout)}
              formatoPredefinito={project?.page_layout?.default_width && project?.page_layout?.default_height
                ? `${project.page_layout.default_width}×${project.page_layout.default_height}` : undefined}
            />
            {currentPage && !currentPage.kind && (
              <CollapsibleSection title={t("props.sezioneFinestra")} storageKey="finestra" gruppo="finestra">
                <ProprietaFinestra pagina={currentPage} />
              </CollapsibleSection>
            )}
            {currentPage && !currentPage.kind && !currentPage.finestra && (
              <CollapsibleSection title={t("props.sezioneCornice")} storageKey="cornice" gruppo="cornice">
                <SceltaCornice pagina={currentPage} />
              </CollapsibleSection>
            )}
            {currentPage && eCornice(currentPage) && (
              <CollapsibleSection title={t("props.sezioneFasce")} storageKey="fasce" gruppo="cornice">
                <ProprietaFasce pagina={currentPage} />
              </CollapsibleSection>
            )}
            {currentPage && paginaFaceplate && (
              <CollapsibleSection title={t("props.sezioneFaceplate")} storageKey="faceplate" gruppo="faceplate">
                <ProprietaFaceplate pagina={currentPage} />
              </CollapsibleSection>
            )}
          </>
        )}
      </PannelloDestro>
      </div>
      )}
      {helpOpen && <ShortcutHelp onClose={() => setHelpOpen(false)} />}
      </div>
    </div>
  );
}

// ── Keyboard shortcut help overlay ───────────────────────────────────────────

// I gesti fissi, che non sono combinazioni e non si cambiano. Le combinazioni
// vengono dal registro (`scorciatoie/registro.ts`, 18-10-2026), con quelle in
// uso: la guida non può più dire una cosa e la tastiera farne un'altra.
const GESTI_FISSI = [
  ["shortcut.navCanvas", ""],
  ["shortcut.gesto.ctrlRotella", "shortcut.zoomCursor"],
  ["shortcut.gesto.rotella", "shortcut.panV"],
  ["shortcut.gesto.shiftRotella", "shortcut.panH"],
  ["shortcut.gesto.clickMedio", "shortcut.panFree"],
  ["Ctrl+0",            "shortcut.zoomReset"],
  ["Ctrl+Shift+0",      "shortcut.zoomFit"],
  ["shortcut.selection", ""],
  ["Click",             "shortcut.selectObj"],
  ["Shift+click",       "shortcut.toggleSel"],
  ["shortcut.gesto.dragSfondo", "shortcut.rubberBand"],
  ["shortcut.gesto.frecce", "shortcut.move1px"],
  ["shortcut.gesto.shiftFrecce", "shortcut.moveGrid"],
  ["shortcut.gesto.shiftAngolo", "shortcut.resizeAspect"],
];


function ShortcutHelp({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <div
      style={{
        position: "fixed", inset: 0, zIndex: 9999,
        background: "rgba(0,0,0,0.6)", display: "flex",
        alignItems: "center", justifyContent: "center",
      }}
      onClick={onClose}
    >
      <div
        style={{
          background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 8,
          padding: "20px 28px", minWidth: 400, maxHeight: "80vh", overflowY: "auto",
          boxShadow: "0 8px 32px rgba(0,0,0,0.6)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16 }}>
          <span style={{ fontSize: 14, fontWeight: 600, color: "var(--brand-text, #e2e8f0)" }}>{t("shortcut.title")}</span>
          <button
            onClick={onClose}
            style={{ background: "none", border: "none", color: "var(--brand-text-subtle, #64748b)", cursor: "pointer", fontSize: 16, lineHeight: 1 }}
          >×</button>
        </div>
        <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 12 }}>
          <tbody>
            {[...GESTI_FISSI, ...righeDalRegistro()].map(([key, desc]) =>
              desc === "" ? (
                <tr key={key}>
                  <td colSpan={2} style={{ color: "var(--brand-text-subtle, #94a3b8)", fontWeight: 700, fontSize: 10,
                    letterSpacing: 0.5, textTransform: "uppercase", paddingTop: 10, paddingBottom: 4 }}>
                    {t(key)}
                  </td>
                </tr>
              ) : (
                <tr key={key} style={{ borderBottom: "1px solid var(--brand-surface, #1e293b)" }}>
                  <td style={{ padding: "5px 12px 5px 0", color: "var(--brand-text-muted, #94a3b8)", fontFamily: FONT_IDE_MONO,
                    whiteSpace: "nowrap", minWidth: 160 }}>
                    {key.startsWith("shortcut.gesto.") ? t(key) : key}
                  </td>
                  <td style={{ padding: "5px 0", color: "var(--brand-text-2, #cbd5e1)" }}>{t(desc)}</td>
                </tr>
              )
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}

// ── Z-order bar ───────────────────────────────────────────────────────────────

function ZOrderBar({
  id,
  objectCount,
  onReorder,
}: {
  id: string;
  objectCount: number;
  onReorder: (id: string, dir: "front" | "forward" | "backward" | "back") => void;
}) {
  const { t } = useTranslation();
  if (objectCount < 2) return null;
  const btnStyle: React.CSSProperties = {
    background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", color: "var(--brand-text-muted, #94a3b8)",
    borderRadius: 3, cursor: "pointer", fontSize: 11, padding: "2px 6px",
    flex: 1, textAlign: "center" as const,
  };
  return (
    <div style={{ display: "flex", gap: 3, marginBottom: 6 }}>
      <button style={btnStyle} title={t("props.bringToFront")} onClick={() => onReorder(id, "front")}><Icona emoji="⬆⬆" nome="to-front" /></button>
      <button style={btnStyle} title={t("props.forward")} onClick={() => onReorder(id, "forward")}>↑</button>
      <button style={btnStyle} title={t("props.backward")} onClick={() => onReorder(id, "backward")}>↓</button>
      <button style={btnStyle} title={t("props.sendToBack")} onClick={() => onReorder(id, "back")}><Icona emoji="⬇⬇" nome="to-back" /></button>
    </div>
  );
}

// ── Panel breadcrumb ──────────────────────────────────────────────────────────

/** Breadcrumb chip. A plain string is non-interactive; an object with
 *  `onClick` becomes a small button that lets the user step "up" one
 *  level of the selection hierarchy (typically: child → cell → grid). */
type BreadcrumbPart = string | { label: string; onClick?: () => void };

function PanelBreadcrumb({ parts }: { parts: BreadcrumbPart[] }) {
  const { t } = useTranslation();
  return (
    <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginBottom: 6, display: "flex", alignItems: "center", gap: 4, flexWrap: "wrap" }}>
      {parts.map((p, i) => {
        const part = typeof p === "string" ? { label: p } : p;
        const isLast = i === parts.length - 1;
        const clickable = !isLast && !!part.onClick;
        return (
          <span key={i} style={{ display: "flex", alignItems: "center", gap: 4 }}>
            {i > 0 && <span style={{ color: "var(--brand-surface-2, #334155)" }}>›</span>}
            {clickable ? (
              <button
                type="button"
                onClick={part.onClick}
                title={t("props.backToLevel")}
                style={{
                  background: "transparent", border: "none", padding: 0,
                  color: "var(--brand-primary-testo, #3b82f6)", cursor: "pointer", fontSize: 10,
                  textDecoration: "underline dotted",
                  font: "inherit",
                }}
              >
                {part.label}
              </button>
            ) : (
              <span style={{ color: isLast ? "var(--brand-text-muted, #94a3b8)" : "var(--brand-border, #475569)" }}>{part.label}</span>
            )}
          </span>
        );
      })}
    </div>
  );
}

/** Compact accordion section. Open/closed state persists in localStorage
 *  per `storageKey`, so switching between selected objects doesn't reset
 *  the user's preference. Body is only rendered when open (cheap collapse
 *  for sections that contain expensive UI like color pickers or galleries). */
/** I rami del pannello proprietà, nell'ordine in cui stanno nella colonna.
 *
 *  Storia: fino all'11-09-2026 le sezioni stavano tutte in colonna; T-56 le ha
 *  divise in gruppi astratti (Oggetto, Testo, Dato, Comportamento, Resa)
 *  scelti da una barra di icone. Il 25-09-2026 la barra è sparita (R4) e i
 *  gruppi sono diventati rami — e a quel punto il maintainer ha notato che i
 *  nomi non dicevano cosa c'era dentro, e che «Parametri», la sezione che si
 *  tocca di più, stava sepolta sotto «Dato». Ora i rami dicono il contenuto,
 *  e il primo porta **il nome del tipo** e ne tiene le impostazioni proprie.
 *  Esiste solo dove il tipo ne ha (non sulle forme).
 *
 *  Dal 01-11-2026 (piano docs/archive/2026-11-01-pannello-proprieta-per-frequenza.md)
 *  i rami sono tre e seguono la **frequenza d'uso**, non la categoria tecnica:
 *  prima la funzione (collegamenti, scala, comando, accesso), poi l'aspetto,
 *  poi il comportamento. Il ramo «Dati e collegamenti» non c'è più — era quasi
 *  sempre vuoto — e un bottone «normale» non chiede più tre rami su quattro.
 *  Nome, tipo e X Y W H stanno in una striscia fissa fuori dai rami. */
export const GRUPPI_PROPRIETA = [
  { id: "funzione",      icona: "🎛", chiave: "props.gruppoFunzione" },
  { id: "aspetto",       icona: "🎨", chiave: "props.gruppoAspetto" },
  { id: "comportamento", icona: "✨", chiave: "props.gruppoComportamento" },
] as const;
export type GruppoProprieta = (typeof GRUPPI_PROPRIETA)[number]["id"];

/** I rami del pannello senza selezione (05-11-2026, maintainer: «il menù a destra
 *  per le voci di PAGES è un menù unico e ingarbugliato, non si capisce cosa è
 *  relativo alla pagina e cosa generale per il progetto»). Ogni gruppo è una
 *  voce della barra nello stile VS Code e un ramo in quello classico; le
 *  impostazioni del **progetto** non stanno più qui, ma nella finestra
 *  «Impostazioni progetto» (`apriImpostazioniProgetto`). Una pagina mostra i
 *  rami che hanno sezioni: una cornice la sua misura e le fasce, un faceplate
 *  la misura e i parametri, un'immagine di boot la misura e lo sfondo. */
export const GRUPPI_PAGINA = [
  { id: "pagina",    icona: "📄", chiave: "props.gruppoPagina" },
  { id: "sfondo",    icona: "🌄", chiave: "props.gruppoSfondo" },
  { id: "finestra",  icona: "🪟", chiave: "props.gruppoFinestra" },
  { id: "cornice",   icona: "🖼", chiave: "props.gruppoCornice" },
  { id: "faceplate", icona: "🧩", chiave: "props.gruppoFaceplate" },
] as const;
export type GruppoPagina = (typeof GRUPPI_PAGINA)[number]["id"];
/** Un ramo del pannello destro: di un oggetto o della pagina. */
export type GruppoPannello = GruppoProprieta | GruppoPagina;

/** I gruppi che hanno qualcosa da mostrare per questo tipo di oggetto.
 *
 *  Una scheda vuota è peggio di una scheda assente: si clicca, non succede
 *  niente, e si resta a chiedersi se sia rotta. Quindi la barra mostra cinque
 *  icone su un `text` e quattro su tutto il resto. */
export function gruppiPerTipo(_tipo: string, paginaBoot = false) {
  // Il ramo del tipo c'è per ogni oggetto dal 26-09-2026 (maintainer): anche
  // una forma ha qualcosa di suo — il tag, il raggio degli angoli, gli estremi.
  return GRUPPI_PROPRIETA
    // Su una pagina di boot non ci sono dati né interazione: solo ciò che serve
    // a disegnare un'immagine ferma (T-72).
    .filter((g) => !paginaBoot || GRUPPI_BOOT.includes(g.id));
}

/** I rami del pannello proprietà che una pagina di boot ammette. */
const GRUPPI_BOOT: readonly GruppoProprieta[] = ["funzione", "aspetto"];

/** I rami di prima del 01-11-2026, ricordati nel browser, e dove ricadono. */
const RAMI_RINOMINATI: Readonly<Record<string, GruppoProprieta>> = {
  tipo: "funzione", dati: "funzione", interazione: "comportamento",
};
/** Il ramo di oggi per un nome letto dalla memoria. */
export const ramoAttuale = (g: string) => RAMI_RINOMINATI[g] ?? g;

/** Le sezioni in cui un tipo mette le sue impostazioni (01-11-2026, fase 3 del
 *  piano 2026-11-01-pannello-proprieta-per-frequenza). Prima erano tutte in
 *  «Parametri» (T-56, sezione canonica 6): sullo slider trentacinque campi in
 *  fila, con colori e comportamento mescolati al dato. L'ordine nella colonna
 *  lo dà `ORDINE_SEZIONI`. */
export const SEZIONI_TIPO = [
  { chiave: "scala",     titolo: "props.sezioneScala",      gruppo: "funzione" },
  { chiave: "testo",     titolo: "props.sectionText",       gruppo: "funzione" },
  { chiave: "stati",     titolo: "props.sezioneStati",      gruppo: "funzione" },
  { chiave: "comando",   titolo: "props.sezioneComando",    gruppo: "funzione" },
  { chiave: "serie",     titolo: "props.sezioneSerie",      gruppo: "funzione" },
  { chiave: "filtro",    titolo: "props.sezioneFiltro",     gruppo: "funzione" },
  { chiave: "parametri", titolo: "props.sectionParameters", gruppo: "funzione" },
  { chiave: "colori",    titolo: "props.sezioneColori",     gruppo: "aspetto" },
  { chiave: "stile",     titolo: "props.sezioneStile",      gruppo: "aspetto" },
] as const satisfies readonly { chiave: string; titolo: string; gruppo: GruppoProprieta }[];
export type SezioneTipo = (typeof SEZIONI_TIPO)[number]["chiave"];

/** Il ramo che più caratterizza un tipo: dal 26-09-2026 ogni tipo ha il suo. */
export function gruppoAffine(_tipo: string): GruppoProprieta {
  return "funzione";
}

/** Le sezioni che su una pagina di boot non hanno senso anche se il loro ramo
 *  c'è: il dato (tag) sta nel ramo della funzione, ma un'immagine d'avvio non ha
 *  dati. Dal 01-11-2026 ci stanno anche qualità, binding e accesso, e valgono lo stesso. */
const SEZIONI_NON_BOOT: readonly string[] = ["collegamenti", "quality", "security"];

/** L'ordine delle sezioni canoniche dentro il loro ramo (R4, 25-09-2026). Una
 *  tabella e non l'ordine di disegno: una sezione che si ridisegna da sola non
 *  deve cambiare posto. Una chiave che manca qui va in fondo al suo ramo. */
export const ORDINE_SEZIONI: readonly string[] = [
  "collegamenti", "quality",                                // la funzione: prima i tag
  "filtro", "parametri", "scala", "testo", "stati", "comando", "serie", "security",
  "colori", "stile", "forma", "aspetto", "layer", "transform", // l'aspetto
  "events", "lampeggio", "motion",                          // il comportamento
  // La pagina senza selezione (05-11-2026), ognuna nel suo ramo.
  "nome", "misura", "navigazione", "boot", "sfondoColori", "sfondoImmagine", "finestra", "cornice", "fasce", "faceplate",
];

/** Il ramo aperto davvero (26-09-2026, dalle sezioni ai rami): l'ultimo
 *  scelto, se l'oggetto ce l'ha; altrimenti il ramo del tipo; altrimenti il
 *  primo che c'è. `null` solo se l'utente ha chiuso tutto su questo oggetto.
 *
 *  È la regola del 25-09-2026 — «se sono in una sezione e cambio oggetto, nel
 *  momento in cui la stessa sezione è presente, mantieni quella attiva» —
 *  spostata dalla sezione al ramo. */
export function ramoEffettivo(
  scelto: string | null,
  presenti: readonly string[],
  tipo: string,
  tuttoChiuso = false,
): string | null {
  if (tuttoChiuso || presenti.length === 0) return null;
  if (scelto && presenti.includes(scelto)) return scelto;
  const affine = gruppoAffine(tipo);
  return presenti.includes(affine) ? affine : presenti[0];
}

/** Lo stato della colonna di sezioni, fornito da `PannelloDestro`. Assente
 *  (null) fuori da un oggetto singolo: lì ogni sezione si apre e chiude da sé. */
interface StatoFisarmonica {
  /** I rami aperti: quello scelto più gli appuntati. Le sezioni di un ramo
   *  chiuso non si disegnano; quelle di un ramo aperto sono sottotitoli. */
  ramiAperti: ReadonlySet<string>;
  /** I gruppi che valgono per il tipo mostrato: una sezione di un gruppo che non
   *  c'è (Interazione su una pagina di boot) non si disegna affatto. */
  gruppiVisibili: ReadonlySet<string>;
  paginaBoot: boolean;
  /** Segna la sezione come presente e restituisce il suo `order` nella colonna. */
  registra: (chiave: string, gruppo: GruppoPannello) => number;
}
const Fisarmonica = createContext<StatoFisarmonica | null>(null);

/** Il gruppo scelto nella barra a destra. Le sezioni che dichiarano un
 *  `gruppo` diverso non si disegnano affatto — non sono nascoste con il CSS:
 *  un pannello che tiene in vita tredici sezioni per mostrarne tre paga il
 *  rendering di tutte a ogni battuta di tastiera in un campo. */
export const GruppoAttivo = createContext<GruppoPannello | "tutti">("aspetto");

/** La barra dei gruppi si vede?
 *
 *  No con più oggetti selezionati (il pannello mostra le proprietà comuni, che
 *  non hanno le sezioni canoniche) e no quando di una griglia è selezionata una
 *  cella, un intervallo o una sotto-cella: lì il pannello mostra l'editor della
 *  cella, la barra non avrebbe niente da governare, e una barra che non fa
 *  niente è peggio di una barra assente.
 *
 *  Pura ed esportata perché è una decisione, non una riga di layout: le tre
 *  condizioni sulla griglia sono le stesse dei rami del pannello, e tenerle
 *  d'accordo a mano è il modo in cui due copie divergono. */
/** Il gruppo da mostrare all'avvio, dato ciò che c'è in memoria.
 *
 *  Un valore sconosciuto — gruppo rinominato, o tolto — riporta su Oggetto
 *  invece di lasciare il pannello senza sezioni: stessa regola della vista del
 *  pannello sinistro. */
/** L'avviso «senza utenti il ruolo minimo non serve a niente» va mostrato?
 *
 *  Solo quando un ruolo minimo c'è **e** il progetto non ha utenti: senza
 *  utenti l'autenticazione inietta un Admin sintetico, quindi chiunque è Admin
 *  e il gating non nega niente a nessuno. Il gating è corretto — manca solo
 *  qualcuno che lo dica.
 *
 *  **Il segnale sono gli utenti del progetto, non il token.** Fino al
 *  14-09-2026 le due cose coincidevano: il token valeva `"no-auth"` esattamente
 *  quando il progetto era senza utenti, e questa funzione guardava lì. Quel
 *  giorno un'istanza IDE ha smesso di autenticarsi *in ogni caso* — `users.yaml`
 *  governa il dispositivo, non l'editor — e da allora `authToken === "no-auth"`
 *  nell'IDE è **sempre** vero. Con quel segnale l'avviso comparirebbe su ogni
 *  oggetto con un ruolo minimo, dicendo «il progetto non ha utenti» a chi gli
 *  utenti li ha appena definiti: il testo dell'avviso e la sua condizione
 *  direbbero due cose diverse.
 *
 *  `progettoHaUtenti` viene da `auth_required` di `GET /api/system`, che è
 *  `has_users()` sul progetto aperto — il fatto, non una deduzione. `null`
 *  significa «non ancora saputo» e **non** fa comparire niente: un avviso
 *  sbagliato è peggio di un avviso assente. */
export function avvisoRuoloMinimo(
  progettoHaUtenti: boolean | null,
  minRole: string | undefined,
): boolean {
  return !!minRole && progettoHaUtenti === false;
}


/** Il guscio del pannello destro: intestazione ferma, contenuto che scorre,
 *  barra delle icone fuori dalla zona che si ridimensiona — la stessa forma
 *  del pannello sinistro (T-56).
 *
 *  È un componente e non markup dentro `EditorShell` per una ragione precisa:
 *  **è qui che vive il `Provider` del gruppo attivo**, cioè l'unico filo che
 *  lega la barra alle sezioni. Alla prima stesura quel filo mancava, e il
 *  difetto non si vedeva da nessun test: il titolo cambiava, la barra si
 *  illuminava, e le sezioni restavano quelle del gruppo Oggetto perché il
 *  contesto non era mai stato fornito e valeva il suo default. Con un
 *  componente, il filo si può provare da solo — vedi `pannelloDestro.test.tsx`. */
export function PannelloDestro({
  larghezza, onRidimensiona, titolo, tipo, gruppiVisibili, aSezioni, chiaveOggetto, bloccato, paginaBoot = false, children,
  voceSingola = "pagina", piede,
}: {
  /** In fondo alla colonna, fuori dai rami e dal blocco della pagina bloccata:
   *  il riepilogo del progetto, che una pagina in sola lettura non tocca. */
  piede?: React.ReactNode;
  /** Disposizione «Stile VS Code», senza rami (pagina, più oggetti, cella):
   *  la voce sola della barra. */
  voceSingola?: "pagina" | "selezione";
  larghezza: number;
  onRidimensiona: (e: React.MouseEvent) => void;
  titolo: string;
  /** Il tipo dell'oggetto mostrato: decide il ramo affine. */
  tipo: string;
  /** I gruppi da mostrare come rami: dipendono dal tipo, vedi `gruppiPerTipo`. */
  gruppiVisibili: readonly { readonly id: string; readonly icona: string; readonly chiave: string }[];
  /** Un oggetto solo, con le sezioni canoniche: rami e fisarmonica. Altrimenti
   *  (pagina, più oggetti, editor di cella) le sezioni fanno da sé. */
  aSezioni: boolean;
  /** Cambia quando cambia l'oggetto mostrato: azzera l'elenco delle sezioni presenti. */
  chiaveOggetto: string;
  bloccato: boolean;
  /** Pagina di boot: le sezioni senza senso lì (il dato) non si disegnano. */
  paginaBoot?: boolean;
  children: React.ReactNode;
}) {
  const { t } = useTranslation();
  const leggi = (k: string, d: string) => { try { return localStorage.getItem(k) ?? d; } catch { return d; } };
  const scrivi = (k: string, v: string) => { try { localStorage.setItem(k, v); } catch { /* senza memoria */ } };

  // Un livello solo (26-09-2026, maintainer: «quando apro uno dei livelli
  // principali ci sono molti sotto livelli, proverei a portare tutto in un
  // solo livello»). Si aprono i **rami**: uno scelto più gli appuntati 📌; le
  // sezioni dentro un ramo sono sottotitoli, sempre visibili. Il ramo scelto
  // si ricorda per nome: chi stava su «Dati» e passa a un oggetto che li ha
  // resta su «Dati».
  // `ramoAttuale`: i nomi dei rami di prima del 01-11-2026 ricadono su quelli di oggi.
  // La pagina ha la sua memoria del ramo (`CHIAVE_RAMO_PAGINA`), gli oggetti la loro.
  const suPagina = chiaveOggetto.startsWith("pagina:");
  const chiaveRamo = suPagina ? CHIAVE_RAMO_PAGINA : CHIAVE_RAMO_DESTRA;
  const [sceltoOggetto, setSceltoOggetto] = useState<string | null>(() => ramoAttuale(leggi(CHIAVE_RAMO_DESTRA, "")) || null);
  const [sceltoPagina, setSceltoPagina] = useState<string | null>(() => leggi(CHIAVE_RAMO_PAGINA, "") || null);
  const scelto = suPagina ? sceltoPagina : sceltoOggetto;
  const setScelto = suPagina ? setSceltoPagina : setSceltoOggetto;
  const [appuntati, setAppuntati] = useState<Set<string>>(() => new Set((JSON.parse(leggi(CHIAVE_RAMI_APPUNTATI, "[]")) as string[]).map(ramoAttuale)));
  // «Ho chiuso tutto» vale per l'oggetto su cui lo si è fatto: al cambio di
  // oggetto si riapre il ramo ricordato (un pannello tutto chiuso sembra vuoto).
  const [chiusoSu, setChiusoSu] = useState<string | null>(null);

  // I rami che hanno almeno una sezione per l'oggetto mostrato: le sezioni si
  // registrano mentre si disegnano (una tabella scritta a mano ripeterebbe le
  // condizioni del JSX), e un ramo vuoto non si mostra.
  // La disposizione «Stile VS Code» (31-10-2026, piano
  // docs/archive/2026-10-31-ide-stile-vscode.md): i rami diventano le icone di
  // una barra sul bordo destro, la colonna ne mostra **uno** — niente 📌 e
  // niente «tutto chiuso» per oggetto: a chiudere è il clic sull'icona attiva,
  // che chiude la colonna intera.
  const vscode = useAppStore((s) => s.disposizioneIde) === "vscode";
  const [colonnaChiusa, setColonnaChiusa] = useState(() => leggi(CHIAVE_COLONNA_DESTRA_CHIUSA, "0") === "1");
  const chiusa = vscode && colonnaChiusa;

  const presenti = useMemo(() => new Map<string, GruppoPannello>(), [chiaveOggetto, tipo]);
  // Da capo a ogni disegno della colonna aperta: le sezioni montate si
  // registrano di nuovo nello stesso giro (il contesto cambia a ogni disegno),
  // e una sparita — «Cornice» quando la pagina diventa una finestra — non resta
  // come ramo vuoto. A colonna chiusa no: le sezioni non si disegnano, e la
  // barra vive di quello che c'era.
  if (!chiusa) presenti.clear();
  // Valgono per l'oggetto su cui sono state viste: per uno nuovo si riparte da
  // null, cioè da tutti i gruppi, finché le sue sezioni non si registrano.
  const chiaveViste = `${chiaveOggetto}|${tipo}`;
  const [viste, setViste] = useState<{ chiave: string; gruppi: ReadonlySet<string> } | null>(null);
  const conSezioni = viste?.chiave === chiaveViste ? viste.gruppi : null;
  useLayoutEffect(() => {
    // A colonna chiusa nessuna sezione si registra: ricalcolare vorrebbe dire
    // una barra senza voci, e nessun modo di riaprire la colonna (05-11-2026).
    if (chiusa) return;
    const n = new Set(presenti.values());
    if (!conSezioni || n.size !== conSezioni.size || [...n].some((g) => !conSezioni.has(g))) setViste({ chiave: chiaveViste, gruppi: n });
  });

  const visibili = gruppiVisibili.filter((g) => !conSezioni || conSezioni.has(g.id));
  const effettivo = ramoEffettivo(scelto, visibili.map((g) => g.id), tipo, !vscode && chiusoSu === chiaveOggetto);
  // «Filtra proprietà» (01-11-2026, fase 4): con un testo si aprono tutti i
  // rami, e `applicaFiltro` nasconde quello che non corrisponde. Vale per
  // l'oggetto su cui lo si è scritto.
  const [filtro, setFiltro] = useState("");
  useEffect(() => setFiltro(""), [chiaveOggetto]);
  const filtrando = aSezioni && filtro.trim() !== "";
  const ramiAperti = filtrando
    ? new Set(visibili.map((g) => g.id))
    : vscode
      ? new Set(effettivo ? [effettivo] : [])
      : new Set([...(effettivo ? [effettivo] : []), ...[...appuntati].filter((g) => visibili.some((v) => v.id === g))]);

  const indiceGruppo = new Map(gruppiVisibili.map((g, i) => [g.id, i]));
  const fisarmonica: StatoFisarmonica = {
    ramiAperti,
    gruppiVisibili: new Set(gruppiVisibili.map((g) => g.id)),
    paginaBoot,
    registra: (chiave, gruppo) => {
      presenti.set(chiave, gruppo);
      const posizione = ORDINE_SEZIONI.indexOf(chiave);
      return ((indiceGruppo.get(gruppo) ?? 9) + 1) * 100 + (posizione < 0 ? 99 : posizione + 1);
    },
  };
  const apri = (g: string) => { setScelto(g); setChiusoSu(null); scrivi(chiaveRamo, g); };
  const commutaAppunto = (g: string) => {
    const n = new Set(appuntati);
    if (n.has(g)) n.delete(g); else n.add(g);
    setAppuntati(n); scrivi(CHIAVE_RAMI_APPUNTATI, JSON.stringify([...n]));
  };
  const commutaRamo = (g: string) => {
    if (!ramiAperti.has(g)) { apri(g); return; }
    // Chiudere un ramo appuntato lo sgancia; chiudere quello scelto lascia il
    // pannello chiuso su questo oggetto.
    if (appuntati.has(g)) commutaAppunto(g);
    if (g === effettivo) setChiusoSu(chiaveOggetto);
  };

  const titoloRamo = (g: { id: string; chiave: string }) => g.id === "funzione" ? t(`editor.palette.item.${tipo}`) : t(g.chiave);
  // Una barra senza voci non si riapre: se i rami non ci sono, la voce sola.
  const aRami = aSezioni && visibili.length > 0;
  const vociBarra: VoceAttivita[] = aRami
    ? visibili.map((g) => ({ id: g.id, titolo: titoloRamo(g), spiegazione: t(`props.att.${g.id}`) }))
    : [{ id: voceSingola, titolo: t(`props.att.${voceSingola}Titolo`), spiegazione: t(`props.att.${voceSingola}`) }];
  const voceAttiva = aRami ? effettivo : voceSingola;
  // «Porta al campo» (01-11-2026): dai riepiloghi e dai 🔗 di «Collegamenti».
  // Il campo può stare in un ramo chiuso, e le sezioni di un ramo chiuso non
  // si disegnano: si apre un ramo dopo l'altro finché il campo compare.
  const contenuto = useRef<HTMLDivElement>(null);
  const [cerca, setCerca] = useState<{ campo: string; prossimo: number } | null>(null);
  useLayoutEffect(() => {
    if (!cerca) return;
    const el = [...(contenuto.current?.querySelectorAll<HTMLElement>("[data-field]") ?? [])]
      .find((e) => e.dataset.field === cerca.campo);
    if (el) {
      el.scrollIntoView?.({ block: "center", behavior: "smooth" });
      el.animate?.([{ outline: "2px solid var(--brand-primary, #3b82f6)" }, { outline: "2px solid transparent" }], { duration: 1200 });
      setCerca(null);
      return;
    }
    const ramo = visibili[cerca.prossimo];
    if (!ramo) { setCerca(null); return; }
    apri(ramo.id);
    setCerca({ ...cerca, prossimo: cerca.prossimo + 1 });
  });
  const vaiACampo = useCallback((campo: string) => setCerca({ campo, prossimo: 0 }), []);
  // Dopo ogni disegno: il filtro tocca il DOM, e React non lo sa.
  useLayoutEffect(() => { if (contenuto.current) applicaFiltro(contenuto.current, filtrando ? filtro : ""); });

  const scegliVoce = (id: string) => {
    const chiudi = id === voceAttiva && !colonnaChiusa;
    setColonnaChiusa(chiudi);
    scrivi(CHIAVE_COLONNA_DESTRA_CHIUSA, chiudi ? "1" : "0");
    if (!chiudi && aRami && visibili.some((v) => v.id === id)) apri(id);
  };
  const barra = vscode && (
    <BarraAttivita voci={vociBarra} attiva={voceAttiva} aperta={!colonnaChiusa} lato="right" onScegli={scegliVoce}
      etichetta={t("props.att.barra")} />
  );
  if (chiusa) return <aside style={{ display: "flex", flexShrink: 0 }}>{barra}</aside>;
  const titoloColonna = vscode ? (vociBarra.find((v) => v.id === voceAttiva)?.titolo ?? titolo) : titolo;

  return (
    <aside style={{
      display: "flex", flexShrink: 0, position: "relative",
      background: PANEL.background, color: PANEL.color,
      borderLeft: "1px solid var(--brand-surface-2, #334155)",
    }}>
      <div
        onMouseDown={onRidimensiona}
        title={t("editor.dragToResize")}
        style={{ position: "absolute", top: 0, left: -3, bottom: 0, width: 6, cursor: "ew-resize", zIndex: 10 }}
      />
      {/* Deve restare il fratello subito dopo la maniglia: durante il
          trascinamento `trascinaBordo` gli scrive la larghezza a mano. */}
      <div data-pannello-destro-contenuto ref={contenuto} style={{ width: larghezza, display: "flex", flexDirection: "column", overflow: "hidden" }}>
        <TitoloVista titolo={titoloColonna} />
        {aSezioni && <CampoFiltro valore={filtro} onValore={setFiltro} />}
        <div style={{ flex: 1, minHeight: 0, overflowY: "auto", display: "flex", flexDirection: "column", gap: SPAZIO.m, padding: SPAZIO.l }}>
          {/* Locked page: fieldset[disabled] natively disables every nested
              form control (inputs/selects/buttons) in one shot — no need to
              thread a `disabled` prop through every ObjectProps variant. */}
          <VaiACampo.Provider value={vaiACampo}>
          <fieldset disabled={bloccato} style={{ border: "none", margin: 0, padding: 0, display: "contents" }}>
            {aSezioni ? (
              // Una colonna sola: i rami sono le sole cose che si aprono, e le
              // loro sezioni ci si mettono sotto con `order` — sono figlie
              // dirette di questa colonna, e così ognuna si disegna una volta.
              <GruppoAttivo.Provider value="tutti">
                <Fisarmonica.Provider value={fisarmonica}>
                  {/* Stile VS Code mentre si filtra: i rami sono tutti aperti, e
                      il nome del ramo separa i loro campi. */}
                  {vscode && filtrando && visibili.map((g) => (
                    <div key={g.id} data-branch={((indiceGruppo.get(g.id) ?? 0) + 1) * 100} style={{ order: ((indiceGruppo.get(g.id) ?? 0) + 1) * 100, fontSize: TESTO.nota, fontWeight: 700,
                      textTransform: "uppercase", letterSpacing: 0.5, color: "var(--brand-text-muted, #94a3b8)", marginTop: SPAZIO.s }}>
                      {titoloRamo(g)}
                    </div>
                  ))}
                  {!vscode && gruppiVisibili.map((g, i) => {
                    if (conSezioni && !conSezioni.has(g.id)) return null;
                    const appuntato = appuntati.has(g.id);
                    return (
                      <div key={g.id} data-testid={`ramo-proprieta-${g.id}`} data-branch={(i + 1) * 100} style={{ order: (i + 1) * 100, marginTop: i ? SPAZIO.s : 0 }}>
                        <IntestazioneSezione
                          titolo={g.id === "funzione" ? t(`editor.palette.item.${tipo}`) : t(g.chiave)} icona={<Icona emoji={g.icona} nome={g.id} />}
                          aperta={ramiAperti.has(g.id)} onToggle={() => commutaRamo(g.id)} rilievo
                          azione={
                            <button
                              type="button"
                              data-testid={`pin-ramo-${g.id}`}
                              onClick={() => commutaAppunto(g.id)}
                              title={t(appuntato ? "props.sganciaRamo" : "props.appuntaRamo")}
                              aria-pressed={appuntato}
                              style={{ border: "none", background: "transparent", cursor: "pointer", fontSize: 10, padding: 0,
                                       opacity: appuntato ? 1 : 0.35, filter: appuntato ? "none" : "grayscale(1)" }}
                            ><Icona emoji="📌" /></button>
                          }
                        />
                      </div>
                    );
                  })}
                  {children}
                </Fisarmonica.Provider>
              </GruppoAttivo.Provider>
            ) : (
              // Pagina, più oggetti, editor di cella: nessun ramo, e ogni
              // sezione si apre e chiude da sé.
              <GruppoAttivo.Provider value="tutti">{children}</GruppoAttivo.Provider>
            )}
          </fieldset>
          </VaiACampo.Provider>
          {/* `order` oltre quello di ogni ramo: la colonna è un flex, e senza
              il piede finirebbe in cima. */}
          {piede && <div style={{ order: 10000 }}>{piede}</div>}
        </div>
      </div>
      {barra}
    </aside>
  );
}

/** Il Canc quando sul canvas è scelto un waypoint del percorso di movimento:
 *  toglie **quel punto** e non l'oggetto. Restituisce `true` se ha gestito lui.
 *
 *  Serve una precedenza esplicita perché con un waypoint scelto l'oggetto è
 *  selezionato anche lui — è il suo percorso — e l'handler di `EditorShell`
 *  guarda solo `selectedObjectIds`: fino a T-53 si sarebbe portato via tutto
 *  l'oggetto.
 *
 *  Esportata per il test: `cosaCancella` prova la **decisione**, questa prova
 *  il **cablaggio** — che il punto sparisca davvero dallo store e che la
 *  scelta si sciolga. Sono due cose diverse, e stamattina è passato un difetto
 *  proprio nello spazio fra le due (il `Provider` dei gruppi, mai fornito).
 */
export function cancellaWaypointScelto(): boolean {
  const st = useAppStore.getState();
  if (cosaCancella(st.waypointScelto, st.selectedObjectIds) !== "waypoint") return false;
  const w = st.waypointScelto!;
  const objects = st.pages.find((p) => p.id === st.currentPageId)?.objects ?? [];
  const obj = objects.find((o) => o.id === w.objectId);
  if (obj?.type === "pipe") {
    // A point of a pipe (05-12-2026): as «Remove the point», an end too. A
    // pipe of two points stays as it is: to remove it, delete the object.
    const edit = removePipePoint(obj, withFaceplateChildren(objects, st.faceplates, true), w.index);
    if (edit) st.updateObject(w.objectId, { points: edit.points, ...edit.patch });
    st.setWaypointScelto(null);
    return true;
  }
  if (obj?.type === "polyline") {
    // Il punto di una polilinea (26-09-2026). Sotto i due punti non si scende:
    // una polilinea di un punto non si vede e non si riprende più col mouse,
    // quindi il Canc lì non fa niente (per toglierla si cancella l'oggetto).
    const punti = puntiMovimento(obj.points);
    if (punti.length > 2) st.updateObject(w.objectId, { points: eliminaWaypoint(punti, w.index) });
    st.setWaypointScelto(null);
    return true;
  }
  const rimasti = eliminaWaypoint(puntiMovimento(obj?.motion_path), w.index);
  st.updateObject(w.objectId, { motion_path: percorsoDaSalvare(rimasti) });
  st.setWaypointScelto(null);
  return true;
}

/** Delete with a segment chosen on the canvas (05-12-2026): its two points
 *  become one, halfway, and the path stays one path (the maintainer's choice:
 *  «Unisce i due punti»). On a pipe the ends stay where they are. Returns
 *  `true` when it did the work. Like the waypoint, the segment wins over the
 *  object: with a segment chosen, the object is selected too. */
export function deleteChosenSegment(): boolean {
  const st = useAppStore.getState();
  const sg = st.segmentoScelto;
  if (!sg || !st.selectedObjectIds.includes(sg.objectId)) return false;
  const objects = st.pages.find((p) => p.id === st.currentPageId)?.objects ?? [];
  const obj = objects.find((o) => o.id === sg.objectId);
  if (obj?.type === "pipe") {
    const edit = mergePipeSegment(obj, withFaceplateChildren(objects, st.faceplates, true), sg.index);
    if (edit) st.updateObject(sg.objectId, { points: edit.points, ...edit.patch });
  } else if (obj?.type === "polyline") {
    const out = mergeSegment(puntiMovimento(obj.points), sg.index, !!obj.closed, 2);
    if (out) st.updateObject(sg.objectId, { points: out });
  } else if (obj) {
    const out = mergeSegment(puntiMovimento(obj.motion_path), sg.index, false, 1);
    if (out) st.updateObject(sg.objectId, { motion_path: percorsoDaSalvare(out) });
  }
  st.setSegmentoScelto(null);
  return true;
}

export function barraGruppiVisibile(
  selezionato: { id: string; type: string } | null,
  multi: boolean,
  celle: {
    cella?: string | null;
    intervallo?: string | null;
    sottoCella?: string | null;
    /** Bug trovato il 13-09-2026 testando F7: quando si seleziona il FIGLIO
     *  di una cella o di una sotto-cella, il pannello mostra `ObjectProps`
     *  del figlio (sezioni Identità/Aspetto/Dato comprese) — ma `cella`/
     *  `sottoCella` restano valorizzati (la selezione della cella non si
     *  cancella scendendo nel figlio), quindi senza questo campo la barra
     *  si nascondeva lo stesso: le sezioni fuori dal gruppo "comportamento"
     *  (l'ultimo scelto) sparivano senza un modo per tornarci. `figlio`
     *  vale l'id della griglia quando è **davvero** un figlio ad essere
     *  mostrato, e vince sulle altre tre condizioni. */
    figlio?: string | null;
  },
): boolean {
  if (!selezionato || multi) return false;
  if (selezionato.type !== "grid") return true;
  if (celle.figlio === selezionato.id) return true;
  return celle.cella !== selezionato.id
    && celle.intervallo !== selezionato.id
    && celle.sottoCella !== selezionato.id;
}

/** Il figlio (di una cella, o di una sotto-cella non ulteriormente divisa)
 *  che il pannello sta davvero mostrando via `ObjectProps` — `null` se si
 *  sta mostrando l'editor della cella/sotto-cella stessa (nessun figlio
 *  ancora, o una sotto-cella ancora divisa in `sub`).
 *
 *  Un'unica funzione invece di ripetere la stessa risoluzione ovunque serve
 *  (il pannello, la barra dei gruppi): due copie della stessa catena di rami
 *  sono il modo in cui sono divergute — vedi il commento sopra su `figlio`. */
export function figlioProprietaAttivo(
  selezionato: SynopticObject | null,
  selectedCellChild: { objectId: string; row: number; col: number } | null | undefined,
  selectedSubCell: { objectId: string; row: number; col: number; path: ("a" | "b")[] } | null | undefined,
): SynopticObject | null {
  if (!selezionato || selezionato.type !== "grid") return null;
  const cells = (selezionato.grid_cells ?? []) as GridCell[];
  if (selectedSubCell?.objectId === selezionato.id) {
    const cellDef = cells.find(
      (c) => c.row === selectedSubCell.row && c.col === selectedSubCell.col,
    );
    const entry = resolveSubCellEntry(cellDef, selectedSubCell.path);
    return entry && !entry.sub && entry.child ? entry.child : null;
  }
  if (selectedCellChild?.objectId === selezionato.id) {
    const cellDef = cells.find(
      (c) => c.row === selectedCellChild.row && c.col === selectedCellChild.col,
    );
    return cellDef?.child ?? null;
  }
  return null;
}

/** Il tipo dell'oggetto di cui si stanno mostrando le proprietà, per le
 *  sezioni che vogliono ricordarsi aperte **per tipo** (T-56 passo 3): chi
 *  lavora sui trend tiene aperte Tracce e Dato senza riaprirle ogni volta che
 *  seleziona un trend, e senza che quella scelta valga anche per i rect.
 *
 *  Vuoto fuori da `ObjectProps` — `PageProps`, l'editor di cella e gli altri
 *  usano `CollapsibleSection` con una memoria sola, che lì è quella giusta:
 *  non dipende da un tipo. */
const TipoOggetto = createContext<string>("");

/** «Area anchor» (16-12-2026): the edges of the free area of the frame that
 *  the object follows when the frame changes. Only on a page that has a
 *  frame. The one place that writes `area_anchor`, with the magnet of the
 *  canvas. The default (top left) is not written in the file. */
function AreaAnchorSection({ obj, onChange }: { obj: SynopticObject; onChange: (patch: Partial<SynopticObject>) => void }) {
  const { t } = useTranslation();
  const hasFrame = useAppStore((st) => {
    const pg = st.pages.find((x) => x.id === st.currentPageId);
    return !!pg && corniceDellaPagina(pg, st.project?.page_layout?.cornice_predefinita) !== null;
  });
  if (!hasFrame) return null;
  const edges = anchorEdges(obj);
  const toggle = (e: AreaEdge) => {
    const next = AREA_EDGES.filter((x) => (x === e ? !edges.includes(x) : edges.includes(x)));
    const isDefault = next.length === 0 || (next.length === DEFAULT_ANCHOR.length && DEFAULT_ANCHOR.every((x) => next.includes(x)));
    onChange({ area_anchor: isDefault ? undefined : next });
  };
  const box = (e: AreaEdge) => (
    <label key={e} style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)" }}>
      <input type="checkbox" data-testid={`area-anchor-${e}`} checked={edges.includes(e)} onChange={() => toggle(e)}
        style={{ accentColor: "var(--brand-primary, #3b82f6)" }} />
      {t(`props.areaAnchor.${e}`)}
    </label>
  );
  return (
    <CollapsibleSection title={t("props.areaAnchor.title")} storageKey="areaAnchor" gruppo="aspetto" defaultOpen={false}
      alias={t("props.areaAnchor.alias")}>
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 4 }}>{AREA_EDGES.map(box)}</div>
      <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "4px 0" }}>{t("props.areaAnchor.note")}</p>
    </CollapsibleSection>
  );
}

function CollapsibleSection({
  title, storageKey, defaultOpen = true, headerExtra, hint, gruppo, alias, children,
}: {
  title: string;
  /** Altre parole con cui il filtro delle proprietà trova la sezione: chi cerca
   *  «tag» vuole Collegamenti, che non lo scrive. */
  alias?: string;
  storageKey?: string;
  /** Aperta alla prima apertura, finché l'utente non la chiude (la memoria per
   *  tipo resta). Dal 21-09-2026 il default è **aperta**: da quando le sezioni
   *  stanno divise per gruppo (T-56) ce ne sono 2-3 per scheda, e tenerle
   *  chiuse costava un clic per ogni proprietà (richiesta del maintainer).
   *  Prima erano chiuse tranne quattro. */
  defaultOpen?: boolean;
  /** Gruppo della barra a destra in cui questa sezione compare. Assente = la
   *  sezione non appartiene a nessun gruppo e si vede sempre: è il caso delle
   *  sotto-sezioni (la tubazione) — stanno dentro «Parametri» e la seguono —
   *  e di `CollapsibleSection` usata fuori da `ObjectProps`. */
  gruppo?: GruppoPannello;
  /** Right-aligned slot next to the title (e.g. count badge "(2)"). */
  headerExtra?: React.ReactNode;
  /** Shown italic below the header when the section is collapsed. Use to
   *  signal "section visible but currently not applicable", e.g. "Imposta
   *  un tag per personalizzare i colori". */
  hint?: string;
  children: React.ReactNode;
}) {
  // La chiave passa sotto il prefisso unico `hmi.pannelli.` (T-56 passo 1);
  // `migraMemorieVecchie()` sposta una volta sola quelle scritte prima, così
  // chi aveva già disposto le sue sezioni non se le ritrova tutte richiuse.
  // La memoria è per tipo dentro `ObjectProps`, globale fuori. Chi aveva
  // disposto le sue sezioni prima dell'11-09-2026 riparte dai default: una
  // preferenza globale non può dire cosa volesse per **ciascun** tipo, e
  // inventarselo sarebbe peggio che ricominciare.
  const gruppoAttivo = useContext(GruppoAttivo);
  const fis = useContext(Fisarmonica);
  const tipo = useContext(TipoOggetto);
  const chiave = storageKey ? (tipo ? `props.${tipo}.${storageKey}` : `props.${storageKey}`) : undefined;
  const [open, toggle] = useSezioneAperta(chiave, defaultOpen);
  // Dopo gli hook, mai prima: un `return` che li salta li fa scorrere di
  // posizione al render successivo, ed è il modo classico di rompere React.
  if (gruppo && gruppoAttivo !== "tutti" && gruppo !== gruppoAttivo) return null;
  // R4 (25-09-2026): nella colonna a sezioni una sola è aperta, più quelle
  // appuntate; le sotto-sezioni (senza gruppo) restano libere.
  if (fis && gruppo && !fis.gruppiVisibili.has(gruppo)) return null;
  if (fis && fis.paginaBoot && storageKey && SEZIONI_NON_BOOT.includes(storageKey)) return null;
  const inFisarmonica = !!fis && !!gruppo && !!storageKey;
  if (inFisarmonica) {
    // Dentro un ramo la sezione è un **sottotitolo**, non un livello da aprire
    // (26-09-2026). Si registra anche quando il ramo è chiuso: è così che il
    // pannello sa quali rami hanno qualcosa da mostrare.
    const ordine = fis.registra(storageKey!, gruppo!);
    if (!fis.ramiAperti.has(gruppo!)) return null;
    return (
      <div data-testid={`sezione-${storageKey}`} data-section={storageKey} style={{ order: ordine, paddingLeft: 4 }}>
        <div data-alias={alias} style={{
          display: "flex", alignItems: "center", gap: 6, marginTop: SPAZIO.s, marginBottom: 2,
          fontSize: TESTO.nota, color: "var(--brand-text-subtle, #94a3b8)", fontWeight: 700, letterSpacing: 0.5, textTransform: "uppercase",
        }}>
          <span style={{ flex: 1 }}>{title}</span>
          {headerExtra}
        </div>
        <div style={{ paddingBottom: 4 }}>{children}</div>
      </div>
    );
  }
  const aperta = open;
  const commuta = toggle;
  const azione = headerExtra;
  const ordine = undefined;
  return (
    <div style={{ borderTop: "1px solid var(--brand-surface, #1e293b)", paddingTop: 4, marginTop: 4, order: ordine }}>
      <IntestazioneSezione titolo={title} aperta={aperta} onToggle={commuta} azione={azione} />
      {!aperta && hint && (
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", fontStyle: "italic", margin: "0 0 4px 16px" }}>
          {hint}
        </div>
      )}
      {aperta && <div style={{ paddingLeft: 4, paddingBottom: 4 }}>{children}</div>}
    </div>
  );
}

/** Walk `cell.sub.a|b.sub.a|b...` along `path` and return the leaf entry.
 *  Returns an empty entry `{}` for slots that exist in the structure but
 *  haven't been materialised yet (just split, no content added) — the
 *  panel needs to treat them as editable. Returns null only when the
 *  path itself is no longer valid (cell un-split, etc.). */
function resolveSubCellEntry(cell: GridCell | undefined, path: ("a" | "b")[]): SubCellEntry | null {
  if (!cell || path.length === 0) return null;
  let sub: SubGrid | undefined = cell.sub;
  let entry: SubCellEntry | undefined;
  for (const slot of path) {
    if (!sub) return null;
    entry = sub[slot];
    sub = entry?.sub;
  }
  return entry ?? {};
}

/** Return the `SubGrid` that owns the slot addressed by `path`. For path
 *  length 1, that's `cell.sub`; for deeper paths, the parent SubGrid is
 *  reached by walking path[0..-2]. Returns null if the path is broken. */
function resolveParentSubGrid(cell: GridCell | undefined, path: ("a" | "b")[]): SubGrid | null {
  if (!cell || path.length === 0) return null;
  let sub: SubGrid | undefined = cell.sub;
  for (let i = 0; i < path.length - 1; i++) {
    if (!sub) return null;
    sub = sub[path[i]]?.sub;
  }
  return sub ?? null;
}

// ── Cell range / structure action toolbars ────────────────────────────────────

const ACT_BTN: React.CSSProperties = {
  background: "var(--brand-surface, #1e293b)", border: "1px solid var(--brand-surface-2, #334155)", color: "var(--brand-text, #e2e8f0)",
  padding: "4px 10px", borderRadius: 4, cursor: "pointer", fontSize: 11,
};

export function CellRangeMergeActions({ onMerge, onCancel }: {
  onMerge: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div style={{ display: "flex", gap: 6, marginBottom: 12 }}>
      {/* On the accent the text is the one computed for it; the colourful
          style keeps the text of `ACT_BTN` (the fallback). */}
      <button onClick={onMerge} style={{
        ...ACT_BTN, background: "var(--hmi-accent, #0f766e)", borderColor: "var(--hmi-select-border, #14b8a6)",
        color: "var(--hmi-on-accent, var(--brand-text, #e2e8f0))",
      }}>
        {t("shell.unisciCelle")}
      </button>
      <button onClick={onCancel} style={ACT_BTN}>
        {t("shell.clearSelection")}
      </button>
    </div>
  );
}

function SubCellAddChild({ onAdd }: { onAdd: (type: string) => void }) {
  const { t } = useTranslation();
  const [type, setType] = useState("rect");
  return (
    <div style={{ marginTop: 8 }}>
      <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4 }}>
        {t("shell.addAnObjectInThis")}
      </div>
      <div style={{ display: "flex", gap: 6 }}>
        <select
          style={{ ...INPUT, flex: 1, cursor: "pointer" }}
          value={type}
          onChange={(e) => setType(e.target.value)}
        >
          {CELL_CHILD_TYPES.map((t) => <option key={t.value} value={t.value}>{t.label}</option>)}
        </select>
        <button
          onClick={() => onAdd(type)}
          style={{ background: "var(--hmi-accent, #1d4ed8)", border: "1px solid var(--brand-primary-hover, #2563eb)", color: "var(--hmi-on-accent, #bfdbfe)", borderRadius: 4, cursor: "pointer", fontSize: 12, padding: "2px 10px", flexShrink: 0 }}
        >
          {t("shell.add")}
        </button>
      </div>
      <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "4px 0 0" }}>
        {t("shell.orCopyAnObjectFrom")}
      </p>
    </div>
  );
}

function CellStructureActions({ isMerged, isSplit, onUnmerge, onSplitRows, onSplitCols, onJoinSplit }: {
  isMerged: boolean;
  isSplit: boolean;
  onUnmerge: () => void;
  onSplitRows: () => void;
  onSplitCols: () => void;
  onJoinSplit: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div style={{ display: "flex", gap: 6, marginBottom: 12, flexWrap: "wrap" }}>
      {isMerged && (
        <button onClick={onUnmerge} style={ACT_BTN}>
          {t("shell.unmerge")}
        </button>
      )}
      {!isMerged && !isSplit && (
        <>
          <button onClick={onSplitRows} style={ACT_BTN} title={t("props.splitV")}>
            {t("shell.dividiOrizz")}
          </button>
          <button onClick={onSplitCols} style={ACT_BTN} title={t("props.splitH")}>
            {t("shell.dividiVert")}
          </button>
        </>
      )}
      {isSplit && (
        <button onClick={onJoinSplit} style={ACT_BTN}>
          {t("shell.removeSplit")}
        </button>
      )}
    </div>
  );
}

// ── Page properties (shown when nothing selected) ─────────────────────────────

export function PageProps({
  name,
  background,
  background_dark,
  background_tag,
  sfondo_immagine,
  width,
  height,
  auto_rotate_skip,
  phone,
  zones,
  locked,
  sizeMode,
  boot = false,
  cornice = false,
  pageId,
  segueIlPredefinito = false,
  formatoPredefinito,
  offPageCount,
  onChange,
}: {
  /** Pagina di boot (T-72): risoluzione sempre editabile, un solo sfondo, niente
   *  zone né rotazione, e l'interruttore «abilitata». */
  boot?: boolean;
  /** Cornice aperta sul canvas (15-10-2026): solo nome e misure, il resto non
   *  si salva in `cornici/` e non avrebbe effetto. */
  cornice?: boolean;
  pageId?: string;
  /** Le misure della pagina coincidono con il predefinito di progetto. */
  segueIlPredefinito?: boolean;
  formatoPredefinito?: string;
  name: string;
  background: string;
  background_dark?: string;
  background_tag?: string;
  sfondo_immagine?: string;
  width?: number;
  height?: number;
  auto_rotate_skip?: boolean;
  /** A page drawn for a phone (phase 2c). */
  phone?: boolean;
  zones?: string[];
  locked?: boolean;
  sizeMode: PageSizeMode;
  /** T-52 — quanti oggetti di questa pagina stanno interamente fuori dal
   *  foglio, e quindi non verranno disegnati a runtime. */
  offPageCount: number;
  onChange: (patch: Partial<{ name: string; background: string; background_dark: string | undefined; background_tag: string | undefined; sfondo_immagine: string | undefined; width: number | undefined; height: number | undefined; auto_rotate_skip: boolean | undefined; phone: boolean | undefined; zones: string[] | undefined }>) => void;
}) {
  const { t } = useTranslation();
  const ro = !!locked; // read-only when the page is locked
  // Una sezione per gruppo (05-11-2026): dentro il pannello destro ogni sezione
  // va nel suo ramo (Pagina, Sfondo); fuori, è un blocco che si apre e chiude.
  return (
    <>
      {/* Fuori dai rami: in testa a qualunque voce sia aperta, perché vale per tutte. */}
      {locked && (
        <div style={{ fontSize: 11, color: "var(--brand-warning, #f59e0b)", background: "var(--hmi-warning-bg, #451a0322)", border: "1px solid var(--hmi-warning-border, #92400e)", borderRadius: 4, padding: "4px 8px", marginBottom: 8 }}>
          {t("shell.pageLockedReadOnlyUnlock")}
        </div>
      )}
      <CollapsibleSection title={t("props.sezioneNome")} storageKey="nome" gruppo="pagina">
      <div>
        <div style={LABEL}>{t("shell.nome")}</div>
        <input
          type="text"
          style={INPUT}
          value={name}
          disabled={ro}
          onChange={(e) => onChange({ name: e.target.value })}
        />
      </div>
      </CollapsibleSection>
      {!cornice && (
      <CollapsibleSection title={t("props.sezioneColoriSfondo")} storageKey="sfondoColori" gruppo="sfondo">
      {!cornice && (
      <div>
        <div style={LABEL}>{t("props.backgroundLight")}</div>
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <SelettoreColore
            style={{ ...INPUT, padding: 2, height: 28, width: 44, cursor: "pointer", flex: "none" }}
            value={background}
            disabled={ro}
            onColore={(e) => onChange({ background: e })}
          />
          <input
            type="text"
            style={{ ...INPUT }}
            value={background}
            disabled={ro}
            onChange={(e) => onChange({ background: e.target.value })}
          />
        </div>
      </div>
      )}
      {!boot && !cornice && (
      <div>
        <div style={LABEL}>{t("props.backgroundDark")}</div>
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <SelettoreColore
            style={{ ...INPUT, padding: 2, height: 28, width: 44, cursor: "pointer", flex: "none" }}
            value={background_dark || background}
            disabled={ro}
            onColore={(e) => onChange({ background_dark: e })}
          />
          <input
            type="text"
            style={{ ...INPUT }}
            value={background_dark ?? ""}
            placeholder={background}
            disabled={ro}
            onChange={(e) => onChange({ background_dark: e.target.value || undefined })}
          />
        </div>
      </div>
      )}
      {!boot && !cornice && (
        <div>
          <div style={LABEL}>{t("props.backgroundTag")}</div>
          <TagInput style={INPUT} placeholder={t("props.backgroundTagPlaceholder")} value={background_tag ?? ""}
            tipoSuggerito="color" onChange={(v) => onChange({ background_tag: v || undefined })} />
          <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 2, lineHeight: 1.4 }}>
            {t("props.backgroundTagHint")}
          </div>
        </div>
      )}
      </CollapsibleSection>
      )}
      {!cornice && (
      <CollapsibleSection title={t("props.sezioneImmagineSfondo")} storageKey="sfondoImmagine" gruppo="sfondo">
      {/* Anche sulla pagina di boot (26-10-2026): il campo Rust esiste gia'
          (`synoptic.rs`), il canvas lo disegna gia' — `corniceDellaPagina` da'
          `null` sul boot, quindi lo sfondo copre tutta la pagina — e mancava
          solo il modo di impostarlo. Resta fuori la cornice, che uno sfondo
          suo non ce l'ha. L'etichetta cambia: sul boot non esiste un'«area
          attiva» fra testata e piede. */}
      {!cornice && (
        <CampoSfondoArea boot={boot} value={sfondo_immagine} disabled={ro} onChange={(v) => onChange({ sfondo_immagine: v })} />
      )}
      </CollapsibleSection>
      )}
      {boot && pageId && (
        <CollapsibleSection title={t("props.sezioneBoot")} storageKey="boot" gruppo="pagina">
          <BootEnabledToggle pageId={pageId} />
          <AnteprimaPng pageId={pageId} />
        </CollapsibleSection>
      )}
      <CollapsibleSection title={t("props.sezioneMisura")} storageKey="misura" gruppo="pagina">
      {sizeMode === "fixed" && (
        <>
          <SceltaMisura
            width={width}
            height={height}
            disabled={ro}
            chiave={pageId}
            onChange={(m) => onChange({ width: m.width, height: m.height })}
          />
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 0" }}>
            {t("shell.exactSize11No")}
          </p>
          {formatoPredefinito && segueIlPredefinito && (
            <p style={{ fontSize: 10, color: "var(--brand-primary-testo, #3b82f6)", margin: "2px 0 0" }}>
              {t("shell.followsProjectDefault", { size: formatoPredefinito })}
            </p>
          )}
        </>
      )}
      {sizeMode === "ratio" && (
        <p style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", margin: "0 0 4px" }}>
          {t("shell.dimensioneFissataDalle")} <em>{t("shell.projectPageSettings")}</em> {t("shell.dimensioneFissataResto", { w: width ?? "—", h: height ?? "—" })}
        </p>
      )}
      {sizeMode === "fluid" && (
        <p style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", margin: "0 0 4px" }}>
          {t("shell.noSizeDeclaredFluidMode")}
        </p>
      )}
      {offPageCount > 0 && (
        /* T-52 / rischio R8 — rimpicciolire una pagina disabilita in silenzio
           tutto quello che resta fuori: gli oggetti restano nel file ma non
           vengono più disegnati. È l'unico effetto di T-52 che tocca progetti
           già esistenti, e senza questa riga il progettista lo scoprirebbe
           aprendo il viewer. Un solo avviso per pagina, col numero: nessun
           rilievo per-oggetto (vedi Q39). */
        <p style={{ fontSize: 11, color: "var(--brand-warning, #f59e0b)", background: "var(--hmi-warning-bg, #451a0322)",
                    border: "1px solid var(--hmi-warning-border, #92400e)", borderRadius: 4, padding: "4px 8px", margin: "6px 0 0" }}>
          {t("shell.offPage", { count: offPageCount })}
        </p>
      )}
      </CollapsibleSection>
      {!boot && !cornice && (
      <CollapsibleSection title={t("props.sezioneNavigazione")} storageKey="navigazione" gruppo="pagina">
      <div style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 8 }}>
        <input
          type="checkbox"
          id="auto-rotate-skip"
          checked={auto_rotate_skip ?? false}
          disabled={ro}
          onChange={(e) => onChange({ auto_rotate_skip: e.target.checked || undefined })}
          style={{ cursor: "pointer" }}
        />
        <label htmlFor="auto-rotate-skip" style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
          {t("shell.escludiCiclo")}
        </label>
      </div>
      {/* The phone page (phase 2c): under 600 px the viewer opens these. */}
      <div style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 8 }} title={t("editor.phonePageNote")}>
        <input
          type="checkbox"
          id="page-phone"
          data-testid="page-phone"
          checked={phone ?? false}
          disabled={ro}
          onChange={(e) => onChange({ phone: e.target.checked || undefined })}
          style={{ cursor: "pointer" }}
        />
        <label htmlFor="page-phone" style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
          {t("editor.phonePage")}
        </label>
      </div>
      <div style={{ marginTop: 8 }}>
        <div style={LABEL}>{t("props.zonesAll")}</div>
        <input
          type="text"
          style={INPUT}
          disabled={ro}
          placeholder={t("props.zonesPlaceholder")}
          title={t("props.zonesHint")}
          value={(zones ?? []).join(", ")}
          onChange={(e) => {
            const zlist = e.target.value ? e.target.value.split(",").map((z) => z.trim()).filter(Boolean) : undefined;
            onChange({ zones: zlist });
          }}
        />
      </div>
      </CollapsibleSection>
      )}
    </>
  );
}

/** L'interruttore «Immagine di boot abilitata» del pannello di una pagina di boot:
 *  la stessa scelta del radio ⭐ nell'elenco pagine, scritta nello stesso punto. */
function BootEnabledToggle({ pageId }: { pageId: string }) {
  const { t } = useTranslation();
  const abilitata = useAppStore((s) => s.project?.page_layout?.boot_page_id === pageId);
  const [errore, setErrore] = useState<string | null>(null);
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 4, margin: "8px 0 4px" }}>
      <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
        <input
          type="checkbox"
          checked={abilitata}
          onChange={(e) => {
            setErrore(null);
            impostaBootAbilitata(e.target.checked ? pageId : undefined)
              .catch((err) => setErrore(err instanceof Error ? err.message : String(err)));
          }}
        />
        {t("shell.bootEnabled")}
      </label>
      <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" }}>{t("shell.bootEnabledHelp")}</span>
      {errore && <span style={{ fontSize: 11, color: "var(--brand-danger, #ef4444)" }}>{errore}</span>}
    </div>
  );
}

// ── Project-wide page layout settings ─────────────────────────────────────────
// Size mode (Fixed/Ratio/Fluid) + aspect ratio + home page + hide-chrome. Era
// un modale dietro un'icona ⚙ nel pannello sinistro, poi una sezione in fondo
// al pannello destro; dal 05-11-2026 sta nella finestra «Impostazioni
// progetto», insieme al motore e al formato predefinito. Si scrive subito e
// fuori dal salvataggio a batch delle pagine: lo store dichiara
// (store/index.ts) che i setter `updateProject*` sono deliberatamente non
// dirty-tracked, per non rompere il tracking pensato per `pagesRev`/`savedPagesRev`.
/** Q38 — materializza la risoluzione di riferimento sulle pagine che non
 *  hanno misure quando il progetto è in modalità «ratio».
 *
 *  Il buco che chiude: `editorFitSize()` ricadeva sul riferimento ma il canvas
 *  riceveva `currentPage.width` grezzo, quindi «adatta pagina» inquadrava
 *  1920×1080 mentre bordo, riempimento e fuori-pagina di T-52 non esistevano —
 *  il bordo c'era, semplicemente non arrivava al componente. E un ripiego solo
 *  in editor avrebbe creato una divergenza WYSIWYG: i motori runtime leggono
 *  le misure dal file. Un solo scrittore: si scrive nel file (decisione Q38).
 *
 *  Vive qui e non in App.tsx perché qui progetto e pagine sono ENTRAMBI
 *  arrivati — le due catene di caricamento sono dichiaratamente in corsa fra
 *  loro (App.tsx, commento su pickInitialPageId). Le pagine toccate marcano
 *  il progetto sporco: è una modifica vera, e la salva il maintainer col
 *  salvataggio esplicito, come per la materializzazione del pannello layout. */
function useMaterializzaRatio() {
  const project = useAppStore((s) => s.project);
  const pages = useAppStore((s) => s.pages);
  const updatePageProps = useAppStore((s) => s.updatePageProps);
  useEffect(() => {
    const layout = project?.page_layout;
    if (effectiveSizeMode(layout) !== "ratio") return;
    const ref = referenceResolutionFor(layout?.aspect_ratio);
    for (const p of paginePerNavigazione(pages)) {
      if (!p.width || !p.height) updatePageProps(p.id, { width: ref.width, height: ref.height });
    }
  }, [project?.page_layout, pages, updatePageProps]);
}



/** La riga in fondo al pannello della pagina (05-11-2026): cosa vale per tutto
 *  il progetto, in breve, e il bottone che apre la finestra per cambiarlo. Le
 *  `PUT /api/project/*` sono solo per un Admin: a chi non lo è la riga lo dice.
 *
 *  The project size is the size new pages get, and the line says so. When the open page
 *  has a different size (a page-window, a faceplate), a second line gives the page size
 *  (12-12-2026: the maintainer read «1280×800» as the size of a 1200 px page-window). */
export function RiepilogoProgetto({ boot = false, pageWidth, pageHeight }: {
  boot?: boolean; pageWidth?: number; pageHeight?: number;
}) {
  const { t } = useTranslation();
  const nomePagina = useNomePagina();
  const project = useAppStore((s) => s.project);
  const pages = useAppStore((s) => s.pages);
  const admin = useAppStore((s) => s.authRole === "Admin");
  const l = project?.page_layout;
  const motore: ProjectTargetKind = project?.target?.kind ?? "web";
  const misura = l?.default_width && l?.default_height ? `${l.default_width}×${l.default_height}` : t("shell.notSet");
  const cornice = l?.cornice_predefinita ? pages.find((p) => eCornice(p) && idCornice(p) === l.cornice_predefinita) : undefined;
  const altraMisura = !!pageWidth && !!pageHeight
    && (pageWidth !== l?.default_width || pageHeight !== l?.default_height);
  const parti = [
    t("shell.riepilogoPagineNuove", { size: misura }),
    t(motore === "web" ? "props.targetWeb" : motore === "lvgl_wayland" ? "props.targetLvglWayland" : "props.targetLvglFramebuffer"),
    cornice ? t("shell.riepilogoCornice", { nome: nomePagina(cornice.name) }) : null,
  ].filter(Boolean);
  return (
    <div data-testid="riepilogo-progetto" style={{
      marginTop: SPAZIO.m, paddingTop: SPAZIO.m, borderTop: "1px solid var(--brand-surface-2, #334155)",
      display: "flex", flexDirection: "column", gap: 6,
    }}>
      <p style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>
        {boot ? t("shell.bootPageHint") : t("shell.selectAnObjectOnThe")}
      </p>
      <div style={{ fontSize: 11, fontWeight: 700, color: "var(--brand-text-muted, #94a3b8)", letterSpacing: 0.5, textTransform: "uppercase" }}>
        {t("shell.projectSettings")}
      </div>
      <div style={{ fontSize: 12, color: "var(--brand-text-2, #cbd5e1)" }}>{parti.join(" · ")}</div>
      {altraMisura && (
        <div data-testid="riepilogo-misura-pagina" style={{ fontSize: 12, color: "var(--brand-text, #e2e8f0)" }}>
          {t("shell.riepilogoQuestaPagina", { size: `${pageWidth}×${pageHeight}` })}
        </div>
      )}
      <button type="button" data-testid="apri-impostazioni-progetto" disabled={!admin}
        onClick={() => useAppStore.getState().navigateToConfig("impostazioni")}
        style={{ alignSelf: "flex-start", background: "var(--brand-surface-2, #334155)", color: "var(--brand-text, #e2e8f0)",
          border: "1px solid var(--brand-border, #475569)", borderRadius: 4, padding: "5px 12px", fontSize: 12,
          cursor: admin ? "pointer" : "default", opacity: admin ? 1 : 0.6 }}>
        {t("shell.apriImpostazioniProgetto")}
      </button>
      {!admin && <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" }}>{t("shell.soloAdminProgetto")}</span>}
    </div>
  );
}



/** Una volta per progetto caricato: la finestra aperta da sé non deve
 *  riaprirsi mentre si chiude (il segnale si spegne dopo il salvataggio). */
let impostazioneAperta: string | null = null;

/** Apre da sé la pagina «Impostazioni progetto» su un progetto appena creato vuoto. Solo a un Admin:
 *  le `PUT /api/project/*` sono sue, e una finestra che non può salvare niente
 *  sarebbe solo d'intralcio. */
function useImpostazioneIniziale() {
  const progetto = useAppStore((s) => s.project);
  const ciSonoPagine = useAppStore((s) => s.pages.length > 0);
  const admin = useAppStore((s) => s.authRole === "Admin");
  useEffect(() => {
    const nome = progetto?.meta?.name;
    if (!progetto?.impostazione_iniziale || !admin || !ciSonoPagine || !nome || impostazioneAperta === nome) return;
    impostazioneAperta = nome;
    // Since 04-12-2026 the settings are a page, not a window: the page shows
    // the first-setup text and its «Done» while `impostazione_iniziale` is set.
    useAppStore.getState().navigateToConfig("impostazioni");
  }, [progetto, admin, ciSonoPagine]);
}


// ── Multi-selection properties (alignment toolbar) ────────────────────────────

function MultiSelectionProps({
  count,
  selectedObjects,
  mergedProps,
  mixedKeys,
  allSameType,
  pages,
  functions,
  onAlign,
  onDuplicate,
  onDelete,
  onBatchChange,
  onCreaFaceplate,
  gruppo,
  onRaggruppa,
  onSepara,
}: {
  count: number;
  selectedObjects: SynopticObject[];
  mergedProps: Partial<SynopticObject>;
  mixedKeys: Set<keyof SynopticObject>;
  allSameType: boolean;
  pages: { id: string; name: string }[];
  functions: FunctionDef[];
  onAlign: (mode: AlignMode) => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onBatchChange: (patch: Partial<SynopticObject>, opts?: ObjectEditOptions) => void;
  onCreaFaceplate: () => void;
  /** Il gruppo di cui la selezione è esattamente tutti i membri, o `null`. */
  gruppo: string | null;
  onRaggruppa: () => void;
  onSepara: (gruppo: string) => void;
}) {
  const { t } = useTranslation();
  const btn: React.CSSProperties = {
    background: "var(--brand-bg, #0f172a)",
    border: "1px solid var(--brand-surface-2, #334155)",
    borderRadius: 4,
    color: "var(--brand-text-2, #cbd5e1)",
    cursor: "pointer",
    fontSize: 13,
    padding: "6px 0",
    flex: 1,
  };
  return (
    <>
      <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", marginBottom: 4 }}>
        {t("shell.selezioneMultipla")}
      </div>
      <div style={{ fontSize: 13, color: "var(--brand-text, #e2e8f0)", marginBottom: 4 }}>
        {t("shell.oggettiSelezionati", { n: count })}
      </div>

      <SottoTitolo chiave="alignHorizontal" />
      <div style={{ display: "flex", gap: 4 }}>
        <button style={btn} title={t("props.alignLeft")}   onClick={() => onAlign("left")}>⇤</button>
        <button style={btn} title={t("props.centerH")}   onClick={() => onAlign("center-x")}>↔</button>
        <button style={btn} title={t("props.alignRight")}     onClick={() => onAlign("right")}>⇥</button>
      </div>

      <SottoTitolo chiave="alignVertical" />
      <div style={{ display: "flex", gap: 4 }}>
        <button style={btn} title={t("props.alignTop")}      onClick={() => onAlign("top")}>⤒</button>
        <button style={btn} title={t("props.centerV")}     onClick={() => onAlign("middle-y")}>↕</button>
        <button style={btn} title={t("props.alignBottom")}     onClick={() => onAlign("bottom")}>⤓</button>
      </div>

      <SottoTitolo chiave="distribute" />
      <div style={{ display: "flex", gap: 4 }}>
        <button style={btn} title={t("props.distributeH")} onClick={() => onAlign("distribute-x")}>⇔</button>
        <button style={btn} title={t("props.distributeV")}   onClick={() => onAlign("distribute-y")}>⇕</button>
      </div>

      {/* F8.1 — uniforma le dimensioni al primo oggetto selezionato. */}
      <SottoTitolo chiave="matchSize" />
      <div style={{ display: "flex", gap: 4 }}>
        <button style={btn} title={t("props.matchWidth")}  onClick={() => onAlign("match-width")}>↔=</button>
        <button style={btn} title={t("props.matchHeight")} onClick={() => onAlign("match-height")}>↕=</button>
      </div>

      <div style={{ height: 1, background: "var(--brand-surface-2, #334155)", margin: "8px 0" }} />

      <div style={{ display: "flex", gap: 4 }}>
        <button style={{ ...btn, background: "var(--hmi-select-bg, #1e3a8a)", color: "var(--hmi-select-text, #bfdbfe)" }} onClick={onDuplicate}>
          {t("leftPanel.duplica")}
        </button>
        <button style={{ ...btn, background: "var(--brand-danger-bg, #7f1d1d)", color: "var(--brand-danger-soft, #fca5a5)", borderColor: "var(--hmi-danger-border, #991b1b)" }} onClick={onDelete}>
          {t("shell.delete")}
        </button>
      </div>
      {/* P2 (25-10-2026): i faceplate sono i template d'oggetto; da qui se ne
          fa uno dagli oggetti già disegnati, e la selezione ne diventa la
          prima istanza. */}
      <button style={{ ...btn, marginTop: 4, width: "100%" }} title={t("shell.creaFaceplateHint")}
        data-testid="crea-faceplate" onClick={onCreaFaceplate}>
        {t("shell.creaFaceplate")}
      </button>
      {/* Il gruppo semplice (11-11-2026): oggetti che si selezionano e si
          spostano insieme, senza diventare un faceplate. */}
      {gruppo
        ? <button style={{ ...btn, marginTop: 4, width: "100%" }} title={t("shell.separaHint")}
            data-testid="separa-gruppo" onClick={() => onSepara(gruppo)}>{t("shell.separa")}</button>
        : <button style={{ ...btn, marginTop: 4, width: "100%" }} title={t("shell.raggruppaHint")}
            data-testid="raggruppa" onClick={onRaggruppa}>{t("shell.raggruppa")}</button>}

      <div style={{ height: 1, background: "var(--brand-surface-2, #334155)", margin: "8px 0" }} />

      <SottoTitolo chiave="panelCommon" />
      <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 6px" }}>
        {allSameType
          ? t("shell.multiStessoTipo", { tipo: selectedObjects[0].type })
          : t("shell.multiTipiDiversi")}
      </p>

      {allSameType ? (
        <ObjectProps
          obj={{ id: "__multi__", type: selectedObjects[0].type, x: 0, y: 0, ...mergedProps } as SynopticObject}
          pages={pages}
          functions={functions}
          mixedKeys={mixedKeys}
          onChange={onBatchChange}
          onDelete={onDelete}
        />
      ) : (
        <CrossTypeProps
          mergedProps={mergedProps}
          mixedKeys={mixedKeys}
          functions={functions}
          onChange={onBatchChange}
        />
      )}

      <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 8 }}>
        {t("shell.multiAiuto")}
      </p>
    </>
  );
}

// ── Cross-type properties (shown when selection has mixed types) ──────────────

/** Il titolo di un raggruppamento dentro un pannello che **non** ha sezioni
 *  pieghevoli (selezione multipla e multi-tipo).
 *
 *  Usa i nomi canonici delle sezioni di `ObjectProps` (T-56): prima questi due
 *  pannelli avevano una tassonomia tutta loro — POSIZIONE, ASPETTO, VISIBILITÀ,
 *  TAG — che nominava le stesse cose in modo diverso, scritta a mano in italiano
 *  in sette punti. */
/** M4: un simbolo vecchio in un riquadro quadrato mostra il disegno nuovo
 *  contenuto e centrato; questo pulsante porta il riquadro alle proporzioni del
 *  disegno, tenendo la larghezza. Compare solo se le proporzioni differiscono. */
function AdattaProporzioni({ obj, onChange }: { obj: SynopticObject; onChange: (patch: Partial<SynopticObject>) => void }) {
  const { t } = useTranslation();
  const { sim } = useSimboloLib(obj.symbol_id);
  const w = obj.width ?? 80;
  const h = obj.height ?? 80;
  if (!sim) return null;
  const giusta = Math.round(w * sim.viewBox[1] / sim.viewBox[0]);
  if (Math.abs(giusta - h) < 2) return null;
  return (
    <button type="button" style={{ ...INPUT, width: "100%", cursor: "pointer", marginBottom: 4 }}
      title={t("props.adattaProporzioniHint")} onClick={() => onChange({ height: giusta })}>
      {t("props.adattaProporzioni", { w, h: giusta })}
    </button>
  );
}

/** Le sovrascritture dello stile del progetto per un simbolo di libreria (Fase 4,
 *  M7). Vuoto = vale il progetto, poi il disegno: il segnaposto dice quale. */
function StileOggettoLib({ obj, onChange }: { obj: SynopticObject; onChange: (patch: Partial<SynopticObject>) => void }) {
  const { t } = useTranslation();
  const { sim, manifesto } = useSimboloLib(obj.symbol_id);
  const progetto = useStileProgetto();
  if (!sim || !manifesto) return null;
  const haLivello = sim.parts.some((p) => p.kind === "level");
  const colore = (campo: "symbol_body_color" | "symbol_content_color" | "symbol_outline_color", predef: string, etichetta: string) => (
    <div>
      <div style={LABEL}>{etichetta}</div>
      {/* Lo stesso controllo dei colori «da progetto» dello stato: vuoto = il
          colore che viene dallo stile del progetto o dal disegno, ↺ per tornarci. */}
      <CampoColore valore={obj[campo]} regola={undefined} sfondo={"#0f172a" /* fixed-colour */} daProgetto={predef}
        onChange={(v) => onChange({ [campo]: v } as Partial<SynopticObject>)} />
    </div>
  );
  const numero = (campo: "symbol_volume" | "symbol_outline_width" | "symbol_blink_ms" | "symbol_level_transition_ms", etichetta: string, predef: number, passo: number) => (
    <div>
      <div style={LABEL}>{etichetta}</div>
      <CampoNumero style={INPUT} step={passo} placeholder={`${predef} · ${t("props.colorDaProgetto")}`} value={obj[campo] ?? ""}
        onTesto={(e) => onChange({ [campo]: e.trim() === "" ? undefined : Number(e) } as Partial<SynopticObject>)} />
    </div>
  );
  const materiale = (m: string) => progetto?.materials?.[m] ?? manifesto.materials[m] ?? "#808080" /* fixed-colour */;
  return (
    <>
      <SottoTitolo chiave="stileOggetto" />
      {colore("symbol_body_color", materiale(sim.body), t("props.stileCorpo"))}
      {haLivello && colore("symbol_content_color", materiale("liquid"), t("props.stileContenuto"))}
      {numero("symbol_volume", t("props.stileVolume"), progetto?.volume ?? 100, 5)}
      {colore("symbol_outline_color", progetto?.outline_color ?? CONTORNO_DISEGNO, t("props.stileContorno"))}
      {numero("symbol_outline_width", t("props.stileSpessore"), progetto?.outline_width ?? 1, 0.1)}
      {(obj.symbol_states?.length ?? 0) > 0 && numero("symbol_blink_ms", t("props.stileLampeggio"), progetto?.blink_ms ?? 800, 50)}
      {haLivello && numero("symbol_level_transition_ms", t("props.stileLivello"), progetto?.level_transition_ms ?? 0, 50)}
    </>
  );
}

/** A part of an object that its style does not use (the needle of a gauge
 *  arc): a «+» button, that shows the part when clicked. With `shown` (the
 *  style uses it, or a field of it is in the file) the part is always there. */
function OptionalPart({ titleKey, shown, children }: { titleKey: string; shown: boolean; children: React.ReactNode }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  if (shown || open) return <><SottoTitolo chiave={titleKey} />{children}</>;
  return (
    <button type="button" title={t("props.partNotInStyle")} onClick={() => setOpen(true)}
      style={{ ...INPUT, cursor: "pointer", marginTop: SPAZIO.m, textAlign: "left", color: "var(--brand-text-subtle, #94a3b8)" }}>
      + {t(`props.${titleKey}`)}
    </button>
  );
}

function SottoTitolo({ chiave }: { chiave: string }) {
  const { t } = useTranslation();
  return (
    <div style={{
      fontSize: TESTO.nota, color: "var(--brand-text-subtle, #94a3b8)",
      marginTop: SPAZIO.m, fontWeight: 700, letterSpacing: 0.5, textTransform: "uppercase",
    }}>
      {t(`props.${chiave}`)}
    </div>
  );
}

function CrossTypeProps({
  mergedProps,
  mixedKeys,
  functions,
  onChange,
}: {
  mergedProps: Partial<SynopticObject>;
  mixedKeys: Set<keyof SynopticObject>;
  functions: FunctionDef[];
  onChange: (patch: Partial<SynopticObject>) => void;
}) {
  const { t } = useTranslation();
  const field = (label: string, content: React.ReactNode) => (
    <RigaProprieta key={label} etichetta={label}>{content}</RigaProprieta>
  );
  const isMixed = (k: keyof SynopticObject) => mixedKeys.has(k);

  const numInput = (k: keyof SynopticObject, fallback: number) => (
    <CampoNumero
      style={INPUT}
      value={isMixed(k) ? "" : (mergedProps[k] !== undefined ? (mergedProps[k] as number) : fallback)}
      placeholder={isMixed(k) ? t("props.vari") : undefined}
      onTesto={(e) => onChange({ [k]: e === "" ? undefined : Number(e) } as Partial<SynopticObject>)}
    />
  );

  /** Il valore vivo del tag, per l'anteprima del formato. Solo il suo: con
   *  tutta la mappa il pannello si ridisegnava a ogni messaggio (passo 5a). */
  const statoTag = useAppStore((st) => (mergedProps.tag ? st.tagValues[mergedProps.tag as string] : undefined));

  /** Il campo «Formato» col suo elenco (▾) e l'anteprima sul valore vero. */
  const formatInput = (placeholder?: string) => (
    <CampoFormato
      style={INPUT}
      placeholder={isMixed("format") ? t("props.vari") : placeholder}
      value={isMixed("format") ? "" : ((mergedProps.format as string) ?? "")}
      statoTag={statoTag}
      onChange={(v) => onChange({ format: v || undefined })}
    />
  );

  const tagInput = (k: keyof SynopticObject, placeholder?: string) => (
    <TagInput
      style={INPUT}
      placeholder={isMixed(k) ? t("props.vari") : placeholder}
      value={isMixed(k) ? "" : ((mergedProps[k] as string) ?? "")}
      onChange={(v) => onChange({ [k]: v } as Partial<SynopticObject>)}
    />
  );

  // Lo sfondo della pagina corrente, come lo disegna il canvas (stesso
  // default di SvgCanvas): serve a mostrare il colore effettivo dei campi
  // automatici. La prop `pages` non basta — esclude la pagina corrente.
  const sfondoPagina = useAppStore((st) => {
    const pg = st.pages.find((x) => x.id === st.currentPageId);
    return estraiHex(resolvePageBackground(pg?.background, pg?.background_dark, st.themeMode)) ?? SFONDO_PREDEFINITO;
  });
  // Selezione di tipi diversi: nessuna regola «auto» (dipenderebbe dal
  // tipo), il ripiego è quello del tipo `*` della tabella.
  const colorInput = (k: keyof SynopticObject) => (
    <CampoColore
      valore={mergedProps[k]}
      regola={{ hex: predefinito("*", k) ?? "#808080" /* fixed-colour */ }}
      sfondo={sfondoPagina}
      mixed={isMixed(k)}
      onChange={(v) => onChange({ [k]: v } as Partial<SynopticObject>)}
    />
  );

  const grid2: React.CSSProperties = { display: "grid", gridTemplateColumns: "1fr 1fr", gap: 4 };

  return (
    <>
      <SottoTitolo chiave="sectionGeometry" />
      <div style={grid2}>
        {field(t("props.xLabel"), numInput("x", 0))}
        {field(t("props.yLabel"), numInput("y", 0))}
        {field(t("props.width"), numInput("width", 100))}
        {field(t("props.height"), numInput("height", 40))}
      </div>

      <SottoTitolo chiave="sectionAppearance" />
      {field(t("props.fill"), colorInput("fill"))}
      {field(t("props.stroke"), colorInput("stroke"))}
      <div style={grid2}>
        {field(t("props.strokeW"), numInput("stroke_width", 1))}
        {field(t("props.opacity"), numInput("opacity", 1))}
      </div>

      <SottoTitolo chiave="transform" />
      <div style={grid2}>
        {field(t("props.rotationDegSym"), numInput("rotation", 0))}
        {field(t("props.zIndex"), numInput("z_index", 0))}
      </div>
      <div style={{ display: "flex", gap: 8 }}>
        <label style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)" }}>
          <input type="checkbox"
            checked={!isMixed("flip_h") && !!(mergedProps.flip_h)}
            onChange={(e) => onChange({ flip_h: e.target.checked })}
            style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
          /> Flip H
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: 4, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)" }}>
          <input type="checkbox"
            checked={!isMixed("flip_v") && !!(mergedProps.flip_v)}
            onChange={(e) => onChange({ flip_v: e.target.checked })}
            style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
          /> Flip V
        </label>
      </div>
      {field(t("props.transition"), numInput("transition_duration_ms", 0))}

      <SottoTitolo chiave="layerVisibility" />
      <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
        <input type="checkbox"
          checked={!isMixed("visible") && mergedProps.visible !== false}
          onChange={(e) => onChange({ visible: e.target.checked })}
          style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
        /> {t("shell.visibile")}
      </label>
      {field(t("props.tagVisibility"), tagInput("visible_tag", "tag.bool…"))}

      <SottoTitolo chiave="sectionData" />
      {field(t("props.tag"), tagInput("tag", "tag.id…"))}
      {field(t("props.format"), formatInput("{value}"))}

      <SottoTitolo chiave="qualityIndicator" />
      <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
        <input type="checkbox"
          checked={!isMixed("quality_dot") && mergedProps.quality_dot !== false}
          onChange={(e) => onChange({ quality_dot: e.target.checked ? undefined : false })}
          style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
        /> {t("shell.showQualityIndicator")}
      </label>
      {mergedProps.quality_dot !== false && (
        <>
          {field(t("props.colorGood"), colorInput("quality_dot_good_color"))}
          {field(t("props.colorUncertain"), colorInput("quality_dot_uncertain_color"))}
          {field(t("props.colorBad"), colorInput("quality_dot_bad_color"))}
        </>
      )}

      <SottoTitolo chiave="events" />
      <EventFunctionPicker
        label={t("shell.alClick")}
        fnName={(mergedProps.on_press_fn as string | undefined)}
        args={mergedProps.on_press_args}
        functions={functions}
        onChange={(fn, args) => onChange({ on_press_fn: fn, on_press_args: args })}
      />
      <EventFunctionPicker
        label={t("shell.alRilascio")}
        fnName={(mergedProps.on_release_fn as string | undefined)}
        args={mergedProps.on_release_args}
        functions={functions}
        onChange={(fn, args) => onChange({ on_release_fn: fn, on_release_args: args })}
      />
    </>
  );
}

// ── Object properties ─────────────────────────────────────────────────────────

/** Esportata per il test d'inventario dei campi (`tests/pannelloProprieta.test.tsx`),
 *  che monta questo pannello per ogni tipo della palette e confronta l'elenco
 *  dei campi resi con quello catturato prima del riordino di T-56. Senza quella
 *  rete, riordinare 2.700 righe di rami per tipo significa scoprire un campo
 *  perso quando lo cerca un utente. */
/** Il selettore di un'istanza per un parametro di faceplate (Fase 2 dei tag).
 *
 *  Un faceplate «Motore» non vuole un tag: vuole **un motore**. Prima si
 *  scriveva il prefisso a mano in un campo di testo e lo si ricordava a
 *  memoria; qui si sceglie fra le variabili composite del progetto, ristrette
 *  al tipo quando la definizione lo dichiara (`p:istanza(Motore)`). */
/** I membri di tipo struttura dentro le istanze del progetto, con il loro
 *  percorso (`tc620.ethernet0`), a ogni profondità. Gli array restano fuori:
 *  un parametro d'istanza punta a una struttura, non a un elenco. */
function istanzeAnnidate(tags: readonly TagDef[], tipi: readonly TypeDef[]): Pick<TagDef, "id" | "type_ref" | "array">[] {
  const perId = new Map(tipi.map((t) => [t.id, t]));
  const out: Pick<TagDef, "id" | "type_ref" | "array">[] = [];
  const scendi = (percorso: string, tipo: string | undefined, profondita: number) => {
    const def = tipo ? perId.get(tipo) : undefined;
    if (!def || profondita > 8) return;
    for (const m of def.members ?? []) {
      if (!m.type_ref || m.array?.length) continue;
      const p = `${percorso}.${m.name}`;
      out.push({ id: p, type_ref: m.type_ref });
      scendi(p, m.type_ref, profondita + 1);
    }
  };
  for (const t of tags) if (t.type_ref && !t.array?.length) scendi(t.id, t.type_ref, 0);
  return out;
}

function SceltaIstanza({
  valore, tipo, onChange, style,
}: { valore: string; tipo?: string; onChange: (v: string) => void; style: React.CSSProperties }) {
  const { t } = useTranslation();
  const tags = useAppStore((st) => st.project?.tags);
  const tipi = useAppStore((st) => st.project?.types);
  // Anche le istanze **dentro** un'istanza (04-11-2026): in `tc620-sistema`
  // le interfacce di rete sono membri del tipo `host` (`tc620.ethernet0`), e
  // il faceplate di un'interfaccia non trovava niente da scegliere.
  const istanze: Pick<TagDef, "id" | "type_ref" | "array">[] = [...(tags ?? []), ...istanzeAnnidate(tags ?? [], tipi ?? [])];
  const scelte = istanze.filter((x) => (tipo ? x.type_ref === tipo : !!x.type_ref || !!x.array));
  // Un valore che non è (più) fra le scelte resta selezionabile: un tipo
  // rinominato non deve cancellare in silenzio il legame dell'istanza.
  const orfano = valore !== "" && !scelte.some((x) => x.id === valore);
  return (
    <select style={{ ...style, cursor: "pointer" }} value={valore} onChange={(e) => onChange(e.target.value)}>
      <option value="">{scelte.length === 0 ? t("props.istanzaNessuna", { tipo: tipo ?? "" }) : t("props.istanzaScegli")}</option>
      {orfano && <option value={valore}>{valore}</option>}
      {scelte.map((x) => (
        <option key={x.id} value={x.id}>{x.type_ref ? `${x.id} — ${x.type_ref}` : x.id}</option>
      ))}
    </select>
  );
}

export function ObjectProps({
  obj,
  pages,
  functions,
  mixedKeys = new Set<keyof SynopticObject>(),
  onChange,
  onDelete,
  ordineLivelli,
}: {
  obj: SynopticObject;
  pages: { id: string; name: string }[];
  functions: FunctionDef[];
  /** Keys whose values differ across a multi-selection — inputs show as empty with "(vari)" placeholder. */
  mixedKeys?: Set<keyof SynopticObject>;
  onChange: (p: Partial<SynopticObject>, opts?: ObjectEditOptions) => void;
  onDelete: () => void;
  /** I bottoni porta-davanti/manda-dietro (`ZOrderBar`): dal 01-11-2026 stanno
   *  nella sezione Layer, accanto allo z-index, invece che sopra la striscia fissa. */
  ordineLivelli?: React.ReactNode;
}) {
  // Lo sfondo della pagina corrente, come lo disegna il canvas (stesso
  // default di SvgCanvas): serve a mostrare il colore effettivo dei campi
  // automatici. La prop `pages` non basta — esclude la pagina corrente.
  const sfondoPagina = useAppStore((st) => {
    const pg = st.pages.find((x) => x.id === st.currentPageId);
    return estraiHex(resolvePageBackground(pg?.background, pg?.background_dark, st.themeMode)) ?? SFONDO_PREDEFINITO;
  });
  // The named styles of gauge, slider and pipe (S4): an absent field draws
  // the one of the project style. Also the draft of the «Style» tab.
  const namedStyleProject = useProjectObjectStyle();
  const namedStyle = (field: "gauge_style" | "slider_style" | "pipe_style") =>
    namedStyleOf(obj, field, namedStyleProject, isDarkPage(sfondoPagina));
  /** The label of an option of a named style: the option of the project
   *  style says so. */
  const namedStyleLabel = (ns: NamedStyle, v: string, label: string) =>
    (v === ns.styleValue ? `${label} ${t("props.fromObjectStyle")}` : label);
  // The object style of the project (S4 of docs/plans/2026-10-30-stile-grafico-di-progetto.md):
  // what an absent governed field takes on the canvas (`styleAndDefaults`), for
  // the tone of the page. `undefined`: the style leaves the default of today.
  // A clock takes the tone of the surface under it, as on the canvas.
  const toneOfSurface = useSurfaceTone(obj, namedStyleProject, isDarkPage(sfondoPagina));
  const fromProjectStyle = (key: keyof SynopticObject): string | number | boolean | undefined => {
    if (!isGoverned(obj.type, key as string)) return undefined;
    if (legacyFill(obj as unknown as Record<string, unknown>, key as string)) return undefined;
    return objectStyleValue(namedStyleProject, obj.type, key as string, toneOfSurface ?? isDarkPage(sfondoPagina));
  };
  const { t } = useTranslation();
  const nomePagina = useNomePagina();
  // The quality dot is on by default on the nine types that have it built in,
  // and on a faceplate (when something is not Good, 28-11-2026).
  const dotDefaultOn = QDOT_BUILTIN_TYPES.has(obj.type) || obj.type === "faceplate";
  // Il fatto «il progetto ha utenti», non la modalità dell'istanza: vedi
  // `avvisoRuoloMinimo`.
  const progettoHaUtenti = useAppStore((st) => st.progettoHaUtenti);
  const tagsDelProgetto = useAppStore((st) => st.project?.tags);
  const tipiDelProgetto = useAppStore((st) => st.project?.types);
  const energiaDelProgetto = useAppStore((st) => st.project?.energy);
  // La preconfigurazione dal tag (02-11-2026): unità, decimali, intervallo e
  // limiti del tag — o del membro, per una foglia come `inverter.grid_power` —
  // sono i predefiniti dell'oggetto (`applyTagDefaults`). Il campo vuoto li
  // mostra in grigio invece di sembrare «niente»; scriverci li sostituisce.
  const descrizioneTag = useMemo(
    () => (obj.tag ? descrizioniDeiTag(tagsDelProgetto ?? [], tipiDelProgetto ?? []).get(obj.tag) : undefined),
    [obj.tag, tagsDelProgetto, tipiDelProgetto],
  );
  const ereditatoDalTag = (key: keyof SynopticObject): string | number | undefined => {
    if (!descrizioneTag || mixedKeys.has(key) || obj[key] !== undefined) return undefined;
    return dalTag(descrizioneTag, key);
  };
  // D (2026-08-23): cattura waypoint dal canvas — stato condiviso nello store.
  const capturePathTarget = useAppStore((st) => st.capturePathTarget);
  const mostraTracciato    = useAppStore((st) => st.mostraTracciato);
  const setMostraTracciato = useAppStore((st) => st.setMostraTracciato);
  const setCapturePathTarget = useAppStore((st) => st.setCapturePathTarget);
  const setMotionMarker = useAppStore((st) => st.setMotionMarker);
  const [imgBrowserOpen, setImgBrowserOpen] = useState(false);
  // Immagini di progetto per la sezione SFONDO: lista lazy (solo quando la
  // sezione esiste per il tipo selezionato) + input file per l'upload.
  const [projectImages, setProjectImages] = useState<{ name: string; size_bytes: number }[] | null>(null);
  const [bgUploading, setBgUploading] = useState(false);
  const [bgUploadFiles, setBgUploadFiles] = useState<{ files: File[]; taken: string[] } | null>(null);
  const bgFileRef = useRef<HTMLInputElement | null>(null);
  const projLangs = useAppStore((s) => s.project?.languages?.langs) ?? [];
  const faceplates = useAppStore((s) => s.faceplates);
  // P1: le pagine-finestra, per l'azione «Apri finestra».
  const tutteLePagine = useAppStore((s) => s.pages);
  // NB: selezionare l'array `entries` (riferimento stabile nello store) e
  // derivare le chiavi in useMemo. Un selettore che fa `.map()` ritornerebbe
  // un nuovo array a ogni render → snapshot instabile → loop infinito e crash
  // del pannello (regressione T-40).
  const langEntries = useAppStore((s) => s.project?.languages?.entries);
  const langKeys = useMemo(() => langEntries?.map((e) => e.key).filter(Boolean) ?? [], [langEntries]);

  const field = (label: string, content: React.ReactNode) => (
    <RigaProprieta key={label} etichetta={label}>{content}</RigaProprieta>
  );

  /** The «Font» field: the text and the gauge (13-12-2026). */
  const fontFamilyField = () => field(t("props.fontFamily"),
    <BindableInput obj={obj} propName="font_family" onChange={onChange}>
      {/* L'elenco dei font (18-10-2026): uguale nel browser e sul
          pannello. Un nome scritto a mano che non è nell'elenco
          resta selezionabile com'è, ma vale solo nel browser. */}
      <select
        data-testid="prop-font-family"
        style={{ ...INPUT, cursor: "pointer", fontFamily: cssFamiglia(obj.font_family) }}
        value={obj.font_family ?? ""}
        onChange={(e) => onChange({ font_family: e.target.value || undefined })}
      >
        <option value="">{t("font.predefinito")}</option>
        {FAMIGLIE.map((f) => (
          <option key={f.id} value={f.id} style={{ fontFamily: cssFamiglia(f.id) }}>{t(`font.famiglia.${f.id}`)}</option>
        ))}
        {obj.font_family && !famigliaDi(obj.font_family) && (
          <option value={obj.font_family}>{t("font.soloWeb", { nome: obj.font_family })}</option>
        )}
      </select>
    </BindableInput>,
  );

  // Un campo senza valore nel file non si mostra più come se l'avesse
  // (30-09-2026): un «vuoto voluto» della tabella (`predefinitiCampi.ts`) lo
  // dice accanto al campo — «adatta ai dati», «nessuna etichetta» — e un
  // ripiego non salvato si vede in corsivo, non come un numero scritto. Prima
  // il range Y del trend mostrava 0/100 mentre il grafico si adattava ai dati.
  const statoVuoto = (key: keyof SynopticObject) => {
    if (mixedKeys.has(key)) return undefined;
    const v = obj[key];
    if (v !== undefined && v !== null && v !== "") return undefined;
    const r = regolaCampo(obj.type, key as string);
    return r && "vuoto" in r ? r.vuoto : undefined;
  };
  // Il chip sta ACCANTO al campo finché ci sta, e sotto quando non ci sta.
  //
  // Prima non faceva né l'una né l'altra cosa: `flex: "none"` e
  // `whiteSpace: "nowrap"` vogliono dire «non mi stringo e non vado a capo», e
  // in una mezza colonna del pannello (~95px, con il pannello al suo minimo di
  // 220px) il chip ne pretende ~105. A cedere era il vicino, cioè l'input, che
  // spariva sotto lo spinner — segnalato dal maintainer il 12-10-2026 sui campi
  // Y min/Y max del trend.
  //
  // Le tre proprietà qui sotto vanno **insieme** a `RIGA_CON_CHIP`: mandare a
  // capo il contenitore senza lasciare che il chip si stringa sposta il
  // problema dieci pixel più in basso e basta.
  const chipVuoto = (motivo: MotivoVuoto) => (
    <span style={{ fontSize: 10, color: "var(--brand-text-muted, #94a3b8)", flexShrink: 1, minWidth: 0, lineHeight: 1.2 }}
      title={t(`props.vuotoHint.${motivo}`)}>
      {t(`props.vuoto.${motivo}`)}
    </span>
  );
  /** `dalloStile`: the fallback is the value of the style (the gauge, phase 2
   *  of its plan), and writing that same value writes «absent». A field that
   *  the object style of the project governs takes the value of the style in
   *  the same way. */
  const numInput = (key: keyof SynopticObject, fallback: number, dalloStile = false) => {
    const motivo = statoVuoto(key);
    const assente = !mixedKeys.has(key) && obj[key] === undefined;
    const ereditato = ereditatoDalTag(key);
    const styled = fromProjectStyle(key);
    const fromStyle = typeof styled === "number" && typeof ereditato !== "number";
    if (fromStyle) { fallback = styled; dalloStile = true; }
    if (typeof ereditato === "number") fallback = ereditato;
    const input = (
      <CampoNumero
        // `minWidth: LARGHEZZA_MIN_NUMERO` e non 0: e' la rete di sicurezza.
        // Qualunque cosa succeda al chip accanto, il campo resta digitabile.
        style={{ ...INPUT, ...(assente && !motivo ? { fontStyle: "italic", color: "var(--brand-text-muted, #94a3b8)" } : {}), ...(motivo ? { flex: "1 1 auto", minWidth: LARGHEZZA_MIN_NUMERO } : {}) }}
        value={mixedKeys.has(key) || motivo ? "" : (obj[key] !== undefined ? (obj[key] as number) : fallback)}
        placeholder={mixedKeys.has(key) ? t("props.vari") : undefined}
        title={assente && !motivo ? (typeof ereditato === "number" ? t("props.dalTag", { tag: obj.tag }) : fromStyle ? t("props.valoreDalloStile") : t("props.valoreNonSalvato")) : undefined}
        onTesto={(e) => onChange({ [key]: e === "" || (dalloStile && Number(e) === fallback) ? undefined : Number(e) } as Partial<SynopticObject>)}
      />
    );
    return motivo
      ? <div style={RIGA_CON_CHIP}>{input}{chipVuoto(motivo)}</div>
      : input;
  };

  // Un solo imbuto per tutti i tipi di oggetto: i campi che l'operatore legge
  // passano dalla tabella lingue e diventano `{{chiave}}` da soli (Fase 3); gli
  // altri — id, tag, colori, URL — restano testo com'erano. La distinzione è
  // `TEXT_FIELDS`, lo **stesso** elenco che il viewer usa per risolvere: due
  // elenchi diversi darebbero un campo tokenizzato scrivendo e grezzo
  // disegnando.
  //
  // La selezione multipla è esclusa: scrivere un testo per N oggetti creerebbe
  // una chiave sola condivisa senza che nessuno l'abbia chiesto, e «(vari)» non
  // è un testo da mettere in tabella.
  const textInput = (key: keyof SynopticObject, placeholder?: string, title?: string) => {
    // Un campo in tabella non usa il segnaposto di chi chiama (30-09-2026):
    // «Gauge», «Setpoint», «Data log» erano grigi nel campo e nessuno dei due
    // motori li disegnava. Il vuoto voluto lo dice l'etichetta accanto.
    const inTabella = !!regolaCampo(obj.type, key as string);
    const motivo = statoVuoto(key);
    const ereditato = ereditatoDalTag(key);
    const segnaposto = ereditato !== undefined ? String(ereditato) : inTabella ? undefined : placeholder;
    if (ereditato !== undefined && title === undefined) title = t("props.dalTag", { tag: obj.tag });
    const conChip = (el: React.ReactNode) => {
      if (!motivo) return el;
      return <div style={RIGA_CON_CHIP}><div style={{ flex: 1, minWidth: 0 }}>{el}</div>{chipVuoto(motivo)}</div>;
    };
    if (TEXT_FIELDS.includes(key) && !mixedKeys.has(key)) {
      return conChip(
        <CampoTestoTradotto
          valore={obj[key] as string | undefined}
          placeholder={segnaposto}
          stile={INPUT}
          onChange={(nuovo) => onChange({ [key]: nuovo } as Partial<SynopticObject>)}
        />
      );
    }
    return conChip(
      <input
        type="text"
        style={INPUT}
        placeholder={mixedKeys.has(key) ? t("props.vari") : segnaposto}
        title={title}
        value={mixedKeys.has(key) ? "" : ((obj[key] as string) ?? "")}
        onChange={(e) => onChange({ [key]: e.target.value } as Partial<SynopticObject>)}
      />
    );
  };

  // The unit of measure: a list of units with a search (13-12-2026, plan
  // docs/plans/2026-12-13-quattro-semi-in-una-sessione.md, part 3). With more
  // objects selected and different units, the plain field of before.
  const unitInput = () => {
    if (mixedKeys.has("unit")) return textInput("unit", "");
    const fromTag = descrizioneTag ? dalTag(descrizioneTag, "unit") : undefined;
    return (
      <UnitField value={obj.unit} hasTag={!!descrizioneTag}
        inherited={fromTag !== undefined && fromTag !== "" ? String(fromTag) : undefined}
        translatable onChange={(v) => onChange({ unit: v })} />
    );
  };

  /** Il valore vivo del tag, per l'anteprima del formato. Solo il suo: con
   *  tutta la mappa il pannello si ridisegnava a ogni messaggio (passo 5a). */
  const statoTag = useAppStore((st) => (obj.tag ? st.tagValues[obj.tag] : undefined));

  /** Il campo «Formato» col suo elenco (▾) e l'anteprima sul valore vero. */
  const formatInput = (placeholder?: string) => (
    <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
      <div style={{ flex: 1, minWidth: 0 }}>
        <CampoFormato
          style={INPUT}
          placeholder={mixedKeys.has("format") ? t("props.vari") : placeholder}
          value={mixedKeys.has("format") ? "" : (obj.format ?? "")}
          statoTag={statoTag}
          onChange={(v) => onChange({ format: v || undefined })}
        />
      </div>
      {/* The AI on the field (plan 2026-11-20-ia-sui-campi). */}
      <AiFieldButton
        kind="format" field="format" label={t("props.formatBound")}
        value={mixedKeys.has("format") ? "" : (obj.format ?? "")}
        entity={obj} liveValue={statoTag?.value}
        onApply={(c) => { if ("format" in c) onChange({ format: c.format.trim() || undefined }); }}
      />
    </div>
  );


  // Il ripiego non si passa più: viene dalla tabella condivisa con canvas e
  // LVGL (`coloriPredefiniti.ts`), e un campo automatico mostra il colore
  // effettivo per lo sfondo della pagina corrente.
  // A field that the object style of the project governs shows the colour of
  // the style, with «style» (S4); "none" says that the style draws nothing.
  // Without a value from the style the field is as before.
  const colorInput = (key: keyof SynopticObject) => {
    const styled = fromProjectStyle(key);
    // N2: without a colour, the text of a clock follows its box (`clockTextColor`).
    const box = obj.type === "clock" && key === "color" ? (obj.bg_color ?? fromProjectStyle("bg_color")) : undefined;
    const sfondo = typeof box === "string" && clockTextColor(box, true) ? box : sfondoPagina;
    return (
      <CampoColore
        valore={obj[key]}
        regola={regola(obj.type, key)}
        sfondo={sfondo}
        mixed={mixedKeys.has(key)}
        daProgetto={daProgetto(obj.type, key) ? coloreDaProgetto(obj.type, key) : undefined}
        dalloStile={typeof styled === "string" ? (styled === "none" ? null : styled) : undefined}
        onChange={(v) => onChange({ [key]: v } as Partial<SynopticObject>)}
      />
    );
  };
  /** A colour that, absent, takes the colour of the style of the object (the
   *  gauge, phase 2 of its plan; the table is `gaugeStyle.ts`, twin in Rust).
   *  It is not a fallback written in the panel: `fromStyle` comes from the
   *  style, and null says that the style draws nothing. */
  const styleColorInput = (key: keyof SynopticObject, fromStyle: string | null) => (
    <CampoColore
      valore={obj[key]}
      regola={regola(obj.type, key)}
      sfondo={sfondoPagina}
      mixed={mixedKeys.has(key)}
      dalloStile={fromStyle}
      onChange={(v) => onChange({ [key]: v } as Partial<SynopticObject>)}
    />
  );

  /** Severity checkbox row shared by every alarm-display widget
   *  (alarm_bell, alarm_banner, alarm_viewer) — previously copy-pasted
   *  per widget (and missing entirely for alarm_viewer, despite the
   *  underlying field/renderer support already existing there). */
  const severityFilterField = (key: "alarm_bell_severities" | "alarm_banner_severities" | "alarm_viewer_severities" | "alarm_bell_sound_severities") => (
    <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
      {(["Info", "Warning", "Critical"] as const).map((sev) => {
        const list = (obj[key] as AlarmSeverity[] | undefined) ?? [];
        const checked = list.length === 0 || list.includes(sev);
        return (
          <label key={sev} style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
            <input
              type="checkbox"
              checked={checked}
              onChange={(e) => {
                const all: AlarmSeverity[] = ["Info", "Warning", "Critical"];
                const current = list.length === 0 ? all : list;
                const next = e.target.checked ? [...current, sev] : current.filter((s) => s !== sev);
                onChange({ [key]: next.length === all.length ? undefined : next } as Partial<SynopticObject>);
              }}
            />{sev}
          </label>
        );
      })}
    </div>
  );

  /** "VOCI" editor shared by text_list and state_lamp — both drive a shape/text
   *  purely off the same text_list_entries field (value → label → color). */
  // Sovrapposizione/buco fra la voce `i` e la sua vicina numerica successiva
  // (ordinate per value_min, non per ordine nell'array — l'array resta ciò
  // che decide chi vince in caso di sovrapposizione reale, vedi
  // matchTextListEntry in SvgCanvas.tsx; qui serve solo a capire cosa è
  // "adiacente" numericamente). Solo per voci con un range impostato — le
  // voci a valore esatto sono un punto, non un intervallo, restano fuori.
  // Il confine è semi-aperto (min ≤ v < max) per scelta esplicita del
  // maintainer: nessun cambio di semantica qui, solo comunicarla meglio.
  const rangeWarning = (entries: TextListEntry[] | undefined, i: number): string | null => {
    const list = entries ?? [];
    const e = list[i];
    if (!e || (e.value_min === undefined && e.value_max === undefined)) return null;
    const thisMax = e.value_max ?? Infinity;
    const ranged = list
      .map((entry, idx) => ({ entry, idx }))
      .filter(({ entry }) => entry.value_min !== undefined || entry.value_max !== undefined)
      .sort((a, b) => (a.entry.value_min ?? -Infinity) - (b.entry.value_min ?? -Infinity));
    const pos = ranged.findIndex(({ idx }) => idx === i);
    const next = pos >= 0 ? ranged[pos + 1] : undefined;
    if (!next) return null;
    const nextMin = next.entry.value_min ?? -Infinity;
    const nextLabel = next.entry.label || "?";
    if (nextMin < thisMax) return `⚠ ${t("props.rangeOverlap", { label: nextLabel })}`;
    if (nextMin > thisMax) return `⚠ ${t("props.rangeGap", { from: thisMax, to: nextMin, label: nextLabel })}`;
    return null;
  };

  const textListEntriesField = () => (
    <>
      <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 4, marginBottom: 2, fontWeight: 700 }}>{t("shell.voci")}</div>
      {(obj.text_list_entries ?? []).map((e, i) => {
        const warning = rangeWarning(obj.text_list_entries, i);
        return (
        <div key={i} style={{ display: "flex", flexDirection: "column", gap: 3, marginBottom: 6, padding: 4, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4 }}>
          <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
            <input style={{ ...INPUT, width: 54 }} placeholder="val" value={String(e.value)}
              onChange={(ev) => {
                const raw = ev.target.value;
                const v = raw === "true" ? true : raw === "false" ? false : isNaN(Number(raw)) || raw === "" ? raw : Number(raw);
                const next = [...(obj.text_list_entries ?? [])]; next[i] = { ...e, value: v };
                onChange({ text_list_entries: next });
              }} />
            <input style={{ ...INPUT, flex: 1 }} placeholder={t("props.labelPh")} value={e.label}
              onChange={(ev) => { const next = [...(obj.text_list_entries ?? [])]; next[i] = { ...e, label: ev.target.value }; onChange({ text_list_entries: next }); }} />
            <SelettoreColore value={estraiHex(e.color) ?? estraiHex(coloreAuto("testo", sfondoPagina)) ?? "#e2e8f0" /* fixed-colour */} title={t("props.colorText")}
              onColore={(ev) => { const next = [...(obj.text_list_entries ?? [])]; next[i] = { ...e, color: ev }; onChange({ text_list_entries: next }); }}
              style={{ width: 28, height: 24, padding: 1, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3, cursor: "pointer" }} />
            <button style={{ ...INPUT, width: "auto", padding: "0 6px", cursor: "pointer" }}
              onClick={() => { const next = (obj.text_list_entries ?? []).filter((_, j) => j !== i); onChange({ text_list_entries: next }); }}>✕</button>
          </div>
          {/* Range di validità opzionale — indentato sotto label+colore per
              suggerire che è un affinamento del "val" a sinistra, non un
              campo alla pari. Vuoti = confronto esatto su "val" come oggi.
              Notazione [min–max) esplicita: il max è escluso (semi-aperto),
              vedi rangeWarning sopra e props.rangeHint sotto per il perché. */}
          <div style={{ display: "flex", gap: 4, alignItems: "center", paddingLeft: 58 }}>
            <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)" }}>[</span>
            <CampoNumero style={{ ...INPUT, width: 56 }} placeholder={t("props.rangeMin")}
              value={e.value_min ?? ""}
              onTesto={(ev) => {
                const raw = ev;
                const next = [...(obj.text_list_entries ?? [])]; next[i] = { ...e, value_min: raw === "" ? undefined : Number(raw) };
                onChange({ text_list_entries: next });
              }} />
            <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" }}>–</span>
            <CampoNumero style={{ ...INPUT, width: 56 }} placeholder={t("props.rangeMax")}
              value={e.value_max ?? ""}
              onTesto={(ev) => {
                const raw = ev;
                const next = [...(obj.text_list_entries ?? [])]; next[i] = { ...e, value_max: raw === "" ? undefined : Number(raw) };
                onChange({ text_list_entries: next });
              }} />
            <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)" }}>)</span>
          </div>
          {warning && (
            <div style={{ fontSize: 10, color: "var(--brand-warning, #f59e0b)", paddingLeft: 58 }}>
              {warning}
            </div>
          )}
        </div>
        );
      })}
      <button style={{ ...INPUT, width: "100%", cursor: "pointer", marginBottom: 4 }}
        onClick={() => onChange({ text_list_entries: [...(obj.text_list_entries ?? []), { value: 0, label: "Stato", color: "var(--brand-text, #e2e8f0)" }] })}>
        {t("shell.addEntry")}
      </button>
      <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-2px 0 4px" }}>
        {t("props.rangeHint")}
      </p>
    </>
  );

  const BOX_TYPES = ["rect", "ellipse", "polygon", "button", "navbutton", "checkbox", "radio", "slider", "gauge", "led", "progress_bar", "table", "trend", "symbol", "grid", "page_navigator",
    // 2026-08-23: W/H per tutti i box-like (prima si ridimensionavano solo con le maniglie)
    "image", "xy_plot", "kpi_tile", "data_log", "alarm_viewer", "alarm_bell", "alarm_banner",
    "recipe_panel", "faceplate", "setpoint", "text_list", "state_lamp", "lang_button", "alarm_history",
    "lang_selector", "bar_chart", "pie_chart", "sparkline", "clock", "energy_view"];
  // F7.4: il testo entra fra i box-like solo col wrap attivo — senza wrap la
  // larghezza è stimata dal contenuto e i campi W/H non farebbero niente.
  const isShape = BOX_TYPES.includes(obj.type) || (obj.type === "text" && !!obj.text_wrap);
  const hasStroke = ["rect", "ellipse", "line", "polyline", "polygon"].includes(obj.type);
  // Tipi che disegnano il layer di sfondo universale (bg_color/bg_image) in
  // SvgCanvas.tsx. Sottoinsieme iniziale scelto per coprire i pattern di
  // rendering più diversi; si estende insieme al rendering, non da solo.
  const BG_TYPES = [
    "rect", "text", "button", "gauge", "symbol", "trend",
    "ellipse", "navbutton", "lang_button", "lang_selector", "led", "state_lamp",
    "progress_bar", "slider", "setpoint", "checkbox", "radio", "table",
    "xy_plot", "text_list", "bar_chart", "pie_chart", "sparkline", "kpi_tile", "data_log",
    "alarm_bell", "alarm_banner", "recipe_panel", "grid", "image", "faceplate", "alarm_history", "clock",
    "energy_view",
  ];

  /** Cosa fa il clic: assegnazioni, oppure modalità e valori. Del bottone e,
   *  dal 14-10-2026, del simbolo che comanda — un blocco solo, così i due non
   *  divergono (regola UI 2: un posto per dato). */
  const sezioneComando = (
    <>
      {/* Le assegnazioni (11-10-2026): con almeno una, il clic fa
          quelle e la modalità di prima non serve — non si mostra, così
          nessun campo scrive un dato che il clic non userebbe. */}
      <span data-field="assegnazioni" />
      {field(t("props.assegnazioni"),
        <EditorAssegnazioni value={obj.assegnazioni}
          onChange={(assegnazioni) => onChange({ assegnazioni })} />
      )}
      {!obj.assegnazioni?.length && (<>
      {field(t("props.buttonMode"), (
        <select style={{ ...INPUT, cursor: "pointer" }} value={obj.button_mode ?? "write"}
          onChange={(e) => onChange({ button_mode: e.target.value === "write" ? undefined : e.target.value as SynopticObject["button_mode"] })}>
          <option value="write">{t("props.modeWrite")}</option>
          <option value="momentary">{t("props.modeMomentary")}</option>
          <option value="toggle">{t("props.modeToggle")}</option>
          <option value="set">{t("props.modeSet")}</option>
          <option value="reset">{t("props.modeReset")}</option>
          <option value="increment">{t("props.modeIncrement")}</option>
          <option value="decrement">{t("props.modeDecrement")}</option>
        </select>
      ))}
      {obj.button_mode === "momentary" && field(t("props.releaseValue"),
        <input type="text" style={INPUT} placeholder="false"
          value={obj.release_value !== undefined ? String(obj.release_value) : ""}
          onChange={(e) => {
            const raw = e.target.value.trim();
            const v = raw === "" ? undefined
              : raw === "true" ? true : raw === "false" ? false
              : !Number.isNaN(Number(raw)) ? Number(raw) : raw;
            onChange({ release_value: v });
          }} />
      )}
      {(obj.button_mode === "increment" || obj.button_mode === "decrement") && (
        <div style={GRIGLIA_NUMERICA}>
          <div><div style={LABEL}>Step</div>{numInput("step", 1)}</div>
          <div><div style={LABEL}>Min</div>{numInput("min", 0)}</div>
          <div><div style={LABEL}>Max</div>{numInput("max", 100)}</div>
        </div>
      )}
      {field(t("props.writeValue"),
        <BindableInput obj={obj} propName="write_value" onChange={onChange}>
          <input
            type="text"
            style={INPUT}
            placeholder={t("props.trueHint")}
            value={obj.write_value !== undefined ? String(obj.write_value) : ""}
            onChange={(e) => {
              const raw = e.target.value;
              const v = raw === "true" ? true : raw === "false" ? false
                : isNaN(Number(raw)) || raw.trim() === "" ? raw : Number(raw);
              onChange({ write_value: v });
            }}
          />
        </BindableInput>
      )}
      </>)}
    </>
  );

  // Le sezioni proprie del tipo (01-11-2026, fase 3 del piano
  // 2026-11-01-pannello-proprieta-per-frequenza): ogni tipo mette i suoi pezzi
  // nella sezione che dice cosa sono — Scala, Testo, Stati, Comando nella
  // funzione; Colori e Stile nell'aspetto — invece che in un'unica «Parametri»
  // di trenta campi. Le sezioni vuote non si disegnano.
  const parti = {} as Record<SezioneTipo, React.ReactNode[]>;
  for (const { chiave } of SEZIONI_TIPO) parti[chiave] = [];
  // Un pezzo condizionale che vale `false`, o un elenco vuoto, non conta: la
  // sezione resterebbe un titolo senza niente sotto.
  const metti = (k: SezioneTipo, pezzo: React.ReactNode) => {
    if (pezzo === false || pezzo === null || pezzo === undefined || pezzo === "" || (Array.isArray(pezzo) && pezzo.length === 0)) return;
    parti[k].push(<Fragment key={parti[k].length}>{pezzo}</Fragment>);
  };

    // Il comune a più tipi, prima del proprio di ciascuno (01-11-2026): stava
    // nella sezione Aspetto; ora i colori vanno in Colori e la forma in Stile.
    // Riempimento.
    metti("colori", (obj.type === "rect" || obj.type === "ellipse" || obj.type === "button" || obj.type === "navbutton"
      || obj.type === "polygon" || (obj.type === "polyline" && obj.closed)) &&
      field(t("props.color"), <BindableInput obj={obj} propName="fill" onChange={onChange}>{colorInput("fill")}</BindableInput>));
    // Bordo.
    metti("colori", hasStroke && (
      <>
        {field(t("props.border"), <BindableInput obj={obj} propName="stroke" onChange={onChange}>{colorInput("stroke")}</BindableInput>)}
        {field(t("props.borderThickness"), <BindableInput obj={obj} propName="stroke_width" onChange={onChange}>{numInput("stroke_width", 1)}</BindableInput>)}
      </>
    ));
    // F7.6 — il bordo del navbutton, come gli altri tipi con bordo.
    metti("colori", obj.type === "navbutton" && (
      <>
        {field(t("props.border"), <BindableInput obj={obj} propName="stroke" onChange={onChange}>{colorInput("stroke")}</BindableInput>)}
        {field(t("props.borderThickness"), <BindableInput obj={obj} propName="stroke_width" onChange={onChange}>{numInput("stroke_width", 1.5)}</BindableInput>)}
      </>
    ));
    // N1 (S3 of the object style): the border of the button, as the navbutton.
    metti("colori", obj.type === "button" && (
      <>
        {field(t("props.border"), <BindableInput obj={obj} propName="stroke" onChange={onChange}>{colorInput("stroke")}</BindableInput>)}
        {field(t("props.borderThickness"), <BindableInput obj={obj} propName="stroke_width" onChange={onChange}>{numInput("stroke_width", 1)}</BindableInput>)}
      </>
    ));
    // F7.6 — la sfumatura del rettangolo.
    metti("colori", obj.type === "rect" && (
      <>
        {field(t("props.gradient"),
          <select style={{ ...INPUT, cursor: "pointer" }}
            value={obj.fill_gradient ?? ""}
            onChange={(e) => onChange({ fill_gradient: (e.target.value || undefined) as "vertical" | "horizontal" | "radial" | undefined })}>
            <option value="">{t("props.gradientNone")}</option>
            <option value="vertical">{t("props.gradientVertical")}</option>
            <option value="horizontal">{t("props.gradientHorizontal")}</option>
            <option value="radial">{t("props.gradientRadial")}</option>
          </select>
        )}
        {obj.fill_gradient && (
          <>
            {field(t("props.gradientLight"), colorInput("gradient_light_color"))}
            {field(t("props.gradientDark"), colorInput("gradient_dark_color"))}
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-2px 0 4px" }}>
              {t("props.gradientHint")}
            </p>
          </>
        )}
      </>
    ));
    // F7.6 — raggio degli angoli del navbutton.
    metti("stile", obj.type === "navbutton" &&
      field(t("props.cornerRadius"), numInput("corner_radius", 0)));
    // N3: the corners of the chart and table boxes; the fallback is the
    // radius both engines draw when the field is absent.
    metti("stile", ["trend", "xy_plot"].includes(obj.type) &&
      field(t("props.cornerRadius"), numInput("corner_radius", 0)));
    metti("stile", ["bar_chart", "pie_chart", "data_log", "recipe_panel"].includes(obj.type) &&
      field(t("props.cornerRadius"), numInput("corner_radius", 4)));
    // N1: the corners of the button (6 px when absent, on the web).
    metti("stile", obj.type === "button" &&
      field(t("props.cornerRadius"), numInput("corner_radius", 6)));
    // F7.6 — tratteggio del bordo.
    metti("stile", ["rect", "polyline", "polygon"].includes(obj.type) &&
      field(t("props.borderDash"),
        <select style={{ ...INPUT, cursor: "pointer" }}
          value={obj.stroke_dasharray ?? ""}
          onChange={(e) => onChange({ stroke_dasharray: e.target.value || undefined })}>
          <option value="">{t("props.dashSolid")}</option>
          <option value="6 3">{t("props.dashDashed")}</option>
          <option value="2 3">{t("props.dashDotted")}</option>
          <option value="10 4 2 4">{t("props.dashDashDot")}</option>
        </select>
      ));
    // F7.6 — forma del led.
    metti("stile", obj.type === "led" &&
      field(t("props.ledShape"),
        <select style={{ ...INPUT, cursor: "pointer" }}
          value={obj.led_shape ?? "circle"}
          onChange={(e) => onChange({ led_shape: e.target.value === "circle" ? undefined : (e.target.value as "square" | "triangle") })}>
          <option value="circle">{t("props.shapeCircle")}</option>
          <option value="square">{t("props.shapeSquare")}</option>
          <option value="triangle">{t("props.shapeTriangle")}</option>
        </select>
      ));

    if (obj.type === "text") {
      metti("testo", <>
        {/* F7.4 — con il testo multiriga il campo statico diventa un'area:
            gli a-capo scritti a mano vengono rispettati dal rendering. */}
        {obj.text_wrap
          ? field(t("props.textStatic"),
              <textarea
                style={{ ...INPUT, minHeight: 56, fontFamily: "inherit", resize: "vertical" }}
                placeholder={t("shell.esTemperatura")}
                value={obj.text ?? ""}
                onChange={(e) => onChange({ text: e.target.value || undefined })}
              />)
          : field(t("props.textStatic"), <BindableInput obj={obj} propName="text" onChange={onChange}>{textInput("text", t("shell.esTemperatura"))}</BindableInput>)}
        {field(t("props.formatBound"), <BindableInput obj={obj} propName="format" onChange={onChange}>{formatInput("{value:.1f} °C")}</BindableInput>)}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>
          {t("shell.formatWinsPre")} <code>{"{value}"}</code>{t("shell.formatWinsPost")}
        </p>
      </>);
      metti("stati", <>
        <label style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 4, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={!!obj.text_color_by_threshold}
            onChange={(e) => onChange({ text_color_by_threshold: e.target.checked || undefined })}
          />
          {t("props.colorByThreshold")}
        </label>
        {obj.text_color_by_threshold && (
          <>
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 4px" }}>
              {t("props.colorByThresholdHint")}
            </p>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
              <div><div style={LABEL}>{t("props.warnLow")}</div><BindableInput obj={obj} propName="warn_low" onChange={onChange}>{numInput("warn_low", 0)}</BindableInput></div>
              <div><div style={LABEL}>{t("props.warnHigh")}</div><BindableInput obj={obj} propName="warn_high" onChange={onChange}>{numInput("warn_high", 0)}</BindableInput></div>
              <div><div style={LABEL}>{t("props.alarmLow")}</div><BindableInput obj={obj} propName="alarm_low" onChange={onChange}>{numInput("alarm_low", 0)}</BindableInput></div>
              <div><div style={LABEL}>{t("props.alarmHigh")}</div><BindableInput obj={obj} propName="alarm_high" onChange={onChange}>{numInput("alarm_high", 0)}</BindableInput></div>
            </div>
          </>
        )}
      </>);
      metti("colori", <>
        {field(t("props.colorText"), <BindableInput obj={obj} propName="color" onChange={onChange}>{colorInput("color")}</BindableInput>)}
      </>);
      metti("stile", <>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.dimensionPx")}</div><BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 14)}</BindableInput></div>
          <div>
            <div style={LABEL}>{t("props.alignment")}</div>
            <select
              style={{ ...INPUT, cursor: "pointer" }}
              value={obj.text_anchor ?? "start"}
              onChange={(e) => onChange({ text_anchor: e.target.value as "start" | "middle" | "end" })}
            >
              <option value="start">{t("props.left")}</option>
              <option value="middle">{t("props.center")}</option>
              <option value="end">{t("props.right")}</option>
            </select>
          </div>
        </div>
        {/* F7.4 — testo multiriga dentro il box dichiarato. */}
        <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", marginTop: 4, cursor: "pointer" }}>
          <input type="checkbox" checked={!!obj.text_wrap}
            onChange={(e) => onChange({ text_wrap: e.target.checked || undefined })}
            style={{ accentColor: "var(--brand-primary, #3b82f6)" }} />
          {t("props.textWrap")}
        </label>
        {obj.text_wrap && (
          <>
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 4px" }}>
              {t("props.textWrapHint")}
            </p>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
              <div>
                <div style={LABEL}>{t("props.vAlign")}</div>
                <select style={{ ...INPUT, cursor: "pointer" }}
                  value={obj.text_valign ?? "top"}
                  onChange={(e) => onChange({ text_valign: e.target.value === "top" ? undefined : (e.target.value as "middle" | "bottom") })}>
                  <option value="top">{t("props.vAlignTop")}</option>
                  <option value="middle">{t("props.vAlignMiddle")}</option>
                  <option value="bottom">{t("props.vAlignBottom")}</option>
                </select>
              </div>
              <div><div style={LABEL}>{t("props.lineHeight")}</div>{numInput("line_height", 1.25)}</div>
            </div>
          </>
        )}
        {fontFamilyField()}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div>
            <div style={LABEL}>{t("shell.peso")}</div>
            <select
              style={{ ...INPUT, cursor: "pointer" }}
              value={String(obj.font_weight ?? "normal")}
              onChange={(e) => {
                const v = e.target.value;
                const n = Number(v);
                onChange({ font_weight: Number.isFinite(n) && v.match(/^\d+$/) ? n : v });
              }}
            >
              <option value="normal">{t("props.normal400")}</option>
              <option value="bold">{t("props.bold700")}</option>
              <option value="300">300</option>
              <option value="500">500</option>
              <option value="600">600</option>
              <option value="800">800</option>
            </select>
          </div>
          <div>
            <div style={LABEL}>{t("shell.stile")}</div>
            <select
              style={{ ...INPUT, cursor: "pointer" }}
              value={obj.font_style ?? "normal"}
              onChange={(e) => onChange({ font_style: e.target.value as "normal" | "italic" })}
            >
              <option value="normal">{t("props.normalOpt")}</option>
              <option value="italic">{t("props.italic")}</option>
            </select>
          </div>
        </div>
      </>);
    }

    /* Button label + write value + built-in action */
    if (obj.type === "button") {
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
      </>);
      metti("comando", <>
        {sezioneComando}
        {field(t("props.builtinAction"),
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <select
              style={{ ...INPUT, cursor: "pointer" }}
              value={obj.button_action?.type ?? ""}
              onChange={(e) => {
                const t = e.target.value as ButtonAction["type"] | "";
                if (!t) { onChange({ button_action: undefined }); return; }
                if (t === "navigate") onChange({ button_action: { type: "navigate", url: "" } });
                else if (t === "open_faceplate") onChange({ button_action: { type: "open_faceplate", faceplate_id: "", params: {} } });
                else if (t === "open_popup") onChange({ button_action: { type: "open_popup", page: "", params: {} } });
                else onChange({ button_action: { type: t } as ButtonAction });
              }}
            >
              <option value="">{t("props.dashNone")}</option>
              <option value="login">{t("props.loginModal")}</option>
              <option value="logout">{t("props.logoutReadonly")}</option>
              <option value="navigate">{t("props.navigateUrl")}</option>
              <option value="open_faceplate">{t("props.openFaceplate")}</option>
              <option value="open_popup">{t("finestraPopup.apri")}</option>
              <option value="close_popup">{t("finestraPopup.chiudiAzione")}</option>
              <option value="open_control_panel">{t("props.openControlPanel")}</option>
            </select>
            {obj.button_action?.type === "open_popup" && (() => {
              const act = obj.button_action as { type: "open_popup"; page: string; params?: Record<string, string> };
              const finestre = tutteLePagine.filter((p) => p.finestra);
              const scelta = finestre.find((p) => p.id === act.page);
              return (
                <>
                  <select style={{ ...INPUT, cursor: "pointer" }} value={act.page} data-testid="azione-finestra"
                    onChange={(e) => onChange({ button_action: { ...act, page: e.target.value, params: {} } })}>
                    <option value="">{t("finestraPopup.scegli")}</option>
                    {finestre.map((p) => <option key={p.id} value={p.id}>{nomePagina(p.name)}</option>)}
                  </select>
                  {finestre.length === 0 && (
                    <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" }}>{t("finestraPopup.nessuna")}</span>
                  )}
                  {(scelta?.finestra_parametri ?? []).map((p) => (
                    <div key={p.name} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                      <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", width: 80, flexShrink: 0 }}>{p.name}</span>
                      {p.type === "tag" ? (
                        <TagInput style={{ ...INPUT, flex: 1 }} placeholder={p.default ?? ""}
                          value={act.params?.[p.name] ?? ""}
                          onChange={(v) => onChange({ button_action: { ...act, params: { ...(act.params ?? {}), [p.name]: v } } })} />
                      ) : (
                        <input type="text" style={{ ...INPUT, flex: 1 }} placeholder={p.default ?? ""}
                          value={act.params?.[p.name] ?? ""}
                          onChange={(e) => onChange({ button_action: { ...act, params: { ...(act.params ?? {}), [p.name]: e.target.value } } })} />
                      )}
                    </div>
                  ))}
                </>
              );
            })()}
            {obj.button_action?.type === "navigate" && (() => {
              const act = obj.button_action as { type: "navigate"; url: string; target?: "self" | "blank" };
              return (
                <>
                  <input
                    type="text"
                    style={INPUT}
                    placeholder="https://..."
                    value={act.url}
                    onChange={(e) => onChange({ button_action: { ...act, url: e.target.value } })}
                  />
                  {/* "Apri in": su un pannello in kiosk una scheda nuova non si
                      chiude facilmente, quindi la scelta è per pulsante. */}
                  <select
                    style={{ ...INPUT, cursor: "pointer" }}
                    value={act.target ?? "blank"}
                    onChange={(e) => onChange({ button_action: { ...act, target: e.target.value as "self" | "blank" } })}
                  >
                    <option value="blank">{t("props.openInNewTab")}</option>
                    <option value="self">{t("props.openInSameTab")}</option>
                  </select>
                </>
              );
            })()}
            {obj.button_action?.type === "open_faceplate" && (() => {
              const act = obj.button_action as { type: "open_faceplate"; faceplate_id: string; params?: Record<string, string> };
              const defn = faceplates.find((f) => f.id === act.faceplate_id);
              return (
                <>
                  <select style={{ ...INPUT, cursor: "pointer" }} value={act.faceplate_id}
                    onChange={(e) => onChange({ button_action: { ...act, faceplate_id: e.target.value, params: {} } })}>
                    <option value="">{t("props.faceplateChoose")}</option>
                    {faceplates.map((f) => <option key={f.id} value={f.id}>{f.label}</option>)}
                  </select>
                  {defn && normalizeFaceplateParams(defn).map((p) => (
                    <div key={p.name} style={{ display: "flex", gap: 4, alignItems: "center" }}>
                      <span style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", width: 80, flexShrink: 0 }}>
                        {p.name}{p.required ? " *" : ""}
                      </span>
                      {p.type === "tag" ? (
                        <TagInput style={{ ...INPUT, flex: 1 }} placeholder={p.default ?? ""}
                          value={act.params?.[p.name] ?? ""}
                          onChange={(v) => onChange({ button_action: { ...act, params: { ...(act.params ?? {}), [p.name]: v } } })} />
                      ) : (
                        <input type="text" style={{ ...INPUT, flex: 1 }} placeholder={p.default ?? ""}
                          value={act.params?.[p.name] ?? ""}
                          onChange={(e) => onChange({ button_action: { ...act, params: { ...(act.params ?? {}), [p.name]: e.target.value } } })} />
                      )}
                    </div>
                  ))}
                </>
              );
            })()}
          </div>
        )}
      </>);
      metti("colori", <>
        {field(t("props.labelColor"), <BindableInput obj={obj} propName="color" onChange={onChange}>{colorInput("color")}</BindableInput>)}
      </>);
      metti("stile", <>
        {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 14)}</BindableInput>)}
      </>);
    }

    /* Navigatore di pagine */
    if (obj.type === "page_navigator") metti("parametri", (
      <NavigatorProperties obj={obj} onChange={onChange} field={field} numInput={numInput}
        colorInput={colorInput} inputStyle={INPUT} />
    ));

    /* NavButton */
    if (obj.type === "navbutton") {
      const targetMissing = !!obj.target_page && !pages.some((p) => p.id === obj.target_page);
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
      </>);
      metti("comando", <>
        {field(t("props.targetPage"),
          <select
            style={{
              ...INPUT,
              cursor: "pointer",
              borderColor: targetMissing ? "var(--hmi-danger-border, #dc2626)" : (INPUT.border ? undefined : "var(--brand-surface-2, #334155)"),
            }}
            value={obj.target_page ?? ""}
            onChange={(e) => onChange({ target_page: e.target.value || undefined })}
          >
            <option value="">{t("props.dashSelect")}</option>
            {pages.map((p) => (
              <option key={p.id} value={p.id}>{nomePagina(p.name)}</option>
            ))}
            {targetMissing && (
              <option value={obj.target_page} disabled>
                ⚠ {t("shell.paginaInesistente")}: {obj.target_page}
              </option>
            )}
          </select>
        )}
        {targetMissing && (
          <div style={{ fontSize: 11, color: "var(--brand-danger-soft, #fca5a5)", marginTop: -4 }}>
            {t("shell.theTargetPageWasDeleted")}
          </div>
        )}
      </>);
      metti("colori", <>
        {field(t("props.labelColor"), <BindableInput obj={obj} propName="color" onChange={onChange}>{colorInput("color")}</BindableInput>)}
      </>);
      metti("stile", <>
        {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 13)}</BindableInput>)}
      </>);
    }

    /* Language button (T-40) */
    if (obj.type === "lang_button") {
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
      </>);
      metti("comando", <>
        {field(t("props.targetLang"),
          <select style={{ ...INPUT, cursor: "pointer" }} value={obj.target_lang ?? ""}
            onChange={(e) => onChange({ target_lang: e.target.value || undefined })}>
            <option value="">{t("props.dashSelect")}</option>
            {projLangs.map((l) => <option key={l} value={l}>{l}</option>)}
          </select>
        )}
      </>);
      metti("stile", <>
        {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 13)}</BindableInput>)}
      </>);
    }

    /* Language selector (T-40) — auto-lists the project languages */
    if (obj.type === "lang_selector") metti("parametri", (
      <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", padding: "4px 0" }}>
        {t("props.langSelectorHint")}
      </div>
    ));

    /* Gauge */
    if (obj.type === "gauge") {
      // Phase 2 of docs/archive/2026-12-12-revisione-gauge.md: one sub-block
      // for each part, with its colours and its measures. An absent field
      // shows the value of the style in grey; choosing that value writes
      // «absent», so that a change of style changes it too. Phase 3: the
      // style at the top; the parts that the style does not use (the needle
      // and the dial of the arc and of the ring) behind a «+».
      // S4 of the project object style: an absent `gauge_style` draws the one
      // of the project style. The defaults, the presets and a change of style
      // start from that effective style (`gaugeEff`).
      const gaugeNs = namedStyle("gauge_style");
      const gaugeEff = (obj.gauge_style === gaugeNs.value ? obj : { ...obj, gauge_style: gaugeNs.value }) as SynopticObject;
      const styleFill = styleText(namedStyleProject, "gauge", "fill", isDarkPage(sfondoPagina));
      const style = gaugeStyleName(gaugeNs.value);
      const gs = gaugeStyleDefaults(gaugeNs.value, gaugeRadius(gaugeEff), isDarkPage(sfondoPagina));
      const classic = style === "classic";
      const needleShown = classic || gs.needleShape !== "none"
        || [obj.gauge_needle_shape, obj.gauge_needle_width, obj.gauge_needle_length, obj.gauge_hub_size].some((v) => v !== undefined);
      const dialShown = classic || gs.dialColor !== null
        || [obj.gauge_dial_color, obj.gauge_bezel_color, obj.gauge_bezel_width].some((v) => v !== undefined);
      const spColor = obj.gauge_sp_tag ? field(t("props.gaugeSetpointColor"), colorInput("gauge_sp_color")) : null;
      // Phase 4: the instrument has no value arc, so no colour of the arc (the
      // editor writes `fill` in every gauge: it cannot tell). Its minor ticks
      // follow the step of the scale (1 for a step of 2·10ⁿ, otherwise 4).
      const arcColorShown = gs.valueArc;
      const minorDefault = gaugeMinorDefault(gaugeEff, gs);
      const MUTED: React.CSSProperties = { fontStyle: "italic", color: "var(--brand-text-muted, #94a3b8)" };
      // The menus with previews (13-12-2026): what a choice writes, and so
      // what its preview shows.
      const stylePatch = (v: string): Partial<SynopticObject> => ({
        ...gaugeStyleChangePatch(obj, gaugeNs.value, gaugeRadius(gaugeEff)),
        gauge_style: namedStyleWrite(v, gaugeNs) as SynopticObject["gauge_style"],
      });
      const needlePatch = (v: string): Partial<SynopticObject> => ({
        gauge_needle_shape: v === gs.needleShape ? undefined : v as SynopticObject["gauge_needle_shape"],
      });
      const sceltaStile = (key: keyof SynopticObject, def: string, options: [string, string][]) => (
        <select style={{ ...INPUT, cursor: "pointer", ...(obj[key] === undefined ? MUTED : {}) }}
          value={(obj[key] as string | undefined) ?? def}
          onChange={(e) => onChange({ [key]: e.target.value === def ? undefined : e.target.value } as Partial<SynopticObject>)}>
          {options.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
        </select>
      );
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
        {field(t("props.showValue"),
          <input type="checkbox" checked={obj.show_value !== false}
            onChange={(e) => onChange({ show_value: e.target.checked ? undefined : false })} />
        )}
        {field(t("props.gaugeValuePosition"), sceltaStile("gauge_value_position", gs.valuePosition, [
          ["below", t("props.gaugeValueBelow")], ["center", t("props.gaugeValueCenter")],
        ]))}
        {field(t("props.gaugeLabelPosition"), sceltaStile("gauge_label_position", gs.labelPosition, [
          ["top", t("props.gaugeLabelTop")], ["bottom", t("props.gaugeLabelBottom")],
        ]))}
        {field(t("props.textsColor"), <BindableInput obj={obj} propName="color" onChange={onChange}>{colorInput("color")}</BindableInput>)}
        {fontFamilyField()}
      </>);
      metti("scala", <>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>Min</div><BindableInput obj={obj} propName="min" onChange={onChange}>{numInput("min", 0)}</BindableInput></div>
          <div><div style={LABEL}>Max</div><BindableInput obj={obj} propName="max" onChange={onChange}>{numInput("max", 100)}</BindableInput></div>
        </div>
        {field(t("props.unit"), <BindableInput obj={obj} propName="unit" onChange={onChange}>{unitInput()}</BindableInput>)}
        {field(t("props.decimals"), <BindableInput obj={obj} propName="decimals" onChange={onChange}>{numInput("decimals", 1)}</BindableInput>)}
      </>);
      metti("stati", <>
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 4, marginBottom: 2, fontWeight: 700 }}>{t("shell.soglie")}</div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.warnLow")}</div><BindableInput obj={obj} propName="warn_low" onChange={onChange}>{numInput("warn_low", 0)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.warnHigh")}</div><BindableInput obj={obj} propName="warn_high" onChange={onChange}>{numInput("warn_high", 0)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.alarmLow")}</div><BindableInput obj={obj} propName="alarm_low" onChange={onChange}>{numInput("alarm_low", 0)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.alarmHigh")}</div><BindableInput obj={obj} propName="alarm_high" onChange={onChange}>{numInput("alarm_high", 0)}</BindableInput></div>
        </div>
        {/* F7.6 — zone colorate del fondo scala. */}
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 6, marginBottom: 2, fontWeight: 700 }}>
          {t("props.zones")}
        </div>
        {(obj.gauge_zones ?? []).map((z, i) => (
          <div key={i} style={{ display: "flex", gap: 4, alignItems: "center", marginBottom: 3 }}>
            <CampoNumero style={{ ...INPUT, width: 56 }} value={z.from}
              onTesto={(e) => {
                const zs = [...(obj.gauge_zones ?? [])];
                zs[i] = { ...zs[i], from: Number(e) };
                onChange({ gauge_zones: zs });
              }} />
            <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>→</span>
            <CampoNumero style={{ ...INPUT, width: 56 }} value={z.to}
              onTesto={(e) => {
                const zs = [...(obj.gauge_zones ?? [])];
                zs[i] = { ...zs[i], to: Number(e) };
                onChange({ gauge_zones: zs });
              }} />
            <SelettoreColore style={{ ...INPUT, padding: 2, height: 26, width: 38, cursor: "pointer", flex: "none" }}
              value={estraiHex(z.color) ?? "#22c55e" /* fixed-colour */}
              onColore={(e) => {
                const zs = [...(obj.gauge_zones ?? [])];
                zs[i] = { ...zs[i], color: e };
                onChange({ gauge_zones: zs });
              }} />
            <button title={t("props.remove")}
              onClick={() => {
                const zs = [...(obj.gauge_zones ?? [])];
                zs.splice(i, 1);
                onChange({ gauge_zones: zs.length > 0 ? zs : undefined });
              }}
              style={{ ...INPUT, width: 26, padding: 0, cursor: "pointer", flex: "none" }}>×</button>
          </div>
        ))}
        <button
          onClick={() => {
            const zs = [...(obj.gauge_zones ?? [])];
            const lo = obj.min ?? 0; const hi = obj.max ?? 100;
            const from = zs.length > 0 ? zs[zs.length - 1].to : lo;
            zs.push({ from, to: hi, color: "#22c55e" /* fixed-colour */ });
            onChange({ gauge_zones: zs });
          }}
          style={{ ...INPUT, cursor: "pointer", marginBottom: 4 }}>+ {t("props.addZone")}</button>
      </>);
      metti("stile", <>
        {/* The presets (13-12-2026): the first choice, with a preview. A
            preset writes the fields and is one step of the history: Ctrl+Z
            goes back to the gauge of before. */}
        {(() => {
          // The form and the accent (13-12-2026): two menus on the same line.
          // The accent is the only place of the colour of the arc (UI rule
          // 2); the styles without a value arc have no accent. A binding of
          // `fill` puts the accent on a line of its own.
          const presetMenu = (
            <MenuConAnteprima testId="gauge-preset" valore={gaugePresetOf(obj, gaugeNs.styleValue)} opzioni={GAUGE_PRESETS.map((p) => p.id)}
              colonne={3} larghezzaMax={330} altezzaMax={460}
              nome={(v) => (v === GAUGE_PRESET_CUSTOM ? t("props.gaugePresetCustom") : t(`props.gaugePreset.${v}`))}
              corsivo={gaugePresetOf(obj, gaugeNs.styleValue) === GAUGE_PRESET_CUSTOM}
              anteprimaScelta={(v) => {
                const p = GAUGE_PRESETS.find((x) => x.id === v);
                return <GaugeThumb obj={p ? { ...obj, ...applyGaugePreset(obj, p, gaugeNs.styleValue) } : obj} background={sfondoPagina} width={36} height={32} />;
              }}
              anteprima={(v, k) => {
                const p = GAUGE_PRESETS.find((x) => x.id === v);
                return <GaugeThumb key={k} obj={p ? { ...obj, ...applyGaugePreset(obj, p, gaugeNs.styleValue) } : obj} background={sfondoPagina} width={88} height={76} />;
              }}
              onChange={(v) => {
                const p = GAUGE_PRESETS.find((x) => x.id === v);
                if (p) onChange(applyGaugePreset(obj, p, gaugeNs.styleValue), { separate: true, label: "history.applyPreset" });
              }} />
          );
          if (!arcColorShown) return field(t("props.gaugePresetField"), presetMenu);
          const accent = gaugeAccentOf(obj, styleFill);
          const accentMenu = (
            <BindableInput obj={obj} propName="fill" onChange={onChange}>
              <MenuConAnteprima testId="gauge-accent" valore={accent} opzioni={GAUGE_ACCENTS.map((a) => a.id)}
                larghezzaMax={220}
                nome={(v) => (v === GAUGE_ACCENT_CUSTOM ? t("props.gaugePresetCustom") : t(`props.gaugeAccent.${v}`))}
                corsivo={accent === GAUGE_ACCENT_CUSTOM}
                anteprimaScelta={() => (
                  <span aria-hidden="true" style={{
                    width: 14, height: 14, borderRadius: 7, flex: "none", border: "1px solid var(--brand-surface-2, #334155)",
                    background: normalizzaColore(obj.fill) ?? normalizzaColore(styleFill) ?? GAUGE_ACCENTS[0].color,
                  }} />
                )}
                anteprima={(v, k) => <GaugeThumb key={k} obj={{ ...obj, ...gaugeAccentPatch(v, styleFill) }} background={sfondoPagina} />}
                onChange={(v) => onChange(gaugeAccentPatch(v, styleFill), { separate: true, label: "history.applyAccent" })}
                piede={<>
                  <div style={{ fontSize: 11, marginBottom: 3 }}>{t("props.gaugeAccentOther")}</div>
                  {colorInput("fill")}
                </>} />
            </BindableInput>
          );
          if (obj.bindings?.fill !== undefined) {
            return <>{field(t("props.gaugePresetField"), presetMenu)}{field(t("props.gaugeAccentField"), accentMenu)}</>;
          }
          return (
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
              {field(t("props.gaugePresetField"), presetMenu)}
              {field(t("props.gaugeAccentField"), accentMenu)}
            </div>
          );
        })()}
        {field(t("props.gaugeStyle"),
          <div title={gaugeNs.fromStyle ? t("props.fromObjectStyleHint") : undefined}>
          <MenuConAnteprima testId="gauge-style" valore={style} opzioni={GAUGE_STYLES} corsivo={gaugeNs.fromStyle}
            nome={(v) => namedStyleLabel(gaugeNs, v, t(GAUGE_STYLE_NAMES[v] ?? "props.gaugeStyleClassic"))}
            anteprima={(v, k) => <GaugeThumb key={k} obj={{ ...obj, ...stylePatch(v) }} background={sfondoPagina} />}
            onChange={(v) => onChange(stylePatch(v))} />
          </div>
        )}
        <SottoTitolo chiave="gaugeArc" />
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.startAngle")}</div>{numInput("gauge_start_angle", gs.startAngle, true)}</div>
          <div><div style={LABEL}>{t("props.endAngle")}</div>{numInput("gauge_end_angle", gs.endAngle, true)}</div>
          <div><div style={LABEL}>{t("props.gaugeTrackThickness")}</div>{numInput("gauge_track_thickness", gs.trackThickness, true)}</div>
          <div><div style={LABEL}>{t("props.gaugeZoneOpacity")}</div>{numInput("gauge_zone_opacity", gs.zoneOpacity, true)}</div>
        </div>
        {field(t("props.gaugeTrackCap"), sceltaStile("gauge_track_cap", gs.trackCap, [
          ["round", t("props.gaugeCapRound")], ["flat", t("props.gaugeCapFlat")],
        ]))}
        {field(t("props.gaugeTrackColor"), styleColorInput("gauge_track_color", gs.trackColor))}
        {/* The colour of the setpoint goes with the needle, or with the arc
            when the needle is not there: never in two places. */}
        {!needleShown && spColor}

        <OptionalPart key={`${obj.id}-needle`} titleKey="gaugeNeedle" shown={needleShown}>
        {field(t("props.gaugeNeedleShape"),
          <MenuConAnteprima testId="gauge-needle" valore={obj.gauge_needle_shape ?? gs.needleShape}
            opzioni={GAUGE_NEEDLES} corsivo={obj.gauge_needle_shape === undefined}
            nome={(v) => t(GAUGE_NEEDLE_NAMES[v] ?? "props.gaugeNeedleLine")}
            anteprima={(v, k) => <GaugeThumb key={k} obj={{ ...obj, ...needlePatch(v) }} background={sfondoPagina} />}
            onChange={(v) => onChange(needlePatch(v))} />
        )}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.gaugeNeedleWidth")}</div>{numInput("gauge_needle_width", gs.needleWidth, true)}</div>
          <div><div style={LABEL}>{t("props.gaugeNeedleLength")}</div>{numInput("gauge_needle_length", gs.needleLength, true)}</div>
          <div><div style={LABEL}>{t("props.gaugeHubSize")}</div>{numInput("gauge_hub_size", gs.hubSize, true)}</div>
        </div>
        {field(t("props.needleColor"), <BindableInput obj={obj} propName="stroke" onChange={onChange}>{colorInput("stroke")}</BindableInput>)}
        {/* The tag of the setpoint is in «Collegamenti» (01-11-2026). */}
        {needleShown && spColor}
        </OptionalPart>

        <SottoTitolo chiave="gaugeTicksNumbers" />
        {field(t("props.ticks"), numInput("gauge_ticks", gs.ticks, true))}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-2px 0 4px" }}>
          {t("props.ticksHint")}
        </p>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.gaugeMinorTicks")}</div>{numInput("gauge_minor_ticks", minorDefault, true)}</div>
          <div><div style={LABEL}>{t("props.gaugeTickLength")}</div>{numInput("gauge_tick_length", gs.tickLength, true)}</div>
          <div><div style={LABEL}>{t("props.gaugeTickWidth")}</div>{numInput("gauge_tick_width", gs.tickWidth, true)}</div>
        </div>
        {field(t("props.gaugeTickColor"), styleColorInput("gauge_tick_color", gs.tickColor))}
        {field(t("props.gaugeNumberColor"), styleColorInput("gauge_number_color", gs.numberColor))}
        {field(t("props.gaugeTickLabels"),
          <input type="checkbox" checked={obj.gauge_tick_labels ?? gs.tickLabels}
            onChange={(e) => onChange({ gauge_tick_labels: e.target.checked === gs.tickLabels ? undefined : e.target.checked })} />
        )}

        <OptionalPart key={`${obj.id}-dial`} titleKey="gaugeDial" shown={dialShown}>
        {field(t("props.gaugeDialColor"), styleColorInput("gauge_dial_color", gs.dialColor))}
        {field(t("props.gaugeBezelColor"), styleColorInput("gauge_bezel_color", gs.bezelColor))}
        {field(t("props.gaugeBezelWidth"), numInput("gauge_bezel_width", gs.bezelWidth, true))}
        </OptionalPart>
      </>);
    }

    /* Slider */
    if (obj.type === "slider") {
      const sliderNs = namedStyle("slider_style");
      const sliderStile = sliderNs.value as NonNullable<SynopticObject["slider_style"]>;
      metti("testo", <>
        {/* 30-09-2026: il web disegna `label` dello slider da sempre, ma il
            pannello non aveva il campo — si poteva solo ereditare da un file. */}
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
        {field(t("props.showValue"),
          <input type="checkbox" checked={obj.show_value !== false}
            onChange={(e) => onChange({ show_value: e.target.checked ? undefined : false })} />
        )}
      </>);
      metti("scala", <>
        <div style={GRIGLIA_NUMERICA}>
          <div><div style={LABEL}>Min</div><BindableInput obj={obj} propName="min" onChange={onChange}>{numInput("min", 0)}</BindableInput></div>
          <div><div style={LABEL}>Max</div><BindableInput obj={obj} propName="max" onChange={onChange}>{numInput("max", 100)}</BindableInput></div>
          <div><div style={LABEL}>Step</div><BindableInput obj={obj} propName="step" onChange={onChange}>{numInput("step", 1)}</BindableInput></div>
        </div>
        {/* 30-10-2026 (revisione dello slider, fase 1): i due motori usano
            unità e decimali da sempre, il pannello non li offriva. */}
        {field(t("props.unit"), <BindableInput obj={obj} propName="unit" onChange={onChange}>{unitInput()}</BindableInput>)}
        {field(t("props.decimals"), <BindableInput obj={obj} propName="decimals" onChange={onChange}>{numInput("decimals", 0)}</BindableInput>)}
        {/* Fase 5 della revisione: bipolare e valore misurato. */}
        {field(t("props.origineSlider"), numInput("slider_origin", 0))}
      </>);
      metti("stati", <>
        {field(t("props.bandeSlider"),
          <select style={{ ...INPUT, cursor: "pointer" }} value={obj.slider_bands ?? "mai"}
            onChange={(e) => onChange({ slider_bands: e.target.value === "mai" ? undefined : e.target.value as "sempre" | "in_allarme" })}>
            <option value="mai">{t("props.bandeMai")}</option>
            <option value="sempre">{t("props.bandeSempre")}</option>
            <option value="in_allarme">{t("props.bandeInAllarme")}</option>
          </select>
        )}
        {obj.slider_bands && (
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
            <div><div style={LABEL}>{t("props.warnLow")}</div><BindableInput obj={obj} propName="warn_low" onChange={onChange}>{numInput("warn_low", 0)}</BindableInput></div>
            <div><div style={LABEL}>{t("props.warnHigh")}</div><BindableInput obj={obj} propName="warn_high" onChange={onChange}>{numInput("warn_high", 0)}</BindableInput></div>
            <div><div style={LABEL}>{t("props.alarmLow")}</div><BindableInput obj={obj} propName="alarm_low" onChange={onChange}>{numInput("alarm_low", 0)}</BindableInput></div>
            <div><div style={LABEL}>{t("props.alarmHigh")}</div><BindableInput obj={obj} propName="alarm_high" onChange={onChange}>{numInput("alarm_high", 0)}</BindableInput></div>
          </div>
        )}
      </>);
      metti("comando", <>
        {field(t("props.readOnly"),
          <input type="checkbox" checked={!!obj.read_only}
            onChange={(e) => onChange({ read_only: e.target.checked })} />
        )}
        {field(t("props.writeOnRelease"),
          <input type="checkbox" checked={obj.write_on_release !== false}
            onChange={(e) => onChange({ write_on_release: e.target.checked ? undefined : false })} />
        )}
        {field(t("props.writeDeadband"), numInput("write_deadband", 0))}
        {field(t("props.agganciaTacche"),
          <input type="checkbox" checked={!!obj.slider_snap_ticks}
            onChange={(e) => onChange({ slider_snap_ticks: e.target.checked || undefined })} />
        )}
        {/* Fase 6: la molla. Accenderla scrive il riposo — l'origine se lo
            slider è bipolare, altrimenti il minimo (decisione 7). */}
        {field(t("props.mollaSlider"),
          <input type="checkbox" checked={obj.slider_rest_value !== undefined}
            onChange={(e) => onChange({ slider_rest_value: e.target.checked ? (obj.slider_origin ?? obj.min ?? 0) : undefined })} />
        )}
        {obj.slider_rest_value !== undefined && field(t("props.riposoSlider"), numInput("slider_rest_value", 0))}
      </>);
      metti("colori", <>
        {field(t("props.color"), <BindableInput obj={obj} propName="fill" onChange={onChange}>{colorInput("fill")}</BindableInput>)}
        {field(t("props.sliderTrackColor"), colorInput("slider_track_color"))}
        {field(t("props.sliderTrackOpacity"), numInput("slider_track_opacity", 100))}
        {obj.slider_pv_tag && field(t("props.colorePv"), colorInput("slider_pv_color"))}
      </>);
      metti("stile", <>
        {/* Fase 2 della revisione (30-10-2026): la traccia vuota (vuota =
            il colore qui sopra al 20 %), il suo spessore, dove sta il valore. */}
        {/* S4 of the project object style: an absent `slider_style` draws
            the one of the project style (`sliderNs`). */}
        {field(t("props.sliderStyle"),
          <select data-testid="slider-style" style={{ ...INPUT, cursor: "pointer", ...(sliderNs.fromStyle ? { fontStyle: "italic", color: "var(--brand-text-muted, #94a3b8)" } : {}) }}
            value={sliderNs.value} title={sliderNs.fromStyle ? t("props.fromObjectStyleHint") : undefined}
            onChange={(e) => onChange({ slider_style: namedStyleWrite(e.target.value, sliderNs) as SynopticObject["slider_style"] })}>
            {([["classico", "props.stileClassico"], ["pillola", "props.stilePillola"], ["piastra", "props.stilePiastra"], ["isa", "props.stileIsa"]] as const)
              .map(([v, k]) => <option key={v} value={v}>{namedStyleLabel(sliderNs, v, t(k))}</option>)}
          </select>
        )}
        {sliderNs.value === "piastra" && field(t("props.sliderIcon"),
          <select style={{ ...INPUT, cursor: "pointer" }} value={obj.slider_icon ?? ""}
            onChange={(e) => onChange({ slider_icon: e.target.value || undefined })}>
            <option value="">{t("props.nessunaIcona")}</option>
            {NOMI_ICONE_SLIDER.map((n) => <option key={n} value={n}>{t(`props.icona_${n}`)}</option>)}
          </select>
        )}
        {field(t("props.sliderTrackThickness"), numInput("slider_track_thickness", sliderNs.value === "piastra" ? 16 : aspettoStile(sliderStile).spessore))}
        {field(t("props.sliderValuePosition"),
          <select data-testid="slider-value-position" style={{ ...INPUT, cursor: "pointer" }} value={obj.slider_value_position ?? aspettoStile(sliderStile).posizione}
            onChange={(e) => onChange({ slider_value_position: e.target.value === aspettoStile(sliderStile).posizione ? undefined : e.target.value as "sotto" | "sopra" | "dentro" | "cursore" })}>
            <option value="sotto">{t("props.posizioneSotto")}</option>
            <option value="sopra">{t("props.posizioneSopra")}</option>
            <option value="dentro">{t("props.posizioneDentro")}</option>
            <option value="cursore">{t("props.posizioneCursore")}</option>
          </select>
        )}
        <div style={GRIGLIA_NUMERICA}>
          <div><div style={LABEL}>{t("props.fontSize")}</div><BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 12)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.labelFontSize")}</div><BindableInput obj={obj} propName="label_font_size" onChange={onChange}>{numInput("label_font_size", 11)}</BindableInput></div>
        </div>
        {field(t("props.orientation"),
          <select
            style={{ ...INPUT, cursor: "pointer" }}
            value={obj.orientation ?? "horizontal"}
            onChange={(e) => onChange({ orientation: e.target.value as "horizontal" | "vertical" })}
          >
            <option value="horizontal">{t("props.horizontal")}</option>
            <option value="vertical">{t("props.vertical")}</option>
          </select>
        )}
        {/* Fase 4 della revisione (30-10-2026): tacche nelle unità del
            valore, i loro numeri, l'aggancio; le bande dai quattro limiti
            (che si possono lasciare al tag). */}
        <div style={GRIGLIA_NUMERICA}>
          <div><div style={LABEL}>{t("props.taccaMaggiore")}</div>{numInput("slider_tick_major", 0)}</div>
          <div><div style={LABEL}>{t("props.taccaMinore")}</div>{numInput("slider_tick_minor", 0)}</div>
        </div>
        {field(t("props.numeriTacche"),
          <input type="checkbox" checked={obj.slider_tick_labels ?? !!obj.slider_tick_major}
            onChange={(e) => onChange({ slider_tick_labels: e.target.checked })} />
        )}
      </>);
    }

    /* Setpoint */
    if (obj.type === "setpoint") {
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
      </>);
      metti("scala", <>
        <div style={GRIGLIA_NUMERICA}>
          <div><div style={LABEL}>Min</div><BindableInput obj={obj} propName="min" onChange={onChange}>{numInput("min", 0)}</BindableInput></div>
          <div><div style={LABEL}>Max</div><BindableInput obj={obj} propName="max" onChange={onChange}>{numInput("max", 100)}</BindableInput></div>
          <div><div style={LABEL}>Step</div><BindableInput obj={obj} propName="step" onChange={onChange}>{numInput("step", 1)}</BindableInput></div>
        </div>
        {field(t("props.unit"), <BindableInput obj={obj} propName="unit" onChange={onChange}>{unitInput()}</BindableInput>)}
        {field(t("props.decimals"), <BindableInput obj={obj} propName="decimals" onChange={onChange}>{numInput("decimals", 1)}</BindableInput>)}
      </>);
      metti("comando", <>
        {field(t("props.readOnly"),
          <input type="checkbox" checked={!!obj.read_only}
            onChange={(e) => onChange({ read_only: e.target.checked })} />
        )}
      </>);
      metti("stile", <>
        <div style={GRIGLIA_NUMERICA}>
          <div><div style={LABEL}>{t("props.fontSize")}</div><BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 12)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.labelFontSize")}</div><BindableInput obj={obj} propName="label_font_size" onChange={onChange}>{numInput("label_font_size", 11)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.buttonFontSize")}</div><BindableInput obj={obj} propName="button_font_size" onChange={onChange}>{numInput("button_font_size", 12)}</BindableInput></div>
        </div>
      </>);
      metti("colori", field(t("props.confirmFill"), colorInput("confirm_fill")));
    }

    /* Checkbox */
    if (obj.type === "checkbox") {
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
      </>);
      metti("comando", <>
        {field(t("props.valueOn"),
          <BindableInput obj={obj} propName="checked_value" onChange={onChange}>
            <input type="text" style={INPUT} placeholder={t("props.trueHint")}
              value={obj.checked_value !== undefined ? String(obj.checked_value) : ""}
              onChange={(e) => {
                const raw = e.target.value;
                const v = raw === "true" ? true : raw === "false" ? false
                  : isNaN(Number(raw)) || raw.trim() === "" ? raw : Number(raw);
                onChange({ checked_value: v });
              }} />
          </BindableInput>
        )}
        {field(t("props.valueOff"),
          <BindableInput obj={obj} propName="unchecked_value" onChange={onChange}>
            <input type="text" style={INPUT} placeholder={t("props.falseHint")}
              value={obj.unchecked_value !== undefined ? String(obj.unchecked_value) : ""}
              onChange={(e) => {
                const raw = e.target.value;
                const v = raw === "true" ? true : raw === "false" ? false
                  : isNaN(Number(raw)) || raw.trim() === "" ? raw : Number(raw);
                onChange({ unchecked_value: v });
              }} />
          </BindableInput>
        )}
        {field(t("props.readOnly"),
          <input type="checkbox" checked={!!obj.read_only}
            onChange={(e) => onChange({ read_only: e.target.checked })} />
        )}
      </>);
      metti("colori", <>
        {field(t("props.color"), <BindableInput obj={obj} propName="fill" onChange={onChange}>{colorInput("fill")}</BindableInput>)}
      </>);
      metti("stile", <>
        {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 13)}</BindableInput>)}
      </>);
    }

    /* Radio */
    if (obj.type === "radio") {
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
      </>);
      metti("comando", <>
        <RadioOptionsEditor
          options={(obj.options as RadioOption[] | undefined) ?? []}
          onChange={(opts) => onChange({ options: opts as SynopticObject["options"] })}
        />
        {field(t("props.readOnly"),
          <input type="checkbox" checked={!!obj.read_only}
            onChange={(e) => onChange({ read_only: e.target.checked })} />
        )}
      </>);
      metti("colori", <>
        {field(t("props.color"), <BindableInput obj={obj} propName="fill" onChange={onChange}>{colorInput("fill")}</BindableInput>)}
      </>);
      metti("stile", <>
        <div style={GRIGLIA_NUMERICA}>
          <div><div style={LABEL}>{t("props.fontSize")}</div><BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 13)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.labelFontSize")}</div><BindableInput obj={obj} propName="label_font_size" onChange={onChange}>{numInput("label_font_size", 11)}</BindableInput></div>
        </div>
        {field(t("props.orientation"),
          <select
            style={{ ...INPUT, cursor: "pointer" }}
            value={obj.orientation ?? "vertical"}
            onChange={(e) => onChange({ orientation: e.target.value as "horizontal" | "vertical" })}
          >
            <option value="vertical">{t("props.vertical")}</option>
            <option value="horizontal">{t("props.horizontal")}</option>
          </select>
        )}
      </>);
    }

    /* LED */
    if (obj.type === "led") {
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
      </>);
      metti("stati", <>
        {field(t("props.valueOn"),
          <BindableInput obj={obj} propName="on_value" onChange={onChange}>
            <input type="text" style={INPUT} placeholder={t("props.trueHint")}
              value={obj.on_value !== undefined ? String(obj.on_value) : ""}
              onChange={(e) => {
                const raw = e.target.value;
                const v = raw === "true" ? true : raw === "false" ? false
                  : isNaN(Number(raw)) || raw.trim() === "" ? raw : Number(raw);
                onChange({ on_value: v });
              }} />
          </BindableInput>
        )}
        {field(t("props.colorOn"),  <BindableInput obj={obj} propName="on_color" onChange={onChange}>{colorInput("on_color")}</BindableInput>)}
        {field(t("props.colorOff"), <BindableInput obj={obj} propName="off_color" onChange={onChange}>{colorInput("off_color")}</BindableInput>)}
      </>);
      metti("stile", <>
        {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 11)}</BindableInput>)}
      </>);
    }

    /* Progress bar */
    if (obj.type === "progress_bar") {
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
        {field(t("props.showValue"),
          <input type="checkbox" checked={obj.show_value !== false}
            onChange={(e) => onChange({ show_value: e.target.checked ? undefined : false })} />
        )}
      </>);
      metti("scala", <>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>Min</div><BindableInput obj={obj} propName="min" onChange={onChange}>{numInput("min", 0)}</BindableInput></div>
          <div><div style={LABEL}>Max</div><BindableInput obj={obj} propName="max" onChange={onChange}>{numInput("max", 100)}</BindableInput></div>
        </div>
        {field(t("props.unit"), <BindableInput obj={obj} propName="unit" onChange={onChange}>{unitInput()}</BindableInput>)}
        {field(t("props.decimals"), <BindableInput obj={obj} propName="decimals" onChange={onChange}>{numInput("decimals", 1)}</BindableInput>)}
      </>);
      metti("stati", <>
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 4, marginBottom: 2, fontWeight: 700 }}>{t("shell.soglie")}</div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.warnLow")}</div><BindableInput obj={obj} propName="warn_low" onChange={onChange}>{numInput("warn_low", 0)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.warnHigh")}</div><BindableInput obj={obj} propName="warn_high" onChange={onChange}>{numInput("warn_high", 0)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.alarmLow")}</div><BindableInput obj={obj} propName="alarm_low" onChange={onChange}>{numInput("alarm_low", 0)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.alarmHigh")}</div><BindableInput obj={obj} propName="alarm_high" onChange={onChange}>{numInput("alarm_high", 0)}</BindableInput></div>
        </div>
      </>);
      metti("colori", <>
        {field(t("props.colorBar"), <BindableInput obj={obj} propName="fill" onChange={onChange}>{colorInput("fill")}</BindableInput>)}
      </>);
      metti("stile", <>
        <div style={GRIGLIA_NUMERICA}>
          <div><div style={LABEL}>{t("props.fontSize")}</div><BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 11)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.labelFontSize")}</div><BindableInput obj={obj} propName="label_font_size" onChange={onChange}>{numInput("label_font_size", 11)}</BindableInput></div>
        </div>
        {/* N3 of the object style: 4 when absent, as before. */}
        {field(t("props.cornerRadius"), numInput("corner_radius", 4))}
      </>);
    }

    /* Table */
    if (obj.type === "table") {
      // F7.1 — colonne mostrate, in ordine fisso di presentazione; l'utente
      // sceglie quali accendere (le tre storiche sono il default).
      const ALL_COLS = ["label", "value", "unit", "quality", "time"] as const;
      const active = obj.table_columns ?? ["label", "value", "quality"];
      const toggleCol = (c: typeof ALL_COLS[number]) => {
        const next = active.includes(c) ? active.filter((x) => x !== c) : ALL_COLS.filter((x) => active.includes(x) || x === c);
        onChange({ table_columns: next.length > 0 ? [...next] : undefined });
      };
      metti("serie", <>
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "4px 0" }}>
          {t("props.tableHint")}
        </p>
        <span data-field="table_rows" />
        <TableRowsEditor
          rows={(obj.table_rows as TableRow[] | undefined) ?? []}
          onChange={(rows) => onChange({ table_rows: rows as SynopticObject["table_rows"] })}
        />
      </>);
      metti("stile", <>
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 4, marginBottom: 2, fontWeight: 700 }}>
          {t("props.columns")}
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {ALL_COLS.map((c) => (
            <label key={c} style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
              <input type="checkbox" checked={active.includes(c)} onChange={() => toggleCol(c)} />
              {t(`props.col_${c}`)}
            </label>
          ))}
        </div>
        {field(t("props.labelHeader"), textInput("table_label_header", t("shell.data")))}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          {/* Il ripiego e' a catena come nei due motori (22-10-2026): una
              tabella che ha ancora `table_font_size` non riceve `font_size`
              — gliel'ha impedito `riempiPredefiniti`, o si rimpicciolirebbe
              da sola — quindi senza questo il campo mostrava 11 mentre i
              due canvas disegnavano il 16 del campo vecchio. */}
          <div><div style={LABEL}>{t("props.dimensionPx")}</div>{numInput("font_size", (obj.table_font_size ?? 11))}</div>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 4 }}>
          <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
            <input type="checkbox" checked={obj.table_sortable !== false}
              onChange={(e) => onChange({ table_sortable: e.target.checked ? undefined : false })} />
            {t("props.sortable")}
          </label>
          <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
            <input type="checkbox" checked={obj.table_filterable === true}
              onChange={(e) => onChange({ table_filterable: e.target.checked || undefined })} />
            {t("props.filterRow")}
          </label>
        </div>
        {/* N3 of the object style: 4 when absent, as both engines. After
            the columns: «Columns» heads the section. */}
        {field(t("props.cornerRadius"), numInput("corner_radius", 4))}
      </>);
    }

    /* Trend */
    if (obj.type === "trend") {
      // TRACCE unificate (migrazione 2026-08-23): ogni riga è un
      // TrendTrace {tag, label, colore, stile…}. La traccia 1 non è più
      // speciale; niente più campo Tag separato né line_color.
      const traces = obj.trend_tags ?? [];
      const patchTrace = (idx: number, patch: Partial<TrendTrace>) => {
        const next = traces.map((tr, i) => (i === idx ? { ...tr, ...patch } : tr));
        onChange({ trend_tags: next });
      };
      const removeTrace = (idx: number) =>
        onChange({ trend_tags: traces.filter((_, i) => i !== idx) });
      const traceRow = (tr: TrendTrace, idx: number) => (
        <div key={idx} style={{ marginBottom: 6, padding: 4, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4 }}>
          <div style={{ display: "flex", gap: 4, marginBottom: 3, alignItems: "center" }}>
            <TagInput
              style={{ ...INPUT, flex: 1 }}
              placeholder={t("props.exBoiler")}
              value={tr.tag}
              onChange={(v) => patchTrace(idx, { tag: v })}
            />
            <input
              style={{ ...INPUT, width: 90 }}
              placeholder={t("props.traceLabel")}
              value={tr.label ?? ""}
              onChange={(e) => patchTrace(idx, { label: e.target.value || undefined })}
            />
            <button
              title={t("props.remove")}
              style={{ background: "transparent", border: "none", color: "var(--brand-danger, #ef4444)", cursor: "pointer", fontSize: 14, padding: "0 4px" }}
              onClick={() => removeTrace(idx)}
            >×</button>
          </div>
          <div style={{ display: "flex", gap: 5, alignItems: "center", flexWrap: "wrap" }}>
            <SelettoreColore
              value={estraiHex(tr.color) ?? PALETTE[idx % PALETTE.length]}
              onColore={(e) => patchTrace(idx, { color: e })}
              title={t("props.color")}
              style={{ width: 26, height: 22, padding: 1, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3 }}
            />
            <CampoNumero
              min={0.5} max={10} step={0.5}
              value={tr.width ?? 1.5}
              title={t("props.strokeWidth")}
              onTesto={(e) => patchTrace(idx, { width: e === "" ? undefined : Number(e) })}
              style={{ ...INPUT, width: 46, padding: "2px 4px" }}
            />
            <select
              value={tr.dash ?? "solid"}
              title={t("props.dashPattern")}
              onChange={(e) => patchTrace(idx, { dash: e.target.value === "solid" ? undefined : (e.target.value as TrendTrace["dash"]) })}
              style={{ ...INPUT, width: 84, padding: "2px 4px" }}
            >
              <option value="solid">{t("props.dashSolid")}</option>
              <option value="dashed">{t("props.dashDashed")}</option>
              <option value="dotted">{t("props.dashDotted")}</option>
            </select>
            <label style={{ fontSize: 10, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 2, alignItems: "center" }}>
              <input type="checkbox" checked={tr.fill ?? false} onChange={(e) => patchTrace(idx, { fill: e.target.checked || undefined })} />
              {t("props.fillArea")}
            </label>
            {tr.fill && (
              <CampoNumero
                min={0} max={1} step={0.05}
                value={tr.fill_opacity ?? 0.15}
                title={t("props.fillOpacity")}
                onTesto={(e) => patchTrace(idx, { fill_opacity: e === "" ? undefined : Number(e) })}
                style={{ ...INPUT, width: 46, padding: "2px 4px" }}
              />
            )}
            <label style={{ fontSize: 10, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 2, alignItems: "center" }}>
              <input type="checkbox" checked={tr.smooth ?? false} onChange={(e) => patchTrace(idx, { smooth: e.target.checked || undefined })} />
              {t("props.smoothCurve")}
            </label>
            <label style={{ fontSize: 10, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 2, alignItems: "center" }} title={t("props.ownScaleHint")}>
              <input type="checkbox" checked={tr.own_scale ?? false} onChange={(e) => patchTrace(idx, { own_scale: e.target.checked || undefined })} />
              {t("props.ownScale")}
            </label>
            <label style={{ fontSize: 10, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 2, alignItems: "center" }} title={t("props.traceHiddenHint")}>
              <input type="checkbox" checked={tr.hidden ?? false} onChange={(e) => patchTrace(idx, { hidden: e.target.checked || undefined })} />
              {t("props.traceHidden")}
            </label>
          </div>
        </div>
      );
      metti("serie", <>
        {/* TRACCE — la prima cosa che si configura */}
        <SottoTitolo chiave="traces" />
        <span data-field="trend_tags" />
        {traces.map(traceRow)}
        <button
          style={{ ...INPUT, cursor: "pointer", color: "var(--brand-text-subtle, #64748b)", borderStyle: "dashed", width: "100%", marginBottom: 8 }}
          onClick={() => onChange({ trend_tags: [...traces, { tag: "" }] })}
        >
          + {t("props.addTrace")}
        </button>
      </>);
      metti("scala", <>
        {field(t("props.windowS"), <BindableInput obj={obj} propName="window_s" onChange={onChange}>{numInput("window_s", 60)}</BindableInput>)}
        {field(t("props.panStepS"), numInput("pan_step_s", Math.round((obj.window_s ?? 60) * 0.25)))}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-4px 0 0" }}>
          {t("props.panStepSHint")}
        </p>
        {/* Collaudo of the dev.42 (11-12-2026): the buttons grow with the
            trend, for a finger. Same rule on LVGL (`buttonSide`). */}
        {field(t("props.trendButtonPct"), numInput("trend_button_pct", 10))}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-4px 0 0" }}>
          {t("props.trendButtonPctHint")}
        </p>
        <div style={{ ...GRIGLIA_NUMERICA, marginTop: 8 }}>
          <div><div style={LABEL}>Y min</div><BindableInput obj={obj} propName="y_min" onChange={onChange}>{numInput("y_min", 0)}</BindableInput></div>
          <div><div style={LABEL}>Y max</div><BindableInput obj={obj} propName="y_max" onChange={onChange}>{numInput("y_max", 100)}</BindableInput></div>
        </div>
        {/* La frase diceva «Lascia Y min/max a 0 per autofit», ed era
            italiano cablato **e** in disaccordo col resto: il chip accanto
            al campo dice «vuoto = auto», e `predefinitiCampi.ts` dichiara
            `{ vuoto: "adatta" }`. `TrendCanvas` accetta tutt'e due le
            forme, ma insegnarne una che nessun'altra parte
            dell'interfaccia nomina manda a indovinare. Stessa chiave di
            xy_plot, quattro righe più sotto. */}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 0" }}>
          {t("shell.leaveMinMaxEmptyTo")}
        </p>
        {/* Part 3 of docs/plans/2026-12-13-quattro-semi-in-una-sessione.md:
            the unit of the shared axis, that web and LVGL already drew. */}
        {field(t("props.trendAxisUnit"), unitInput())}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-4px 0 0" }}>
          {t("props.trendAxisUnitHint")}
        </p>
        {/* F5.2x: scala Y logaritmica (solo scala condivisa, dominio > 0). */}
        <label style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 8, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={obj.trend_log_scale ?? false}
            onChange={(e) => onChange({ trend_log_scale: e.target.checked || undefined })}
          />
          {t("shell.scalaLog")}
        </label>
        {/* Phase T4 of the trend plan: the markers of the expanded view. */}
        <SottoTitolo chiave="measureMarkers" />
        {field(t("props.trendMaxMarkers"), numInput("trend_max_markers", 2))}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-4px 0 0" }}>
          {t("props.trendMaxMarkersHint")}
        </p>
      </>);
      metti("stati", <>
        {/* Soglie warn/alarm come linee tratteggiate orizzontali (stesso
            pattern del bar chart). Valori sulla scala condivisa. */}
        <label style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 8, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={obj.trend_show_thresholds ?? false}
            onChange={(e) => onChange({ trend_show_thresholds: e.target.checked || undefined })}
          />
          {t("shell.mostraSoglie")}
        </label>
        {obj.trend_show_thresholds && (
          <>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6, marginTop: 4 }}>
              <div><div style={LABEL}>Warn min</div>{numInput("warn_low", 0)}</div>
              <div><div style={LABEL}>Warn max</div>{numInput("warn_high", 0)}</div>
              <div><div style={LABEL}>Alarm min</div>{numInput("alarm_low", 0)}</div>
              <div><div style={LABEL}>Alarm max</div>{numInput("alarm_high", 0)}</div>
            </div>
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 0" }}>
              {t("shell.thresholdsAreValuesOnThe")}
            </p>
          </>
        )}
        {/* Marker verticali agli eventi di allarme nella finestra visibile */}
        <label style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 4, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={obj.trend_show_alarm_markers ?? false}
            onChange={(e) => onChange({ trend_show_alarm_markers: e.target.checked || undefined })}
          />
          {t("shell.showAlarmEventsOnThe")}
        </label>
      </>);
      metti("colori", <>
        {field(t("props.axisColor"), <BindableInput obj={obj} propName="axis_color" onChange={onChange}>{colorInput("axis_color")}</BindableInput>)}
        {field(t("props.gridColor"), <BindableInput obj={obj} propName="grid_color" onChange={onChange}>{colorInput("grid_color")}</BindableInput>)}
      </>);
      metti("stile", <>
        {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 10)}</BindableInput>)}
        {/* Phase G1: the grid of the bar chart (trendGrid.ts). The zero line
            is off when the field is absent: the trend stays as it was. */}
        <SottoTitolo chiave="gridSection" />
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 4px" }}>
          {t("props.trendGridHint")}
        </p>
        {field(t("props.gridStyle"), (
          <select data-field="trend-grid-style" style={{ ...INPUT, cursor: "pointer" }} value={obj.grid_style ?? "lines"}
            onChange={(e) => onChange({ grid_style: e.target.value === "lines" ? undefined : (e.target.value as "dashed" | "dots" | "none") })}>
            <option value="lines">{t("props.gridLines")}</option>
            <option value="dashed">{t("props.gridDashed")}</option>
            <option value="dots">{t("props.gridDots")}</option>
            <option value="none">{t("props.gridNone")}</option>
          </select>
        ))}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.gridLineWidth")}</div>{numInput("grid_line_width", 1)}</div>
          <div><div style={LABEL}>{t("props.gridMajorEvery")}</div>{numInput("grid_major_every", 1)}</div>
        </div>
        <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center", marginTop: 4 }}>
          <input type="checkbox" data-field="trend-zero-line" checked={obj.zero_line === true}
            onChange={(e) => onChange({ zero_line: e.target.checked || undefined })} />{t("props.zeroLine")}
        </label>
        {/* Formato data/ora (asse X + tooltip) */}
        <SottoTitolo chiave="dateTimeFormat" />
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div>
            <div style={LABEL}>{t("shell.ordineData")}</div>
            <select
              style={INPUT}
              value={obj.trend_dt_date_order ?? "dmy"}
              onChange={(e) => onChange({ trend_dt_date_order: e.target.value as SynopticObject["trend_dt_date_order"] })}
            >
              <option value="dmy">{t("shell.dmy")}</option>
              <option value="mdy">{t("shell.mdy")}</option>
              <option value="ymd">{t("shell.ymd")}</option>
            </select>
          </div>
          <div>
            <div style={LABEL}>{t("shell.separatore")}</div>
            <select
              style={INPUT}
              value={obj.trend_dt_separator ?? "/"}
              onChange={(e) => onChange({ trend_dt_separator: e.target.value as SynopticObject["trend_dt_separator"] })}
            >
              <option value="/">{t("shell.sepBarra")}</option>
              <option value="-">{t("shell.sepTrattino")}</option>
              <option value=".">{t("shell.sepPunto")}</option>
            </select>
          </div>
          <div>
            <div style={LABEL}>{t("shell.formatoOra")}</div>
            <select
              style={INPUT}
              value={obj.trend_dt_time_format ?? "24h"}
              onChange={(e) => onChange({ trend_dt_time_format: e.target.value as SynopticObject["trend_dt_time_format"] })}
            >
              <option value="24h">24h</option>
              <option value="12h">12h (AM/PM)</option>
            </select>
          </div>
        </div>
        <div style={{ display: "flex", gap: 10, flexWrap: "wrap", marginTop: 6 }}>
          <label style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
            <input type="checkbox" checked={obj.trend_dt_show_year ?? false}
              onChange={(e) => onChange({ trend_dt_show_year: e.target.checked || undefined })} />
            {t("shell.mostraAnno")}
          </label>
          <label style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
            <input type="checkbox" checked={obj.trend_dt_show_seconds ?? false}
              onChange={(e) => onChange({ trend_dt_show_seconds: e.target.checked || undefined })} />
            {t("shell.mostraSecondi")}
          </label>
          <label style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
            <input type="checkbox" checked={obj.trend_dt_two_lines ?? true}
              onChange={(e) => onChange({ trend_dt_two_lines: e.target.checked })} />
            {t("shell.dataOraDueRighe")}
          </label>
          <label style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
            <input type="checkbox" checked={obj.trend_dt_always_show_date ?? false}
              onChange={(e) => onChange({ trend_dt_always_show_date: e.target.checked || undefined })} />
            {t("shell.mostraSempreData")}
          </label>
        </div>
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 0" }}>
          {t("shell.withoutAlwaysShowDateThe")}
        </p>
      </>);
      metti("serie", <>
        {/* OPC-UA historian backfill */}
        <label style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 8, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={obj.opcua_backfill ?? false}
            onChange={(e) => onChange({ opcua_backfill: e.target.checked || undefined })}
          />
          {t("shell.backfillFromOpcUaHistory")}
        </label>
      </>);
    }

    /* XY plot */
    if (obj.type === "xy_plot") {
      // COPPIE unificate (F5.3x/T-70, 2026-09-12): ogni riga è una
      // XySeries {tag, y_tag, label, colore, stile…} — stesso taglio
      // di trend_tags. Una curva di riferimento/target è una coppia
      // come le altre, marcata "dashed": nessun campo "role" a parte.
      const pairs = obj.xy_series ?? [];
      const patchPair = (idx: number, patch: Partial<XySeries>) => {
        const next = pairs.map((p, i) => (i === idx ? { ...p, ...patch } : p));
        onChange({ xy_series: next });
      };
      const removePair = (idx: number) =>
        onChange({ xy_series: pairs.filter((_, i) => i !== idx) });
      const pairRow = (p: XySeries, idx: number) => (
        <div key={idx} style={{ marginBottom: 6, padding: 4, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4 }}>
          <div style={{ display: "flex", gap: 4, marginBottom: 3, alignItems: "center" }}>
            <TagInput style={{ ...INPUT, flex: 1 }} placeholder={t("props.xTag")} value={p.tag} onChange={(v) => patchPair(idx, { tag: v })} />
            <TagInput style={{ ...INPUT, flex: 1 }} placeholder={t("props.yTag")} value={p.y_tag} onChange={(v) => patchPair(idx, { y_tag: v })} />
            <button
              title={t("props.remove")}
              style={{ background: "transparent", border: "none", color: "var(--brand-danger, #ef4444)", cursor: "pointer", fontSize: 14, padding: "0 4px" }}
              onClick={() => removePair(idx)}
            >×</button>
          </div>
          <div style={{ display: "flex", gap: 5, alignItems: "center", flexWrap: "wrap" }}>
            <input
              style={{ ...INPUT, width: 90 }}
              placeholder={t("props.traceLabel")}
              value={p.label ?? ""}
              onChange={(e) => patchPair(idx, { label: e.target.value || undefined })}
            />
            <SelettoreColore
              value={estraiHex(p.color) ?? PALETTE[idx % PALETTE.length]}
              onColore={(e) => patchPair(idx, { color: e })}
              title={t("props.color")}
              style={{ width: 26, height: 22, padding: 1, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3 }}
            />
            <CampoNumero
              min={0.5} max={10} step={0.5}
              value={p.width ?? 1.5}
              title={t("props.strokeWidth")}
              onTesto={(e) => patchPair(idx, { width: e === "" ? undefined : Number(e) })}
              style={{ ...INPUT, width: 46, padding: "2px 4px" }}
            />
            <select
              value={p.dash ?? "solid"}
              title={t("props.dashPattern")}
              onChange={(e) => patchPair(idx, { dash: e.target.value === "solid" ? undefined : (e.target.value as XySeries["dash"]) })}
              style={{ ...INPUT, width: 84, padding: "2px 4px" }}
            >
              <option value="solid">{t("props.dashSolid")}</option>
              <option value="dashed">{t("props.dashDashed")}</option>
              <option value="dotted">{t("props.dashDotted")}</option>
            </select>
          </div>
        </div>
      );
      metti("serie", <>
        <SottoTitolo chiave="xyPairs" />
        <span data-field="xy_series" />
        {pairs.map(pairRow)}
        <button
          style={{ ...INPUT, cursor: "pointer", color: "var(--brand-text-subtle, #64748b)", borderStyle: "dashed", width: "100%", marginBottom: 8 }}
          onClick={() => onChange({ xy_series: [...pairs, { tag: "", y_tag: "" }] })}
        >
          + {t("props.addXyPair")}
        </button>
        {field(t("props.trailS"), <BindableInput obj={obj} propName="xy_trail_s" onChange={onChange}>{numInput("xy_trail_s", 30)}</BindableInput>)}
        {field(t("props.xySampleMs"), <BindableInput obj={obj} propName="xy_sample_ms" onChange={onChange}>{numInput("xy_sample_ms", 200)}</BindableInput>)}
      </>);
      metti("scala", <>
        <div style={GRIGLIA_NUMERICA}>
          <div><div style={LABEL}>X min</div><BindableInput obj={obj} propName="xy_x_min" onChange={onChange}>{numInput("xy_x_min", 0)}</BindableInput></div>
          <div><div style={LABEL}>X max</div><BindableInput obj={obj} propName="xy_x_max" onChange={onChange}>{numInput("xy_x_max", 100)}</BindableInput></div>
          <div><div style={LABEL}>Y min</div><BindableInput obj={obj} propName="xy_y_min" onChange={onChange}>{numInput("xy_y_min", 0)}</BindableInput></div>
          <div><div style={LABEL}>Y max</div><BindableInput obj={obj} propName="xy_y_max" onChange={onChange}>{numInput("xy_y_max", 100)}</BindableInput></div>
        </div>
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 0" }}>
          {t("shell.leaveMinMaxEmptyTo")}
        </p>
      </>);
      metti("testo", <>
        {field(t("props.xAxisLabel"), <BindableInput obj={obj} propName="xy_x_label" onChange={onChange}><input style={INPUT} value={obj.xy_x_label ?? ""} onChange={(e) => onChange({ xy_x_label: e.target.value || undefined })} /></BindableInput>)}
        {field(t("props.yAxisLabel"), <BindableInput obj={obj} propName="xy_y_label" onChange={onChange}><input style={INPUT} value={obj.xy_y_label ?? ""} onChange={(e) => onChange({ xy_y_label: e.target.value || undefined })} /></BindableInput>)}
      </>);
      metti("stile", <>
        {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 10)}</BindableInput>)}
      </>);
    }

    /* Image: the picture first, with «Cambia…» (the library); the URL under
       it, bindable to a tag as before (19-11-2026). */
    if (obj.type === "image") {
      metti("parametri", <>
        <div style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 4 }}>
          {obj.src ? (
            <AnteprimaImmagine
              src={obj.src}
              titolo={t("props.apriImmagine")}
              style={{
                width: 72, height: 54, objectFit: "contain", borderRadius: 4, flexShrink: 0,
                border: "1px solid var(--brand-surface, #1e293b)",
              }}
            />
          ) : (
            <div style={{ width: 72, height: 54, borderRadius: 4, border: "1px dashed var(--brand-border, #475569)", flexShrink: 0 }} />
          )}
          <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 4 }}>
            <span style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
              title={obj.src}>{obj.src ? decodeURIComponent(obj.src.split("/").pop() ?? obj.src) : t("props.imageNone")}</span>
            <button
              data-testid="image-change"
              style={{
                alignSelf: "flex-start", background: "var(--hmi-select-bg, #1e3a5f)", border: "1px solid var(--hmi-select-border, #1e40af)",
                borderRadius: 4, color: "var(--hmi-select-text, #93c5fd)", cursor: "pointer", padding: "3px 10px", fontSize: 12,
              }}
              onClick={() => setImgBrowserOpen(true)}
              title={t("props.browseImages")}
            >
              {t("props.imageChange")}
            </button>
          </div>
        </div>
        {field(t("props.imageUrl"),
          <BindableInput obj={obj} propName="src" onChange={onChange}>
            <input
              style={{ ...INPUT, flex: 1, minWidth: 0 }}
              placeholder="https://… o /images/…"
              value={obj.src ?? ""}
              onChange={(e) => onChange({ src: e.target.value || undefined })}
            />
          </BindableInput>
        )}
        {imgBrowserOpen && (
          <ImageBrowser
            mode="choose"
            onSelect={(path) => { onChange({ src: path }); }}
            onClose={() => setImgBrowserOpen(false)}
          />
        )}
      </>);
      metti("stile", <>
        {/* Adattamento al box: accanto alla sorgente, nel ramo del tipo
            (26-09-2026; prima stava in «Aspetto»). */}
        {field(t("props.imageFit"),
          <select style={{ ...INPUT, cursor: "pointer" }}
            value={obj.image_fit ?? "stretch"}
            onChange={(e) => onChange({ image_fit: e.target.value === "stretch" ? undefined : (e.target.value as "contain" | "cover") })}>
            <option value="stretch">{t("props.fitStretch")}</option>
            <option value="contain">{t("props.fitContain")}</option>
            <option value="cover">{t("props.fitCover")}</option>
          </select>
        )}
      </>);
    }

    /* Grid layout */
    if (obj.type === "grid") {
      metti("stile", <>
        <SottoTitolo chiave="gridSection" />
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "0 6px" }}>
          <div>
            <div style={LABEL}>{t("shell.righe")}</div>
            <CampoNumero
              min={1} max={20} style={INPUT}
              value={obj.grid_rows ?? 2}
              onTesto={(e) => onChange({ grid_rows: Math.max(1, Number(e)) })}
            />
          </div>
          <div>
            <div style={LABEL}>{t("props.columns")}</div>
            <CampoNumero
              min={1} max={20} style={INPUT}
              value={obj.grid_cols ?? 2}
              onTesto={(e) => onChange({ grid_cols: Math.max(1, Number(e)) })}
            />
          </div>
        </div>
        {/* F7.6 — spazio tra celle e margine interno. */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "0 6px", marginTop: 4 }}>
          <div><div style={LABEL}>{t("props.gap")}</div>{numInput("grid_gap", 0)}</div>
          <div><div style={LABEL}>{t("props.padding")}</div>{numInput("grid_padding", 0)}</div>
        </div>
        <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", marginTop: 6, cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={obj.grid_show_borders !== false}
            onChange={(e) => onChange({ grid_show_borders: e.target.checked })}
            style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
          />
          {t("shell.mostraBordi")}
        </label>
        {obj.grid_show_borders !== false && (
          <div style={{ marginTop: 4 }}>
            <div style={LABEL}>{t("props.colorBorders")}</div>
            {colorInput("grid_border_color")}
          </div>
        )}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "6px 0 0" }}>
          {t("shell.clickACellOnThe")}
        </p>
      </>);
    }

    /* Text List */
    if (obj.type === "text_list") {
      metti("stati", <>
        {textListEntriesField()}
        {field(t("props.textDefault"), <input style={INPUT} value={obj.text_list_default ?? ""} onChange={(e) => onChange({ text_list_default: e.target.value })} />)}
        {field(t("props.colorDefault"), colorInput("text_list_default_color"))}
      </>);
      metti("stile", <>
        {field(t("props.fontSize"), numInput("font_size", 16))}
        {field(t("props.alignment"), (
          <select style={INPUT} value={obj.text_anchor ?? "middle"} onChange={(e) => onChange({ text_anchor: e.target.value as any })}>
            <option value="start">{t("props.left")}</option>
            <option value="middle">{t("props.center")}</option>
            <option value="end">{t("props.right")}</option>
          </select>
        ))}
      </>);
    }

    /* State Lamp — same data model as text_list (value→label→color), shape instead of text */
    if (obj.type === "state_lamp") {
      metti("stati", <>
        {textListEntriesField()}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-2px 0 4px" }}>
          {t("props.stateLampHint")}
        </p>
      </>);
    }

    /* Bar Chart */
    if (obj.type === "bar_chart") {
      metti("serie", <>
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 6, marginBottom: 2, fontWeight: 700 }}>{t("shell.serie")}</div>
        {obj.bar_mode !== "stacked" && (
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>
            {t(obj.bar_scale === "shared" ? "props.barSharedSeriesHint" : "props.barSeriesScaleHint")}
          </p>
        )}
        <span data-field="bar_series" />
        {(obj.bar_series ?? []).map((s, i) => (
          <div key={i} style={{ display: "flex", gap: 4, marginBottom: 4, alignItems: "center", flexWrap: "wrap" }}>
            <TagInput style={{ ...INPUT, flex: 1, minWidth: 80 }} placeholder="tag" value={s.tag}
              onChange={(v) => { const next = [...(obj.bar_series ?? [])]; next[i] = { ...s, tag: v }; onChange({ bar_series: next }); }} />
            <input style={{ ...INPUT, width: 60 }} placeholder="label" value={s.label}
              onChange={(e) => { const next = [...(obj.bar_series ?? [])]; next[i] = { ...s, label: e.target.value }; onChange({ bar_series: next }); }} />
            <SelettoreColore value={estraiHex(s.color) ?? PALETTE[i % PALETTE.length]} onColore={(e) => { const next = [...(obj.bar_series ?? [])]; next[i] = { ...s, color: e }; onChange({ bar_series: next }); }}
              style={{ width: 28, height: 24, padding: 1, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3 }} />
            {/* Phase B6: the colour under zero; absent, the colour of the series. */}
            <SelettoreColore data-field-negative={i} title={t("props.barNegativeColor")}
              value={estraiHex(s.negative_color) ?? estraiHex(s.color) ?? PALETTE[i % PALETTE.length]}
              onColore={(e) => { const next = [...(obj.bar_series ?? [])]; next[i] = { ...s, negative_color: e }; onChange({ bar_series: next }); }}
              style={{ width: 28, height: 24, padding: 1, border: "1px dashed var(--brand-surface-2, #334155)", borderRadius: 3 }} />
            {s.negative_color && (
              <button style={{ ...INPUT, width: "auto", padding: "0 4px", cursor: "pointer" }} title={t("props.barNegativeColorClear")}
                onClick={() => { const next = [...(obj.bar_series ?? [])]; const { negative_color: _n, ...rest } = s; next[i] = rest; onChange({ bar_series: next }); }}>↺</button>
            )}
            {obj.bar_mode !== "stacked" && (
              <>
                <CampoNumero style={{ ...INPUT, width: 48 }} placeholder="min" value={s.min ?? ""}
                  onTesto={(e) => { const next = [...(obj.bar_series ?? [])]; next[i] = { ...s, min: e === "" ? undefined : Number(e) }; onChange({ bar_series: next }); }} />
                <CampoNumero style={{ ...INPUT, width: 48 }} placeholder="max" value={s.max ?? ""}
                  onTesto={(e) => { const next = [...(obj.bar_series ?? [])]; next[i] = { ...s, max: e === "" ? undefined : Number(e) }; onChange({ bar_series: next }); }} />
              </>
            )}
            <button style={{ ...INPUT, width: "auto", padding: "0 6px", cursor: "pointer" }}
              onClick={() => onChange({ bar_series: (obj.bar_series ?? []).filter((_, j) => j !== i) })}>✕</button>
          </div>
        ))}
        <button style={{ ...INPUT, width: "100%", cursor: "pointer", marginBottom: 4 }}
          onClick={() => onChange({ bar_series: [...(obj.bar_series ?? []), { tag: "", label: `Serie ${(obj.bar_series?.length ?? 0) + 1}` }] })}>
          {t("shell.addSeries")}
        </button>
        {/* Phase B6: one colour per series from a palette tested on the
            background of the chart (light or dark). Editor only. */}
        {(obj.bar_series?.length ?? 0) > 0 && (
          <>
            <button data-action="bar-auto-colors" style={{ ...INPUT, width: "100%", cursor: "pointer", marginBottom: 2 }}
              onClick={() => {
                const bg = estraiHex(obj.bg_color) ?? estraiHex(fromProjectStyle("bg_color"))
                  ?? predefinito("bar_chart", "bg_color") ?? sfondoPagina;
                const colors = autoSeriesColors(bg, obj.bar_series?.length ?? 0);
                onChange({ bar_series: (obj.bar_series ?? []).map((x, k) => ({ ...x, color: colors[k] })) });
              }}>
              {t("props.barAutoColors")}
            </button>
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>{t("props.barAutoColorsHint")}</p>
          </>
        )}
        {/* F7.2 — barre affiancate (storico) o impilate in una sola barra. */}
        {field(t("props.barMode"), (
          <select style={{ ...INPUT, cursor: "pointer" }} value={obj.bar_mode ?? "grouped"}
            onChange={(e) => onChange({ bar_mode: e.target.value === "grouped" ? undefined : "stacked" })}>
            <option value="grouped">{t("props.barGrouped")}</option>
            <option value="stacked">{t("props.barStacked")}</option>
          </select>
        ))}
        {/* Phase B6: the order of the bars and their track, side by side only. */}
        {obj.bar_mode === "stacked" && (
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>{t("props.barSideBySideOnlyHint")}</p>
        )}
        <fieldset disabled={obj.bar_mode === "stacked"} style={{ border: "none", padding: 0, margin: 0, opacity: obj.bar_mode === "stacked" ? 0.5 : 1 }}>
          {field(t("props.barSort"), (
            <select style={{ ...INPUT, cursor: "pointer" }} value={obj.bar_sort ?? "none"}
              onChange={(e) => onChange({ bar_sort: e.target.value === "none" ? undefined : (e.target.value as "desc" | "asc") })}>
              <option value="none">{t("props.barSortNone")}</option>
              <option value="desc">{t("props.barSortDesc")}</option>
              <option value="asc">{t("props.barSortAsc")}</option>
            </select>
          ))}
          {field(t("props.barTrack"), (
            <input type="checkbox" checked={obj.bar_track === true}
              onChange={(e) => onChange({ bar_track: e.target.checked || undefined })} />
          ))}
        </fieldset>
      </>);
      // Phase B3: the scale per series (Q28, the default) or one shared
      // round scale. The object min/max count with the shared scale and when
      // stacked; the series min/max (section «serie») when side by side.
      const barShared = obj.bar_scale === "shared";
      const barHorizontal = obj.bar_orientation === "horizontal";
      metti("scala", <>
        {field(t("props.barScale"), (
          <select style={{ ...INPUT, cursor: "pointer" }} value={barShared ? "shared" : "per_series"}
            onChange={(e) => onChange({ bar_scale: e.target.value === "shared" ? "shared" : undefined })}>
            <option value="per_series">{t("props.barScalePerSeries")}</option>
            <option value="shared">{t("props.barScaleShared")}</option>
          </select>
        ))}
        {(barShared || obj.bar_mode === "stacked") && (
          <>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
              <div><div style={LABEL}>Min</div><BindableInput obj={obj} propName="min" onChange={onChange}>{numInput("min", 0)}</BindableInput></div>
              <div><div style={LABEL}>Max</div><BindableInput obj={obj} propName="max" onChange={onChange}>{numInput("max", 100)}</BindableInput></div>
            </div>
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-2px 0 4px" }}>
              {t(barShared ? "props.barSharedRangeHint" : "props.barRangeHint")}
            </p>
          </>
        )}
        {/* With the shared scale an absent `bar_ticks` is automatic. */}
        {field(t("props.ticks"), barShared
          ? <CampoNumero style={INPUT} value={obj.bar_ticks ?? ""} placeholder={t("props.ticksAuto")}
              onTesto={(e) => onChange({ bar_ticks: e === "" ? undefined : Number(e) })} />
          : numInput("bar_ticks", 0))}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-2px 0 4px" }}>
          {t(barShared ? "props.barTicksSharedHint" : "props.barTicksHint")}
        </p>
        {field(t("props.unit"), unitInput())}
        {field(t("props.decimals"), numInput("decimals", 1))}
      </>);
      metti("stati", <>
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 2, marginBottom: 2, fontWeight: 700 }}>{t("shell.soglie")}</div>
        {/* Phase B2: the two low thresholds too. Both engines drew them, but
            the panel had no field for them. */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.warnLow")}</div><BindableInput obj={obj} propName="warn_low" onChange={onChange}>{numInput("warn_low", 0)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.warnHigh")}</div><BindableInput obj={obj} propName="warn_high" onChange={onChange}>{numInput("warn_high", 0)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.alarmLow")}</div><BindableInput obj={obj} propName="alarm_low" onChange={onChange}>{numInput("alarm_low", 0)}</BindableInput></div>
          <div><div style={LABEL}>{t("props.alarmHigh")}</div><BindableInput obj={obj} propName="alarm_high" onChange={onChange}>{numInput("alarm_high", 0)}</BindableInput></div>
        </div>
      </>);
      metti("testo", <>
        {field(t("props.yAxisLabel"), textInput("bar_y_label", ""))}
        {/* Phase B2: a box shows what the chart draws. Values, names and
            thresholds are on when the field is absent; the legend is off. */}
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {([["bar_show_values", t("props.values"), true], ["bar_show_labels", t("props.labels"), true],
            ["bar_show_thresholds", t("props.thresholdsShort"), true], ["bar_show_legend", t("props.legend"), false]] as const).map(([k, l, on]) => (
            <label key={k} style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
              <input type="checkbox" checked={on ? obj[k] !== false : obj[k] === true} onChange={(e) => onChange({ [k]: e.target.checked })} />{l}
            </label>
          ))}
        </div>
        {/* Phase B4: the angle of the names and the vertical values, with
            vertical bars only. Stacked bars have no names under the columns. */}
        {barHorizontal && (
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "4px 0 2px" }}>{t("props.barAnglesHint")}</p>
        )}
        {!barHorizontal && obj.bar_mode === "stacked" && (
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "4px 0 2px" }}>{t("props.barLabelAngleStackedHint")}</p>
        )}
        <fieldset disabled={barHorizontal || obj.bar_mode === "stacked"}
          style={{ border: 0, padding: 0, margin: 0, minWidth: 0, opacity: barHorizontal || obj.bar_mode === "stacked" ? 0.5 : 1 }}>
          {field(t("props.barLabelAngle"), (
            <select style={{ ...INPUT, cursor: "pointer" }} value={String(obj.bar_label_angle ?? 0)}
              onChange={(e) => {
                const a = Number(e.target.value);
                onChange({ bar_label_angle: a === 45 || a === 90 ? a : undefined });
              }}>
              <option value="0">0°</option>
              <option value="45">45°</option>
              <option value="90">90°</option>
            </select>
          ))}
        </fieldset>
        <fieldset disabled={barHorizontal} style={{ border: 0, padding: 0, margin: 0, minWidth: 0, opacity: barHorizontal ? 0.5 : 1 }}>
          <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center", marginTop: 4 }}>
            <input type="checkbox" checked={obj.bar_values_vertical === true}
              onChange={(e) => onChange({ bar_values_vertical: e.target.checked ? true : undefined })} />{t("props.barValuesVertical")}
          </label>
        </fieldset>
        {/* Phase B5: where the legend is, its order, its columns and the
            values. The fields work with the legend on. */}
        <SottoTitolo chiave="legendSection" />
        {obj.bar_show_legend !== true && (
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 4px" }}>{t("props.barLegendOffHint")}</p>
        )}
        <fieldset disabled={obj.bar_show_legend !== true}
          style={{ border: 0, padding: 0, margin: 0, minWidth: 0, opacity: obj.bar_show_legend === true ? 1 : 0.5 }}>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
            <div>
              <div style={LABEL}>{t("props.barLegendPosition")}</div>
              <select style={{ ...INPUT, cursor: "pointer" }} value={obj.bar_legend_position ?? "bottom"}
                onChange={(e) => onChange({ bar_legend_position: e.target.value === "bottom" ? undefined : (e.target.value as "right" | "top") })}>
                <option value="bottom">{t("props.barLegendBottom")}</option>
                <option value="right">{t("props.barLegendRight")}</option>
                <option value="top">{t("props.barLegendTop")}</option>
              </select>
            </div>
            <div>
              <div style={LABEL}>{t("props.barLegendOrder")}</div>
              <select style={{ ...INPUT, cursor: "pointer" }} value={obj.bar_legend_order ?? "rows"}
                onChange={(e) => onChange({ bar_legend_order: e.target.value === "columns" ? "columns" : undefined })}>
                <option value="rows">{t("props.barLegendRows")}</option>
                <option value="columns">{t("props.barLegendColumns")}</option>
              </select>
            </div>
          </div>
          {field(t("props.barLegendCols"), (
            <select style={{ ...INPUT, cursor: "pointer" }}
              value={typeof obj.bar_legend_columns === "number" ? String(Math.max(0, Math.min(6, Math.round(obj.bar_legend_columns)))) : ""}
              onChange={(e) => onChange({ bar_legend_columns: e.target.value === "" ? undefined : Number(e.target.value) })}>
              <option value="">{t("props.barLegendColsDefault")}</option>
              <option value="0">{t("props.barLegendColsAuto")}</option>
              {[1, 2, 3, 4, 5, 6].map((k) => <option key={k} value={String(k)}>{k}</option>)}
            </select>
          ))}
          <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center", marginTop: 4 }}>
            <input type="checkbox" checked={obj.bar_legend_values === true}
              onChange={(e) => onChange({ bar_legend_values: e.target.checked ? true : undefined })} />{t("props.barLegendValues")}
          </label>
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "4px 0 2px" }}>{t("props.barLegendTapHint")}</p>
        </fieldset>
      </>);
      // Phase B3: `axis_color` colours the numbers of the ticks, `grid_color`
      // the grid. The axis lines keep their colour.
      metti("colori", <>
        {field(t("props.tickNumbersColor"), <BindableInput obj={obj} propName="axis_color" onChange={onChange}>{colorInput("axis_color")}</BindableInput>)}
        {field(t("props.gridColor"), <BindableInput obj={obj} propName="grid_color" onChange={onChange}>{colorInput("grid_color")}</BindableInput>)}
      </>);
      // The grid needs one scale for all the bars: shared, or stacked.
      const barGridOn = barShared || obj.bar_mode === "stacked";
      metti("stile", <>
        {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 10)}</BindableInput>)}
        {field(t("props.orientation"), (
          <select style={INPUT} value={obj.bar_orientation ?? "vertical"} onChange={(e) => onChange({ bar_orientation: e.target.value as any })}>
            <option value="vertical">{t("props.vertical")}</option>
            <option value="horizontal">{t("props.horizontal")}</option>
          </select>
        ))}
        {field(t("props.barGap"), numInput("bar_gap", 0.2))}
        <SottoTitolo chiave="gridSection" />
        {!barGridOn && (
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 4px" }}>
            {t("props.barGridHint")}
          </p>
        )}
        <fieldset disabled={!barGridOn} style={{ border: 0, padding: 0, margin: 0, minWidth: 0, opacity: barGridOn ? 1 : 0.5 }}>
          {field(t("props.gridStyle"), (
            <select style={{ ...INPUT, cursor: "pointer" }} value={obj.grid_style ?? "lines"}
              onChange={(e) => onChange({ grid_style: e.target.value === "lines" ? undefined : (e.target.value as "dashed" | "dots" | "none") })}>
              <option value="lines">{t("props.gridLines")}</option>
              <option value="dashed">{t("props.gridDashed")}</option>
              <option value="dots">{t("props.gridDots")}</option>
              <option value="none">{t("props.gridNone")}</option>
            </select>
          ))}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
            <div><div style={LABEL}>{t("props.gridLineWidth")}</div>{numInput("grid_line_width", 1)}</div>
            <div><div style={LABEL}>{t("props.gridMajorEvery")}</div>{numInput("grid_major_every", 1)}</div>
          </div>
          <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center", marginTop: 4 }}>
            <input type="checkbox" checked={obj.zero_line !== false}
              onChange={(e) => onChange({ zero_line: e.target.checked ? undefined : false })} />{t("props.zeroLine")}
          </label>
        </fieldset>
      </>);
    }

    /* Pie / Donut Chart */
    if (obj.type === "pie_chart") {
      metti("serie", <>
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 6, marginBottom: 2, fontWeight: 700 }}>SLICE</div>
        <span data-field="pie_slices" />
        {(obj.pie_slices ?? []).map((s, i) => (
          <div key={i} style={{ display: "flex", gap: 4, marginBottom: 4, alignItems: "center" }}>
            <TagInput style={{ ...INPUT, flex: 1 }} placeholder="tag" value={s.tag}
              onChange={(v) => { const next = [...(obj.pie_slices ?? [])]; next[i] = { ...s, tag: v }; onChange({ pie_slices: next }); }} />
            <input style={{ ...INPUT, width: 60 }} placeholder="label" value={s.label}
              onChange={(e) => { const next = [...(obj.pie_slices ?? [])]; next[i] = { ...s, label: e.target.value }; onChange({ pie_slices: next }); }} />
            <SelettoreColore value={estraiHex(s.color) ?? PALETTE[i % PALETTE.length]} onColore={(e) => { const next = [...(obj.pie_slices ?? [])]; next[i] = { ...s, color: e }; onChange({ pie_slices: next }); }}
              style={{ width: 28, height: 24, padding: 1, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3 }} />
            <button style={{ ...INPUT, width: "auto", padding: "0 6px", cursor: "pointer" }}
              onClick={() => onChange({ pie_slices: (obj.pie_slices ?? []).filter((_, j) => j !== i) })}>✕</button>
          </div>
        ))}
        <button style={{ ...INPUT, width: "100%", cursor: "pointer" }}
          onClick={() => onChange({ pie_slices: [...(obj.pie_slices ?? []), { tag: "", label: `Slice ${(obj.pie_slices?.length ?? 0) + 1}` }] })}>
          {t("shell.addSlice")}
        </button>
      </>);
      metti("testo", <>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {[["pie_show_labels", t("props.labels")], ["pie_show_legend", t("props.legend")]].map(([k,l]) => (
            <label key={k} style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
              <input type="checkbox" checked={!!(obj as any)[k]} onChange={(e) => onChange({ [k]: e.target.checked })} />{l}
            </label>
          ))}
        </div>
        {/* F7.3 — contenuto delle etichette, unità e decimali del valore. */}
        {obj.pie_show_labels !== false && (
          <>
            {field(t("props.labelContent"), (
              <select style={{ ...INPUT, cursor: "pointer" }} value={obj.pie_label_mode ?? "percent"}
                onChange={(e) => onChange({ pie_label_mode: e.target.value === "percent" ? undefined : (e.target.value as "value" | "value_percent" | "label_percent") })}>
                <option value="percent">{t("props.labelPercent")}</option>
                <option value="value">{t("props.labelValue")}</option>
                <option value="value_percent">{t("props.labelValuePercent")}</option>
                <option value="label_percent">{t("props.labelNamePercent")}</option>
              </select>
            ))}
            {(obj.pie_label_mode ?? "percent") !== "percent" && (
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
                <div><div style={LABEL}>{t("props.unit")}</div>{unitInput()}</div>
                <div><div style={LABEL}>{t("props.decimals")}</div>{numInput("decimals", 1)}</div>
              </div>
            )}
          </>
        )}
        {(obj.pie_mode ?? "pie") === "donut" && field(t("props.textCenter"), <BindableInput obj={obj} propName="pie_center_text" onChange={onChange}>{textInput("pie_center_text", "")}</BindableInput>)}
        {(obj.pie_mode ?? "pie") === "donut" && obj.pie_center_tag && field(t("props.format"), textInput("pie_center_format", "{value}"))}
      </>);
      metti("stile", <>
        {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 10)}</BindableInput>)}
        {field(t("props.mode"), (
          <select style={INPUT} value={obj.pie_mode ?? "pie"} onChange={(e) => onChange({ pie_mode: e.target.value as any })}>
            <option value="pie">{t("props.pieFull")}</option>
            <option value="donut">{t("props.donut")}</option>
          </select>
        ))}
        {(obj.pie_mode ?? "pie") === "donut" && (
          <>
            {field(t("props.innerRadius"), <BindableInput obj={obj} propName="pie_inner_ratio" onChange={onChange}>{numInput("pie_inner_ratio", 0.5)}</BindableInput>)}
            {/* F7.3 — il foro era fisso #0f172a: su sfondo chiaro un disco nero. */}
            {field(t("props.holeColor"), colorInput("pie_hole_color"))}
          </>
        )}
        {/* F7.3 — raggruppamento delle fette piccole e fetta staccata. */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.groupBelowPct")}</div>{numInput("pie_group_below_pct", 0)}</div>
          <div><div style={LABEL}>{t("props.explodePx")}</div>{numInput("pie_explode_px", 0)}</div>
        </div>
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "-2px 0 4px" }}>
          {t("props.pieGroupHint")}
        </p>
        {!!obj.pie_group_below_pct && (
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
            <div><div style={LABEL}>{t("props.groupLabel")}</div>{textInput("pie_group_label", "altro")}</div>
            <div><div style={LABEL}>{t("props.color")}</div>{colorInput("pie_group_color")}</div>
          </div>
        )}
      </>);
    }

    /* Sparkline */
    if (obj.type === "kpi_tile") {
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
      </>);
      metti("scala", <>
        {field(t("props.unit"), <BindableInput obj={obj} propName="unit" onChange={onChange}>{unitInput()}</BindableInput>)}
        {field(t("props.decimals"), <BindableInput obj={obj} propName="decimals" onChange={onChange}>{numInput("decimals", 1)}</BindableInput>)}
        {field(t("props.kpiWindow"), numInput("spark_window_s", 3600))}
        <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}
          title={t("props.kpiShowMeanHelp")}>
          <input type="checkbox" checked={!!obj.show_mean} onChange={(e) => onChange({ show_mean: e.target.checked })} />
          {t("props.kpiShowMean")}
        </label>
      </>);
      metti("stati", <>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>Warn high</div><BindableInput obj={obj} propName="warn_high" onChange={onChange}>{numInput("warn_high", 0)}</BindableInput></div>
          <div><div style={LABEL}>Alarm high</div><BindableInput obj={obj} propName="alarm_high" onChange={onChange}>{numInput("alarm_high", 0)}</BindableInput></div>
        </div>
      </>);
      // N3 of the object style: 6 when absent, as before.
      metti("stile", field(t("props.cornerRadius"), numInput("corner_radius", 6)));
    }

    /* Energy (06-12-2026): the node, the period, the parts shown. */
    if (obj.type === "energy_view") {
      const check = (k: "energy_show_totals" | "energy_show_flow" | "energy_show_breakdown", label: string) => (
        <label key={k} style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
          <input type="checkbox" data-testid={`prop-${k}`} checked={obj[k] !== false}
            onChange={(e) => onChange({ [k]: e.target.checked ? undefined : false })}
            style={{ accentColor: "var(--brand-primary, #3b82f6)" }} />
          {label}
        </label>
      );
      metti("parametri", <>
        {!energiaDelProgetto && (
          <p style={{ fontSize: 11, color: "var(--brand-warning, #f59e0b)", margin: "0 0 4px" }}>{t("props.energyNoSection")}</p>
        )}
        {field(t("props.energyNode"), (
          <select data-testid="prop-energy-node" style={{ ...INPUT, cursor: "pointer" }} value={obj.energy_node ?? ""}
            onChange={(e) => onChange({ energy_node: e.target.value || undefined })}>
            <option value="">{t("props.energyHouse")}</option>
            {flattenEnergy(energiaDelProgetto?.consumers).map(({ node, path }) => (
              <option key={node.id} value={node.id}>{"\u00a0\u00a0".repeat(path.length - 1)}{node.name || node.id}</option>
            ))}
          </select>
        ))}
        {field(t("props.energyPeriod"), (
          <select data-testid="prop-energy-period" style={{ ...INPUT, cursor: "pointer" }} value={obj.energy_period ?? "day"}
            onChange={(e) => onChange({ energy_period: e.target.value === "day" ? undefined : e.target.value as "month" | "year" })}>
            <option value="day">{t("props.energyDay")}</option>
            <option value="month">{t("props.energyMonth")}</option>
            <option value="year">{t("props.energyYear")}</option>
          </select>
        ))}
        {check("energy_show_totals", t("props.energyShowTotals"))}
        {check("energy_show_flow", t("props.energyShowFlow"))}
        {check("energy_show_breakdown", t("props.energyShowBreakdown"))}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "4px 0 0" }}>{t("props.energyHint")}</p>
      </>);
    }

    if (obj.type === "clock") {
      metti("parametri", <>
        {field(t("props.clockFormat"), (
          <select style={{ ...INPUT, cursor: "pointer" }} value={obj.clock_formato ?? "ora"}
            onChange={(e) => onChange({ clock_formato: e.target.value as NonNullable<SynopticObject["clock_formato"]> })}>
            <option value="ora">{t("props.clockTime")}</option>
            <option value="data">{t("props.clockDate")}</option>
            <option value="data_ora">{t("props.clockDateTime")}</option>
            <option value="giorno">{t("props.clockDay")}</option>
            <option value="personalizzato">{t("props.clockCustom")}</option>
          </select>
        ))}
        {(obj.clock_formato ?? "ora") === "personalizzato" ? (
          <>
            {field(t("props.clockPattern"), textInput("clock_modello", "%A %d %B, %H:%M"))}
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>{t("props.clockPatternHint")}</p>
          </>
        ) : ["ora", "data_ora"].includes(obj.clock_formato ?? "ora") && (
          <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
            <input type="checkbox" checked={!!obj.clock_secondi}
              onChange={(e) => onChange({ clock_secondi: e.target.checked || undefined })}
              style={{ accentColor: "var(--brand-primary, #3b82f6)" }} />
            {t("props.clockSeconds")}
          </label>
        )}
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "4px 0 0" }}>{t("props.clockDeviceHint")}</p>
      </>);
      metti("stile", <>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>{t("props.dimensionPx")}</div>{numInput("font_size", 16)}</div>
          <div>
            <div style={LABEL}>{t("props.alignment")}</div>
            <select style={{ ...INPUT, cursor: "pointer" }} value={obj.text_anchor ?? "middle"}
              onChange={(e) => onChange({ text_anchor: e.target.value as "start" | "middle" | "end" })}>
              <option value="start">{t("props.left")}</option>
              <option value="middle">{t("props.center")}</option>
              <option value="end">{t("props.right")}</option>
            </select>
          </div>
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div>
            <div style={LABEL}>{t("props.weight")}</div>
            <select style={{ ...INPUT, cursor: "pointer" }} value={String(obj.font_weight ?? "normal")}
              onChange={(e) => onChange({ font_weight: e.target.value === "bold" ? "bold" : undefined })}>
              <option value="normal">{t("props.normal400")}</option>
              <option value="bold">{t("props.bold700")}</option>
            </select>
          </div>
          <div><div style={LABEL}>{t("props.colorText")}</div>{colorInput("color")}</div>
        </div>
      </>);
    }

    if (obj.type === "data_log") {
      metti("testo", <>
        {field(t("props.label"), <BindableInput obj={obj} propName="label" onChange={onChange}>{textInput("label")}</BindableInput>)}
      </>);
      metti("scala", <>
        {field(t("props.windowS"), numInput("window_s", 3600))}
        {field(t("props.decimals"), <BindableInput obj={obj} propName="decimals" onChange={onChange}>{numInput("decimals", 1)}</BindableInput>)}
      </>);
      metti("stile", <>
        {field(t("props.pageSize"), numInput("datalog_page_size", 25))}
      </>);
    }

    if (obj.type === "sparkline") {
      metti("scala", <>
        {field(t("props.windowS"), <BindableInput obj={obj} propName="spark_window_s" onChange={onChange}>{numInput("spark_window_s", 60)}</BindableInput>)}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div><div style={LABEL}>Y min</div><BindableInput obj={obj} propName="y_min" onChange={onChange}>{numInput("y_min", 0)}</BindableInput></div>
          <div><div style={LABEL}>Y max</div><BindableInput obj={obj} propName="y_max" onChange={onChange}>{numInput("y_max", 0)}</BindableInput></div>
        </div>
      </>);
      metti("colori", <>
        {field(t("props.colorLine"), colorInput("spark_color"))}
        {obj.spark_fill && field(t("props.opacityFill"), numInput("spark_fill_opacity", 0.2))}
      </>);
      metti("stile", <>
        {field(t("props.thicknessPx"), numInput("spark_stroke_width", 1.5))}
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {[["spark_fill",t("shell.riempiArea")], ["spark_show_last",t("shell.mostraUltimo")]].map(([k,l]) => (
            <label key={k} style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
              <input type="checkbox" checked={!!(obj as any)[k]} onChange={(e) => onChange({ [k]: e.target.checked })} />{l}
            </label>
          ))}
        </div>
      </>);
    }

    /* Alarm Viewer */
    if (obj.type === "alarm_viewer") {
      metti("filtro", <>
        {field(t("props.alarmIdPrefix"), <input style={INPUT} placeholder={t("props.exZone")} value={obj.alarm_viewer_id_prefix ?? ""} onChange={(e) => onChange({ alarm_viewer_id_prefix: e.target.value })} />)}
        {field(t("props.severity"), severityFilterField("alarm_viewer_severities"))}
      </>);
      // Solo in tabella: altrimenti la sezione sarebbe un titolo vuoto.
      if ((obj.alarm_viewer_mode ?? "list") === "table") metti("comando", <>
        {/* F7.5 — ACK massivo e messa in silenzio, solo in modalità tabella
            (in "list"/"banner" non c'è spazio per i comandi). */}
        {(obj.alarm_viewer_mode ?? "list") === "table" && (
          <>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 4 }}>
              <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
                <input type="checkbox" checked={!!obj.alarm_viewer_show_ack_all}
                  onChange={(e) => onChange({ alarm_viewer_show_ack_all: e.target.checked || undefined })} />
                {t("props.ackAll")}
              </label>
              <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
                <input type="checkbox" checked={!!obj.alarm_viewer_show_shelve}
                  onChange={(e) => onChange({ alarm_viewer_show_shelve: e.target.checked || undefined })} />
                {t("props.shelveBtn")}
              </label>
              {/* F7.5 — riusa `require_reason`, lo stesso campo delle scritture
                  critiche: un solo concetto "chiedi il motivo" in tutto l'editor. */}
              <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
                <input type="checkbox" checked={!!obj.require_reason}
                  onChange={(e) => onChange({ require_reason: e.target.checked || undefined })} />
                {t("props.ackReason")}
              </label>
            </div>
            {obj.alarm_viewer_show_shelve && field(t("props.shelveMinutes"), numInput("alarm_shelve_minutes", 15))}
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 4px" }}>
              {t("props.ackAllHint")}
            </p>
          </>
        )}
      </>);
      metti("colori", <>
        {field(t("props.emptyBackground"), colorInput("alarm_viewer_bg_color"))}
      </>);
      metti("stile", <>
        {field(t("props.mode"), (
          <select style={INPUT} value={obj.alarm_viewer_mode ?? "list"} onChange={(e) => onChange({ alarm_viewer_mode: e.target.value as any })}>
            <option value="list">{t("props.list")}</option>
            <option value="banner">{t("props.scrollingBanner")}</option>
            <option value="table">{t("props.table")}</option>
          </select>
        ))}
        {field(t("props.maxRows"), <BindableInput obj={obj} propName="alarm_viewer_max_rows" onChange={onChange}>{numInput("alarm_viewer_max_rows", 5)}</BindableInput>)}
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {[["alarm_viewer_show_ack",t("shell.mostraAck")], ["alarm_viewer_show_ts",t("shell.timestamp")], ["alarm_viewer_show_empty",t("shell.showEmpty")]].map(([k,l]) => (
            <label key={k} style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
              <input type="checkbox" checked={!!(obj as any)[k] || (obj as any)[k] === undefined} onChange={(e) => onChange({ [k]: e.target.checked })} />{l}
            </label>
          ))}
        </div>
      </>);
    }

    /* Storico allarmi piazzabile (F7.5) */
    if (obj.type === "alarm_history") {
      metti("filtro", <>
        <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", marginBottom: 4 }}>
          {t("props.alarmHistoryHint")}
        </div>
        {field(t("props.alarmIdFilter"),
          <input style={INPUT} placeholder={t("props.allAlarms")}
            value={obj.alarm_history_id ?? ""}
            onChange={(e) => onChange({ alarm_history_id: e.target.value || undefined })} />
        )}
      </>);
      // N3: the corner radius of the box, 4 when absent (as both engines).
      metti("stile", field(t("props.cornerRadius"), numInput("corner_radius", 4)));
    }

    /* Alarm Bell — click apre sempre il dropdown allarmi, nessuna azione configurabile */
    if (obj.type === "alarm_bell") {
      metti("filtro", <>
        <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", marginBottom: 4 }}>
          {t("props.alarmBellHint")}
        </div>
        {field(t("props.alarmIdPrefix"), <input style={INPUT} placeholder={t("props.exZone")} value={obj.alarm_bell_id_prefix ?? ""} onChange={(e) => onChange({ alarm_bell_id_prefix: e.target.value })} />)}
        {field(t("props.severity"), severityFilterField("alarm_bell_severities"))}
      </>);
      metti("comando", <>
        {/* F7.5 — segnalazione acustica. */}
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 6, marginBottom: 2, fontWeight: 700 }}>
          {t("props.sound")}
        </div>
        <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
          <input type="checkbox" checked={!!obj.alarm_bell_sound}
            onChange={(e) => onChange({ alarm_bell_sound: e.target.checked || undefined })}
            style={{ accentColor: "var(--brand-primary, #3b82f6)" }} />
          {t("props.soundEnable")}
        </label>
        {obj.alarm_bell_sound && (
          <>
            {field(t("props.soundSeverities"), severityFilterField("alarm_bell_sound_severities"))}
            {field(t("props.soundRepeatS"), numInput("alarm_bell_sound_repeat_s", 20))}
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 4px" }}>
              {t("props.soundHint")}
            </p>
          </>
        )}
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {[["alarm_bell_show_history", t("props.showHistory")], ["alarm_bell_show_shelve", t("props.showShelve")]].map(([k, l]) => (
            <label key={k} style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "flex", gap: 3, alignItems: "center" }}>
              <input type="checkbox" checked={!!(obj as any)[k] || (obj as any)[k] === undefined} onChange={(e) => onChange({ [k]: e.target.checked } as Partial<SynopticObject>)} />{l}
            </label>
          ))}
        </div>
      </>);
      metti("colori", <>
        {field(t("props.color"), <BindableInput obj={obj} propName="fill" onChange={onChange}>{colorInput("fill")}</BindableInput>)}
      </>);
    }

    /* Alarm Banner */
    if (obj.type === "alarm_banner") {
      metti("filtro", <>
        {field(t("props.alarmIdPrefix"), <input style={INPUT} placeholder={t("props.exZone")} value={obj.alarm_banner_id_prefix ?? ""} onChange={(e) => onChange({ alarm_banner_id_prefix: e.target.value })} />)}
        {field(t("props.severity"), severityFilterField("alarm_banner_severities"))}
      </>);
    }

    /* Recipe panel — lista ricette + applica, promosso dal modale fisso di RuntimeView.tsx */
    if (obj.type === "recipe_panel") {
      metti("filtro", <>
        <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", marginBottom: 4 }}>
          {t("props.recipePanelHint")}
        </div>
        {field(t("props.recipeIdPrefix"), <input style={INPUT} placeholder={t("shell.esLineaPrefisso")} value={obj.recipe_panel_id_prefix ?? ""} onChange={(e) => onChange({ recipe_panel_id_prefix: e.target.value })} />)}
      </>);
    }

    /* Symbol (built-in SCADA library + custom project symbols) */
    if (obj.type === "symbol") {
      metti("parametri", <>
        {field(t("props.symbol"),
          <SymbolGallery value={obj.symbol_id ?? "lib:process/centrifugal-pump"} onlyKindOf={obj.symbol_id ?? "lib:process/centrifugal-pump"}
            onChange={(v) => onChange({ symbol_id: v as any })} />
        )}
        <EditSymbolButton symbolId={obj.symbol_id ?? "lib:process/centrifugal-pump"} objectId={obj.id} />
        {/* Le parti vive (lancette, leve, spie) stanno in «Collegamenti» dal
            02-11-2026, con gli altri tag del simbolo. */}
        <AdattaProporzioni obj={obj} onChange={onChange} />
      </>);
      // Solo se il simbolo comanda (lo slot del comando in Collegamenti).
      if (obj.command_tag !== undefined || !!obj.assegnazioni?.length) metti("comando", <>
        {/* Stato, allarme, comando, rotazione e livello: in «Collegamenti»
            (01-11-2026). «Il simbolo comanda» è lo slot del comando. */}
        {(obj.command_tag !== undefined || !!obj.assegnazioni?.length) && (<>
          {sezioneComando}
        </>)}
      </>);
      metti("stati", <>
        <div style={(obj.symbol_states?.length ?? 0) > 0 ? { opacity: 0.45 } : undefined}>
          {(obj.symbol_states?.length ?? 0) > 0 && (
            <p style={{ fontSize: 10, color: "var(--brand-warning, #f59e0b)", margin: "0 0 4px" }}>
              {t("props.statesPrecedence")}
            </p>
          )}
          {field(t("props.colorOff"),   <BindableInput obj={obj} propName="state_off_color"   onChange={onChange}>{colorInput("state_off_color")}</BindableInput>)}
          {field(t("props.colorOn"),    <BindableInput obj={obj} propName="state_on_color"    onChange={onChange}>{colorInput("state_on_color")}</BindableInput>)}
          {field(t("props.colorAlarm"), <BindableInput obj={obj} propName="state_alarm_color" onChange={onChange}>{colorInput("state_alarm_color")}</BindableInput>)}
        </div>
        {/* F6.6: stati N — mappa valore→colore/lampeggio/label sul valore di
            state_tag (valore esatto o range, come le VOCI di text_list). */}
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 8, marginBottom: 2, fontWeight: 700 }}>
          {t("props.symbolStates")}
        </div>
        {(obj.symbol_states ?? []).map((e, i) => {
          const upd = (patch: Partial<TextListEntry>) => {
            const next = [...(obj.symbol_states ?? [])];
            next[i] = { ...e, ...patch };
            onChange({ symbol_states: next });
          };
          return (
            <div key={i} style={{ display: "flex", flexDirection: "column", gap: 3, marginBottom: 4, padding: 4, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4 }}>
              <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
                <input style={{ ...INPUT, width: 48 }} placeholder="val" value={String(e.value)}
                  onChange={(ev) => upd({ value: ev.target.value })} />
                <CampoNumero style={{ ...INPUT, width: 44 }} placeholder="min" value={e.value_min ?? ""}
                  onTesto={(ev) => upd({ value_min: ev === "" ? undefined : Number(ev) })} />
                <CampoNumero style={{ ...INPUT, width: 44 }} placeholder="max" value={e.value_max ?? ""}
                  onTesto={(ev) => upd({ value_max: ev === "" ? undefined : Number(ev) })} />
                <SelettoreColore value={estraiHex(e.color) ?? "#22c55e" /* fixed-colour */}
                  onColore={(ev) => upd({ color: ev })}
                  style={{ width: 26, height: 22, padding: 1, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3 }} />
                <button style={{ background: "transparent", border: "none", color: "var(--brand-danger, #ef4444)", cursor: "pointer" }}
                  onClick={() => onChange({ symbol_states: (obj.symbol_states ?? []).filter((_, j) => j !== i) })}>✕</button>
              </div>
              <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
                <input style={{ ...INPUT, flex: 1 }} placeholder="label" value={e.label}
                  onChange={(ev) => upd({ label: ev.target.value })} />
                <label style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", display: "flex", gap: 3, alignItems: "center" }}>
                  <input type="checkbox" checked={!!e.blink} onChange={(ev) => upd({ blink: ev.target.checked || undefined })} />
                  blink
                </label>
              </div>
            </div>
          );
        })}
        <button style={{ ...INPUT, width: "100%", cursor: "pointer", marginBottom: 4 }}
          onClick={() => onChange({ symbol_states: [...(obj.symbol_states ?? []), { value: "", label: "", color: "#22c55e" /* fixed-colour */ }] })}>
          + {t("props.addState")}
        </button>
        {/* F6.10: rotazione continua — su un simbolo di libreria solo se ha un rotore */}
        {simboloLibHa(obj, "rotor") && field(t("props.symbolSpin"), (
          <select style={{ ...INPUT, cursor: "pointer" }} value={obj.symbol_spin ?? ""}
            onChange={(e) => onChange({ symbol_spin: (e.target.value || undefined) as SynopticObject["symbol_spin"] })}>
            <option value="">{t("props.blinkOff")}</option>
            <option value="on_state">{t("props.spinOnState")}</option>
            <option value="tag">{t("props.blinkTag")}</option>
            <option value="always">{t("props.blinkAlways")}</option>
          </select>
        ))}
        {obj.symbol_spin === "tag" && <RimandoCollegamenti tag={obj.symbol_spin_tag} />}
        {obj.symbol_spin && field(t("props.spinPeriod"),
          // Legabile a un tag (14-10-2026, richiesta del maintainer): la
          // velocità di una ventola che segue il suo inverter.
          <BindableInput obj={obj} propName="symbol_spin_s" onChange={onChange}>
            {numInput("symbol_spin_s", 2)}
          </BindableInput>
        )}
      </>);
      metti("stile", <>
        <StileOggettoLib obj={obj} onChange={onChange} />
      </>);
    }

    /* Faceplate instance (parametric reusable component, defined in Config → Faceplates) */
    if (obj.type === "faceplate") metti("parametri", (() => {
      const defn = faceplates.find((f) => f.id === obj.faceplate_id);
      return (
        <>
          {field(t("props.faceplate"), (
            <select
              style={{ ...INPUT, cursor: "pointer" }}
              value={obj.faceplate_id ?? ""}
              onChange={(e) => onChange({ faceplate_id: e.target.value || undefined, faceplate_params: {} })}
            >
              <option value="">{t("props.faceplateChoose")}</option>
              {faceplates.map((f) => <option key={f.id} value={f.id}>{f.label}</option>)}
            </select>
          ))}
          {!defn && obj.faceplate_id && (
            <p style={{ fontSize: 10, color: "var(--brand-warning, #f59e0b)", margin: "2px 0 4px" }}>
              {t("props.faceplateMissing")}
            </p>
          )}
          {defn && defn.params.length > 0 && (
            <>
              <SottoTitolo chiave="faceplateParams" />
              {normalizeFaceplateParams(defn).map((p) => {
                const val = obj.faceplate_params?.[p.name] ?? "";
                const missing = !!p.required && val.trim() === "" && (p.default === undefined || p.default === "");
                const setVal = (v: string) => onChange({ faceplate_params: { ...(obj.faceplate_params ?? {}), [p.name]: v } });
                const style = { ...INPUT, borderColor: missing ? "var(--brand-danger, #ef4444)" : undefined };
                return (
                  <div key={p.name}>
                    <div style={LABEL}>
                      {p.name}{p.required ? " *" : ""}{p.type ? ` (${p.type})` : ""}
                    </div>
                    {p.type === "tag" ? (
                      <TagInput style={style} placeholder={p.default ?? ""} value={val} onChange={setVal} />
                    ) : p.type === "istanza" ? (
                      // Fase 2: il parametro vuole una **radice**
                      // composita (`motore1`), non un id qualunque; gli
                      // oggetti del faceplate ci attaccano `.velocita`.
                      // Se il tipo chiesto non ha istanze, l'elenco è
                      // vuoto e il campo lo dice invece di restare muto.
                      <SceltaIstanza valore={val} tipo={p.type_ref} onChange={setVal} style={style} />
                    ) : p.type === "color" ? (
                      <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
                        <SelettoreColore value={estraiHex(val) ?? estraiHex(p.default) ?? "#3b82f6" /* fixed-colour */}
                          onColore={(e) => setVal(e)}
                          style={{ width: 40, height: 26, padding: 1, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3 }} />
                        <input type="text" style={{ ...style, flex: 1 }} placeholder={p.default ?? ""} value={val}
                          onChange={(e) => setVal(e.target.value)} />
                      </div>
                    ) : (
                      <input type={p.type === "number" ? "number" : "text"} style={style}
                        placeholder={p.default ?? ""} value={val}
                        onChange={(e) => setVal(e.target.value)} />
                    )}
                    {missing && (
                      <div style={{ fontSize: 10, color: "var(--brand-danger-soft, #fca5a5)" }}>{t("props.paramRequired")}</div>
                    )}
                  </div>
                );
              })}
            </>
          )}
          {/* F6.4: how the content follows the instance box. Three values
              since 25-11-2026 (collaudo of 2.27.0-dev.3: stretching deformed
              the texts); `true` of the older projects shows as «stretch». */}
          {defn && field(t("props.faceplateScale"),
            <select style={INPUT} data-testid="faceplate-scale"
              value={obj.faceplate_scale === true ? "stretch" : (obj.faceplate_scale || "")}
              onChange={(e) => onChange({ faceplate_scale: (e.target.value || undefined) as SynopticObject["faceplate_scale"] })}>
              {/* With a zoom from «Change resolution» the content is not at its
                  own size: the option says by how much (review of 25-11-2026). */}
              <option value="">{typeof obj.faceplate_zoom === "number" && Number.isFinite(obj.faceplate_zoom)
                && obj.faceplate_zoom > 0 && obj.faceplate_zoom !== 1
                ? t("props.faceplateScaleNoneZoom", { zoom: Number(obj.faceplate_zoom.toFixed(3)).toLocaleString(i18n.language) })
                : t("props.faceplateScaleNone")}</option>
              <option value="stretch">{t("props.faceplateScaleStretch")}</option>
              <option value="fit">{t("props.faceplateScaleFit")}</option>
            </select>
          )}
        </>
      );
    })());

    /* ── Pipe / connector ────────────────────────────────────────────────── */
    if (obj.type === "pipe") {
      // S4 of the project object style: an absent `pipe_style` draws the one
      // of the project style. One value for the two tones of the page.
      const pipeNs = namedStyle("pipe_style");
      const pipeStile = stileTubo(pipeNs.value);
      metti("stile", <>
        {/* Routing + style */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div>
            <div style={LABEL}>{t("props.path")}</div>
            <select style={{ ...INPUT, cursor: "pointer" }}
              value={obj.routing ?? "straight"}
              onChange={(e) => onChange({ routing: e.target.value as "straight" | "orthogonal" | "diagonal" | "bezier" })}>
              <option value="straight">{t("props.straightLines")}</option>
              <option value="bezier">{t("props.curved")}</option>
              <option value="orthogonal">{t("props.ortho90")}</option>
              <option value="diagonal">{t("props.diag45")}</option>
            </select>
          </div>
          <div>
            <div style={LABEL}>{t("shell.stile")}</div>
            <select data-testid="pipe-style" style={{ ...INPUT, cursor: "pointer", ...(pipeNs.fromStyle ? { fontStyle: "italic", color: "var(--brand-text-muted, #94a3b8)" } : {}) }}
              value={pipeNs.value} title={pipeNs.fromStyle ? t("props.fromObjectStyleHint") : undefined}
              onChange={(e) => onChange({ pipe_style: namedStyleWrite(e.target.value, pipeNs) as SynopticObject["pipe_style"] })}>
              <optgroup label={t("props.stiliTubo25d")}>
                {STILI_TUBO.map((st) => <option key={st.id} value={st.id}>{namedStyleLabel(pipeNs, st.id, t(`props.stileTubo.${st.id}`))}</option>)}
              </optgroup>
              <optgroup label={t("props.stiliTuboSemplici")}>
                <option value="flat">{namedStyleLabel(pipeNs, "flat", t("props.flat"))}</option>
                <option value="tube">{namedStyleLabel(pipeNs, "tube", t("props.pipe3d"))}</option>
                <option value="wire">{namedStyleLabel(pipeNs, "wire", t("props.wire"))}</option>
              </optgroup>
            </select>
          </div>
        </div>
        {/* Thickness beside the style (phase B1, 02-12-2026): a true pixel
            width, also inside a scaled faceplate. */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <div>{field(t("props.thicknessPx"), numInput("stroke_width", 8))}</div>
          <div>{field(t("props.dashArray"), textInput("stroke_dasharray", "6,3"))}</div>
        </div>
        <AnteprimaTubo obj={obj} />
          {field(t("props.fontSize"), <BindableInput obj={obj} propName="font_size" onChange={onChange}>{numInput("font_size", 12)}</BindableInput>)}
        {/* Markers */}
        <>
        <SottoTitolo chiave="endMarker" />
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
            <div>
              <div style={LABEL}>{t("props.markerStart")}</div>
              {pipeStile ? (
                <ScegliEstremita id={`est-${obj.id}-s`} testId="estremita-inizio" stile={pipeStile}
                  stroke={obj.stroke} valore={obj.start_marker ?? "auto"}
                  opzioni={["auto", "none", ...ESTREMITA_TUBO]}
                  onChange={(v) => onChange({ start_marker: v === "auto" ? undefined : v as SynopticObject["start_marker"] })} />
              ) : (
              <select style={{ ...INPUT, cursor: "pointer" }}
                value={obj.start_marker ?? "none"}
                onChange={(e) => onChange({ start_marker: e.target.value as SynopticObject["start_marker"] })}>
                <option value="none">{t("props.noneM")}</option>
                {(["arrow", "dot", "flange"] as const).map((e) => (
                  <option key={e} value={e}>{t(`props.estremita.${e}`)}</option>
                ))}
              </select>
              )}
            </div>
            <div>
              <div style={LABEL}>{t("props.markerEnd")}</div>
              {pipeStile ? (
                <ScegliEstremita id={`est-${obj.id}-e`} testId="estremita-fine" stile={pipeStile}
                  stroke={obj.stroke} valore={obj.end_marker ?? "auto"}
                  opzioni={["auto", "none", ...ESTREMITA_TUBO]}
                  onChange={(v) => onChange({ end_marker: v === "auto" ? undefined : v as SynopticObject["end_marker"] })} />
              ) : (
              <select style={{ ...INPUT, cursor: "pointer" }}
                value={obj.end_marker ?? "none"}
                onChange={(e) => onChange({ end_marker: e.target.value as SynopticObject["end_marker"] })}>
                <option value="none">{t("props.noneM")}</option>
                {(["arrow", "dot", "flange"] as const).map((e) => (
                  <option key={e} value={e}>{t(`props.estremita.${e}`)}</option>
                ))}
              </select>
              )}
            </div>
          </div>
          {field(t("props.markerSize"), <BindableInput obj={obj} propName="marker_size" onChange={onChange}>{numInput("marker_size", 1)}</BindableInput>)}
        </>
        {/* Connection anchoring */}
        <>
        <SottoTitolo chiave="snapObjects" />
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 6px" }}>
            {t("shell.whenSetTheFirstLast")}
          </p>
          {field(t("props.capoInizio"), <CapoTubo obj={obj} capo="from" onChange={onChange} stile={INPUT} />)}
          {field(t("props.capoFine"), <CapoTubo obj={obj} capo="to" onChange={onChange} stile={INPUT} />)}
        </>
        {/* Waypoints editor */}
        <>
        <SottoTitolo chiave="waypoint" />
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>
            {t("shell.dragTheYellowPointsOn")}
          </p>
          {(obj.points ?? []).map((pt, i) => (
            <div key={i} style={{ display: "flex", gap: 4, alignItems: "center", marginBottom: 3 }}>
              <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", width: 18, flexShrink: 0 }}>{i}</span>
              <CampoNumero style={{ ...INPUT, width: 58 }} value={pt.x}
                onTesto={(e) => {
                  const pts = [...(obj.points ?? [])];
                  pts[i] = { ...pts[i], x: Number(e) };
                  onChange({ points: pts });
                }} />
              <CampoNumero style={{ ...INPUT, width: 58 }} value={pt.y}
                onTesto={(e) => {
                  const pts = [...(obj.points ?? [])];
                  pts[i] = { ...pts[i], y: Number(e) };
                  onChange({ points: pts });
                }} />
              {(obj.points ?? []).length > 2 && (
                <button style={{ ...INPUT, cursor: "pointer", padding: "2px 6px", width: 22 }}
                  title={t("props.removeWaypoint")}
                  onClick={() => {
                    const pts = (obj.points ?? []).filter((_, idx) => idx !== i);
                    onChange({ points: pts });
                  }}>−</button>
              )}
            </div>
          ))}
          <button
            style={{ ...INPUT, cursor: "pointer", width: "100%", marginTop: 2 }}
            onClick={() => {
              const pts = [...(obj.points ?? [])];
              const last = pts[pts.length - 1] ?? { x: obj.x, y: obj.y };
              pts.push({ x: last.x + 40, y: last.y });
              onChange({ points: pts });
            }}>
            {t("shell.addWaypoint")}
          </button>
        </>
      </>);
      metti("stati", <>
        {/* Fill level */}
        <>
        <SottoTitolo chiave="fluidFill" />
          <RimandoCollegamenti tag={obj.fill_level_tag} />
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
            <div>
              <div style={LABEL}>{t("props.tagScale")}</div>
              <select style={{ ...INPUT, cursor: "pointer" }}
                value={obj.fill_level_scale ?? ""}
                onChange={(e) => onChange({ fill_level_scale: (e.target.value || undefined) as "0-1" | "0-100" | undefined })}>
                <option value="">{t("props.tagScaleAuto")}</option>
                <option value="0-100">0 – 100</option>
                <option value="0-1">0.0 – 1.0</option>
              </select>
            </div>
            <div>
              <div style={LABEL}>{t("props.direction")}</div>
              <select style={{ ...INPUT, cursor: "pointer" }}
                value={obj.fill_direction ?? "start-to-end"}
                onChange={(e) => onChange({ fill_direction: e.target.value as "start-to-end" | "end-to-start" })}>
                <option value="start-to-end">{t("props.startToEnd")}</option>
                <option value="end-to-start">{t("props.endToStart")}</option>
              </select>
            </div>
          </div>
          {field(t("props.staticLevel"), numInput("fill_level", 0))}
          {field(t("props.colorFluid"), <BindableInput obj={obj} propName="fill_color" onChange={onChange}>{colorInput("fill_color")}</BindableInput>)}
        </>
        {/* State coloring */}
        <CollapsibleSection title={t("props.stateAndAlarm")} storageKey="pipe-state">
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 6 }}>
            <div>{field(t("props.off"),   <BindableInput obj={obj} propName="state_off_color"   onChange={onChange}>{colorInput("state_off_color")}</BindableInput>)}</div>
            <div>{field(t("props.on"),    <BindableInput obj={obj} propName="state_on_color"    onChange={onChange}>{colorInput("state_on_color")}</BindableInput>)}</div>
            <div>{field(t("props.alarmWord"), <BindableInput obj={obj} propName="state_alarm_color" onChange={onChange}>{colorInput("state_alarm_color")}</BindableInput>)}</div>
          </div>
        </CollapsibleSection>
          {/* F6.10: flusso animato */}
          {field(t("props.pipeFlow"),
            <input type="checkbox" checked={!!obj.pipe_flow}
              onChange={(e) => onChange({ pipe_flow: e.target.checked || undefined })} />
          )}
          {obj.pipe_flow && <RimandoCollegamenti tag={obj.pipe_flow_tag} />}
      </>);
      metti("testo", <>
        {/* The labels along the pipe (phase B3, 02-12-2026). */}
        <SottoTitolo chiave="pipeLabels" />
        <PipeLabelsEditor obj={obj} onChange={onChange} />
      </>);
      metti("colori", <>
        {field(t("props.colorPipe"), <BindableInput obj={obj} propName="stroke" onChange={onChange}>{colorInput("stroke")}</BindableInput>)}
        {/* Gradiente (tube style) */}
        {(pipeNs.value === "tube" || obj.pipe_gradient) && (
          <>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
              <div>{field(t("props.colorLight"), <BindableInput obj={obj} propName="gradient_light_color" onChange={onChange}>{colorInput("gradient_light_color")}</BindableInput>)}</div>
              <div>{field(t("props.colorDark"),  <BindableInput obj={obj} propName="gradient_dark_color" onChange={onChange}>{colorInput("gradient_dark_color")}</BindableInput>)}</div>
            </div>
          </>
        )}
          {field(t("props.labelColor"), <BindableInput obj={obj} propName="color" onChange={onChange}>{colorInput("color")}</BindableInput>)}
      </>);
    }

    // I corpi del testo dei tipi del terzo giro (25-10-2026, piano
    // 2026-10-25-corpi-e-parita-lvgl): un campo per testo, il predefinito dalla
    // tabella condivisa. In Stile, dopo i campi propri del tipo.
    metti("stile", (CORPI_DEL_TIPO[obj.type] ?? []).map(([campo, etichetta]) => (
      <div key={campo}>{field(t(etichetta),
        <BindableInput obj={obj} propName={campo} onChange={onChange}>
          {numInput(campo, Number(valorePredefinito(obj.type, campo) ?? 12))}
        </BindableInput>)}</div>
    )));
    // Il selettore dei token (T-40) inserisce {{chiave}} nel testo principale: sta
    // con il testo, dove c'è (01-11-2026; prima era l'unico resto di «Dato»).
    const selettoreToken = langKeys.length > 0 && ("text" in obj || "label" in obj || ["text","button","navbutton","led","checkbox","gauge","progress_bar","slider","symbol","bar_chart","pie_chart","alarm_viewer"].includes(obj.type)) && field(t("props.insertToken"),
      <select style={{ ...INPUT, cursor: "pointer" }} value=""
        onChange={(e) => {
          const key = e.target.value; if (!key) return;
          const fieldName = obj.type === "text" ? "text" : "label";
          const prev = (obj as unknown as Record<string, unknown>)[fieldName];
          const base = typeof prev === "string" ? prev : "";
          onChange({ [fieldName]: `${base}{{${key}}}` } as Partial<SynopticObject>);
        }}>
        <option value="">{t("props.insertTokenHint")}</option>
        {langKeys.map((k) => <option key={k} value={k}>{`{{${k}}}`}</option>)}
      </select>
    );
    if (parti.testo.length > 0 && selettoreToken) metti("testo", selettoreToken);

  return (
    <TipoOggetto.Provider value={obj.type}>
      {/* Le sezioni canoniche di T-56: ogni tipo di oggetto mostra le stesse,
       *  nello stesso ordine, e quelle che non si applicano non compaiono.
       *  Prima erano ~14 controlli sciolti per un rect e ~20 per un text,
       *  raggruppati da micro-titoli in linea ripetuti in dieci punti. */}
      {/* Identità e posizione erano due sezioni, e occupavano troppo (detto dal
          maintainer guardandole l'11-09-2026). Ora sono una sola, e le etichette
          stanno **a fianco** dei campi invece che sopra: si recuperano
          un'intestazione e tre righe di etichetta, circa 70 px — un terzo di
          quello che occupavano. Sopra i campi lunghi l'etichetta resta sopra,
          perché a pannello stretto a fianco mangerebbe larghezza al controllo. */}
      {/* La striscia fissa (01-11-2026, piano 2026-11-01-pannello-proprieta-per-
          frequenza): nome, tipo/id e X Y W H fuori dai rami, sempre in vista in
          testa alla colonna, come in Figma. Si cambiano quasi sempre trascinando
          sul canvas: un ramo intero era sprecato. `order: 0` la mette prima di
          ogni ramo (i rami partono da 100); `sticky` la tiene ferma mentre la
          colonna scorre. Il cestino sta qui, piccolo e grigio: un blocco rosso
          in fondo a ogni ramo era un incidente a portata di pollice. */}
      <div data-testid="striscia-oggetto" style={{
        order: 0, position: "sticky", top: -SPAZIO.l, zIndex: 2,
        margin: `-${SPAZIO.l}px -${SPAZIO.l}px 0`, padding: `${SPAZIO.m}px ${SPAZIO.l}px ${SPAZIO.xs}px`,
        background: PANEL.background, borderBottom: "1px solid var(--brand-surface-2, #334155)",
      }}>
        <div style={{ display: "flex", alignItems: "center", gap: SPAZIO.xs }}>
          <div style={{ flex: 1, minWidth: 0 }}>
            <RigaProprieta etichetta={t("props.name")} inLinea>
              <input
                type="text" style={INPUT}
                placeholder={obj.type}
                value={obj.name ?? ""}
                onChange={(e) => onChange({ name: e.target.value || undefined })}
              />
            </RigaProprieta>
          </div>
          <button type="button" data-testid="elimina-oggetto" onClick={onDelete}
            title={t("props.deleteObject")} aria-label={t("props.deleteObject")}
            style={{ border: "none", background: "transparent", cursor: "pointer", padding: "0 2px", marginBottom: 2,
                     fontSize: 13, color: "var(--brand-text-subtle, #94a3b8)" }}><Icona emoji="🗑" /></button>
        </div>
        <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", margin: "0 0 6px", display: "flex", gap: 6 }}>
          <span style={{ background: "var(--brand-surface, #1e293b)", padding: "1px 6px", borderRadius: 3, color: "var(--brand-text-muted, #94a3b8)", fontWeight: 600 }}>
            {obj.type}
          </span>
          <span style={{ fontFamily: FONT_IDE_MONO }}>{obj.id}</span>
        </div>
        {/* Due colonne: usa `RigaProprieta` a larghezza piena dentro ciascuna,
            per evitare overflow del pulsante BindableInput nelle celle strette. */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "0 6px" }}>
          <RigaProprieta etichetta="X" inLinea larghezzaEtichetta={14}>
            <BindableInput obj={obj} propName="x" onChange={onChange}>{numInput("x", 0)}</BindableInput>
          </RigaProprieta>
          <RigaProprieta etichetta="Y" inLinea larghezzaEtichetta={14}>
            <BindableInput obj={obj} propName="y" onChange={onChange}>{numInput("y", 0)}</BindableInput>
          </RigaProprieta>
          {isShape && (
            <>
              <RigaProprieta etichetta="W" inLinea larghezzaEtichetta={14}>
                <BindableInput obj={obj} propName="width" onChange={onChange}>{numInput("width", 100)}</BindableInput>
              </RigaProprieta>
              <RigaProprieta etichetta="H" inLinea larghezzaEtichetta={14}>
                <BindableInput obj={obj} propName="height" onChange={onChange}>{numInput("height", 50)}</BindableInput>
              </RigaProprieta>
            </>
          )}
        </div>
      </div>

      {/* Il ramo del tipo c'è per ogni oggetto (26-09-2026): per le forme tiene
          solo ciò che è proprio della forma — raggio degli angoli, estremi
          della linea — mentre colore e bordo restano in «Posizione e aspetto». */}
      {["rect", "line", "polygon", "polyline"].includes(obj.type) && (
        <CollapsibleSection title={t("props.sectionShape")} storageKey="forma" gruppo="aspetto">
          {obj.type === "polygon" && (
            <>
              {field(t("props.sides"), numInput("sides", 6))}
              <RigaProprieta etichetta={t("props.star")} inLinea>
                <input type="checkbox" checked={!!obj.star}
                  onChange={(e) => onChange({ star: e.target.checked || undefined })} />
              </RigaProprieta>
              {obj.star && field(t("props.starInner"), numInput("star_inner", 50))}
            </>
          )}
          {obj.type === "polyline" && (
            <>
              <RigaProprieta etichetta={t("props.closed")} inLinea>
                <input type="checkbox" checked={!!obj.closed}
                  onChange={(e) => onChange({ closed: e.target.checked || undefined })} />
              </RigaProprieta>
              <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>{t("props.polylinePointsHint")}</p>
              {(obj.points ?? []).map((pt, i) => (
                <div key={i} style={{ display: "flex", gap: 4, alignItems: "center", marginBottom: 2 }}>
                  <span style={{ fontSize: 10, width: 16, color: "var(--brand-text-subtle, #94a3b8)" }}>{i + 1}</span>
                  <CampoNumero style={{ ...INPUT, flex: 1 }} value={pt.x}
                    onTesto={(e) => onChange({ points: (obj.points ?? []).map((p, j) => (j === i ? { ...p, x: Number(e) } : p)) })} />
                  <CampoNumero style={{ ...INPUT, flex: 1 }} value={pt.y}
                    onTesto={(e) => onChange({ points: (obj.points ?? []).map((p, j) => (j === i ? { ...p, y: Number(e) } : p)) })} />
                  <button disabled={(obj.points ?? []).length <= 2} title={t("props.removeWaypoint")}
                    onClick={() => onChange({ points: (obj.points ?? []).filter((_, j) => j !== i) })}
                    style={{ ...INPUT, cursor: "pointer", width: 24, padding: "2px 4px", flex: "none" }}>−</button>
                </div>
              ))}
            </>
          )}
          {obj.type === "rect" && field(t("props.cornerRadius"), numInput("corner_radius", 0))}
          {obj.type === "line" && (
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "0 6px" }}>
              <RigaProprieta etichetta="X2" inLinea larghezzaEtichetta={18}>
                <BindableInput obj={obj} propName="x2" onChange={onChange}>{numInput("x2", obj.x + 100)}</BindableInput>
              </RigaProprieta>
              <RigaProprieta etichetta="Y2" inLinea larghezzaEtichetta={18}>
                <BindableInput obj={obj} propName="y2" onChange={onChange}>{numInput("y2", obj.y)}</BindableInput>
              </RigaProprieta>
            </div>
          )}
        </CollapsibleSection>
      )}

      <CollapsibleSection title={t("props.sezioneOpacitaSfondo")} storageKey="aspetto" gruppo="aspetto">
        {/* Opacità e luminosità per **ogni** tipo (26-09-2026, piano pannello-luce-
            forme): prima l'opacità stava in «Trasformazione», che esiste solo per
            14 tipi. Tutte e due si legano a un tag col 🔗 — una waveform fa il fade. */}
        {field(t("props.opacityRange"),
          <BindableInput obj={obj} propName="opacity" onChange={onChange}>
            <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
              <CampoNumero
                min={0} max={1} step={0.05}
                value={obj.opacity ?? 1}
                onTesto={(e) => onChange({ opacity: Number(e) })}
                style={{ ...INPUT, flex: 1 }}
              />
              <button
                title={t("props.resetTo1")}
                onClick={() => onChange({ opacity: undefined })}
                style={{ ...INPUT, cursor: "pointer", padding: "3px 6px", width: 28 }}
              >↺</button>
            </div>
          </BindableInput>
        )}
        {field(t("props.brightness"),
          <BindableInput obj={obj} propName="brightness" onChange={onChange}>
            <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
              <CampoNumero
                min={-100} max={100} step={5}
                value={obj.brightness ?? 0}
                onTesto={(e) => onChange({ brightness: Number(e) || undefined })}
                style={{ ...INPUT, flex: 1 }}
                title={t("props.brightnessHint")}
              />
              <button
                title={t("props.resetTo0")}
                onClick={() => onChange({ brightness: undefined })}
                style={{ ...INPUT, cursor: "pointer", padding: "3px 6px", width: 28 }}
              >↺</button>
            </div>
          </BindableInput>
        )}

        {/* Sfondo universale (colore + immagine URL) — un solo punto di
            inserimento: per estenderlo a un tipo nuovo basta aggiungerlo a
            BG_TYPES qui sotto e disegnare il layer nel suo blocco di
            SvgCanvas.tsx (bgLayer). */}
        {BG_TYPES.includes(obj.type) && (
          <>
            <SottoTitolo chiave="bgSection" />
            {/* 2026-08-23: su rect/button/navbutton/lang_button lo sfondo È il
                fill ("Colore" qui sopra): il colore doppio spariva sotto il
                corpo opaco. Resta bg_image. */}
            {/* Il ✕ che stava qui è sparito il 23-09-2026: adesso si svuota
                cancellando il testo, come in ogni altro campo colore. Averne
                uno solo che si comporta sempre uguale vale più di una
                scorciatoia che c'era su un campo su venti. */}
            {/* The lang_button has no «Colore»: its `bg_color` is the surface
                of the inactive button, on both engines (S3 of the object style). */}
            {!["rect", "button", "navbutton"].includes(obj.type)
              && field(t("props.bgColor"), colorInput("bg_color"))}
            {/* The image object has no background image any more (19-11-2026):
                a picture uploaded here went BEHIND an empty image. One that
                has it keeps it, read-only, with «Togli». */}
            {obj.type === "image" && obj.bg_image && field(t("props.bgImage"),
              <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                <span style={{ flex: 1, minWidth: 0, fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", overflow: "hidden", textOverflow: "ellipsis" }}
                  title={t("props.bgImageOnImage")}>{obj.bg_image}</span>
                <button style={{ ...INPUT, width: "auto", flex: "none", cursor: "pointer" }} data-testid="bg-image-remove"
                  onClick={() => onChange({ bg_image: undefined, bg_image_opacity: undefined })}>{t("props.sfondoAreaTogli")}</button>
              </div>
            )}
            {obj.type !== "image" && field(t("props.bgImage"),
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                  <input
                    type="text" style={INPUT} placeholder="https://… / /api/project/images/…"
                    value={obj.bg_image ?? ""}
                    onChange={(e) => onChange({ bg_image: e.target.value || undefined })}
                  />
                  <button
                    style={{ ...INPUT, cursor: "pointer", whiteSpace: "nowrap", width: "auto", flex: "none", opacity: bgUploading ? 0.6 : 1 }}
                    disabled={bgUploading}
                    title={t("props.bgUploadHint")}
                    onClick={() => bgFileRef.current?.click()}
                  >{bgUploading ? "…" : t("props.bgUpload")}</button>
                </div>
                <input
                  ref={bgFileRef}
                  type="file"
                  accept=".png,.jpg,.jpeg,.gif,.svg,.webp"
                  style={{ display: "none" }}
                  onChange={async (e) => {
                    const f = e.target.files?.[0];
                    e.target.value = "";
                    if (!f) return;
                    // The card of the image library (19-11-2026): the name
                    // taken is asked, not overwritten, and a big photo is optimised.
                    setBgUploading(true);
                    const taken = await api.listProjectImages().then((l) => l.map((im) => im.name)).catch(() => []);
                    setBgUploadFiles({ files: [f], taken });
                  }}
                />
                {bgUploadFiles && (
                  <UploadImage files={bgUploadFiles.files} taken={bgUploadFiles.taken}
                    onCancel={() => { setBgUploadFiles(null); setBgUploading(false); }}
                    onDone={(up) => {
                      setBgUploadFiles(null);
                      setBgUploading(false);
                      setProjectImages(null); // ricarica la lista al prossimo focus
                      if (up[0]) onChange({ bg_image: up[0].url });
                    }} />
                )}
                <select
                  style={{ ...INPUT, cursor: "pointer" }}
                  value=""
                  onFocus={() => {
                    if (projectImages === null) {
                      api.listProjectImages().then(setProjectImages).catch(() => setProjectImages([]));
                    }
                  }}
                  onChange={(e) => {
                    if (e.target.value) onChange({ bg_image: `/api/project/images/${e.target.value}` });
                    e.target.value = "";
                  }}
                >
                  <option value="">{t("props.bgPickUploaded")}</option>
                  {(projectImages ?? []).map((im) => (
                    <option key={im.name} value={im.name}>{im.name} ({Math.round(im.size_bytes / 1024)} KB)</option>
                  ))}
                </select>
              </div>
            )}
            {/* Fase 3 dello slider (30-10-2026), ma per tutti: l'immagine in
                trasparenza. Solo quando un'immagine c'è. */}
            {obj.bg_image && field(t("props.bgImageOpacity"), numInput("bg_image_opacity", 100))}
          </>
        )}
      </CollapsibleSection>

      {/* «Collegamenti» (01-11-2026, piano 2026-11-01-pannello-proprieta-per-
          frequenza): tutti i tag dell'oggetto, i riepiloghi dei tag in lista e i
          🔗 dei campi. La tabella degli slot (`slotTag.ts`) è la sola fonte. */}
      <CollapsibleSection title={t("props.sectionCollegamenti")} storageKey="collegamenti" gruppo="funzione"
        alias={t("props.filtro.aliasCollegamenti")}>
        <Collegamenti key={obj.id} obj={obj} onChange={onChange} stileCampo={INPUT} mixedKeys={mixedKeys} />
      </CollapsibleSection>

      {/* Le sezioni proprie del tipo (01-11-2026, fase 3 del piano
          2026-11-01-pannello-proprieta-per-frequenza): quello che stava in
          un'unica «Parametri» ora sta in sezioni che dicono cosa contengono, e
          ognuna nel suo ramo. I pezzi li mettono i tipi, qui sopra il `return`. */}
      {SEZIONI_TIPO.map(({ chiave, titolo, gruppo }) => parti[chiave].length > 0 && (
        <CollapsibleSection key={chiave} title={t(titolo)} storageKey={chiave} gruppo={gruppo}>{parti[chiave]}</CollapsibleSection>
      ))}

      {/* ── Le sezioni trasversali, nell'ordine canonico di T-56 (7→13):
       *  Movimento, Trasformazione, Layer, Eventi, Sicurezza, Qualità,
       *  Binding attivi. Ogni tipo di oggetto le mostra nello stesso ordine,
       *  così chi cambia oggetto ritrova le cose dove le aveva lasciate. */}
      {/* F6.10 — MOVIMENTO su percorso (universale) */}
      <CollapsibleSection
        title={t("props.motion")}
        storageKey="motion" gruppo="comportamento"
        headerExtra={obj.motion_tag ? <span style={{ fontSize: 10, color: "var(--brand-primary-testo, #3b82f6)", fontWeight: 700 }}>●</span> : undefined}
      >
        {/* T-53 — fuori dalla guardia su `motion_tag`: il tracciato è
            geometria e si disegna prima di scegliere la variabile che lo
            percorre, che è l'ordine in cui si lavora davvero. */}
        <label style={{ display: "flex", alignItems: "center", gap: SPAZIO.s, cursor: "pointer", marginBottom: SPAZIO.xs }}>
          <input type="checkbox" checked={mostraTracciato}
            onChange={(e) => setMostraTracciato(e.target.checked)} />
          <span style={{ fontSize: TESTO.etichetta, color: "var(--brand-text-muted, #94a3b8)" }}>
            {t("props.motionShowTrack")}
          </span>
        </label>
        <RimandoCollegamenti tag={obj.motion_tag} />
        {obj.motion_tag && (
          <>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
              <div><div style={LABEL}>Min</div>{numInput("motion_min", 0)}</div>
              <div><div style={LABEL}>Max</div>{numInput("motion_max", 100)}</div>
            </div>
            {field(t("props.motionAnchor"), (
              <select style={{ ...INPUT, cursor: "pointer" }} value={obj.motion_anchor ?? "center"}
                onChange={(e) => onChange({ motion_anchor: e.target.value === "center" ? undefined : "top_left" })}>
                <option value="center">{t("props.anchorCenter")}</option>
                <option value="top_left">{t("props.anchorTopLeft")}</option>
              </select>
            ))}
            {(() => {
              // 2026-08-23: waypoint come TABELLA (x/y editabili, ✕) +
              // pulsante di cattura ＋ che prende le coordinate cliccando
              // sul canvas (Esc o ri-click per uscire).
              const pts = obj.motion_path ?? [];
              const setPts = (next: { x: number; y: number }[]) =>
                onChange({ motion_path: next.length > 0 ? next : undefined });
              const capturing = capturePathTarget === obj.id;
              return (
                // T-53 — la tabella è **chiusa di default**: dopo che i
                // crocini si trascinano sul canvas serve solo per correggere
                // un punto digitando le cifre, e aperta occupava il pannello
                // per una cosa che si fa di rado.
                <>
                <SottoTitolo chiave="motionCoordinates" />
                <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>{t("props.motionCoordinatesHint")}</p>
                <div style={{ marginBottom: 4 }}>
                  <div style={{ ...LABEL, display: "flex", alignItems: "center", gap: 6 }}>
                    {t("props.motionPathTable")}
                    <button
                      title={t("props.motionCapture")}
                      onClick={() => setCapturePathTarget(capturing ? null : obj.id)}
                      style={{
                        marginLeft: "auto", cursor: "pointer", borderRadius: 4, fontSize: 12,
                        padding: "1px 8px", border: "1px solid",
                        borderColor: capturing ? "var(--brand-warning, #f59e0b)" : "var(--brand-surface-2, #334155)",
                        background: capturing ? "var(--hmi-warning-bg, #3f2d10)" : "var(--brand-bg, #0f172a)",
                        color: capturing ? "var(--brand-warning-soft, #fbbf24)" : "var(--brand-text-muted, #94a3b8)",
                      }}
                    >＋ {capturing ? t("props.motionCapturing") : t("props.motionCaptureBtn")}</button>
                  </div>
                  <table style={{ width: "100%", borderCollapse: "collapse", fontSize: 11 }}>
                    <thead>
                      <tr style={{ color: "var(--brand-text-subtle, #64748b)" }}>
                        <th style={{ textAlign: "left", fontWeight: 600, padding: "1px 4px", width: 22 }}>#</th>
                        <th style={{ textAlign: "left", fontWeight: 600, padding: "1px 4px" }}>X</th>
                        <th style={{ textAlign: "left", fontWeight: 600, padding: "1px 4px" }}>Y</th>
                        <th style={{ width: 22 }} />
                      </tr>
                    </thead>
                    <tbody>
                      {pts.map((p, i) => (
                        <tr key={i}>
                          <td style={{ padding: "1px 4px", color: "var(--brand-text-subtle, #64748b)" }}>{i + 1}</td>
                          <td style={{ padding: "1px 2px" }}>
                            <CampoNumero style={{ ...INPUT, padding: "1px 4px", fontSize: 11 }} value={p.x}
                              onFocus={() => setMotionMarker(p)}
                              onBlur={() => setMotionMarker(null)}
                              onTesto={(e) => {
                                const x = Number(e);
                                setMotionMarker({ x, y: p.y });
                                setPts(pts.map((q, j) => (j === i ? { ...q, x } : q)));
                              }} />
                          </td>
                          <td style={{ padding: "1px 2px" }}>
                            <CampoNumero style={{ ...INPUT, padding: "1px 4px", fontSize: 11 }} value={p.y}
                              onFocus={() => setMotionMarker(p)}
                              onBlur={() => setMotionMarker(null)}
                              onTesto={(e) => {
                                const y = Number(e);
                                setMotionMarker({ x: p.x, y });
                                setPts(pts.map((q, j) => (j === i ? { ...q, y } : q)));
                              }} />
                          </td>
                          <td style={{ textAlign: "center" }}>
                            <button style={{ background: "transparent", border: "none", color: "var(--brand-danger, #ef4444)", cursor: "pointer" }}
                              onClick={() => setPts(pts.filter((_, j) => j !== i))}>✕</button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                  <button
                    style={{ ...INPUT, cursor: "pointer", width: "100%", marginTop: 2, fontSize: 11, color: "var(--brand-text-subtle, #64748b)", borderStyle: "dashed" }}
                    onClick={() => setPts([...pts, { x: (pts[pts.length - 1]?.x ?? obj.x) + 50, y: pts[pts.length - 1]?.y ?? obj.y }])}
                  >+ {t("props.motionAddRow")}</button>
                </div>
                </>
              );
            })()}
            <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>
              {t("props.motionHint")}
            </p>
          </>
        )}
      </CollapsibleSection>

      <AreaAnchorSection obj={obj} onChange={onChange} />

      {/* ── Cross-cutting: rotation / flip / opacity (advanced, collapsed) */}
      {SUPPORTS_TRANSFORM.has(obj.type) && (
        <CollapsibleSection title={t("props.transform")} storageKey="transform" gruppo="aspetto">
          {field(t("props.rotationDeg"),
            <BindableInput obj={obj} propName="rotation" onChange={onChange}>
              <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
                <CampoNumero
                  value={obj.rotation ?? 0}
                  onTesto={(e) => onChange({ rotation: Number(e) || 0 })}
                  style={{ ...INPUT, flex: 1 }}
                />
                <button
                  title={t("props.resetTo0deg")}
                  onClick={() => onChange({ rotation: undefined })}
                  style={{ ...INPUT, cursor: "pointer", padding: "3px 6px", width: 28 }}
                >↺</button>
              </div>
            </BindableInput>
          )}
          <div style={{ display: "flex", gap: 12, marginTop: 4 }}>
            <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={!!obj.flip_h}
                onChange={(e) => onChange({ flip_h: e.target.checked || undefined })}
                style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
              />
              {t("shell.flipOrizz")}
            </label>
            <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={!!obj.flip_v}
                onChange={(e) => onChange({ flip_v: e.target.checked || undefined })}
                style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
              />
              {t("shell.flipVert")}
            </label>
          </div>
          {field(t("props.transitionMs"),
            <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
              <CampoNumero
                min={0} max={5000} step={50}
                value={obj.transition_duration_ms ?? 0}
                onTesto={(e) => onChange({ transition_duration_ms: Number(e) || undefined })}
                style={{ ...INPUT, flex: 1 }}
              />
              <button
                title={t("props.disableAnim")}
                onClick={() => onChange({ transition_duration_ms: undefined })}
                style={{ ...INPUT, cursor: "pointer", padding: "3px 6px", width: 28 }}
              >↺</button>
            </div>
          )}
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>
            {t("shell.0NoAnimationAnimatesBound")}
          </p>
        </CollapsibleSection>
      )}

      {/* ── Cross-cutting: layer & visibility (advanced, collapsed) ─── */}
      <CollapsibleSection title={t("props.layerVisibility")} storageKey="layer" gruppo="aspetto">
        {ordineLivelli}
        <div style={{ display: "grid", gridTemplateColumns: "1fr auto auto", gap: 4, alignItems: "end" }}>
          <div><div style={LABEL}>z-index</div><BindableInput obj={obj} propName="z_index" onChange={onChange}>{numInput("z_index", 0)}</BindableInput></div>
          <button
            title={t("props.sendBackward")}
            onClick={() => onChange({ z_index: (obj.z_index ?? 0) - 1 })}
            style={{ ...INPUT, cursor: "pointer", padding: "3px 8px", height: 26 }}
          >▼</button>
          <button
            title={t("props.bringForward")}
            onClick={() => onChange({ z_index: (obj.z_index ?? 0) + 1 })}
            style={{ ...INPUT, cursor: "pointer", padding: "3px 8px", height: 26 }}
          >▲</button>
        </div>
        <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", marginTop: 4, cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={obj.visible !== false}
            onChange={(e) => onChange({ visible: e.target.checked })}
            style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
          />
          {t("shell.visibileStatico")}
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", marginTop: 4, cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={obj.locked === true}
            onChange={(e) => onChange({ locked: e.target.checked ? true : undefined })}
            style={{ accentColor: "var(--brand-warning, #f59e0b)" }}
          />
          {t("shell.bloccato")}
        </label>
        <div>
          <div style={LABEL}>{t("props.tagVisOverride")}</div>
          <RimandoCollegamenti tag={obj.visible_tag} />
        </div>
      </CollapsibleSection>

      {/* ── Event scripts (advanced, collapsed) ─────────────────────── */}
      {/* Not for `grid`: it dispatches on_press_fn/on_release_fn per-cell
       *  (GridCell, edited in that object's own panel below), not at the
       *  object level — SvgCanvas.tsx's press/release dispatcher explicitly
       *  skips grid objects, so obj.on_press_fn/on_release_fn here would be
       *  dead config a user could set but that would never fire. */}
      {obj.type !== "grid" && (
        <CollapsibleSection
          title={t("props.events")}
          storageKey="events" gruppo="comportamento"
          headerExtra={
            (obj.on_press_fn || obj.on_release_fn)
              ? <span style={{ fontSize: 10, color: "var(--brand-primary-testo, #3b82f6)", fontWeight: 700 }}>
                  ({(obj.on_press_fn ? 1 : 0) + (obj.on_release_fn ? 1 : 0)})
                </span>
              : null
          }
        >
          <EventFunctionPicker
            label="On press"
            fnName={obj.on_press_fn}
            args={obj.on_press_args}
            functions={functions}
            onChange={(fn, args) => onChange({ on_press_fn: fn, on_press_args: args })}
          />
          <EventFunctionPicker
            label="On release"
            fnName={obj.on_release_fn}
            args={obj.on_release_args}
            functions={functions}
            onChange={(fn, args) => onChange({ on_release_fn: fn, on_release_args: args })}
          />
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>
            {t("shell.definisciFunzioni")}
          </p>
        </CollapsibleSection>
      )}

      {/* F3 — SICUREZZA: gating per ruolo + conferma comando, universali. */}
      <CollapsibleSection
        title={t("props.sectionAccesso")}
        storageKey="security" gruppo="funzione"
        headerExtra={
          (obj.min_role || obj.require_confirm)
            ? <span style={{ fontSize: 10, color: "var(--brand-warning, #f59e0b)", fontWeight: 700 }}>●</span>
            : undefined
        }
      >
        {/* **Il minimo che l'oggetto eredita dalla variabile** (26-10-2026).
            Il campo nasceva vuoto e sembrava dire «aperto a chiunque», mentre
            il tag sotto chiedeva Operator — che è il default di un tag senza
            soglia. Il maintainer ci è inciampato con uno slider che chiedeva
            il login senza che niente nell'oggetto lo facesse prevedere.

            Salire è libero: l'oggetto può restringere. **Scendere sotto la
            variabile non apre niente**, perché la soglia che il server fa
            rispettare è quella del tag e l'oggetto vive solo
            nell'interfaccia. Per questo si può fare, ma lo si conferma: la
            conferma non protegge da un danno, dice una verità che altrimenti
            si scopre davanti al pannello. */}
        {(() => {
          const ereditata = sogliaEreditata(tagsDelProgetto, obj, tipiDelProgetto);
          const scende = (v: string) =>
            ereditata !== undefined && (v === "" || rangoRuolo(v) < rangoRuolo(ereditata));
          return field(t("props.minRole"), (
            <select style={{ ...INPUT, cursor: "pointer" }} value={obj.min_role ?? ""}
              onChange={async (e) => {
                const v = e.target.value;
                if (scende(v) && !(await conferma({ testo: t("props.minRoleSottoVariabile", { ruolo: ereditata }) }))) return;
                onChange({ min_role: (v || undefined) as SynopticObject["min_role"] });
              }}>
              <option value="">
                {ereditata ? t("props.minRoleDallaVariabile", { ruolo: ereditata }) : t("props.minRoleNone")}
              </option>
              <option value="Viewer">Viewer</option>
              <option value="Operator">Operator</option>
              <option value="Supervisor">Supervisor</option>
              <option value="Admin">Admin</option>
            </select>
          ));
        })()}
        {/* Senza utenti nel progetto l'autenticazione inietta un Admin
            sintetico (`router.rs`), quindi **chiunque** è Admin e il ruolo
            minimo non nega niente a nessuno. Il gating è corretto e resta
            com'è: manca solo qualcuno che lo dica, altrimenti sembra un
            difetto del gating invece della conseguenza ovvia del no-auth.

            Il segnale è `progettoHaUtenti` e non il token: dal 14-09-2026
            l'IDE non si autentica comunque, quindi il token direbbe «no-auth»
            anche su un progetto che gli utenti ce li ha. Vedi
            `avvisoRuoloMinimo`. */}
        <PermessoTagNota obj={obj} progettoHaUtenti={progettoHaUtenti} />
        {avvisoRuoloMinimo(progettoHaUtenti, obj.min_role) && (
          <p style={{ fontSize: 10, color: "var(--brand-warning-soft, #fbbf24)", margin: "2px 0 6px", lineHeight: 1.4 }}>
            {t("props.minRoleNoAuthWarning")}
          </p>
        )}
        {obj.min_role && field(t("props.minRoleEffect"), (
          <select style={{ ...INPUT, cursor: "pointer" }} value={obj.min_role_effect ?? "disable"}
            onChange={(e) => onChange({ min_role_effect: e.target.value === "disable" ? undefined : "hide" })}>
            <option value="disable">{t("props.effectDisable")}</option>
            <option value="hide">{t("props.effectHide")}</option>
          </select>
        ))}
        {field(t("props.requireConfirm"),
          <input type="checkbox" checked={!!obj.require_confirm}
            onChange={(e) => onChange({ require_confirm: e.target.checked || undefined })} />
        )}
        {obj.require_confirm && field(t("props.confirmMessage"),
          textInput("confirm_message", t("props.confirmMessagePh"))
        )}
        {field(t("props.critical"),
          <input type="checkbox" checked={!!obj.critical}
            onChange={(e) => onChange({ critical: e.target.checked || undefined })} />
        )}
        {obj.critical && field(t("props.requireReason"),
          <input type="checkbox" checked={!!obj.require_reason}
            onChange={(e) => onChange({ require_reason: e.target.checked || undefined })} />
        )}
      </CollapsibleSection>

      {/* ── La qualità del dato (01-11-2026): sotto «Collegamenti», e solo
          quando c'è il tag che la alimenta. Il «Tag di stato» che stava qui per
          i tipi senza un dato primario è uno slot di «Collegamenti». A faceplate
          shows the worst quality of the tags it reads (28-11-2026): the section
          is there for it too, so «none» can be set. */}
      {(obj.tag || obj.type === "faceplate" || obj.type === "bar_chart") && <CollapsibleSection
        title={t("props.qualityIndicator")}
        storageKey="quality" gruppo="funzione"
      >
        {/* Phase B6: a bar chart has the quality of each bar, without a
            status tag too: the Bad mark and the age apply to each bar. The
            quality dot needs the status tag. */}
        {obj.type === "bar_chart" && (
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>{t("props.barQualityHint")}</p>
        )}
        {(obj.tag || obj.type === "faceplate") && (
          <>
            <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={dotDefaultOn ? obj.quality_dot !== false : obj.quality_dot === true}
                onChange={(e) => onChange({
                  // F4.3: sui tipi col QDot integrato il default resta ON
                  // (undefined=on, false=off); sugli altri è opt-in esplicito
                  // (true=on, undefined=off) — così le pagine esistenti non
                  // si riempiono di pallini a sorpresa.
                  quality_dot: dotDefaultOn
                    ? (e.target.checked ? undefined : false)
                    : (e.target.checked ? true : undefined),
                })}
                style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
              />
              {t("shell.showQualityIndicator")}
            </label>
            {/* I colori solo col pallino acceso (01-11-2026): prima comparivano
                anche a casella spenta sui tipi senza il pallino integrato, e la
                qualità occupava otto righe in testa al ramo della funzione. */}
            {(dotDefaultOn ? obj.quality_dot !== false : obj.quality_dot === true) && (
              <>
                {field(t("props.colorGood"),    colorInput("quality_dot_good_color"))}
                {field(t("props.colorUncertain"), colorInput("quality_dot_uncertain_color"))}
                {field(t("props.colorBad"),    colorInput("quality_dot_bad_color"))}
              </>
            )}
          </>
        )}
        {(
          <>
            {/* F4.2/F4.3: alarm border and stale (opt-in); the Bad mark is on by default since part C (24-11-2026) */}
            {obj.tag && field(t("props.showAlarmState"),
              <input type="checkbox" checked={!!obj.show_alarm_state}
                onChange={(e) => onChange({ show_alarm_state: e.target.checked || undefined })} />
            )}
            {field(t("props.badValueGray"),
              <input type="checkbox" checked={obj.bad_value_style !== "none"}
                onChange={(e) => onChange({ bad_value_style: e.target.checked ? undefined : "none" })} />
            )}
            {field(t("props.staleAfterS"), numInput("stale_after_s", 0))}
          </>
        )}
      </CollapsibleSection>}

      {/* F4.1: lampeggio universale — anche senza tag (modalità fissa/tag).
          Dal 01-11-2026 è un effetto, nel comportamento; il suo tag sta in
          «Collegamenti». */}
      <CollapsibleSection title={t("props.blinkMode")} storageKey="lampeggio" gruppo="comportamento">
        {field(t("props.blinkMode"), (
          <select style={{ ...INPUT, cursor: "pointer" }} value={obj.blink_mode ?? ""}
            onChange={(e) => onChange({ blink_mode: (e.target.value || undefined) as SynopticObject["blink_mode"] })}>
            <option value="">{t("props.blinkOff")}</option>
            <option value="always">{t("props.blinkAlways")}</option>
            <option value="tag">{t("props.blinkTag")}</option>
            <option value="alarm">{t("props.blinkAlarm")}</option>
          </select>
        ))}
        {obj.blink_mode === "tag" && <RimandoCollegamenti tag={obj.blink_tag} />}
        {obj.blink_mode && field(t("props.blinkStyle"),
          <select style={{ ...INPUT, cursor: "pointer" }} value={obj.blink_style ?? "step"}
            onChange={(e) => onChange({ blink_style: e.target.value === "fade" ? "fade" : undefined })}>
            <option value="step">{t("props.blinkStep")}</option>
            <option value="fade">{t("props.blinkFade")}</option>
          </select>
        )}
        {obj.blink_mode && field(t("props.blinkRate"), numInput("blink_rate_ms", 800))}
        {obj.blink_mode && obj.blink_style === "fade" && field(t("props.blinkFadeDepth"), numInput("blink_fade_depth", -60))}
      </CollapsibleSection>



    </TipoOggetto.Provider>
  );
}

// ── RadioOptionsEditor ────────────────────────────────────────────────────────

function RadioOptionsEditor({
  options,
  onChange,
}: {
  options: RadioOption[];
  onChange: (opts: RadioOption[]) => void;
}) {
  const { t } = useTranslation();
  const update = (i: number, patch: Partial<RadioOption>) =>
    onChange(options.map((o, idx) => (idx === i ? { ...o, ...patch } : o)));

  const parseVal = (raw: string): string | number | boolean =>
    raw === "true" ? true : raw === "false" ? false
      : raw.trim() !== "" && !isNaN(Number(raw)) ? Number(raw) : raw;

  return (
    <div>
      <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 4, marginBottom: 4, fontWeight: 700 }}>
        {t("shell.opzioniRadio")}
      </div>
      {options.map((opt, i) => (
        <div key={i} style={{ display: "flex", gap: 4, marginBottom: 4, alignItems: "center" }}>
          <input
            type="text"
            placeholder={t("props.label")}
            style={{ ...INPUT, flex: 1 }}
            value={opt.label}
            onChange={(e) => update(i, { label: e.target.value })}
          />
          <input
            type="text"
            placeholder={t("props.value")}
            style={{ ...INPUT, flex: 1 }}
            value={String(opt.value)}
            onChange={(e) => update(i, { value: parseVal(e.target.value) })}
          />
          <button
            style={{ background: "transparent", border: "none", color: "var(--brand-danger, #ef4444)", cursor: "pointer", fontSize: 14, padding: "0 2px" }}
            onClick={() => onChange(options.filter((_, idx) => idx !== i))}
          >
            ×
          </button>
        </div>
      ))}
      <button
        style={{ ...INPUT, cursor: "pointer", color: "var(--brand-text-subtle, #64748b)", borderStyle: "dashed", width: "100%" }}
        onClick={() => onChange([...options, { label: `Opzione ${options.length + 1}`, value: String(options.length + 1) }])}
      >
        {t("shell.addOption")}
      </button>
    </div>
  );
}

// ── TableRowsEditor ───────────────────────────────────────────────────────────

function TableRowsEditor({
  rows,
  onChange,
}: {
  rows: TableRow[];
  onChange: (rows: TableRow[]) => void;
}) {
  const { t } = useTranslation();
  const update = (i: number, patch: Partial<TableRow>) =>
    onChange(rows.map((r, idx) => (idx === i ? { ...r, ...patch } : r)));

  return (
    <div>
      <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 4, marginBottom: 4, fontWeight: 700 }}>
        {t("shell.righeTabella")}
      </div>
      {rows.map((row, i) => (
        <div key={i} style={{ background: "var(--brand-bg, #0f172a)", borderRadius: 4, padding: "6px 8px", marginBottom: 6 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 4 }}>
            <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>Riga {i + 1}</span>
            <button
              style={{ background: "transparent", border: "none", color: "var(--brand-danger, #ef4444)", cursor: "pointer", fontSize: 13 }}
              onClick={() => onChange(rows.filter((_, idx) => idx !== i))}
            >
              ×
            </button>
          </div>
          <div style={LABEL}>{t("props.label")}</div>
          <input type="text" style={{ ...INPUT, marginBottom: 4 }} value={row.label}
            onChange={(e) => update(i, { label: e.target.value })} />
          <div style={LABEL}>Tag</div>
          <div style={{ marginBottom: 4 }}>
            <TagInput
              style={INPUT}
              placeholder={t("props.exSpeed")}
              value={row.tag}
              onChange={(v) => update(i, { tag: v })}
            />
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 4 }}>
            <div>
              <div style={LABEL}>{t("props.format")}</div>
              <input type="text" style={INPUT} placeholder="{value:.1f}" value={row.format ?? ""}
                onChange={(e) => update(i, { format: e.target.value || undefined })} />
            </div>
            {/* F7.1 — unità e decimali per riga (senza scrivere un format). */}
            <div>
              <div style={LABEL}>{t("props.unit")}</div>
              <UnitField value={row.unit} testId={`table-row-unit-${i}`}
                onChange={(v) => update(i, { unit: v })} />
            </div>
            <div>
              <div style={LABEL}>{t("props.decimals")}</div>
              <CampoNumero style={INPUT} value={row.decimals ?? ""}
                onTesto={(e) => update(i, { decimals: e === "" ? undefined : Number(e) })} />
            </div>
          </div>
          {/* F7.1 — soglie della riga: colorano il valore, indipendenti dal tag. */}
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr 1fr", gap: 4, marginTop: 4 }}>
            {([["alarm_low", t("props.alarmLow")], ["warn_low", t("props.warnLow")],
               ["warn_high", t("props.warnHigh")], ["alarm_high", t("props.alarmHigh")]] as const).map(([k, lbl]) => (
              <div key={k}>
                <div style={LABEL}>{lbl}</div>
                <CampoNumero style={INPUT} value={(row[k] as number | undefined) ?? ""}
                  onTesto={(e) => update(i, { [k]: e === "" ? undefined : Number(e) })} />
              </div>
            ))}
          </div>
          <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 11, color: "var(--brand-text-2, #cbd5e1)", marginTop: 4, cursor: "pointer" }}>
            <input type="checkbox" checked={!!row.writable}
              onChange={(e) => update(i, { writable: e.target.checked || undefined })}
              style={{ accentColor: "var(--brand-primary, #3b82f6)" }} />
            {t("props.writableCell")}
          </label>
        </div>
      ))}
      <button
        style={{ ...INPUT, cursor: "pointer", color: "var(--brand-text-subtle, #64748b)", borderStyle: "dashed", width: "100%" }}
        onClick={() => onChange([...rows, { label: `Tag ${rows.length + 1}`, tag: "", format: "{value:.1f}" }])}
      >
        {t("shell.addRow")}
      </button>
    </div>
  );
}

// ── EventFunctionPicker ───────────────────────────────────────────────────────
// Per-event row in ObjectProps: a select for the function name + one input
// row per declared parameter, bound to the on_*_args record on the object.

function EventFunctionPicker({
  label,
  fnName,
  args,
  functions,
  onChange,
}: {
  label: string;
  fnName: string | undefined;
  args: Record<string, string | number | boolean> | undefined;
  functions: FunctionDef[];
  onChange: (
    fn: string | undefined,
    args: Record<string, string | number | boolean> | undefined,
  ) => void;
}) {
  const { t } = useTranslation();
  const fn = functions.find((f) => f.name === fnName);
  // Il pannello LVGL non esegue `on_press_fn` (`lvgl_render.rs`): una funzione
  // scelta qui parte solo nel viewer web, e va detto dove la si sceglie
  // (08-11-2026, piano della logica unificata, decisione L1.2).
  const motore = useAppStore((s) => s.project?.target?.kind);
  const lvgl = motore === "lvgl_framebuffer" || motore === "lvgl_wayland";

  const setArg = (paramName: string, raw: string) => {
    // Un campo svuotato toglie il valore, non lo mette a "": il segnaposto
    // mostra il default, e dal 05-11-2026 il default lo applica il runtime
    // solo ai parametri che il pulsante non passa (L0).
    if (raw === "") {
      const { [paramName]: _tolto, ...resto } = args ?? {};
      onChange(fnName, Object.keys(resto).length > 0 ? resto : undefined);
      return;
    }
    const v: string | number | boolean =
      raw === "true"  ? true :
      raw === "false" ? false :
      raw.trim() !== "" && !isNaN(Number(raw)) ? Number(raw) :
      raw;
    const next = { ...(args ?? {}), [paramName]: v };
    onChange(fnName, next);
  };

  return (
    <div style={{ marginBottom: 6 }}>
      <div style={LABEL}>{label}</div>
      <select
        style={{ ...INPUT, cursor: "pointer" }}
        value={fnName ?? ""}
        onChange={(e) => {
          const v = e.target.value || undefined;
          // Clear args when the function changes — old keys probably don't apply.
          onChange(v, v ? undefined : undefined);
        }}
      >
        <option value="">{t("props.dashNone")}</option>
        {functions.map((f) => (
          <option key={f.id} value={f.name}>{f.name}</option>
        ))}
      </select>
      {fnName && lvgl && (
        <p data-testid="avviso-funzione-lvgl" style={{ fontSize: 10, color: "var(--brand-warning-soft, #fbbf24)", margin: "3px 0 0" }}>
          {t("logica.lvglNonEsegue")}
        </p>
      )}
      {fn && fn.params.length > 0 && (
        <div style={{ marginTop: 4, paddingLeft: 6, borderLeft: "2px solid var(--brand-surface-2, #334155)" }}>
          {fn.params.map((p) => {
            const v = (args ?? {})[p.name];
            return (
              <div key={p.name} style={{ marginTop: 2 }}>
                <div style={{ ...LABEL, fontSize: 10 }}>
                  {p.name}
                  {p.default !== undefined && (
                    <span style={{ color: "var(--brand-text-subtle, #94a3b8)" }}> (default: {String(p.default)})</span>
                  )}
                </div>
                <input
                  type="text"
                  style={{ ...INPUT, fontSize: 12 }}
                  placeholder={p.default !== undefined ? String(p.default) : ""}
                  value={v === undefined ? "" : String(v)}
                  onChange={(e) => setArg(p.name, e.target.value)}
                />
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

// ── GridCellEditor ────────────────────────────────────────────────────────────
// Properties panel for a selected grid cell.

const CELL_CHILD_TYPES: { value: string; label: string }[] = [
  { value: "rect",          label: "Rettangolo" },
  { value: "ellipse",       label: "Ellisse" },
  { value: "text",          label: "Testo" },
  { value: "button",        label: "Pulsante" },
  { value: "led",           label: "LED" },
  { value: "progress_bar",  label: "Barra progresso" },
  { value: "gauge",         label: "Gauge" },
  { value: "symbol",        label: "Simbolo" },
  { value: "image",         label: "Immagine" },
];

function makeDefaultChild(type: string): SynopticObject {
  const id = genId();
  const base: SynopticObject = { id, type: type as SynopticObject["type"], x: 0, y: 0 };
  switch (type) {
    case "rect":         return { ...base, width: 80, height: 60, fill: "var(--brand-surface-2, #334155)" };
    case "ellipse":      return { ...base, width: 60, height: 60, fill: "var(--brand-surface-2, #334155)" };
    case "text":         return { ...base, width: 80, height: 30, label: "Testo" };
    case "button":       return { ...base, width: 80, height: 32, label: "Pulsante" };
    case "led":          return { ...base, width: 40, height: 40 };
    case "progress_bar": return { ...base, width: 100, height: 20, min: 0, max: 100 };
    case "gauge":        return { ...base, width: 100, height: 100, min: 0, max: 100 };
    case "symbol":       return { ...base, width: 60, height: 60, symbol_id: "pump" };
    case "image":        return { ...base, width: 80, height: 60 };
    default:             return { ...base, width: 80, height: 60 };
  }
}

function GridCellEditor({
  cell,
  functions,
  onChange,
}: {
  cell: GridCell;
  functions: FunctionDef[];
  onChange: (patch: Partial<GridCell>) => void;
}) {
  const { t } = useTranslation();
  const [newChildType, setNewChildType] = useState("rect");
  return (
    <div style={{ marginTop: 8, borderTop: "1px solid var(--brand-surface-2, #334155)", paddingTop: 8 }}>
      <div style={{ fontSize: 10, color: "var(--brand-primary-testo, #3b82f6)", fontWeight: 700, letterSpacing: 0.5, marginBottom: 6 }}>
        CELLA {cell.row + 1},{cell.col + 1}
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "0 6px", marginBottom: 6 }}>
        <div>
          <div style={LABEL}>{t("props.rowspan")}</div>
          <CampoNumero
            min={1} max={10} style={INPUT}
            value={cell.rowspan ?? 1}
            onTesto={(e) => onChange({ rowspan: Math.max(1, Number(e)) })}
          />
        </div>
        <div>
          <div style={LABEL}>{t("props.colspan")}</div>
          <CampoNumero
            min={1} max={10} style={INPUT}
            value={cell.colspan ?? 1}
            onTesto={(e) => onChange({ colspan: Math.max(1, Number(e)) })}
          />
        </div>
      </div>

      <div style={{ marginBottom: 6 }}>
        <div style={LABEL}>{t("props.colBg")}</div>
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <SelettoreColore
            style={{ ...INPUT, padding: 2, height: 28, width: 44, cursor: "pointer", flex: "none" }}
            value={estraiHex(cell.bg_color) ?? "#1e293b" /* fixed-colour */}
            onColore={(e) => onChange({ bg_color: e })}
          />
          <input
            type="text" style={INPUT}
            value={cell.bg_color ?? ""}
            placeholder={t("shell.none")}
            onChange={(e) => onChange({ bg_color: e.target.value || undefined })}
          />
        </div>
      </div>

      <div style={{ marginBottom: 6 }}>
        <div style={LABEL}>{t("props.bgImageUrl")}</div>
        <input
          type="text" style={INPUT}
          placeholder="https://…"
          value={cell.bg_image ?? ""}
          onChange={(e) => onChange({ bg_image: e.target.value || undefined })}
        />
      </div>

      <div style={{ marginBottom: 6 }}>
        <div style={LABEL}>{t("shell.borderColorIndependentOfThe")}</div>
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <SelettoreColore
            style={{ ...INPUT, padding: 2, height: 28, width: 44, cursor: "pointer", flex: "none" }}
            value={estraiHex(cell.border_color) ?? "#64748b" /* fixed-colour */}
            onColore={(e) => onChange({ border_color: e })}
          />
          <input
            type="text" style={INPUT}
            value={cell.border_color ?? ""}
            placeholder={t("shell.none")}
            onChange={(e) => onChange({ border_color: e.target.value || undefined })}
          />
        </div>
      </div>

      <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", marginBottom: 6, cursor: "pointer" }}>
        <input
          type="checkbox"
          checked={cell.visible !== false}
          onChange={(e) => onChange({ visible: e.target.checked || undefined })}
          style={{ accentColor: "var(--brand-primary, #3b82f6)" }}
        />
        {t("shell.visibileStatico")}
      </label>

      <div style={{ marginBottom: 6 }}>
        <div style={LABEL}>{t("props.tagVisibility")}</div>
        <TagInput
          style={INPUT}
          placeholder={t("props.exValve")}
          value={cell.visible_tag ?? ""}
          onChange={(v) => onChange({ visible_tag: v || undefined })}
        />
      </div>

      <SottoTitolo chiave="cellEvents" />
      <div style={{ marginBottom: 4 }}>
        <div style={LABEL}>{t("props.onPress")}</div>
        <select
          style={{ ...INPUT, cursor: "pointer" }}
          value={cell.on_press_fn ?? ""}
          onChange={(e) => onChange({ on_press_fn: e.target.value || undefined })}
        >
          <option value="">{t("props.dashNone")}</option>
          {functions.map((f) => <option key={f.id} value={f.name}>{f.name}</option>)}
        </select>
      </div>
      <div style={{ marginBottom: 8 }}>
        <div style={LABEL}>{t("props.onRelease")}</div>
        <select
          style={{ ...INPUT, cursor: "pointer" }}
          value={cell.on_release_fn ?? ""}
          onChange={(e) => onChange({ on_release_fn: e.target.value || undefined })}
        >
          <option value="">{t("props.dashNone")}</option>
          {functions.map((f) => <option key={f.id} value={f.name}>{f.name}</option>)}
        </select>
      </div>

      <SottoTitolo chiave="childObject" />
      {cell.child ? (
        <>
          <div style={{
            display: "flex", alignItems: "center", gap: 6, marginBottom: 8,
            padding: "4px 8px", background: "var(--brand-bg, #0f172a)", border: "1px solid var(--hmi-select-border, #1e3a5f)", borderRadius: 4,
          }}>
            <span style={{ flex: 1, fontSize: 11, color: "var(--hmi-select-text, #93c5fd)" }}>
              {cell.child.type}{cell.child.name ? ` — ${cell.child.name}` : ""}
            </span>
          </div>
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 8px" }}>
            {t("shell.clickTheChildOnThe")}
          </p>
          <div style={{ display: "flex", gap: 6 }}>
            <button
              title={t("props.cutChild")}
              onClick={() => {
                const state = useAppStore.getState();
                state.setClipboard([cell.child!], state.currentPageId);
                onChange({ child: undefined });
              }}
              style={{ background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", color: "var(--brand-text-muted, #94a3b8)", borderRadius: 4, cursor: "pointer", fontSize: 11, padding: "2px 8px" }}
            >
              {t("shell.taglia")}
            </button>
            <button
              title={t("props.removeChild")}
              onClick={() => onChange({ child: undefined })}
              style={{ background: "var(--brand-danger-bg, #7f1d1d)", border: "1px solid var(--hmi-danger-border, #991b1b)", color: "var(--brand-danger-soft, #fca5a5)", borderRadius: 4, cursor: "pointer", fontSize: 11, padding: "2px 8px" }}
            >
              {t("shell.remove")}
            </button>
          </div>
        </>
      ) : (
        <>
          <div style={{ display: "flex", gap: 6, marginBottom: 4 }}>
            <select
              style={{ ...INPUT, flex: 1, cursor: "pointer" }}
              value={newChildType}
              onChange={(e) => setNewChildType(e.target.value)}
            >
              {CELL_CHILD_TYPES.map((t) => <option key={t.value} value={t.value}>{t.label}</option>)}
            </select>
            <button
              onClick={() => onChange({ child: makeDefaultChild(newChildType) })}
              style={{ background: "var(--hmi-accent, #1d4ed8)", border: "1px solid var(--brand-primary-hover, #2563eb)", color: "var(--hmi-on-accent, #bfdbfe)", borderRadius: 4, cursor: "pointer", fontSize: 12, padding: "2px 10px", flexShrink: 0 }}
            >
              {t("shell.add")}
            </button>
          </div>
          <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 4px" }}>
            {t("shell.orCopyAnObjectFrom2")}
          </p>
        </>
      )}
    </div>
  );
}

// FunctionEditor moved out to its own file. Imported at the top of this file.
