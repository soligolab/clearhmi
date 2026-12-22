/** Configurazione → Progetto → Energia (05-12-2026, plan
 *  docs/plans/2026-11-01-gestione-energia.md, phase 1).
 *
 *  The maintainer: «un componente globale in cui inserisco tutti i generatori,
 *  utilizzatori e moduli bidirezionali». Who brings energy (grid, production,
 *  storage), the house, and the consumers in a tree with the sub-meters. Next
 *  to each row, when the engine runs (on the device, or the linked panel), the
 *  power now and the energy of today. */
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import type { EnergyConfig, EnergyMeter, EnergyNode } from "@/types";
import { S, SaveBar } from "@/config/comuni";
import { useAppStore } from "@/store";
import { TagInput } from "@/components/TagInput";
import { CampoNumero } from "@/components/CampoNumero";
import { testoValoreTag } from "@/editor/RigaTagLive";
import {
  addChild, counterFor, flatten, idFrom, indentNode, moveNode, outdentNode, removeNode, updateNode, usedIds,
} from "@/config/energia/energyModel";
import { FONT_IDE_MONO } from "@/ui/fontIde";

const LABEL = { fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 3 } as const;
const ROW = { display: "flex", gap: 6, alignItems: "flex-end", flexWrap: "wrap", marginBottom: 6 } as const;
const BOX = {
  border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 6, padding: "10px 12px", marginBottom: 12,
} as const;
const SMALL_BTN = { ...S.btn("ghost"), padding: "3px 7px", fontSize: 12 } as const;
/** An id the IDE gave, not yet named: it follows the name until the first save. */
const autoId = (id: string) => /^(item|pv|battery)(_\d+)?$/.test(id);

/** The power now and the energy of today of an id, from the tags the engine writes. */
function Live({ id }: { id: string }) {
  const { t } = useTranslation();
  const power = useAppStore((s) => s.tagValues[`energy.${id}.power`]);
  const today = useAppStore((s) => s.tagValues[`energy.${id}.today`]);
  if (!power && !today) return null;
  return (
    <span data-testid={`energy-live-${id}`} style={{ fontSize: 12, color: "var(--hmi-success-text, #34d399)", fontFamily: FONT_IDE_MONO, marginLeft: 6 }}>
      {power ? `${testoValoreTag(power.value, 0)} W` : ""}{power && today ? " · " : ""}
      {today ? t("energyTab.today", { kwh: testoValoreTag(today.value, 2) }) : ""}
    </span>
  );
}

function Field({ label, children, width = 220 }: { label: string; children: React.ReactNode; width?: number }) {
  return <label style={{ width }}><span style={LABEL}>{label}</span>{children}</label>;
}

export function EnergyTab() {
  const { t } = useTranslation();
  const project = useAppStore((s) => s.project);
  const remoteConnected = useAppStore((s) => s.remoteConnected);
  const markSaveOk = useAppStore((s) => s.markSaveOk);
  const [cfg, setCfg] = useState<EnergyConfig>(() => project?.energy ?? {});
  const [touched, setTouched] = useState(false);
  const [coverage, setCoverage] = useState<Record<string, number>>({});

  useEffect(() => { if (!touched) setCfg(project?.energy ?? {}); }, [project, touched]);
  useEffect(() => {
    api.energyStatus(remoteConnected)
      .then((s) => setCoverage(Object.fromEntries(s.elements.map((e) => [e.id, e.coverage_7d_pct]))))
      .catch(() => setCoverage({}));
  }, [remoteConnected]);

  const change = (patch: Partial<EnergyConfig>) => { setTouched(true); setCfg((c) => ({ ...c, ...patch })); };
  const taken = useMemo(() => usedIds(cfg), [cfg]);
  const nodes = flatten(cfg.consumers);
  // The ids already saved: the energy database keeps them, so they stay.
  const saved = useMemo(() => usedIds(project?.energy ?? {}), [project]);

  async function save() {
    const empty = !cfg.grid && !cfg.production?.length && !cfg.storage?.length && !cfg.house_power_tag && !cfg.consumers?.length;
    const value = empty ? null : cfg;
    await api.saveEnergy(value);
    useAppStore.setState((s) => (s.project ? { project: { ...s.project, energy: value } } : {}));
    markSaveOk();
    setTouched(false);
  }

  const tag = (value: string | undefined, onChange: (v: string | undefined) => void, testid: string) => (
    <div data-testid={testid}><TagInput style={S.inputSm} value={value ?? ""} onChange={(v) => onChange(v.trim() || undefined)} /></div>
  );

  /** The proposal of a counter for a power, when the device has one. */
  const proposal = (power: string | undefined, counter: string | undefined, use: (c: string) => void, testid: string) => {
    if (counter) return null;
    const c = counterFor(power, project)[0];
    if (!c) return null;
    return (
      <button data-testid={testid} style={SMALL_BTN} title={t("energyTab.counterHint")} onClick={() => use(c)}>
        {t("energyTab.useCounter", { tag: c })}
      </button>
    );
  };

  const meterBox = (m: EnergyMeter, set: (m: EnergyMeter) => void, remove: () => void, kind: "grid" | "production" | "storage") => (
    <div key={m.id} style={{ ...ROW, borderTop: "1px solid var(--brand-surface, #1e293b)", paddingTop: 6 }}>
      <Field label={t("energyTab.name")} width={160}>
        <input style={S.inputSm} value={m.name ?? ""} onChange={(e) => set({ ...m, name: e.target.value,
          ...(kind !== "grid" && autoId(m.id) && !saved.has(m.id) ? { id: idFrom(e.target.value || kind, taken) } : {}) })} />
      </Field>
      <Field label={t(`energyTab.power_${kind}`)}>{tag(m.power_tag, (v) => set({ ...m, power_tag: v }), `energy-${m.id}-power`)}</Field>
      <Field label={t(`energyTab.in_${kind}`)}>{tag(m.counter_in, (v) => set({ ...m, counter_in: v }), `energy-${m.id}-in`)}</Field>
      {kind !== "production" && (
        <Field label={t(`energyTab.out_${kind}`)}>{tag(m.counter_out, (v) => set({ ...m, counter_out: v }), `energy-${m.id}-out`)}</Field>
      )}
      {proposal(m.power_tag, m.counter_in, (c) => set({ ...m, counter_in: c }), `energy-${m.id}-propose`)}
      <Live id={m.id} />
      <button style={S.btn("danger")} onClick={remove} title={t("energyTab.remove")}>✕</button>
    </div>
  );

  const newMeter = (base: string): EnergyMeter => ({ id: idFrom(base, taken), name: "" });

  return (
    <div style={S.section}>
      <SaveBar onSave={save} section="energy" dirty={touched} />
      <div style={S.sectionTitle}>{t("energyTab.title")}</div>
      <p style={{ fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", marginTop: 0 }}>{t("energyTab.intro")}</p>

      <div style={BOX}>
        <div style={{ fontWeight: 600, marginBottom: 6 }}>{t("energyTab.grid")}</div>
        {cfg.grid
          ? meterBox(cfg.grid, (g) => change({ grid: g }), () => change({ grid: undefined }), "grid")
          : <button style={SMALL_BTN} data-testid="energy-add-grid" onClick={() => change({ grid: { id: "grid", name: t("energyTab.gridName") } })}>{t("energyTab.addGrid")}</button>}
      </div>

      {(["production", "storage"] as const).map((kind) => (
        <div key={kind} style={BOX}>
          <div style={{ fontWeight: 600, marginBottom: 6 }}>{t(`energyTab.${kind}`)}</div>
          {(cfg[kind] ?? []).map((m, i) => meterBox(m,
            (nm) => change({ [kind]: (cfg[kind] ?? []).map((x, k) => (k === i ? nm : x)) }),
            () => change({ [kind]: (cfg[kind] ?? []).filter((_, k) => k !== i) }), kind))}
          <button style={SMALL_BTN} data-testid={`energy-add-${kind}`}
            onClick={() => change({ [kind]: [...(cfg[kind] ?? []), newMeter(kind === "production" ? "pv" : "battery")] })}>
            {t(`energyTab.add_${kind}`)}
          </button>
        </div>
      ))}

      <div style={BOX}>
        <div style={{ fontWeight: 600, marginBottom: 6 }}>{t("energyTab.house")}<Live id="house" /></div>
        <div style={ROW}>
          <Field label={t("energyTab.housePower")} width={300}>
            {tag(cfg.house_power_tag, (v) => change({ house_power_tag: v }), "energy-house-power")}
          </Field>
        </div>
        <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("energyTab.houseHelp")}</div>
      </div>

      <div style={BOX}>
        <div style={{ fontWeight: 600, marginBottom: 6 }}>{t("energyTab.consumers")}</div>
        <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", marginBottom: 6 }}>{t("energyTab.consumersHelp")}</div>
        {nodes.map(({ node, path }) => {
          const set = (patch: Partial<EnergyNode>) => change({ consumers: updateNode(cfg.consumers ?? [], path, patch) });
          return (
            <div key={path.join(".")} data-testid={`energy-node-${node.id}`}
              style={{ ...ROW, paddingLeft: (path.length - 1) * 24, borderTop: "1px solid var(--brand-surface, #1e293b)", paddingTop: 6 }}>
              <Field label={t("energyTab.name")} width={160}>
                <input style={S.inputSm} value={node.name ?? ""} onChange={(e) => set({ name: e.target.value,
                  ...(autoId(node.id) && !saved.has(node.id) ? { id: idFrom(e.target.value || "item", taken) } : {}) })} />
              </Field>
              <Field label={t("energyTab.power_consumer")}>{tag(node.power_tag, (v) => set({ power_tag: v }), `energy-${node.id}-power`)}</Field>
              <Field label={t("energyTab.counter_consumer")}>{tag(node.counter_tag, (v) => set({ counter_tag: v }), `energy-${node.id}-counter`)}</Field>
              {proposal(node.power_tag, node.counter_tag, (c) => set({ counter_tag: c }), `energy-${node.id}-propose`)}
              {!node.power_tag && !node.counter_tag && <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("energyTab.group")}</span>}
              <Live id={node.id} />
              {coverage[node.id] !== undefined && (
                <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("energyTab.coverage", { pct: Math.round(coverage[node.id]) })}</span>
              )}
              <span style={{ display: "flex", gap: 2 }}>
                <button style={SMALL_BTN} title={t("energyTab.addChild")} onClick={() =>
                  change({ consumers: addChild(cfg.consumers ?? [], path, { id: idFrom("item", taken), name: "" }) })}>＋</button>
                <button style={SMALL_BTN} title={t("energyTab.up")} onClick={() => change({ consumers: moveNode(cfg.consumers ?? [], path, -1) })}>↑</button>
                <button style={SMALL_BTN} title={t("energyTab.down")} onClick={() => change({ consumers: moveNode(cfg.consumers ?? [], path, 1) })}>↓</button>
                <button style={SMALL_BTN} title={t("energyTab.outdent")} onClick={() => change({ consumers: outdentNode(cfg.consumers ?? [], path) })}>←</button>
                <button style={SMALL_BTN} title={t("energyTab.indent")} onClick={() => change({ consumers: indentNode(cfg.consumers ?? [], path) })}>→</button>
                <button style={S.btn("danger")} title={t("energyTab.remove")} onClick={() => change({ consumers: removeNode(cfg.consumers ?? [], path) })}>✕</button>
              </span>
            </div>
          );
        })}
        <button style={SMALL_BTN} data-testid="energy-add-consumer" onClick={() =>
          change({ consumers: [...(cfg.consumers ?? []), { id: idFrom("item", taken), name: "" }] })}>
          {t("energyTab.addConsumer")}
        </button>
      </div>

      <div style={BOX}>
        <div style={{ fontWeight: 600, marginBottom: 6 }}>{t("energyTab.retention")}</div>
        <div style={ROW}>
          <Field label={t("energyTab.minuteDays")} width={200}>
            <CampoNumero style={S.inputSm} min={1} placeholder="365" value={cfg.minute_days ?? ""}
              onTesto={(e) => change({ minute_days: e === "" ? undefined : Math.max(1, Number(e)) })} />
          </Field>
          <Field label={t("energyTab.maxGap")} width={200}>
            <CampoNumero style={S.inputSm} min={10} placeholder="900" value={cfg.max_gap_s ?? ""}
              onTesto={(e) => change({ max_gap_s: e === "" ? undefined : Math.max(10, Number(e)) })} />
          </Field>
        </div>
        <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("energyTab.retentionHelp")}</div>
      </div>
    </div>
  );
}
