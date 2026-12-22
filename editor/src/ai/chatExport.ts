// The chat as a JSON file (01-12-2026, plan
// docs/archive/2026-12-01-assistente-pipe-e-foglie.md, phase A1). The server
// makes the file (`ai/export.rs`): it has the full messages, the tool calls,
// the model and the tokens, without images and without secrets. This module
// gives the file a name and hands it to the browser.

/** `sws-chat-symbol-20261201-143005.json`: the scope and the local time. */
export function chatExportFileName(data: unknown, now: Date = new Date()): string {
  const scope = (data as { scope?: unknown } | null)?.scope === "symbol" ? "symbol" : "project";
  const p = (n: number) => String(n).padStart(2, "0");
  const day = `${now.getFullYear()}${p(now.getMonth() + 1)}${p(now.getDate())}`;
  const time = `${p(now.getHours())}${p(now.getMinutes())}${p(now.getSeconds())}`;
  return `sws-chat-${scope}-${day}-${time}.json`;
}

/** The browser saves `data` as a JSON file that a person can read. */
export function downloadChatExport(data: unknown): void {
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = chatExportFileName(data);
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

/** Who chose the provider, as the server says it in «pronto». */
export type ChosenBy = "environment" | "project" | "account" | "default";

/** The i18n key of the short label next to the model, or `null`. */
export function chosenByKey(v: string | null | undefined): string | null {
  return v === "environment" || v === "project" || v === "account" || v === "default"
    ? `chat.chosenBy.${v}`
    : null;
}
