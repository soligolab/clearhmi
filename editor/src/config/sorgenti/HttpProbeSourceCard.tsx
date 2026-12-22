import { useState } from "react";
import { useTranslation } from "react-i18next";
import { TagInput } from "@/components/TagInput";
import { CampoNumero } from "@/components/CampoNumero";
import type { HttpProbeSource, HttpProbeTarget, TagDataType, TagDef } from "@/types";
import { S } from "@/config/comuni";
import { SezioneSorgente } from "@/config/sorgenti/card/SezioneSorgente";
import { TestataSorgente } from "@/config/sorgenti/card/TestataSorgente";

// ── HTTP probe ────────────────────────────────────────────────────────────────
// Plan docs/plans/2026-12-09-banco-cicli-alimentazione-plx800.md, phase 1: an
// HTTP GET to each target at a fixed interval. Only status 200 is «online».
// Read only: the source writes its output tags and never writes a device.

export function emptyHttpProbe(): HttpProbeSource {
  return { kind: "http_probe", id: "probe", poll_interval_ms: 500, timeout_ms: 2000, targets: [] };
}

/** The six tag fields of a target, in the order the card shows them. */
const TAG_FIELDS: { key: keyof HttpProbeTarget; label: string; type: TagDataType }[] = [
  { key: "url_tag", label: "httpProbe.urlTag", type: "string" },
  { key: "enabled_tag", label: "httpProbe.enabledTag", type: "bool" },
  { key: "online_tag", label: "httpProbe.onlineTag", type: "bool" },
  { key: "last_ok_tag", label: "httpProbe.lastOkTag", type: "datetime" },
  { key: "response_ms_tag", label: "httpProbe.responseMsTag", type: "i64" },
  { key: "http_status_tag", label: "httpProbe.httpStatusTag", type: "i64" },
];

export function HttpProbeSourceCard({
  source,
  onChange,
  onDelete,
}: {
  source: HttpProbeSource;
  onChange: (s: HttpProbeSource) => void;
  onDelete: () => void;
  onCreateTag: (t: TagDef) => void;
}) {
  const { t } = useTranslation();
  const [collapsed, setCollapsed] = useState(false);
  const upd = (patch: Partial<HttpProbeSource>) => onChange({ ...source, ...patch });
  const updTarget = (idx: number, patch: Partial<HttpProbeTarget>) =>
    upd({ targets: source.targets.map((x, i) => (i === idx ? { ...x, ...patch } : x)) });
  const label = { fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 3 } as const;

  return (
    <div style={S.card} data-testid="http-probe-card">
      <TestataSorgente
        tipo="HTTP PROBE"
        colore="var(--brand-info, #0ea5e9)"
        id={source.id}
        enabled={source.enabled !== false}
        onEnabled={(on) => onChange({ ...source, enabled: on ? undefined : false })}
        riepilogo={t("httpProbe.summary", { n: source.targets.length })}
        aperta={!collapsed}
        onToggle={() => setCollapsed((c) => !c)}
        azioni={<button style={S.btn("danger")} onClick={onDelete}>{t("cfgUi.delete")}</button>}
      />
      {!collapsed && (
        <div style={{ padding: "0 16px 14px" }}>
          <p style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", margin: "0 0 8px" }}>{t("httpProbe.intro")}</p>
          <SezioneSorgente titolo={t("sorgenti.sezioni.collegamento")}>
            <div style={{ display: "grid", gridTemplateColumns: "120px 120px 1fr", gap: 12, marginBottom: 8 }}>
              <div>
                <label style={label}>{t("httpProbe.poll")}</label>
                <CampoNumero min={100} value={source.poll_interval_ms} style={S.input}
                  onTesto={(v) => upd({ poll_interval_ms: Number(v) })} />
              </div>
              <div>
                <label style={label}>{t("httpProbe.timeout")}</label>
                <CampoNumero min={100} value={source.timeout_ms} style={S.input}
                  onTesto={(v) => upd({ timeout_ms: Number(v) })} />
              </div>
              <div>
                <label style={label}>{t("cfgUi.sourceId")}</label>
                <input value={source.id} style={S.input} spellCheck={false} onChange={(e) => upd({ id: e.target.value })} />
              </div>
            </div>
            <label style={{ display: "flex", gap: 8, alignItems: "flex-start", fontSize: 12, marginTop: 4 }}
                   data-testid="http-probe-verify-tls">
              <input type="checkbox" checked={source.verify_tls === true}
                onChange={(e) => upd({ verify_tls: e.target.checked ? true : undefined })} />
              <span>
                <strong>{t("httpProbe.verifyTls")}</strong>
                <span style={{ display: "block", color: "var(--brand-text-muted, #94a3b8)" }}>{t("httpProbe.verifyTlsHint")}</span>
              </span>
            </label>
          </SezioneSorgente>
          <SezioneSorgente titolo={`${t("httpProbe.targets")} (${source.targets.length})`}>
            {source.targets.map((x, idx) => (
              <div key={idx} data-testid="http-probe-target"
                style={{ border: "1px solid var(--brand-border, #334155)", borderRadius: 6, padding: 10, marginBottom: 8 }}>
                <div style={{ display: "flex", gap: 6, alignItems: "flex-end", marginBottom: 8 }}>
                  <div style={{ flex: 1 }}>
                    <label style={label}>{t("httpProbe.url")}</label>
                    <input value={x.url ?? ""} placeholder="https://10.0.1.20:7443/health" style={S.input} spellCheck={false}
                      data-testid="http-probe-url"
                      onChange={(e) => updTarget(idx, { url: e.target.value.trim() || undefined })} />
                  </div>
                  <button style={S.btnXs} title={t("cfgUi.delete")}
                    onClick={() => upd({ targets: source.targets.filter((_, i) => i !== idx) })}>✕</button>
                </div>
                <div style={{ display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: 8 }}>
                  {TAG_FIELDS.map((f) => (
                    <div key={f.key} data-testid={`http-probe-${f.key}`}>
                      <label style={label}>{t(f.label)}</label>
                      <TagInput value={x[f.key] ?? ""} placeholder={t("cfg.swsTagIdPh")} style={S.inputSm} tipoSuggerito={f.type}
                        onChange={(v) => updTarget(idx, { [f.key]: v.trim() || undefined })} />
                    </div>
                  ))}
                </div>
              </div>
            ))}
            <button style={S.btn("ghost")} data-testid="http-probe-add-target"
              onClick={() => upd({ targets: [...source.targets, {}] })}>{t("httpProbe.addTarget")}</button>
          </SezioneSorgente>
        </div>
      )}
    </div>
  );
}
