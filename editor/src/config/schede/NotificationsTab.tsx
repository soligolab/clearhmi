import { CampoPassword } from "@/components/CampoPassword";
import { useEffect, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { api } from "@/api/client";
import type { CanaliEvento, Destinatario, NotificationConfig, Reperibile, SmtpConfig, TabellaEventi, TelegramConfig, TwilioConfig } from "@/types";
import { TABELLA_PREDEFINITA } from "@/types";
import { DestinatariEmail } from "@/config/DestinatariEmail";
import { useAppStore } from "@/store";
import { TRANS_COMP, S, MASKED, SaveBar } from "@/config/comuni";
import { CampoNumero } from "@/components/CampoNumero";
import { FONT_IDE_MONO } from "@/ui/fontIde";

// ── Notifications tab ─────────────────────────────────────────────────────────

function emptySmtp(): SmtpConfig {
  return { host: "", from: "", port: 587, starttls: true };
}

export function NotificationsTab() {
  const { t } = useTranslation();
  const storeProject = useAppStore((s) => s.project);
  const updateProjectNotifications = useAppStore((s) => s.updateProjectNotifications);
  const initial = storeProject?.notifications ?? null;

  const [enabled, setEnabled] = useState<boolean>(initial?.smtp != null);
  const [smtp, setSmtp] = useState<SmtpConfig>(initial?.smtp ?? emptySmtp());
  const [tgEnabled, setTgEnabled] = useState<boolean>(initial?.telegram != null);
  const [tg, setTg] = useState<TelegramConfig>(initial?.telegram ?? { bot_token: "", chat_ids: [] });
  // Q57 — in che lingua parla una notifica. Dal 30-09-2026 quei tre campi si
  // scelgono in **Lingue**, su richiesta del maintainer: sono una scelta di
  // lingua, e lì stanno con le altre. Vivono però nella stessa sezione del
  // progetto che salva questa scheda, quindi qui non si tengono in uno stato
  // locale — si rileggono **dallo store al momento del salvataggio** (vedi
  // `handleSave`). Tenerli in uno stato preso al mount vorrebbe dire
  // riscrivere sopra, con i valori di prima, quello che intanto Lingue ha
  // cambiato: è la forma esatta del difetto già pagato qui, un salvataggio
  // che cancella ciò che la scheda non sa di avere.
  // 29-09-2026: i destinatari email di progetto e la tabella eventi × canali.
  // Stanno nel payload **sempre**, come le lingue: il difetto già pagato qui
  // era un salvataggio che cancellava ciò che la scheda non rimandava.
  const [destinatari, setDestinatari] = useState<Destinatario[]>(initial?.destinatari_email ?? []);
  const [eventi, setEventi] = useState<TabellaEventi>({ ...TABELLA_PREDEFINITA, ...(initial?.eventi ?? {}) });
  // P4 (26-10-2026): Twilio, reperibili e attesa dell'escalation.
  const [twEnabled, setTwEnabled] = useState<boolean>(initial?.twilio != null);
  const [tw, setTw] = useState<TwilioConfig>(initial?.twilio ?? { account_sid: "", auth_token: "", api_key_sid: "", api_key_secret: "", numero: "" });
  const [reperibili, setReperibili] = useState<Reperibile[]>(initial?.reperibili ?? []);
  const [attesaMin, setAttesaMin] = useState<number | undefined>(initial?.telefono_attesa_min);
  const [numeroProva, setNumeroProva] = useState("");
  const [esitoSms, setEsitoSms] = useState<string | null>(null);
  // Quale delle tre foglie è aperta. Il registro dice che «telegram» ed
  // «eventi» sono ospiti di «notifications»: ConfigView monta sempre questo
  // componente, e la foglia decide **cosa mostrare**, non cosa tenere. La
  // bozza resta una — tre bozze su una sola sezione del progetto sarebbero
  // tre occasioni di rifare il salvataggio parziale che una volta ha già
  // cancellato le sezioni non incluse (vedi il commento in testa al file).
  const foglia = useAppStore((s) => s.configTab);
  const mostraSmtp = foglia === "notifications";
  const mostraTelegram = foglia === "telegram";
  const mostraEventi = foglia === "eventi";
  const mostraTelefono = foglia === "telefono";

  const [testing, setTesting] = useState(false);
  const [testMsg, setTestMsg] = useState<string | null>(null);
  // Prova SMTP: stato suo, perché i due esiti non devono sovrascriversi.
  const [provaMail, setProvaMail] = useState(false);
  const [esitoMail, setEsitoMail] = useState<string | null>(null);
  const [detecting, setDetecting] = useState(false);
  const [detected, setDetected] = useState<{ id: string; label: string; type: string }[]>([]);
  const [detectMsg, setDetectMsg] = useState<string | null>(null);
  // Chi è il bot del token: `null` = non ancora chiesto, stringa = errore.
  // Serve a dire all'utente **a chi** deve scrivere — senza, «manda /start al
  // bot» è una frase senza soggetto, e il 23-09-2026 nemmeno il maintainer,
  // che quel bot l'aveva creato, ha capito cosa doveva fare.
  const [bot, setBot] = useState<{ username: string; nome: string } | null>(null);
  const [botErrore, setBotErrore] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // "L'utente ha toccato qualcosa in questa tab".
  //
  // NON si usa un confronto strutturale bozza-vs-store per decidere se la
  // sezione è da salvare: il token Telegram arriva mascherato dalle GET, quindi
  // una bozza appena montata può risultare "diversa" dallo store senza che
  // nessuno abbia modificato nulla — e da quando "Salva tutto" svuota le bozze
  // pendenti, quel disallineamento veniva scritto su disco. Con `tgEnabled`
  // falso il payload esce SENZA la sezione telegram e il backend cancella il
  // token salvato. È il bug per cui il token "spariva" dopo Salva tutto.
  const [touched, setTouched] = useState(false);

  // Il server rimanda il token come "********" quando ne ha uno salvato: è il
  // segnale che c'è, non un valore da riscrivere.
  const tokenSaved = tg.bot_token === MASKED;

  const patchSmtp = (patch: Partial<SmtpConfig>) => {
    setTouched(true);
    setSmtp((prev) => ({ ...prev, ...patch }));
  };
  const patchTg = (patch: Partial<TelegramConfig>) => {
    setTouched(true);
    setTg((prev) => ({ ...prev, ...patch }));
  };

  const handleSave = async () => {
    setSaving(true);
    setError(null);
    try {
      const lingueAdesso = useAppStore.getState().project?.notifications;
      const destinatariPieni = destinatari.filter((d) => d.indirizzo.trim() !== "");
      const tabellaCambiata = JSON.stringify(eventi) !== JSON.stringify(TABELLA_PREDEFINITA);
      const reperibiliPieni = reperibili.filter((r) => r.telefono.trim() !== "");
      const config: NotificationConfig | null = (enabled || tgEnabled || twEnabled || destinatariPieni.length > 0 || tabellaCambiata || reperibiliPieni.length > 0)
        ? {
            smtp: enabled ? smtp : undefined,
            telegram: tgEnabled ? tg : undefined,
            twilio: twEnabled ? tw : undefined,
            reperibili: reperibiliPieni.length ? reperibiliPieni : undefined,
            telefono_attesa_min: attesaMin,
            destinatari_email: destinatariPieni.length ? destinatariPieni : undefined,
            // Scritta solo se diversa dai default: un progetto che non la tocca
            // non si trova il YAML riempito di caselle.
            eventi: tabellaCambiata ? eventi : undefined,
            // Non sono di questa scheda: si prendono da quel che c'è adesso
            // nello store, non da una copia fatta al mount.
            notify_lang: lingueAdesso?.notify_lang,
            notify_lang_email: lingueAdesso?.notify_lang_email,
            notify_lang_telegram: lingueAdesso?.notify_lang_telegram,
          }
        : null;
      await api.saveNotifications(config);
      setTouched(false);
      // Keep the store in sync so switching tabs and returning shows the saved
      // config (the tab re-initialises from storeProject.notifications).
      updateProjectNotifications(config);
      setSaved(true);
      setTimeout(() => setSaved(false), 2000);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  // Test chiamando DIRETTAMENTE la Bot API di Telegram dal browser (invia header
  // CORS permissivi): così la prova funziona dal solo editor, senza dipendere da
  // un runtime attivo/raggiungibile. Richiede il token in chiaro (non mascherato).
  const handleTestTelegram = async () => {
    setTesting(true);
    setTestMsg(null);
    try {
      if (tg.chat_ids.length === 0) {
        setTestMsg(t("cfgUi.enterAtLeastOneChat"));
        return;
      }
      // Il token va al server così com'è: se è il placeholder (o vuoto) usa
      // quello salvato. Così la prova percorre la stessa catena degli allarmi.
      await api.testTelegram({ bot_token: tg.bot_token, chat_ids: tg.chat_ids });
      setTestMsg(t("notifiche.inviatoDalRuntime"));
    } catch (e: unknown) {
      setTestMsg("✗ " + (e instanceof Error ? e.message : String(e)));
    } finally {
      setTesting(false);
    }
  };

  /** Manda un'email di prova e **aspetta** l'esito, che è il punto: chi ha
   *  appena scritto host, porta e password vuole leggere l'errore vero —
   *  «authentication failed», un host che non risolve — non un «inviata» che
   *  non prova niente. Chiesto dal maintainer il 30-09-2026.
   *
   *  La password va al server così com'è: se è il placeholder (o vuota) usa
   *  quella salvata, quindi la prova percorre la stessa catena degli allarmi
   *  invece di una configurazione che esiste solo qui. Senza destinatari di
   *  progetto il server manda al mittente, che è sempre una casella vera. */
  const handleTestEmail = async () => {
    setProvaMail(true);
    setEsitoMail(null);
    try {
      const a = await api.testEmail({ smtp, to: destinatari.map((d) => d.indirizzo).filter(Boolean) });
      setEsitoMail("✓ " + t("cfgUi.smtpTestInviata", { a: a || smtp.from }));
    } catch (e: unknown) {
      setEsitoMail("✗ " + (e instanceof Error ? e.message : String(e)));
    } finally {
      setProvaMail(false);
    }
  };

  // Rileva le chat che hanno scritto al bot, e invia il messaggio di prova,
  // passando **dal runtime**: il server risolve il token salvato quando la UI
  // non lo ha in chiaro (dopo un cambio di tab non lo ha mai, perché un
  // segreto non viene mai rimandato al browser).
  //
  // Prima entrambe le operazioni chiamavano l'API di Telegram dal browser.
  // Funzionavano solo appena dopo aver digitato il token — da cui il "perdo il
  // token" — e soprattutto provavano un percorso che non è quello di
  // produzione: gli allarmi partono dal runtime, non dal browser. È il motivo
  // per cui un test poteva passare mentre il dispositivo non aveva alcuna
  // configurazione.
  //
  // Auto-retry perché subito dopo un messaggio l'update può tardare qualche
  // secondo a comparire in getUpdates.
  /** Chiede chi è il bot. Si chiama quando il campo perde il fuoco e
   *  all'apertura se un token è già salvato: mai a ogni tasto, o sarebbe una
   *  richiesta a Telegram per lettera digitata. */
  const verificaBot = async () => {
    const tok = tg.bot_token.trim();
    if (tok === "" && !tokenSaved) { setBot(null); setBotErrore(null); return; }
    try {
      setBotErrore(null);
      setBot(await api.telegramBotIdentity(tg.bot_token));
    } catch (e: unknown) {
      setBot(null);
      setBotErrore(e instanceof Error ? e.message : String(e));
    }
  };

  // Un token già salvato: si chiede chi è il bot appena la scheda si apre, una
  // volta sola. Chi torna a guardare la configurazione vede subito a chi è
  // legata, senza dover toccare niente.
  const botChiesto = useRef(false);
  useEffect(() => {
    if (!tgEnabled || botChiesto.current || !tokenSaved) return;
    botChiesto.current = true;
    api.telegramBotIdentity(MASKED)
      .then(setBot)
      .catch((e: unknown) => setBotErrore(e instanceof Error ? e.message : String(e)));
  }, [tgEnabled, tokenSaved]);

  const handleDetectChats = async () => {
    setDetecting(true);
    setDetectMsg(null);
    setDetected([]);
    try {
      const attempts = 5;
      for (let i = 0; i < attempts; i++) {
        const chats = await api.detectTelegramChats(tg.bot_token);
        if (chats.length > 0) { setDetected(chats); return; }
        if (i < attempts - 1) await new Promise((r) => setTimeout(r, 1500));
      }
      setDetectMsg(bot
        ? t("cfg.telegramNessunaChatConBot", { username: bot.username })
        : t("cfgUi.noChatsFoundSendStart"));
    } catch (e: unknown) {
      setDetectMsg("✗ " + (e instanceof Error ? e.message : String(e)));
    } finally {
      setDetecting(false);
    }
  };

  const addChatId = (id: string) =>
    patchTg({ chat_ids: tg.chat_ids.includes(id) ? tg.chat_ids : [...tg.chat_ids, id] });

  return (
    <div style={S.section}>
      <SaveBar onSave={handleSave} saving={saving} saved={saved}
        section="notifications"
        dirty={touched} />
      {mostraSmtp && (<>
      <div style={S.sectionTitle}>{t("notifiche.titoloEmail")}</div>
      <div style={S.notice}>
        <Trans i18nKey="cfgUi.smtpNotice" components={TRANS_COMP} />
      </div>

      <div style={{ display: "flex", alignItems: "center", gap: 12, marginBottom: 16 }}>
        <label style={{ fontSize: 13, color: "var(--brand-text, #e2e8f0)", cursor: "pointer", display: "flex", alignItems: "center", gap: 8 }}>
          <input
            type="checkbox"
            checked={enabled}
            onChange={(e) => { setTouched(true); setEnabled(e.target.checked); }}
          />
          {t("notifiche.abilitaSmtp")}
        </label>
      </div>

      {enabled && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12, maxWidth: 640 }}>
          <div>
            <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4 }}>{t("notifiche.hostSmtp")}</div>
            <input
              style={S.input}
              placeholder="smtp.example.com"
              value={smtp.host}
              onChange={(e) => patchSmtp({ host: e.target.value })}
            />
          </div>
          <div>
            <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4 }}>{t("cfg.port")}</div>
            <CampoNumero
              style={S.input}
              placeholder="587"
              value={smtp.port ?? ""}
              onTesto={(e) => patchSmtp({ port: e ? Number(e) : undefined })}
            />
          </div>
          <div style={{ gridColumn: "1 / -1" }}>
            <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4 }}>{t("notifiche.indirizzoFrom")}</div>
            <input
              style={S.input}
              placeholder={t("cfgUi.alarmsExampleCom")}
              value={smtp.from}
              onChange={(e) => patchSmtp({ from: e.target.value })}
            />
          </div>
          <div>
            <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4 }}>{t("notifiche.usernameSmtp")}</div>
            <input
              style={S.input}
              placeholder={t("cfg.optional")}
              value={smtp.username ?? ""}
              onChange={(e) => patchSmtp({ username: e.target.value || undefined })}
            />
          </div>
          <div>
            <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4 }}>{t("notifiche.passwordSmtp")}</div>
            <CampoPassword
              style={S.input}
              placeholder={t("cfg.optional")}
              value={smtp.password ?? ""}
              onChange={(e) => patchSmtp({ password: e.target.value || undefined })}
            />
          </div>
          <div style={{ gridColumn: "1 / -1" }}>
            <label style={{ fontSize: 13, color: "var(--brand-text, #e2e8f0)", cursor: "pointer", display: "flex", alignItems: "center", gap: 8 }}>
              <input
                type="checkbox"
                checked={smtp.starttls ?? true}
                onChange={(e) => patchSmtp({ starttls: e.target.checked })}
              />
              {t("notifiche.starttls")}
            </label>
          </div>

          {/* La prova sta qui, accanto ai campi che prova: una configurazione
              di posta che non si può provare si scopre sbagliata al primo
              allarme, cioè nel momento peggiore. */}
          <div style={{ display: "flex", alignItems: "center", gap: 10, marginTop: 12 }}>
            <button
              style={S.btn("ghost")}
              onClick={handleTestEmail}
              disabled={provaMail || smtp.host.trim() === "" || smtp.from.trim() === ""}
              title={t("cfgUi.smtpTestTitle")}
            >
              {provaMail ? t("cfgUi.smtpTestInvio") : t("cfgUi.smtpTest")}
            </button>
            {esitoMail && (
              <span style={{ fontSize: 12, color: esitoMail.startsWith("✓") ? "var(--brand-success, #22c55e)" : "var(--brand-danger, #ef4444)" }}>
                {esitoMail}
              </span>
            )}
          </div>
        </div>
      )}

      <div style={{ ...S.sectionTitle, marginTop: 24 }}>{t("notifiche.destinatariTitolo")}</div>
      <div style={S.notice}>{t("notifiche.destinatariNota")}</div>
      <div style={{ maxWidth: 640, marginBottom: 20 }}>
        <DestinatariEmail value={destinatari}
          onChange={(v) => { setTouched(true); setDestinatari(v ?? []); }} />
      </div>

      </>)}

      {mostraEventi && (<>
      <div style={{ ...S.sectionTitle, marginTop: 24 }}>{t("notifiche.eventiTitolo")}</div>
      <div style={S.notice}>{t("notifiche.eventiNota")}</div>
      <table style={{ borderCollapse: "collapse", fontSize: 12, marginBottom: 20 }}>
        <thead>
          <tr>
            <th style={{ textAlign: "left", padding: "4px 12px 4px 0" }}>{t("notifiche.evento")}</th>
            <th style={{ padding: "4px 12px" }}>Email</th>
            <th style={{ padding: "4px 12px" }}>Telegram</th>
            <th style={{ padding: "4px 12px" }}>SMS</th>
            <th style={{ padding: "4px 12px" }}>{t("notifiche.voce")}</th>
          </tr>
        </thead>
        <tbody>
          {(["scatto", "rientro", "escalation", "esito_aggiornamento", "versione_nuova"] as const).map((riga) => (
            <tr key={riga}>
              <td style={{ padding: "4px 12px 4px 0" }}>{t(`notifiche.eventi.${riga}`)}</td>
              {(["email", "telegram"] as const).map((canale) => (
                <td key={canale} style={{ textAlign: "center", padding: "4px 12px" }}>
                  <input
                    type="checkbox"
                    aria-label={`${t(`notifiche.eventi.${riga}`)} — ${canale}`}
                    checked={eventi[riga][canale]}
                    onChange={(e) => {
                      setTouched(true);
                      const aggiornata: CanaliEvento = { ...eventi[riga], [canale]: e.target.checked };
                      setEventi({ ...eventi, [riga]: aggiornata });
                    }}
                  />
                </td>
              ))}
              {/* SMS e voce (P4): solo gli eventi di un allarme che chiedono
                  qualcuno — lo scatto e l'escalation. */}
              {(["sms", "voce"] as const).map((canale) => (
                <td key={canale} style={{ textAlign: "center", padding: "4px 12px" }}>
                  {(riga === "scatto" || riga === "escalation") && (
                    <input
                      type="checkbox"
                      aria-label={`${t(`notifiche.eventi.${riga}`)} — ${canale}`}
                      checked={eventi[riga][canale] ?? false}
                      onChange={(e) => {
                        setTouched(true);
                        const aggiornata: CanaliEvento = { ...eventi[riga], [canale]: e.target.checked };
                        setEventi({ ...eventi, [riga]: aggiornata });
                      }}
                    />
                  )}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>

      </>)}

      {mostraTelefono && (<>
      <div style={{ ...S.sectionTitle, marginTop: 24 }}>{t("notifiche.telefonoTitolo")}</div>
      <div style={S.notice}>{t("notifiche.telefonoNota")}</div>
      <label style={{ fontSize: 13, display: "flex", alignItems: "center", gap: 8, marginBottom: 12, cursor: "pointer" }}>
        <input type="checkbox" checked={twEnabled} onChange={(e) => { setTouched(true); setTwEnabled(e.target.checked); }} data-testid="twilio-attivo" />
        {t("notifiche.twilioAttivo")}
      </label>
      {twEnabled && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 12, maxWidth: 820, marginBottom: 12 }}>
          <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>Account SID
            <input style={S.input} value={tw.account_sid} spellCheck={false} placeholder="AC…"
              data-testid="twilio-account-sid"
              onChange={(e) => { setTouched(true); setTw({ ...tw, account_sid: e.target.value.trim() }); }} />
          </label>
          <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>Auth token
            <CampoPassword style={S.input} value={tw.auth_token}
              placeholder={tw.auth_token === MASKED ? t("cfgUi.savedLeaveEmptyToKeep") : ""}
              onChange={(e) => { setTouched(true); setTw({ ...tw, auth_token: e.target.value.trim() }); }} />
          </label>
          <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("notifiche.numeroTwilio")}
            <input style={S.input} value={tw.numero} placeholder="+39…" onChange={(e) => { setTouched(true); setTw({ ...tw, numero: e.target.value.trim() }); }} />
          </label>
          {/* La chiave API (28-10-2026): Twilio la consiglia al posto del token
              perché si revoca da sola. Il SID dell'account resta obbligatorio —
              sta nell'URL di ogni chiamata anche con la chiave. */}
          <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("notifiche.chiaveApiSid")}
            <input style={S.input} value={tw.api_key_sid ?? ""} spellCheck={false} placeholder="SK…"
              data-testid="twilio-api-key-sid"
              onChange={(e) => { setTouched(true); setTw({ ...tw, api_key_sid: e.target.value.trim() }); }} />
          </label>
          <label style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("notifiche.chiaveApiSegreto")}
            <CampoPassword style={S.input} value={tw.api_key_secret ?? ""}
              placeholder={tw.api_key_secret === MASKED ? t("cfgUi.savedLeaveEmptyToKeep") : ""}
              onChange={(e) => { setTouched(true); setTw({ ...tw, api_key_secret: e.target.value.trim() }); }} />
          </label>
          <div style={{ gridColumn: "1 / -1", ...S.notice }}>{t("notifiche.chiaveApiNota")}</div>
          <div style={{ gridColumn: "1 / -1", display: "flex", gap: 8, alignItems: "center" }}>
            <input style={{ ...S.input, width: 200 }} value={numeroProva} placeholder="+39…" onChange={(e) => setNumeroProva(e.target.value)} />
            <button style={S.btn("ghost")} disabled={!numeroProva.trim() || touched} title={touched ? t("notifiche.salvaPrima") : undefined}
              onClick={async () => {
                setEsitoSms(null);
                try { await api.provaSms(numeroProva.trim()); setEsitoSms(t("notifiche.smsInviato")); }
                catch (e) { setEsitoSms(t("cfgUi.errorMsg", { message: e instanceof Error ? e.message : String(e) })); }
              }}>{t("notifiche.provaSms")}</button>
            {esitoSms && <span style={{ fontSize: 12 }}>{esitoSms}</span>}
          </div>
        </div>
      )}

      <div style={{ ...S.sectionTitle, marginTop: 16 }}>{t("notifiche.reperibiliTitolo")}</div>
      <div style={S.notice}>{t("notifiche.reperibiliNota")}</div>
      <table style={{ ...S.table, marginBottom: 8 }}>
        <thead><tr>
          <th style={S.th}>{t("notifiche.nome")}</th><th style={S.th}>{t("notifiche.telefono")}</th>
          <th style={S.th}>{t("notifiche.giorni")}</th><th style={S.th}>{t("notifiche.dalle")}</th><th style={S.th}>{t("notifiche.alle")}</th><th style={S.th} />
        </tr></thead>
        <tbody>
          {reperibili.map((r, i) => {
            const cambia = (patch: Partial<Reperibile>) => { setTouched(true); setReperibili(reperibili.map((x, j) => (j === i ? { ...x, ...patch } : x))); };
            return (
              <tr key={i}>
                <td style={S.td}><input style={S.inputSm} value={r.nome} onChange={(e) => cambia({ nome: e.target.value })} /></td>
                <td style={S.td}><input style={S.inputSm} value={r.telefono} placeholder="+39…" onChange={(e) => cambia({ telefono: e.target.value.trim() })} /></td>
                <td style={S.td}>
                  {[1, 2, 3, 4, 5, 6, 7].map((g) => (
                    <label key={g} style={{ fontSize: 11, marginRight: 4 }}>
                      <input type="checkbox" checked={!r.giorni?.length || r.giorni.includes(g)}
                        onChange={(e) => {
                          const tutti = r.giorni?.length ? r.giorni : [1, 2, 3, 4, 5, 6, 7];
                          const n = e.target.checked ? [...tutti, g].sort() : tutti.filter((x) => x !== g);
                          cambia({ giorni: n.length === 7 ? undefined : n });
                        }} />
                      {t(`notifiche.g${g}`)}
                    </label>
                  ))}
                </td>
                <td style={S.td}><input style={{ ...S.inputSm, width: 70 }} type="time" value={r.dalle ?? ""} onChange={(e) => cambia({ dalle: e.target.value || undefined })} /></td>
                <td style={S.td}><input style={{ ...S.inputSm, width: 70 }} type="time" value={r.alle ?? ""} onChange={(e) => cambia({ alle: e.target.value || undefined })} /></td>
                <td style={{ ...S.td, whiteSpace: "nowrap" }}>
                  <button style={S.btnXs} disabled={i === 0} title={t("notifiche.sopra")} onClick={() => { setTouched(true); const n = [...reperibili]; [n[i - 1], n[i]] = [n[i], n[i - 1]]; setReperibili(n); }}>↑</button>
                  <button style={{ ...S.btnXs, marginLeft: 4 }} onClick={() => { setTouched(true); setReperibili(reperibili.filter((_, j) => j !== i)); }}>×</button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <div style={{ display: "flex", gap: 16, alignItems: "center", marginBottom: 20 }}>
        <button style={S.btn("ghost")} data-testid="reperibile-nuovo" onClick={() => { setTouched(true); setReperibili([...reperibili, { nome: "", telefono: "" }]); }}>{t("notifiche.aggiungiReperibile")}</button>
        <label style={{ fontSize: 12 }}>{t("notifiche.attesaMin")}{" "}
          <CampoNumero style={{ ...S.inputSm, width: 70 }} min={1} value={attesaMin ?? ""} placeholder="10"
            onTesto={(e) => { setTouched(true); setAttesaMin(e === "" ? undefined : Number(e)); }} />
        </label>
      </div>
      </>)}

      {mostraTelegram && (<>
      <div style={{ ...S.sectionTitle, marginTop: 24 }}>{t("notifiche.titoloTelegram")}</div>
      <div style={S.notice}>
        <Trans i18nKey="cfgUi.telegramNotice" components={TRANS_COMP} />
      </div>

      <div style={{ display: "flex", alignItems: "center", gap: 12, marginBottom: 16 }}>
        <label style={{ fontSize: 13, color: "var(--brand-text, #e2e8f0)", cursor: "pointer", display: "flex", alignItems: "center", gap: 8 }}>
          <input
            type="checkbox"
            checked={tgEnabled}
            onChange={(e) => { setTouched(true); setTgEnabled(e.target.checked); }}
          />
          {t("notifiche.abilitaTelegram")}
        </label>
      </div>

      {tgEnabled && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr", gap: 12, maxWidth: 640 }}>
          <div>
            <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4, display: "flex", alignItems: "center", gap: 8 }}>
              <span>Bot token *</span>
              {tokenSaved && (
                <span style={{ color: "var(--brand-success, #22c55e)", fontSize: 11 }}>
                  {t("cfgUi.savedOnTheServer")}
                </span>
              )}
            </div>
            {/* Il token arriva mascherato dalle GET: mostrare "********" nel
                campo faceva sembrare che il dato fosse andato perso. Meglio un
                campo vuoto che dice esplicitamente com'è la situazione. */}
            <CampoPassword
              style={S.input}
              placeholder={tokenSaved ? t("cfgUi.alreadySavedWriteHereOnly") : "123456789:ABCdef..."}
              value={tokenSaved && tg.bot_token === MASKED ? "" : tg.bot_token}
              onChange={(e) => patchTg({ bot_token: e.target.value })}
              onBlur={verificaBot}
            />
            {/* I due passi, PRIMA di premere. Il messaggio d'errore li diceva
                dopo il fallimento e senza nominare il bot: chi configura non
                sapeva a chi scrivere. Col link la chat si apre da qui. */}
            {(bot || botErrore) && (
              <div style={{
                marginTop: 8, padding: "8px 10px", borderRadius: 6, fontSize: 12, lineHeight: 1.6,
                border: `1px solid ${botErrore ? "var(--brand-danger, #ef4444)" : "var(--brand-surface-2, #334155)"}`,
                background: "var(--brand-bg, #0f172a)",
              }}>
                {botErrore ? (
                  <span style={{ color: "var(--brand-danger-soft, #fca5a5)" }}>
                    {t("cfg.telegramBotNonRaggiunto", { errore: botErrore })}
                  </span>
                ) : bot && (
                  <>
                    <div style={{ color: "var(--brand-success, #22c55e)", marginBottom: 4 }}>
                      {t("cfg.telegramBotTrovato", { nome: bot.nome, username: bot.username })}
                    </div>
                    <div style={{ color: "var(--brand-text-muted, #94a3b8)" }}>
                      1. {t("cfg.telegramPasso1")}{" "}
                      <a href={`https://t.me/${bot.username}`} target="_blank" rel="noreferrer"
                         style={{ color: "var(--brand-primary-testo, #3b82f6)" }}>
                        t.me/{bot.username}
                      </a>
                      <br />
                      2. {t("cfg.telegramPasso2")}
                    </div>
                  </>
                )}
              </div>
            )}
            <div style={{ display: "flex", alignItems: "center", gap: 10, marginTop: 6 }}>
              <button
                style={S.btn("ghost")}
                onClick={handleDetectChats}
                disabled={detecting || (tg.bot_token.trim() === "" && !tokenSaved)}
                title={t("cfg.telegramGetUpdatesTitle")}
              >
                {detecting ? t("notifiche.rilevamento") : t("notifiche.rilevaChat")}
              </button>
              {detectMsg && (
                <span style={{ fontSize: 11, color: detectMsg.startsWith("✗") ? "var(--brand-danger, #ef4444)" : "var(--brand-text-muted, #94a3b8)" }}>
                  {detectMsg}
                </span>
              )}
            </div>
            {detected.length > 0 && (
              <div style={{ marginTop: 8, border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 6, overflow: "hidden" }}>
                {detected.map((c) => {
                  const added = tg.chat_ids.includes(c.id);
                  return (
                    <div key={c.id} style={{ display: "flex", alignItems: "center", gap: 10, padding: "6px 10px", borderBottom: "1px solid var(--brand-surface-2, #334155)" }}>
                      <span style={{ fontSize: 12, color: "var(--brand-text, #e2e8f0)", flex: 1 }}>
                        {c.label} <span style={{ color: "var(--brand-text-subtle, #64748b)", fontFamily: FONT_IDE_MONO }}>· {c.id} · {c.type}</span>
                      </span>
                      <button
                        style={{ ...S.btn("ghost"), padding: "2px 10px", fontSize: 12 }}
                        onClick={() => addChatId(c.id)}
                        disabled={added}
                      >
                        {added ? t("notifiche.aggiunta") : t("cfgUi.add2")}
                      </button>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
          <div>
            <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4 }}>{t("cfgUi.chatIdOnePerLine")}</div>
            <textarea
              style={{ ...S.input, minHeight: 60, fontFamily: FONT_IDE_MONO, fontSize: 12, resize: "vertical" }}
              placeholder={"-1001234567890\n123456789"}
              value={tg.chat_ids.join("\n")}
              onChange={(e) => patchTg({ chat_ids: e.target.value.split(/[\n,]+/).map((c) => c.trim()).filter(Boolean) })}
              spellCheck={false}
            />
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <button
              style={S.btn("ghost")}
              onClick={handleTestTelegram}
              disabled={testing || (tg.bot_token.trim() === "" && !tokenSaved) || tg.chat_ids.length === 0}
            >
              {testing ? t("common.invio") : t("notifiche.inviaTest")}
            </button>
            {testMsg && (
              <span style={{ fontSize: 12, color: testMsg.startsWith("✓") ? "var(--brand-success, #22c55e)" : "var(--brand-danger, #ef4444)" }}>
                {testMsg}
              </span>
            )}
          </div>

          <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", lineHeight: 1.7, background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 6, padding: "10px 12px" }}>
            <strong style={{ color: "var(--brand-text-2, #cbd5e1)" }}>{t("notifiche.comeConfigurare")}</strong>
            <ol style={{ margin: "6px 0 0", paddingLeft: 18 }}>
              <li><Trans i18nKey="cfgUi.telegramStep1" components={TRANS_COMP} /></li>
              <li><Trans i18nKey="cfgUi.telegramStep2" components={TRANS_COMP} /></li>
              <li><Trans i18nKey="cfgUi.telegramStep3" components={TRANS_COMP} /></li>
              <li><Trans i18nKey="cfgUi.telegramStep4" components={TRANS_COMP} /></li>
            </ol>
          </div>
        </div>
      )}

      </>)}

      {error && (
        <div style={{ color: "var(--brand-danger, #ef4444)", fontSize: 12, marginTop: 8 }}>{error}</div>
      )}
    </div>
  );
}
