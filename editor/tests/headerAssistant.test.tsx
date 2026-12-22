/** «AI assistant» in the header (05-12-2026; from 20-11-2026 to that day, in the
 *  toolbar of the synoptic editor): the detached chat in one click, the open
 *  window brought forward, nothing for who is not Admin. */
import { render, screen, fireEvent, cleanup, act } from "@testing-library/react";
import { describe, it, expect, vi, afterEach } from "vitest";
import { createRef } from "react";
import "../src/i18n/index";
import { AssistantButton } from "../src/components/AssistantButton";
import { EditorToolbar } from "../src/editor/EditorToolbar";
import { registraComandiChat } from "../src/ai/comandiChat";
import { useAppStore } from "../src/store";
import type { CanvasViewApi } from "../src/canvas/SvgCanvas";

afterEach(() => { cleanup(); act(() => registraComandiChat(null)); });

function setup(role: string, staccata: boolean) {
  const apri = vi.fn();
  const stacca = vi.fn();
  act(() => {
    useAppStore.setState({ authRole: role } as never);
    registraComandiChat({ apri, stacca, aperta: false, staccata });
  });
  render(<AssistantButton />);
  return { apri, stacca };
}

describe("the AI assistant button of the header", () => {
  it("opens the chat in its own window", () => {
    const { apri, stacca } = setup("Admin", false);
    fireEvent.click(screen.getByTestId("header-assistant"));
    expect(stacca).toHaveBeenCalledTimes(1);
    expect(apri).not.toHaveBeenCalled();
  });

  it("brings the window forward when the chat is already detached", () => {
    const { apri, stacca } = setup("Admin", true);
    fireEvent.click(screen.getByTestId("header-assistant"));
    expect(apri).toHaveBeenCalledTimes(1);
    expect(stacca).not.toHaveBeenCalled();
  });

  it("is not there for who is not Admin", () => {
    setup("Operator", false);
    expect(screen.queryByTestId("header-assistant")).toBeNull();
  });

  it("is no longer in the toolbar of the synoptic editor", () => {
    act(() => {
      useAppStore.setState({ authRole: "Admin" } as never);
      registraComandiChat({ apri: vi.fn(), stacca: vi.fn(), aperta: false, staccata: false });
    });
    render(<EditorToolbar viewApi={createRef<CanvasViewApi>()} zoom={1} canFitPage />);
    expect(screen.queryByTestId("toolbar-assistant")).toBeNull();
    expect(screen.queryByTestId("header-assistant")).toBeNull();
  });
});
