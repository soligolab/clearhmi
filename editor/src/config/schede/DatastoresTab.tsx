import { CampoPassword } from "@/components/CampoPassword";
import React, { useEffect, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { api } from "@/api/client";
import type { DatastoreBackendConfig, DatastoreConfig, DatastoreStats } from "@/types";
import { useAppStore } from "@/store";
import { eModificato, useFocus, usePubblicaElenco } from "@/config/fogliaConfig";
import { TRANS_COMP, SaveBar } from "@/config/comuni";
import { RitenzioneAutomatica } from "./RitenzioneAutomatica";
import { CampoNumero } from "@/components/CampoNumero";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import { Icona } from "@/components/Icona";
import { FONT_IDE_MONO } from "@/ui/fontIde";

// ── DATASTORES tab ────────────────────────────────────────────────────────────

function newSqliteConfig(): DatastoreBackendConfig {
  return { kind: "sqlite", path: "history/historian.db" };
}
function newPostgresConfig(): DatastoreBackendConfig {
  return { kind: "postgres", host: "localhost", port: 5432, database: "sws", username: "sws", password: "", ssl_mode: "disable", schema: "public" };
}
function newOdbcConfig(): DatastoreBackendConfig {
  return { kind: "odbc", dsn: "", connection_string: "", table: "sws_samples", col_tag: "tag_id", col_value: "value", col_ts: "ts_ms" };
}

export function DatastoresTab() {
  const { t } = useTranslation();
  const project = useAppStore((s) => s.project);
  const remoteConnected = useAppStore((s) => s.remoteConnected);
  const [datastores, setDatastores] = useState<DatastoreConfig[]>(project?.datastores ?? []);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [statusMap, setStatusMap] = useState<Record<string, { ok: boolean; msg: string }>>({});
  const [statsMap, setStatsMap]   = useState<Record<string, DatastoreStats | null>>({});
  // The orphan tag whose «Assign to a tag…» is open, and the tag chosen for it.
  const [assigning, setAssigning] = useState<{ ds: string; from: string; to: string } | null>(null);

  // Keep local copy in sync when project reloads.
  useEffect(() => {
    setDatastores(project?.datastores ?? []);
    setDirty(false);
  }, [project]);

  const update = (ds: DatastoreConfig[]) => { setDatastores(ds); setDirty(true); };

  // Il secondo livello dell'albero ⚙ (24-09-2026): una foglia per datastore.
  // Con uno scelto si vede solo la sua scheda; dal primo livello, tutti.
  usePubblicaElenco("datastores", datastores.map((d) => ({ id: d.id, etichetta: d.label || d.id, modificato: eModificato(project?.datastores, d) })));
  const focus = useFocus("datastores", datastores.map((d) => d.id));
  const setConfigFocus = useAppStore((s) => s.setConfigFocus);

  const addDatastore = () => {
    const id = `ds_${Date.now()}`;
    update([...datastores, { id, label: "Nuovo datastore", backend: newSqliteConfig(), retention_rows: undefined, retention_days: undefined }]);
    // Con un datastore scelto, il nuovo prende il suo posto (altrimenti
    // resterebbe invisibile).
    if (focus !== null) setConfigFocus(id);
  };

  const removeDatastore = (id: string) => update(datastores.filter((d) => d.id !== id));

  const setBackendKind = (id: string, kind: "sqlite" | "postgres" | "odbc") => {
    update(datastores.map((d) =>
      d.id === id ? { ...d, backend: kind === "sqlite" ? newSqliteConfig() : kind === "postgres" ? newPostgresConfig() : newOdbcConfig() } : d
    ));
  };

  const patchDs = (id: string, patch: Partial<DatastoreConfig>) => {
    // L'id si cambia scrivendolo qui: il focus lo segue.
    if (patch.id !== undefined && id === focus) setConfigFocus(patch.id);
    update(datastores.map((d) => d.id === id ? { ...d, ...patch } : d));
  };

  const patchBackend = (id: string, patch: Partial<DatastoreBackendConfig>) =>
    update(datastores.map((d) => d.id === id ? { ...d, backend: { ...d.backend, ...patch } as DatastoreBackendConfig } : d));

  const save = async () => {
    setSaving(true); setSaveError(null);
    try {
      await api.saveDatastores(datastores);
      setDirty(false);
      setSaved(true);
      setTimeout(() => setSaved(false), 2000);
    } catch (e) {
      setSaveError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const testDs = async (id: string) => {
    setStatusMap((m) => ({ ...m, [id]: { ok: false, msg: "Test…" } }));
    try {
      const msg = await api.testDatastore(id);
      setStatusMap((m) => ({ ...m, [id]: { ok: true, msg } }));
    } catch (e) {
      setStatusMap((m) => ({ ...m, [id]: { ok: false, msg: String(e) } }));
    }
  };

  const loadStats = async (id: string) => {
    setStatsMap((m) => ({ ...m, [id]: null }));
    try {
      const stats = await api.datastoreStats(id);
      setStatsMap((m) => ({ ...m, [id]: stats }));
    } catch { /* ignore */ }
  };

  // ── Gestione database ──────────────────────────────────────────────────────
  // `purge` ed `export` esistevano già nel backend e nel client da tempo, senza
  // che nessun pulsante li chiamasse. Qui vengono collegati, insieme ai due
  // nuovi (tag orfani, vacuum). Il backup completo NON si duplica: la tab
  // "Backup" già include `history/`.
  const [mgmtMsg, setMgmtMsg] = useState<Record<string, string>>({});
  const [tagsMap, setTagsMap] = useState<Record<string, { db_tags: string[]; orphan_tags: string[] } | null>>({});
  const [busyMgmt, setBusyMgmt] = useState<Record<string, boolean>>({});

  const withBusy = async (id: string, fn: () => Promise<string>) => {
    setBusyMgmt((m) => ({ ...m, [id]: true }));
    setMgmtMsg((m) => ({ ...m, [id]: "" }));
    try {
      const msg = await fn();
      setMgmtMsg((m) => ({ ...m, [id]: msg }));
    } catch (e: any) {
      setMgmtMsg((m) => ({ ...m, [id]: `✗ ${e?.message ?? String(e)}` }));
    } finally {
      setBusyMgmt((m) => ({ ...m, [id]: false }));
    }
  };

  const doPurge = async (ds: DatastoreConfig) => {
    // Si riusa la retention già configurata per il backend: una pulizia manuale
    // che applicasse regole diverse da quelle automatiche sarebbe una sorpresa.
    const rows = ds.retention_rows, days = ds.retention_days;
    if (!rows && !days) {
      setMgmtMsg((m) => ({ ...m, [ds.id]: t("cfgUi.noRetentionConfiguredSetRows") }));
      return;
    }
    const desc = [rows ? t("cfgUi.righePerTag", { n: rows }) : null, days ? t("cfgUi.giorniN", { n: days }) : null].filter(Boolean).join(" · ");
    if (!(await conferma({ testo: t("cfg.purgeHistoryConfirm", { id: ds.id, desc }), pericolo: true }))) return;
    void withBusy(ds.id, async () => {
      const r = await api.purgeDatastore(ds.id, { retention_rows: rows, retention_days: days });
      await loadStats(ds.id);
      return t("cfgUi.samplesDeleted", { n: r.deleted.toLocaleString() });
    });
  };

  const doExport = (ds: DatastoreConfig) =>
    void withBusy(ds.id, async () => {
      const tags = (await api.listDatastoreTags(ds.id)).db_tags;
      if (tags.length === 0) return t("cfgUi.noDataToExport");
      const data = await api.exportDatastore(ds.id, { tags });
      // CSV: una riga per campione. Formato scelto perché è quello che si apre
      // senza attrezzi, che è il punto di un export manuale.
      const rows = ["tag,timestamp_ms,value,quality"];
      for (const t of data) {
        for (const smp of t.samples) {
          rows.push(`${t.tag_id},${(smp as any).ts_ms ?? ""},${String((smp as any).value ?? "")},${(smp as any).quality ?? ""}`);
        }
      }
      const blob = new Blob([rows.join("\n")], { type: "text/csv;charset=utf-8" });
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = `${ds.id}-history.csv`;
      a.click();
      URL.revokeObjectURL(a.href);
      return t("cfgUi.samplesExported", { samples: rows.length - 1, tags: data.length });
    });

  const loadTags = (ds: DatastoreConfig) =>
    void withBusy(ds.id, async () => {
      const r = await api.listDatastoreTags(ds.id);
      setTagsMap((m) => ({ ...m, [ds.id]: r }));
      return r.orphan_tags.length === 0
        ? t("cfgUi.noOrphanTags", { count: r.db_tags.length })
        : t("cfgUi.tagOrfaniSu", { n: r.orphan_tags.length, tot: r.db_tags.length });
    });

  const doDeleteTag = async (ds: DatastoreConfig, tag: string) => {
    if (!(await conferma({ testo: t("cfg.deleteTagHistoryConfirm", { tag }), pericolo: true }))) return;
    void withBusy(ds.id, async () => {
      const r = await api.deleteTagHistory(ds.id, tag);
      const fresh = await api.listDatastoreTags(ds.id);
      setTagsMap((m) => ({ ...m, [ds.id]: fresh }));
      await loadStats(ds.id);
      return t("cfgUi.tagSamplesDeleted", { tag, n: r.deleted.toLocaleString() });
    });
  };

  /** «Assign to a tag…» on an orphan tag (plan 2026-11-27-cambio-di-nome-del-progetto,
   *  part C): the same entry as «Rinomina ovunque», for a rename done by hand in
   *  the YAML or with git. The project store is not touched: a new `project`
   *  object resets this tab and its unsaved changes. */
  const doAssignTag = async (ds: DatastoreConfig, from: string, to: string) => {
    if (!to) return;
    if (!(await conferma({ testo: t("cfg.assignTagHistoryConfirm", { from, to }) }))) return;
    setAssigning(null);
    void withBusy(ds.id, async () => {
      await api.addTagRename(from, to);
      const fresh = await api.listDatastoreTags(ds.id);
      setTagsMap((m) => ({ ...m, [ds.id]: fresh }));
      await loadStats(ds.id);
      return t("cfgUi.tagHistoryAssigned", { from, to });
    });
  };

  /** Pulizia dello storico gonfiato prima del 26-09-2026: prima i conti, poi
   *  la conferma con i numeri davanti, poi il lavoro (copia di sicurezza,
   *  cancellazione, compattazione). Anche sul dispositivo collegato. */
  const doPulisci = (ds: DatastoreConfig, remoto: boolean) =>
    void withBusy(ds.id, async () => {
      const n = (x: number) => x.toLocaleString();
      const prova = await api.pulisciStorico(ds.id, true, remoto);
      const { non_storicizzati, ripetuti, restanti } = prova.esito;
      if (non_storicizzati + ripetuti === 0) return t("cfg.pulisciNienteDaFare");
      if (!(await conferma({
        testo: t(remoto ? "cfg.pulisciConfermaRemoto" : "cfg.pulisciConferma", {
          non: n(non_storicizzati), rip: n(ripetuti), restano: n(restanti),
        }),
      }))) return t("cfg.pulisciAnnullata");
      const r = await api.pulisciStorico(ds.id, false, remoto);
      if (!remoto) await loadStats(ds.id);
      const mb = (x: number) => (x / 1024 / 1024).toFixed(1);
      return t("cfg.pulisciFatta", {
        tolte: n(r.esito.non_storicizzati + r.esito.ripetuti), restano: n(r.esito.restanti),
        prima: mb(r.bytes_before ?? 0), dopo: mb(r.bytes_after ?? 0), copia: r.copia ?? "",
      });
    });

  const doVacuum = (ds: DatastoreConfig) =>
    void withBusy(ds.id, async () => {
      const r = await api.vacuumDatastore(ds.id);
      await loadStats(ds.id);
      const mb = (n: number) => (n / 1024 / 1024).toFixed(2);
      return r.bytes_freed > 0
        ? t("cfgUi.liberatiMb", { mb: mb(r.bytes_freed), da: mb(r.bytes_before), a: mb(r.bytes_after) })
        : t("cfgUi.noSpaceToReclaim", { mb: mb(r.bytes_after) });
    });

  // ── Download/upload del file database — locale (progetto a cui l'editor è
  // attaccato) o del dispositivo remoto connesso. Le altre azioni sopra
  // (purge/export/tags/vacuum) agiscono già solo sul backend corrente per
  // costruzione (`request()`/`getBaseUrl()`) — qui invece serve poter
  // scegliere esplicitamente, perché "il database del dispositivo" è
  // proprio il caso che ha motivato questa feature.
  const doDownloadDb = (ds: DatastoreConfig, remote: boolean) =>
    void withBusy(ds.id, async () => {
      const res = remote
        ? await api.remoteDownloadDatastoreDb(ds.id)
        : await api.downloadDatastoreDb(ds.id);
      const blob = await res.blob();
      const a = document.createElement("a");
      a.href = URL.createObjectURL(blob);
      a.download = `${ds.id}${remote ? "-remoto" : ""}.db`;
      a.click();
      URL.revokeObjectURL(a.href);
      return t(remote ? "cfgUi.dbScaricatoRemoto" : "cfgUi.dbScaricato", { mb: (blob.size / 1024 / 1024).toFixed(2) });
    });

  const [uploadTarget, setUploadTarget] = useState<{ id: string; remote: boolean } | null>(null);
  const dbFileRef = useRef<HTMLInputElement | null>(null);

  /** La conferma **prima** di scegliere il file, come con `confirm` (F2,
   *  decisione 3). Il selettore si apre dopo una risposta asincrona: regge
   *  perché il clic sul bottone della finestra è un gesto dell'utente, e il
   *  browser lo conta per qualche secondo. */
  const askUploadDb = async (ds: DatastoreConfig, remote: boolean) => {
    if (!(await conferma({
      testo: remote ? t("cfg.uploadDbConfirmRemote", { id: ds.id }) : t("cfg.uploadDbConfirm", { id: ds.id }),
    }))) return;
    setUploadTarget({ id: ds.id, remote });
    dbFileRef.current?.click();
  };

  const doUploadDb = (file: File) => {
    const target = uploadTarget;
    setUploadTarget(null);
    if (!target) return;
    void withBusy(target.id, async () => {
      const r = target.remote
        ? await api.remoteUploadDatastoreDb(target.id, file)
        : await api.uploadDatastoreDb(target.id, file);
      const mb = (n: number) => (n / 1024 / 1024).toFixed(2);
      return t(target.remote ? "cfgUi.caricatiMbRemoto" : "cfgUi.caricatiMb", { mb: mb(r.bytes_written) }) + " " +
        t("cfgUi.previousBackup", { path: r.backup_path });
    });
  };

  const cellStyle: React.CSSProperties = { padding: "4px 8px", borderBottom: "1px solid var(--brand-surface, #1e293b)", verticalAlign: "top" };
  const labelStyle: React.CSSProperties = { fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", display: "block", marginBottom: 2 };
  const inputStyle: React.CSSProperties = { width: "100%", background: "var(--brand-surface, #1e293b)", border: "1px solid var(--brand-surface-2, #334155)", color: "var(--hmi-text, #f1f5f9)", borderRadius: 4, padding: "3px 6px", fontSize: 12 };

  return (
    <div style={{ padding: 16 }}>
      <SaveBar onSave={save} saving={saving} saved={saved} disabled={!dirty}
        section="datastores" dirty={dirty} />
      <RitenzioneAutomatica />
      <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 12 }}>
        <span style={{ fontSize: 13, color: "var(--brand-text-muted, #94a3b8)", flex: 1 }}>
          {t("cfgUi.datastoresIntro")}
        </span>
        <button onClick={addDatastore} style={{ background: "var(--hmi-accent, #0ea5e9)", color: "var(--hmi-on-accent, #0f172a)", border: "none", borderRadius: 4, padding: "4px 10px", cursor: "pointer", fontSize: 12 }}>
          {t("cfgUi.add")}
        </button>
      </div>
      {saveError && <div style={{ color: "var(--brand-danger-soft, #f87171)", fontSize: 12, marginBottom: 8 }}>{saveError}</div>}

      {datastores.length === 0 && (
        <div style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: 13, padding: 24, textAlign: "center" }}>
          {t("cfgUi.noDatastoreConfiguredUseThe")}
        </div>
      )}

      {datastores.map((ds) => {
        if (focus !== null && ds.id !== focus) return null;
        const status = statusMap[ds.id];
        const stats  = statsMap[ds.id];
        return (
          <div key={ds.id} style={{ background: "var(--brand-surface, #1e293b)", borderRadius: 6, padding: 12, marginBottom: 12, border: "1px solid var(--brand-surface-2, #334155)" }}>
            {/* Header row */}
            <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 10 }}>
              <input
                value={ds.label}
                onChange={(e) => patchDs(ds.id, { label: e.target.value })}
                placeholder={t("cfg.labelField")}
                style={{ ...inputStyle, flex: 1, fontWeight: 600, fontSize: 13 }}
              />
              <input
                value={ds.id}
                onChange={(e) => patchDs(ds.id, { id: e.target.value })}
                placeholder="id (slug)"
                style={{ ...inputStyle, width: 140, fontFamily: FONT_IDE_MONO }}
              />
              <select
                value={ds.backend.kind}
                onChange={(e) => setBackendKind(ds.id, e.target.value as "sqlite" | "postgres" | "odbc")}
                style={{ ...inputStyle, width: 110 }}>
                <option value="sqlite">SQLite</option>
                <option value="postgres">PostgreSQL</option>
                {/* Q-nota 2026-08-25: il backend ODBC è uno stub — ogni metodo
                    risponde "not compiled in". Resta selezionabile (l'architettura a
                    backend lo prevede e serve da segnaposto) ma deve dirlo PRIMA,
                    non alla prima scrittura andata a vuoto. */}
                <option value="odbc">{t("cfgUi.odbcNonImplementato")}</option>
              </select>
              <button onClick={() => testDs(ds.id)} style={{ background: "var(--hmi-accent, #0ea5e9)", color: "var(--hmi-on-accent, #0f172a)", border: "none", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>{t("common.test")}</button>
              <button onClick={() => loadStats(ds.id)} style={{ background: "var(--brand-border, #475569)", color: "var(--brand-text, #e2e8f0)", border: "none", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>{t("common.stats")}</button>
              <button onClick={() => removeDatastore(ds.id)} style={{ background: "var(--brand-danger, #ef4444)", color: "var(--brand-on-danger, #fff)", border: "none", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>X</button>
            </div>

            {/* Status + stats row */}
            {status && (
              <div style={{ fontSize: 11, color: status.ok ? "var(--brand-success-soft, #4ade80)" : "var(--brand-danger-soft, #f87171)", marginBottom: 8 }}>
                {status.msg}
              </div>
            )}
            {stats !== undefined && (
              <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 8, display: "flex", gap: 16 }}>
                {stats === null ? t("cfgUi.loadingStats") : (
                  <>
                    <span>{t("cfgUi.campioni")}: {stats.sample_count.toLocaleString()}</span>
                    <span>Tag: {stats.tag_count}</span>
                    {stats.size_bytes != null && <span>{t("cfgUi.dim")}: {(stats.size_bytes / 1024 / 1024).toFixed(1)} MB</span>}
                    <span style={{ color: stats.connected ? "var(--brand-success-soft, #4ade80)" : "var(--brand-danger-soft, #f87171)" }}>{stats.connected ? t("cfgUi.connesso") : stats.error ?? t("cfgUi.disconnesso")}</span>
                  </>
                )}
              </div>
            )}

            {/* ── Gestione database ────────────────────────────────────────
                Purge ed export esistevano nel backend da tempo senza che nessun
                pulsante li chiamasse; tag orfani e recupero spazio sono nuovi.
                Il backup completo non si duplica qui: la tab "Backup" include
                già `history/`. */}
            <div style={{ border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 5, padding: 8, marginBottom: 8 }}>
              <div style={{ fontSize: 11, fontWeight: 600, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 6 }}>
                {t("cfgUi.gestioneDatabase")}
              </div>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
                <button onClick={() => void doPurge(ds)} disabled={busyMgmt[ds.id]}
                  title={t("cfg.purgeNowTitle")}
                  style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                  {t("cfgUi.pulisciOra")}
                </button>
                <button onClick={() => doExport(ds)} disabled={busyMgmt[ds.id]}
                  title={t("cfg.exportHistoryCsvTitle")}
                  style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                  {t("cfgUi.exportCsv2")}
                </button>
                <button onClick={() => loadTags(ds)} disabled={busyMgmt[ds.id]}
                  title={t("cfg.orphanHistoryTagsTitle")}
                  style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                  {t("cfgUi.findOrphanTags")}
                </button>
                <button onClick={() => doPulisci(ds, false)} disabled={busyMgmt[ds.id]} data-testid="clean-history"
                  title={t("cfg.pulisciTitle")}
                  style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                  <Icona emoji="🧹" /> {t("cfg.pulisci")}
                </button>
                <button onClick={() => doVacuum(ds)} disabled={busyMgmt[ds.id]}
                  title={t("cfg.vacuumTitle")}
                  style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                  {t("cfgUi.recuperaSpazio")}
                </button>
                <button onClick={() => doDownloadDb(ds, false)} disabled={busyMgmt[ds.id]}
                  title={t("cfg.downloadDbTitle")}
                  style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                  {t("cfgUi.downloadDatabase")}
                </button>
                <button onClick={() => void askUploadDb(ds, false)} disabled={busyMgmt[ds.id]}
                  title={t("cfg.uploadDbTitle")}
                  style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                  {t("cfgUi.uploadDatabase")}
                </button>
                {remoteConnected && (
                  <>
                    <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("cfgUi.remoteDevice")}</span>
                    <button onClick={() => doDownloadDb(ds, true)} disabled={busyMgmt[ds.id]}
                      title={t("cfg.downloadRemoteDbTitle")}
                      style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                      {t("cfgUi.downloadRemote")}
                    </button>
                    <button onClick={() => doPulisci(ds, true)} disabled={busyMgmt[ds.id]} data-testid="pulisci-storico-remoto"
                      title={t("cfg.pulisciTitleRemoto")}
                      style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                      <Icona emoji="🧹" /> {t("cfg.pulisci")}
                    </button>
                    <button onClick={() => void askUploadDb(ds, true)} disabled={busyMgmt[ds.id]}
                      title={t("cfg.uploadRemoteDbTitle")}
                      style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "3px 8px", cursor: "pointer", fontSize: 11 }}>
                      {t("cfgUi.uploadRemote")}
                    </button>
                  </>
                )}
                {busyMgmt[ds.id] && <span style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)" }}>{t("common.inCorso")}</span>}
              </div>

              {mgmtMsg[ds.id] && (
                <div style={{ fontSize: 11, marginTop: 6, color: mgmtMsg[ds.id].startsWith("✗") ? "var(--brand-danger-soft, #f87171)" : "var(--brand-text-muted, #94a3b8)" }}>
                  {mgmtMsg[ds.id]}
                </div>
              )}

              {tagsMap[ds.id] && tagsMap[ds.id]!.orphan_tags.length > 0 && (
                <div style={{ marginTop: 6 }}>
                  <div style={{ fontSize: 11, color: "var(--brand-warning, #eab308)", marginBottom: 4 }}>
                    {t("cfgUi.orphanTagsTheyHaveHistory")}
                  </div>
                  {tagsMap[ds.id]!.orphan_tags.map((tag) => (
                    <div key={tag} style={{ display: "flex", gap: 6, alignItems: "center", marginBottom: 2 }}>
                      <code style={{ fontSize: 11, color: "var(--brand-text, #e2e8f0)" }}>{tag}</code>
                      <button onClick={() => void doDeleteTag(ds, tag)} disabled={busyMgmt[ds.id]}
                        style={{ background: "var(--brand-danger, #ef4444)", color: "var(--brand-on-danger, #fff)", border: "none", borderRadius: 4, padding: "1px 6px", cursor: "pointer", fontSize: 10 }}>
                        {t("cfgUi.deleteHistory")}
                      </button>
                      {assigning?.ds === ds.id && assigning.from === tag ? (
                        <>
                          <select value={assigning.to} data-testid="assign-tag-select" autoFocus
                            onChange={(e) => setAssigning({ ...assigning, to: e.target.value })}
                            style={{ ...inputStyle, width: "auto", fontSize: 11, padding: "1px 4px" }}>
                            <option value="">{t("cfgUi.assignToTagChoose")}</option>
                            {(project?.tags ?? []).map((x) => x.id).filter((id) => id !== tag).sort().map((id) => (
                              <option key={id} value={id}>{id}</option>
                            ))}
                          </select>
                          <button onClick={() => void doAssignTag(ds, tag, assigning.to)}
                            disabled={busyMgmt[ds.id] || !assigning.to} data-testid="assign-tag-move"
                            style={{ background: "var(--hmi-accent, #0ea5e9)", color: "var(--hmi-on-accent, #0f172a)", border: "none", borderRadius: 4, padding: "1px 6px", cursor: "pointer", fontSize: 10, opacity: assigning.to ? 1 : 0.5 }}>
                            {t("cfgUi.assignToTagMove")}
                          </button>
                          <button onClick={() => setAssigning(null)}
                            style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "1px 6px", cursor: "pointer", fontSize: 10 }}>
                            {t("common.cancel")}
                          </button>
                        </>
                      ) : (
                        <button onClick={() => setAssigning({ ds: ds.id, from: tag, to: "" })} disabled={busyMgmt[ds.id]}
                          data-testid="assign-tag"
                          style={{ background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "1px 6px", cursor: "pointer", fontSize: 10 }}>
                          {t("cfgUi.assignToTag")}
                        </button>
                      )}
                    </div>
                  ))}
                </div>
              )}

              <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", marginTop: 6 }}>
                <Trans i18nKey="cfgUi.dbBackupInTab" components={TRANS_COMP} />
              </div>
            </div>

            {/* Backend-specific fields */}
            {ds.backend.kind === "sqlite" && (
              <div style={cellStyle}>
                <span style={labelStyle}>{t("cfg.filePath")}</span>
                <input value={ds.backend.path} onChange={(e) => patchBackend(ds.id, { path: e.target.value })} style={inputStyle} placeholder="history/historian.db" />
              </div>
            )}

            {ds.backend.kind === "postgres" && (
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                {(["host", "port", "database", "username", "password", "ssl_mode", "schema"] as const).map((field) => (
                  <div key={field} style={cellStyle}>
                    <span style={labelStyle}>{field}</span>
                    {field === "password" ? (
                      <CampoPassword
                        value={String((ds.backend as unknown as Record<string, unknown>)[field] ?? "")}
                        onChange={(e) => patchBackend(ds.id, { [field]: e.target.value })}
                        style={inputStyle}
                      />
                    ) : (
                      <input
                        value={String((ds.backend as unknown as Record<string, unknown>)[field] ?? "")}
                        onChange={(e) => patchBackend(ds.id, { [field]: field === "port" ? Number(e.target.value) : e.target.value })}
                        style={inputStyle}
                      />
                    )}
                  </div>
                ))}
              </div>
            )}

            {ds.backend.kind === "odbc" && (
              <div style={{ fontSize: 11, color: "var(--brand-warning-soft, #fbbf24)",
                            background: "var(--brand-warning-bg, #78350f)",
                            border: "1px solid var(--brand-warning, #f59e0b)",
                            borderRadius: 4, padding: "6px 8px", marginBottom: 8 }}>
                <Trans i18nKey="cfgUi.odbcNotImplemented" components={TRANS_COMP} />
              </div>
            )}
            {ds.backend.kind === "odbc" && (
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                {(["dsn", "connection_string", "table", "col_tag", "col_value", "col_ts"] as const).map((field) => (
                  <div key={field} style={cellStyle}>
                    <span style={labelStyle}>{field}</span>
                    <input
                      value={String((ds.backend as unknown as Record<string, unknown>)[field] ?? "")}
                      onChange={(e) => patchBackend(ds.id, { [field]: e.target.value })}
                      style={inputStyle}
                    />
                  </div>
                ))}
              </div>
            )}

            {/* Retention */}
            <div style={{ display: "flex", gap: 16, marginTop: 8 }}>
              <div>
                <span style={labelStyle}>{t("cfg.maxRowsPerTag")}</span>
                <CampoNumero min={0}
                  value={ds.retention_rows ?? ""}
                  onTesto={(e) => patchDs(ds.id, { retention_rows: e ? Number(e) : undefined })}
                  style={{ ...inputStyle, width: 120 }} placeholder={t("cfg.unlimited")} />
              </div>
              <div>
                <span style={labelStyle}>{t("cfg.retentionDays")}</span>
                <CampoNumero min={0}
                  value={ds.retention_days ?? ""}
                  onTesto={(e) => patchDs(ds.id, { retention_days: e ? Number(e) : undefined })}
                  style={{ ...inputStyle, width: 120 }} placeholder={t("cfg.unlimited")} />
              </div>
            </div>
          </div>
        );
      })}

      <input ref={dbFileRef} type="file" accept=".db,application/octet-stream" style={{ display: "none" }}
        onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) doUploadDb(f); }} />
    </div>
  );
}
