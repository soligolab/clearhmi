import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import { AlarmMarker } from "@/components/AlarmMarker";
import { TrendCanvas } from "@/canvas/TrendCanvas";
import { UiLangSelect } from "@/components/UiLangSelect";
import { ThemeToggle } from "@/components/ThemeToggle";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import { resolveMsg } from "@/i18n/projectI18n";
import { ALARM_PRIORITY } from "@/alarmSeverity";
import type { AlarmState } from "@/types";
import { clock } from "./connection";

const BTN: React.CSSProperties = {
  height: 44, padding: "0 14px", borderRadius: 6, cursor: "pointer",
  border: "1px solid var(--brand-border, #475569)", background: "transparent", color: "inherit",
};

const LABEL: React.CSSProperties = {
  fontSize: 11, fontWeight: 600, letterSpacing: ".08em", textTransform: "uppercase",
  color: "var(--brand-text-muted, #94a3b8)", padding: "4px 0 6px",
};

/** The alarms to acknowledge, and the ones that are not normal. */
export function alarmsToShow(alarms: Record<string, AlarmState>, onlyUnacked: boolean): AlarmState[] {
  return Object.values(alarms)
    .filter((a) => a.isa_state !== "normal")
    .filter((a) => !onlyUnacked || a.isa_state === "active_unacked" || a.isa_state === "normal_unacked")
    .sort((a, b) => {
      const pa = ALARM_PRIORITY[a.severity ?? a.def.severity ?? "Warning"];
      const pb = ALARM_PRIORITY[b.severity ?? b.def.severity ?? "Warning"];
      if (pa !== pb) return pa - pb;
      return (b.activated_at_ms ?? 0) - (a.activated_at_ms ?? 0);
    });
}

export function unackedCount(alarms: Record<string, AlarmState>): number {
  return Object.values(alarms).filter((a) => a.isa_state === "active_unacked" || a.isa_state === "normal_unacked").length;
}

/**
 * The Alarms section (phase 2c): the ISA-18.2 mark, the title 700 when it
 * waits for the acknowledgement, the state in words, and «Riconosci» on the
 * row. No blinking: the state reads from the mark and the text.
 */
export function AlarmsSection({ offline }: { offline: boolean }) {
  const { t } = useTranslation();
  const alarms = useAppStore((s) => s.alarms);
  const updateAlarm = useAppStore((s) => s.updateAlarm);
  const user = useAppStore((s) => s.authUser);
  const languages = useAppStore((s) => s.project?.languages);
  const lang = useAppStore((s) => s.projectLang);
  const [onlyUnacked, setOnlyUnacked] = useState(false);
  const list = alarmsToShow(alarms, onlyUnacked);
  const toAck = list.filter((a) => a.isa_state === "active_unacked" || a.isa_state === "normal_unacked");
  const total = alarmsToShow(alarms, false).length;

  const ack = async (a: AlarmState) => {
    try {
      await api.ackAlarm(a.def.id, user ?? undefined);
      updateAlarm({ ...a, isa_state: a.isa_state === "active_unacked" ? "active_acked" : "normal", acknowledged: true, ack_at_ms: Date.now() });
    } catch { /* the stream of the alarms reconciles */ }
  };
  const ackVisible = async () => {
    if (!(await conferma(t("operator.ackVisibleConfirm", { count: toAck.length })))) return;
    for (const a of toAck) await ack(a);
  };

  const stateText = (a: AlarmState) => {
    if (a.isa_state === "active_unacked") return t("operator.alarmActiveUnacked");
    if (a.isa_state === "active_acked") {
      return a.ack_at_ms ? t("operator.alarmAckedAt", { time: clock(a.ack_at_ms) }) : t("operator.alarmAcked");
    }
    return a.normalized_at_ms ? t("operator.alarmBackAt", { time: clock(a.normalized_at_ms) }) : t("operator.alarmBack");
  };

  return (
    <div data-testid="op-alarms" style={{ padding: "8px 16px" }}>
      <div role="tablist" style={{ display: "flex", gap: 6, marginBottom: 8 }}>
        {([false, true] as const).map((only) => (
          <button key={String(only)} type="button" role="tab" aria-selected={onlyUnacked === only}
            data-testid={only ? "op-alarms-unacked" : "op-alarms-all"} onClick={() => setOnlyUnacked(only)}
            style={{ ...BTN, background: onlyUnacked === only ? "var(--brand-surface-2, #334155)" : "transparent", fontWeight: onlyUnacked === only ? 600 : 400 }}>
            {only ? t("operator.alarmsUnacked", { count: unackedCount(alarms) }) : t("operator.alarmsAll", { count: total })}
          </button>
        ))}
      </div>
      {list.length === 0 && <div style={{ padding: "16px 0", color: "var(--brand-text-muted, #94a3b8)" }}>{t("operator.noAlarms")}</div>}
      {list.map((a) => {
        const unacked = a.isa_state !== "active_acked";
        return (
          <div key={a.def.id} data-testid={`op-alarm-${a.def.id}`} style={{
            display: "flex", alignItems: "center", gap: 10, padding: "10px 8px", marginBottom: 6, borderRadius: 6,
            border: `1px ${a.isa_state === "normal_unacked" ? "dashed" : "solid"} var(--brand-surface-2, #334155)`,
          }}>
            <AlarmMarker severity={a.severity ?? a.def.severity ?? "Warning"} isa={a.isa_state} size={22} />
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ fontWeight: unacked ? 700 : 400 }}>{resolveMsg(a.message ?? a.def.message ?? a.def.id, lang, languages) || a.def.id}</div>
              <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
                {stateText(a)}{a.activated_at_ms ? ` · ${clock(a.activated_at_ms)}` : ""}
              </div>
            </div>
            {unacked && (
              <button type="button" data-testid={`op-alarm-ack-${a.def.id}`} disabled={offline} onClick={() => void ack(a)}
                style={{ ...BTN, fontWeight: 600, opacity: offline ? 0.6 : 1 }}>{t("operator.ack")}</button>
            )}
          </div>
        );
      })}
      <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", padding: "8px 0" }}>{t("operator.alarmLegend")}</div>
      {toAck.length > 1 && (
        <button type="button" data-testid="op-alarms-ack-visible" disabled={offline} onClick={() => void ackVisible()}
          style={{ ...BTN, width: "100%" }}>{t("operator.ackVisible", { count: toAck.length })}</button>
      )}
    </div>
  );
}

const RANGES: { key: string; s: number }[] = [
  { key: "1h", s: 3600 }, { key: "8h", s: 8 * 3600 }, { key: "24h", s: 24 * 3600 }, { key: "7d", s: 7 * 24 * 3600 },
];

/**
 * The Trend section (phase 2c): the tags of the trend objects of the project,
 * one at a time, over 1 h, 8 h, 24 h or 7 days. The chart is the same one of
 * the pages, so the reading under the finger and the empty spans are the same.
 */
export function TrendSection({ tags }: { tags: string[] }) {
  const { t } = useTranslation();
  const project = useAppStore((s) => s.project);
  const [tag, setTag] = useState<string | null>(tags[0] ?? null);
  const [range, setRange] = useState(RANGES[0]);
  const box = useRef<HTMLDivElement>(null);
  const [w, setW] = useState(358);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const read = () => setW(Math.max(200, el.clientWidth));
    read();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const def = useMemo(() => project?.tags?.find((x) => x.id === tag), [project, tag]);

  if (tags.length === 0) {
    return <div data-testid="op-trend-empty" style={{ padding: 16, color: "var(--brand-text-muted, #94a3b8)" }}>{t("operator.noTrends")}</div>;
  }
  return (
    <div data-testid="op-trend" ref={box} style={{ padding: "8px 16px" }}>
      <div role="tablist" style={{ display: "flex", gap: 6, marginBottom: 8 }}>
        {RANGES.map((r) => (
          <button key={r.key} type="button" role="tab" aria-selected={range.key === r.key} data-testid={`op-trend-range-${r.key}`}
            onClick={() => setRange(r)} style={{ ...BTN, flex: 1, padding: 0, background: range.key === r.key ? "var(--brand-surface-2, #334155)" : "transparent", fontWeight: range.key === r.key ? 600 : 400 }}>
            {t(`operator.range_${r.key}`)}
          </button>
        ))}
      </div>
      {tag && (
        <TrendCanvas key={`${tag}:${range.key}`} tags={[tag]} windowS={range.s} width={w - 32} height={260}
          yUnit={def?.unit} seriesUnits={[def?.unit]} seriesDecimals={[def?.decimals]} corpo={12} />
      )}
      <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", padding: "8px 0" }}>{t("operator.trendHint")}</div>
      <div style={LABEL}>{t("operator.trendTags")}</div>
      <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
        {tags.map((id) => {
          const d = project?.tags?.find((x) => x.id === id);
          return (
            <button key={id} type="button" aria-pressed={tag === id} data-testid={`op-trend-tag-${id}`} onClick={() => setTag(id)}
              style={{ ...BTN, background: tag === id ? "var(--brand-surface-2, #334155)" : "transparent", fontWeight: tag === id ? 600 : 400 }}>
              {d?.description?.trim() || id}
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** The More section: language, theme, who is in, and sign in or out. */
export function MoreSection({ onLogin, onLogout }: { onLogin: () => void; onLogout: () => void }) {
  const { t } = useTranslation();
  const user = useAppStore((s) => s.authUser);
  const role = useAppStore((s) => s.authRole);
  const token = useAppStore((s) => s.authToken);
  // On the remote screen the gateway may carry the session while the viewer
  // holds only the sentinel (phase D7): that user is in too. A panel user
  // from the link signs out here, which closes the panel session; the cloud
  // user signs out of the cloud, not of the panel, so no button for it.
  const dalGateway = useAppStore((s) => s.sessioneDalGateway);
  const tokenVero = !!token && token !== "no-auth";
  const signedIn = !!user && (tokenVero || dalGateway !== null);
  const puoUscire = signedIn && (tokenVero || dalGateway === "pannello");
  return (
    <div data-testid="op-more" style={{ padding: "8px 16px", display: "flex", flexDirection: "column", gap: 12 }}>
      <div style={LABEL}>{t("operator.language")}</div>
      <UiLangSelect />
      <div style={LABEL}>{t("operator.theme")}</div>
      <ThemeToggle />
      <div style={LABEL}>{t("operator.account")}</div>
      <div style={{ fontSize: 14 }}>{signedIn ? t("operator.signedInAs", { user, role: role ?? "" }) : t("operator.anonymous")}</div>
      {puoUscire
        ? <button type="button" data-testid="op-logout" onClick={onLogout} style={BTN}>{t("operator.signOut")}</button>
        : !signedIn && <button type="button" data-testid="op-login" onClick={onLogin} style={BTN}>{t("operator.signIn")}</button>}
    </div>
  );
}
