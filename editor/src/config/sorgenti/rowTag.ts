// The variable behind a row of a Modbus device, and where a change of its
// properties goes (phase 4 of docs/plans/2026-12-05-valori-live-dei-dispositivi.md,
// 09-12-2026).
//
// The maintainer: «I pulsanti che voglio servono ad editare il tag
// direttamente nella vista dei dati modbus». A row names a variable in one of
// five ways, and each has its draft:
//
// | the row names                     | properties go to          | history goes to          |
// |-----------------------------------|---------------------------|--------------------------|
// | a variable of the project         | the draft of the tags     | the same                 |
// | a variable waiting (`tagInAttesa`)| the waiting variable      | the same                 |
// | a name declared nowhere           | a new waiting variable    | the same                 |
// | a leaf of a variable              | the member, in its type   | `member_history` of the  |
// | a leaf of a catalogue import      | (new type: the import)    | instance (as the Tags    |
// |                                   |                           | tab does)                |
//
// The Save writes all these drafts already: nothing new to write there.

import type { CatalogImport } from "@/config/sorgenti/daCatalogo";
import type { MetaFields } from "@/tag/TagMetaPanel";
import { leafHistory, relativePath, setLeafHistory } from "@/tag/memberHistory";
import { patchRow, type ListDraft } from "@/tag/tagsDraft";
import { normalizzaTipo } from "@/tag/tipiScalari";
import { radiceDi } from "@/tagCatalog";
import type { Membro, ProjectInfo, TagDataType, TagDef, TypeDef } from "@/types";
import type { PreviewShape } from "@/config/sorgenti/previewValue";

/** The drafts a row reads and writes: the store fields of the same names. */
export interface RowDrafts {
  project: ProjectInfo | null;
  tagsDraft: ListDraft<TagDef> | null;
  typesDraft: ListDraft<TypeDef> | null;
  tagInAttesa: readonly TagDef[];
  catalogImports: readonly CatalogImport[];
}

export type RowTag =
  /** An empty name, or a path under a variable that no member answers. */
  | { kind: "none" }
  /** A flat variable. `home`: in the tags draft, waiting, or declared nowhere
   *  (`new`: the first change makes it a waiting variable). `saved`: the
   *  variable on disk, `null` when it is not there yet. */
  | { kind: "tag"; home: "tags" | "pending" | "new"; tag: TagDef; saved: TagDef | null }
  /** A leaf of an instance. */
  | {
      kind: "leaf";
      instance: TagDef;
      instanceHome: "tags" | "pending" | "import";
      /** The index in `catalogImports`, for a leaf of an import. */
      importIdx?: number;
      /** The path from the instance: `inputs.ai1`. */
      rel: string;
      member: Membro;
      typeId: string;
      /** The type is new in the import, or it is a type of the project. */
      typeHome: "types" | "import";
      /** The member on disk, `null` when the leaf is not saved yet. */
      savedMember: Membro | null;
      /** The variables of the project with this type: a change is for all. */
      instances: number;
    };

/** A change from a row: the ⚙ fields, the description, the history, the λ. */
export type RowPatch = Partial<MetaFields> & { description?: string; history?: boolean; expression?: string };

/** The drafts after a change: put them in the store with the actions of the
 *  same names (`putTagsDraft`, `putTypesDraft`, `aggiungiTagInAttesa`,
 *  `addCatalogImport`). */
export interface DraftChanges {
  tags?: TagDef[];
  types?: TypeDef[];
  pending?: TagDef;
  catalogImport?: CatalogImport;
}

/** The member at `rel` under a variable of type `typeRef`: the walk through
 *  the types, one name a level. Array indexes (`[1]`) do not change the
 *  member. `null` when a name is missing or the path stops on a structure. */
export function memberAt(typeRef: string | undefined, rel: string, types: readonly TypeDef[]): { member: Membro; typeId: string } | null {
  const names = rel.split(".").map((s) => s.replace(/\[[^\]]*\]/g, "")).filter(Boolean);
  let typeId = typeRef;
  for (let k = 0; k < names.length; k++) {
    const td = typeId ? types.find((t) => t.id === typeId) : undefined;
    const m = td?.members.find((x) => x.name === names[k]);
    if (!td || !m) return null;
    if (k === names.length - 1) return m.type_ref ? null : { member: m, typeId: td.id };
    typeId = m.type_ref;
  }
  return null;
}

function tagsOf(d: RowDrafts): TagDef[] {
  return d.tagsDraft?.rows ?? d.project?.tags ?? [];
}

function typesOf(d: RowDrafts): TypeDef[] {
  return d.typesDraft?.rows ?? d.project?.types ?? [];
}

const startsUnder = (path: string, root: string) => path.startsWith(`${root}.`) || path.startsWith(`${root}[`);

/** The variable behind the row `path`. `suggested`: the type a new variable
 *  gets, the one the «＋» of the row proposes (`tipoSuggeritoModbus`). */
export function resolveRowTag(path: string, d: RowDrafts, suggested: TagDataType): RowTag {
  const id = path.trim();
  if (!id) return { kind: "none" };
  const tags = tagsOf(d);
  const types = typesOf(d);
  const onDisk = d.project?.tags ?? [];
  const savedTag = (x: string) => onDisk.find((t) => t.id === x) ?? null;

  const flat = tags.find((t) => t.id === id);
  if (flat) return { kind: "tag", home: "tags", tag: flat, saved: savedTag(id) };
  const waiting = d.tagInAttesa.find((t) => t.id === id);
  if (waiting) return { kind: "tag", home: "pending", tag: waiting, saved: null };

  const count = (typeId: string) => tags.filter((t) => t.type_ref === typeId).length;

  // The root of a catalogue import is born at the Save, with its type: not
  // a variable to make here.
  if (d.catalogImports.some((i) => i.tag.id === id)) return { kind: "none" };
  // A leaf of a catalogue import: the new types of the import first.
  const importIdx = d.catalogImports.findIndex((i) => startsUnder(id, i.tag.id));
  if (importIdx >= 0) {
    const imp = d.catalogImports[importIdx];
    const reused = imp.riusaVariabile ? tags.find((t) => t.id === imp.tag.id) : undefined;
    const instance = reused ?? imp.tag;
    const rel = relativePath(instance.id, id);
    const at = memberAt(instance.type_ref, rel, [...imp.tipiNuovi, ...types]);
    if (!at) return { kind: "none" };
    const typeHome = imp.tipiNuovi.some((t) => t.id === at.typeId) ? "import" : "types";
    const savedMember = reused && savedTag(reused.id) ? memberAt(reused.type_ref, rel, d.project?.types ?? [])?.member ?? null : null;
    return {
      kind: "leaf", instance, instanceHome: reused ? "tags" : "import", importIdx, rel,
      member: at.member, typeId: at.typeId, typeHome, savedMember, instances: count(at.typeId),
    };
  }

  // A leaf of a variable of the project, or of a waiting variable.
  const ids = [...tags.map((t) => t.id), ...d.tagInAttesa.map((t) => t.id)];
  const root = radiceDi(id, ids);
  if (root) {
    const inTags = tags.find((t) => t.id === root);
    const instance = inTags ?? d.tagInAttesa.find((t) => t.id === root)!;
    const rel = relativePath(root, id);
    const at = memberAt(instance.type_ref, rel, types);
    if (!at) return { kind: "none" };
    const saved = inTags ? savedTag(root) : null;
    const savedMember = saved ? memberAt(saved.type_ref, rel, d.project?.types ?? [])?.member ?? null : null;
    return {
      kind: "leaf", instance, instanceHome: inTags ? "tags" : "pending", rel,
      member: at.member, typeId: at.typeId, typeHome: "types", savedMember, instances: count(at.typeId),
    };
  }

  return { kind: "tag", home: "new", tag: { id, description: "", data_type: suggested, history: false }, saved: null };
}

/** The drafts after the change `patch` on the row. A leaf takes no λ: a
 *  member of a type has no expression. */
export function applyRowPatch(row: RowTag, patch: RowPatch, d: RowDrafts): DraftChanges {
  const tags = tagsOf(d);
  const onDisk = d.project?.tags ?? [];
  if (row.kind === "none") return {};
  if (row.kind === "tag") {
    if (row.home === "tags") {
      return { tags: tags.map((t) => (t.id === row.tag.id ? patchRow(t, patch as Partial<TagDef>, onDisk) : t)) };
    }
    return { pending: { ...row.tag, ...(patch as Partial<TagDef>) } };
  }

  const changes: DraftChanges = {};
  const { history, expression: _expression, ...memberPatch } = patch;
  const imp = row.importIdx !== undefined ? d.catalogImports[row.importIdx] : undefined;
  if (Object.keys(memberPatch).length > 0) {
    const patchType = (t: TypeDef): TypeDef => (t.id !== row.typeId ? t : {
      ...t,
      members: t.members.map((m) => (m.name === row.member.name ? { ...m, ...(memberPatch as Partial<Membro>) } : m)),
    });
    if (row.typeHome === "import" && imp) changes.catalogImport = { ...imp, tipiNuovi: imp.tipiNuovi.map(patchType) };
    else changes.types = typesOf(d).map(patchType);
  }
  if (history !== undefined) {
    const member_history = setLeafHistory(row.instance, row.rel, history, row.member);
    if (row.instanceHome === "tags") {
      changes.tags = tags.map((t) => (t.id === row.instance.id ? patchRow(t, { member_history }, onDisk) : t));
    } else if (row.instanceHome === "pending") {
      changes.pending = { ...row.instance, member_history };
    } else if (imp) {
      changes.catalogImport = { ...(changes.catalogImport ?? imp), tag: { ...imp.tag, member_history } };
    }
  }
  return changes;
}

/** What the row shows now: the properties of the draft. */
export function rowShape(row: RowTag): (PreviewShape & MetaFields & { description: string; history: boolean }) | null {
  if (row.kind === "none") return null;
  if (row.kind === "tag") {
    return { ...row.tag, description: row.tag.description ?? "", history: !!row.tag.history };
  }
  return {
    ...row.member,
    description: row.member.description ?? "",
    history: leafHistory(row.instance, row.rel, row.member),
  };
}

/** True when the draft changes what the runtime does with the value (the
 *  raw→eng scaling or the type): the tag on the panel still has the old
 *  ones, so the «Value» column shows the preview, not the tag. */
export function changesTheValue(row: RowTag): boolean {
  if (row.kind === "none") return false;
  const now: PreviewShape = row.kind === "tag" ? row.tag : row.member;
  const saved: PreviewShape | null = row.kind === "tag" ? row.saved : row.savedMember;
  if (!saved) return true;
  return now.raw_min !== saved.raw_min || now.raw_max !== saved.raw_max
    || now.eng_min !== saved.eng_min || now.eng_max !== saved.eng_max
    || normalizzaTipo(now.data_type) !== normalizzaTipo(saved.data_type);
}
