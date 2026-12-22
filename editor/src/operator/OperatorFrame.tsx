import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "@/store";
import { useAlarmStream } from "@/ws/alarmStream";
import { localizePageName, resolveMsg } from "@/i18n/projectI18n";
import type { CustomSymbol, FaceplateDef, SynopticPage } from "@/types";
import { clock, useConnection } from "./connection";
import { ConnectionBanner, ConnectionChip } from "./ConnectionStatus";
import { Stage } from "./Stage";
import { PageValues, missingRoleOf } from "./PageValues";
import { CommandSheet } from "./CommandSheet";
import { AlarmsSection, MoreSection, TrendSection, unackedCount } from "./OperatorSections";
import { commandAt, pageRows, trendTagsOf, type CommandRow } from "./pageValues";
import { backToPortrait, canTurn, turnToLandscape, useFullscreen } from "./rotation";

export type OperatorSection = "pages" | "alarms" | "trend" | "more";

const SECTIONS: OperatorSection[] = ["pages", "alarms", "trend", "more"];

const ICON: Record<OperatorSection, React.ReactNode> = {
  pages: <><rect x="3" y="4" width="18" height="14" rx="2" /><path d="M8 21h8" /></>,
  alarms: <path d="M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 20a2 2 0 0 0 4 0" />,
  trend: <path d="M3 17l6-6 4 4 8-8" />,
  more: <><circle cx="5" cy="12" r="1.5" /><circle cx="12" cy="12" r="1.5" /><circle cx="19" cy="12" r="1.5" /></>,
};

function Icon({ s, size = 22 }: { s: OperatorSection; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} aria-hidden>
      {ICON[s]}
    </svg>
  );
}

/**
 * The operator frame of the phone (phase 2c, board «Specifiche
 * dell'operatore»). The page of the integrator is drawn in pixels for a
 * screen and does not lay out again: the phone puts a frame around it. A
 * header of 56 px, the stage, «In questa pagina», and four sections.
 * With the phone turned, the page fills the screen and the header is one row
 * of 32 px with the chip of the connection, «In questa pagina» and the bell:
 * the two open a panel from the right, so the commands are there too
 * (collaudo of phase 2c, 10-12-2026). «Turn» puts the full screen in
 * landscape where the browser can lock it; «Upright» goes back.
 */
export function OperatorFrame({ pages, currentPage, onPage, customSymbols, faceplates, onWriteTag, onLogin, onLogout, landscape }: {
  pages: SynopticPage[];
  currentPage: SynopticPage | undefined;
  onPage: (id: string) => void;
  customSymbols: CustomSymbol[];
  faceplates: FaceplateDef[];
  onWriteTag: (tag: string, value: string | number | boolean) => void;
  onLogin: () => void;
  onLogout: () => void;
  landscape?: boolean;
}) {
  const { t } = useTranslation();
  useAlarmStream();
  const conn = useConnection();
  const project = useAppStore((s) => s.project);
  const alarms = useAppStore((s) => s.alarms);
  const tagValues = useAppStore((s) => s.tagValues);
  const user = useAppStore((s) => s.authUser);
  const role = useAppStore((s) => s.authRole);
  const lang = useAppStore((s) => s.projectLang);
  const languages = project?.languages;
  const [section, setSection] = useState<OperatorSection>("pages");
  const [pageList, setPageList] = useState(false);
  const [command, setCommand] = useState<CommandRow | null>(null);
  // The panel from the right of the turned phone: «In questa pagina» or the alarms.
  const [drawer, setDrawer] = useState<"values" | "alarms" | null>(null);
  const fullscreen = useFullscreen();
  const turnable = useMemo(canTurn, []);
  const offline = conn.state === "offline";
  // No connection: an open confirmation closes without sending anything.
  useEffect(() => { if (offline) setCommand(null); }, [offline]);

  const text = (s: string) => resolveMsg(s, lang, languages);
  const rows = useMemo(() => pageRows(currentPage?.objects ?? [], project?.tags, text),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [currentPage, project?.tags, lang, languages]);
  const trendTags = useMemo(() => trendTagsOf(pages), [pages]);
  const unacked = unackedCount(alarms);
  const index = currentPage ? pages.findIndex((p) => p.id === currentPage.id) : -1;
  const pageName = currentPage ? localizePageName(currentPage.name, lang, languages) : "";
  const plant = project?.meta?.name ?? "";
  const title = section === "pages" ? pageName : t(`operator.section_${section}`);

  const bell = (
    <button type="button" data-testid="op-bell" aria-label={t("operator.bellLabel", { count: unacked })}
      onClick={() => (landscape ? setDrawer(drawer === "alarms" ? null : "alarms") : setSection("alarms"))} style={{
        position: "relative", display: "grid", placeItems: "center", width: 44, height: landscape ? 32 : 44, borderRadius: 6,
        border: "none", background: "transparent", color: "inherit", cursor: "pointer", flexShrink: 0,
      }}>
      <Icon s="alarms" />
      {unacked > 0 && (
        <span style={{
          position: "absolute", top: 4, right: 2, minWidth: 18, height: 18, padding: "0 4px", boxSizing: "border-box",
          borderRadius: 4, background: "var(--brand-danger, #dc2626)", color: "var(--brand-on-danger, #fff)", fontSize: 11, fontWeight: 700,
          display: "grid", placeItems: "center",
        }}>{unacked}</span>
      )}
    </button>
  );

  const shell: React.CSSProperties = {
    display: "flex", flexDirection: "column", flex: 1, minHeight: 0, overflow: "hidden",
    background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
    fontFamily: "'IBM Plex Sans', system-ui, sans-serif", fontSize: 14,
  };

  // The page list and the confirmation: the same in the two layouts.
  const overlays = (
    <>
      {pageList && (
        <div data-testid="op-page-list" onClick={() => setPageList(false)} style={{ position: "fixed", inset: 0, zIndex: 9400, background: "rgba(0,0,0,0.5)", display: "flex", alignItems: "flex-end" }}>
          <div role="dialog" aria-label={t("operator.section_pages")} onClick={(e) => e.stopPropagation()} style={{
            width: "100%", maxHeight: "70vh", overflowY: "auto", boxSizing: "border-box", padding: "12px 16px 16px",
            borderRadius: "8px 8px 0 0", background: "var(--brand-surface, #1e293b)", borderTop: "1px solid var(--brand-border, #475569)",
          }}>
            <div style={{ fontSize: 11, fontWeight: 600, letterSpacing: ".08em", textTransform: "uppercase", color: "var(--brand-text-muted, #94a3b8)", padding: "4px 0 8px" }}>{t("operator.section_pages")}</div>
            {pages.map((p) => (
              <button key={p.id} type="button" data-testid={`op-page-${p.id}`} aria-current={p.id === currentPage?.id ? "page" : undefined}
                onClick={() => { onPage(p.id); setPageList(false); }}
                style={{
                  display: "block", width: "100%", textAlign: "left", minHeight: 48, padding: "0 12px", marginBottom: 4,
                  borderRadius: 6, cursor: "pointer", color: "inherit", fontSize: 16,
                  border: "1px solid var(--brand-surface-2, #334155)",
                  background: p.id === currentPage?.id ? "var(--brand-surface-2, #334155)" : "transparent",
                  fontWeight: p.id === currentPage?.id ? 600 : 400,
                  boxShadow: p.id === currentPage?.id ? "inset 2px 0 0 var(--brand-primary, #c2500f)" : "none",
                }}>{localizePageName(p.name, lang, languages)}</button>
            ))}
          </div>
        </div>
      )}

      {command && (
        <CommandSheet
          row={command}
          title={plant || pageName}
          current={tagValues[command.stateTag]}
          connection={conn.state}
          user={user}
          role={role}
          missingRole={missingRoleOf(command, role, project?.tags, project?.types)}
          valueLabels={project?.tags?.find((x) => x.id === command.stateTag)?.value_labels}
          onWrite={onWriteTag}
          onClose={() => setCommand(null)}
          onLogin={() => { setCommand(null); onLogin(); }}
        />
      )}
    </>
  );

  // A tap on a command drawn in the page opens its sheet: the same as «In questa pagina».
  const onStageTap = (x: number, y: number) => {
    if (offline) return;
    const r = commandAt(rows, x, y);
    if (r) setCommand(r);
  };

  const values = (
    <PageValues rows={rows} connection={conn.state} onCommand={setCommand} onLogin={onLogin} />
  );

  if (landscape) {
    const headerButton: React.CSSProperties = {
      height: 28, padding: "0 10px", borderRadius: 6, cursor: "pointer", flexShrink: 0, fontSize: 13,
      border: "1px solid var(--brand-border, #475569)", color: "inherit", background: "transparent",
    };
    return (
      <div data-testid="operator-frame" data-layout="landscape" style={shell}>
        <header style={{ height: 32, flexShrink: 0, display: "flex", alignItems: "center", gap: 8, padding: "0 4px 0 12px", background: "var(--brand-surface, #1e293b)", borderBottom: "1px solid var(--brand-surface-2, #334155)" }}>
          <button type="button" data-testid="op-title" onClick={() => setPageList(true)} style={{
            flex: 1, minWidth: 0, textAlign: "left", border: "none", background: "transparent", color: "inherit", padding: 0,
            fontWeight: 600, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis", cursor: "pointer",
          }}>{pageName}{pages.length > 1 ? " ▾" : ""}</button>
          {fullscreen && (
            <button type="button" data-testid="op-upright" onClick={() => { void backToPortrait(); }}
              title={t("operator.uprightTitle")} style={headerButton}>⤡ {t("operator.upright")}</button>
          )}
          <button type="button" data-testid="op-values-toggle" aria-pressed={drawer === "values"}
            onClick={() => setDrawer(drawer === "values" ? null : "values")} style={{
              ...headerButton, background: drawer === "values" ? "var(--brand-surface-2, #334155)" : "transparent",
            }}>{t("operator.inThisPage")}</button>
          <ConnectionChip conn={conn} compact />
          {bell}
        </header>
        <ConnectionBanner conn={conn} />
        <div style={{ position: "relative", flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
          <Stage page={currentPage} customSymbols={customSymbols} faceplates={faceplates} stale={offline} lastDataMs={conn.lastDataMs} fill onTap={onStageTap} />
          {drawer && (
            <aside data-testid="op-drawer" data-content={drawer} aria-label={drawer === "values" ? t("operator.inThisPage") : t("operator.section_alarms")} style={{
              position: "absolute", top: 0, right: 0, bottom: 0, width: "min(380px, 55vw)", zIndex: 20, overflowY: "auto",
              boxSizing: "border-box", background: "var(--brand-bg, #0f172a)", borderLeft: "1px solid var(--brand-border, #475569)",
              boxShadow: "var(--brand-ombra-livello, 0 8px 24px rgba(0,0,0,.45))",
            }}>
              <div style={{ position: "sticky", top: 0, zIndex: 1, display: "flex", alignItems: "center", gap: 8, padding: "4px 4px 4px 16px", background: "var(--brand-surface, #1e293b)", borderBottom: "1px solid var(--brand-surface-2, #334155)" }}>
                <div style={{ flex: 1, fontSize: 11, fontWeight: 600, letterSpacing: ".08em", textTransform: "uppercase", color: "var(--brand-text-muted, #94a3b8)" }}>
                  {drawer === "values" ? t("operator.inThisPage") : t("operator.section_alarms")}
                </div>
                <button type="button" data-testid="op-drawer-close" aria-label={t("operator.close")} onClick={() => setDrawer(null)} style={{
                  width: 40, height: 40, border: "none", background: "transparent", color: "inherit", cursor: "pointer", fontSize: 18,
                }}>✕</button>
              </div>
              {drawer === "values"
                ? <div style={{ padding: "8px 16px" }}>{values}</div>
                : <AlarmsSection offline={offline} />}
            </aside>
          )}
        </div>
        {overlays}
      </div>
    );
  }

  return (
    <div data-testid="operator-frame" data-layout="portrait" style={shell}>
      <header style={{ height: 56, flexShrink: 0, display: "flex", alignItems: "center", gap: 8, padding: "0 8px 0 16px", background: "var(--brand-surface, #1e293b)", borderBottom: "1px solid var(--brand-surface-2, #334155)" }}>
        <button type="button" data-testid="op-title" onClick={() => section === "pages" && setPageList(true)}
          style={{ flex: 1, minWidth: 0, textAlign: "left", border: "none", background: "transparent", color: "inherit", padding: 0, cursor: section === "pages" ? "pointer" : "default" }}>
          <div style={{ fontWeight: 600, fontSize: 16, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
            {section === "pages" ? (plant || pageName) : title}
          </div>
          {section === "pages" && index >= 0 && (
            <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
              {t("operator.pageOf", { n: index + 1, total: pages.length })}{plant ? ` · ${pageName}` : ""}{pages.length > 1 ? " ▾" : ""}
            </div>
          )}
        </button>
        <ConnectionChip conn={conn} />
        {bell}
      </header>

      <ConnectionBanner conn={conn} />

      <main style={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
        {section === "pages" && (
          <>
            <Stage page={currentPage} customSymbols={customSymbols} faceplates={faceplates} stale={offline}
              lastDataMs={conn.lastDataMs} maxHeight={Math.round(window.innerHeight * 0.45)}
              onTurn={turnable ? () => { void turnToLandscape(); } : undefined} onTap={onStageTap} />
            <section aria-label={t("operator.inThisPage")} style={{ padding: "8px 16px" }}>
              <div style={{ fontSize: 11, fontWeight: 600, letterSpacing: ".08em", textTransform: "uppercase", color: "var(--brand-text-muted, #94a3b8)", padding: "4px 0 6px" }}>
                {offline && conn.lastDataMs !== null ? t("operator.valuesStoppedAt", { time: clock(conn.lastDataMs) }) : t("operator.inThisPage")}
              </div>
              {values}
            </section>
          </>
        )}
        {section === "alarms" && <AlarmsSection offline={offline} />}
        {section === "trend" && <TrendSection tags={trendTags} />}
        {section === "more" && <MoreSection onLogin={onLogin} onLogout={onLogout} />}
      </main>

      <nav aria-label={t("operator.sections")} style={{ height: 64, flexShrink: 0, display: "grid", gridTemplateColumns: "repeat(4, minmax(0, 1fr))", background: "var(--brand-surface, #1e293b)", borderTop: "1px solid var(--brand-surface-2, #334155)" }}>
        {SECTIONS.map((s) => {
          const on = section === s;
          return (
            <button key={s} type="button" data-testid={`op-section-${s}`} aria-current={on ? "page" : undefined}
              onClick={() => { if (on && s === "pages") setPageList(true); setSection(s); }}
              style={{
                display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", gap: 2,
                border: "none", background: "transparent", cursor: "pointer", fontSize: 12,
                color: on ? "var(--brand-text, #e2e8f0)" : "var(--brand-text-muted, #94a3b8)", fontWeight: on ? 600 : 400,
                boxShadow: on ? "inset 0 2px 0 var(--brand-primary, #c2500f)" : "none",
              }}>
              <Icon s={s} />
              <span>{t(`operator.section_${s}`)}{s === "alarms" && unacked > 0 ? ` ${unacked}` : ""}</span>
            </button>
          );
        })}
      </nav>

      {overlays}
    </div>
  );
}
