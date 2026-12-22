import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, type Azienda } from "@/api/client";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import { errore, pulsante, pulsanteSecondario, scheda, titoletto } from "@/ui/base";

/** The sign-ups that wait for the approval. */
export const waitingSignUps = (all: Azienda[]) =>
  all.filter((a) => a.personale && a.stato === "in_prova");

/**
 * On top of every section of the console (maintainer, 07-12-2026): a sign-up
 * cannot sign in before the answer, so the answer must not be buried in the
 * list of companies. Nothing is drawn when nobody waits.
 */
export function WaitingSignUps({ onChanged }: { onChanged: () => void }) {
  const { t, i18n } = useTranslation();
  const [waiting, setWaiting] = useState<Azienda[]>([]);
  const [busy, setBusy] = useState<number | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const load = useCallback(() => {
    api.amministrazioneAziende()
      .then((all) => setWaiting(waitingSignUps(all)))
      .catch((e: unknown) => setErr(e instanceof Error ? e.message : String(e)));
  }, []);
  useEffect(load, [load]);

  const act = async (id: number, action: () => Promise<unknown>) => {
    setErr(null);
    setBusy(id);
    try {
      await action();
      onChanged();
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
      load();
    }
  };

  const reject = async (a: Azienda) => {
    const yes = await conferma({
      testo: t("console.waiting.rejectConfirm", { name: a.nome }),
      pericolo: true,
      si: t("console.waiting.reject"),
    });
    if (yes) await act(a.id, () => api.rejectSignUp(a.id));
  };

  if (waiting.length === 0 && !err) return null;

  return (
    <section
      data-testid="waiting-sign-ups"
      style={{ ...scheda, marginBottom: 18, borderColor: "var(--brand-warning-soft, #fbbf24)" }}
    >
      <div style={{ ...titoletto, marginBottom: 8 }}>
        {t("console.waiting.title", { count: waiting.length })}
      </div>
      {err && <div style={{ ...errore, marginBottom: 8 }}>{err}</div>}
      {waiting.map((a) => (
        <div
          key={a.id}
          style={{
            display: "flex", flexWrap: "wrap", alignItems: "center", gap: 10, padding: "8px 0",
            borderTop: "1px solid var(--brand-surface-2, #334155)",
          }}
        >
          <span style={{ flex: "1 1 220px", fontSize: 14, overflowWrap: "anywhere" }}>{a.nome}</span>
          <span style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
            {new Date(a.creata_ms).toLocaleDateString(i18n.language)}
          </span>
          <button
            type="button"
            disabled={busy !== null}
            style={pulsante(busy === null)}
            onClick={() => act(a.id, () => api.amministrazioneModificaAzienda(a.id, { stato: "approvata" }))}
          >
            {t("console.waiting.approve")}
          </button>
          <button
            type="button"
            disabled={busy !== null}
            style={{ ...pulsanteSecondario, padding: "7px 14px", fontSize: 13 }}
            onClick={() => reject(a)}
          >
            {t("console.waiting.reject")}
          </button>
        </div>
      ))}
    </section>
  );
}
