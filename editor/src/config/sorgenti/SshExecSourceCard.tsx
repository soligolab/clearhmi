import { useState } from "react";
import { useTranslation } from "react-i18next";
import { TagInput } from "@/components/TagInput";
import { CampoNumero } from "@/components/CampoNumero";
import { CampoPassword } from "@/components/CampoPassword";
import type { SshExecSource, SshExecTarget, TagDataType, TagDef } from "@/types";
import { S } from "@/config/comuni";
import { SezioneSorgente } from "@/config/sorgenti/card/SezioneSorgente";
import { TestataSorgente } from "@/config/sorgenti/card/TestataSorgente";

// ── SSH command ───────────────────────────────────────────────────────────────
// Plan docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md, phase 2: a
// write of true to the command tag runs one command over SSH on every enabled
// target. The password goes to secrets.yaml, as the other source passwords.

export function emptySshExec(): SshExecSource {
  return { kind: "ssh_exec", id: "ssh", username: "root", command: "", port: 22, timeout_ms: 15000, command_tag: "", targets: [] };
}

/** The four tag fields of a target, in the order the card shows them. */
const TAG_FIELDS: { key: keyof SshExecTarget; label: string; type: TagDataType }[] = [
  { key: "host_tag", label: "sshExec.hostTag", type: "string" },
  { key: "enabled_tag", label: "sshExec.enabledTag", type: "bool" },
  { key: "ok_tag", label: "sshExec.okTag", type: "bool" },
  { key: "last_error_tag", label: "sshExec.lastErrorTag", type: "string" },
];

export function SshExecSourceCard({
  source,
  onChange,
  onDelete,
}: {
  source: SshExecSource;
  onChange: (s: SshExecSource) => void;
  onDelete: () => void;
  onCreateTag: (t: TagDef) => void;
}) {
  const { t } = useTranslation();
  const [collapsed, setCollapsed] = useState(false);
  const upd = (patch: Partial<SshExecSource>) => onChange({ ...source, ...patch });
  const updTarget = (idx: number, patch: Partial<SshExecTarget>) =>
    upd({ targets: source.targets.map((x, i) => (i === idx ? { ...x, ...patch } : x)) });
  const label = { fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 3 } as const;

  return (
    <div style={S.card} data-testid="ssh-exec-card">
      <TestataSorgente
        tipo="SSH"
        colore="var(--brand-warning, #eab308)"
        id={source.id}
        enabled={source.enabled !== false}
        onEnabled={(on) => onChange({ ...source, enabled: on ? undefined : false })}
        riepilogo={t("sshExec.summary", { n: source.targets.length, command: source.command || "—" })}
        aperta={!collapsed}
        onToggle={() => setCollapsed((c) => !c)}
        azioni={<button style={S.btn("danger")} onClick={onDelete}>{t("cfgUi.delete")}</button>}
      />
      {!collapsed && (
        <div style={{ padding: "0 16px 14px" }}>
          <p style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", margin: "0 0 8px" }}>{t("sshExec.intro")}</p>
          <SezioneSorgente titolo={t("sorgenti.sezioni.collegamento")}>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 80px 120px 1fr", gap: 12, marginBottom: 8 }}>
              <div>
                <label style={label}>{t("sshExec.username")}</label>
                <input value={source.username} style={S.input} spellCheck={false} autoComplete="off"
                  data-testid="ssh-exec-username"
                  onChange={(e) => upd({ username: e.target.value.trim() })} />
              </div>
              <div>
                <label style={label}>{t("sshExec.password")}</label>
                <CampoPassword value={source.password ?? ""} style={S.input} autoComplete="new-password"
                  placeholder={t("sshExec.passwordPh")}
                  onChange={(e) => upd({ password: e.target.value || undefined })} />
              </div>
              <div>
                <label style={label}>{t("sshExec.port")}</label>
                <CampoNumero min={1} max={65535} value={source.port} style={S.input}
                  onTesto={(v) => upd({ port: Number(v) || 22 })} />
              </div>
              <div>
                <label style={label}>{t("sshExec.timeout")}</label>
                <CampoNumero min={1000} value={source.timeout_ms} style={S.input}
                  onTesto={(v) => upd({ timeout_ms: Number(v) })} />
              </div>
              <div>
                <label style={label}>{t("cfgUi.sourceId")}</label>
                <input value={source.id} style={S.input} spellCheck={false} onChange={(e) => upd({ id: e.target.value })} />
              </div>
            </div>
            <label style={{ display: "flex", gap: 8, alignItems: "flex-start", fontSize: 12, marginTop: 4 }}
                   data-testid="ssh-exec-any-host-key">
              <input type="checkbox" checked={source.accept_any_host_key === true}
                onChange={(e) => upd({ accept_any_host_key: e.target.checked ? true : undefined })} />
              <span>
                <strong>{t("sshExec.anyHostKey")}</strong>
                <span style={{ display: "block", color: "var(--brand-text-muted, #94a3b8)" }}>{t("sshExec.anyHostKeyHint")}</span>
              </span>
            </label>
          </SezioneSorgente>
          <SezioneSorgente titolo={t("sshExec.commandSection")}>
            <div style={{ display: "grid", gridTemplateColumns: "2fr 1fr", gap: 12 }}>
              <div>
                <label style={label}>{t("sshExec.command")}</label>
                <input value={source.command} style={S.input} spellCheck={false} placeholder="reboot"
                  data-testid="ssh-exec-command"
                  onChange={(e) => upd({ command: e.target.value })} />
              </div>
              <div data-testid="ssh-exec-command-tag">
                <label style={label}>{t("sshExec.commandTag")}</label>
                <TagInput value={source.command_tag} placeholder={t("cfg.swsTagIdPh")} style={S.input} tipoSuggerito="bool"
                  onChange={(v) => upd({ command_tag: v.trim() })} />
              </div>
            </div>
            <p style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", margin: "6px 0 0" }}>{t("sshExec.commandHint")}</p>
          </SezioneSorgente>
          <SezioneSorgente titolo={`${t("sshExec.targets")} (${source.targets.length})`}>
            {source.targets.map((x, idx) => (
              <div key={idx} data-testid="ssh-exec-target"
                style={{ border: "1px solid var(--brand-border, #334155)", borderRadius: 6, padding: 10, marginBottom: 8 }}>
                <div style={{ display: "flex", gap: 6, alignItems: "flex-end", marginBottom: 8 }}>
                  <div style={{ flex: 1 }}>
                    <label style={label}>{t("sshExec.host")}</label>
                    <input value={x.host ?? ""} placeholder="10.0.1.20" style={S.input} spellCheck={false}
                      data-testid="ssh-exec-host"
                      onChange={(e) => updTarget(idx, { host: e.target.value.trim() || undefined })} />
                  </div>
                  <button style={S.btnXs} title={t("cfgUi.delete")}
                    onClick={() => upd({ targets: source.targets.filter((_, i) => i !== idx) })}>✕</button>
                </div>
                <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 8 }}>
                  {TAG_FIELDS.map((f) => (
                    <div key={f.key} data-testid={`ssh-exec-${f.key}`}>
                      <label style={label}>{t(f.label)}</label>
                      <TagInput value={x[f.key] ?? ""} placeholder={t("cfg.swsTagIdPh")} style={S.inputSm} tipoSuggerito={f.type}
                        onChange={(v) => updTarget(idx, { [f.key]: v.trim() || undefined })} />
                    </div>
                  ))}
                </div>
              </div>
            ))}
            <button style={S.btn("ghost")} data-testid="ssh-exec-add-target"
              onClick={() => upd({ targets: [...source.targets, {}] })}>{t("sshExec.addTarget")}</button>
          </SezioneSorgente>
        </div>
      )}
    </div>
  );
}
