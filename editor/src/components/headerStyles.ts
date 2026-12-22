import { useEffect, useState } from "react";
import { FONT_IDE_MONO } from "@/ui/fontIde";

// Shared chrome for the app header and its dropdown menus. Extracted from
// App.tsx when the header was split into its own components.

export const HDR_BTN: React.CSSProperties = {
  padding: "4px 10px",
  background: "var(--brand-surface-2, #334155)",
  color: "var(--brand-text-2, #cbd5e1)",
  border: "1px solid var(--brand-border, #475569)",
  borderRadius: 6,
  cursor: "pointer",
  fontSize: 12,
  // The same height with or without an emoji in the label (07-12-2026).
  lineHeight: "18px",
  whiteSpace: "nowrap",
};

// A menu lies over the content: radius 8 and a shadow (phase 2c, 10-12-2026).
export const DROP_PANEL: React.CSSProperties = {
  position: "absolute",
  right: 0,
  top: "calc(100% + 4px)",
  background: "var(--brand-surface, #1e293b)",
  border: "1px solid var(--brand-border, #475569)",
  borderRadius: 8,
  padding: "4px 0",
  minWidth: 180,
  zIndex: 100,
  boxShadow: "0 12px 32px rgba(0,0,0,0.35)",
};

/** A menu item: 36 px (phase 2c). */
export const DROP_ITEM: React.CSSProperties = {
  display: "block",
  width: "100%",
  minHeight: 36,
  textAlign: "left",
  background: "transparent",
  border: "none",
  color: "var(--brand-text-2, #cbd5e1)",
  padding: "8px 14px",
  fontSize: 13,
  cursor: "pointer",
  boxSizing: "border-box",
};

/** A menu item that stops or restarts something: red, and it asks first. */
export const DROP_ITEM_DANGER: React.CSSProperties = {
  ...DROP_ITEM,
  color: "var(--brand-danger-soft, #fca5a5)",
};

/** The shortcut on the right of a menu item. */
export const DROP_KEY: React.CSSProperties = {
  float: "right",
  marginLeft: 24,
  fontFamily: FONT_IDE_MONO,
  fontSize: 11,
  color: "var(--brand-text-muted, #94a3b8)",
};

// ── The header of phase 2c (10-12-2026) ────────────────────────────────────────
//
// Board «Specifiche dell'editor», section 2: buttons of 36 px, radius 6, text
// 13 px; transparent at rest, `surface2` under the pointer. One primary only:
// Deploy.

/** A header button: transparent, 36 px. */
export const HDR_GHOST: React.CSSProperties = {
  height: 36,
  minWidth: 36,
  padding: "0 10px",
  display: "inline-flex",
  alignItems: "center",
  justifyContent: "center",
  gap: 6,
  background: "transparent",
  color: "var(--brand-text-2, #cbd5e1)",
  border: "1px solid transparent",
  borderRadius: 6,
  cursor: "pointer",
  fontSize: 13,
  whiteSpace: "nowrap",
  boxSizing: "border-box",
};

/** Deploy: the only primary button of the header. */
export const HDR_PRIMARY: React.CSSProperties = {
  ...HDR_GHOST,
  background: "var(--brand-primary, #c2500f)",
  color: "var(--brand-on-primary, #fff)",
  fontWeight: 600,
};

/** A group of segments with one border (the runtime). */
export const HDR_GROUP: React.CSSProperties = {
  height: 36,
  display: "inline-flex",
  alignItems: "stretch",
  border: "1px solid var(--brand-border, #475569)",
  borderRadius: 6,
  overflow: "visible",
  boxSizing: "border-box",
};

/** A segment inside `HDR_GROUP`. */
export const HDR_SEGMENT: React.CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  gap: 6,
  padding: "0 10px",
  background: "transparent",
  color: "var(--brand-text-2, #cbd5e1)",
  border: "none",
  borderLeft: "1px solid var(--brand-border, #475569)",
  cursor: "pointer",
  fontSize: 13,
  whiteSpace: "nowrap",
};

/** The width classes of the header: ≥ 1440, 1280, 1024, 800 (the panel). */
export type HeaderSize = "xl" | "lg" | "md" | "sm";

export function headerSizeFor(width: number): HeaderSize {
  if (width >= 1440) return "xl";
  if (width >= 1280) return "lg";
  if (width >= 1024) return "md";
  return "sm";
}

/** The width class of the window, updated on resize. */
export function useHeaderSize(): HeaderSize {
  const [size, setSize] = useState<HeaderSize>(() =>
    typeof window === "undefined" ? "xl" : headerSizeFor(window.innerWidth));
  useEffect(() => {
    const on = () => setSize(headerSizeFor(window.innerWidth));
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  return size;
}

export const DROP_SEP: React.CSSProperties = {
  height: 1,
  background: "var(--brand-surface-2, #334155)",
  margin: "4px 0",
};

/** Small section heading inside a dropdown panel. */
export const DROP_LABEL: React.CSSProperties = {
  padding: "8px 14px 4px",
  fontSize: 11,
  color: "var(--brand-text-muted, #94a3b8)",
  fontWeight: 600,
  letterSpacing: 0.5,
  textTransform: "uppercase",
};

/** Close an open dropdown when the user clicks anywhere outside `ref`. */
export function useOutsideClose(
  ref: React.RefObject<HTMLElement | null>,
  open: boolean,
  onClose: () => void,
) {
  useEffect(() => {
    if (!open) return;
    const handler = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [ref, open, onClose]);
}
