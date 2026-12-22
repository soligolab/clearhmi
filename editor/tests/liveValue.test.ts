// Phase C1 (02-12-2026): the live value, raw or formatted.
import { describe, expect, it } from "vitest";
import { liveText } from "@/tag/liveValue";

describe("liveText", () => {
  it("raw: the value as it comes", () => {
    expect(liveText(235.60000000000002, { decimals: 1, unit: "V" }, "raw")).toBe("235.60000000000002");
  });
  it("formatted: decimals and unit of the tag or member", () => {
    expect(liveText(235.60000000000002, { decimals: 1, unit: "V" }, "formatted")).toBe("235.6 V");
  });
  it("formatted without decimals: the number as it is, with the unit", () => {
    expect(liveText(3.25, { unit: "A" }, "formatted")).toBe("3.25 A");
    expect(liveText(3.25, undefined, "formatted")).toBe("3.25");
  });
  it("a string or a boolean does not change", () => {
    expect(liveText("ON", { unit: "x" }, "formatted")).toBe("ON");
    expect(liveText(true, { decimals: 2 }, "formatted")).toBe("true");
  });
});
