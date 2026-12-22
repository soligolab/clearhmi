import { ALARM_PRIORITY, PRIORITY_MARK, markFill } from "@/alarmSeverity";
import type { AlarmSeverity, IsaState } from "@/types";

/**
 * The ISA-18.2 mark of an alarm (phase 2c): shape, colour and number of the
 * priority, filled, outlined or dashed by the state. No blinking: the state
 * reads from the mark and the text.
 */
export function AlarmMarker({ severity, isa, size = 18 }: { severity: AlarmSeverity; isa: IsaState; size?: number }) {
  const priority = ALARM_PRIORITY[severity];
  const { shape, color } = PRIORITY_MARK[priority];
  const fill = markFill(isa) ?? "outlined";
  const s = size;
  const sw = 1.75;
  const dash = fill === "dashed" ? "3 2" : undefined;
  const body = { fill: fill === "filled" ? color : "transparent", stroke: color, strokeWidth: sw, strokeDasharray: dash };
  return (
    <svg data-testid="alarm-marker" data-priority={priority} data-fill={fill} width={s} height={s} viewBox="0 0 20 20"
      role="img" aria-label={`P${priority}`} style={{ flexShrink: 0 }}>
      {shape === "square" && <rect x={2} y={2} width={16} height={16} rx={2} {...body} />}
      {shape === "diamond" && <path d="M10 1.5 L18.5 10 L10 18.5 L1.5 10 Z" {...body} />}
      {shape === "circle" && <circle cx={10} cy={10} r={8} {...body} />}
      <text x={10} y={14} textAnchor="middle" fontSize={11} fontWeight={700}
        fill={fill === "filled" ? "var(--brand-on-danger, #fff)" : color} fontFamily="'IBM Plex Mono', ui-monospace, monospace">{priority}</text>
    </svg>
  );
}
