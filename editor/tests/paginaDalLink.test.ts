// The page of a link, `#pagina=<id>` (phase L3 of the remote link, 18-12-2026,
// plan `2026-12-17-link-remoto-al-sinottico`).
import { beforeEach, describe, expect, it } from "vitest";
import {
  _azzeraLink,
  frammentoDelLink,
  paginaDelLink,
  pannelloDelLink,
  scegliPaginaDelLink,
  valoreDelLink,
  vinceIlLink,
} from "../src/viewer/paginaDalLink";

const pagine = [
  { id: "p-home", name: "Home" },
  { id: "p-caldaia", name: "Caldaia" },
  { id: "Caldaia", name: "Altro" },
];

describe("the page of a link", () => {
  beforeEach(() => _azzeraLink());

  it("reads `pagina=` from the fragment, also among other values", () => {
    expect(valoreDelLink("#pagina=p-caldaia")).toBe("p-caldaia");
    expect(valoreDelLink("pagina=p-caldaia")).toBe("p-caldaia");
    expect(valoreDelLink("#pair=ABC&pagina=Sala%20pompe")).toBe("Sala pompe");
    expect(valoreDelLink("#pagina=%E0")).toBe("%E0");
    expect(valoreDelLink("#pagina=")).toBeNull();
    expect(valoreDelLink("#paginaX=1")).toBeNull();
    expect(valoreDelLink("")).toBeNull();
  });

  it("builds the fragment again: only `#pagina=`", () => {
    expect(frammentoDelLink("#pagina=Sala pompe&x=<script>")).toBe("#pagina=Sala%20pompe");
    expect(frammentoDelLink("#x=1")).toBe("");
  });

  it("knows the panel of `/open/<panel>`", () => {
    expect(pannelloDelLink("/open/tc620-magazzino")).toBe("tc620-magazzino");
    expect(pannelloDelLink("/open/tc620-magazzino/")).toBe("tc620-magazzino");
    expect(pannelloDelLink("/open/")).toBeNull();
    expect(pannelloDelLink("/open/a/b")).toBeNull();
    expect(pannelloDelLink("/opened/x")).toBeNull();
    // The link before phase D8: the gateway sends it to `/open/` with a 308.
    expect(pannelloDelLink("/apri/tc620-magazzino")).toBe("tc620-magazzino");
    expect(pannelloDelLink("/apri/tc620-magazzino/")).toBe("tc620-magazzino");
    expect(pannelloDelLink("/apri/")).toBeNull();
    expect(pannelloDelLink("/apri/a/b")).toBeNull();
    expect(pannelloDelLink("/accedi")).toBeNull();
    expect(pannelloDelLink("/login")).toBeNull();
  });

  it("finds the page by id first, then by raw name", () => {
    expect(paginaDelLink(pagine, "p-caldaia")).toBe("p-caldaia");
    // An id wins over a name with the same text.
    expect(paginaDelLink(pagine, "Caldaia")).toBe("Caldaia");
    expect(paginaDelLink(pagine, "Home")).toBe("p-home");
    expect(paginaDelLink(pagine, "nessuna")).toBeNull();
  });

  it("is used once per page load, and says when the page is missing", () => {
    expect(scegliPaginaDelLink(pagine, "#pagina=nessuna")).toEqual({ mancante: "nessuna" });
    expect(scegliPaginaDelLink(pagine, "#pagina=p-caldaia")).toBeNull();
    _azzeraLink();
    expect(scegliPaginaDelLink(pagine, "")).toBeNull();
    expect(scegliPaginaDelLink(pagine, "#pagina=Home")).toEqual({ id: "p-home" });
  });

  it("wins over the phone pages until the first other page", () => {
    expect(vinceIlLink("p-home")).toBe(false);
    scegliPaginaDelLink(pagine, "#pagina=p-caldaia");
    expect(vinceIlLink("p-caldaia")).toBe(true);
    expect(vinceIlLink("p-caldaia")).toBe(true);
    expect(vinceIlLink("p-home")).toBe(false);
    // After a navigation the link does not come back.
    expect(vinceIlLink("p-caldaia")).toBe(false);
  });
});
