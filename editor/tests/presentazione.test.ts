/** The presentation page of the cloud (07-12-2026): a page outside the React
 *  app. Since 10-12-2026 a Vite entry, only for its typeface. These rules keep it honest: it sends nothing to a third party,
 *  every way in leads to `/login` (`/accedi` until phase D9, 18-12-2026), and every text has its Italian version. */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

const html = readFileSync(join(process.cwd(), "presentazione.html"), "utf8");
const js = readFileSync(join(process.cwd(), "public/presentazione.js"), "utf8");

describe("presentazione.html", () => {
  it("loads nothing from another site", () => {
    // Resources: every `src` and every `href` that is not a link a visitor
    // clicks (`<link>`, …). Those load on their own, and must be local.
    const risorse = [...html.matchAll(/<(?!a\s)[a-z]+\s[^>]*\b(?:src|href)="(?:https?:)?\/\/[^"]+"/g)].map((m) => m[0]);
    expect(risorse).toEqual([]);
    expect(html).not.toMatch(/\bsrc="(?:https?:)?\/\//);
    // Resources that the attribute check above does not see.
    expect(html).not.toMatch(/\bsrcset="[^"]*(?:https?:)?\/\//);
    expect(html).not.toMatch(/url\(\s*['"]?(?:https?:)?\/\//);
    expect(html).not.toMatch(/@import\s+['"]?(?:url\()?\s*['"]?(?:https?:)?\/\//);
    // A link to another site loads nothing until a visitor clicks it: only the
    // source code on GitHub is allowed (17-12-2026).
    const link = [...html.matchAll(/<a\s[^>]*\bhref="((?:https?:)?\/\/[^"]+)"/g)].map((m) => m[1]);
    expect(link.length).toBeGreaterThan(0);
    for (const l of link) expect(l).toMatch(/^https:\/\/github\.com\/soligolab\/clearhmi(\/|$)/);
    expect(js).not.toMatch(/https?:\/\//);
  });

  it("never puts `data-it` on an element with children: the script would erase them", () => {
    const voci = [...html.matchAll(/<([a-z0-9]+)\b[^>]*\bdata-it="[^"]*"[^>]*>([\s\S]*?)<\/\1>/g)];
    expect(voci.length).toBeGreaterThan(10);
    for (const v of voci) expect(v[2]).not.toMatch(/</);
  });

  it("names the product ClearHMI in the title, the logo and the footer (rename of 20-12-2026)", () => {
    expect(html).toContain("<title>ClearHMI</title>");
    expect(html).toContain('src="/branding/clearhmi/logo.svg"');
    const piede = html.slice(html.indexOf("<footer>"), html.indexOf("</footer>"));
    expect(piede).toContain("<span>ClearHMI</span>");
    expect(html).not.toContain("Soligo Web SCADA");
    expect(html).not.toMatch(/\bSWS\b/);
  });

  it("says who offers the service, with the links to the legal texts (17-12-2026)", () => {
    const piede = html.slice(html.indexOf("<footer>"), html.indexOf("</footer>"));
    expect(piede).toContain('data-it="Un progetto di Mauro Soligo (Soligonet)"');
    expect(piede).toContain("Camposampiero (PD)");
    expect(piede).toContain('href="mailto:info@clearhmi.com"');
    expect(piede).toMatch(/<a href="\/privacy" data-it="Privacy">/);
    expect(piede).toMatch(/<a href="\/condizioni" data-it="Condizioni d'uso">/);
    expect(piede).toContain('<span class="solo-en">(in Italian; the Italian text prevails)</span>');
    // The links and the English note sit in one `.link-legali` (18-12-2026).
    const legali = piede.slice(piede.indexOf('<span class="link-legali">'));
    expect(legali).toMatch(/^<span class="link-legali"> · <a href="\/privacy"/);
    expect(legali).toContain('href="/condizioni"');
    expect(legali).toContain('class="solo-en"');
  });

  it("warns under the profiles that the service is in development, with the terms", () => {
    const profili = html.slice(html.indexOf('id="profili"'), html.indexOf('id="licenze"'));
    const avviso = profili.slice(profili.indexOf('id="avviso-sviluppo"'));
    const p = avviso.slice(0, avviso.indexOf("</p>"));
    expect(p).toContain("Il servizio cloud è in fase di sviluppo e test");
    expect(p).toContain("l'account si attiva dopo la nostra approvazione.");
    expect(p).toContain('href="/condizioni"');
    expect(p).toContain('class="solo-en"');
    // The link and its English note go away together (18-12-2026).
    const legali = p.slice(p.indexOf('<span class="link-legali">'));
    expect(legali).toMatch(/^<span class="link-legali"> <a href="\/condizioni"/);
    expect(legali).toContain('class="solo-en"');
    expect(profili).toContain('data-it="Per provarlo nella tua attività di impresa o professionale."');
  });

  it("hides the English note on the legal texts from Italian visitors", () => {
    expect(html).toMatch(/html\[lang="it"\] \.solo-en \{ display: none; \}/);
    // The note itself never has `data-it`: it exists only in English.
    expect(html).not.toMatch(/class="solo-en"[^>]*data-it/);
  });

  it("links the source code and LICENSING.md from the licence section", () => {
    const licenze = html.slice(html.indexOf('id="licenze"'), html.indexOf('class="chiusura"'));
    expect(licenze).toContain('href="https://github.com/soligolab/clearhmi"');
    expect(licenze).toContain('href="https://github.com/soligolab/clearhmi/blob/main/LICENSING.md"');
  });

  it("has no inline script: the server allows only scripts from its own origin", () => {
    const inline = [...html.matchAll(/<script(?![^>]*\bsrc=)[^>]*>[\s\S]*?<\/script>/g)];
    expect(inline).toEqual([]);
    expect(html).toContain('<script src="/presentazione.js"></script>');
  });

  it("sends every login button to /login (decision 16 of 18-12-2026)", () => {
    for (const id of ["accedi", "accedi2", "accedi3"]) {
      expect(html).toMatch(new RegExp(`id="${id}"[^>]*href="/login"|href="/login"[^>]*id="${id}"`));
    }
    expect(html).toContain('href="/login?registrati"');
    expect(html).toContain('<code id="indirizzo">/login</code>');
    // The old address only redirects: the page does not link it any more.
    expect(html).not.toContain("/accedi");
    expect(js).not.toContain("/accedi");
  });

  it("gives every translatable text an Italian version that is not empty", () => {
    const voci = [...html.matchAll(/data-it="([^"]*)"/g)].map((m) => m[1]);
    expect(voci.length).toBeGreaterThan(10);
    expect(voci.every((v) => v.trim().length > 0)).toBe(true);
  });

  it("links the third-party notices from the licence card and from the footer (17-12-2026)", () => {
    const link = /<a [^>]*href="\/THIRD-PARTY-NOTICES\.txt"[^>]*data-it="[^"]+"[^>]*>[^<]+<\/a>/g;
    expect([...html.matchAll(link)].length).toBe(2);
    const carta = html.slice(html.indexOf("E i componenti di terze parti?"));
    expect(carta.slice(0, carta.indexOf("</div>"))).toContain('href="/THIRD-PARTY-NOTICES.txt"');
    const piede = html.slice(html.indexOf("<footer>"), html.indexOf("</footer>"));
    expect(piede).toContain('href="/THIRD-PARTY-NOTICES.txt"');
  });

  it("forwards an old panel QR link (#pair=) to the IDE", () => {
    expect(js).toContain('"#pair="');
    expect(js).toContain('"/login"');
  });

  it("names no price: the paid profiles are «coming soon» (decision of 07-12-2026)", () => {
    expect(html).not.toMatch(/€|\$\s?\d|per month|al mese/);
    expect(html).toContain("Coming soon");
  });

  it("collects no data: «Notify me» and «Contact us» are links that write an email to info@", () => {
    const mail = [...html.matchAll(/href="mailto:([^"?]+)/g)].map((m) => m[1]);
    expect(mail.length).toBeGreaterThanOrEqual(4);
    // Every generic contact goes to info@ (maintainer, 17-12-2026); privacy@ is for privacy only.
    expect(new Set(mail)).toEqual(new Set(["info@clearhmi.com"]));
    expect(html).toContain('href="mailto:info@clearhmi.com?subject=Licenza%20commerciale%20SWS"');
    expect(html).not.toMatch(/<form|<input/);
  });
});

/** Decision of the maintainer, 18-12-2026: a gateway without the legal texts
 *  (`testi_legali` false in `/api/identita/stato`) shows no link to them. The
 *  script runs here on the real page, with a fake `fetch`. */
describe("presentazione.js, the links to the legal texts", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    document.documentElement.innerHTML = "";
  });

  async function apri(risposta: () => Promise<unknown>): Promise<ReturnType<typeof vi.fn>> {
    const corpo = html.slice(html.indexOf("<body"), html.lastIndexOf("</body>"));
    document.body.outerHTML = corpo.replace(/<script[^>]*><\/script>/g, "") + "</body>";
    const chiamata = vi.fn(risposta);
    vi.stubGlobal("fetch", chiamata);
    new Function(js)();
    // Let the promise chain of the script settle.
    for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
    return chiamata;
  }

  const legali = () => [...document.querySelectorAll<HTMLElement>(".link-legali")];
  const json = (corpo: unknown, ok = true) => () => Promise.resolve({ ok, json: () => Promise.resolve(corpo) });

  it("covers both places: the footer and the notice under the profiles", async () => {
    await apri(json({ gestita: true, gateway: true, testi_legali: true }));
    expect(legali()).toHaveLength(2);
    expect(document.querySelector("#chi .link-legali a[href='/privacy']")).not.toBeNull();
    expect(document.querySelector("#avviso-sviluppo .link-legali a[href='/condizioni']")).not.toBeNull();
    for (const n of legali()) expect(n.querySelector(".solo-en")).not.toBeNull();
  });

  it("asks the login state of the gateway, on the same origin", async () => {
    const chiamata = await apri(json({ testi_legali: true }));
    expect(chiamata).toHaveBeenCalledTimes(1);
    expect(chiamata.mock.calls[0][0]).toBe("/api/identita/stato");
  });

  it("keeps the links where the gateway serves the texts", async () => {
    await apri(json({ gestita: true, gateway: true, testi_legali: true }));
    for (const n of legali()) expect(n.hidden).toBe(false);
  });

  it("hides the links and the English note where the gateway has no legal texts", async () => {
    await apri(json({ gestita: true, gateway: true, testi_legali: false }));
    for (const n of legali()) expect(n.hidden).toBe(true);
    // The rest of the footer and of the notice stays.
    expect(document.querySelector("#chi a[href='mailto:info@clearhmi.com']")).not.toBeNull();
    expect((document.querySelector("#chi a[href='mailto:info@clearhmi.com']") as HTMLElement).closest("[hidden]")).toBeNull();
    expect((document.querySelector("#avviso-sviluppo > span") as HTMLElement).hidden).toBe(false);
  });

  it("keeps the links on error, on a non-JSON answer and on an old gateway (fail open)", async () => {
    await apri(() => Promise.reject(new Error("offline")));
    for (const n of legali()) expect(n.hidden).toBe(false);
    await apri(json({ testi_legali: false }, false));
    for (const n of legali()) expect(n.hidden).toBe(false);
    await apri(() => Promise.resolve({ ok: true, json: () => Promise.reject(new SyntaxError("html")) }));
    for (const n of legali()) expect(n.hidden).toBe(false);
    await apri(json({ gestita: true, gateway: true }));
    for (const n of legali()) expect(n.hidden).toBe(false);
  });

  it("keeps the links and runs the rest of the page in a browser without fetch", async () => {
    vi.stubGlobal("fetch", undefined);
    const corpo = html.slice(html.indexOf("<body"), html.lastIndexOf("</body>"));
    document.body.outerHTML = corpo.replace(/<script[^>]*><\/script>/g, "") + "</body>";
    expect(() => new Function(js)()).not.toThrow();
    for (const n of legali()) expect(n.hidden).toBe(false);
    expect(document.getElementById("indirizzo")?.textContent).toBe(location.origin + "/login");
  });
});
