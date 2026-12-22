/** The sections and the look of a report in the form of the IDE (phase R4,
 *  15-12-2026; plan `docs/archive/2026-12-15-report-a-sezioni.md`).
 *
 *  A card for each section, in the order of the report. Each card has the
 *  fields of its type. The rules are in `reportSections.ts`. */
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, type ProjectImage } from "@/api/client";
import type { ReportLook, ReportMeasure, ReportSection, ReportSummaryRow } from "@/types";
import { S } from "@/config/comuni";
import { TagInput } from "@/components/TagInput";
import { CampoNumero } from "@/components/CampoNumero";
import {
  MAX_CHART_SERIES, MEASURES, SECTION_TYPES, moveItem, needsThreshold, newSection, type SectionType,
} from "./reportSections";

const LABEL = { fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 3 } as const;
const CARD = {
  border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 6, padding: 10,
  display: "flex", flexDirection: "column", gap: 8,
} as const;

/** The tags of a list as chips, with a field to add one. */
export function TagChips({ tags, onChange, testid }: { tags: string[]; onChange: (t: string[]) => void; testid?: string }) {
  const { t } = useTranslation();
  const [next, setNext] = useState("");
  const add = () => { onChange([...tags, next.trim()]); setNext(""); };
  return (
    <div data-testid={testid}>
      <div style={{ display: "flex", flexWrap: "wrap", gap: 4, marginBottom: 6 }}>
        {tags.map((tg) => (
          <span key={tg} style={{ fontSize: 12, padding: "2px 8px", borderRadius: 10, background: "var(--brand-surface-2, #334155)" }}>
            {tg} <button style={{ background: "none", border: "none", color: "inherit", cursor: "pointer" }}
              aria-label={t("reportTab.togliTag", { tag: tg })}
              onClick={() => onChange(tags.filter((x) => x !== tg))}>×</button>
          </span>
        ))}
      </div>
      <div style={{ display: "flex", gap: 6, maxWidth: 420 }}>
        <TagInput style={S.inputSm} value={next} onChange={setNext} placeholder={t("reportTab.aggiungiTag")} />
        <button style={S.btn("ghost")} disabled={!next.trim() || tags.includes(next.trim())} onClick={add}>+</button>
      </div>
    </div>
  );
}

function SummaryRows({ rows, onChange }: { rows: ReportSummaryRow[]; onChange: (r: ReportSummaryRow[]) => void }) {
  const { t } = useTranslation();
  const patch = (i: number, p: Partial<ReportSummaryRow>) => onChange(rows.map((r, k) => (k === i ? { ...r, ...p } : r)));
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      {rows.map((r, i) => (
        <div key={i} data-testid={`summary-row-${i}`}
          style={{ display: "grid", gridTemplateColumns: "minmax(140px, 1.2fr) 190px 90px minmax(120px, 1fr) auto", gap: 6, alignItems: "center" }}>
          <TagInput style={S.inputSm} value={r.tag} onChange={(v) => patch(i, { tag: v })} placeholder={t("reportTab.rigaTag")} />
          <select style={S.inputSm} value={r.measure} aria-label={t("reportTab.misura")}
            onChange={(e) => {
              const measure = e.target.value as ReportMeasure;
              // The threshold lives only with the measures that use it.
              patch(i, needsThreshold(measure) ? { measure, threshold: r.threshold ?? 0 } : { measure, threshold: undefined });
            }}>
            {MEASURES.map((m) => <option key={m} value={m}>{t(`reportTab.misure.${m}`)}</option>)}
          </select>
          {needsThreshold(r.measure) ? (
            <CampoNumero style={S.inputSm} value={r.threshold ?? ""} placeholder={t("reportTab.soglia")}
              aria-label={t("reportTab.soglia")}
              onTesto={(v) => patch(i, { threshold: v === "" ? undefined : Number(v) })} />
          ) : <span />}
          <input style={S.inputSm} value={r.label ?? ""} placeholder={t("reportTab.rigaEtichetta")}
            onChange={(e) => patch(i, { label: e.target.value || undefined })} />
          <button style={S.btnXs} aria-label={t("reportTab.togliRiga")} onClick={() => onChange(rows.filter((_, k) => k !== i))}>×</button>
        </div>
      ))}
      <div>
        <button style={S.btn("ghost")} data-testid="summary-add-row" onClick={() => onChange([...rows, { tag: "", measure: "mean" }])}>
          {t("reportTab.aggiungiRiga")}
        </button>
      </div>
    </div>
  );
}

function SectionFields({ s, onChange }: { s: ReportSection; onChange: (s: ReportSection) => void }) {
  const { t } = useTranslation();
  const interval = (v: number | undefined, set: (n: number | undefined) => void) => (
    <label style={LABEL}>{t("reportTab.passo")}
      <CampoNumero style={{ ...S.inputSm, width: 110 }} min={1} value={v ?? ""} placeholder={t("reportTab.passoPeriodo")}
        onTesto={(e) => set(e === "" ? undefined : Number(e))} />
    </label>
  );
  switch (s.type) {
    case "summary":
      return <SummaryRows rows={s.rows} onChange={(rows) => onChange({ ...s, rows })} />;
    case "chart":
      return (
        <>
          <div style={{ display: "flex", gap: 12, alignItems: "flex-end" }}>
            <label style={LABEL}>{t("reportTab.graficoTipo")}
              <select style={{ ...S.inputSm, width: 130 }} value={s.kind ?? "line"}
                onChange={(e) => onChange({ ...s, kind: e.target.value === "bars" ? "bars" : undefined })}>
                <option value="line">{t("reportTab.graficoLinee")}</option>
                <option value="bars">{t("reportTab.graficoBarre")}</option>
              </select>
            </label>
            {interval(s.interval_min, (n) => onChange({ ...s, interval_min: n }))}
          </div>
          <TagChips tags={s.tags} onChange={(tags) => onChange({ ...s, tags })} />
          {s.tags.length > MAX_CHART_SERIES && (
            <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)" }}>
              {t("reportTab.graficoDiviso", { n: Math.ceil(s.tags.length / MAX_CHART_SERIES), max: MAX_CHART_SERIES })}
            </div>
          )}
        </>
      );
    case "table":
      return (
        <>
          {interval(s.interval_min, (n) => onChange({ ...s, interval_min: n }))}
          <TagChips tags={s.tags} onChange={(tags) => onChange({ ...s, tags })} />
        </>
      );
    case "statistics":
      return <TagChips tags={s.tags} onChange={(tags) => onChange({ ...s, tags })} />;
    case "text":
      return (
        <textarea style={{ ...S.input, minHeight: 70, resize: "vertical", fontFamily: "inherit" }} value={s.text}
          aria-label={t("reportTab.testo")} placeholder={t("reportTab.testo")}
          onChange={(e) => onChange({ ...s, text: e.target.value })} />
      );
    case "energy":
      return <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)" }}>{t("reportTab.energiaNota")}</div>;
    case "alarms":
      return <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)" }}>{t("reportTab.allarmiNota")}</div>;
  }
}

/** The list of the sections: add, remove, move, and the fields of each type. */
export function ReportSectionsEditor({ sections, onChange }: { sections: ReportSection[]; onChange: (s: ReportSection[]) => void }) {
  const { t } = useTranslation();
  const [type, setType] = useState<SectionType>("summary");
  const replace = (i: number, s: ReportSection) => onChange(sections.map((x, k) => (k === i ? s : x)));
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      {sections.map((s, i) => (
        <div key={i} style={CARD} data-testid={`section-${i}`} data-type={s.type}>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <span style={{ fontSize: 12, fontWeight: 600, width: 110, flexShrink: 0 }}>{t(`reportTab.sezioni.${s.type}`)}</span>
            <input style={{ ...S.inputSm, flex: 1 }} value={s.title ?? ""} placeholder={t("reportTab.sezioneTitolo")}
              aria-label={t("reportTab.sezioneTitolo")}
              onChange={(e) => replace(i, { ...s, title: e.target.value || undefined })} />
            <button style={S.btnXs} disabled={i === 0} aria-label={t("reportTab.su")} data-testid={`section-up-${i}`}
              onClick={() => onChange(moveItem(sections, i, -1))}>▲</button>
            <button style={S.btnXs} disabled={i === sections.length - 1} aria-label={t("reportTab.giu")} data-testid={`section-down-${i}`}
              onClick={() => onChange(moveItem(sections, i, 1))}>▼</button>
            <button style={S.btnXs} aria-label={t("reportTab.togliSezione")} data-testid={`section-remove-${i}`}
              onClick={() => onChange(sections.filter((_, k) => k !== i))}>×</button>
          </div>
          <SectionFields s={s} onChange={(n) => replace(i, n)} />
        </div>
      ))}
      <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
        <select style={{ ...S.inputSm, width: 200 }} value={type} data-testid="section-type" aria-label={t("reportTab.sezioneTipo")}
          onChange={(e) => setType(e.target.value as SectionType)}>
          {SECTION_TYPES.map((x) => <option key={x} value={x}>{t(`reportTab.sezioni.${x}`)}</option>)}
        </select>
        <button style={S.btn("ghost")} data-testid="section-add" onClick={() => onChange([...sections, newSection(type)])}>
          {t("reportTab.aggiungiSezione")}
        </button>
      </div>
    </div>
  );
}

/** Removes the empty fields: a look with nothing set is no look. */
function cleanLook(l: ReportLook): ReportLook | undefined {
  const out: ReportLook = {};
  if (l.logo) out.logo = l.logo;
  if (l.accent_color) out.accent_color = l.accent_color;
  if (l.subtitle) out.subtitle = l.subtitle;
  if (l.orientation === "portrait") out.orientation = "portrait";
  return Object.keys(out).length ? out : undefined;
}

/** The look of the report: logo, accent colour, subtitle, orientation. */
export function ReportLookEditor({ look, onChange }: { look: ReportLook | undefined; onChange: (l: ReportLook | undefined) => void }) {
  const { t } = useTranslation();
  const [images, setImages] = useState<ProjectImage[]>([]);
  useEffect(() => {
    // Only PNG and JPEG: the PDF holds no other image format.
    api.listProjectImages()
      .then((l) => setImages(l.filter((i) => /\.(png|jpe?g)$/i.test(i.name))))
      .catch(() => setImages([]));
  }, []);
  const cur = look ?? {};
  const set = (p: Partial<ReportLook>) => onChange(cleanLook({ ...cur, ...p }));
  const logos = images.map((i) => `images/${i.name}`);
  // A logo that is not in the list (deleted, or written by hand) stays visible.
  const options = cur.logo && !logos.includes(cur.logo) ? [cur.logo, ...logos] : logos;
  return (
    <div style={{ display: "grid", gridTemplateColumns: "220px 150px 1fr 150px", gap: 12, alignItems: "end" }}>
      <label style={LABEL}>{t("reportTab.logo")}
        <select style={S.input} value={cur.logo ?? ""} data-testid="report-logo" onChange={(e) => set({ logo: e.target.value || undefined })}>
          <option value="">{t("reportTab.logoNessuno")}</option>
          {options.map((o) => <option key={o} value={o}>{o.replace(/^images\//, "")}</option>)}
        </select>
      </label>
      <label style={LABEL}>{t("reportTab.accento")}
        <span style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <input type="color" value={cur.accent_color ?? "#1e293b" /* fixed-colour: the default value of a colour picker (project data) */} data-testid="report-accent"
            style={{ width: 44, height: 28, padding: 0, border: "none", background: "none" }}
            onChange={(e) => set({ accent_color: e.target.value })} />
          <button style={S.btnXs} disabled={!cur.accent_color} onClick={() => set({ accent_color: undefined })}>
            {t("reportTab.accentoTogli")}
          </button>
        </span>
      </label>
      <label style={LABEL}>{t("reportTab.sottotitolo")}
        <input style={S.input} value={cur.subtitle ?? ""} onChange={(e) => set({ subtitle: e.target.value || undefined })} />
      </label>
      <label style={LABEL}>{t("reportTab.orientamento")}
        <select style={S.input} value={cur.orientation ?? "landscape"} data-testid="report-orientation"
          onChange={(e) => set({ orientation: e.target.value === "portrait" ? "portrait" : undefined })}>
          <option value="landscape">{t("reportTab.orizzontale")}</option>
          <option value="portrait">{t("reportTab.verticale")}</option>
        </select>
      </label>
    </div>
  );
}
