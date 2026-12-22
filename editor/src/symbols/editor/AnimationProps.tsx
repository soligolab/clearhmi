// The parameters of a live part, one editor per kind (plan
// docs/archive/2026-11-19-animazioni-dei-simboli.md, session 2d): the pivot of a
// rotation, the window and the side of a level, the way of a slide, the step
// of a vibration, the breath of a pulse, the entries of a signal. Used by the
// «Pezzo» tab and by the inputs of «Struttura».

import { useTranslation } from "react-i18next";
import type { DescrizioneSimbolo } from "@/types";
import type { ShowWhen, SignalEntry } from "@/symbols/lib/manifest";
import { FAMIGLIE, FONT_PREDEFINITA } from "@/font/famiglie";
import { followableInputs, inputIds, setPartParam, ANIMATE_FAMILIES, PARTS_WITH_INPUT, type InputKind, type Op } from "./model";
import { C, Field, Num, button, input, note } from "./ui";
import { pickPhoto } from "./photoPicker";

/** The numbers of each kind, in the order they are shown. */
const NUMBERS: Record<string, string[]> = {
  rotor: ["cx", "cy", "symmetry"],
  needle: ["cx", "cy", "a0", "a1"],
  lever: ["cx", "cy", "open", "closed"],
  level: ["x", "y", "w", "h"],
  slide: ["dx", "dy", "transition_ms"],
  vibrate: ["amplitude", "period_ms"],
  pulse: ["depth", "period_ms"],
  glow: ["radius"],
  bubbles: ["x", "y", "w", "h", "count", "period_ms"],
  smoke: ["x", "y", "w", "h", "period_ms"],
  flame: ["x", "y", "w", "h", "period_ms"],
  value: ["x", "y", "w", "h"],
};

/** What the engines use when a number is left out (`hmi-core/src/simboli_lib.rs`). */
const DEFAULTS: Record<string, number> = { transition_ms: 300, amplitude: 1, period_ms: 0, depth: 0.6, radius: 4, count: 6 };

export function AnimationProps({ d, op, commit }: {
  d: DescrizioneSimbolo; op: number; commit: (d: DescrizioneSimbolo) => void;
}) {
  const { t } = useTranslation();
  const p = d.ops[op] as Op | undefined;
  if (p?.op !== "parte") return null;
  const kind = String(p.kind);
  const g = (p.geo as Record<string, unknown> | undefined) ?? {};
  const set = (k: string, v: unknown) => commit(setPartParam(d, op, k, v));
  const periodDefault = kind === "vibrate" ? 200 : kind === "bubbles" || kind === "smoke" ? 2000 : kind === "flame" ? 800 : 1000;
  const follows = typeof g.input === "string" ? g.input : "";
  const followable = PARTS_WITH_INPUT.includes(kind) ? followableInputs(d, op) : [];
  return (
    <>
      {/* Phase A2b: the part moves with another input (two lamps with «accesa»),
          and the page binds that input once. */}
      {(followable.length > 0 || follows) && (
        <Field label={t("symbolEditor.anim.follows")}>
          <select style={input} value={follows} data-testid="symbol-part-input" title={t("symbolEditor.anim.followsTitle")}
            onChange={(e) => set("input", e.target.value || undefined)}>
            <option value="">{t("symbolEditor.anim.followsOwn", { id: String(p.id) })}</option>
            {[...new Set([...followable, ...(follows ? [follows] : [])])].map((id) => <option key={id} value={id}>{id}</option>)}
          </select>
        </Field>
      )}
      {(NUMBERS[kind] ?? []).map((k) => (
        <Field key={k} label={t(`symbolEditor.geo.${k}`, { defaultValue: k })}>
          <Num value={typeof g[k] === "number" ? (g[k] as number) : k === "period_ms" ? periodDefault : DEFAULTS[k] ?? 0}
            step={k.endsWith("_ms") ? 50 : k === "depth" ? 0.05 : 0.5} onChange={(n) => set(k, n)} />
        </Field>
      ))}
      {kind === "rotor" && (
        <label style={{ display: "flex", gap: 6, alignItems: "center", color: C.muted }}>
          <input type="checkbox" checked={g.ccw === true} data-testid="symbol-part-ccw"
            onChange={(e) => set("ccw", e.target.checked || undefined)} />
          {t("symbolEditor.anim.ccw")}
        </label>
      )}
      {kind === "level" && (
        <Field label={t("symbolEditor.anim.dir")}>
          <select style={input} value={String(g.dir ?? "up")} data-testid="symbol-part-dir" onChange={(e) => set("dir", e.target.value)}>
            {["up", "down", "left", "right"].map((v) => <option key={v} value={v}>{t(`symbolEditor.anim.dirs.${v}`)}</option>)}
          </select>
        </Field>
      )}
      {kind === "vibrate" && (
        <Field label={t("symbolEditor.anim.axis")}>
          <select style={input} value={String(g.axis ?? "x")} onChange={(e) => set("axis", e.target.value)}>
            <option value="x">{t("symbolEditor.anim.axes.x")}</option>
            <option value="y">{t("symbolEditor.anim.axes.y")}</option>
          </select>
        </Field>
      )}
      {kind === "signal" && (
        <SignalEntries colour={typeof g.color === "string" ? g.color : "#64748b"}
          entries={Array.isArray(g.entries) ? (g.entries as SignalEntry[]) : []}
          onColour={(c) => set("color", c)} onEntries={(e) => set("entries", e)} />
      )}
      {/* The photos pass one into the next (plan
          2026-12-02-dissolvenza-fra-le-foto-del-simbolo). Web only for now. */}
      {kind === "signal" && (
        <>
          <label style={{ display: "flex", gap: 6, alignItems: "center", color: C.muted }}>
            <input type="checkbox" checked={g.blend === true} data-testid="symbol-signal-blend"
              onChange={(e) => set("blend", e.target.checked || undefined)} />
            {t("symbolEditor.anim.blend")}
          </label>
          {g.blend === true && <p style={{ margin: 0, color: C.subtle, fontSize: 11 }}>{t("symbolEditor.anim.blendNote")}</p>}
        </>
      )}
      {(kind === "bubbles" || kind === "smoke" || kind === "flame") && (
        <label style={{ display: "flex", gap: 6, alignItems: "center", color: C.muted }}>
          <input type="checkbox" checked={typeof g.color === "string"}
            onChange={(e) => set("color", e.target.checked ? (kind === "smoke" ? "#9ca3af" : kind === "flame" ? "#f97316" : "#bae6fd") : undefined)} />
          {t("symbolEditor.anim.ownColour")}
          {typeof g.color === "string" && (
            <input type="color" style={{ ...input, padding: 0, height: 20, width: 32 }} value={g.color} onChange={(e) => set("color", e.target.value)} />
          )}
        </label>
      )}
      {(kind === "bubbles" || kind === "smoke" || kind === "flame") && <p style={{ margin: 0, color: C.subtle, fontSize: 11 }}>{t("symbolEditor.anim.fxNote")}</p>}
      {kind === "glow" && (
        <>
          <label style={{ display: "flex", gap: 6, alignItems: "center", color: C.muted }}>
            <input type="checkbox" checked={typeof g.color === "string"} data-testid="symbol-glow-own-colour"
              onChange={(e) => set("color", e.target.checked ? "#22d3ee" : undefined)} />
            {t("symbolEditor.anim.glowColour")}
          </label>
          {typeof g.color === "string" && (
            <input type="color" style={{ ...input, padding: 0, height: 22 }} value={g.color} onChange={(e) => set("color", e.target.value)} />
          )}
          <p style={{ margin: 0, color: C.subtle, fontSize: 11 }}>{t("symbolEditor.anim.glowNote")}</p>
        </>
      )}
      {kind === "slide" && <p style={{ margin: 0, color: C.subtle, fontSize: 11 }}>{t("symbolEditor.anim.slideNote")}</p>}
      {kind === "value" && <ValueProps d={d} id={String(p.id)} g={g} set={set} />}
    </>
  );
}

/** A value written in the symbol (plan 2026-11-29-valore-nei-simboli): the
 *  font, the colour, the alignment, the decimals (empty = the tag's), the
 *  unit, and when it shows. */
function ValueProps({ d, id, g, set }: {
  d: DescrizioneSimbolo; id: string; g: Record<string, unknown>; set: (k: string, v: unknown) => void;
}) {
  const { t } = useTranslation();
  const when = g.show_when as ShowWhen | undefined;
  const others = inputIds(d);
  return (
    <>
      <Field label={t("symbolEditor.value.font")}>
        <select style={input} value={typeof g.font === "string" ? g.font : ""} data-testid="symbol-value-font"
          onChange={(e) => set("font", e.target.value || undefined)}>
          <option value="">{t("symbolEditor.value.fontDefault")}</option>
          {FAMIGLIE.filter((f) => f.id !== FONT_PREDEFINITA).map((f) => <option key={f.id} value={f.id}>{f.css}</option>)}
        </select>
      </Field>
      <Field label={t("symbolEditor.value.colour")}>
        <input type="color" style={{ ...input, padding: 0, height: 22 }} data-testid="symbol-value-colour"
          value={typeof g.color === "string" ? g.color : "#ffffff"} onChange={(e) => set("color", e.target.value)} />
      </Field>
      <Field label={t("symbolEditor.value.align")}>
        <select style={input} value={typeof g.align === "string" ? g.align : "center"} data-testid="symbol-value-align"
          onChange={(e) => set("align", e.target.value)}>
          {(["left", "center", "right"] as const).map((a) => <option key={a} value={a}>{t(`symbolEditor.value.aligns.${a}`)}</option>)}
        </select>
      </Field>
      <Field label={t("symbolEditor.value.decimals")}>
        <select style={input} value={typeof g.decimals === "number" ? String(g.decimals) : ""} data-testid="symbol-value-decimals"
          onChange={(e) => set("decimals", e.target.value === "" ? undefined : Number(e.target.value))}>
          <option value="">{t("symbolEditor.value.decimalsFromTag")}</option>
          {[0, 1, 2, 3, 4, 5, 6].map((n) => <option key={n} value={n}>{n}</option>)}
        </select>
      </Field>
      <label style={{ display: "flex", gap: 6, alignItems: "center", color: C.muted }}>
        <input type="checkbox" checked={g.show_unit !== false} data-testid="symbol-value-unit"
          onChange={(e) => set("show_unit", e.target.checked ? undefined : false)} />
        {t("symbolEditor.value.showUnit")}
      </label>
      <label style={{ display: "flex", gap: 6, alignItems: "center", color: C.muted }}>
        <input type="checkbox" checked={!!when} data-testid="symbol-value-when"
          onChange={(e) => set("show_when", e.target.checked ? { input: others.find((o) => o !== id) ?? id, op: "eq", value: 1 } : undefined)} />
        {t("symbolEditor.value.showWhen")}
      </label>
      {when && (
        <div style={{ display: "flex", gap: 4 }}>
          <select style={input} value={when.input} aria-label={t("symbolEditor.value.whenInput")} data-testid="symbol-value-when-input"
            onChange={(e) => set("show_when", { ...when, input: e.target.value })}>
            {others.map((o) => <option key={o} value={o}>{o}</option>)}
          </select>
          <select style={{ ...input, width: 56 }} value={when.op} aria-label={t("symbolEditor.value.whenOp")}
            onChange={(e) => set("show_when", { ...when, op: e.target.value as ShowWhen["op"] })}>
            {(["gt", "ge", "lt", "le", "eq", "ne"] as const).map((o) => <option key={o} value={o}>{OP_SIGN[o]}</option>)}
          </select>
          <Num value={when.value} step={1} onChange={(n) => set("show_when", { ...when, value: n })} />
        </div>
      )}
      <p style={{ margin: 0, color: C.subtle, fontSize: 11 }}>{t("symbolEditor.value.note")}</p>
    </>
  );
}

const OP_SIGN: Record<ShowWhen["op"], string> = { gt: ">", ge: "≥", lt: "<", le: "≤", eq: "=", ne: "≠" };

/** The entries of a signal, like the states of a symbol: a value or a range,
 *  a colour, blink, hidden. At most 8, as the compiler wants. */
function SignalEntries({ colour, entries, onColour, onEntries }: {
  colour: string; entries: SignalEntry[]; onColour: (c: string) => void; onEntries: (e: SignalEntry[]) => void;
}) {
  const { t } = useTranslation();
  const put = (i: number, e: SignalEntry) => onEntries(entries.map((x, j) => (j === i ? e : x)));
  // A text that reads as a number is a number; «true»/«false» are yes/no.
  const parse = (v: string): SignalEntry["value"] =>
    v === "true" ? true : v === "false" ? false : v.trim() !== "" && Number.isFinite(Number(v)) ? Number(v) : v;
  const num = (v: string) => (v.trim() === "" || !Number.isFinite(Number(v)) ? undefined : Number(v));
  return (
    <>
      <Field label={t("symbolEditor.anim.drawnColour")}>
        <input type="color" style={{ ...input, padding: 0, height: 22 }} value={colour} onChange={(e) => onColour(e.target.value)} />
      </Field>
      <div style={{ color: C.muted }}>{t("symbolEditor.anim.entries")}</div>
      {entries.map((e, i) => {
        const range = e.value_min !== undefined || e.value_max !== undefined;
        return (
          <div key={i} data-testid={`symbol-signal-entry-${i}`}
            style={{ border: `1px solid ${C.border}`, borderRadius: 3, padding: 4, display: "flex", flexDirection: "column", gap: 3 }}>
            <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
              <select style={{ ...input, width: "auto" }} value={range ? "range" : "value"} onChange={(ev) => put(i, ev.target.value === "range"
                ? { ...e, value: undefined, value_min: 0, value_max: 10 }
                : { ...e, value_min: undefined, value_max: undefined, value: 1 })}>
                <option value="value">{t("symbolEditor.anim.exact")}</option>
                <option value="range">{t("symbolEditor.anim.range")}</option>
              </select>
              {range ? (
                <>
                  <input style={input} placeholder="min" value={e.value_min ?? ""} onChange={(ev) => put(i, { ...e, value_min: num(ev.target.value) })} />
                  <input style={input} placeholder="max" value={e.value_max ?? ""} onChange={(ev) => put(i, { ...e, value_max: num(ev.target.value) })} />
                </>
              ) : (
                <input style={input} data-testid={`symbol-signal-value-${i}`} value={String(e.value ?? "")}
                  onChange={(ev) => put(i, { ...e, value: parse(ev.target.value) })} />
              )}
              <button type="button" style={{ ...button, color: C.danger }} title={t("symbolEditor.delete")}
                onClick={() => onEntries(entries.filter((_, j) => j !== i))}>×</button>
            </div>
            <div style={{ display: "flex", gap: 6, alignItems: "center", color: C.muted }}>
              <input type="color" style={{ ...input, padding: 0, height: 20, width: 32 }} value={e.color ?? colour}
                disabled={e.hidden} onChange={(ev) => put(i, { ...e, color: ev.target.value })} />
              <label style={{ display: "flex", gap: 3, alignItems: "center" }}>
                <input type="checkbox" checked={!!e.blink} onChange={(ev) => put(i, { ...e, blink: ev.target.checked || undefined })} />
                {t("symbolEditor.anim.blink")}
              </label>
              <label style={{ display: "flex", gap: 3, alignItems: "center" }}>
                <input type="checkbox" checked={!!e.hidden} onChange={(ev) => put(i, { ...e, hidden: ev.target.checked || undefined })} />
                {t("symbolEditor.anim.hidden")}
              </label>
            </div>
            {/* The photo of the entry (plan 2026-11-21-simboli-fase-3-foto): the
                images of the part show it while the entry matches. */}
            <div style={{ display: "flex", gap: 4, alignItems: "center", color: C.muted }}>
              {t("symbolEditor.photo.entry")}
              <button type="button" style={{ ...button, flex: 1 }} data-testid={`symbol-signal-photo-${i}`}
                disabled={e.hidden}
                onClick={() => void pickPhoto().then((p) => { if (p) put(i, { ...e, image: p.name }); })}>
                {e.image ?? t("symbolEditor.photo.asDrawn")}
              </button>
              {e.image && (
                <button type="button" style={button} title={t("symbolEditor.photo.clear")}
                  onClick={() => put(i, { ...e, image: undefined })}>×</button>
              )}
            </div>
          </div>
        );
      })}
      {entries.length < 8 && (
        <button type="button" style={button} data-testid="symbol-signal-add"
          onClick={() => onEntries([...entries, { value: entries.length + 1, color: "#22c55e" }])}>
          + {t("symbolEditor.anim.addEntry")}
        </button>
      )}
    </>
  );
}

/** «Anima…» in the «Pezzo» tab: on shapes, the kinds by family; on the shapes
 *  of a piece, its kind, its parameters and «Togli animazione». */
export function AnimateBlock({ d, partOp, onAnimate, onRemove, commit }: {
  d: DescrizioneSimbolo; partOp?: number; onAnimate: (kind: InputKind) => void; onRemove: () => void;
  commit: (d: DescrizioneSimbolo) => void;
}) {
  const { t } = useTranslation();
  const kind = partOp !== undefined ? String((d.ops[partOp] as Op).kind) : "";
  const choose = (
    <select style={input} value={kind} data-testid="symbol-animate"
      onChange={(e) => { if (e.target.value && e.target.value !== kind) onAnimate(e.target.value as InputKind); }}>
      {partOp === undefined && <option value="">{t("symbolEditor.anim.animate")}</option>}
      {/* A kind the menu doesn't offer (the lamp): shown, so it isn't lost. */}
      {kind && !ANIMATE_FAMILIES.some((f) => f.kinds.includes(kind as InputKind)) && (
        <option value={kind}>{t(`symbolEditor.input.${kind}`)}</option>
      )}
      {ANIMATE_FAMILIES.map((f) => (
        <optgroup key={f.family} label={t(`symbolEditor.anim.family.${f.family}`)}>
          {f.kinds.map((k) => <option key={k} value={k}>{t(`symbolEditor.anim.kind.${k}`)}</option>)}
        </optgroup>
      ))}
    </select>
  );
  return (
    <div data-testid="symbol-animate-block" style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      {choose}
      {partOp === undefined ? (
        <p style={note}>{t("symbolEditor.anim.note")}</p>
      ) : (
        <>
          <AnimationProps d={d} op={partOp} commit={commit} />
          <button type="button" style={{ ...button, color: C.danger, alignSelf: "flex-start" }} data-testid="symbol-animate-remove" onClick={onRemove}>
            {t("symbolEditor.anim.remove")}
          </button>
        </>
      )}
    </div>
  );
}
