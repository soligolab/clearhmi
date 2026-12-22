import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { BrandLogo } from "@/components/BrandLogo";
import {
  DROP_ITEM, DROP_KEY, DROP_LABEL, DROP_PANEL, DROP_SEP, HDR_GHOST, useOutsideClose,
} from "@/components/headerStyles";
import { DISPOSIZIONI_IDE, useAppStore, type DisposizioneIde } from "@/store";
import { Icona } from "@/components/Icona";

/** The label of a layout, in the menu and in the preferences. */
export const LAYOUT_LABEL: Record<DisposizioneIde, string> = {
  classica: "cfgUi.disposizioneClassica",
  vscode: "cfgUi.disposizioneVscode",
  concentrata: "cfgUi.disposizioneConcentrata",
};

/**
 * The ☰ menu with the logo, on the left of the header (phase 2c, 10-12-2026):
 * the application only. View (layout, status bar, log), tools, device. The
 * project commands are in the menu on the project name (`ProjectMenu`), the
 * runtime commands in the runtime group (`RuntimeCtrl`), the way out in the
 * user menu. No item is in two menus.
 */
export function MainMenu({
  logOpen,
  onToggleLog,
  onStaccaLog,
}: {
  logOpen: boolean;
  onToggleLog: () => void;
  /** Apre i log in una finestra propria. Gestisce il popup bloccato. */
  onStaccaLog: () => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const authRole = useAppStore((s) => s.authRole);
  const layout = useAppStore((s) => s.disposizioneIde);
  const setLayout = useAppStore((s) => s.setDisposizioneIde);
  const statusBar = useAppStore((s) => s.barraStato);
  const setStatusBar = useAppStore((s) => s.setBarraStato);
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const admin = authRole === "Admin" || authRole === null;

  useOutsideClose(ref, open, () => setOpen(false));

  const item = (testid: string, label: string, onClick: () => void, extra?: React.ReactNode) => (
    <button role="menuitem" data-testid={testid} style={DROP_ITEM} onClick={() => { onClick(); setOpen(false); }}>
      {label}
      {extra}
    </button>
  );
  const check = (on: boolean) => <span style={DROP_KEY}>{on ? "✓" : ""}</span>;

  return (
    <div ref={ref} style={{ position: "relative", display: "flex", alignItems: "center" }}>
      <button
        data-testid="main-menu"
        data-hdr-btn=""
        style={{ ...HDR_GHOST, gap: 8, paddingLeft: 6 }}
        onClick={() => setOpen((v) => !v)}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={t("header.menuTitle")}
        title={t("header.menuTitle")}
      >
        <span aria-hidden style={{ fontSize: 16, lineHeight: 1 }}><Icona emoji="☰" /></span>
        <BrandLogo />
      </button>
      {open && (
        <div role="menu" style={{ ...DROP_PANEL, left: 0, right: "auto", whiteSpace: "nowrap", minWidth: 240 }}>
          <div style={DROP_LABEL}>{t("menu.groupView")}</div>
          {DISPOSIZIONI_IDE.map((d) =>
            item(`main-menu-layout-${d}`, t(LAYOUT_LABEL[d]), () => setLayout(d), check(layout === d)))}
          <div style={DROP_SEP} />
          {item("main-menu-status-bar", t("menu.statusBar"), () => setStatusBar(!statusBar), check(statusBar))}
          {item("main-menu-log", t("menu.logPanel"), onToggleLog, check(logOpen))}
          {item("main-menu-log-window", t("logWindow.open"), onStaccaLog, <span style={DROP_KEY}>↗</span>)}
          <div style={DROP_SEP} />
          <div style={DROP_LABEL}>{t("menu.groupTools")}</div>
          {item("main-menu-ide-preferences", t("config.tabs.ide"), () => navigateToConfig("ide"))}
          {item("main-menu-resources", t("config.tabs.resources"), () => navigateToConfig("resources"))}
          {admin && (
            <>
              <div style={DROP_SEP} />
              <div style={DROP_LABEL}>{t("menu.groupDevice")}</div>
              {item("main-menu-connection", t("config.tabs.runtime"), () => navigateToConfig("runtime"))}
              {item("main-menu-system", t("config.tabs.system"), () => navigateToConfig("system"))}
              {item("main-menu-update", t("config.tabs.update"), () => navigateToConfig("update"))}
            </>
          )}
        </div>
      )}
    </div>
  );
}
