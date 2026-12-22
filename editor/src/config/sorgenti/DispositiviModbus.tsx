/** Bus e dispositivi Modbus nell'IDE (04-10-2026): l'elenco dei dispositivi
 *  dentro la card del bus, e la card di un dispositivo (unit id, ordine,
 *  polling, timeout, mappature). La logica pura sta in `modbusDispositivi.ts`. */
import { createContext, useContext, useState } from "react";
import { useTranslation } from "react-i18next";
import { QuickCreateTagModal } from "@/components/QuickCreateTagModal";
import type { DispositivoModbus, ParametroSetup, RegisterMapping, TagDef, VoceCatalogo } from "@/types";
import { S } from "@/config/comuni";
import { useAppStore } from "@/store";
import { emptyRegister } from "@/config/sorgenti/vuote";
import { CampoOrdineModbus, TabellaRegistriModbus } from "@/config/sorgenti/TabellaRegistriModbus";
import { useTestRead } from "@/config/sorgenti/useTestRead";
import {
  type BusModbus, conDispositivi, dispositiviDi, eBusModbus, etichettaDispositivo, focusDispositivo, nuovoDispositivo,
  TIMEOUT_MODBUS_MS,
} from "@/config/sorgenti/modbusDispositivi";
import { tipoSuggeritoModbus } from "@/config/sorgenti/modbusRegistri";
import {
  COLORI_STATO, coloreStato, motivoStato, statoDispositivo, useStatoSorgenti,
} from "@/config/sorgenti/statoSorgenti";
import type { StatoCollegamento } from "@/types";
import { api } from "@/api/client";
import { CatalogoDispositiviModal, IconaCatalogo, useElencoCatalogo, voceDelModello } from "@/config/sorgenti/CatalogoDispositiviModal";
import { catalogImportOf, type DaCatalogo } from "@/config/sorgenti/daCatalogo";
import { pianoEliminazione } from "@/config/sorgenti/variabiliDispositivo";
import {
  cambiaColModulo, conParametro, conValoriDelModulo, descriviEsito, diversoDalModulo, haScritto, parametriSetup,
  valoreDelModulo, valoreDelRegistro,
} from "@/config/sorgenti/setupModulo";
import { useLetturaSetup } from "@/config/sorgenti/useLetturaSetup";
import { useApplicaSetup } from "@/config/sorgenti/useApplicaSetup";
import { useVoceCatalogo } from "@/config/sorgenti/useVoceCatalogo";
import { messaInServizioDisponibile } from "@/config/sorgenti/messaInServizio";
import { MessaInServizioModal } from "@/config/sorgenti/MessaInServizioModal";
import { CampoNumero } from "@/components/CampoNumero";
import { SimboloStato } from "@/config/sorgenti/card/SimboloStato";

/** «Salva subito questo bus» (04-10-2026), dato dalla scheda Protocolli: salva
 *  la bozza delle sorgenti con il bus cambiato. Serve quando una modifica del
 *  bus va insieme a variabili e tipi salvati subito (dal catalogo, eliminare
 *  un dispositivo con le sue variabili): una bozza rimasta indietro, salvata
 *  dopo una rinomina, ha creato al collaudo 127 variabili piatte orfane. */
export const SalvaBusContext = createContext<((bus: BusModbus) => Promise<void>) | null>(null);

/** La domanda all'eliminazione di un dispositivo salvato: con o senza le sue
 *  variabili (richiesta del maintainer, 04-10-2026). Senza contesto (fuori
 *  dalla scheda Protocolli) toglie dalla bozza e basta. */
function useEliminaDispositivo<B extends BusModbus>(bus: B, onChange: (b: B) => void) {
  const { t } = useTranslation();
  const salvaBus = useContext(SalvaBusContext);
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const updateProjectTags = useAppStore((s) => s.updateProjectTags);
  const updateProjectTypes = useAppStore((s) => s.updateProjectTypes);
  const markSaveOk = useAppStore((s) => s.markSaveOk);
  const [unit, setUnit] = useState<number | null>(null);
  const [lavoro, setLavoro] = useState(false);
  const [errore, setErrore] = useState<string | null>(null);
  const project = useAppStore((s) => s.project);
  const piano = unit !== null && project ? pianoEliminazione({ ...project, sources: project.sources ?? [] }, bus, unit) : null;

  const esegui = async (conVariabili: boolean) => {
    if (unit === null) return;
    setLavoro(true);
    setErrore(null);
    try {
      const senza = conDispositivi(bus, dispositiviDi(bus).filter((x) => x.unit_id !== unit));
      // Prima la sorgente (non nomina più le variabili), poi le variabili, poi
      // i tipi (che le variabili nominavano): mai un riferimento appeso.
      if (salvaBus) await salvaBus(senza); else onChange(senza);
      if (conVariabili && piano && piano.variabili.length > 0) {
        await api.updateTags(piano.tags);
        updateProjectTags(piano.tags);
        if (piano.tipi.length > 0) {
          await api.updateTypes(piano.types);
          updateProjectTypes(piano.types);
        }
      }
      markSaveOk();
      setUnit(null);
      navigateToConfig("protocols", bus.id);
    } catch (e) {
      setErrore(e instanceof Error ? e.message : String(e));
    } finally {
      setLavoro(false);
    }
  };

  const modale = unit === null ? null : (
    <div style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,0.6)", display: "flex", alignItems: "center", justifyContent: "center", zIndex: 10000 }}
      onMouseDown={(e) => { if (e.target === e.currentTarget) setUnit(null); }}>
      <div data-testid="elimina-dispositivo-modal" style={{ background: "var(--brand-surface, #1e293b)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 8, padding: 20, width: "min(520px, 94vw)" }}>
        <div style={{ fontSize: 13, fontWeight: 700, color: "var(--brand-text, #e2e8f0)", marginBottom: 8 }}>
          {t("cfg.eliminaDispositivoTitolo", { unit, bus: bus.id })}
        </div>
        {piano && piano.variabili.length > 0 ? (
          <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", lineHeight: 1.5 }}>
            {t("cfg.eliminaDispositivoVariabili", { variabili: piano.variabili.join(", ") })}
            {piano.tipi.length > 0 && <> {t("cfg.eliminaDispositivoTipi", { tipi: piano.tipi.join(", ") })}</>}
            <div style={{ marginTop: 6 }}>{t("cfg.eliminaDispositivoTenere")}</div>
          </div>
        ) : (
          <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>{t("cfg.eliminaDispositivoSenzaVariabili")}</div>
        )}
        {errore && <div style={{ fontSize: 12, color: "var(--brand-danger-soft, #f87171)", marginTop: 8 }}>{errore}</div>}
        <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 16, flexWrap: "wrap" }}>
          <button style={S.btn("ghost")} onClick={() => setUnit(null)} disabled={lavoro}>{t("common.cancel")}</button>
          <button style={S.btn("ghost")} onClick={() => void esegui(false)} disabled={lavoro} data-testid="elimina-solo-dispositivo">
            {t("cfg.eliminaSoloDispositivo")}
          </button>
          {piano && piano.variabili.length > 0 && (
            <button style={S.btn("danger")} onClick={() => void esegui(true)} disabled={lavoro} data-testid="elimina-con-variabili">
              {t("cfg.eliminaConVariabili")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
  return { chiedi: (u: number) => { setErrore(null); setUnit(u); }, modale };
}

const ETICHETTA = { fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 3 } as const;

/** Il pallino di stato di un bus o di un dispositivo. A riposo è una luna
 *  (18-12-2026): il grigio è quello di «non attivo», la forma no. */
export function PallinoStato({ stato, testid }: { stato: StatoCollegamento | undefined; testid?: string }) {
  const { t } = useTranslation();
  const c = coloreStato(stato);
  const motivo = motivoStato(stato);
  const testo = t(`cfg.modbusStato.${c}`) + (motivo ? ` — ${motivo}` : "");
  if (c === "riposo") {
    return (
      <span data-testid={testid} data-stato={c} title={testo} aria-label={testo}
        style={{ display: "inline-flex", alignItems: "center", flexShrink: 0 }}>
        <SimboloStato colore={c} />
      </span>
    );
  }
  return (
    <span
      data-testid={testid}
      data-stato={c}
      title={testo}
      aria-label={testo}
      style={{ display: "inline-block", width: 8, height: 8, borderRadius: 4, background: COLORI_STATO[c], flexShrink: 0 }}
    />
  );
}

/** L'elenco dei dispositivi nella card del bus: si apre un dispositivo
 *  dall'albero o da qui. */
export function ElencoDispositiviModbus<B extends BusModbus>({ bus, onChange }: { bus: B; onChange: (b: B) => void }) {
  const { t, i18n } = useTranslation();
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const stato = useStatoSorgenti()[bus.id];
  const elencoCatalogo = useElencoCatalogo();
  const [catalogo, setCatalogo] = useState(false);
  const addCatalogImport = useAppStore((s) => s.addCatalogImport);
  const dispositivi = dispositiviDi(bus);
  const elimina = useEliminaDispositivo(bus, onChange);
  // Dal catalogo (05-12-2026, piano 2026-12-05-valori-live-dei-dispositivi,
  // fase 3): il dispositivo va nella **bozza** del bus, con tutte le righe dei
  // gruppi scelti e i loro valori dal vivo; tipo e variabile aspettano il Save
  // nello store, che li crea con le sole righe rimaste, insieme al bus e
  // nell'ordine (tipo, variabile, bus). Fino al 04-12-2026 i tre si salvavano
  // subito: il dispositivo in bozza con la variabile già salvata, e una
  // rinomina nel mezzo, avevano creato 127 variabili orfane (collaudo
  // 04-10-2026). Ora nessuno dei tre esiste prima del Save.
  const daCatalogoConfermato = async (r: DaCatalogo) => {
    // Le impostazioni che il modello vuole sul bus (una chiavetta Solarman):
    // `daCatalogo` le dà solo se il bus non ha dispositivi da rompere.
    const base = r.bus && bus.kind === "modbus_tcp" ? ({ ...bus, ...r.bus } as B) : bus;
    onChange(conDispositivi(base, [...dispositivi, r.dispositivo]));
    addCatalogImport(catalogImportOf(r));
    navigateToConfig("protocols", focusDispositivo(bus.id, r.dispositivo.unit_id));
  };
  const aggiungi = () => {
    const d = nuovoDispositivo(bus);
    onChange(conDispositivi(bus, [...dispositivi, d]));
    navigateToConfig("protocols", focusDispositivo(bus.id, d.unit_id));
  };
  // Un dispositivo che c'è nel progetto salvato: la domanda sulle variabili.
  // Uno solo nella bozza: via dalla bozza, non ha niente di salvato.
  const busSalvato = useAppStore((s) => s.project?.sources?.find((x) => x.id === bus.id));
  const salvati = new Set(busSalvato && eBusModbus(busSalvato) ? dispositiviDi(busSalvato).map((x) => x.unit_id) : []);
  const togli = (unit: number) => {
    if (salvati.has(unit)) elimina.chiedi(unit);
    else onChange(conDispositivi(bus, dispositivi.filter((d) => d.unit_id !== unit)));
  };
  return (
    <>
      <div style={{ marginBottom: 6, fontSize: 12, color: "var(--brand-text-subtle, #64748b)", fontWeight: 600, letterSpacing: 0.5 }}>
        {t("cfg.modbusDispositivi")}
      </div>
      {dispositivi.length === 0 && (
        <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)", marginBottom: 8 }}>{t("cfg.modbusNessunDispositivo")}</div>
      )}
      {dispositivi.length > 0 && (
        <table style={{ ...S.table, marginBottom: 8 }}>
          <thead>
            <tr>
              <th style={S.th}></th>
              <th style={S.th}></th>
              <th style={S.th}>{t("cfg.unitId")}</th>
              <th style={S.th}>{t("cfg.modbusNome")}</th>
              <th style={S.th}>{t("cfg.modbusModelloCol")}</th>
              <th style={S.th}>{t("cfg.modbusMappature")}</th>
              <th style={S.th}></th>
            </tr>
          </thead>
          <tbody>
            {dispositivi.map((d) => (
              <tr key={d.unit_id} data-testid={`modbus-dev-row-${bus.id}-${d.unit_id}`}>
                <td style={S.td}><PallinoStato stato={statoDispositivo(stato, d.unit_id)} /></td>
                <td style={S.td}>{voceDelModello(elencoCatalogo, d.modello) && <IconaCatalogo voce={voceDelModello(elencoCatalogo, d.modello)!} lato={28} />}</td>
                <td style={S.td}>{d.unit_id}</td>
                <td style={S.td}>{d.nome || "—"}</td>
                <td style={{ ...S.td, color: "var(--brand-text-subtle, #94a3b8)" }}
                  title={voceDelModello(elencoCatalogo, d.modello)?.descrizione?.[i18n.language?.startsWith("en") ? "en" : "it"]}>
                  {voceDelModello(elencoCatalogo, d.modello)
                    ? `${voceDelModello(elencoCatalogo, d.modello)!.marca} ${voceDelModello(elencoCatalogo, d.modello)!.modello}`
                    : (d.modello ?? "—")}
                </td>
                <td style={S.td}>{d.registers.length}</td>
                <td style={{ ...S.td, textAlign: "right", whiteSpace: "nowrap" }}>
                  <button style={S.btn("ghost")} onClick={() => navigateToConfig("protocols", focusDispositivo(bus.id, d.unit_id))}>
                    {t("cfg.modbusApri")}
                  </button>{" "}
                  <button style={S.btn("danger")} onClick={() => togli(d.unit_id)}>{t("cfgUi.delete")}</button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <div style={{ display: "flex", gap: 8 }}>
        <button style={S.btn("ghost")} onClick={aggiungi} data-testid={`modbus-dev-add-${bus.id}`}>
          {t("cfg.modbusAggiungiDispositivo")}
        </button>
        <button style={S.btn("ghost")} onClick={() => setCatalogo(true)} data-testid={`modbus-dev-catalog-${bus.id}`}>
          {t("cfg.modbusDalCatalogo")}
        </button>
      </div>
      {catalogo && <CatalogoDispositiviModal bus={bus} onConferma={daCatalogoConfermato} onClose={() => setCatalogo(false)} />}
      {elimina.modale}
    </>
  );
}

/** La card di un dispositivo del bus. */
export function DispositivoModbusCard<B extends BusModbus>({ bus, unit, onChange, onCreateTag }: {
  bus: B;
  unit: number;
  onChange: (b: B) => void;
  onCreateTag: (tag: TagDef) => void;
}) {
  const { t } = useTranslation();
  const navigateToConfig = useAppStore((s) => s.navigateToConfig);
  const stato = useStatoSorgenti()[bus.id];
  const modello = dispositiviDi(bus).find((x) => x.unit_id === unit)?.modello;
  const voceCatalogo = voceDelModello(useElencoCatalogo(), modello);
  // The full entry (registers, `modbus` block): for the module configuration.
  const voce = useVoceCatalogo(modello);
  const [quickCreate, setQuickCreate] = useState<{ rowIdx: number; prefill: string } | null>(null);
  // Il dispositivo c'è nel progetto salvato? Se no, è appena aggiunto: il
  // pulsante dice «Annulla» invece di «Elimina» (richiesta del maintainer,
  // 04-10-2026: dopo «+ Aggiungi dispositivo» non c'era modo di tornare
  // indietro). L'effetto è lo stesso: esce dalla bozza, e finché non si salva
  // niente è definitivo.
  const salvato = useAppStore((s) => {
    const b = s.project?.sources?.find((x) => x.id === bus.id);
    return !!b && eBusModbus(b) && dispositiviDi(b).some((x) => x.unit_id === unit);
  });
  const elimina = useEliminaDispositivo(bus, onChange);
  const dispositivi = dispositiviDi(bus);
  const d = dispositivi.find((x) => x.unit_id === unit);
  // The commissioning window (17-12-2026): only an Admin writes address,
  // baud and parity into a real module; the runtime checks it too.
  const admin = useAppStore((s) => s.authRole === "Admin");
  const [messaInServizio, setMessaInServizio] = useState(false);
  // The values of the rows, read live before the tags exist (05-12-2026).
  // Paused while the commissioning window holds the line.
  const project = useAppStore((s) => s.project);
  const live = useTestRead(bus, d, project, messaInServizio);
  // From the catalogue, not yet saved: type and variable wait for the Save.
  const waiting = useAppStore((s) => (d ? s.catalogImports.find((i) => d.registers.some((r) => r.tag.startsWith(`${i.tag.id}.`))) : undefined));
  if (!d) return null;

  const togli = () => {
    if (salvato) { elimina.chiedi(unit); return; }
    onChange(conDispositivi(bus, dispositivi.filter((x) => x.unit_id !== unit)));
    navigateToConfig("protocols", bus.id);
  };

  const cambia = (patch: Partial<DispositivoModbus>) => {
    const nuovo = { ...d, ...patch };
    onChange(conDispositivi(bus, dispositivi.map((x) => (x.unit_id === unit ? nuovo : x))));
    // L'unit id è anche l'id nell'albero: il focus lo segue, o la card sparirebbe.
    if (patch.unit_id !== undefined && patch.unit_id !== unit) navigateToConfig("protocols", focusDispositivo(bus.id, patch.unit_id));
  };
  const setRegister = (idx: number, patch: Partial<RegisterMapping>) =>
    cambia({ registers: d.registers.map((r, i) => (i === idx ? { ...r, ...patch } : r)) });
  const removeRegister = (idx: number) => cambia({ registers: d.registers.filter((_, i) => i !== idx) });
  const unitDoppio = (u: number) => dispositivi.some((x) => x.unit_id === u && x !== d);
  const numeroOVuoto = (v: string) => (v.trim() === "" ? undefined : Number(v));

  return (
    <div style={S.card} data-testid={`modbus-dev-card-${bus.id}-${unit}`}>
      <div style={S.cardHead}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <PallinoStato stato={statoDispositivo(stato, unit)} testid={`modbus-dev-state-${bus.id}-${unit}`} />
          {voceCatalogo && <IconaCatalogo voce={voceCatalogo} lato={32} />}
          <span style={{ fontSize: 11, color: "var(--brand-warning, #f59e0b)", fontWeight: 700, letterSpacing: 1 }}>
            {bus.kind === "modbus_rtu" ? "MODBUS RTU" : "MODBUS TCP"}
          </span>
          <button style={{ ...S.btn("ghost"), padding: "0 6px" }} onClick={() => navigateToConfig("protocols", bus.id)} title={t("cfg.modbusAlBus")}>
            {bus.id}
          </button>
          <span style={{ color: "var(--brand-text-subtle, #64748b)" }}>›</span>
          <span style={{ fontWeight: 600, color: "var(--brand-text, #e2e8f0)" }}>{etichettaDispositivo(d)}</span>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          {admin && bus.kind === "modbus_rtu" && messaInServizioDisponibile(voce, bus) && (
            <button style={S.btn("ghost")} onClick={() => setMessaInServizio(true)} data-testid={`modbus-dev-commission-${bus.id}-${unit}`}
              title={t("messaInServizio.pulsanteHint")}>
              {t("messaInServizio.pulsante")}
            </button>
          )}
          <button style={S.btn(salvato ? "danger" : "ghost")} onClick={togli} data-testid={`modbus-dev-remove-${bus.id}-${unit}`}
            title={t(salvato ? "cfg.modbusEliminaHint" : "cfg.modbusAnnullaHint")}>
            {t(salvato ? "cfgUi.delete" : "common.cancel")}
          </button>
        </div>
      </div>
      <div style={{ padding: "14px 16px" }}>
        <div style={{ marginBottom: 16, display: "grid", gridTemplateColumns: "90px 1fr 160px 140px 140px", gap: 12 }}>
          <div>
            <label style={ETICHETTA}>{t("cfg.unitId")}</label>
            <CampoNumero style={S.input} min={0} max={255} value={d.unit_id}
              onTesto={(e) => {
                const u = Number(e);
                if (Number.isInteger(u) && u >= 0 && u <= 255 && !unitDoppio(u)) cambia({ unit_id: u });
              }} />
          </div>
          <div>
            <label style={ETICHETTA}>{t("cfg.modbusNome")}</label>
            <input style={S.input} value={d.nome ?? ""} spellCheck={false}
              onChange={(e) => cambia({ nome: e.target.value || undefined })} />
          </div>
          <CampoOrdineModbus value={d.ordine} onChange={(o) => cambia({ ordine: o === "abcd" ? undefined : o })} />
          <div>
            <label style={ETICHETTA}>{t("cfg.pollInterval")}</label>
            <CampoNumero style={S.input} min={10} value={d.poll_interval_ms ?? ""}
              placeholder={String(bus.poll_interval_ms)} title={t("cfg.modbusPollDelBus")}
              onTesto={(e) => cambia({ poll_interval_ms: numeroOVuoto(e) })} />
          </div>
          <div>
            <label style={ETICHETTA}>{t("cfg.modbusTimeout")}</label>
            <CampoNumero style={S.input} min={10} value={d.timeout_ms ?? ""}
              placeholder={String(TIMEOUT_MODBUS_MS)}
              onTesto={(e) => cambia({ timeout_ms: numeroOVuoto(e) })} />
          </div>
        </div>
        {d.modello && (
          <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #94a3b8)", marginBottom: 12 }} data-testid="modello-dispositivo">
            {t("cfg.modbusModello", { modello: voceCatalogo ? `${voceCatalogo.marca} ${voceCatalogo.modello} (${d.modello})` : d.modello })}
          </div>
        )}

        {voce && (
          <SetupModulo voce={voce} bus={bus} dispositivo={d} setup={d.setup}
            onChange={(setup) => cambia({ setup: setup.length ? setup : undefined })} />
        )}

        {waiting && (
          <div data-testid="catalog-import-waiting" style={{ fontSize: 12, margin: "4px 0 8px", padding: "6px 8px", borderRadius: 4,
            border: "1px solid var(--brand-warning, #f59e0b)", color: "var(--brand-text, #e2e8f0)" }}>
            {t("cfg.catalogImportWaiting", { tag: waiting.tag.id })}
          </div>
        )}
        <TabellaRegistriModbus registri={d.registers} setRegister={setRegister} removeRegister={removeRegister}
          onQuickCreate={(rowIdx, prefill) => setQuickCreate({ rowIdx, prefill })} live={live} />

        <button style={S.btn("ghost")} onClick={() => cambia({ registers: [...d.registers, emptyRegister()] })}>
          {t("cfgUi.addRegister")}
        </button>
      </div>
      {elimina.modale}
      {messaInServizio && voce && bus.kind === "modbus_rtu" && (
        <MessaInServizioModal bus={bus} dispositivo={d} voce={voce} onClose={() => setMessaInServizio(false)} />
      )}
      {quickCreate !== null && (
        <QuickCreateTagModal
          initialId={quickCreate.prefill}
          tipoSuggerito={(() => {
            const r = d.registers[quickCreate.rowIdx];
            return tipoSuggeritoModbus(r?.area, r);
          })()}
          onConfirm={(tag) => {
            onCreateTag(tag);
            setRegister(quickCreate.rowIdx, { tag: tag.id });
          }}
          onClose={() => setQuickCreate(null)}
        />
      )}
    </div>
  );
}

/** «Configurazione del modulo» (configuratore, 25-10-2026): per i parametri di
 *  configurazione del modello nel catalogo, il valore che il progetto vuole.
 *  Il runtime, a ogni sessione, legge e scrive solo le differenze. «Non
 *  gestito» lascia il modulo com'è. Si vede solo per un dispositivo nato dal
 *  catalogo, ed esce se il modello non ha parametri da fissare.
 *  Since 17-12-2026 it also reads the module once on open (and on «Rileggi»):
 *  the module value shows beside each control, marked where it differs from
 *  the project value; «Usa i valori del modulo» changes only the draft.
 *  «Applica ora» (17-12-2026, Admin only) writes the setup of the draft to
 *  the module now and shows the outcome under each parameter. */
function SetupModulo({ voce, bus, dispositivo, setup, onChange }: {
  voce: VoceCatalogo;
  bus: unknown;
  dispositivo: DispositivoModbus;
  setup: ParametroSetup[] | undefined;
  onChange: (s: ParametroSetup[]) => void;
}) {
  const { t, i18n } = useTranslation();
  const lingua: "it" | "en" = i18n.language?.startsWith("en") ? "en" : "it";
  const parametri = parametriSetup(voce);
  const lettura = useLetturaSetup(bus, dispositivo, parametri);
  // Only an Admin writes to a real module; the runtime checks it too.
  const admin = useAppStore((s) => s.authRole === "Admin");
  const ritardato = !!voce.modbus?.setup_ritardato;
  // After a write the module is read again, so the ≠ marks follow. Not on a
  // module with a delayed save: its read area may still show the old value.
  const applica = useApplicaSetup(bus, dispositivo, setup, ritardato ? undefined : lettura.rileggi);
  if (parametri.length === 0) return null;
  const valoreDi = (nome: string) => setup?.find((p) => p.nome === nome)?.valore;
  const letti = lettura.letti;
  const usaModulo = !!letti && cambiaColModulo(setup, voce, parametri, letti);
  const conTesto = (r: (typeof parametri)[number], grezzo: number | undefined) => {
    const v = valoreDelRegistro(r, grezzo);
    return v === undefined ? "?" : r.valori?.[String(v)] ? `${v} — ${r.valori[String(v)][lingua]}` : String(v);
  };
  const COLORE_ESITO = {
    ok: "var(--hmi-success-text, #34d399)",
    neutro: "var(--brand-text-subtle, #94a3b8)",
    errore: "var(--brand-danger-soft, #f87171)",
  } as const;
  return (
    <div style={{ marginBottom: 16 }} data-testid="setup-modulo">
      <div style={{ display: "flex", alignItems: "center", gap: 10, marginBottom: 4 }}>
        <span style={{ fontSize: 12, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)" }}>{t("cfg.modbusSetupTitolo")}</span>
        <button data-testid="setup-rileggi" style={{ ...S.btn("ghost"), padding: "2px 8px", fontSize: 11 }}
          title={t("cfg.modbusSetupRileggiHint")} disabled={lettura.inCorso} onClick={lettura.rileggi}>
          {t("cfg.modbusSetupRileggi")}
        </button>
        {usaModulo && (
          <button data-testid="setup-usa-modulo" style={{ ...S.btn("ghost"), padding: "2px 8px", fontSize: 11 }}
            title={t("cfg.modbusSetupUsaModuloHint")}
            onClick={() => onChange(conValoriDelModulo(setup, voce, parametri, letti ?? []))}>
            {t("cfg.modbusSetupUsaModulo")}
          </button>
        )}
        {admin && (
          <button data-testid="setup-applica" style={{ ...S.btn("primary"), padding: "2px 8px", fontSize: 11 }}
            title={t(setup?.length ? "cfg.modbusSetupApplicaHint" : "cfg.modbusSetupApplicaVuoto")}
            disabled={!setup?.length || applica.inCorso || lettura.inCorso} onClick={applica.applica}>
            {t("cfg.modbusSetupApplica")}
          </button>
        )}
        {applica.inCorso && (
          <span data-testid="setup-applicando" style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)" }}>
            {t("cfg.modbusSetupApplicando")}
          </span>
        )}
        {!applica.inCorso && applica.errore && (
          <span data-testid="setup-applica-errore" style={{ fontSize: 11, color: COLORE_ESITO.errore }}>
            {t("cfg.modbusSetupNonApplicato", { errore: applica.errore })}
          </span>
        )}
        {lettura.inCorso && (
          <span data-testid="setup-lettura" style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)" }}>
            {t("cfg.modbusSetupLettura")}
          </span>
        )}
        {!lettura.inCorso && lettura.errore && (
          <span data-testid="setup-lettura-errore" style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)" }}>
            {t("cfg.modbusSetupNonLetto", { errore: lettura.errore })}
          </span>
        )}
      </div>
      <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", marginBottom: 8, lineHeight: 1.5 }}>{t("cfg.modbusSetupSpiega")}</div>
      {ritardato && haScritto(applica.esiti) && (
        <div data-testid="setup-ritardato-avviso" style={{ fontSize: 12, margin: "0 0 8px", padding: "6px 8px", borderRadius: 4,
          border: "1px solid var(--brand-warning, #f59e0b)", color: "var(--brand-text, #e2e8f0)" }}>
          {t("cfg.modbusSetupRitardato")}
        </div>
      )}
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))", gap: 8 }}>
        {parametri.map((r, i) => {
          const v = valoreDi(r.nome);
          const risultato = letti?.[i];
          const modulo = valoreDelModulo(risultato);
          const diverso = diversoDalModulo(v, modulo);
          const esito = applica.esiti?.find((e) => e.nome === r.nome);
          const descritto = esito && descriviEsito(esito);
          return (
            <label key={r.nome} style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }} title={r.descrizione?.[lingua]}>
              {r.nome}
              {r.valori ? (
                <select style={{ ...S.input, marginTop: 3 }} value={v === undefined ? "" : String(v)} data-testid={`setup-${r.nome}`}
                  onChange={(e) => onChange(conParametro(setup, voce, r, e.target.value === "" ? undefined : Number(e.target.value)))}>
                  <option value="">{t("cfg.modbusSetupNonGestito")}</option>
                  {Object.entries(r.valori).map(([k, testo]) => <option key={k} value={k}>{k} — {testo[lingua]}</option>)}
                </select>
              ) : (
                <CampoNumero style={{ ...S.input, marginTop: 3 }} value={v ?? ""} placeholder={t("cfg.modbusSetupNonGestito")}
                  data-testid={`setup-${r.nome}`}
                  onTesto={(e) => onChange(conParametro(setup, voce, r, e.trim() === "" ? undefined : Number(e)))} />
              )}
              {risultato && (
                <span data-testid={`setup-modulo-${r.nome}`} title={risultato.error}
                  style={{ display: "block", marginTop: 2, color: diverso ? "var(--brand-warning, #f59e0b)" : "var(--brand-text-subtle, #94a3b8)" }}>
                  {modulo === undefined
                    ? t("cfg.modbusSetupModuloNonLetto")
                    : t("cfg.modbusSetupModulo", { valore: r.valori?.[String(modulo)] ? `${modulo} — ${r.valori[String(modulo)][lingua]}` : String(modulo) })}
                  {diverso && (
                    <span data-testid={`setup-diverso-${r.nome}`} title={t("cfg.modbusSetupDiverso")} style={{ marginLeft: 6, fontWeight: 700 }}>≠</span>
                  )}
                </span>
              )}
              {esito && descritto && (
                <span data-testid={`setup-esito-${r.nome}`} title={esito.outcome === "refused" ? esito.error : undefined}
                  style={{ display: "block", marginTop: 2, color: COLORE_ESITO[descritto.tono] }}>
                  {t(descritto.chiave, { da: conTesto(r, descritto.da), a: conTesto(r, descritto.a) })}
                </span>
              )}
            </label>
          );
        })}
      </div>
    </div>
  );
}
