// The deploy on save from the local IDE (collaudo of the dev.52 on the PLX800,
// 18-12-2026): the green bar said «the changes apply now», then the window of
// the deploy refusal opened at every Save. A block on a deploy started by a
// save does not open a window: the save bar and the chip next to Deploy say it.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/api/client", () => ({
  api: {
    saveSynoptic: vi.fn(async () => {}),
    deleteSynoptic: vi.fn(async () => {}),
    updateFunctions: vi.fn(async () => {}),
    updateCustomSymbols: vi.fn(async () => {}),
    deployToRuntime: vi.fn(),
  },
  ProjectChangedError: class extends Error {},
  setAuthToken: vi.fn(),
  getAuthToken: () => null,
}));

import "@/i18n";
import { api } from "@/api/client";
import { rispondi } from "@/finestraAvviso/finestraAvviso";
import { useAppStore } from "@/store";
import type { SynopticPage } from "@/types";

const stato = () => useAppStore.getState();
const pagina: SynopticPage = { id: "a", name: "Home", objects: [] };

const risposta428 = (corpo: unknown) =>
  new Response(JSON.stringify(corpo), { status: 428, headers: { "Content-Type": "application/json" } });

/** The deploy on save does not await: wait for it to end. */
async function fineDeploy() {
  await vi.waitFor(() => {
    if (stato().remoteDeployStatus === "syncing" || stato().deployDopoSalvataggio === "in-corso") throw new Error("still running");
  });
}

describe("the deploy on save, connected to a panel", () => {
  let fine: (() => void) | null = null;
  beforeEach(() => {
    vi.clearAllMocks();
    useAppStore.setState({
      project: null, pages: [pagina], currentPageId: "a", past: [], future: [],
      pagesRev: 1, savedPagesRev: 0, persistedPageNames: ["Home"], pendingSections: {}, authRole: "Admin",
      remoteConnected: true, deployAlSalvataggio: true,
      remoteDeployStatus: "idle", remoteDeployErrore: null, deployDopoSalvataggio: null,
    });
  });
  afterEach(() => { fine?.(); fine = null; });

  it("a block opens no window, at any Save: the bar and the chip say it, with the way", async () => {
    const r = rispondi(undefined);
    fine = r.ferma;
    vi.mocked(api.deployToRuntime).mockImplementation(async () => risposta428({ conferma: "project-session" }));
    for (let i = 0; i < 2; i++) {
      useAppStore.setState({ pagesRev: stato().pagesRev + 1 });
      await stato().saveAll();
      await fineDeploy();
    }
    expect(api.deployToRuntime).toHaveBeenCalledTimes(2);
    expect(vi.mocked(api.deployToRuntime).mock.calls[0][0]).toMatchObject({ mode: "hot", replaceUsers: false });
    expect(r.chiamate).toHaveLength(0);
    expect(stato().deployDopoSalvataggio).toBe("errore");
    expect(stato().remoteDeployStatus).toBe("error");
    expect(stato().remoteDeployErrore).toMatch(/deploy a caldo|hot deploy/i);
  });

  it("a deploy that went says so: the bar may say the changes apply on the panel", async () => {
    vi.mocked(api.deployToRuntime).mockImplementation(async () => new Response("🚀 Deploy a caldo completato!\n"));
    await stato().saveAll();
    await fineDeploy();
    expect(stato().deployDopoSalvataggio).toBe("ok");
    expect(stato().remoteDeployErrore).toBeNull();
  });

  it("a hot deploy the panel refuses is an error, not a confirmation", async () => {
    vi.mocked(api.deployToRuntime).mockImplementation(async () =>
      new Response("Deploy a caldo: solo le differenze…\n✗ Deploy a caldo non possibile: orientamento diverso. Usa «Deploy con riavvio».\n"));
    await stato().saveAll();
    await fineDeploy();
    expect(stato().deployDopoSalvataggio).toBe("errore");
    expect(stato().remoteDeployErrore).toMatch(/Deploy con riavvio/);
  });

  it("the deploy from the button still says the block in a window", async () => {
    const r = rispondi(undefined);
    fine = r.ferma;
    useAppStore.setState({ pagesRev: 0, savedPagesRev: 0 });
    vi.mocked(api.deployToRuntime).mockImplementation(async () => risposta428({ conferma: "project-session" }));
    await stato().deployOra(false, "restart");
    expect(r.chiamate).toHaveLength(1);
    expect(r.chiamate[0].tipo).toBe("avviso");
    expect(stato().deployDopoSalvataggio).toBe("fermo");
  });
});
