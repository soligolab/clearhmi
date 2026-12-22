/** Console → Companies: the numbers in the table, the form in tabs with one
 *  Save, and the narrow window (plan
 *  docs/plans/2026-12-11-console-aziende-numeri-schede-cestino.md, phases A and B).
 *
 *  In the test catalogue `t()` returns the key. */
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { amministrazioneAziende, amministrazioneMarchi, amministrazioneModificaAzienda, amministrazioneRisorse } =
  vi.hoisted(() => ({
    amministrazioneAziende: vi.fn(),
    amministrazioneRisorse: vi.fn(),
    amministrazioneMarchi: vi.fn().mockResolvedValue([]),
    amministrazioneModificaAzienda: vi.fn().mockResolvedValue(undefined),
  }));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return {
    ...actual,
    api: { ...actual.api, amministrazioneAziende, amministrazioneRisorse, amministrazioneMarchi, amministrazioneModificaAzienda },
  };
});

import { Aziende, shortBytes } from "../src/console/Aziende";

const company = (id: number, nome: string) => ({
  id, nome, stato: "approvata", marchio: null, versione_predefinita: null,
  implicita: false, max_progetti_aperti: null, max_progetti_totali: null,
  max_pannelli: null, max_byte: null, creata_ms: 0,
  smtp_host: null, smtp_porta: null, smtp_da: null, smtp_utente: null,
  smtp_password_impostata: false, smtp_starttls: null,
});
const numbers = (id: number, extra: Record<string, unknown>) => ({
  id, nome: "", implicita: false, progetti_byte: 0, storico_byte: 0, max_byte: null, max_progetti_aperti: null, ...extra,
});
const width = (px: number) => {
  Object.defineProperty(window, "innerWidth", { configurable: true, value: px });
  act(() => { window.dispatchEvent(new Event("resize")); });
};

beforeEach(() => {
  amministrazioneModificaAzienda.mockClear();
  amministrazioneAziende.mockResolvedValue([company(7, "Acme"), company(8, "Beta")]);
  amministrazioneRisorse.mockResolvedValue({
    aziende: [
      numbers(7, { utenti: 3, progetti: 2, pannelli: 1, progetti_byte: 200 * 1024, storico_byte: 42 * 1024 }),
      numbers(8, { utenti: 0, progetti: 0 }),
    ],
  });
});
afterEach(() => width(1024));

describe("Console → Companies: the numbers", () => {
  it("the table shows users, projects, panels and space of each company", async () => {
    render(<Aziende />);
    await waitFor(() => expect(screen.getByTestId("company-users-7").textContent).toBe("3"));
    expect(screen.getByTestId("company-projects-7").textContent).toBe("2");
    expect(screen.getByTestId("company-panels-7").textContent).toBe("1");
    expect(screen.getByTestId("company-space-7").textContent).toBe("242 KB");
    // No gateway = no number of panels: a dash, not a false zero.
    expect(screen.getByTestId("company-panels-8").textContent).toBe("—");
    expect(screen.getByTestId("company-users-8").textContent).toBe("0");
    expect(screen.queryByText("console.aziende.colonnaVersione")).toBeNull();
  });

  it("without the measure the page works, and the numbers are not zero", async () => {
    amministrazioneRisorse.mockRejectedValue(new Error("down"));
    render(<Aziende />);
    await waitFor(() => expect(screen.getByTestId("company-form")).toBeTruthy());
    expect(screen.getByTestId("company-users-7").textContent).toBe("…");
  });

  it("shortBytes", () => {
    expect(shortBytes(512)).toBe("512 B");
    expect(shortBytes(1536)).toBe("1.5 KB");
    expect(shortBytes(3 * 1024 ** 3)).toBe("3.0 GB");
  });
});

describe("Console → Companies: the form in tabs", () => {
  it("one Save in the header sends the changes of two tabs, then the green bar", async () => {
    render(<Aziende />);
    await waitFor(() => expect(screen.getByTestId("company-form")).toBeTruthy());
    const save = screen.getByTestId("company-save") as HTMLButtonElement;
    expect(save.disabled).toBe(true);

    fireEvent.change(screen.getByDisplayValue("Acme"), { target: { value: "Acme Srl" } });
    fireEvent.click(screen.getByTestId("company-tab-limits"));
    // The name field is in another tab now, and its change is kept.
    expect(screen.queryByDisplayValue("Acme Srl")).toBeNull();
    fireEvent.change(screen.getByTestId("quota-panels"), { target: { value: "4" } });
    expect(screen.getByTestId("company-tab-general").textContent).toContain("●");
    expect(screen.getByTestId("company-tab-limits").textContent).toContain("●");
    expect(screen.getByTestId("company-tab-mail").textContent).not.toContain("●");

    amministrazioneAziende.mockResolvedValue([{ ...company(7, "Acme Srl"), max_pannelli: 4 }, company(8, "Beta")]);
    fireEvent.click(save);
    await waitFor(() => expect(amministrazioneModificaAzienda).toHaveBeenCalledTimes(1));
    const body = amministrazioneModificaAzienda.mock.calls[0][1] as Record<string, unknown>;
    expect(body.nome).toBe("Acme Srl");
    expect(body.max_pannelli).toBe(4);
    await waitFor(() => expect(screen.getByTestId("company-saved")).toBeTruthy());
  });
});

describe("Console → Companies: the narrow window", () => {
  it("shows the list alone, then the form alone with the way back", async () => {
    width(600);
    render(<Aziende />);
    await waitFor(() => expect(screen.getByTestId("company-row-8")).toBeTruthy());
    expect(screen.getByTestId("list-alone")).toBeTruthy();
    expect(screen.queryByTestId("company-form")).toBeNull();

    fireEvent.click(screen.getByTestId("company-row-8"));
    await waitFor(() => expect(screen.getByTestId("form-alone")).toBeTruthy());
    expect(screen.getByDisplayValue("Beta")).toBeTruthy();
    expect(screen.queryByTestId("company-row-7")).toBeNull();

    fireEvent.click(screen.getByTestId("list-back"));
    expect(screen.getByTestId("list-alone")).toBeTruthy();
  });

  it("a wide window shows both", async () => {
    render(<Aziende />);
    await waitFor(() => expect(screen.getByTestId("company-form")).toBeTruthy());
    expect(screen.getByTestId("list-and-form")).toBeTruthy();
    expect(screen.getByTestId("company-row-8")).toBeTruthy();
  });
});
