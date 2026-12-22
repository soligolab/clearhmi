import { useTranslation } from "react-i18next";
import { clock, retryNow, type Connection } from "./connection";

/**
 * The chip of the connection, always in the header of the phone (phase 2c):
 * a green dot «In linea», an amber dot «Ricollego…», an empty red circle and a
 * red 600 text «Non collegato». The shape changes with the colour, so a person
 * who does not see the colours reads it too.
 */
export function ConnectionChip({ conn, compact }: { conn: Connection; compact?: boolean }) {
  const { t } = useTranslation();
  const { state } = conn;
  const color = state === "online" ? "var(--brand-success, #22c55e)"
    : state === "reconnecting" ? "var(--brand-warning, #f59e0b)" : "var(--brand-danger, #ef4444)";
  return (
    <span role="status" data-testid="op-connection-chip" data-state={state} style={{
      display: "inline-flex", alignItems: "center", gap: 6, height: compact ? 24 : 28, padding: "0 10px",
      border: "1px solid var(--brand-border, #475569)", borderRadius: 14, fontSize: 12, flexShrink: 0,
      color: state === "offline" ? color : "var(--brand-text, #e2e8f0)", fontWeight: state === "offline" ? 600 : 400,
      whiteSpace: "nowrap",
    }}>
      <span aria-hidden style={{
        width: 8, height: 8, borderRadius: "50%", boxSizing: "border-box",
        background: state === "offline" ? "transparent" : color,
        border: state === "offline" ? `2px solid ${color}` : "none",
      }} />
      {t(`operator.conn_${state}`)}
    </span>
  );
}

/**
 * The banner under the header: when the connection fell, what it means, and
 * «Riprova ora» (44 px). When the connection comes back, it turns green for
 * 3 s, then it goes away.
 */
export function ConnectionBanner({ conn }: { conn: Connection }) {
  const { t } = useTranslation();
  if (conn.backOnlineMs !== null) {
    return (
      <div role="status" data-testid="op-connection-back" style={{
        flexShrink: 0, padding: "10px 16px", fontSize: 14, fontWeight: 600,
        background: "var(--brand-success-bg, #14532d)", color: "var(--brand-text, #e2e8f0)",
        borderBottom: "1px solid var(--brand-success, #22c55e)",
      }}>
        {t("operator.backOnline", { time: clock(conn.backOnlineMs) })}
      </div>
    );
  }
  if (conn.state !== "offline") return null;
  return (
    <div role="alert" data-testid="op-connection-banner" style={{
      flexShrink: 0, display: "flex", alignItems: "center", gap: 12, padding: "10px 16px",
      background: "var(--brand-danger-bg, #7f1d1d)", color: "var(--brand-text, #e2e8f0)",
      borderBottom: "1px solid var(--brand-danger, #ef4444)",
    }}>
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={{ fontWeight: 600, fontSize: 14 }}>
          {conn.lastDataMs !== null ? t("operator.lostAt", { time: clock(conn.lastDataMs) }) : t("operator.conn_offline")}
        </div>
        <div style={{ fontSize: 12 }}>{t("operator.lostMeaning")}</div>
      </div>
      <button type="button" data-testid="op-retry" onClick={retryNow} style={{
        height: 44, padding: "0 14px", borderRadius: 6, cursor: "pointer", fontWeight: 600, flexShrink: 0,
        border: "1px solid var(--brand-danger, #ef4444)", background: "transparent", color: "inherit",
      }}>{t("operator.retryNow")}</button>
    </div>
  );
}
