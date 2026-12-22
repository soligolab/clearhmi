// The quality of a faceplate (collaudo of the dev.7, 28-11-2026, plan
// docs/archive/2026-11-28-correzioni-collaudo-dev7.md). A faceplate has no `tag`
// of its own: it reads its tags through its parameters, and its children show
// them. Before, a Bad value inside a faceplate never showed: the light of the
// printer said «Off» and the thermostat «0.0 °C» as good values.
//
// The rule: the faceplate shows the worst quality of its tags. Its tags are
// the parameters of type `tag` and the `tag` of each child, after the
// parameters are substituted. A tag never received does not count (a command
// tag that only gets written stays Uncertain for ever).
//
// Twin of `tag_del_faceplate` and `qualita_peggiore` in
// `hmi-lvgl-viewer/src/effects.rs`: change both together.
import type { FaceplateDef, SynopticObject, TagState } from "@/types";
import { effectiveFaceplateParams, figliDelFaceplate } from "./parametriFaceplate";
import { maiRicevuto } from "./maiRicevuto";

/** The tags whose quality a faceplate shows, without repeats. */
export function faceplateQualityTags(
  obj: Pick<SynopticObject, "faceplate_params" | "faceplate_overrides">,
  def: FaceplateDef | undefined,
): string[] {
  if (!def) return [];
  const out = new Set<string>();
  const params = effectiveFaceplateParams(def, obj.faceplate_params);
  for (const p of def.params) {
    if (typeof p === "object" && p.type === "tag") {
      const v = params[p.name];
      if (v) out.add(v);
    }
  }
  for (const child of figliDelFaceplate(obj, def)) {
    // A placeholder left (a parameter with no value) is not a tag.
    if (child.tag && !child.tag.includes("{")) out.add(child.tag);
  }
  return [...out];
}

const RANK: Record<string, number> = { Good: 0, Uncertain: 1, Bad: 2 };

/** The worst state among `tags`: Bad before Uncertain before Good. Tags with
 *  no value and tags never received do not count. */
export function worstTagState(
  tags: readonly string[],
  tagValues: Record<string, TagState | undefined>,
): TagState | undefined {
  let worst: TagState | undefined;
  for (const t of tags) {
    const tv = tagValues[t];
    if (!tv || maiRicevuto(tv)) continue;
    if (!worst || (RANK[tv.quality] ?? 0) > (RANK[worst.quality] ?? 0)) worst = tv;
  }
  return worst;
}
