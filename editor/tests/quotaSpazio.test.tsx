/** The 1 GB of the Free profile is a real quota (18-12-2026, phase S3 of the
 *  review of the site): the refusal of a save is translated, the list of the
 *  projects always shows the space used, and with the quota off on the
 *  gateway nobody is told «you cannot save». */
import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, beforeEach, vi } from "vitest";

const fns = vi.hoisted(() => ({
  listProjects: vi.fn(),
  identitaStato: vi.fn(),
  mieAziende: vi.fn(),
  getSystemStatus: vi.fn(),
  statoAccount: vi.fn(),
  spazioMio: vi.fn(),
  whoami: vi.fn(),
  amministrazioneRisorse: vi.fn(),
  progettiAperti: vi.fn(),
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, ...fns } };
});

import i18n from "../src/i18n/index";
import { api, erroreTradotto, ImageExistsError } from "../src/api/client";
import { WelcomeScreen, spazioLeggibile } from "../src/components/WelcomeScreen";
import { Risorse } from "../src/console/Risorse";

const GB = 1_073_741_824;

describe("space quota", () => {
  beforeEach(async () => {
    for (const f of Object.values(fns)) f.mockReset();
    fns.listProjects.mockResolvedValue([]);
    fns.identitaStato.mockResolvedValue({ gateway: true });
    fns.mieAziende.mockResolvedValue([]);
    fns.getSystemStatus.mockRejectedValue(new Error("no"));
    fns.statoAccount.mockResolvedValue({ chiudibile: false });
    fns.whoami.mockResolvedValue({});
    fns.progettiAperti.mockResolvedValue({ progetti: [] });
    await i18n.changeLanguage("it");
  });

  it("the refusal of a save is translated, with the two sizes", async () => {
    const rifiuto = JSON.stringify({
      error: "quota_spazio", code: "quota_spazio", usato: "1.0 GB", massimo: "1.0 GB",
      detail: "lo spazio dell'azienda è esaurito",
    });
    expect(erroreTradotto(rifiuto)).toContain("1.0 GB di 1.0 GB");
    expect(erroreTradotto(rifiuto)).toContain("Libera spazio");
    const troppi = JSON.stringify({ error: "quota_progetti", code: "quota_progetti", quanti: "3", massimo: "3" });
    expect(erroreTradotto(troppi)).toContain("3 progetti e il limite è 3");
    await i18n.changeLanguage("en");
    expect(erroreTradotto(rifiuto)).toContain("1.0 GB of 1.0 GB");
    expect(erroreTradotto(troppi)).toContain("3 projects and the limit is 3");
  });

  it("an image refused for a full space is not an image that exists", async () => {
    const pieno = JSON.stringify({ error: "quota_spazio", code: "quota_spazio", usato: "1.0 GB", massimo: "1.0 GB" });
    const fetchFinto = vi.spyOn(globalThis, "fetch");
    fetchFinto.mockResolvedValueOnce(new Response(pieno, { status: 409 }));
    await expect(api.uploadProjectImage("logo.png", new Blob(["x"]))).rejects.toThrow("1.0 GB di 1.0 GB");
    fetchFinto.mockResolvedValueOnce(new Response("exists", { status: 409 }));
    await expect(api.uploadProjectImage("logo.png", new Blob(["x"]), { replace: false })).rejects.toBeInstanceOf(ImageExistsError);
    fetchFinto.mockResolvedValueOnce(new Response(pieno, { status: 409 }));
    await expect(api.uploadProjectZip(new Blob(["x"]), "Copia")).rejects.toThrow("1.0 GB di 1.0 GB");
    fetchFinto.mockRestore();
  });

  it("a size reads: KB, MB, then GB", () => {
    expect(spazioLeggibile(300 * 1024)).toBe("300 KB");
    expect(spazioLeggibile(250 * 1_048_576)).toBe("250 MB");
    expect(spazioLeggibile(GB)).toBe("1.0 GB");
  });

  it("the list of the projects always shows the space used, the notice only when near", async () => {
    fns.spazioMio.mockResolvedValue([
      { nome: "mario@tizio.it", usato_byte: 250 * 1_048_576, max_byte: GB, vicina: false, piena: false, applicata: true },
    ]);
    render(<WelcomeScreen onProjectOpened={() => {}} />);
    const riga = await screen.findByTestId("spazio-usato");
    expect(riga.textContent).toContain("Spazio: 250 MB di 1.0 GB");
    expect(screen.queryByText(/è esaurito|sta finendo/)).toBeNull();
  });

  it("over the quota the notice says that saves stop", async () => {
    fns.spazioMio.mockResolvedValue([
      { nome: "mario@tizio.it", usato_byte: GB + 1, max_byte: GB, vicina: true, piena: true, applicata: true },
    ]);
    render(<WelcomeScreen onProjectOpened={() => {}} />);
    expect(await screen.findByText(/né salvare modifiche/)).toBeTruthy();
  });

  it("with the quota off on the gateway: the number, no notice", async () => {
    fns.spazioMio.mockResolvedValue([
      { nome: "mario@tizio.it", usato_byte: 2 * GB, max_byte: GB, vicina: true, piena: true, applicata: false },
    ]);
    render(<WelcomeScreen onProjectOpened={() => {}} />);
    expect((await screen.findByTestId("spazio-usato")).textContent).toContain("2.0 GB di 1.0 GB");
    await waitFor(() => expect(fns.listProjects).toHaveBeenCalled());
    expect(screen.queryByText(/né salvare modifiche/)).toBeNull();
  });

  it("the console says once that the quota is off", async () => {
    const azienda = {
      id: 1, nome: "mario@tizio.it", implicita: false, progetti_byte: 0, storico_byte: 0,
      max_byte: GB, max_progetti_aperti: null,
    };
    fns.amministrazioneRisorse.mockResolvedValue({ aziende: [azienda], macchina: null, quota_spazio_applicata: false });
    const { unmount } = render(<Risorse />);
    expect(await screen.findByTestId("quota-spenta")).toBeTruthy();
    unmount();
    fns.amministrazioneRisorse.mockResolvedValue({ aziende: [azienda], macchina: null, quota_spazio_applicata: true });
    render(<Risorse />);
    await waitFor(() => expect(fns.amministrazioneRisorse).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByText(/mario@tizio.it/)).toBeTruthy());
    expect(screen.queryByTestId("quota-spenta")).toBeNull();
  });
});
