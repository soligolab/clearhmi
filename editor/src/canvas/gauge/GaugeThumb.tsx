// The preview of a gauge in a menu (13-12-2026, plan
// docs/plans/2026-12-13-gauge-anteprime-e-preset.md): the same layout and the
// same drawing of the canvas (UI rule 1), at the true size of the object,
// made small with a `viewBox`. On the background of the page, with its tone.
// The value is the one of the tag when it arrived; otherwise 62 % of the
// scale, so that the arc, the needle and the thresholds show. The object
// passes through the project object style as on the canvas
// (`styleAndDefaults`): an absent `gauge_style` draws the one of the style.
import { useContext } from "react";
import { useAppStore } from "@/store";
import { ObjectStyleOverride } from "@/canvas/objectStyleContext";
import { styleAndDefaults } from "@/predefinitiCampi";
import { defaultObjectSubtleColor, defaultObjectTextColor, isDarkPage } from "@/theme";
import { cssFamiglia } from "@/font/famiglie";
import { measureSynopticText } from "@/canvas/textWidth";
import type { SynopticObject } from "@/types";
import { gaugeInput, GaugeDrawing } from "./Gauge";
import { gaugeLayout } from "./gaugeLayout";

/** The value of a preview when the tag has none: 62 % of the scale. */
export function sampleValue(min: number, max: number): number {
  return min + (max - min) * 0.62;
}

export function GaugeThumb({ obj: own, background, width = 64, height = 56 }: {
  obj: SynopticObject;
  /** The colour of the page, as a hex: the tone of the «auto» colours. */
  background: string;
  width?: number;
  height?: number;
}) {
  const projectStyle = useAppStore((s) => s.project?.object_style?.name);
  const styleName = useContext(ObjectStyleOverride) ?? projectStyle;
  const obj = styleAndDefaults(own, styleName, isDarkPage(background));
  const live = useAppStore((s) => (obj.tag ? s.tagValues[obj.tag] : undefined));
  const sp = useAppStore((s) => (obj.gauge_sp_tag ? s.tagValues[obj.gauge_sp_tag] : undefined));
  const tags = { ...(obj.tag ? { [obj.tag]: live } : {}), ...(obj.gauge_sp_tag ? { [obj.gauge_sp_tag]: sp } : {}) };
  const input = gaugeInput(obj, tags, isDarkPage(background));
  const value = input.value ?? sampleValue(input.min, input.max);
  const family = cssFamiglia(obj.font_family);
  const layout = gaugeLayout({ ...input, value }, (t, s) => measureSynopticText(t, s, family));
  // Some shapes go out of the box (the round ends of the track, a dial): a
  // margin of 8 % on each side.
  const m = Math.max(input.w, input.h) * 0.08;
  return (
    <svg viewBox={`${-m} ${-m} ${input.w + 2 * m} ${input.h + 2 * m}`} width={width} height={height}
      aria-hidden="true" style={{
        flex: "none", display: "block", background, borderRadius: 3,
        // The «auto» colours (the value, the needle) read these variables. The
        // menu is out of the canvas: without them a light page takes the text
        // colour of the IDE, and the value is light on light.
        ["--synoptic-text" as string]: defaultObjectTextColor(background),
        ["--synoptic-subtle" as string]: defaultObjectSubtleColor(background),
      }}>
      <GaugeDrawing layout={layout} x={0} y={0} fontFamily={family} />
    </svg>
  );
}
