/** L'elenco dei font (18-10-2026): la tabella del browser è la copia della fixture che
 *  legge anche il pannello LVGL (`lvgl_font.rs`), e i nomi scritti a mano si riconducono
 *  all'elenco senza toccare gli oggetti che sono già a posto. */
import { describe, expect, it } from "vitest";
import { readFileSync, existsSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import { ALIAS_FONT, FAMIGLIE, FONT_PREDEFINITA, cssFamiglia, famigliaDi, normalizzaFontOggetti } from "../src/font/famiglie";
import type { SynopticObject } from "../src/types";

const fixture = JSON.parse(readFileSync(resolve(__dirname, "../../tests/fixtures/font.json"), "utf8"));
const BROWSER = resolve(__dirname, "../public/fonts");
const PANNELLO = resolve(__dirname, "../../runtime/crates/hmi-lvgl-viewer/assets/fonts");

/** The licence file that travels next to a font file, from its name. */
function licenzaDi(font: string): string | undefined {
  if (font.startsWith("DejaVu")) return "DejaVu-LICENSE.txt";
  if (font.startsWith("DSEG")) return "DSEG-LICENSE.txt";
  if (font.startsWith("DotGothic16")) return "DotGothic16-OFL.txt";
  if (font.startsWith("NotoEmoji")) return "NotoEmoji-OFL.txt";
  return undefined;
}

describe("elenco dei font", () => {
  it("la tabella del browser è la fixture", () => {
    expect(FAMIGLIE).toEqual(fixture.famiglie);
    expect(ALIAS_FONT).toEqual(fixture.alias);
    expect(FONT_PREDEFINITA).toBe(fixture.predefinita);
  });

  it("ogni file del browser c'è, in woff2 o in ttf", () => {
    for (const f of FAMIGLIE) {
      for (const nome of [f.file.regolare, f.file.grassetto].filter(Boolean)) {
        const presente = [".woff2", ".ttf"].some((est) => existsSync(resolve(BROWSER, `${nome}${est}`)));
        expect(presente, nome as string).toBe(true);
      }
    }
  });

  // 17-12-2026: SIL OFL-1.1, condizione 2 (ogni copia porta la licenza) e 3 (una
  // Modified Version non usa un Reserved Font Name).
  it("ogni font del browser ha accanto la sua licenza", () => {
    const file = readdirSync(BROWSER);
    for (const font of file.filter((n) => /\.(woff2|ttf)$/.test(n))) {
      const licenza = licenzaDi(font);
      expect(licenza, font).toBeDefined();
      expect(file, font).toContain(licenza);
    }
    expect(file).toContain("IBMPlexSans-OFL.txt");
    expect(file).toContain("IBMPlexMono-OFL.txt");
  });

  it("un font con nome riservato è l'originale del pannello, byte per byte", () => {
    const riservati = FAMIGLIE.filter((f) => /with Reserved Font Name/.test(readFileSync(resolve(BROWSER, licenzaDi(f.file.regolare)!), "utf8")));
    expect(riservati.map((f) => f.id)).toEqual(["segmenti7", "segmenti14"]);
    for (const f of riservati) {
      for (const nome of [f.file.regolare, f.file.grassetto].filter(Boolean)) {
        const browser = readFileSync(resolve(BROWSER, `${nome}.ttf`));
        const pannello = readFileSync(resolve(PANNELLO, `${nome}.ttf`));
        expect(browser.equals(pannello), nome as string).toBe(true);
      }
    }
  });

  it("i nomi scritti a mano si riconducono all'elenco", () => {
    expect(famigliaDi("segmenti7")).toBe("segmenti7");
    expect(famigliaDi("monospace")).toBe("mono");
    expect(famigliaDi("system-ui, sans-serif, 'HMI Emoji'")).toBe("sans");
    expect(famigliaDi("Comic Sans MS")).toBeUndefined();
    expect(cssFamiglia("segmenti7")).toBe(`"HMI Segmenti 7", "HMI Sans", "HMI Emoji"`);
    expect(cssFamiglia("Comic Sans MS")).toBe("Comic Sans MS");
    expect(cssFamiglia(undefined)).toBeUndefined();
  });

  it("la normalizzazione cambia solo ciò che va cambiato", () => {
    const a = { id: "a", type: "text", x: 0, y: 0, font_family: "monospace" } as SynopticObject;
    const b = { id: "b", type: "text", x: 0, y: 0, font_family: "mono" } as SynopticObject;
    const c = { id: "c", type: "text", x: 0, y: 0, font_family: "Comic Sans MS" } as SynopticObject;
    const pulite = [b, c];
    expect(normalizzaFontOggetti(pulite)).toBe(pulite);
    const out = normalizzaFontOggetti([a, b, c]);
    expect(out.map((o) => o.font_family)).toEqual(["mono", "mono", "Comic Sans MS"]);
    expect(out[1]).toBe(b);
  });
});
