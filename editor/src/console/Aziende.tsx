import { useCallback, useEffect, useState } from "react";
import { CompanyRequires2fa } from "./TwoFactorConsole";
import { useTranslation } from "react-i18next";
import { api, type Azienda, type Marchio, type RisorseConsole } from "@/api/client";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import {
  avviso, campo, coloreStato, errore as stileErrore,
  pulsante, riga, rigaElenco, scheda, TEXT_SCALE, titoletto,
} from "@/ui/base";
import { ElencoEScheda, useNarrow } from "./ElencoEScheda";
import { CampoNumero } from "@/components/CampoNumero";
import { MASCHERA_SERVER } from "@/components/CampoPassword";
import { CampiSmtp, type ValoreSmtp } from "./CampiSmtp";
import { daysLeft, EliminaAzienda } from "./Cestino";

/**
 * Le aziende: approvarle, dar loro un marchio, fissare la versione predefinita.
 *
 * Elenco a sinistra e dettaglio a destra (scelta del maintainer, 06-10-2026):
 * con decine di aziende si confrontano a colpo d'occhio, cosa che una scheda
 * per azienda non permette.
 *
 * **L'azienda implicita si vede ma non si amministra.** Su un'installazione
 * singola ne esiste una sola, creata da sé, e il concetto non deve comparire a
 * chi ha un impianto solo. Qui compare — questa è la console, il posto dove si
 * guarda com'è fatta la macchina — ma segnata come tale e senza il nome
 * modificabile.
 */
/**
 * Lo stato modificabile di un'azienda, prima che venga scritto.
 *
 * Le risorse — spazio e progetti aperti — sono cio che l'azienda ha
 * *concordato*: scriverle per sbaglio passando su un campo e peggio che
 * scriverle tardi.
 */
type Bozza = {
  nome: string;
  stato: string;
  marchio: string;
  versione_predefinita: string;
  /** In GB, l'unita in cui si tratta con un cliente. Vuoto = nessun limite. */
  spazio_gb: string;
  progetti_aperti: string;
  progetti_totali: string;
  panels: string;
  /** La posta dell'azienda (10-11-2026). La password parte dal segnaposto
   *  del server se ce n'e una: lasciarlo vuol dire «tieni quella di prima». */
  smtp: ValoreSmtp;
};

const GB = 1_073_741_824;

/** The same widths for the header and every row: each row is a grid of its
 *  own, and `auto` columns did not line up. */
const COLUMNS = "minmax(0, 1fr) 84px 84px 52px 60px 60px 72px";
/** A narrow window has no room for the brand. */
const COLUMNS_NARROW = "minmax(0, 1fr) 76px 40px 44px 44px 64px";

type Numbers = RisorseConsole["aziende"][number];
type Tab = "general" | "limits" | "mail" | "delete";
const TABS: Tab[] = ["general", "limits", "mail"];

/** Bytes as a short text: «242 KB», «1.3 GB». */
export function shortBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i += 1; }
  return `${v >= 100 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

/** Which tabs hold a change that is not saved. */
function dirtyTabs(b: Bozza, o: Bozza): Set<Tab> {
  const d = new Set<Tab>();
  if (b.nome !== o.nome || b.stato !== o.stato || b.marchio !== o.marchio) d.add("general");
  if (b.versione_predefinita !== o.versione_predefinita || b.spazio_gb !== o.spazio_gb
    || b.progetti_aperti !== o.progetti_aperti || b.progetti_totali !== o.progetti_totali || b.panels !== o.panels) d.add("limits");
  if (JSON.stringify(b.smtp) !== JSON.stringify(o.smtp)) d.add("mail");
  return d;
}

const numberCell: React.CSSProperties = { color: "var(--brand-text-muted, #94a3b8)", textAlign: "right", fontVariantNumeric: "tabular-nums" };

function bozzaDa(a: Azienda): Bozza {
  return {
    nome: a.nome,
    stato: a.stato,
    marchio: a.marchio ?? "",
    versione_predefinita: a.versione_predefinita ?? "",
    spazio_gb: a.max_byte !== null ? String(a.max_byte / GB) : "",
    progetti_aperti: a.max_progetti_aperti !== null ? String(a.max_progetti_aperti) : "",
    progetti_totali: a.max_progetti_totali !== null ? String(a.max_progetti_totali) : "",
    panels: a.max_pannelli != null ? String(a.max_pannelli) : "",
    smtp: {
      host: a.smtp_host ?? "",
      port: a.smtp_porta != null ? String(a.smtp_porta) : "",
      from: a.smtp_da ?? "",
      username: a.smtp_utente ?? "",
      password: a.smtp_password_impostata ? MASCHERA_SERVER : "",
      starttls: a.smtp_starttls ?? true,
    },
  };
}

/** La posta della bozza come la vuole il PATCH: vuoto = `null` (svuota), e
 *  la password solo se e cambiata — il segnaposto non si manda, cosi resta
 *  quella di prima. */
function postaDa(s: ValoreSmtp): Record<string, unknown> {
  const porta = s.port.trim();
  return {
    smtp_host: s.host.trim() || null,
    smtp_porta: porta === "" ? null : Math.round(Number(porta)),
    smtp_da: s.from.trim() || null,
    smtp_utente: s.username.trim() || null,
    smtp_starttls: s.starttls,
    ...(s.password === MASCHERA_SERVER ? {} : { smtp_password: s.password || null }),
  };
}

/** `piattaforma` decide cosa e **modificabile**, non cosa si vede: stato,
 *  marchio, versione e quote le decide la piattaforma, e a chi amministra
 *  un'azienda si mostrano spente. Prima erano modificabili e il salvataggio
 *  rispondeva 403: un comando che non puo riuscire non si offre — segnalato
 *  dal maintainer l'08-10-2026, con il 403 in mano. */
export function Aziende({ piattaforma = true }: { piattaforma?: boolean }) {
  const { t } = useTranslation();
  const [aziende, setAziende] = useState<Azienda[]>([]);
  const [marchi, setMarchi] = useState<Marchio[]>([]);
  const [sceltaId, setSceltaId] = useState<number | null>(null);
  const [nuova, setNuova] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [inCorso, setInCorso] = useState(false);
  // Tutto dietro il «Salva», come il pannello delle persone: un comando che
  // si applica da solo appena lo tocchi, senza conferma ne riscontro, sembra
  // non essere avvenuto. Era l'ultima pagina della console a fare altrimenti
  // — segnalato dal maintainer l'08-10-2026, che il pulsante lo cercava.
  const [bozza, setBozza] = useState<Bozza | null>(null);
  const [salvando, setSalvando] = useState(false);
  // The numbers of each company (users, projects, panels, space), from the
  // same measure as the Resources page. `null` = not arrived yet: the table
  // shows «…», never a false «0».
  const [numbers, setNumbers] = useState<Map<number, Numbers> | null>(null);
  const [tab, setTab] = useState<Tab>("general");
  // Narrow window: the form shows only after a tap on a row.
  const [open, setOpen] = useState(false);
  const [saved, setSaved] = useState(false);
  const narrow = useNarrow();

  const ricarica = useCallback(async () => {
    try {
      const v = await api.amministrazioneAziende();
      setAziende(v);
      setSceltaId((attuale) => attuale ?? v[0]?.id ?? null);
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
    try {
      const r = await api.amministrazioneRisorse();
      setNumbers(new Map(r.aziende.map((a) => [a.id, a])));
    } catch {
      // The table stays without numbers: the page works all the same.
    }
  }, []);

  useEffect(() => {
    void ricarica();
    api.amministrazioneMarchi().then(setMarchi).catch(() => setMarchi([]));
  }, [ricarica]);

  const scelta = aziende.find((a) => a.id === sceltaId) ?? null;
  // La prova della posta dell'azienda (10-11-2026): usa quella salvata, quindi
  // si accende solo con la scheda salvata e una posta che c'e.
  const [provaA, setProvaA] = useState("");
  const [esitoProva, setEsitoProva] = useState<string | null>(null);

  const crea = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!nuova.trim() || inCorso) return;
    setErr(null);
    setInCorso(true);
    try {
      const a = await api.amministrazioneCreaAzienda(nuova.trim());
      setNuova("");
      await ricarica();
      setSceltaId(a.id);
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setInCorso(false);
    }
  };

  // La bozza segue la selezione, e si rigenera quando l'elenco viene riletto
  // dal server dopo un salvataggio riuscito.
  useEffect(() => {
    setBozza(scelta ? bozzaDa(scelta) : null);
    setEsitoProva(null);
  }, [scelta]);

  // The «Delete» tab: only the platform deletes a company (maintainer,
  // 11-12-2026), and the implicit company is the root of the projects.
  const canDelete = piattaforma && !!scelta && !scelta.implicita;
  const tabs: Tab[] = canDelete ? [...TABS, "delete"] : TABS;
  useEffect(() => {
    if (tab === "delete" && !canDelete) setTab("general");
  }, [tab, canDelete]);

  const originale = scelta ? bozzaDa(scelta) : null;
  const sporca =
    !!bozza && !!originale && JSON.stringify(bozza) !== JSON.stringify(originale);

  const provaPossibile = !!scelta?.smtp_host && !sporca && provaA.includes("@");

  const prova = async () => {
    if (!scelta || !provaPossibile) return;
    setErr(null);
    setEsitoProva(null);
    try {
      await api.amministrazioneProvaSmtpAzienda(scelta.id, provaA);
      setEsitoProva(t("console.posta.inviata", { a: provaA }));
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  /** Cambiare azienda con modifiche non salvate le butterebbe via in silenzio. */
  const scegli = async (id: number) => {
    if (id === sceltaId) { setOpen(true); return; }
    if (sporca && !(await conferma({ testo: t("console.aziende.abbandona"), pericolo: true, si: t("unsaved.discard") }))) return;
    setSceltaId(id);
    setOpen(true);
    setSaved(false);
  };

  // Campo assente = non toccare, `null` = svuota. La distinzione vive nel
  // corpo JSON e la regge `doppia_opzione` nel Rust: qui si manda tutto
  // quello che il pannello mostra, perche e tutto quello che si e potuto
  // cambiare.
  const salva = async () => {
    if (!scelta || !bozza || salvando) return;
    setErr(null);
    setSaved(false);
    setSalvando(true);
    try {
      const gb = bozza.spazio_gb.trim();
      const pa = bozza.progetti_aperti.trim();
      const pt = bozza.progetti_totali.trim();
      const panels = bozza.panels.trim();
      // Chi amministra un'azienda manda solo cio che puo cambiare: mandare
      // anche il resto, pur senza averlo toccato, prenderebbe un 403 — il
      // server guarda i campi presenti, non quelli cambiati.
      await api.amministrazioneModificaAzienda(scelta.id, {
        ...(scelta.implicita ? {} : { nome: bozza.nome }),
        ...(piattaforma
          ? {
              stato: bozza.stato,
              marchio: bozza.marchio || null,
              versione_predefinita: bozza.versione_predefinita || null,
              max_byte: gb === "" ? null : Math.round(Number(gb) * GB),
              max_progetti_aperti: pa === "" ? null : Math.round(Number(pa)),
              max_progetti_totali: pt === "" ? null : Math.round(Number(pt)),
              max_pannelli: panels === "" ? null : Math.round(Number(panels)),
            }
          : {}),
        // La posta e dell'azienda, non della piattaforma (decisione del
        // maintainer, 10-11-2026): la manda anche chi amministra l'azienda.
        // Solo se e cambiata: il registro deve dire che la posta e cambiata
        // quando e cambiata davvero.
        ...(originale && JSON.stringify(bozza.smtp) !== JSON.stringify(originale.smtp)
          ? postaDa(bozza.smtp)
          : {}),
      });
      await ricarica();
      setSaved(true);
    } catch (e: unknown) {
      // Qui arriva anche il rifiuto «il marchio e gia di un'altra azienda»:
      // va mostrato parola per parola, perche spiega da solo cosa fare.
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setSalvando(false);
    }
  };

  const columns = narrow ? COLUMNS_NARROW : COLUMNS;
  const dirty = bozza && originale ? dirtyTabs(bozza, originale) : new Set<Tab>();
  /** One number of a company: «…» while the measure is on its way, «—» when
   *  this installation does not have it (no gateway = no panels). */
  const cell = (id: number, pick: (n: Numbers) => number | string | undefined): string => {
    if (!numbers) return "…";
    const n = numbers.get(id);
    const v = n ? pick(n) : undefined;
    return v === undefined ? "—" : String(v);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      {/* Creare un'azienda e l'atto con cui la piattaforma accetta un cliente
          nuovo: a chi ne amministra una il modulo non compare. */}
      {piattaforma && (
      <form onSubmit={crea} style={{ display: "flex", gap: 8, alignItems: "center" }}>
        <input
          value={nuova}
          onChange={(e) => setNuova(e.target.value)}
          placeholder={t("console.aziende.nomePlaceholder")}
          style={{ ...campo, maxWidth: 320 }}
        />
        <button type="submit" disabled={!nuova.trim() || inCorso} style={pulsante(!!nuova.trim() && !inCorso)}>
          {t("console.aziende.crea")}
        </button>
      </form>
      )}

      {err && <div style={stileErrore}>{err}</div>}

      <ElencoEScheda
        open={open}
        onBack={() => setOpen(false)}
        backLabel={t("console.aziende.tornaElenco")}
        list={(<>
        <div style={{ ...scheda, padding: 0, overflow: "hidden" }}>
          <div
            style={{
              ...rigaElenco(false),
              gridTemplateColumns: columns,
              cursor: "default",
              color: "var(--brand-text-muted, #94a3b8)",
              fontSize: 11,
              textTransform: "uppercase",
              letterSpacing: 0.5,
              borderBottom: "1px solid var(--brand-surface-2, #334155)",
            }}
          >
            <span>{t("console.aziende.colonnaNome")}</span>
            <span>{t("console.aziende.colonnaStato")}</span>
            {!narrow && <span>{t("console.aziende.colonnaMarchio")}</span>}
            <span style={{ textAlign: "right" }}>{t("console.aziende.colonnaUtenti")}</span>
            <span style={{ textAlign: "right" }}>{t("console.aziende.colonnaProgetti")}</span>
            <span style={{ textAlign: "right" }}>{t("console.aziende.colonnaPannelli")}</span>
            <span style={{ textAlign: "right" }}>{t("console.aziende.colonnaSpazio")}</span>
          </div>
          {aziende.map((a) => (
            <div key={a.id} data-testid={`company-row-${a.id}`} style={{ ...rigaElenco(a.id === sceltaId), gridTemplateColumns: columns }} onClick={() => scegli(a.id)}>
              <span style={{ overflowWrap: "anywhere" }}>
                {a.nome}
                {a.implicita && (
                  <span style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: 11, marginLeft: 6 }}>
                    {t("console.aziende.implicita")}
                  </span>
                )}
              </span>
              {a.cestino ? (
                <span style={{ color: "var(--brand-danger-soft, #fca5a5)" }} data-testid={`company-trash-${a.id}`}>
                  {t("console.cestino.breve", { giorni: daysLeft(a.cestino) })}
                </span>
              ) : (
                <span style={{ color: coloreStato(a.stato) }}>{t(`console.stato.${a.stato}`)}</span>
              )}
              {!narrow && <span style={{ color: "var(--brand-text-muted, #94a3b8)" }}>{a.marchio ?? "—"}</span>}
              <span style={numberCell} data-testid={`company-users-${a.id}`}>{cell(a.id, (n) => n.utenti)}</span>
              <span style={numberCell} data-testid={`company-projects-${a.id}`}>{cell(a.id, (n) => n.progetti)}</span>
              <span style={numberCell} data-testid={`company-panels-${a.id}`}>{cell(a.id, (n) => n.pannelli)}</span>
              <span style={numberCell} data-testid={`company-space-${a.id}`}>
                {cell(a.id, (n) => shortBytes(n.progetti_byte + n.storico_byte))}
              </span>
            </div>
          ))}
          {aziende.length === 0 && (
            <div style={{ padding: 20, textAlign: "center", color: "var(--brand-text-subtle, #64748b)", fontSize: 13 }}>
              {t("console.aziende.nessuna")}
            </div>
          )}
        </div>
        </>)}
        detail={scelta && bozza ? (
        <div style={{ ...scheda, padding: 0, display: "flex", flexDirection: "column", maxHeight: narrow ? undefined : "calc(100vh - 150px)" }} data-testid="company-form">
          {/* The fixed header (UI rule 4): the name, the one Save at top
              right, and the tabs. Only the content below scrolls. */}
          <div style={{ padding: "12px 14px 0", borderBottom: "1px solid var(--brand-surface-2, #334155)" }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <div style={{ fontSize: TEXT_SCALE.sectionTitle, fontWeight: 600, overflowWrap: "anywhere", flex: 1, minWidth: 120 }}>{scelta.nome}</div>
              {sporca && (
                <span style={{ fontSize: 11, color: "var(--brand-warning-soft, #fbbf24)" }}>
                  ● {t("console.aziende.nonSalvate")}
                </span>
              )}
              <button
                disabled={!sporca || salvando}
                onClick={() => setBozza(originale)}
                style={pulsante(sporca && !salvando)}
              >
                {t("console.aziende.annulla")}
              </button>
              <button
                data-testid="company-save"
                disabled={!sporca || salvando}
                onClick={salva}
                style={pulsante(sporca && !salvando)}
              >
                {salvando ? t("console.aziende.salvataggio") : t("console.aziende.salva")}
              </button>
            </div>
            <div role="tablist" style={{ display: "flex", gap: 4, marginTop: 10 }}>
              {tabs.map((k) => (
                <button
                  key={k}
                  type="button"
                  role="tab"
                  aria-selected={tab === k}
                  data-testid={`company-tab-${k}`}
                  onClick={() => setTab(k)}
                  style={{
                    background: "none", border: "none", cursor: "pointer", padding: "6px 10px", fontSize: 13,
                    color: k === "delete"
                      ? "var(--brand-danger-soft, #fca5a5)"
                      : tab === k ? "var(--brand-text, #e2e8f0)" : "var(--brand-text-muted, #94a3b8)",
                    borderBottom: `2px solid ${tab === k ? "var(--brand-accent, #f97316)" : "transparent"}`,
                    fontWeight: tab === k ? 600 : 400,
                  }}
                >
                  {t(`console.aziende.scheda.${k}`)}
                  {dirty.has(k) && <span style={{ color: "var(--brand-warning-soft, #fbbf24)", marginLeft: 4 }}>●</span>}
                </button>
              ))}
            </div>
          </div>
          {saved && !sporca && (
            <div role="status" data-testid="company-saved" style={{ background: "var(--hmi-success-bg, #14532d)", color: "var(--brand-success-soft, #86efac)", padding: "8px 14px", fontSize: 13, fontWeight: 600 }}>
              ✓ {t("console.aziende.salvato")}
            </div>
          )}
          <div style={{ padding: 14, overflowY: "auto", minHeight: 0 }}>
            {!piattaforma && (
              <div style={{ ...avviso, marginBottom: 10 }}>{t("console.aziende.soloLettura")}</div>
            )}
            {tab === "general" && (<>
            {!scelta.implicita && (
              <div style={riga}>
                <label style={titoletto}>{t("console.aziende.nome")}</label>
                <input
                  value={bozza.nome}
                  onChange={(e) => setBozza({ ...bozza, nome: e.target.value })}
                  style={campo}
                />
              </div>
            )}

            <div style={riga}>
              <label style={titoletto}>{t("console.aziende.stato")}</label>
              <select
                value={bozza.stato}
                disabled={!piattaforma}
                onChange={(e) => setBozza({ ...bozza, stato: e.target.value })}
                style={{ ...campo, opacity: piattaforma ? 1 : 0.6 }}
              >
                <option value="in_prova">{t("console.stato.in_prova")}</option>
                <option value="approvata">{t("console.stato.approvata")}</option>
                <option value="sospesa">{t("console.stato.sospesa")}</option>
              </select>
            </div>

            <div style={riga}>
              <label style={titoletto}>{t("console.aziende.marchio")}</label>
              <select
                value={bozza.marchio}
                disabled={!piattaforma}
                onChange={(e) => setBozza({ ...bozza, marchio: e.target.value })}
                style={{ ...campo, opacity: piattaforma ? 1 : 0.6 }}
              >
                <option value="">{t("console.aziende.marchioPredefinito")}</option>
                {/* Un marchio e di UNA sola azienda (regola del maintainer,
                    08-10-2026): quelli gia presi da un'altra non si offrono,
                    perche il server li rifiuterebbe — e un comando che non
                    puo riuscire non si offre. Chi serve a due aziende si
                    duplica con un altro nome. */}
                {marchi
                  .filter((m) =>
                    m.id === scelta.marchio ||
                    !aziende.some((a) => a.id !== scelta.id && a.marchio === m.id))
                  .map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.nome}
                      {m.dispositivi > 0 ? ` — ${t("console.aziende.conDispositivi", { n: m.dispositivi })}` : ""}
                    </option>
                  ))}
              </select>
              {/* Un marchio non è solo aspetto: porta con sé il catalogo dei
                  pannelli (decisione 43). Dirlo qui evita la sorpresa di
                  assegnare un logo e cambiare i dispositivi disponibili. */}
              <p style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", margin: "4px 0 0", lineHeight: 1.4 }}>
                {t("console.aziende.marchioNota")} {t("console.aziende.marchioEsclusivo")}
              </p>
            </div>


              {/* The numbers of the company, as in the table. */}
              {numbers?.get(scelta.id) && (
                <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(110px, 1fr))", gap: 8, marginTop: 14 }} data-testid="company-numbers">
                  {([
                    ["colonnaUtenti", cell(scelta.id, (n) => n.utenti)],
                    ["colonnaProgetti", cell(scelta.id, (n) => n.progetti)],
                    ["colonnaPannelli", cell(scelta.id, (n) => n.pannelli)],
                    ["colonnaSpazio", cell(scelta.id, (n) => shortBytes(n.progetti_byte + n.storico_byte))],
                  ] as const).map(([k, v]) => (
                    <div key={k} style={{ border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 6, padding: "8px 10px" }}>
                      <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", textTransform: "uppercase", letterSpacing: 0.5 }}>{t(`console.aziende.${k}`)}</div>
                      <div style={{ fontSize: 18, fontWeight: 600 }}>{v}</div>
                    </div>
                  ))}
                </div>
              )}
            </>)}
            {tab === "limits" && (<>
            <div style={riga}>
              <label style={titoletto}>{t("console.aziende.versione")}</label>
              <input
                value={bozza.versione_predefinita}
                disabled={!piattaforma}
                onChange={(e) => setBozza({ ...bozza, versione_predefinita: e.target.value })}
                placeholder={t("console.aziende.versionePlaceholder")}
                style={{ ...campo, opacity: piattaforma ? 1 : 0.6 }}
              />
            </div>
            <div style={avviso}>{t("console.aziende.versioneAvviso")}</div>

            {/* Le risorse concordate. Le decide la piattaforma: sono cio che
                l'azienda ha *concordato*, e una parte che rinegozia da sola
                non e un accordo (decisione del maintainer, 08-10-2026). */}
            <div style={{ ...riga, marginTop: 16 }}>
              <label style={titoletto}>{t("console.aziende.spazio")}</label>
              <CampoNumero
                min={0}
                step="0.5"
                value={bozza.spazio_gb}
                disabled={!piattaforma}
                onTesto={(e) => setBozza({ ...bozza, spazio_gb: e })}
                placeholder={t("console.aziende.senzaLimite")}
                style={{ ...campo, opacity: piattaforma ? 1 : 0.6 }}
              />
            </div>

            <div style={riga}>
              <label style={titoletto}>{t("console.aziende.progettiAperti")}</label>
              <CampoNumero
                min={0}
                step={1}
                value={bozza.progetti_aperti}
                disabled={!piattaforma}
                onTesto={(e) => setBozza({ ...bozza, progetti_aperti: e })}
                placeholder={t("console.aziende.senzaLimite")}
                style={{ ...campo, opacity: piattaforma ? 1 : 0.6 }}
              />
            </div>
            <div style={avviso}>{t("console.aziende.progettiApertiAvviso")}</div>

            {/* Quanti progetti in TUTTO (28-10-2026). È l'altra domanda:
                `progettiAperti` conta i container accesi insieme, questo conta
                quanta roba si può tenere. Un'azienda personale ne ha tre. */}
            <div style={riga}>
              <label style={titoletto}>{t("console.aziende.progettiTotali")}</label>
              <CampoNumero
                min={0}
                step={1}
                data-testid="quota-progetti-totali"
                value={bozza.progetti_totali}
                disabled={!piattaforma}
                onTesto={(e) => setBozza({ ...bozza, progetti_totali: e })}
                placeholder={t("console.aziende.senzaLimite")}
                style={{ ...campo, opacity: piattaforma ? 1 : 0.6 }}
              />
            </div>
            <div style={avviso}>{t("console.aziende.progettiTotaliAvviso")}</div>

            <div style={{ ...riga, marginTop: 12 }}>
              <label style={titoletto}>{t("console.aziende.panels")}</label>
              <CampoNumero
                min={0}
                step={1}
                data-testid="quota-panels"
                value={bozza.panels}
                disabled={!piattaforma}
                onTesto={(e) => setBozza({ ...bozza, panels: e })}
                placeholder={t("console.aziende.senzaLimite")}
                style={{ ...campo, opacity: piattaforma ? 1 : 0.6 }}
              />
            </div>

            </>)}
            {tab === "mail" && (<>
            {/* La posta dell'azienda (10-11-2026). Al contrario di stato,
                marchio e quote la cambia anche chi amministra l'azienda: e
                sua, non una cosa concordata con la piattaforma. Si salva col
                «Salva» della scheda, come tutto il resto. */}
            <div style={{ ...titoletto, marginTop: 16 }}>{t("console.aziende.posta")}</div>
            <p style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", margin: "0 0 8px", lineHeight: 1.4 }}>
              {t("console.aziende.postaNota")}
            </p>
            {scelta && <CompanyRequires2fa companyId={scelta.id} />}
            <CampiSmtp valore={bozza.smtp} onChange={(smtp) => setBozza({ ...bozza, smtp })} />
            {!scelta.smtp_host && (
              <div style={avviso}>{t("console.aziende.postaNessuna")}</div>
            )}
            <div style={{ display: "flex", gap: 8, marginTop: 8 }}>
              <input
                value={provaA}
                onChange={(e) => setProvaA(e.target.value)}
                placeholder={t("console.posta.indirizzo")}
                type="email"
                style={campo}
              />
              <button
                onClick={prova}
                disabled={!provaPossibile}
                style={pulsante(provaPossibile)}
              >
                {t("console.posta.invia")}
              </button>
            </div>
            <p style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", margin: "4px 0 0", lineHeight: 1.4 }}>
              {t("console.aziende.postaProvaNota")}
            </p>
            {esitoProva && (
              <div style={{ ...avviso, color: "var(--brand-success-soft, #86efac)", background: "var(--hmi-success-bg, #14532d33)" }}>{esitoProva}</div>
            )}

            </>)}
            {tab === "delete" && canDelete && (
              <EliminaAzienda azienda={scelta} aziende={aziende} onChanged={ricarica} />
            )}
          </div>
        </div>
        ) : null}
      />
    </div>
  );
}
