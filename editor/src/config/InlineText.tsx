import { useEffect, useRef, useState } from "react";
import { S } from "@/config/comuni";
import { FONT_IDE_MONO } from "@/ui/fontIde";

/**
 * A table cell that shows text, and a field after a click (phase 2c, board
 * «Specifiche dell'editor», section 6): Enter confirms, Esc cancels, leaving
 * the field confirms. A dense table reads as text; a column of fields reads
 * as a form to fill.
 *
 * An empty value shows the placeholder in grey, and a click opens the field
 * as for any other value.
 */
export function InlineText({ value, onChange, placeholder, testid, mono = false, title }: {
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  testid?: string;
  mono?: boolean;
  title?: string;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(value);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => { if (!editing) setDraft(value); }, [value, editing]);
  useEffect(() => { if (editing) field.current?.select(); }, [editing]);

  if (editing) {
    const commit = () => { setEditing(false); if (draft !== value) onChange(draft); };
    return (
      <input
        ref={field}
        autoFocus
        data-testid={testid ? `${testid}-field` : undefined}
        style={{ ...S.input, borderColor: "var(--brand-primary, #c2500f)", fontFamily: mono ? FONT_IDE_MONO : undefined }}
        value={draft}
        placeholder={placeholder}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") { e.preventDefault(); commit(); }
          else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); setDraft(value); setEditing(false); }
        }}
        spellCheck={false}
      />
    );
  }
  return (
    <button
      type="button"
      data-testid={testid}
      onClick={() => setEditing(true)}
      title={title ?? value}
      style={{
        display: "block", width: "100%", minHeight: 24, padding: "2px 8px", textAlign: "left",
        background: "transparent", border: "1px solid transparent", borderRadius: 4, cursor: "text",
        fontSize: 13, color: value ? "var(--brand-text, #e2e8f0)" : "var(--brand-text-muted, #94a3b8)",
        whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis",
        fontFamily: mono ? FONT_IDE_MONO : undefined, boxSizing: "border-box",
      }}
    >
      {value || placeholder || " "}
    </button>
  );
}
