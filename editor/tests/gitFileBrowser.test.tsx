/** The files of a commit as a file browser (test of the 2.28.0-dev.15, 30-11-2026). */
import { render, screen, fireEvent } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import "../src/i18n/index";
import { buildTree, treeOrder, GitFileBrowser } from "../src/config/schede/GitFileBrowser";

const FILES = [
  { path: "project.yaml", status: "M" },
  { path: "synoptics/Home.yaml", status: "D" },
  { path: "images/ai/b.png", status: "A" },
  { path: "images/a.jpg", status: "A" },
  { path: ".gitignore", status: "?" },
];

describe("the git file browser", () => {
  it("groups the files in folders, folders first, with the counts", () => {
    const tree = buildTree(FILES);
    expect(tree.folders.map((f) => f.name)).toEqual(["images", "synoptics"]);
    expect(tree.folders[0].count).toBe(2);
    expect(tree.folders[0].folders[0].name).toBe("ai");
    expect(tree.files.map((f) => f.path)).toEqual([".gitignore", "project.yaml"]);
    expect(treeOrder(FILES).map((f) => f.path)).toEqual([
      "images/ai/b.png", "images/a.jpg", "synoptics/Home.yaml", ".gitignore", "project.yaml",
    ]);
  });

  it("shows the letter of each file, opens a file, and closes a folder", () => {
    const onSelect = vi.fn();
    render(<GitFileBrowser files={FILES} selected="project.yaml" diff={"+a\n-b"} onSelect={onSelect} />);
    expect(screen.getAllByTestId("git-file")).toHaveLength(5);
    fireEvent.click(screen.getByText("Home.yaml"));
    expect(onSelect).toHaveBeenCalledWith("synoptics/Home.yaml");
    fireEvent.click(screen.getByText("images"));
    expect(screen.getAllByTestId("git-file")).toHaveLength(3);
    expect(screen.getByText("+a")).toBeTruthy();
  });
});
