import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AssistantButton } from "@/components/AssistantButton";
import { DROP_PANEL, HDR_GHOST, useOutsideClose } from "@/components/headerStyles";
import { ViewerLink } from "@/components/ViewerLink";

/** The «⋯» menu of the header at 800 px (the panel): Viewer and Assistant go
 *  here, so the header keeps the project, the runtime, Deploy and the avatar
 *  (phase 2c, board «Specifiche dell'editor», section 1). */
export function HeaderOverflow() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useOutsideClose(ref, open, () => setOpen(false));
  return (
    <div ref={ref} style={{ position: "relative" }}>
      <button
        data-testid="header-overflow"
        data-hdr-btn=""
        style={HDR_GHOST}
        onClick={() => setOpen((v) => !v)}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={t("header.more")}
        title={t("header.more")}
      >⋯</button>
      {open && (
        <div role="menu" style={{ ...DROP_PANEL, minWidth: 220 }}>
          <ViewerLink variant="item" />
          <AssistantButton variant="item" />
        </div>
      )}
    </div>
  );
}
