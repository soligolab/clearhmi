// The measure markers and their table, under the expanded trend (plan
// docs/plans/2026-12-10-grafici-trend-e-barre.md, phase T4).
//
// The list of markers lives in TrendExpanded (`trendMarkers.ts`); this panel
// shows the pair «from» / «to», the button «Clear markers» and, for each
// visible trace, the measures the server computes between the two markers
// (`GET /api/history/measures`, phase T3). The table shows only the visible
// traces (decision of the maintainer, 12-12-2026).
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import type { HistoryMeasures } from "@/types";
import { panelParts } from "@/canvas/panelTime";
import { formatDuration, measureTexts } from "@/canvas/trendMeasures";
import { measureRange, type MarkerState } from "@/canvas/trendMarkers";
import { MARKER_COLOR } from "@/canvas/TrendCanvas";

interface TrendMeasuresPanelProps {
  state: MarkerState;
  /** The maximum number of markers, already in 2..6. */
  max: number;
  tags: string[];
  labels?: string[];
  colors: string[];
  units?: (string | undefined)[];
  decimals?: (number | undefined)[];
  hidden: Set<number>;
  onChoose: (side: "from" | "to", n: number) => void;
  onClear: () => void;
}

/** The answer for one interval: the measures, null for an old gateway that
 *  does not compute them, or an error. */
type Answer = { key: string; result: HistoryMeasures | null | "error" };

const due = (n: number) => String(n).padStart(2, "0");

/** «14:32:05», with the day before it when it is not today (panel time). */
function markerTime(ts: number): string {
  const p = panelParts(ts);
  const now = panelParts(Date.now());
  const hms = `${due(p.ore)}:${due(p.minuti)}:${due(p.secondi)}`;
  const today = p.anno === now.anno && p.mese === now.mese && p.giorno === now.giorno;
  return today ? hms : `${due(p.giorno)}/${due(p.mese)} ${hms}`;
}

const SELECT: React.CSSProperties = {
  background: "#1e293b", color: "#e2e8f0", border: "1px solid #334155", borderRadius: 4,
  padding: "2px 4px", fontSize: 12,
};
const CELL: React.CSSProperties = { padding: "3px 8px", textAlign: "right", whiteSpace: "nowrap" };
const HEAD: React.CSSProperties = { ...CELL, color: "#64748b", fontWeight: 600, borderBottom: "1px solid #1e293b" };

export function TrendMeasuresPanel({
  state, max, tags, labels, colors, units, decimals, hidden, onChoose, onClear,
}: TrendMeasuresPanelProps) {
  const { t } = useTranslation();
  const range = measureRange(state);
  const asked = tags.filter(Boolean);
  const key = range ? `${range.fromMs}|${range.toMs}|${asked.join(",")}` : "";
  const [answer, setAnswer] = useState<Answer | null>(null);

  useEffect(() => {
    if (!range || asked.length === 0) return;
    let cancelled = false;
    api.getHistoryMeasures(asked, range.fromMs, range.toMs)
      .then((r) => { if (!cancelled) setAnswer({ key, result: r }); })
      .catch(() => { if (!cancelled) setAnswer({ key, result: "error" }); });
    return () => { cancelled = true; };
    // `key` holds the interval and the tags.
  }, [key]);

  const current = answer && answer.key === key ? answer.result : undefined;
  const measures = current && current !== "error" ? current.measures : [];
  const visible = tags.map((tag, i) => ({ tag, i })).filter(({ tag, i }) => tag && !hidden.has(i));
  const rows = visible.map(({ tag, i }) => {
    const m = measures.find((k) => k.tag === tag);
    return { i, tag, m, texts: m && range ? measureTexts(m, units?.[i], decimals?.[i], range.toMs - range.fromMs) : null };
  });
  const anyBoolean = rows.some((r) => r.m?.boolean);
  const markerOption = (n: number, ts: number) => (
    <option key={n} value={n}>{`M${n} · ${markerTime(ts)}`}</option>
  );

  let note: string | null = null;
  if (state.markers.length < 2) note = t("trendExpanded.markersHint", { max });
  else if (!range) note = t("trendExpanded.markersSame");
  else if (current === undefined) note = t("trendExpanded.measuresLoading");
  else if (current === null) note = t("trendExpanded.measuresUnavailable");
  else if (current === "error") note = t("trendExpanded.measuresError");

  return (
    <div
      data-testid="trend-measures"
      style={{
        flexShrink: 0, maxHeight: "40%", overflow: "auto", borderTop: "1px solid #1e293b",
        padding: "6px 10px", fontSize: 12, color: "#94a3b8",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
        <span style={{ color: MARKER_COLOR, fontWeight: 600 }}>{t("trendExpanded.markers")}</span>
        {state.markers.length >= 2 && (
          <>
            <label style={{ display: "flex", alignItems: "center", gap: 4 }}>
              {t("trendExpanded.markerFrom")}
              <select
                data-testid="trend-marker-from"
                style={SELECT}
                value={state.from ?? ""}
                onChange={(e) => onChoose("from", Number(e.target.value))}
              >
                {state.markers.map((m) => markerOption(m.n, m.ts))}
              </select>
            </label>
            <label style={{ display: "flex", alignItems: "center", gap: 4 }}>
              {t("trendExpanded.markerTo")}
              <select
                data-testid="trend-marker-to"
                style={SELECT}
                value={state.to ?? ""}
                onChange={(e) => onChoose("to", Number(e.target.value))}
              >
                {state.markers.map((m) => markerOption(m.n, m.ts))}
              </select>
            </label>
          </>
        )}
        {range && (
          <span data-testid="trend-measures-span" style={{ color: "#e2e8f0" }}>
            {`M${range.first.n} → M${range.second.n} · Δt ${formatDuration(range.toMs - range.fromMs)}`}
          </span>
        )}
        <div style={{ flex: 1 }} />
        <button
          data-testid="trend-markers-clear"
          onClick={onClear}
          disabled={state.markers.length === 0}
          style={{
            padding: "2px 8px", fontSize: 12, borderRadius: 4,
            cursor: state.markers.length === 0 ? "default" : "pointer",
            border: "1px solid #334155", background: "#1e293b",
            color: state.markers.length === 0 ? "#334155" : "#94a3b8",
          }}
        >{t("trendExpanded.clearMarkers")}</button>
      </div>
      {note !== null && <div data-testid="trend-measures-note" style={{ marginTop: 4 }}>{note}</div>}
      {range && current && current !== "error" && rows.length > 0 && (
        <table data-testid="trend-measures-table" style={{ borderCollapse: "collapse", marginTop: 4, color: "#e2e8f0" }}>
          <thead>
            <tr>
              <th style={{ ...HEAD, textAlign: "left" }}>{t("trendExpanded.colTrace")}</th>
              <th style={HEAD}>{`M${range.first.n}`}</th>
              <th style={HEAD}>{`M${range.second.n}`}</th>
              <th style={HEAD}>Δ</th>
              <th style={HEAD}>{t("trendExpanded.colMin")}</th>
              <th style={HEAD}>{t("trendExpanded.colMax")}</th>
              <th style={HEAD}>{t("trendExpanded.colMean")}</th>
              <th style={HEAD}>{t("trendExpanded.colIntegral")}</th>
              <th style={HEAD}>{t("trendExpanded.colSlope")}</th>
              {anyBoolean && <th style={HEAD}>{t("trendExpanded.colOn")}</th>}
              {anyBoolean && <th style={HEAD}>{t("trendExpanded.colSwitches")}</th>}
            </tr>
          </thead>
          <tbody>
            {rows.map(({ i, tag, texts }) => (
              <tr key={i} data-testid={`trend-measures-row-${i}`}>
                <td style={{ ...CELL, textAlign: "left" }}>
                  <span style={{
                    display: "inline-block", width: 8, height: 8, borderRadius: 2, marginRight: 6, background: colors[i],
                  }} />
                  {labels?.[i] ?? tag}
                </td>
                <td style={CELL}>{texts?.from ?? "—"}</td>
                <td style={CELL}>{texts?.to ?? "—"}</td>
                <td style={CELL}>{texts?.delta ?? "—"}</td>
                <td style={CELL}>{texts?.min ?? "—"}</td>
                <td style={CELL}>{texts?.max ?? "—"}</td>
                <td style={CELL}>{texts?.mean ?? "—"}</td>
                <td style={CELL}>{texts?.integral ?? "—"}</td>
                <td style={CELL}>{texts?.slope ?? "—"}</td>
                {anyBoolean && <td style={CELL}>{texts?.on ?? "—"}</td>}
                {anyBoolean && <td style={CELL}>{texts?.switches ?? "—"}</td>}
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}
