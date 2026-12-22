import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, beforeEach, vi } from "vitest";
import i18n from "../src/i18n";

const { certificati, dimenticaImpronta, getTlsStatus, remoteGetTlsStatus } = vi.hoisted(() => ({
  certificati: vi.fn(),
  dimenticaImpronta: vi.fn().mockResolvedValue(undefined),
  getTlsStatus: vi.fn().mockResolvedValue({ enabled: true }),
  remoteGetTlsStatus: vi.fn().mockResolvedValue({ enabled: true }),
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, certificati, dimenticaImpronta, getTlsStatus, remoteGetTlsStatus } };
});

import { CertificatiTab, groupKnownHosts, impronteBreve } from "../src/config/schede/CertificatiTab";
import { useAppStore } from "../src/store";
import type { InventarioCertificati } from "../src/api/client";
import { rispondi } from "../src/finestraAvviso/finestraAvviso";

/** La vista dei certificati (decisioni 3 e 8 del piano dei certificati): una
 *  colonna per lato, e ogni colonna parla **col suo** lato — con un pannello
 *  collegato, un «Dimentica» nella colonna locale non deve finire sul pannello. */
const vuoto = { disponibile: true, righe: [] };
function inventario(chiave: string): InventarioCertificati {
  return {
    tls: null,
    dispositivi: { disponibile: true, righe: [{ chiave, impronta: "sha256:" + "ab".repeat(32), visto_il_ms: 1 }] },
    mqtt: vuoto,
    viewer_lvgl: { disponibile: false, righe: [] },
    opcua_client: [],
    opcua_server: null,
    ssh: { known_hosts: [], chiave_progetto: null },
  };
}

describe("Sicurezza → Certificati", () => {
  let risposte: ReturnType<typeof rispondi>;
  beforeEach(() => {
    vi.clearAllMocks();
    certificati.mockImplementation((remoto: boolean) => Promise.resolve(inventario(remoto ? "remoto:7444" : "locale:8444")));
    risposte = rispondi(true);
  });
  afterEach(() => risposte.ferma());

  it("senza pannello collegato c'è una colonna sola", async () => {
    useAppStore.setState({ remoteConnected: false });
    render(<CertificatiTab />);
    await screen.findByText("locale:8444");
    expect(screen.getByTestId("colonna-istanza")).toBeTruthy();
    expect(screen.queryByTestId("colonna-dispositivo")).toBeNull();
    expect(certificati).toHaveBeenCalledWith(false);
    // Questa istanza non è mai un pannello (l'IDE non gira sul pannello):
    // niente «quadlet 6», che vale solo per la colonna del dispositivo.
    expect(screen.getByText(i18n.t("certificati.viewerNonQui"))).toBeTruthy();
    expect(screen.queryByText(i18n.t("certificati.viewerAssente"))).toBeNull();
  });

  it("col pannello collegato le colonne sono due, e «Dimentica» va al suo lato", async () => {
    useAppStore.setState({ remoteConnected: true, remoteUrl: "https://pannello:7444" });
    render(<CertificatiTab />);
    await screen.findByText("remoto:7444");
    await screen.findByText("locale:8444");
    const [locale, remoto] = screen.getAllByText(i18n.t("certificati.dimentica"));
    fireEvent.click(remoto);
    await waitFor(() => expect(dimenticaImpronta).toHaveBeenCalledWith(true, "dispositivi", "remoto:7444"));
    fireEvent.click(locale);
    await waitFor(() => expect(dimenticaImpronta).toHaveBeenCalledWith(false, "dispositivi", "locale:8444"));
    // La conferma nomina la chiave che si dimentica.
    expect(risposte.chiamate.map((r) => r.tipo === "conferma" && r.testo)).toEqual([
      i18n.t("certificati.dimenticaConferma", { chiave: "remoto:7444" }),
      i18n.t("certificati.dimenticaConferma", { chiave: "locale:8444" }),
    ]);
  });

  it("se la conferma si annulla, l'impronta resta", async () => {
    risposte.ferma();
    risposte = rispondi(false);
    useAppStore.setState({ remoteConnected: false });
    render(<CertificatiTab />);
    await screen.findByText("locale:8444");
    fireEvent.click(screen.getByText(i18n.t("certificati.dimentica")));
    await waitFor(() => expect(risposte.chiamate).toHaveLength(1));
    expect(dimenticaImpronta).not.toHaveBeenCalled();
  });

  it("nel cloud la colonna del pannello porta il suo nome, non quello del gateway", async () => {
    useAppStore.setState({ remoteConnected: true, remoteUrl: "https://sws.soligo.net/dev/tc620-casa" });
    render(<CertificatiTab />);
    await screen.findByText("remoto:7444");
    expect(screen.getByText(i18n.t("certificati.dispositivo", { host: "tc620-casa" }))).toBeTruthy();
    // La colonna di questa istanza non è un pannello: niente «quadlet 6».
    expect(screen.getByText(i18n.t("certificati.viewerNonQui"))).toBeTruthy();
  });

  it("groups the SSH hosts and only counts the hashed ones", async () => {
    const lines = ["(nascosto) ssh-rsa", "10.0.0.5 ssh-ed25519", "(nascosto) ssh-rsa", "10.0.0.5 ssh-rsa"];
    expect(groupKnownHosts(lines)).toEqual({ hosts: [{ host: "10.0.0.5", types: ["ssh-ed25519", "ssh-rsa"] }], hashed: 2 });
    const inv = inventario("locale:8444");
    certificati.mockResolvedValue({ ...inv, ssh: { known_hosts: lines, chiave_progetto: null } });
    useAppStore.setState({ remoteConnected: false });
    render(<CertificatiTab />);
    expect(await screen.findByText("10.0.0.5 — ssh-ed25519, ssh-rsa")).toBeTruthy();
    expect(screen.getByText(i18n.t("certificati.sshHashed", { count: 2 }))).toBeTruthy();
    expect(screen.queryByText(/nascosto/)).toBeNull();
  });

  it("l'impronta si abbrevia a quattro gruppi", () => {
    expect(impronteBreve("sha256:0123456789abcdef0123")).toBe("0123 4567 89ab cdef …");
  });
});
