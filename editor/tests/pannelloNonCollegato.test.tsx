/** A panel out of the cloud tunnel is not «no active project» (21-12-2026).
 *
 *  A plx800 lost its network. The IDE still said «Connected», and the Viewer
 *  button gave «No active project»: `request()` read every 503 as that. Now
 *  the gateway's 503 carries `panel_offline` (older gateways: the text «il
 *  pannello «X» non è collegato»), and it becomes a PanelOfflineError. The
 *  runtime's own 503s stay NoProjectError. */
import { render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../src/i18n/index";
import i18n from "../src/i18n/index";
import { api, NoProjectError, PANEL_OFFLINE_EVENT, PanelOfflineError, panelOfflineIn } from "../src/api/client";
import { DispositivoCollegato } from "../src/components/DispositivoCollegato";
import { useAppStore } from "../src/store";

afterEach(() => { vi.unstubAllGlobals(); });

function risponde(stato: number, corpo: string) {
  vi.stubGlobal("fetch", vi.fn().mockResolvedValue(new Response(corpo, { status: stato })));
}

const CODICE = JSON.stringify({
  code: "panel_offline", error: "panel_offline", panel: "plx800",
  detail: "il pannello «plx800» non è collegato",
});

describe("the 503 of request()", () => {
  it("the gateway code: PanelOfflineError with the panel and a translated text", async () => {
    risponde(503, CODICE);
    const e = await api.bigliettoSchermo("plx800").catch((x: unknown) => x);
    expect(e).toBeInstanceOf(PanelOfflineError);
    expect(e).not.toBeInstanceOf(NoProjectError);
    expect((e as PanelOfflineError).panel).toBe("plx800");
    expect((e as Error).message).toBe(i18n.t("errors.panelOffline", { panel: "plx800" }));
    expect((e as Error).message).not.toBe("no active project");
  });

  it("the text of a gateway up to 2.29.0-dev.4: the same error", async () => {
    risponde(503, "il pannello «plx800» non è collegato");
    const e = await api.bigliettoSchermo("plx800").catch((x: unknown) => x);
    expect(e).toBeInstanceOf(PanelOfflineError);
    expect((e as PanelOfflineError).panel).toBe("plx800");
  });

  it("the runtime's «no active project» and an empty 503 stay NoProjectError", async () => {
    risponde(503, "no active project");
    expect(await api.getProject().catch((x: unknown) => x)).toBeInstanceOf(NoProjectError);
    risponde(503, "");
    expect(await api.getProject().catch((x: unknown) => x)).toBeInstanceOf(NoProjectError);
  });

  it("the cloud container that reopens stays NoProjectError («restarting»)", async () => {
    risponde(503, "il progetto si sta riaprendo");
    expect(await api.getProject().catch((x: unknown) => x)).toBeInstanceOf(NoProjectError);
  });

  it("the 502 of our runtime with the gateway's 503 inside: PanelOfflineError", async () => {
    risponde(502, `Il dispositivo ha risposto 503 Service Unavailable: ${CODICE}`);
    const e = await api.remoteStatoAggiornamento().catch((x: unknown) => x);
    expect(e).toBeInstanceOf(PanelOfflineError);
    expect((e as PanelOfflineError).panel).toBe("plx800");
    risponde(502, "Il dispositivo ha risposto 503 Service Unavailable: il pannello «plx800» non è collegato");
    expect(await api.remoteStatoAggiornamento().catch((x: unknown) => x)).toBeInstanceOf(PanelOfflineError);
  });

  it("the pull of the project from an offline panel: PanelOfflineError, not «no project»", async () => {
    risponde(502, `Il dispositivo ha risposto 503 Service Unavailable: ${CODICE}`);
    const e = await api.pullRemoteProject().catch((x: unknown) => x);
    expect(e).toBeInstanceOf(PanelOfflineError);
    expect((e as PanelOfflineError).panel).toBe("plx800");
    risponde(502, "Il dispositivo non ha un progetto attivo da scaricare.");
    const n = await api.pullRemoteProject().catch((x: unknown) => x);
    expect(n).not.toBeInstanceOf(PanelOfflineError);
    expect((n as Error).message).toBe("Il dispositivo non ha un progetto attivo da scaricare.");
  });

  it("the error tells the IDE at once, with the panel", async () => {
    const visto = vi.fn();
    const ascolta = (e: Event) => visto((e as CustomEvent).detail);
    window.addEventListener(PANEL_OFFLINE_EVENT, ascolta);
    risponde(503, CODICE);
    await api.bigliettoSchermo("plx800").catch(() => {});
    window.removeEventListener(PANEL_OFFLINE_EVENT, ascolta);
    expect(visto).toHaveBeenCalledWith({ panel: "plx800" });
  });

  it("the name: from the body, else from the path, else none", () => {
    expect(panelOfflineIn("il pannello non è collegato adesso", "/api/pannelli/tc620/rinomina")).toBe("tc620");
    expect(panelOfflineIn("il pannello non è collegato adesso", "/api/remote/system")).toBeNull();
    expect(panelOfflineIn("no active project", "/api/project")).toBeUndefined();
    expect(panelOfflineIn("", "/api/project")).toBeUndefined();
  });
});

describe("the connected panel in the status bar", () => {
  beforeEach(() => {
    useAppStore.setState({ remoteConnected: false, remoteUrl: null, remoteAutenticato: true, remoteReachable: true });
  });

  it("out of the tunnel: not «connected», the name stays", () => {
    useAppStore.getState().setRemoteConnected(true, "https://sws.soligo.net/dev/plx800");
    useAppStore.getState().setRemoteReachable(false);
    render(<DispositivoCollegato />);
    const p = screen.getByTestId("dispositivo-collegato");
    expect(p.getAttribute("data-raggiungibile")).toBe("0");
    expect(p.getAttribute("title")).toBe(i18n.t("header.dispositivoNonCollegatoTitle", { dispositivo: "plx800" }));
    expect(p.textContent).toContain("plx800");
  });

  it("the poll repeats the same connection: the state stays; a new connection starts reachable", () => {
    const st = useAppStore.getState();
    st.setRemoteConnected(true, "https://sws.soligo.net/dev/plx800");
    st.setRemoteReachable(false);
    useAppStore.getState().setRemoteConnected(true, "https://sws.soligo.net/dev/plx800");
    expect(useAppStore.getState().remoteReachable).toBe(false);
    useAppStore.getState().setRemoteConnected(true, "https://sws.soligo.net/dev/wp630");
    expect(useAppStore.getState().remoteReachable).toBe(true);
  });
});
