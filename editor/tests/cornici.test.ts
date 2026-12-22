/** Cornici di pagina (15-10-2026): la composizione dell'editor è quella del
 *  runtime (`hmi-web/src/cornici.rs`), sulla stessa fixture. */
import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { corniceAPagina, corniceDellaPagina, oggettiComposti, paginaACornice } from "../src/cornici/modello";
import type { Cornice, SynopticObject, SynopticPage } from "../src/types";
import { anchorEdges, edgesTouched, freeArea, freeAreaOfPage, reanchor, type Area } from "../src/cornici/areaAnchor";

const fx = JSON.parse(readFileSync(resolve(__dirname, "../../tests/fixtures/cornici.json"), "utf8")) as {
  progetto: string; cornice: Cornice; pagina: SynopticPage; atteso: Record<string, unknown>[];
};

describe("cornici — la stessa composizione del runtime", () => {
  it("oggetti composti: ordine, id, segnaposti, capi agganciati", () => {
    const out = oggettiComposti(fx.cornice, { paginaNome: fx.pagina.name, paginaId: fx.pagina.id, progettoNome: fx.progetto });
    expect(out.map((o) => o.id)).toEqual(fx.atteso.map((a) => a.id));
    fx.atteso.forEach((a, i) => expect(out[i]).toMatchObject(a));
  });
  it("una cornice fa il giro pagina dello store → file senza perdere niente", () => {
    expect(paginaACornice(corniceAPagina(fx.cornice))).toEqual(fx.cornice);
  });
  it("i tre stati della cornice di una pagina", () => {
    const p = (cornice?: string | null): SynopticPage => ({ id: "p", name: "P", objects: [], ...(cornice !== undefined ? { cornice } : {}) });
    expect(corniceDellaPagina(p(), "base")).toBe("base");
    expect(corniceDellaPagina(p(), undefined)).toBe(null);
    expect(corniceDellaPagina(p(null), "base")).toBe(null);
    expect(corniceDellaPagina(p("altra"), "base")).toBe("altra");
    expect(corniceDellaPagina({ ...p("altra"), kind: "boot" }, "base")).toBe(null);
  });
});

describe("area_anchor — the editor moves the objects when the frame changes", () => {
  const cases = (fx as unknown as { reanchor: { cases: {
    name: string; before: Area; after: Area; object: SynopticObject; expected: Record<string, unknown>;
  }[] } }).reanchor.cases;
  for (const c of cases) {
    it(c.name, () => {
      const [out] = reanchor([c.object], c.before, c.after);
      expect(out).toMatchObject(c.expected);
      expect(out.id).toBe(c.object.id);
    });
  }
  it("the free area is the twin of area_libera", () => {
    expect(freeArea(fx.cornice)).toEqual({ x: 0, y: 56, w: 1280, h: 684 });
    expect(freeAreaOfPage(corniceAPagina(fx.cornice))).toEqual({ x: 0, y: 56, w: 1280, h: 684 });
  });
  it("invalid and duplicate edges are ignored; an empty list is the default", () => {
    expect(anchorEdges({ area_anchor: ["right", "nope" as never, "right", "top"] })).toEqual(["top", "right"]);
    expect(anchorEdges({ area_anchor: [] })).toEqual(["top", "left"]);
    expect(anchorEdges({})).toEqual(["top", "left"]);
  });
  it("the magnet finds the edges that the box touches", () => {
    const area = { x: 0, y: 56, w: 1280, h: 684 };
    expect(edgesTouched({ x: 1080, y: 660, width: 200, height: 80 }, area)).toEqual(["bottom", "right"]);
    expect(edgesTouched({ x: 100, y: 100, width: 200, height: 80 }, area)).toEqual([]);
  });
});
