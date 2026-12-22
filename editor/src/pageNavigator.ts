// Le voci di un navigatore di pagine (`page_navigator`): quali pagine, in che
// ordine, con che etichetta, quale è la corrente. Pura, gemella di
// `voci_navigatore` in `hmi-core/src/page_tree.rs`: i casi stanno in
// `tests/fixtures/navigatore-pagine.json` e li leggono entrambe — se web e LVGL
// divergessero, lo stesso progetto mostrerebbe due menù diversi.

import type { LanguageTable, NavItem, NavLink, PageTreeNode, SynopticObject } from "@/types";
import { resolveMsg } from "@/i18n/projectI18n";
import { testoSistema } from "@/i18n/testiSistema";
import { appiattisci, figliDi, percorsoFinoA, posizioneDi, riconcilia } from "@/pageTree";

export interface VoceNavigatore {
  id: string;
  label: string;
  /** È la pagina in cui ci si trova adesso. */
  attiva: boolean;
  /** Viene dal percorso (briciole), non dalle voci vere e proprie. */
  percorso: boolean;
  /** An extra button (`nav_links`), not a page of the tree. Present only when true. */
  extra?: true;
  /** The line of the button with `nav_source: "levels"` (0 = top pages). Absent
   *  with the other sources: there the geometry fills the lines in order. */
  linea?: number;
  /** The «back» button of `nav_source: "drill"`: `id` is the page it opens.
   *  Present only when true. */
  indietro?: true;
}

export type ConfigNavigatore = Pick<SynopticObject, "nav_source" | "nav_node" | "nav_breadcrumb" | "nav_items" | "nav_links" | "nav_lines" | "nav_back_label">;

/** True for the sources of one line that goes down the tree: `drill`, and an
 *  absent or unknown `nav_source` (13-12-2026). */
export function navigatoreUnaRiga(source: string | undefined): boolean {
  return !["all", "roots", "children_of", "children_of_current", "levels"].includes(source ?? "drill");
}

/** `nav_lines` as a number of lines, 1–4. */
export function lineeNavigatore(v: number | undefined): number {
  return Math.max(1, Math.min(4, Math.floor(Number.isFinite(v) ? (v as number) : 1)));
}

export function vociNavigatore(
  pagine: readonly { id: string; name: string }[],
  albero: readonly PageTreeNode[] | null | undefined,
  corrente: string,
  cfg: ConfigNavigatore,
  lang: string,
  table: LanguageTable | null | undefined,
  /** The home page of the project: «back» of a top group with `drill`. */
  home?: string | null,
): VoceNavigatore[] {
  // Levels (03-12-2026): line 1 the top pages, line k the children of the
  // lit page of line k−1, each line built like a `children_of` navigator. The
  // extra buttons stay on line 1; no breadcrumbs. Without a lit page the lines
  // below stay empty, and so does a line under a page without children.
  if (cfg.nav_source === "levels") {
    const out: VoceNavigatore[] = [];
    let genitore: string | null = null;
    for (let l = 0; l < lineeNavigatore(cfg.nav_lines); l++) {
      const riga = vociNavigatore(pagine, albero, corrente, {
        ...cfg,
        nav_source: genitore === null ? "roots" : "children_of",
        nav_node: genitore ?? undefined,
        nav_breadcrumb: false,
        nav_links: l === 0 ? cfg.nav_links : undefined,
      }, lang, table);
      out.push(...riga.map((v) => ({ ...v, linea: l })));
      const accesa = riga.find((v) => v.attiva && !v.extra);
      if (!accesa) break;
      genitore = accesa.id;
    }
    return out;
  }

  const alb = riconcilia(albero, pagine.map((p) => p.id));
  const nome = new Map(pagine.map((p) => [p.id, p.name]));

  // Quali pagine, e di quale genitore sono figlie (per il percorso).
  let elenco: string[] = [];
  let contenitore: string | null = null;
  // An absent or unknown source is `drill` (13-12-2026; before, `all`).
  const sorgente = cfg.nav_source ?? "drill";
  switch (sorgente) {
    case "all":
      elenco = appiattisci(alb);
      break;
    case "roots":
      elenco = figliDi(alb, null);
      break;
    case "children_of":
      if (cfg.nav_node && posizioneDi(alb, cfg.nav_node)) {
        elenco = figliDi(alb, cfg.nav_node);
        contenitore = cfg.nav_node;
      }
      break;
    case "children_of_current": {
      const figli = figliDi(alb, corrente);
      if (figli.length > 0) {
        elenco = figli;
        contenitore = corrente;
      } else {
        const pos = posizioneDi(alb, corrente);
        if (pos) {
          elenco = figliDi(alb, pos.genitore);
          contenitore = pos.genitore;
        }
      }
      break;
    }
    // Drill (13-12-2026): the children of the current page; for a page
    // without children, its sisters (it is lit). No breadcrumbs.
    default: {
      const figli = figliDi(alb, corrente);
      if (figli.length > 0) elenco = figli;
      else {
        const pos = posizioneDi(alb, corrente);
        elenco = figliDi(alb, pos ? pos.genitore : null);
      }
    }
  }
  const drill = navigatoreUnaRiga(sorgente);

  const eccezioni = new Map<string, NavItem>();
  for (const it of cfg.nav_items ?? []) {
    if (nome.has(it.page_id) && !eccezioni.has(it.page_id)) eccezioni.set(it.page_id, it);
  }
  const visibile = (id: string) => !eccezioni.get(id)?.hidden;

  // Le voci con una posizione propria vanno al loro posto (1 = prima) fra le
  // visibili; le altre restano nell'ordine dell'albero.
  const base = elenco.filter((id) => visibile(id) && eccezioni.get(id)?.order === undefined);
  const conPosto = elenco
    .map((id, i) => ({ id, i, ordine: eccezioni.get(id)?.order }))
    .filter((x): x is { id: string; i: number; ordine: number } =>
      visibile(x.id) && typeof x.ordine === "number" && Number.isFinite(x.ordine))
    .sort((a, b) => a.ordine - b.ordine || a.i - b.i);
  for (const x of conPosto) {
    base.splice(Math.max(0, Math.min(Math.floor(x.ordine) - 1, base.length)), 0, x.id);
  }

  // The extra buttons go among the entries after them: the ones with a position
  // at their place (same rule as the exceptions), the others at the end, in the
  // order they were written. One towards a page that isn't here is dropped.
  type Slot = { page: string } | { link: NavLink };
  const voci: Slot[] = base.map((id) => ({ page: id }));
  const links = (cfg.nav_links ?? []).map((link, i) => ({ link, i })).filter((x) => nome.has(x.link.page_id));
  const conPostoLink = links
    .filter((x) => typeof x.link.order === "number" && Number.isFinite(x.link.order))
    .sort((a, b) => (a.link.order as number) - (b.link.order as number) || a.i - b.i);
  // Two buttons asking for the same place keep the order they were written in.
  let last: number | null = null;
  for (const x of conPostoLink) {
    const wanted = Math.floor(x.link.order as number) - 1;
    const pos = Math.max(0, Math.min(last === null ? wanted : Math.max(wanted, last + 1), voci.length));
    voci.splice(pos, 0, { link: x.link });
    last = pos;
  }
  for (const x of links) {
    if (!(typeof x.link.order === "number" && Number.isFinite(x.link.order))) voci.push({ link: x.link });
  }

  const percorso = cfg.nav_breadcrumb && !drill && contenitore !== null
    ? percorsoFinoA(alb, contenitore).filter(visibile)
    : [];

  // The group stays lit on its sub-pages (02-12-2026): when the current page
  // is not an entry here, the nearest entry that contains it lights up — on a
  // `roots` menu, «Pipes» on every page of the group. Breadcrumbs don't count.
  // An extra button lit by its own rule (below) already marks the place.
  const genitoreDi = (id: string) => posizioneDi(alb, id)?.genitore ?? null;
  const segnato = voci.some((s) => {
    if ("page" in s) return s.page === corrente;
    const g = genitoreDi(s.link.page_id);
    return s.link.page_id === corrente || (g !== null && genitoreDi(corrente) === g);
  });
  const antenatoAcceso = segnato
    ? null
    : (percorsoFinoA(alb, corrente).slice(0, -1).reverse()
        .find((id) => voci.some((s) => "page" in s && s.page === id)) ?? null);

  const voce = (id: string, dalPercorso: boolean): VoceNavigatore => {
    const propria = eccezioni.get(id)?.label?.trim();
    return {
      id,
      label: resolveMsg(propria ? propria : nome.get(id) ?? id, lang, table),
      attiva: id === corrente || (!dalPercorso && id === antenatoAcceso),
      percorso: dalPercorso,
    };
  };
  // An extra button is lit on its page and on the pages next to it (same
  // parent): «Idro» towards the first page of a sub-menu stays lit on every page
  // of that sub-menu. Towards a top-level page, only on that page.
  const genitore = (id: string) => posizioneDi(alb, id)?.genitore ?? null;
  const voceLink = (l: NavLink): VoceNavigatore => {
    const propria = l.label?.trim();
    const g = genitore(l.page_id);
    return {
      id: l.page_id,
      label: resolveMsg(propria ? propria : nome.get(l.page_id) ?? l.page_id, lang, table),
      attiva: l.page_id === corrente || (g !== null && genitore(corrente) === g),
      percorso: false,
      extra: true,
    };
  };
  const versoIndietro = drill ? drillBack(alb, corrente, home ?? null) : null;
  const etichettaIndietro = cfg.nav_back_label?.trim()
    ? resolveMsg(cfg.nav_back_label.trim(), lang, table)
    : testoSistema("nav_back", lang);
  return [
    ...(versoIndietro !== null
      ? [{ id: versoIndietro, label: etichettaIndietro, attiva: false, percorso: false, indietro: true as const }]
      : []),
    ...percorso.map((id) => voce(id, true)),
    ...voci.map((s) => ("page" in s ? voce(s.page, false) : voceLink(s.link))),
  ];
}

/** Where «back» of a drill navigator goes from `corrente`: its parent page.
 *  A top page has no parent: a top group goes back to the top level through a
 *  top page without children (the home page if it is one, else the first); a
 *  top page without children shows the top level already, so no «back». Twin
 *  of `drill_back` in `page_tree.rs`. */
function drillBack(alb: PageTreeNode[], corrente: string, home: string | null): string | null {
  const pos = posizioneDi(alb, corrente);
  if (pos && pos.genitore !== null) return pos.genitore;
  if (figliDi(alb, corrente).length === 0) return null;
  const fogliaInCima = (id: string) => {
    const p = posizioneDi(alb, id);
    return !!p && p.genitore === null && figliDi(alb, id).length === 0;
  };
  if (home && fogliaInCima(home)) return home;
  return figliDi(alb, null).find(fogliaInCima) ?? null;
}

export interface RettangoloBottone { x: number; y: number; w: number; h: number }

export interface ConfigGeometria {
  orientation?: "horizontal" | "vertical";
  fill?: boolean;
  size?: number;
  gap?: number;
  align?: "start" | "center" | "end";
  /** Lines of buttons, 1–4 (`nav_lines`). */
  lines?: number;
  /** `nav_lines_reversed`: the first line is the last one drawn — at the
   *  bottom, or on the right when vertical (04-12-2026). */
  reversed?: boolean;
}

/** Dove cade ogni bottone, relativo all'origine dell'oggetto, in pixel interi.
 *  Gemella di `geometria_navigatore` (`hmi-core/src/page_tree.rs`): stessa fixture
 *  (`tests/fixtures/geometria-navigatore.json`), così i bottoni cadono negli stessi
 *  pixel sul web e su LVGL. Sull'asse trasversale i bottoni riempiono la loro linea.
 *
 *  With `lines` > 1 (03-12-2026) the buttons fill the first line, then the next,
 *  in the order they come; every line has `ceil(n / lines)` places of the same
 *  size, so the buttons stay in columns, and a shorter last line follows `align`.
 *  With one line the pixels are the same as before. */
export function geometriaNavigatore(w: number, h: number, n: number, cfg: ConfigGeometria): RettangoloBottone[] {
  if (n <= 0) return [];
  const linee = lineeNavigatore(cfg.lines);
  const posti = Math.ceil(n / linee);
  const conteggi = Array.from({ length: linee }, (_, i) => Math.max(0, Math.min(posti, n - i * posti)));
  return disponiLinee(w, h, conteggi, posti, cfg);
}

/** The buttons of a navigator by levels: `conteggi[k]` buttons on line k, each
 *  line dividing the space among its own buttons (decision 7 of 03-12-2026). */
export function geometriaPerLinee(w: number, h: number, conteggi: readonly number[], cfg: ConfigGeometria): RettangoloBottone[] {
  return disponiLinee(w, h, conteggi, undefined, cfg);
}

function disponiLinee(w: number, h: number, conteggi: readonly number[], posti: number | undefined, cfg: ConfigGeometria): RettangoloBottone[] {
  const verticale = cfg.orientation === "vertical";
  const principale = verticale ? h : w;
  const trasversale = verticale ? w : h;
  const gap = Math.max(0, cfg.gap ?? 4);
  const linee = Math.max(1, conteggi.length);
  const fascia = Math.max(0, trasversale - gap * (linee - 1)) / linee;
  const out: RettangoloBottone[] = [];
  conteggi.forEach((n, l) => {
    if (n <= 0) return;
    const slot = posti ?? n;
    const disponibile = Math.max(0, principale - gap * (slot - 1));
    const uno = disponibile / slot;
    const esatto = cfg.fill === false ? Math.min(Math.max(1, cfg.size ?? 120), uno) : uno;
    const totale = esatto * n + gap * (n - 1);
    const inizio = cfg.fill !== false && n === slot
      ? 0
      : (cfg.align === "center" ? (principale - totale) / 2 : cfg.align === "end" ? principale - totale : 0);
    const tPos = Math.round((cfg.reversed ? linee - 1 - l : l) * (fascia + gap));
    const tLen = Math.round(fascia);
    for (let i = 0; i < n; i++) {
      const pos = Math.round(inizio + i * (esatto + gap));
      const len = Math.round(esatto);
      out.push(verticale ? { x: tPos, y: pos, w: tLen, h: len } : { x: pos, y: tPos, w: len, h: tLen });
    }
  });
  return out;
}
