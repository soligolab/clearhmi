// Le tubazioni: dove si aggancia un capo, e che strada fa (15-10-2026, piano
// docs/archive/2026-10-15-tubazioni-bocche-e-stili.md, ramo A).
//
// Gemello di `hmi-core/src/tubazioni.rs`; i casi condivisi sono in
// `tests/fixtures/tubazioni.json`. Prima un capo agganciato andava al centro di
// un lato del riquadro, senza rotazione né specchiatura, e `orthogonal` e
// `diagonal` si disegnavano come una spezzata dritta fra i punti dell'utente.

import type { PortaLib } from "@/symbols/lib/manifest";
import type { PipePoint, SynopticObject } from "@/types";
import { customSymbolPorts, trovaSimboloLib } from "@/symbols/lib/libreria";

export interface Punto { x: number; y: number }

/** Il riquadro con le trasformazioni di `applyTransform`: prima la specchiatura
 *  attorno al centro, poi la rotazione (gradi, orari sullo schermo). */
export interface Riquadro {
  x: number; y: number; w: number; h: number;
  rotation?: number; flip_h?: boolean; flip_v?: boolean;
}

/** Dove sta un capo, e verso dove esce il tubo (`0, 0` per il centro). */
export interface Aggancio { x: number; y: number; dx: number; dy: number }

const DIREZIONE: Record<string, [number, number]> = {
  left: [-1, 0], right: [1, 0], top: [0, -1], bottom: [0, 1],
};

/** Come `tondo` in Rust: le cifre oltre il centesimo sono rumore della trigonometria. */
function tondo(v: number): number {
  const r = Math.round(v * 100) / 100;
  return r === 0 ? 0 : r;
}

function trasforma(r: Riquadro, x0: number, y0: number, dx0: number, dy0: number): Aggancio {
  const cx = r.x + r.w / 2, cy = r.y + r.h / 2;
  let x = x0, y = y0, dx = dx0, dy = dy0;
  if (r.flip_h) { x = 2 * cx - x; dx = -dx; }
  if (r.flip_v) { y = 2 * cy - y; dy = -dy; }
  const a = ((r.rotation ?? 0) * Math.PI) / 180;
  const s = Math.sin(a), c = Math.cos(a);
  const rx = x - cx, ry = y - cy;
  return { x: tondo(cx + rx * c - ry * s), y: tondo(cy + rx * s + ry * c), dx: tondo(dx * c - dy * s), dy: tondo(dx * s + dy * c) };
}

/** Una bocca del simbolo sulla pagina (`preserveAspectRatio="xMidYMid meet"`). */
export function aggancioBocca(viewBox: [number, number], porta: PortaLib, r: Riquadro): Aggancio {
  const [vw, vh] = viewBox;
  const s = Math.min(r.w / vw, r.h / vh);
  const ox = r.x + (r.w - vw * s) / 2;
  const oy = r.y + (r.h - vh * s) / 2;
  const [dx, dy] = DIREZIONE[porta.side] ?? [0, 0];
  return trasforma(r, ox + porta.x * s, oy + porta.y * s, dx, dy);
}

/** Il diametro della bocca sulla pagina, scalato col simbolo. */
export function diametroBocca(viewBox: [number, number], porta: PortaLib, r: Riquadro): number {
  return tondo(porta.d * Math.min(r.w / viewBox[0], r.h / viewBox[1]));
}

/** Uno dei cinque punti del riquadro; `trasformato` = segue rotazione e
 *  specchiatura (sì per i simboli, no per gli altri tipi: vedi il gemello Rust). */
export function aggancioRiquadro(lato: string, r: Riquadro, trasformato: boolean): Aggancio {
  const [x, y] =
    lato === "top" ? [r.x + r.w / 2, r.y] :
    lato === "bottom" ? [r.x + r.w / 2, r.y + r.h] :
    lato === "left" ? [r.x, r.y + r.h / 2] :
    lato === "right" ? [r.x + r.w, r.y + r.h / 2] :
    [r.x + r.w / 2, r.y + r.h / 2];
  const [dx, dy] = DIREZIONE[lato] ?? [0, 0];
  return trasformato ? trasforma(r, x, y, dx, dy) : { x: tondo(x), y: tondo(y), dx, dy };
}

export const TRATTO_DI_USCITA = 16;

/** Una tappa del percorso: un punto, e se il tratto che ci **arriva** va dritto.
 *  È la forma di `PipePoint` vista da qui, senza dipendere dai tipi dell'editor. */
export interface Tappa extends Punto { dritto?: boolean }

/** Un capo del percorso: il punto, e la direzione d'uscita se c'è.
 *  `dritto` vale solo sul capo d'arrivo: l'ultimo tratto va dritto. */
export interface Capo { punto: Punto; dir?: [number, number]; dritto?: boolean }

export function capoDa(a: Aggancio): Capo {
  return { punto: { x: a.x, y: a.y }, dir: a.dx !== 0 || a.dy !== 0 ? [a.dx, a.dy] : undefined };
}

/** Il percorso a 90° (o a 45° con `diagonale`) fra due capi, passando per i
 *  punti intermedi dell'utente. Stessa regola di `instrada` in Rust. */
export function instrada(da: Capo, a: Capo, intermedi: Tappa[], diagonale: boolean): Punto[] {
  const fuori = (c: Capo): Punto => c.dir
    ? { x: c.punto.x + c.dir[0] * TRATTO_DI_USCITA, y: c.punto.y + c.dir[1] * TRATTO_DI_USCITA }
    : c.punto;
  // Il flag sta sulla tappa d'**arrivo** di ogni tratto: «vieni qui dritto».
  const tappe: Tappa[] = [
    { ...fuori(da), dritto: false },
    ...intermedi,
    { ...fuori(a), dritto: !!a.dritto },
  ];
  const out: Punto[] = [da.punto];
  if (da.dir) out.push(tappe[0]);
  let andatura: [boolean, number] | null = da.dir
    ? (da.dir[0] !== 0 ? [true, Math.sign(da.dir[0])] : [false, Math.sign(da.dir[1])])
    : null;
  for (let i = 0; i + 1 < tappe.length; i++) {
    const p = tappe[i], q = tappe[i + 1];
    const ddx = q.x - p.x, ddy = q.y - p.y;
    // Tratto dritto chiesto da chi ha disegnato: nessun gomito, e l'andatura
    // riparte da zero — una diagonale non ha un verso d'asse da ereditare.
    if (q.dritto && (ddx !== 0 || ddy !== 0)) {
      out.push({ x: q.x, y: q.y });
      andatura = null;
      continue;
    }
    if (ddx === 0 || ddy === 0) {
      out.push(q);
      andatura = ddx !== 0 ? [true, Math.sign(ddx)] : [false, Math.sign(ddy)];
      continue;
    }
    if (diagonale) {
      const m = Math.min(Math.abs(ddx), Math.abs(ddy));
      out.push({ x: p.x + m * Math.sign(ddx), y: p.y + m * Math.sign(ddy) }, q);
      andatura = Math.abs(ddx) > Math.abs(ddy) ? [true, Math.sign(ddx)] : [false, Math.sign(ddy)];
      continue;
    }
    let primaOrizzontale = andatura === null
      ? Math.abs(ddx) >= Math.abs(ddy)
      : andatura[0] ? andatura[1] * ddx > 0 : andatura[1] * ddy <= 0;
    // Nell'ultimo tratto non si arriva nel verso d'uscita della bocca: sarebbe
    // un'inversione a U attraverso l'oggetto (vedi il gemello Rust).
    if (i + 1 === tappe.length - 1 && a.dir) {
      const arrivo = primaOrizzontale ? [0, Math.sign(ddy)] : [Math.sign(ddx), 0];
      if (arrivo[0] === a.dir[0] && arrivo[1] === a.dir[1]) primaOrizzontale = !primaOrizzontale;
    }
    out.push(primaOrizzontale ? { x: q.x, y: p.y } : { x: p.x, y: q.y }, q);
    andatura = primaOrizzontale ? [false, Math.sign(ddy)] : [true, Math.sign(ddx)];
  }
  if (a.dir) out.push(a.punto);
  return pulisci(out);
}

function pulisci(punti: Punto[]): Punto[] {
  const out: Punto[] = [];
  for (const p0 of punti) {
    const p = { x: tondo(p0.x), y: tondo(p0.y) };
    const ultimo = out[out.length - 1];
    if (ultimo && ultimo.x === p.x && ultimo.y === p.y) continue;
    if (out.length >= 2) {
      const a = out[out.length - 2], b = out[out.length - 1];
      const allineati = (b.x - a.x) * (p.y - b.y) - (b.y - a.y) * (p.x - b.x) === 0;
      const stessoVerso = (b.x - a.x) * (p.x - b.x) + (b.y - a.y) * (p.y - b.y) > 0;
      if (allineati && stessoVerso) out.pop();
    }
    out.push(p);
  }
  return out;
}

// ── il percorso di un oggetto `pipe` ─────────────────────────────────────────


/** Il riquadro di un oggetto: una `line` aggancia sul suo punto d'origine,
 *  come prima (`computeAnchor` con larghezza e altezza zero). */
function riquadroDi(o: SynopticObject): Riquadro {
  const linea = o.type === "line";
  return {
    x: o.x ?? 0, y: o.y ?? 0,
    w: linea ? 0 : (o.width ?? 80), h: linea ? 0 : (o.height ?? 80),
    rotation: o.rotation, flip_h: o.flip_h, flip_v: o.flip_v,
  };
}

/** Le bocche di un oggetto: i simboli di libreria (anche per alias), quelli
 *  del progetto, and the custom symbols drawn as free SVG with ports (G3). */
export function bocchePer(o: SynopticObject): { viewBox: [number, number]; porte: PortaLib[] } | undefined {
  if (o.type !== "symbol" || !o.symbol_id) return undefined;
  if (o.symbol_id.startsWith("custom:")) return customSymbolPorts(o.symbol_id);
  const sim = trovaSimboloLib(o.symbol_id);
  return sim?.ports?.length ? { viewBox: sim.viewBox, porte: sim.ports } : undefined;
}

/** Dove si aggancia un capo su `o`: la bocca `porta` se il simbolo ce l'ha,
 *  altrimenti uno dei cinque punti del riquadro (un nome sconosciuto = centro). */
export function aggancioSu(o: SynopticObject, porta: string | undefined): Aggancio {
  const b = bocchePer(o);
  const p = b?.porte.find((x) => x.id === porta);
  if (b && p) return aggancioBocca(b.viewBox, p, riquadroDi(o));
  return aggancioRiquadro(porta ?? "center", riquadroDi(o), o.type === "symbol");
}

/** Come il chiamante risolve un oggetto agganciato prima di leggerne il riquadro.
 *
 *  Esiste perché questo file è il gemello puro di `hmi-core/src/tubazioni.rs` e
 *  non sa niente di tag: la risoluzione dei binding sta nel chiamante, che i tag
 *  ce li ha. Senza, il tubo si calcola sulla geometria **scritta nel file**
 *  mentre l'oggetto a cui è agganciato viene disegnato dove dicono i suoi
 *  binding — e il tubo nasce staccato già al primo fotogramma (22-10-2026). */
export type RisolviAncora = (o: SynopticObject) => SynopticObject;

/** I punti da disegnare per un tubo: i capi agganciati risolti sugli oggetti
 *  della pagina e, con `orthogonal`/`diagonal`, il percorso calcolato attraverso
 *  i punti intermedi dell'utente. Con `straight`/`bezier` i punti restano quelli
 *  scritti, coi capi agganciati sostituiti — come prima. */
export function percorsoTubo(
  pipe: SynopticObject,
  objects: SynopticObject[],
  risolvi?: RisolviAncora,
  profondita = 0,
): PipePoint[] {
  const { pts, da, a } = capiTubo(pipe, objects, risolvi, profondita);
  if (pts.length < 2) return pts;
  const ultimoScritto = pts[pts.length - 1];
  const routing = pipe.routing ?? "straight";
  if (routing === "orthogonal" || routing === "diagonal") {
    return instrada(
      da ? capoDa(da) : { punto: pts[0] },
      // Il `dritto` dell'ultimo punto vale anche quando il capo è agganciato a
      // una bocca: dice come arrivarci, non dove.
      { ...(a ? capoDa(a) : { punto: ultimoScritto }), dritto: ultimoScritto.dritto },
      pts.slice(1, -1),
      routing === "diagonal",
    );
  }
  if (da) pts[0] = { x: da.x, y: da.y };
  if (a) pts[pts.length - 1] = { x: a.x, y: a.y };
  return pts;
}

/** The joined ends of a pipe, with their exit direction (`dx`, `dy`): the
 *  same that `percorsoTubo` routes from. `undefined` = a free end. Phase B2
 *  reads it to keep a dragged segment out of the exit segment of a port. */
export function aggancioCapi(
  pipe: SynopticObject,
  objects: SynopticObject[],
  risolvi?: RisolviAncora,
): [Aggancio | undefined, Aggancio | undefined] {
  const { pts, da, a } = capiTubo(pipe, objects, risolvi, 0);
  return pts.length < 2 ? [undefined, undefined] : [da, a];
}

function capiTubo(
  pipe: SynopticObject,
  objects: SynopticObject[],
  risolvi: RisolviAncora | undefined,
  profondita: number,
): { pts: PipePoint[]; da?: Aggancio; a?: Aggancio } {
  const pts = [...(pipe.points ?? [])];
  const trova = (id: string | undefined) => {
    const o = id ? objects.find((x) => x.id === id) : undefined;
    return o && risolvi ? risolvi(o) : o;
  };
  const src = trova(pipe.from_obj_id);
  const dst = trova(pipe.to_obj_id);
  // Due capi agganciati bastano a fare un tubo anche senza punti scritti.
  if (pts.length < 2 && src && dst) pts.splice(0, pts.length, { x: 0, y: 0 }, { x: 0, y: 0 });
  if (pts.length < 2) return { pts };
  // Phase B4: an end on another pipe (`at:0.42`) sits on that pipe's path.
  // The ends on an object first: they tell a branch which side to leave on.
  const sulTubo = (o: SynopticObject | undefined, porta: string | undefined): o is SynopticObject =>
    o?.type === "pipe" && frazioneLungo(porta) !== undefined && profondita < PROFONDITA_MASSIMA;
  let da = src && !sulTubo(src, pipe.from_port) ? aggancioSu(src, pipe.from_port) : undefined;
  let a = dst && !sulTubo(dst, pipe.to_port) ? aggancioSu(dst, pipe.to_port) : undefined;
  const ultimoScritto = pts[pts.length - 1];
  if (sulTubo(src, pipe.from_port)) {
    const verso = pts.length > 2 ? pts[1] : (a ?? ultimoScritto);
    da = aggancioLungo(percorsoTubo(src, objects, risolvi, profondita + 1), frazioneLungo(pipe.from_port)!, verso);
  }
  if (sulTubo(dst, pipe.to_port)) {
    const verso = pts.length > 2 ? pts[pts.length - 2] : (da ?? pts[0]);
    a = aggancioLungo(percorsoTubo(dst, objects, risolvi, profondita + 1), frazioneLungo(pipe.to_port)!, verso);
  }
  return { pts, da, a };
}

// ── Branches: an end on another pipe (phase B4, 02-12-2026) ──────────────────
//
// `from_obj_id`/`to_obj_id` is the other pipe and the port is `at:<t>`, the
// fraction of its length (0 to 1). The end follows that pipe when it moves or
// changes path. Twin: `aggancio_lungo` in `hmi-core/src/tubazioni.rs`, cases in
// `tests/fixtures/pipe-branches.json`.

export const PORTA_LUNGO = "at:";
/** How many pipes a chain of branches may cross: past it, an end stays where
 *  it is written. It also stops a cycle the validator did not see. */
export const PROFONDITA_MASSIMA = 8;

/** The fraction of an `at:<t>` port, held to 0–1; `undefined` for any other port. */
export function frazioneLungo(porta: string | undefined): number | undefined {
  if (!porta?.startsWith(PORTA_LUNGO)) return undefined;
  const t = Number(porta.slice(PORTA_LUNGO.length));
  return Number.isFinite(t) ? Math.min(1, Math.max(0, t)) : undefined;
}

export function portaLungo(t: number): string {
  return `${PORTA_LUNGO}${Math.round(Math.min(1, Math.max(0, t)) * 1000) / 1000}`;
}

/** The point at `t` of the length of `percorso`, and the exit direction:
 *  perpendicular to the segment, towards `verso` (the next point of the
 *  branch). Without `verso`, upwards (or to the right on a vertical segment). */
export function aggancioLungo(percorso: Punto[], t: number, verso?: Punto): Aggancio {
  if (percorso.length === 0) return { x: 0, y: 0, dx: 0, dy: 0 };
  if (percorso.length === 1) return { x: tondo(percorso[0].x), y: tondo(percorso[0].y), dx: 0, dy: 0 };
  const ls: number[] = [];
  for (let i = 1; i < percorso.length; i++) ls.push(Math.hypot(percorso[i].x - percorso[i - 1].x, percorso[i].y - percorso[i - 1].y));
  const totale = ls.reduce((x, y) => x + y, 0);
  let resto = Math.min(1, Math.max(0, t)) * totale;
  let i = 0;
  while (i < ls.length - 1 && resto > ls[i]) { resto -= ls[i]; i++; }
  while (i < ls.length - 1 && ls[i] === 0) i++;
  const p = percorso[i], q = percorso[i + 1];
  const l = ls[i] || 1;
  const f = ls[i] ? Math.min(1, resto / l) : 0;
  const x = p.x + (q.x - p.x) * f, y = p.y + (q.y - p.y) * f;
  let nx = -(q.y - p.y) / l, ny = (q.x - p.x) / l;
  const versoGiusto = verso
    ? (verso.x - x) * nx + (verso.y - y) * ny >= 0
    : !(ny > 0 || (ny === 0 && nx < 0));
  if (!versoGiusto) { nx = -nx; ny = -ny; }
  return { x: tondo(x), y: tondo(y), dx: tondo(nx), dy: tondo(ny) };
}

/** The point of `percorso` nearest to `p`: where, at which fraction, how far. */
export function piuVicinoSulPercorso(percorso: Punto[], p: Punto): { t: number; x: number; y: number; d: number } {
  let best = { t: 0, x: percorso[0]?.x ?? 0, y: percorso[0]?.y ?? 0, d: Infinity };
  const ls: number[] = [];
  for (let i = 1; i < percorso.length; i++) ls.push(Math.hypot(percorso[i].x - percorso[i - 1].x, percorso[i].y - percorso[i - 1].y));
  const totale = ls.reduce((x, y) => x + y, 0) || 1;
  let inizio = 0;
  for (let i = 0; i < ls.length; i++) {
    const a = percorso[i], b = percorso[i + 1];
    const l2 = ls[i] * ls[i];
    const f = l2 ? Math.min(1, Math.max(0, ((p.x - a.x) * (b.x - a.x) + (p.y - a.y) * (b.y - a.y)) / l2)) : 0;
    const q = { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f };
    const d = Math.hypot(p.x - q.x, p.y - q.y);
    if (d < best.d) best = { t: (inizio + f * ls[i]) / totale, x: q.x, y: q.y, d };
    inizio += ls[i];
  }
  return best;
}

/** True when the pipe `id` already depends on `su` through its ends — joining
 *  an end of `su` to `id` would close a cycle. */
export function dipendeDa(id: string, su: string, objects: SynopticObject[], visti = new Set<string>()): boolean {
  if (id === su) return true;
  if (visti.has(id)) return false;
  visti.add(id);
  const o = objects.find((x) => x.id === id);
  if (!o || o.type !== "pipe") return false;
  return [[o.from_obj_id, o.from_port], [o.to_obj_id, o.to_port]].some(([t, porta]) =>
    !!t && frazioneLungo(porta) !== undefined && dipendeDa(t, su, objects, visti));
}

/** The nearest place on another pipe where the end of `escludi` can join, within
 *  `raggio`: phase B4. Pipes that depend on `escludi` are left out (a cycle). */
export function bersaglioSuTubo(
  objects: SynopticObject[],
  escludi: string,
  punto: Punto,
  raggio: number,
): Bersaglio | null {
  let migliore: Bersaglio | null = null;
  let dMigliore = raggio;
  for (const o of objects) {
    if (o.type !== "pipe" || o.id === escludi || dipendeDa(o.id, escludi, objects)) continue;
    const route = percorsoTubo(o, objects);
    if (route.length < 2) continue;
    const v = piuVicinoSulPercorso(route, punto);
    if (v.d <= dMigliore) {
      dMigliore = v.d;
      migliore = { objId: o.id, porta: portaLungo(v.t), x: tondo(v.x), y: tondo(v.y), bocca: false };
    }
  }
  return migliore;
}

/** Un posto dove agganciare un capo: l'oggetto, la bocca (o il lato) e dove sta. */
export interface Bersaglio { objId: string; porta: string; x: number; y: number; bocca: boolean }

const LATI_RIQUADRO = ["top", "right", "bottom", "left", "center"] as const;

/** Tutti i posti d'aggancio della pagina: le bocche dei simboli, e i cinque
 *  punti del riquadro di ogni oggetto che non è un tubo (né `escludi`). */
export function bersagli(objects: SynopticObject[], escludi: string): Bersaglio[] {
  const out: Bersaglio[] = [];
  for (const o of objects) {
    if (o.id === escludi || o.type === "pipe") continue;
    for (const p of bocchePer(o)?.porte ?? []) {
      const a = aggancioSu(o, p.id);
      out.push({ objId: o.id, porta: p.id, x: a.x, y: a.y, bocca: true });
    }
    // A child of a faceplate (`<instance>/<child>`, phase B4 point 4) offers
    // its ports only: the sides of every child would hide the instance's own.
    if (o.id.includes("/")) continue;
    for (const lato of LATI_RIQUADRO) {
      const a = aggancioSu(o, lato);
      out.push({ objId: o.id, porta: lato, x: a.x, y: a.y, bocca: false });
    }
  }
  return out;
}

/** La calamita: il bersaglio più vicino a `punto` entro `raggio`. Una bocca
 *  vince su un lato del riquadro a parità di portata — è quello che si cerca
 *  avvicinando un tubo a una pompa. */
export function calamita(candidati: Bersaglio[], punto: Punto, raggio: number): Bersaglio | null {
  let migliore: Bersaglio | null = null;
  let dMigliore = Infinity;
  for (const b of candidati) {
    const d = Math.hypot(b.x - punto.x, b.y - punto.y) - (b.bocca ? raggio / 2 : 0);
    if (Math.hypot(b.x - punto.x, b.y - punto.y) <= raggio && d < dMigliore) {
      migliore = b;
      dMigliore = d;
    }
  }
  return migliore;
}

/** Il diametro (sulla pagina) della bocca a cui è agganciato ciascun capo, se è
 *  una bocca: serve alle estremità «auto» e allo spessore predefinito. */
export function diametriCapi(
  pipe: SynopticObject,
  objects: SynopticObject[],
  risolvi?: RisolviAncora,
): [number | undefined, number | undefined] {
  const uno = (id: string | undefined, porta: string | undefined) => {
    const grezzo = id ? objects.find((x) => x.id === id) : undefined;
    const o = grezzo && risolvi ? risolvi(grezzo) : grezzo;
    // Phase B4: a branch takes the diameter of the pipe it joins.
    if (o?.type === "pipe" && frazioneLungo(porta) !== undefined) return o.stroke_width;
    const b = o ? bocchePer(o) : undefined;
    const p = b?.porte.find((x) => x.id === porta);
    return o && b && p ? diametroBocca(b.viewBox, p, riquadroDi(o)) : undefined;
  };
  return [uno(pipe.from_obj_id, pipe.from_port), uno(pipe.to_obj_id, pipe.to_port)];
}
