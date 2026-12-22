/** The DIP bank drawing of the commissioning window (18-12-2026, phase D5):
 *  the look of the product manual (ON at the top left inside the bank, a
 *  slot per switch with the lever in the top half when ON and in the bottom
 *  half when OFF, the numbers under the slots, the names above), and the
 *  description for screen readers. */
import { render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import "../src/i18n";
import i18n from "../src/i18n";
import { DipSwitch } from "../src/config/sorgenti/DipSwitch";

beforeEach(async () => {
  await i18n.changeLanguage("it");
});

const leva = (n: number) => screen.getByTestId(`d-lever-${n}`);
const num = (el: Element, a: string) => Number(el.getAttribute(a));

describe("DipSwitch", () => {
  it("draws ON in the top half and OFF in the bottom half of the slot", () => {
    render(<DipSwitch posizioni={[true, false]} testId="d" />);
    const [on, off] = [leva(1), leva(2)];
    expect(on.getAttribute("data-on")).toBe("1");
    expect(off.getAttribute("data-on")).toBe("0");
    // Same slot height: the OFF lever starts half a slot lower.
    expect(num(on, "height")).toBe(num(off, "height"));
    expect(num(off, "y") - num(on, "y")).toBeCloseTo(num(on, "height"));
    // Switch 2 stands to the right of switch 1.
    expect(num(off, "x")).toBeGreaterThan(num(on, "x"));
  });

  it("says the positions: «dip 1 ON, dip 2 OFF»", () => {
    render(<DipSwitch posizioni={[true, false]} testId="d" />);
    const svg = screen.getByRole("img");
    expect(svg.getAttribute("aria-label")).toBe("dip 1 ON, dip 2 OFF");
    expect(svg.querySelector("title")?.textContent).toBe("dip 1 ON, dip 2 OFF");
  });

  it("writes ON, the switch numbers and the names printed on the device", () => {
    const { container } = render(<DipSwitch posizioni={[false, false]} nomi={["Addr", "Baud"]} testId="d" />);
    const testi = [...container.querySelectorAll("text")].map((x) => x.textContent);
    expect(testi).toEqual(["Addr", "Baud", "ON", "1", "2"]);
    // The names stand vertically, above the bank.
    const nome = container.querySelector("text")!;
    expect(nome.getAttribute("transform")).toContain("rotate(-90)");
    expect(screen.getByRole("img").getAttribute("aria-label")).toBe("dip 1 (Addr) OFF, dip 2 (Baud) OFF");
  });

  it("names that do not match the switches one by one are left out", () => {
    const { container } = render(<DipSwitch posizioni={[true, true, false]} nomi={["Addr", "Baud"]} />);
    expect([...container.querySelectorAll("text")].map((x) => x.textContent)).toEqual(["ON", "1", "2", "3"]);
    expect(screen.getByRole("img").getAttribute("aria-label")).toBe("dip 1 ON, dip 2 ON, dip 3 OFF");
  });

  it("draws in the IDE ink, so it reads in the light and in the dark theme", () => {
    const { container } = render(<DipSwitch posizioni={[true]} />);
    const svg = container.querySelector("svg")!;
    expect(svg.style.color).toContain("--brand-text");
    for (const el of container.querySelectorAll("rect, g")) {
      for (const a of ["fill", "stroke"]) {
        const v = el.getAttribute(a);
        if (v !== null) expect(["none", "currentColor"], `${el.tagName} ${a}`).toContain(v);
      }
    }
  });

  it("is the same in English", async () => {
    await i18n.changeLanguage("en");
    render(<DipSwitch posizioni={[false, true]} nomi={["Addr", "Baud"]} />);
    expect(screen.getByRole("img").getAttribute("aria-label")).toBe("dip 1 (Addr) OFF, dip 2 (Baud) ON");
  });
});
