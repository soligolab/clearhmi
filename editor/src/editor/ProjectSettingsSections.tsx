// The sections of «Project settings» (04-12-2026): moved here from
// EditorShell.tsx when the window became the page Configuration → Project →
// Project settings (plan docs/archive/2026-12-04-impostazioni-progetto-preferenze-account.md).
// Every field saves at once.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import { conferma, modulo } from "@/finestraAvviso/finestraAvviso";
import { DialogoRisoluzione } from "@/scala/DialogoRisoluzione";
import { ASPECT_RATIOS, effectiveSizeMode, referenceResolutionFor } from "@/pageLayout";
import type { PageLayoutConfig, PageSizeMode, ProjectTargetKind } from "@/types";
import { paginePerNavigazione } from "@/boot/tipi";
import { applicaATutte, applicaPredefinito, cambiaOrientamento, generePagina, salvaLayout } from "@/formatoProgettoAzioni";
import { eVerticale, patchSovrascrittura, SPUNTATA_DI_PARTENZA, type GenerePagina } from "@/formatoProgetto";
import { useNomePagina } from "@/i18n/nomePagina";
import { CampoColore } from "./CampoColore";
import { RigaProprieta } from "./stilePannelli";
import { targetDaSalvare, versoRischioso } from "./targetProgetto";
// One-way: EditorShell does not import this file.
import { INPUT, LABEL, SceltaMisura } from "./EditorShell";

/** «Formato predefinito del progetto»: dal 05-11-2026 nella finestra
 *  «Impostazioni progetto» (prima stava fra i campi della pagina, e non si
 *  capiva cosa valesse per la pagina e cosa per il progetto). Ha lo stesso
 *  controllo della misura della pagina, e scrive subito: `page_layout` passa da
 *  `salvaLayout`, come gia faceva la prima impostazione automatica. */
export function FormatoPredefinitoProgetto() {
  const { t } = useTranslation();
  const layout = useAppStore((s) => s.project?.page_layout);
  const [applicate, setApplicate] = useState<number | null>(null);
  const [errore, setErrore] = useState<string | null>(null);
  const [girate, setGirate] = useState<number | null>(null);
  const verticale = eVerticale(layout);
  const gira = (o: "landscape" | "portrait") => {
    setErrore(null); setApplicate(null); setGirate(null);
    cambiaOrientamento(o).then(setGirate, (e) => setErrore(e instanceof Error ? e.message : String(e)));
  };

  // «Applica a tutte le pagine» (05-11-2026): sopra le impostazioni, come modulo
  // annidato; restituisce quante pagine ha cambiato.
  const apriATutte = () => {
    void modulo<number>({ titolo: t("shell.applyAllTitolo"), corpo: (fine) => <ApplicaATutte fine={fine} /> })
      .then((n) => { if (n !== null) setApplicate(n); });
  };
  const apriScala = () => {
    void modulo<null>({ titolo: t("scala.titolo"), corpo: (fine) => <DialogoRisoluzione inModulo onClose={() => fine(null)} /> });
  };
  const scrivi = async (patch: Partial<PageLayoutConfig>): Promise<PageLayoutConfig | null> => {
    setErrore(null); setApplicate(null);
    try { return await salvaLayout((base) => ({ size_mode: "fixed", ...base, ...patch })); }
    catch (e) { setErrore(e instanceof Error ? e.message : String(e)); return null; }
  };

  return (
    <div style={{ marginTop: 10, paddingTop: 8, borderTop: "1px solid var(--brand-surface-2, #334155)" }}>
      <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4, fontWeight: 700 }}>
        {t("shell.projectFormat")}
      </div>
      <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "0 0 6px" }}>
        {t("shell.projectFormatHelp")}
      </p>
      <SceltaMisura
        width={layout?.default_width}
        height={layout?.default_height}
        segnaposto={t("shell.notSet")}
        // A preset is the panel as built, landscape: a portrait project takes it turned.
        onChange={(m) => {
          const [w, h] = verticale && m.dispositivo ? [m.height, m.width] : [m.width, m.height];
          void scrivi({ default_width: w, default_height: h, dispositivo: m.dispositivo });
        }}
      />
      <div style={{ marginTop: 6 }}>
        <div style={LABEL}>{t("shell.orientation")}</div>
        <select data-testid="project-orientation" value={verticale ? "portrait" : "landscape"}
          onChange={(e) => gira(e.target.value as "landscape" | "portrait")}
          style={{ background: "var(--brand-surface-2, #334155)", color: "var(--brand-text-2, #cbd5e1)", border: "1px solid var(--brand-border, #475569)", borderRadius: 4, padding: "3px 6px", fontSize: 12 }}>
          <option value="landscape">{t("shell.orientationLandscape")}</option>
          <option value="portrait">{t("shell.orientationPortrait")}</option>
        </select>
        <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "4px 0 0" }}>
          {girate !== null && girate > 0 ? t("shell.orientationTurned", { count: girate }) : t("shell.orientationHelp")}
        </p>
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6, marginTop: 6 }}>
        <div style={{ minWidth: 0 }}>
          <div style={LABEL}>{t("props.backgroundLight")}</div>
          <CampoColore valore={layout?.default_background || undefined} regola={{ hex: "#0f172a" }} sfondo={"#0f172a" /* fixed-colour */}
            onChange={(v) => { void scrivi({ default_background: v || undefined }); }} />
        </div>
        <div style={{ minWidth: 0 }}>
          <div style={LABEL}>{t("props.backgroundDark")}</div>
          <CampoColore valore={layout?.default_background_dark || undefined}
            regola={{ hex: layout?.default_background || "#0f172a" }} sfondo={"#0f172a" /* fixed-colour */}
            onChange={(v) => { void scrivi({ default_background_dark: v || undefined }); }} />
        </div>
      </div>
      <button
        type="button"
        onClick={() => { void scrivi({}).then((cfg) => { if (cfg) setApplicate(applicaPredefinito(cfg)); }); }}
        title={t("shell.applyFormatHelp")}
        style={{ marginTop: 6, background: "var(--brand-surface-2, #334155)", color: "var(--brand-text-2, #cbd5e1)", border: "1px solid var(--brand-border, #475569)", borderRadius: 4, padding: "4px 10px", fontSize: 12, cursor: "pointer" }}
      >
        {t("shell.applyFormat")}
      </button>
      <button
        type="button"
        data-testid="applica-a-tutte"
        onClick={apriATutte}
        title={t("shell.applyAllHelp")}
        style={{ marginTop: 6, marginLeft: 6, background: "var(--brand-surface-2, #334155)", color: "var(--brand-text-2, #cbd5e1)", border: "1px solid var(--brand-border, #475569)", borderRadius: 4, padding: "4px 10px", fontSize: 12, cursor: "pointer" }}
      >
        {t("shell.applyAll")}
      </button>
      {applicate !== null && (
        <span style={{ marginLeft: 8, fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)" }}>
          {t("shell.applyFormatResult", { count: applicate })}
        </span>
      )}
      <div>
        <button
          type="button"
          data-testid="apri-scala-risoluzione"
          // Sopra la finestra delle impostazioni, come modulo annidato: Esc e
          // Tab valgono per lei sola, e la finestra sotto resta com'era.
          onClick={apriScala}
          title={t("scala.aiuto")}
          style={{ marginTop: 6, background: "var(--brand-surface-2, #334155)", color: "var(--brand-text-2, #cbd5e1)", border: "1px solid var(--brand-border, #475569)", borderRadius: 4, padding: "4px 10px", fontSize: 12, cursor: "pointer" }}
        >
          {t("scala.apri")}
        </button>
      </div>
      {errore && (
        <p style={{ fontSize: 10, color: "var(--brand-danger-soft, #f87171)", margin: "4px 0 0" }}>{errore}</p>
      )}
    </div>
  );
}

/** Il motore di rendering del progetto (T-58).
 *
 *  Si sceglieva solo alla creazione, e cambiarlo voleva dire editare
 *  `project.yaml` a mano — con una trappola: il runtime riscrive il file
 *  **dalla memoria** al primo salvataggio, quindi la modifica fatta a progetto
 *  aperto spariva senza dire niente. Passando dalla rotta il progetto in
 *  memoria si aggiorna e il runtime del pannello commuta lo schermo da sé.
 *
 *  **Il verso rischioso è uno solo** e va detto prima, non dopo: LVGL → web non
 *  perde niente, perché il browser disegna più tipi di quanti ne disegni il
 *  pannello; web → LVGL sì. Finché non c'è il referto di compatibilità (T-59)
 *  qui si può solo avvisare — e si avvisa, invece di lasciar scoprire la cosa
 *  aprendo le pagine una per una sul pannello. */
export function ProjectTargetSettings() {
  const { t } = useTranslation();
  const project = useAppStore((s) => s.project);
  const updateProjectTarget = useAppStore((s) => s.updateProjectTarget);
  const attuale: ProjectTargetKind = project?.target?.kind ?? "web";
  const [salvando, setSalvando] = useState(false);
  const [errore, setErrore] = useState<string | null>(null);

  const cambia = async (nuovo: ProjectTargetKind) => {
    if (nuovo === attuale) return;
    if (versoRischioso(attuale, nuovo)
      && !(await conferma({ titolo: t("props.targetRiskyTitolo"), testo: t("props.targetRiskyTesto"), pericolo: true, si: t("props.targetRiskySi") }))) return;
    setSalvando(true); setErrore(null);
    const target = targetDaSalvare(nuovo);
    try {
      await api.updateProjectTarget(target);
      updateProjectTarget(target);
    } catch (e: any) {
      setErrore(String(e?.message ?? e));
    } finally {
      setSalvando(false);
    }
  };

  return (
    <div style={{ marginTop: 6 }}>
      <RigaProprieta etichetta={t("props.targetKind")}>
        <select style={{ ...INPUT, cursor: "pointer" }} value={attuale} disabled={salvando}
          onChange={(e) => void cambia(e.target.value as ProjectTargetKind)}>
          <option value="web">{t("props.targetWeb")}</option>
          <option value="lvgl_framebuffer">{t("props.targetLvglFramebuffer")}</option>
          <option value="lvgl_wayland">{t("props.targetLvglWayland")}</option>
        </select>
      </RigaProprieta>
      <p style={{ fontSize: 10, color: "var(--brand-text-subtle, #94a3b8)", margin: "2px 0 0" }}>
        {t("props.targetHint")}
      </p>
      {errore && (
        <p style={{ fontSize: 10, color: "var(--brand-danger-soft, #f87171)", margin: "4px 0 0" }}>{errore}</p>
      )}
    </div>
  );
}

/** Dimensionamento, pagina iniziale e visualizzatore a tutto schermo, nella
 *  finestra «Impostazioni progetto» (05-11-2026). Leggono dal negozio e
 *  scrivono subito, come gli altri campi del progetto: prima tenevano una copia
 *  presa al montaggio, che non seguiva le modifiche fatte altrove, e un bottone
 *  di salvataggio tutto loro. Il `page_layout` si scrive intero (il server lo
 *  sostituisce): si parte da quello attuale, così nessun campo d'altri si perde. */
export function ProjectPageLayoutSettings() {
  const { t } = useTranslation();
  // I nomi tradotti (`{{t0001}}`) come li legge chi disegna: il collaudo della
  // 2.25.0 ha trovato «Home page» che mostrava i token.
  const nomePagina = useNomePagina();
  const layout = useAppStore((s) => s.project?.page_layout);
  const pages = useAppStore((s) => s.pages);
  const updatePageProps = useAppStore((s) => s.updatePageProps);
  const [errore, setErrore] = useState<string | null>(null);
  const sizeMode: PageSizeMode = layout?.size_mode ?? "fixed";
  const aspectRatio = layout?.aspect_ratio ?? ASPECT_RATIOS[0].ratio;
  const ref = referenceResolutionFor(aspectRatio);

  const cambia = async (patch: Partial<PageLayoutConfig>) => {
    setErrore(null);
    try {
      const cfg = await salvaLayout((base) => {
        const c: PageLayoutConfig = { size_mode: "fixed", ...base, ...patch };
        if (c.size_mode !== "ratio") c.aspect_ratio = undefined;
        else c.aspect_ratio ??= ASPECT_RATIOS[0].ratio;
        return c;
      });
      // "Ratio" mode: every page must share the same standard reference
      // resolution — otherwise a page with a stale literal width/height
      // (e.g. 800×480, a different ratio) would letterbox-scale against the
      // WRONG aspect ratio at runtime. Client-side only; the maintainer still
      // saves the project explicitly like any other canvas edit.
      if (cfg.size_mode === "ratio") {
        const r = referenceResolutionFor(cfg.aspect_ratio);
        for (const p of paginePerNavigazione(pages)) updatePageProps(p.id, { width: r.width, height: r.height });
      }
    } catch (e) {
      setErrore(e instanceof Error ? e.message : String(e));
    }
  };

  const select: React.CSSProperties = { background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)", border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: "4px 8px", fontSize: 12, width: "100%" };
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10, marginTop: 4 }}>
      <div>
        <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 6 }}>{t("shell.sizingMode")}</div>
        {([
          { v: "fixed" as const, label: t("shell.sizingFixed") },
          { v: "ratio" as const, label: t("shell.sizingRatio") },
          { v: "fluid" as const, label: t("shell.sizingFluid") },
        ]).map((opt) => (
          <label key={opt.v} style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", padding: "4px 0", cursor: "pointer" }}>
            <input type="radio" name="sizeMode" checked={sizeMode === opt.v} onChange={() => void cambia({ size_mode: opt.v })} />
            {opt.label}
          </label>
        ))}
      </div>

      {sizeMode === "ratio" && (
        <div>
          <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4 }}>{t("shell.rapporto")}</div>
          <select value={aspectRatio} onChange={(e) => void cambia({ aspect_ratio: e.target.value })} style={select}>
            {ASPECT_RATIOS.map((a) => <option key={a.ratio} value={a.ratio}>{a.label}</option>)}
          </select>
          <div style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)", marginTop: 4 }}>
            {t("shell.risoluzioneRiferimento", { w: ref.width, h: ref.height })}
          </div>
        </div>
      )}

      <div>
        <div style={{ fontSize: 11, color: "var(--brand-text-muted, #94a3b8)", marginBottom: 4 }}>{t("shell.homePage")}</div>
        <select value={layout?.home_page_id ?? ""} onChange={(e) => void cambia({ home_page_id: e.target.value || undefined })} style={select}>
          <option value="">{t("shell.firstPageInTheList")}</option>
          {paginePerNavigazione(pages).map((p) => <option key={p.id} value={p.id}>{nomePagina(p.name)}</option>)}
        </select>
      </div>

      {errore && <div style={{ color: "var(--brand-danger, #ef4444)", fontSize: 12 }}>{t("shell.erroreSalvataggio", { errore })}</div>}
    </div>
  );
}

/** Il formato del progetto sulle pagine nate col progetto («Pagina 1» e il
 *  boot), il salvataggio, e il segnale spento. Le pagine nascono senza misura:
 *  senza questo passo la prima pagina restava fluida qualunque cosa si
 *  scegliesse nella finestra. */
export async function chiudiImpostazioneIniziale(): Promise<void> {
  const st = useAppStore.getState();
  const nate = st.pages.filter((p) => { const g = generePagina(p); return g === "pagina" || g === "boot"; }).map((p) => p.id);
  if (applicaATutte(nate, { misura: true, sfondi: true }) > 0) {
    try { await useAppStore.getState().saveAll(); } catch { /* resta da salvare: lo dice l'editor */ }
  }
  try {
    await api.fineImpostazioneIniziale();
    useAppStore.setState((s) => (s.project ? { project: { ...s.project, impostazione_iniziale: undefined } } : {}));
    try { window.dispatchEvent(new CustomEvent("hmi:project-switched")); } catch { /* test */ }
  } catch { /* si riaprirà al prossimo caricamento: meglio di un progetto che non la mostra mai */ }
}

/** L'elenco di «Applica a tutte le pagine» (05-11-2026, scelta del maintainer:
 *  «elenco da spuntare, già compilato»). Misura e sfondi del formato del
 *  progetto sulle pagine spuntate, anche dove ne avevano di loro; di partenza
 *  le pagine normali, le cornici e il boot, non finestre e faceplate. */
function ApplicaATutte({ fine }: { fine: (n: number | null) => void }) {
  const { t } = useTranslation();
  const nomePagina = useNomePagina();
  const layout = useAppStore((s) => s.project?.page_layout);
  const pages = useAppStore((s) => s.pages);
  const [scelte, setScelte] = useState<Set<string>>(() =>
    new Set(pages.filter((p) => SPUNTATA_DI_PARTENZA[generePagina(p)]).map((p) => p.id)));
  const misuraOk = !!layout?.default_width && !!layout?.default_height;
  const sfondiOk = !!layout?.default_background;
  const [misura, setMisura] = useState(misuraOk);
  const [sfondi, setSfondi] = useState(sfondiOk);
  const fisso = effectiveSizeMode(layout) === "fixed";
  const daCambiare = patchSovrascrittura(
    pages.filter((p) => scelte.has(p.id)).map((pagina) => ({ pagina, genere: generePagina(pagina) })), layout, { misura, sfondi },
  ).length;
  const commuta = (id: string) => setScelte((v) => { const n = new Set(v); if (n.has(id)) n.delete(id); else n.add(id); return n; });
  const etichettaGenere: Record<GenerePagina, string | null> = {
    pagina: null, finestra: t("shell.genereFinestra"), cornice: t("shell.genereCornice"), faceplate: t("shell.genereFaceplate"), boot: t("shell.genereBoot"),
  };
  const riga: React.CSSProperties = { display: "flex", alignItems: "center", gap: 8, fontSize: 12, color: "var(--brand-text-2, #cbd5e1)", cursor: "pointer" };
  return (
    <div data-testid="applica-a-tutte-elenco" style={{ display: "flex", flexDirection: "column", gap: 10, width: 420, maxWidth: "100%" }}>
      <div style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
        {t("shell.applyAllFormato", { misura: misuraOk ? `${layout!.default_width}×${layout!.default_height}` : t("shell.notSet") })}
      </div>
      <div style={{ display: "flex", gap: 16 }}>
        <label style={riga}>
          <input type="checkbox" data-testid="applica-misura" checked={misura} disabled={!misuraOk} onChange={(e) => setMisura(e.target.checked)} />
          {t("shell.applyAllMisura")}
        </label>
        <label style={riga}>
          <input type="checkbox" data-testid="applica-sfondi" checked={sfondi} disabled={!sfondiOk} onChange={(e) => setSfondi(e.target.checked)} />
          {t("shell.applyAllSfondi")}
        </label>
      </div>
      {misura && !fisso && <p style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>{t("shell.applyAllSoloFisso")}</p>}
      <div style={{ maxHeight: 260, overflowY: "auto", display: "flex", flexDirection: "column", gap: 4,
        border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4, padding: 8 }}>
        {pages.map((p) => {
          const genere = generePagina(p);
          return (
            <label key={p.id} style={riga}>
              <input type="checkbox" data-testid={`applica-pagina-${p.id}`} checked={scelte.has(p.id)} onChange={() => commuta(p.id)} />
              <span style={{ flex: 1 }}>{nomePagina(p.name)}{etichettaGenere[genere] ? ` (${etichettaGenere[genere]})` : ""}</span>
              <span style={{ color: "var(--brand-text-subtle, #64748b)" }}>{p.width && p.height ? `${p.width}×${p.height}` : "—"}</span>
            </label>
          );
        })}
      </div>
      <p style={{ fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", margin: 0 }}>{t("shell.applyAllNota")}</p>
      <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
        <button type="button" data-testid="applica-annulla" onClick={() => fine(null)}
          style={{ background: "var(--brand-surface-2, #334155)", color: "var(--brand-text, #e2e8f0)", border: "none", borderRadius: 5, padding: "8px 16px", fontSize: 13, fontWeight: 600, cursor: "pointer" }}>
          {t("common.cancel")}
        </button>
        <button type="button" data-testid="applica-conferma" disabled={daCambiare === 0}
          onClick={() => fine(applicaATutte([...scelte], { misura, sfondi }))}
          style={{ background: "var(--brand-primary, #3b82f6)", color: "var(--brand-on-primary, #fff)", border: "none", borderRadius: 5, padding: "8px 16px", fontSize: 13, fontWeight: 600,
            cursor: daCambiare === 0 ? "default" : "pointer", opacity: daCambiare === 0 ? 0.6 : 1 }}>
          {t("shell.applyAllBottone", { count: daCambiare })}
        </button>
      </div>
    </div>
  );
}
