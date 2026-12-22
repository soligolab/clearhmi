// The ⚙ panel of a variable: unit, decimals, value labels, range, write role,
// scaling raw→eng, limits. Out of TagsTab since 09-12-2026 (phase 4 of
// docs/plans/2026-12-05-valori-live-dei-dispositivi.md): the rows of a Modbus
// device show the same panel, with the same code (UI rule «one section for a
// datum»). On a leaf of a device row the panel edits the type member.

import { useTranslation } from "react-i18next";
import { CampoEtichette } from "@/components/CampoEtichette";
import { CampoNumero } from "@/components/CampoNumero";
import { OpzioniTipo } from "@/components/OpzioniTipo";
import { S } from "@/config/comuni";
import { useAppStore } from "@/store";
import { leggiInizi, testoInizi } from "@/tag/etichetteValori";
import { normalizzaTipo } from "@/tag/tipiScalari";
import type { TagDataType } from "@/types";
import { FONT_IDE_MONO } from "@/ui/fontIde";
import { UnitField } from "@/components/UnitField";

/** The fields the panel edits. A `TagDef` and a `Membro` both fit. */
export interface MetaFields {
  unit?: string;
  decimals?: number;
  value_labels?: Record<string, string>;
  range_lo?: number;
  range_hi?: number;
  raw_min?: number;
  raw_max?: number;
  eng_min?: number;
  eng_max?: number;
  limit_lo_lo?: number;
  limit_lo?: number;
  limit_hi?: number;
  limit_hi_hi?: number;
  write_min_role?: string;
  // Only a variable (`target: "tag"`):
  persistent?: boolean;
  array?: number[];
  array_start?: number[];
  write_data_type?: TagDataType;
  type_ref?: string;
}

/** True when the variable has a field of the panel set: the ⚙ button is tinted. */
export function hasMeta(t: MetaFields): boolean {
  return t.unit !== undefined || t.decimals !== undefined || t.write_min_role !== undefined || !!t.persistent ||
    t.write_data_type !== undefined ||
    t.raw_min !== undefined || t.raw_max !== undefined || t.eng_min !== undefined || t.eng_max !== undefined ||
    t.range_lo !== undefined || t.range_hi !== undefined ||
    t.limit_lo_lo !== undefined || t.limit_lo !== undefined || t.limit_hi !== undefined || t.limit_hi_hi !== undefined;
}

const LABEL: React.CSSProperties = { display: "flex", flexDirection: "column", gap: 2, fontSize: 10, color: "var(--brand-text-subtle, #64748b)" };

export function TagMetaPanel({ id, value, onChange, target = "tag" }: {
  /** The id of the variable (or the path of the leaf), for the test ids. */
  id: string;
  value: MetaFields;
  onChange: (patch: Partial<MetaFields>) => void;
  /** `"member"`: a leaf of an instance; the fields a member does not have go. */
  target?: "tag" | "member";
}) {
  const { t } = useTranslation();
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const tag = value;
  const numCell = (label: string, key: keyof MetaFields, ph = "") => (
    <label style={{ ...LABEL, width: 90 }}>
      {label}
      <CampoNumero
        style={{ ...S.input, fontSize: 12 }}
        placeholder={ph}
        value={(tag[key] as number | undefined) ?? ""}
        onTesto={(e) => onChange({ [key]: e === "" ? undefined : Number(e) } as Partial<MetaFields>)}
      />
    </label>
  );
  return (
    <>
      {target === "tag" && (
        // Persistent (05-12-2026): for a simple tag and an instance alike.
        <label data-testid={`tag-persistent-${id}`} title={t("cfg.tagPersistentHint")}
          style={{ display: "flex", gap: 6, alignItems: "center", fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", marginBottom: 8, cursor: "pointer" }}>
          <input type="checkbox" checked={!!tag.persistent}
            onChange={(e) => onChange({ persistent: e.target.checked || undefined })} />
          {t("cfg.tagPersistent")}
          <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("cfg.tagPersistentShort")}</span>
        </label>
      )}
      {target === "tag" && tag.type_ref ? (
        // A structure has no unit of its own: its type members have one
        // (02-11-2026). The fields of a simple variable did nothing here, and
        // the maintainer looked for the unit there.
        <div data-testid={`meta-struttura-${id}`} style={{ display: "flex", gap: 8, alignItems: "center", fontSize: 12, color: "var(--brand-text-2, #cbd5e1)" }}>
          <span>{t("cfg.tagStrutturaMeta", { tipo: tag.type_ref })}</span>
          <button type="button" style={S.btn("ghost")} onClick={() => navigateToConfig("types", tag.type_ref)}>
            {t("cfg.tagApriTipo")}
          </button>
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "flex-end" }}>
            <label style={{ ...LABEL, width: 90 }}>
              {t("cfg.tagUnit")}
              <UnitField testId={`meta-unit-${id}`} value={tag.unit} onChange={(v) => onChange({ unit: v })} />
            </label>
            {numCell(t("cfg.tagDecimals"), "decimals", "1")}
            {target === "tag" && (
              <label style={{ ...LABEL, width: 100 }} title={t("cfg.tagArrayHint")}>
                {t("cfg.tagArray")}
                <input style={{ ...S.input, fontSize: 12, fontFamily: FONT_IDE_MONO }} placeholder="2 o 2,3"
                  value={(tag.array ?? []).join(",")}
                  spellCheck={false}
                  onChange={(e) => {
                    const v = e.target.value.split(",").map((x) => x.trim()).filter(Boolean).map(Number);
                    const valido = v.length > 0 && v.every((n) => Number.isInteger(n) && n > 0);
                    onChange({ array: valido ? v : undefined });
                  }} />
              </label>
            )}
            {target === "tag" && tag.array && (
              <label style={{ ...LABEL, width: 90 }} title={t("cfg.tagArrayStartHint")}>
                {t("cfg.tagArrayStart")}
                <input style={{ ...S.input, fontSize: 12, fontFamily: FONT_IDE_MONO }} placeholder="0"
                  value={testoInizi(tag.array_start)}
                  spellCheck={false}
                  onChange={(e) => onChange({ array_start: leggiInizi(e.target.value) })} />
              </label>
            )}
            <label style={{ ...LABEL, width: 200 }} title={t("cfg.tagValueLabelsHint")}>
              {t("cfg.tagValueLabels")}
              <CampoEtichette style={{ ...S.input, fontSize: 12, fontFamily: FONT_IDE_MONO }}
                placeholder="0=OFF, 1=ON"
                value={tag.value_labels}
                onChange={(v) => onChange({ value_labels: v })} />
            </label>
            {numCell("Range lo", "range_lo")}
            {numCell("Range hi", "range_hi")}
            <label style={{ ...LABEL, width: 120 }}>
              {t("cfg.tagWriteRole")}
              <select style={{ ...S.input, fontSize: 12, cursor: "pointer" }}
                value={tag.write_min_role ?? ""}
                onChange={(e) => onChange({ write_min_role: e.target.value || undefined })}>
                <option value="">Operator (default)</option>
                <option value="Viewer">{t("cfg.tagWriteAnyone")}</option>
                <option value="Supervisor">Supervisor</option>
                <option value="Admin">Admin</option>
              </select>
            </label>
            {target === "tag" && (
              <label style={{ ...LABEL, width: 110 }}>
                {t("cfg.tagWriteType")}
                <select style={{ ...S.input, fontSize: 12, cursor: "pointer" }}
                  value={tag.write_data_type ? (normalizzaTipo(tag.write_data_type) ?? "") : ""}
                  onChange={(e) => onChange({ write_data_type: (e.target.value || undefined) as TagDataType | undefined })}>
                  <option value="">{t("cfg.tagWriteTypeSame")}</option>
                  <OpzioniTipo />
                </select>
              </label>
            )}
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "flex-end" }}>
            <span style={{ fontSize: 10, color: "var(--hmi-select-text, #38bdf8)", width: 90, alignSelf: "center" }}>{t("cfg.tagScaling")}</span>
            {numCell("Raw min", "raw_min")}
            {numCell("Raw max", "raw_max")}
            {numCell("Eng min", "eng_min")}
            {numCell("Eng max", "eng_max")}
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "flex-end" }}>
            <span style={{ fontSize: 10, color: "var(--hmi-warning-text, #f59e0b)", width: 90, alignSelf: "center" }}>{t("cfg.tagLimits")}</span>
            {numCell("Lo-Lo", "limit_lo_lo")}
            {numCell("Lo", "limit_lo")}
            {numCell("Hi", "limit_hi")}
            {numCell("Hi-Hi", "limit_hi_hi")}
          </div>
          <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" }}>
            {t("cfg.tagMetaHint")}
          </div>
        </div>
      )}
    </>
  );
}
