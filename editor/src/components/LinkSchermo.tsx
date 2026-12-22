// «Copy link» and the QR of a panel's screen (phase L4 of the remote link,
// 18-12-2026, plan `2026-12-17-link-remoto-al-sinottico`).
//
// Two forms of the link:
// - a panel of the cloud: `https://<gateway>/open/<panel>#pagina=<id>`. The
//   gateway asks for the login (cloud, or a panel user with «Remote access»),
//   then opens the screen on that page (phase L3);
// - a panel in the local network: `https://<panel>:7443/#pagina=<id>`, the
//   panel's own viewer. From outside the panel's networks it asks for the
//   login (phase L1).
//
// The button copies the link at the click (the browser allows the clipboard
// only inside a user gesture) and opens a small window with the QR, the link
// in clear and the outcome of the copy. A link of the local network is copied
// only after the viewer answers its `/health`, like the Viewer button does
// (phase D7, 18-12-2026): an IDE without a connected runtime
// (`start_editor.sh`) has no viewer, and the link would open nothing. The window lives in a host outside the
// button: in the «⋯» menu of the header the button goes away with the menu,
// and the window must stay.

import { useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { Cornice } from "@/finestraAvviso/FinestraAvviso";
import { QrCode } from "@/components/QrCode";
import { DROP_ITEM, HDR_GHOST, HDR_BTN } from "@/components/headerStyles";
import { Icona } from "@/components/Icona";
import { FONT_IDE_MONO } from "@/ui/fontIde";
import { frammentoPerPagina } from "@/viewer/paginaDalLink";
import type { HeaderButtonVariant } from "@/components/ViewerLink";

/** The link of a panel of the cloud: the gateway's `/open/<panel>`
 *  (decision 15 of 18-12-2026, phase D8; `/apri/<panel>` before, which the
 *  gateway still sends there). */
export function linkCloud(origine: string, pannello: string, pagina?: string | null): string {
  return `${origine.replace(/\/+$/, "")}/open/${encodeURIComponent(pannello)}${frammentoPerPagina(pagina)}`;
}

/** The link of a panel in the local network: its viewer, at the root. */
export function linkLan(viewerUrl: string, pagina?: string | null): string {
  return `${viewerUrl.replace(/\/+$/, "")}/${frammentoPerPagina(pagina)}`;
}

/** A link to this computer only (`localhost`, `127.x`, `::1`): the IDE was
 *  opened on the loopback address, and a phone cannot open the link. */
export function linkSoloQui(link: string): boolean {
  let host: string;
  try { host = new URL(link).hostname.toLowerCase(); } catch { return false; }
  return host === "localhost" || host.endsWith(".localhost") || /^127\./.test(host) || host === "[::1]";
}

/** Where the link goes: it changes the help text of the window. */
export type TipoLink = "cloud" | "lan";

/** The outcome of the copy: the viewer being checked, the copy still
 *  running, done, refused by the browser (no clipboard on an `http:` page, a
 *  denied permission), or nothing copied because the viewer did not answer. */
export type EsitoCopia = "in-prova" | "in-corso" | "copiato" | "a-mano" | "non-raggiungibile";

interface StatoFinestra {
  link: string;
  tipo: TipoLink;
  /** The name of the page the link opens, for the text; none = the home. */
  pagina?: string | null;
  /** The viewer to check before the copy (its base address), for a link of
   *  the local network; none = copy at once. */
  sonda?: string | null;
  esito: EsitoCopia;
}

/** How long the viewer may take to answer before it counts as not reachable:
 *  the same wait as the Viewer button. */
const SONDA_TIMEOUT_MS = 4000;

// ── The window's store: one window at a time, in the host ──────────────────

let stato: StatoFinestra | null = null;
const ascoltatori = new Set<() => void>();
const avvisa = () => ascoltatori.forEach((f) => f());
const iscrivi = (f: () => void) => { ascoltatori.add(f); return () => { ascoltatori.delete(f); }; };
const leggi = () => stato;

function cambiaEsito(link: string, esito: EsitoCopia) {
  // The window can be closed, or open on another link, before the clipboard
  // answers: then the outcome is not its own.
  if (!stato || stato.link !== link) return;
  stato = { ...stato, esito };
  avvisa();
}

/** Writes the link to the clipboard and writes the outcome in the window. */
function copia(link: string) {
  const appunti = typeof navigator !== "undefined" ? navigator.clipboard : undefined;
  if (!appunti?.writeText) { cambiaEsito(link, "a-mano"); return; }
  appunti.writeText(link).then(
    () => cambiaEsito(link, "copiato"),
    () => cambiaEsito(link, "a-mano"),
  );
}

/** Does the viewer at `sonda` answer its `/health`? It is pre-auth on both
 *  ports, and the runtime sends permissive CORS: the answer can be read. */
async function viewerRisponde(sonda: string): Promise<boolean> {
  try {
    const res = await fetch(`${sonda.replace(/\/+$/, "")}/health`, {
      cache: "no-store",
      signal: AbortSignal.timeout(SONDA_TIMEOUT_MS),
    });
    return res.ok;
  } catch {
    // A host that is off, a closed port and a self-signed certificate not yet
    // accepted fail the same way: the text of the window names them all.
    return false;
  }
}

/** Checks the viewer, then copies the link; nothing is copied when it does
 *  not answer. */
async function provaECopia(link: string, sonda: string) {
  const ok = await viewerRisponde(sonda);
  if (!stato || stato.link !== link) return;
  if (!ok) { cambiaEsito(link, "non-raggiungibile"); return; }
  cambiaEsito(link, "in-corso");
  copia(link);
}

/** Copies the link and opens the window with the QR. Call it inside the click.
 *  With `sonda` (a link of the local network) the viewer is checked first. */
export function copiaEApriLink(link: string, tipo: TipoLink, pagina?: string | null, sonda?: string | null): void {
  stato = { link, tipo, pagina: pagina ?? null, sonda: sonda ?? null, esito: sonda ? "in-prova" : "in-corso" };
  avvisa();
  if (sonda) void provaECopia(link, sonda);
  else copia(link);
}

/** «Try again» after a viewer that did not answer. */
function riprova(link: string, sonda: string) {
  cambiaEsito(link, "in-prova");
  void provaECopia(link, sonda);
}

/** Closes the window. */
export function chiudiFinestraLink(): void {
  stato = null;
  avvisa();
}

/** The host of the window: mount it once, outside any menu. */
export function FinestraLinkHost() {
  const s = useSyncExternalStore(iscrivi, leggi, leggi);
  return s ? (
    <FinestraLink {...s}
      onCopia={() => (s.sonda && s.esito === "non-raggiungibile" ? riprova(s.link, s.sonda) : copia(s.link))}
      onChiudi={chiudiFinestraLink} />
  ) : null;
}

// ── The window ──────────────────────────────────────────────────────────────

const PULSANTE: React.CSSProperties = { ...HDR_BTN, padding: "5px 14px" };

export function FinestraLink({ link, tipo, pagina, sonda, esito, onCopia, onChiudi }: StatoFinestra & {
  onCopia: () => void;
  onChiudi: () => void;
}) {
  const { t } = useTranslation();
  // Until the viewer answers there is no link to show: a QR read in that
  // moment would open nothing.
  const senzaLink = esito === "in-prova" || esito === "non-raggiungibile";
  return (
    <Cornice titolo={t("linkSchermo.titolo")} onChiudi={onChiudi} veloChiude larghezza={420} testid="link-schermo">
      {esito === "in-prova" && (
        <div role="status" data-testid="link-schermo-in-prova" style={{ fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}>
          {t("linkSchermo.inProva")}
        </div>
      )}
      {esito === "non-raggiungibile" && (
        <div role="alert" data-testid="link-schermo-non-raggiungibile" style={{
          background: "var(--brand-danger-bg, #450a0a)", border: "1px solid var(--brand-danger, #ef4444)",
          color: "var(--brand-danger-soft, #fca5a5)", borderRadius: 6, padding: "6px 10px", fontSize: 12, lineHeight: 1.45,
        }}>
          {t("linkSchermo.nonRaggiungibile", { url: sonda ?? "" })}
        </div>
      )}
      {esito === "copiato" && (
        <div role="status" data-testid="link-schermo-copiato" style={{
          background: "var(--brand-success-bg, #166534)", border: "1px solid var(--brand-success, #22c55e)",
          color: "var(--hmi-success-text, #fff)", borderRadius: 6, padding: "6px 10px", fontSize: 12,
        }}>
          {t("linkSchermo.copiato")}
        </div>
      )}
      {esito === "a-mano" && (
        <div role="status" data-testid="link-schermo-a-mano" style={{
          background: "var(--brand-warning-bg, #78350f)", border: "1px solid var(--brand-warning, #f59e0b)",
          color: "var(--brand-warning-soft, #facc15)", borderRadius: 6, padding: "6px 10px", fontSize: 12,
        }}>
          {t("linkSchermo.aMano")}
        </div>
      )}
      {tipo === "lan" && !senzaLink && linkSoloQui(link) && (
        <div role="note" data-testid="link-schermo-solo-qui" style={{
          background: "var(--brand-warning-bg, #78350f)", border: "1px solid var(--brand-warning, #f59e0b)",
          color: "var(--brand-warning-soft, #facc15)", borderRadius: 6, padding: "6px 10px", fontSize: 12,
        }}>
          {t("linkSchermo.soloQui")}
        </div>
      )}
      {!senzaLink && <>
      <div style={{ fontSize: 12, lineHeight: 1.45, color: "var(--brand-text-muted, #94a3b8)" }}>
        {tipo === "cloud" ? t("linkSchermo.spiegaCloud") : t("linkSchermo.spiegaLan")}
        {" "}
        {pagina
          ? t("linkSchermo.pagina", { pagina })
          : t("linkSchermo.home")}
      </div>
      <div style={{ display: "flex", justifyContent: "center" }}>
        <QrCode text={link} size={200} label={t("linkSchermo.qrEtichetta")} />
      </div>
      <input
        readOnly
        value={link}
        data-testid="link-schermo-testo"
        aria-label={t("linkSchermo.titolo")}
        onFocus={(e) => e.currentTarget.select()}
        style={{
          width: "100%", boxSizing: "border-box", padding: "6px 8px", fontSize: 12,
          fontFamily: FONT_IDE_MONO, background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
          border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4,
        }}
      />
      </>}
      <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
        {esito === "non-raggiungibile"
          ? <button style={PULSANTE} onClick={onCopia} data-testid="link-schermo-riprova">{t("linkSchermo.riprova")}</button>
          : <button style={PULSANTE} onClick={onCopia} disabled={esito === "in-prova"}
              data-testid="link-schermo-copia">{t("linkSchermo.copia")}</button>}
        <button style={PULSANTE} onClick={onChiudi} data-testid="link-schermo-chiudi">{t("linkSchermo.chiudi")}</button>
      </div>
    </Cornice>
  );
}

// ── The button ──────────────────────────────────────────────────────────────

/** «Copy link» of the header: next to the Viewer button, same three shapes. */
export function PulsanteCopiaLink({ link, tipo, pagina, sonda, variant }: {
  link: string;
  tipo: TipoLink;
  pagina?: string | null;
  /** The viewer to check before the copy: see `copiaEApriLink`. */
  sonda?: string | null;
  variant: HeaderButtonVariant;
}) {
  const { t } = useTranslation();
  return (
    <button
      style={variant === "item" ? DROP_ITEM : HDR_GHOST}
      data-hdr-btn={variant === "item" ? undefined : ""}
      data-testid="header-copia-link"
      onClick={() => copiaEApriLink(link, tipo, pagina, sonda)}
      title={t("linkSchermo.pulsanteTitolo")}
      aria-label={t("linkSchermo.pulsante")}
    >
      {variant === "icon" ? <Icona emoji="🔗" /> : t("linkSchermo.pulsante")}
    </button>
  );
}
