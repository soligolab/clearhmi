// The control panel from the remote screen of the cloud (plan
// docs/archive/2026-12-04-deploy-utenti-e-connessione.md, phase F): its calls take
// the `/screen/<panel>` prefix (`/schermo/<panel>` before phase D8), as the
// rest of the page.
import { afterEach, describe, expect, it, vi } from "vitest";
import { getStatus } from "@/control-panel/api";

afterEach(() => {
  vi.unstubAllGlobals();
  window.history.replaceState(null, "", "/");
});

describe("control panel API — the remote screen prefix", () => {
  it("on /screen/<panel>/ the call goes through the tunnel of that panel", async () => {
    window.history.replaceState(null, "", "/screen/wp630-reparto/");
    const fetchMock = vi.fn(async () => new Response("{}", { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);
    await getStatus();
    expect(fetchMock).toHaveBeenCalledWith("/screen/wp630-reparto/api/control-panel");
  });

  it("on the old /schermo/<panel>/ too (a gateway before phase D8)", async () => {
    window.history.replaceState(null, "", "/schermo/wp630-reparto/");
    const fetchMock = vi.fn(async () => new Response("{}", { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);
    await getStatus();
    expect(fetchMock).toHaveBeenCalledWith("/schermo/wp630-reparto/api/control-panel");
  });

  it("on the panel itself the call stays at the root", async () => {
    const fetchMock = vi.fn(async () => new Response("{}", { status: 200 }));
    vi.stubGlobal("fetch", fetchMock);
    await getStatus();
    expect(fetchMock).toHaveBeenCalledWith("/api/control-panel");
  });
});
