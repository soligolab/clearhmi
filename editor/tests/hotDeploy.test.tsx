// The hot deploy in the IDE (13-12-2026, plan
// docs/plans/2026-12-13-quattro-semi-in-una-sessione.md, part 5).
import { cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n/index";
import { api, type HotDeployPreview } from "../src/api/client";
import { FinestraModoDeploy } from "../src/store/DomandeDeploy";
import { hotRefusalText, hotSummaryLines } from "../src/store/hotDeploy";
import { useAppStore } from "../src/store";

afterEach(() => { cleanup(); vi.restoreAllMocks(); useAppStore.setState({ remoteUrl: null }); });

const empty = (): NonNullable<HotDeployPreview["summary"]> => ({
  sources_restarted: [], sources_started: [], sources_stopped: [],
  tags_added: [], tags_removed: [], tags_reseeded: [],
  scripts: { kept: [], restarted: [], started: [], stopped: [] },
  alarms_changed: false, functions_changed: false, notifications_restart: false,
  energy_restart: false, users_replaced: false,
});

describe("the summary of the hot deploy", () => {
  it("says «nothing to restart» when nothing restarts", () => {
    expect(hotSummaryLines(empty()).map((l) => l.text)).toEqual([i18n.t("hotDeploy.nothing")]);
  });

  it("warns about a source with outputs, and lists tags and scripts", () => {
    const s = empty();
    s.sources_restarted = [{ id: "io", kind: "plx800_io", outputs: true }];
    s.tags_added = ["t1", "t2"];
    s.scripts.restarted = ["s1"];
    const lines = hotSummaryLines(s);
    expect(lines[0]).toEqual({ text: i18n.t("hotDeploy.sourceOutputs", { id: "io" }), warning: true });
    expect(lines.map((l) => l.text)).toContain(i18n.t("hotDeploy.tagsAdded", { count: 2, list: "t1, t2" }));
    expect(lines.map((l) => l.text)).toContain(i18n.t("hotDeploy.scriptsRestarted", { count: 1, list: "s1" }));
  });

  it("a reason this IDE does not know shows the text of the panel", () => {
    expect(hotRefusalText({ code: "history", text: "x" })).toBe(i18n.t("hotDeploy.reason.history"));
    expect(hotRefusalText({ code: "future", text: "from the panel" })).toBe("from the panel");
  });
});

describe("FinestraModoDeploy", () => {
  it("the hot deploy is possible: the summary shows and «Hot deploy» answers hot", async () => {
    vi.spyOn(api, "previewHotDeploy").mockResolvedValue({ possible: true, reasons: [], summary: empty() });
    const fine = vi.fn();
    const { getByTestId } = render(<FinestraModoDeploy completo={false} fine={fine} />);
    await waitFor(() => expect(getByTestId("modo-deploy-riepilogo")).toBeTruthy());
    expect(api.previewHotDeploy).toHaveBeenCalledWith({ replaceUsers: false, conSegreti: false });
    fireEvent.click(getByTestId("modo-deploy-a-caldo"));
    expect(fine).toHaveBeenCalledWith("hot");
  });

  it("the hot deploy is not possible: the reasons show and only the restart is left", async () => {
    vi.spyOn(api, "previewHotDeploy").mockResolvedValue({
      possible: false, reasons: [{ code: "resolution", text: "size" }], summary: null,
    });
    const fine = vi.fn();
    const { getByTestId } = render(<FinestraModoDeploy completo={true} fine={fine} />);
    await waitFor(() => expect(getByTestId("modo-deploy-motivi").textContent).toContain(i18n.t("hotDeploy.reason.resolution")));
    expect((getByTestId("modo-deploy-a-caldo") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(getByTestId("modo-deploy-riavvio"));
    expect(fine).toHaveBeenCalledWith("restart");
  });

  it("the panel does not answer: the hot deploy stays off, «Cancel» answers null", async () => {
    vi.spyOn(api, "previewHotDeploy").mockRejectedValue(new Error("502"));
    const fine = vi.fn();
    const { getByTestId } = render(<FinestraModoDeploy completo={false} fine={fine} />);
    await waitFor(() => expect(getByTestId("modo-deploy-errore")).toBeTruthy());
    expect((getByTestId("modo-deploy-a-caldo") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(getByTestId("modo-deploy-annulla"));
    expect(fine).toHaveBeenCalledWith(null);
  });
});
