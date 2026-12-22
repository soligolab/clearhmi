// The page of the link `/open/<panel>#pagina=<id>` (phase L3 of the remote
// link, 18-12-2026, plan `2026-12-17-link-remoto-al-sinottico`).
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n";
import { api, setAuthToken } from "../src/api/client";
import { useAppStore } from "../src/store";
import { ApriSchermo, erroreDelLink, indirizzoDelloSchermo, unAltroGiro } from "../src/apri/ApriSchermo";

const originale = window.location;
let replace: ReturnType<typeof vi.fn>;

beforeAll(async () => { await i18n.changeLanguage("it"); });

beforeEach(() => {
  replace = vi.fn();
  Object.defineProperty(window, "location", {
    configurable: true,
    value: { ...originale, pathname: "/open/tc620", hash: "#pagina=p-caldaia", replace },
  });
  useAppStore.getState().clearAuth();
  sessionStorage.clear();
  vi.spyOn(api, "identitaStato").mockResolvedValue({ gestita: true, gateway: true } as never);
});

afterEach(() => {
  Object.defineProperty(window, "location", { configurable: true, value: originale });
  vi.restoreAllMocks();
  setAuthToken(null);
  localStorage.clear();
});

const rifiuto = (stato: number, codice: string | null = null, riprovaFra: number | null = null) =>
  ({ ok: false as const, stato, codice, riprovaFra });

describe("the page of the link", () => {
  it("without a session: the cloud login, with the panel user as another way", async () => {
    const biglietto = vi.spyOn(api, "apriSchermoDalLink").mockResolvedValue(rifiuto(401));
    render(<ApriSchermo />);
    await screen.findByTestId("apri-login");
    expect(biglietto).toHaveBeenCalledWith("tc620");
    expect(screen.getByText(i18n.t("apri.motivo"))).toBeTruthy();
    expect(await screen.findByText(i18n.t("accesso.ricordami"))).toBeTruthy();
    expect(screen.getByTestId("altra-strada").textContent).toBe(i18n.t("apri.conUtentePannello"));
    expect(replace).not.toHaveBeenCalled();
  });

  it("after the login: the ticket, and the screen in the same tab with the page", async () => {
    const biglietto = vi.spyOn(api, "apriSchermoDalLink")
      .mockResolvedValueOnce(rifiuto(401))
      .mockResolvedValue({ ok: true, url: "/screen/tc620/?biglietto=abc" });
    vi.spyOn(api, "login").mockResolvedValue({
      token: "t-cloud", username: "mauro@example.com", role: "Admin", must_change_password: false, expires_at_ms: null,
    } as never);
    const { container } = render(<ApriSchermo />);
    await screen.findByTestId("apri-login");
    // The form of the installation users, once the state has answered.
    await screen.findByText(i18n.t("accesso.ricordami"));
    fireEvent.change(container.querySelector("input[autocomplete='email']")!, { target: { value: "mauro@example.com" } });
    fireEvent.change(container.querySelector("input[autocomplete='current-password']")!, { target: { value: "password-lunga" } });
    fireEvent.submit(container.querySelector("form")!);
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/screen/tc620/?biglietto=abc#pagina=p-caldaia"));
    expect(biglietto).toHaveBeenCalledTimes(2);
  });

  it("with a session: straight to the screen", async () => {
    useAppStore.getState().setAuth("t-cloud", "mauro@example.com", "Admin", false);
    vi.spyOn(api, "apriSchermoDalLink").mockResolvedValue({ ok: true, url: "/screen/tc620/?biglietto=x" });
    render(<ApriSchermo />);
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/screen/tc620/?biglietto=x#pagina=p-caldaia"));
    expect(screen.queryByTestId("apri-login")).toBeNull();
  });

  it("a refusal of the ticket is a page that says why", async () => {
    useAppStore.getState().setAuth("t-cloud", "mauro@example.com", "Admin", false);
    const biglietto = vi.spyOn(api, "apriSchermoDalLink").mockResolvedValue(rifiuto(503));
    render(<ApriSchermo />);
    const pagina = await screen.findByTestId("apri-errore");
    expect(pagina.textContent).toContain(i18n.t("apri.nonCollegato", { pannello: "tc620" }));
    biglietto.mockResolvedValue({ ok: true, url: "/screen/tc620/?biglietto=y" });
    await act(async () => { fireEvent.click(screen.getByText(i18n.t("common.riprova"))); });
    await waitFor(() => expect(replace).toHaveBeenCalled());
  });

  it("the panel user: its login through the gateway, then the screen", async () => {
    vi.spyOn(api, "apriSchermoDalLink").mockResolvedValue(rifiuto(401));
    localStorage.setItem("hmi.auth@/screen/tc620", JSON.stringify({ token: "vecchio", username: "op" }));
    // The key of a panel whose page is older than phase D8, on `/schermo/`.
    localStorage.setItem("hmi.auth@/schermo/tc620", JSON.stringify({ token: "vecchio", username: "op" }));
    const accesso = vi.spyOn(api, "accessoSchermoPannello")
      .mockResolvedValueOnce(rifiuto(403, "accesso_remoto_negato"))
      .mockResolvedValue({ ok: true, url: "/screen/tc620/?biglietto=p" });
    const { container } = render(<ApriSchermo />);
    fireEvent.click(await screen.findByTestId("altra-strada"));
    const form = await screen.findByTestId("accesso-utente-pannello");
    fireEvent.change(container.querySelector("input[autocomplete='username']")!, { target: { value: "op" } });
    fireEvent.change(container.querySelector("input[autocomplete='current-password']")!, { target: { value: "segreta" } });
    fireEvent.submit(form);
    await screen.findByText(i18n.t("login.accessoRemotoNegato"));
    expect(accesso).toHaveBeenCalledWith("tc620", "op", "segreta");
    expect(replace).not.toHaveBeenCalled();

    fireEvent.submit(form);
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/screen/tc620/?biglietto=p#pagina=p-caldaia"));
    // The session kept by the screen's page goes: the gateway's counts.
    expect(localStorage.getItem("hmi.auth@/screen/tc620")).toBeNull();
    expect(localStorage.getItem("hmi.auth@/schermo/tc620")).toBeNull();
  });

  it("without a cloud session the panel login has one text for every refusal (decision 13)", async () => {
    vi.spyOn(api, "apriSchermoDalLink").mockResolvedValue(rifiuto(401));
    const accesso = vi.spyOn(api, "accessoSchermoPannello")
      .mockResolvedValue(rifiuto(401, "pannello_o_credenziali"));
    const { container } = render(<ApriSchermo />);
    fireEvent.click(await screen.findByTestId("altra-strada"));
    const form = await screen.findByTestId("accesso-utente-pannello");
    fireEvent.change(container.querySelector("input[autocomplete='username']")!, { target: { value: "op" } });
    fireEvent.change(container.querySelector("input[autocomplete='current-password']")!, { target: { value: "x" } });
    fireEvent.submit(form);
    const avviso = await screen.findByRole("alert");
    expect(avviso.textContent).toBe(i18n.t("apri.nonRaggiungibile"));
    // The text names no panel: it says nothing about which names exist.
    expect(avviso.textContent).not.toContain("tc620");
    expect(accesso).toHaveBeenCalledTimes(1);
    expect(replace).not.toHaveBeenCalled();
  });
});

describe("the panel login sends the cloud session only when there is one", () => {
  const chiamata = async () => {
    const fetchFinto = vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(JSON.stringify({ error: "pannello_o_credenziali" }), { status: 401 }),
    );
    const esito = await api.accessoSchermoPannello("tc620", "op", "x");
    const [indirizzo, init] = fetchFinto.mock.calls[0];
    return { esito, indirizzo, intestazioni: new Headers((init as RequestInit).headers) };
  };

  it("without a session: no Authorization", async () => {
    const { esito, indirizzo, intestazioni } = await chiamata();
    expect(indirizzo).toBe("/api/pannelli/tc620/schermo/accesso");
    expect(intestazioni.get("Authorization")).toBeNull();
    expect(intestazioni.get("Content-Type")).toBe("application/json");
    expect(esito).toEqual(rifiuto(401, "pannello_o_credenziali"));
  });

  it("the viewer's sentinel is no session", async () => {
    setAuthToken("no-auth");
    const { intestazioni } = await chiamata();
    expect(intestazioni.get("Authorization")).toBeNull();
  });

  it("with a cloud session: its token, for the clear refusals", async () => {
    setAuthToken("t-cloud");
    const { intestazioni } = await chiamata();
    expect(intestazioni.get("Authorization")).toBe("Bearer t-cloud");
  });
});

describe("the texts and the address of the link", () => {
  it("every refusal has its text", () => {
    const testo = (stato: number, codice: string | null = null, daPannello = false) =>
      erroreDelLink(rifiuto(stato, codice, 30), "tc620", daPannello)?.chiave ?? null;
    expect(testo(401)).toBeNull();
    expect(testo(401, null, true)).toBe("auth.invalidCredentials");
    expect(testo(401, "pannello_o_credenziali", true)).toBe("apri.nonRaggiungibile");
    expect(testo(404)).toBe("apri.nonTuo");
    expect(testo(404, "pannello_non_trovato", true)).toBe("apri.nonTrovato");
    expect(testo(409)).toBe("apri.nonAbbinato");
    expect(testo(409, "pannello_da_aggiornare", true)).toBe("apri.daAggiornare");
    expect(testo(403)).toBe("apri.spento");
    expect(testo(403, "schermo_spento", true)).toBe("apri.spento");
    expect(testo(403, "accesso_remoto_negato", true)).toBe("login.accessoRemotoNegato");
    expect(testo(403, "cambio_password", true)).toBe("apri.cambioPassword");
    expect(testo(503)).toBe("apri.nonCollegato");
    expect(testo(500)).toBe("apri.nonSiApre");
    expect(erroreDelLink(rifiuto(429, "troppi_tentativi", 30), "tc620", true))
      .toEqual({ chiave: "login.troppiTentativi", valori: { s: 30 } });
  });

  it("stops sending the browser back and forth", async () => {
    expect(unAltroGiro(1000)).toBe(true);
    expect(unAltroGiro(2000)).toBe(true);
    expect(unAltroGiro(3000)).toBe(true);
    expect(unAltroGiro(4000)).toBe(false);
    // After the window the trips count again.
    expect(unAltroGiro(40_000)).toBe(true);

    sessionStorage.clear();
    for (let i = 0; i < 3; i++) unAltroGiro();
    useAppStore.getState().setAuth("t-cloud", "mauro@example.com", "Admin", false);
    vi.spyOn(api, "apriSchermoDalLink").mockResolvedValue({ ok: true, url: "/screen/tc620/?biglietto=z" });
    render(<ApriSchermo />);
    const pagina = await screen.findByTestId("apri-errore");
    expect(pagina.textContent).toContain(i18n.t("apri.giro"));
    expect(replace).not.toHaveBeenCalled();
  });

  it("goes only to an address of the screen", () => {
    expect(indirizzoDelloSchermo("/screen/tc620/?biglietto=a", "#pagina=x"))
      .toBe("/screen/tc620/?biglietto=a#pagina=x");
    expect(indirizzoDelloSchermo("https://hmi.sws.soligo.net/screen/tc620/?biglietto=a", ""))
      .toBe("https://hmi.sws.soligo.net/screen/tc620/?biglietto=a");
    // The path before phase D8 still names a screen.
    expect(indirizzoDelloSchermo("/schermo/tc620/?biglietto=a", ""))
      .toBe("/schermo/tc620/?biglietto=a");
    expect(indirizzoDelloSchermo("/open/tc620", "")).toBeNull();
    expect(indirizzoDelloSchermo("https://altrove.example/", "")).toBeNull();
    expect(indirizzoDelloSchermo("//altrove.example/schermo/x/", "")).toBeNull();
    expect(indirizzoDelloSchermo("//altrove.example/screen/x/", "")).toBeNull();
    expect(indirizzoDelloSchermo("javascript:alert(1)", "")).toBeNull();
  });
});
