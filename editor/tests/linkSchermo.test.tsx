// «Copy link» and the QR of a panel's screen (phase L4 of the remote link,
// 18-12-2026, plan `2026-12-17-link-remoto-al-sinottico`).
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n";
import { api } from "../src/api/client";
import { useAppStore } from "../src/store";
import {
  chiudiFinestraLink,
  copiaEApriLink,
  FinestraLinkHost,
  linkCloud,
  linkLan,
  linkSoloQui,
} from "../src/components/LinkSchermo";
import { HeaderOverflow } from "../src/components/HeaderOverflow";
import { QrCode } from "../src/components/QrCode";
import { ViewerLink } from "../src/components/ViewerLink";
import { Pannelli } from "../src/console/Pannelli";
import { valoreDelLink } from "../src/viewer/paginaDalLink";

beforeAll(async () => { await i18n.changeLanguage("it"); });

let writeText: ReturnType<typeof vi.fn>;
const clipboardOriginale = Object.getOwnPropertyDescriptor(navigator, "clipboard");

beforeEach(() => {
  writeText = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
});

afterEach(() => {
  act(() => chiudiFinestraLink());
  vi.restoreAllMocks();
  if (clipboardOriginale) Object.defineProperty(navigator, "clipboard", clipboardOriginale);
  else delete (navigator as { clipboard?: unknown }).clipboard;
});

const testoDelLink = () => (screen.getByTestId("link-schermo-testo") as HTMLInputElement).value;
/** The link once the viewer answered its `/health` (phase D7). */
const testoDelLinkDopoLaProva = async () =>
  ((await screen.findByTestId("link-schermo-testo")) as HTMLInputElement).value;
/** The viewer answers, or not: the probe of «Copia link» in the local network. */
const viewerRisponde = (ok = true) =>
  vi.spyOn(globalThis, "fetch").mockImplementation(async () =>
    ok ? new Response("ok", { status: 200 }) : Promise.reject(new TypeError("Failed to fetch")));

describe("the two forms of the link", () => {
  it("cloud: the gateway's /open/<panel>, with the page", () => {
    expect(linkCloud("https://sws.soligo.net", "tc620", "p-caldaia"))
      .toBe("https://sws.soligo.net/open/tc620#pagina=p-caldaia");
    expect(linkCloud("https://sws.soligo.net/", "tc620")).toBe("https://sws.soligo.net/open/tc620");
  });

  it("local network: the viewer at the root, with the page", () => {
    expect(linkLan("https://wp630.local:7443", "p1")).toBe("https://wp630.local:7443/#pagina=p1");
    expect(linkLan("https://wp630.local:7443/", null)).toBe("https://wp630.local:7443/");
  });

  it("odd names are encoded, and the viewer reads the page back", () => {
    const link = linkCloud("https://sws.soligo.net", "casa mia", "pagina 1&x=2");
    expect(link).toBe("https://sws.soligo.net/open/casa%20mia#pagina=pagina%201%26x%3D2");
    expect(valoreDelLink(new URL(link).hash)).toBe("pagina 1&x=2");
  });
});

describe("a link to this computer only", () => {
  it("knows the loopback addresses", () => {
    for (const l of ["https://localhost:7443/", "https://127.0.0.1:7443/#pagina=p", "https://[::1]:7443/", "https://x.localhost:7443/"]) {
      expect(linkSoloQui(l)).toBe(true);
    }
    for (const l of ["https://wp630.local:7443/", "https://10.0.1.5:7443/", "https://sws.soligo.net/open/tc620", "not a url"]) {
      expect(linkSoloQui(l)).toBe(false);
    }
  });

  it("the window says that a phone cannot open a localhost link", () => {
    render(<FinestraLinkHost />);
    act(() => copiaEApriLink("https://localhost:7443/#pagina=p1", "lan", "P1"));
    expect(screen.getByTestId("link-schermo-solo-qui")).toBeTruthy();
    act(() => copiaEApriLink("https://wp630.local:7443/#pagina=p1", "lan", "P1"));
    expect(screen.queryByTestId("link-schermo-solo-qui")).toBeNull();
  });
});

describe("the window of the link", () => {
  it("copies at the click and shows the QR, the link in clear and a green bar", async () => {
    render(<FinestraLinkHost />);
    act(() => copiaEApriLink("https://sws.soligo.net/open/tc620#pagina=p1", "cloud", "Caldaia"));
    expect(writeText).toHaveBeenCalledWith("https://sws.soligo.net/open/tc620#pagina=p1");
    expect(await screen.findByTestId("link-schermo-copiato")).toBeTruthy();
    expect(screen.getByTestId("qr-abbinamento")).toBeTruthy();
    expect(testoDelLink()).toBe("https://sws.soligo.net/open/tc620#pagina=p1");
    expect(screen.getByTestId("link-schermo").textContent).toContain("«Caldaia»");
    fireEvent.click(screen.getByTestId("link-schermo-chiudi"));
    expect(screen.queryByTestId("link-schermo")).toBeNull();
  });

  it("a refused copy: the link stays to copy by hand, and «Copia» tries again", async () => {
    writeText.mockRejectedValueOnce(new Error("denied"));
    render(<FinestraLinkHost />);
    act(() => copiaEApriLink("https://wp630.local:7443/", "lan"));
    expect(await screen.findByTestId("link-schermo-a-mano")).toBeTruthy();
    expect(screen.getByTestId("link-schermo").textContent).toContain("pagina iniziale");
    fireEvent.click(screen.getByTestId("link-schermo-copia"));
    expect(await screen.findByTestId("link-schermo-copiato")).toBeTruthy();
    expect(writeText).toHaveBeenCalledTimes(2);
  });

  it("no clipboard (an http page): by hand, without an error", async () => {
    delete (navigator as { clipboard?: unknown }).clipboard;
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: undefined });
    render(<FinestraLinkHost />);
    act(() => copiaEApriLink("https://wp630.local:7443/", "lan"));
    expect(await screen.findByTestId("link-schermo-a-mano")).toBeTruthy();
  });

  it("a late answer of the clipboard does not reopen a closed window", async () => {
    let risolvi: () => void = () => {};
    writeText.mockReturnValueOnce(new Promise<void>((r) => { risolvi = r; }));
    render(<FinestraLinkHost />);
    act(() => copiaEApriLink("https://a/", "lan"));
    act(() => chiudiFinestraLink());
    await act(async () => { risolvi(); await Promise.resolve(); });
    expect(screen.queryByTestId("link-schermo")).toBeNull();
  });
});

describe("«Copia link» next to the Viewer button", () => {
  const pagine = [
    { id: "p-home", name: "Home", objects: [] },
    { id: "p-caldaia", name: "Caldaia", objects: [] },
    { id: "fp-motore", name: "Motore", objects: [], kind: "faceplate" },
    { id: "w-ricetta", name: "Ricetta", objects: [], finestra: { modale: true } },
  ];
  const conPagina = (id: string) =>
    useAppStore.setState({ pages: pagine as never, currentPageId: id, remoteConnected: false, remoteUrl: null });

  it("a panel in the local network: its viewer, on the page open in the editor", async () => {
    vi.spyOn(api, "remoteStatus").mockResolvedValue({ connected: true, url: "https://wp630.local:7444" } as never);
    const sonda = viewerRisponde();
    conPagina("p-caldaia");
    render(<><ViewerLink /><FinestraLinkHost /></>);
    await waitFor(() => expect(screen.getByTestId("header-viewer").title).toContain("wp630.local:7443"));
    fireEvent.click(screen.getByTestId("header-copia-link"));
    expect(await testoDelLinkDopoLaProva()).toBe("https://wp630.local:7443/#pagina=p-caldaia");
    expect(sonda).toHaveBeenCalledWith("https://wp630.local:7443/health", expect.anything());
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("https://wp630.local:7443/#pagina=p-caldaia"));
  });

  it("no viewer behind the IDE (start_editor.sh): nothing copied, and the window says why (phase D7)", async () => {
    vi.spyOn(api, "remoteStatus").mockResolvedValue({ connected: false } as never);
    const sonda = viewerRisponde(false);
    conPagina("p-caldaia");
    render(<><ViewerLink /><FinestraLinkHost /></>);
    fireEvent.click(await screen.findByTestId("header-copia-link"));
    const avviso = await screen.findByTestId("link-schermo-non-raggiungibile");
    expect(sonda).toHaveBeenCalled();
    expect(writeText).not.toHaveBeenCalled();
    // No link and no QR to read: they would open nothing.
    expect(screen.queryByTestId("link-schermo-testo")).toBeNull();
    expect(screen.queryByTestId("qr-abbinamento")).toBeNull();
    expect(screen.queryByTestId("link-schermo-copiato")).toBeNull();
    const indirizzo = String(sonda.mock.calls[0][0]).replace(/\/health$/, "");
    expect(avviso.textContent).toBe(i18n.t("linkSchermo.nonRaggiungibile", { url: indirizzo }));
    // «Riprova» with the viewer up: the link is checked again, then copied.
    sonda.mockImplementation(async () => new Response("ok", { status: 200 }));
    fireEvent.click(screen.getByTestId("link-schermo-riprova"));
    expect(await screen.findByTestId("link-schermo-copiato")).toBeTruthy();
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(testoDelLink()).toContain("#pagina=p-caldaia");
  });

  it("a viewer that answers with an error is not reachable either", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response("no", { status: 503 }));
    render(<FinestraLinkHost />);
    act(() => copiaEApriLink("https://wp630.local:7443/", "lan", null, "https://wp630.local:7443"));
    expect(screen.getByTestId("link-schermo-in-prova")).toBeTruthy();
    expect(await screen.findByTestId("link-schermo-non-raggiungibile")).toBeTruthy();
    expect(writeText).not.toHaveBeenCalled();
  });

  it("a panel of the cloud: the gateway's /open link", async () => {
    const origine = window.location.origin;
    vi.spyOn(api, "remoteStatus").mockResolvedValue({ connected: true, url: `${origine}/dev/tc620` } as never);
    conPagina("p-caldaia");
    render(<><ViewerLink /><FinestraLinkHost /></>);
    await screen.findByTestId("apri-schermo-remoto");
    fireEvent.click(screen.getByTestId("header-copia-link"));
    expect(testoDelLink()).toBe(`${origine}/open/tc620#pagina=p-caldaia`);
    // The QR carries the same `/open/` link (decision 15, phase D8): its
    // drawing is the one of that text.
    const disegno = (el: Element) => el.querySelector("path")?.getAttribute("d");
    const qr = screen.getByTestId("qr-abbinamento");
    const { container } = render(<QrCode text={`${origine}/open/tc620#pagina=p-caldaia`} />);
    expect(disegno(qr)).toBe(disegno(container));
    const { container: vecchio } = render(<QrCode text={`${origine}/apri/tc620#pagina=p-caldaia`} />);
    expect(disegno(qr)).not.toBe(disegno(vecchio));
  });

  it("a faceplate or a window page open in the editor: the link opens the home", async () => {
    vi.spyOn(api, "remoteStatus").mockResolvedValue({ connected: true, url: "https://wp630.local:7444" } as never);
    viewerRisponde();
    for (const id of ["fp-motore", "w-ricetta"]) {
      conPagina(id);
      const { unmount } = render(<><ViewerLink /><FinestraLinkHost /></>);
      await waitFor(() => expect(screen.getByTestId("header-viewer").title).toContain("wp630.local:7443"));
      fireEvent.click(screen.getByTestId("header-copia-link"));
      expect(await testoDelLinkDopoLaProva()).toBe("https://wp630.local:7443/");
      act(() => chiudiFinestraLink());
      unmount();
    }
  });
});

describe("«Copia link» in the «⋯» menu of a narrow header", () => {
  it("is an item under Viewer, and its window stays when the menu closes", async () => {
    vi.spyOn(api, "remoteStatus").mockResolvedValue({ connected: true, url: "https://wp630.local:7444" } as never);
    viewerRisponde();
    useAppStore.setState({
      pages: [{ id: "p1", name: "Uno", objects: [] }] as never, currentPageId: "p1", remoteConnected: false, remoteUrl: null,
    });
    render(<><HeaderOverflow /><FinestraLinkHost /></>);
    fireEvent.click(screen.getByTestId("header-overflow"));
    await waitFor(() => expect(screen.getByTestId("header-viewer").title).toContain("wp630.local:7443"));
    const voce = screen.getByTestId("header-copia-link");
    expect(voce.hasAttribute("data-hdr-btn")).toBe(false);
    fireEvent.mouseDown(voce);
    fireEvent.click(voce);
    expect(await testoDelLinkDopoLaProva()).toBe("https://wp630.local:7443/#pagina=p1");
    // A click in the window is outside the menu: the menu closes, the window stays.
    fireEvent.mouseDown(screen.getByTestId("link-schermo-testo"));
    await waitFor(() => expect(screen.queryByTestId("header-viewer")).toBeNull());
    expect(screen.getByTestId("link-schermo")).toBeTruthy();
  });
});

describe("Console → Pannelli: «Copia link»", () => {
  it("on an active panel with the screen on, also when it is away; never on a screen turned off", async () => {
    const riga = { azienda: "-", stato: "attivo", abbinato_ms: 1, ultimo_ms: 1 };
    vi.spyOn(api, "pannelliAmministrazione").mockResolvedValue({
      abbinati: [
        { ...riga, nome: "acceso", hw: "h1", collegato: true },
        { ...riga, nome: "lontano", hw: "h2", collegato: false },
        { ...riga, nome: "spento", hw: "h3", collegato: true, schermo_spento: true },
        { ...riga, nome: "sospeso", hw: "h4", collegato: true, stato: "sospeso" },
      ],
      dichiarati: [],
      in_attesa: 0,
    } as never);
    vi.spyOn(api, "amministrazioneRisorse").mockResolvedValue({ aziende: [] } as never);
    render(<Pannelli />);
    const pulsante = await screen.findByTestId("schermo-link-acceso");
    expect(screen.getByTestId("schermo-link-lontano")).toBeTruthy();
    expect(screen.queryByTestId("schermo-link-spento")).toBeNull();
    expect(screen.queryByTestId("schermo-link-sospeso")).toBeNull();
    fireEvent.click(pulsante);
    expect(testoDelLink()).toBe(`${window.location.origin}/open/acceso`);
    expect(screen.getByTestId("qr-abbinamento")).toBeTruthy();
  });
});
