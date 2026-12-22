// The questions of a deploy in one window (plan
// docs/archive/2026-12-04-deploy-utenti-e-connessione.md, phase B).
import { render, fireEvent, cleanup } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import "../src/i18n/index";
import { FinestraDomandeDeploy, PannelloDelDeploy } from "../src/store/DomandeDeploy";
import { api } from "../src/api/client";
import { useAppStore } from "../src/store";
import { waitFor } from "@testing-library/react";
import type { Dati428 } from "../src/store/conferme428";

afterEach(() => { cleanup(); vi.restoreAllMocks(); useAppStore.setState({ remoteUrl: null }); });

const domande: Dati428[] = [
  { conferma: "sostituisce-progetti", progetto: "Casa (verticale)", progetti: [{ nome: "Casa" }],
    scelte: ["same_plant", "keep_users", "delete_all"], erede: "Casa", stesso_impianto: null, sostituisci_utenti: true },
  { conferma: "utenti-sostituiti", utenti_progetto: ["admin"], utenti_dispositivo: ["mauro"], utenti: [] },
  { conferma: "rotate-screen", current: 0, wanted: 1, portrait: true },
];

describe("FinestraDomandeDeploy", () => {
  it("one «Proceed» for all; it waits for the choice of the plant", () => {
    const fine = vi.fn();
    const { getByTestId, queryByTestId } = render(<FinestraDomandeDeploy domande={domande} fine={fine} />);
    expect(getByTestId("domanda-impianto")).toBeTruthy();
    expect(getByTestId("domanda-utenti")).toBeTruthy();
    expect(getByTestId("domanda-rotazione")).toBeTruthy();
    expect((getByTestId("domande-procedi") as HTMLButtonElement).disabled).toBe(true);
    // «Keep the users»: the project's users do not travel, their question goes.
    fireEvent.click(getByTestId("scelta-keep_users").querySelector("input")!);
    expect(queryByTestId("domanda-utenti")).toBeNull();
    fireEvent.click(getByTestId("domande-procedi"));
    expect(fine).toHaveBeenCalledWith({
      confirmNoUsers: false, confirmReplace: true, confirmMissingSymbols: false,
      confirmUsersChange: false, confirmRotation: true, replaceMode: "keep_users", keepPasswords: true,
    });
  });

  it("with the same plant the users question stays and is confirmed", () => {
    const fine = vi.fn();
    const { getByTestId } = render(<FinestraDomandeDeploy domande={domande} fine={fine} />);
    fireEvent.click(getByTestId("scelta-same_plant").querySelector("input")!);
    fireEvent.click(getByTestId("domande-procedi"));
    expect(fine.mock.calls[0][0]).toMatchObject({ replaceMode: "same_plant", confirmUsersChange: true, confirmRotation: true });
  });

  it("passwords that differ on the panel: «keep» is on, and unticked it sends keepPasswords false (19-12-2026)", () => {
    const fine = vi.fn();
    const utenti = [{ conferma: "utenti-sostituiti", utenti_dispositivo: ["admin"], utenti_progetto: ["admin"],
      confronto: true, password_diverse: ["admin"] }];
    const { getByTestId } = render(<FinestraDomandeDeploy domande={utenti} fine={fine} />);
    expect(getByTestId("domanda-utenti").textContent).toMatch(/admin/);
    const casella = getByTestId("tieni-password").querySelector("input") as HTMLInputElement;
    expect(casella.checked).toBe(true);
    fireEvent.click(casella);
    fireEvent.click(getByTestId("domande-procedi"));
    expect(fine.mock.calls[0][0]).toMatchObject({ confirmUsersChange: true, keepPasswords: false });
  });

  it("the same passwords: no box", () => {
    const utenti = [{ conferma: "utenti-sostituiti", utenti_dispositivo: ["admin"], utenti_progetto: ["admin"],
      confronto: true, password_diverse: [] }];
    const { queryByTestId } = render(<FinestraDomandeDeploy domande={utenti} fine={vi.fn()} />);
    expect(queryByTestId("tieni-password")).toBeNull();
  });

  it("«Cancel» sends nothing", () => {
    const fine = vi.fn();
    const { getByTestId } = render(<FinestraDomandeDeploy domande={domande} fine={fine} />);
    fireEvent.click(getByTestId("domande-annulla"));
    expect(fine).toHaveBeenCalledWith(null);
  });
});

// 04-12-2026: the window says which panel receives the deploy.
describe("PannelloDelDeploy", () => {
  const url = "https://sws.soligo.net/dev/wp630-reparto";

  it("shows the name and the address at once, then what the panel says", async () => {
    useAppStore.setState({ remoteUrl: url });
    vi.spyOn(api, "listDevices").mockResolvedValue([]);
    vi.spyOn(api, "remoteGetSystemStatus").mockResolvedValue(
      { hostname: "wp630-a-p3-0d0e0f", runtime_version: "2.28.0-dev.24", active_project: "sws-validator" } as never);
    const { getByTestId } = render(<PannelloDelDeploy />);
    expect(getByTestId("deploy-pannello-nome").textContent).toContain("wp630-reparto");
    expect(getByTestId("deploy-pannello-url").textContent).toBe(url);
    await waitFor(() => expect(getByTestId("deploy-pannello-hostname").textContent).toContain("wp630-a-p3-0d0e0f"));
    expect(getByTestId("deploy-pannello-versione").textContent).toContain("2.28.0-dev.24");
    expect(getByTestId("deploy-pannello-progetto").textContent).toContain("sws-validator");
  });

  it("uses the saved label; a failed read leaves the name and the address", async () => {
    useAppStore.setState({ remoteUrl: url });
    vi.spyOn(api, "listDevices").mockResolvedValue([{ label: "Pannello reparto", url, user: "" }] as never);
    vi.spyOn(api, "remoteGetSystemStatus").mockRejectedValue(new Error("offline"));
    const { getByTestId, queryByTestId } = render(<PannelloDelDeploy />);
    await waitFor(() => expect(getByTestId("deploy-pannello-nome").textContent).toContain("Pannello reparto"));
    expect(queryByTestId("deploy-pannello-hostname")).toBeNull();
  });

  it("is in the window of the questions", () => {
    useAppStore.setState({ remoteUrl: url });
    vi.spyOn(api, "listDevices").mockResolvedValue([]);
    vi.spyOn(api, "remoteGetSystemStatus").mockRejectedValue(new Error("offline"));
    const { getByTestId } = render(<FinestraDomandeDeploy domande={domande} fine={vi.fn()} />);
    expect(getByTestId("deploy-pannello")).toBeTruthy();
  });
});
