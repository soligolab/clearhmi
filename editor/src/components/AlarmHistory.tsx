import { Fragment, useEffect, useState } from "react";
import { corpoSecondario } from "@/canvas/geometriaTesto";
import { useTranslation } from "react-i18next";
import { api, isAdminBundle } from "@/api/client";
import { useAppStore } from "@/store";
import type { AlarmEvent, AlarmSeverity } from "@/types";
import { useLinguaContenuti } from "@/i18n/linguaContenuti";
import { resolveMsg } from "@/i18n/projectI18n";
import { tableInk } from "@/canvas/tableInk";

/** Il tail dell'audit da guardare quando si cerca il motivo di un ACK.
 *
 *  Non c'è un id univoco che leghi un `AlarmEvent` alla sua entry di audit
 *  (F7 parte B, verificato su `hmi-core::alarm::AlarmEvent`): si cerca per
 *  `alarm_id` scegliendo la entry con `ts_ms` più vicino a `ts_acked_ms`.
 *  2000 righe bastano per un uso normale; oltre, si dichiara "non trovato"
 *  invece di allargare all'infinito una ricerca lato client. */
const AUDIT_LOOKUP_LIMIT = 2000;

/** Esito della ricerca del motivo per una riga: non ancora cercato, in corso,
 *  trovato (motivo eventualmente vuoto = nessuno registrato), o non trovato
 *  affatto nel tail — tre esiti diversi, tre messaggi diversi. */
type EsitoMotivo = "loading" | "non-trovato" | { motivo: string | null };

/** Il motivo di un ACK, cercato nell'audit al bisogno — non precaricato per
 *  ogni riga: un fetch per click, non uno per evento mostrato. */
function useMotivoAck() {
  const [stato, setStato] = useState<Record<string, EsitoMotivo>>({});

  const cerca = async (chiave: string, alarmId: string, tsAckedMs: number) => {
    setStato((s) => ({ ...s, [chiave]: "loading" }));
    try {
      const tail = await api.getAuditTail(AUDIT_LOOKUP_LIMIT);
      const candidati = tail.filter(
        (e) => e.action === "alarm.ack" && (e.detail as { alarm?: string } | null)?.alarm === alarmId,
      );
      if (candidati.length === 0) {
        setStato((s) => ({ ...s, [chiave]: "non-trovato" }));
        return;
      }
      const migliore = candidati.reduce((a, b) =>
        Math.abs(a.ts_ms - tsAckedMs) <= Math.abs(b.ts_ms - tsAckedMs) ? a : b,
      );
      const motivo = (migliore.detail as { reason?: string | null } | null)?.reason;
      setStato((s) => ({ ...s, [chiave]: { motivo: motivo?.trim() ? motivo : null } }));
    } catch {
      setStato((s) => ({ ...s, [chiave]: "non-trovato" }));
    }
  };

  return { stato, cerca };
}

const SEV_COLOR: Record<AlarmSeverity, string> = {
  Info:     "#3b82f6",
  Warning:  "#eab308",
  Critical: "#ef4444",
};

function fmtTs(ms: number | null): string {
  if (ms == null) return "—";
  const d = new Date(ms);
  const p = (n: number) => n.toString().padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth()+1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

function fmtDuration(s: number | null): string {
  if (s == null) return "—";
  if (s < 60) return `${s.toFixed(1)}s`;
  if (s < 3600) return `${(s / 60).toFixed(1)}m`;
  return `${(s / 3600).toFixed(2)}h`;
}

interface AlarmHistoryProps {
  /** Narrow to a single alarm_id, or show all. */
  alarmId?: string;
  /** Il corpo del testo (25-10-2026): titolo, tabella e pagine; i dettagli lo
   *  seguono (`corpoSecondario`), i messaggi d'attesa un punto sopra. 11 = i
   *  numeri di prima. */
  corpo?: number;
  /** N2 of the project object style: the surface under the history is light
   *  (the `alarm_history` object on a light background). The fixed dark
   *  literals take their dark-ink counterparts. False: the look of always
   *  (the bell's popup does not pass it). */
  light?: boolean;
}

const PAGE_SIZE = 50;

export function AlarmHistory({ alarmId, corpo = 11, light = false }: AlarmHistoryProps) {
  // N2: on a dark surface these are the literals of before.
  const ink = tableInk(light);
  const dim = light ? "#475569" : "#64748b";
  const headBg = light ? ink.surface : "#0f172a";
  const headLine = light ? ink.surface2 : "#1e293b";
  const zebra = light ? ["#f8fafc", "#f1f5f9"] : ["#0f172a", "#0a1120"];
  // Lo storico si legge nella lingua di ADESSO: il messaggio congelato
  // nell'evento può contenere un token, e fino al 15-09-2026 arrivava grezzo.
  const lingua = useLinguaContenuti();
  const { t } = useTranslation();
  const [events, setEvents] = useState<AlarmEvent[]>([]);
  const [loading, setLoading] = useState(true);
  const [page, setPage] = useState(0);
  // Il motivo dell'ACK sta nell'audit (`/api/audit`, dentro `admin_routes`),
  // non in AlarmEvent — questo componente lo vede anche Operator/Viewer
  // (campanella, oggetto sinottico) **sul viewer operatori**, che sta su
  // un'altra porta dello stesso processo e lì `/api/audit` non esiste
  // affatto (404, non 401 — verificato dal vivo). Il rimando quindi compare
  // solo quando ENTRAMBE le condizioni valgono: ruolo Admin **e** bundle IDE
  // (`isAdminBundle()`, vero solo in admin-main/log-main/chat-main — il
  // viewer non forza mai il local API). F7 parte B, 2026-09-17.
  const isAdmin = useAppStore((s) => s.authRole) === "Admin" && isAdminBundle();
  const { stato: motivi, cerca: cercaMotivo } = useMotivoAck();

  const load = async () => {
    setLoading(true);
    try {
      const data = await api.getAlarmHistory({
        alarm_id: alarmId,
        limit: PAGE_SIZE * (page + 1) + 1,
      });
      setEvents(data);
    } catch {
      // keep last data
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => { load(); }, [alarmId, page]);

  const visible = events.slice(page * PAGE_SIZE, (page + 1) * PAGE_SIZE);
  const hasMore = events.length > (page + 1) * PAGE_SIZE;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
        <span style={{ fontSize: corpo, fontWeight: 700, color: dim, letterSpacing: 0.5 }}>
          {t("alarmHist.titolo")} {alarmId ? `— ${alarmId}` : ""}
        </span>
        <button
          onClick={() => { setPage(0); load(); }}
          style={{ fontSize: corpoSecondario(corpo), background: ink.surface, border: `1px solid ${ink.surface2}`, color: dim, borderRadius: 3, padding: "2px 8px", cursor: "pointer" }}
        >
          {t("alarmHist.aggiorna")}
        </button>
      </div>

      {loading && events.length === 0 ? (
        <div style={{ color: ink.textMuted, fontSize: corpo + 1, textAlign: "center", padding: 16 }}>{t("alarmHist.loading")}</div>
      ) : events.length === 0 ? (
        <div style={{ color: ink.textMuted, fontSize: corpo + 1, textAlign: "center", padding: 16 }}>{t("alarmHist.noEvents")}</div>
      ) : (
        <>
          <div style={{ overflowX: "auto" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: corpo }}>
              <thead>
                <tr style={{ background: headBg, color: dim }}>
                  {[t("alarmHist.colAlarm"), t("alarmHist.colSeverity"), t("alarmHist.colActivated"), t("alarmHist.colAckBy"), t("alarmHist.colCleared"), t("alarmHist.colDuration")].map((h) => (
                    <th key={h} style={{ padding: "4px 8px", textAlign: "left", fontWeight: 600, borderBottom: `1px solid ${headLine}`, whiteSpace: "nowrap" }}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {visible.map((ev, i) => {
                  // Chiave stabile per lo stato del motivo — non l'indice di
                  // riga, che punterebbe a un evento diverso appena si cambia
                  // pagina e mostrerebbe il motivo dell'evento sbagliato.
                  // Una riga è uno scatto: la chiave è `alarm_id` + attivazione.
                  // Con l'ora della conferma, due scatti non confermati dello
                  // stesso allarme (normali dal 25-09-2026, quando la riga ha
                  // cominciato a nascere allo scatto) avevano la stessa chiave.
                  const chiave = `${ev.alarm_id} ${ev.ts_activated_ms}`;
                  const motivo = motivi[chiave];
                  return (
                  <Fragment key={chiave}>
                    <tr style={{ background: zebra[i % 2] }}>
                    <td style={{ padding: "3px 8px", color: ink.text2 }}>
                      <div style={{ fontWeight: 600 }}>{ev.alarm_id}</div>
                      <div style={{ color: dim, fontSize: corpoSecondario(corpo) }}>{resolveMsg(ev.alarm_message, lingua.lang, lingua.table)}</div>
                    </td>
                    <td style={{ padding: "3px 8px" }}>
                      <span style={{
                        background: SEV_COLOR[ev.severity] + "33",
                        color: SEV_COLOR[ev.severity],
                        padding: "1px 6px", borderRadius: 8, fontSize: corpoSecondario(corpo), fontWeight: 600,
                      }}>
                        {ev.severity}
                      </span>
                    </td>
                    <td style={{ padding: "3px 8px", color: ink.textMuted, whiteSpace: "nowrap" }}>{fmtTs(ev.ts_activated_ms)}</td>
                    <td style={{ padding: "3px 8px", color: ink.textMuted }}>
                      {ev.ts_acked_ms ? (
                        <span>
                          <span style={{ color: "#22c55e" }}>{ev.acked_by ?? "—"}</span>
                          <span style={{ color: ink.textMuted, fontSize: corpoSecondario(corpo) }}> {fmtTs(ev.ts_acked_ms)}</span>
                          {isAdmin && (
                            <button
                              title={t("alarmHist.viewReason")}
                              onClick={() => cercaMotivo(chiave, ev.alarm_id, ev.ts_acked_ms!)}
                              style={{
                                marginLeft: 4, background: "transparent", border: "none",
                                color: dim, cursor: "pointer", fontSize: corpo, padding: 0,
                              }}
                            >
                              ℹ
                            </button>
                          )}
                        </span>
                      ) : ev.suppressed ? (
                        // A suppressed alarm needs no acknowledgement (ISA-18.2).
                        <span style={{ color: dim }} title={t("alarmHist.suppressedHint")}>{t("alarmHist.noAckNeeded")}</span>
                      ) : ev.shelved ? (
                        // A shelved alarm needs no acknowledgement (ISA-18.2, 18-12-2026).
                        <span style={{ color: dim }} title={t("alarmHist.shelvedHint")}>{t("alarmHist.noAckNeeded")}</span>
                      ) : (
                        <span style={{ color: "#ef4444" }}>{t("alarmHist.unacked")}</span>
                      )}
                    </td>
                    <td style={{ padding: "3px 8px", color: ink.textMuted, whiteSpace: "nowrap" }}>
                      {ev.interrotto ? (
                        <span style={{ color: dim, fontStyle: "italic" }}
                              title={`${t("alarmHist.interruptedHint")} (${fmtTs(ev.ts_normalized_ms)})`}>
                          {t("alarmHist.interrupted")}
                        </span>
                      ) : ev.suppressed ? (
                        <span style={{ color: dim, fontStyle: "italic" }}
                              title={`${t("alarmHist.suppressedHint")} (${fmtTs(ev.ts_normalized_ms)})`}>
                          {t("alarmHist.suppressed")}
                        </span>
                      ) : ev.shelved ? (
                        <span style={{ color: dim, fontStyle: "italic" }}
                              title={`${t("alarmHist.shelvedHint")} (${fmtTs(ev.ts_normalized_ms)})`}>
                          {t("alarmHist.shelved")}
                        </span>
                      ) : ev.ts_normalized_ms ? fmtTs(ev.ts_normalized_ms) : <span style={{ color: "#eab308" }}>{t("alarmHist.active")}</span>}
                    </td>
                    <td style={{ padding: "3px 8px", color: ink.textMuted }}>
                      {ev.ts_normalized_ms == null && !ev.interrotto ? t("alarmHist.inProgress") : fmtDuration(ev.duration_s)}
                    </td>
                    </tr>
                    {motivo && (
                      <tr style={{ background: zebra[i % 2] }}>
                        <td colSpan={6} style={{ padding: "2px 8px 6px 24px", color: dim, fontSize: corpoSecondario(corpo), fontStyle: "italic" }}>
                          {motivo === "loading"
                            ? t("alarmHist.loadingReason")
                            : motivo === "non-trovato"
                              ? t("alarmHist.reasonNotFound")
                              : `${t("alarmHist.reasonLabel")}: ${motivo.motivo ?? t("alarmHist.noReason")}`}
                        </td>
                      </tr>
                    )}
                  </Fragment>
                  );
                })}
              </tbody>
            </table>
          </div>

          {/* Pagination */}
          <div style={{ display: "flex", gap: 6, justifyContent: "center" }}>
            <button
              disabled={page === 0}
              onClick={() => setPage((p) => p - 1)}
              style={{ fontSize: corpo, padding: "2px 10px", background: ink.surface, border: `1px solid ${ink.surface2}`, color: page === 0 ? ink.surface2 : ink.textMuted, borderRadius: 3, cursor: page === 0 ? "default" : "pointer" }}
            >{t("alarmHist.prev")}</button>
            <span style={{ fontSize: corpo, color: dim, alignSelf: "center" }}>Pag. {page + 1}</span>
            <button
              disabled={!hasMore}
              onClick={() => setPage((p) => p + 1)}
              style={{ fontSize: corpo, padding: "2px 10px", background: ink.surface, border: `1px solid ${ink.surface2}`, color: !hasMore ? ink.surface2 : ink.textMuted, borderRadius: 3, cursor: !hasMore ? "default" : "pointer" }}
            >{t("alarmHist.next")}</button>
          </div>
        </>
      )}
    </div>
  );
}
