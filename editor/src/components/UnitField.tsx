// The field of a unit of measure (13-12-2026, plan
// docs/plans/2026-12-13-quattro-semi-in-una-sessione.md, part 3). A button
// with the unit and a list in `TendinaFluttuante`: a search, the groups of
// the list of units (`src/units`), «from the tag: kW» on top when the object
// takes the unit of its tag, and «Custom…» under the groups.
//
// - A unit of the list is written as plain text («kW»), never as a key of
//   the language table: a symbol does not change with the language.
// - «Custom…» opens a text field. On the objects it is a
//   `CampoTestoTradotto` (a custom text can have a translation); in the
//   configuration it is a plain field. A value that is not in the list (a
//   `{{tNNNN}}` key, «pz/min») opens as custom.
// - «From the tag» removes the field (`undefined`): an empty `unit: ""` hid the
//   unit of the tag, and nothing in the IDE told it.
// - The spaces before and after a custom unit go away when the field closes.

import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { TendinaFluttuante } from "@/components/TendinaFluttuante";
import { CampoTestoTradotto } from "@/editor/CampoTestoTradotto";
import { groupName, isListedUnit, searchUnits } from "@/units/units";

const BORDER = "1px solid var(--brand-surface-2, #334155)";
const MUTED = "var(--brand-text-muted, #94a3b8)";
const INPUT_STYLE: React.CSSProperties = {
  width: "100%", boxSizing: "border-box", fontSize: 12, padding: "2px 6px",
  background: "var(--brand-bg, #0f172a)", color: "inherit", border: BORDER, borderRadius: 4,
};

/** What the field shows for a value. Pure, for the tests. */
export function unitFieldMode(value: string | undefined): "inherit" | "none" | "listed" | "custom" {
  if (value === undefined) return "inherit";
  if (value === "") return "none";
  return isListedUnit(value) ? "listed" : "custom";
}

export function UnitField({
  value, onChange, inherited, hasTag = inherited !== undefined, translatable = false, placeholder, testId = "unit-field", style,
}: {
  /** The value in the project; `undefined` if the field is not there. */
  value: string | undefined;
  /** Receives the new value; `undefined` removes the field. */
  onChange: (v: string | undefined) => void;
  /** The unit of the tag, when the object takes it from the tag. */
  inherited?: string;
  /** True if the object has a tag: «from the tag» and «no unit» are in the list. */
  hasTag?: boolean;
  /** The custom text can be a key of the language table (the objects). */
  translatable?: boolean;
  placeholder?: string;
  testId?: string;
  style?: React.CSSProperties;
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language?.slice(0, 2) ?? "it";
  const mode = unitFieldMode(value);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  // «Custom…» chosen on a listed value: the text field shows before a text is written.
  const [customAsked, setCustomAsked] = useState(false);
  const showCustom = mode === "custom" || customAsked;
  const anchor = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const customRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const out = (e: MouseEvent) => {
      const n = e.target as Node;
      if (!anchor.current?.contains(n) && !list.current?.contains(n)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    document.addEventListener("mousedown", out);
    document.addEventListener("keydown", esc);
    return () => { document.removeEventListener("mousedown", out); document.removeEventListener("keydown", esc); };
  }, [open]);

  useEffect(() => {
    if (customAsked) customRef.current?.querySelector("input")?.focus();
  }, [customAsked]);

  const groups = useMemo(() => searchUnits(query, lang), [query, lang]);

  const pick = (v: string | undefined) => {
    setOpen(false);
    setQuery("");
    setCustomAsked(false);
    onChange(v);
  };
  const askCustom = () => {
    setOpen(false);
    setCustomAsked(true);
  };
  /** A custom text: without the spaces around; empty is «no unit» with a tag
   *  and no field without. */
  const writeCustom = (raw: string) => {
    const v = raw.trim();
    onChange(v === "" ? (hasTag ? "" : undefined) : v);
  };

  const fromTagText = inherited ? t("unitField.fromTag", { unit: inherited }) : t("unitField.fromTagNone");
  const buttonText = mode === "inherit"
    ? (hasTag ? fromTagText : (placeholder ?? t("unitField.noUnit")))
    : mode === "none" ? t("unitField.noUnit") : value;
  const italic = mode === "inherit" || mode === "none";

  const toggle = (
    <button type="button" data-testid={showCustom ? `${testId}-list` : testId} aria-haspopup="listbox" aria-expanded={open}
      title={t("unitField.openList")}
      onClick={() => setOpen((o) => !o)}
      style={showCustom
        ? { padding: "0 6px", cursor: "pointer", background: "var(--brand-bg, #0f172a)", color: "inherit", border: BORDER, borderRadius: 4, fontSize: 12 }
        : {
          display: "flex", alignItems: "center", gap: 6, width: "100%", padding: "2px 6px", cursor: "pointer",
          background: "var(--brand-bg, #0f172a)", color: "inherit", fontSize: 12, textAlign: "left", border: BORDER, borderRadius: 4,
        }}>
      {!showCustom && (
        <span data-testid={`${testId}-value`} style={{
          flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap",
          ...(italic ? { fontStyle: "italic", color: MUTED } : {}),
        }}>{buttonText}</span>
      )}
      <span aria-hidden="true">▾</span>
    </button>
  );

  const option = (key: string, text: string, v: string | undefined, selected: boolean, italicText = false) => (
    <div key={key} role="option" aria-selected={selected} data-testid={`${testId}-opt-${key}`}
      onMouseDown={(e) => { e.preventDefault(); pick(v); }}
      style={{
        padding: "3px 8px", cursor: "pointer", fontSize: 12,
        background: selected ? "var(--brand-surface-2, #334155)" : undefined,
        ...(italicText ? { fontStyle: "italic", color: MUTED } : {}),
      }}>{text}</div>
  );

  const first = groups[0]?.units[0]?.symbol;
  return (
    <div ref={anchor} style={{ display: "flex", gap: 4, alignItems: "stretch", ...style }}>
      {showCustom && (
        <div ref={customRef} style={{ flex: 1, minWidth: 0 }} data-testid={`${testId}-custom`}>
          {translatable
            ? <CampoTestoTradotto valore={value ?? ""} placeholder={t("unitField.customPlaceholder")}
                stile={INPUT_STYLE} onChange={writeCustom} />
            : <CustomInput value={value ?? ""} onCommit={writeCustom} testId={`${testId}-input`} />}
        </div>
      )}
      {toggle}
      {open && (
        <TendinaFluttuante role="listbox" ancora={anchor} rif={list} altezzaMax={380} larghezzaMax={320}
          data-testid={`${testId}-menu`}
          stile={{ background: "var(--brand-bg, #0f172a)", border: BORDER, borderRadius: 4, boxShadow: "0 6px 18px rgba(0,0,0,.4)" }}>
          <div style={{ padding: 4, position: "sticky", top: 0, background: "var(--brand-bg, #0f172a)" }}>
            <input autoFocus type="search" value={query} placeholder={t("unitField.search")} data-testid={`${testId}-search`}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key !== "Enter") return;
                e.preventDefault();
                if (first) pick(first);
                else if (query.trim()) pick(query.trim());
              }}
              style={{ width: "100%", boxSizing: "border-box", fontSize: 12, padding: "2px 6px", background: "transparent", color: "inherit", border: BORDER, borderRadius: 4 }} />
          </div>
          {!query && hasTag && option("inherit", fromTagText, undefined, mode === "inherit", true)}
          {!query && hasTag && option("none", t("unitField.noUnit"), "", mode === "none", true)}
          {groups.map((g) => (
            <div key={g.key} data-testid={`${testId}-group-${g.key}`}>
              <div style={{ padding: "4px 8px 1px", fontSize: 10, textTransform: "uppercase", letterSpacing: ".04em", color: MUTED }}>
                {groupName(g, lang)}
              </div>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 2, padding: "0 6px 2px" }}>
                {g.units.map((u) => (
                  <span key={u.symbol} role="option" aria-selected={value === u.symbol} data-testid={`${testId}-opt-${u.symbol}`}
                    onMouseDown={(e) => { e.preventDefault(); pick(u.symbol); }}
                    style={{
                      padding: "1px 6px", cursor: "pointer", fontSize: 12, borderRadius: 3, border: BORDER,
                      background: value === u.symbol ? "var(--brand-surface-2, #334155)" : undefined,
                    }}>{u.symbol}</span>
                ))}
              </div>
            </div>
          ))}
          {groups.length === 0 && (
            <div style={{ padding: "4px 8px", fontSize: 12, color: MUTED }}>{t("unitField.noMatch")}</div>
          )}
          <div style={{ borderTop: BORDER, marginTop: 2 }}>
            <div role="option" aria-selected={showCustom} data-testid={`${testId}-opt-custom`}
              onMouseDown={(e) => { e.preventDefault(); askCustom(); }}
              style={{ padding: "4px 8px", cursor: "pointer", fontSize: 12 }}>{t("unitField.custom")}</div>
          </div>
        </TendinaFluttuante>
      )}
    </div>
  );
}

/** The plain custom field: it writes when it closes (blur or Enter). */
function CustomInput({ value, onCommit, testId }: { value: string; onCommit: (v: string) => void; testId: string }) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  return (
    <input type="text" value={draft} data-testid={testId} placeholder={t("unitField.customPlaceholder")}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => { if (draft !== value) onCommit(draft); }}
      onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }}
      style={INPUT_STYLE} />
  );
}
