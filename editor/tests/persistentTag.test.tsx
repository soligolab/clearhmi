/** The «Persistent» box of a tag (05-12-2026, plan
 *  docs/archive/2026-12-05-tag-persistenti.md): in the ⚙ details, for a simple
 *  tag and for an instance; it lights the ⚙ when on. */
import { render, screen, fireEvent } from "@testing-library/react";
import { describe, expect, it, beforeEach } from "vitest";
import "../src/i18n";
import { useAppStore } from "../src/store";
import { TagsTab } from "../src/config/schede/TagsTab";
import { COLONNE_CSV, csvVariabiliETipi } from "../src/tag/csvTag";
import type { TagDef } from "../src/types";

const progetto = (tags: unknown[]) => ({
  meta: { name: "casa", version: "0.1.0" },
  tags, types: [{ id: "ciclo", members: [{ name: "kwh", data_type: "f64" }] }],
  sources: [], alarms: [], functions: [],
}) as never;

beforeEach(() => {
  useAppStore.setState({ project: progetto([{ id: "dryer.last_kwh", data_type: "f64" }, { id: "dryer.cycle", type_ref: "ciclo" }]),
    tagValues: {}, configTab: "tags", configFocus: null, authRole: "Admin" });
});

describe("the Persistent box", () => {
  it("is in the details of a simple tag and of an instance", () => {
    render(<TagsTab scheda="tags" />);
    fireEvent.click(screen.getByTestId("dettaglio-meta-0"));
    fireEvent.click(screen.getByTestId("dettaglio-meta-1"));
    expect(screen.getByTestId("tag-persistent-dryer.last_kwh")).toBeTruthy();
    expect(screen.getByTestId("tag-persistent-dryer.cycle")).toBeTruthy();
    const box = screen.getByTestId("tag-persistent-dryer.last_kwh").querySelector("input") as HTMLInputElement;
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    expect(box.checked).toBe(true);
  });

  it("travels in the CSV of the tags", () => {
    expect(COLONNE_CSV).toContain("persistent");
    const csv = csvVariabiliETipi([{ id: "a", data_type: "f64", persistent: true } as TagDef], []);
    const [head, row] = csv.split("\n").filter((l) => l.includes("persistent") || l.includes(",a,"));
    expect(row.split(",")[head.split(",").indexOf("persistent")]).toBe("true");
  });
});
