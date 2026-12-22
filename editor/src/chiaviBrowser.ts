// The browser keys before 2.29 (step B4 of the rename, plan
// docs/plans/2026-12-20-rinomina-clearhmi.md): `sws.*` and `sws:*` become
// `hmi.*` and `hmi:*`. Each entry point imports this module first, so the copy
// is done before any module reads a key. A key with the new name wins: the old
// value is copied only when the new key is not there. The old keys stay, so a
// return to a 2.28 IDE in the same browser still finds them. Step B5 (2.31)
// removes this module.

const OLD_PREFIXES: ReadonlyArray<readonly [string, string]> = [
  ["sws.", "hmi."],
  ["sws:", "hmi:"],
];

/** The new name of an old key, or null if the key is not an old one. */
export function newKeyName(key: string): string | null {
  for (const [old, now] of OLD_PREFIXES) {
    if (key.startsWith(old)) return now + key.slice(old.length);
  }
  return null;
}

/** Copy each old key into its new name, when the new one is missing. Returns
 *  the number of keys copied. */
export function adoptOldKeys(storage: Storage): number {
  const old: string[] = [];
  for (let i = 0; i < storage.length; i++) {
    const k = storage.key(i);
    if (k !== null && newKeyName(k) !== null) old.push(k);
  }
  let copied = 0;
  for (const k of old) {
    const now = newKeyName(k)!;
    if (storage.getItem(now) !== null) continue;
    const v = storage.getItem(k);
    if (v === null) continue;
    storage.setItem(now, v);
    copied++;
  }
  return copied;
}

function adoptEverywhere(): void {
  for (const s of [globalThis.localStorage, globalThis.sessionStorage]) {
    try {
      if (s) adoptOldKeys(s);
    } catch {
      /* storage not available (private mode, tests): nothing to copy */
    }
  }
}

adoptEverywhere();
