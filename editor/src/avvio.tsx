// L'avvio comune delle quattro pagine dell'editor (viewer, IDE, chat staccata,
// log staccato): branding, tema, e il montaggio della radice React.
//
// Erano quattro file identici a meno del componente radice e di un flag —
// venti righe ciascuno che cambiavano insieme (revisione 2026-09-09).

import React from "react";
import ReactDOM from "react-dom/client";
import "./i18n/index";
import { api, setForceLocalApi } from "@/api/client";
import { applyBranding, loadBranding } from "@/branding";
import { applyAppearance, getStoredMode, initThemeSystemListener } from "@/theme";
import { dimenticaPasswordLegacy } from "@/passwordNelBrowser";
import { followAppearanceOfOtherWindows, useAppStore } from "@/store";
import { CancelloAbbinamento } from "@/components/AbbinamentoScreen";
import { FinestraAvviso } from "@/finestraAvviso/FinestraAvviso";
import { registraNelLog } from "@/finestraAvviso/finestraAvviso";
import { capturePairCode } from "@/pairLink";
import { ControlPanelLauncher } from "@/control-panel/ControlPanelLauncher";

export async function avvia(
  Radice: React.ComponentType,
  opzioni: { apiLocale?: boolean; controlPanel?: boolean } = {},
): Promise<void> {
  // Le pagine dell'IDE parlano sempre con il runtime che le serve, anche se
  // l'editor è collegato a uno remoto: il remoto lo si raggiunge dal server.
  if (opzioni.apiLocale) setForceLocalApi(true);
  // The pairing QR's `#pair=<code>`: taken before the login can hide it.
  capturePairCode();
  // Le versioni fino alla 2.6.6 lasciavano password in chiaro nel profilo del
  // browser: si tolgono prima di disegnare qualunque cosa.
  dimenticaPasswordLegacy();
  // Quello che compare nella Finestra di avviso finisce anche nel registro del
  // server (07-11-2026): così un errore visto sul touch si ritrova nel log.
  registraNelLog((r) => api.rigaSchermo(r.livello, r.testo, r.dove));
  applyBranding(await loadBranding());
  applyAppearance(getStoredMode());
  // The store read the mode when it was created, before the brand was loaded:
  // without this it says "system" while the brand's default theme is on.
  useAppStore.setState({ themeMode: getStoredMode() });
  initThemeSystemListener(() => useAppStore.getState().themeMode);
  followAppearanceOfOtherWindows();
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      {/* Un pannello in attesa di abbinamento mostra il codice e basta
          (11-10-2026): vale per tutte e quattro le pagine. */}
      <CancelloAbbinamento>
        <Radice />
      </CancelloAbbinamento>
      {/* La Finestra di avviso al posto dei pop-up del browser (05-11-2026):
          un host solo, fuori dal cancello, così vale anche sul pannello in
          attesa di abbinamento. */}
      <FinestraAvviso />
      {/* The device control panel, on the viewer page only, outside the gate:
          a device waiting to be paired is a device that may need its network
          fixed (plan docs/archive/2026-11-13-pannello-di-controllo.md). */}
      {opzioni.controlPanel && <ControlPanelLauncher />}
    </React.StrictMode>,
  );
}
