/** «Privacy · Condizioni d'uso» under the login form and the PIN request
 *  (decision of the maintainer, 17-12-2026). Only where the gateway serves the
 *  two texts (`testi_legali` in `/api/identita/stato`): a panel, a local IDE and
 *  a customer's own gateway answer 404 there.
 *
 *  The texts exist only in Italian: an English visitor reads it next to the
 *  links, as on the home page. */
import { useTranslation } from "react-i18next";
import { TEXT_SCALE } from "@/ui/base";

/** The link colour of the registration checkbox (`Registrazione.tsx`). */
export const COLORE_LINK_LEGALE = "var(--brand-primary-testo, #60a5fa)";

/** True when the IDE speaks a language other than Italian. */
export function linguaNonItaliana(lingua: string | undefined): boolean {
  return !(lingua ?? "").startsWith("it");
}

export function LinkLegali() {
  const { t, i18n } = useTranslation();
  return (
    <div data-testid="link-legali"
      style={{ fontSize: TEXT_SCALE.detail, color: "var(--brand-text-subtle, #94a3b8)", lineHeight: 1.5 }}>
      <a href="/privacy" target="_blank" rel="noreferrer" style={{ color: COLORE_LINK_LEGALE }}>
        {t("accesso.linkPrivacy")}
      </a>
      {" · "}
      <a href="/condizioni" target="_blank" rel="noreferrer" style={{ color: COLORE_LINK_LEGALE }}>
        {t("accesso.linkCondizioni")}
      </a>
      {linguaNonItaliana(i18n.language) && <> {t("accesso.testoInItaliano")}</>}
    </div>
  );
}
