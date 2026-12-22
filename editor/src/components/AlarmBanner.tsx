import { useMemo } from "react";
import { corpoAnnotazione, corpoSecondario } from "@/canvas/geometriaTesto";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import { useAlarmStream } from "@/ws/alarmStream";
import { SEV_COLOR } from "@/alarmSeverity";
import { AlarmMarker } from "@/components/AlarmMarker";
import { effectiveProjectLang, resolveMsg } from "@/i18n/projectI18n";
import type { AlarmSeverity, AlarmState, IsaState } from "@/types";
import { testoSistema } from "@/i18n/testiSistema";
import { useLinguaContenuti } from "@/i18n/linguaContenuti";

// Blinking animation only for active-unacked (the most urgent state).
function isaStyle(state: IsaState, color: string, corpo = 13): React.CSSProperties {
  const base: React.CSSProperties = {
    background: color,
    color: "var(--brand-bg, #0f172a)",
    padding: "1px 8px",
    borderRadius: 10,
    fontWeight: 700,
    fontSize: corpoAnnotazione(corpo),
    flexShrink: 0,
  };
  if (state === "active_unacked") {
    return { ...base, animation: "hmi-blink 1s step-start infinite" };
  }
  // normal_unacked
  return { ...base, background: "transparent", color: color, border: `1px solid ${color}` };
}

function sev(state: AlarmState): AlarmSeverity {
  return state.def.severity ?? "Warning";
}

/** Chi finisce nella barra: gli allarmi **da confermare**, cioè attivi non
 *  confermati *e* rientrati non confermati (ISA-18.2). Diverge di proposito da
 *  `alarm_bell` e `alarm_viewer`, che contano gli allarmi **attivi**: la barra
 *  dice «cosa richiede un intervento», e un allarme rientrato che nessuno ha
 *  confermato lo richiede ancora.
 *
 *  Estratta ed esportata l'11-09-2026 chiudendo l'audit del 2026-08-06 §3, dove
 *  la divergenza fu segnalata: il gemello LVGL (`nella_barra` in
 *  `lvgl_render.rs`) mostrava invece gli **attivi**, quindi lo stesso banner si
 *  comportava in due modi a seconda del pannello. `scripts/check_barra_allarmi.sh`
 *  verifica che le due funzioni continuino a nominare gli stessi stati. */
export function nellaBarra(isaState: IsaState): boolean {
  return isaState === "active_unacked" || isaState === "normal_unacked";
}

export interface AlarmBannerProps {
  idPrefix?: string;
  allowedSev?: AlarmSeverity[];
  /** Il corpo del testo (25-10-2026): la riga; pillola e ACK lo seguono
   *  (`corpoAnnotazione`, `corpoSecondario`). 13 = i numeri di prima. */
  corpo?: number;
}

/** Oggetto SCADA piazzabile `alarm_banner`: lista scrollabile di tutti gli
 *  allarmi non confermati (active_unacked/normal_unacked). Gli allarmi già
 *  confermati (ACK dato) o tornati normali non compaiono — l'altezza data
 *  all'oggetto determina quante righe entrano prima dello scroll. */
export function AlarmBanner({ idPrefix = "", allowedSev, corpo = 13 }: AlarmBannerProps = {}) {
  const lingua = useLinguaContenuti();
  const { t } = useTranslation();
  useAlarmStream();

  const alarms = useAppStore((s) => s.alarms);
  // F1.3: i messaggi di allarme risolvono i token {{...}} come ogni altro testo.
  const langTable = useAppStore((s) => s.project?.languages);
  const projLang = useAppStore((s) => s.projectLang);
  const msgLang = effectiveProjectLang(langTable) || projLang;
  const updateAlarm = useAppStore((s) => s.updateAlarm);
  const authUser = useAppStore((s) => s.authUser);

  const unacked = useMemo(() => {
    const list = Object.values(alarms).filter((a) => {
      if (idPrefix && !a.def.id.startsWith(idPrefix)) return false;
      if (allowedSev && allowedSev.length > 0 && !allowedSev.includes(a.def.severity!)) return false;
      return nellaBarra(a.isa_state);
    });
    // Priority order: active_unacked before normal_unacked, most recent first.
    const priority = (s: AlarmState) => (s.isa_state === "active_unacked" ? 0 : 1);
    return list
      .slice()
      .sort((a, b) => priority(a) - priority(b) || (b.activated_at_ms ?? 0) - (a.activated_at_ms ?? 0));
  }, [alarms, idPrefix, allowedSev]);

  const handleAck = async (alarm: AlarmState) => {
    try {
      // Pass username as "by" so the journal records who acknowledged.
      await api.ackAlarm(alarm.def.id, authUser ?? undefined);
      updateAlarm({
        ...alarm,
        isa_state: alarm.isa_state === "active_unacked" ? "active_acked" : "normal",
        acknowledged: true,
        ack_at_ms: Date.now(),
      });
    } catch {
      // next snapshot will reconcile
    }
  };

  if (unacked.length === 0) {
    return (
      <div style={{
        width: "100%", height: "100%", boxSizing: "border-box",
        background: "var(--brand-surface, #1e293b)", color: "var(--brand-text-muted, #94a3b8)",
        display: "flex", alignItems: "center", padding: "0 16px",
        fontSize: corpo,
        border: "1px solid var(--brand-surface-2, #334155)",
        borderRadius: 4,
      }}>
        {testoSistema("nessun_allarme_attivo", lingua.lang)}
      </div>
    );
  }

  return (
    <>
      {/* Blink keyframe injected once */}
      <style>{`@keyframes hmi-blink { 50% { opacity: 0.3; } }`}</style>
      <div style={{
        width: "100%", height: "100%", boxSizing: "border-box",
        border: "1px solid var(--brand-surface-2, #334155)",
        borderRadius: 4,
        display: "flex", flexDirection: "column",
        overflowY: "auto",
      }}>
        {unacked.map((a) => {
          const color = SEV_COLOR[sev(a)];
          return (
            <div key={a.def.id} style={{
              flexShrink: 0,
              boxSizing: "border-box",
              background: `${color}22`,
              borderBottom: `1px solid ${color}`,
              color: "var(--brand-text, #e2e8f0)",
              display: "flex", alignItems: "center", padding: "4px 16px",
              fontSize: corpo, gap: 12,
            }}>
              <AlarmMarker severity={sev(a)} isa={a.isa_state} size={Math.round(corpo * 1.3)} />
              <span style={isaStyle(a.isa_state, color, corpo)}>
                {t(`alarm.isa.${a.isa_state}`)}
              </span>
              <span style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                <strong style={{ color }}>{a.def.id}</strong>
                {" — "}
                {resolveMsg(a.def.message ?? "", msgLang, langTable)}
              </span>
              <button
                onClick={() => handleAck(a)}
                style={{
                  background: color, color: "var(--brand-bg, #0f172a)", border: "none",
                  borderRadius: 4, padding: "2px 12px", cursor: "pointer",
                  fontWeight: 600, fontSize: corpoSecondario(corpo), flexShrink: 0,
                }}
              >
                ACK
              </button>
            </div>
          );
        })}
      </div>
    </>
  );
}
