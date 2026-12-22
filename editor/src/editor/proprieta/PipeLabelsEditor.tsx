// The «Labels» section of a pipe (phase B3 of the plan
// docs/archive/2026-12-01-assistente-pipe-e-foglie.md, 02-12-2026).
//
// One card per label: the fixed text or the tag, the format, the place along
// the pipe and to its side, colour and size. It replaces the three fields of
// the single label (UI rule 2: one section per datum). The place also changes
// with the cyan handle on the canvas.
import { useEffect, useRef, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import type { PipeLabel, SynopticObject } from "@/types";
import { TagInput } from "@/components/TagInput";
import { useAppStore } from "@/store";
import { CampoNumero } from "@/components/CampoNumero";
import { SelettoreColore } from "@/editor/CampoColore";
import { estraiHex } from "@/coloriPredefiniti";
import { DEFAULT_LABEL_OFFSET, DEFAULT_LABEL_POSITION } from "@/canvas/pipeLabels";

const INPUT: CSSProperties = {
  width: "100%",
  background: "var(--brand-bg, #0f172a)",
  color: "var(--brand-text, #e2e8f0)",
  border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: 4,
  padding: "3px 6px",
  fontSize: 13,
  boxSizing: "border-box",
};
// The text colour a label shows without one: data, the web and LVGL default.
const DEFAULT_TEXT_COLOUR = "#e2e8f0"; /* fixed-colour */
const SMALL: CSSProperties = { fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" };

/** The place of a new label: after the last one, so two labels do not start
 *  one on the other. */
export function nextLabelPosition(labels: PipeLabel[]): number {
  if (labels.length === 0) return DEFAULT_LABEL_POSITION;
  const last = labels[labels.length - 1].position ?? DEFAULT_LABEL_POSITION;
  return last <= 0.75 ? Math.round((last + 0.25) * 100) / 100 : Math.round((last / 2) * 100) / 100;
}

const num = (v: string) => (v === "" ? undefined : Number(v));

export function PipeLabelsEditor({ obj, onChange }: {
  obj: SynopticObject;
  onChange: (patch: Partial<SynopticObject>) => void;
}) {
  const { t } = useTranslation();
  const labels = obj.pipe_labels ?? [];
  // The label in hand (its cyan handle pressed on the canvas, or a field of
  // its card): the card has a yellow edge and comes into view. Asked by the
  // maintainer on 04-12-2026: with four labels, the panel did not say which
  // card belongs to the handle.
  const scelta = useAppStore((s) => (s.selectedPipeLabel?.objectId === obj.id ? s.selectedPipeLabel.index : null));
  const scegli = useAppStore((s) => s.setSelectedPipeLabel);
  const lista = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (scelta === null) return;
    const card = lista.current?.querySelector(`[data-testid="pipe-label-${scelta}"]`);
    if (card && !card.contains(document.activeElement)) card.scrollIntoView?.({ block: "nearest" });
  }, [scelta]);
  const set = (i: number, patch: Partial<PipeLabel>) =>
    onChange({ pipe_labels: labels.map((l, j) => (j === i ? { ...l, ...patch } : l)) });
  return (
    <div data-field="pipe_labels" ref={lista}>
      <p style={{ ...SMALL, margin: "0 0 4px" }}>{t("props.pipeLabelsHint")}</p>
      {labels.map((l, i) => (
        <div key={i} data-testid={`pipe-label-${i}`} data-selected={scelta === i || undefined}
          onFocusCapture={() => { if (scelta !== i) scegli({ objectId: obj.id, index: i }); }}
          style={{
            border: scelta === i ? "2px solid var(--hmi-selection-mark, #facc15)" : "1px solid var(--brand-surface-2, #334155)",
            borderRadius: 4, padding: scelta === i ? 3 : 4, marginBottom: 4,
          }}>
          <div style={{ display: "flex", gap: 4, marginBottom: 4 }}>
            <input style={{ ...INPUT, flex: 1 }} placeholder={t("props.text")} value={l.text ?? ""}
              onChange={(e) => set(i, { text: e.target.value || undefined })} />
            <button style={{ ...INPUT, width: "auto", padding: "0 6px", cursor: "pointer" }}
              title={t("props.pipeLabelRemove")}
              onClick={() => onChange({ pipe_labels: labels.filter((_, j) => j !== i) })}>✕</button>
          </div>
          <TagInput style={{ ...INPUT, marginBottom: 4 }} placeholder="tag" value={l.tag ?? ""}
            onChange={(v) => set(i, { tag: v || undefined })} />
          <input style={{ ...INPUT, marginBottom: 4 }} placeholder={t("props.pipeLabelFormatFromTag")}
            value={l.format ?? ""} onChange={(e) => set(i, { format: e.target.value || undefined })} />
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr auto", gap: 4, alignItems: "end" }}>
            <label style={SMALL}>{t("props.pipeLabelPosition")}
              <CampoNumero style={INPUT} min={0} max={1} step={0.05} placeholder={String(DEFAULT_LABEL_POSITION)}
                value={l.position ?? ""} onTesto={(v) => set(i, { position: num(v) })} />
            </label>
            <label style={SMALL}>{t("props.offsetPx")}
              <CampoNumero style={INPUT} placeholder={String(DEFAULT_LABEL_OFFSET)}
                value={l.offset ?? ""} onTesto={(v) => set(i, { offset: num(v) })} />
            </label>
            <label style={SMALL}>{t("props.fontSize")}
              <CampoNumero style={INPUT} placeholder={String(obj.font_size ?? 12)}
                value={l.font_size ?? ""} onTesto={(v) => set(i, { font_size: num(v) })} />
            </label>
            <SelettoreColore value={estraiHex(l.color ?? obj.color) ?? DEFAULT_TEXT_COLOUR}
              onColore={(c) => set(i, { color: c })}
              style={{ width: 28, height: 24, padding: 1, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 3 }} />
          </div>
        </div>
      ))}
      <button style={{ ...INPUT, width: "100%", cursor: "pointer", marginBottom: 4 }}
        onClick={() => onChange({ pipe_labels: [...labels, { position: nextLabelPosition(labels), offset: DEFAULT_LABEL_OFFSET }] })}>
        {t("props.pipeLabelAdd")}
      </button>
    </div>
  );
}
