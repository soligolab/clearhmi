import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, dimenticaVersioneProgetto } from "@/api/client";
import { addressAfterRename, prefissoGateway, progettoDalPercorso } from "@/api/prefisso";
import { canConfigureProject } from "@/auth/permissions";
import {
  DROP_ITEM, DROP_KEY, DROP_PANEL, DROP_SEP, HDR_GHOST, useOutsideClose, type HeaderSize,
} from "@/components/headerStyles";
import { chiedi, chiediConOpzione, conferma } from "@/finestraAvviso/finestraAvviso";
import { askCopyRepository } from "@/components/copyRepository";
import { opzioniSalvaCome } from "@/components/salvaCome";
import { pickInitialPageId } from "@/pageLayout";
import { selectDirtyCount, useAppStore } from "@/store";

/** «10:14» for «Saved at 10:14». */
function ora(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** The longest name, per width class, before «…» (board «Specifiche
 *  dell'editor», section 1). */
const NAME_MAX: Record<HeaderSize, number | undefined> = { xl: undefined, lg: undefined, md: 200, sm: 140 };

/**
 * The project name with its menu, and the save state next to it (phase 2c,
 * 10-12-2026). Before, these commands were in the ☰ menu with the log panel
 * and the reboot; now ☰ holds the application and this menu the project. No
 * item is in two menus.
 *
 * The save state replaces the «● unsaved» marker: with changes it says how many
 * parts wait (amber dot), after a save the time, after an error «Not saved:
 * retry» in red. A click on it saves.
 */
export function ProjectMenu({ onCloseProject, size = "xl" }: { onCloseProject: () => void; size?: HeaderSize }) {
  const { t } = useTranslation();
  const [open, setOpen]       = useState(false);
  const ref                   = useRef<HTMLDivElement>(null);
  const authRole              = useAppStore((s) => s.authRole);
  const saveStatus            = useAppStore((s) => s.saveStatus);
  const saveError             = useAppStore((s) => s.saveError);
  const saveAll               = useAppStore((s) => s.saveAll);
  const project                = useAppStore((s) => s.project);
  const dirtyCount            = useAppStore(selectDirtyCount);
  const dirty                 = dirtyCount > 0;
  const savedAt               = useAppStore((s) => s.ultimoSalvataggioMs);
  const navigateToConfig      = useAppStore((s) => s.navigateToConfig);
  const setProject            = useAppStore((s) => s.setProject);
  const setPages              = useAppStore((s) => s.setPages);
  const fileInputRef          = useRef<HTMLInputElement>(null);
  const [ioBusy, setIoBusy]   = useState<"export" | "import" | null>(null);
  const [ioStatus, setIoStat] = useState<string | null>(null);
  // Passo 2, 2d: spenta di default — un export/import normale non deve
  // portare le credenziali solo perché qualcuno vuole le pagine.
  const [includiSegreti, setIncludiSegreti] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [salvandoCome, setSalvandoCome] = useState(false);

  useOutsideClose(ref, open, () => setOpen(false));

  const handleExport = async () => {
    setIoBusy("export"); setIoStat(null);
    try {
      const res      = await api.exportProjectZip(includiSegreti);
      const cd       = res.headers.get("content-disposition");
      const filename = (/filename="([^"]+)"/.exec(cd ?? "") ?? [])[1]
        ?? (() => { const d = new Date(); const p = (n: number) => String(n).padStart(2,"0"); return `sws-project-${d.getFullYear()}-${p(d.getMonth()+1)}-${p(d.getDate())}.zip`; })();
      const blob = await res.blob();
      const url  = URL.createObjectURL(blob);
      const a    = Object.assign(document.createElement("a"), { href: url, download: filename });
      document.body.appendChild(a); a.click(); document.body.removeChild(a);
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      // The server still gives the archive, and says if an import would
      // refuse it (decision D11 of the CRA sessions).
      const warning = res.headers.get("x-sws-export-warning");
      setIoStat(warning ? t("menu.exportWillBeRefused", { file: filename, reason: warning }) : `✓ ${filename}`);
    } catch (e: any) { setIoStat(`${t("header.error")}: ${e?.message ?? e}`); }
    finally { setIoBusy(null); setTimeout(() => setIoStat(null), 5000); }
  };

  const handleImport = async (file: File) => {
    const msg = t("menu.importConfirm") + (includiSegreti ? t("menu.importConfirmSecretsNote") : "");
    if (!(await conferma({ testo: msg, pericolo: true, si: t("common.import") }))) return;
    setIoBusy("import"); setIoStat(null);
    try {
      await api.importProjectZip(file, includiSegreti);
      const project = await api.getProject();
      setProject(project);
      const pages = await api.loadAllPages();
      if (pages.length > 0) {
        setPages(pages, pickInitialPageId(pages, project.page_layout?.home_page_id));
      } else {
        setPages([], "");
      }
      const tagCount = project.tags?.length ?? 0;
      setIoStat(t("menu.imported", { file: file.name, count: tagCount }));
    } catch (e: any) { setIoStat(`${t("header.error")}: ${e?.message ?? e}`); }
    finally { setIoBusy(null); setTimeout(() => setIoStat(null), 6000); }
  };

  /** L'indirizzo del progetto aperto: `<azienda>/<nome>`.
   *
   *  **Nel cloud lo dice l'URL, non il server.** Il container di un progetto e'
   *  avviato con `--project /progetto`, quindi il suo
   *  `active_project_riferimento` vale `-/progetto` — il nome della cartella
   *  montata, che al gateway non dice niente. Risultato: «Salva come» su
   *  CasaDemo chiedeva `/api/projects/-/progetto/duplicate` e prendeva 404,
   *  qualunque nome si scrivesse (segnalato il 16-10-2026).
   *
   *  L'unico che conosce l'indirizzo vero e' il prefisso della pagina,
   *  `/p/<azienda>/<progetto>/`: il container non ha modo di saperlo, e
   *  chiederglielo era la domanda sbagliata.
   *
   *  Fuori dal cloud resta il server, che li' ha la radice dei progetti vera. */
  const indirizzoDelProgettoAperto = async (nomeCorrente: string) => {
    const nelCloud = progettoDalPercorso();
    if (nelCloud) return `${nelCloud.azienda}/${nelCloud.progetto}`;
    const stato = await api.getSystemStatus();
    return stato.active_project_riferimento ?? `-/${nomeCorrente}`;
  };

  /** «Salva come»: una copia con un nome nuovo, e ci si continua a lavorare.
   *
   *  Il duplicato esisteva gia' — nell'elenco dei progetti, col pulsante ⧉ —
   *  ma da dentro l'editor non c'era modo di dire «questo, ma con un altro
   *  nome» (segnalato dal maintainer il 12-10-2026). La rotta e' la stessa;
   *  qui cambia dove si va dopo.
   *
   *  Le modifiche non salvate **non** finiscono nella copia: si duplica quello
   *  che c'e' sul disco. Si avvisa prima invece di copiarlo a meta', perche'
   *  una copia che non e' ne' il prima ne' il dopo e' la piu' difficile da
   *  riconoscere piu' tardi. */
  const handleSalvaCome = async () => {
    const currentName = project?.meta.name ?? "";
    // Le modifiche non salvate si perdono (la copia si apre ricaricando): come
    // aprire un altro progetto con delle bozze, è un'azione pericolosa.
    if (dirty && !(await conferma({ testo: t("menu.salvaComeNonSalvato"), pericolo: true }))) return;
    // Same plant or another plant (27-11-2026): it decides what a deploy of
    // the copy does on a panel that has the original.
    const risposta = await chiediConOpzione(opzioniSalvaCome(currentName, t));
    const nuovo = risposta?.testo.trim();
    if (!risposta || !nuovo || nuovo === currentName) return;
    const newPlant = risposta.opzione === "new_plant";
    // A repository asks what the copy does with it (21-11-2026): until then
    // the copy kept `origin`, and its Push landed on the original's remote.
    const git = await askCopyRepository(nuovo);
    if (git === null) return;
    setSalvandoCome(true); setIoStat(null);
    try {
      const rif = await indirizzoDelProgettoAperto(currentName);
      const azienda = rif.split("/")[0];
      await api.duplicateProject(rif, nuovo, git, newPlant);
      // Si va sulla copia: «salva come» vuol dire che da adesso lavori li'.
      const rifNuovo = `${azienda}/${nuovo}`;
      if (prefissoGateway()) {
        // Nel cloud ogni progetto e' un container suo: aprirlo e' andarci.
        // Each part encoded: a '#' or a '?' in the name cut the address
        // (review of 25-11-2026).
        window.location.assign(`/p/${rifNuovo.split("/").map(encodeURIComponent).join("/")}/`);
        return;
      }
      await api.openProject(rifNuovo);
      dimenticaVersioneProgetto();
      window.location.reload();
    } catch (e: any) {
      setIoStat(`${t("header.error")}: ${e?.message ?? e}`);
      setTimeout(() => setIoStat(null), 6000);
    } finally {
      setSalvandoCome(false);
    }
  };

  const handleRename = async () => {
    const currentName = project?.meta.name ?? "";
    // In the cloud the rename moves the project to a new address and the IDE
    // opens it from the disk: unsaved changes are lost. Ask first, as «Save
    // as» does (review of 25-11-2026: the browser asked only after the rename).
    if (prefissoGateway() && dirty && !(await conferma({ testo: t("menu.renameUnsaved"), pericolo: true }))) return;
    const newName = (await chiedi({ testo: t("menu.renamePrompt"), iniziale: currentName, ok: t("editor.rename") }))?.trim();
    if (!newName || newName === currentName) return;
    setRenaming(true); setIoStat(null);
    try {
      // L'indirizzo del progetto aperto lo sa il server, non noi: qui dentro
      // c'e solo `meta.name`, e un nome nudo vale «azienda implicita». Su un
      // progetto in una cartella d'azienda la rinomina rispondeva 404 —
      // segnalato dal maintainer il 07-10-2026, entrato come utente pixsys.
      const rif = await indirizzoDelProgettoAperto(currentName);
      await api.renameProject(rif, newName);
      // In the cloud the old address is gone with the old name: reading the
      // project again from it gave a red error and an empty project (collaudo
      // of 2.27.0-dev.3, 25-11-2026). The IDE goes to the new address, as
      // «Save as» does.
      const nuovoIndirizzo = addressAfterRename(newName, undefined, window.location.hash);
      if (nuovoIndirizzo) {
        // The user already said yes above: no «Leave site?» from the browser.
        useAppStore.getState().leavePage();
        window.location.assign(nuovoIndirizzo);
        return;
      }
      // Q30 — si **rilegge** invece di correggere `meta.name` in memoria.
      //
      // Rinominare riscrive `project.yaml` sul server (`patch_project_name`
      // aggiorna `meta.name`, o il progetto rinominato mostrerebbe il nome
      // vecchio), ma la risposta è `{name}` e **non porta l'ETag**. Correggendo
      // il nome a mano restavamo con la versione di prima della rinomina, e da
      // lì ogni salvataggio di sezione prendeva un 409 «qualcun altro ha
      // modificato il progetto» — dove il qualcun altro eravamo noi. È lo
      // stesso difetto trovato su «⚠ Aggiorna progetto» il 2026-09-05, e qui
      // non si può chiudere prendendo l'ETag dalla risposta, perché non c'è.
      //
      // La rilettura risolve entrambe le cose in un colpo: `/api/project` porta
      // la versione, e il nome arriva da chi l'ha scritto invece che da una
      // nostra supposizione su cosa il server abbia fatto.
      setProject(await api.getProject());
    } catch (e: any) {
      setIoStat(`${t("header.error")}: ${e?.message ?? e}`);
      setTimeout(() => setIoStat(null), 5000);
    } finally {
      setRenaming(false);
    }
  };

  const name = project?.meta.name ?? "—";
  const maxName = NAME_MAX[size];

  // The save state: one of four, never two at once.
  const stato = saveStatus === "saving" ? { punto: null, testo: t("header.saving"), colore: "var(--brand-text-muted, #94a3b8)" }
    : saveStatus === "error" ? { punto: "var(--brand-danger, #ef4444)", testo: t("header.notSavedRetry"), colore: "var(--brand-danger-soft, #fca5a5)" }
    : dirty ? { punto: "var(--brand-warning, #f59e0b)", testo: t("header.unsavedCount", { count: dirtyCount }), colore: "var(--brand-text-muted, #94a3b8)" }
    : savedAt !== null ? { punto: null, testo: t("header.savedAt", { time: ora(savedAt) }), colore: "var(--brand-text-muted, #94a3b8)" }
    : null;
  // Under 1280 px only the dot and the number; at 800 px only the dot.
  const testoStato = !stato ? null
    : size === "xl" || size === "lg" || saveStatus === "error" && size === "md" ? stato.testo
    : dirty && size === "md" ? String(dirtyCount)
    : null;

  return (
    <div ref={ref} style={{ position: "relative", display: "flex", alignItems: "center", gap: 4, minWidth: 0 }}>
      <button
        data-testid="project-menu"
        data-hdr-btn=""
        style={{ ...HDR_GHOST, fontWeight: 600, color: "var(--brand-text, #e2e8f0)", minWidth: 0 }}
        onClick={() => setOpen((v) => !v)}
        aria-haspopup="menu"
        aria-expanded={open}
        title={t("header.projectMenuTitle", { name })}
      >
        <span style={{ overflow: "hidden", textOverflow: "ellipsis", maxWidth: maxName }}>{name}</span>
        <span aria-hidden style={{ fontSize: 10, opacity: 0.7 }}>▾</span>
      </button>
      {stato && (
        <button
          data-testid="save-state"
          data-state={saveStatus === "error" ? "error" : dirty ? "dirty" : saveStatus === "saving" ? "saving" : "saved"}
          onClick={() => { if (dirty || saveStatus === "error") void saveAll(); }}
          disabled={saveStatus === "saving"}
          title={saveStatus === "error" ? (saveError ?? stato.testo) : dirty ? t("app.unsavedHint") : stato.testo}
          aria-label={stato.testo}
          style={{
            display: "inline-flex", alignItems: "center", gap: 6, background: "transparent", border: "none",
            padding: "0 4px", fontSize: 13, whiteSpace: "nowrap", color: stato.colore,
            cursor: dirty || saveStatus === "error" ? "pointer" : "default",
          }}
        >
          {stato.punto && <span aria-hidden style={{ width: 8, height: 8, borderRadius: "50%", background: stato.punto, flexShrink: 0 }} />}
          {testoStato}
        </button>
      )}
      {/* L'input file vive FUORI dal dropdown: cliccare "Importa progetto" chiude
          il menu (setOpen(false)); se l'input fosse dentro {open && …} verrebbe
          smontato mentre il file-dialog nativo è ancora aperto e l'onChange non
          scatterebbe più → l'import non partirebbe (GitHub issue #2). */}
      <input
        ref={fileInputRef}
        type="file"
        accept=".zip,application/zip"
        style={{ display: "none" }}
        onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) handleImport(f); }}
      />
      {open && (
        <div role="menu" style={{ ...DROP_PANEL, left: 0, right: "auto", whiteSpace: "nowrap" }}>
          <button
            role="menuitem"
            style={DROP_ITEM}
            disabled={saveStatus === "saving"}
            onClick={() => { void saveAll(); setOpen(false); }}
          >
            {t("menu.saveAll")}
            <span style={DROP_KEY}>Ctrl+S</span>
          </button>
          {saveStatus === "error" && saveError && (
            <div style={{ padding: "2px 14px 6px", fontSize: 11, color: "var(--brand-danger-soft, #fca5a5)", wordBreak: "break-word", whiteSpace: "normal", maxWidth: 280 }}>
              {saveError}
            </div>
          )}
          {canConfigureProject(authRole) && (
            <button
              role="menuitem"
              style={{ ...DROP_ITEM, opacity: salvandoCome ? 0.6 : 1 }}
              disabled={salvandoCome}
              onClick={() => { void handleSalvaCome(); setOpen(false); }}
              title={t("menu.salvaComeTitle")}
            >
              {t("menu.salvaCome")}
            </button>
          )}
          {canConfigureProject(authRole) && (
            <button
              role="menuitem"
              style={{ ...DROP_ITEM, opacity: renaming ? 0.6 : 1 }}
              disabled={renaming}
              onClick={() => { void handleRename(); setOpen(false); }}
            >
              {t("menu.renameProject")}
            </button>
          )}
          <button
            role="menuitem"
            data-testid="project-menu-settings"
            style={DROP_ITEM}
            onClick={() => { navigateToConfig("impostazioni"); setOpen(false); }}
          >
            {t("config.tabs.impostazioni")}
          </button>
          {authRole === "Admin" && (
            <>
              <div style={DROP_SEP} />
              <label
                style={{ ...DROP_ITEM, display: "flex", alignItems: "center", gap: 6, cursor: "pointer", fontSize: 12, color: "var(--brand-text-muted, #94a3b8)" }}
                onClick={(e) => e.stopPropagation()}
              >
                <input
                  type="checkbox"
                  checked={includiSegreti}
                  onChange={(e) => setIncludiSegreti(e.target.checked)}
                />
                {t("menu.includeSecrets")}
              </label>
              <button
                role="menuitem"
                style={{ ...DROP_ITEM, color: ioBusy === "export" ? "var(--brand-text-muted, #94a3b8)" : "var(--brand-text-2, #cbd5e1)" }}
                disabled={ioBusy !== null}
                onClick={() => { handleExport(); setOpen(false); }}
              >
                {ioBusy === "export" ? t("menu.exporting") : t("menu.saveCopyToPc")}
              </button>
              <button
                role="menuitem"
                style={{ ...DROP_ITEM, color: ioBusy === "import" ? "var(--brand-text-muted, #94a3b8)" : "var(--brand-text-2, #cbd5e1)" }}
                disabled={ioBusy !== null}
                onClick={() => { fileInputRef.current?.click(); setOpen(false); }}
              >
                {ioBusy === "import" ? t("menu.importing") : t("menu.openFromPc")}
              </button>
            </>
          )}
          <div style={DROP_SEP} />
          <button
            role="menuitem"
            style={DROP_ITEM}
            onClick={() => { onCloseProject(); setOpen(false); }}
          >
            {t("menu.closeProject")}
          </button>
        </div>
      )}
      {/* Lo stato export/import vive FUORI dal dropdown: il menu si chiude al
          click di "Importa progetto", quindi un messaggio interno non verrebbe
          mai visto. Qui resta visibile come piccolo toast sotto il bottone. */}
      {ioStatus && (
        <div style={{
          position: "absolute", top: "100%", left: 0, marginTop: 4, zIndex: 9000,
          width: "max-content", maxWidth: 520, whiteSpace: "normal", padding: "4px 10px", borderRadius: 4,
          background: "var(--brand-bg, #0f172a)", border: "1px solid var(--brand-surface-2, #334155)",
          fontSize: 11, color: ioStatus.startsWith("✓") ? "var(--brand-success-soft, #86efac)" : "var(--brand-danger-soft, #fca5a5)",
        }}>
          {ioStatus}
        </div>
      )}
    </div>
  );
}
