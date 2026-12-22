import { useCallback, useEffect, useState, type CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import {
  api, type Azienda, type InCestino,
  type RiepilogoCestinoAzienda, type RiepilogoCestinoUtente,
} from "@/api/client";
import { avviso, campo, errore as stileErrore, pulsante, riga, titoletto, TEXT_SCALE } from "@/ui/base";

/**
 * The trash of the console (11-12-2026, plan
 * `docs/plans/2026-12-11-console-aziende-numeri-schede-cestino.md`, phases C and D).
 *
 * A company or a user does not go away at once: it waits 30 days in the trash,
 * with its projects, and a tap brings it back. Only the platform administrator
 * sees these sections: the server routes are platform routes.
 */

const DAY_MS = 86_400_000;

/** Whole days left before the deletion, never below 0. */
export function daysLeft(c: NonNullable<InCestino>, now = Date.now()): number {
  return Math.max(0, Math.ceil((c.expires_ms - now) / DAY_MS));
}

const dangerButton = (on: boolean): CSSProperties => ({
  ...pulsante(on),
  ...(on ? { background: "var(--brand-danger, #b91c1c)", color: "var(--brand-on-primary, #fff)" } : {}),
});

const note: CSSProperties = {
  fontSize: TEXT_SCALE.detail,
  color: "var(--brand-text-subtle, #64748b)",
  margin: "0 0 8px",
  lineHeight: 1.4,
};

const done: CSSProperties = {
  ...avviso,
  color: "var(--brand-success-soft, #86efac)",
  background: "var(--hmi-success-bg, #14532d33)",
};

/** «In the trash since …, deleted for good on …», with the restore button. */
function InTheTrash({
  c, testid, withUser, onRestore,
}: { c: NonNullable<InCestino>; testid: string; withUser?: boolean; onRestore: () => Promise<void> }) {
  const { t, i18n } = useTranslation();
  const [busy, setBusy] = useState(false);
  const date = (ms: number) => new Date(ms).toLocaleDateString(i18n.language);
  return (
    <div data-testid={testid}>
      <div style={{ ...stileErrore, marginBottom: 10 }}>
        {t("console.cestino.dal", { data: date(c.since_ms), chi: c.by })}
        <br />
        <strong>{t("console.cestino.scade", { data: date(c.expires_ms), giorni: daysLeft(c) })}</strong>
      </div>
      {withUser && <p style={note}>{t("console.cestino.conUtente")}</p>}
      <button
        data-testid={`${testid}-restore`}
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          try { await onRestore(); } finally { setBusy(false); }
        }}
        style={pulsante(!busy)}
      >
        {t("console.cestino.ripristina")}
      </button>
    </div>
  );
}

/**
 * The «Delete» tab of a company. It shows what goes with the company, offers
 * to move the projects to another company first, and asks for the name typed
 * again. `onChanged` reloads the list: the status column shows the trash.
 */
export function EliminaAzienda({
  azienda, aziende, onChanged,
}: { azienda: Azienda; aziende: Azienda[]; onChanged: () => Promise<void> | void }) {
  const { t } = useTranslation();
  const [summary, setSummary] = useState<RiepilogoCestinoAzienda | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [move, setMove] = useState(false);
  const [target, setTarget] = useState<number | "">("");
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);

  const load = useCallback(async () => {
    setErr(null);
    try {
      setSummary(await api.aziendaCestinoRiepilogo(azienda.id));
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  }, [azienda.id]);

  useEffect(() => {
    setSummary(null);
    setMove(false);
    setTarget("");
    setTyped("");
    setResult(null);
    void load();
  }, [load]);

  if (err && !summary) return <div style={stileErrore}>{err}</div>;
  if (!summary) return <div style={note}>…</div>;

  const restore = async () => {
    setErr(null);
    try {
      const r = await api.aziendaRipristina(azienda.id);
      setResult(t("console.cestino.ripristinata", { n: r.progetti_ripristinati }));
      await onChanged();
      await load();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  if (summary.cestino) {
    return (
      <>
        {result && <div style={{ ...done, marginBottom: 10 }}>{result}</div>}
        {err && <div style={{ ...stileErrore, marginBottom: 10 }}>{err}</div>}
        <InTheTrash c={summary.cestino} testid="company-in-trash" withUser={!!summary.cestino.with_user} onRestore={restore} />
      </>
    );
  }

  const live = summary.progetti.filter((p) => !p.cestino);
  const targets = aziende.filter((a) => a.id !== azienda.id && !a.cestino);
  const nameOk = typed.trim() === azienda.nome.trim();
  const ready = nameOk && !busy && (!move || target !== "");

  const go = async () => {
    if (!ready) return;
    setErr(null);
    setBusy(true);
    try {
      const r = await api.aziendaNelCestino(azienda.id, typed, move && target !== "" ? target : undefined);
      setResult(
        move
          ? t("console.cestino.spostatiECestinata", { n: r.progetti_spostati.length, p: r.pannelli_spostati.length })
          : t("console.cestino.cestinata", { n: r.progetti_nel_cestino }),
      );
      setTyped("");
      await onChanged();
      await load();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div data-testid="company-delete">
      {result && <div style={{ ...done, marginBottom: 10 }}>{result}</div>}
      <p style={note}>{t("console.cestino.aziendaNota")}</p>

      <div style={titoletto}>{t("console.cestino.contenuto")}</div>
      <ul style={{ margin: "0 0 12px", paddingLeft: 18, fontSize: TEXT_SCALE.text, lineHeight: 1.6 }} data-testid="company-delete-summary">
        <li>
          {t("console.cestino.utenti", { count: summary.utenti.length })}
          {summary.utenti.length > 0 && <span style={{ color: "var(--brand-text-muted, #94a3b8)" }}> — {summary.utenti.join(", ")}</span>}
        </li>
        <li>
          {t("console.cestino.progetti", { count: live.length })}
          {live.length > 0 && <span style={{ color: "var(--brand-text-muted, #94a3b8)" }}> — {live.map((p) => p.nome).join(", ")}</span>}
        </li>
        {summary.pannelli !== null && <li>{t("console.cestino.pannelli", { count: summary.pannelli })}</li>}
        {!!summary.aperti && <li style={{ color: "var(--brand-warning-soft, #fbbf24)" }}>{t("console.cestino.aperti", { count: summary.aperti })}</li>}
      </ul>
      {summary.utenti.length > 0 && <p style={note}>{t("console.cestino.utentiNota")}</p>}

      {live.length > 0 && (
        <div style={riga}>
          <div style={titoletto}>{t("console.cestino.progettiDove")}</div>
          <label style={{ display: "flex", gap: 8, alignItems: "center", fontSize: 13, marginBottom: 6 }}>
            <input type="radio" name="company-projects" checked={!move} onChange={() => setMove(false)} data-testid="company-delete-keep" />
            {t("console.cestino.progettiNelCestino")}
          </label>
          <label style={{ display: "flex", gap: 8, alignItems: "center", fontSize: 13, marginBottom: 6 }}>
            <input type="radio" name="company-projects" checked={move} onChange={() => setMove(true)} data-testid="company-delete-move" />
            {t("console.cestino.progettiSposta")}
          </label>
          {move && (
            <select
              data-testid="company-delete-target"
              value={target === "" ? "" : String(target)}
              onChange={(e) => setTarget(e.target.value === "" ? "" : Number(e.target.value))}
              style={campo}
            >
              <option value="">{t("console.cestino.scegliAzienda")}</option>
              {targets.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.nome}{a.implicita ? ` (${t("console.aziende.implicita")})` : ""}
                </option>
              ))}
            </select>
          )}
          {summary.pannelli !== null && summary.pannelli > 0 && (
            <p style={{ ...note, marginTop: 6 }}>
              {move ? t("console.cestino.pannelliSeguono") : t("console.cestino.pannelliRestano")}
            </p>
          )}
        </div>
      )}

      <div style={riga}>
        <label style={titoletto}>{t("console.cestino.scriviNome", { nome: azienda.nome })}</label>
        <input
          data-testid="company-delete-confirm"
          value={typed}
          onChange={(e) => setTyped(e.target.value)}
          placeholder={azienda.nome}
          style={campo}
          autoComplete="off"
        />
      </div>
      {err && <div style={{ ...stileErrore, marginBottom: 10 }}>{err}</div>}
      <button data-testid="company-delete-go" disabled={!ready} onClick={go} style={dangerButton(ready)}>
        {busy ? "…" : move ? t("console.cestino.spostaECestina") : t("console.cestino.cestinaAzienda")}
      </button>
    </div>
  );
}

/**
 * The deletion of a user, at the end of the People form. The user is
 * deactivated for 30 days; the companies where the user is the only member go
 * to the trash with the user, and come back with the user.
 */
export function EliminaUtente({ id, email, onChanged }: { id: number; email: string; onChanged: () => Promise<void> | void }) {
  const { t } = useTranslation();
  const [summary, setSummary] = useState<RiepilogoCestinoUtente | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [openForm, setOpenForm] = useState(false);

  const load = useCallback(async () => {
    try {
      setSummary(await api.utenteCestinoRiepilogo(id));
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  }, [id]);

  useEffect(() => {
    setSummary(null);
    setTyped("");
    setResult(null);
    setErr(null);
    setOpenForm(false);
    void load();
  }, [load]);

  if (!summary) return err ? <div style={stileErrore}>{err}</div> : null;

  const restore = async () => {
    setErr(null);
    try {
      const r = await api.utenteRipristina(id);
      setResult(t("console.cestino.utenteRipristinato", { n: r.aziende }));
      await onChanged();
      await load();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  };

  const box: CSSProperties = {
    marginTop: 18,
    paddingTop: 12,
    borderTop: "1px solid var(--brand-surface-2, #334155)",
  };

  if (summary.cestino) {
    return (
      <div style={box}>
        <div style={titoletto}>{t("console.cestino.utenteTitolo")}</div>
        {result && <div style={{ ...done, marginBottom: 10 }}>{result}</div>}
        {err && <div style={{ ...stileErrore, marginBottom: 10 }}>{err}</div>}
        <InTheTrash c={summary.cestino} testid="user-in-trash" onRestore={restore} />
      </div>
    );
  }

  if (summary.amministratore_piattaforma) {
    return (
      <div style={box}>
        <div style={titoletto}>{t("console.cestino.utenteTitolo")}</div>
        <p style={note}>{t("console.cestino.utentePiattaforma")}</p>
      </div>
    );
  }

  const ready = typed.trim().toLowerCase() === email.trim().toLowerCase() && !busy;
  const go = async () => {
    if (!ready) return;
    setErr(null);
    setBusy(true);
    try {
      const r = await api.utenteNelCestino(id, typed);
      setResult(t("console.cestino.utenteCestinato", { n: r.aziende.length, p: r.progetti_nel_cestino }));
      setTyped("");
      await onChanged();
      await load();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={box} data-testid="user-delete">
      <div style={titoletto}>{t("console.cestino.utenteTitolo")}</div>
      {result && <div style={{ ...done, marginBottom: 10 }}>{result}</div>}
      {!openForm ? (
        <button data-testid="user-delete-open" onClick={() => setOpenForm(true)} style={pulsante(true)}>
          {t("console.cestino.cestinaUtente")}…
        </button>
      ) : (
        <>
          <p style={note}>{t("console.cestino.utenteNota")}</p>
          {summary.aziende_con_lui.length > 0 ? (
            <>
              <div style={{ ...avviso, marginBottom: 8 }}>{t("console.cestino.utenteAziende")}</div>
              <ul style={{ margin: "0 0 10px", paddingLeft: 18, fontSize: TEXT_SCALE.text, lineHeight: 1.6 }} data-testid="user-delete-companies">
                {summary.aziende_con_lui.map((c) => (
                  <li key={c.id}>
                    {c.nome} — {t("console.cestino.progetti", { count: c.progetti })}
                    {c.pannelli !== null && <>, {t("console.cestino.pannelli", { count: c.pannelli })}</>}
                  </li>
                ))}
              </ul>
            </>
          ) : (
            <p style={note}>{t("console.cestino.utenteNessunaAzienda")}</p>
          )}
          <div style={riga}>
            <label style={titoletto}>{t("console.cestino.scriviEmail", { email })}</label>
            <input
              data-testid="user-delete-confirm"
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
              placeholder={email}
              style={campo}
              autoComplete="off"
            />
          </div>
          {err && <div style={{ ...stileErrore, marginBottom: 10 }}>{err}</div>}
          <div style={{ display: "flex", gap: 8 }}>
            <button data-testid="user-delete-go" disabled={!ready} onClick={go} style={dangerButton(ready)}>
              {busy ? "…" : t("console.cestino.cestinaUtente")}
            </button>
            <button onClick={() => { setOpenForm(false); setTyped(""); }} style={pulsante(true)}>
              {t("console.persone.annulla")}
            </button>
          </div>
        </>
      )}
    </div>
  );
}
