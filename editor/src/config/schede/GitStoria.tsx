// La storia del repository del progetto, nella scheda Git (piano
// `docs/archive/2026-09-26-gestore-repository-progetto.md`, Fase 1): i commit,
// cosa ha cambiato ognuno, e il diff — delle modifiche non ancora committate,
// di un commit contro il precedente, o fra due commit qualsiasi. Solo lettura:
// tornare a un commit vecchio è la Fase 2.

import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, type CommitInfo, type FileCambiato } from "@/api/client";
import { selectIsDirty, useAppStore } from "@/store";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import { Icona } from "@/components/Icona";
import { GitFileBrowser, treeOrder } from "./GitFileBrowser";

/** Cosa si sta guardando. */
type Scelta =
  | { kind: "wip" }
  | { kind: "commit"; sha: string }
  | { kind: "range"; from: string; to: string };

const PAGINA = 30;

const estremi = (s: Scelta): { from?: string; to?: string } =>
  s.kind === "wip" ? {} : s.kind === "commit" ? { to: s.sha } : { from: s.from, to: s.to };

const stessa = (a: Scelta | null, b: Scelta) => JSON.stringify(a) === JSON.stringify(b);

/** A request to open the diff of one uncommitted file (a click on a file of
 *  «Record a version»). `n` changes at every click, so the same file opens again. */
export interface OpenUncommitted { path: string; n: number }

/** `versione` cambia quando cambia il repository (sha o albero pulito/sporco):
 *  la storia si ricarica dopo un Commit, un Deploy, un Rollback.
 *
 *  With uncommitted files the history opens on them (05-12-2026, the
 *  maintainer: «almeno rendila selezionata di default in modo da vedere subito
 *  il viewer aperto»): the file viewer shows them as it shows a commit.
 *  `changed` is how many they are; `open` opens one of them. */
export function GitStoria({ versione, pulito, inProva, changed, open }: {
  versione: string; pulito: boolean; inProva: boolean; changed?: number; open?: OpenUncommitted | null;
}) {
  const { t } = useTranslation();
  const bozze = useAppStore(selectIsDirty);
  const [provaErr, setProvaErr] = useState<string | null>(null);
  // Fork (Fase 3): un progetto nuovo da questo commit.
  const [forkAperto, setForkAperto] = useState(false);
  const [forkNome, setForkNome] = useState("");
  // Credenziali nel fork: una scelta esplicita, ricordata fra un fork e
  // l'altro (26-09-2026, maintainer: «alle volte serve il fork per impianti
  // simili con credenziali uguali»). Nel browser e non nel progetto: è
  // un'abitudine di chi lavora, non un dato dell'impianto.
  const [forkSegreti, setForkSegretiStato] = useState<boolean>(() => {
    try { return localStorage.getItem("hmi.git.forkSegreti") === "1"; } catch { return false; }
  });
  const setForkSegreti = (v: boolean) => {
    setForkSegretiStato(v);
    try { localStorage.setItem("hmi.git.forkSegreti", v ? "1" : "0"); } catch { /* storage non disponibile */ }
  };
  const [forkEsito, setForkEsito] = useState<{ ok: boolean; testo: string; nome?: string; rif?: string } | null>(null);
  const [forkOccupato, setForkOccupato] = useState(false);

  const creaFork = async (c: CommitInfo) => {
    setForkOccupato(true); setForkEsito(null);
    try {
      const r = await api.gitFork(c.sha, forkNome.trim(), forkSegreti);
      // Il fork nasce nella stessa azienda del progetto di partenza: il
      // riferimento lo dice il server, e con quello lo si apre.
      setForkEsito({ ok: true, testo: t("gitFork.creato", { nome: r.name, short: c.short }), nome: r.name, rif: r.riferimento });
      setForkAperto(false); setForkNome("");
    } catch (e: any) {
      setForkEsito({ ok: false, testo: String(e?.message ?? e) });
    } finally {
      setForkOccupato(false);
    }
  };

  /** Aprire il fork lascia questo progetto: con bozze non salvate si chiede. */
  const apriFork = async (riferimento: string) => {
    if (bozze && !(await conferma({ testo: t("gitFork.bozzePerse"), pericolo: true, si: t("gitFork.apri") }))) return;
    try {
      await api.openProject(riferimento);
      window.location.reload();
    } catch (e: any) {
      setForkEsito({ ok: false, testo: String(e?.message ?? e) });
    }
  };

  /** Entrare in prova: con modifiche non salvate nell'editor, o salvate e non
   *  committate, si perderebbero (o si mescolerebbero) — si chiede prima. */
  const prova = async (c: CommitInfo) => {
    setProvaErr(null);
    if (bozze) { setProvaErr(t("gitProva.primaSalva")); return; }
    if (!pulito) { setProvaErr(t("gitProva.primaCommit")); return; }
    if (!(await conferma({
      testo: t("gitProva.conferma", { short: c.short, message: c.message }),
      si: t("gitProva.provaQuesta", { short: c.short }),
    }))) return;
    try {
      await api.gitProva(c.sha);
      window.location.reload();
    } catch (e: any) {
      setProvaErr(String(e?.message ?? e));
    }
  };
  const [commit, setCommit] = useState<CommitInfo[]>([]);
  const [finiti, setFiniti] = useState(false);
  const [scelta, setScelta] = useState<Scelta | null>(null);
  const [file, setFile] = useState<FileCambiato[] | null>(null);
  const [fileScelto, setFileScelto] = useState<string | null>(null);
  const [diff, setDiff] = useState<string | null>(null);
  const [errore, setErrore] = useState<string | null>(null);
  const [da, setDa] = useState("");
  const [a, setA] = useState("");

  const carica = async (skip: number) => {
    try {
      const pagina = await api.gitLog(PAGINA, skip);
      setCommit((prima) => (skip === 0 ? pagina : [...prima, ...pagina]));
      setFiniti(pagina.length < PAGINA);
      setErrore(null);
    } catch (e: any) {
      setErrore(String(e?.message ?? e));
    }
  };

  useEffect(() => {
    void carica(0);
    // Il repository è cambiato: quello che si guardava può non esistere più.
    setScelta(null); setFile(null); setFileScelto(null); setDiff(null);
    // Uncommitted files: they are what one wants to see first.
    if (!pulito) void scegli({ kind: "wip" });
  }, [versione]);

  const viewer = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open || pulito) return;
    void scegli({ kind: "wip" }, open.path).then(() => viewer.current?.scrollIntoView?.({ block: "nearest" }));
  }, [open?.n]);

  /** Show `s`. `path`: the file to open; without it, the first one. */
  const scegli = async (s: Scelta, path?: string) => {
    setScelta(s); setFile(null); setFileScelto(null); setDiff(null); setErrore(null);
    try {
      const list = await api.gitChanges(estremi(s));
      setFile(list);
      // The first file opens at once: the diff pane is never empty for nothing.
      const first = list.find((f) => f.path === path) ?? treeOrder(list)[0];
      if (first) await apriFile(first.path, s);
    } catch (e: any) {
      setErrore(String(e?.message ?? e));
    }
  };

  const apriFile = async (path: string | null, s: Scelta | null = scelta) => {
    if (!s) return;
    setFileScelto(path); setDiff(null);
    try {
      setDiff((await api.gitDiff({ ...estremi(s), path: path ?? undefined })).diff);
    } catch (e: any) {
      setErrore(String(e?.message ?? e));
    }
  };

  const data = (iso: string) =>
    new Date(iso).toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" });

  const riga = (attiva: boolean): React.CSSProperties => ({
    display: "flex", gap: 8, alignItems: "baseline", padding: "4px 6px", borderRadius: 4, cursor: "pointer",
    background: attiva ? "var(--brand-surface-2, #334155)" : "transparent", fontSize: 12,
  });
  const selectStile: React.CSSProperties = {
    flex: 1, minWidth: 0, background: "var(--brand-bg, #020617)", color: "var(--brand-text, #e2e8f0)",
    border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "4px 6px", fontSize: 11,
  };
  const etichetta = (c: CommitInfo) => `${c.short} · ${data(c.date)} · ${c.message}`;

  return (
    <div style={{ marginTop: 10, background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface, #1e293b)", borderRadius: 6, padding: "12px 14px", display: "flex", flexDirection: "column", gap: 8 }}>
      <span style={{ fontSize: 11, fontWeight: 700, color: "var(--brand-text-subtle, #64748b)", letterSpacing: 1 }}>{t("gitStoria.titolo")}</span>
      {errore && <div style={{ fontSize: 11, color: "var(--brand-danger-soft, #fca5a5)", whiteSpace: "pre-wrap" }}>{errore}</div>}

      <div style={{ maxHeight: 240, overflowY: "auto", display: "flex", flexDirection: "column", gap: 1 }}>
        {!pulito && (
          <div data-testid="git-storia-wip" style={riga(stessa(scelta, { kind: "wip" }))} onClick={() => void scegli({ kind: "wip" })}
            title={t("gitStoria.nonCommittateHint")}>
            <span style={{ color: "var(--hmi-warning-text, #fb923c)", fontWeight: 600, flexShrink: 0 }}>● {t("gitStoria.nonCommittate")}</span>
            <span style={{ color: "var(--brand-text, #e2e8f0)", flex: 1 }}>{t("gitStoria.controUltimo")}</span>
            {changed !== undefined && changed > 0 && (
              <span style={{ color: "var(--brand-text-subtle, #64748b)", flexShrink: 0, fontSize: 11 }}>{t("gitStoria.nFile", { n: changed })}</span>
            )}
          </div>
        )}
        {commit.map((c) => (
          <div key={c.sha} style={riga(stessa(scelta, { kind: "commit", sha: c.sha }))} onClick={() => void scegli({ kind: "commit", sha: c.sha })} title={`${c.sha}\n${c.author} <${c.email}>`}>
            <code style={{ color: "var(--hmi-select-text, #93c5fd)", flexShrink: 0 }}>{c.short}</code>
            <span style={{ color: "var(--brand-text-subtle, #64748b)", flexShrink: 0 }}>{data(c.date)}</span>
            <span style={{ color: "var(--brand-text, #e2e8f0)", flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{c.message}</span>
            <span style={{ color: "var(--brand-text-subtle, #64748b)", flexShrink: 0 }}>{c.author}</span>
            <span style={{ color: "var(--brand-text-subtle, #64748b)", flexShrink: 0, fontSize: 11 }}>{t("gitStoria.nFile", { n: c.files })}</span>
          </div>
        ))}
        {commit.length === 0 && pulito && <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)", fontStyle: "italic" }}>{t("gitStoria.nessunCommit")}</div>}
        {!finiti && commit.length > 0 && (
          <button type="button" onClick={() => void carica(commit.length)} style={{ alignSelf: "flex-start", marginTop: 4, padding: "3px 10px", background: "transparent", color: "var(--brand-text-subtle, #64748b)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, fontSize: 11, cursor: "pointer" }}>
            {t("gitStoria.altri")}
          </button>
        )}
      </div>

      {commit.length > 1 && (
        <div style={{ display: "flex", gap: 6, alignItems: "center", fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>
          <span>{t("gitStoria.confronta")}</span>
          <select value={da} onChange={(e) => setDa(e.target.value)} style={selectStile} aria-label={t("gitStoria.da")}>
            <option value="">{t("gitStoria.da")}…</option>
            {commit.map((c) => <option key={c.sha} value={c.sha}>{etichetta(c)}</option>)}
          </select>
          <span>→</span>
          <select value={a} onChange={(e) => setA(e.target.value)} style={selectStile} aria-label={t("gitStoria.a")}>
            <option value="">{t("gitStoria.a")}…</option>
            {commit.map((c) => <option key={c.sha} value={c.sha}>{etichetta(c)}</option>)}
          </select>
          <button
            type="button"
            disabled={!da || !a || da === a}
            onClick={() => void scegli({ kind: "range", from: da, to: a })}
            style={{ padding: "4px 10px", background: "var(--brand-surface, #1e293b)", color: "var(--brand-text-2, #cbd5e1)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, fontSize: 11, cursor: "pointer" }}
          >
            {t("gitStoria.vai")}
          </button>
        </div>
      )}

      {scelta?.kind === "commit" && commit.length > 0 && (() => {
        const c = commit.find((x) => x.sha === scelta.sha);
        if (!c) return null;
        const vecchio = c.sha !== commit[0].sha;
        const bottone: React.CSSProperties = { padding: "4px 10px", borderRadius: 4, fontSize: 11, cursor: "pointer" };
        return (
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            {vecchio && !inProva && <button
              type="button"
              data-testid="git-prova-questa"
              onClick={() => void prova(c)}
              style={{ padding: "4px 10px", background: "var(--hmi-accent, #4c1d95)", color: "var(--hmi-on-accent, #ede9fe)", border: "1px solid var(--hmi-select-border, #7c3aed)", borderRadius: 4, fontSize: 11, cursor: "pointer" }}
              title={t("gitProva.hint")}
            >
              <Icona emoji="🧪" color="currentColor" /> {t("gitProva.provaQuesta", { short: c.short })}
            </button>}
            <button
              type="button"
              data-testid="git-fork-apri"
              onClick={() => { setForkAperto((v) => !v); setForkEsito(null); }}
              style={{ ...bottone, background: "var(--brand-surface, #1e293b)", color: "var(--brand-text-2, #cbd5e1)", border: "1px solid var(--brand-surface-2, #334155)" }}
              title={t("gitFork.hint")}
            >
              ⑂ {t("gitFork.daQui", { short: c.short })}
            </button>
            {provaErr && <span style={{ fontSize: 11, color: "var(--brand-danger-soft, #fca5a5)" }}>{provaErr}</span>}
          </div>
          {forkAperto && (
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap", fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>
              <input
                value={forkNome}
                onChange={(e) => setForkNome(e.target.value)}
                placeholder={t("gitFork.nome")}
                autoFocus
                style={{ flex: 1, minWidth: 160, background: "var(--brand-bg, #020617)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "4px 8px", fontSize: 12 }}
              />
              <span style={{ display: "flex", alignItems: "center", gap: 10 }} title={t("gitFork.segretiHint")} role="radiogroup" aria-label={t("gitFork.credenziali")}>
                <span>{t("gitFork.credenziali")}:</span>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input type="radio" name="fork-segreti" checked={!forkSegreti} onChange={() => setForkSegreti(false)} />
                  {t("gitFork.segretiNuove")}
                </label>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input type="radio" name="fork-segreti" checked={forkSegreti} onChange={() => setForkSegreti(true)} />
                  {t("gitFork.segretiUguali")}
                </label>
              </span>
              <button
                type="button"
                disabled={forkOccupato || !forkNome.trim()}
                onClick={() => void creaFork(c)}
                style={{ ...bottone, background: "var(--brand-success, #22c55e)", color: "var(--brand-on-success, #fff)", border: "none" }}
              >
                {t("gitFork.crea")}
              </button>
            </div>
          )}
          {forkEsito && (
            <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11, color: forkEsito.ok ? "var(--hmi-success-text, #34d399)" : "var(--brand-danger-soft, #fca5a5)" }}>
              <span style={{ whiteSpace: "pre-wrap" }}>{forkEsito.testo}</span>
              {forkEsito.ok && forkEsito.nome && (
                <button type="button" onClick={() => void apriFork(forkEsito.rif!)} style={{ ...bottone, background: "var(--brand-primary, #3b82f6)", color: "var(--brand-on-primary, #fff)", border: "none" }}>
                  {t("gitFork.apri")}
                </button>
              )}
            </div>
          )}
          </div>
        );
      })()}

      {scelta && file && (file.length === 0
        ? <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)", fontStyle: "italic" }}>{t("gitStoria.nessunFile")}</div>
        : <div ref={viewer}><GitFileBrowser files={file} selected={fileScelto} diff={diff} onSelect={(p) => void apriFile(p)} /></div>)}
    </div>
  );
}
