import { afterEach, describe, expect, it, vi } from "vitest";
import "@/i18n";
import { api } from "@/api/client";
import { rispondi, type Richiesta } from "@/finestraAvviso/finestraAvviso";
import { chiediInvioUtenti, utentiConPasswordDiversa } from "./inviaUtenti";

const diff = (username: string, o: Partial<{ password_differs: boolean; must_change_arrives: boolean; added: boolean }>) => ({
  username, added: false, removed: false, password_differs: false, must_change_arrives: false, fields: [], ...o,
});

describe("«Aggiorna utenti sul dispositivo» asks first (19-12-2026, anomaly A1 on the TC620)", () => {
  let fine: (() => void) | null = null;
  afterEach(() => { fine?.(); fine = null; vi.restoreAllMocks(); });

  it("a password or a «change password» that would change counts; a new user does not", () => {
    expect(utentiConPasswordDiversa([
      diff("admin", { password_differs: true }), diff("op", { must_change_arrives: true }), diff("nuovo", { added: true }),
    ])).toEqual(["admin", "op"]);
  });

  it("passwords that differ: a choice, and «keep» answers true", async () => {
    vi.spyOn(api, "compareUsersWithRuntime").mockResolvedValue({ supported: true, users: [diff("admin", { password_differs: true })] });
    const r = rispondi((q: Richiesta) => (q.tipo === "scegli" ? true : null));
    fine = r.ferma;
    expect(await chiediInvioUtenti()).toBe(true);
    expect(r.chiamate[0].tipo).toBe("scegli");
    expect(JSON.stringify(r.chiamate[0])).toMatch(/admin/);
  });

  it("a panel older than the comparison: the warning that the project's passwords apply, and false", async () => {
    vi.spyOn(api, "compareUsersWithRuntime").mockResolvedValue({ supported: false, users: [] });
    const r = rispondi((q: Richiesta) => q.tipo === "conferma");
    fine = r.ferma;
    expect(await chiediInvioUtenti()).toBe(false);
    expect(JSON.stringify(r.chiamate[0])).toMatch(/non confronta gli utenti|does not compare users/);
  });

  it("the same passwords: the plain question, and the passwords are kept anyway", async () => {
    vi.spyOn(api, "compareUsersWithRuntime").mockResolvedValue({ supported: true, users: [] });
    const r = rispondi((q: Richiesta) => q.tipo === "conferma");
    fine = r.ferma;
    expect(await chiediInvioUtenti()).toBe(true);
    expect(r.chiamate[0].tipo).toBe("conferma");
  });

  it("a comparison that fails (an expired session) shows the error and sends nothing", async () => {
    vi.spyOn(api, "compareUsersWithRuntime").mockRejectedValue(new Error("riconnettiti"));
    const r = rispondi(() => undefined);
    fine = r.ferma;
    expect(await chiediInvioUtenti()).toBeNull();
    expect(r.chiamate).toHaveLength(1);
    expect(JSON.stringify(r.chiamate[0])).toMatch(/riconnettiti/);
    expect(JSON.stringify(r.chiamate[0])).not.toMatch(/non confronta gli utenti|does not compare users/);
  });

  it("«Cancel» sends nothing", async () => {
    vi.spyOn(api, "compareUsersWithRuntime").mockResolvedValue({ supported: true, users: [] });
    const r = rispondi(() => false);
    fine = r.ferma;
    expect(await chiediInvioUtenti()).toBeNull();
  });
});
