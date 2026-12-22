// The tone of a `tone_from_surface` object (the clock) for the property panel:
// the same page that the canvas reads (`surfaceTones` in `SvgCanvas`), so that
// panel and canvas show the same style value (WYSIWYG, docs/regole/editor-ui.md).
import { useMemo } from "react";
import { useAppStore } from "@/store";
import { TONE_FROM_SURFACE, surfaceTones } from "@/objectStyle";
import {
  corniceDellaPagina, eCornice, fondiFasce, idCornice, oggettiComposti, oggettoSfondoArea, paginaACornice,
} from "@/cornici/modello";
import { eFaceplateDef } from "@/faceplate/modello";
import type { SynopticObject, SynopticPage } from "@/types";

/** The open page as the server composes it: area image, frame bands, frame
 *  objects, page objects. A frame open on the canvas: its bands, its objects.
 *  A faceplate definition: nothing (its objects keep the page tone). */
export function composedPage(page: SynopticPage, pages: readonly SynopticPage[], predefinita: string | undefined, progettoNome: string): SynopticObject[] {
  // A faceplate definition: its objects are faceplate children, page tone.
  if (eFaceplateDef(page)) return [];
  if (eCornice(page)) return [...fondiFasce(paginaACornice(page)), ...page.objects];
  const id = corniceDellaPagina(page, predefinita);
  const pc = id ? pages.find((p) => eCornice(p) && idCornice(p) === id) : undefined;
  const cornice = pc ? paginaACornice(pc) : undefined;
  const area = oggettoSfondoArea(page, cornice);
  const frame = cornice ? oggettiComposti(cornice, { paginaNome: page.name, paginaId: page.id, progettoNome }) : [];
  return [...(area ? [area] : []), ...frame, ...page.objects];
}

/** The tone of `obj` from the surface under it, or undefined: not a
 *  `tone_from_surface` type, or not a top-level object of the open page. */
export function useSurfaceTone(obj: SynopticObject, style: string | undefined, pageDark: boolean): boolean | undefined {
  const active = TONE_FROM_SURFACE.has(obj.type);
  const pages = useAppStore((s) => s.pages);
  const currentPageId = useAppStore((s) => s.currentPageId);
  const predefinita = useAppStore((s) => s.project?.page_layout?.cornice_predefinita);
  const progettoNome = useAppStore((s) => s.project?.meta?.name ?? "");
  const tones = useMemo(() => {
    if (!active) return undefined;
    const page = pages.find((p) => p.id === currentPageId);
    return page ? surfaceTones(composedPage(page, pages, predefinita, progettoNome), style, pageDark) : undefined;
  }, [active, pages, currentPageId, predefinita, progettoNome, style, pageDark]);
  return tones?.get(obj.id);
}
