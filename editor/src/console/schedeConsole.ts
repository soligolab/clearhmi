/** The sections of the platform console, in groups (07-12-2026).
 *
 *  Eight sections in one flat list mixed three different jobs: who uses SWS
 *  (companies, people, brands), the machines (resources, panels, this
 *  installation) and the services (mail, AI prices). The groups name them.
 *  A pure module, so the rules can be tested without a screen. */

export type SchedaConsole =
  | "risorse" | "aziende" | "marchi" | "persone" | "posta" | "pannelli" | "prezzi-ia" | "installazione";

/** `gruppo` is the key of `console.gruppi.<gruppo>`; the first group has no
 *  title, because «Resources» is the page the console opens on. */
export const GRUPPI: readonly { gruppo: string | null; schede: readonly SchedaConsole[] }[] = [
  { gruppo: null, schede: ["risorse"] },
  { gruppo: "organizzazione", schede: ["aziende", "persone", "marchi"] },
  { gruppo: "infrastruttura", schede: ["pannelli", "installazione"] },
  { gruppo: "servizi", schede: ["posta", "prezzi-ia"] },
];

/** The sections that belong to no company: only the platform keeps them. For
 *  the others they do not show, instead of showing and answering 403. */
export const SOLO_PIATTAFORMA: readonly SchedaConsole[] = ["posta", "pannelli", "prezzi-ia", "installazione"];

/** What this person can see: the panels and the AI prices exist only on the
 *  gateway (11-10-2026, 17-11-2026). */
export function schedeVisibiliConsole(piattaforma: boolean, gateway: boolean): SchedaConsole[] {
  return GRUPPI.flatMap((g) => g.schede).filter((s) =>
    (piattaforma || !SOLO_PIATTAFORMA.includes(s)) &&
    (gateway || (s !== "pannelli" && s !== "prezzi-ia")));
}

/** The groups with only the visible sections; a group left empty goes away. */
export function gruppiVisibili(visibili: readonly SchedaConsole[]) {
  return GRUPPI
    .map((g) => ({ gruppo: g.gruppo, schede: g.schede.filter((s) => visibili.includes(s)) }))
    .filter((g) => g.schede.length > 0);
}

/** The section named by an address (`/index-console.html#persone`), or `null`
 *  if the hash names nothing, or something this person cannot see. */
export function schedaDaHash(hash: string, visibili: readonly SchedaConsole[]): SchedaConsole | null {
  const nome = hash.replace(/^#/, "");
  return (visibili as readonly string[]).includes(nome) ? (nome as SchedaConsole) : null;
}
