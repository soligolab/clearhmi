import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, beforeEach, vi } from "vitest";

vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api,
    projectFindings: vi.fn().mockResolvedValue([
      { severity: "warning", message: "the alarm `a1` points to a tag that does not exist", path: "alarms[0]" },
    ]) } };
});

import { StatusBar } from "../src/components/StatusBar";
import { useAppStore } from "../src/store";
import { api } from "../src/api/client";

/** Collaudo of phase 2c (10-12-2026): the status bar showed «No warnings» when
 *  a project opened, because the component that read the warnings was shown
 *  only when warnings already existed. */
describe("the status bar reads the project warnings when a project opens", () => {
  beforeEach(() => {
    try { localStorage.clear(); } catch { /* jsdom without storage */ }
    vi.mocked(api.projectFindings).mockClear();
    useAppStore.setState({
      project: { meta: { name: "p", version: "1" }, tags: [] } as never,
      pages: [], rilieviProgetto: [], appMode: "edit", authRole: "Admin",
    });
  });

  it("asks the server once, and shows the warning", async () => {
    render(<StatusBar mode="edit" onOpenLog={() => {}} />);
    await waitFor(() => expect(api.projectFindings).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(useAppStore.getState().rilieviProgetto).toHaveLength(1));
    expect(screen.getByTestId("status-warnings").textContent).not.toMatch(/No warnings|Nessun avviso/);
  });
});
