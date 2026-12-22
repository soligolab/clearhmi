import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { SvgCanvas } from "@/canvas/SvgCanvas";
import { useAppStore } from "@/store";
import { sfondoPagina } from "@/theme";
import type { CustomSymbol, FaceplateDef, SynopticPage } from "@/types";
import { clock } from "./connection";

/** The zoom limits of the two fingers: from 50 to 400 % of the real pixels. */
export const ZOOM_MIN = 0.5;
export const ZOOM_MAX = 4;

export function clampZoom(z: number, fit: number): number {
  return Math.min(ZOOM_MAX, Math.max(Math.min(ZOOM_MIN, fit), z));
}

/**
 * The stage of the phone (phase 2c): the page of the integrator, drawn in
 * pixels for a screen, in scale. «Adatta» fits the width; «100 %» shows the
 * real pixels and scrolls with a finger. Two fingers zoom from 50 to 400 %; a
 * double tap zooms 2× on the point, and again goes back to «Adatta».
 *
 * The stage only shows (decision of the maintainer, 10-12-2026): the page does
 * not take touches, so a finger that scrolls never sends a command. The
 * commands go through «In questa pagina». A still tap, short or held, reports
 * its point in page pixels when the finger lifts (`onTap`): on a command it opens the same sheet, with
 * «Tieni premuto» (collaudo of the same day). A scroll or a pinch is no tap.
 */
export function Stage({ page, customSymbols, faceplates, stale, lastDataMs, fill, maxHeight, onTurn, onTap }: {
  page: SynopticPage | undefined;
  customSymbols: CustomSymbol[];
  faceplates: FaceplateDef[];
  /** No connection: the stage goes grey and says when the values stopped. */
  stale: boolean;
  lastDataMs: number | null;
  /** Fill the space given (the phone turned), in place of the width fit. */
  fill?: boolean;
  /** The highest the stage grows when it fits the width. */
  maxHeight?: number;
  /** «Turn»: full screen in landscape. Absent where the browser cannot lock. */
  onTurn?: () => void;
  /** A short, still tap on the page, in page pixels. */
  onTap?: (x: number, y: number) => void;
}) {
  const { t } = useTranslation();
  const tagValues = useAppStore((s) => s.tagValues);
  const themeMode = useAppStore((s) => s.themeMode);
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<{ w: number; h: number }>({ w: 0, h: 0 });
  // `null` is «Adatta»: the zoom follows the width.
  const [zoom, setZoom] = useState<number | null>(null);
  const pw = page?.width ?? 1024;
  const ph = page?.height ?? 600;

  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const read = () => setSize({ w: el.clientWidth, h: el.clientHeight });
    read();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  // Another page: back to «Adatta».
  useEffect(() => { setZoom(null); }, [page?.id]);

  const fit = size.w > 0
    ? (fill && size.h > 0 ? Math.min(size.w / pw, size.h / ph) : size.w / pw)
    : 0.35;
  const scale = zoom ?? fit;
  const height = fill ? undefined : Math.min(Math.round(ph * fit), maxHeight ?? Infinity);

  // Zoom around a point of the box: the point under the fingers stays there.
  const zoomAt = (next: number, cx: number, cy: number) => {
    const el = box.current;
    const z = clampZoom(next, fit);
    if (!el) { setZoom(z); return; }
    const ratio = z / scale;
    const sx = (el.scrollLeft + cx) * ratio - cx;
    const sy = (el.scrollTop + cy) * ratio - cy;
    setZoom(Math.abs(z - fit) < 0.01 ? null : z);
    requestAnimationFrame(() => { el.scrollLeft = sx; el.scrollTop = sy; });
  };

  // Two fingers: a native listener, because React's touch listeners are
  // passive and cannot stop the browser zoom of the whole page.
  const pinch = useRef<{ d: number; z: number } | null>(null);
  const lastTap = useRef<{ t: number; x: number; y: number } | null>(null);
  const scaleRef = useRef(scale);
  scaleRef.current = scale;
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const dist = (e: TouchEvent) => Math.hypot(
      e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY);
    const onStart = (e: TouchEvent) => {
      if (e.touches.length === 2) pinch.current = { d: dist(e), z: scaleRef.current };
    };
    const onMove = (e: TouchEvent) => {
      if (e.touches.length !== 2 || !pinch.current) return;
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const cx = (e.touches[0].clientX + e.touches[1].clientX) / 2 - r.left;
      const cy = (e.touches[0].clientY + e.touches[1].clientY) / 2 - r.top;
      zoomAt(pinch.current.z * (dist(e) / pinch.current.d), cx, cy);
    };
    const onEnd = (e: TouchEvent) => {
      if (e.touches.length < 2) pinch.current = null;
      if (e.touches.length > 0 || e.changedTouches.length !== 1) return;
      const p = e.changedTouches[0];
      const now = Date.now();
      const prev = lastTap.current;
      if (prev && now - prev.t < 300 && Math.hypot(p.clientX - prev.x, p.clientY - prev.y) < 30) {
        lastTap.current = null;
        const r = el.getBoundingClientRect();
        toggleDouble(p.clientX - r.left, p.clientY - r.top);
      } else {
        lastTap.current = { t: now, x: p.clientX, y: p.clientY };
      }
    };
    el.addEventListener("touchstart", onStart, { passive: true });
    el.addEventListener("touchmove", onMove, { passive: false });
    el.addEventListener("touchend", onEnd, { passive: true });
    return () => {
      el.removeEventListener("touchstart", onStart);
      el.removeEventListener("touchmove", onMove);
      el.removeEventListener("touchend", onEnd);
    };
  });

  // A tap: one finger (or the mouse) that stays still, under 10 px. No time
  // limit: an operator who holds the drawn button opens the sheet when the
  // finger lifts (collaudo of phase 2c, 10-12-2026).
  const tap = useRef<{ id: number; x: number; y: number } | null>(null);
  const onCoverDown = (e: React.PointerEvent) => {
    tap.current = tap.current === null && e.isPrimary !== false ? { id: e.pointerId, x: e.clientX, y: e.clientY } : null;
  };
  const onCoverUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const d = tap.current;
    tap.current = null;
    if (!d || !onTap || d.id !== e.pointerId || pinch.current) return;
    if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > 10) return;
    const r = e.currentTarget.getBoundingClientRect();
    onTap((e.clientX - r.left) / scale, (e.clientY - r.top) / scale);
  };

  const toggleDouble = (cx: number, cy: number) => {
    if (zoom === null) zoomAt(fit * 2, cx, cy);
    else setZoom(null);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: fill ? 1 : "none", minHeight: 0 }}>
      <div ref={box} data-testid="op-stage" data-zoom={zoom === null ? "fit" : zoom.toFixed(2)}
        onDoubleClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          toggleDouble(e.clientX - r.left, e.clientY - r.top);
        }}
        style={{
          position: "relative", flex: fill ? 1 : "none", height, overflow: zoom === null ? "hidden" : "auto",
          background: "var(--brand-canvas-desk, #0a0f1a)", borderBottom: "1px solid var(--brand-surface-2, #334155)",
          touchAction: "pan-x pan-y", WebkitOverflowScrolling: "touch",
        }}>
        <div style={{
          position: "relative", pointerEvents: "none", width: Math.round(pw * scale), height: Math.round(ph * scale),
          margin: zoom === null ? "0 auto" : 0,
          filter: stale ? "grayscale(1)" : undefined, opacity: stale ? 0.55 : 1,
        }}>
          <SvgCanvas
            objects={page?.objects ?? []}
            tagValues={tagValues}
            background={sfondoPagina(page, themeMode, tagValues)}
            customSymbols={customSymbols}
            faceplates={faceplates}
            pageWidth={pw}
            pageHeight={ph}
            sizeMode="fixed"
            fitScale={scale}
            nonAggiornato={stale}
          />
          {/* A cover over the page: an object that asks for its own pointer
              events still never gets a touch. */}
          <div aria-hidden data-testid="op-stage-cover" style={{
            position: "absolute", inset: 0, pointerEvents: "auto", userSelect: "none", WebkitUserSelect: "none",
            WebkitTouchCallout: "none",
          } as React.CSSProperties}
            onPointerDown={onCoverDown} onPointerUp={onCoverUp}
            onPointerCancel={() => { tap.current = null; }}
            // A long press must not open the menu of the browser, nor select.
            onContextMenu={(e) => e.preventDefault()} />
        </div>
        {stale && lastDataMs !== null && (
          <div data-testid="op-stage-stale" style={{
            position: "absolute", left: 8, top: 8, padding: "4px 8px", borderRadius: 4, fontSize: 12, fontWeight: 600,
            background: "var(--brand-danger-bg, #7f1d1d)", color: "var(--brand-text, #e2e8f0)",
          }}>{t("operator.valuesStoppedAt", { time: clock(lastDataMs) })}</div>
        )}
      </div>
      {!fill && (
        <div style={{ display: "flex", alignItems: "center", gap: 6, padding: "6px 8px", borderBottom: "1px solid var(--brand-surface-2, #334155)" }}>
          {([["fit", t("operator.fit")], ["real", "100 %"]] as const).map(([k, label]) => {
            const on = k === "fit" ? zoom === null : zoom === 1;
            return (
              <button key={k} type="button" aria-pressed={on} data-testid={`op-zoom-${k}`}
                onClick={() => setZoom(k === "fit" ? null : 1)} style={{
                  height: 44, padding: "0 14px", borderRadius: 6, cursor: "pointer",
                  border: "1px solid var(--brand-border, #475569)", color: "inherit",
                  background: on ? "var(--brand-surface-2, #334155)" : "transparent", fontWeight: on ? 600 : 400,
                }}>{label}</button>
            );
          })}
          {onTurn && (
            <button type="button" data-testid="op-turn" onClick={onTurn} title={t("operator.turnTitle")} style={{
              height: 44, padding: "0 14px", borderRadius: 6, cursor: "pointer",
              border: "1px solid var(--brand-border, #475569)", color: "inherit", background: "transparent",
            }}>⤢ {t("operator.turn")}</button>
          )}
          <span style={{ flex: 1, fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", textAlign: "right" }}>
            {zoom !== null && zoom !== 1 ? `${Math.round(zoom * 100)} % · ` : ""}{t("operator.zoomHint")}
          </span>
        </div>
      )}
    </div>
  );
}
