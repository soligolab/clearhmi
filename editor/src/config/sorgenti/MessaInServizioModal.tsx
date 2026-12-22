/** The commissioning window of a Modbus module (17-12-2026, plan
 *  docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 5).
 *
 *  Six steps: the mode, the operator instruction «before», the identity
 *  probe, the write and save, the instruction «after», the verify at the new
 *  address. The values to write come from the project (the device address,
 *  the bus baud and parity) and show read-only: the device card and the bus
 *  card are the only places that change them (editor rule 2). «Annulla»
 *  before the write writes nothing. While the write runs the window does not
 *  close. The recipe logic is in `messaInServizio.ts`. A mode with DIP
 *  positions in the catalog, and the step «after», show the DIP bank drawn
 *  in that position (18-12-2026, phase D5). */
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { S } from "@/config/comuni";
import { useAppStore } from "@/store";
import type { Avviso } from "@/config/sorgenti/daCatalogo";
import { etichettaDispositivo } from "@/config/sorgenti/modbusDispositivi";
import { DipSwitch } from "@/config/sorgenti/DipSwitch";
import {
  MODO_ATTUALI, VERIFICA_MAX_MS, VERIFICA_OGNI_MS, avvisoConflitto, compilaRicetta, conflittoIndirizzo, daSalvare,
  descriviPasso, dipDelModo, dipDopo, esitoProva, fermata, inUsoDalProgetto, messaInServizioDi, modoTemporaneo, nomeProva, passiDellaRicetta,
  provaPossibile, richiestaProva, serialeDelBus, testoSeriale, type EsitoProva, type PosizioneDip,
} from "@/config/sorgenti/messaInServizio";
import type {
  DispositivoModbus, EsitoPassoMessaInServizio, ModbusRtuSource, RicettaMessaInServizio, VoceCatalogo,
} from "@/types";

export type PassoFinestra = "modo" | "prima" | "identita" | "scrittura" | "dopo" | "verifica";
const PASSI: PassoFinestra[] = ["modo", "prima", "identita", "scrittura", "dopo", "verifica"];

const ETICHETTA = { fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 3 } as const;
const TESTO = { fontSize: 12, color: "var(--brand-text, #e2e8f0)", lineHeight: 1.5 } as const;
const SPIEGA = { fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", lineHeight: 1.5 } as const;
const COLORE = {
  ok: "var(--hmi-success-text, #34d399)",
  neutro: "var(--brand-text-subtle, #94a3b8)",
  errore: "var(--brand-danger-soft, #f87171)",
  avviso: "var(--brand-warning, #f59e0b)",
} as const;
const ISTRUZIONE = {
  fontSize: 13, color: "var(--brand-text, #e2e8f0)", padding: "10px 12px", borderRadius: 6, lineHeight: 1.5,
  border: "1px solid var(--brand-warning, #f59e0b)", background: "var(--brand-bg, #0f172a)",
} as const;

/** The DIP bank of a step, with its caption. */
function DisegnoDip({ dip, testId }: { dip: PosizioneDip; testId: string }) {
  const { t } = useTranslation();
  return (
    <div style={{ marginTop: 10, display: "flex", flexDirection: "column", alignItems: "flex-start", gap: 4 }}>
      <span style={SPIEGA}>{t("messaInServizio.dip.didascalia")}</span>
      <DipSwitch posizioni={dip.posizioni} nomi={dip.nomi} scala={1.8} testId={testId} />
    </div>
  );
}

/** A read in progress, or what it said. */
type StatoLettura = { stato: "attesa" } | EsitoProva;

export function MessaInServizioModal({ bus, dispositivo, voce, onClose }: {
  bus: ModbusRtuSource;
  dispositivo: DispositivoModbus;
  voce: VoceCatalogo;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const lingua: "it" | "en" = i18n.language?.startsWith("en") ? "en" : "it";
  const m = messaInServizioDi(voce);
  const salvato = useAppStore((s) => s.project?.sources?.find((x) => x.id === bus.id));
  const inUso = useMemo(() => inUsoDalProgetto(salvato, dispositivo), [salvato, dispositivo]);
  // The serial of the saved bus: the bus that runs, also for a device not saved yet.
  const inEsercizio = salvato?.kind === "modbus_rtu" ? serialeDelBus(salvato) : undefined;
  const timeout = dispositivo.timeout_ms ?? voce.modbus?.timeout_ms;

  const [passo, setPasso] = useState<PassoFinestra>("modo");
  const [modo, setModo] = useState<string>(m?.modi[0]?.id ?? MODO_ATTUALI);
  const [confermato, setConfermato] = useState(false);
  // The recipe is fixed when the operator leaves the first step.
  const [ricetta, setRicetta] = useState<RicettaMessaInServizio | null>(null);
  const [prova, setProva] = useState<StatoLettura | null>(null);
  const [giroProva, setGiroProva] = useState(0);
  const [lavoro, setLavoro] = useState(false);
  const [errore, setErrore] = useState<string | null>(null);
  const [esiti, setEsiti] = useState<EsitoPassoMessaInServizio[] | null>(null);
  const [completata, setCompletata] = useState(false);
  const [verifica, setVerifica] = useState<StatoLettura | { stato: "scaduta" } | null>(null);
  const [giroVerifica, setGiroVerifica] = useState(0);

  const vivo = useRef(true);
  useEffect(() => {
    vivo.current = true;
    return () => { vivo.current = false; };
  }, []);

  // Escape closes the window, except while the write runs. The window owns
  // Escape while it is open: listened in the capture phase and stopped, so
  // the handlers of the editor under it (a panel that closes on Escape and
  // takes the card with it) never see it.
  const lavoroRef = useRef(lavoro);
  lavoroRef.current = lavoro;
  const chiudiRef = useRef(onClose);
  chiudiRef.current = onClose;
  useEffect(() => {
    const tasto = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopImmediatePropagation();
      e.preventDefault();
      if (!lavoroRef.current) chiudiRef.current();
    };
    window.addEventListener("keydown", tasto, true);
    return () => window.removeEventListener("keydown", tasto, true);
  }, []);

  // Step 1: the recipe of the chosen mode, and what stops it.
  const compilata = m ? compilaRicetta(voce, dispositivo, bus, modo, inUso) : null;
  const errori: Avviso[] = !compilata ? [{ chiave: "messaInServizio.erroreNonDisponibile" }] : compilata.ok ? [] : [...compilata.errori];
  const conflitto = compilata?.ok ? conflittoIndirizzo(bus, dispositivo, compilata.ricetta) : undefined;
  if (conflitto) errori.push(avvisoConflitto(conflitto));
  const temporaneo = !!m && modoTemporaneo(m, modo);
  const avantiDalModo = errori.length === 0 && compilata?.ok === true && (!temporaneo || confermato);
  const modoScelto = m?.modi.find((x) => x.id === modo);
  const prima = modoScelto?.prima?.[lingua];
  const dipPrima = m ? dipDelModo(m, modo) : undefined;
  // The step «before» shows when the catalog gives its text or its DIP positions.
  const passoPrima = !!prima || !!dipPrima;

  // Step 3: one identity read at the current address, when the test read can reach it.
  useEffect(() => {
    if (passo !== "identita" || !ricetta || !provaPossibile(ricetta, inEsercizio)) return;
    let attivo = true;
    setProva({ stato: "attesa" });
    api.modbusTestRead(richiestaProva(bus, ricetta, "attuale", timeout))
      .then((r) => { if (attivo) setProva(esitoProva(ricetta, r)); })
      .catch((e: unknown) => { if (attivo) setProva({ stato: "muto", errore: e instanceof Error ? e.message : String(e) }); });
    return () => { attivo = false; };
    // `bus`, `timeout` and `inEsercizio` are read when the step starts: the draft does not change under the window.
  }, [passo, ricetta, giroProva]);

  // Step 6: a read at the new address every 2 s, for at most 2 minutes.
  useEffect(() => {
    if (passo !== "verifica" || !ricetta) return;
    let attivo = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const inizio = Date.now();
    setVerifica({ stato: "attesa" });
    const giro = async () => {
      if (!attivo) return;
      let esito: EsitoProva;
      try {
        esito = esitoProva(ricetta, await api.modbusTestRead(richiestaProva(bus, ricetta, "nuovo", timeout)));
      } catch (e) {
        esito = { stato: "muto", errore: e instanceof Error ? e.message : String(e) };
      }
      if (!attivo) return;
      if (esito.stato !== "muto") { setVerifica(esito); return; }
      if (Date.now() - inizio + VERIFICA_OGNI_MS > VERIFICA_MAX_MS) { setVerifica({ stato: "scaduta" }); return; }
      setVerifica({ stato: "attesa" });
      timer = setTimeout(() => void giro(), VERIFICA_OGNI_MS);
    };
    void giro();
    return () => {
      attivo = false;
      if (timer) clearTimeout(timer);
    };
  }, [passo, ricetta, giroVerifica]);

  const vaiA = (p: PassoFinestra) => {
    setErrore(null);
    setPasso(p);
  };
  const avantiModo = () => {
    if (!compilata?.ok || !avantiDalModo) return;
    setRicetta(compilata.ricetta);
    setProva(null);
    setEsiti(null);
    setCompletata(false);
    vaiA(passoPrima ? "prima" : "identita");
  };

  // One write at a time, also on a double click before the next render.
  const scrivendo = useRef(false);
  const scrivi = async () => {
    if (!ricetta || scrivendo.current) return;
    scrivendo.current = true;
    setLavoro(true);
    setErrore(null);
    setEsiti(null);
    setCompletata(false);
    try {
      const r = await api.modbusMessaInServizio({
        source: bus,
        ricetta,
        ...(dispositivo.nome?.trim() ? { dispositivo: dispositivo.nome.trim() } : {}),
        ...(timeout !== undefined ? { timeout_ms: timeout } : {}),
      });
      if (!vivo.current) return;
      setEsiti(r.steps ?? null);
      setCompletata(!!r.completed);
      if (r.error) setErrore(r.error);
    } catch (e) {
      if (vivo.current) setErrore(e instanceof Error ? e.message : String(e));
    } finally {
      scrivendo.current = false;
      if (vivo.current) setLavoro(false);
    }
  };

  if (!m) return null;
  const n = PASSI.indexOf(passo) + 1;
  // Where a sequence that did not complete stopped; `undefined` = no outcomes, or completed.
  const dove = esiti && !completata ? fermata(esiti) : undefined;
  const scrittoQualcosa = dove === "durante" || dove === "salvataggio";
  const prova3 = !!ricetta && provaPossibile(ricetta, inEsercizio);
  const salvare = ricetta ? daSalvare(ricetta, inUso) : undefined;
  const dipFinale = dipDopo(m);
  const dopo = m.dopo?.[lingua] ?? t(m.effetto === "automatico" ? "messaInServizio.dopoAutomatico" : "messaInServizio.dopoRiaccensione");
  const testoModo = (id: string) => {
    if (id === MODO_ATTUALI) {
      const u = inUso ?? { unit_id: dispositivo.unit_id, seriale: serialeDelBus(bus) };
      return t("messaInServizio.modoAttuali", { unit: u.unit_id, seriale: testoSeriale(u.seriale) });
    }
    const x = m.modi.find((y) => y.id === id);
    return t("messaInServizio.modoTemporaneo", {
      id, unit: x?.unit_id ?? "?", seriale: x?.seriale ? testoSeriale(x.seriale) : "?",
    });
  };
  const etichettaPasso = (p: { step: EsitoPassoMessaInServizio["step"]; nome: string; valore?: number }) =>
    p.step === "identity"
      ? t(p.valore !== undefined ? "messaInServizio.passoIdentita" : "messaInServizio.passoIdentitaQualsiasi", { nome: p.nome, valore: p.valore })
      : t(p.step === "save" ? "messaInServizio.passoSalva" : "messaInServizio.passoScrittura", { nome: p.nome, valore: p.valore });

  return (
    <div style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,0.6)", display: "flex", alignItems: "center", justifyContent: "center", zIndex: 10000 }}
      data-testid="mis-sfondo"
      onMouseDown={(e) => { if (e.target === e.currentTarget && !lavoro) onClose(); }}>
      <div data-testid="mis-modal" data-passo={passo} role="dialog" aria-modal="true"
        style={{ background: "var(--brand-surface, #1e293b)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 8, padding: 20, width: "min(620px, 94vw)", maxHeight: "86vh", overflow: "auto" }}>
        <div style={{ fontSize: 13, fontWeight: 700, color: "var(--brand-text, #e2e8f0)", marginBottom: 2 }}>
          {t("messaInServizio.titolo", { nome: etichettaDispositivo(dispositivo), modello: `${voce.marca} ${voce.modello}` })}
        </div>
        <div style={{ ...SPIEGA, marginBottom: 14 }} data-testid="mis-passo">
          {t("messaInServizio.passoN", { n, tot: PASSI.length, nome: t(`messaInServizio.nomePasso.${passo}`) })}
        </div>

        {passo === "modo" && (
          <>
            <label style={ETICHETTA}>{t("messaInServizio.sceltaModo")}</label>
            <div style={{ display: "flex", flexDirection: "column", gap: 6, marginBottom: 14 }}>
              {m.modi.map((x) => {
                const dip = dipDelModo(m, x.id);
                return (
                  <label key={x.id} style={{ ...TESTO, display: "flex", gap: 8, alignItems: "flex-start", cursor: "pointer" }}>
                    <input type="radio" name="mis-modo" checked={modo === x.id} data-testid={`mis-modo-${x.id}`}
                      onChange={() => { setModo(x.id); setConfermato(false); }} />
                    <span style={{ flex: 1 }}>
                      {testoModo(x.id)}
                      {x.prima?.[lingua] && <span style={{ ...SPIEGA, display: "block" }}>{x.prima[lingua]}</span>}
                    </span>
                    {dip && <DipSwitch posizioni={dip.posizioni} nomi={dip.nomi} scala={1.3} testId={`mis-dip-${x.id}`} />}
                  </label>
                );
              })}
            </div>
            <label style={ETICHETTA}>{t("messaInServizio.valoriDaScrivere")}</label>
            <div style={{ ...TESTO, marginBottom: 4 }} data-testid="mis-valori">
              {t("messaInServizio.valoriNuovi", { unit: dispositivo.unit_id, seriale: testoSeriale(serialeDelBus(bus)) })}
            </div>
            <div style={{ ...SPIEGA, marginBottom: 12 }}>{t("messaInServizio.valoriSpiega")}</div>
            {temporaneo && modoScelto?.unit_id !== undefined && (
              <label style={{ ...TESTO, display: "flex", gap: 8, alignItems: "flex-start", marginBottom: 10, cursor: "pointer" }}>
                <input type="checkbox" checked={confermato} data-testid="mis-conferma-solo"
                  onChange={(e) => setConfermato(e.target.checked)} />
                <span>{t("messaInServizio.confermaSolo", { unit: modoScelto.unit_id })}</span>
              </label>
            )}
            {errori.map((a, i) => (
              <div key={`${a.chiave}-${i}`} data-testid="mis-rifiuto" style={{ fontSize: 12, color: COLORE.errore, marginBottom: 4 }}>
                {t(a.chiave, a.valori)}
              </div>
            ))}
          </>
        )}

        {passo === "prima" && (
          <>
            {prima && <div style={ISTRUZIONE} data-testid="mis-istruzione">{prima}</div>}
            {dipPrima && <DisegnoDip dip={dipPrima} testId="mis-dip-prima" />}
            <div style={{ ...SPIEGA, marginTop: 8 }}>{t("messaInServizio.istruzioneFatto")}</div>
          </>
        )}

        {passo === "identita" && ricetta && (
          <div data-testid="mis-identita">
            {!prova3 ? (
              <div style={TESTO} data-testid="mis-identita-dopo">
                {t("messaInServizio.identitaAltraSeriale", { seriale: testoSeriale(ricetta.attuale.seriale) })}
              </div>
            ) : (
              <>
                <div style={{ ...SPIEGA, marginBottom: 8 }}>
                  {t("messaInServizio.identitaSpiega", { unit: ricetta.attuale.unit_id, seriale: testoSeriale(ricetta.attuale.seriale), nome: nomeProva(ricetta) })}
                </div>
                {prova?.stato === "attesa" && <div style={{ ...TESTO, color: COLORE.neutro }}>{t("messaInServizio.lettura")}</div>}
                {prova?.stato === "ok" && (
                  <div style={{ ...TESTO, color: COLORE.ok }} data-testid="mis-identita-ok">
                    {t("messaInServizio.identitaOk", { nome: nomeProva(ricetta), valore: prova.valore })}
                  </div>
                )}
                {prova?.stato === "diverso" && (
                  <div style={{ ...TESTO, color: COLORE.errore }} data-testid="mis-identita-diverso">
                    {t("messaInServizio.identitaDiverso", { nome: nomeProva(ricetta), valore: prova.valore, atteso: prova.atteso })}
                  </div>
                )}
                {prova?.stato === "muto" && (
                  <div style={{ ...TESTO, color: COLORE.errore }} data-testid="mis-identita-muto">
                    {t("messaInServizio.identitaMuto", { unit: ricetta.attuale.unit_id, errore: prova.errore || "—" })}
                  </div>
                )}
              </>
            )}
          </div>
        )}

        {passo === "scrittura" && ricetta && (
          <>
            <div style={{ ...SPIEGA, marginBottom: 10 }}>
              {t("messaInServizio.scriviSpiega", { unit: ricetta.attuale.unit_id, seriale: testoSeriale(ricetta.attuale.seriale) })}
            </div>
            <table style={{ ...S.table, marginBottom: 10 }} data-testid="mis-passi">
              <tbody>
                {passiDellaRicetta(ricetta).map((p, i) => {
                  const e = esiti?.[i];
                  const d = e ? descriviPasso(e) : null;
                  return (
                    <tr key={`${p.step}-${p.nome}-${i}`} data-testid={`mis-passo-${i}`}>
                      <td style={S.td}>{etichettaPasso(p)}</td>
                      <td style={{ ...S.td, color: d ? COLORE[d.tono] : COLORE.neutro }} data-testid={`mis-esito-${i}`}>
                        {d ? t(d.chiave, d.valori) : "—"}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
            {lavoro && <div style={{ ...TESTO, color: COLORE.avviso }} data-testid="mis-scrivendo">{t("messaInServizio.scrivendo")}</div>}
            {!lavoro && completata && <div style={{ ...TESTO, color: COLORE.ok }} data-testid="mis-scritto">{t("messaInServizio.scritturaOk")}</div>}
            {!lavoro && dove && (
              <div style={{ ...TESTO, color: dove === "salvataggio" ? COLORE.avviso : COLORE.errore }} data-testid="mis-fermata" data-dove={dove}>
                {dove === "prima" && t("messaInServizio.scritturaKo")}
                {dove === "durante" && t("messaInServizio.scritturaParziale")}
                {dove === "salvataggio" && t("messaInServizio.salvataggioIncerto")}
              </div>
            )}
          </>
        )}

        {passo === "dopo" && (
          <>
            <div style={ISTRUZIONE} data-testid="mis-istruzione">{dopo}</div>
            {dipFinale && <DisegnoDip dip={dipFinale} testId="mis-dip-dopo" />}
            <div style={{ ...SPIEGA, marginTop: 8 }}>{t("messaInServizio.istruzioneFatto")}</div>
          </>
        )}

        {passo === "verifica" && ricetta && (
          <div data-testid="mis-verifica">
            <div style={{ ...SPIEGA, marginBottom: 8 }}>
              {t("messaInServizio.verificaSpiega", { unit: ricetta.nuovo.unit_id, seriale: testoSeriale(ricetta.nuovo.seriale) })}
            </div>
            {verifica?.stato === "attesa" && <div style={{ ...TESTO, color: COLORE.neutro }} data-testid="mis-verifica-attesa">{t("messaInServizio.verificaAttesa")}</div>}
            {verifica?.stato === "ok" && (
              <div style={{ ...TESTO, color: COLORE.ok }} data-testid="mis-verifica-ok">{t("messaInServizio.verificaOk", { unit: ricetta.nuovo.unit_id })}</div>
            )}
            {verifica?.stato === "diverso" && (
              <div style={{ ...TESTO, color: COLORE.errore }} data-testid="mis-verifica-diverso">
                {t("messaInServizio.verificaDiverso", { unit: ricetta.nuovo.unit_id, nome: nomeProva(ricetta), valore: verifica.valore, atteso: verifica.atteso })}
              </div>
            )}
            {verifica?.stato === "scaduta" && (
              <div style={{ ...TESTO, color: COLORE.errore }} data-testid="mis-verifica-scaduta">{t("messaInServizio.verificaScaduta")}</div>
            )}
            {salvare && (
              <div style={{ fontSize: 12, color: COLORE.avviso, marginTop: 8 }} data-testid={`mis-salva-${salvare}`}>
                ⚠ {t(`messaInServizio.salva.${salvare}`, { unit: inUso?.unit_id ?? "", seriale: inUso ? testoSeriale(inUso.seriale) : "" })}
              </div>
            )}
          </div>
        )}

        {errore && <div style={{ fontSize: 12, color: COLORE.errore, marginTop: 8 }} data-testid="mis-errore">{errore}</div>}

        <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 16, flexWrap: "wrap" }}>
          {(passo === "prima" || passo === "identita" || (passo === "scrittura" && !esiti)) && (
            <button style={S.btn("ghost")} disabled={lavoro} data-testid="mis-indietro"
              onClick={() => vaiA(passo === "identita" && passoPrima ? "prima" : passo === "scrittura" ? "identita" : "modo")}>
              {t("messaInServizio.indietro")}
            </button>
          )}
          <button style={S.btn("ghost")} onClick={onClose} disabled={lavoro} data-testid="mis-chiudi">
            {passo === "dopo" || passo === "verifica" || scrittoQualcosa ? t("messaInServizio.chiudi") : t("common.cancel")}
          </button>
          {passo === "modo" && (
            <button style={S.btn("primary")} disabled={!avantiDalModo} onClick={avantiModo} data-testid="mis-avanti">
              {t("messaInServizio.avanti")}
            </button>
          )}
          {passo === "prima" && (
            <button style={S.btn("primary")} onClick={() => vaiA("identita")} data-testid="mis-fatto">{t("messaInServizio.fatto")}</button>
          )}
          {passo === "identita" && prova3 && prova?.stato !== "ok" && (
            <button style={S.btn("ghost")} disabled={prova?.stato === "attesa"} onClick={() => setGiroProva((g) => g + 1)} data-testid="mis-riprova">
              {t("messaInServizio.riprova")}
            </button>
          )}
          {passo === "identita" && ricetta && (
            <button style={S.btn("primary")} data-testid="mis-avanti"
              disabled={prova3 && prova?.stato !== "ok"} onClick={() => vaiA("scrittura")}>
              {t("messaInServizio.avanti")}
            </button>
          )}
          {passo === "scrittura" && !completata && (
            <button style={S.btn("danger")} disabled={lavoro} onClick={() => void scrivi()} data-testid="mis-scrivi">
              {esiti || errore ? t("messaInServizio.riprova") : t("messaInServizio.scrivi")}
            </button>
          )}
          {passo === "scrittura" && !lavoro && (completata || dove === "salvataggio") && (
            <button style={S.btn("primary")} onClick={() => vaiA("dopo")} data-testid="mis-avanti">{t("messaInServizio.avanti")}</button>
          )}
          {passo === "dopo" && (
            <button style={S.btn("primary")} onClick={() => vaiA("verifica")} data-testid="mis-fatto">{t("messaInServizio.fatto")}</button>
          )}
          {passo === "verifica" && verifica && verifica.stato !== "attesa" && verifica.stato !== "ok" && (
            <button style={S.btn("ghost")} onClick={() => setGiroVerifica((g) => g + 1)} data-testid="mis-riprova">
              {t("messaInServizio.riprova")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
