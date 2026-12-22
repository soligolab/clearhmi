// The draft of the variables and of the types, shared by the views that edit
// them (phase 4 of docs/plans/2026-12-05-valori-live-dei-dispositivi.md).
//
// Until 09-12-2026 the Tags tab and the Types tab kept their drafts in local
// component state. The device card of a Modbus bus now edits the same tags and
// type members, so the draft moved to the store: the views read and write the
// same rows, and the Save writes them also when the Tags tab never opened.
//
// This module holds the parts that are not store state: the shape of a draft,
// the conflict test, and the mark of the rows that come from the disk.

import type { TagDef } from "@/types";

/** A draft of a list of the project. `base` is the project array the draft
 *  started from: when the project moves under it, the views ask before they
 *  overwrite (`draftConflict`). */
export interface ListDraft<T> {
  rows: T[];
  base: T[];
}

/** True when the project changed under the draft and the change is real.
 *  A new array with the same content (the IDE reads the project twice at
 *  load) is not a conflict. */
export function draftConflict<T>(draft: ListDraft<T> | null, current: T[] | undefined): boolean {
  if (!draft || current === undefined || current === draft.base) return false;
  return JSON.stringify(current) !== JSON.stringify(draft.base);
}

// The rows that come from the disk. The id of these rows does not change in
// the id field: a new id there broke the references (defect 18 of
// sws-validator, 03-12-2026). ✎ «Rename everywhere» changes it. A row is the
// same object as in the project, or a copy that `patchRow` made of one. The
// check is on the object and not on the id: a new row that gets the id of a
// saved tag, letter by letter, stays writable.
const copiesOfSaved = new WeakSet<TagDef>();

function inSaved(tag: TagDef, saved: ReadonlySet<TagDef> | readonly TagDef[]): boolean {
  return saved instanceof Set ? saved.has(tag) : (saved as readonly TagDef[]).includes(tag);
}

/** True when the row is a saved tag, or a copy of one made by `patchRow`. */
export function isFromDisk(tag: TagDef, saved: ReadonlySet<TagDef> | readonly TagDef[]): boolean {
  return inSaved(tag, saved) || copiesOfSaved.has(tag);
}

/** The row with the patch applied. A copy of a saved row stays a saved row. */
export function patchRow(row: TagDef, patch: Partial<TagDef>, saved: ReadonlySet<TagDef> | readonly TagDef[]): TagDef {
  const next = { ...row, ...patch };
  if (isFromDisk(row, saved)) copiesOfSaved.add(next);
  return next;
}
