import { Fragment, useState, useRef } from "react";
import { Trans, useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { emptyHost } from "@/config/sorgenteHost";
import { emptyPlx800Io } from "@/config/sourcePlx800";
import type { SourceDef } from "@/types";
import { useAppStore } from "@/store";
import { prefissoGateway } from "@/api/prefisso";
import { eModificato, useFocus, usePubblicaElenco } from "@/config/fogliaConfig";
import { useSezioneSincronizzata } from "@/config/useSezioneSincronizzata";
import { TRANS_COMP, BarraConflittoSezione, S, SaveBar } from "@/config/comuni";
import { emptyModbus, emptyModbusRtu, sorgentiSenzaRigheVuote, emptyMqtt, emptyOpcUa, emptyOpcUaServer, emptyHomeAssistant, emptyS7 } from "@/config/sorgenti/vuote";
import { S7SourceCard } from "@/config/sorgenti/S7SourceCard";
import { HostSourceCard } from "@/config/sorgenti/HostSourceCard";
import { Plx800IoSourceCard } from "@/config/sorgenti/Plx800IoSourceCard";
import { LogicLabSourceCard, emptyLogicLab } from "@/config/sorgenti/LogicLabSourceCard";
import { HttpProbeSourceCard, emptyHttpProbe } from "@/config/sorgenti/HttpProbeSourceCard";
import { SshExecSourceCard, emptySshExec } from "@/config/sorgenti/SshExecSourceCard";
import { emptyEnIp, EnIpSourceCard } from "@/config/sorgenti/EnIpSourceCard";
import { HomeAssistantSourceCard } from "@/config/sorgenti/HomeAssistantSourceCard";
import { OpcUaSourceCard } from "@/config/sorgenti/OpcUaSourceCard";
import { OpcUaServerSourceCard } from "@/config/sorgenti/OpcUaServerSourceCard";
import { ModbusSourceCard } from "@/config/sorgenti/ModbusSourceCard";
import { ModbusRtuSourceCard } from "@/config/sorgenti/ModbusRtuSourceCard";
import { MqttSourceCard } from "@/config/sorgenti/MqttSourceCard";
import { DispositivoModbusCard, SalvaBusContext } from "@/config/sorgenti/DispositiviModbus";
import { importToSave } from "@/config/sorgenti/daCatalogo";
import {
  busImplicito, dispositiviDi, eBusModbus, etichettaDispositivo, focusDispositivo, idElementiProtocolli, leggiFocus,
} from "@/config/sorgenti/modbusDispositivi";
import type { VoceElencoConfig } from "@/store";
import { segnalaSalvataggioFallito } from "@/config/salvataggioFallito";

// ── PROTOCOLS tab ─────────────────────────────────────────────────────────────

/** The sources of a project that has none yet, or is not loaded yet: one
 *  constant, so «modified» (a reference compare) is false until someone
 *  touches the list (29-11-2026). With `[]` here and `undefined` in the store,
 *  the tab opened from a direct link (`#config/protocols/…`) before the
 *  project arrived said «not saved», and the IDE kept the empty default
 *  project in place of the real one (collaudo of the dev.9, rename in the
 *  cloud: the rename keeps the tab in the address). */
const NO_SOURCES: SourceDef[] = [];

/** Creates what the catalogue imports in waiting still need, cut to the rows
 *  left in `sources` (`importToSave`), then empties the list. One PUT for the
 *  types and one for the variables, as the Tags tab does. */
async function saveCatalogImports(sources: readonly SourceDef[]): Promise<void> {
  const st = useAppStore.getState();
  if (st.catalogImports.length === 0) return;
  let types = st.project?.types ?? [];
  let tags = st.project?.tags ?? [];
  let typesChanged = false;
  let tagsChanged = false;
  for (const imp of st.catalogImports) {
    const plan = importToSave(imp, sources);
    if (!plan) continue;
    const ids = new Set(plan.types.map((t) => t.id));
    if (plan.types.length > 0) {
      types = [...types.filter((t) => !ids.has(t.id)), ...plan.types];
      typesChanged = true;
    }
    if (plan.tag) {
      const tag = plan.tag;
      tags = tags.some((x) => x.id === tag.id) ? tags.map((x) => (x.id === tag.id ? tag : x)) : [...tags, tag];
      tagsChanged = true;
    }
  }
  if (typesChanged) { await api.updateTypes(types); st.updateProjectTypes(types); }
  if (tagsChanged) { await api.updateTags(tags); st.updateProjectTags(tags); }
  st.clearCatalogImports();
}

export function ProtocolsTab() {
  const { t }                  = useTranslation();
  const storeProject           = useAppStore((s) => s.project);
  const updateProjectSources   = useAppStore((s) => s.updateProjectSources);
  const markSaveOk             = useAppStore((s) => s.markSaveOk);
  // Le variabili in attesa stanno nello store (Fase 0b): «+var», modale e
  // wizard le mettono lì, e il Salva unico le crea se ancora referenziate.
  const tagInAttesa            = useAppStore((s) => s.tagInAttesa);
  const handleCreateTag        = useAppStore((s) => s.aggiungiTagInAttesa);

  const storeSources           = storeProject?.sources ?? NO_SOURCES;
  const [sources, setSources]  = useState<SourceDef[]>(storeSources);
  // The project value the draft was last aligned to (29-11-2026, collaudo of
  // the dev.10). «Modified» compares the draft with THIS, not with the store
  // value of the current render: the IDE reads the project twice at load, and
  // the second read gives the store a new array with the same content. With
  // the tab open, the draft was then «different» from the store for one
  // render, and the sync raised a false conflict and «not saved».
  const applicatoRef           = useRef<SourceDef[]>(storeSources);
  const applica                = (v: SourceDef[]) => { applicatoRef.current = v; setSources(v); };
  const [saving, setSaving]    = useState(false);
  const [saved, setSaved]      = useState(false);

  // Dipendere dalla sola LUNGHEZZA copriva il caso comune ma non tutti: un
  // progetto ricaricato con lo stesso numero di sorgenti non si
  // risincronizzava, e uno con un numero diverso cancellava le modifiche in
  // corso senza dire niente. Qui «modificato» si deduce dal riferimento:
  // `applica` assegna proprio l'array dello store, quindi finché nessuno ha
  // toccato niente i due sono lo stesso oggetto.
  const sync = useSezioneSincronizzata<SourceDef[]>({
    remoto: storeProject?.sources,
    applica,
    modificato: sources !== applicatoRef.current,
    progetto: storeProject?.meta?.name,
  });

  const addModbus = () => aggiungi(emptyModbus());

  const addModbusRtu = () => aggiungi(emptyModbusRtu());

  const addMqtt = () => aggiungi(emptyMqtt());

  const addOpcUa = () => aggiungi(emptyOpcUa());

  const addOpcUaServer = () => aggiungi(emptyOpcUaServer());

  const addHomeAssistant = () => aggiungi(emptyHomeAssistant());

  const addS7 = () => aggiungi(emptyS7());

  const addEnIp = () => aggiungi(emptyEnIp());

  const addHost = () => aggiungi(emptyHost());

  const addPlx800Io = () => aggiungi(emptyPlx800Io());
  const addLogicLab = () => aggiungi(emptyLogicLab());
  const addHttpProbe = () => aggiungi(emptyHttpProbe());
  const addSshExec = () => aggiungi(emptySshExec());

  // Il secondo livello dell'albero ⚙ (24-09-2026): una foglia per sorgente.
  // Con una sorgente scelta si vede solo la sua card; dal primo livello, tutte.
  // Un bus Modbus ha un terzo livello, i suoi dispositivi (04-10-2026).
  usePubblicaElenco("protocols", sources.map((x): VoceElencoConfig => {
    const voce: VoceElencoConfig = { id: x.id, etichetta: x.id, modificato: eModificato(storeProject?.sources, x) };
    if (eBusModbus(x) && !busImplicito(x)) {
      voce.figli = dispositiviDi(x).map((d) => ({
        id: focusDispositivo(x.id, d.unit_id), etichetta: etichettaDispositivo(d), ...(d.modello ? { modello: d.modello } : {}),
      }));
    }
    return voce;
  }));
  const focusGrezzo = useFocus("protocols", idElementiProtocolli(sources));
  const scelto = leggiFocus(focusGrezzo, sources);
  // Il bus scelto, anche quando è scelto un suo dispositivo.
  const focus = scelto?.bus ?? null;
  const setConfigFocus = useAppStore((s) => s.setConfigFocus);
  const remoteConnected = useAppStore((s) => s.remoteConnected);

  // Con una sorgente scelta, quella nuova prende il suo posto: resterebbe
  // altrimenti invisibile, aggiunta in fondo a un elenco che non si vede.
  function aggiungi(nuova: SourceDef) {
    setSources((prev) => [...prev, nuova]);
    if (focus !== null) setConfigFocus(nuova.id);
  }

  // L'id si cambia scrivendolo nella card: il focus lo segue, o la card
  // sparirebbe dalla vista al primo tasto.
  const updateSource = (idx: number, updated: SourceDef) => {
    const prima = sources[idx];
    if (focus !== null && prima?.id === focus && updated.id !== prima.id) setConfigFocus(updated.id);
    setSources((prev) => prev.map((s, i) => (i === idx ? updated : s)));
  };

  const removeSource = (idx: number) =>
    setSources((prev) => prev.filter((_, i) => i !== idx));

  // «Salva subito questo bus» per le card (04-10-2026): la bozza delle
  // sorgenti con il bus cambiato, salvata come col pulsante Salva — le altre
  // modifiche della bozza vanno con lei, e lo dice il manuale.
  const salvaBus = async (bus: SourceDef) => {
    const prossime = sources.some((x) => x.id === bus.id) ? sources.map((x) => (x.id === bus.id ? bus : x)) : [...sources, bus];
    const puliti = sorgentiSenzaRigheVuote(prossime);
    // The draft goes to disk: the imports it reads go first, as at the Save.
    await saveCatalogImports(puliti);
    await api.updateSources(puliti);
    applica(puliti);
    updateProjectSources(puliti);
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      // La tabella mostra quello che è stato davvero salvato, non quello che
      // c'era prima della potatura.
      const puliti = sorgentiSenzaRigheVuote(sources);
      if (puliti !== sources) setSources(puliti);
      // The catalogue imports first (05-12-2026, phase 3): types, then the
      // variable, then the sources that read it — each names the one before.
      await saveCatalogImports(puliti);
      await api.updateSources(puliti);
      // What is saved is the new base: the store gets the same array.
      applicatoRef.current = puliti;
      updateProjectSources(puliti);
      setSaved(true);
      // Vedi commento analogo in TagsTab: segnala il salvataggio riuscito
      // allo stato globale che alimenta la finestra "salvataggio nostro" del
      // watcher progetto, altrimenti il banner "cambiato esternamente"
      // scatta anche sulla sessione che ha appena salvato.
      markSaveOk();
      setTimeout(() => setSaved(false), 5000);
    } catch (e: unknown) {
      // Un salvataggio rifiutato deve dirlo: prima qui c'era un `finally`
      // nudo, e l'errore spariva. Vedi `segnalaSalvataggioFallito`.
      segnalaSalvataggioFallito(e);
    } finally {
      setSaving(false);
    }
  };

  const cardDi = (src: SourceDef, i: number) => {
    // Un bus implicito si mostra intero anche col focus sul suo dispositivo
    // (ci si arriva dopo «Dal catalogo»): la card è una sola.
    if (eBusModbus(src) && scelto?.unit != null && !busImplicito(src)) {
      return (
        <DispositivoModbusCard
          key={i}
          bus={src}
          unit={scelto.unit}
          onChange={(updated) => updateSource(i, updated)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "modbus_tcp") {
      return (
        <ModbusSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "modbus_rtu") {
      return (
        <ModbusRtuSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
        />
      );
    }
    if (src.kind === "mqtt") {
      return (
        <MqttSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "opcua_client") {
      return (
        <OpcUaSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "opcua_server") {
      return (
        <OpcUaServerSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "homeassistant") {
      return (
        <HomeAssistantSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "s7") {
      return (
        <S7SourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "enip") {
      return (
        <EnIpSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "host") {
      return (
        <HostSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "logiclab") {
      return (
        <LogicLabSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "http_probe") {
      return (
        <HttpProbeSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "ssh_exec") {
      return (
        <SshExecSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    if (src.kind === "plx800_io") {
      return (
        <Plx800IoSourceCard
          key={i}
          source={src}
          onChange={(updated) => updateSource(i, updated)}
          onDelete={() => removeSource(i)}
          onCreateTag={handleCreateTag}
        />
      );
    }
    return null;
  };

  return (
    <SalvaBusContext.Provider value={salvaBus}>
    <div style={S.section}>
      {/* `sources !== storeProject.sources` è intenzione dell'utente, non
          confronto strutturale: `sync.applica` assegna proprio l'array dello
          store, quindi un riferimento diverso esiste solo dopo una modifica. */}
      <SaveBar
        onSave={handleSave}
        saving={saving}
        saved={saved}
        savedNotice={t("cfgUi.savedSourcesReconnectedOnThe")}
        section="sources"
        dirty={sources !== applicatoRef.current}
      />
      <BarraConflittoSezione sync={sync} t={t} />
      {/* Nel cloud le sorgenti non partono (25-10-2026): l'impianto lo tocca
          il pannello collegato. Lo si dice qui, dove si configurano. */}
      {prefissoGateway() && (
        <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", margin: "4px 0 10px" }}>
          {t(remoteConnected ? "impianto.sorgentiSulPannello" : "impianto.sorgentiSenzaPannello")}
        </div>
      )}
      {storeProject?.sorgenti_da_rivedere && (
        // Q58 — il progetto viene da un template: gli indirizzi sono quelli
        // dell'esempio, e il runtime non li usa finché una persona non li ha
        // guardati. Salvare da qui **è** la conferma: non c'è un secondo
        // pulsante che chiede la stessa cosa (regola «una sezione per dato»).
        <div
          style={{
            background: "rgba(234, 179, 8, 0.12)",
            border: "1px solid var(--brand-warning, #eab308)",
            borderRadius: 6,
            padding: "10px 12px",
            marginBottom: 12,
            fontSize: 13,
            lineHeight: 1.5,
          }}
        >
          <Trans i18nKey="cfgUi.sourcesNotStartedNotice" components={TRANS_COMP} />
        </div>
      )}
      <div style={S.sectionTitle}>SORGENTI DATI / PROTOCOLLI</div>
      <div style={S.notice}>
        <Trans i18nKey="cfgUi.protocolsNotice" components={TRANS_COMP} />
      </div>

      {sources.length === 0 && (
        <div style={{ color: "var(--brand-text-subtle, #94a3b8)", fontSize: 13, marginBottom: 16 }}>
          {t("cfgUi.noSourcesConfigured")}
        </div>
      )}

      {sources.map((src, i) => {
        if (focus !== null && src.id !== focus) return null;
        // La disponibilità sta **dentro** la card dal 29-10-2026 (sezione
        // DISPONIBILITÀ, prima della mappatura): qui sotto, fuori dal bordo e
        // dopo la tabella dei topic, era «troppo nascosta». E l'eccezione del
        // dispositivo Modbus scelto si tiene da sola: in quel caso `cardDi`
        // disegna la card del dispositivo **al posto** di quella del bus.
        const card = cardDi(src, i);
        if (!card) return null;
        return <Fragment key={i}>{card}</Fragment>;
      })}



      <div style={{ display: "flex", gap: 8, marginTop: 4, flexWrap: "wrap" }}>
        <button style={S.btn("ghost")} onClick={addModbus}>
          {t("cfgUi.addModbusTcp")}
        </button>
        <button style={S.btn("ghost")} onClick={addModbusRtu}>
          {t("cfgUi.addModbusRtu")}
        </button>
        <button style={S.btn("ghost")} onClick={addMqtt}>
          {t("cfgUi.addMqtt")}
        </button>
        <button style={S.btn("ghost")} onClick={addOpcUa}>
          {t("cfgUi.addOpcUaClient")}
        </button>
        <button style={S.btn("ghost")} onClick={addOpcUaServer}>
          {t("cfgUi.addOpcUaServer")}
        </button>
        <button style={S.btn("ghost")} onClick={addHomeAssistant}>
          {t("cfgUi.addHomeassistant")}
        </button>
        <button style={S.btn("ghost")} onClick={addS7}>
          {t("cfgUi.addS7Siemens")}
        </button>
        <button style={S.btn("ghost")} onClick={addEnIp}>
          {t("cfgUi.addEthernetIpAllenBradley")}
        </button>
        <button style={S.btn("ghost")} onClick={addHost}>
          {t("cfgUi.addHost")}
        </button>
        <button style={S.btn("ghost")} onClick={addPlx800Io}>
          {t("plx800.add")}
        </button>
        <button style={S.btn("ghost")} onClick={addLogicLab} data-testid="logiclab-add">
          {t("logiclab.add")}
        </button>
        <button style={S.btn("ghost")} onClick={addHttpProbe} data-testid="http-probe-add">
          {t("httpProbe.add")}
        </button>
        <button style={S.btn("ghost")} onClick={addSshExec} data-testid="ssh-exec-add">
          {t("sshExec.add")}
        </button>
      </div>

      {tagInAttesa.length > 0 && (
        <div style={{ ...S.notice, marginTop: 12 }}>
          {t("cfgUi.tagInAttesa", { n: tagInAttesa.length, ids: tagInAttesa.map((x) => x.id).join(", ") })}
        </div>
      )}
    </div>
    </SalvaBusContext.Provider>
  );
}
