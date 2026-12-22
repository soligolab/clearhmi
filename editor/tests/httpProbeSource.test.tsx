/** The HTTP probe source and the Modbus TCP fields for a test bench
 *  (plan docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md, phase 1). */
import { render, screen, fireEvent, within } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import "../src/i18n/index";
import { HttpProbeSourceCard, emptyHttpProbe } from "../src/config/sorgenti/HttpProbeSourceCard";
import { deduciTipo, riferimentiDelProgetto } from "../src/tag/riconciliaTag";
import { sourceTagIds } from "../src/tagCatalog";
import type { ProjectInfo } from "../src/types";

const project = (sources: unknown[]): ProjectInfo =>
  ({ meta: { name: "p", version: "1" }, tags: [], sources }) as unknown as ProjectInfo;

const bench = project([
  {
    kind: "http_probe", id: "probe", poll_interval_ms: 500, timeout_ms: 2000,
    targets: [{
      url_tag: "dut.url", enabled_tag: "dut.probe_on", online_tag: "dut.online",
      last_ok_tag: "dut.last_ok", response_ms_tag: "dut.response_ms", http_status_tag: "dut.http_status",
    }],
  },
  { kind: "modbus_tcp", id: "dut", host: "", port: 502, poll_interval_ms: 500, host_tag: "dut.ip", reconnect_max_s: 2, registers: [] },
]);

describe("the HTTP probe source card", () => {
  it("adds a target and writes its address and its tags", () => {
    const onChange = vi.fn();
    const { rerender } = render(
      <HttpProbeSourceCard source={emptyHttpProbe()} onChange={onChange} onDelete={() => {}} onCreateTag={() => {}} />,
    );
    expect(screen.queryAllByTestId("http-probe-target")).toHaveLength(0);
    fireEvent.click(screen.getByTestId("http-probe-add-target"));
    const next = onChange.mock.calls.at(-1)![0];
    expect(next.targets).toEqual([{}]);
    rerender(<HttpProbeSourceCard source={next} onChange={onChange} onDelete={() => {}} onCreateTag={() => {}} />);
    fireEvent.change(screen.getByTestId("http-probe-url"), { target: { value: " https://10.0.0.5:7443/health " } });
    expect(onChange.mock.calls.at(-1)![0].targets[0].url).toBe("https://10.0.0.5:7443/health");
    const online = within(screen.getByTestId("http-probe-online_tag")).getByRole("textbox");
    fireEvent.change(online, { target: { value: "dut.online" } });
    expect(onChange.mock.calls.at(-1)![0].targets[0].online_tag).toBe("dut.online");
  });

  it("verifies the certificate only when asked", () => {
    const onChange = vi.fn();
    render(<HttpProbeSourceCard source={emptyHttpProbe()} onChange={onChange} onDelete={() => {}} onCreateTag={() => {}} />);
    const box = within(screen.getByTestId("http-probe-verify-tls")).getByRole("checkbox") as HTMLInputElement;
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    expect(onChange.mock.calls.at(-1)![0].verify_tls).toBe(true);
  });
});

describe("the tags of the bench sources", () => {
  it("are references of the project, with the type of their field", () => {
    const refs = riferimentiDelProgetto(bench, []);
    for (const id of ["dut.url", "dut.probe_on", "dut.online", "dut.last_ok", "dut.response_ms", "dut.http_status", "dut.ip"]) {
      expect(refs.has(id)).toBe(true);
    }
    expect(deduciTipo("dut.url", bench, [])).toBe("string");
    expect(deduciTipo("dut.probe_on", bench, [])).toBe("bool");
    expect(deduciTipo("dut.online", bench, [])).toBe("bool");
    expect(deduciTipo("dut.last_ok", bench, [])).toBe("datetime");
    expect(deduciTipo("dut.response_ms", bench, [])).toBe("i64");
    expect(deduciTipo("dut.http_status", bench, [])).toBe("i64");
    expect(deduciTipo("dut.ip", bench, [])).toBe("string");
  });

  it("belong to their source in the tag catalog", () => {
    const ids = sourceTagIds(bench);
    expect(ids.get("dut.online")).toBe("probe");
    expect(ids.get("dut.ip")).toBe("dut");
  });
});
