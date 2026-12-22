import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TagState } from "@/types";
import { CampoNumero } from "@/components/CampoNumero";
import type { ConnectionState } from "./connection";
import { clock } from "./connection";
import { formatRowValue, type CommandRow } from "./pageValues";

/** How long the operator holds the button before the command leaves. */
export const HOLD_MS = 1_500;

type Value = string | number | boolean;

/** «−» and «+»: one step from the value written (or the value now), kept
 *  between min and max, without the noise of the floating point. */
export function stepValue(typed: string, now: unknown, a: { min?: number; max?: number; step?: number }, sign: 1 | -1): number {
  const step = a.step && a.step > 0 ? a.step : 1;
  const written = Number(typed.replace(",", "."));
  const base = typed.trim() !== "" && Number.isFinite(written)
    ? written
    : typeof now === "number" ? now : (a.min ?? 0);
  const decimals = (String(step).split(".")[1] ?? "").length;
  let next = Number((base + sign * step).toFixed(decimals));
  if (a.min !== undefined) next = Math.max(a.min, next);
  if (a.max !== undefined) next = Math.min(a.max, next);
  return next;
}

/**
 * The confirmation of a command from the phone (phase 2c, board «Specifiche
 * dell'operatore», sections 3 and 4). A touch never sends a command: it opens
 * this sheet, with the state now and after, who commands, and «Tieni premuto».
 * The command leaves when the bar is full (1.5 s). If the finger leaves the
 * button, or the connection falls, the bar empties and nothing leaves.
 * A number has «−» and «+» of 44 px: the arrows of the browser are too small
 * for a finger.
 */
export function CommandSheet({ row, title, current, connection, user, role, missingRole, valueLabels,
  onWrite, onClose, onLogin }: {
  row: CommandRow;
  /** The plant or page name, above the label. */
  title: string;
  current: TagState | undefined;
  connection: ConnectionState;
  user: string | null;
  role: string | null;
  /** The role the command asks and the user does not have, or `null`. */
  missingRole: string | null;
  valueLabels?: Record<string, string>;
  onWrite: (tag: string, value: Value) => void;
  onClose: () => void;
  onLogin: () => void;
}) {
  const { t } = useTranslation();
  const onOff: [string, string] = [t("operator.on"), t("operator.off")];
  const fmt = (v: Value | null | undefined) =>
    `${formatRowValue(v, row.decimals, valueLabels, onOff)}${row.unit && typeof v === "number" ? ` ${row.unit}` : ""}`;

  // The value after the command: fixed for a button, chosen for the others.
  const [typed, setTyped] = useState<string>(() =>
    current?.value !== undefined && current.value !== null ? String(current.value) : "");
  const [choice, setChoice] = useState<number | null>(null);
  // A new value after a command sent: the sheet is ready to send again, so a
  // setpoint changes twice without closing the sheet (collaudo of phase 2c,
  // 10-12-2026). A button («write») stays one shot.
  const editTyped = (v: string) => { setTyped(v); setResult(null); };
  const editChoice = (i: number) => { setChoice(i); setResult(null); };
  const writes = (): { tag: string; value: Value }[] | null => {
    const a = row.action;
    if (a.type === "write") return a.writes(current);
    if (a.type === "choice") return choice === null ? null : [{ tag: row.tag, value: a.options[choice].value }];
    const n = Number(typed.replace(",", "."));
    if (typed.trim() === "" || !Number.isFinite(n)) return null;
    if (a.min !== undefined && n < a.min) return null;
    if (a.max !== undefined && n > a.max) return null;
    return [{ tag: row.tag, value: n }];
  };
  const planned = writes();
  const after = planned?.find((w) => w.tag === row.stateTag)?.value ?? planned?.[0]?.value;

  const [holding, setHolding] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);
  const timer = useRef<number | null>(null);
  const stop = () => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
    setHolding(false);
  };
  const canHold = connection === "online" && !missingRole && planned !== null && result?.ok !== true;
  const start = () => {
    if (!canHold || timer.current !== null) return;
    setHolding(true);
    timer.current = window.setTimeout(() => {
      timer.current = null;
      setHolding(false);
      const list = writes();
      if (!list) return;
      for (const w of list) onWrite(w.tag, w.value);
      setResult({ ok: true, text: t("operator.sentAt", { time: clock(Date.now()) }) });
    }, HOLD_MS);
  };
  // The connection falls while the finger is down: the bar empties.
  useEffect(() => { if (connection !== "online") stop(); }, [connection]);
  useEffect(() => () => { if (timer.current !== null) window.clearTimeout(timer.current); }, []);
  // A refusal from the runtime (role, closed channel) arrives as an event.
  useEffect(() => {
    const onFail = (e: Event) => {
      const d = (e as CustomEvent<{ tag: string; error: string }>).detail;
      if (d?.tag === row.tag || planned?.some((w) => w.tag === d?.tag)) {
        setResult({ ok: false, text: t("operator.refused", { reason: d.error }) });
      }
    };
    window.addEventListener("hmi:write-failed", onFail);
    return () => window.removeEventListener("hmi:write-failed", onFail);
  });

  const question = row.action.type === "write"
    ? t("operator.confirmQuestion", { action: row.actionLabel, label: row.label })
    : t("operator.setQuestion", { label: row.label });

  return (
    <div data-testid="op-sheet-backdrop" onClick={onClose} style={{
      position: "fixed", inset: 0, zIndex: 9400, background: "rgba(0,0,0,0.5)",
      display: "flex", alignItems: "flex-end",
    }}>
      <div role="dialog" aria-modal="true" aria-label={question} data-testid="op-sheet"
        onClick={(e) => e.stopPropagation()} style={{
          width: "100%", boxSizing: "border-box", padding: "16px 16px 20px", borderRadius: "8px 8px 0 0",
          // The turned phone is under 500 px high: the sheet scrolls, it is never cut.
          maxHeight: "100%", overflowY: "auto",
          background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)",
          borderTop: "1px solid var(--brand-border, #475569)", display: "flex", flexDirection: "column", gap: 12,
        }}>
        <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>{title} · {row.label}</div>
        <div style={{ fontSize: 20, fontWeight: 600 }}>{question}</div>

        {row.action.type === "number" && (() => {
          const a = row.action;
          const nudge = (sign: 1 | -1) => editTyped(String(stepValue(typed, current?.value, a, sign)));
          const stepButton: React.CSSProperties = {
            width: 52, height: 48, flexShrink: 0, borderRadius: 6, cursor: "pointer", fontSize: 24, lineHeight: 1,
            border: "1px solid var(--brand-border, #475569)", background: "transparent", color: "inherit",
          };
          return (
            <div style={{ display: "flex", gap: 8 }}>
              <button type="button" data-testid="op-sheet-minus" aria-label="−" onClick={() => nudge(-1)} style={stepButton}>−</button>
              <CampoNumero data-testid="op-sheet-number" className="op-no-spin" inputMode="decimal" value={typed}
                min={a.min} max={a.max} step={a.step ?? "any"}
                onTesto={editTyped} style={{
                  flex: 1, minWidth: 0, height: 48, fontSize: 18, padding: "0 12px", borderRadius: 4, boxSizing: "border-box",
                  textAlign: "center", fontFamily: "'IBM Plex Mono', ui-monospace, monospace",
                  border: "1px solid var(--brand-field-border, var(--brand-border, #475569))",
                  background: "var(--brand-bg, #0f172a)", color: "inherit",
                }} />
              <button type="button" data-testid="op-sheet-plus" aria-label="+" onClick={() => nudge(1)} style={stepButton}>+</button>
            </div>
          );
        })()}
        {row.action.type === "choice" && (
          <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
            {row.action.options.map((o, i) => (
              <button key={i} type="button" aria-pressed={choice === i} data-testid={`op-sheet-choice-${i}`}
                onClick={() => editChoice(i)} style={{
                  height: 44, padding: "0 14px", borderRadius: 6, cursor: "pointer",
                  border: `1px solid ${choice === i ? "var(--brand-primary, #c2500f)" : "var(--brand-border, #475569)"}`,
                  background: choice === i ? "var(--brand-surface-2, #334155)" : "transparent", color: "inherit",
                  fontWeight: choice === i ? 600 : 400,
                }}>{o.label}</button>
            ))}
          </div>
        )}

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div style={{ border: "1px solid var(--brand-border, #475569)", borderRadius: 6, padding: "8px 10px" }}>
            <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>{t("operator.stateNow")}</div>
            <div data-testid="op-sheet-now" style={{ fontFamily: "'IBM Plex Mono', ui-monospace, monospace", fontSize: 18 }}>{fmt(current?.value)}</div>
          </div>
          <div style={{ border: "1px solid var(--brand-border, #475569)", borderRadius: 6, padding: "8px 10px" }}>
            <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>{t("operator.stateAfter")}</div>
            <div data-testid="op-sheet-after" style={{ fontFamily: "'IBM Plex Mono', ui-monospace, monospace", fontSize: 18 }}>{after === undefined ? "—" : fmt(after)}</div>
          </div>
        </div>

        <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
          {user ? t("operator.commandBy", { user, role: role ?? "" }) : t("operator.commandAnon")}
          {" "}{missingRole ? "" : t("operator.roleOk")}
        </div>

        {result && (
          <div role="status" data-testid={result.ok ? "op-sheet-sent" : "op-sheet-refused"} style={{
            padding: "10px 12px", borderRadius: 6, fontWeight: 600, fontSize: 14,
            background: result.ok ? "var(--brand-success-bg, #14532d)" : "var(--brand-danger-bg, #7f1d1d)",
            border: `1px solid ${result.ok ? "var(--brand-success, #22c55e)" : "var(--brand-danger, #ef4444)"}`,
          }}>{result.text}</div>
        )}

        {missingRole ? (
          <div data-testid="op-sheet-role" style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <span style={{ flex: 1, fontWeight: 600 }}>{t("operator.needsRole", { role: missingRole })}</span>
            <button type="button" onClick={onLogin} style={{
              height: 44, padding: "0 14px", borderRadius: 6, cursor: "pointer",
              border: "1px solid var(--brand-border, #475569)", background: "transparent", color: "inherit",
            }}>{t("operator.signIn")}</button>
          </div>
        ) : result?.ok ? null : (
          <button type="button" data-testid="op-hold" data-holding={holding ? "1" : "0"} disabled={!canHold}
            onPointerDown={(e) => { e.currentTarget.setPointerCapture?.(e.pointerId); start(); }}
            onPointerUp={stop} onPointerCancel={stop} onPointerLeave={stop}
            onKeyDown={(e) => { if ((e.key === " " || e.key === "Enter") && !e.repeat) { e.preventDefault(); start(); } }}
            onKeyUp={(e) => { if (e.key === " " || e.key === "Enter") stop(); }}
            onContextMenu={(e) => e.preventDefault()}
            style={{
              position: "relative", overflow: "hidden", height: 56, borderRadius: 6, fontSize: 16, fontWeight: 600,
              cursor: canHold ? "pointer" : "not-allowed", touchAction: "none", userSelect: "none",
              border: connection === "online" ? "1px solid var(--brand-primary, #c2500f)" : "1px dashed var(--brand-border, #475569)",
              background: "transparent", color: "inherit", opacity: canHold ? 1 : 0.6,
            }}>
            <span aria-hidden style={{
              position: "absolute", inset: 0, width: holding ? "100%" : "0%",
              background: "var(--brand-primary, #c2500f)", opacity: 0.85,
              transition: holding ? `width ${HOLD_MS}ms linear` : "width 150ms ease-out",
            }} />
            <span style={{ position: "relative" }}>
              {connection !== "online" ? t("operator.notAvailableOffline") : t("operator.holdToSend")}
            </span>
          </button>
        )}
        <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>{t("operator.holdNote")}</div>
        <button type="button" data-testid="op-sheet-close" onClick={onClose} style={{
          height: 44, borderRadius: 6, cursor: "pointer", border: "1px solid var(--brand-border, #475569)",
          background: "transparent", color: "inherit",
        }}>{result?.ok ? t("operator.close") : t("operator.cancel")}</button>
      </div>
    </div>
  );
}
