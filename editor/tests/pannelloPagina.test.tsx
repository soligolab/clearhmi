/** Il pannello destro senza selezione (05-11-2026, maintainer: «il menù a destra
 *  per le voci di PAGES è un menù unico e ingarbugliato, non si capisce cosa è
 *  relativo alla pagina e cosa generale per il progetto»): una voce per gruppo
 *  della pagina, e le impostazioni del progetto nella loro finestra. */
import { render, screen, fireEvent, act, cleanup } from "@testing-library/react";
import type React from "react";
import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import "../src/i18n";
import { useAppStore } from "../src/store";
import { api } from "../src/api/client";
import { GRUPPI_PAGINA, PageProps, PannelloDestro, RiepilogoProgetto } from "../src/editor/EditorShell";
import { ImpostazioniProgettoTab } from "../src/config/schede/ImpostazioniProgettoTab";
import { salvaLayout } from "../src/formatoProgettoAzioni";
import { PREFISSO_MEMORIA } from "../src/editor/stilePannelli";
import { FinestraAvviso } from "../src/finestraAvviso/FinestraAvviso";
import { DeviceScreenSettings } from "../src/editor/DeviceScreenSettings";
import { svuotaCoda } from "../src/finestraAvviso/finestraAvviso";
import type { PageLayoutConfig, SynopticPage } from "../src/types";

const pagina = { id: "p1", name: "Home", objects: [], width: 1280, height: 800, background: "#0f172a" } as unknown as SynopticPage;

function Pannello({ id = "p1", cornice = false, piede }: { id?: string; cornice?: boolean; piede?: React.ReactNode }) {
  return (
    <PannelloDestro larghezza={300} onRidimensiona={() => {}} titolo="Proprietà" tipo="" gruppiVisibili={GRUPPI_PAGINA}
      aSezioni chiaveOggetto={`pagina:${id}`} bloccato={false} piede={piede}>
      <PageProps name="Home" background="#0f172a" width={1280} height={800} sizeMode="fixed" offPageCount={0}
        pageId={id} cornice={cornice} onChange={() => {}} />
    </PannelloDestro>
  );
}

beforeEach(() => {
  try { localStorage.clear(); } catch { /* jsdom senza storage */ }
  useAppStore.setState({ disposizioneIde: "vscode" });
});
afterEach(async () => {
  await act(async () => { svuotaCoda(); });
  cleanup();
  useAppStore.setState({ disposizioneIde: "classica" });
  vi.restoreAllMocks();
});

describe("i rami della pagina", () => {
  it("la barra ha le voci della pagina che hanno qualcosa: Pagina e Sfondo", () => {
    render(<Pannello />);
    const voci = screen.getAllByRole("tab").map((b) => b.getAttribute("data-testid"));
    expect(voci).toEqual(["attivita-pagina", "attivita-sfondo"]);
  });

  it("una voce alla volta: Sfondo mostra i colori e non la misura", () => {
    render(<Pannello />);
    expect(screen.getByTestId("sezione-misura")).toBeTruthy();
    expect(screen.queryByTestId("sezione-sfondoColori")).toBeNull();
    fireEvent.click(screen.getByTestId("attivita-sfondo"));
    expect(screen.getByTestId("sezione-sfondoColori")).toBeTruthy();
    expect(screen.queryByTestId("sezione-misura")).toBeNull();
  });

  it("nella pagina non c'è più niente del progetto", () => {
    render(<Pannello />);
    fireEvent.click(screen.getByTestId("attivita-pagina"));
    expect(screen.queryByTestId("apri-scala-risoluzione")).toBeNull();
    expect(screen.queryByText(/Sizing mode|Dimensionamento/)).toBeNull();
  });
});

describe("i difetti trovati dalla revisione del 05-11-2026", () => {
  it("colonna chiusa e poi un'altra pagina: la barra ha ancora le voci, e un clic la riapre", () => {
    const r = render(<Pannello />);
    fireEvent.click(screen.getByTestId("attivita-pagina"));
    expect(screen.queryByTestId("sezione-misura")).toBeNull();
    r.rerender(<Pannello id="p2" />);
    expect(screen.getAllByRole("tab").length).toBeGreaterThan(0);
    fireEvent.click(screen.getAllByRole("tab")[0]);
    expect(screen.getByTestId("sezione-misura")).toBeTruthy();
  });

  it("colonna chiusa in memoria al ricaricamento: la barra non è vuota", () => {
    localStorage.setItem(PREFISSO_MEMORIA + "destra.vscodeChiusa", "1");
    render(<Pannello />);
    expect(screen.getAllByRole("tab").length).toBeGreaterThan(0);
  });

  it("un ramo che perde le sue sezioni sparisce dalla barra", () => {
    const r = render(<Pannello />);
    expect(screen.getAllByRole("tab").map((b) => b.dataset.testid)).toContain("attivita-sfondo");
    // Una cornice non ha sfondo: la stessa pagina che diventa cornice perde il ramo.
    r.rerender(<Pannello cornice />);
    expect(screen.getAllByRole("tab").map((b) => b.dataset.testid)).not.toContain("attivita-sfondo");
  });

  it("il ramo scelto sulla pagina ha la sua memoria, e non tocca quello degli oggetti", () => {
    localStorage.setItem(PREFISSO_MEMORIA + "destra.ramo", "aspetto");
    render(<Pannello />);
    fireEvent.click(screen.getByTestId("attivita-sfondo"));
    expect(localStorage.getItem(PREFISSO_MEMORIA + "destra.ramoPagina")).toBe("sfondo");
    expect(localStorage.getItem(PREFISSO_MEMORIA + "destra.ramo")).toBe("aspetto");
  });

  it("il piede sta in fondo alla colonna", () => {
    render(<Pannello piede={<div data-testid="piede" />} />);
    expect((screen.getByTestId("piede").parentElement as HTMLElement).style.order).toBe("10000");
  });

  it("due scritture del page_layout di fila: la seconda parte dal risultato della prima", async () => {
    useAppStore.setState({ project: { meta: { name: "prova" }, page_layout: { size_mode: "fixed" } } as never });
    const scrivi = vi.spyOn(api, "updatePageLayout").mockResolvedValue(undefined as never);
    await Promise.all([
      salvaLayout((b) => ({ size_mode: "fixed", ...b, home_page_id: "p1" })),
      salvaLayout((b) => ({ size_mode: "fixed", ...b, hide_viewer_chrome: true })),
    ]);
    expect(scrivi.mock.calls[1][0]).toMatchObject({ home_page_id: "p1", hide_viewer_chrome: true });
  });
});

// 04-12-2026: the window became the page Configuration → Project → Project settings.
describe("la pagina «Impostazioni progetto»", () => {
  const layout: PageLayoutConfig = {
    size_mode: "fixed", default_width: 1280, default_height: 800, cornice_predefinita: "c1", page_tree: undefined,
  } as PageLayoutConfig;

  beforeEach(() => {
    useAppStore.setState({
      project: { meta: { name: "prova" }, page_layout: layout, target: { kind: "web" } } as never,
      pages: [pagina], authRole: "Admin",
    });
  });

  it("ogni campo scrive subito il page_layout intero; lo schermo del dispositivo sta nella stessa pagina", async () => {
    const scrivi = vi.spyOn(api, "updatePageLayout").mockResolvedValue(undefined as never);
    render(<ImpostazioniProgettoTab scheda="impostazioni" />);
    expect(screen.getByTestId("scheda-impostazioni-progetto")).toBeTruthy();
    const home = screen.getAllByRole("combobox").find((c) => [...(c as HTMLSelectElement).options].some((o) => o.value === "p1")) as HTMLSelectElement;
    await act(async () => { fireEvent.change(home, { target: { value: "p1" } }); });
    expect(scrivi).toHaveBeenCalledTimes(1);
    // Il resto del page_layout viaggia con lui: il server lo sostituisce intero.
    expect(scrivi.mock.calls[0][0]).toMatchObject({ home_page_id: "p1", default_width: 1280, cornice_predefinita: "c1" });
    expect(useAppStore.getState().project?.page_layout?.home_page_id).toBe("p1");
    // «Full-screen viewer» and the control panel are here too: one place.
    expect(screen.getByRole("checkbox", { name: /full-screen|tutto schermo/i })).toBeTruthy();
    expect(screen.getByTestId("control-panel-settings")).toBeTruthy();
  });

  it("chi non è Admin vede la pagina con i campi spenti", () => {
    useAppStore.setState({ authRole: "Operator" });
    render(<ImpostazioniProgettoTab scheda="impostazioni" />);
    expect(screen.getByTestId("impostazioni-solo-admin")).toBeTruthy();
    expect((screen.getByRole("checkbox", { name: /full-screen|tutto schermo/i }) as HTMLInputElement).matches(":disabled")).toBe(true);
  });

  it("il bottone del pannello della pagina apre la scheda", () => {
    useAppStore.setState({ appMode: "edit" });
    render(<RiepilogoProgetto />);
    fireEvent.click(screen.getByTestId("apri-impostazioni-progetto"));
    expect(useAppStore.getState().appMode).toBe("config");
    expect(useAppStore.getState().configTab).toBe("impostazioni");
  });

  it("the summary says the project size is for new pages, and gives the open page size when it differs", () => {
    useAppStore.setState({
      project: { meta: { name: "prova" }, page_layout: { size_mode: "fixed", default_width: 1280, default_height: 800 },
        target: { kind: "web" } } as never,
    });
    const { unmount } = render(<RiepilogoProgetto pageWidth={1200} pageHeight={800} />);
    expect(screen.getByTestId("riepilogo-progetto").textContent).toMatch(/(New pages|Pagine nuove): 1280×800/);
    expect(screen.getByTestId("riepilogo-misura-pagina").textContent).toMatch(/(This page|Questa pagina): 1200×800/);
    unmount();
    render(<RiepilogoProgetto pageWidth={1280} pageHeight={800} />);
    expect(screen.queryByTestId("riepilogo-misura-pagina")).toBeNull();
  });

  it("device leaf: full screen writes the whole page_layout", async () => {
    const scrivi = vi.spyOn(api, "updatePageLayout").mockResolvedValue(undefined as never);
    render(<DeviceScreenSettings />);
    await act(async () => { fireEvent.click(screen.getByRole("checkbox", { name: /full-screen|tutto schermo/i })); });
    expect(scrivi.mock.calls[0][0]).toMatchObject({ hide_viewer_chrome: true, default_width: 1280, cornice_predefinita: "c1" });
    expect(useAppStore.getState().project?.page_layout?.hide_viewer_chrome).toBe(true);
  });

  it("device leaf: a brightness set on the device says it wins over the project's", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(JSON.stringify({ enabled: true, pin: "device", brightness: 60 }), { status: 200 }));
    render(<DeviceScreenSettings />);
    expect((await screen.findByTestId("device-brightness-override")).textContent).toContain("60 %");
  });

  it("device leaf: no device brightness, no line", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(JSON.stringify({ enabled: true, pin: "device", brightness: null }), { status: 200 }));
    render(<DeviceScreenSettings />);
    await act(async () => {});
    expect(screen.queryByTestId("device-brightness-override")).toBeNull();
  });

  it("control panel: the device PIN warns, a project PIN replaces it, reset goes back", async () => {
    const put = vi.spyOn(api, "updateControlPanel").mockResolvedValue(undefined as never);
    render(<DeviceScreenSettings />);
    expect(screen.getByTestId("control-panel-pin-warning")).toBeTruthy();
    const save = screen.getByTestId("control-panel-pin-save") as HTMLButtonElement;
    // Only what the device keypad types: a "g" is dropped, five characters are not enough.
    fireEvent.change(screen.getByTestId("control-panel-pin"), { target: { value: "12ab9g" } });
    expect(save.disabled).toBe(true);
    fireEvent.change(screen.getByTestId("control-panel-pin"), { target: { value: "12AB9F" } });
    await act(async () => { fireEvent.click(save); });
    expect(put).toHaveBeenLastCalledWith({ enabled: true, pin: "12ab9f" });
    expect(screen.getByTestId("control-panel-pin-state")).toBeTruthy();
    expect(screen.queryByTestId("control-panel-pin-warning")).toBeNull();
    // The gesture goes off, the button stays on: the master stays on, the PIN is not sent again.
    await act(async () => { fireEvent.click(screen.getByTestId("control-panel-gesture")); });
    expect(put).toHaveBeenLastCalledWith({ enabled: true, gesture_enabled: false, button_enabled: true });
    expect(useAppStore.getState().project?.control_panel).toEqual({
      enabled: true, gesture_enabled: false, pin_hash: "********",
    });
    // Both off: the master goes off, and the PIN is still there.
    await act(async () => { fireEvent.click(screen.getByTestId("control-panel-button")); });
    expect(put).toHaveBeenLastCalledWith({ enabled: false, gesture_enabled: false, button_enabled: false });
    expect(useAppStore.getState().project?.control_panel).toEqual({
      enabled: false, gesture_enabled: false, button_enabled: false, pin_hash: "********",
    });
    // One of them back on: the master follows, the other stays off.
    await act(async () => { fireEvent.click(screen.getByTestId("control-panel-gesture")); });
    expect(put).toHaveBeenLastCalledWith({ enabled: true, gesture_enabled: true, button_enabled: false });
    await act(async () => { fireEvent.click(screen.getByTestId("control-panel-pin-reset")); });
    expect(put).toHaveBeenLastCalledWith({ enabled: true, reset_pin: true });
    expect(screen.getByTestId("control-panel-pin-warning")).toBeTruthy();
  });

  it("passare a LVGL chiede conferma nella Finestra di avviso, e Annulla non cambia niente", async () => {
    const target = vi.spyOn(api, "updateProjectTarget").mockResolvedValue(undefined as never);
    render(<><ImpostazioniProgettoTab scheda="impostazioni" /><FinestraAvviso /></>);
    const motore = screen.getAllByRole("combobox").find((c) => (c as HTMLSelectElement).value === "web") as HTMLSelectElement;
    await act(async () => { fireEvent.change(motore, { target: { value: "lvgl_wayland" } }); });
    expect(screen.getByTestId("finestra-avviso").getAttribute("data-tipo")).toBe("conferma");
    await act(async () => { fireEvent.click(screen.getByTestId("finestra-avviso-annulla")); });
    expect(target).not.toHaveBeenCalled();
    // E confermando il motore cambia.
    await act(async () => { fireEvent.change(motore, { target: { value: "lvgl_wayland" } }); });
    await act(async () => { fireEvent.click(screen.getByTestId("finestra-avviso-ok")); });
    expect(target).toHaveBeenCalledWith(expect.objectContaining({ kind: "lvgl_wayland" }));
  });
});
