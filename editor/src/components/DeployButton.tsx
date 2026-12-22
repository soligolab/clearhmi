import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import {
  DROP_ITEM, DROP_ITEM_DANGER, DROP_KEY, DROP_PANEL, DROP_SEP, HDR_PRIMARY, useOutsideClose, type HeaderSize,
} from "@/components/headerStyles";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import { usePannelloCollegato } from "@/pannelloCollegato";
import { useAppStore } from "@/store";
import { Icona } from "@/components/Icona";

/**
 * Deploy, the only primary button of the header (phase 2c, 10-12-2026).
 *
 * Before, the header had four things for one action: the connection button
 * («Deploy» with a dot, a click disconnected), «⬆ Deploy now», «Deploy with
 * users and secrets» and the «deploy on save» box. Now the click does the
 * common thing — send the project to the connected panel — and the arrow opens
 * the rest. Without a panel the click reconnects to the last one or goes to
 * the Connection tab, as the old button did.
 *
 * The reason of a failed deploy stays readable next to the button, and closes
 * with a click (20-10-2026).
 */
export function DeployButton({ size = "xl" }: { size?: HeaderSize }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const remoteConnected = useAppStore((s) => s.remoteConnected);
  const setRemoteConnected = useAppStore((s) => s.setRemoteConnected);
  const status = useAppStore((s) => s.remoteDeployStatus);
  const errore = useAppStore((s) => s.remoteDeployErrore);
  const deployAlSalvataggio = useAppStore((s) => s.deployAlSalvataggio);
  const setDeployAlSalvataggio = useAppStore((s) => s.setDeployAlSalvataggio);
  const deployOra = useAppStore((s) => s.deployOra);
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const pannello = usePannelloCollegato();
  useOutsideClose(ref, open, () => setOpen(false));

  // Ultimo target salvato da RuntimeConnectionTab: permette un «riconnetti»
  // esplicito con un clic, senza tentare nulla in automatico all'avvio.
  const lastTargetUrl = !remoteConnected ? localStorage.getItem("hmi.runtime.targetUrl") : null;
  const syncing = status === "syncing";

  const connect = async () => {
    if (!lastTargetUrl) { navigateToConfig("runtime"); return; }
    // La password non si salva nel browser (2026-09-09): il riconnetti a un
    // clic funziona solo verso un dispositivo senza utenti; con gli utenti
    // fallisce e porta al modulo.
    const user = localStorage.getItem("hmi.runtime.targetUser") || undefined;
    try {
      const result = await api.remoteConnect(lastTargetUrl, user, undefined);
      if (!result.ok) throw new Error(result.error ?? t("app.connectionFailed"));
      setRemoteConnected(true, lastTargetUrl);
    } catch {
      navigateToConfig("runtime");
    }
  };

  const disconnect = async () => {
    if (await conferma({ testo: t("header.deployDisconnectConfirm"), si: t("cfg.disconnect") })) {
      try { await api.remoteDisconnect(); } catch { /* già scollegato lato server, ignora */ }
      setRemoteConnected(false);
    }
  };

  const label = syncing ? t("header.deploying") : status === "ok" ? t("header.synced") : t("header.deploy");
  const title = remoteConnected
    ? (errore ? t("header.deployErrore", { motivo: errore }) : t("header.deployOraTitle"))
    : lastTargetUrl ? t("header.deployReconnectTitle", { url: lastTargetUrl }) : t("header.deployConfigTitle");
  const icon = <Icona emoji="⬆" />;

  return (
    <div ref={ref} style={{ position: "relative", display: "flex", alignItems: "center", gap: 6 }}>
      {errore && (
        <button
          data-testid="deploy-errore"
          onClick={() => useAppStore.setState({ remoteDeployStatus: "idle", remoteDeployErrore: null })}
          title={`${errore}\n\n${t("app.clicPerChiudere")}`}
          style={{
            maxWidth: size === "xl" ? 280 : 140, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap",
            background: "var(--brand-danger-bg, #450a0a)", color: "var(--brand-danger-soft, #fca5a5)",
            border: "1px solid var(--brand-danger, #ef4444)", borderRadius: 4,
            padding: "2px 8px", fontSize: 11, cursor: "pointer",
          }}
        >✗ {errore}</button>
      )}
      <div style={{ display: "flex" }}>
        <button
          data-testid={remoteConnected ? "deploy-ora" : "deploy-connect"}
          data-hdr-primary=""
          disabled={syncing}
          onClick={() => void (remoteConnected ? deployOra(false, "ask") : connect())}
          title={title}
          aria-label={size === "sm" ? label : undefined}
          style={{ ...HDR_PRIMARY, borderRadius: "6px 0 0 6px", opacity: syncing ? 0.8 : 1 }}
        >
          {icon}
          {size !== "sm" && <span>{label}</span>}
        </button>
        <button
          data-testid="deploy-menu"
          data-hdr-primary=""
          onClick={() => setOpen((v) => !v)}
          aria-haspopup="menu"
          aria-expanded={open}
          aria-label={t("header.deployMenu")}
          title={t("header.deployMenu")}
          style={{ ...HDR_PRIMARY, minWidth: 24, padding: "0 6px", borderRadius: "0 6px 6px 0",
                   borderLeft: "1px solid rgba(255,255,255,0.35)" }}
        >
          <span aria-hidden style={{ fontSize: 10 }}>▾</span>
        </button>
      </div>
      {open && (
        <div role="menu" style={{ ...DROP_PANEL, minWidth: 280, whiteSpace: "nowrap" }}>
          <div style={{ padding: "8px 14px", fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
            {remoteConnected
              ? t("header.deployTarget", { device: pannello ?? useAppStore.getState().remoteUrl ?? "—" })
              : t("header.deployNoTarget")}
          </div>
          {remoteConnected && (
            <>
              <button role="menuitem" data-testid="deploy-utenti-segreti" style={DROP_ITEM} disabled={syncing}
                title={t("header.deployCompletoTitle")}
                onClick={async () => {
                  setOpen(false);
                  if (await conferma({ testo: t("header.deployCompletoConfirm"), pericolo: true, si: t("header.deployOra") })) void deployOra(true, "ask");
                }}>
                {t("header.deployCompleto")}
              </button>
              <label title={t("header.deployAlSalvataggioTitle")}
                style={{ ...DROP_ITEM, display: "flex", alignItems: "center", gap: 8, cursor: "pointer" }}>
                <input type="checkbox" data-testid="deploy-al-salvataggio" checked={deployAlSalvataggio}
                  onChange={(e) => setDeployAlSalvataggio(e.target.checked)} />
                {t("header.deployAlSalvataggio")}
              </label>
              <div style={DROP_SEP} />
            </>
          )}
          <button role="menuitem" style={DROP_ITEM} onClick={() => { setOpen(false); navigateToConfig("runtime"); }}>
            {t("header.deployConnection")}
            <span style={DROP_KEY}>→</span>
          </button>
          {remoteConnected && (
            <button role="menuitem" data-testid="deploy-disconnect" style={DROP_ITEM_DANGER}
              onClick={() => { setOpen(false); void disconnect(); }}>
              {t("header.deployDisconnect")}
            </button>
          )}
        </div>
      )}
      {/* While a deploy runs, a thin bar under the whole header (board
          «Specifiche dell'editor», section 2). */}
      {syncing && (
        <div aria-hidden data-testid="deploy-progress" style={{
          position: "fixed", left: 0, right: 0, top: 48, height: 2, zIndex: 50, overflow: "hidden",
          background: "color-mix(in srgb, var(--brand-primary, #c2500f) 25%, transparent)",
        }}>
          <div className="hmi-deploy-progress" style={{ width: "30%", height: "100%", background: "var(--brand-primary, #c2500f)" }} />
        </div>
      )}
    </div>
  );
}
