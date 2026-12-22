import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, expect, it, beforeEach, vi } from "vitest";

vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api,
    getProject: vi.fn().mockResolvedValue({ meta: { name: "p", version: "1" }, tags: [{ id: "a", data_type: "f64" }] }),
    importTagsCsv: vi.fn().mockResolvedValue({ imported: 1, tipi: 0 }),
    projectFindings: vi.fn().mockResolvedValue([
      { severity: "warning", message: "the write role for `ghost` points to a leaf that does not exist", path: "tags[0]" },
    ]),
    listRecipes: vi.fn().mockResolvedValue([]),
    listUsers: vi.fn().mockResolvedValue([]),
    buildStato: vi.fn().mockResolvedValue({ repo: false }) } };
});

import { TagsTab } from "../src/config/schede/TagsTab";
import { useAppStore } from "../src/store";
import { api } from "../src/api/client";

/** Defect 16 of sws-validator (03-12-2026): the import of the CSV writes to
 *  the server without `saveAll`, and the badge △ in the header kept the
 *  warnings of before until the IDE was reloaded. */
describe("import of the CSV and the warnings in the header", () => {
  beforeEach(() => {
    try { localStorage.clear(); } catch { /* jsdom without storage */ }
    Element.prototype.scrollIntoView = vi.fn();
    useAppStore.setState({
      project: { meta: { name: "p", version: "1" }, tags: [{ id: "a", data_type: "f64" }] } as never,
      pages: [], faceplates: [], rilieviProgetto: [],
      configTab: "tags", configFocus: null, appMode: "edit", authRole: "Admin",
    });
  });

  it("asks the server for the warnings again after an import", async () => {
    render(<TagsTab scheda="tags" />);
    fireEvent.click(screen.getByText(/Importa CSV|Import CSV/));
    fireEvent.change(screen.getByPlaceholderText(/^id,data_type,description,history/), {
      target: { value: "id,member_write_roles\na,ghost=Admin" },
    });
    vi.mocked(api.projectFindings).mockClear();
    fireEvent.click(screen.getByRole("button", { name: /^(Importa|Import)$/ }));
    await waitFor(() => expect(api.importTagsCsv).toHaveBeenCalled());
    await waitFor(() => expect(api.projectFindings).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(useAppStore.getState().rilieviProgetto).toHaveLength(1));
  });
});
