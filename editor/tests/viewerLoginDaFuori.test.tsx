// The forced login of the viewer from outside the panel's networks (18-12-2026,
// phase L1 of the plan `2026-12-17-link-remoto-al-sinottico`).
//
// From the panel's networks the viewer stays anonymous, as before. From outside
// the runtime answers 401 to every API without a valid token, and 403
// `accesso_remoto_negato` to a user without «Remote access»: the page is then
// the login, with no «Cancel», and after it the synoptic.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n";
import {
  api,
  AuthError,
  PairingRequiredError,
  RemoteAccessDeniedError,
  setAuthToken,
} from "../src/api/client";
import { useAppStore } from "../src/store";
import { motivoLoginObbligato, RuntimeViewer } from "../src/viewer/RuntimeViewer";
import type { ProjectInfo } from "../src/types";

vi.mock("@/runtime-view/RuntimeView", () => ({
  RuntimeView: () => <div data-testid="pagina" />,
}));
vi.mock("@/ws/buildWatcher", () => ({ useBuildWatcher: () => {} }));

const progetto = { meta: { name: "Casa", version: "1" }, tags: [], sources: [] } as unknown as ProjectInfo;

async function avanza(ms: number) {
  await act(async () => { await vi.advanceTimersByTimeAsync(ms); });
}

beforeAll(async () => { await i18n.changeLanguage("it"); });

describe("the viewer from outside the panel's networks", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useAppStore.getState().clearAuth();
    useAppStore.setState({ noActiveProject: false, project: null });
    vi.spyOn(api, "listSynoptics").mockResolvedValue([]);
    vi.spyOn(api, "listFaceplates").mockResolvedValue([]);
    vi.spyOn(api, "getProjectFingerprint").mockRejectedValue(new AuthError());
    vi.spyOn(api, "identitaStato").mockResolvedValue({ gestita: false } as never);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
    setAuthToken(null);
  });

  it("a 401 at the start opens the login, which cannot be closed, then the page", async () => {
    vi.spyOn(api, "whoami").mockRejectedValue(new AuthError());
    const getProject = vi.spyOn(api, "getProject").mockRejectedValueOnce(new AuthError());
    const login = vi.spyOn(api, "login").mockResolvedValue({
      token: "t-remoto", username: "remoto", role: "Operator", must_change_password: false, expires_at_ms: null,
    } as never);

    const { container } = render(<RuntimeViewer />);
    await avanza(0);
    expect(screen.getByTestId("login-obbligato")).toBeTruthy();
    expect(screen.getByText(i18n.t("viewerMsg.loginDaFuori"))).toBeTruthy();
    expect(screen.queryByText(i18n.t("login.backToTheProjectList"))).toBeNull();
    expect(screen.queryByTestId("nessun-progetto")).toBeNull();
    expect(screen.queryByTestId("pagina")).toBeNull();

    // The login: then everything again, with the session.
    getProject.mockResolvedValue(progetto);
    vi.spyOn(api, "whoami").mockResolvedValue({ username: "remoto", role: "Operator" } as never);
    const user = container.querySelector("input[autocomplete='username']") as HTMLInputElement;
    fireEvent.change(user, { target: { value: "remoto" } });
    const pwd = container.querySelector("input[autocomplete='current-password']") as HTMLInputElement;
    fireEvent.change(pwd, { target: { value: "a-password-1" } });
    fireEvent.submit(pwd.closest("form")!);
    await avanza(0);
    expect(login).toHaveBeenCalledWith("remoto", "a-password-1", false, false, expect.anything());
    await avanza(0);
    expect(screen.queryByTestId("login-obbligato")).toBeNull();
    expect(screen.getByTestId("pagina")).toBeTruthy();
    expect(useAppStore.getState().authToken).toBe("t-remoto");
  });

  it("a user without «Remote access» is sent back to the login, with the reason", async () => {
    useAppStore.getState().setAuth("t-op", "op", "Operator");
    vi.spyOn(api, "whoami").mockRejectedValue(new RemoteAccessDeniedError());
    vi.spyOn(api, "getProject").mockRejectedValue(new RemoteAccessDeniedError());

    render(<RuntimeViewer />);
    await avanza(0);
    expect(screen.getByTestId("login-obbligato")).toBeTruthy();
    expect(screen.getByText(i18n.t("login.accessoRemotoNegato"))).toBeTruthy();
    // The session that cannot enter from here is dropped.
    expect(useAppStore.getState().authToken).toBeNull();
  });

  it("the login refused for the place says why, not «wrong credentials»", async () => {
    vi.spyOn(api, "whoami").mockRejectedValue(new AuthError());
    vi.spyOn(api, "getProject").mockRejectedValue(new AuthError());
    vi.spyOn(api, "login").mockRejectedValue(new RemoteAccessDeniedError());

    const { container } = render(<RuntimeViewer />);
    await avanza(0);
    const pwd = container.querySelector("input[autocomplete='current-password']") as HTMLInputElement;
    fireEvent.change(pwd, { target: { value: "a-password-1" } });
    fireEvent.submit(pwd.closest("form")!);
    await avanza(0);
    // Once as the reason of the page, once as the error of the form.
    expect(screen.getAllByText(i18n.t("login.accessoRemotoNegato")).length).toBeGreaterThan(0);
    expect(screen.queryByText(i18n.t("auth.invalidCredentials"))).toBeNull();
    expect(screen.getByTestId("login-obbligato")).toBeTruthy();
  });

  it("a session that ends from outside brings the login back; inside the page stays", async () => {
    useAppStore.getState().setAuth("t-remoto", "remoto", "Operator");
    const whoami = vi.spyOn(api, "whoami").mockResolvedValue({ username: "remoto", role: "Operator" } as never);
    vi.spyOn(api, "getProject").mockResolvedValue(progetto);

    render(<RuntimeViewer />);
    await avanza(0);
    expect(screen.getByTestId("pagina")).toBeTruthy();

    // Inside: `whoami` answers as anonymous, the viewer goes on.
    whoami.mockResolvedValue({ username: "", role: "Viewer" } as never);
    await act(async () => { window.dispatchEvent(new CustomEvent("hmi:session-expired")); });
    await avanza(0);
    expect(screen.getByTestId("pagina")).toBeTruthy();
    expect(useAppStore.getState().authToken).toBe("no-auth");

    // Outside: `whoami` answers 401 too.
    whoami.mockRejectedValue(new AuthError());
    await act(async () => { window.dispatchEvent(new CustomEvent("hmi:session-expired")); });
    await avanza(0);
    expect(screen.getByTestId("login-obbligato")).toBeTruthy();
  });

  it("a panel waiting for a pairing is still «no project», not a login", async () => {
    vi.spyOn(api, "whoami").mockRejectedValue(new PairingRequiredError());
    vi.spyOn(api, "getProject").mockRejectedValue(new PairingRequiredError());

    render(<RuntimeViewer />);
    await avanza(0);
    expect(screen.getByTestId("nessun-progetto")).toBeTruthy();
    expect(screen.queryByTestId("login-obbligato")).toBeNull();
  });

  it("reads the reason from the error", () => {
    expect(motivoLoginObbligato(new AuthError())).toBe("viewerMsg.loginDaFuori");
    expect(motivoLoginObbligato(new RemoteAccessDeniedError())).toBe("login.accessoRemotoNegato");
    expect(motivoLoginObbligato(new PairingRequiredError())).toBeNull();
    expect(motivoLoginObbligato(new Error("x"))).toBeNull();
  });
});

describe("the API client and the refusal for the place", () => {
  afterEach(() => { vi.restoreAllMocks(); setAuthToken(null); });

  it("turns the 403 `accesso_remoto_negato` into RemoteAccessDeniedError, an AuthError", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response(
      JSON.stringify({ error: "accesso_remoto_negato", detail: "x" }),
      { status: 403, headers: { "Content-Type": "application/json" } },
    ));
    const e = await api.getProject().catch((x) => x);
    expect(e).toBeInstanceOf(RemoteAccessDeniedError);
    expect(e).toBeInstanceOf(AuthError);
  });

  // Review of phase L1: with a session, the refusal is a session that ended,
  // so the open viewer goes back to the login instead of keeping the last
  // values on the screen. Without a session there is nothing to end.
  it("with a session, the 403 `accesso_remoto_negato` says that the session ended", async () => {
    const ascolta = vi.fn();
    window.addEventListener("hmi:session-expired", ascolta);
    const risposta = () => new Response(
      JSON.stringify({ error: "accesso_remoto_negato", detail: "x" }),
      { status: 403, headers: { "Content-Type": "application/json" } },
    );
    vi.spyOn(globalThis, "fetch").mockImplementation(async () => risposta());
    await api.getProject().catch(() => {});
    expect(ascolta).not.toHaveBeenCalled();
    setAuthToken("t-op");
    await api.getProject().catch(() => {});
    expect(ascolta).toHaveBeenCalledTimes(1);
    window.removeEventListener("hmi:session-expired", ascolta);
  });

  it("a session refused for the place while the page is open brings the login back", async () => {
    useAppStore.getState().setAuth("t-remoto", "remoto", "Operator");
    const whoami = vi.spyOn(api, "whoami").mockResolvedValue({ username: "remoto", role: "Operator" } as never);
    vi.spyOn(api, "getProject").mockResolvedValue(progetto);
    vi.spyOn(api, "listSynoptics").mockResolvedValue([]);
    vi.spyOn(api, "listFaceplates").mockResolvedValue([]);
    vi.spyOn(api, "getProjectFingerprint").mockRejectedValue(new AuthError());
    vi.spyOn(api, "identitaStato").mockResolvedValue({ gestita: false } as never);
    render(<RuntimeViewer />);
    await act(async () => { await Promise.resolve(); });
    await waitFor(() => expect(screen.getByTestId("pagina")).toBeTruthy());

    // The flag goes off: the next request answers 403, and the client says so.
    whoami.mockRejectedValue(new RemoteAccessDeniedError());
    await act(async () => { window.dispatchEvent(new CustomEvent("hmi:session-expired")); });
    await waitFor(() => expect(screen.getByTestId("login-obbligato")).toBeTruthy());
    expect(screen.getByText(i18n.t("login.accessoRemotoNegato"))).toBeTruthy();
    expect(useAppStore.getState().authToken).toBeNull();
  });

  it("leaves the other 403 as they were", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response("forbidden", { status: 403 }));
    const e = await api.getProject().catch((x) => x);
    expect(e).not.toBeInstanceOf(AuthError);
  });
});
