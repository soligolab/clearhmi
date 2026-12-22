import { useTranslation } from "react-i18next";
import { DROP_ITEM, HDR_GHOST } from "@/components/headerStyles";
import type { HeaderButtonVariant } from "@/components/ViewerLink";
import { apriChat, staccaChat, useComandiChat } from "@/ai/comandiChat";
import { ICONE_ATTIVITA, varAttivita } from "@/editor/iconeAttivita";
import { useAppStore } from "@/store";

/** «AI assistant» in the header (05-12-2026; before, in the toolbar of the
 *  synoptic editor only): visible from every window of the IDE. It opens the
 *  chat in its own window, or brings that window to the front when it is
 *  already open. For the Admin only, like the «Assistant» tab; absent without
 *  an App that owns the chat (tests). */
export function AssistantButton({ variant = "full" }: { variant?: HeaderButtonVariant }) {
  const { t } = useTranslation();
  const chat = useComandiChat();
  const admin = useAppStore((s) => s.authRole) === "Admin";
  if (!chat || !admin) return null;
  return (
    <button
      data-testid="header-assistant"
      data-hdr-btn={variant === "item" ? undefined : ""}
      aria-label={t("header.assistant")}
      style={{ ...(variant === "item" ? DROP_ITEM : HDR_GHOST), display: "flex", alignItems: "center", gap: 6,
               color: `var(${varAttivita("ia")}, var(--brand-text, #e2e8f0))` }}
      onClick={() => (chat.staccata ? apriChat() : staccaChat())}
      title={t("header.assistantTitle")}>
      {/* The same sparkles as the side bar. `pointerEvents: none` keeps the
          click on the button (see BarraAttivita: the first click got lost). */}
      <svg aria-hidden="true" width={14} height={14} viewBox="0 0 24 24" fill="none" stroke="currentColor"
        strokeWidth={1.75} strokeLinecap="round" strokeLinejoin="round" style={{ pointerEvents: "none" }}
        // Our own constant content: no user data goes through here.
        dangerouslySetInnerHTML={{ __html: ICONE_ATTIVITA.ia }} />
      {variant !== "icon" && <span style={{ color: "var(--brand-text-2, #cbd5e1)" }}>{t("header.assistant")}</span>}
    </button>
  );
}
