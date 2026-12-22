// The update of the connected panel's runtime, in a menu entry of its own
// (plan docs/archive/2026-12-04-deploy-utenti-e-connessione.md, phase E,
// decision 3): until 04-12-2026 it stood at the bottom of «Connection», under
// deploy, users and log, and «Fix a version…» was hard to find.
import { useTranslation } from "react-i18next";
import { useAppStore } from "@/store";
import { AggiornamentoRuntime } from "@/boot/AggiornamentoRuntime";
import { ConfermaAggiornamento } from "@/boot/ConfermaAggiornamento";

export function UpdateTab() {
  const { t } = useTranslation();
  const connected = useAppStore((s) => s.remoteConnected);
  if (!connected) {
    return (
      <div data-testid="update-not-connected" style={{ fontSize: 13, color: "var(--brand-text-subtle, #64748b)" }}>
        {t("cfgUi.updateNotConnected")}
      </div>
    );
  }
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <AggiornamentoRuntime />
      <ConfermaAggiornamento />
    </div>
  );
}
