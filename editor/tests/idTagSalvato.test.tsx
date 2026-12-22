import { render, screen, fireEvent } from "@testing-library/react";
import { describe, expect, it, beforeEach, vi } from "vitest";

vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api,
    projectFindings: vi.fn().mockResolvedValue([]),
    listRecipes: vi.fn().mockResolvedValue([]),
    listUsers: vi.fn().mockResolvedValue([]),
    buildStato: vi.fn().mockResolvedValue({ repo: false }) } };
});

import { TagsTab } from "../src/config/schede/TagsTab";
import { useAppStore } from "../src/store";

/** Defect 18 of sws-validator (03-12-2026): the id field of a saved tag was
 *  writable. A new id there was saved, and the references to the old id
 *  stayed broken. ✎ «Rename everywhere» is the procedure that changes it. */
describe("the id of a saved tag", () => {
  beforeEach(() => {
    try { localStorage.clear(); } catch { /* jsdom without storage */ }
    Element.prototype.scrollIntoView = vi.fn();
    useAppStore.setState({
      project: { meta: { name: "p", version: "1" }, tags: [{ id: "a", description: "", data_type: "f64" }] } as never,
      pages: [], faceplates: [], rilieviProgetto: [],
      configTab: "tags", configFocus: null, appMode: "edit", authRole: "Admin",
    });
  });

  it("is read-only, also after a change to another field of the row", () => {
    render(<TagsTab scheda="tags" />);
    // Phase 2c (10-12-2026): a saved id is text, not a field.
    const id = screen.getByTestId("id-salvato-a");
    expect(id.tagName).toBe("SPAN");
    expect(id.title).toMatch(/Rinomina ovunque|Rename everywhere/);
    fireEvent.click(screen.getByTestId("descrizione-0"));
    fireEvent.change(screen.getByTestId("descrizione-0-field"), { target: { value: "pump" } });
    fireEvent.keyDown(screen.getByTestId("descrizione-0-field"), { key: "Enter" });
    expect(screen.getByTestId("descrizione-0").textContent).toBe("pump");
    expect(screen.getByTestId("id-salvato-a").tagName).toBe("SPAN");
    // The rename stays available on the row.
    expect(screen.getByTitle(/^(Rinomina ovunque|Rename everywhere)$/)).toBeTruthy();
  });

  it("stays writable on a new row, also with the id of a saved tag", () => {
    render(<TagsTab scheda="tags" />);
    fireEvent.click(screen.getByText(/\+ (Aggiungi variabile|Add variable)/));
    const nuovo = screen.getByPlaceholderText("es. pump1.speed") as HTMLInputElement;
    fireEvent.change(nuovo, { target: { value: "a" } });
    fireEvent.change(screen.getByPlaceholderText("es. pump1.speed"), { target: { value: "ab" } });
    expect((screen.getByPlaceholderText("es. pump1.speed") as HTMLInputElement).value).toBe("ab");
    expect(screen.getAllByTestId("id-salvato-a")).toHaveLength(1);
  });
});
