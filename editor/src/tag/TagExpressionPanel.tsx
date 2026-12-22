// The λ panel of a variable: its expression, with the AI button. Out of
// TagsTab since 09-12-2026 (phase 4 of
// docs/plans/2026-12-05-valori-live-dei-dispositivi.md): the rows of a Modbus
// device show the same panel, with the same code.

import { useTranslation } from "react-i18next";
import { AiFieldButton } from "@/components/AiFieldButton";
import { S } from "@/config/comuni";
import type { TagDef } from "@/types";
import { FONT_IDE_MONO } from "@/ui/fontIde";

export function TagExpressionPanel({ tag, onChange, tagIds, liveValue, writtenBySource = false }: {
  tag: TagDef;
  onChange: (patch: Partial<TagDef>) => void;
  /** The other variables, for the AI button. */
  tagIds: string[];
  liveValue?: unknown;
  /** A source (a device) writes this variable too. With an expression, the
   *  driver and the expression write the same value (09-12-2026): the panel
   *  says so, in the Tags tab and on the device row alike. */
  writtenBySource?: boolean;
}) {
  const { t } = useTranslation();
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <span style={{ fontSize: 11, color: "var(--hmi-select-text, #818cf8)", minWidth: 70, fontFamily: FONT_IDE_MONO }}>
          {t("cfgUi.lambdaEspressione")}
        </span>
        <input
          data-testid={`expr-${tag.id}`}
          style={{ ...S.input, flex: 1, fontFamily: FONT_IDE_MONO, fontSize: 12, color: "var(--hmi-select-text, #c4b5fd)" }}
          placeholder='es. tags["motor.v"] * tags["motor.i"]'
          value={tag.expression ?? ""}
          onChange={(e) => onChange({ expression: e.target.value || undefined })}
          spellCheck={false}
        />
        <AiFieldButton
          kind="tag_expression" field="expression" label={t("cfgUi.lambdaEspressione")}
          value={tag.expression ?? ""} entity={tag} liveValue={liveValue}
          neighbours={[
            { field: "unit", label: t("aiField.unit"), value: tag.unit ?? "" },
            { field: "decimals", label: t("aiField.decimals"), value: tag.decimals != null ? String(tag.decimals) : "" },
          ]}
          tags={tagIds}
          onApply={(c) => {
            const patch: Partial<TagDef> = {};
            if ("expression" in c) patch.expression = c.expression.trim() || undefined;
            if ("unit" in c) patch.unit = c.unit.trim() || undefined;
            if ("decimals" in c) {
              const n = Number.parseInt(c.decimals, 10);
              patch.decimals = Number.isFinite(n) && n >= 0 && n <= 6 ? n : undefined;
            }
            onChange(patch);
          }}
        />
      </div>
      {writtenBySource && tag.expression && (
        <div data-testid={`expr-driver-${tag.id}`} style={{ fontSize: 11, color: "var(--brand-warning-soft, #fcd34d)" }}>
          {t("cfg.tagExpressionDriverWarning")}
        </div>
      )}
    </div>
  );
}
