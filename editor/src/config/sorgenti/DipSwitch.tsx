/** A bank of DIP switches in a given position (18-12-2026, phase D5), drawn as
 *  the product manuals draw it: a rectangle with a thin outline, «ON» at the
 *  top left inside, one slot per switch with its lever as a filled block (top
 *  half = ON, bottom half = OFF), the switch numbers under the slots, and the
 *  names printed on the device written vertically above the bank.
 *
 *  Pure SVG in the IDE ink colour: it reads in the light and in the dark
 *  theme. It draws the manufacturer's look, it does not copy its artwork.
 *  The commissioning window shows it next to the modes and in the steps
 *  «before» and «after». */
import { useTranslation } from "react-i18next";

// The ink goes through `color` and `currentColor`: a CSS variable inside an SVG
// presentation attribute is not read by every browser.
const INCHIOSTRO = "var(--brand-text, #e2e8f0)";

// Geometry in viewBox units.
const SLOT_L = 12;
const SLOT_H = 26;
const SPAZIO = 8;
const MARGINE = 6;
const ALTO_ON = 19;
const BASSO_NUMERI = 18;
const FONT = 11;
const FONT_NOME = 9;
const TRATTO = 1.2;

export function DipSwitch({ posizioni, nomi, scala = 1.6, testId }: {
  /** One value per switch, switch 1 first: `true` = ON. */
  posizioni: readonly boolean[];
  /** The names printed on the device, one per switch; ignored when the count differs. */
  nomi?: readonly string[];
  /** Size: CSS pixels per viewBox unit. */
  scala?: number;
  testId?: string;
}) {
  const { t } = useTranslation();
  const n = posizioni.length;
  const etichette = nomi && nomi.length === n ? nomi : undefined;
  // The names stand vertically above the bank: their height follows the longest one.
  const lungo = etichette ? Math.max(...etichette.map((x) => x.length)) : 0;
  const altoNomi = etichette ? Math.ceil(lungo * FONT_NOME * 0.66) + 4 : 0;
  const largo = MARGINE * 2 + n * SLOT_L + Math.max(0, n - 1) * SPAZIO;
  const altoBanco = ALTO_ON + SLOT_H + BASSO_NUMERI;
  const L = largo + TRATTO * 2;
  const H = altoNomi + altoBanco + TRATTO * 2;
  const x0 = TRATTO;
  const y0 = altoNomi + TRATTO;
  const xSlot = (i: number) => x0 + MARGINE + i * (SLOT_L + SPAZIO);
  const ySlot = y0 + ALTO_ON;

  const descrizione = posizioni
    .map((on, i) => {
      const stato = on ? "ON" : "OFF";
      return etichette
        ? t("messaInServizio.dip.levaNome", { n: i + 1, nome: etichette[i], stato })
        : t("messaInServizio.dip.leva", { n: i + 1, stato });
    })
    .join(", ");

  return (
    <svg role="img" aria-label={descrizione} data-testid={testId} viewBox={`0 0 ${L} ${H}`}
      width={L * scala} height={H * scala} style={{ flexShrink: 0, display: "block", color: INCHIOSTRO }}>
      <title>{descrizione}</title>
      <g fill="currentColor" stroke="none" fontWeight={700} aria-hidden="true">
        {etichette?.map((nome, i) => (
          <text key={`name-${i}`} fontSize={FONT_NOME}
            transform={`translate(${xSlot(i) + SLOT_L / 2 + FONT_NOME * 0.35} ${altoNomi - 2}) rotate(-90)`}>
            {nome}
          </text>
        ))}
        <text x={x0 + MARGINE - 1} y={y0 + FONT + 3} fontSize={FONT}>ON</text>
        {posizioni.map((_, i) => (
          <text key={`num-${i}`} x={xSlot(i) + SLOT_L / 2} y={ySlot + SLOT_H + FONT + 3} fontSize={FONT} textAnchor="middle">
            {i + 1}
          </text>
        ))}
      </g>
      <rect x={x0} y={y0} width={largo} height={altoBanco} fill="none" stroke="currentColor" strokeWidth={TRATTO} />
      {posizioni.map((on, i) => (
        <g key={`lever-${i}`}>
          <rect x={xSlot(i)} y={ySlot} width={SLOT_L} height={SLOT_H} fill="none" stroke="currentColor" strokeWidth={TRATTO} />
          <rect data-testid={testId ? `${testId}-lever-${i + 1}` : undefined} data-on={on ? "1" : "0"}
            x={xSlot(i)} y={on ? ySlot : ySlot + SLOT_H / 2} width={SLOT_L} height={SLOT_H / 2} fill="currentColor" />
        </g>
      ))}
    </svg>
  );
}
