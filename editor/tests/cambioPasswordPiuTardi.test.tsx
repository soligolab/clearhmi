// «Più tardi» of the mandatory password change (plan
// docs/archive/2026-12-04-deploy-utenti-e-connessione.md, phase D): the form must
// not be sent with it, nor with an Enter while the old password is empty.
import { render, fireEvent, cleanup, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const { changePassword, rimandaCambioPassword } = vi.hoisted(() => ({
  changePassword: vi.fn(),
  rimandaCambioPassword: vi.fn(async () => ({})),
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, changePassword, rimandaCambioPassword } };
});

import "../src/i18n/index";
import { ChangePasswordScreen } from "../src/components/ChangePasswordScreen";

afterEach(() => { cleanup(); vi.clearAllMocks(); });

describe("ChangePasswordScreen — «Più tardi»", () => {
  it("an Enter with the old password cleared sends nothing", () => {
    const { container } = render(<ChangePasswordScreen rimandabile />);
    const [oldPw, newPw] = Array.from(container.querySelectorAll("input"));
    fireEvent.change(oldPw, { target: { value: "x" } });
    fireEvent.change(oldPw, { target: { value: "" } });
    fireEvent.change(newPw, { target: { value: "new-password" } });
    fireEvent.submit(container.querySelector("form")!);
    expect(changePassword).not.toHaveBeenCalled();
  });

  it("«Più tardi» postpones, and a submit on its way is ignored", async () => {
    const { container, getByTestId } = render(<ChangePasswordScreen rimandabile />);
    fireEvent.click(getByTestId("cambio-piu-tardi"));
    fireEvent.submit(container.querySelector("form")!);
    await waitFor(() => expect(rimandaCambioPassword).toHaveBeenCalledWith(false));
    expect(changePassword).not.toHaveBeenCalled();
  });
});
