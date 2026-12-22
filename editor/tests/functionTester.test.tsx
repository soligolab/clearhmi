/** The «Test functions» button of the viewer (05-12-2026): off unless the
 *  project switches it on with `page_layout.show_function_tester`. Before, every
 *  page of a project with a function showed it to every operator (seen on the
 *  TC620 with CasaDemo). */
import { render, screen, cleanup, act } from "@testing-library/react";
import { describe, it, expect, afterEach } from "vitest";
import "../src/i18n/index";
import i18n from "../src/i18n";
import { FunctionTestPanel } from "../src/runtime-view/RuntimeView";
import { useAppStore } from "../src/store";

afterEach(() => { cleanup(); act(() => useAppStore.setState({ project: null } as never)); });

const withProject = (pageLayout: Record<string, unknown>) => act(() => useAppStore.setState({
  project: {
    page_layout: { size_mode: "fixed", ...pageLayout },
    functions: [{ id: "shutters_all", script: "", params: [] }],
  },
} as never));

const button = () => screen.queryByTitle(i18n.t("runtimeView.testFunzioniN", { n: 1 }));

describe("the function tester of the viewer", () => {
  it("is not there without the project switch", () => {
    withProject({});
    render(<FunctionTestPanel onRun={() => {}} />);
    expect(button()).toBeNull();
  });

  it("is not there with the switch off", () => {
    withProject({ show_function_tester: false });
    render(<FunctionTestPanel onRun={() => {}} />);
    expect(button()).toBeNull();
  });

  it("is there with the switch on", () => {
    withProject({ show_function_tester: true });
    render(<FunctionTestPanel onRun={() => {}} />);
    expect(button()).not.toBeNull();
  });
});
