// The files of a commit (or of the changes not committed yet) as a file
// browser: the tree on the left, with the letter of the change, and the diff
// of the selected file on the right. Test of the 2.28.0-dev.15 (30-11-2026):
// the files were a wall of buttons, «inguardabile».

import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { FileCambiato } from "@/api/client";

export const STATUS_COLOR: Record<string, string> = {
  A: "var(--hmi-success-text, #34d399)", "?": "var(--hmi-success-text, #34d399)", M: "var(--hmi-warning-text, #fbbf24)", D: "var(--brand-danger-soft, #fca5a5)",
};

/** The i18n key of a file status: the common letters, «nuovo» for a file
 *  never added, «altro» for the rest (T, U, X…). */
export const statusKey = (s: string) => (s === "?" ? "nuovo" : ["A", "M", "D"].includes(s) ? s : "altro");

export interface TreeFolder {
  name: string;
  path: string;
  folders: TreeFolder[];
  files: FileCambiato[];
  count: number;
}

/** The changed files as a tree: folders first, then files, each in name order. */
export function buildTree(files: FileCambiato[]): TreeFolder {
  const root: TreeFolder = { name: "", path: "", folders: [], files: [], count: 0 };
  for (const f of files) {
    const parts = f.path.split("/");
    let node = root;
    node.count++;
    for (let i = 0; i < parts.length - 1; i++) {
      const path = parts.slice(0, i + 1).join("/");
      let next = node.folders.find((x) => x.name === parts[i]);
      if (!next) {
        next = { name: parts[i], path, folders: [], files: [], count: 0 };
        node.folders.push(next);
      }
      next.count++;
      node = next;
    }
    node.files.push(f);
  }
  const sort = (n: TreeFolder) => {
    n.folders.sort((a, b) => a.name.localeCompare(b.name));
    n.files.sort((a, b) => a.path.localeCompare(b.path));
    n.folders.forEach(sort);
  };
  sort(root);
  return root;
}

/** The files in the order the tree shows them (folders first, depth first). */
export function treeOrder(files: FileCambiato[]): FileCambiato[] {
  const walk = (n: TreeFolder): FileCambiato[] => [...n.folders.flatMap(walk), ...n.files];
  return walk(buildTree(files));
}

const baseName = (p: string) => p.slice(p.lastIndexOf("/") + 1);

/** The unified diff, line by line, coloured as in a terminal. */
export function DiffView({ text, maxHeight = 460 }: { text: string; maxHeight?: number | string }) {
  const { t } = useTranslation();
  if (!text.trim()) return <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)", fontStyle: "italic", padding: 8 }}>{t("gitStoria.diffVuoto")}</div>;
  return (
    <pre style={{
      margin: 0, maxHeight, overflow: "auto", fontSize: 11, lineHeight: 1.45,
      background: "var(--brand-bg, #020617)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "6px 0",
    }}>
      {text.split("\n").map((line, i) => {
        const header = /^(diff |index |--- |\+\+\+ |new file|deleted file|similarity|rename )/.test(line);
        const color = header ? "var(--brand-text-subtle, #64748b)"
          : line.startsWith("@@") ? "var(--hmi-select-text, #93c5fd)"
          : line.startsWith("+") ? "var(--hmi-success-text, #34d399)"
          : line.startsWith("-") ? "var(--brand-danger-soft, #fca5a5)"
          : "var(--brand-text-muted, #94a3b8)";
        const background = header ? undefined
          : line.startsWith("+") ? "rgba(52,211,153,0.08)"
          : line.startsWith("-") ? "rgba(248,113,113,0.08)"
          : undefined;
        return <div key={i} style={{ color, background, padding: "0 8px", whiteSpace: "pre" }}>{line || " "}</div>;
      })}
    </pre>
  );
}

const PANE_HEIGHT = 480;

/** `selected` is the path of the open file; null with a diff means «all files». */
export function GitFileBrowser({ files, selected, diff, onSelect }: {
  files: FileCambiato[];
  selected: string | null;
  diff: string | null;
  onSelect: (path: string | null) => void;
}) {
  const { t } = useTranslation();
  const tree = useMemo(() => buildTree(files), [files]);
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const toggle = (path: string) => setClosed((prev) => {
    const next = new Set(prev);
    if (next.has(path)) next.delete(path); else next.add(path);
    return next;
  });

  const row = (active: boolean, depth: number): React.CSSProperties => ({
    display: "flex", alignItems: "center", gap: 6, padding: `2px 8px 2px ${8 + depth * 14}px`, cursor: "pointer",
    fontSize: 12, whiteSpace: "nowrap", userSelect: "none",
    background: active ? "var(--brand-surface-2, #334155)" : "transparent",
  });

  const renderFolder = (n: TreeFolder, depth: number): React.ReactNode[] => {
    const out: React.ReactNode[] = [];
    for (const f of n.folders) {
      const open = !closed.has(f.path);
      out.push(
        <div key={"d:" + f.path} role="treeitem" aria-expanded={open} style={row(false, depth)} onClick={() => toggle(f.path)} title={f.path}>
          <span style={{ width: 10, color: "var(--brand-text-subtle, #64748b)", fontSize: 9 }}>{open ? "▼" : "▶"}</span>
          <span style={{ color: "var(--brand-text-2, #cbd5e1)", flex: 1, overflow: "hidden", textOverflow: "ellipsis" }}>{f.name}</span>
          <span style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: 10 }}>{f.count}</span>
        </div>,
      );
      if (open) out.push(...renderFolder(f, depth + 1));
    }
    for (const f of n.files) {
      const color = STATUS_COLOR[f.status] ?? "var(--brand-text-subtle, #64748b)";
      out.push(
        <div key={"f:" + f.path} role="treeitem" aria-selected={selected === f.path} data-testid="git-file" style={row(selected === f.path, depth)}
          onClick={() => onSelect(f.path)} title={`${f.path} — ${t(`gitStoria.stato.${statusKey(f.status)}`)}`}>
          <span style={{ width: 10 }} />
          <span style={{ color, flex: 1, overflow: "hidden", textOverflow: "ellipsis", textDecoration: f.status === "D" ? "line-through" : undefined }}>{baseName(f.path)}</span>
          <b style={{ color, fontSize: 11, width: 12, textAlign: "center" }}>{f.status === "?" ? "U" : f.status}</b>
        </div>,
      );
    }
    return out;
  };

  const current = selected === null ? null : files.find((f) => f.path === selected);

  return (
    <div style={{ display: "flex", flexWrap: "wrap", gap: 8, alignItems: "stretch" }}>
      <div role="tree" data-testid="git-file-tree" style={{
        flex: "0 1 300px", minWidth: 220, maxHeight: PANE_HEIGHT, overflow: "auto", padding: "4px 0",
        background: "var(--brand-bg, #020617)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4,
      }}>
        <div role="treeitem" aria-selected={selected === null && diff !== null} style={{ ...row(selected === null && diff !== null, 0), fontWeight: 600 }} onClick={() => onSelect(null)}>
          <span style={{ color: "var(--brand-text-2, #cbd5e1)" }}>{t("gitStoria.tutti", { n: files.length })}</span>
        </div>
        {renderFolder(tree, 0)}
      </div>
      <div style={{ flex: "1 1 420px", minWidth: 0, display: "flex", flexDirection: "column", gap: 4 }}>
        <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", minHeight: 16, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {current
            ? <><b style={{ color: STATUS_COLOR[current.status] ?? "inherit" }}>{t(`gitStoria.stato.${statusKey(current.status)}`)}</b> · <code>{current.path}</code></>
            : diff !== null ? t("gitStoria.tutti", { n: files.length }) : t("gitStoria.scegliFile")}
        </div>
        {diff !== null && <DiffView text={diff} maxHeight={PANE_HEIGHT - 20} />}
      </div>
    </div>
  );
}
