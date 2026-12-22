// The preview of the value of a variable that does not exist yet (phase 4 of
// docs/plans/2026-12-05-valori-live-dei-dispositivi.md, 09-12-2026).
//
// The test read of a Modbus device gives the value after the wire format, the
// register `scale` and the register texts (`decode_row`, hmi-plugin-modbus).
// The runtime then does two more steps in `TagDb::ingest`, which a test read
// does not do: the raw→eng scaling of the tag, and the conversion to the type
// of the tag. This module does the same two steps in the IDE, with the
// properties of the draft, so the «Value» column shows the value the tag will
// have. Then the label, the decimals and the unit, as the viewers show it.

import { testoValoreTag } from "@/editor/RigaTagLive";
import { tipoDi } from "@/tag/tipiScalari";

/** The properties that change the value or its text. A `TagDef` and a
 *  `Membro` both fit. */
export interface PreviewShape {
  data_type?: string;
  raw_min?: number;
  raw_max?: number;
  eng_min?: number;
  eng_max?: number;
  decimals?: number;
  unit?: string;
  value_labels?: Record<string, string>;
}

/** `LinearScale::to_eng` (hmi-core/src/tag.rs): linear, with no limits, on
 *  integers too. Only with the four fields and `raw_max != raw_min`. Booleans
 *  and texts do not change. */
export function scaleToEng(v: unknown, s: PreviewShape): unknown {
  const { raw_min, raw_max, eng_min, eng_max } = s;
  if (raw_min === undefined || raw_max === undefined || eng_min === undefined || eng_max === undefined) return v;
  if (raw_max === raw_min || typeof v !== "number") return v;
  return eng_min + ((v - raw_min) * (eng_max - eng_min)) / (raw_max - raw_min);
}

/** The ranges of `TipoScalare::intervallo` (hmi-core/src/tipo.rs). 64-bit
 *  limits stay at the safe integers of JavaScript. */
const RANGES: Record<string, [number, number]> = {
  i8: [-128, 127],
  i16: [-32768, 32767],
  i32: [-2147483648, 2147483647],
  i64: [Number.MIN_SAFE_INTEGER, Number.MAX_SAFE_INTEGER],
  u8: [0, 255],
  u16: [0, 65535],
  u32: [0, 4294967295],
  u64: [0, Number.MAX_SAFE_INTEGER],
};

/** `TipoScalare::converti_lettura` for numbers: a real on an integer type is
 *  rounded, then held to the range of the type. A real type keeps the value. */
export function convertToType(v: unknown, dataType: string | undefined): unknown {
  if (typeof v !== "number" || !Number.isFinite(v)) return v;
  const tipo = tipoDi(dataType);
  if (!tipo || tipo.categoria !== "intero") return v;
  const [lo, hi] = RANGES[tipo.nome] ?? [Number.MIN_SAFE_INTEGER, Number.MAX_SAFE_INTEGER];
  return Math.min(hi, Math.max(lo, Math.round(v)));
}

/** The text of a value as the viewers show it: the label of an integer
 *  value, or the value with the decimals and the unit. */
export function valueText(v: unknown, s: PreviewShape): string {
  const n = typeof v === "number" ? v : NaN;
  const label = Number.isInteger(n) ? s.value_labels?.[String(n)] : undefined;
  return label ?? testoValoreTag(v, s.decimals, s.unit);
}

/** The value a variable with the properties `s` will have, from the value of
 *  a test read: scaling, then the type. */
export function previewValue(read: unknown, s: PreviewShape): unknown {
  return convertToType(scaleToEng(read, s), s.data_type);
}
