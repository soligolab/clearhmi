// The end piece of a pipe, chosen from a list with a preview (03-12-2026, the
// maintainer at the collaudo of the dev.22: «nel menù a tendina vedere
// l'anteprima e … l'immagine della flangia selezionata»). The preview is the
// same drawing of the canvas (`svgTubo`): a short piece of the pipe with the
// end piece on its right end.

import { useTranslation } from "react-i18next";
import { MenuConAnteprima } from "@/components/MenuConAnteprima";
import { svgTubo, type StileTubo } from "@/canvas/stiliTubo";
import { CONTORNO_DISEGNO, useStileProgetto } from "@/symbols/stileProgetto";

/** A piece of pipe with `estremita` on its right end, as SVG markup. */
function miniatura(id: string, stile: StileTubo, estremita: string | undefined, stroke: string | undefined,
  prog: ReturnType<typeof useStileProgetto>): string {
  const d = 10;
  return svgTubo({
    id, punti: [{ x: 6, y: 14 }, { x: 52, y: 14 }], stile, d, stroke,
    materiali: prog?.materials ?? {},
    volume: Math.min(100, Math.max(0, prog?.volume ?? 100)) / 100,
    contorno: [prog?.outline_color ?? CONTORNO_DISEGNO, prog?.outline_width ?? 1],
    estremita: ["none", estremita], bocche: [d, d],
  });
}

export function ScegliEstremita({ id, valore, opzioni, stile, stroke, onChange, testId }: {
  /** Unique per field: the ids of the gradients of the previews. */
  id: string;
  valore: string;
  /** The values in the order of the list; `auto` and `none` included. */
  opzioni: readonly string[];
  stile: StileTubo;
  stroke?: string;
  onChange: (v: string) => void;
  testId?: string;
}) {
  const { t } = useTranslation();
  const prog = useStileProgetto();
  const nome = (v: string) => (v === "none" ? t("props.noneM") : t(`props.estremita.${v}`));
  const anteprima = (v: string, chiave: string) => (
    <svg viewBox="0 0 64 28" width={64} height={28} aria-hidden="true" style={{ flex: "none", display: "block" }}
      dangerouslySetInnerHTML={{ __html: miniatura(`${id}-${chiave}`, stile, v === "auto" ? undefined : v, stroke, prog) }} />
  );
  return (
    <MenuConAnteprima valore={valore} opzioni={opzioni} nome={nome} anteprima={anteprima} onChange={onChange}
      testId={testId} />
  );
}
