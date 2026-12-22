// The «Live value» column of the Tags tab, raw or formatted (phase C1 of the
// plan docs/archive/2026-12-01-assistente-pipe-e-foglie.md, 02-12-2026).
//
// Formatted is the rule of the pipe labels (`formatFromTag`): the decimals and
// the unit of the tag or, for a leaf, of the member. Without `decimals` the
// number stays as it is; a string or a boolean does not change. One function,
// so the column and the widgets cannot disagree.
import { formatFromTag } from "@/canvas/pipeLabels";
import type { DescrizioneTag } from "@/tag/forma";

export type LiveMode = "raw" | "formatted";

const MEMORY = "hmi.tags.liveValueMode";

/** The mode this person chose last time (a preference of the IDE, in this
 *  browser). Raw when nothing was chosen: it was the only mode before. */
export function rememberedLiveMode(): LiveMode {
  try { return localStorage.getItem(MEMORY) === "formatted" ? "formatted" : "raw"; } catch { return "raw"; }
}

export function rememberLiveMode(m: LiveMode): void {
  try { localStorage.setItem(MEMORY, m); } catch { /* no storage: the choice lasts the session */ }
}

/** The text of a live value. */
export function liveText(
  value: number | string | boolean,
  d: Pick<DescrizioneTag, "decimals" | "unit"> | undefined,
  mode: LiveMode,
): string {
  if (mode === "raw" || typeof value !== "number") return String(value);
  return formatFromTag(value, d);
}
