import { useEffect, useRef, useState } from "react";
import { useDatiInRitardo } from "@/ws/coalescenza";
import { riprovaFlussoTag } from "@/ws/tagStream";
import { riprovaFlussoAllarmi } from "@/ws/alarmStream";

/**
 * The connection state the operator sees (phase 2c, board «Specifiche
 * dell'operatore», section 5). It reads the stale measure that the viewer
 * already has (`useDatiInRitardo`, 5 s), so the chip, the yellow band and the
 * grey objects never disagree:
 *
 * - no delay: «In linea»;
 * - 5 to 9 s without data: «Ricollego…», the values stay;
 * - 10 s or more: «Non collegato», the banner, the stage goes grey, the
 *   values show «—» and the commands are off.
 */
export type ConnectionState = "online" | "reconnecting" | "offline";

/** Seconds without data after which the operator is «Non collegato». */
export const OFFLINE_AFTER_S = 10;

/** How long the green «Di nuovo in linea» banner stays. */
export const BACK_ONLINE_MS = 3_000;

export function connectionStateOf(delayS: number | null): ConnectionState {
  if (delayS === null) return "online";
  return delayS >= OFFLINE_AFTER_S ? "offline" : "reconnecting";
}

export interface Connection {
  state: ConnectionState;
  /** The time of the last data, while the data is late; else `null`. */
  lastDataMs: number | null;
  /** Set for 3 s after the connection comes back from «offline». */
  backOnlineMs: number | null;
}

export function useConnection(): Connection {
  const delayS = useDatiInRitardo();
  const state = connectionStateOf(delayS);
  // The time of the last data is fixed at the first late second: the next
  // seconds must not move it forward.
  const lastData = useRef<number | null>(null);
  if (delayS === null) lastData.current = null;
  else if (lastData.current === null) lastData.current = Date.now() - delayS * 1000;

  const [backOnlineMs, setBackOnlineMs] = useState<number | null>(null);
  const previous = useRef<ConnectionState>(state);
  useEffect(() => {
    const was = previous.current;
    previous.current = state;
    if (was === "offline" && state === "online") {
      setBackOnlineMs(Date.now());
      const id = window.setTimeout(() => setBackOnlineMs(null), BACK_ONLINE_MS);
      return () => window.clearTimeout(id);
    }
    if (state !== "online") setBackOnlineMs(null);
  }, [state]);

  return { state, lastDataMs: lastData.current, backOnlineMs };
}

/** «Riprova ora»: the two streams try again now, and the alarms are read
 *  again from the runtime. */
export function retryNow(): void {
  riprovaFlussoTag();
  riprovaFlussoAllarmi();
}

/** HH:MM in the local time of the browser. */
export function clock(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}
