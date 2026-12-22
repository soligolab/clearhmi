// The panel's time on the web pages (plan
// docs/archive/2026-12-01-datetime-in-ora-locale-nei-widget.md, decisions of
// 03-12-2026). Every time a page of the viewer shows (the `{value:datetime}`
// format, the clock, the trend axes, the table and alarm times) is in the
// panel's time zone, also for a browser in another zone: it is the plant's
// time, the one of the PLC, the cron, the reports and the LVGL screen.
//
// The runtime says its zone in `/api/system`: the IANA name (`Europe/Rome`),
// or only the offset from UTC when the name is lost (podman can copy
// `/etc/localtime` instead of linking it). Without either, or with a name the
// browser does not know, the browser's own zone, with no notice (decision 4).
import { api } from "@/api/client";

/** The parts of an instant in the panel's time. */
export interface PanelParts {
  anno: number;
  mese: number; // 1–12
  giorno: number;
  ore: number; // 0–23
  minuti: number;
  secondi: number;
  giornoSettimana: number; // 0 = Sunday, as Date.getDay()
}

let zone: string | undefined;
let fixedOffsetMin: number | undefined;
let formatter: Intl.DateTimeFormat | undefined;

/** The zone to give `Intl` in a `timeZone` option: the panel's, or undefined
 *  for the browser's. With only an offset there is no IANA name to give. */
export function panelTimeZone(): string | undefined {
  return zone;
}

/** Sets the panel's zone. A name `Intl` refuses counts as no name. Exported for
 *  the tests and for the IDE, which reads `/api/system` by itself. */
export function setPanelTimeZone(name: string | undefined | null, offsetMin?: number | null): void {
  zone = undefined;
  formatter = undefined;
  fixedOffsetMin = undefined;
  if (name) {
    try {
      formatter = partsFormatter(name);
      zone = name;
    } catch {
      // A zone this browser does not know: the offset below, or the browser's.
    }
  }
  if (!zone && typeof offsetMin === "number" && Number.isFinite(offsetMin)) fixedOffsetMin = offsetMin;
}

function partsFormatter(timeZone: string | undefined): Intl.DateTimeFormat {
  return new Intl.DateTimeFormat("en-US", {
    timeZone, hourCycle: "h23", weekday: "short",
    year: "numeric", month: "numeric", day: "numeric",
    hour: "numeric", minute: "numeric", second: "numeric",
  });
}

const GIORNI: Record<string, number> = { Sun: 0, Mon: 1, Tue: 2, Wed: 3, Thu: 4, Fri: 5, Sat: 6 };

/** The parts of an instant (milliseconds since the epoch) in the panel's time. */
export function panelParts(ms: number): PanelParts {
  if (fixedOffsetMin !== undefined) {
    const d = new Date(ms + fixedOffsetMin * 60_000);
    return {
      anno: d.getUTCFullYear(), mese: d.getUTCMonth() + 1, giorno: d.getUTCDate(),
      ore: d.getUTCHours(), minuti: d.getUTCMinutes(), secondi: d.getUTCSeconds(),
      giornoSettimana: d.getUTCDay(),
    };
  }
  if (!zone) {
    const d = new Date(ms);
    return {
      anno: d.getFullYear(), mese: d.getMonth() + 1, giorno: d.getDate(),
      ore: d.getHours(), minuti: d.getMinutes(), secondi: d.getSeconds(),
      giornoSettimana: d.getDay(),
    };
  }
  formatter ??= partsFormatter(zone);
  const p: Record<string, string> = {};
  for (const x of formatter.formatToParts(new Date(ms))) p[x.type] = x.value;
  return {
    anno: Number(p.year), mese: Number(p.month), giorno: Number(p.day),
    ore: Number(p.hour) % 24, minuti: Number(p.minute), secondi: Number(p.second),
    giornoSettimana: GIORNI[p.weekday] ?? 0,
  };
}

/** The panel's offset from UTC at that instant, in milliseconds. */
function offsetAt(ms: number): number {
  const p = panelParts(ms);
  return Date.UTC(p.anno, p.mese - 1, p.giorno, p.ore, p.minuti, p.secondi) - Math.floor(ms / 1000) * 1000;
}

/** A wall-clock time of the panel (as a `datetime-local` field writes it) as
 *  milliseconds since the epoch. Two passes settle a change of daylight saving. */
export function panelWallToMs(anno: number, mese: number, giorno: number, ore: number, minuti: number, secondi = 0): number {
  const muro = Date.UTC(anno, mese - 1, giorno, ore, minuti, secondi);
  let ms = muro - offsetAt(muro);
  ms = muro - offsetAt(ms);
  return ms;
}

/** The options `toLocaleString`/`toLocaleTimeString` need to write in the
 *  panel's time. With only an offset, `Intl` has no zone to take: then the
 *  instant is moved by the offset and written as UTC. */
export function panelLocaleArgs(ms: number): { date: Date; timeZone: string | undefined } {
  if (fixedOffsetMin !== undefined) return { date: new Date(ms + fixedOffsetMin * 60_000), timeZone: "UTC" };
  return { date: new Date(ms), timeZone: zone };
}

let loading: Promise<void> | null = null;

/** Reads the panel's zone from `/api/system` once. A runtime that does not
 *  answer, or an old one without the fields, leaves the browser's zone. */
export function loadPanelTimeZone(): Promise<void> {
  loading ??= api
    .getSystemStatus()
    .then((s) => setPanelTimeZone(s.panel_time_zone, s.panel_utc_offset_min))
    .catch(() => {
      loading = null;
    });
  return loading;
}

/** `toLocaleTimeString` in the panel's time. */
export function panelTimeString(ms: number, locale?: string, opts?: Intl.DateTimeFormatOptions): string {
  const { date, timeZone } = panelLocaleArgs(ms);
  return date.toLocaleTimeString(locale, { ...opts, timeZone });
}

/** `toLocaleString` (date and time) in the panel's time. */
export function panelDateTimeString(ms: number, locale?: string, opts?: Intl.DateTimeFormatOptions): string {
  const { date, timeZone } = panelLocaleArgs(ms);
  return date.toLocaleString(locale, { ...opts, timeZone });
}

/** A `datetime-local` value (`2026-12-03T14:05`) read as the panel's time; NaN
 *  when it does not parse. */
export function panelFieldToMs(v: string): number {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(v);
  if (!m) return Number.NaN;
  return panelWallToMs(+m[1], +m[2], +m[3], +m[4], +m[5], m[6] ? +m[6] : 0);
}
