import { describe, expect, it } from "vitest";
import i18n from "@/i18n";
import { fraseDopoSalvataggio, type StatoDopoSalvataggio } from "./dopoSalvataggio";

const t = i18n.t.bind(i18n);
const base: StatoDopoSalvataggio = { remoteConnected: true, deployOnSave: true, esito: null, errore: null };

describe("the save bar after a Save, with a panel (collaudo of the dev.52, 18-12-2026)", () => {
  it("without a panel the changes apply now; with the deploy on save off, it says to use Deploy", () => {
    expect(fraseDopoSalvataggio({ ...base, remoteConnected: false }, t))
      .toEqual({ testo: t("cfgUi.savedNextApplied"), avviso: false, deploy: false });
    expect(fraseDopoSalvataggio({ ...base, deployOnSave: false }, t).testo).toBe(t("cfgUi.savedNextDeploy"));
  });

  it("says the changes are on the panel only when the deploy went", () => {
    expect(fraseDopoSalvataggio({ ...base, esito: "in-corso" }, t).testo).toBe(t("cfgUi.savedNextSending"));
    expect(fraseDopoSalvataggio({ ...base, esito: "ok" }, t)).toEqual({ testo: t("cfgUi.savedNextOnPanel"), avviso: false, deploy: false });
    for (const esito of [null, "fermo"] as const) {
      const f = fraseDopoSalvataggio({ ...base, esito }, t);
      expect(f.testo).toBe(t("cfgUi.savedNextDeploy"));
      expect(f.testo).not.toBe(t("cfgUi.savedNextOnPanel"));
    }
  });

  it("a refused deploy is a warning with the reason and the Deploy button, never «they apply now»", () => {
    const f = fraseDopoSalvataggio({ ...base, esito: "errore", errore: "Usa «Deploy con riavvio»" }, t);
    expect(f.avviso).toBe(true);
    expect(f.deploy).toBe(true);
    expect(f.testo).toContain("Usa «Deploy con riavvio»");
    expect(f.testo).not.toContain(t("cfgUi.savedNextApplied"));
    expect(fraseDopoSalvataggio({ ...base, esito: "errore" }, t).testo).toBe(t("cfgUi.savedNextRefusedNoReason"));
  });

  it("a reason with its own full stop does not end with «..»", () => {
    const f = fraseDopoSalvataggio(
      { ...base, esito: "errore", errore: "Deploy a caldo non possibile: orientamento. Usa «Deploy con riavvio»." }, t);
    expect(f.testo).not.toMatch(/\.\.$/);
    expect(f.testo).toMatch(/«Deploy con riavvio»\.$/);
    expect(fraseDopoSalvataggio({ ...base, esito: "errore", errore: " . " }, t).testo)
      .toBe(t("cfgUi.savedNextRefusedNoReason"));
  });
});
