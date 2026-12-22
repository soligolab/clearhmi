import { render, screen, fireEvent, waitFor, act } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

// Shelving as ISA-18.2 in the bell (decision 8 of 18-12-2026, phase D4, and
// its review): the shelved list follows the engine, each shelved alarm says
// what the unshelve will find, and a new activation sounds again.

vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return {
    ...actual,
    api: {
      ...actual.api,
      listShelved: vi.fn(),
      shelveAlarm: vi.fn(),
      unshelveAlarm: vi.fn(),
      ackAlarm: vi.fn(),
    },
  };
});
vi.mock("@/ws/alarmStream", () => ({ useAlarmStream: () => {} }));
vi.mock("@/alarmSound", async () => {
  const actual = await vi.importActual<typeof import("@/alarmSound")>("@/alarmSound");
  return { ...actual, playAlarmBeep: vi.fn() };
});

import { api } from "@/api/client";
import { playAlarmBeep } from "@/alarmSound";
import { AlarmBellPanel } from "../src/components/AlarmBellPanel";
import { useAppStore } from "../src/store";
import type { AlarmState, ShelvedAlarm } from "../src/types";

const listShelved = api.listShelved as unknown as ReturnType<typeof vi.fn>;
const beep = playAlarmBeep as unknown as ReturnType<typeof vi.fn>;

function alarm(overrides: Partial<AlarmState> = {}): AlarmState {
  return {
    def: { id: "p_high", tag: "p", severity: "Critical", message: "pressure high" },
    isa_state: "normal",
    active: false,
    acknowledged: false,
    activated_at_ms: null,
    ack_at_ms: null,
    normalized_at_ms: null,
    last_value: null,
    ...overrides,
  } as AlarmState;
}

const SHELVED: ShelvedAlarm = {
  alarm_id: "p_high", reason: "maintenance", until_ms: 0, shelved_by: "op", shelved_at_ms: 1,
};

beforeEach(() => {
  listShelved.mockReset();
  listShelved.mockResolvedValue([]);
  beep.mockReset();
  useAppStore.getState().setAlarms([]);
  useAppStore.setState({ authRole: null });
});

describe("AlarmBellPanel — shelving as ISA-18.2 (18-12-2026)", () => {
  it("reads the shelved list again when the engine shelves an alarm, with the bell closed", async () => {
    render(<AlarmBellPanel />);
    expect(listShelved).not.toHaveBeenCalled();
    listShelved.mockResolvedValue([SHELVED]);
    act(() => useAppStore.getState().setAlarms([alarm({ shelved: true, shelved_condition: true })]));
    await waitFor(() => expect(listShelved).toHaveBeenCalledTimes(1));
    expect(await screen.findByText("⏸1")).toBeTruthy();

    // The expiry: the engine broadcasts the end of the shelve, the badge goes.
    act(() => useAppStore.getState().setAlarms([alarm()]));
    await waitFor(() => expect(screen.queryByText("⏸1")).toBeNull());
  });

  it("each shelved alarm says what the unshelve will find: true, cleared or unknown", async () => {
    listShelved.mockResolvedValue([SHELVED]);
    useAppStore.getState().setAlarms([alarm({ shelved: true, shelved_condition: true })]);
    render(<AlarmBellPanel />);
    fireEvent.click((await screen.findByText("⏸1")).closest("button")!);
    expect(await screen.findByText("alarmBell.condizioneVera")).toBeTruthy();

    act(() => useAppStore.getState().updateAlarm(alarm({ shelved: true, shelved_condition: false })));
    expect(await screen.findByText("alarmBell.condizioneRientrata")).toBeTruthy();

    // A value that is not Good: the engine drops the field, and the row
    // does not keep the last answer.
    act(() => useAppStore.getState().updateAlarm(alarm({ shelved: true })));
    expect(await screen.findByText("alarmBell.condizioneIgnota")).toBeTruthy();
    expect(screen.queryByText("alarmBell.condizioneVera")).toBeNull();
  });

  it("«Silence» mutes one activation: the same alarm firing again at the unshelve sounds again", async () => {
    const first = alarm({ isa_state: "active_unacked", active: true, activated_at_ms: 1_000 });
    useAppStore.getState().setAlarms([first]);
    render(<AlarmBellPanel sound soundRepeatS={2} />);
    await waitFor(() => expect(beep).toHaveBeenCalledTimes(1));

    fireEvent.click(screen.getByTitle("viewer.silence"));
    // Shelved, then the unshelve with the condition still true: a new activation.
    act(() => useAppStore.getState().setAlarms([alarm({ shelved: true, shelved_condition: true })]));
    beep.mockReset();
    act(() => useAppStore.getState().setAlarms([
      alarm({ isa_state: "active_unacked", active: true, activated_at_ms: 90_000 }),
    ]));
    await waitFor(() => expect(beep).toHaveBeenCalled(), { timeout: 4_000 });
  });
});

// Decision 17 of 18-12-2026, phase D10: shelving is Supervisor+, as the
// manual says. An Operator sees the shelved alarms, with their condition, but
// has no 🔧 and no «Unshelve».
describe("AlarmBellPanel — shelving needs a Supervisor (18-12-2026)", () => {
  const ACTIVE = { def: { id: "t_high", tag: "t", severity: "Warning" as const, message: "temp high" },
    isa_state: "active_unacked" as const, active: true, activated_at_ms: 5 };
  const SHELVED_T: ShelvedAlarm = { ...SHELVED, alarm_id: "p_high" };

  async function openBell() {
    listShelved.mockResolvedValue([SHELVED_T]);
    useAppStore.getState().setAlarms([
      alarm(ACTIVE),
      alarm({ shelved: true, shelved_condition: true }),
    ]);
    render(<AlarmBellPanel />);
    fireEvent.click((await screen.findByText("⏸1")).closest("button")!);
    expect(await screen.findByText("alarmBell.condizioneVera")).toBeTruthy();
  }

  it("an Operator sees the shelved alarm and its state, but cannot shelve or unshelve", async () => {
    useAppStore.setState({ authRole: "Operator" });
    await openBell();
    expect(screen.getByText("t_high")).toBeTruthy();
    expect(screen.queryByTitle("viewer.suppressForMaintenance")).toBeNull();
    expect(screen.queryByText("alarmBell.riattiva")).toBeNull();
  });

  it("a Supervisor shelves and unshelves", async () => {
    useAppStore.setState({ authRole: "Supervisor" });
    await openBell();
    expect(screen.getByTitle("viewer.suppressForMaintenance")).toBeTruthy();
    expect(screen.getByText("alarmBell.riattiva")).toBeTruthy();
  });
});
