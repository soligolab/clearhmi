// Dal disegno di una pagina di boot al PNG che il pannello mostrerà (T-72 F4).
//
// Il canvas dell'editor è un `<svg>`; il pannello vuole un PNG. Lo produce il
// **browser**, al salvataggio: né `resvg` (compilato senza il feature text, non
// disegna il testo) né l'istantanea LVGL (fotografa con un altro motore) possono
// fare da esportatore fedele, e su una pagina di boot ammessa solo agli oggetti
// vettoriali statici (`BOOT_TYPES`) il canvas web è esattamente ciò che si vuole.
//
// Un SVG caricato in un `<img>` non può chiedere risorse esterne e non eredita
// le variabili CSS dell'app. Quindi, prima di disegnarlo: ogni `<image href>` si
// incorpora come data URI e ogni `var(--brand-*)` si sostituisce con un valore
// concreto. Le due trasformazioni sono funzioni pure e provate; il resto (monta
// il canvas, disegna, `toBlob`) sta in `rasterizzaPagina` e si verifica a occhio
// confrontando l'anteprima col canvas.

import i18n from "i18next";
import { cssFamiglia } from "@/font/famiglie";
import { createElement } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { SvgCanvas } from "@/canvas/SvgCanvas";
import { getAuthToken, getBaseUrl } from "@/api/client";
import { LinguaContenutiProvider } from "@/i18n/linguaContenuti";
import { resolveMsg } from "@/i18n/projectI18n";
import { useAppStore } from "@/store";
import { oggettiComposti, oggettoSfondoArea } from "@/cornici/modello";
import { blobDi, scaricaImmagine, serveScaricare } from "@/canvas/ImmagineSvg";
import { hrefDaDisegnare } from "@/canvas/immaginiInSospeso";
import type { Cornice, CustomSymbol, FaceplateDef, SynopticObject, SynopticPage, TagState } from "@/types";

/** Tetto del PNG: gemello di `MAX_BOOT_PNG_BYTES` in `hmi-web/src/boot.rs`. */
export const MAX_PNG_BYTES = 5 * 1024 * 1024;

const RE_VAR = /var\(\s*(--brand-[\w-]+)\s*(?:,\s*((?:[^()]|\([^()]*\))*?))?\s*\)/g;

/** Sostituisce ogni `var(--brand-*, fallback)` con un valore concreto: quello
 *  calcolato dall'app se c'è, altrimenti il `fallback` scritto accanto, altrimenti
 *  `transparent`. Le variabili che l'SVG definisce da sé (`--synoptic-text`) non
 *  si toccano: dentro un `<img>` funzionano. */
export function sostituisciVarBrand(svg: string, valoreDi: (nome: string) => string | undefined): string {
  return svg.replace(RE_VAR, (_m, nome: string, fallback: string | undefined) => {
    const v = valoreDi(nome)?.trim();
    if (v) return v;
    const f = fallback?.trim();
    return f ? f : "transparent";
  });
}

const RE_IMG_HREF = /(<image\b[^>]*?\s(?:xlink:)?href=)(["'])(.*?)\2/g;

/** Incorpora ogni `<image href="…">` come data URI. `leggi` restituisce il data
 *  URI di un href, o `null` se non si può (l'immagine resta com'è: nel PNG non
 *  comparirà, ma non si perde il resto). Quelli già `data:` si saltano. */
export async function incorporaImmagini(svg: string, leggi: (href: string) => Promise<string | null>): Promise<string> {
  const trovati = new Set<string>();
  for (const m of svg.matchAll(RE_IMG_HREF)) {
    const href = m[3].replace(/&amp;/g, "&");
    if (!href.startsWith("data:")) trovati.add(href);
  }
  const risolti = new Map<string, string>();
  await Promise.all([...trovati].map(async (href) => {
    try {
      const d = await leggi(href);
      if (d) risolti.set(href, d);
    } catch { /* si lascia l'href originale */ }
  }));
  return svg.replace(RE_IMG_HREF, (tutto, testa: string, q: string, href: string) => {
    const d = risolti.get(href.replace(/&amp;/g, "&"));
    return d ? `${testa}${q}${d}${q}` : tutto;
  });
}

/** Toglie dall'SVG ciò che **macchia il canvas** (`toBlob` risponde «Tainted canvases may
 *  not be exported»): un `<foreignObject>` (HTML dentro l'SVG) e un `<image>` che punta
 *  fuori dal documento. Non si possono disegnare comunque — quello che resta è un PNG
 *  senza quegli oggetti, e ogni cosa tolta è un avviso: meglio un PNG incompleto e
 *  detto che nessun PNG con un errore che non spiega niente. */
export function neutralizzaNonStatico(
  svg: string,
  opzioni: {
    /** Tieni i `<foreignObject>`: si disegnano, se l'SVG arriva come `data:` (10-11-2026). */
    tieniHtml?: boolean;
    /** Al posto di ogni `<foreignObject>` tolto, il suo segnaposto (x, y, w, h). */
    segnaposto?: (x: number, y: number, w: number, h: number) => string;
  } = {},
): { svg: string; avvisi: string[] } {
  const avvisi: string[] = [];
  let fuori = 0;
  let out = opzioni.tieniHtml ? svg : svg.replace(/<foreignObject\b[\s\S]*?<\/foreignObject>/g, (tag) => {
    fuori += 1;
    if (!opzioni.segnaposto) return "";
    const n = (a: string) => Number(new RegExp(`\\s${a}="([-\\d.]+)"`).exec(tag.slice(0, tag.indexOf(">")))?.[1] ?? 0);
    return opzioni.segnaposto(n("x"), n("y"), n("width"), n("height"));
  });
  if (fuori > 0 && !opzioni.segnaposto) avvisi.push(i18n.t("boot.warnForeignObject", { n: fuori }));
  let esterne = 0;
  out = out.replace(/<image\b[^>]*>(?:\s*<\/image>)?/g, (tag) => {
    const m = tag.match(/\s(?:xlink:)?href=(["'])(.*?)\1/);
    if (m && !m[2].startsWith("data:")) { esterne += 1; return ""; }
    return tag;
  });
  if (esterne > 0) avvisi.push(i18n.t("boot.warnExternalImage", { n: esterne }));
  return { svg: out, avvisi };
}

/** Le righe in cui un testo va a capo dentro `larghezza`, come farebbe il browser con
 *  `white-space: pre-wrap` e `word-break: break-word`: gli a-capo scritti a mano
 *  restano, le parole si mandano a capo, una parola più larga della riga si spezza. */
export function righeDiTesto(testo: string, larghezza: number, misura: (t: string) => number): string[] {
  const out: string[] = [];
  for (const paragrafo of testo.split("\n")) {
    if (paragrafo === "") { out.push(""); continue; }
    let riga = "";
    for (const parola of paragrafo.split(" ")) {
      const candidata = riga ? `${riga} ${parola}` : parola;
      if (misura(candidata) <= larghezza) { riga = candidata; continue; }
      if (riga) out.push(riga);
      if (misura(parola) <= larghezza) { riga = parola; continue; }
      let pezzo = "";
      for (const c of parola) {
        if (pezzo && misura(pezzo + c) > larghezza) { out.push(pezzo); pezzo = c; } else pezzo += c;
      }
      riga = pezzo;
    }
    out.push(riga);
  }
  return out;
}

/** Sostituisce ogni testo con `text_wrap` — che il canvas disegna in un `<foreignObject>`, e
 *  un `<foreignObject>` macchia il canvas del PNG — con un oggetto `text` per riga, già
 *  mandato a capo qui con lo stesso metro (`misura`) del browser. Lavora su una **copia** della
 *  pagina: quella salvata non cambia. Lo sfondo (`bg_color`) diventa un rettangolo dietro. */
export function spezzaTestiACapo(
  page: SynopticPage,
  misura: (font: string, testo: string) => number,
  risolvi: (testo: string) => string = (t) => t,
): SynopticPage {
  const objects: SynopticObject[] = [];
  for (const o of page.objects) {
    if (o.type !== "text" || !o.text_wrap) { objects.push(o); continue; }
    const size = o.font_size ?? 14;
    const font = `${o.font_style === "italic" ? "italic" : "normal"} ${o.font_weight ?? "normal"} ${size}px ${cssFamiglia(o.font_family) ?? FONT_PREDEFINITO}`;
    const bw = o.width ?? 160;
    const bh = o.height ?? 60;
    const passo = (o.line_height ?? 1.25) * size;
    const righe = righeDiTesto(risolvi(o.text ?? "Testo"), bw, (t) => misura(font, t));
    const totale = righe.length * passo;
    const valign = o.text_valign ?? "top";
    const y0 = valign === "middle" ? o.y + (bh - totale) / 2 : valign === "bottom" ? o.y + bh - totale : o.y;
    const anchor = o.text_anchor ?? "start";
    const x = anchor === "middle" ? o.x + bw / 2 : anchor === "end" ? o.x + bw : o.x;
    if (o.bg_color) {
      objects.push({ id: `${o.id}_sfondo`, type: "rect", x: o.x, y: o.y, width: bw, height: bh, fill: o.bg_color });
    }
    righe.forEach((riga, i) => {
      objects.push({
        ...o, id: `${o.id}_r${i}`, text: riga, text_wrap: false, tag: undefined,
        x, y: y0 + i * passo + (passo - size) / 2 + size * 0.8,
        width: undefined, height: undefined, bg_color: undefined, bg_image: undefined,
      });
    });
  }
  return { ...page, objects };
}

/** Un blob come data URI. Lo stesso pezzo per tutti i rami di
 *  `immagineComeDataUri`: prima stava dentro il solo ramo `/api/`. */
function blobComeDataUri(blob: Blob): Promise<string> {
  return new Promise<string>((ok, ko) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result));
    r.onerror = () => ko(r.error);
    r.readAsDataURL(blob);
  });
}

/** **Ogni immagine che il browser ha potuto disegnare finisce nel PNG**
 *  (26-10-2026). Tre rami, e il quarto dice di no:
 *
 *  - `/api/…` — immagine del progetto: serve la sessione dell'IDE;
 *  - `blob:…` — l'ha già scaricata `ImmagineSvg` nel cloud. È lo stesso URL
 *    che il browser sta disegnando in quel momento: rileggerlo non costa rete;
 *  - `/images/…` e ogni altro percorso della stessa origine — il catalogo
 *    delle icone. Mancavano dal PNG **anche in locale**, perché non iniziano
 *    con `/api/`;
 *  - `http(s)://` di un altro sito → `null`, come prima. È una scelta, non una
 *    dimenticanza: portare dentro la roba di un altro sito non è compito
 *    nostro, e dall'SVG sarebbe comunque bloccata.
 *
 *  Il difetto che chiude: dal 25-10-2026 nel cloud `ImmagineSvg` disegna
 *  `blob:`, e un `blob:` non iniziava con `/api/` — quindi **nessuna**
 *  immagine del progetto arrivava nel PNG di boot, e `neutralizzaNonStatico`
 *  la toglieva chiamandola «esterna». */
export async function immagineComeDataUri(href: string): Promise<string | null> {
  if (/^https?:\/\//i.test(href)) return null;
  if (href.startsWith("data:")) return href;
  // Un `blob:` che abbiamo creato noi si rilegge **dalla memoria**, non dalla
  // rete (27-10-2026): la Content Security Policy del runtime non ha `blob:`
  // in `connect-src`, quindi `fetch("blob:…")` viene rifiutato dal browser e
  // l'immagine spariva dal PNG con l'avviso «indirizzo esterno». Il browser la
  // disegnava, perché disegnare passa da `img-src`; rileggerla no.
  const corpo = blobDi(href);
  if (corpo) return await blobComeDataUri(corpo);
  if (href.startsWith("/api/")) {
    const headers = new Headers();
    const tok = getAuthToken();
    // `no-auth` non è un gettone: è il segnaposto di un progetto senza utenti,
    // e mandarlo come `Bearer` fa rispondere 401. `scaricaImmagine` lo saltava
    // già; qui no, e le due funzioni scaricano la stessa immagine.
    if (tok && tok !== "no-auth") headers.set("Authorization", `Bearer ${tok}`);
    const res = await fetch(`${getBaseUrl()}${href}`, { headers });
    if (!res.ok) return null;
    return await blobComeDataUri(await res.blob());
  }
  // Percorsi della stessa origine: nessuna credenziale, è l'URL che il browser
  // ha già usato lui. Un `blob:` arriva qui solo se non è nostro — e allora la
  // CSP lo fermerà, e si rinuncia invece di piantarsi.
  if (!href.startsWith("blob:") && !href.startsWith("/")) return null;
  try {
    const res = await fetch(href);
    if (!res.ok) return null;
    return await blobComeDataUri(await res.blob());
  } catch {
    return null;
  }
}

/** Il font del testo che non ne dichiara uno. È lo stesso stack del resto dell'IDE;
 *  il PNG usa comunque i font **della macchina che lo produce**. */
const FONT_PREDEFINITO = "system-ui, -apple-system, 'Segoe UI', Roboto, 'Noto Sans', 'DejaVu Sans', Arial, sans-serif";

const attendi = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/** Disegna la pagina in un contenitore staccato e ne restituisce il markup SVG,
 *  con larghezza e altezza fissate alle misure della pagina. Con una `cornice`
 *  (la miniatura del progetto, 29-10-2026) la pagina si disegna dentro la sua
 *  cornice, composta come la compone il runtime. */
async function svgDellaPagina(
  page: SynopticPage, customSymbols: CustomSymbol[], cornice?: Cornice, valori?: Record<string, TagState>,
  faceplates?: FaceplateDef[],
): Promise<string> {
  // La lingua dei contenuti è quella **predefinita del progetto**, non quella che chi salva sta
  // guardando: un'immagine di boot non deve cambiare a seconda di chi preme «Salva».
  const tabella = useAppStore.getState().project?.languages;
  const lingua = { lang: tabella?.default ?? "", table: tabella };
  const w = cornice?.larghezza ?? page.width ?? 1280;
  const h = cornice?.altezza ?? page.height ?? 800;
  const progetto = useAppStore.getState().project?.meta?.name ?? "";
  const objects = cornice
    ? [...oggettiComposti(cornice, { paginaNome: page.name, paginaId: page.id, progettoNome: progetto }), ...page.objects]
    : page.objects;
  // **Le immagini pronte prima di montare** (26-10-2026). Nel cloud
  // `ImmagineSvg` non disegna l'href: scarica con la sessione e disegna un
  // `blob:`. Se quel giro non e' finito entro i 60 ms di attesa qui sotto, il
  // canvas non disegna niente e l'immagine manca dal PNG **senza avviso** —
  // la variante peggiore del difetto, perche' non lascia traccia. Scaricarle
  // prima costa un'attesa sola e toglie la corsa: `scaricaImmagine` tiene una
  // cache per URL, quindi il montaggio trova il blob gia' pronto.
  await Promise.all(
    [...objects.map((o) => o.bg_image ?? o.src), page.sfondo_immagine]
      // Lo stesso href che disegnerà `ImmagineSvg`: la foto in sospeso o
      // l'URL con la sua versione (10-11-2026).
      .map((h) => (h ? hrefDaDisegnare(h) : h))
      .filter(serveScaricare)
      .map((href) => scaricaImmagine(href)),
  );
  const host = document.createElement("div");
  host.style.cssText = `position:fixed;left:-100000px;top:0;width:${w}px;height:${h}px;overflow:hidden;pointer-events:none`;
  document.body.appendChild(host);
  const root = createRoot(host);
  try {
    // Modalità viewer (nessun `onMove`), fissa 1:1, effetti spenti: è una foto ferma.
    flushSync(() => root.render(createElement(LinguaContenutiProvider, { value: lingua },
      createElement(SvgCanvas, {
        objects,
        // I valori che l'IDE ha in mano (la miniatura): senza, un indicatore
        // mostra il nome del suo tag al posto del numero.
        ...(valori ? { tagValues: valori } : {}),
        // Le istanze di faceplate (la foto dell'assistente, 10-11-2026): senza
        // le definizioni si disegnano vuote.
        ...(faceplates ? { faceplates } : {}),
        background: page.background,
        customSymbols,
        pageWidth: w,
        pageHeight: h,
        sizeMode: "fixed",
        pageId: page.id,
        // Lo sfondo della pagina, con **lo stesso oggetto** che usa l'editor
        // (26-10-2026): nessuna cornice sul boot, quindi copre tutta la
        // pagina. Il PNG nasceva senza, perche' questa prop non si passava —
        // il campo c'era gia' nel modello e il canvas lo sapeva gia'
        // disegnare.
        sfondoArea: oggettoSfondoArea(page, cornice),
      }))));
    // Un giro perché gli effetti di montaggio (font, immagini) si assestino.
    await attendi(60);
    const svg = host.querySelector("svg");
    if (!svg) throw new Error("il canvas non ha prodotto un <svg>");
    const clone = svg.cloneNode(true) as SVGSVGElement;
    clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
    clone.setAttribute("xmlns:xlink", "http://www.w3.org/1999/xlink");
    clone.setAttribute("width", String(w));
    clone.setAttribute("height", String(h));
    // Un SVG staccato dal documento non eredita il font dell'app: senza questo il
    // testo che non dichiara un font esce in serif.
    clone.setAttribute("font-family", FONT_PREDEFINITO);
    clone.setAttribute("viewBox", `0 0 ${w} ${h}`);
    return new XMLSerializer().serializeToString(clone);
  } finally {
    root.unmount();
    host.remove();
  }
}

/** Il PNG di una pagina di boot, alle sue misure, a 1 pixel per unità, e gli **avvisi** su ciò
 *  che nel PNG non c'è (oggetti che non si possono disegnare senza macchiare il canvas).
 *
 *  Le `opzioni` servono alla miniatura del progetto (29-10-2026): `larghezza` la
 *  rimpicciolisce mantenendo le proporzioni, `cornice` disegna la pagina dentro
 *  la sua cornice. */
export async function rasterizzaPagina(
  paginaOriginale: SynopticPage,
  customSymbols: CustomSymbol[] = [],
  opzioni: { larghezza?: number; cornice?: Cornice; valori?: Record<string, TagState>; faceplates?: FaceplateDef[] } = {},
): Promise<{ png: Blob; avvisi: string[] }> {
  const w = opzioni.cornice?.larghezza ?? paginaOriginale.width ?? 1280;
  const h = opzioni.cornice?.altezza ?? paginaOriginale.height ?? 800;
  const page = spezzaTestiACapo(
    paginaOriginale,
    (font, testo) => { const c = document.createElement("canvas").getContext("2d"); if (!c) return testo.length * 8; c.font = font; return c.measureText(testo).width; },
    (t) => { const tab = useAppStore.getState().project?.languages; return resolveMsg(t, tab?.default ?? "", tab); },
  );
  let svg = await svgDellaPagina(page, customSymbols, opzioni.cornice, opzioni.valori, opzioni.faceplates);
  const stile = getComputedStyle(document.documentElement);
  svg = sostituisciVarBrand(svg, (n) => stile.getPropertyValue(n));
  svg = await incorporaImmagini(svg, immagineComeDataUri);
  // Prima con l'HTML dentro (10-11-2026): i widget fatti in HTML — `data_log`,
  // `alarm_bell`, selettori, slider — sono `<foreignObject>`, e un SVG caricato
  // come `data:` li disegna **senza macchiare il canvas** (Chromium e Firefox;
  // come `blob:` invece sì, ed è per questo che fino a oggi si toglievano e la
  // foto dell'assistente usciva coi buchi). Se il browser macchia lo stesso
  // (Safari), al loro posto va un segnaposto col nome del tipo, e lo si dice.
  const conHtml = neutralizzaNonStatico(svg, { tieniHtml: true });
  try {
    return { png: await disegnaSvg(conHtml.svg, w, h, page.background, opzioni.larghezza), avvisi: conHtml.avvisi };
  } catch (e) {
    if ((e as Error)?.name !== "SecurityError") throw e;
  }
  const oggetti = [...(opzioni.cornice ? oggettiComposti(opzioni.cornice, { paginaNome: page.name, paginaId: page.id, progettoNome: "" }) : []), ...page.objects];
  const tipi: string[] = [];
  const pulito = neutralizzaNonStatico(svg, {
    segnaposto: (x, y, sw, sh) => {
      // Il widget che contiene il riquadro: alcuni mettono l'HTML un po'
      // dentro il loro bordo (il `data_log` sotto il titolo). Il più piccolo vince.
      const dentro = oggetti.filter((v) => x >= v.x - 1 && y >= v.y - 1
        && x < v.x + (v.width ?? 0) + 1 && y < v.y + (v.height ?? 0) + 1);
      const o = dentro.sort((a, b) => (a.width ?? 0) * (a.height ?? 0) - (b.width ?? 0) * (b.height ?? 0))[0];
      const tipo = o?.type ?? "html";
      tipi.push(tipo);
      return segnapostoHtml(x, y, sw, sh, tipo);
    },
  });
  if (tipi.length > 0) pulito.avvisi.unshift(i18n.t("boot.warnHtmlSegnaposto", { n: tipi.length, tipi: [...new Set(tipi)].join(", ") }));
  return { png: await disegnaSvg(pulito.svg, w, h, page.background, opzioni.larghezza), avvisi: pulito.avvisi };
}

/** Un riquadro tratteggiato col nome del tipo, dove un widget in HTML non si
 *  può disegnare: chi guarda la foto sa che lì c'è qualcosa, e cosa. */
export function segnapostoHtml(x: number, y: number, w: number, h: number, tipo: string): string {
  const t = tipo.replace(/[<>&"]/g, "");
  return `<g><rect x="${x}" y="${y}" width="${w}" height="${h}" fill="#1e293b" fill-opacity="0.6" stroke="#64748b" stroke-dasharray="6 4"/>`
    + `<text x="${x + w / 2}" y="${y + h / 2 + 4}" fill="#cbd5e1" font-size="12" text-anchor="middle">${t}</text></g>`;
}

/** L'SVG sul canvas, e il PNG. Lancia `SecurityError` se il browser ha macchiato il canvas. */
async function disegnaSvg(svg: string, w: number, h: number, sfondo: string | undefined, larghezza?: number): Promise<Blob> {
  const url = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  const img = new Image();
  img.decoding = "sync";
  // Un tetto di tempo: un SVG che il browser non carica né rifiuta lascerebbe
  // «Salva» in sospeso per sempre.
  await new Promise<void>((ok, ko) => {
    const timer = setTimeout(() => ko(new Error("il browser non ha caricato l'SVG della pagina entro 15 secondi")), 15_000);
    img.onload = () => { clearTimeout(timer); ok(); };
    img.onerror = () => { clearTimeout(timer); ko(new Error("il browser non ha caricato l'SVG della pagina")); };
    img.src = url;
  });
  const canvas = document.createElement("canvas");
  const scala = larghezza && larghezza < w ? larghezza / w : 1;
  const cw = Math.max(1, Math.round(w * scala));
  const ch = Math.max(1, Math.round(h * scala));
  canvas.width = cw;
  canvas.height = ch;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("canvas 2D non disponibile");
  // Il foglio: lo sfondo della pagina, sotto l'SVG (un `background` sul
  // `<svg>` radice non è affidabile fra i browser).
  ctx.fillStyle = sfondo || "#0f172a";
  ctx.fillRect(0, 0, cw, ch);
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, 0, 0, cw, ch);
  // `toBlob` su un canvas macchiato lancia subito (SecurityError): esce
  // da qui e il chiamante ripiega sui segnaposto.
  return await new Promise<Blob>((ok, ko) =>
    canvas.toBlob((b) => (b ? ok(b) : ko(new Error("toBlob non ha prodotto il PNG"))), "image/png"));
}
