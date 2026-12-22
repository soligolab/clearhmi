/** The groups of the platform console (07-12-2026). */
import { describe, expect, it } from "vitest";
import { GRUPPI, gruppiVisibili, schedaDaHash, schedeVisibiliConsole } from "../src/console/schedeConsole";

describe("schedeConsole", () => {
  it("lists every section once, and Resources first", () => {
    const tutte = GRUPPI.flatMap((g) => g.schede);
    expect(new Set(tutte).size).toBe(tutte.length);
    expect(tutte).toHaveLength(8);
    expect(tutte[0]).toBe("risorse");
  });

  it("shows a company administrator only the sections of a company", () => {
    expect(schedeVisibiliConsole(false, true)).toEqual(["risorse", "aziende", "persone", "marchi"]);
  });

  it("shows the platform everything on the gateway", () => {
    expect(schedeVisibiliConsole(true, true)).toHaveLength(8);
  });

  it("hides the panels and the AI prices outside the gateway", () => {
    const v = schedeVisibiliConsole(true, false);
    expect(v).not.toContain("pannelli");
    expect(v).not.toContain("prezzi-ia");
    expect(v).toContain("installazione");
  });

  it("drops a group left with no section", () => {
    const g = gruppiVisibili(schedeVisibiliConsole(false, false));
    expect(g.map((x) => x.gruppo)).toEqual([null, "organizzazione"]);
  });

  it("reads the section from the address, only if it can be seen", () => {
    const v = schedeVisibiliConsole(false, true);
    expect(schedaDaHash("#persone", v)).toBe("persone");
    expect(schedaDaHash("persone", v)).toBe("persone");
    expect(schedaDaHash("#posta", v)).toBeNull();
    expect(schedaDaHash("#niente", v)).toBeNull();
    expect(schedaDaHash("", v)).toBeNull();
  });
});
