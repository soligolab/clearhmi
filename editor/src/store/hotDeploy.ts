// The hot deploy in the IDE (13-12-2026, plan
// docs/plans/2026-12-13-quattro-semi-in-una-sessione.md, part 5): the lines of
// the summary and the reasons of a refusal, in the language of the user.
import i18n from "i18next";
import type { HotDeployPreview } from "@/api/client";

type Summary = NonNullable<HotDeployPreview["summary"]>;

/** The reason of a refusal. A code this IDE does not know shows the text of the panel. */
export function hotRefusalText(r: { code: string; text: string }): string {
  const key = `hotDeploy.reason.${r.code}`;
  return i18n.exists(key) ? i18n.t(key) : r.text;
}

/** One line for each thing the hot deploy restarts, adds or removes. A source
 *  with outputs is a warning: its restart passes through the safe state. */
export function hotSummaryLines(s: Summary | null): { text: string; warning?: boolean }[] {
  if (!s) return [];
  const out: { text: string; warning?: boolean }[] = [];
  for (const src of s.sources_restarted) {
    out.push(src.outputs
      ? { text: i18n.t("hotDeploy.sourceOutputs", { id: src.id }), warning: true }
      : { text: i18n.t("hotDeploy.sourceRestarted", { id: src.id }) });
  }
  const list = (key: string, items: string[]) => {
    if (items.length) out.push({ text: i18n.t(key, { count: items.length, list: items.join(", ") }) });
  };
  list("hotDeploy.sourcesStarted", s.sources_started.map((x) => x.id));
  list("hotDeploy.sourcesStopped", s.sources_stopped.map((x) => x.id));
  list("hotDeploy.tagsAdded", s.tags_added);
  list("hotDeploy.tagsRemoved", s.tags_removed);
  list("hotDeploy.tagsReseeded", s.tags_reseeded);
  list("hotDeploy.scriptsRestarted", s.scripts.restarted);
  list("hotDeploy.scriptsStarted", s.scripts.started);
  list("hotDeploy.scriptsStopped", s.scripts.stopped);
  if (s.notifications_restart) out.push({ text: i18n.t("hotDeploy.notifications") });
  if (s.energy_restart) out.push({ text: i18n.t("hotDeploy.energy") });
  if (s.users_replaced) out.push({ text: i18n.t("hotDeploy.users") });
  if (!out.length || out.every((l) => l.text === i18n.t("hotDeploy.users"))) {
    out.unshift({ text: i18n.t("hotDeploy.nothing") });
  }
  return out;
}
