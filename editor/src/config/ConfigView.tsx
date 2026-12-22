import React, { useEffect, useState } from "react";
import { ReportsTab } from "@/config/schede/ReportsTab";
import { EnergyTab } from "@/config/schede/EnergyTab";
import { CertificatiTab } from "@/config/schede/CertificatiTab";
import { PrestazioniTab } from "@/config/schede/PrestazioniTab";
import { FirewallTab } from "@/config/schede/FirewallTab";
import { useTranslation } from "react-i18next";
import { Tenuta } from "@/components/Tenuta";
import { schedaDa, schedeVisibili, type IdScheda, type IdOspitato } from "@/config/schede";
import { useAppStore } from "@/store";
import { canConfigureProject } from "@/auth/permissions";
import { S } from "@/config/comuni";
import { TagsTab } from "@/config/schede/TagsTab";
import { ProtocolsTab } from "@/config/schede/ProtocolsTab";
import { AlarmsTab } from "@/config/schede/AlarmsTab";
import { IdePreferencesTab } from "@/config/schede/IdePreferencesTab";
import { IaAssistenteTab, IaFornitoriTab, IaRegoleTab, IaScopiTab, IaSpendingTab } from "@/config/schede/IaTab";
import { SystemTab } from "@/config/schede/SystemTab";
import { UsersTab } from "@/config/schede/UsersTab";
import { ResourcesTab } from "@/config/schede/ResourcesTab";
import { DatastoresTab } from "@/config/schede/DatastoresTab";
import { GlobalScriptsTab } from "@/config/schede/GlobalScriptsTab";
import { RecipesTab } from "@/config/schede/RecipesTab";
import { NotificationsTab } from "@/config/schede/NotificationsTab";
import { VOCI_SINISTRA } from "@/editor/LeftPanel";
import { useRepoDisponibile } from "./repoDisponibile";
import { ContainerTab } from "./schede/ContainerTab";
import { InstallTab } from "./schede/InstallTab";
import { DevPackageTab } from "./schede/DevPackageTab";
import { RuntimeConnectionTab } from "@/config/schede/RuntimeConnectionTab";
import { UpdateTab } from "@/config/schede/UpdateTab";
import { LanguagesTab } from "@/config/schede/LanguagesTab";
import { StileSimboliTab } from "@/config/schede/StileSimboliTab";
import { BackupsTab } from "@/config/schede/BackupsTab";
import { GitTab } from "@/config/schede/GitTab";
import { ImpostazioniProgettoTab } from "@/config/schede/ImpostazioniProgettoTab";
import { Icona } from "@/components/Icona";
import { BarraEsito, SlotAiuto, SlotTestata, StatoSalvataggio } from "@/config/testata";
import { BarraUtentiNonInviati } from "@/config/BarraUtentiNonInviati";

/** Il componente di ogni scheda. Un `Record` e non un elenco: se una scheda
 *  entra in `SCHEDE` e non qui, è il compilatore a dirlo. Le schede ospitate
 *  (`ospite` in `schede.ts`) non hanno un componente: le disegna l'ospite, che
 *  riceve la scheda scelta e sa quale delle sue viste mostrare. */
type IdConComponente = Exclude<IdScheda, IdOspitato>;
const COMPONENTI: Record<IdConComponente, React.ComponentType<{ scheda: IdScheda }>> = {
  impostazioni: ImpostazioniProgettoTab,
  reports: ReportsTab,
  energy: EnergyTab,
  certificati: CertificatiTab,
  prestazioni: PrestazioniTab,
  tags: TagsTab,
  protocols: ProtocolsTab,
  alarms: AlarmsTab,
  scripts: GlobalScriptsTab,
  recipes: RecipesTab,
  notifications: NotificationsTab,
  languages: LanguagesTab,
  stile: StileSimboliTab,
  git: GitTab,
  datastores: DatastoresTab,
  users: UsersTab,
  resources: ResourcesTab,
  system: SystemTab,
  backups: BackupsTab,
  runtime: RuntimeConnectionTab,
  update: UpdateTab,
  firewall: FirewallTab,
  install: InstallTab,
  container: ContainerTab,
  devpackage: DevPackageTab,
  ia_assistente: IaAssistenteTab,
  ia_fornitori: IaFornitoriTab,
  ia_scopi: IaScopiTab,
  ia_spending: IaSpendingTab,
  ia_regole: IaRegoleTab,
  ide: IdePreferencesTab,
};

/** L'area della Configurazione. Dal 24-09-2026 non ha più una barra di schede
 *  sua: la scheda la sceglie l'albero ⚙ del pannello sinistro
 *  (`editor/AlberoConfigurazione.tsx`), e qui resta un'intestazione che dice
 *  dove si è. */
export function ConfigView() {
  const { t } = useTranslation();
  const storeTab    = useAppStore((s) => s.configTab);
  const setStoreTab = useAppStore((s) => s.setConfigTab);
  const authRole = useAppStore((s) => s.authRole);
  const isAdmin = authRole === "Admin";
  const project          = useAppStore((s) => s.project);
  const projectLoadError = useAppStore((s) => s.projectLoadError);
  // The place in the fixed header where the open tab puts its help text and
  // its buttons (`AzioniTestata`, 25-11-2026).
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  // Where the help text of the tab opens, under the header (`AiutoTestata`).
  const [help, setHelp] = useState<HTMLElement | null>(null);

  const focus    = useAppStore((s) => s.configFocus);
  // Un figlio (il dispositivo di un bus Modbus, 04-10-2026) si legge «bus › dispositivo».
  const etichettaFocus = useAppStore((s) => {
    const voci = s.elenchiConfig[s.configTab] ?? [];
    const v = voci.find((x) => x.id === s.configFocus);
    if (v) return v.etichetta;
    for (const g of voci) {
      const f = g.figli?.find((x) => x.id === s.configFocus);
      if (f) return `${g.etichetta} › ${f.etichetta}`;
    }
    return s.configFocus;
  });
  // Il flag del repo va passato: con il default `false` le schede di sviluppo
  // non verrebbero montate, e la foglia — che l'albero invece disegna, perché
  // lì il flag c'è — aprirebbe un pannello vuoto. Difetto trovato dal
  // maintainer al primo collaudo, 25-09-2026.
  const repo = useRepoDisponibile();
  const visibili = schedeVisibili(isAdmin, repo);
  const corrente = schedaDa(storeTab);
  const tab = corrente.id as IdScheda;
  // La scheda che ha il componente: sé stessa, o quella che la ospita.
  const montata = (corrente.ospite ?? corrente.id) as IdConComponente;

  // Un non-admin che arriva su una scheda da admin (stato salvato, link,
  // ruolo cambiato) torna alle variabili.
  useEffect(() => {
    if (corrente.soloAdmin && !isAdmin) setStoreTab("tags");
  }, [tab, isAdmin]);

  // Guard: the tabs that initialise their local state from store.project
  // must not render before it loads — empty inputs over a populated YAML,
  // and a subsequent save would wipe the file. The others stay available.
  const projectLoading = project === null && corrente.richiedeProgetto;

  // Belt-and-braces: App.tsx already gates mode="config" via effectiveMode,
  // so this is unreachable for non-Supervisor+ today. Kept so a future
  // direct mount can't slip past the role check. Placed after all hooks
  // to keep React's rules-of-hooks invariant intact across role changes.
  if (!canConfigureProject(authRole)) return null;

  const voceId = VOCI_SINISTRA.find((v) => "schede" in v && (v.schede as readonly string[]).includes(tab))?.id;
  const titoloVoce = voceId ? t(`leftPanel.att.${voceId}`) : t(`config.rami.${corrente.ramo}`);
  const voce = titoloVoce === t(`config.tabs.${tab}`) ? null : titoloVoce;

  return (
    <SlotTestata.Provider value={slot}>
    <SlotAiuto.Provider value={help}>
    <div style={S.page}>
      {/* The fixed header (UI rule 4, 25-11-2026): title, the help text and
          the actions of the tab, the Save and its green bar. It does not
          scroll; only the body below does. */}
      <div style={S.testata}>
      {/* Phase 2c (board «Specifiche dell'editor», section 6): breadcrumbs of
          12 px, the title of 20 px, the actions of the tab on the right, a
          line, then the Save. The help text opens under it, from «?». */}
      <div data-testid="config-breadcrumbs" style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", minHeight: 16 }}>
        {/* Il nome del menù da cui si arriva, quello che si vede a sinistra
            («Device»), non il ramo interno del registro («Instance»), che
            nell'interfaccia non esiste (maintainer, 15-11-2026). Se è lo
            stesso nome della scheda («Tags › Tags») si scrive una volta. */}
        {voce !== null && (<>
          <span>{voce}</span>
          <span aria-hidden="true">›</span>
        </>)}
        <span>{t(`config.tabs.${tab}`)}</span>
        {focus !== null && (<>
          <span aria-hidden="true">›</span>
          <span>{etichettaFocus}</span>
        </>)}
      </div>
      <div style={S.intestazione}>
        <span aria-hidden="true" style={{ fontSize: 18 }}><Icona emoji={corrente.icona} nome={"iconName" in corrente ? corrente.iconName : undefined} /></span>
        <h1 data-testid="config-title" style={{ margin: 0, fontSize: 20, fontWeight: 600, color: "var(--brand-text, #e2e8f0)", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
          {focus !== null ? etichettaFocus : t(`config.tabs.${tab}`)}
        </h1>
        <span style={{ flex: 1 }} />
        <div ref={setSlot} className="sws-header-actions" style={S.azioniTestata} />
        {project !== null && (<>
          <span aria-hidden="true" style={{ width: 1, alignSelf: "stretch", margin: "4px 0", background: "var(--brand-surface-2, #334155)" }} />
          <StatoSalvataggio />
        </>)}
      </div>
      <style>{`.sws-help:not(:empty) { margin-top: 10px; padding: 10px 12px; border-radius: 6px;
          background: var(--brand-bg, #0f172a); border: 1px solid var(--brand-surface-2, #334155); }
        .sws-header-actions > * { margin-bottom: 0; }
        .sws-save-result { margin-top: 10px; }`}</style>
      <div ref={setHelp} className="sws-help" />
      <BarraEsito />
      <BarraUtentiNonInviati />
      </div>

      {/* Content */}
      <div style={S.body}>
        {projectLoading ? (
          projectLoadError ? (
            <div style={{ color: "var(--hmi-danger-text, #dc2626)", fontSize: 13, padding: 24, whiteSpace: "pre-wrap" }}>
              <strong>{t("cfgUi.errorLoadingProject")}</strong><br />{projectLoadError}
            </div>
          ) : (
            <div style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: 13, padding: 24 }}>
              {t("cfgUi.loadingProject")}
            </div>
          )
        ) : (
          <>
            {/* Le schede che portano una bozza del progetto restano montate
                (nascoste) una volta viste: la bozza e la sua registrazione fra
                le sezioni pendenti sopravvivono al cambio di scheda, e il
                Salva unico le trova. Le altre (istanza, dispositivo) si
                montano e smontano come prima. */}
            {visibili.map((sc) => {
              if ("ospite" in sc) return null;
              const Scheda = COMPONENTI[sc.id];
              const attiva = montata === sc.id;
              return sc.portaBozza
                ? <Tenuta key={sc.id} attiva={attiva}><Scheda scheda={tab} /></Tenuta>
                : attiva && <Scheda key={sc.id} scheda={tab} />;
            })}
          </>
        )}
      </div>
    </div>
    </SlotAiuto.Provider>
    </SlotTestata.Provider>
  );
}
