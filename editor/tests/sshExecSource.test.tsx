/** The SSH command source (plan docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md, phase 2). */
import { render, screen, fireEvent, within } from "@testing-library/react";
import { describe, it, expect, vi } from "vitest";
import "../src/i18n/index";
import { SshExecSourceCard, emptySshExec } from "../src/config/sorgenti/SshExecSourceCard";
import { deduciTipo, pianoCreazione } from "../src/tag/riconciliaTag";
import { sourceTagIds } from "../src/tagCatalog";
import type { ProjectInfo } from "../src/types";

const project = (sources: unknown[]): ProjectInfo =>
  ({ meta: { name: "p", version: "1" }, tags: [], sources }) as unknown as ProjectInfo;

const bench = project([{
  kind: "ssh_exec", id: "ssh", username: "root", command: "reboot", port: 22, timeout_ms: 15000,
  command_tag: "bench.ssh_run",
  targets: [{ host_tag: "dut.ip", enabled_tag: "dut.ssh_on", ok_tag: "dut.ssh_ok", last_error_tag: "dut.ssh_error" }],
}]);

describe("the SSH command source card", () => {
  it("writes the command, a target and its tags", () => {
    const onChange = vi.fn();
    const { rerender } = render(
      <SshExecSourceCard source={emptySshExec()} onChange={onChange} onDelete={() => {}} onCreateTag={() => {}} />,
    );
    fireEvent.change(screen.getByTestId("ssh-exec-command"), { target: { value: "reboot" } });
    expect(onChange.mock.calls.at(-1)![0].command).toBe("reboot");
    fireEvent.click(screen.getByTestId("ssh-exec-add-target"));
    const next = onChange.mock.calls.at(-1)![0];
    expect(next.targets).toEqual([{}]);
    rerender(<SshExecSourceCard source={next} onChange={onChange} onDelete={() => {}} onCreateTag={() => {}} />);
    fireEvent.change(screen.getByTestId("ssh-exec-host"), { target: { value: " 10.0.0.5 " } });
    expect(onChange.mock.calls.at(-1)![0].targets[0].host).toBe("10.0.0.5");
    const ok = within(screen.getByTestId("ssh-exec-ok_tag")).getByRole("textbox");
    fireEvent.change(ok, { target: { value: "dut.ssh_ok" } });
    expect(onChange.mock.calls.at(-1)![0].targets[0].ok_tag).toBe("dut.ssh_ok");
  });

  it("checks the host key unless asked", () => {
    const onChange = vi.fn();
    render(<SshExecSourceCard source={emptySshExec()} onChange={onChange} onDelete={() => {}} onCreateTag={() => {}} />);
    const box = within(screen.getByTestId("ssh-exec-any-host-key")).getByRole("checkbox") as HTMLInputElement;
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    expect(onChange.mock.calls.at(-1)![0].accept_any_host_key).toBe(true);
  });
});

describe("the tags of the SSH source", () => {
  it("have the type of their field", () => {
    expect(deduciTipo("bench.ssh_run", bench, [])).toBe("bool");
    expect(deduciTipo("dut.ip", bench, [])).toBe("string");
    expect(deduciTipo("dut.ssh_on", bench, [])).toBe("bool");
    expect(deduciTipo("dut.ssh_ok", bench, [])).toBe("bool");
    expect(deduciTipo("dut.ssh_error", bench, [])).toBe("string");
    expect(sourceTagIds(bench).get("bench.ssh_run")).toBe("ssh");
  });

  it("the command tag is born with the write role Supervisor", () => {
    const nuovi = pianoCreazione({ project: bench, pages: [], tagInAttesa: [] });
    expect(nuovi.find((t) => t.id === "bench.ssh_run")?.write_min_role).toBe("Supervisor");
    expect(nuovi.find((t) => t.id === "dut.ssh_ok")?.write_min_role).toBeUndefined();
  });
});
