import { CampoPassword } from "@/components/CampoPassword";
import { useEffect, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { api, type CreateUserBody, type UpdateUserBody, type UserRole, type UserSummary } from "@/api/client";
import { useAppStore } from "@/store";
import { useFocus, usePubblicaElenco } from "@/config/fogliaConfig";
import { TRANS_COMP, S, SezionePendente } from "@/config/comuni";
import { conModifica, patchDaBozza, type BozzaUtente, type BozzeUtenti } from "./usersDraft";
import { conferma } from "@/finestraAvviso/finestraAvviso";
import { LdapSection } from "./LdapSection";

// ── Main ConfigView ───────────────────────────────────────────────────────────

// ── USERS tab ─────────────────────────────────────────────────────────────────
// Admin-only CRUD over `/api/auth/users`. Reset-password uses the same PUT
// as a role change — there's no dedicated "reset" endpoint, just a `password`
// field on UpdateUserBody. Non-admins never see this tab (the bar hides it).

const ROLES: UserRole[] = ["Viewer", "Operator", "Supervisor", "Admin"];

export function UsersTab() {
  const { t } = useTranslation();
  const authUser = useAppStore((s) => s.authUser);
  const [users, setUsers] = useState<UserSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy,  setBusy]  = useState(false);

  // New-user form state
  const [newUser, setNewUser] = useState<CreateUserBody>({
    username: "", password: "", role: "Operator", must_change_password: true,
  });

  // Per-row "reset password" buffer keyed by username.
  const [resetBuf, setResetBuf] = useState<Record<string, string>>({});
  // What the page changed and has not saved (25-11-2026): the one Save of the
  // header writes it. Name, role, «force change», «remote access», session and zones.
  const [bozze, setBozze] = useState<BozzeUtenti>({});

  const refresh = async () => {
    setError(null);
    try {
      const list = await api.listUsers();
      setUsers(list);
      // L'avviso sul ruolo minimo, nel pannello proprietà, dipende da «questo
      // progetto ha utenti»: definire il primo qui lo rende falso subito, non
      // alla prossima apertura del progetto.
      useAppStore.getState().setProgettoHaUtenti(list.length > 0);
    } catch (e: any) {
      setError(t("cfgUi.usersLoadError", { message: String(e?.message ?? e) }));
    }
  };

  useEffect(() => { void refresh(); }, []);

  // Il secondo livello dell'albero ⚙ (24-09-2026): una foglia per utente. Con
  // uno scelto la tabella mostra solo la sua riga; dal primo livello, tutte.
  usePubblicaElenco("users", (users ?? []).map((u) => ({ id: u.username, etichetta: u.username })));
  const focus = useFocus("users", (users ?? []).map((u) => u.username));
  const setConfigFocus = useAppStore((s) => s.setConfigFocus);

  const fmtDate = (ms: number) => {
    if (!ms) return "—";
    const d = new Date(ms);
    return d.toLocaleString();
  };

  const onCreate = async () => {
    setError(null);
    if (!newUser.username.trim() || !newUser.password) {
      setError(t("cfgUi.userPassObbligatori"));
      return;
    }
    setBusy(true);
    try {
      await api.createUser({
        username: newUser.username.trim(),
        password: newUser.password,
        role: newUser.role,
        must_change_password: newUser.must_change_password ?? true,
      });
      setNewUser({ username: "", password: "", role: "Operator", must_change_password: true });
      await refresh();
      // Con un utente scelto, il nuovo prende il suo posto (altrimenti
      // resterebbe fuori dalla tabella filtrata).
      if (focus !== null) setConfigFocus(newUser.username.trim());
    } catch (e: any) {
      const msg = String(e?.message ?? "");
      if (msg.includes("primo_utente_non_admin")) {
        // Va prima di `409`, che qui sotto significa tutt'altro. Il dispositivo
        // rifiuta un primo account non-Admin per non nascere con
        // l'autenticazione accesa e nessuno in grado di amministrarlo.
        setError(
          t("cfgUi.theFirstUserOfA") +
          t("cfgUi.couldAdministerThePanelAny")
        );
      } else if (msg.includes("409") || msg.includes("already_exists")) {
        setError(t("cfgUi.userExists", { name: newUser.username }));
      } else {
        setError(t("cfgUi.createError", { message: msg }));
      }
    } finally {
      setBusy(false);
    }
  };

  // The message of a refused change, as the server says it.
  const motivoRifiuto = (msg: string) => {
    if (msg.includes("409") || msg.includes("last_admin")) return t("cfgUi.ultimoAmministratore");
    if (msg.includes("400") || msg.includes("invalid_password")) return t("cfgUi.passwordNonValida");
    return t("cfgUi.updateError", { message: msg });
  };

  // An action of its own (the new password): it saves at once.
  const onPatch = async (username: string, patch: UpdateUserBody) => {
    setError(null);
    try {
      await api.updateUser(username, patch);
      await refresh();
    } catch (e: any) {
      setError(motivoRifiuto(String(e?.message ?? "")));
    }
  };

  // The draft, for the Save of the header: one user after the other. A refusal
  // stops the save and says why; the users already written leave the draft.
  const bozzeRef = useRef(bozze);
  bozzeRef.current = bozze;
  const salvaBozze = async () => {
    setError(null);
    const elenco = users ?? [];
    for (const [username, b] of Object.entries(bozzeRef.current)) {
      const u = elenco.find((x) => x.username === username);
      if (!u) continue;
      const patch = patchDaBozza(u, b);
      if (Object.keys(patch).length > 0) {
        try {
          await api.updateUser(username, patch);
        } catch (e: any) {
          const motivo = motivoRifiuto(String(e?.message ?? ""));
          // `refresh` clears the error first: the reason is written after it.
          await refresh();
          setError(motivo);
          throw new Error(`${username}: ${motivo}`);
        }
      }
      setBozze((prev) => { const next = { ...prev }; delete next[username]; return next; });
    }
    await refresh();
  };
  const cambia = (u: UserSummary, change: BozzaUtente) => setBozze((prev) => conModifica(prev, u, change));

  const onResetPassword = async (username: string) => {
    const pwd = resetBuf[username];
    if (!pwd) return;
    await onPatch(username, { password: pwd, must_change_password: true });
    setResetBuf((prev) => ({ ...prev, [username]: "" }));
  };

  const onDelete = async (username: string) => {
    if (username === authUser) {
      setError(t("cfgUi.youCannotDeleteYourOwn"));
      return;
    }
    if (!(await conferma({ testo: t("cfg.deleteUserConfirm", { username }), pericolo: true, si: t("common.delete") }))) return;
    setError(null);
    setBusy(true);
    try {
      await api.deleteUser(username);
      await refresh();
    } catch (e: any) {
      const msg = String(e?.message ?? "");
      if (msg.includes("409") || msg.includes("last_admin")) {
        setError(t("cfgUi.youCannotDeleteTheLast"));
      } else if (msg.includes("cannot_delete_self")) {
        setError(t("cfgUi.youCannotDeleteYourOwn"));
      } else {
        setError(t("cfgUi.deleteError", { message: msg }));
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <div>
      <SezionePendente section="users" dirty={Object.keys(bozze).length > 0} onSave={salvaBozze} />
      <div style={S.section}>
        <div style={S.sectionTitle}>{t("cfgUi.utentiTitolo")}</div>
        <p style={{ color: "var(--brand-text-muted, #94a3b8)", fontSize: 12, marginTop: 0 }}>
          <Trans i18nKey="cfgUi.usersSavedIn" components={TRANS_COMP} />
        </p>
        <p style={{ color: "var(--brand-text-muted, #94a3b8)", fontSize: 12, marginTop: 0 }}>
          <Trans i18nKey="cfgUi.usersDeviceNote" components={TRANS_COMP} />
        </p>

        {error && (
          <div style={{ color: "var(--brand-danger-soft, #fca5a5)", background: "var(--hmi-danger-bg, #7f1d1d33)", padding: "8px 10px", borderRadius: 4, marginBottom: 12, fontSize: 13 }}>
            {error}
          </div>
        )}

        {users === null ? (
          <div style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: 13 }}>{t("cfgUi.loading2")}</div>
        ) : (
          <table style={S.table}>
            <thead>
              <tr>
                <th style={S.th}>{t("cfg.user")}</th>
                <th style={S.th}>{t("cfg.role")}</th>
                <th style={S.th}>{t("cfg.changePwd")}</th>
                <th style={S.th} title={t("cfgUi.accessoRemotoAiuto")}>{t("cfgUi.accessoRemoto")}</th>
                <th style={S.th}>{t("cfg.sessionExpiry")}</th>
                <th style={S.th} title={t("cfg.accessibleZones")}>{t("cfg.zones")}</th>
                <th style={S.th}>{t("cfg.updated")}</th>
                <th style={S.th}>{t("cfg.resetPassword")}</th>
                <th style={S.th}></th>
              </tr>
            </thead>
            <tbody>
              {users.filter((u) => focus === null || u.username === focus).map((u) => {
                const isSelf = u.username === authUser;
                const b = bozze[u.username] ?? {};
                const modificato = u.username in bozze;
                const ttl = b.session_ttl_secs !== undefined ? b.session_ttl_secs : u.session_ttl_secs;
                return (
                  <tr key={u.username}>
                    <td style={S.td}>
                      <strong>{u.username}</strong>
                      {isSelf && <span style={{ marginLeft: 6, color: "var(--brand-text-subtle, #64748b)", fontSize: 11 }}>(tu)</span>}
                      {/* The name pages show for this user, `{{user.name}}` (22-11-2026). */}
                      <input key={`${u.username}:${u.display_name ?? ""}`}
                        style={{ ...S.inputSm, fontSize: 11, display: "block", marginTop: 4, minWidth: 130 }}
                        placeholder={t("cfg.displayName")} title={t("cfg.displayNameHint", { ph: "{{user.name}}", interpolation: { escapeValue: false } })}
                        defaultValue={u.display_name ?? ""} disabled={busy} data-testid={`utente-nome-${u.username}`}
                        onChange={(e) => cambia(u, { display_name: e.target.value })} />
                    </td>
                    <td style={S.td}>
                      <select
                        value={b.role ?? u.role}
                        disabled={busy}
                        data-testid={`utente-ruolo-${u.username}`}
                        onChange={(e) => cambia(u, { role: e.target.value as UserRole })}
                        style={S.input}
                      >
                        {ROLES.map((r) => <option key={r} value={r}>{r}</option>)}
                      </select>
                    </td>
                    <td style={S.td}>
                      <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12 }}>
                        <input
                          type="checkbox"
                          checked={b.must_change_password ?? u.must_change_password}
                          disabled={busy}
                          onChange={(e) => cambia(u, { must_change_password: e.target.checked })}
                        />
                        {t("cfgUi.forza")}
                      </label>
                    </td>
                    <td style={S.td}>
                      {/* «Remote access» (18-12-2026): off by default. From
                          outside the panel's networks only a user with it
                          signs in; inside nothing changes. */}
                      <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12 }}
                        title={t("cfgUi.accessoRemotoAiuto")}>
                        <input
                          type="checkbox"
                          data-testid={`utente-accesso-remoto-${u.username}`}
                          checked={b.remote_access ?? u.remote_access ?? false}
                          disabled={busy}
                          onChange={(e) => cambia(u, { remote_access: e.target.checked })}
                        />
                        {t("cfgUi.accessoRemotoSi")}
                      </label>
                    </td>
                    <td style={S.td}>
                      <select
                        value={ttl === null ? "default" : ttl === 0 ? "never" : String(ttl)}
                        disabled={busy}
                        style={{ ...S.inputSm, minWidth: 110 }}
                        onChange={(e) => {
                          const v = e.target.value;
                          const ttl: number | null =
                            v === "default" ? null :
                            v === "never"   ? 0    :
                            Number(v);
                          cambia(u, { session_ttl_secs: ttl });
                        }}
                      >
                        <option value="default">{t("cfg.default")}</option>
                        <option value="never">{t("cfg.never")}</option>
                        <option value="1800">30 min</option>
                        <option value="3600">{t("cfgUi.oreN", { count: 1 })}</option>
                        <option value="7200">{t("cfgUi.oreN", { count: 2 })}</option>
                        <option value="28800">{t("cfgUi.oreN", { count: 8 })}</option>
                        <option value="86400">{t("cfgUi.oreN", { count: 24 })}</option>
                        <option value="604800">{t("cfgUi.giorniN", { n: 7 })}</option>
                        {/* Preserve custom values not in the list */}
                        {ttl !== null && ttl !== 0 &&
                         ![1800, 3600, 7200, 28800, 86400, 604800].includes(ttl) && (
                          <option value={String(ttl)}>
                            {Math.round(ttl / 60)} min
                          </option>
                        )}
                      </select>
                    </td>
                    <td style={S.td}>
                      {/* Uncontrolled, the text as typed: «zone1,» survives the
                          key that writes the comma (rc.30). The draft keeps it. */}
                      <input
                        key={`${u.username}:${(u.allowed_zones ?? []).join(",")}`}
                        style={{ ...S.inputSm, fontSize: 11, minWidth: 120 }}
                        placeholder={t("cfg.zonesPlaceholder")}
                        title={t("cfg.accessibleZonesHint")}
                        defaultValue={(u.allowed_zones ?? []).join(", ")}
                        disabled={busy}
                        data-testid={`utente-zone-${u.username}`}
                        onChange={(e) => cambia(u, { zones: e.target.value })}
                      />
                    </td>
                    <td style={S.td}>
                      <span style={{ color: "var(--brand-text-muted, #94a3b8)", fontSize: 12 }}>{fmtDate(u.updated_at_ms)}</span>
                      {modificato && (
                        <span data-testid={`utente-modificato-${u.username}`}
                          style={{ display: "block", color: "var(--brand-warning, #f59e0b)", fontSize: 11 }}>{t("cfgUi.utenteNonSalvato")}</span>
                      )}
                    </td>
                    <td style={S.td}>
                      <div style={{ display: "flex", gap: 6 }}>
                        <CampoPassword
                          value={resetBuf[u.username] ?? ""}
                          placeholder={t("cfg.newPasswordPh")}
                          onChange={(e) => setResetBuf((prev) => ({ ...prev, [u.username]: e.target.value }))}
                          style={{ ...S.inputSm, minWidth: 170 }}
                        />
                        <button
                          type="button"
                          disabled={busy || !(resetBuf[u.username] ?? "").length}
                          onClick={() => onResetPassword(u.username)}
                          style={S.btn("primary")}
                        >
                          Reset
                        </button>
                      </div>
                    </td>
                    <td style={S.td}>
                      <button
                        type="button"
                        disabled={busy || isSelf}
                        onClick={() => onDelete(u.username)}
                        style={S.btn("danger")}
                        title={isSelf ? t("cfgUi.youCannotDeleteYourOwn2") : t("cfgUi.deleteUser")}
                      >
                        {t("cfgUi.delete")}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>

      <div style={S.section}>
        <div style={S.sectionTitle}>{t("cfgUi.newUser")}</div>
        <div style={{
          display: "grid",
          gridTemplateColumns: "1fr 1fr 130px auto",
          gap: 8,
          alignItems: "end",
        }}>
          <div>
            <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "block", marginBottom: 4 }}>{t("cfg.username")}</label>
            <input
              type="text"
              value={newUser.username}
              onChange={(e) => setNewUser((s) => ({ ...s, username: e.target.value }))}
              style={S.input}
              placeholder={t("cfgUi.esOperatore")}
            />
          </div>
          <div>
            <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "block", marginBottom: 4 }}>{t("cfg.initialPassword")}</label>
            <CampoPassword
              value={newUser.password}
              onChange={(e) => setNewUser((s) => ({ ...s, password: e.target.value }))}
              style={S.input}
            />
          </div>
          <div>
            <label style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", display: "block", marginBottom: 4 }}>{t("cfg.role")}</label>
            <select
              value={newUser.role}
              onChange={(e) => setNewUser((s) => ({ ...s, role: e.target.value as UserRole }))}
              style={S.input}
            >
              {ROLES.map((r) => <option key={r} value={r}>{r}</option>)}
            </select>
          </div>
          <button
            type="button"
            onClick={onCreate}
            disabled={busy || !newUser.username.trim() || !newUser.password}
            style={S.btn("success")}
          >
            {t("cfgUi.creaPiu")}
          </button>
        </div>
        <label style={{ display: "inline-flex", alignItems: "center", gap: 6, fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", marginTop: 8 }}>
          <input
            type="checkbox"
            checked={newUser.must_change_password ?? true}
            onChange={(e) => setNewUser((s) => ({ ...s, must_change_password: e.target.checked }))}
          />
          {t("cfgUi.forzaCambioPassword")}
        </label>
      </div>
      <LdapSection />
    </div>
  );
}
