/** The chat as a JSON file, and who chose the model (plan
 *  2026-12-01-assistente-pipe-e-foglie, phase A1). */
import { render, act, cleanup, fireEvent, screen } from "@testing-library/react";
import { describe, it, expect, vi, afterEach, beforeEach } from "vitest";
import i18n from "../src/i18n/index";
import type { MsgIn } from "../src/types/ai";

let listener: ((m: MsgIn) => void) | null = null;
const exportConversation = vi.fn(() => true);

vi.mock("@/ws/aiStream", () => ({
  ascolta: (fn: (m: MsgIn) => void) => { listener = fn; return () => { listener = null; }; },
  chiedi: () => true,
  approvaSfondo: () => true,
  nuovaConversazione: () => {},
  suConversazioneNuova: () => () => {},
  exportConversation: () => exportConversation(),
}));

import { ChatPanel } from "../src/components/ChatPanel";
import { chatExportFileName } from "../src/ai/chatExport";

Element.prototype.scrollIntoView = () => {};

beforeEach(async () => { await i18n.changeLanguage("en"); exportConversation.mockClear(); });
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const arrives = (m: unknown) => act(() => { listener!(m as MsgIn); });
const ready = { t: "pronto", attivo: true, modello: "kimi-k2.7-code", fornitore: "kimi" };

describe("who chose the model", () => {
  it("the header says the model and that the project chose it", async () => {
    render(<ChatPanel open onClose={() => {}} />);
    await arrives({ ...ready, chosen_by: "project", chiave: "user" });
    const el = screen.getByTestId("chat-model");
    expect(el.textContent).toBe("kimi-k2.7-code · from the project");
    expect(el.getAttribute("title")).toContain("Provider: kimi");
    expect(el.getAttribute("title")).toContain("The project sets it");
    expect(el.getAttribute("title")).toContain("The key is your account's.");
  });

  it("an older runtime that does not say it shows the model only", async () => {
    render(<ChatPanel open onClose={() => {}} />);
    await arrives(ready);
    expect(screen.getByTestId("chat-model").textContent).toBe("kimi-k2.7-code");
  });
});

describe("the export of the chat", () => {
  it("the button asks the server, and the answer becomes a downloaded file", async () => {
    const urls: Blob[] = [];
    URL.createObjectURL = vi.fn((b: Blob) => { urls.push(b); return "blob:x"; });
    URL.revokeObjectURL = vi.fn();
    const names: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
      names.push(this.download);
    });
    render(<ChatPanel open onClose={() => {}} />);
    await arrives(ready);
    fireEvent.click(screen.getByTestId("chat-export"));
    expect(exportConversation).toHaveBeenCalledTimes(1);
    expect(screen.queryByTestId("chat-exported")).toBeNull();

    await arrives({ t: "export", data: { format: "sws-chat", scope: "symbol", messages: [] } });
    expect(names).toHaveLength(1);
    expect(names[0]).toMatch(/^sws-chat-symbol-\d{8}-\d{6}\.json$/);
    expect(urls[0].type).toBe("application/json");
    expect(urls[0].size).toBeGreaterThan(40);
    expect(screen.getByTestId("chat-exported").textContent).toContain("Chat exported");
  });

  it("without a socket the chat says that there is no connection", async () => {
    exportConversation.mockReturnValueOnce(false);
    render(<ChatPanel open onClose={() => {}} />);
    await arrives(ready);
    fireEvent.click(screen.getByTestId("chat-export"));
    expect(document.body.textContent).toContain(i18n.t("chat.noConnection"));
  });

  it("the file name has the scope and the local time", () => {
    const at = new Date(2026, 11, 1, 14, 30, 5);
    expect(chatExportFileName({ scope: "symbol" }, at)).toBe("sws-chat-symbol-20261201-143005.json");
    expect(chatExportFileName({}, at)).toBe("sws-chat-project-20261201-143005.json");
    expect(chatExportFileName(null, at)).toBe("sws-chat-project-20261201-143005.json");
  });
});
