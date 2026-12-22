import { afterEach, describe, expect, it } from "vitest";
import { render } from "@testing-library/react";
import "@/i18n";
import { useAppStore } from "@/store";
import { BarraUtentiNonInviati } from "@/config/BarraUtentiNonInviati";

describe("the users that the deploy did not bring (19-12-2026)", () => {
  afterEach(() => useAppStore.setState({ utentiNonInviati: null, remoteConnected: false }));

  it("the bar names them, with «Aggiorna utenti sul dispositivo»", () => {
    useAppStore.setState({ utentiNonInviati: ["admin"], remoteConnected: true });
    const { getByTestId } = render(<BarraUtentiNonInviati />);
    expect(getByTestId("barra-utenti-non-inviati").textContent).toMatch(/admin/);
    expect(getByTestId("barra-utenti-invia")).toBeTruthy();
  });

  it("nothing to say, no bar", () => {
    useAppStore.setState({ utentiNonInviati: null, remoteConnected: true });
    const { queryByTestId } = render(<BarraUtentiNonInviati />);
    expect(queryByTestId("barra-utenti-non-inviati")).toBeNull();
  });
});
