// The pure part of the object «Energy» (06-12-2026).
import { describe, expect, it } from "vitest";
import {
  barsOf, breakdownRows, canDescend, drillDown, isCurrent, kwhText, periodTitle, powerText, rangeOf, scaleMax, shift,
  UNATTRIBUTED_COLOR,
} from "../src/canvas/energyViewModel";
import type { EnergySeries } from "../src/api/client";

describe("the periods", () => {
  it("a day goes from midnight to midnight, in the local time", () => {
    const r = rangeOf("day", new Date(2026, 11, 6, 15, 30));
    expect(new Date(r.from)).toEqual(new Date(2026, 11, 6));
    expect(new Date(r.to)).toEqual(new Date(2026, 11, 7));
    expect(r.grain).toBe("hour");
  });

  it("a month and a year follow the calendar", () => {
    const m = rangeOf("month", new Date(2026, 1, 14));
    expect(new Date(m.from)).toEqual(new Date(2026, 1, 1));
    expect(new Date(m.to)).toEqual(new Date(2026, 2, 1));
    expect(m.grain).toBe("day");
    const y = rangeOf("year", new Date(2026, 5, 1));
    expect(new Date(y.to)).toEqual(new Date(2027, 0, 1));
    expect(y.grain).toBe("month");
  });

  it("◀ and ▶ move by one period, also across the year", () => {
    expect(shift("month", new Date(2026, 0, 20), -1)).toEqual(new Date(2025, 11, 1));
    expect(shift("day", new Date(2026, 11, 31), 1)).toEqual(new Date(2027, 0, 1));
  });

  it("the current period is the one that holds now", () => {
    const now = new Date(2026, 11, 6, 10);
    expect(isCurrent("day", new Date(2026, 11, 6), now)).toBe(true);
    expect(isCurrent("day", new Date(2026, 11, 5), now)).toBe(false);
    expect(isCurrent("year", new Date(2026, 0, 1), now)).toBe(true);
  });

  it("a click on a bar goes down one grain, not below the day", () => {
    expect(drillDown("year")).toBe("month");
    expect(drillDown("month")).toBe("day");
    expect(drillDown("day")).toBeNull();
  });
});

describe("the bars", () => {
  const series: EnergySeries = {
    node: "house", grain: "hour",
    buckets: [{ start_ms: 0, kwh_in: 3 }, { start_ms: 3_600_000, kwh_in: 1 }],
    children: [
      { id: "rack", name: "Rack", buckets: [{ start_ms: 0, kwh_in: 2 }, { start_ms: 3_600_000, kwh_in: 1 }] },
    ],
    unattributed: [{ start_ms: 0, kwh_in: 1 }, { start_ms: 3_600_000, kwh_in: 0 }],
  };

  it("stack the children, then «not attributed» when it is more than 0", () => {
    const bars = barsOf(series, null, "Not attributed");
    expect(bars[0].parts.map((p) => [p.id, p.kwh])).toEqual([["rack", 2], ["", 1]]);
    expect(bars[0].parts[1].color).toBe(UNATTRIBUTED_COLOR);
    expect(bars[1].parts).toHaveLength(1);
    expect(bars[0].previous).toBeNull();
  });

  it("put the period before under the bar at the same position", () => {
    const prev: EnergySeries = { node: "house", grain: "hour", buckets: [{ start_ms: -86_400_000, kwh_in: 5 }] };
    const bars = barsOf(series, prev, "x");
    expect(bars[0].previous).toBe(5);
    expect(bars[1].previous).toBeNull();
    expect(scaleMax(bars)).toBe(5);
  });

  it("a node without children is one bar of its own", () => {
    const bars = barsOf({ node: "tv", grain: "day", buckets: [{ start_ms: 0, kwh_in: 0.4 }] }, null, "x");
    expect(bars[0].parts).toEqual([expect.objectContaining({ id: "tv", kwh: 0.4 })]);
  });

  it("the scale is never 0", () => {
    expect(scaleMax([])).toBe(1);
  });
});

describe("the breakdown", () => {
  it("orders the children by energy and puts «not attributed» last", () => {
    const rows = breakdownRows({
      node: "house", kwh_in: 10, kwh_out: 0, covered_s: 0,
      children: [{ id: "a", name: "A", kwh: 2 }, { id: "b", name: "B", kwh: 5 }], unattributed: 3,
    }, "Not attributed");
    expect(rows.map((r) => [r.name, r.pct])).toEqual([["B", 50], ["A", 20], ["Not attributed", 30]]);
  });

  it("a node goes down only when it has children", () => {
    const cfg = { consumers: [{ id: "rack", children: [{ id: "nas" }] }, { id: "tv" }] };
    expect(canDescend(cfg, "house")).toBe(true);
    expect(canDescend(cfg, "rack")).toBe(true);
    expect(canDescend(cfg, "tv")).toBe(false);
    expect(canDescend(cfg, "")).toBe(false);
  });
});

describe("the numbers", () => {
  it("energy and power keep the digits that matter", () => {
    expect(kwhText(1.234, "en")).toBe("1.23 kWh");
    expect(kwhText(123.4, "en")).toBe("123 kWh");
    expect(kwhText(null, "en")).toBe("—");
    expect(powerText(850, "en")).toBe("850 W");
    expect(powerText(1250, "en")).toBe("1.25 kW");
  });

  it("an empty or wrong language does not break the page", () => {
    expect(kwhText(1, "")).toBe("1.00 kWh");
    expect(periodTitle("year", new Date(2026, 0, 1), "")).toBe("2026");
    expect(powerText(5, "not a tag!")).toBe("5 W");
  });
});
