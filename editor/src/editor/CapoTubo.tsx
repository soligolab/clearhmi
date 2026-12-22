// Un capo della tubazione nel pannello proprietà (15-10-2026, piano
// docs/archive/2026-10-15-tubazioni-bocche-e-stili.md): l'oggetto della pagina a
// cui si aggancia e la sua bocca, scelti da un menu. Prima si scriveva l'id a
// mano in un campo di testo, e le porte erano solo i cinque punti del riquadro.

import { useTranslation } from "react-i18next";
import { useAppStore } from "@/store";
import { bocchePer, frazioneLungo } from "@/canvas/tubazioni";
import { withFaceplateChildren } from "@/canvas/faceplateChildren";
import { useManifestoLib } from "@/symbols/lib/libreria";
import type { SynopticObject } from "@/types";

const LATI = ["center", "top", "bottom", "left", "right"] as const;
const ETICHETTA_LATO: Record<string, string> = {
  center: "props.center", top: "props.above", bottom: "props.below", left: "props.left", right: "props.right",
};

export function CapoTubo({ obj, capo, onChange, stile }: {
  obj: SynopticObject;
  capo: "from" | "to";
  onChange: (patch: Partial<SynopticObject>) => void;
  stile: React.CSSProperties;
}) {
  const { t } = useTranslation();
  useManifestoLib();
  const oggetti = useAppStore((s) => s.pages.find((p) => p.id === s.currentPageId)?.objects ?? []);
  const faceplates = useAppStore((s) => s.faceplates);
  const idCampo = capo === "from" ? "from_obj_id" : "to_obj_id";
  const portaCampo = capo === "from" ? "from_port" : "to_port";
  const scelto = obj[idCampo];
  // A child of a faceplate (`<instance>/<child>`, phase B4 point 4) is found
  // among the children of the instances, put on the page.
  const bersaglio = (scelto?.includes("/") ? withFaceplateChildren(oggetti, faceplates, true) : oggetti)
    .find((o) => o.id === scelto);
  // A place along a pipe (`at:0.42`, phase B4): the canvas magnet writes it.
  const lungo = frazioneLungo(obj[portaCampo]);
  const bocche = bersaglio ? bocchePer(bersaglio)?.porte ?? [] : [];
  // Un id che non è (più) sulla pagina resta nel menu, invece di sparire in silenzio.
  const nome = (o: SynopticObject) => (o.name ? `${o.name} (${o.id})` : `${o.id} · ${o.type}`);
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
      <select data-testid={`capo-${capo}-obj`} style={{ ...stile, cursor: "pointer" }} value={scelto ?? ""}
        onChange={(e) => {
          const id = e.target.value || undefined;
          const nuovo = oggetti.find((o) => o.id === id);
          // Su un simbolo con bocche si parte dalla prima: è quasi sempre quella che si vuole.
          const prima = nuovo ? bocchePer(nuovo)?.porte[0]?.id : undefined;
          onChange({ [idCampo]: id, [portaCampo]: id ? (prima ?? "center") : undefined } as Partial<SynopticObject>);
        }}>
        <option value="">{t("props.capoLibero")}</option>
        {oggetti.filter((o) => o.id !== obj.id && o.type !== "pipe").map((o) => (
          <option key={o.id} value={o.id}>{nome(o)}</option>
        ))}
        {scelto && !bersaglio && <option value={scelto}>{scelto} — {t("props.capoMancante")}</option>}
        {/* A pipe (a branch) or a child of a faceplate is not in the list
            above: the canvas magnet chooses it, and here it shows. */}
        {bersaglio && (bersaglio.type === "pipe" || scelto?.includes("/")) && (
          <option value={scelto}>{nome(bersaglio)}</option>
        )}
      </select>
      {scelto && (
        <select data-testid={`capo-${capo}-port`} style={{ ...stile, cursor: "pointer" }} value={obj[portaCampo] ?? "center"}
          onChange={(e) => onChange({ [portaCampo]: e.target.value } as Partial<SynopticObject>)}>
          {lungo !== undefined && (
            <option value={obj[portaCampo]}>{t("props.capoLungo", { pct: Math.round(lungo * 100) })}</option>
          )}
          {bocche.length > 0 && (
            <optgroup label={t("props.bocche")}>
              {bocche.map((b) => <option key={b.id} value={b.id}>{t("props.bocca", { lato: t(ETICHETTA_LATO[b.side]), id: b.id })}</option>)}
            </optgroup>
          )}
          <optgroup label={t("props.latiRiquadro")}>
            {LATI.map((l) => <option key={l} value={l}>{t(ETICHETTA_LATO[l])}</option>)}
          </optgroup>
        </select>
      )}
    </div>
  );
}
