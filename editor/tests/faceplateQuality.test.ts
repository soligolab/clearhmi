// The quality of a faceplate (collaudo of the dev.7, 28-11-2026): same rules
// as `effects.rs` on the panel (test `il_faceplate_mostra_la_qualita_peggiore`).
import { describe, expect, it } from "vitest";
import { faceplateQualityTags, worstTagState } from "@/canvas/faceplateQuality";
import type { FaceplateDef, SynopticObject, TagState } from "@/types";

const st = (quality: TagState["quality"], timestamp_ms = 1000): TagState =>
  ({ value: 0, quality, timestamp_ms }) as TagState;

// The light of CasaDemo: a parameter of type tag, read by a child.
const luce: FaceplateDef = {
  id: "luce", label: "Luce",
  params: [{ name: "nome", type: "string" }, { name: "stato", type: "tag" }],
  objects: [
    { id: "nome", type: "text", x: 0, y: 0, text: "{nome}" },
    { id: "stato", type: "text_list", x: 0, y: 0, tag: "{stato}" },
  ] as SynopticObject[],
};
// The thermostat: a root of type string, the children read `{radice}.…`.
const termostato: FaceplateDef = {
  id: "termostato", label: "Termostato",
  params: [{ name: "nome", type: "string" }, { name: "radice", type: "string" }],
  objects: [
    { id: "acceso", type: "text_list", x: 0, y: 0, tag: "{radice}.on" },
    { id: "misurata", type: "text", x: 0, y: 0, tag: "{radice}.temperature" },
  ] as SynopticObject[],
};

describe("faceplateQuality", () => {
  it("takes the tag parameters and the tags of the children", () => {
    expect(faceplateQualityTags({ faceplate_params: { nome: "Mansarda", stato: "attic_relay.state" } }, luce))
      .toEqual(["attic_relay.state"]);
    expect(faceplateQualityTags({ faceplate_params: { nome: "Studio", radice: "thermostat_study" } }, termostato))
      .toEqual(["thermostat_study.on", "thermostat_study.temperature"]);
    // No definition, no tags; a parameter with no value leaves no tag.
    expect(faceplateQualityTags({}, undefined)).toEqual([]);
    expect(faceplateQualityTags({ faceplate_params: { nome: "x" } }, termostato)).toEqual([]);
  });

  it("gives the worst state, without the tags never received", () => {
    const tv = {
      a: st("Good"), b: st("Uncertain"), c: st("Bad"), mai: st("Uncertain", 0),
    };
    expect(worstTagState(["a", "b", "c"], tv)?.quality).toBe("Bad");
    expect(worstTagState(["a", "b"], tv)?.quality).toBe("Uncertain");
    expect(worstTagState(["a", "mai"], tv)?.quality).toBe("Good");
    expect(worstTagState(["mai", "x"], tv)).toBeUndefined();
  });
});
