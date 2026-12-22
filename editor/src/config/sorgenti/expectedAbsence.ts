/** The expected absence of a source (17-12-2026, plan
 *  `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`).
 *
 *  Pure helpers. The twins in Rust are `SourceDef::expected_absence` and
 *  `tag_expected_absence` in `hmi-core/src/project.rs`. Only Modbus TCP and
 *  Modbus RTU have the field today.
 *
 *  Two tags, two owners:
 *  - the **condition tag** (`expected_absence.tag`) is read by the source, not
 *    written. It does not go in `sourceTagIds` (`tagCatalog.ts`): there the
 *    λ panel would say «a source writes it». It is a reference of the project
 *    all the same, so the save creates it when it is new (`riconciliaTag.ts`);
 *  - `<source>.expected_absence` is written by the runtime for the source,
 *    like `<source>.disponibile`. */
import type { ExpectedAbsence, SourceDef } from "@/types";
import { eBusModbus } from "@/config/sorgenti/modbusDispositivi";

/** The expected absence of a source; `undefined` for the protocols without it. */
export function expectedAbsenceOf(src: SourceDef): ExpectedAbsence | undefined {
  return eBusModbus(src) ? src.expected_absence : undefined;
}

/** The tag in which the runtime writes whether the source is at rest. */
export function expectedAbsenceTag(sourceId: string): string {
  return `${sourceId}.expected_absence`;
}

/** The condition tag of a source, without the spaces; `undefined` if none. */
export function conditionTagOf(src: SourceDef): string | undefined {
  const t = expectedAbsenceOf(src)?.tag?.trim();
  return t ? t : undefined;
}

/** The condition tags of all the sources of a project. */
export function conditionTags(sources: readonly SourceDef[] | undefined): Set<string> {
  const out = new Set<string>();
  for (const s of sources ?? []) {
    const t = conditionTagOf(s);
    if (t) out.add(t);
  }
  return out;
}

/** What the card shows (18-12-2026, phase P7): no absence, a tag, a daily
 *  window, or both (the runtime takes either: OR). `both` exists only for a
 *  block that already has the two; the card does not offer it. */
export type AbsenceMode = "none" | "tag" | "window" | "both";

/** The mode of a block. A field written as an empty text still counts: the
 *  card keeps it while the user has not written it yet. */
export function absenceMode(a: ExpectedAbsence | undefined): AbsenceMode {
  if (!a) return "none";
  const tag = a.tag !== undefined;
  const window = a.from !== undefined || a.to !== undefined;
  if (tag && window) return "both";
  if (window) return "window";
  // A block without the tag and without the window: the runtime never rests
  // on it, and the validator says so. The card shows it as «tag», empty.
  return "tag";
}

/** The block for a mode, keeping what the user already wrote for it. */
export function withMode(a: ExpectedAbsence | undefined, mode: AbsenceMode): ExpectedAbsence | undefined {
  const tag = { tag: a?.tag ?? "", ...(a?.when === false ? { when: false } : {}) };
  const window = { from: a?.from ?? "", to: a?.to ?? "" };
  switch (mode) {
    case "none": return undefined;
    case "tag": return tag;
    case "window": return window;
    case "both": return { ...tag, ...window };
  }
}

/** Twin of `hmi_core::daily_window::parse_hhmm`: «HH:MM» (or «H:MM») to the
 *  minute of the day, `undefined` when the text is not a time. */
export function parseHhmm(text: string): number | undefined {
  const m = /^(\d{1,2}):(\d{2})$/.exec(text.trim());
  if (!m) return undefined;
  const h = Number(m[1]);
  const min = Number(m[2]);
  return h < 24 && min < 60 ? h * 60 + min : undefined;
}

const MINUTES_PER_DAY = 24 * 60;

/** What is wrong in the daily window, as the validator says it
 *  (`validate.rs`, `expected_absence_checks`); `undefined` when nothing.
 *  Empty fields are «not written yet»: only one written end is a problem. */
export function windowProblem(
  a: ExpectedAbsence | undefined,
): "badTime" | "oneEnd" | "empty" | "oneMinuteOut" | undefined {
  const from = a?.from?.trim() ?? "";
  const to = a?.to?.trim() ?? "";
  const f = parseHhmm(from);
  const t = parseHhmm(to);
  if ((from && f === undefined) || (to && t === undefined)) return "badTime";
  if (!from !== !to) return "oneEnd";
  if (f === undefined || t === undefined) return undefined;
  if (f === t) return "empty";
  // `00:00`-`23:59` looks like «always», but `to` is excluded.
  if ((t + 1) % MINUTES_PER_DAY === f) return "oneMinuteOut";
  return undefined;
}
