import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { corpoAnnotazione, corpoSecondario } from "@/canvas/geometriaTesto";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import { canShelveAlarms } from "@/auth/permissions";
import { useAlarmStream } from "@/ws/alarmStream";
import { AlarmHistory } from "@/components/AlarmHistory";
import { effectiveProjectLang, resolveMsg } from "@/i18n/projectI18n";
import { playAlarmBeep, worstSeverity } from "@/alarmSound";
import { SEV_COLOR } from "@/alarmSeverity";
import { AlarmMarker } from "@/components/AlarmMarker";
import type { AlarmSeverity, AlarmState, ShelvedAlarm } from "@/types";
import { CampoNumero } from "@/components/CampoNumero";
import { testoSistema } from "@/i18n/testiSistema";
import { useLinguaContenuti } from "@/i18n/linguaContenuti";
import { DarkPage } from "@/canvas/pageTone";
import { alarmBellInks, ALARM_BELL_SURFACE } from "@/canvas/widgetInks";

// ── AlarmBellPanel ────────────────────────────────────────────────────────────
//
// Estratto da `AlarmPanel` (ex chrome fissa in RuntimeView.tsx): stessa logica
// di ack/shelve/unshelve e storico, ma pensato per essere montato come oggetto
// SCADA piazzabile (`alarm_bell`) invece che fisso in alto a destra. Il
// dropdown esce dal proprio `foreignObject` via portale in `document.body`,
// ancorato alla posizione a schermo del bottone (funziona con zoom/pan canvas).

export interface AlarmBellPanelProps {
  idPrefix?: string;
  allowedSev?: AlarmSeverity[];
  showHistory?: boolean;
  showShelve?: boolean;
  badgeFill?: string;
  /** Il corpo del testo (25-10-2026): pulsante, intestazioni e nomi; badge,
   *  messaggi e ACK lo seguono (`corpoSecondario`), le note piccole
   *  (`corpoAnnotazione`), la campana due punti sopra. 12 = i numeri di prima. */
  corpo?: number;
  // ── F7.5 — segnalazione acustica ────────────────────────────────────────
  /** Attiva il suono alla comparsa di allarmi non confermati. */
  sound?: boolean;
  /** Severità che suonano (vuoto/assente = tutte). */
  soundSeverities?: AlarmSeverity[];
  /** Intervallo di ripetizione in secondi. Default 20. */
  soundRepeatS?: number;
  /** Silenzio imposto dall'esterno (in editor: mai suoni durante il disegno). */
  muted?: boolean;
}

/** One activation of one alarm: the key of «Silence». */
function activationKey(a: AlarmState): string {
  return `${a.def.id}@${a.activated_at_ms ?? 0}`;
}

export function AlarmBellPanel({ idPrefix = "", allowedSev, showHistory = true, showShelve = true, badgeFill,
  sound = false, soundSeverities, soundRepeatS = 20, muted: mutedProp, corpo = 12 }: AlarmBellPanelProps) {
  const lingua = useLinguaContenuti();
  // N2: the text of the button follows its fill (twin `alarm_bell_text_rgb`).
  const ink = alarmBellInks(badgeFill, useContext(DarkPage));
  const { t } = useTranslation();
  useAlarmStream();

  const alarms = useAppStore((s) => s.alarms);
  // F1.3: messaggi di allarme localizzati come ogni altro testo di progetto.
  const langTable = useAppStore((s) => s.project?.languages);
  const projLang = useAppStore((s) => s.projectLang);
  const msgLang = effectiveProjectLang(langTable) || projLang;
  const updateAlarm = useAppStore((s) => s.updateAlarm);
  const authUser = useAppStore((s) => s.authUser);
  // Shelve and unshelve are Supervisor+ (decision 17 of 18-12-2026, as the
  // manual says). An Operator still sees the shelved alarms and their state.
  const canShelve = canShelveAlarms(useAppStore((s) => s.authRole));
  const [open, setOpen] = useState(false);
  const [panelTab, setPanelTab] = useState<"attivi" | "storico">("attivi");
  const [shelved, setShelved] = useState<ShelvedAlarm[]>([]);
  // shelveOpen: id of alarm whose inline shelve-form is expanded, or null
  const [shelveOpen, setShelveOpen] = useState<string | null>(null);
  const [shelveReason, setShelveReason] = useState("");
  const [shelveHours, setShelveHours] = useState<number>(8);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const [anchor, setAnchor] = useState<{ top: number; left: number } | null>(null);

  const { active, unack } = useMemo(() => {
    const list: AlarmState[] = Object.values(alarms).filter((a) => {
      if (idPrefix && !a.def.id.startsWith(idPrefix)) return false;
      if (allowedSev && allowedSev.length > 0 && !allowedSev.includes(a.def.severity!)) return false;
      return true;
    });
    const active = list
      .filter((a) => a.active)
      .sort((a, b) => (b.activated_at_ms ?? 0) - (a.activated_at_ms ?? 0));
    const unack = active.filter((a) => !a.acknowledged);
    return { active, unack };
  }, [alarms, idPrefix, allowedSev]);

  // ── F7.5 — segnalazione acustica ─────────────────────────────────────────
  // Suona alla comparsa di un allarme non confermato e poi ogni
  // `soundRepeatS`, finché resta non confermato. Il pulsante "tacita" ferma il
  // suono per gli allarmi ATTUALI: un allarme nuovo lo riattiva da solo,
  // altrimenti "tacita" diventerebbe uno spegnimento permanente che nessuno
  // ricorda di annullare.
  const [muted, setMuted] = useState(false);
  // Keyed by activation, not by alarm: a new activation of the same alarm
  // sounds again (an alarm still true at the end of a shelve, ISA-18.2,
  // 18-12-2026). Before, «Silence» muted that alarm until the page reloaded.
  const silencedRef = useRef<Set<string>>(new Set());
  const lastBeepRef = useRef(0);

  const soundable = useMemo(() => unack.filter((a) =>
    !soundSeverities || soundSeverities.length === 0 || soundSeverities.includes(a.def.severity!)
  ), [unack, soundSeverities]);

  useEffect(() => {
    if (!sound || mutedProp) return;
    const pending = soundable.filter((a) => !silencedRef.current.has(activationKey(a)));
    if (pending.length === 0) return;
    const sev = worstSeverity(pending.map((a) => a.def.severity));
    if (!sev) return;
    const tick = () => {
      const now = Date.now();
      if (now - lastBeepRef.current < Math.max(2, soundRepeatS) * 1000) return;
      lastBeepRef.current = now;
      playAlarmBeep(sev);
    };
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [sound, mutedProp, soundable, soundRepeatS]);

  // "Tacita": segna come già suonati gli allarmi in corso.
  const silenceNow = () => {
    for (const a of soundable) silencedRef.current.add(activationKey(a));
    setMuted(true);
  };
  // Quando non resta niente da suonare, il pulsante torna disponibile.
  useEffect(() => {
    if (soundable.every((a) => silencedRef.current.has(activationKey(a)))) return;
    setMuted(false);
  }, [soundable]);

  // The shelved alarms as the engine broadcasts them (ISA-18.2, 18-12-2026):
  // a shelve, an unshelve or an expiry changes this key, and the list with
  // reason and duration is read again. Before, the list was read only when
  // the panel opened, and an expired shelve stayed in it.
  const shelvedKey = useMemo(() => Object.values(alarms)
    .filter((a) => a.shelved).map((a) => a.def.id).sort().join("\n"), [alarms]);

  // Refresh shelved list when panel opens (skip entirely if shelve UI is disabled).
  useEffect(() => {
    if (!showShelve) return;
    if (!open && shelvedKey === "") { setShelved([]); return; }
    api.listShelved().then(setShelved).catch(() => {});
  }, [open, showShelve, shelvedKey]);

  const handleAck = async (a: AlarmState) => {
    try {
      await api.ackAlarm(a.def.id, authUser ?? undefined);
      updateAlarm({
        ...a,
        isa_state: a.isa_state === "active_unacked" ? "active_acked" : "normal",
        acknowledged: true,
        ack_at_ms: Date.now(),
      });
    } catch { /* WS broadcast reconciles */ }
  };

  const handleAckAll = async () => {
    for (const a of unack) await handleAck(a);
  };

  const handleShelve = async (id: string) => {
    const ms = shelveHours > 0 ? shelveHours * 3_600_000 : 0;
    try {
      await api.shelveAlarm(id, shelveReason || t("viewer.maintenance"), ms, authUser ?? "operator");
      const updated = await api.listShelved();
      setShelved(updated);
      setShelveOpen(null);
      setShelveReason("");
    } catch { /* ignore */ }
  };

  const handleUnshelve = async (id: string) => {
    try {
      await api.unshelveAlarm(id);
      setShelved((prev) => prev.filter((s) => s.alarm_id !== id));
    } catch { /* ignore */ }
  };

  // The same filters as the active list: prefix and severity of this bell.
  const shelvedHere = shelved.filter((sh) => {
    if (idPrefix && !sh.alarm_id.startsWith(idPrefix)) return false;
    const sev = alarms[sh.alarm_id]?.def.severity;
    if (allowedSev && allowedSev.length > 0 && sev && !allowedSev.includes(sev)) return false;
    return true;
  });
  const shelvedIds = showShelve ? new Set(shelvedHere.map((s) => s.alarm_id)) : new Set<string>();
  // Active = not shelved; shown in main list
  const visibleActive = active.filter((a) => !shelvedIds.has(a.def.id));
  const badgeColor = unack.filter((a) => !shelvedIds.has(a.def.id)).length > 0
    ? "#ef4444"
    : (visibleActive.length > 0 ? "#eab308" : "#475569");

  const toggleOpen = () => {
    if (!open && buttonRef.current) {
      const rect = buttonRef.current.getBoundingClientRect();
      setAnchor({ top: rect.bottom + 4, left: rect.left });
    }
    setOpen((v) => !v);
  };

  const tabs = (["attivi", "storico"] as const).filter((pt) => pt !== "storico" || showHistory);

  return (
    <>
      <button
        ref={buttonRef}
        onClick={toggleOpen}
        title={visibleActive.length === 0 ? testoSistema("nessun_allarme_attivo", lingua.lang) : `${visibleActive.length} ${t("viewer.active")}`}
        style={{
          width: "100%", height: "100%", boxSizing: "border-box",
          background: badgeFill ?? ALARM_BELL_SURFACE,
          border: `1px solid ${badgeColor}`,
          color: ink.text,
          borderRadius: 999,
          cursor: "pointer",
          fontSize: corpo,
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          gap: 8,
          boxShadow: "0 2px 8px rgba(0,0,0,0.4)",
        }}
      >
        <span style={{ color: badgeColor, fontSize: corpo + 2 }}>🔔</span>
        <span>{testoSistema("allarmi", lingua.lang)}</span>
        {/* F7.5 — "tacita": compare solo quando c'è davvero qualcosa che sta
            suonando, così non è un comando inerte sempre presente. Vive dentro
            il pulsante campanella (stopPropagation: non apre il pannello). */}
        {sound && !mutedProp && soundable.length > 0 && (
          <span
            role="button"
            title={muted ? t("viewer.silenced") : t("viewer.silence")}
            onClick={(e) => { e.stopPropagation(); silenceNow(); }}
            style={{
              fontSize: corpo, padding: "0 4px", borderRadius: 4, cursor: "pointer",
              background: muted ? ink.mutedBg : "transparent",
              color: muted ? ink.mutedText : ink.text,
            }}
          >
            {muted ? "🔕" : "🔊"}
          </span>
        )}
        {visibleActive.length > 0 && (
          <span style={{ background: badgeColor, color: "#0f172a", padding: "1px 7px", borderRadius: 10, fontWeight: 700, fontSize: corpoSecondario(corpo) }}>
            {visibleActive.length}
          </span>
        )}
        {showShelve && shelvedHere.length > 0 && (
          <span style={{ background: "#475569", color: "#e2e8f0", padding: "1px 6px", borderRadius: 10, fontSize: corpoSecondario(corpo) }} title={t("viewer.suppressed")}>
            ⏸{shelvedHere.length}
          </span>
        )}
      </button>

      {open && anchor && createPortal(
        <div style={{
          position: "fixed", top: anchor.top, left: anchor.left, width: 400, maxHeight: "75vh",
          background: "#0f172a", border: "1px solid #334155", borderRadius: 8,
          overflow: "hidden", display: "flex", flexDirection: "column",
          boxShadow: "0 6px 20px rgba(0,0,0,0.5)", zIndex: 9000,
        }}>
          {/* Header with tabs */}
          <div style={{
            display: "flex", alignItems: "center", justifyContent: "space-between",
            padding: "6px 12px", borderBottom: "1px solid #334155",
            background: "#1e293b", fontSize: corpo, color: "#94a3b8",
          }}>
            <div style={{ display: "flex", gap: 2 }}>
              {tabs.map((pt) => (
                <button
                  key={pt}
                  onClick={() => setPanelTab(pt)}
                  style={{
                    padding: "2px 10px", fontSize: corpoSecondario(corpo), borderRadius: 4, cursor: "pointer",
                    background: panelTab === pt ? "#334155" : "transparent",
                    border: "none",
                    color: panelTab === pt ? "#e2e8f0" : "#64748b",
                    textTransform: "capitalize",
                  }}
                >
                  {pt === "attivi" ? `${t("viewer.activeTab")} (${visibleActive.length})` : t("viewer.history")}
                </button>
              ))}
            </div>
            {panelTab === "attivi" && unack.filter(a => !shelvedIds.has(a.def.id)).length > 1 && (
              <button onClick={handleAckAll} style={{ background: "#334155", border: "none", color: "#e2e8f0", padding: "2px 10px", borderRadius: 4, cursor: "pointer", fontSize: corpoSecondario(corpo) }}>
                {t("alarmBell.ackAll")}
              </button>
            )}
          </div>

          {/* Storico tab */}
          {panelTab === "storico" && showHistory && (
            <div style={{ overflowY: "auto", flex: 1, padding: 12 }}>
              <AlarmHistory />
            </div>
          )}

          {/* Active alarms */}
          {panelTab === "attivi" && <div style={{ overflowY: "auto", flex: 1 }}>
            {visibleActive.length === 0 && shelvedHere.length === 0 ? (
              <div style={{ padding: 16, color: "#64748b", fontSize: corpo, textAlign: "center" }}>{t("alarmBell.noActiveAlarms")}</div>
            ) : visibleActive.map((a) => {
              const color = SEV_COLOR[a.def.severity ?? "Warning"];
              const isShelving = shelveOpen === a.def.id;
              return (
                <div key={a.def.id} style={{ borderBottom: "1px solid #1e293b" }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 8, padding: "8px 12px", opacity: a.acknowledged ? 0.55 : 1 }}>
                    {/* The ISA-18.2 mark (phase 2c): shape, colour and number. */}
                    <AlarmMarker severity={a.severity ?? a.def.severity ?? "Warning"} isa={a.isa_state} size={Math.round(corpo * 1.4)} />
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ color: "#e2e8f0", fontSize: corpo, fontWeight: 600, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{a.def.id}</div>
                      <div style={{ color: "#94a3b8", fontSize: corpoSecondario(corpo), overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{resolveMsg(a.def.message ?? "", msgLang, langTable)}</div>
                    </div>
                    {/* Shelve button: Supervisor+ only */}
                    {showShelve && canShelve && (
                      <button
                        onClick={() => { setShelveOpen(isShelving ? null : a.def.id); setShelveReason(""); setShelveHours(8); }}
                        title={t("viewer.suppressForMaintenance")}
                        style={{ background: isShelving ? "#78350f" : "transparent", border: `1px solid ${isShelving ? "#d97706" : "#334155"}`, color: "#d97706", padding: "2px 6px", borderRadius: 4, cursor: "pointer", fontSize: corpoSecondario(corpo) }}
                      >
                        🔧
                      </button>
                    )}
                    {/* ACK button */}
                    {a.acknowledged ? (
                      <span style={{ color: "#64748b", fontSize: corpoAnnotazione(corpo), fontStyle: "italic" }}>ACK</span>
                    ) : (
                      <button onClick={() => handleAck(a)} style={{ background: color, color: "#0f172a", border: "none", borderRadius: 4, padding: "2px 10px", cursor: "pointer", fontWeight: 600, fontSize: corpoSecondario(corpo) }}>ACK</button>
                    )}
                  </div>
                  {/* Inline shelve form */}
                  {showShelve && canShelve && isShelving && (
                    <div style={{ padding: "6px 12px 10px", background: "#1a1a2e", display: "flex", flexDirection: "column", gap: 6 }}>
                      <input
                        autoFocus
                        placeholder={t("viewer.reasonPlaceholder")}
                        value={shelveReason}
                        onChange={(e) => setShelveReason(e.target.value)}
                        style={{ background: "#0f172a", border: "1px solid #334155", borderRadius: 4, color: "#e2e8f0", fontSize: corpo, padding: "4px 8px" }}
                      />
                      <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                        <label style={{ fontSize: corpoSecondario(corpo), color: "#94a3b8" }}>{t("alarmBell.durataOre")}</label>
                        <CampoNumero
                          min={0} max={720} step={1}
                          value={shelveHours}
                          onTesto={(e) => setShelveHours(parseInt(e) || 0)}
                          style={{ width: 55, background: "#0f172a", border: "1px solid #334155", borderRadius: 4, color: "#e2e8f0", fontSize: corpo, padding: "3px 6px", textAlign: "center" }}
                        />
                        <span style={{ fontSize: corpoSecondario(corpo), color: "#64748b" }}>{t("alarmBell.zeroIndefinito")}</span>
                        <button
                          onClick={() => handleShelve(a.def.id)}
                          style={{ marginLeft: "auto", background: "#92400e", border: "none", color: "#fef3c7", padding: "3px 12px", borderRadius: 4, cursor: "pointer", fontSize: corpoSecondario(corpo), fontWeight: 600 }}
                        >
                          {t("alarmBell.sopprimi")}
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              );
            })}

            {/* Shelved section */}
            {showShelve && shelvedHere.length > 0 && (
              <>
                <div style={{ padding: "4px 12px", background: "#1e293b", fontSize: corpoAnnotazione(corpo), color: "#64748b", fontWeight: 700, letterSpacing: 0.5, borderBottom: "1px solid #334155" }}>
                  {t("alarmBell.soppressi", { n: shelvedHere.length })}
                </div>
                {shelvedHere.map((sh) => {
                  // The engine still evaluates a shelved alarm: the row says
                  // what the unshelve will find.
                  const st = alarms[sh.alarm_id];
                  return (
                  <div key={sh.alarm_id} style={{ display: "flex", alignItems: "center", gap: 8, padding: "6px 12px", borderBottom: "1px solid #1e293b", opacity: 0.7 }}>
                    <span style={{ fontSize: corpo }}>⏸</span>
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ color: "#94a3b8", fontSize: corpo, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{sh.alarm_id}</div>
                      <div style={{ color: "#64748b", fontSize: corpoSecondario(corpo) }}>
                        {sh.reason}
                        {sh.until_ms > 0 && ` · ${t("alarmBell.fino")} ${new Date(sh.until_ms).toLocaleTimeString("it-IT", { hour: "2-digit", minute: "2-digit" })}`}
                        {sh.until_ms === 0 && ` · ${t("alarmBell.indefinito")}`}
                      </div>
                      {st?.shelved && (
                        <div title={t("alarmBell.condizioneHint")}
                             style={{ color: st.shelved_condition === true ? "#f59e0b" : "#64748b", fontSize: corpoSecondario(corpo) }}>
                          {st.shelved_condition === true ? t("alarmBell.condizioneVera")
                            : st.shelved_condition === false ? t("alarmBell.condizioneRientrata")
                            // No Good value: nobody knows, and the row says so.
                            : t("alarmBell.condizioneIgnota")}
                        </div>
                      )}
                    </div>
                    {canShelve && (
                      <button
                        onClick={() => handleUnshelve(sh.alarm_id)}
                        title={t("viewer.reactivateAlarm")}
                        style={{ background: "transparent", border: "1px solid #334155", color: "#94a3b8", padding: "2px 8px", borderRadius: 4, cursor: "pointer", fontSize: corpoSecondario(corpo) }}
                      >
                        {t("alarmBell.riattiva")}
                      </button>
                    )}
                  </div>
                  );
                })}
              </>
            )}
          </div>}
        </div>,
        document.body
      )}
    </>
  );
}
