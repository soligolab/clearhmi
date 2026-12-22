/** The sentences of `/api/remote/connect` in the language of the IDE
 *  (29-11-2026, collaudo of the dev.10: «credenziali rifiutate…» in Italian
 *  in an IDE in English). The runtime sends a code; the IDE translates it. */
import { afterAll, describe, expect, it } from "vitest";
import i18n from "../src/i18n";
import { remoteConnectTradotto } from "@/api/client";

describe("the connect sentences", () => {
  afterAll(() => i18n.changeLanguage("it"));

  it("a refused login is said in English in an IDE in English", async () => {
    await i18n.changeLanguage("en");
    const r = remoteConnectTradotto({ ok: false, error: "credenziali rifiutate…", codice: "credentials_rejected" }, "https://p:7444", "admin");
    expect(r.error).toBe("Credentials refused by https://p:7444: the user «admin» does not exist or the password is wrong.");
  });

  it("a note on a connection that worked goes in nota", async () => {
    await i18n.changeLanguage("en");
    const r = remoteConnectTradotto({ ok: true, nota: "…", codice: "no_users_connected" }, "https://p:7444");
    expect(r.nota).toContain("has no users");
    expect(r.error).toBeUndefined();
  });

  it("an unknown code, or none, keeps the runtime's sentence", () => {
    expect(remoteConnectTradotto({ ok: false, error: "x", codice: "nope" }, "u").error).toBe("x");
    expect(remoteConnectTradotto({ ok: false, error: "y" }, "u").error).toBe("y");
  });

  it("every code has a sentence in Italian and in English", () => {
    for (const c of ["credentials_rejected", "has_users", "pairing_needed", "paired_cloud_no_users", "paired_admin", "no_users_connected"]) {
      for (const l of ["it", "en"]) expect(i18n.exists(`remoteConnect.${c}`, { lng: l })).toBe(true);
    }
  });
});
