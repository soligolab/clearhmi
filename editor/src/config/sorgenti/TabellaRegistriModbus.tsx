import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { TagInput } from "@/components/TagInput";
import { useAppStore } from "@/store";
import type { OrdineModbus, RegisterMapping } from "@/types";
import { S } from "@/config/comuni";
import { registriMappatura, tipoSuggeritoModbus, type AreaModbus } from "@/config/sorgenti/modbusRegistri";
import { CampoNumero } from "@/components/CampoNumero";
import { testoValoreTag } from "@/editor/RigaTagLive";
import type { TestReadState } from "@/config/sorgenti/useTestRead";
import { applyRowPatch, changesTheValue, resolveRowTag, rowShape, type DraftChanges, type RowDrafts, type RowPatch, type RowTag } from "@/config/sorgenti/rowTag";
import { previewValue, valueText, type PreviewShape } from "@/config/sorgenti/previewValue";
import { maiRicevuto } from "@/canvas/maiRicevuto";
import { bottoneDettaglio } from "@/config/schede/TagsTab";
import { TagMetaPanel, hasMeta } from "@/tag/TagMetaPanel";
import { TagExpressionPanel } from "@/tag/TagExpressionPanel";
import { FONT_IDE_MONO } from "@/ui/fontIde";

const AREE: AreaModbus[] = ["holding", "input", "coil", "discrete"];
/** I formati sul filo (catalogo, 04-10-2026): «dal tipo» è il vuoto. */
const FORMATI = ["", "i16", "u16", "i32", "u32", "f32", "i64", "u64", "f64"];
const ORDINI: OrdineModbus[] = ["abcd", "cdab", "badc", "dcba"];

/** Ordine di parole e byte della sorgente (Fase 3, 04-10-2026). */
export function CampoOrdineModbus({ value, onChange }: { value: OrdineModbus | undefined; onChange: (o: OrdineModbus) => void }) {
  const { t } = useTranslation();
  return (
    <div>
      <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 3 }}>{t("cfg.modbusOrdine")}</label>
      <select style={S.input} value={value ?? "abcd"} onChange={(e) => onChange(e.target.value as OrdineModbus)} title={t("cfg.modbusOrdineHint")}>
        {ORDINI.map((o) => <option key={o} value={o}>{t(`cfg.modbusOrdini.${o}`)}</option>)}
      </select>
    </div>
  );
}

/** The width of the column «Variable (tag ID)»: as the longest name, so no
 *  name is cut (the maintainer, 05-12-2026: «tronca il nome dei tag contenuti,
 *  sarebbe bene fosse a larghezza dinamica»). About 7 px a character at 12 px,
 *  plus the ▾ of the field and the ＋; at least 180 px, at most 560 px. */
export function tagColumnWidth(tags: string[]): number {
  const longest = tags.reduce((n, tag) => Math.max(n, tag.length), 0);
  return Math.min(560, Math.max(180, Math.round(longest * 7.2) + 76));
}

/** The columns after the name, in px: value, description, history, area,
 *  address, format, bit, scale, read-only, registers, actions (λ ⚙ ✕).
 *  Without a minimum the browser shrinks them until their menus show one
 *  letter (08-12-2026). */
const COLUMNS = { live: 96, description: 160, history: 44, area: 120, address: 80, format: 90, bit: 56, scale: 76, readOnly: 32, registers: 110, remove: 112 };

export function mappingTableMinWidth(tagWidth: number, live: boolean): number {
  const { live: value, ...rest } = COLUMNS;
  return tagWidth + (live ? value : 0) + Object.values(rest).reduce((a, b) => a + b, 0);
}

/** The ✕ stays in view when the table scrolls: removing rows is the first thing
 *  to do after «From the catalogue». */
const STICKY_RIGHT = { position: "sticky", right: 0, background: "var(--brand-surface, #1e293b)" } as const;

/** The drafts of the store a row reads, as they are now. */
function drafts(): RowDrafts {
  const s = useAppStore.getState();
  return { project: s.project, tagsDraft: s.tagsDraft, typesDraft: s.typesDraft, tagInAttesa: s.tagInAttesa, catalogImports: s.catalogImports };
}

/** Puts the changed drafts in the store. */
function applyChanges(c: DraftChanges) {
  const s = useAppStore.getState();
  if (c.types) s.putTypesDraft(c.types);
  if (c.tags) s.putTagsDraft(c.tags);
  if (c.pending) s.aggiungiTagInAttesa(c.pending);
  if (c.catalogImport) s.addCatalogImport(c.catalogImport);
}

/** La tabella delle mappature, la stessa per Modbus TCP e RTU (prima erano due
 *  copie). Le colonne nuove della Fase 3: l'area e i registri **calcolati** dal
 *  tipo del tag — non si scrivono a mano.
 *
 *  Phase 4 (09-12-2026): every row edits its variable — description, history,
 *  ⚙ and λ, the same panels as the Tags tab — and the «Value» column is the
 *  variable, or its preview while it does not exist (see `ValueCell`). */
export function TabellaRegistriModbus({ registri, setRegister, removeRegister, onQuickCreate, live }: {
  registri: RegisterMapping[];
  setRegister: (idx: number, patch: Partial<RegisterMapping>) => void;
  removeRegister: (idx: number) => void;
  onQuickCreate: (idx: number, prefill: string) => void;
  /** The test read of the device (05-12-2026): a «Value» column. */
  live?: TestReadState;
}) {
  const { t } = useTranslation();
  const project = useAppStore((s) => s.project);
  // The row reads the drafts: a change from the row shows at once.
  const tagsDraft = useAppStore((s) => s.tagsDraft);
  const typesDraft = useAppStore((s) => s.typesDraft);
  const tagInAttesa = useAppStore((s) => s.tagInAttesa);
  const catalogImports = useAppStore((s) => s.catalogImports);
  const rowDrafts: RowDrafts = { project, tagsDraft, typesDraft, tagInAttesa, catalogImports };
  const [metaOpen, setMetaOpen] = useState<Set<number>>(new Set());
  const [exprOpen, setExprOpen] = useState<Set<number>>(new Set());
  const toggle = (set: React.Dispatch<React.SetStateAction<Set<number>>>, i: number) => set((prev) => {
    const next = new Set(prev);
    if (next.has(i)) next.delete(i); else next.add(i);
    return next;
  });
  const allTagIds = [...(tagsDraft?.rows ?? project?.tags ?? []).map((x) => x.id), ...tagInAttesa.map((x) => x.id)];
  const tagWidth = tagColumnWidth(registri.map((r) => r.tag));
  const nCols = live ? 12 : 11;
  return (
    <>
      <div style={{ marginBottom: 6, display: "flex", alignItems: "center", gap: 10 }}>
        <span style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)", fontWeight: 600, letterSpacing: 0.5 }}>
          {t("cfg.modbusMappature")}
        </span>
        {live && registri.length > 0 && (
          <button data-testid="modbus-live-toggle" style={{ ...S.btn("ghost"), padding: "2px 8px", fontSize: 11 }}
            title={t("cfg.modbusLiveHint")} onClick={() => live.setRunning(!live.running)}>
            {live.running ? t("cfg.modbusLiveStop") : t("cfg.modbusLiveStart")}
          </button>
        )}
        {live?.running && live.error && (
          <span data-testid="modbus-live-error" style={{ fontSize: 11, color: "var(--brand-danger-soft, #fca5a5)" }}>
            {t("cfg.modbusLiveNotRead", { reason: live.error })}
          </span>
        )}
      </div>
      {/* The names keep their width: a narrow window scrolls the table. */}
      <div style={{ overflowX: "auto" }}>
      <table style={{ ...S.table, marginBottom: 8, minWidth: mappingTableMinWidth(tagWidth, !!live) }}>
        <thead>
          <tr>
            <th data-testid="modbus-col-tag" style={{ ...S.th, width: tagWidth }}>{t("cfg.variableTagId")}</th>
            {live && <th style={{ ...S.th, width: COLUMNS.live }} title={t("cfg.modbusLiveHint")}>{t("cfg.modbusLiveValue")}</th>}
            <th style={{ ...S.th, width: COLUMNS.description }}>{t("cfg.description")}</th>
            <th style={{ ...S.th, width: COLUMNS.history }} title={t("cfg.modbusHistoryHint")}>{t("cfg.modbusHistory")}</th>
            <th style={{ ...S.th, width: COLUMNS.area }}>{t("cfg.modbusArea")}</th>
            <th style={{ ...S.th, width: COLUMNS.address }}>{t("cfg.registerAddr")}</th>
            <th style={{ ...S.th, width: COLUMNS.format }} title={t("cfg.modbusFormatoHint")}>{t("cfg.modbusFormato")}</th>
            <th style={{ ...S.th, width: COLUMNS.bit }} title={t("cfg.modbusBitHint")}>{t("cfg.modbusBitCol")}</th>
            <th style={{ ...S.th, width: COLUMNS.scale }}>{t("cfg.scale")}</th>
            <th style={{ ...S.th, width: COLUMNS.readOnly }} title={t("cfg.modbusSolaLetturaHint")}>{t("cfg.modbusSolaLettura")}</th>
            <th style={{ ...S.th, minWidth: COLUMNS.registers }}>{t("cfg.modbusRegistri")}</th>
            <th style={{ ...S.th, width: COLUMNS.remove, ...STICKY_RIGHT }} />
          </tr>
        </thead>
        <tbody>
          {registri.length === 0 && (
            <tr>
              <td colSpan={nCols} style={{ ...S.td, color: "var(--brand-text-subtle, #94a3b8)", textAlign: "center", padding: 12 }}>
                {t("cfgUi.noRegistersAddAMapping")}
              </td>
            </tr>
          )}
          {registri.map((r, i) => {
            const reg = registriMappatura(r.tag, r.area, project, r);
            const scalaAttiva = reg.storico || !!r.formato;
            const aBit = r.area === "coil" || r.area === "discrete";
            const suggested = tipoSuggeritoModbus(r.area, r);
            const row = resolveRowTag(r.tag, rowDrafts, suggested);
            const shape = rowShape(row);
            // Re-read at the change: two changes in one render must not lose the first.
            const patch = (p: RowPatch) => {
              const d = drafts();
              applyChanges(applyRowPatch(resolveRowTag(r.tag, d, suggested), p, d));
            };
            const showMeta = metaOpen.has(i) && row.kind !== "none";
            const showExpr = exprOpen.has(i) && row.kind === "tag";
            const rowBg = i % 2 === 0 ? "transparent" : "var(--brand-bg, #0f172a)33";
            return (
              <React.Fragment key={i}>
              <tr style={{ background: rowBg }}>
                <td style={S.td}>
                  {/* A `width` on the header is only a wish: the table shrank
                      the column and cut every name (08-12-2026). */}
                  <div style={{ display: "flex", gap: 4, minWidth: tagWidth }}>
                    {/* `flex: 1`: without it the field kept its own width
                        (about 170 px) and cut the names (05-12-2026). */}
                    <div style={{ flex: 1, minWidth: 0 }} title={r.tag}>
                      <TagInput style={S.inputSm} placeholder="pump1.speed" value={r.tag} onChange={(v) => setRegister(i, { tag: v })} />
                    </div>
                    <button style={{ ...S.btn("ghost"), padding: "4px 7px", fontSize: 14, lineHeight: 1 }} title={t("cfg.createTag")}
                      onClick={() => onQuickCreate(i, r.tag)}>＋</button>
                  </div>
                </td>
                {live && <ValueCell path={r.tag.trim()} row={row} shape={shape} result={live.running ? live.results?.[i] : undefined} />}
                <td style={S.td}>
                  <input data-testid={`modbus-row-description-${i}`} style={S.inputSm} disabled={!shape}
                    placeholder={t("cfg.descriptionOptional")}
                    value={shape?.description ?? ""}
                    title={row.kind === "leaf" ? t("cfg.modbusMemberShared", { tipo: row.typeId }) : undefined}
                    onChange={(e) => patch({ description: e.target.value })} />
                </td>
                <td style={{ ...S.td, textAlign: "center" }}>
                  <input type="checkbox" data-testid={`modbus-row-history-${i}`} disabled={!shape}
                    checked={!!shape?.history} title={t("cfg.modbusHistoryHint")}
                    onChange={(e) => patch({ history: e.target.checked })} />
                </td>
                <td style={S.td}>
                  <select style={S.inputSm} value={r.area ?? "holding"}
                    onChange={(e) => setRegister(i, { area: e.target.value === "holding" ? undefined : e.target.value as AreaModbus })}>
                    {AREE.map((a) => <option key={a} value={a}>{t(`cfg.modbusAree.${a}`)}</option>)}
                  </select>
                </td>
                <td style={S.td}>
                  <CampoNumero style={S.inputSm} min={0} value={r.address}
                    onTesto={(e) => setRegister(i, { address: Number(e) })} />
                </td>
                <td style={S.td}>
                  <select style={S.inputSm} value={r.formato ?? ""} disabled={aBit || r.bit !== undefined}
                    onChange={(e) => setRegister(i, { formato: e.target.value || undefined })}>
                    {FORMATI.map((f) => <option key={f} value={f}>{f || t("cfg.modbusDalTipo")}</option>)}
                  </select>
                </td>
                <td style={S.td}>
                  <CampoNumero style={S.inputSm} min={0} max={15} value={r.bit ?? ""} disabled={aBit}
                    onTesto={(e) => setRegister(i, { bit: e === "" ? undefined : Math.max(0, Math.min(15, Number(e))) })} />
                </td>
                <td style={S.td}>
                  <CampoNumero style={S.inputSm} step="0.001" value={r.scale}
                    onTesto={(e) => setRegister(i, { scale: Number(e) })}
                    disabled={!scalaAttiva} title={scalaAttiva ? undefined : t("cfg.modbusScalaSoloStorici")} />
                </td>
                <td style={{ ...S.td, textAlign: "center" }}>
                  <input type="checkbox" checked={!!r.sola_lettura} title={t("cfg.modbusSolaLetturaHint")}
                    onChange={(e) => setRegister(i, { sola_lettura: e.target.checked || undefined })} />
                </td>
                <td style={{ ...S.td, color: "var(--brand-text-subtle, #64748b)", fontSize: 11 }}
                  title={reg.storico ? t("cfg.modbusStoricoHint") : undefined}>
                  {t(aBit ? "cfg.modbusBit" : "cfg.modbusRegistriN", { n: reg.n, tipo: reg.dettaglio })}
                  {reg.storico && " " + t("cfg.modbusComePrima")}
                </td>
                <td style={{ ...S.td, textAlign: "right", whiteSpace: "nowrap", ...STICKY_RIGHT }}>
                  {row.kind === "tag" && (
                    <button type="button" data-testid={`modbus-row-expr-${i}`} title={t("cfgUi.lambdaEspressione")}
                      style={{ ...bottoneDettaglio(!!row.tag.expression, showExpr), marginRight: 4 }}
                      onClick={() => toggle(setExprOpen, i)}>λ</button>
                  )}
                  {row.kind !== "none" && (
                    <button type="button" data-testid={`modbus-row-meta-${i}`} title={t("cfg.modbusRowMeta")}
                      style={{ ...bottoneDettaglio(!!shape && hasMeta(shape), showMeta), marginRight: 4 }}
                      onClick={() => toggle(setMetaOpen, i)}>⚙</button>
                  )}
                  <button style={S.btn("danger")} onClick={() => removeRegister(i)}>✕</button>
                </td>
              </tr>
              {showMeta && shape && (
                <tr style={{ background: rowBg }}>
                  <td colSpan={nCols} style={{ ...S.td, paddingTop: 6, paddingBottom: 8, boxShadow: "inset 3px 0 0 var(--brand-primary, #3b82f6)" }}>
                    {row.kind === "leaf" && row.typeHome === "types" && row.instances > 1 && (
                      <div data-testid={`modbus-row-shared-${i}`} style={{ fontSize: 11, color: "var(--brand-warning-soft, #fcd34d)", marginBottom: 6 }}>
                        {t("cfg.modbusMemberSharedN", { tipo: row.typeId, n: row.instances })}
                      </div>
                    )}
                    <TagMetaPanel id={r.tag} value={shape} target={row.kind === "leaf" ? "member" : "tag"} onChange={patch} />
                  </td>
                </tr>
              )}
              {showExpr && row.kind === "tag" && (
                <tr style={{ background: rowBg }}>
                  <td colSpan={nCols} style={{ ...S.td, paddingTop: 4, paddingBottom: 6, boxShadow: "inset 3px 0 0 var(--brand-primary, #3b82f6)" }}>
                    <TagExpressionPanel tag={row.tag} writtenBySource onChange={(p) => patch(p as RowPatch)}
                      tagIds={allTagIds.filter((x) => x !== row.tag.id)}
                      liveValue={useAppStore.getState().tagValues[row.tag.id]?.value} />
                  </td>
                </tr>
              )}
              </React.Fragment>
            );
          })}
        </tbody>
      </table>
      </div>
    </>
  );
}

const QUALITY_COLOUR = {
  Good: "var(--hmi-success-text, #34d399)",
  Uncertain: "var(--brand-warning-soft, #fcd34d)",
  Bad: "var(--brand-danger-soft, #fca5a5)",
} as const;

/** The «Value» of a row (phase 4, 09-12-2026). The maintainer: «quello per me
 *  è il dato del tag, può essere il tag stesso […] fino a quando il tag non
 *  viene generato […] il dato live non sarà il tag ma una anteprima».
 *  1. The variable: saved, with a value on the panel, and the draft does not
 *     change its scaling or its type. Coloured by its quality; labels,
 *     decimals and unit come from the draft (they are for the display only).
 *  2. The preview: the test read, with the scaling and the type of the draft,
 *     in italics.
 *  3. A dash, or a red ✕ with the reason when the read failed. */
function ValueCell({ path, row, shape, result }: {
  path: string;
  row: RowTag;
  shape: PreviewShape | null;
  result: { value?: unknown; error?: string } | undefined;
}) {
  const { t } = useTranslation();
  const tv = useAppStore((s) => (path ? s.tagValues[path] : undefined));
  const base: React.CSSProperties = { ...S.td, fontFamily: FONT_IDE_MONO, fontSize: 12, whiteSpace: "nowrap" };
  if (tv && !maiRicevuto(tv) && shape && !changesTheValue(row)) {
    return (
      <td data-testid="modbus-live-value" data-source="tag" style={{ ...base, color: QUALITY_COLOUR[tv.quality] }}
        title={t("cfg.modbusValueTag", { tag: path, quality: tv.quality })}>
        {valueText(tv.value, shape)}
      </td>
    );
  }
  if (result && result.value !== undefined) {
    return shape ? (
      <td data-testid="modbus-live-value" data-source="preview" style={{ ...base, fontStyle: "italic", color: "var(--hmi-success-text, #34d399)" }}
        title={t("cfg.modbusValuePreview")}>
        {valueText(previewValue(result.value, shape), shape)}
      </td>
    ) : (
      <td data-testid="modbus-live-value" style={{ ...base, color: "var(--hmi-success-text, #34d399)" }}>{testoValoreTag(result.value)}</td>
    );
  }
  return (
    <td data-testid="modbus-live-value" style={{ ...base, color: result?.error ? "var(--brand-danger-soft, #fca5a5)" : "var(--brand-text-subtle, #64748b)" }}
      title={result?.error}>
      {result?.error ? "✕" : "—"}
    </td>
  );
}
