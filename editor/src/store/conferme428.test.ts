import { afterEach, describe, expect, it } from "vitest";
import "@/i18n";
import { rispondi, type Richiesta } from "@/finestraAvviso/finestraAvviso";
import { bloccoDeploy, confermaDopo428, NESSUNA_CONFERMA, testoSostituzioneUtenti } from "./conferme428";

describe("il deploy che sostituisce gli utenti (07-11-2026)", () => {
  let fine: (() => void) | null = null;
  afterEach(() => { fine?.(); fine = null; });

  it("nomina chi sostituisce chi, e chi dovrà cambiare la password solo se c'è", () => {
    const t = testoSostituzioneUtenti({ utenti_dispositivo: ["admin", "mauro"], utenti_progetto: ["admin"], utenti: [] });
    expect(t).toContain("(admin, mauro)");
    expect(t).toContain("(admin)");
    expect(t).not.toContain("mandatory password change");
    expect(testoSostituzioneUtenti({ utenti_dispositivo: ["admin"], utenti_progetto: ["admin"], utenti: ["admin"] }))
      .toContain("mandatory password change: admin");
  });

  it("chiede anche col nome della rc.3, e col sì riprova con la conferma", async () => {
    const r = rispondi((q: Richiesta) => q.tipo === "conferma");
    fine = r.ferma;
    for (const conferma of ["utenti-sostituiti", "utenti-da-cambiare"]) {
      const e = await confermaDopo428({ conferma, utenti_dispositivo: ["admin"], utenti_progetto: ["admin"] }, NESSUNA_CONFERMA);
      expect(e).toEqual({ tipo: "riprova", conferme: { ...NESSUNA_CONFERMA, confirmUsersChange: true } });
    }
    expect(r.chiamate).toHaveLength(2);
  });
});

describe("the passwords of the panel (19-12-2026, anomaly A1 on the TC620)", () => {
  let fine: (() => void) | null = null;
  afterEach(() => { fine?.(); fine = null; });
  const base = { conferma: "utenti-sostituiti", utenti_dispositivo: ["admin"], utenti_progetto: ["admin"], utenti: [] };

  it("the text names the users with another password, or says they are the same", () => {
    expect(testoSostituzioneUtenti({ ...base, confronto: true, password_diverse: ["admin"] }))
      .toMatch(/another password: admin|un'altra password: admin/);
    expect(testoSostituzioneUtenti({ ...base, confronto: true, password_diverse: [] }))
      .toMatch(/passwords are the same|password sono le stesse/);
    expect(testoSostituzioneUtenti({ ...base, confronto: false }))
      .toMatch(/does not compare users|non confronta gli utenti/);
  });

  it("with passwords that differ the person chooses: «use the project's» retries with keepPasswords false", async () => {
    const r = rispondi((q: Richiesta) => (q.tipo === "scegli" ? false : null));
    fine = r.ferma;
    const e = await confermaDopo428({ ...base, confronto: true, password_diverse: ["admin"] }, NESSUNA_CONFERMA);
    expect(e).toEqual({ tipo: "riprova", conferme: { ...NESSUNA_CONFERMA, confirmUsersChange: true, keepPasswords: false } });
    expect(r.chiamate[0].tipo).toBe("scegli");
  });

  it("a panel with no users yet: no sentence about the comparison", () => {
    const t = testoSostituzioneUtenti({ ...base, utenti_dispositivo: [], confronto: false });
    expect(t).not.toMatch(/does not compare users|non confronta gli utenti/);
  });

  it("keeping the passwords is the default of a deploy", () => {
    expect(NESSUNA_CONFERMA.keepPasswords).toBe(true);
  });
});

describe("rc.30, collaudo on the PLX800", () => {
  let fine: (() => void) | null = null;
  afterEach(() => { fine?.(); fine = null; });

  it("a deploy that turns the screen says the device restarts, and «yes» retries with the confirmation", async () => {
    const r = rispondi((q: Richiesta) => q.tipo === "conferma");
    fine = r.ferma;
    const e = await confermaDopo428({ conferma: "rotate-screen", current: 0, wanted: 1, portrait: true }, NESSUNA_CONFERMA);
    expect(e).toEqual({ tipo: "riprova", conferme: { ...NESSUNA_CONFERMA, confirmRotation: true } });
    expect(JSON.stringify(r.chiamate[0])).toMatch(/riavvia il dispositivo|restarts the device/);
  });

  it("«no» to the rotation sends nothing", async () => {
    const r = rispondi(false);
    fine = r.ferma;
    const e = await confermaDopo428({ conferma: "rotate-screen", current: 1, wanted: 0, portrait: false }, NESSUNA_CONFERMA);
    expect(e).toEqual({ tipo: "annullato" });
  });

  it("a project user's session is not a confirmation: it is said, and nothing is sent", async () => {
    const r = rispondi(undefined);
    fine = r.ferma;
    const e = await confermaDopo428({ conferma: "project-session" }, NESSUNA_CONFERMA);
    expect(e).toEqual({ tipo: "annullato" });
    expect(r.chiamate[0].tipo).toBe("avviso");
    expect(JSON.stringify(r.chiamate[0])).toMatch(/Admin del dispositivo|device Admin/);
  });
});

describe("the blocks of a deploy on save (collaudo of the dev.52, 18-12-2026)", () => {
  it("a block has a short reason that says the way; a question has none", () => {
    expect(bloccoDeploy({ conferma: "project-session" })).toMatch(/deploy a caldo|hot deploy/i);
    expect(bloccoDeploy({ conferma: "symbol-photos-unsupported" })).toBeTruthy();
    expect(bloccoDeploy({ conferma: "plant-identity-unsupported" })).toBeTruthy();
    expect(bloccoDeploy({ conferma: "serve-admin" })).toBeTruthy();
    for (const conferma of ["simboli-mancanti", "utenti-sostituiti", "rotate-screen", "sostituisce-progetti", undefined]) {
      expect(bloccoDeploy({ conferma })).toBeNull();
    }
  });
});
