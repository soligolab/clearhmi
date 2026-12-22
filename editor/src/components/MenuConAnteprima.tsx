// A drop-down list with a preview for each option (13-12-2026, plan
// docs/plans/2026-12-13-gauge-anteprime-e-preset.md). It comes from
// `ScegliEstremita` (the end pieces of the pipes, 03-12-2026): a native
// `<select>` cannot show a drawing. The button shows the preview and the name
// of the value; the list opens in `TendinaFluttuante`, so the properties
// panel does not cut it. A click out of it or Esc closes it.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { TendinaFluttuante } from "@/components/TendinaFluttuante";

export function MenuConAnteprima({
  valore, opzioni, nome, anteprima, onChange, testId, altezzaMax = 360, larghezzaMax = 260, corsivo = false,
  colonne, anteprimaScelta, piede,
}: {
  /** The value now. It can be out of `opzioni` (for example «Custom»):
   *  `nome` and `anteprima` receive it all the same. */
  valore: string;
  /** The values in the order of the list. */
  opzioni: readonly string[];
  nome: (v: string) => string;
  /** The preview of a value; `chiave` is unique in the list (ids of SVG). */
  anteprima: (v: string, chiave: string) => ReactNode;
  onChange: (v: string) => void;
  testId?: string;
  altezzaMax?: number;
  larghezzaMax?: number;
  /** The name of the value in italic: the value of the style, not written. */
  corsivo?: boolean;
  /** A grid of this number of columns, the preview over the name (the
   *  presets of the gauge). Absent: one option on each line. */
  colonne?: number;
  /** The preview on the button, when it is not the one of the list (a small
   *  sample of colour in place of a drawing). */
  anteprimaScelta?: (v: string) => ReactNode;
  /** A part under the options, in the list (for example «Other colour»). A
   *  click in it does not close the list. */
  piede?: ReactNode;
}) {
  const [aperta, setAperta] = useState(false);
  const ancora = useRef<HTMLButtonElement>(null);
  const tendina = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!aperta) return;
    const fuori = (e: MouseEvent) => {
      const n = e.target as Node;
      if (!ancora.current?.contains(n) && !tendina.current?.contains(n)) setAperta(false);
    };
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") setAperta(false); };
    document.addEventListener("mousedown", fuori);
    document.addEventListener("keydown", esc);
    return () => { document.removeEventListener("mousedown", fuori); document.removeEventListener("keydown", esc); };
  }, [aperta]);
  return (
    <>
      <button type="button" ref={ancora} data-testid={testId} data-value={valore} aria-haspopup="listbox" aria-expanded={aperta}
        onClick={() => setAperta((a) => !a)}
        style={{
          display: "flex", alignItems: "center", gap: 6, width: "100%", padding: "2px 6px", cursor: "pointer",
          background: "var(--brand-bg, #0f172a)", color: "inherit", fontSize: 12, textAlign: "left",
          border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4,
        }}>
        {anteprimaScelta ? anteprimaScelta(valore) : anteprima(valore, "scelta")}
        <span style={{
          flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap",
          ...(corsivo ? { fontStyle: "italic", color: "var(--brand-text-muted, #94a3b8)" } : {}),
        }}>{nome(valore)}</span>
        <span aria-hidden="true">▾</span>
      </button>
      {aperta && (
        <TendinaFluttuante role="listbox" ancora={ancora} rif={tendina} altezzaMax={altezzaMax} larghezzaMax={larghezzaMax}
          stile={{
            background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)",
            borderRadius: 4, boxShadow: "0 6px 18px rgba(0,0,0,.4)", overflowY: "auto",
          }}>
          <div style={colonne ? { display: "grid", gridTemplateColumns: `repeat(${colonne}, 1fr)`, gap: 2, padding: 3 } : undefined}>
            {opzioni.map((v) => (
              <div key={v} role="option" aria-selected={v === valore} data-testid={testId ? `${testId}-${v}` : undefined}
                onMouseDown={(e) => { e.preventDefault(); onChange(v); setAperta(false); }}
                style={{
                  display: "flex", alignItems: "center", cursor: "pointer", fontSize: colonne ? 11 : 12,
                  ...(colonne
                    ? { flexDirection: "column", gap: 2, padding: 3, borderRadius: 3, textAlign: "center" }
                    : { gap: 8, padding: "3px 8px" }),
                  background: v === valore ? "var(--brand-surface-2, #334155)" : undefined,
                }}>
                {anteprima(v, v)}
                <span>{nome(v)}</span>
              </div>
            ))}
          </div>
          {piede && (
            <div style={{ borderTop: "1px solid var(--brand-surface-2, #334155)", padding: "4px 8px" }}>{piede}</div>
          )}
        </TendinaFluttuante>
      )}
    </>
  );
}
