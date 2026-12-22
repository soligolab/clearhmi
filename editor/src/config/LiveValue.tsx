import { useTranslation } from "react-i18next";
import type { TagState } from "@/types";
import { FONT_IDE_MONO } from "@/ui/fontIde";

/** «10:02» from a time in milliseconds. */
function hhmm(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/**
 * A live value in a dense table (phase 2c, board «Specifiche dell'editor»,
 * section 6): Mono, on the right, with its quality.
 * - good: the value, plain;
 * - old (Uncertain): the value in italic grey, and «stopped 10:02»;
 * - not valid (Bad): «not valid» in red, never the number.
 * No value (runtime stopped, tag never read) is drawn by the caller as «—».
 */
export function LiveValue({ state, text }: { state: TagState; text: string }) {
  const { t } = useTranslation();
  const base: React.CSSProperties = { fontFamily: FONT_IDE_MONO, fontSize: 12, whiteSpace: "nowrap" };
  if (state.quality === "Bad") {
    return <span data-testid="live-bad" style={{ ...base, color: "var(--brand-danger-soft, #fca5a5)", fontWeight: 600 }}>{t("cfg.liveNotValid")}</span>;
  }
  if (state.quality !== "Good") {
    return (
      <span data-testid="live-old" style={{ ...base, fontStyle: "italic", color: "var(--brand-text-muted, #94a3b8)" }}
        title={t("cfg.liveOldTitle")}>
        {text}{state.timestamp_ms > 0 ? ` · ${t("cfg.liveStoppedAt", { time: hhmm(state.timestamp_ms) })}` : ""}
      </span>
    );
  }
  return <span data-testid="live-good" style={{ ...base, color: "var(--brand-text, #e2e8f0)" }}>{text}</span>;
}
