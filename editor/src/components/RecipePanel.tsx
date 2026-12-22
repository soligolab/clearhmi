import { useCallback, useEffect, useState } from "react";
import { corpoSecondario } from "@/canvas/geometriaTesto";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import type { RecipeSummary } from "@/types";

// ── RecipePanel ─────────────────────────────────────────────────────────────
//
// Estratto da `RecipeModal` (ex chrome fissa in RuntimeView.tsx): stessa
// logica di lista/applica ricette, ma pensato per essere montato sia dentro
// il modale esistente sia come oggetto SCADA piazzabile (`recipe_panel`).

export interface RecipePanelProps {
  /** Only show recipes whose id starts with this prefix. Unset/empty = all. */
  idPrefix?: string;
  compact?: boolean;
  /** Il corpo del testo (25-10-2026); pulsante ed esito lo seguono
   *  (`corpoSecondario`). Senza: 11 compatto, 13 nel modale, come prima. */
  corpo?: number;
  /** Vedi il commento gemello su `DataTable.tsx` (stesso difetto, stessa
   *  data di scoperta, 13-09-2026): i neutri `--brand-*` seguono il tema
   *  dell'app, non lo sfondo della pagina sinottica. `dark: true` (passato da
   *  `SvgCanvas.tsx` per l'oggetto `recipe_panel`) usa i letterali fissi
   *  invece del var(); l'uso nel modale di `RuntimeView.tsx` (chrome
   *  dell'app, non un disegno di pagina) non passa la prop e segue il tema
   *  come sempre. */
  dark?: boolean;
  /** N2 of the project object style: with `dark`, the surface under the
   *  panel is light and the literals take their dark-ink counterparts
   *  (`canvas/tableInk.ts`). Without `dark` it does nothing. */
  light?: boolean;
}

export function RecipePanel({ idPrefix, compact = false, dark = false, light = false, corpo: corpoDato }: RecipePanelProps) {
  const corpo = corpoDato ?? (compact ? 11 : 13);
  const tok = (varName: string, literal: string) => (dark ? literal : `var(${varName}, ${literal})`);
  // `light` only changes the literals of `dark` (N2); the var() fallbacks stay.
  const lit = (darkSurface: string, lightSurface: string) => (dark && light ? lightSurface : darkSurface);
  const nText = tok("--brand-text", lit("#e2e8f0", "#0f172a"));
  const nTextSubtle = tok("--brand-text-subtle", lit("#64748b", "#475569"));
  const nSurface = tok("--brand-surface", lit("#1e293b", "#e2e8f0"));
  const nSuccess = tok("--brand-success", "#22c55e");
  const nDanger = tok("--brand-danger", "#ef4444");
  const { t } = useTranslation();
  const username = useAppStore((s) => s.authUser) ?? "operator";
  const [recipes, setRecipes]   = useState<RecipeSummary[]>([]);
  const [applying, setApplying] = useState<string | null>(null);
  const [result, setResult]     = useState<string>("");

  useEffect(() => {
    api.listRecipes().then(setRecipes).catch(() => setRecipes([]));
  }, []);

  const filtered = idPrefix ? recipes.filter((r) => r.id.startsWith(idPrefix)) : recipes;

  const apply = useCallback(async (id: string) => {
    setApplying(id);
    setResult("");
    try {
      const r = await api.applyRecipe(id, username);
      setResult(t("recipePanel.scritti", { n: r.applied, tot: r.total }) +
        (r.errors.length > 0 ? ` — ${t("recipePanel.errori")} ${r.errors.join(", ")}` : ""));
    } catch {
      setResult(t("viewer.recipeApplyError"));
    } finally {
      setApplying(null);
    }
  }, [username, t]);

  return (
    <div style={{ fontSize: corpo, color: nText }}>
      {filtered.length === 0 ? (
        <div style={{ color: nTextSubtle, fontSize: corpo }}>
          {t("recipePanel.noRecipeAvailable")}
        </div>
      ) : (
        filtered.map((r) => (
          <div key={r.id} style={{
            display: "flex", justifyContent: "space-between", alignItems: "center",
            padding: compact ? "4px 0" : "8px 0", borderBottom: `1px solid ${nSurface}`,
          }}>
            <div>
              <div style={{ fontSize: corpo, fontWeight: 600 }}>{r.name}</div>
              {!compact && (
                <div style={{ fontSize: 11, color: nTextSubtle }}>{r.id} · {r.setpoints_count} setpoint</div>
              )}
            </div>
            <button
              onClick={() => apply(r.id)}
              disabled={applying === r.id}
              style={{
                padding: compact ? "2px 8px" : "4px 12px", borderRadius: 4, border: "none",
                background: "#1d4ed8", color: "#fff", cursor: "pointer", fontSize: corpoSecondario(corpo),
                opacity: applying === r.id ? 0.6 : 1, flexShrink: 0,
              }}
            >
              {applying === r.id ? "…" : t("viewer.apply")}
            </button>
          </div>
        ))
      )}
      {result && (
        <div style={{ marginTop: 8, fontSize: corpoSecondario(corpo), color: result.startsWith("✓") ? nSuccess : nDanger }}>
          {result}
        </div>
      )}
    </div>
  );
}
