// The list of the traces of a trend (test of the 15-12-2026, plan
// docs/plans/2026-12-15-trend-marker-e-menu-tracce.md).
//
// The legend of the trend is one row. With 13 traces only the first were in
// view. When the row is too short the trend shows one button in its place;
// the button opens this list: one row for each trace, as tall as a finger
// needs, with the colour, the name and the state. «All» and «None» are at
// the top. A tap outside closes the list.

import { useEffect, useRef, type CSSProperties, type RefObject } from "react";
import { TendinaFluttuante } from "@/components/TendinaFluttuante";
import { TOUCH_MIN } from "@/ui/base";

export interface TrendSeriesEntry {
  index: number;
  name: string;
  color: string;
  hidden: boolean;
  /** The text shown after the name of a trace with Bad quality. */
  bad?: string;
}

const ROW: CSSProperties = {
  display: "flex", alignItems: "center", gap: 10, width: "100%", boxSizing: "border-box",
  minHeight: TOUCH_MIN, padding: "0 12px", background: "transparent", border: "none",
  borderBottom: "1px solid #1e293b", cursor: "pointer", textAlign: "left", fontSize: 14,
};
const HEAD_BTN: CSSProperties = {
  flex: 1, minHeight: TOUCH_MIN, background: "#1e293b", border: "1px solid #334155",
  borderRadius: 4, color: "#cbd5e1", cursor: "pointer", fontSize: 13,
};

export function TrendSeriesMenu({ anchor, entries, onToggle, onAll, onNone, onClose, allText, noneText }: {
  anchor: RefObject<HTMLElement | null>;
  entries: TrendSeriesEntry[];
  onToggle: (index: number) => void;
  onAll: () => void;
  onNone: () => void;
  onClose: () => void;
  allText: string;
  noneText: string;
}) {
  const ref = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    const outside = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (target && (ref.current?.contains(target) || anchor.current?.contains(target))) return;
      onClose();
    };
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", key);
    };
  }, [anchor, onClose]);

  return (
    <TendinaFluttuante
      ancora={anchor}
      rif={ref}
      altezzaMax={TOUCH_MIN * 9}
      larghezzaMax={360}
      role="menu"
      data-testid="trend-series-menu"
      stile={{
        background: "#0f172a", border: "1px solid #334155", borderRadius: 6,
        boxShadow: "0 8px 24px #000a", minWidth: 220,
      }}
    >
      <div style={{ display: "flex", gap: 6, padding: 6, position: "sticky", top: 0, background: "#0f172a" }}>
        <button type="button" data-testid="trend-series-all" style={HEAD_BTN} onClick={onAll}>{allText}</button>
        <button type="button" data-testid="trend-series-none" style={HEAD_BTN} onClick={onNone}>{noneText}</button>
      </div>
      {entries.map((e) => (
        <button
          key={e.index}
          type="button"
          role="menuitemcheckbox"
          aria-checked={!e.hidden}
          data-testid={`trend-series-row-${e.index}`}
          style={ROW}
          onClick={() => onToggle(e.index)}
        >
          <span style={{
            width: 16, height: 16, borderRadius: 3, flexShrink: 0, boxSizing: "border-box",
            background: e.hidden ? "transparent" : e.color, border: `2px solid ${e.hidden ? "#475569" : e.color}`,
          }} />
          <span style={{
            flex: 1, color: e.hidden ? "#64748b" : "#e2e8f0", whiteSpace: "nowrap",
            overflow: "hidden", textOverflow: "ellipsis",
          }}>
            {e.name}
            {e.bad && <span style={{ color: "#f59e0b", marginLeft: 6 }}>({e.bad})</span>}
          </span>
          <span style={{ color: e.hidden ? "#475569" : "#22c55e", fontSize: 16, width: 18, textAlign: "center" }}>
            {e.hidden ? "" : "✓"}
          </span>
        </button>
      ))}
    </TendinaFluttuante>
  );
}
