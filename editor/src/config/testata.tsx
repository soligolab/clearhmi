// The fixed header of the Configuration forms (25-11-2026, plan
// `docs/archive/2026-11-25-save-nella-testata.md`; UI rule 4 of the editor).
//
// The header does not scroll: title, help text, the actions of the tab and
// the Save. Only the content below scrolls. Before, `SaveBar` was a sticky
// strip inside the scrolling body: the rows of the Tags tab ran under it, and
// the «Saved» notice was 12 px of text next to the button — the maintainer saw
// the one of the Users page at the third attempt.
//
// The Save stays one (decision of 22-09-2026, confirmed on 25-11): it calls
// `saveAll()`, which writes every tab with changes. The header says which tabs
// those are, and a green bar confirms the save.

import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { alberoCambiato, scriptCambiati, useAppStore } from "@/store";

type Stato = ReturnType<typeof useAppStore.getState>;
import { SCHEDE } from "@/config/schede";
import { S } from "@/config/comuni";
import { fraseDopoSalvataggio } from "@/config/dopoSalvataggio";
export { AiutoTestata, AzioniTestata, SlotAiuto, SlotTestata } from "@/config/slotTestata";

/** The label of a pending section: the tab that registers it, from `SCHEDE`.
 *  `ai:tags` (a proposal of the assistant) is the tab after the colon. */
export function etichettaSezione(key: string, t: TFunction | ((k: string) => string)): string {
  const tr = t as (k: string) => string;
  const candidates = key.includes(":") ? [key.split(":")[1], key.split(":")[0]] : [key];
  for (const c of candidates) {
    const scheda = SCHEDE.find((s) => "sezione" in s && s.sezione === c && !("ospite" in s))
      ?? SCHEDE.find((s) => s.id === c);
    if (scheda) return tr(`config.tabs.${scheda.id}`);
  }
  if (key === "function") return tr("leftPanel.att.logica");
  if (key.startsWith("planimetria:")) return tr("leftPanel.att.pagine");
  return key;
}

/** The parts of the project with unsaved changes, in words, without repeats:
 *  the pages, then the pending sections, then the scripts. */
export function sezioniModificate(s: Stato, t: TFunction | ((k: string) => string)): string[] {
  const tr = t as (k: string) => string;
  const out: string[] = [];
  const add = (x: string) => { if (!out.includes(x)) out.push(x); };
  if (s.pagesRev !== s.savedPagesRev) add(tr("leftPanel.att.pagine"));
  for (const key of Object.keys(s.pendingSections)) add(etichettaSezione(key, tr));
  if (alberoCambiato(s) || scriptCambiati(s)) add(tr("config.tabs.scripts"));
  return out;
}

/** The right side of the header: the Save, with the number of tabs to save
 *  (phase 2c). Without changes it is off and says «Saved». The tabs with
 *  changes are in its title, and in words for the screen readers. */
export function StatoSalvataggio() {
  const { t } = useTranslation();
  const saveAll = useAppStore((s) => s.saveAll);
  const saving = useAppStore((s) => s.saveStatus === "saving");
  const modificate = useAppStore((s) => sezioniModificate(s, t).join(", "));
  const count = modificate === "" ? 0 : modificate.split(", ").length;
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
      {modificate !== "" && (
        <span data-testid="testata-modificate" style={{
          position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap",
        }}>
          {t("cfgUi.unsavedIn", { tabs: modificate })}
        </span>
      )}
      <button data-testid="testata-salva" onClick={() => void saveAll()}
        disabled={saving || count === 0}
        title={count > 0 ? `${t("cfgUi.unsavedIn", { tabs: modificate })}\n${t("cfgUi.saveProjectHint")}` : t("cfgUi.saveProjectHint")}
        style={{
          height: 36, padding: "0 16px", borderRadius: 6, fontSize: 13, fontWeight: 600, whiteSpace: "nowrap",
          border: "none", cursor: saving || count === 0 ? "default" : "pointer",
          background: count > 0 ? "var(--brand-primary, #c2500f)" : "var(--brand-surface-2, #334155)",
          color: count > 0 ? "var(--brand-on-primary, #fff)" : "var(--brand-text-muted, #94a3b8)",
        }}>
        {saving ? t("cfgUi.saving") : count > 0 ? t("cfgUi.saveCount", { count }) : t("cfgUi.savedState")}
      </button>
    </div>
  );
}

/** The bar under the header (phase 2c): green after a save, with what was
 *  saved and what to do next; it stays until it is closed or the next change
 *  comes. Red after a failed save, until it is closed or the next save starts.
 *  Before, the green bar went away after 3 s, and the maintainer saw the
 *  «Saved» of the Users page at the third try (25-11-2026). */
export function BarraEsito() {
  const { t } = useTranslation();
  const saveStatus = useAppStore((s) => s.saveStatus);
  const saveError = useAppStore((s) => s.saveError);
  const tagCreati = useAppStore((s) => s.ultimiTagCreati);
  const dirty = useAppStore((s) => sezioniModificate(s, t).length > 0);
  const remoteConnected = useAppStore((s) => s.remoteConnected);
  const deployOnSave = useAppStore((s) => s.deployAlSalvataggio);
  const esitoDeploy = useAppStore((s) => s.deployDopoSalvataggio);
  const erroreDeploy = useAppStore((s) => s.remoteDeployErrore);
  const deployOra = useAppStore((s) => s.deployOra);
  const [esito, setEsito] = useState<"ok" | "error" | null>(null);
  const [salvate, setSalvate] = useState<string[]>([]);
  const prima = useRef(saveStatus);
  useEffect(() => {
    const before = prima.current;
    prima.current = saveStatus;
    if (saveStatus === "saving") {
      setSalvate(sezioniModificate(useAppStore.getState(), t));
      setEsito(null);
      return;
    }
    if (saveStatus === "error") { setEsito("error"); return; }
    if (saveStatus === "ok" && before !== "ok") setEsito("ok");
  }, [saveStatus, t]);
  // The next change closes the green bar: it spoke of the save before it.
  useEffect(() => {
    if (dirty && saveStatus !== "saving") setEsito((e) => (e === "ok" ? null : e));
  }, [dirty, saveStatus]);
  if (esito === null) return null;
  const ok = esito === "ok";
  // What happened to the deploy that followed the save (collaudo of the
  // dev.52, 18-12-2026): green only when the panel has the changes; a
  // warning, with the reason and the Deploy button, when it refused them.
  const next = fraseDopoSalvataggio({ remoteConnected, deployOnSave, esito: esitoDeploy, errore: erroreDeploy }, t);
  const avviso = ok && next.avviso;
  const testa = salvate.length > 0
    ? t("cfgUi.savedWhat", { tabs: salvate.join(", ") })
    : remoteConnected ? t("cfgUi.savedPlain") : t("cfgUi.savedChangesAppliedImmediately");
  return (
    <div role="status" className="sws-save-result"
      data-testid={avviso ? "barra-salvato-non-sul-pannello" : ok ? "barra-salvato" : "barra-errore"} style={{
      display: "flex", alignItems: "center", gap: 10, minHeight: 40, padding: "0 12px", borderRadius: 6, fontSize: 13,
      fontWeight: 600, boxSizing: "border-box",
      background: avviso ? "var(--brand-warning-bg, #78350f)" : ok ? "var(--brand-success-bg, #166534)" : "var(--brand-danger-bg, #7f1d1d)",
      color: avviso ? "var(--brand-warning-soft, #fcd34d)" : ok ? "var(--brand-success-soft, #4ade80)" : "var(--brand-danger-soft, #fca5a5)",
      border: `1px solid ${avviso ? "var(--brand-warning, #f59e0b)" : ok ? "var(--hmi-success-border, #15803d)" : "var(--hmi-danger-border, #991b1b)"}`,
    }}>
      <span style={{ flex: 1 }}>
        {ok
          ? `${testa} ${next.testo}${tagCreati.length > 0 ? ` · ${t("cfgUi.tagCreati", { n: tagCreati.length, ids: tagCreati.join(", ") })}` : ""}`
          : saveError ?? t("cfgUi.saveFailed")}
      </span>
      {ok && next.deploy && (
        <button type="button" data-testid="barra-salvato-deploy" onClick={() => void deployOra(false, "ask")}
          title={t("cfgUi.savedDeployTitle")}
          style={{ ...S.btnXs, color: "inherit", borderColor: "currentColor" }}>{t("cfgUi.savedDeployButton")}</button>
      )}
      <button type="button" aria-label={t("common.close")} onClick={() => setEsito(null)}
        style={{ ...S.btnXs, color: "inherit", borderColor: "currentColor" }}>✕</button>
    </div>
  );
}
