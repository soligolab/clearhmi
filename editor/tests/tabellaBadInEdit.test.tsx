/** The table shows the Bad mark like the other objects (29-11-2026, collaudo
 *  of the dev.9): at runtime always, in edit only with «Anteprima effetti»
 *  (rule UI 1), and never with `bad_value_style: "none"`. Before, the table
 *  showed it in edit without the preview. */
import { render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import "../src/i18n/index";
import { SvgCanvas } from "@/canvas/SvgCanvas";
import { useAppStore } from "@/store";
import type { SynopticObject, TagState } from "@/types";

const bad: TagState = { value: 1, quality: "Bad", timestamp_ms: 1_000 } as TagState;
const table = (extra: Partial<SynopticObject> = {}) => [{
  id: "tab", type: "table", x: 0, y: 0, width: 300, height: 120,
  table_rows: [{ tag: "a", label: "A" }], table_columns: ["label", "value"], ...extra,
}] as SynopticObject[];
const marks = (c: HTMLElement) => c.querySelectorAll("[data-bad-mark]").length;

describe("the Bad mark of the table", () => {
  afterEach(() => useAppStore.setState({ previewEffects: false }));

  it("at runtime it shows", () => {
    const { container } = render(<SvgCanvas objects={table()} tagValues={{ a: bad }} />);
    expect(marks(container)).toBe(1);
  });

  it("in edit only with the effects preview", () => {
    const { container, rerender } = render(<SvgCanvas objects={table()} tagValues={{ a: bad }} onMove={() => {}} />);
    expect(marks(container)).toBe(0);
    useAppStore.setState({ previewEffects: true });
    rerender(<SvgCanvas objects={table()} tagValues={{ a: { ...bad } }} onMove={() => {}} />);
    expect(marks(container)).toBe(1);
  });

  it("never with bad_value_style none", () => {
    const { container } = render(<SvgCanvas objects={table({ bad_value_style: "none" } as Partial<SynopticObject>)} tagValues={{ a: bad }} />);
    expect(marks(container)).toBe(0);
  });
});
