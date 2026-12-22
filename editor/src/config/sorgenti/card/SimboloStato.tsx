import { COLORI_STATO, type ColoreStato } from "@/config/sorgenti/statoSorgenti";

/** The symbol of a state, without text: a dot of the state colour, or a moon
 *  for «at rest» (18-12-2026, plan
 *  `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`, phase P7).
 *
 *  At rest has the grey of «not active»: the maintainer asked for a text and
 *  an icon different from «switched off», so the shape changes, not only the
 *  colour. The moon is drawn here and not taken from `Icona`: the dot is the
 *  same in the colourful and in the sober style, and so is the moon. */
export function SimboloStato({ colore, lato = 8 }: { colore: ColoreStato; lato?: number }) {
  if (colore === "riposo") {
    return (
      <svg aria-hidden="true" data-symbol="moon" width={lato + 2} height={lato + 2} viewBox="0 0 16 16"
        style={{ flexShrink: 0, color: COLORI_STATO.riposo, display: "inline-block", verticalAlign: "middle" }}>
        <path d="M6.2 1.2a7 7 0 1 0 8.6 8.6A5.6 5.6 0 0 1 6.2 1.2z" fill="currentColor" />
      </svg>
    );
  }
  return (
    <span aria-hidden data-symbol="dot"
      style={{ display: "inline-block", width: lato, height: lato, borderRadius: lato / 2, background: COLORI_STATO[colore], flexShrink: 0 }} />
  );
}
