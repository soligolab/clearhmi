import { useTranslation } from "react-i18next";
import { useAppStore } from "@/store";
import { AlarmMarker } from "@/components/AlarmMarker";
import { ruoloCheServe } from "@/auth/permessoScrittura";
import type { AlarmState, TagDef, TagState } from "@/types";
import { clock, type ConnectionState } from "./connection";
import { formatRowValue, type CommandRow, type PageRow } from "./pageValues";

const MONO = "'IBM Plex Mono', ui-monospace, monospace";

/** The worst alarm that is not normal on a tag, for the mark on the left. */
function alarmOn(alarms: Record<string, AlarmState>, tag: string): AlarmState | undefined {
  let worst: AlarmState | undefined;
  const rank = { Critical: 3, Warning: 2, Info: 1 } as const;
  for (const a of Object.values(alarms)) {
    if (a.def.tag !== tag || a.isa_state === "normal") continue;
    const s = a.severity ?? a.def.severity ?? "Warning";
    const w = worst ? (worst.severity ?? worst.def.severity ?? "Warning") : null;
    if (!w || rank[s] > rank[w]) worst = a;
  }
  return worst;
}

/** The role a command asks and the user does not have, or `null`. */
export function missingRoleOf(row: CommandRow, role: string | null, tags: TagDef[] | undefined,
  types: Parameters<typeof ruoloCheServe>[3]): string | null {
  return ruoloCheServe(row.obj, role, tags, types)?.ruolo ?? null;
}

/**
 * «In questa pagina»: rows of 48 px, the label, the value in Mono 18 px and
 * the unit. A value that is old shows «—» and, under it, the last value with
 * its time: the old number never stays in the place of the value.
 */
export function PageValues({ rows, connection, onCommand, onLogin }: {
  rows: PageRow[];
  connection: ConnectionState;
  onCommand: (row: CommandRow) => void;
  onLogin: () => void;
}) {
  const { t } = useTranslation();
  const tagValues = useAppStore((s) => s.tagValues);
  const alarms = useAppStore((s) => s.alarms);
  const project = useAppStore((s) => s.project);
  const role = useAppStore((s) => s.authRole);
  const onOff: [string, string] = [t("operator.on"), t("operator.off")];
  const tagDef = (id: string) => project?.tags?.find((x) => x.id === id);

  if (rows.length === 0) {
    return <div data-testid="op-values-empty" style={{ padding: "12px 0", fontSize: 14, color: "var(--brand-text-muted, #94a3b8)" }}>{t("operator.noValues")}</div>;
  }

  const show = (tag: string, decimals: number | undefined, unit: string | undefined) => {
    const st: TagState | undefined = tagValues[tag];
    const labels = tagDef(tag)?.value_labels;
    const text = formatRowValue(st?.value, decimals, labels, onOff);
    const withUnit = unit && typeof st?.value === "number" ? `${text} ${unit}` : text;
    if (st?.quality === "Bad") return { main: t("operator.notValid"), bad: true, sub: null as string | null };
    const old = connection === "offline" || st?.quality === "Uncertain";
    if (old && st) return { main: "—", bad: false, sub: t("operator.lastAt", { value: withUnit, time: clock(st.timestamp_ms) }) };
    if (connection === "reconnecting" && st) return { main: text, bad: false, sub: t("operator.atTime", { time: clock(st.timestamp_ms) }) };
    return { main: text, bad: false, sub: null };
  };

  return (
    <div data-testid="op-values">
      {rows.map((r) => {
        const alarm = alarmOn(alarms, r.kind === "command" ? r.stateTag : r.tag);
        const mark = alarm ? <AlarmMarker severity={alarm.severity ?? alarm.def.severity ?? "Warning"} isa={alarm.isa_state} size={20} /> : null;
        if (r.kind === "value") {
          const v = show(r.tag, r.decimals, r.unit);
          return (
            <div key={r.key} data-testid={`op-value-${r.tag}`} style={{ display: "flex", alignItems: "center", gap: 10, minHeight: 48, borderBottom: "1px solid var(--brand-surface-2, #334155)" }}>
              {mark}
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{r.label}</div>
                {v.sub && <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>{v.sub}</div>}
              </div>
              <span style={{ fontFamily: MONO, fontSize: 18, fontWeight: 500, color: v.bad ? "var(--brand-danger, #ef4444)" : undefined }}>{v.main}</span>
              <span style={{ width: 40, fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>{v.bad || v.main === "—" ? "" : r.unit ?? ""}</span>
            </div>
          );
        }
        const v = show(r.stateTag, r.decimals, r.unit);
        const missing = missingRoleOf(r, role, project?.tags, project?.types);
        const offline = connection === "offline";
        const label = r.action.type === "write" ? `${r.actionLabel}…` : t("operator.setEllipsis");
        return (
          <div key={r.key} data-testid={`op-command-${r.key}`} style={{ display: "flex", alignItems: "center", gap: 10, minHeight: 60, borderBottom: "1px solid var(--brand-surface-2, #334155)" }}>
            {mark}
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{r.label}</div>
              <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
                {offline ? t("operator.notAvailableOffline") : t("operator.nowValue", { value: v.main })}
              </div>
            </div>
            {missing && !offline ? (
              <button type="button" data-testid={`op-command-role-${r.key}`} onClick={onLogin} style={{
                minHeight: 44, padding: "0 10px", borderRadius: 6, cursor: "pointer", fontSize: 12,
                border: "1px solid var(--brand-border, #475569)", background: "transparent", color: "inherit",
              }}>{t("operator.needsRole", { role: missing })}</button>
            ) : (
              <button type="button" data-testid={`op-command-open-${r.key}`} disabled={offline} onClick={() => onCommand(r)} style={{
                height: 44, padding: "0 18px", borderRadius: 6, fontWeight: 600, cursor: offline ? "not-allowed" : "pointer",
                border: `1px ${offline ? "dashed" : "solid"} var(--brand-border, #475569)`, background: "transparent",
                color: "inherit", opacity: offline ? 0.6 : 1, whiteSpace: "nowrap",
              }}>{label}</button>
            )}
          </div>
        );
      })}
    </div>
  );
}
