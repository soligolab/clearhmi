// The named styles of gauge, slider and pipe in the properties panel, with
// the project object style (S4 of
// docs/plans/2026-10-30-stile-grafico-di-progetto.md).
//
// Before the project style an absent `gauge_style`, `slider_style` or
// `pipe_style` was always `classic`, `classico` or `flat`. Now an absent field
// takes the value of the project style first (`objectStyleValue`), as the
// canvas draws it (`styleAndDefaults`). The panel shows that value and marks
// it as coming from the style. A choice equal to what «absent» draws clears
// the field; another choice writes it, also `classic` / `classico` / `flat`
// when the style says otherwise.

import { useContext } from "react";
import { ObjectStyleOverride } from "@/canvas/objectStyleContext";
import { objectStyleValue } from "@/objectStyle";
import { useAppStore } from "@/store";
import type { SynopticObject } from "@/types";

/** The named style fields and the value that an absent field drew before
 *  the project style. */
export const NAMED_STYLE_FALLBACK = {
  gauge_style: "classic",
  slider_style: "classico",
  pipe_style: "flat",
} as const;

export type NamedStyleField = keyof typeof NAMED_STYLE_FALLBACK;

const NAMED_STYLE_TYPE: Record<NamedStyleField, string> = {
  gauge_style: "gauge",
  slider_style: "slider",
  pipe_style: "pipe",
};

export interface NamedStyle {
  /** What the canvas draws: the field, else the style, else the fallback. */
  value: string;
  /** What an absent field draws: the value of the style, else the fallback. */
  base: string;
  /** The value of the project style; `undefined`: the style says nothing. */
  styleValue: string | undefined;
  /** The field is absent and the value comes from the project style. */
  fromStyle: boolean;
}

/** The effective named style of `obj` with the project style `style`. */
export function namedStyleOf(obj: SynopticObject, field: NamedStyleField, style: string | undefined, dark: boolean): NamedStyle {
  const raw = (obj as unknown as Record<string, unknown>)[field];
  const own = typeof raw === "string" && raw !== "" ? raw : undefined;
  const styleValue = styleText(style, NAMED_STYLE_TYPE[field], field, dark);
  const base = styleValue ?? NAMED_STYLE_FALLBACK[field];
  return { value: own ?? base, base, styleValue, fromStyle: own === undefined && styleValue !== undefined };
}

/** A text value of the project style for one field (a colour, a name);
 *  `undefined` when the style says nothing. */
export function styleText(style: string | undefined, type: string, field: string, dark: boolean): string | undefined {
  const v = objectStyleValue(style, type, field, dark);
  return typeof v === "string" ? v : undefined;
}

/** What a choice writes: absent when it is what an absent field draws. */
export function namedStyleWrite(chosen: string, ns: NamedStyle): string | undefined {
  return chosen === ns.base ? undefined : chosen;
}

/** The name of the project object style for the objects of the panel: the
 *  draft of the «Style» tab when there is one, else the open project. The
 *  same source as the canvas (`SvgObjectCorpo`). */
export function useProjectObjectStyle(): string | undefined {
  const override = useContext(ObjectStyleOverride);
  const project = useAppStore((s) => s.project?.object_style?.name);
  return override ?? project;
}
