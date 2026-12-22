/** Il viewer tiene una sessione vera all'apertura (15-10-2026): prima la
 *  sostituiva sempre col sentinella `"no-auth"`, e un operatore che ricaricava
 *  la pagina non poteva più scrivere. */
import { describe, it, expect } from "vitest";
import { tokenDelViewer } from "../src/auth/sessioneViewer";

describe("tokenDelViewer", () => {
  it("una sessione vera riconosciuta si tiene", () => {
    expect(tokenDelViewer("eb9d81c8-a3c5", "admin")).toBe("eb9d81c8-a3c5");
  });
  it("una sessione che il server non riconosce più torna al sentinella", () => {
    expect(tokenDelViewer("eb9d81c8-a3c5", "")).toBe("no-auth");
  });
  it("senza sessione, o col sentinella, resta il sentinella", () => {
    expect(tokenDelViewer(null, "admin")).toBe("no-auth");
    expect(tokenDelViewer("no-auth", "admin")).toBe("no-auth");
    expect(tokenDelViewer(null, "")).toBe("no-auth");
  });
  it("nello schermo remoto l'utente cloud non tiene un token del pannello scaduto (fase L2)", () => {
    expect(tokenDelViewer("eb9d81c8-a3c5", "cloud:mauro@example.com", true)).toBe("no-auth");
    expect(tokenDelViewer(null, "cloud:mauro@example.com", true)).toBe("no-auth");
    // Un utente del pannello che ha fatto l'accesso nello schermo tiene il suo.
    expect(tokenDelViewer("eb9d81c8-a3c5", "remoto", false)).toBe("eb9d81c8-a3c5");
  });
});
