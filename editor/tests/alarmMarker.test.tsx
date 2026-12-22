import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/react";
import { AlarmMarker } from "@/components/AlarmMarker";
import { ALARM_PRIORITY, markFill } from "@/alarmSeverity";

describe("ISA-18.2 alarm mark (phase 2c)", () => {
  it("maps the severity to priority 1, 2 and 3", () => {
    expect(ALARM_PRIORITY.Critical).toBe(1);
    expect(ALARM_PRIORITY.Warning).toBe(2);
    expect(ALARM_PRIORITY.Info).toBe(3);
  });

  it("fills, outlines or dashes the mark by the ISA state", () => {
    expect(markFill("active_unacked")).toBe("filled");
    expect(markFill("active_acked")).toBe("outlined");
    expect(markFill("normal_unacked")).toBe("dashed");
    expect(markFill("normal")).toBeNull();
  });

  it("shows the shape and the number, not the colour alone", () => {
    const { container } = render(<AlarmMarker severity="Critical" isa="active_unacked" />);
    const m = screen.getByTestId("alarm-marker");
    expect(m.getAttribute("data-priority")).toBe("1");
    expect(m.getAttribute("data-fill")).toBe("filled");
    expect(container.querySelector("rect")).not.toBeNull();
    expect(m.textContent).toBe("1");
  });

  it("draws a dashed diamond for a warning back to normal", () => {
    const { container } = render(<AlarmMarker severity="Warning" isa="normal_unacked" />);
    const d = container.querySelector("path");
    expect(d?.getAttribute("stroke-dasharray")).toBe("3 2");
  });
});
