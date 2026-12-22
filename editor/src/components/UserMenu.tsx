import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { DROP_LABEL, DROP_ITEM, DROP_PANEL, DROP_SEP, useOutsideClose } from "@/components/headerStyles";
import { useAppStore, type Role } from "@/store";
import { prefissoGateway, progettoDalPercorso } from "@/api/prefisso";
import { UI_LANGS, setUiLang } from "@/i18n";
import type { ThemeMode } from "@/theme";
import { openMyAiKeys } from "@/components/MyAiKeys";
import { openMyTwoFactor } from "@/components/MyTwoFactor";

/** Role pill colours. The three dark ones keep a fixed light text; Viewer uses
 *  the themed surface and therefore the themed text colour. */
function roleStyle(role: Role): React.CSSProperties {
  return {
    padding: "1px 6px",
    borderRadius: 3,
    background: role === "Admin" ? "var(--hmi-danger-bg, #7c2d12)"
      : role === "Supervisor" ? "var(--hmi-select-bg, #7e22ce)"
      : role === "Operator" ? "var(--hmi-select-bg, #1e3a8a)" : "var(--brand-surface-2, #334155)",
    color: role === "Viewer" ? "var(--brand-text, #e2e8f0)" : "var(--hmi-text, #f8fafc)",
    fontSize: 11,
    fontWeight: 600,
  };
}

/** The initials of a name, for the avatar: «Mauro Rossi» → «MR», «admin» → «AD». */
export function initials(name: string): string {
  const parts = name.trim().split(/[\s._-]+/).filter(Boolean);
  if (parts.length === 0) return "?";
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
}

/** A choice of a few values, as segments (phase 2c). */
function Segments<T extends string>({ value, options, onChange, label, testid }: {
  value: T; options: { value: T; label: string }[]; onChange: (v: T) => void; label: string; testid: string;
}) {
  return (
    <div role="radiogroup" aria-label={label} data-testid={testid}
      style={{ display: "inline-flex", border: "1px solid var(--brand-border, #475569)", borderRadius: 6, overflow: "hidden" }}>
      {options.map((o, i) => (
        <button key={o.value} type="button" role="radio" aria-checked={value === o.value}
          onClick={() => onChange(o.value)}
          style={{
            padding: "4px 10px", fontSize: 12, cursor: "pointer", border: "none",
            borderLeft: i === 0 ? "none" : "1px solid var(--brand-border, #475569)",
            background: value === o.value ? "var(--brand-surface-2, #334155)" : "transparent",
            color: value === o.value ? "var(--brand-text, #e2e8f0)" : "var(--brand-text-muted, #94a3b8)",
            fontWeight: value === o.value ? 600 : 400,
          }}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

/**
 * The avatar menu (phase 2c, 10-12-2026): who you are (name, login, role,
 * company), language and theme as segments, the account, and the way out at
 * the bottom.
 *
 * Deliberately contains no privileged action — it is identical for every role,
 * so nothing here needs a permission check.
 */
export function UserMenu({ onLogout }: { onLogout: () => void }) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const ref             = useRef<HTMLDivElement>(null);
  const authUser        = useAppStore((s) => s.authUser);
  const authRole        = useAppStore((s) => s.authRole);
  const profilo         = useAppStore((s) => s.authProfilo);
  const themeMode       = useAppStore((s) => s.themeMode);
  const setThemeMode    = useAppStore((s) => s.setThemeMode);
  const company         = progettoDalPercorso()?.azienda;

  useOutsideClose(ref, open, () => setOpen(false));

  const name = profilo?.name || authUser || "—";
  const row: React.CSSProperties = {
    display: "flex", alignItems: "center", justifyContent: "space-between",
    gap: 12, padding: "6px 14px", fontSize: 13,
    color: "var(--brand-text-2, #cbd5e1)",
  };

  return (
    <div ref={ref} style={{ position: "relative" }}>
      <button
        data-testid="user-menu"
        onClick={() => setOpen((v) => !v)}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={t("header.userMenuTitle", { user: authUser ?? "—" })}
        title={t("header.userMenuTitle", { user: authUser ?? "—" })}
        style={{
          width: 36, height: 36, borderRadius: "50%", cursor: "pointer", padding: 0, flexShrink: 0,
          background: "var(--brand-surface-2, #334155)", color: "var(--brand-text, #e2e8f0)",
          border: "1px solid var(--brand-border, #475569)",
          boxShadow: open ? "0 0 0 2px var(--brand-primary, #c2500f)" : "none",
          fontSize: 12, fontWeight: 600,
        }}
      >
        {initials(name === "—" ? "?" : name)}
      </button>
      {open && (
        <div role="menu" style={{ ...DROP_PANEL, minWidth: 280 }}>
          <div style={{ padding: "10px 14px", display: "flex", gap: 10, alignItems: "center" }}>
            <span aria-hidden style={{
              width: 36, height: 36, borderRadius: "50%", flexShrink: 0, display: "inline-flex",
              alignItems: "center", justifyContent: "center", fontSize: 12, fontWeight: 600,
              background: "var(--brand-surface-2, #334155)", color: "var(--brand-text, #e2e8f0)",
            }}>{initials(name === "—" ? "?" : name)}</span>
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 13, fontWeight: 600, color: "var(--brand-text, #e2e8f0)" }}>{name}</div>
              {profilo?.name && authUser && (
                <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>{authUser}</div>
              )}
              <div style={{ display: "flex", gap: 6, alignItems: "center", marginTop: 3, fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
                {authRole && <span data-testid="user-menu-role" style={roleStyle(authRole)}>{authRole}</span>}
                {company && <span>{company}</span>}
              </div>
            </div>
          </div>
          <div style={DROP_SEP} />
          <div style={DROP_LABEL}>{t("header.preferences")}</div>
          <div style={row}>
            <span>{t("uiLang.label")}</span>
            <Segments testid="user-menu-lang" label={t("uiLang.label")} value={i18n.language}
              options={UI_LANGS.map((l) => ({ value: l.code, label: l.code.toUpperCase() }))}
              onChange={(v) => setUiLang(v)} />
          </div>
          <div style={row}>
            <span>{t("theme.label")}</span>
            <Segments<ThemeMode> testid="user-menu-theme" label={t("theme.label")} value={themeMode}
              options={(["light", "dark", "system"] as ThemeMode[]).map((m) => ({ value: m, label: t(`theme.${m}`) }))}
              onChange={(v) => setThemeMode(v)} />
          </div>
          <div style={DROP_SEP} />
          <div style={DROP_LABEL}>{t("header.account")}</div>
          {/* The user's own AI keys: only in the cloud, where there is an account (15-11-2026). */}
          {prefissoGateway() !== "" && (
            <button style={DROP_ITEM} data-testid="user-menu-ai-keys"
              onClick={() => { setOpen(false); void openMyAiKeys(t("myAiKeys.title")); }}>
              {t("myAiKeys.title")}
            </button>
          )}
          {/* The account's two-factor authentication (22-11-2026): the window
              says so when this instance has no accounts. */}
          <button style={DROP_ITEM} data-testid="user-menu-two-factor"
            onClick={() => { setOpen(false); void openMyTwoFactor(t("twoFactor.menu")); }}>
            {t("twoFactor.menu")}
          </button>
          <div style={DROP_SEP} />
          <button style={DROP_ITEM} data-testid="user-menu-logout" onClick={() => { onLogout(); setOpen(false); }}>
            {t("menu.logout")}
          </button>
        </div>
      )}
    </div>
  );
}
