/** Le strade per entrare (30-10-2026, ramo C di
 *  docs/archive/2026-10-26-aprire-sws-soligo-net.md): password con «ricordami»,
 *  PIN per posta, registrazione con il codice di conferma. */
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, it, expect, afterEach, vi } from "vitest";
import "../src/i18n/index";
import i18n from "../src/i18n/index";
import { api, DaConfermareError, type LoginOk } from "../src/api/client";
import { LoginScreen } from "../src/components/LoginScreen";

afterEach(() => { vi.restoreAllMocks(); });

const OK: LoginOk = { token: "t", username: "mario@tizio.it", role: "Admin", expires_at_ms: null, must_change_password: false };

function stato(extra: { pin?: boolean; registrazione?: boolean; testi_legali?: boolean } = {}) {
  vi.spyOn(api, "identitaStato").mockResolvedValue({ gestita: true, gateway: true, ...extra });
}

const campo = (container: HTMLElement, sel: string) => container.querySelector(sel) as HTMLInputElement;

describe("la schermata d'accesso", () => {
  it("senza posta né registrazione resta quella di sempre", async () => {
    stato();
    render(<LoginScreen />);
    await screen.findByText(i18n.t("accesso.ricordami"));
    expect(screen.queryByText(i18n.t("accesso.conPin"))).toBeNull();
    expect(screen.queryByText(i18n.t("accesso.creaAccount"))).toBeNull();
  });

  it("«ricordami» arriva al server", async () => {
    stato();
    const login = vi.spyOn(api, "login").mockResolvedValue(OK);
    const { container } = render(<LoginScreen />);
    fireEvent.click(await screen.findByLabelText(i18n.t("accesso.ricordami")));
    fireEvent.change(campo(container, 'input[autocomplete="email"]'), { target: { value: "mario@tizio.it" } });
    fireEvent.change(campo(container, 'input[autocomplete="current-password"]'), { target: { value: "password-lunga" } });
    fireEvent.submit(container.querySelector("form")!);
    // Il segnale è quello che ferma il login a 60 s (09-11-2026).
    await waitFor(() => expect(login).toHaveBeenCalledWith("mario@tizio.it", "password-lunga", true, false, expect.any(AbortSignal)));
  });

  it("il PIN: prima l'indirizzo, poi il codice", async () => {
    stato({ pin: true });
    const chiedi = vi.spyOn(api, "chiediPin").mockResolvedValue(undefined);
    const accedi = vi.spyOn(api, "accediConPin").mockResolvedValue(OK);
    const { container } = render(<LoginScreen />);
    fireEvent.click(await screen.findByText(i18n.t("accesso.conPin")));
    fireEvent.change(campo(container, 'input[type="email"]'), { target: { value: "mario@tizio.it" } });
    fireEvent.click(screen.getByText(i18n.t("accesso.mandaPin")));
    await waitFor(() => expect(chiedi).toHaveBeenCalledWith("mario@tizio.it", i18n.language));
    const pin = await waitFor(() => campo(container, 'input[autocomplete="one-time-code"]'));
    fireEvent.change(pin, { target: { value: "abcd efgh" } });
    fireEvent.submit(container.querySelector("form")!);
    await waitFor(() => expect(accedi).toHaveBeenCalledWith("mario@tizio.it", "abcd efgh", false, false));
  });

  it("la registrazione vuole le due caselle e la password ripetuta", async () => {
    stato({ registrazione: true });
    const registrati = vi.spyOn(api, "registrati").mockResolvedValue(undefined);
    const { container } = render(<LoginScreen />);
    fireEvent.click(await screen.findByText(i18n.t("accesso.creaAccount")));
    fireEvent.change(campo(container, 'input[type="email"]'), { target: { value: "mario@tizio.it" } });
    const [p1, p2] = container.querySelectorAll('input[autocomplete="new-password"]');
    fireEvent.change(p1, { target: { value: "password-lunga" } });
    fireEvent.change(p2, { target: { value: "password-lunga" } });
    const invia = screen.getByText(i18n.t("accesso.registrati")) as HTMLButtonElement;
    const [condizioni, clausole] = container.querySelectorAll('input[type="checkbox"]');
    fireEvent.click(condizioni);
    expect(invia.disabled).toBe(true);
    fireEvent.click(clausole);
    expect(invia.disabled).toBe(false);
    fireEvent.click(invia);
    await waitFor(() => expect(registrati).toHaveBeenCalledWith("mario@tizio.it", "password-lunga", true, true, i18n.language));
    await screen.findByText(i18n.t("accesso.confermaIndirizzo"));
  });

  // 17-12-2026: «Privacy · Condizioni d'uso» sotto il login e sotto la richiesta
  // del PIN, solo dove il gateway serve i due testi.
  it("i link legali stanno sotto il login e sotto il PIN, solo con i testi legali", async () => {
    stato({ pin: true, testi_legali: true });
    vi.spyOn(api, "chiediPin").mockResolvedValue(undefined);
    const { container } = render(<LoginScreen />);
    const link = await screen.findByTestId("link-legali");
    expect(link.querySelector('a[href="/privacy"]')?.textContent).toBe(i18n.t("accesso.linkPrivacy"));
    expect(link.querySelector('a[href="/condizioni"]')?.textContent).toBe(i18n.t("accesso.linkCondizioni"));
    // La richiesta del PIN, poi il passo del codice.
    fireEvent.click(screen.getByText(i18n.t("accesso.conPin")));
    expect(screen.getByTestId("link-legali")).toBeTruthy();
    fireEvent.change(campo(container, 'input[type="email"]'), { target: { value: "mario@tizio.it" } });
    fireEvent.click(screen.getByText(i18n.t("accesso.mandaPin")));
    await waitFor(() => expect(campo(container, 'input[autocomplete="one-time-code"]')).toBeTruthy());
    expect(screen.getByTestId("link-legali")).toBeTruthy();
  });

  it("senza i testi legali (pannello, IDE locale, gateway di un cliente) i link non ci sono", async () => {
    stato({ pin: true });
    render(<LoginScreen />);
    await screen.findByText(i18n.t("accesso.conPin"));
    expect(screen.queryByTestId("link-legali")).toBeNull();
    fireEvent.click(screen.getByText(i18n.t("accesso.conPin")));
    expect(screen.queryByTestId("link-legali")).toBeNull();
  });

  it("in inglese i link legali dicono che il testo è in italiano", async () => {
    const prima = i18n.language;
    await i18n.changeLanguage("en");
    try {
      stato({ testi_legali: true });
      render(<LoginScreen />);
      const link = await screen.findByTestId("link-legali");
      expect(link.textContent).toContain("(in Italian; the Italian text prevails)");
    } finally {
      await i18n.changeLanguage(prima);
    }
  });

  it("in italiano la nota sulla lingua non c'è", async () => {
    const prima = i18n.language;
    await i18n.changeLanguage("it");
    try {
      stato({ testi_legali: true });
      render(<LoginScreen />);
      const link = await screen.findByTestId("link-legali");
      expect(link.textContent).not.toContain(i18n.t("accesso.testoInItaliano"));
    } finally {
      await i18n.changeLanguage(prima);
    }
  });

  it("la prima casella della registrazione dichiara l'attività d'impresa e la maggiore età", async () => {
    stato({ registrazione: true, testi_legali: true });
    const { container } = render(<LoginScreen />);
    fireEvent.click(await screen.findByText(i18n.t("accesso.creaAccount")));
    const [condizioni] = container.querySelectorAll('input[type="checkbox"]');
    const casella = condizioni.closest("label")!;
    expect(casella.textContent).toContain(i18n.t("accesso.dichiaroImpresa"));
    expect(casella.querySelector('a[href="/condizioni"]')).toBeTruthy();
    expect(casella.querySelector('a[href="/privacy"]')).toBeTruthy();
    // Nel modulo di registrazione i link sono già nella casella.
    expect(screen.queryByTestId("link-legali")).toBeNull();
  });

  it("password giusta ma indirizzo da confermare: si chiede il codice", async () => {
    stato({ registrazione: true });
    vi.spyOn(api, "login").mockRejectedValue(new DaConfermareError());
    const conferma = vi.spyOn(api, "confermaRegistrazione").mockResolvedValue(OK);
    const { container } = render(<LoginScreen />);
    await screen.findByText(i18n.t("accesso.creaAccount"));
    fireEvent.change(campo(container, 'input[autocomplete="email"]'), { target: { value: "mario@tizio.it" } });
    fireEvent.change(campo(container, 'input[autocomplete="current-password"]'), { target: { value: "password-lunga" } });
    fireEvent.submit(container.querySelector("form")!);
    await screen.findByText(i18n.t("accesso.confermaIndirizzo"));
    fireEvent.change(campo(container, 'input[autocomplete="one-time-code"]'), { target: { value: "ABCD-EFGH" } });
    fireEvent.submit(container.querySelector("form")!);
    await waitFor(() => expect(conferma).toHaveBeenCalledWith("mario@tizio.it", "ABCD-EFGH"));
  });
});
