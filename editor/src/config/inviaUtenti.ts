// «Invia solo gli utenti» asks first (plan
// docs/archive/2026-12-19-utenti-password-del-pannello.md). Collaudo of the
// dev.53 on the TC620, 19-12-2026: the button replaced the password of `admin`
// on the panel with the one of the IDE project, and the confirmation said «the
// accounts stay valid». Now the panel compares the two files, and the person
// chooses to keep the passwords of the panel.
import i18n from "i18next";
import { api, type UserDiff } from "@/api/client";
import { avviso, conferma, scegli } from "@/finestraAvviso/finestraAvviso";

/** The users whose password, or «change password» flag, would change. */
export function utentiConPasswordDiversa(users: UserDiff[]): string[] {
  return users.filter((u) => u.password_differs || u.must_change_arrives).map((u) => u.username);
}

/** Asks how to send the users. `true` = keep the passwords of the panel,
 *  `false` = the passwords of the project, `null` = cancel. A panel older
 *  than the comparison: the old question, with the warning that the passwords
 *  of the project apply. */
export async function chiediInvioUtenti(): Promise<boolean | null> {
  let confronto: { supported: boolean; users: UserDiff[] };
  try {
    confronto = await api.compareUsersWithRuntime();
  } catch (e) {
    // An expired session, or a panel that does not answer: say it, and send
    // nothing. Not the question of an old panel (TY570, 19-12-2026).
    await avviso({ livello: "errore", testo: i18n.t("cfg.pushUsersConfrontoFallito", { motivo: e instanceof Error ? e.message : String(e) }) });
    return null;
  }
  const diverse = confronto.supported ? utentiConPasswordDiversa(confronto.users) : [];
  if (diverse.length > 0) {
    return scegli<boolean>({
      testo: i18n.t("cfg.pushUsersPasswordDiverse", { utenti: diverse.join(", ") }),
      scelte: [
        { valore: true, etichetta: i18n.t("cfg.pushUsersTieni") },
        { valore: false, etichetta: i18n.t("cfg.pushUsersSostituisci"), pericolo: true },
      ],
    });
  }
  const testo = confronto.supported ? i18n.t("cfg.pushUsersConfirm") : i18n.t("cfg.pushUsersConfirmSenzaConfronto");
  const si = await conferma({ testo, si: i18n.t("cfgUi.updateUsersOnTheDevice") });
  // Same passwords: keeping them changes nothing, and protects a change made
  // on the panel between the comparison and the send.
  return si ? confronto.supported : null;
}
