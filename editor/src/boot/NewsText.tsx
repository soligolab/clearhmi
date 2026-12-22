// The news of one version, in a box that shows it scrolls: the count of the
// entries next to the version, and a fade with «more below» while the end is
// not in view. Test of the 2.28.0-dev.13 on the WP630 (30-11-2026): the box
// scrolled, but nothing said so, and the news looked cut.

import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

/** The entries of a news text: the lines that start with «- » (one per entry),
 *  or the lines that are not empty when no line has the dash. */
export function countNews(text: string): number {
  const lines = text.split("\n").filter((l) => l.trim());
  const dashed = lines.filter((l) => /^\s*[-•]\s/.test(l)).length;
  return dashed || lines.length;
}

const MAX_HEIGHT = 260;

export function NewsText({ text }: { text: string }) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  const [more, setMore] = useState(false);
  const check = () => {
    const b = box.current;
    if (b) setMore(b.scrollHeight - b.scrollTop - b.clientHeight > 4);
  };
  useEffect(check, [text]);
  return (
    <div style={{ position: "relative" }}>
      <div ref={box} onScroll={check} data-testid="news-text" style={{
        fontSize: 11, color: "var(--brand-text-muted, #94a3b8)",
        whiteSpace: "pre-wrap", maxHeight: MAX_HEIGHT, overflowY: "auto",
      }}>
        {text}
      </div>
      {more && (
        <button type="button" data-testid="news-more"
          onClick={() => box.current?.scrollBy({ top: MAX_HEIGHT - 40, behavior: "smooth" })}
          style={{
            position: "absolute", left: 0, right: 0, bottom: 0, height: 36, border: "none", cursor: "pointer",
            display: "flex", alignItems: "flex-end", justifyContent: "center", paddingBottom: 2,
            background: "linear-gradient(to bottom, transparent, var(--brand-bg, #0f172a) 75%)",
            color: "var(--hmi-select-text, #93c5fd)", fontSize: 11,
          }}>
          ↓ {t("aggiornamento.altreNovita")}
        </button>
      )}
    </div>
  );
}
