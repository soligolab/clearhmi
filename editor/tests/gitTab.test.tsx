/** The Git tab by workflow (plan docs/archive/2026-11-30-scheda-git-per-flusso.md).
 *  Collaudo of the dev.13: an Enter pressed too soon recorded «Update to 2»,
 *  and the tab had no way to correct an unpublished commit. */
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, expect, it, beforeEach, vi } from "vitest";

const m = vi.hoisted(() => ({
  getGitStatus: vi.fn(),
  listGitSshKeys: vi.fn(),
  listGitTags: vi.fn(),
  gitChanges: vi.fn(),
  gitLog: vi.fn(),
  gitDiff: vi.fn(),
  getChiaveProgetto: vi.fn(),
  commitProject: vi.fn(),
  amendCommit: vi.fn(),
  undoCommit: vi.fn(),
  conferma: vi.fn(),
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  const { conferma: _c, ...api } = m;
  return { ...actual, api: { ...actual.api, ...api } };
});
vi.mock("@/finestraAvviso/finestraAvviso", async () => {
  const actual = await vi.importActual<typeof import("@/finestraAvviso/finestraAvviso")>("@/finestraAvviso/finestraAvviso");
  return { ...actual, conferma: m.conferma };
});

import "../src/i18n/index";
import i18n from "../src/i18n/index";
import { GitTab } from "../src/config/schede/GitTab";

const status = (over: Record<string, unknown> = {}) => ({
  sha: "0d8cf1a", author: "Mauro", message: "Update to 2", commit_date: "2026-11-30T04:50:07Z",
  branch: "master", remote_url: "git@github.com:x/y.git", clean: false, last_deploy_ms: null,
  unpushed_commits: 1, ssh_key: null, author_name: "Mauro", author_email: "m@x", identita_locale: true,
  prova: null, head_published: false, ...over,
});

describe("GitTab", () => {
  beforeEach(() => {
    void i18n.changeLanguage("it");
    for (const f of Object.values(m)) f.mockReset();
    m.listGitSshKeys.mockResolvedValue([]);
    m.listGitTags.mockResolvedValue([]);
    m.gitChanges.mockResolvedValue([{ path: "project.yaml", status: "M" }, { path: "b.yaml", status: "?" }]);
    m.gitLog.mockResolvedValue([]);
    m.gitDiff.mockImplementation(async (e: { path?: string }) => ({ diff: `diff --git a/${e.path} b/${e.path}` }));
    m.getChiaveProgetto.mockResolvedValue(null);
    m.conferma.mockResolvedValue(true);
  });

  it("Enter in the message starts a new line; Ctrl+Enter records, and a summary line replaces the output of git", async () => {
    m.getGitStatus.mockResolvedValue(status());
    m.commitProject.mockResolvedValue({
      message: "[master 1a2b3c4] Update\n 2 files changed\n create mode 100644 b.yaml",
      warnings: [],
      summary: { sha: "1a2b3c4", added: ["b.yaml"], modified: ["project.yaml"], deleted: [] },
    });
    render(<GitTab />);
    const campo = await screen.findByTestId("git-messaggio");
    expect((await screen.findByTestId("git-modifiche")).textContent).toContain("b.yaml");
    fireEvent.change(campo, { target: { value: "Update to 2" } });
    fireEvent.keyDown(campo, { key: "Enter" });
    expect(m.commitProject).not.toHaveBeenCalled();
    fireEvent.change(campo, { target: { value: "Update to 2.28.0-dev.13" } });
    fireEvent.keyDown(campo, { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(m.commitProject).toHaveBeenCalledWith("Update to 2.28.0-dev.13"));
    const riassunto = await screen.findByTestId("git-riassunto");
    expect(riassunto.textContent).toContain("1a2b3c4");
    expect(riassunto.textContent).toContain("1 file nuovi, 1 cambiati, 0 tolti");
    expect(screen.queryByText(/create mode/)).toBeNull();
  });

  it("an unpublished last commit gets a new message, starting from the one it has", async () => {
    m.getGitStatus.mockResolvedValue(status({ clean: true }));
    m.amendCommit.mockResolvedValue({ summary: { sha: "389f49a", added: [], modified: [], deleted: [] } });
    render(<GitTab />);
    await screen.findByTestId("git-ultimo");
    fireEvent.click(screen.getByRole("button", { name: /Correggi il messaggio/ }));
    const campo = screen.getByTestId("git-messaggio-corretto") as HTMLTextAreaElement;
    expect(campo.value).toBe("Update to 2");
    fireEvent.change(campo, { target: { value: "Update to 2.28.0-dev.13" } });
    fireEvent.click(screen.getByRole("button", { name: "Salva il messaggio" }));
    await waitFor(() => expect(m.amendCommit).toHaveBeenCalledWith("Update to 2.28.0-dev.13"));
    expect(await screen.findByText(/il commit ora è 389f49a/)).toBeTruthy();
  });

  it("a published last commit has no section to change it", async () => {
    m.getGitStatus.mockResolvedValue(status({ clean: true, unpushed_commits: 0, head_published: true }));
    render(<GitTab />);
    await screen.findByTestId("git-stato");
    expect(screen.queryByTestId("git-ultimo")).toBeNull();
  });

  it("a runtime that does not say whether it is published shows no such section", async () => {
    const { head_published: _h, ...vecchio } = status({ clean: true });
    m.getGitStatus.mockResolvedValue(vecchio);
    render(<GitTab />);
    await screen.findByTestId("git-stato");
    expect(screen.queryByTestId("git-ultimo")).toBeNull();
  });

  it("undo keeps the changes; a commit published meanwhile is said in words", async () => {
    m.getGitStatus.mockResolvedValue(status({ clean: true }));
    m.undoCommit.mockRejectedValue(Object.assign(new Error("the last commit is already published"), { status: 409 }));
    render(<GitTab />);
    await screen.findByTestId("git-ultimo");
    fireEvent.click(screen.getByRole("button", { name: /Annulla il commit, tieni le modifiche/ }));
    await waitFor(() => expect(m.undoCommit).toHaveBeenCalled());
    expect(await screen.findByText(/è già pubblicato: non si cambia più/)).toBeTruthy();
  });

  it("with uncommitted files the history opens on them, with the file viewer open (05-12-2026)", async () => {
    m.getGitStatus.mockResolvedValue(status());
    render(<GitTab />);
    // The count arrives with the list of the changes, after the row.
    await waitFor(() => expect(screen.getByTestId("git-storia-wip").textContent).toContain("2 file"));
    await waitFor(() => expect(screen.getAllByTestId("git-file")).toHaveLength(2));
    // Uncommitted = no `from`, no `to`: the files as they are now against HEAD.
    expect(m.gitDiff).toHaveBeenCalledWith({ path: expect.any(String) });
  });

  it("a click on a changed file of «Record a version» opens its diff", async () => {
    m.getGitStatus.mockResolvedValue(status());
    render(<GitTab />);
    await waitFor(() => expect(screen.getAllByTestId("git-file")).toHaveLength(2));
    m.gitDiff.mockClear();
    const chip = screen.getAllByTestId("git-modifica").find((c) => c.textContent?.includes("project.yaml"))!;
    fireEvent.click(chip);
    await waitFor(() => expect(m.gitDiff).toHaveBeenCalledWith({ path: "project.yaml" }));
    await waitFor(() => expect(screen.getAllByTestId("git-file").find((f) => f.getAttribute("aria-selected") === "true")?.textContent)
      .toContain("project.yaml"));
  });

  it("with no uncommitted files nothing is chosen", async () => {
    m.getGitStatus.mockResolvedValue(status({ clean: true }));
    render(<GitTab />);
    await screen.findByTestId("git-stato");
    expect(screen.queryByTestId("git-storia-wip")).toBeNull();
    expect(m.gitDiff).not.toHaveBeenCalled();
  });
});
