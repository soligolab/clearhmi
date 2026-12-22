import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, it, expect, beforeEach, vi } from "vitest";
import i18n from "../src/i18n";

// `LeftPanel` chiede il progetto al montaggio: senza mock la chiamata parte
// verso il nulla e il test aspetterebbe un rifiuto che non cambia nulla di ciò
// che qui si verifica.
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, getProject: vi.fn().mockResolvedValue(null),
    listRecipes: vi.fn().mockResolvedValue([]), listUsers: vi.fn().mockResolvedValue([]),
    catalogoDispositivi: vi.fn().mockResolvedValue({ voci: [{ id: "pixsys/mcm260x-9ad", marca: "Pixsys", modello: "MCM260X-9AD",
      descrizione: { it: "Modulo I/O remoto", en: "Remote I/O module" }, origine: "prodotto" }] }) } };
});

import { LeftPanel, VOCI_SINISTRA } from "../src/editor/LeftPanel";
import { SCHEDE, schedeVisibili } from "../src/config/schede";
import { useAppStore } from "../src/store";
import { eModificato } from "../src/config/fogliaConfig";

/** Il pannello sinistro è **un albero solo** (25-09-2026): niente colonna di
 *  icone, niente blocco fisso. Pagine, immagini di boot, strumenti, oggetti
 *  della pagina, funzioni, tag e i rami di configurazione, ognuno chiudibile
 *  e ricordato. */
const titolo = (k: string) => i18n.t(`editor.${k}`);

function monta() {
  return render(<LeftPanel />);
}

/** The panel on its «Configuration» view (phase 2c, 10-12-2026): the switch
 *  «Pages | Configuration» shows one of the two trees. */
function montaConfig() {
  const r = render(<LeftPanel />);
  const v = screen.queryByTestId("vista-config");
  if (v) fireEvent.click(v);
  return r;
}

describe("pannello sinistro — un albero solo", () => {
  beforeEach(() => {
    try { localStorage.clear(); } catch { /* jsdom senza storage */ }
    useAppStore.setState({ authRole: "Admin", appMode: "edit", configTab: "tags", configFocus: null, elenchiConfig: {}, pendingSections: {}, repoDisponibile: false });
  });

  it("non c'è più la colonna di icone: in cima la scelta «Pagine | Configurazione»", () => {
    monta();
    // Phase 2c (10-12-2026): the same panel, two views, as two tabs.
    expect(screen.queryAllByRole("tab")).toHaveLength(2);
    expect(screen.getByTestId("vista-pagine").getAttribute("aria-selected")).toBe("true");
  });

  it("la vista Pagine ha pagine, boot e strumenti; la vista Configurazione i rami", () => {
    monta();
    const albero = screen.getByTestId("albero-pannello");
    for (const testo of [titolo("sectionPages"), i18n.t("leftPanel.bootPagesHeading"), i18n.t("leftPanel.strumenti")]) {
      expect(albero.textContent).toContain(testo);
    }
    expect(screen.getByTestId("albero-pagine")).toBeTruthy();
    fireEvent.click(screen.getByTestId("vista-config"));
    for (const testo of [i18n.t("config.rami.progetto"), i18n.t("config.rami.istanza")]) {
      expect(screen.getByTestId("albero-pannello").textContent).toContain(testo);
    }
    expect(screen.queryByTestId("albero-pagine")).toBeNull();
  });

  it("le pagine si chiudono come ogni ramo, e lo ricordano", () => {
    const { unmount } = monta();
    expect(screen.getByText(i18n.t("leftPanel.newPage"))).toBeTruthy();
    fireEvent.click(screen.getByText(titolo("sectionPages")));
    expect(screen.queryByText(i18n.t("leftPanel.newPage"))).toBeNull();
    unmount();
    monta();
    expect(screen.queryByText(i18n.t("leftPanel.newPage"))).toBeNull();
  });

  it("in Configurazione il pannello parte dalla vista Configurazione", () => {
    useAppStore.setState({ appMode: "config" });
    monta();
    expect(screen.getByTestId("vista-config").getAttribute("aria-selected")).toBe("true");
    expect(screen.queryByTestId("albero-pagine")).toBeNull();
    fireEvent.click(screen.getByTestId("vista-pagine"));
    expect(screen.getByTestId("albero-pagine")).toBeTruthy();
    expect(useAppStore.getState().appMode).toBe("config");
  });

  it("uno strumento cliccato in Configurazione riporta all'editor", () => {
    useAppStore.setState({ appMode: "config" });
    monta();
    fireEvent.click(screen.getByTestId("vista-pagine"));
    fireEvent.click(screen.getAllByTestId(/^strumento-/)[0]);
    expect(useAppStore.getState().appMode).toBe("edit");
  });

  it("una foglia porta in Configurazione, sulla sua scheda", () => {
    montaConfig();
    // Era «faceplates», scheda che dal 29-10-2026 non c'è più: i faceplate
    // sono pagine. Poi gli script, che dall'08-11-2026 stanno nella sezione
    // Logica. Le sorgenti sono una foglia con elementi come erano quelle.
    fireEvent.click(screen.getByTestId("foglia-config-protocols"));
    expect(useAppStore.getState().appMode).toBe("config");
    expect(useAppStore.getState().configTab).toBe("protocols");
  });

  it("«Tipi» è una foglia sua", () => {
    montaConfig();
    fireEvent.click(screen.getByTestId("foglia-config-types"));
    expect(useAppStore.getState().configTab).toBe("types");
  });

  /** Il livello in più del 25-09-2026: dentro Istanza, un sotto-ramo «Device»
   *  che tiene insieme Stato, Dispositivi e le schede del runtime. Le foglie
   *  che non stanno in un sotto-ramo (Risorse, Backup) restano dirette e si
   *  disegnano **dopo**. */
  it("le schede del dispositivo stanno in un sotto-ramo, le altre restano dirette", () => {
    montaConfig();
    expect(screen.getByTestId("sottoramo-config-device")).toBeTruthy();
    // Le foglie del sotto-ramo ci sono: Stato, le tre in cui «Runtime» si è
    // diviso il 25-09-2026, e «Aggiornamento» (04-12-2026). «Dispositivi» è
    // dentro «Connessione» dal 04-12-2026.
    for (const id of ["system", "runtime", "update", "install", "container"]) {
      expect(screen.getByTestId(`foglia-config-${id}`)).toBeTruthy();
    }
    // Risorse e Backup non sono in nessun sotto-ramo.
    expect(screen.getByTestId("foglia-config-resources")).toBeTruthy();
    expect(screen.getByTestId("foglia-config-backups")).toBeTruthy();
  });

  it("chiudendo il sotto-ramo le sue foglie spariscono, le dirette no", () => {
    montaConfig();
    fireEvent.click(screen.getByTestId("sottoramo-config-device"));
    expect(screen.queryByTestId("foglia-config-runtime")).toBeNull();
    expect(screen.getByTestId("foglia-config-resources")).toBeTruthy();
  });

  /** Un sotto-ramo con tutte le foglie nascoste non si disegna: per un
   *  Supervisor «Device» esiste ancora, ma con la sola foglia Stato. */
  it("il sotto-ramo mostra solo le foglie che il ruolo può vedere", () => {
    useAppStore.setState({ authRole: "Supervisor" });
    montaConfig();
    expect(screen.getByTestId("sottoramo-config-device")).toBeTruthy();
    expect(screen.getByTestId("foglia-config-system")).toBeTruthy();
    expect(screen.queryByTestId("foglia-config-devices")).toBeNull();
  });

  /** Q51: gli strumenti di sviluppo esistono solo se il runtime gira da un
   *  checkout del repo. Su un'installazione di un cliente il sotto-ramo non
   *  deve comparire affatto — non basta che la scheda dentro sia vuota. */
  it("il sotto-ramo Sviluppatore non c'è senza il repo", () => {
    montaConfig();
    expect(screen.queryByTestId("sottoramo-config-sviluppatore")).toBeNull();
    expect(screen.queryByTestId("foglia-config-devpackage")).toBeNull();
  });

  it("con il repo il sotto-ramo Sviluppatore compare", () => {
    useAppStore.setState({ repoDisponibile: true });
    montaConfig();
    expect(screen.getByTestId("sottoramo-config-sviluppatore")).toBeTruthy();
    expect(screen.getByTestId("foglia-config-devpackage")).toBeTruthy();
  });

  it("un non-admin non vede le foglie da admin", () => {
    useAppStore.setState({ authRole: "Supervisor" });
    montaConfig();
    expect(screen.getByTestId("foglia-config-tags")).toBeTruthy();
    expect(screen.queryByTestId("foglia-config-users")).toBeNull();
    expect(screen.queryByTestId("foglia-config-runtime")).toBeNull();
    expect(screen.queryByTestId("foglia-config-certificati")).toBeNull();
  });

  /** Dal 25-09-2026 le variabili live stanno **sotto** la foglia
   *  «Variabili», non in un ramo loro. Chi non può configurare deve vederle
   *  lo stesso — erano l'unica cosa che aveva nel pannello — quindi vede
   *  quella foglia sola, e il clic apre i valori invece della scheda. */
  it("chi non può modificare né configurare vede solo le variabili", () => {
    useAppStore.setState({ authRole: "Operator" });
    montaConfig();
    expect(screen.queryByTestId("albero-pagine")).toBeNull();
    expect(screen.queryByText(i18n.t("leftPanel.strumenti"))).toBeNull();
    // La foglia c'è, ma è l'unica: niente altre schede di configurazione.
    expect(screen.getByTestId("foglia-config-tags")).toBeTruthy();
    expect(screen.queryByTestId("foglia-config-alarms")).toBeNull();
    expect(screen.queryByTestId("sottoramo-config-device")).toBeNull();
    // E non porta alla scheda di modifica.
    fireEvent.click(screen.getByTestId("foglia-config-tags"));
    expect(useAppStore.getState().appMode).not.toBe("config");
  });
});

describe("pannello sinistro — le foglie di secondo livello (24-09-2026)", () => {
  beforeEach(() => {
    try { localStorage.clear(); } catch { /* jsdom senza storage */ }
    useAppStore.setState({
      authRole: "Admin", appMode: "edit", configTab: "tags", configFocus: null,
      elenchiConfig: {},
      project: { sources: [{ id: "plc1" }, { id: "mqtt1" }] } as never,
    });
  });

  it("senza la scheda mai aperta, le sorgenti vengono dal progetto", () => {
    montaConfig();
    fireEvent.click(screen.getByTestId("expand-config-protocols"));
    expect(screen.getByTestId("elemento-config-protocols-plc1")).toBeTruthy();
    expect(screen.getByTestId("elemento-config-protocols-mqtt1")).toBeTruthy();
  });

  it("la bozza pubblicata dalla scheda vince sul progetto", () => {
    useAppStore.getState().pubblicaElencoConfig("protocols", [{ id: "nuova", etichetta: "nuova" }]);
    montaConfig();
    fireEvent.click(screen.getByTestId("expand-config-protocols"));
    expect(screen.getByTestId("elemento-config-protocols-nuova")).toBeTruthy();
    expect(screen.queryByTestId("elemento-config-protocols-plc1")).toBeNull();
  });

  it("un elemento porta alla scheda con quel focus; il primo livello lo toglie", () => {
    montaConfig();
    fireEvent.click(screen.getByTestId("expand-config-protocols"));
    fireEvent.click(screen.getByTestId("elemento-config-protocols-mqtt1"));
    expect(useAppStore.getState()).toMatchObject({ appMode: "config", configTab: "protocols", configFocus: "mqtt1" });
    fireEvent.click(screen.getByTestId("foglia-config-protocols"));
    expect(useAppStore.getState().configFocus).toBeNull();
  });

  it("un bus Modbus si apre sui suoi dispositivi, terzo livello (04-10-2026)", () => {
    useAppStore.setState({
      project: { sources: [{ id: "linea", kind: "modbus_rtu", devices: [{ unit_id: 1, registers: [] }, { unit_id: 3, nome: "inverter", registers: [] }] }] } as never,
    });
    montaConfig();
    fireEvent.click(screen.getByTestId("expand-config-protocols"));
    expect(screen.getByTestId("elemento-config-protocols-linea/1").textContent).toContain("unit 1");
    fireEvent.click(screen.getByTestId("elemento-config-protocols-linea/3"));
    expect(useAppStore.getState()).toMatchObject({ appMode: "config", configTab: "protocols", configFocus: "linea/3" });
    // Un cambio dei soli figli si ripubblica: l'albero segue un dispositivo aggiunto.
    const pubblica = useAppStore.getState().pubblicaElencoConfig;
    pubblica("protocols", [{ id: "linea", etichetta: "linea", figli: [{ id: "linea/1", etichetta: "unit 1" }] }]);
    const prima = useAppStore.getState().elenchiConfig;
    pubblica("protocols", [{ id: "linea", etichetta: "linea", figli: [{ id: "linea/1", etichetta: "unit 1" }, { id: "linea/2", etichetta: "unit 2" }] }]);
    expect(useAppStore.getState().elenchiConfig).not.toBe(prima);
  });

  it("un dispositivo dal catalogo mostra sotto il nome il modello e l'unit id (04-10-2026)", async () => {
    useAppStore.setState({
      project: { sources: [{ id: "linea", kind: "modbus_rtu", devices: [
        { unit_id: 1, nome: "io", modello: "pixsys/mcm260x-9ad@1", registers: [] }, { unit_id: 2 }] }] } as never,
    });
    montaConfig();
    fireEvent.click(screen.getByTestId("expand-config-protocols"));
    const riga = screen.getByTestId("elemento-config-protocols-linea/1");
    await waitFor(() => expect(riga.textContent).toContain("MCM260X-9AD · unit 1"));
    expect(riga.textContent).toContain("io");
    const titoli = [...riga.querySelectorAll("[title]")].map((e) => e.getAttribute("title"));
    expect(titoli.some((x) => /^Pixsys MCM260X-9AD — (Modulo I\/O remoto|Remote I\/O module)$/.test(x ?? ""))).toBe(true);
    // Senza modello, e salvato senza `registers`: solo il nome, e nessun crash.
    expect(screen.getByTestId("elemento-config-protocols-linea/2").textContent).toContain("unit 2");
  });

  it("una pubblicazione identica non cambia lo store (niente ridisegni a ogni tasto)", () => {
    const pubblica = useAppStore.getState().pubblicaElencoConfig;
    pubblica("scripts", [{ id: "a", etichetta: "a" }]);
    const prima = useAppStore.getState().elenchiConfig;
    pubblica("scripts", [{ id: "a", etichetta: "a" }]);
    expect(useAppStore.getState().elenchiConfig).toBe(prima);
  });
});

describe("pannello sinistro — i pallini «modificato» (25-09-2026)", () => {
  beforeEach(() => {
    try { localStorage.clear(); } catch { /* jsdom senza storage */ }
    useAppStore.setState({
      authRole: "Admin", appMode: "edit", configTab: "tags", configFocus: null,
      elenchiConfig: {}, pendingSections: {},
      project: { sources: [{ id: "plc1" }, { id: "mqtt1" }] } as never,
    });
  });

  it("un elemento modificato porta il pallino, e con lui la sua scheda e il suo ramo", () => {
    useAppStore.getState().pubblicaElencoConfig("protocols", [
      { id: "plc1", etichetta: "plc1", modificato: true },
      { id: "mqtt1", etichetta: "mqtt1" },
    ]);
    montaConfig();
    fireEvent.click(screen.getByTestId("expand-config-protocols"));
    expect(screen.getByTestId("dirty-config-protocols-plc1")).toBeTruthy();
    expect(screen.queryByTestId("dirty-config-protocols-mqtt1")).toBeNull();
    expect(screen.getByTestId("dirty-config-protocols")).toBeTruthy();
    expect(screen.getByTestId("dirty-ramo-progetto")).toBeTruthy();
    expect(screen.queryByTestId("dirty-ramo-istanza")).toBeNull();
  });

  it("una scheda senza elementi prende il pallino dalla sua sezione pendente", () => {
    useAppStore.setState({ pendingSections: { alarms: async () => {} } });
    montaConfig();
    expect(screen.getByTestId("dirty-config-alarms")).toBeTruthy();
    expect(screen.queryByTestId("dirty-config-tags")).toBeNull();
  });

  it("niente modifiche, niente pallini", () => {
    montaConfig();
    expect(screen.queryAllByTestId(/^dirty-/)).toHaveLength(0);
  });
});

describe("eModificato", () => {
  const salvato = { id: "a", x: 1 };
  it("lo stesso oggetto non è modificato", () => expect(eModificato([salvato], salvato)).toBe(false));
  it("una copia uguale non è modificata", () => expect(eModificato([salvato], { id: "a", x: 1 })).toBe(false));
  it("un valore diverso sì", () => expect(eModificato([salvato], { id: "a", x: 2 })).toBe(true));
  it("un elemento nuovo, o rinominato, sì", () => expect(eModificato([salvato], { id: "b", x: 1 })).toBe(true));
});

/** Il faceplate non è più uno strumento (29-10-2026): si mette nella pagina dal
 *  suo ramo — trascinandolo, o col ＋ — già con la sua definizione. */
describe("il ramo Faceplate mette istanze", () => {
  const fp = { id: "faceplate:pompa", name: "Pompa", kind: "faceplate" as const, objects: [], width: 200, height: 80, faceplate_parametri: [] };
  const pagina = { id: "home", name: "Home", objects: [] };

  beforeEach(() => {
    try { localStorage.clear(); } catch { /* jsdom senza storage */ }
    useAppStore.setState({ authRole: "Admin", appMode: "edit", pages: [pagina, fp], currentPageId: "home", elenchiConfig: {}, pendingSections: {} });
  });

  it("lo strumento Faceplate non c'è più, il ramo sì", () => {
    monta();
    expect(screen.queryByTestId("strumento-faceplate")).toBeNull();
    expect(screen.getByTestId("faceplate-pompa").getAttribute("draggable")).toBe("true");
  });

  it("il ＋ mette un'istanza col suo faceplate", async () => {
    const { registraAggiunta } = await import("../src/editor/azioniEditor");
    const aggiungi = vi.fn();
    registraAggiunta(aggiungi);
    monta();
    fireEvent.click(screen.getByTestId("faceplate-metti-pompa"));
    expect(aggiungi).toHaveBeenCalledWith("faceplate", { faceplate_id: "pompa" });
    registraAggiunta(null);
  });

  it("su un faceplate aperto il ＋ è spento: niente faceplate dentro un faceplate", () => {
    useAppStore.setState({ currentPageId: "faceplate:pompa" });
    monta();
    expect((screen.getByTestId("faceplate-metti-pompa") as HTMLButtonElement).disabled).toBe(true);
  });
});

/** La disposizione «Stile VS Code» (31-10-2026, piano
 *  docs/archive/2026-10-31-ide-stile-vscode.md): la barra di attività con
 *  tredici voci dirette e una colonna con una voce per volta. */
describe("pannello sinistro — stile VS Code", () => {
  beforeEach(() => {
    try { localStorage.clear(); } catch { /* jsdom senza storage */ }
    useAppStore.setState({ authRole: "Admin", appMode: "edit", configTab: "tags", configFocus: null, elenchiConfig: {},
      pendingSections: {}, repoDisponibile: false, disposizioneIde: "vscode", project: null, pages: [] });
  });
  const voci = () => screen.getAllByRole("tab").map((b) => b.getAttribute("data-testid")!.replace("attivita-", ""));

  it("tredici voci all'Admin, nell'ordine; si parte dalle pagine", () => {
    monta();
    // «ia» dal 04-11-2026: il menù IA, con la chat e i modelli.
    expect(voci()).toEqual(["pagine", "strumenti", "oggetti", "tag", "comunicazione", "allarmi", "logica",
      "report", "utenti", "dispositivo", "progetto", "ia", "preferenze"]);
    expect(screen.getByTestId("albero-pagine")).toBeTruthy();
  });

  it("ogni scheda di configurazione sta sotto una voce, e una sola", () => {
    const assegnate = VOCI_SINISTRA.flatMap((v) => ("schede" in v ? [...v.schede] : []));
    expect(new Set(assegnate).size).toBe(assegnate.length);
    expect([...assegnate].sort()).toEqual(SCHEDE.map((s) => s.id).sort());
  });

  it("Allarmi apre colonna e scheda; Tag apre solo la colonna e lascia il sinottico", () => {
    monta();
    fireEvent.click(screen.getByTestId("attivita-tag"));
    expect(useAppStore.getState().appMode).toBe("edit");
    expect(screen.getByTestId("colonna-sinistra").textContent).toContain(i18n.t("leftPanel.att.tag"));
    fireEvent.click(screen.getByTestId("attivita-allarmi"));
    expect(useAppStore.getState().appMode).toBe("config");
    expect(useAppStore.getState().configTab).toBe("alarms");
    fireEvent.click(screen.getByTestId("attivita-strumenti"));
    expect(useAppStore.getState().appMode).toBe("edit");
  });

  // 02-11-2026: «dove vedo ora le strutture dati? non trovo più la voce dal
  // menù dei tag» — la colonna Tag mostrava solo l'albero live.
  it("la colonna Tag porta anche ai Tipi", () => {
    monta();
    fireEvent.click(screen.getByTestId("attivita-tag"));
    expect(screen.getByTestId("foglia-config-types")).toBeTruthy();
    expect(screen.getByTestId("foglia-config-tags")).toBeTruthy();
  });

  it("un clic sull'icona attiva chiude la colonna, e la scelta si ricorda", () => {
    const { unmount } = monta();
    fireEvent.click(screen.getByTestId("attivita-oggetti"));
    fireEvent.click(screen.getByTestId("attivita-oggetti"));
    expect(screen.queryByTestId("colonna-sinistra")).toBeNull();
    unmount();
    monta();
    expect(screen.queryByTestId("colonna-sinistra")).toBeNull();
    fireEvent.click(screen.getByTestId("attivita-oggetti"));
    expect(screen.getByTestId("colonna-sinistra").textContent).toContain(i18n.t("editor.sectionPageObjects"));
  });

  it("chi non può modificare né configurare vede i tag, e parte da lì", () => {
    useAppStore.setState({ authRole: "Viewer" });
    monta();
    expect(voci()).toEqual(["tag"]);
    expect(screen.getByTestId("attivita-tag").getAttribute("aria-selected")).toBe("true");
  });

  it("entrare in una scheda da un'altra strada mostra la sua voce", async () => {
    monta();
    useAppStore.setState({ appMode: "config", configTab: "users" });
    await waitFor(() => expect(screen.getByTestId("attivita-utenti").getAttribute("aria-selected")).toBe("true"));
  });

  it("dal tag agli oggetti che lo usano: il clic mostra gli usi, l'uso seleziona l'oggetto", () => {
    useAppStore.setState({
      project: { name: "p", tags: [{ id: "temp", data_type: "f64" }] } as never,
      pages: [{ id: "home", name: "Home", objects: [{ id: "g1", type: "gauge", x: 0, y: 0, width: 50, height: 50, tag: "temp", name: "Termometro" }] }] as never,
      currentPageId: undefined, selectedObjectId: null,
    });
    monta();
    fireEvent.click(screen.getByTestId("attivita-tag"));
    expect(useAppStore.getState().appMode).toBe("edit");
    fireEvent.click(screen.getByText("temp"));
    fireEvent.click(screen.getByText(/Termometro/));
    expect(useAppStore.getState().currentPageId).toBe("home");
    expect(useAppStore.getState().selectedObjectId).toBe("g1");
    expect(screen.getByTestId("modifica-tag-temp")).toBeTruthy();
  });
});

describe("schede visibili — nel cloud (15-11-2026)", () => {
  it("«Container» non si disegna nel cloud: una voce disattiva non serve a nessuno", () => {
    const id = (nelCloud: boolean) => schedeVisibili(true, true, nelCloud).map((s) => s.id);
    expect(id(false)).toContain("container");
    expect(id(true)).not.toContain("container");
    // Il resto del ramo Device resta.
    for (const resta of ["system", "runtime", "update", "install"]) expect(id(true)).toContain(resta);
  });

  it("il titolo di una scheda porta il nome del menù da cui si arriva, non il ramo interno", () => {
    // «Device › Container», non «Instance › Container»: «Instance» nell'interfaccia non esiste.
    const voce = VOCI_SINISTRA.find((v) => "schede" in v && (v.schede as readonly string[]).includes("container"));
    expect(voce?.id).toBe("dispositivo");
    expect(i18n.t("leftPanel.att.dispositivo", { lng: "en" })).toBe("Device");
  });
});

