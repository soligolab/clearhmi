import { useState } from "react";
import { useTranslation } from "react-i18next";
import { TagInput } from "@/components/TagInput";
import { CampoNumero } from "@/components/CampoNumero";
import type { LogicLabMapping, LogicLabSource, TagDef } from "@/types";
import { S } from "@/config/comuni";
import { SezioneSorgente } from "@/config/sorgenti/card/SezioneSorgente";
import { TestataSorgente } from "@/config/sorgenti/card/TestataSorgente";
import { DiscoveryLogicLab } from "@/config/sorgenti/logiclab/DiscoveryLogicLab";

// ── LogicLab (memory of LLExec) ───────────────────────────────────────────────
// Plan docs/plans/2026-11-23-logiclab-memoria-diretta.md, phase 1: the PLC on
// the same device, read through the plugin LLXPlugin_SwsBridge. Read only; the
// symbols are names of PLC.sym.xml (`cnt`, `main.swsReal`, `arr[5]`).

export function emptyLogicLab(): LogicLabSource {
  return { kind: "logiclab", id: "plc", poll_interval_ms: 100, points: [] };
}

export function LogicLabSourceCard({
  source,
  onChange,
  onDelete,
}: {
  source: LogicLabSource;
  onChange: (s: LogicLabSource) => void;
  onDelete: () => void;
  onCreateTag: (t: TagDef) => void;
}) {
  const { t } = useTranslation();
  const [collapsed, setCollapsed] = useState(false);
  const [sfoglia, setSfoglia] = useState(false);
  const upd = (patch: Partial<LogicLabSource>) => onChange({ ...source, ...patch });
  const updPoint = (idx: number, patch: Partial<LogicLabMapping>) =>
    upd({ points: source.points.map((p, i) => (i === idx ? { ...p, ...patch } : p)) });
  const label = { fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 3 } as const;

  return (
    <div style={S.card} data-testid="logiclab-card">
      <TestataSorgente
        tipo="LOGICLAB"
        colore="var(--brand-success, #22c55e)"
        id={source.id}
        enabled={source.enabled !== false}
        onEnabled={(on) => onChange({ ...source, enabled: on ? undefined : false })}
        riepilogo={t(source.writes ? "logiclab.summaryWrites" : "logiclab.summary", { n: source.points.length })}
        aperta={!collapsed}
        onToggle={() => setCollapsed((c) => !c)}
        azioni={<button style={S.btn("danger")} onClick={onDelete}>{t("cfgUi.delete")}</button>}
      />
      {!collapsed && (
        <div style={{ padding: "0 16px 14px" }}>
          <p style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)", margin: "0 0 8px" }}>{t("logiclab.intro")}</p>
          <SezioneSorgente titolo={t("sorgenti.sezioni.collegamento")}>
            <div style={{ display: "grid", gridTemplateColumns: "120px 1fr 1fr", gap: 12, marginBottom: 8 }}>
              <div>
                <label style={label}>{t("logiclab.poll")}</label>
                <CampoNumero min={20} value={source.poll_interval_ms} style={S.input}
                  onTesto={(v) => upd({ poll_interval_ms: Number(v) })} />
              </div>
              <div>
                <label style={label}>{t("logiclab.socket")}</label>
                <input value={source.socket ?? ""} placeholder="sws-llx-0" style={S.input} spellCheck={false}
                  onChange={(e) => upd({ socket: e.target.value.trim() || undefined })} />
              </div>
              <div>
                <label style={label}>{t("cfgUi.sourceId")}</label>
                <input value={source.id} style={S.input} spellCheck={false} onChange={(e) => upd({ id: e.target.value })} />
              </div>
            </div>
            <label style={{ display: "flex", gap: 8, alignItems: "flex-start", fontSize: 12, marginTop: 4 }}
                   data-testid="logiclab-writes">
              <input type="checkbox" checked={source.writes === true}
                onChange={(e) => upd({ writes: e.target.checked ? true : undefined })} />
              <span>
                <strong>{t("logiclab.writes")}</strong>
                <span style={{ display: "block", color: "var(--brand-text-muted, #94a3b8)" }}>{t("logiclab.writesHint")}</span>
              </span>
            </label>
          </SezioneSorgente>
          <SezioneSorgente titolo={`${t("sorgenti.sezioni.variabili")} (${source.points.length})`}>
            <button style={{ ...S.btn("primary"), marginBottom: 8 }} data-testid="logiclab-browse"
              onClick={() => setSfoglia(true)}>{t("logiclab.browse")}</button>
            {sfoglia && <DiscoveryLogicLab source={source} onChange={onChange} onClose={() => setSfoglia(false)} />}
            {source.points.map((p, idx) => (
              <div key={idx} data-testid="logiclab-point" style={{ display: "flex", gap: 6, alignItems: "center", marginBottom: 6, flexWrap: "wrap" }}>
                <TagInput value={p.tag} onChange={(v) => updPoint(idx, { tag: v })} placeholder={t("cfg.swsTagIdPh")}
                  style={{ ...S.inputSm, width: 180 }} />
                <input value={p.symbol} onChange={(e) => updPoint(idx, { symbol: e.target.value })}
                  placeholder={t("logiclab.symbolPh")} style={{ ...S.inputSm, width: 220 }} spellCheck={false} />
                <button style={S.btnXs} onClick={() => upd({ points: source.points.filter((_, i) => i !== idx) })}>✕</button>
              </div>
            ))}
            <button style={S.btn("ghost")} data-testid="logiclab-add-point"
              onClick={() => upd({ points: [...source.points, { tag: "", symbol: "" }] })}>{t("logiclab.addPoint")}</button>
          </SezioneSorgente>
        </div>
      )}
    </div>
  );
}
