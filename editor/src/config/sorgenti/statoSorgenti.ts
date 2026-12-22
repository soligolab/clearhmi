/** Lo stato delle sorgenti e dei loro dispositivi, per i pallini dell'albero
 *  della Configurazione e delle card (04-10-2026).
 *
 *  Con un dispositivo connesso lo stato è **il suo**: l'albero dei tag mostra i
 *  valori del pannello, e al collaudo del 04-10-2026 i pallini erano invece
 *  quelli del runtime dell'IDE sul PC (bus rosso: «/dev/ttyCOM2 non esiste»)
 *  sopra variabili che si aggiornavano. Un runtime del pannello che non ha la
 *  rotta (anteriore alla rc.23) dà pallini grigi, non quelli del PC.
 *
 *  Un solo polling di `GET /api/sources/stato` (ogni 5 s) finché almeno un
 *  componente lo guarda: l'albero e la card aperta non ne fanno due. È lo
 *  stato del runtime con cui l'IDE parla. Una sorgente assente dalla risposta
 *  non è avviata (ferma, disarmata, o mai salvata): «non attiva».
 */
import { useSyncExternalStore } from "react";
import { api } from "@/api/client";
import { useAppStore } from "@/store";
import type { StatoCollegamento, StatoSorgente } from "@/types";

const INTERVALLO_MS = 5000;

let istantanea: Record<string, StatoSorgente> = {};
const ascoltatori = new Set<() => void>();
let timer: ReturnType<typeof setInterval> | null = null;

async function leggi() {
  try {
    istantanea = useAppStore.getState().remoteConnected ? await api.remoteStatoSorgenti() : await api.statoSorgenti();
  } catch {
    // Nessun progetto aperto, o un runtime di prima che non ha l'endpoint:
    // niente pallini, nessun errore a schermo.
    istantanea = {};
  }
  ascoltatori.forEach((f) => f());
}

function iscrivi(f: () => void): () => void {
  ascoltatori.add(f);
  if (timer === null) {
    void leggi();
    timer = setInterval(() => void leggi(), INTERVALLO_MS);
  }
  return () => {
    ascoltatori.delete(f);
    if (ascoltatori.size === 0 && timer !== null) {
      clearInterval(timer);
      timer = null;
    }
  };
}

export function useStatoSorgenti(): Record<string, StatoSorgente> {
  return useSyncExternalStore(iscrivi, () => istantanea, () => istantanea);
}

/** Il colore di un pallino: risponde (con o senza errori parziali), non
 *  risponde, non attivo, e in messa in servizio (17-12-2026): il bus seriale ha
 *  prestato la porta alla messa in servizio di un modulo e non legge niente.
 *
 *  `riposo` (18-12-2026, piano
 *  `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`, fase P7): la
 *  sorgente è nella sua assenza prevista e il dispositivo tace, come deve. Il
 *  grigio è quello di «non attivo», quindi il testo e il simbolo (una luna,
 *  `SimboloStato`) sono diversi: non si confondono. */
export type ColoreStato = "ok" | "parziale" | "errore" | "spento" | "messaInServizio" | "riposo";

export function coloreStato(s: StatoCollegamento | undefined): ColoreStato {
  if (!s || s.stato === "mai_connesso") return "spento";
  if (s.stato === "non_risponde") return "errore";
  if (s.stato === "in_messa_in_servizio") return "messaInServizio";
  if (s.stato === "expected_absence") return "riposo";
  return s.errore ? "parziale" : "ok";
}

export const COLORI_STATO: Record<ColoreStato, string> = {
  ok: "var(--brand-success, #22c55e)",
  parziale: "var(--brand-warning, #f59e0b)",
  errore: "var(--brand-danger, #ef4444)",
  spento: "var(--brand-text-subtle, #64748b)",
  messaInServizio: "var(--brand-info, #0ea5e9)",
  riposo: "var(--brand-text-subtle, #64748b)",
};

/** Twin of `hmi_core::stato_sorgenti::ERRORE_RIPOSO`: the reason the runtime
 *  writes at rest for the IDEs that do not know the state. */
export const ERRORE_RIPOSO = "assenza prevista";

/** Il motivo da mostrare accanto al testo dello stato. In messa in servizio e
 *  a riposo il runtime lo scrive per gli IDE di prima, che non conoscono lo
 *  stato: qui il testo tradotto basta. A riposo resta un motivo scritto
 *  dall'IDE (i dispositivi a riposo di un bus che risponde). */
export function motivoStato(s: StatoCollegamento | undefined): string | undefined {
  if (s?.stato === "in_messa_in_servizio") return undefined;
  if (s?.stato === "expected_absence" && s.errore === ERRORE_RIPOSO) return undefined;
  return s?.errore;
}

/** Lo stato di un dispositivo dentro lo stato del suo bus: l'unità Modbus o
 *  l'id di un dispositivo MQTT (08-11-2026). */
export function statoDispositivo(s: StatoSorgente | undefined, dispositivo: number | string): StatoCollegamento | undefined {
  return s?.dispositivi?.[String(dispositivo)];
}

/** Lo stato di una sorgente contando i suoi dispositivi (08-11-2026): il bus
 *  risponde ma un dispositivo no → «risponde, con errori», col nome di chi
 *  manca nel motivo. Prima una presa staccata dentro una sorgente di trenta
 *  dispositivi lasciava il pallino verde.
 *
 *  A riposo (18-12-2026) un gateway vivo (la chiavetta Solarman) risponde
 *  anche quando l'inverter dorme: il bus è `ok` e il dispositivo
 *  `expected_absence`. La sorgente allora è «a riposo», non verde. Se tace solo
 *  una parte dei dispositivi, i loro nomi vanno nel motivo. */
export function statoComplessivo(s: StatoSorgente | undefined): StatoCollegamento | undefined {
  if (!s || s.stato !== "ok" || s.errore) return s;
  const dispositivi = Object.entries(s.dispositivi ?? {});
  const muti = dispositivi.filter(([, d]) => d.stato === "non_risponde").map(([id]) => id);
  if (muti.length) return { ...s, errore: muti.join(", ") };
  const aRiposo = dispositivi.filter(([, d]) => d.stato === "expected_absence");
  if (!aRiposo.length) return s;
  const da = Math.max(s.da_ms, ...aRiposo.map(([, d]) => d.da_ms));
  const tutti = aRiposo.length === dispositivi.length;
  return { stato: "expected_absence", errore: tutti ? ERRORE_RIPOSO : aRiposo.map(([id]) => id).join(", "), da_ms: da };
}
