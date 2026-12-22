// The object «Energy» (`energy_view`, 06-12-2026, plan 2026-11-01-gestione-energia,
// phase 2): the energy of the house, or of a group, over a day, a month or a
// year. The tiles of the totals, the bars stacked by consumer with the period
// before as a dashed outline, the flow with the live power, the breakdown with
// «not attributed». A click on a bar goes down one grain; a click on a
// consumer with children goes down the tree.
//
// The data come from `/api/energy/*` of the runtime, or of the linked panel
// for the IDE in the cloud. In the editor: one fetch at the mount, no polling
// (UI rule 1); in the viewer: again every 60 s while the period is current.

import { useEffect, useMemo, useState } from "react";
import { api, type EnergyBreakdown, type EnergySeries, type EnergySummary } from "../api/client";
import { useAppStore } from "../store";
import type { SynopticObject, TagState } from "../types";
import { testoSistema } from "../i18n/testiSistema";
import {
  barsOf, breakdownRows, bucketLabel, canDescend, drillDown, HOUSE, isCurrent, kwhText, nodeName, pctText,
  periodTitle, powerText, rangeOf, scaleMax, shift, type Bar, type EnergyPeriod,
} from "../canvas/energyViewModel";
import { energyInks } from "../canvas/chartInks";

/** N2: the inks of the object, from the tone of its background. */
type Inks = ReturnType<typeof energyInks>;

const REFRESH_MS = 60_000;
const PERIODS: EnergyPeriod[] = ["day", "month", "year"];

interface Data {
  series: EnergySeries;
  previous: EnergySeries | null;
  breakdown: EnergyBreakdown;
  summary: EnergySummary | null;
}

export function EnergyView({ obj, width, editMode, tagValues, lang, light = false }: {
  obj: SynopticObject; width: number; editMode: boolean;
  tagValues: Record<string, TagState>; lang: string;
  /** N2: the background of the object is light (`energySurfaceIsLight`). */
  light?: boolean;
}) {
  const cfg = useAppStore((s) => s.project?.energy ?? null);
  const remote = useAppStore((s) => s.remoteConnected);
  const startNode = obj.energy_node || HOUSE;
  const startPeriod: EnergyPeriod = obj.energy_period ?? "day";
  const [period, setPeriod] = useState<EnergyPeriod>(startPeriod);
  const [anchor, setAnchor] = useState(() => new Date());
  const [path, setPath] = useState<string[]>([startNode]);
  const [data, setData] = useState<Data | null>(null);
  const [failed, setFailed] = useState(false);
  const w = (k: Parameters<typeof testoSistema>[0]) => testoSistema(k, lang);

  // The properties changed in the editor: start again from them.
  useEffect(() => { setPath([startNode]); }, [startNode]);
  useEffect(() => { setPeriod(startPeriod); setAnchor(new Date()); }, [startPeriod]);

  const node = path[path.length - 1];
  const atHouse = node === HOUSE;
  const showTotals = obj.energy_show_totals !== false;
  const showFlow = obj.energy_show_flow !== false && atHouse && !!cfg
    && (!!cfg.grid || !!cfg.production?.length || !!cfg.storage?.length);
  const showBreakdown = obj.energy_show_breakdown !== false;
  const anchorMs = anchor.getTime();

  useEffect(() => {
    if (!cfg) return;
    let alive = true;
    const at = new Date(anchorMs);
    const r = rangeOf(period, at);
    const p = rangeOf(period, shift(period, at, -1));
    const load = () => Promise.all([
      api.energySeries(remote, { node, from: r.from, to: r.to, grain: r.grain, children: true }),
      api.energySeries(remote, { node, from: p.from, to: p.to, grain: p.grain }).catch(() => null),
      api.energyBreakdown(remote, { node, from: r.from, to: r.to }),
      atHouse && showTotals ? api.energySummary(remote, { from: r.from, to: r.to }) : Promise.resolve(null),
    ]).then(([series, previous, breakdown, summary]) => {
      if (!alive) return;
      setData({ series, previous, breakdown, summary });
      setFailed(false);
    }).catch(() => {
      if (!alive) return;
      setData(null);
      setFailed(true);
    });
    void load();
    const timer = !editMode && isCurrent(period, at, new Date()) ? setInterval(() => void load(), REFRESH_MS) : null;
    return () => { alive = false; if (timer) clearInterval(timer); };
  }, [cfg, remote, node, period, anchorMs, editMode, atHouse, showTotals]);

  const unattributed = w("energy_unattributed");
  const bars = useMemo(() => (data ? barsOf(data.series, data.previous, unattributed) : []), [data, unattributed]);
  const rows = useMemo(() => (data ? breakdownRows(data.breakdown, unattributed) : []), [data, unattributed]);

  const fs = obj.font_size ?? 12;
  const ink = energyInks(light);
  const narrow = width < 560;
  const btn = (active: boolean): React.CSSProperties => ({
    background: active ? "#334155" : "transparent", color: active ? "#f8fafc" : ink.buttonText,
    border: "1px solid #334155", borderRadius: 4, padding: "1px 7px", fontSize: fs * 0.92, cursor: "pointer",
  });

  if (!cfg) {
    return <Centered fs={fs} ink={ink}>{w("energy_none")}</Centered>;
  }

  const current = isCurrent(period, anchor, new Date());
  const tiles: [string, string][] = [];
  if (atHouse && data?.summary) {
    const s = data.summary;
    tiles.push([w("energy_consumption"), kwhText(s.house, lang)]);
    if (s.grid_import !== null) tiles.push([w("energy_import"), kwhText(s.grid_import, lang)]);
    if (s.grid_export !== null) tiles.push([w("energy_export"), kwhText(s.grid_export, lang)]);
    if (s.production !== null) tiles.push([w("energy_production"), kwhText(s.production, lang)]);
    if (s.self_consumption !== null) tiles.push([w("energy_self_consumption"), kwhText(s.self_consumption, lang)]);
    if (s.self_sufficiency_pct !== null) tiles.push([w("energy_self_sufficiency"), pctText(s.self_sufficiency_pct)]);
  } else {
    tiles.push([w("energy_consumption"), kwhText(data?.breakdown.kwh_in ?? null, lang)]);
  }

  return (
    <div data-testid="energy-view" style={{
      width: "100%", height: "100%", boxSizing: "border-box", padding: 8, display: "flex", flexDirection: "column",
      gap: 6, color: ink.text, fontSize: fs, overflow: "hidden",
    }}>
      {/* The header: the node, the period, ◀ ▶, today. */}
      <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 3, fontWeight: 700, minWidth: 0 }}>
          {path.map((id, i) => (
            <span key={id + i} style={{ display: "flex", alignItems: "center", gap: 3 }}>
              {i > 0 && <span style={{ color: "#64748b" }}>›</span>}
              <span data-testid={`energy-crumb-${id}`}
                style={{ cursor: i < path.length - 1 ? "pointer" : "default", color: i < path.length - 1 ? ink.link : undefined }}
                onClick={() => i < path.length - 1 && setPath(path.slice(0, i + 1))}>
                {nodeName(cfg, id, w("energy_house"))}
              </span>
            </span>
          ))}
        </div>
        <div style={{ flex: 1 }} />
        <div style={{ display: "flex", gap: 3 }}>
          {PERIODS.map((p) => (
            <button key={p} data-testid={`energy-period-${p}`} style={btn(p === period)}
              onClick={() => setPeriod(p)}>
              {w(p === "day" ? "energy_day" : p === "month" ? "energy_month" : "energy_year")}
            </button>
          ))}
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
          <button data-testid="energy-prev" style={btn(false)} onClick={() => setAnchor(shift(period, anchor, -1))}>◀</button>
          <span data-testid="energy-title" style={{ minWidth: fs * 7, textAlign: "center" }}>{periodTitle(period, anchor, lang)}</span>
          <button data-testid="energy-next" style={{ ...btn(false), opacity: current ? 0.4 : 1 }} disabled={current}
            onClick={() => setAnchor(shift(period, anchor, 1))}>▶</button>
          <button data-testid="energy-today" style={{ ...btn(false), opacity: current ? 0.4 : 1 }} disabled={current}
            onClick={() => setAnchor(new Date())}>{w("energy_today")}</button>
        </div>
      </div>

      {showTotals && (
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
          {tiles.map(([label, value]) => (
            <div key={label} style={{ flex: "1 1 0", minWidth: fs * 7, background: ink.tile, border: `1px solid ${ink.tileBorder}`, borderRadius: 4, padding: "4px 8px" }}>
              <div style={{ fontSize: fs * 0.8, color: ink.subtle, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>{label}</div>
              <div style={{ fontSize: fs * 1.25, fontWeight: 700, whiteSpace: "nowrap" }}>{value}</div>
            </div>
          ))}
        </div>
      )}

      <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: narrow ? "column" : "row", gap: 8 }}>
        <Bars bars={bars} period={period} lang={lang} fs={fs} width={narrow ? width : width * 0.6}
          empty={failed || !data} emptyText={w("energy_none")} previousWord={w("energy_previous")} ink={ink}
          onPick={(b) => {
            const down = drillDown(period);
            if (down) { setPeriod(down); setAnchor(new Date(b.start)); }
          }} />
        {(showFlow || showBreakdown) && (
          <div style={{ flex: 2, minWidth: 0, minHeight: 0, display: "flex", flexDirection: "column", gap: 6 }}>
            {showFlow && <Flow cfg={cfg} tagValues={tagValues} lang={lang} fs={fs} w={w} ink={ink} />}
            {showBreakdown && (
              <div data-testid="energy-breakdown" style={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
                {rows.map((r) => {
                  const down = canDescend(cfg, r.id);
                  return (
                    <div key={r.id || "_rest"} data-testid={`energy-row-${r.id || "unattributed"}`}
                      onClick={() => down && setPath([...path, r.id])}
                      style={{ display: "grid", gridTemplateColumns: "10px 1fr auto auto", alignItems: "center", gap: 6, padding: "2px 0", cursor: down ? "pointer" : "default" }}>
                      <span style={{ width: 10, height: 10, borderRadius: 2, background: r.color }} />
                      <span style={{ minWidth: 0 }}>
                        <span style={{ display: "block", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis", color: down ? ink.link : undefined }}>
                          {r.name}{down ? " ›" : ""}
                        </span>
                        <span style={{ display: "block", height: 3, background: "#334155", borderRadius: 2 }}>
                          <span style={{ display: "block", height: 3, width: `${Math.min(100, r.pct)}%`, background: r.color, borderRadius: 2 }} />
                        </span>
                      </span>
                      <span style={{ whiteSpace: "nowrap" }}>{kwhText(r.kwh, lang)}</span>
                      <span style={{ whiteSpace: "nowrap", color: ink.subtle, minWidth: fs * 2.8, textAlign: "right" }}>{pctText(r.pct)}</span>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

function Centered({ fs, ink, children }: { fs: number; ink: Inks; children: React.ReactNode }) {
  return (
    <div data-testid="energy-view" style={{ width: "100%", height: "100%", display: "flex", alignItems: "center", justifyContent: "center", color: ink.subtle, fontSize: fs }}>
      {children}
    </div>
  );
}

/** The bars: stacked parts, the period before as a dashed outline. */
function Bars({ bars, period, lang, fs, width, empty, emptyText, previousWord, onPick, ink }: {
  bars: Bar[]; period: EnergyPeriod; lang: string; fs: number; width: number;
  empty: boolean; emptyText: string; previousWord: string; onPick: (b: Bar) => void; ink: Inks;
}) {
  const max = scaleMax(bars);
  // One label every `step` bars, so that they do not overlap.
  const step = Math.max(1, Math.ceil((bars.length * fs * 1.6) / Math.max(width, 1)));
  const canPick = drillDown(period) !== null;
  return (
    <div data-testid="energy-bars" style={{ flex: 3, minWidth: 0, minHeight: 0, display: "flex", flexDirection: "column", position: "relative" }}>
      <div style={{ fontSize: fs * 0.8, color: ink.subtle, display: "flex", justifyContent: "space-between" }}>
        <span>{empty ? "" : kwhText(max, lang)}</span>
        <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
          <span style={{ width: 10, height: 8, border: `1px dashed ${ink.subtle}` }} />{previousWord}
        </span>
      </div>
      <div style={{ flex: 1, minHeight: 0, display: "flex", alignItems: "flex-end", gap: 2, borderBottom: "1px solid #475569", position: "relative" }}>
        {bars.map((b) => (
          <div key={b.start} title={`${bucketLabel(period, b.start, lang)} — ${kwhText(b.total, lang)}${b.previous !== null ? ` (${previousWord}: ${kwhText(b.previous, lang)})` : ""}`}
            onClick={() => canPick && onPick(b)}
            style={{ flex: 1, minWidth: 0, height: "100%", position: "relative", display: "flex", flexDirection: "column-reverse", cursor: canPick ? "pointer" : "default" }}>
            {b.parts.map((p) => (
              <div key={p.id || "_rest"} style={{ height: `${(Math.max(0, p.kwh) / max) * 100}%`, background: p.color, flexShrink: 0 }} />
            ))}
            {b.previous !== null && b.previous > 0 && (
              <div style={{ position: "absolute", bottom: 0, left: "-1px", right: "-1px", height: `${(b.previous / max) * 100}%`,
                border: `1px dashed ${ink.subtle}`, borderBottom: "none", boxSizing: "border-box", pointerEvents: "none" }} />
            )}
          </div>
        ))}
        {empty && (
          <div style={{ position: "absolute", inset: 0, display: "flex", alignItems: "center", justifyContent: "center", color: ink.subtle }}>
            {emptyText}
          </div>
        )}
      </div>
      <div style={{ display: "flex", gap: 2, fontSize: fs * 0.75, color: ink.subtle }}>
        {bars.map((b, i) => (
          <span key={b.start} style={{ flex: 1, minWidth: 0, textAlign: "center", overflow: "hidden" }}>
            {i % step === 0 ? bucketLabel(period, b.start, lang) : ""}
          </span>
        ))}
      </div>
    </div>
  );
}

/** The flow: grid, production and storage toward the house, with the live
 *  power of the engine tags. Grid: + = import; storage: + = charge. */
function Flow({ cfg, tagValues, lang, fs, w, ink }: {
  cfg: NonNullable<ReturnType<typeof useAppStore.getState>["project"]>["energy"];
  tagValues: Record<string, TagState>; lang: string; fs: number;
  w: (k: Parameters<typeof testoSistema>[0]) => string;
  ink: Inks;
}) {
  const power = (id: string): number | null => {
    const v = Number(tagValues[`energy.${id}.power`]?.value);
    return Number.isFinite(v) ? v : null;
  };
  const sum = (ids: string[]): number | null => {
    const vs = ids.map(power).filter((v): v is number => v !== null);
    return vs.length ? vs.reduce((a, b) => a + b, 0) : null;
  };
  const grid = cfg?.grid ? power(cfg.grid.id) : undefined;
  const pv = cfg?.production?.length ? sum(cfg.production.map((p) => p.id)) : undefined;
  const bat = cfg?.storage?.length ? sum(cfg.storage.map((s) => s.id)) : undefined;
  const house = power(HOUSE);
  // The house is on the right; grid on the left, production above, storage
  // below. A line goes from each one to the house; the arrow in the middle
  // follows the energy (`into` = toward the house, null = no flow).
  const H = [178, 55] as const;
  const line = (x: number, y: number, into: boolean | null, color: string) => {
    const [ax, ay, bx, by] = into === false ? [H[0], H[1], x, y] : [x, y, H[0], H[1]];
    const mx = (ax + bx) / 2; const my = (ay + by) / 2;
    const ang = Math.atan2(by - ay, bx - ax);
    const a = 5;
    return (
      <g>
        <line x1={x} y1={y} x2={H[0]} y2={H[1]} stroke={color} strokeWidth={1.5} opacity={into === null ? 0.3 : 1} />
        {into !== null && (
          <polygon fill={color} points={`${mx + a * Math.cos(ang)},${my + a * Math.sin(ang)} ${mx + a * Math.cos(ang + 2.5)},${my + a * Math.sin(ang + 2.5)} ${mx + a * Math.cos(ang - 2.5)},${my + a * Math.sin(ang - 2.5)}`} />
        )}
      </g>
    );
  };
  const dir = (v: number | null | undefined, positiveInto: boolean): boolean | null =>
    v === null || v === undefined || Math.abs(v) < 1 ? null : (v > 0) === positiveInto;
  // Two lines: the name (with the direction, when it has one), then the power.
  const label = (x: number, y: number, name: string, v: number | null | undefined, anchor: "start" | "end") => (
    <text x={x} y={y} textAnchor={anchor} fill={ink.text} fontSize={9}>
      <tspan x={x} fill={ink.subtle}>{name}</tspan>
      <tspan x={x} dy={11} fontWeight={700}>{powerText(v === undefined || v === null ? null : Math.abs(v), lang)}</tspan>
    </text>
  );
  const way = (v: number | null | undefined, plus: string, minus: string) =>
    v === null || v === undefined || Math.abs(v) < 1 ? "" : ` · ${v > 0 ? plus : minus}`;
  return (
    <svg data-testid="energy-flow" viewBox="0 0 240 110" style={{ width: "100%", maxHeight: fs * 10, flexShrink: 0 }}>
      {grid !== undefined && line(34, 55, dir(grid, true), "#38bdf8")}
      {pv !== undefined && line(110, 14, dir(pv, true), "#facc15")}
      {bat !== undefined && line(110, 96, dir(bat, false), "#22c55e")}
      {grid !== undefined && <circle cx={34} cy={55} r={5} fill="#38bdf8" />}
      {pv !== undefined && <circle cx={110} cy={14} r={5} fill="#facc15" />}
      {bat !== undefined && <circle cx={110} cy={96} r={5} fill="#22c55e" />}
      <circle cx={H[0]} cy={H[1]} r={7} fill={ink.houseDot} />
      {grid !== undefined && label(4, 30, w("energy_grid") + way(grid, w("energy_import"), w("energy_export")), grid, "start")}
      {pv !== undefined && label(102, 10, w("energy_production"), pv, "end")}
      {bat !== undefined && label(102, 92, w("energy_storage") + way(bat, w("energy_charge"), w("energy_discharge")), bat, "end")}
      {label(236, 76, w("energy_house"), house, "end")}
    </svg>
  );
}
