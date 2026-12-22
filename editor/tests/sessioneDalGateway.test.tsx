/** The remote screen opened from the link by a panel user (phase D7,
 *  18-12-2026): the gateway carries the panel session, the viewer holds only
 *  the `"no-auth"` sentinel, and `whoami` answers the user's name. The
 *  operator sections must say who is in, not «not signed in». */
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n";
import { setAuthToken } from "../src/api/client";
import { useAppStore } from "../src/store";
import { sessioneDalGateway } from "../src/auth/sessioneViewer";
import { applicaChiSono } from "../src/viewer/RuntimeViewer";
import { MoreSection } from "../src/operator/OperatorSections";

const originale = window.location;

beforeAll(async () => { await i18n.changeLanguage("it"); });

const sulPercorso = (pathname: string) =>
  Object.defineProperty(window, "location", { configurable: true, value: { ...originale, pathname } });

beforeEach(() => { useAppStore.getState().clearAuth(); });

afterEach(() => {
  Object.defineProperty(window, "location", { configurable: true, value: originale });
  setAuthToken(null);
  localStorage.clear();
});

describe("sessioneDalGateway", () => {
  it("only on the remote screen, with a name and the sentinel", () => {
    expect(sessioneDalGateway("no-auth", "remoto", false, "/screen/tc620")).toBe("pannello");
    expect(sessioneDalGateway("no-auth", "cloud:mauro@example.com", true, "/screen/tc620")).toBe("cloud");
    // A session of the viewer itself: the token says it already.
    expect(sessioneDalGateway("eb9d81c8", "remoto", false, "/screen/tc620")).toBeNull();
    // Anonymous: no name.
    expect(sessioneDalGateway("no-auth", "", false, "/screen/tc620")).toBeNull();
    // On the panel's own viewer the sentinel with a name is a panel without
    // users (synthetic Admin): nobody signed in.
    expect(sessioneDalGateway("no-auth", "admin", false, "")).toBeNull();
  });
});

describe("applicaChiSono", () => {
  it("the panel user of the link on the remote screen", () => {
    sulPercorso("/screen/tc620/");
    applicaChiSono({ username: "remoto", role: "Operator" });
    const st = useAppStore.getState();
    expect(st.authToken).toBe("no-auth");
    expect(st.authUser).toBe("remoto");
    expect(st.sessioneDalGateway).toBe("pannello");
  });

  it("the cloud user on the remote screen", () => {
    sulPercorso("/screen/tc620/");
    applicaChiSono({ username: "cloud:mauro@example.com", role: "Admin", dal_cloud: true });
    expect(useAppStore.getState().sessioneDalGateway).toBe("cloud");
  });

  it("the panel's own viewer: nothing changes", () => {
    sulPercorso("/");
    applicaChiSono({ username: "admin", role: "Admin" });
    expect(useAppStore.getState().sessioneDalGateway).toBeNull();
  });

  it("the sign-out forgets it", () => {
    sulPercorso("/screen/tc620/");
    applicaChiSono({ username: "remoto", role: "Operator" });
    useAppStore.getState().clearAuth();
    expect(useAppStore.getState().sessioneDalGateway).toBeNull();
  });
});

describe("MoreSection on the remote screen", () => {
  const apri = () => {
    const onLogin = vi.fn();
    const onLogout = vi.fn();
    render(<MoreSection onLogin={onLogin} onLogout={onLogout} />);
    return { onLogin, onLogout };
  };

  it("the panel user of the link is in, and can sign out", () => {
    sulPercorso("/screen/tc620/");
    applicaChiSono({ username: "remoto", role: "Operator" });
    const { onLogout } = apri();
    expect(screen.getByText(i18n.t("operator.signedInAs", { user: "remoto", role: "Operator" }))).toBeTruthy();
    expect(screen.queryByText(i18n.t("operator.anonymous"))).toBeNull();
    expect(screen.queryByTestId("op-login")).toBeNull();
    fireEvent.click(screen.getByTestId("op-logout"));
    expect(onLogout).toHaveBeenCalled();
  });

  it("the cloud user is in, and signs out of the cloud, not here", () => {
    sulPercorso("/screen/tc620/");
    applicaChiSono({ username: "cloud:mauro@example.com", role: "Admin", dal_cloud: true });
    apri();
    expect(screen.getByText(i18n.t("operator.signedInAs", { user: "cloud:mauro@example.com", role: "Admin" }))).toBeTruthy();
    expect(screen.queryByTestId("op-logout")).toBeNull();
    expect(screen.queryByTestId("op-login")).toBeNull();
  });

  it("an anonymous viewer still reads «not signed in»", () => {
    sulPercorso("/");
    applicaChiSono({ username: "admin", role: "Admin" });
    apri();
    expect(screen.getByText(i18n.t("operator.anonymous"))).toBeTruthy();
    expect(screen.getByTestId("op-login")).toBeTruthy();
  });

  it("a session of the viewer itself, as before", () => {
    useAppStore.getState().setAuth("eb9d81c8", "op", "Operator");
    apri();
    expect(screen.getByText(i18n.t("operator.signedInAs", { user: "op", role: "Operator" }))).toBeTruthy();
    expect(screen.getByTestId("op-logout")).toBeTruthy();
  });
});
