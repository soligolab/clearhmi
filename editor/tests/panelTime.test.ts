// The panel's time on the web pages (plan
// docs/archive/2026-12-01-datetime-in-ora-locale-nei-widget.md).
import { afterEach, describe, expect, it } from "vitest";
import {
  panelFieldToMs, panelParts, panelTimeString, panelTimeZone, panelWallToMs, setPanelTimeZone,
} from "@/canvas/panelTime";
import { formatValue } from "@/canvas/formatValue";

const INVERNO = Date.UTC(2026, 11, 1, 11, 34, 56); // 2026-12-01 11:34:56 UTC
const ESTATE = Date.UTC(2026, 8, 22, 11, 4, 39); // 2026-09-22 11:04:39 UTC

afterEach(() => setPanelTimeZone(undefined));

describe("panelTime", () => {
  it("writes the panel's time, daylight saving included", () => {
    setPanelTimeZone("Europe/Rome");
    expect(panelParts(INVERNO)).toMatchObject({ anno: 2026, mese: 12, giorno: 1, ore: 12, minuti: 34, secondi: 56 });
    expect(panelParts(ESTATE)).toMatchObject({ ore: 13, minuti: 4, secondi: 39 });
    expect(panelParts(INVERNO).giornoSettimana).toBe(2); // a Tuesday
  });

  it("takes the offset when the name is missing, and the browser's zone with neither", () => {
    setPanelTimeZone(undefined, 60);
    expect(panelParts(INVERNO).ore).toBe(12);
    expect(panelTimeZone()).toBeUndefined();
    setPanelTimeZone(undefined);
    expect(panelParts(INVERNO).ore).toBe(new Date(INVERNO).getHours());
  });

  it("a zone the browser does not know counts as no zone (decision 4)", () => {
    setPanelTimeZone("Mars/Olympus_Mons");
    expect(panelTimeZone()).toBeUndefined();
    expect(panelParts(INVERNO).ore).toBe(new Date(INVERNO).getHours());
  });

  it("reads a wall-clock time of the panel back to the instant, on both sides of a change", () => {
    setPanelTimeZone("Europe/Rome");
    expect(panelWallToMs(2026, 12, 1, 12, 34, 56)).toBe(INVERNO);
    expect(panelWallToMs(2026, 9, 22, 13, 4, 39)).toBe(ESTATE);
    expect(panelFieldToMs("2026-12-01T12:34")).toBe(Date.UTC(2026, 11, 1, 11, 34));
    expect(Number.isNaN(panelFieldToMs("ieri"))).toBe(true);
  });

  it("the locale strings take the panel's zone too", () => {
    setPanelTimeZone("Europe/Rome");
    expect(panelTimeString(INVERNO, "it-IT", { hour: "2-digit", minute: "2-digit" })).toBe("12:34");
    setPanelTimeZone(undefined, 120);
    expect(panelTimeString(INVERNO, "it-IT", { hour: "2-digit", minute: "2-digit" })).toBe("13:34");
  });

  it("the format: panel's time by default, UTC with _utc", () => {
    setPanelTimeZone("Europe/Rome");
    expect(formatValue(INVERNO, "{value:datetime}")).toBe("2026-12-01 12:34:56");
    expect(formatValue(INVERNO, "{value:datetime_utc}")).toBe("2026-12-01 11:34:56");
    expect(formatValue(INVERNO, "{value:time_utc} UTC")).toBe("11:34:56 UTC");
  });
});
