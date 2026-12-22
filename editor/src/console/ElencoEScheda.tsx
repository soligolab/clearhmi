import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { pulsante } from "@/ui/base";

/** Below this width the list and the form do not fit side by side. */
export const NARROW_WIDTH = 900;

export function useNarrow(): boolean {
  const [narrow, setNarrow] = useState(() => typeof window !== "undefined" && window.innerWidth < NARROW_WIDTH);
  useEffect(() => {
    const on = () => setNarrow(window.innerWidth < NARROW_WIDTH);
    window.addEventListener("resize", on);
    return () => window.removeEventListener("resize", on);
  }, []);
  return narrow;
}

const sideBySide: CSSProperties = {
  display: "grid",
  gridTemplateColumns: "minmax(0, 1.15fr) minmax(0, 1fr)",
  gap: 16,
  alignItems: "start",
};

/**
 * A list and the form of the selected row (Companies, People).
 *
 * Wide window: side by side. Narrow window (maintainer's choice, 11-12-2026):
 * the list alone; a tap on a row opens the form at full width, with a button
 * to go back to the list.
 */
export function ElencoEScheda({ open, onBack, backLabel, list, detail }: {
  /** The user opened a row: it matters only in a narrow window. */
  open: boolean;
  onBack: () => void;
  backLabel: string;
  list: ReactNode;
  detail: ReactNode;
}) {
  const narrow = useNarrow();
  if (!narrow) {
    return <div style={detail ? sideBySide : undefined} data-testid="list-and-form">{list}{detail}</div>;
  }
  if (open && detail) {
    return (
      <div style={{ display: "flex", flexDirection: "column", gap: 10 }} data-testid="form-alone">
        <button type="button" data-testid="list-back" onClick={onBack} style={{ ...pulsante(true), alignSelf: "flex-start" }}>
          ← {backLabel}
        </button>
        {detail}
      </div>
    );
  }
  return <div data-testid="list-alone">{list}</div>;
}
