// The place in the fixed header of the Configuration where the open tab puts
// its help text and its buttons (25-11-2026, `config/testata.tsx`). In a file
// of its own so that `comuni.tsx` (SaveBar) can use it without an import cycle.

import { createContext, useContext, useState } from "react";
import { useTranslation } from "react-i18next";
import { createPortal } from "react-dom";
import { useInVista } from "@/components/Tenuta";

/** The place in the header where the open tab puts its help text and its
 *  buttons. `null` outside a `ConfigView` (a tab rendered alone, in a test). */
export const SlotTestata = createContext<HTMLElement | null>(null);

/** Puts `children` in the fixed header, when the tab is in view. A tab kept
 *  mounted but hidden (`Tenuta`) puts nothing there. Without a header (a tab
 *  rendered alone) the children stay where they are. */
export function AzioniTestata({ children }: { children: React.ReactNode }) {
  const slot = useContext(SlotTestata);
  const inVista = useInVista();
  if (!inVista) return null;
  if (slot === null) return <>{children}</>;
  return createPortal(children, slot);
}


/** The place under the fixed header where the help text of the tab opens
 *  (phase 2c, 10-12-2026). `null` outside a `ConfigView`. */
export const SlotAiuto = createContext<HTMLElement | null>(null);

/** The help text of the tab, behind «?» (phase 2c, board «Specifiche
 *  dell'editor», section 6). Before, it was a blue box always open in the
 *  header, and the rows scrolled under a third of the screen. The «?» goes
 *  with the actions of the tab; the text opens under the header. Without a
 *  header (a tab rendered alone) the text stays where it is. */
export function AiutoTestata({ children }: { children: React.ReactNode }) {
  const { t } = useTranslation();
  const slot = useContext(SlotTestata);
  const help = useContext(SlotAiuto);
  const inVista = useInVista();
  const [open, setOpen] = useState(false);
  if (!inVista) return null;
  if (slot === null || help === null) return <>{children}</>;
  return (
    <>
      {createPortal(
        <button type="button" data-testid="testata-aiuto" aria-expanded={open} aria-label={t("cfgUi.help")}
          title={t("cfgUi.help")} onClick={() => setOpen((v) => !v)}
          style={{
            width: 32, height: 32, borderRadius: "50%", cursor: "pointer", fontWeight: 600, fontSize: 14,
            background: open ? "var(--brand-surface-2, #334155)" : "transparent",
            color: "var(--brand-text-2, #cbd5e1)", border: "1px solid var(--brand-border, #475569)",
          }}>?</button>,
        slot,
      )}
      {open && createPortal(
        <div data-testid="testata-aiuto-testo" style={{ fontSize: 13, lineHeight: 1.5, color: "var(--brand-text-2, #cbd5e1)" }}>
          {children}
        </div>,
        help,
      )}
    </>
  );
}
