import { useEffect, useRef } from "react";
import {
  api, AuthError, PairingRequiredError, PanelOfflineError, PasswordChangeRequiredError, RuntimeUnavailableError,
} from "@/api/client";

/** A write of ours that did not go through this page's API client — the symbol
 *  editor's own window saves from another page (test of the rc.29, 23-11-2026):
 *  the next change of the fingerprint is ours, not an external one. Same event
 *  the client emits after each of its writes; `source` only says who asked. */
export function rebaselineProjectWatcher(source: string): void {
  try { window.dispatchEvent(new CustomEvent("hmi:project-switched", { detail: { source } })); } catch { /* SSR/test */ }
}

/**
 * Sorveglia il progetto attivo sul runtime e segnala quando cambia.
 *
 * Serve perché il runtime ricarica tutto da solo quando un progetto viene
 * aperto o deployato (`open_project` ferma le sorgenti, svuota TagDb/allarmi e
 * riapplica il progetto), ma **nessuno lo dice ai client già connessi**: la SPA
 * tiene in memoria il progetto caricato all'avvio, quindi dopo un deploy
 * continua a mostrare la versione precedente finché qualcuno non ricarica la
 * pagina a mano. È il motivo per cui sembrava servire un riavvio.
 *
 * Il segnale è `GET /api/project/fingerprint` (SHA256 di project.yaml + tutti i
 * synoptic, T-24): un solo valore che copre tutti i casi che contano —
 * contenuto modificato, progetto sostituito, progetto chiuso (fingerprint
 * assente) e runtime che passa da "nessun progetto" a progetto attivo, che è
 * esattamente quello che succede a un deploy su un runtime vuoto.
 *
 * Volutamente polling e non push: non esiste un bus di eventi di progetto lato
 * server, e questo intercetta anche i cambi che non passano dalle API (pull
 * GitOps, modifica dei file sul dispositivo).
 *
 * La baseline si rifissa anche quando **noi** cambiamo progetto (aperto, creato,
 * importato, chiuso): il client API emette `hmi:project-switched` e qui si
 * riparte da capo, senza notificare. Senza, l'azione piu' tua che esista —
 * creare un progetto — veniva letta come un deploy esterno e faceva comparire
 * l'avviso appena si entrava nel progetto nuovo.
 *
 * **Un runtime che non risponde non è un progetto chiuso** (10-11-2026). Fino
 * a oggi un errore di rete valeva `null`, come il 503 di «nessun progetto»: sul
 * WP630, fermato il runtime per 15 s, il viewer ha mostrato «No active project»
 * al primo giro, e l'IDE avrebbe detto «il progetto sul runtime è cambiato».
 * Ora l'impronta resta quella di prima finché il runtime non risponde; al
 * ritorno si confronta come sempre (un progetto davvero cambiato nel frattempo
 * si vede lì) e si chiama `onRitorno`, perché chi ha dei socket giù li riapra.
 *
 * @param onChange invocato ai cambi successivi al primo rilevamento, mai al
 *                 primo (che serve solo a fissare la baseline). Se restituisce
 *                 una promessa che fallisce, il cambio non si dà per visto: al
 *                 giro dopo si richiama (il runtime caduto a metà del ricarico).
 * @param intervalMs periodo di polling (default 3 s, scelto dal maintainer:
 *                   dopo un deploy il pannello si aggiorna quasi subito e il
 *                   traffico — un hash per richiesta — resta trascurabile in LAN);
 *                   0/negativo disattiva il watcher.
 * @param onRitorno invocato quando il runtime risponde di nuovo dopo almeno un
 *                  giro in cui non rispondeva.
 */
/** Sent by the tag stream of the panel viewer when the runtime says
 *  `{"type":"project_changed"}` (13-12-2026). */
export const PROJECT_CHANGED_EVENT = "hmi:project-changed";

export function useProjectWatcher(
  onChange: (fingerprint: string | null) => void | Promise<unknown>,
  intervalMs = 3_000,
  onRitorno?: () => void,
) {
  // In una ref, non nello stato: cambiarlo non deve ri-renderizzare nulla.
  const lastFp = useRef<string | null | undefined>(undefined);
  // Così il timer non va ricreato quando il chiamante passa una closure nuova.
  const cb = useRef(onChange);
  cb.current = onChange;
  const ritorno = useRef(onRitorno);
  ritorno.current = onRitorno;
  /** Vero dopo un giro in cui il runtime non ha risposto. */
  const irraggiungibile = useRef(false);
  // Generazione della baseline: un tick partito **prima** di un nostro cambio e
  // finito dopo vedrebbe l'impronta vecchia, la fisserebbe come baseline e al
  // tick successivo scambierebbe il nostro salvataggio per un cambio esterno.
  const generazione = useRef(0);

  useEffect(() => {
    if (intervalMs <= 0) return;
    let alive = true;

    const tick = async () => {
      const gen = generazione.current;
      let fp: string | null;
      try {
        fp = (await api.getProjectFingerprint()).sha256 ?? null;
      } catch (e) {
        // Non autenticati (login da fare, o password da cambiare): **non è un
        // fatto sul progetto**, è che non si può ancora guardarlo. Se la baseline
        // diventasse `null` qui, il primo tick dopo il login vedrebbe comparire
        // un'impronta e la scambierebbe per un deploy esterno — l'avviso «il
        // progetto sul runtime è cambiato» compariva dopo **ogni** accesso a un
        // runtime con utenti (visto nelle schermate del manuale, 20-09-2026). Si
        // lascia la baseline com'è: se non c'era ancora resta «da fissare», e il
        // primo tick autenticato la fissa in silenzio.
        //
        // **Mai azzerarla quando c'è già** (18-10-2026, TC620). Un deploy che
        // porta gli utenti del progetto fa morire la sessione del kiosk: un solo
        // 401, poi il client prosegue anonimo. Azzerando qui, il tick anonimo
        // successivo leggeva l'impronta **nuova** e la prendeva per baseline in
        // silenzio: lo schermo restava sul progetto vecchio, con il deploy
        // «completato» nell'IDE.
        // A panel that waits for a pairing has no project (26-11-2026): after
        // «Delete project on the runtime» it answers 401 `abbinamento_richiesto`
        // to everything. That is a fact about the project: the screen must
        // leave the old synoptic, whose values no longer move.
        if (e instanceof PairingRequiredError) {
          fp = null;
        } else if (e instanceof AuthError || e instanceof PasswordChangeRequiredError) {
          return;
        } else if (e instanceof RuntimeUnavailableError || e instanceof PanelOfflineError) {
          // Runtime in riavvio o rete giù: non è un fatto sul progetto. La
          // baseline resta quella di prima (10-11-2026, vedi sopra). The same
          // for a panel out of the cloud tunnel (21-12-2026): the remote
          // screen keeps its page and waits.
          irraggiungibile.current = true;
          return;
        } else {
          // Nessun progetto attivo (503) o un errore del runtime: si normalizza
          // a null, così anche "progetto chiuso" è un cambio.
          fp = null;
        }
      }
      if (!alive || gen !== generazione.current) return;
      if (irraggiungibile.current) {
        irraggiungibile.current = false;
        ritorno.current?.();
      }
      if (lastFp.current === undefined) {
        lastFp.current = fp;          // baseline, nessuna notifica
        return;
      }
      if (fp !== lastFp.current) {
        const prima = lastFp.current;
        lastFp.current = fp;
        const esito = cb.current(fp);
        if (esito && typeof (esito as Promise<unknown>).catch === "function") {
          // Il ricarico non è riuscito: il cambio non si dà per visto, e il
          // giro dopo lo richiama — a meno che nel frattempo non sia cambiato
          // altro (un nostro cambio di progetto, un'impronta ancora diversa).
          (esito as Promise<unknown>).catch(() => {
            if (alive && gen === generazione.current && lastFp.current === fp) lastFp.current = prima;
          });
        }
      }
    };

    // Cambio di progetto voluto da noi: si riparte dalla baseline invece di
    // segnalarlo. `undefined` fa si' che il prossimo tick la rifissi in
    // silenzio, esattamente come al montaggio.
    //
    // La finestra scoperta e' il periodo di polling (3 s): un deploy esterno
    // che cadesse fra il nostro cambio e il tick successivo verrebbe assorbito
    // nella nuova baseline. E' un caso molto piu' raro del falso positivo che
    // questo ripara, e la finestra e' un settimo di quella (20 s) che la
    // guardia dei salvataggi in App.tsx accetta gia' per la stessa ragione.
    const riparti = () => { generazione.current += 1; lastFp.current = undefined; };
    window.addEventListener("hmi:project-switched", riparti);
    // The panel said «project changed» on the tag socket (`ws/tagStream.ts`,
    // 13-12-2026): a hot deploy keeps the socket open, so the check goes now
    // instead of at the next turn.
    const subito = () => { void tick(); };
    window.addEventListener(PROJECT_CHANGED_EVENT, subito);

    void tick();
    const id = setInterval(tick, intervalMs);
    return () => {
      alive = false;
      clearInterval(id);
      window.removeEventListener("hmi:project-switched", riparti);
      window.removeEventListener(PROJECT_CHANGED_EVENT, subito);
    };
  }, [intervalMs]);
}
