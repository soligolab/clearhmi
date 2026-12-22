import { describe, it, expect } from "vitest";
import { addressAfterRename, INDIRIZZO_LOGIN_CLOUD, percorsoFinestra, prefissoGateway, prefissoSchermo, progettoDalPercorso } from "@/api/prefisso";
import { pannelloDelTunnel } from "@/components/ViewerLink";

describe("INDIRIZZO_LOGIN_CLOUD", () => {
  // Phase D9 (decision 16 of 18-12-2026): «Chiudi progetto» and «Esci» in the
  // cloud go to `/login`; the gateway sends the old `/accedi` there.
  it("is /login, a fixed path of the site and not a project", () => {
    expect(INDIRIZZO_LOGIN_CLOUD).toBe("/login");
    expect(prefissoGateway(INDIRIZZO_LOGIN_CLOUD)).toBe("");
  });
});

describe("prefissoGateway", () => {
  it("riconosce un progetto servito dal gateway", () => {
    expect(prefissoGateway("/p/acme/impianto/")).toBe("/p/acme/impianto");
    expect(prefissoGateway("/p/acme/impianto")).toBe("/p/acme/impianto");
    expect(prefissoGateway("/p/acme/impianto/index-admin.html")).toBe("/p/acme/impianto");
  });

  it("fuori dal gateway non inventa prefissi", () => {
    // La console, il viewer e l'IDE locale: tutti alla radice.
    expect(prefissoGateway("/")).toBe("");
    expect(prefissoGateway("/index-console.html")).toBe("");
    expect(prefissoGateway("/assets/index-abc123.js")).toBe("");
    // Il prefisso senza progetto non apre niente: lo dice anche il gateway.
    expect(prefissoGateway("/p/acme")).toBe("");
  });

  it("dice azienda e progetto", () => {
    expect(progettoDalPercorso("/p/acme/impianto/api/x")).toEqual({
      azienda: "acme",
      progetto: "impianto",
    });
    expect(progettoDalPercorso("/")).toBeNull();
  });

  it("decodifica i nomi con caratteri da URL", () => {
    expect(progettoDalPercorso("/p/acme/linea%20uno/")).toEqual({
      azienda: "acme",
      progetto: "linea uno",
    });
  });
});

/** Lo schermo di un pannello aperto dal cloud (29-10-2026). */
describe("prefissoSchermo", () => {
  it("riconosce lo schermo di un pannello", () => {
    // Il percorso pubblico dalla fase D8 (decisione 15 del 18-12-2026).
    expect(prefissoSchermo("/screen/tc620-magazzino/")).toBe("/screen/tc620-magazzino");
    expect(prefissoSchermo("/screen/tc620-magazzino")).toBe("/screen/tc620-magazzino");
    expect(prefissoSchermo("/screen/tc620-magazzino/assets/main.js")).toBe("/screen/tc620-magazzino");
    // Quello di prima: un gateway vecchio, o un pannello con la pagina vecchia.
    expect(prefissoSchermo("/schermo/tc620-magazzino/")).toBe("/schermo/tc620-magazzino");
    expect(prefissoSchermo("/schermo/tc620-magazzino")).toBe("/schermo/tc620-magazzino");
    expect(prefissoSchermo("/schermo/tc620-magazzino/assets/main.js")).toBe("/schermo/tc620-magazzino");
  });

  it("non si confonde col gateway né con la radice", () => {
    expect(prefissoSchermo("/")).toBe("");
    expect(prefissoSchermo("/p/acme/impianto/")).toBe("");
    expect(prefissoSchermo("/schermo/")).toBe("");
    expect(prefissoSchermo("/screen/")).toBe("");
    expect(prefissoSchermo("/screens/x/")).toBe("");
    expect(prefissoSchermo("/open/tc620")).toBe("");
    expect(prefissoSchermo("/schermi/x/")).toBe("");
    // Il viewer servito dal pannello in rete locale non ha prefisso.
    expect(prefissoGateway("/schermo/tc620-magazzino/")).toBe("");
    expect(prefissoGateway("/screen/tc620-magazzino/")).toBe("");
  });
});

describe("pannelloDelTunnel", () => {
  const origine = "https://sws.soligo.net";
  it("riconosce un pannello raggiunto attraverso questo stesso sito", () => {
    expect(pannelloDelTunnel("https://sws.soligo.net/dev/tc620-magazzino", origine)).toBe("tc620-magazzino");
    expect(pannelloDelTunnel("https://sws.soligo.net/dev/tc620-magazzino/", origine)).toBe("tc620-magazzino");
  });

  it("un runtime con la sua porta non è uno schermo remoto", () => {
    expect(pannelloDelTunnel("https://10.0.1.50:7444", origine)).toBeNull();
    expect(pannelloDelTunnel("https://altro.example/dev/x", origine)).toBeNull();
    expect(pannelloDelTunnel("https://sws.soligo.net/dev/x/api", origine)).toBeNull();
    expect(pannelloDelTunnel(null, origine)).toBeNull();
    expect(pannelloDelTunnel("non un indirizzo", origine)).toBeNull();
  });
});

// Collaudo della 2.25.0: nel cloud la chat e il registro staccati si aprivano
// alla radice, cioè sul gateway, invece che sul progetto.
describe("percorsoFinestra", () => {
  it("nel cloud la finestra resta nel progetto", () => {
    expect(percorsoFinestra("/index-chat.html#e=abc", "/p/acme/impianto/index-admin.html"))
      .toBe("/p/acme/impianto/index-chat.html#e=abc");
    expect(percorsoFinestra("/index-log.html", "/p/acme/impianto/")).toBe("/p/acme/impianto/index-log.html");
  });
  it("in locale resta alla radice", () => {
    expect(percorsoFinestra("/index-chat.html", "/index-admin.html")).toBe("/index-chat.html");
  });
});

// The rename of the open project in the cloud (collaudo of 2.27.0-dev.3,
// 25-11-2026): the IDE read the project again from the old address, which the
// gateway had already closed, and showed a red error and an empty project.
describe("addressAfterRename", () => {
  it("in the cloud: the new address, same company, with the open tab", () => {
    expect(addressAfterRename("PLX800_Verticale", "/p/-/PLX800/", "#config/runtime"))
      .toBe("/p/-/PLX800_Verticale/#config/runtime");
    expect(addressAfterRename("Casa due", "/p/pixsys/Casa/")).toBe("/p/pixsys/Casa%20due/");
  });

  it("outside the cloud: null, the IDE reads the project again where it is", () => {
    expect(addressAfterRename("Nuovo", "/")).toBeNull();
    expect(addressAfterRename("Nuovo", "/schermo/tc620-magazzino/")).toBeNull();
  });
});
