// The viewer opens the page of the link, `#pagina=<id>` (phase L3 of the
// remote link, 18-12-2026): by id, then by raw name; a missing page opens the
// home page with a short notice.
import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n";
import { api, AuthError, setAuthToken } from "../src/api/client";
import { useAppStore } from "../src/store";
import { RuntimeViewer } from "../src/viewer/RuntimeViewer";
import { _azzeraLink } from "../src/viewer/paginaDalLink";
import type { ProjectInfo } from "../src/types";

vi.mock("@/runtime-view/RuntimeView", () => ({
  RuntimeView: () => <div data-testid="pagina" />,
}));
vi.mock("@/ws/buildWatcher", () => ({ useBuildWatcher: () => {} }));

const progetto = {
  meta: { name: "Casa", version: "1" }, tags: [], sources: [],
  page_layout: { home_page_id: "p-home" },
} as unknown as ProjectInfo;
const pagine = {
  home: { id: "p-home", name: "Home", objects: [] },
  caldaia: { id: "p-caldaia", name: "Caldaia", objects: [] },
};

async function avanza(ms: number) {
  await act(async () => { await vi.advanceTimersByTimeAsync(ms); });
}

beforeAll(async () => { await i18n.changeLanguage("it"); });

describe("the viewer and the page of the link", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    _azzeraLink();
    useAppStore.getState().clearAuth();
    useAppStore.setState({ noActiveProject: false, project: null });
    vi.spyOn(api, "whoami").mockResolvedValue({ username: "", role: "Viewer" } as never);
    vi.spyOn(api, "getProject").mockResolvedValue(progetto);
    vi.spyOn(api, "listSynoptics").mockResolvedValue(["home", "caldaia"]);
    vi.spyOn(api, "getPaginaComposta").mockImplementation(
      async (n: string) => pagine[n as keyof typeof pagine] as never);
    vi.spyOn(api, "listFaceplates").mockResolvedValue([]);
    vi.spyOn(api, "getProjectFingerprint").mockRejectedValue(new AuthError());
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
    setAuthToken(null);
    window.location.hash = "";
  });

  it("opens the page of the id", async () => {
    window.location.hash = "#pagina=p-caldaia";
    render(<RuntimeViewer />);
    await avanza(0);
    expect(useAppStore.getState().currentPageId).toBe("p-caldaia");
    expect(screen.queryByTestId("pagina-link-mancante")).toBeNull();
  });

  it("then the raw name", async () => {
    window.location.hash = "#pagina=Caldaia";
    render(<RuntimeViewer />);
    await avanza(0);
    expect(useAppStore.getState().currentPageId).toBe("p-caldaia");
  });

  it("a missing page: the home page and a short notice", async () => {
    window.location.hash = "#pagina=Sala%20pompe";
    render(<RuntimeViewer />);
    await avanza(0);
    expect(useAppStore.getState().currentPageId).toBe("p-home");
    expect(screen.getByTestId("pagina-link-mancante").textContent)
      .toBe(i18n.t("viewer.paginaDelLinkMancante", { pagina: "Sala pompe" }));
    await avanza(7000);
    expect(screen.queryByTestId("pagina-link-mancante")).toBeNull();
  });

  it("without a link: the home page, as always", async () => {
    render(<RuntimeViewer />);
    await avanza(0);
    expect(useAppStore.getState().currentPageId).toBe("p-home");
  });
});
