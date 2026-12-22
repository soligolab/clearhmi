// The panels over the sheet («Focused» layout, and «Automatic» under 1280 px).
// Collaudo of phase 2c, 10-12-2026: the tree and the properties were one value,
// so opening one closed the other. Now they are independent.
import { beforeEach, describe, expect, it } from "vitest";
import { useAppStore } from "@/store";

describe("panels over the sheet", () => {
  beforeEach(() => useAppStore.getState().closeOverPanels());

  it("the tree and the properties stay open together", () => {
    const s = useAppStore.getState();
    s.toggleOverPanel("tree");
    s.toggleOverPanel("properties");
    expect(useAppStore.getState().overPanels).toEqual({ tree: true, properties: true });
  });

  it("each button closes only its own panel", () => {
    const s = useAppStore.getState();
    s.toggleOverPanel("tree");
    s.toggleOverPanel("properties");
    s.toggleOverPanel("tree");
    expect(useAppStore.getState().overPanels).toEqual({ tree: false, properties: true });
  });

  it("closeOverPanels (Esc) closes the two", () => {
    const s = useAppStore.getState();
    s.toggleOverPanel("tree");
    s.toggleOverPanel("properties");
    s.closeOverPanels();
    expect(useAppStore.getState().overPanels).toEqual({ tree: false, properties: false });
  });
});
