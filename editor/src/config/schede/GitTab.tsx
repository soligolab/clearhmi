import React, { useEffect, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { api, type CommitSummary, type FileCambiato } from "@/api/client";
import { TRANS_COMP } from "@/config/comuni";
import { GitStoria, type OpenUncommitted } from "./GitStoria";
import { CHIAVE_PROGETTO, ChiaveProgetto } from "./ChiaveProgetto";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import { Icona } from "@/components/Icona";
import { FONT_IDE_MONO } from "@/ui/fontIde";

/** Il versionamento git del **progetto**, foglia «Git» del ramo Progetto
 *  (26-09-2026: prima stava in fondo a Istanza → Device → Stato, fra CPU e
 *  disco, e chi lo cercava non lo trovava). */
export function GitTab() {
  const { t } = useTranslation();
  const [gitStatus, setGitStatus] = useState<import("@/types").GitStatus | null>(null);
  const [gitError, setGitError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [opMsg, setOpMsg] = useState<string | null>(null);
  const [commitMsg, setCommitMsg] = useState("");
  // What the last commit of this visit recorded: a summary line, not the
  // output of git (46 lines «create mode …» on the first commit, 30-11-2026).
  const [risultato, setRisultato] = useState<{ summary: CommitSummary | null; warnings: string[] } | null>(null);
  // The new message of the last commit, while it is being written; `null` = closed.
  const [amendMsg, setAmendMsg] = useState<string | null>(null);
  // The files changed and not recorded yet.
  const [modifiche, setModifiche] = useState<FileCambiato[] | null>(null);
  // A click on a changed file opens its diff in the history below.
  const [openUncommitted, setOpenUncommitted] = useState<OpenUncommitted | null>(null);

  // Progetto non ancora agganciato a un repository: prima non c'era alcun
  // percorso per iniziare da qui (il pannello restava vuoto). `checkedRepo`
  // distingue "non ancora controllato" da "controllato, non è un repo" così
  // non si mostra il form di aggancio per uno sfarfallio durante il primo
  // caricamento.
  const [checkedRepo, setCheckedRepo] = useState(false);
  const [attachUrl, setAttachUrl] = useState("");
  const [attaching, setAttaching] = useState(false);
  const [attachErr, setAttachErr] = useState<string | null>(null);

  // Chiave SSH: con una deploy key GitHub vuole *quella* chiave, e ssh da solo
  // prova le sue predefinite. Si sceglie da un elenco (le chiavi in ~/.ssh
  // della macchina del runtime), mai scrivendo un percorso.
  const [sshKeys, setSshKeys] = useState<string[]>([]);
  const [attachKey, setAttachKey] = useState("");
  const ricaricaChiavi = () => { api.listGitSshKeys().then(setSshKeys).catch(() => setSshKeys([])); };
  useEffect(ricaricaChiavi, []);
  // La chiave del progetto ha un nome tecnico (`@sws`): nel menu si legge per esteso.
  const nomeChiave = (k: string) => (k === CHIAVE_PROGETTO ? t("cfgUi.chiaveProgetto") : k);

  // Tag — elenco/crea/push/elimina, assente prima d'ora sia lato backend sia UI.
  const [tags, setTags] = useState<string[] | null>(null);
  const [tagBusy, setTagBusy] = useState(false);
  const [tagErr, setTagErr] = useState<string | null>(null);
  const [showTagForm, setShowTagForm] = useState(false);
  const [newTagName, setNewTagName] = useState("");
  const [newTagMsg, setNewTagMsg] = useState("");

  const fetchGitStatus = async () => {
    try {
      const gs = await api.getGitStatus();
      setGitStatus(gs);
      setGitError(null);
    } catch (e: any) {
      if (e?.status === 404 || String(e?.message).includes("404")) {
        setGitStatus(null);
        setGitError(null);
      } else {
        setGitError(String(e?.message ?? e));
      }
    } finally {
      setCheckedRepo(true);
    }
  };

  useEffect(() => { void fetchGitStatus(); }, []);

  const fetchTags = async () => {
    try {
      setTags(await api.listGitTags());
      setTagErr(null);
    } catch (e: any) {
      setTagErr(String(e?.message ?? e));
    }
  };

  useEffect(() => {
    if (gitStatus) void fetchTags(); else setTags(null);
  }, [gitStatus]);

  useEffect(() => {
    if (!gitStatus || gitStatus.clean) { setModifiche([]); return; }
    api.gitChanges({}).then(setModifiche).catch(() => setModifiche(null));
  }, [gitStatus?.sha, gitStatus?.clean]);

  const runOp = async (op: () => Promise<{ message: string }>, label: string) => {
    setBusy(true);
    setOpMsg(null);
    setRisultato(null);
    try {
      const r = await op();
      setOpMsg(`${label}: ${r.message || "ok"}`);
      await fetchGitStatus();
    } catch (e: any) {
      setOpMsg(t("cfgUi.errorLabel", { label, message: String(e?.message ?? e) }));
    } finally {
      setBusy(false);
    }
  };

  const attachRepo = async () => {
    setAttaching(true);
    setAttachErr(null);
    try {
      await api.initProjectGit(attachUrl.trim() || undefined, attachKey || undefined);
      setAttachUrl("");
      setAttachKey("");
      await fetchGitStatus();
    } catch (e: any) {
      setAttachErr(String(e?.message ?? e));
    } finally {
      setAttaching(false);
    }
  };

  const createTag = async () => {
    const name = newTagName.trim();
    if (!name) return;
    setTagBusy(true);
    setTagErr(null);
    try {
      await api.createGitTag(name, newTagMsg.trim() || undefined);
      setShowTagForm(false);
      setNewTagName("");
      setNewTagMsg("");
      await fetchTags();
    } catch (e: any) {
      setTagErr(String(e?.message ?? e));
    } finally {
      setTagBusy(false);
    }
  };

  const pushTag = async (name: string) => {
    setTagBusy(true);
    setTagErr(null);
    try {
      await api.pushGitTag(name);
    } catch (e: any) {
      setTagErr(String(e?.message ?? e));
    } finally {
      setTagBusy(false);
    }
  };

  const deleteTag = async (name: string) => {
    if (!(await conferma({ testo: t("cfg.deleteTagConfirm", { name }), pericolo: true }))) return;
    setTagBusy(true);
    setTagErr(null);
    try {
      await api.deleteGitTag(name);
      await fetchTags();
    } catch (e: any) {
      setTagErr(String(e?.message ?? e));
    } finally {
      setTagBusy(false);
    }
  };

  // L'URL si cambia anche dopo l'aggancio: prima no, e un URL sbagliato (un
  // https copiato dal browser al posto del git@…) voleva dire rifare da zero.
  const [remoteDraft, setRemoteDraft] = useState("");
  useEffect(() => { setRemoteDraft(gitStatus?.remote_url ?? ""); }, [gitStatus?.remote_url]);
  const cambiaRemote = () =>
    runOp(async () => {
      const chiave = gitStatus?.ssh_key && sshKeys.includes(gitStatus.ssh_key) ? gitStatus.ssh_key : undefined;
      await api.initProjectGit(remoteDraft.trim(), chiave);
      return { message: remoteDraft.trim() };
    }, "Remote");

  // Chi firma i commit di questo progetto (26-09-2026: il primo commit di un
  // progetto di casa era uscito con l'identità globale, quella di lavoro).
  const [nomeAutore, setNomeAutore] = useState("");
  const [emailAutore, setEmailAutore] = useState("");
  useEffect(() => {
    setNomeAutore(gitStatus?.identita_locale ? gitStatus.author_name ?? "" : "");
    setEmailAutore(gitStatus?.identita_locale ? gitStatus.author_email ?? "" : "");
  }, [gitStatus?.identita_locale, gitStatus?.author_name, gitStatus?.author_email]);
  const salvaAutore = () =>
    runOp(async () => {
      await api.setGitIdentity(nomeAutore, emailAutore);
      return { message: nomeAutore.trim() || emailAutore.trim() ? `${nomeAutore.trim()} <${emailAutore.trim()}>` : t("cfgUi.gitIdentityGlobal") };
    }, t("cfgUi.gitIdentity"));

  const cambiaChiave = (k: string) =>
    runOp(async () => { await api.setGitSshKey(k || null); return { message: k || t("cfgUi.sshKeyDefault") }; }, t("cfgUi.sshKey"));

  /** Il menu della chiave. `attuale` fuori elenco (un `core.sshCommand` scritto
   *  a mano) resta visibile come voce a sé, così il menu non mente. */
  const selettoreChiave = (attuale: string, onChange: (k: string) => void, disabled: boolean) => (
    <label style={{ display: "flex", gap: 6, alignItems: "center", fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }} title={t("cfgUi.sshKeyHint")}>
      {t("cfgUi.sshKey")}:
      <select
        value={attuale}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value)}
        style={{ flex: 1, background: "var(--brand-bg, #020617)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "4px 6px", fontSize: 12 }}
      >
        <option value="">{t("cfgUi.sshKeyDefault")}</option>
        {attuale && !sshKeys.includes(attuale) && <option value={attuale}>{attuale}</option>}
        {sshKeys.map((k) => <option key={k} value={k}>{nomeChiave(k)}</option>)}
      </select>
    </label>
  );

  const card = {
    background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface, #1e293b)", borderRadius: 6,
    padding: "12px 14px", display: "flex", flexDirection: "column" as const, gap: 8,
  };

  const header = (
    <div style={{ fontSize: 12, fontWeight: 700, color: "var(--brand-text-subtle, #64748b)", letterSpacing: 1, marginBottom: 6 }}>
      {t("cfgUi.projectVersioning")}
    </div>
  );
  const intro = (
    <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", marginBottom: 10, lineHeight: 1.5 }}>
      <Trans i18nKey="cfgUi.versioningIntro" components={TRANS_COMP} />
    </div>
  );

  if (gitError) {
    return (
      <div>{header}{intro}<div style={{ color: "var(--brand-danger-soft, #fca5a5)", fontSize: 12 }}>Git: {gitError}</div></div>
    );
  }

  if (!gitStatus) {
    if (!checkedRepo) return null; // primo caricamento, non ancora sappiamo
    return (
      <div>
        {header}
        {intro}
        <div style={{ background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface, #1e293b)", borderRadius: 6, padding: "12px 14px", display: "flex", flexDirection: "column", gap: 8 }}>
          <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
            {t("cfgUi.thisProjectIsNotYet")}
          </div>
          <div style={{ display: "flex", gap: 6 }}>
            <input
              value={attachUrl}
              onChange={(e) => setAttachUrl(e.target.value)}
              placeholder={t("cfgUi.repositoryUrlOptionalEmptyFor")}
              style={{ flex: 1, background: "var(--brand-bg, #020617)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "5px 8px", fontSize: 12 }}
            />
            <button
              disabled={attaching}
              onClick={attachRepo}
              style={{ padding: "5px 12px", background: "var(--brand-primary, #3b82f6)", border: "none", borderRadius: 4, color: "var(--brand-on-primary, #fff)", fontSize: 12, cursor: attaching ? "wait" : "pointer" }}
            >
              {t("gitStoria.agganciaRepository")}
            </button>
          </div>
          {selettoreChiave(attachKey, setAttachKey, attaching)}
          <ChiaveProgetto inUso={attachKey === CHIAVE_PROGETTO} disabled={attaching}
            onGenerata={() => { ricaricaChiavi(); setAttachKey(CHIAVE_PROGETTO); }} />
          {attachErr && <div style={{ fontSize: 11, color: "var(--brand-danger-soft, #fca5a5)" }}>{attachErr}</div>}
        </div>
      </div>
    );
  }

  // Durante una prova il runtime rifiuta ogni scrittura (409): i bottoni che
  // scriverebbero si spengono, e il banner in cima dice come uscirne.
  const inProva = !!gitStatus.prova;
  // The last commit can change only while no remote branch has it. A runtime
  // older than the dev.15 does not say: then the section does not show.
  const ultimoModificabile = !!gitStatus.sha && gitStatus.head_published === false && !inProva;

  const commit = async () => {
    const message = commitMsg.trim();
    if (!message || busy) return;
    setBusy(true);
    setOpMsg(null);
    setRisultato(null);
    try {
      const r = await api.commitProject(message);
      setCommitMsg("");
      setRisultato({ summary: r.summary ?? null, warnings: r.warnings ?? [] });
      await fetchGitStatus();
    } catch (e: any) {
      setOpMsg(t("cfgUi.errorLabel", { label: "Commit", message: String(e?.message ?? e) }));
    } finally {
      setBusy(false);
    }
  };

  /** The error of the last-commit commands: a 409 is a commit someone
   *  published meanwhile, and it is said in words. */
  const erroreUltimo = (e: any) =>
    e?.status === 409 || String(e?.message).includes("already published")
      ? t("gitFlusso.giaPubblicato")
      : t("cfgUi.errorLabel", { label: "Git", message: String(e?.message ?? e) });

  const correggiMessaggio = async () => {
    const message = (amendMsg ?? "").trim();
    if (!message || busy) return;
    setBusy(true);
    setOpMsg(null);
    setRisultato(null);
    try {
      const r = await api.amendCommit(message);
      setAmendMsg(null);
      setOpMsg(t("gitFlusso.messaggioCorretto", { sha: r.summary.sha }));
      await fetchGitStatus();
    } catch (e: any) {
      setOpMsg(erroreUltimo(e));
      await fetchGitStatus();
    } finally {
      setBusy(false);
    }
  };

  const annullaCommit = async () => {
    if (!(await conferma({ testo: t("gitFlusso.annullaConferma", { message: gitStatus.message }), si: t("gitFlusso.annulla") }))) return;
    setBusy(true);
    setOpMsg(null);
    setRisultato(null);
    try {
      await api.undoCommit();
      setOpMsg(t("gitFlusso.annullato"));
      await fetchGitStatus();
    } catch (e: any) {
      setOpMsg(erroreUltimo(e));
      await fetchGitStatus();
    } finally {
      setBusy(false);
    }
  };

  const dateStr = gitStatus.commit_date
    ? new Date(gitStatus.commit_date).toLocaleString("it-IT", { dateStyle: "short", timeStyle: "short" })
    : "—";

  const titoloSezione = (testo: string) => (
    <div style={{ fontSize: 11, fontWeight: 700, color: "var(--brand-text-subtle, #64748b)", letterSpacing: 1, textTransform: "uppercase" }}>{testo}</div>
  );
  const pulsante = (colore: string, testoColore: string) => ({
    padding: "6px 12px", background: colore, border: "none", borderRadius: 4, color: testoColore, fontSize: 12,
    cursor: busy ? "not-allowed" : "pointer", opacity: busy ? 0.6 : 1,
  });
  const pulsanteSobrio = {
    padding: "5px 10px", background: "var(--brand-surface, #1e293b)", color: "var(--brand-text-2, #cbd5e1)",
    border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, fontSize: 12, cursor: busy ? "not-allowed" : "pointer",
  } as const;
  const campoTesto = {
    width: "100%", boxSizing: "border-box" as const, background: "var(--brand-bg, #020617)", color: "var(--brand-text, #e2e8f0)",
    border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "6px 8px", fontSize: 12,
    fontFamily: "inherit", resize: "vertical" as const,
  };
  /** Enter goes to a new line; Ctrl+Enter (or Cmd+Enter) runs `azione`. An
   *  Enter pressed too soon recorded «Update to 2» (collaudo of the dev.13). */
  const ctrlInvio = (azione: () => void) => (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      azione();
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <div>{header}{intro}</div>

      {/* 1. Lo stato, in una riga */}
      <div data-testid="git-stato" style={{ ...card, flexDirection: "row", flexWrap: "wrap", alignItems: "baseline", gap: "4px 12px", fontSize: 12 }}>
        <span style={{ color: "var(--hmi-select-text, #93c5fd)", fontWeight: 700 }}>{gitStatus.branch}</span>
        {gitStatus.sha ? (
          <span style={{ color: "var(--brand-text-muted, #94a3b8)", flex: 1, minWidth: 200 }}>
            <code style={{ color: "var(--brand-text, #e2e8f0)" }}>{gitStatus.sha}</code> «{gitStatus.message}»
            <span style={{ color: "var(--brand-text-subtle, #64748b)" }}> — {gitStatus.author}, {dateStr}</span>
          </span>
        ) : (
          <span style={{ color: "var(--hmi-warning-text, #fb923c)", flex: 1 }}>{t("cfgUi.gitNoCommits")}</span>
        )}
        <span style={{ color: gitStatus.clean ? "var(--hmi-success-text, #34d399)" : "var(--hmi-warning-text, #fb923c)" }}>
          {gitStatus.clean ? t("gitFlusso.pulito") : t("gitFlusso.fileCambiati", { n: modifiche?.length ?? "…" })}
        </span>
        {gitStatus.remote_url && (
          <span style={{ color: gitStatus.unpushed_commits > 0 ? "var(--hmi-warning-text, #fb923c)" : "var(--brand-text-subtle, #64748b)" }}>
            {t("gitFlusso.daPubblicare", { n: gitStatus.unpushed_commits })}
          </span>
        )}
      </div>

      {/* 2. Registra una versione */}
      <div style={card}>
        {titoloSezione(t("gitFlusso.registra"))}
        {!gitStatus.clean && modifiche && modifiche.length > 0 && (
          <div data-testid="git-modifiche" style={{ display: "flex", flexWrap: "wrap", gap: 4, maxHeight: 96, overflow: "auto" }}>
            {modifiche.map((f) => (
              <code key={f.path} role="button" tabIndex={0} data-testid="git-modifica" title={t("gitFlusso.vediDiff")}
                onClick={() => setOpenUncommitted((o) => ({ path: f.path, n: (o?.n ?? 0) + 1 }))}
                onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); setOpenUncommitted((o) => ({ path: f.path, n: (o?.n ?? 0) + 1 })); } }}
                style={{ fontSize: 11, padding: "1px 6px", borderRadius: 3, background: "var(--brand-surface, #1e293b)", color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" }}>
                <span style={{ color: f.status === "D" ? "var(--brand-danger-soft, #fca5a5)" : f.status === "M" ? "var(--hmi-warning-text, #fbbf24)" : "var(--hmi-success-text, #34d399)", fontWeight: 700 }}>
                  {f.status === "?" ? "A" : f.status}
                </span>{" "}{f.path}
              </code>
            ))}
          </div>
        )}
        {gitStatus.clean && !risultato && (
          <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>{t("gitFlusso.nienteDaRegistrare")}</div>
        )}
        {!gitStatus.clean && (
          <>
            <textarea
              data-testid="git-messaggio"
              value={commitMsg}
              rows={2}
              disabled={busy || inProva}
              onChange={(e) => setCommitMsg(e.target.value)}
              onKeyDown={ctrlInvio(() => void commit())}
              placeholder={t("gitFlusso.messaggioPh")}
              style={campoTesto}
            />
            <div>
              <button type="button" disabled={busy || inProva || !commitMsg.trim()} onClick={() => void commit()} title={t("gitAiuto.commit")}
                style={pulsante("var(--brand-success, #22c55e)", "var(--brand-on-success, #fff)")}>
                <Icona emoji="💾" color="currentColor" /> Commit
              </button>
            </div>
          </>
        )}
        {risultato?.summary && (
          <div data-testid="git-riassunto" style={{ fontSize: 12, color: "var(--hmi-success-text, #34d399)" }}>
            ✓ {t("gitFlusso.riassunto", { sha: risultato.summary.sha, a: risultato.summary.added.length, m: risultato.summary.modified.length, d: risultato.summary.deleted.length })}
            <details style={{ color: "var(--brand-text-muted, #94a3b8)", marginTop: 4 }}>
              <summary style={{ cursor: "pointer", userSelect: "none" }}>{t("gitFlusso.fileDelCommit")}</summary>
              <div style={{ fontFamily: FONT_IDE_MONO, fontSize: 11, maxHeight: 160, overflow: "auto", marginTop: 4 }}>
                {risultato.summary.added.map((f) => <div key={"a" + f}>A {f}</div>)}
                {risultato.summary.modified.map((f) => <div key={"m" + f}>M {f}</div>)}
                {risultato.summary.deleted.map((f) => <div key={"d" + f}>D {f}</div>)}
              </div>
            </details>
          </div>
        )}
        {risultato?.warnings.map((w) => (
          <div key={w} style={{ fontSize: 11, color: "var(--hmi-warning-text, #fb923c)", whiteSpace: "pre-wrap" }}>{w}</div>
        ))}
      </div>

      {/* 3. L'ultimo commit, finché non è pubblicato */}
      {ultimoModificabile && (
        <div data-testid="git-ultimo" style={card}>
          {titoloSezione(t("gitFlusso.ultimo"))}
          {amendMsg === null ? (
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button type="button" disabled={busy} onClick={() => { setAmendMsg(gitStatus.message); setOpMsg(null); }} title={t("gitAiuto.correggi")} style={pulsanteSobrio}>
                ✎ {t("gitFlusso.correggi")}
              </button>
              <button type="button" disabled={busy} onClick={() => void annullaCommit()} title={t("gitAiuto.annulla")} style={pulsanteSobrio}>
                ↶ {t("gitFlusso.annulla")}
              </button>
            </div>
          ) : (
            <>
              <textarea
                data-testid="git-messaggio-corretto"
                value={amendMsg}
                rows={2}
                autoFocus
                disabled={busy}
                onChange={(e) => setAmendMsg(e.target.value)}
                onKeyDown={ctrlInvio(() => void correggiMessaggio())}
                style={campoTesto}
              />
              <div style={{ display: "flex", gap: 8 }}>
                <button type="button" disabled={busy || !amendMsg.trim() || amendMsg.trim() === gitStatus.message} onClick={() => void correggiMessaggio()}
                  style={pulsante("var(--brand-success, #22c55e)", "var(--brand-on-success, #fff)")}>
                  {t("gitFlusso.salvaMessaggio")}
                </button>
                <button type="button" onClick={() => setAmendMsg(null)} style={pulsanteSobrio}>{t("common.cancel")}</button>
              </div>
            </>
          )}
        </div>
      )}

      {/* 4. Pubblica e scarica */}
      {gitStatus.remote_url && (
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button
            type="button"
            disabled={busy || inProva}
            onClick={async () => {
              if (await conferma({ testo: t("cfg.gitPushConfirm"), si: t("gitFlusso.pubblica") })) {
                runOp(() => api.pushProject(), t("gitFlusso.pubblica"));
              }
            }}
            title={t("gitAiuto.push")}
            style={{ ...pulsante("var(--hmi-accent, #7c3aed)", "var(--hmi-on-accent, #fff)"), flex: 1, minWidth: 140 }}
          >
            ↑ {t("gitFlusso.pubblica")}{gitStatus.unpushed_commits > 0 ? ` (${gitStatus.unpushed_commits})` : ""}
          </button>
          <button
            type="button"
            disabled={busy || inProva}
            onClick={() => runOp(() => api.triggerDeploy(), t("gitFlusso.scarica"))}
            title={t("gitAiuto.deploy")}
            style={{ ...pulsanteSobrio, flex: 1, minWidth: 140, padding: "6px 12px" }}
          >
            ↓ {t("gitFlusso.scarica")}
          </button>
        </div>
      )}

      {opMsg && (
        <div style={{ fontSize: 12, color: opMsg.startsWith(t("cfgUi.error")) || opMsg === t("gitFlusso.giaPubblicato") ? "var(--brand-danger-soft, #fca5a5)" : "var(--hmi-success-text, #34d399)", whiteSpace: "pre-wrap" }}>
          {opMsg}
        </div>
      )}

      {/* 5. Storia e tag */}
      <GitStoria versione={`${gitStatus.sha}|${gitStatus.clean}`} pulito={gitStatus.clean} inProva={inProva}
        changed={modifiche?.length} open={openUncommitted} />

      <div style={card}>
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <span style={{ fontSize: 11, fontWeight: 700, color: "var(--brand-text-subtle, #64748b)", letterSpacing: 1, flex: 1 }}>TAG</span>
          <button type="button" disabled={tagBusy} onClick={() => setShowTagForm((v) => !v)} style={{ ...pulsanteSobrio, cursor: tagBusy ? "wait" : "pointer" }}>
            {t("cfgUi.newTag")}
          </button>
        </div>
        {showTagForm && (
          <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
            <input value={newTagName} onChange={(e) => setNewTagName(e.target.value)} placeholder={t("gitStoria.tagNomePh")}
              style={{ ...campoTesto, flex: 1, minWidth: 120, width: "auto" }} />
            <input value={newTagMsg} onChange={(e) => setNewTagMsg(e.target.value)} placeholder={t("gitStoria.tagMessaggioPh")}
              style={{ ...campoTesto, flex: 2, minWidth: 160, width: "auto" }} />
            <button type="button" disabled={tagBusy || !newTagName.trim()} onClick={createTag}
              style={pulsante("var(--brand-success, #22c55e)", "var(--brand-on-success, #fff)")}>{t("common.save")}</button>
            <button type="button" onClick={() => { setShowTagForm(false); setNewTagName(""); setNewTagMsg(""); }} style={pulsanteSobrio}>✕</button>
          </div>
        )}
        {tagErr && <div style={{ fontSize: 11, color: "var(--brand-danger-soft, #fca5a5)" }}>{tagErr}</div>}
        {tags === null ? (
          <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>{t("cfgUi.loading2")}</div>
        ) : tags.length === 0 ? (
          <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)", fontStyle: "italic" }}>{t("cfgUi.noTags")}</div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            {tags.map((name) => (
              <div key={name} style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <code style={{ flex: 1, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)" }}>{name}</code>
                {gitStatus.remote_url && (
                  <button type="button" disabled={tagBusy} onClick={() => pushTag(name)}
                    style={{ padding: "3px 10px", background: "var(--hmi-accent, #7c3aed)", border: "none", borderRadius: 3, color: "var(--hmi-on-accent, #fff)", fontSize: 11, cursor: tagBusy ? "wait" : "pointer" }}
                  >↑ {t("gitFlusso.pubblica")}</button>
                )}
                <button type="button" disabled={tagBusy} onClick={() => deleteTag(name)}
                  style={{ padding: "3px 10px", background: "transparent", color: "var(--brand-danger-soft, #fca5a5)", border: "1px solid var(--brand-danger-bg, #7f1d1d)", borderRadius: 3, cursor: tagBusy ? "wait" : "pointer", fontSize: 11 }}
                >{t("common.delete")}</button>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* 6. Le impostazioni del repository, che si fanno una volta */}
      <details style={card}>
        <summary style={{ cursor: "pointer", userSelect: "none", fontSize: 11, fontWeight: 700, color: "var(--brand-text-subtle, #64748b)", letterSpacing: 1, textTransform: "uppercase" }}>
          {t("gitFlusso.impostazioni")}
        </summary>
        <div style={{ display: "flex", flexDirection: "column", gap: 8, marginTop: 8 }}>
          <div style={{ display: "flex", gap: 6 }}>
            <input
              value={remoteDraft}
              onChange={(e) => setRemoteDraft(e.target.value)}
              placeholder={t("cfgUi.repositoryUrlOptionalEmptyFor")}
              title={t("gitAiuto.url")}
              style={{ ...campoTesto, flex: 1, width: "auto", fontFamily: FONT_IDE_MONO, fontSize: 11 }}
            />
            <button type="button" disabled={busy || !remoteDraft.trim() || remoteDraft.trim() === (gitStatus.remote_url ?? "")} onClick={cambiaRemote} style={pulsanteSobrio}>
              {t("cfgUi.gitSetRemote")}
            </button>
          </div>
          {selettoreChiave(gitStatus.ssh_key ?? "", cambiaChiave, busy || inProva)}
          <ChiaveProgetto inUso={gitStatus.ssh_key === CHIAVE_PROGETTO} disabled={busy || inProva}
            onUsa={() => cambiaChiave(CHIAVE_PROGETTO)} onGenerata={ricaricaChiavi} />
          <div style={{ display: "flex", gap: 6, alignItems: "center", flexWrap: "wrap", fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>
            <span title={t("cfgUi.gitIdentityHint")}>{t("cfgUi.gitIdentity")}:</span>
            <input value={nomeAutore} onChange={(e) => setNomeAutore(e.target.value)}
              placeholder={gitStatus.identita_locale ? t("cfgUi.gitIdentityName") : (gitStatus.author_name ?? t("cfgUi.gitIdentityName"))}
              style={{ ...campoTesto, flex: 1, minWidth: 120, width: "auto" }} />
            <input value={emailAutore} onChange={(e) => setEmailAutore(e.target.value)}
              placeholder={gitStatus.identita_locale ? "email" : (gitStatus.author_email ?? "email")}
              style={{ ...campoTesto, flex: 1, minWidth: 160, width: "auto" }} />
            <button type="button" disabled={busy || inProva} onClick={salvaAutore} style={pulsanteSobrio}>{t("common.save")}</button>
            {!gitStatus.identita_locale && (
              <span style={{ width: "100%", fontSize: 11 }}>
                {t("cfgUi.gitIdentityInherited", { who: `${gitStatus.author_name ?? "?"} <${gitStatus.author_email ?? "?"}>` })}
              </span>
            )}
          </div>
        </div>
      </details>

      {/* 7. La zona di pericolo: il Rollback di prima, che butta anche le modifiche */}
      {gitStatus.sha && (
        <details style={{ ...card, borderColor: "var(--brand-danger-bg, #7f1d1d)" }}>
          <summary style={{ cursor: "pointer", userSelect: "none", fontSize: 11, fontWeight: 700, color: "var(--brand-danger-soft, #fca5a5)", letterSpacing: 1, textTransform: "uppercase" }}>
            {t("gitFlusso.pericolo")}
          </summary>
          <div style={{ marginTop: 8 }}>
            <button
              type="button"
              disabled={busy || inProva}
              onClick={async () => {
                // Se l'ultimo commit è già sul remote, toglierlo qui fa divergere
                // le due storie: il Push dopo verrà rifiutato. Va detto prima.
                const pubblicato = gitStatus.head_published ?? (!!gitStatus.remote_url && gitStatus.unpushed_commits === 0);
                const testo = t("cfg.gitResetConfirm", { message: gitStatus.message })
                  + (pubblicato ? "\n\n" + t("cfg.gitResetConfirmPubblicato") : "");
                if (await conferma({ testo, pericolo: true, si: t("gitFlusso.scarta") })) runOp(() => api.triggerRollback(), t("gitFlusso.scarta"));
              }}
              title={t("gitAiuto.rollback")}
              style={pulsante("var(--brand-danger, #ef4444)", "var(--brand-on-danger, #fff)")}
            >
              {t("gitFlusso.scarta")}
            </button>
          </div>
        </details>
      )}

      <details style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>
        <summary style={{ cursor: "pointer", userSelect: "none" }}>ⓘ {t("gitAiuto.titolo")}</summary>
        <dl style={{ margin: "6px 0 0", display: "grid", gridTemplateColumns: "max-content 1fr", gap: "4px 10px", lineHeight: 1.45 }}>
          {(["commit", "correggi", "annulla", "push", "deploy", "rollback", "url", "chiave", "autore", "prova", "riparti", "fork", "tag"] as const).map((k) => (
            <React.Fragment key={k}>
              <dt style={{ color: "var(--brand-text-2, #cbd5e1)", fontWeight: 600 }}>{t(`gitAiuto.nome.${k}`)}</dt>
              <dd style={{ margin: 0 }}>{t(`gitAiuto.${k}`)}</dd>
            </React.Fragment>
          ))}
        </dl>
      </details>
    </div>
  );
}
