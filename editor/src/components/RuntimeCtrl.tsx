import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import type { AvvisoRuntime } from "@/api/client";
import {
  DROP_ITEM, DROP_ITEM_DANGER, DROP_LABEL, DROP_PANEL, DROP_SEP, HDR_GROUP, HDR_SEGMENT, useOutsideClose,
  type HeaderSize,
} from "@/components/headerStyles";
import { canConfigureProject } from "@/auth/permissions";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import { useAppStore } from "@/store";

/** The state of the runtime, as the group shows it (phase 2c). */
export type RuntimeState = "running" | "stopped" | "error" | "unreachable" | "unknown";

/** One state from what the last poll said. Exported for the tests. */
export function runtimeState(reachable: boolean | null, running: boolean | null, errors: number): RuntimeState {
  if (reachable === false) return "unreachable";
  if (running === null) return "unknown";
  if (errors > 0) return "error";
  return running ? "running" : "stopped";
}

const DOT: Record<RuntimeState, string> = {
  running: "var(--brand-success, #16a34a)",
  stopped: "var(--brand-text-muted, #94a3b8)",
  error: "var(--brand-danger, #ef4444)",
  unreachable: "transparent",
  unknown: "var(--brand-text-muted, #94a3b8)",
};

/**
 * Runtime state in the header: acquisition dot + Start/Stop, plus the
 * "project saved by an older version" migration prompt.
 *
 * Reboot deliberately lives in the ☰ menu instead: it is rare and disruptive,
 * and it does not belong next to a control used several times per session.
 *
 * # Il marcatore «impianto», e perché sta fuori dal gate di ruolo
 *
 * Quando l'istanza che serve questa SPA ha un viewer operatori (`mode ===
 * "runtime"`, cioè l'IDE sulla porta admin di un dispositivo) il progetto che si
 * sta modificando è quello dell'impianto in servizio, e il Salva ne ricarica
 * sorgenti e allarmi senza riavvio. Prima niente nella UI distingueva questo
 * caso dal modificare una copia locale.
 *
 * Il resto del componente è riservato a chi può configurare, ma il marcatore
 * no: **salvare un sinottico è tier Supervisor** (`PUT /api/synoptics/:name`),
 * quindi un Supervisor può scrivere sull'impianto senza poter configurare — ed è
 * esattamente la persona che l'avviso deve raggiungere. Un avviso che non
 * compare a chi compie l'azione non serve a niente.
 */
export function RuntimeCtrl({ size = "xl" }: { size?: HeaderSize }) {
  const { t } = useTranslation();
  const authRole              = useAppStore((s) => s.authRole);
  const [running, setRunning] = useState<boolean | null>(null);
  const [reachable, setReachable] = useState<boolean | null>(null);
  // `null` = non ancora saputo. Un runtime anteriore a Q33 non manda
  // `auth_required`, e in quel caso si tiene il comportamento di prima (solo
  // chi può configurare) invece di aprire un controllo per una supposizione.
  const [authRequired, setAuthRequired] = useState<boolean | null>(null);
  const [avvisi, setAvvisi] = useState<AvvisoRuntime[]>([]);
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement | null>(null);
  const [busy, setBusy]       = useState(false);
  const [needsUpdate, setNeedsUpdate] = useState(false);
  const [savedBy, setSavedBy] = useState<string | null>(null);
  const [runtimeVersion, setRuntimeVersion] = useState<string>("");
  const [migrating, setMigrating] = useState(false);
  const [serveImpianto, setServeImpianto] = useState(false);
  const [rebooting, setRebooting] = useState(false);

  useEffect(() => {
    let alive = true;
    const poll = async () => {
      try {
        const s = await api.getSystemStatus();
        if (alive) {
          // Q33: `armed` è l'intenzione dell'operatore, `sources_running` è un
          // effetto — un progetto senza sorgenti lo mette a false pur girando.
          // Si guarda il primo, e si ripiega sul secondo solo con un runtime
          // che non lo manda.
          setReachable(true);
          setRunning(s.armed ?? s.sources_running);
          setAuthRequired(s.auth_required ?? null);
          setAvvisi(s.avvisi ?? []);
          setNeedsUpdate(s.project_needs_update);
          setSavedBy(s.project_saved_by);
          setRuntimeVersion(s.runtime_version);
          // `mode` è assente su un runtime più vecchio: in quel caso non si
          // afferma niente, invece di indovinare.
          setServeImpianto(s.mode === "runtime");
        }
      } catch {
        // The runtime may be restarting: the group says «Not connected» until
        // the next answer, instead of the last state as if it were true.
        if (alive) setReachable(false);
      }
    };
    poll();
    const id = setInterval(poll, 5000);
    return () => { alive = false; clearInterval(id); };
  }, []);

  useOutsideClose(box, open, () => setOpen(false));

  // Il marcatore da solo, per chi non può configurare ma può salvare.
  const marcatore = serveImpianto ? (
    <span
      title={t("header.plantWarnTitle")}
      style={{
        display: "inline-flex", alignItems: "center", gap: 4,
        padding: "2px 7px", borderRadius: 4, fontSize: 11, fontWeight: 600,
        whiteSpace: "nowrap",
        color: "var(--brand-warning-soft, #facc15)",
        background: "var(--brand-warning-bg, #78350f)",
        border: "1px solid var(--brand-warning, #f59e0b)",
      }}
    >
      {size === "xl" ? t("header.plantBadge") : "⚠"}
    </span>
  ) : null;

  const errori = avvisi.filter((a) => a.gravita === "errore").length;
  const stato = runtimeState(reachable, running, errori);
  const statoTesto = t(`header.runtimeState_${stato}`);
  // # Perché non basta il ruolo
  //
  // In no-auth — nessun utente definito, che è lo stato normale in locale e su
  // un dispositivo appena installato — il runtime apre **tutte** le rotte e
  // `authRole` resta `null`. Con il solo `canConfigureProject` questo
  // componente non si disegnava affatto: niente pallino, niente Stop, niente
  // Avvia, per un permesso che nessuno stava chiedendo.
  //
  // `authRequired === false` è un **fatto riportato dal server**, non una
  // deduzione dall'assenza di token.
  const puoComandare = canConfigureProject(authRole) || authRequired === false;
  const statoNoto = running !== null && reachable !== false;

  const handleMigrate = async () => {
    if (!(await conferma({
      testo: t("header.migrateConfirm", { savedBy: savedBy ?? t("header.unknownVersion"), runtime: runtimeVersion }),
      si: t("header.migrateSi"),
    }))) return;
    setMigrating(true);
    try {
      await api.migrateProject();
      setNeedsUpdate(false);
    } catch { /* ignore — banner stays until next poll */ }
    finally { setMigrating(false); }
  };

  // Si comanda lo stato che si vuole, non l'opposto di quello che c'è: `vai` è
  // `true` per RUN e `false` per STOP.
  const comanda = async (vai: boolean) => {
    if (busy || running === vai) return;
    setBusy(true);
    try {
      if (vai) await api.systemStart();
      else     await api.systemStop();
      const s = await api.getSystemStatus();
      setRunning(s.armed ?? s.sources_running);
    } catch { /* ignore */ }
    finally { setBusy(false); }
  };

  const handleReboot = async () => {
    if (!(await conferma({ testo: t("header.rebootConfirm"), pericolo: true, si: t("header.reboot") }))) return;
    setRebooting(true);
    try { await api.systemReboot(); } catch { /* ignore */ }
    setTimeout(() => setRebooting(false), 3000);
  };

  const dot = (
    <span aria-hidden style={{
      width: 8, height: 8, borderRadius: "50%", flexShrink: 0, boxSizing: "border-box",
      background: DOT[stato],
      border: stato === "unreachable" ? "1.5px solid var(--brand-danger, #ef4444)" : "none",
    }} />
  );

  // The state segment opens the menu: state, versions, warnings, commands.
  const menu = open && (
    <div role="menu" data-testid="runtime-menu" style={{ ...DROP_PANEL, minWidth: 300, maxWidth: 460, whiteSpace: "normal" }}>
      <div style={{ padding: "8px 14px", display: "flex", alignItems: "center", gap: 8, fontSize: 13, fontWeight: 600,
                    color: "var(--brand-text, #e2e8f0)" }}>
        {dot}{statoTesto}
      </div>
      <div style={DROP_LABEL}>{t("header.runtimeVersions")}</div>
      <div style={{ padding: "2px 14px 8px", fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", lineHeight: 1.6 }}>
        <div>{t("header.runtimeVersionRow", { v: runtimeVersion || "—" })}</div>
        <div>{t("header.projectSavedByRow", { v: savedBy ?? t("header.unknownVersion") })}</div>
      </div>
      {avvisi.length > 0 && (
        <>
          <div style={DROP_SEP} />
          <div style={DROP_LABEL}>{t("header.avvisiLabel", { count: avvisi.length })}</div>
          {avvisi.map((a, i) => (
            <div key={`${a.dove}-${i}`} style={{ padding: "6px 14px" }}>
              <div style={{
                fontSize: 11, fontWeight: 700, letterSpacing: 0.3, marginBottom: 3,
                color: a.gravita === "errore" ? "var(--brand-danger, #ef4444)" : "var(--brand-warning, #f59e0b)",
              }}>
                {a.dove}
              </div>
              <div style={{ fontSize: 12, color: "var(--brand-text, #e2e8f0)", lineHeight: 1.45 }}>{a.messaggio}</div>
              {/* Il rimedio in grigio e sotto: chi legge vuole prima sapere
                  cosa non va, poi cosa fare. */}
              <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)", marginTop: 3, lineHeight: 1.45 }}>
                {a.rimedio}
              </div>
            </div>
          ))}
        </>
      )}
      {puoComandare && (
        <>
          <div style={DROP_SEP} />
          {needsUpdate && (
            <button role="menuitem" style={DROP_ITEM} disabled={migrating}
              onClick={() => { setOpen(false); void handleMigrate(); }}
              title={t("header.updateProjectTitle", { savedBy: savedBy ?? t("header.unknownVersion"), runtime: runtimeVersion })}>
              {t("header.updateProject")}
            </button>
          )}
          <button role="menuitem" data-testid="runtime-menu-toggle" style={running ? DROP_ITEM_DANGER : DROP_ITEM}
            disabled={busy || !statoNoto}
            onClick={() => { setOpen(false); void comanda(!running); }}>
            {running ? t("header.stopAcq") : t("header.startAcq")}
          </button>
          <button role="menuitem" style={DROP_ITEM_DANGER} disabled={rebooting}
            onClick={() => { setOpen(false); void handleReboot(); }} title={t("header.rebootTitle")}>
            {t("header.reboot")}
          </button>
        </>
      )}
    </div>
  );

  const seg = (extra?: React.CSSProperties): React.CSSProperties => ({ ...HDR_SEGMENT, ...extra });
  const first: React.CSSProperties = { borderLeft: "none", borderRadius: "5px 0 0 5px" };
  const avvisiSeg = avvisi.length > 0 && (
    <button
      onClick={() => setOpen((v) => !v)}
      title={t("header.avvisiTitle")}
      data-testid="runtime-warnings"
      data-hdr-btn=""
      style={seg({
        fontWeight: 600,
        color: errori > 0 ? "var(--brand-danger-soft, #fca5a5)" : "var(--brand-warning, #f59e0b)",
      })}
    >
      {errori > 0 ? "\u26a0" : "\u26a1"} {avvisi.length}
    </button>
  );

  return (
    <div ref={box} style={{ position: "relative", display: "flex", alignItems: "center", gap: 6 }}>
      {marcatore}
      <div role="group" aria-label={t("header.runtimeGroup")} data-testid="runtime-group" data-state={stato} style={HDR_GROUP}>
        <button
          data-testid="runtime-state"
          data-hdr-btn=""
          onClick={() => setOpen((v) => !v)}
          aria-haspopup="menu"
          aria-expanded={open}
          aria-label={statoTesto}
          title={statoTesto}
          style={seg({ ...first, fontWeight: stato === "unreachable" || stato === "error" ? 600 : 400,
                       color: stato === "unreachable" || stato === "error" ? "var(--brand-danger-soft, #fca5a5)" : "var(--brand-text-2, #cbd5e1)" })}
        >
          {dot}
          {size === "xl" && <span>{statoTesto}</span>}
          <span aria-hidden style={{ fontSize: 10, opacity: 0.7 }}>▾</span>
        </button>
        {avvisiSeg}
        {puoComandare && size !== "sm" && (
          <button
            data-testid={running ? "runtime-stop" : "runtime-start"}
            data-hdr-btn=""
            disabled={busy || !statoNoto}
            onClick={() => void comanda(!running)}
            aria-label={running ? t("header.stopTitle") : t("header.startTitle")}
            title={running ? t("header.stopTitle") : t("header.startTitle")}
            style={seg({ opacity: busy || !statoNoto ? 0.5 : 1, cursor: busy || !statoNoto ? "default" : "pointer" })}
          >
            <span aria-hidden>{busy ? "…" : running ? "■" : "▶"}</span>
            {size === "xl" && <span>{running ? t("header.stop") : t("header.start")}</span>}
          </button>
        )}
        {puoComandare && needsUpdate && size !== "sm" && (
          <button
            data-testid="runtime-update-project"
            disabled={migrating}
            onClick={() => void handleMigrate()}
            aria-label={t("header.updateProject")}
            title={t("header.updateProjectTitle", { savedBy: savedBy ?? t("header.unknownVersion"), runtime: runtimeVersion })}
            style={seg({
              background: "var(--brand-warning-bg, #78350f)", color: "var(--brand-warning-soft, #facc15)",
              fontWeight: 600, borderRadius: "0 5px 5px 0", opacity: migrating ? 0.6 : 1,
            })}
          >
            {size === "md" ? "↻" : migrating ? t("header.updating") : size === "xl" ? t("header.updateProject") : t("header.updateShort")}
          </button>
        )}
      </div>
      {menu}
    </div>
  );
}
