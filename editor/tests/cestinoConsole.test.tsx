/** Console → the trash of companies and users (plan
 *  docs/plans/2026-12-11-console-aziende-numeri-schede-cestino.md, phases C and D).
 *
 *  In the test catalogue `t()` returns the key. */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  amministrazioneAziende: vi.fn(),
  amministrazioneRisorse: vi.fn(),
  amministrazioneMarchi: vi.fn().mockResolvedValue([]),
  amministrazioneUtenti: vi.fn(),
  aziendaCestinoRiepilogo: vi.fn(),
  aziendaNelCestino: vi.fn(),
  aziendaRipristina: vi.fn(),
  utenteCestinoRiepilogo: vi.fn(),
  utenteNelCestino: vi.fn(),
  utenteRipristina: vi.fn(),
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, ...m } };
});

import { Aziende } from "../src/console/Aziende";
import { Persone } from "../src/console/Persone";
import { daysLeft } from "../src/console/Cestino";

const DAY = 86_400_000;
const company = (id: number, nome: string, extra: Record<string, unknown> = {}) => ({
  id, nome, stato: "approvata", marchio: null, versione_predefinita: null,
  implicita: false, max_progetti_aperti: null, max_progetti_totali: null,
  max_pannelli: null, max_byte: null, creata_ms: 0,
  smtp_host: null, smtp_porta: null, smtp_da: null, smtp_utente: null,
  smtp_password_impostata: false, smtp_starttls: null, ...extra,
});
const summary = (extra: Record<string, unknown> = {}) => ({
  id: 7, nome: "Acme", implicita: false, utenti: ["mario@x.it"],
  progetti: [{ nome: "bench", cestino: false }, { nome: "old", cestino: true }],
  pannelli: 2, aperti: 0, cestino: null, ...extra,
});
const user = (id: number, email: string, extra: Record<string, unknown> = {}) => ({
  id, email, nome: "", ruolo: "Sviluppatore", attivo: true, deve_cambiare_password: false,
  amministratore_piattaforma: false, creato_ms: 0, aziende: [], ...extra,
});

beforeEach(() => {
  for (const f of Object.values(m)) f.mockReset();
  m.amministrazioneMarchi.mockResolvedValue([]);
  m.amministrazioneRisorse.mockRejectedValue(new Error("no measure"));
  m.amministrazioneAziende.mockResolvedValue([
    company(7, "Acme"), company(8, "Beta"), company(1, "Root", { implicita: true }),
  ]);
  m.aziendaCestinoRiepilogo.mockResolvedValue(summary());
});

const openDelete = async () => {
  render(<Aziende piattaforma />);
  await waitFor(() => expect(screen.getByTestId("company-tab-delete")).toBeTruthy());
  fireEvent.click(screen.getByTestId("company-tab-delete"));
  await waitFor(() => expect(screen.getByTestId("company-delete")).toBeTruthy());
};

describe("Console → Companies: the Delete tab", () => {
  it("only the platform sees it, and never on the implicit company", async () => {
    const { unmount } = render(<Aziende piattaforma={false} />);
    await waitFor(() => expect(screen.getByTestId("company-form")).toBeTruthy());
    expect(screen.queryByTestId("company-tab-delete")).toBeNull();
    unmount();

    render(<Aziende piattaforma />);
    await waitFor(() => expect(screen.getByTestId("company-tab-delete")).toBeTruthy());
    fireEvent.click(screen.getByTestId("company-row-1"));
    await waitFor(() => expect(screen.queryByTestId("company-tab-delete")).toBeNull());
  });

  it("shows what goes with the company, and the button waits for the name", async () => {
    await openDelete();
    const list = screen.getByTestId("company-delete-summary").textContent ?? "";
    expect(list).toContain("mario@x.it");
    // The project already in the trash is not counted again.
    expect(list).toContain("bench");
    expect(list).not.toContain("old");
    const go = screen.getByTestId("company-delete-go") as HTMLButtonElement;
    expect(go.disabled).toBe(true);
    fireEvent.change(screen.getByTestId("company-delete-confirm"), { target: { value: "Acm" } });
    expect(go.disabled).toBe(true);
    fireEvent.change(screen.getByTestId("company-delete-confirm"), { target: { value: "Acme" } });
    expect(go.disabled).toBe(false);
  });

  it("the trash: the call has the name and no target, and the list reloads", async () => {
    m.aziendaNelCestino.mockResolvedValue({ cestino: null, progetti_nel_cestino: 1, progetti_spostati: [], pannelli_spostati: [] });
    await openDelete();
    const calls = m.amministrazioneAziende.mock.calls.length;
    fireEvent.change(screen.getByTestId("company-delete-confirm"), { target: { value: "Acme" } });
    fireEvent.click(screen.getByTestId("company-delete-go"));
    await waitFor(() => expect(m.aziendaNelCestino).toHaveBeenCalledWith(7, "Acme", undefined));
    await waitFor(() => expect(m.amministrazioneAziende.mock.calls.length).toBeGreaterThan(calls));
  });

  it("the move: the target is another company that is not in the trash", async () => {
    m.amministrazioneAziende.mockResolvedValue([
      company(7, "Acme"), company(8, "Beta"),
      company(9, "Gone", { cestino: { since_ms: 0, by: "a", expires_ms: Date.now() + DAY } }),
    ]);
    m.aziendaNelCestino.mockResolvedValue({ cestino: null, progetti_nel_cestino: 0, progetti_spostati: ["bench"], pannelli_spostati: ["p1"] });
    await openDelete();
    fireEvent.click(screen.getByTestId("company-delete-move"));
    const select = screen.getByTestId("company-delete-target") as HTMLSelectElement;
    const options = Array.from(select.options).map((o) => o.value);
    expect(options).toEqual(["", "8"]);
    fireEvent.change(screen.getByTestId("company-delete-confirm"), { target: { value: "Acme" } });
    // No target yet: the button waits.
    expect((screen.getByTestId("company-delete-go") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(select, { target: { value: "8" } });
    fireEvent.click(screen.getByTestId("company-delete-go"));
    await waitFor(() => expect(m.aziendaNelCestino).toHaveBeenCalledWith(7, "Acme", 8));
  });

  it("a company in the trash: the table says so, the tab offers the restore", async () => {
    const trashed = { since_ms: Date.now() - DAY, by: "root@x.it", expires_ms: Date.now() + 29 * DAY };
    m.amministrazioneAziende.mockResolvedValue([company(7, "Acme", { cestino: trashed }), company(8, "Beta")]);
    m.aziendaCestinoRiepilogo.mockResolvedValue(summary({ cestino: trashed }));
    m.aziendaRipristina.mockResolvedValue({ progetti_ripristinati: 1 });
    render(<Aziende piattaforma />);
    await waitFor(() => expect(screen.getByTestId("company-trash-7")).toBeTruthy());
    // The detail comes one render after the table (the draft is set in an
    // effect): wait for its tab, as `openDelete` does.
    await waitFor(() => expect(screen.getByTestId("company-tab-delete")).toBeTruthy());
    fireEvent.click(screen.getByTestId("company-tab-delete"));
    await waitFor(() => expect(screen.getByTestId("company-in-trash")).toBeTruthy());
    fireEvent.click(screen.getByTestId("company-in-trash-restore"));
    await waitFor(() => expect(m.aziendaRipristina).toHaveBeenCalledWith(7));
  });
});

describe("Console → People: the deletion of a user", () => {
  beforeEach(() => {
    m.amministrazioneUtenti.mockResolvedValue([user(3, "mario@x.it"), user(4, "anna@x.it")]);
    m.utenteCestinoRiepilogo.mockResolvedValue({
      id: 3, email: "mario@x.it", amministratore_piattaforma: false,
      aziende_con_lui: [{ id: 7, nome: "Acme", progetti: 2, pannelli: 1 }], altre_aziende: 0, cestino: null,
    });
  });

  it("only the platform sees it", async () => {
    render(<Persone />);
    await waitFor(() => expect(screen.getAllByText("mario@x.it").length).toBeGreaterThan(0));
    expect(m.utenteCestinoRiepilogo).not.toHaveBeenCalled();
    expect(screen.queryByTestId("user-delete")).toBeNull();
  });

  it("shows the companies that go with the user, and asks for the e-mail", async () => {
    m.utenteNelCestino.mockResolvedValue({ aziende: [{ id: 7, nome: "Acme" }], progetti_nel_cestino: 2 });
    render(<Persone piattaforma />);
    await waitFor(() => expect(screen.getByTestId("user-delete-open")).toBeTruthy());
    fireEvent.click(screen.getByTestId("user-delete-open"));
    expect(screen.getByTestId("user-delete-companies").textContent).toContain("Acme");
    const go = screen.getByTestId("user-delete-go") as HTMLButtonElement;
    expect(go.disabled).toBe(true);
    // The e-mail is not case sensitive.
    fireEvent.change(screen.getByTestId("user-delete-confirm"), { target: { value: "Mario@X.it" } });
    expect(go.disabled).toBe(false);
    fireEvent.click(go);
    await waitFor(() => expect(m.utenteNelCestino).toHaveBeenCalledWith(3, "Mario@X.it"));
  });

  it("a user in the trash: the list says so, and the form offers the restore", async () => {
    const trashed = { since_ms: Date.now(), by: "root@x.it", expires_ms: Date.now() + 30 * DAY };
    m.amministrazioneUtenti.mockResolvedValue([user(3, "mario@x.it", { attivo: false, cestino: trashed })]);
    m.utenteCestinoRiepilogo.mockResolvedValue({
      id: 3, email: "mario@x.it", amministratore_piattaforma: false, aziende_con_lui: [], altre_aziende: 0, cestino: trashed,
    });
    m.utenteRipristina.mockResolvedValue({ aziende: 1, progetti_ripristinati: 2 });
    render(<Persone piattaforma />);
    await waitFor(() => expect(screen.getByTestId("user-trash-3")).toBeTruthy());
    await waitFor(() => expect(screen.getByTestId("user-in-trash")).toBeTruthy());
    fireEvent.click(screen.getByTestId("user-in-trash-restore"));
    await waitFor(() => expect(m.utenteRipristina).toHaveBeenCalledWith(3));
  });

  it("a platform administrator cannot go in the trash from here", async () => {
    m.utenteCestinoRiepilogo.mockResolvedValue({
      id: 3, email: "mario@x.it", amministratore_piattaforma: true, aziende_con_lui: [], altre_aziende: 0, cestino: null,
    });
    render(<Persone piattaforma />);
    await waitFor(() => expect(m.utenteCestinoRiepilogo).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByText("console.cestino.utentePiattaforma")).toBeTruthy());
    expect(screen.queryByTestId("user-delete-open")).toBeNull();
  });
});

describe("daysLeft", () => {
  it("rounds up, and never goes below zero", () => {
    const now = 1_000_000_000_000;
    expect(daysLeft({ since_ms: 0, by: "", expires_ms: now + 29.2 * DAY }, now)).toBe(30);
    expect(daysLeft({ since_ms: 0, by: "", expires_ms: now - DAY }, now)).toBe(0);
  });
});
