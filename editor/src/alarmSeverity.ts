import type { AlarmSeverity, IsaState } from "@/types";

/** Single source of truth for severity → color, shared by every alarm-display
 *  widget (alarm_bell, alarm_banner, alarm_viewer). Previously each of the
 *  three defined its own copy; AlarmBanner.tsx/AlarmBellPanel.tsx agreed on
 *  these values, but alarm_viewer's inline `sevColor()` in SvgCanvas.tsx used
 *  a different hex for Warning (#f59e0b vs. this file's #eab308) — a real
 *  visible inconsistency between widgets showing the same severity. */
export const SEV_COLOR: Record<AlarmSeverity, string> = {
  Info:     "var(--brand-primary, #3b82f6)",
  Warning:  "var(--brand-warning, #eab308)",
  Critical: "var(--brand-danger, #ef4444)",
};

/** The priority of ISA-18.2 for each severity (phase 2c, board «Specifiche
 *  dell'operatore», section 3): 1 is the highest. */
export const ALARM_PRIORITY: Record<AlarmSeverity, 1 | 2 | 3> = {
  Critical: 1,
  Warning: 2,
  Info: 3,
};

/** Shape, colour and number of a priority: never the colour alone, so a
 *  person who does not see the colours reads it from the shape and the
 *  number. ■ 1 red, ◆ 2 amber, ● 3 grey-blue. */
export const PRIORITY_MARK: Record<1 | 2 | 3, { shape: "square" | "diamond" | "circle"; color: string }> = {
  1: { shape: "square", color: "var(--brand-danger, #ef4444)" },
  2: { shape: "diamond", color: "var(--brand-warning, #f59e0b)" },
  3: { shape: "circle", color: "var(--brand-text-subtle, #64748b)" },
};

/** How the mark is drawn for an ISA state: filled to acknowledge, outlined
 *  when acknowledged, dashed when it went back to normal and waits for the
 *  acknowledgement. `null` for an alarm that is not there any more. */
export function markFill(isa: IsaState): "filled" | "outlined" | "dashed" | null {
  if (isa === "active_unacked") return "filled";
  if (isa === "active_acked") return "outlined";
  if (isa === "normal_unacked") return "dashed";
  return null;
}
