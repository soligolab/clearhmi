import { useEffect, useState } from "react";

/** Under this width the web viewer puts the operator frame around the page
 *  (phase 2c, board «Specifiche dell'operatore»). */
export const PHONE_MAX_WIDTH = 600;

/**
 * - `phone`: a phone held upright, under 600 px of width;
 * - `phone-landscape`: a phone turned (touch, landscape, under 500 px of
 *   height): the page on the full screen, a header of 32 px;
 * - `full`: every other screen, the viewer as before.
 */
/**
 * The height of the viewer: the visible height (`100dvh`) where the browser
 * knows it, else `100vh`. On a phone `100vh` counts the address bar too, so
 * the bottom 56 px went under it, and with them the section bar of the
 * operator frame (collaudo of phase 2c, 10-12-2026). The browser of a panel
 * that does not know `dvh` keeps `100vh`, as before.
 */
export const VIEWER_HEIGHT: string =
  typeof CSS !== "undefined" && typeof CSS.supports === "function" && CSS.supports("height", "100dvh")
    ? "100dvh"
    : "100vh";

export type ViewportKind = "phone" | "phone-landscape" | "full";

export function viewportKindOf(w: number, h: number, coarse: boolean): ViewportKind {
  if (w < PHONE_MAX_WIDTH) return "phone";
  if (coarse && w > h && h < 500) return "phone-landscape";
  return "full";
}

function measure(): ViewportKind {
  if (typeof window === "undefined") return "full";
  const coarse = typeof window.matchMedia === "function" && window.matchMedia("(pointer: coarse)").matches;
  return viewportKindOf(window.innerWidth, window.innerHeight, coarse);
}

export function useViewportKind(): ViewportKind {
  const [kind, setKind] = useState<ViewportKind>(measure);
  useEffect(() => {
    const on = () => setKind(measure());
    window.addEventListener("resize", on);
    window.addEventListener("orientationchange", on);
    return () => {
      window.removeEventListener("resize", on);
      window.removeEventListener("orientationchange", on);
    };
  }, []);
  return kind;
}
