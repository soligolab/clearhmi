/** Una variabile nell'albero: id, valore live, e — aperta — dove è usata.
 *
 *  ## Perché è un componente a sé
 *
 *  La stessa riga serve in due posti: il ramo TAG del pannello e (dal
 *  25-09-2026) le foglie sotto `Progetto › Variabili`. Scritta due volte
 *  diverge al primo ritocco, e questa riga porta quattro informazioni
 *  sovrapposte — qualità, valore, «non usata», usi — che è proprio il genere
 *  di cosa che diverge male.
 *
 *  ## Gli usi, raggruppati
 *
 *  Il maintainer, guardando l'elenco di prima: «mostrati così quei dati non
 *  dicono nulla all'utente finale». Erano righe `· page "Home"` una sotto
 *  l'altra, più una frase sul limite ripetuta sotto ogni tag. Ora sono gruppi
 *  con un conteggio — **Pagine (2)**, **Allarmi (1)** — e la voce di pagina
 *  dice **quale oggetto** usa la variabile, non solo dove cercarla. Il limite
 *  su ricette e Python è un ⓘ da sfiorare: vale sempre, e ripeterlo per esteso
 *  a ogni riga lo rendeva invisibile.
 */
import { useTranslation } from "react-i18next";
import type { CategoriaUso, TagUse } from "@/search/tagUsage";
import type { TagDef, TagState } from "@/types";
import { Icona } from "@/components/Icona";

/** L'ordine in cui compaiono i gruppi: prima dove si guarda più spesso. */
const ORDINE: readonly CategoriaUso[] = ["pagina", "allarme", "espressione", "script", "funzione"];

function colorePallino(q: string | undefined): string {
  if (q === "Good") return "var(--brand-success, #22c55e)";
  if (q === "Bad") return "var(--brand-danger, #ef4444)";
  if (q === undefined) return "var(--brand-surface-2, #334155)";
  return "var(--brand-warning, #eab308)";
}

export function PallinoQualita({ qualita }: { qualita?: string }) {
  return (
    <span
      aria-hidden="true"
      style={{
        display: "inline-block", width: 6, height: 6, borderRadius: "50%",
        background: colorePallino(qualita), flexShrink: 0,
      }}
    />
  );
}

export function UsiDelTag({ usi, onVaiAPagina }: {
  usi: readonly TagUse[];
  /** Con l'oggetto, quando l'uso ne nomina uno: si può selezionarlo. */
  onVaiAPagina?: (pageId: string, oggettoId?: string) => void;
}) {
  const { t } = useTranslation();
  if (usi.length === 0) {
    return (
      <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)" }}>
        {t("editor.tagUnused")} <Nota testo={t("editor.tagUsageScope")} />
      </div>
    );
  }
  return (
    <>
      {ORDINE.map((cat) => {
        const voci = usi.filter((u) => u.categoria === cat);
        if (voci.length === 0) return null;
        return (
          <div key={cat} style={{ marginBottom: 2 }}>
            <div style={{ fontSize: 10, fontWeight: 600, color: "var(--brand-text-subtle, #94a3b8)" }}>
              {t(`editor.tagUsageGroup.${cat}`)} ({voci.length})
            </div>
            {voci.map((u, i) => (
              <div
                key={i}
                onClick={u.pageId && onVaiAPagina ? () => onVaiAPagina(u.pageId!, u.oggettoId) : undefined}
                title={u.where}
                style={{
                  fontSize: 10, color: "var(--brand-text-muted, #94a3b8)", padding: "1px 0 1px 8px",
                  cursor: u.pageId && onVaiAPagina ? "pointer" : "default",
                  textDecoration: u.pageId && onVaiAPagina ? "underline dotted" : undefined,
                  overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap",
                }}
              >
                {u.oggetto ? `${etichettaBreve(u.where)} › ${u.oggetto}` : etichettaBreve(u.where)}
              </div>
            ))}
          </div>
        );
      })}
      <Nota testo={t("editor.tagUsageScope")} />
    </>
  );
}

/** Il nome fra virgolette, senza la parola che dice già il gruppo: dentro
 *  «Pagine (2)» la voce «pagina "Home"» ripeterebbe «pagina» a ogni riga. */
function etichettaBreve(where: string): string {
  const m = where.match(/"([^"]+)"(.*)$/);
  return m ? m[1] + (m[2] ?? "") : where;
}

function Nota({ testo }: { testo: string }) {
  return (
    <span
      title={testo}
      aria-label={testo}
      style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", cursor: "help", marginLeft: 2 }}
    >
      ⓘ
    </span>
  );
}

/** Il valore come lo mostra l'albero (03-10-2026): i decimali dichiarati dal
 *  tag o dal membro, e senza, al massimo tre (un `f32` letto dal campo arrivava
 *  come 22.97979736328125); poi l'unità. Testi, booleani e interi come sono. */
export function testoValoreTag(v: unknown, decimals?: number, unit?: string): string {
  let s: string;
  if (typeof v === "number" && Number.isFinite(v) && !Number.isInteger(v)) {
    s = decimals != null ? v.toFixed(decimals) : String(Number(v.toFixed(3)));
  } else if (typeof v === "number" && Number.isInteger(v) && decimals != null && decimals > 0) {
    s = v.toFixed(decimals);
  } else if (v !== null && typeof v === "object") {
    s = JSON.stringify(v);
  } else {
    s = String(v);
  }
  return unit && typeof v === "number" ? `${s} ${unit}` : s;
}

export function RigaTagLive({ tag, valore, usi, aperta, onToggle, onApri, stileRiga, figli, etichetta, onModifica, onVaiAUso }: {
  /** Colonna Tag della disposizione «Stile VS Code» (31-10-2026): il clic
   *  apre gli usi qui sotto invece della scheda, e la scheda si apre da ✎ —
   *  così si guardano i valori senza lasciare il sinottico. */
  onModifica?: () => void;
  /** Con `onModifica`: un uso cliccato porta alla pagina e all'oggetto. */
  onVaiAUso?: (pageId: string, oggettoId?: string) => void;
  /** Per una foglia, decimali e unità vengono dal membro del tipo. */
  tag: Pick<TagDef, "id" | "decimals" | "unit">;
  valore?: TagState;
  usi: readonly TagUse[];
  /** Solo per le istanze: se le foglie sono in vista. */
  aperta: boolean;
  /** Apre/chiude le foglie. Senza `figli` non serve. */
  onToggle: () => void;
  /** Il clic sulla riga: porta al dettaglio nella scheda Variabili, dove c'è
   *  lo spazio per leggerlo (scelta del maintainer, 25-09-2026 — il riquadro
   *  dentro l'albero «crea confusione»). */
  onApri?: () => void;
  /** Lo stile della riga lo decide chi la monta: i due posti in cui vive
   *  hanno rientri e guide diversi. */
  stileRiga?: React.CSSProperties;
  /** Le foglie di un'istanza (`motore1.velocita` e sorelle). Di un'istanza la
   *  radice non ha un valore — ce l'hanno le foglie — quindi senza questo di
   *  `motore1` non si vedrebbe niente. */
  figli?: React.ReactNode;
  /** Il nome da mostrare, quando non è l'id: una foglia dentro la sua
   *  istanza mostra `velocita`, non `motore1.velocita`. */
  etichetta?: string;
}) {
  const { t } = useTranslation();
  return (
    <div>
      <div
        style={{ display: "flex", alignItems: "center", gap: 6, justifyContent: "space-between", cursor: onApri ? "pointer" : "default", ...stileRiga }}
        onClick={onApri}
        title={usi.length > 0 ? t("editor.tagUsesCount", { count: usi.length }) : t("editor.tagUsesNone")}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
          {figli !== undefined ? (
            <button
              type="button"
              aria-expanded={aperta}
              onClick={(e) => { e.stopPropagation(); onToggle(); }}
              title={t(aperta ? "editor.treeHide" : "editor.treeShow")}
              style={{ width: 12, flexShrink: 0, border: "none", background: "transparent", cursor: "pointer", fontSize: 9, color: "var(--brand-text-subtle, #64748b)", padding: 0 }}
            >
              {aperta ? "▼" : "▶"}
            </button>
          ) : <span style={{ width: 12, flexShrink: 0 }} />}
          <PallinoQualita qualita={valore?.quality} />
          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }} title={tag.id}>
            {etichetta ?? tag.id}
          </span>
          {figli === undefined && usi.length === 0 && (
            <span
              aria-hidden="true"
              title={t("editor.tagUnused")}
              style={{ display: "inline-block", width: 5, height: 5, borderRadius: "50%", background: "var(--hmi-warning-border, #f59e0b)", flexShrink: 0 }}
            />
          )}
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
          {valore != null && (
            <span style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: 11 }}>
              {testoValoreTag(valore.value, tag.decimals, tag.unit)}
            </span>
          )}
          {onModifica && (
            <button type="button" data-testid={`modifica-tag-${tag.id}`} title={t("leftPanel.tagModifica")}
              aria-label={t("leftPanel.tagModifica")}
              onClick={(e) => { e.stopPropagation(); onModifica(); }}
              style={{ border: "none", background: "transparent", cursor: "pointer", padding: 0, fontSize: 11,
                       color: "var(--brand-text-subtle, #64748b)" }}><Icona emoji="✎" /></button>
          )}
        </div>
      </div>
      {aperta && figli}
      {aperta && figli === undefined && onModifica && (
        <div style={{ padding: "2px 6px 4px", paddingLeft: (Number(stileRiga?.paddingLeft) || 0) + 18 }}>
          <UsiDelTag usi={usi} onVaiAPagina={onVaiAUso} />
        </div>
      )}
    </div>
  );
}
