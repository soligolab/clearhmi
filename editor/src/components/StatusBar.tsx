import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { DispositivoCollegato } from "@/components/DispositivoCollegato";
import { RilieviProgetto } from "@/components/RilieviProgetto";
import { SpiaLog } from "@/components/SpiaLog";
import { VersioneRuntime } from "@/components/VersioneRuntime";
import { valoriDiNascita } from "@/formatoProgetto";
import { useNomePagina } from "@/i18n/nomePagina";
import { usePannelloCollegato } from "@/pannelloCollegato";
import { useAppStore } from "@/store";
import { DENSE_HEIGHT, DENSE_TEXT } from "@/ui/base";
import { FONT_IDE_MONO } from "@/ui/fontIde";
import type { ProjectTargetKind } from "@/types";

/** One segment of the bar: separated from the next by a line. */
export const SEGMENT: React.CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  gap: 6,
  height: "100%",
  padding: "0 10px",
  whiteSpace: "nowrap",
  background: "transparent",
  border: "none",
  color: "inherit",
  fontSize: DENSE_TEXT.secondary,
  boxSizing: "border-box",
};

/** A segment that opens something is a button (board «Specifiche
 *  dell'editor», section 3). */
export const SEGMENT_BUTTON: React.CSSProperties = { ...SEGMENT, cursor: "pointer" };

const MONO: React.CSSProperties = { fontFamily: FONT_IDE_MONO, fontSize: DENSE_TEXT.label };
const SEP: React.CSSProperties = { width: 1, alignSelf: "stretch", margin: "4px 0", background: "var(--brand-surface-2, #334155)" };

/** «Web» or «LVGL», for the engine segment. Exported for the tests. */
export function engineLabel(kind: ProjectTargetKind | undefined): string {
  return kind === "lvgl_framebuffer" || kind === "lvgl_wayland" ? "LVGL" : "Web";
}

/**
 * The status bar, 24 px at the bottom of the IDE (phase 2c, 10-12-2026; board
 * «Specifiche dell'editor», section 3). On the left the context — connection,
 * page or tab, pointer and selection — on the right the state: warnings,
 * engine and screen, role, version.
 *
 * The log count (≡ N) and the version came here from the header: they are
 * facts to read when needed, and the header keeps the actions. The project
 * warnings of the validator came here too.
 */
export function StatusBar({ mode, onOpenLog }: { mode: "edit" | "config"; onOpenLog: (ts: number | null) => void }) {
  const { t } = useTranslation();
  const nomePagina = useNomePagina();
  const pages = useAppStore((s) => s.pages);
  const currentPageId = useAppStore((s) => s.currentPageId);
  const selected = useAppStore((s) => s.selectedObjectIds);
  const pointer = useAppStore((s) => s.puntatoreFoglio);
  const configTab = useAppStore((s) => s.configTab);
  const project = useAppStore((s) => s.project);
  const authRole = useAppStore((s) => s.authRole);
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const logCount = useAppStore((s) => s.logNonVisti.errori + s.logNonVisti.avvisi);
  const rilievi = useAppStore((s) => s.rilieviProgetto.length);
  const aggiornaRilievi = useAppStore((s) => s.aggiornaRilievi);
  const projectName = project?.meta.name;
  const pannello = usePannelloCollegato();

  // When a project opens, read its validator warnings. The effect lives here
  // and not in RilieviProgetto: that one is shown only when warnings exist.
  useEffect(() => { if (projectName) void aggiornaRilievi(); }, [projectName, aggiornaRilievi]);

  const page = pages.find((p) => p.id === currentPageId);
  const nascita = valoriDiNascita(project?.page_layout, "sinottica");
  const screenW = nascita.width ?? page?.width;
  const screenH = nascita.height ?? page?.height;

  return (
    <footer
      data-testid="status-bar"
      role="status"
      aria-label={t("statusBar.label")}
      style={{
        height: DENSE_HEIGHT.statusBar, flexShrink: 0, display: "flex", alignItems: "stretch",
        background: "var(--brand-surface, #1e293b)", borderTop: "1px solid var(--brand-surface-2, #334155)",
        color: "var(--brand-text-2, #cbd5e1)", fontSize: DENSE_TEXT.secondary, overflow: "hidden",
      }}
    >
      {/* Connection: the panel in use, or the local runtime. */}
      {pannello
        ? <span style={SEGMENT}><DispositivoCollegato /></span>
        : (
          <span data-testid="status-connection" style={SEGMENT}>
            <span aria-hidden style={{ width: 8, height: 8, borderRadius: "50%", background: "var(--brand-success, #16a34a)" }} />
            {t("statusBar.localRuntime")}
          </span>
        )}
      <span style={SEP} />
      {/* Page and size, or the tab of the Configuration. */}
      <span data-testid="status-page" style={SEGMENT}>
        {mode === "config"
          ? t(`config.tabs.${configTab}`)
          : page
            ? <>{nomePagina(page.name)}{page.width && page.height ? <span style={MONO}>{page.width} × {page.height}</span> : null}</>
            : "—"}
      </span>
      {mode === "edit" && (
        <>
          <span style={SEP} />
          <span data-testid="status-pointer" style={{ ...SEGMENT, ...MONO, minWidth: 96 }}>
            {pointer ? `x ${pointer.x}  y ${pointer.y}` : "x —  y —"}
          </span>
          {selected.length > 0 && (
            <>
              <span style={SEP} />
              <span data-testid="status-selection" style={SEGMENT}>{t("statusBar.selected", { count: selected.length })}</span>
            </>
          )}
        </>
      )}
      <span style={{ flex: 1 }} />
      {/* Warnings: the rows of the log not yet seen, and the project warnings. */}
      <span data-testid="status-warnings" style={{ ...SEGMENT, gap: 4 }}>
        {logCount === 0 && rilievi === 0
          ? <span style={{ color: "var(--brand-text-muted, #94a3b8)" }}>{t("statusBar.noWarnings")}</span>
          : <><SpiaLog onApri={onOpenLog} segment /><RilieviProgetto up /></>}
      </span>
      <span style={SEP} />
      <button
        data-testid="status-engine"
        style={SEGMENT_BUTTON}
        onClick={() => navigateToConfig("impostazioni")}
        title={t("config.tabs.impostazioni")}
      >
        {engineLabel(project?.target?.kind)}
        {screenW && screenH ? <span style={MONO}>{screenW} × {screenH}</span> : null}
      </button>
      <span style={SEP} />
      <span data-testid="status-role" style={SEGMENT}>{authRole ?? t("statusBar.noUsers")}</span>
      <span style={SEP} />
      <button
        data-testid="status-version"
        style={{ ...SEGMENT_BUTTON, ...MONO }}
        onClick={() => navigateToConfig("update")}
        title={t("statusBar.versionTitle")}
      >
        <VersioneRuntime />
      </button>
    </footer>
  );
}
