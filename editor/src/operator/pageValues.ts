import type { SynopticObject, TagDef, TagState } from "@/types";

/**
 * «In questa pagina» (phase 2c, board «Specifiche dell'operatore», section 1):
 * the values and the commands of a page, read from the objects that have a
 * tag. The page of the integrator stays as it is drawn; this list is the part
 * that the phone can read and operate with a finger.
 */

type Value = string | number | boolean;

/** The objects that show their `tag` as the main datum. */
const SHOW_THE_TAG = new Set([
  "gauge", "led", "state_lamp", "progress_bar", "text", "text_list", "kpi_tile", "sparkline",
]);

export interface ValueRow {
  kind: "value";
  key: string;
  label: string;
  tag: string;
  unit?: string;
  decimals?: number;
}

/** How a command finds the value to write. */
export type CommandAction =
  /** One or more fixed writes (a button, a symbol, a checkbox). */
  | { type: "write"; writes: (current: TagState | undefined) => { tag: string; value: Value }[] }
  /** A number that the operator types (a setpoint, a slider). */
  | { type: "number"; min?: number; max?: number; step?: number }
  /** One option of a radio. */
  | { type: "choice"; options: { label: string; value: Value }[] };

export interface CommandRow {
  kind: "command";
  key: string;
  label: string;
  /** The tag that the command writes (the first one, for assignments). */
  tag: string;
  /** The tag that shows the state now (`state_tag` of a symbol, or `tag`). */
  stateTag: string;
  unit?: string;
  decimals?: number;
  /** The text of the button, «Avvia…». */
  actionLabel: string;
  action: CommandAction;
  obj: SynopticObject;
}

export type PageRow = ValueRow | CommandRow;

function asBool(v: Value | undefined): boolean {
  if (typeof v === "boolean") return v;
  if (typeof v === "number") return v !== 0;
  if (typeof v === "string") return v === "true" || v === "1";
  return false;
}

/** The writes of a button or of a command symbol, as the canvas does them.
 *  `momentary` is not here: a phone does not hold a value while a finger is
 *  down, so it stays on the page. */
function buttonWrites(o: SynopticObject, tag: string): CommandAction | null {
  if (o.assegnazioni?.length) {
    const list = o.assegnazioni.filter((a) => a.tag).map((a) => ({ tag: a.tag, value: a.valore }));
    return { type: "write", writes: () => list };
  }
  const mode = o.button_mode ?? "write";
  switch (mode) {
    case "write": return { type: "write", writes: () => [{ tag, value: o.write_value ?? true }] };
    case "set": return { type: "write", writes: () => [{ tag, value: true }] };
    case "reset": return { type: "write", writes: () => [{ tag, value: false }] };
    case "toggle": return { type: "write", writes: (cur) => [{ tag, value: !asBool(cur?.value) }] };
    case "increment":
    case "decrement": {
      const step = (o.step ?? 1) * (mode === "increment" ? 1 : -1);
      return {
        type: "write",
        writes: (cur) => {
          const now = typeof cur?.value === "number" ? cur.value : Number(cur?.value ?? 0) || 0;
          let next = now + step;
          if (o.max !== undefined) next = Math.min(o.max, next);
          if (o.min !== undefined) next = Math.max(o.min, next);
          return [{ tag, value: next }];
        },
      };
    }
    default: return null;
  }
}

export function pageRows(
  objects: readonly SynopticObject[],
  tags: readonly TagDef[] | undefined,
  text: (s: string) => string = (s) => s,
): PageRow[] {
  const tagDef = (id: string) => tags?.find((t) => t.id === id);
  const labelOf = (o: SynopticObject, tag: string) =>
    text(o.name?.trim() || "") || tagDef(tag)?.description?.trim() || text(o.label?.trim() || "") || tag;
  const rows: PageRow[] = [];
  const seenValue = new Set<string>();
  const commandTags = new Set<string>();

  for (const o of objects) {
    if (o.read_only) {
      // A read-only control shows its value and nothing else.
      if (o.tag && !seenValue.has(o.tag)) {
        seenValue.add(o.tag);
        rows.push({ kind: "value", key: o.id, label: labelOf(o, o.tag), tag: o.tag,
          unit: o.unit ?? tagDef(o.tag)?.unit, decimals: o.decimals ?? tagDef(o.tag)?.decimals });
      }
      continue;
    }
    const isSymbolCommand = o.type === "symbol" && !!o.command_tag;
    if (o.type === "button" || isSymbolCommand) {
      const tag = (isSymbolCommand ? o.command_tag : o.tag) || o.assegnazioni?.[0]?.tag;
      if (!tag) continue;
      const action = buttonWrites(o, tag);
      if (!action) continue;
      const stateTag = (isSymbolCommand ? o.state_tag : undefined) || tag;
      commandTags.add(stateTag);
      rows.push({
        kind: "command", key: o.id, label: labelOf(o, stateTag), tag, stateTag,
        unit: tagDef(stateTag)?.unit, decimals: tagDef(stateTag)?.decimals,
        actionLabel: text(o.label?.trim() || "") || o.name || tag, action, obj: o,
      });
      continue;
    }
    if (o.type === "checkbox" && o.tag) {
      const on = o.checked_value ?? true;
      const off = o.unchecked_value ?? false;
      const tag = o.tag;
      commandTags.add(tag);
      rows.push({
        kind: "command", key: o.id, label: labelOf(o, tag), tag, stateTag: tag,
        actionLabel: text(o.label?.trim() || "") || tag, obj: o,
        action: { type: "write", writes: (cur) => [{ tag, value: String(cur?.value) === String(on) ? off : on }] },
      });
      continue;
    }
    if ((o.type === "setpoint" || o.type === "slider") && o.tag) {
      commandTags.add(o.tag);
      rows.push({
        kind: "command", key: o.id, label: labelOf(o, o.tag), tag: o.tag, stateTag: o.tag,
        unit: o.unit ?? tagDef(o.tag)?.unit, decimals: o.decimals ?? tagDef(o.tag)?.decimals,
        actionLabel: "", obj: o,
        action: { type: "number", min: o.min, max: o.max, step: o.step },
      });
      continue;
    }
    if (o.type === "radio" && o.tag && o.options?.length) {
      commandTags.add(o.tag);
      rows.push({
        kind: "command", key: o.id, label: labelOf(o, o.tag), tag: o.tag, stateTag: o.tag,
        actionLabel: "", obj: o,
        action: { type: "choice", options: o.options.map((x) => ({ label: text(x.label), value: x.value })) },
      });
      continue;
    }
    if (SHOW_THE_TAG.has(o.type) && o.tag && !seenValue.has(o.tag)) {
      seenValue.add(o.tag);
      rows.push({ kind: "value", key: o.id, label: labelOf(o, o.tag), tag: o.tag,
        unit: o.unit ?? tagDef(o.tag)?.unit, decimals: o.decimals ?? tagDef(o.tag)?.decimals });
    }
  }
  // A value that a command already shows is not repeated.
  return rows.filter((r) => r.kind === "command" || !commandTags.has(r.tag));
}

/** The value as the row shows it: the label of an enum, a number with its
 *  decimals, on/off for a boolean. */
export function formatRowValue(
  v: Value | null | undefined,
  decimals: number | undefined,
  labels: Record<string, string> | undefined,
  onOff: [string, string],
): string {
  if (v === null || v === undefined) return "—";
  if (labels && labels[String(v)] !== undefined) return labels[String(v)];
  if (typeof v === "boolean") return v ? onOff[0] : onOff[1];
  if (typeof v === "number") {
    if (decimals !== undefined) return v.toFixed(decimals);
    return Number.isInteger(v) ? String(v) : v.toFixed(1);
  }
  return String(v);
}

/** The phone pages of a project (phase 2c): the pages the integrator drew
 *  for a phone and marked «per telefono». */
export function phonePagesOf<T extends { phone?: boolean }>(pages: readonly T[]): T[] {
  return pages.filter((p) => p.phone === true);
}

/** The tags of the trend objects of the pages, without repeats, for the Trend
 *  section of the phone. */
export function trendTagsOf(pages: readonly { objects: readonly SynopticObject[] }[]): string[] {
  const out: string[] = [];
  const add = (t: string | undefined) => { if (t && !out.includes(t)) out.push(t); };
  for (const p of pages) {
    for (const o of p.objects) {
      if (o.type !== "trend") continue;
      if (o.trend_tags?.length) o.trend_tags.forEach((tr) => add(tr.tag));
      else { add(o.tag); o.extra_tags?.forEach(add); }
    }
  }
  return out;
}

/**
 * The command under a tap on the stage, in page pixels: the topmost object
 * with a row of «In questa pagina». A tap opens its sheet and never sends
 * (collaudo of phase 2c, 10-12-2026: the page drawn did not answer, and
 * nothing said why). `null` = nothing to command there.
 */
export function commandAt(rows: PageRow[], x: number, y: number): CommandRow | null {
  for (let i = rows.length - 1; i >= 0; i--) {
    const r = rows[i];
    if (r.kind !== "command") continue;
    const o = r.obj;
    const w = o.width ?? 0;
    const h = o.height ?? 0;
    if (x >= o.x && x <= o.x + w && y >= o.y && y <= o.y + h) return r;
  }
  return null;
}
