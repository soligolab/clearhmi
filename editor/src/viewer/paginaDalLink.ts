// The page of a link: `#pagina=<id>` (phase L3 of the remote link, 18-12-2026,
// plan `2026-12-17-link-remoto-al-sinottico`).
//
// The link of the cloud, `/open/<panel>#pagina=<id>`, and the panel's own
// address, `https://<panel>:7443/#pagina=<id>`, open the viewer on that page.
// The fragment never reaches a server: the browser keeps it through the
// redirects (the 303 of the ticket has no fragment in its `Location`), and
// the viewer reads it here.
//
// - The value is a page `id`; if no page has it, the raw page `name`.
// - The page of the link wins over the phone pages (`RuntimeView`), once:
//   after a navigation the viewer works as always.
// - A page that is not there: the home page, and a short notice.

/** The name of the value in the fragment. */
const PARAMETRO = "pagina";

/** The value of `pagina=` in a fragment (`#pagina=abc`, also among other
 *  `&`-separated values), or `null`. */
export function valoreDelLink(hash: string): string | null {
  const testo = hash.startsWith("#") ? hash.slice(1) : hash;
  for (const parte of testo.split("&")) {
    const i = parte.indexOf("=");
    if (i < 0 || parte.slice(0, i) !== PARAMETRO) continue;
    const grezzo = parte.slice(i + 1);
    let valore = grezzo;
    try { valore = decodeURIComponent(grezzo); } catch { /* a broken escape: as written */ }
    return valore.trim() ? valore : null;
  }
  return null;
}

/** The fragment to put on the address of the screen: only `#pagina=…`, built
 *  again, never the rest of what the link carried. */
export function frammentoDelLink(hash: string): string {
  return frammentoPerPagina(valoreDelLink(hash));
}

/** The fragment of a link that opens a page (phase L4, «Copy link»):
 *  `#pagina=<id>`, or `""` without a page. `valoreDelLink` reads it back. */
export function frammentoPerPagina(id: string | null | undefined): string {
  return id && id.trim() ? `#${PARAMETRO}=${encodeURIComponent(id)}` : "";
}

/** The panel of a link `/open/<panel>`, or `null` for any other path. The
 *  gateway sends the old `/apri/<panel>` there with a 308 (decision 15 of
 *  18-12-2026, phase D8); the page still knows it, should it land there. */
export function pannelloDelLink(percorso: string): string | null {
  const m = /^\/(?:open|apri)\/([^/]+)\/?$/.exec(percorso);
  if (!m) return null;
  try { return decodeURIComponent(m[1]); } catch { return null; }
}

/** The page the value names: by `id`, then by the raw `name`. */
export function paginaDelLink(
  pagine: readonly { id: string; name: string }[],
  valore: string,
): string | null {
  return pagine.find((p) => p.id === valore)?.id
    ?? pagine.find((p) => p.name === valore)?.id
    ?? null;
}

/** What the first load of the viewer does with the link. */
export type SceltaDelLink = { id: string } | { mancante: string } | null;

let consumato = false;
let forzata: string | null = null;

/** The page of the link of this page load, once: `null` without a link or
 *  after the first call. `{ mancante }` when no page matches. */
export function scegliPaginaDelLink(
  pagine: readonly { id: string; name: string }[],
  hash: string = typeof window !== "undefined" ? window.location.hash : "",
): SceltaDelLink {
  if (consumato) return null;
  const valore = valoreDelLink(hash);
  if (!valore) return null;
  consumato = true;
  const id = paginaDelLink(pagine, valore);
  if (!id) return { mancante: valore };
  forzata = id;
  return { id };
}

/** True while the viewer is still on the page of the link: then the phone
 *  pages do not take its place. The first other page ends it. */
export function vinceIlLink(paginaAperta: string | null | undefined): boolean {
  if (forzata === null) return false;
  if (paginaAperta === forzata) return true;
  forzata = null;
  return false;
}

/** For the tests: a new page load. */
export function _azzeraLink(): void {
  consumato = false;
  forzata = null;
}
