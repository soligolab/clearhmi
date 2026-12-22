import { useEffect, useState } from "react";

/**
 * «Turn» on the phone (collaudo of phase 2c, 10-12-2026): the full screen,
 * locked in landscape, where the page drawn for a panel is nearer to its
 * shape. A web page can lock the orientation only in full screen, and only
 * after a touch of the user: Chrome on Android can, Safari on an iPhone
 * cannot. Where the browser cannot, the button is not there, and the hint
 * «turn the phone» stays.
 */

type LockableOrientation = ScreenOrientation & { lock?: (o: string) => Promise<void>; unlock?: () => void };

function orientation(): LockableOrientation | undefined {
  return typeof screen !== "undefined" ? (screen.orientation as LockableOrientation | undefined) : undefined;
}

export function canTurn(): boolean {
  return typeof document !== "undefined"
    && typeof document.documentElement.requestFullscreen === "function"
    && typeof orientation()?.lock === "function";
}

/** Full screen, then the landscape lock. `false` if the browser refuses: then
 *  the full screen closes too, and nothing changes. */
export async function turnToLandscape(): Promise<boolean> {
  try {
    if (!document.fullscreenElement) await document.documentElement.requestFullscreen({ navigationUI: "hide" });
    await orientation()?.lock?.("landscape");
    return true;
  } catch {
    await backToPortrait();
    return false;
  }
}

/** The lock goes, and the full screen closes: the phone follows its sensor again. */
export async function backToPortrait(): Promise<void> {
  try { orientation()?.unlock?.(); } catch { /* not locked */ }
  try {
    if (document.fullscreenElement) await document.exitFullscreen();
  } catch { /* already out */ }
}

/** True while the viewer is in full screen (the lock lives only there). */
export function useFullscreen(): boolean {
  const [on, setOn] = useState(() => typeof document !== "undefined" && !!document.fullscreenElement);
  useEffect(() => {
    const read = () => setOn(!!document.fullscreenElement);
    document.addEventListener("fullscreenchange", read);
    return () => document.removeEventListener("fullscreenchange", read);
  }, []);
  return on;
}
