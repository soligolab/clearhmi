import { useEffect, useState } from "react";
import { api } from "@/api/client";
import { IconaUI } from "@/ui/IconaUI";

/** La miniatura della pagina iniziale di un progetto nell'elenco (29-10-2026,
 *  ramo D del piano «aprire sws.soligo.net»), o l'icona se non ce l'ha.
 *
 *  Si scarica con la sessione (un `<img src>` non porterebbe il gettone) e si
 *  mostra come `blob:`; `ms` è la data della miniatura, e cambia quando l'IDE
 *  ne scrive una nuova. Il riquadro ha la stessa misura con o senza miniatura,
 *  così le schede della griglia restano allineate. */
/** The enlarged picture: the size at which the stored thumbnail is written
 *  (400×250), a bit larger. */
const ZOOM_W = 520;
const ZOOM_H = 325;

export function AnteprimaProgetto({ riferimento, ms, riga = false }: {
  riferimento: string;
  ms?: number;
  /** La miniatura piccola della tabella; senza, la scheda della griglia, a
   *  tutta larghezza. */
  riga?: boolean;
}) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    setUrl(null);
    if (!ms) return;
    let vivo = true;
    let creato: string | null = null;
    api.scaricaAnteprima(riferimento, ms)
      .then((b) => {
        if (!vivo || !b) return;
        creato = URL.createObjectURL(b);
        setUrl(creato);
      })
      .catch(() => { /* senza miniatura resta l'icona */ });
    return () => {
      vivo = false;
      if (creato) URL.revokeObjectURL(creato);
    };
  }, [riferimento, ms]);

  const scheda = !riga;
  // The enlarged picture (07-12-2026): on hover, or with a tap on a touch
  // screen. A mouse click still opens the project of the row.
  const [zoom, setZoom] = useState<{ top: number; left: number } | null>(null);
  const [touch, setTouch] = useState(false);
  const show = (el: HTMLElement) => {
    if (!url) return;
    const r = el.getBoundingClientRect();
    setZoom({
      top: Math.max(8, Math.min(r.top - 100, window.innerHeight - ZOOM_H - 8)),
      left: Math.max(8, Math.min(r.right + 12, window.innerWidth - ZOOM_W - 8)),
    });
  };
  return (
    <div data-testid="anteprima-progetto" data-con-miniatura={url ? "si" : "no"}
      onPointerEnter={(e) => { if (e.pointerType !== "touch") show(e.currentTarget); }}
      onPointerLeave={(e) => { if (e.pointerType !== "touch") setZoom(null); }}
      onPointerDown={(e) => setTouch(e.pointerType === "touch")}
      onClick={(e) => {
        if (!touch || !url) return;
        e.stopPropagation();
        if (zoom) setZoom(null); else show(e.currentTarget);
      }}
      style={{
      ...(scheda ? { width: "100%", aspectRatio: "16 / 10" } : { width: 128, height: 80, flexShrink: 0 }),
      borderRadius: scheda ? 6 : 8, overflow: "hidden",
      background: "var(--brand-surface-2, #334155)",
      display: "flex", alignItems: "center", justifyContent: "center",
    }}>
      {url
        ? <img src={url} alt="" style={{ width: "100%", height: "100%", objectFit: "cover", display: "block" }} />
        : <IconaUI nome="progetto" px={scheda ? 40 : 28} colore="var(--brand-text-muted, #94a3b8)" />}
      {url && zoom && (
        <img src={url} alt="" data-testid="anteprima-grande" style={{
          position: "fixed", ...zoom, width: ZOOM_W, height: ZOOM_H, objectFit: "contain", zIndex: 30, pointerEvents: "none",
          background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 8,
          boxShadow: "0 12px 32px rgba(0,0,0,.45)",
        }} />
      )}
    </div>
  );
}
