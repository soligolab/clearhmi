/** Decision 17 of 18-12-2026, phase D10: the 🔇 of the alarm viewer is
 *  Supervisor+, as the manual says (chapters 09 and 13). An Operator still
 *  acknowledges. */
import { render, act } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

vi.mock("@/ws/alarmStream", () => ({ useAlarmStream: () => {} }));

import "../src/i18n/index";
import { SvgCanvas } from "../src/canvas/SvgCanvas";
import { useAppStore } from "../src/store";
import type { AlarmState, SynopticObject } from "../src/types";

const ACTIVE = {
  def: { id: "p_high", tag: "p", severity: "Warning", message: "pressure high" },
  isa_state: "active_unacked", active: true, acknowledged: false, activated_at_ms: 1_000,
  ack_at_ms: null, normalized_at_ms: null, last_value: null,
} as unknown as AlarmState;

const viewer = (mode: "list" | "table") => ({
  id: `v_${mode}`, type: "alarm_viewer", x: 0, y: 0, width: 400, height: 200,
  alarm_viewer_mode: mode, alarm_viewer_show_shelve: true, alarm_viewer_show_ack: true,
}) as unknown as SynopticObject;

const shelveButtons = (c: HTMLElement) =>
  [...c.querySelectorAll("button")].filter((b) => b.textContent?.includes("🔇"));
const ackButtons = (c: HTMLElement) =>
  [...c.querySelectorAll("button")].filter((b) => b.textContent?.trim() === "ACK");

beforeEach(() => {
  act(() => {
    useAppStore.setState({ project: { tags: [], types: [] } as never, authRole: null });
    useAppStore.getState().setAlarms([ACTIVE]);
  });
});

describe("alarm viewer: the 🔇 needs a Supervisor", () => {
  for (const mode of ["list", "table"] as const) {
    it(`${mode}: an Operator acknowledges, but has no 🔇`, () => {
      act(() => useAppStore.setState({ authRole: "Operator" }));
      const { container } = render(<SvgCanvas objects={[viewer(mode)]} />);
      expect(ackButtons(container).length).toBe(1);
      expect(shelveButtons(container)).toEqual([]);
    });

    it(`${mode}: a Supervisor and an Admin have the 🔇`, () => {
      for (const role of ["Supervisor", "Admin"] as const) {
        act(() => useAppStore.setState({ authRole: role }));
        const { container, unmount } = render(<SvgCanvas objects={[viewer(mode)]} />);
        expect(shelveButtons(container).length).toBe(1);
        unmount();
      }
    });
  }
});
