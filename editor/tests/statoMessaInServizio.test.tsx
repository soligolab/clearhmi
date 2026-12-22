/** A serial bus that lent its port to the commissioning of a module
 *  (17-12-2026, plan docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md,
 *  phase 5): the status dot and the status pill say «in commissioning», with
 *  their own colour, and without the runtime reason (written for older IDEs). */
import { render, screen } from "@testing-library/react";
import { beforeAll, describe, expect, it } from "vitest";
import i18n from "../src/i18n";
import { COLORI_STATO, coloreStato, motivoStato, statoComplessivo } from "../src/config/sorgenti/statoSorgenti";
import { PallinoStato } from "../src/config/sorgenti/DispositiviModbus";
import { PastigliaStato } from "../src/config/sorgenti/card/PastigliaStato";
import type { StatoCollegamento } from "../src/types";

const prestato: StatoCollegamento = {
  stato: "in_messa_in_servizio",
  errore: "porta prestata alla messa in servizio",
  da_ms: 1,
};

beforeAll(async () => { await i18n.changeLanguage("it"); });

describe("the status of a lent bus", () => {
  it("has its own colour, not «responding, with errors»", () => {
    expect(coloreStato(prestato)).toBe("messaInServizio");
    expect(COLORI_STATO.messaInServizio).not.toBe(COLORI_STATO.parziale);
    expect(coloreStato(statoComplessivo({ ...prestato, dispositivi: { "1": prestato } }))).toBe("messaInServizio");
  });

  it("shows no runtime reason, other states keep it", () => {
    expect(motivoStato(prestato)).toBeUndefined();
    expect(motivoStato({ stato: "non_risponde", errore: "porta chiusa", da_ms: 1 })).toBe("porta chiusa");
  });

  it("the dot says it in the language of the user", async () => {
    render(<PallinoStato stato={prestato} testid="pallino" />);
    const p = screen.getByTestId("pallino");
    expect(p.dataset.stato).toBe("messaInServizio");
    expect(p.title).toBe(i18n.t("cfg.modbusStato.messaInServizio"));
    expect(p.title).not.toContain("porta prestata");
    await i18n.changeLanguage("en");
    render(<PallinoStato stato={prestato} testid="pallino-en" />);
    expect(screen.getByTestId("pallino-en").title).toMatch(/commissioning/);
    await i18n.changeLanguage("it");
  });

  it("the pill says it too", () => {
    render(<PastigliaStato id="linea" stato={prestato} testid="pastiglia" />);
    const p = screen.getByTestId("pastiglia");
    expect(p.dataset.stato).toBe("messaInServizio");
    expect(p.textContent).toBe(i18n.t("sorgenti.stato.messaInServizio"));
    expect(p.title).toBe(i18n.t("sorgenti.stato.messaInServizio"));
  });
});
