// La transazione dell'assistente: applicare, annullare, rifare.
//
// PERCHÉ QUESTO TEST ESISTE
//
// La history dell'editor nasce per le sole pagine (`pushHistory` fotografa
// `pages`, e un commento nello store lo dice: «undo only tracks page edits»).
// Tag, sorgenti e allarmi vivono in `project`, fuori dalla history, e
// ConfigView li scrive su disco subito col proprio Salva.
//
// Una proposta dell'assistente attraversa quella frattura: un bottone MQTT è
// una sorgente, un tag e un oggetto in pagina. Applicata a metà, e annullata a
// metà, è **peggio** di una non applicata — perché sembra funzionare.
//
// Qui si prova che è una cosa sola: un passo di annullamento, e niente su disco
// finché non si salva.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/api/client", () => ({
  api: {
    getProjectFingerprint: vi.fn(async () => ({ sha256: "IMPRONTA", computed_at_ms: 0 })),
    updateTags: vi.fn(async () => {}),
    updateSources: vi.fn(async () => {}),
    updateAlarms: vi.fn(async () => {}),
    saveSynoptic: vi.fn(async () => {}),
    updateFunctions: vi.fn(async () => {}),
    saveGlobalScripts: vi.fn(async () => {}),
    updateCustomSymbols: vi.fn(async () => {}),
    updateTypes: vi.fn(async () => {}),
    updateSimboli: vi.fn(async () => {}),
    updateLanguages: vi.fn(async () => {}),
    uploadProjectImage: vi.fn(async (name: string) => ({ name, url: `/api/project/images/${name}` })),
    salvaPlanimetria: vi.fn(async () => {}),
    compilaSimboli: vi.fn(async () => []),
    deleteSynoptic: vi.fn(async () => {}),
  },
  setAuthToken: vi.fn(),
  getAuthToken: () => null,
}));

import { api } from "@/api/client";
import { mergeCustomSymbols, useAppStore } from "@/store";
import { bocchePer } from "@/canvas/tubazioni";
import { normalizzaOggetti } from "@/store/normalizzaOggetti";
import { riassumi } from "@/ai/riassunto";
import type { AiProposta } from "@/store";
import type { ProjectInfo, SynopticPage } from "@/types";

const PAGINA: SynopticPage = {
  id: "pg1",
  name: "Indicatori",
  objects: [{ id: "gauge1", type: "gauge", x: 10, y: 10 }],
};

const PROGETTO = {
  meta: { name: "prova", version: "1.0.0" },
  tags: [{ id: "esistente", data_type: "float", description: "" }],
  sources: [],
  alarms: [],
} as unknown as ProjectInfo;

/** La proposta del bersaglio di T-50: sorgente + tag + bottone, insieme. */
function proposta(): AiProposta {
  return {
    id: "p1",
    motivo: "bottone on/off per la luce del salotto via MQTT",
    impronta: "IMPRONTA",
    project: {
      ...PROGETTO,
      tags: [...PROGETTO.tags, { id: "luce.salotto", data_type: "bool", description: "Luce" }],
      sources: [{ kind: "mqtt", id: "broker-casa", host: "10.0.1.50", port: 1883,
                  topics: [{ tag: "luce.salotto", topic: "casa/salotto/luce/stato",
                             publish_topic: "casa/salotto/luce/set" }] }],
    } as unknown as ProjectInfo,
    pages: [{
      ...PAGINA,
      objects: [...PAGINA.objects,
                { id: "btn_luce", type: "button", x: 40, y: 40, tag: "luce.salotto",
                  button_mode: "toggle" }],
    }] as SynopticPage[],
  };
}

function reset() {
  useAppStore.setState({
    project: structuredClone(PROGETTO),
    // Normalizzata come la carica l'editor (`setPages`): è lo stato vero
    // contro cui una proposta si confronta.
    pages: [{ ...structuredClone(PAGINA), objects: normalizzaOggetti(structuredClone(PAGINA).objects) }],
    currentPageId: "pg1",
    past: [], future: [],
    pagesRev: 0, savedPagesRev: 0,
    persistedPageNames: ["Indicatori"],
    pendingSections: {},
    authRole: "Admin",
    customSymbols: [],
  });
}

describe("la transazione dell'assistente", () => {
  beforeEach(() => { reset(); vi.clearAllMocks(); });

  it("applica le due metà insieme", async () => {
    const esito = await useAppStore.getState().applyAiProposal(proposta());
    expect(esito.ok).toBe(true);

    const s = useAppStore.getState();
    expect(s.pages[0].objects.map((o) => o.id)).toContain("btn_luce");
    expect(s.project?.tags.map((t) => t.id)).toContain("luce.salotto");
    expect(s.project?.sources).toHaveLength(1);
  });

  it("non scrive niente su disco finché nessuno salva", async () => {
    await useAppStore.getState().applyAiProposal(proposta());
    expect(api.updateTags).not.toHaveBeenCalled();
    expect(api.updateSources).not.toHaveBeenCalled();
    expect(api.saveSynoptic).not.toHaveBeenCalled();
  });

  it("un solo Ctrl+Z riporta indietro tutto, non metà", async () => {
    await useAppStore.getState().applyAiProposal(proposta());
    useAppStore.getState().undo();

    const s = useAppStore.getState();
    expect(s.pages[0].objects.map((o) => o.id)).not.toContain("btn_luce");
    expect(s.project?.tags.map((t) => t.id)).not.toContain("luce.salotto");
    expect(s.project?.sources).toHaveLength(0);
  });

  it("e il redo le rimette insieme", async () => {
    await useAppStore.getState().applyAiProposal(proposta());
    useAppStore.getState().undo();
    useAppStore.getState().redo();

    const s = useAppStore.getState();
    expect(s.pages[0].objects.map((o) => o.id)).toContain("btn_luce");
    expect(s.project?.tags.map((t) => t.id)).toContain("luce.salotto");
    expect(s.project?.sources).toHaveLength(1);
  });

  it("Salva scrive tag e sorgenti, che saveAll da sola non toccherebbe", async () => {
    await useAppStore.getState().applyAiProposal(proposta());
    await useAppStore.getState().saveAll();

    expect(api.updateTags).toHaveBeenCalledTimes(1);
    expect(api.updateSources).toHaveBeenCalledTimes(1);
    // Gli allarmi non sono cambiati: non si scrivono. Riscrivere una sezione
    // intatta è il modo in cui una copia in memoria più povera del disco
    // cancella dati (audit del 2026-07-28).
    expect(api.updateAlarms).not.toHaveBeenCalled();
    expect(api.saveSynoptic).toHaveBeenCalled();
  });

  it("un secondo Salva non riscrive le stesse sezioni", async () => {
    await useAppStore.getState().applyAiProposal(proposta());
    await useAppStore.getState().saveAll();
    await useAppStore.getState().saveAll();
    expect(api.updateTags).toHaveBeenCalledTimes(1);
  });

  it("rifiuta la proposta se il progetto è cambiato nel frattempo", async () => {
    vi.mocked(api.getProjectFingerprint).mockResolvedValueOnce(
      { sha256: "UN'ALTRA", computed_at_ms: 0 } as never);

    const esito = await useAppStore.getState().applyAiProposal(proposta());
    expect(esito.ok).toBe(false);
    expect(esito.motivo).toBe("storeErr.projectChanged");

    // E soprattutto: non ha toccato niente.
    const s = useAppStore.getState();
    expect(s.pages[0].objects.map((o) => o.id)).not.toContain("btn_luce");
    expect(s.project?.sources).toHaveLength(0);
    expect(s.past).toHaveLength(0);
  });

  it("avvisa quando c'erano modifiche non salvate", async () => {
    // L'assistente legge dal disco: quello che c'era solo in memoria se ne va.
    // L'impronta non se ne accorge, perché il disco non è cambiato.
    useAppStore.setState({ pagesRev: 7, savedPagesRev: 0 });
    const esito = await useAppStore.getState().applyAiProposal(proposta());
    expect(esito.ok).toBe(true);
    expect(esito.avviso).toBe("storeErr.unsavedNote");
  });

  it("una proposta che tocca solo le pagine non registra sezioni", async () => {
    const p = proposta();
    p.project = null;
    await useAppStore.getState().applyAiProposal(p);
    expect(Object.keys(useAppStore.getState().pendingSections)).toHaveLength(0);
  });
});

describe("il diff non deve mentire", () => {
  beforeEach(() => { reset(); vi.clearAllMocks(); });

  it("un oggetto identico ma con le chiavi in altro ordine non è una modifica", async () => {
    // È il caso vero: l'API serve la pagina nell'ordine del file YAML, la
    // proposta passa dalla struct Rust. Misurato il 2026-08-31, su una
    // proposta che aggiungeva un bottone: 46 oggetti su 47 «modificati».
    const p = proposta();
    p.pages = [{
      ...PAGINA,
      objects: [
        // stesso gauge, chiavi rimescolate
        { y: 10, type: "gauge", id: "gauge1", x: 10 },
        { id: "btn_luce", type: "button", x: 40, y: 40, tag: "luce.salotto", button_mode: "toggle" },
      ],
    }] as SynopticPage[];

    const primaDelGauge = useAppStore.getState().pages[0].objects[0];
    // E il diff non lo dichiara cambiato: lo store è normalizzato (i predefiniti
    // scritti), la proposta arriva grezza dal disco (10-11-2026, e2e chat-ai).
    const st = useAppStore.getState();
    const diff = riassumi(null, p.pages, st.project, st.pages);
    expect(diff.filter((v) => v.verso === "~")).toEqual([]);
    await useAppStore.getState().applyAiProposal(p);
    const dopo = useAppStore.getState().pages[0];

    // L'istanza è la STESSA: non riscritta, quindi il salvataggio non
    // riordinerà le sue chiavi nel file YAML.
    expect(dopo.objects[0]).toBe(primaDelGauge);
    expect(dopo.objects.map((o) => o.id)).toEqual(["gauge1", "btn_luce"]);
  });

  it("ma un oggetto davvero cambiato viene sostituito", async () => {
    const p = proposta();
    p.pages = [{
      ...PAGINA,
      objects: [{ id: "gauge1", type: "gauge", x: 10, y: 999 }],
    }] as SynopticPage[];

    await useAppStore.getState().applyAiProposal(p);
    expect(useAppStore.getState().pages[0].objects[0].y).toBe(999);
  });
});

describe("dove porta l'applicazione", () => {
  beforeEach(() => { reset(); vi.clearAllMocks(); });

  it("va sulla pagina toccata, se non ci si è già", async () => {
    useAppStore.setState({
      pages: [structuredClone(PAGINA), { id: "pg2", name: "Altra", objects: [] }],
      currentPageId: "pg2",
      persistedPageNames: ["Indicatori", "Altra"],
    });
    await useAppStore.getState().applyAiProposal(proposta());
    expect(useAppStore.getState().currentPageId).toBe("pg1");
  });

  it("e non si sposta se la pagina toccata è già quella aperta", async () => {
    await useAppStore.getState().applyAiProposal(proposta());
    expect(useAppStore.getState().currentPageId).toBe("pg1");
  });
});

describe("le scritture su project.yaml non si pestano i piedi", () => {
  beforeEach(() => { reset(); vi.clearAllMocks(); });

  /**
   * `patch_project` lato server è un leggi-modifica-scrivi senza lock: due PUT
   * in volo insieme leggono lo stesso file e l'ultimo cancella l'altro, senza
   * dire niente. Misurato il 2026-08-31 nel browser: una proposta che creava
   * un tag *e* una sorgente ne salvava una sola.
   *
   * Non basta contare le chiamate: bisogna provare che la seconda parte solo
   * dopo che la prima è tornata.
   */
  it("tag e sorgenti si salvano una per volta", async () => {
    const ordine: string[] = [];
    let sbloccaTags: (() => void) | null = null;
    vi.mocked(api.updateTags).mockImplementation(async () => {
      ordine.push("tags:inizio");
      await new Promise<void>((r) => { sbloccaTags = r; });
      ordine.push("tags:fine");
    });
    vi.mocked(api.updateSources).mockImplementation(async () => {
      ordine.push("sources:inizio");
    });

    await useAppStore.getState().applyAiProposal(proposta());
    const salvataggio = useAppStore.getState().saveAll();

    await new Promise((r) => setTimeout(r, 10));
    // Con le scritture in parallelo, qui `sources:inizio` sarebbe già passato.
    expect(ordine).toEqual(["tags:inizio"]);

    sbloccaTags!();
    await salvataggio;
    expect(ordine).toEqual(["tags:inizio", "tags:fine", "sources:inizio"]);
  });

  // `vi.clearAllMocks()` azzera le *chiamate*, non le *implementazioni*: senza
  // questo, il `mockImplementation` qui sopra — che si blocca su una promessa
  // sbloccata a mano — resta installato per tutto il resto del file, e il primo
  // test successivo che chiama `saveAll()` si appende per cinque secondi e
  // scade. Costa due righe e un'ora di indagine risparmiata.
  afterEach(() => {
    vi.mocked(api.updateTags).mockImplementation(async () => {});
    vi.mocked(api.updateSources).mockImplementation(async () => {});
  });
});

describe("gli script del progetto non si perdono per strada", () => {
  // Tre difetti della stessa famiglia, tutti già verificati sul ramo:
  //
  //   1. una proposta che OMETTE `functions` le faceva diventare `[]`, e il
  //      Salva scriveva `updateFunctions([])`: via dal disco, senza niente nel
  //      diff. Identico al difetto dei tag del 2026-07-28;
  //   2. lo stesso per `global_scripts`;
  //   3. e `saveGlobalScripts` non era chiamato da nessuna parte fuori dalla
  //      sua tab, quindi una modifica a uno script globale non arrivava mai al
  //      disco: approvata, visibile, e sparita al reload.

  const CON_SCRIPT = {
    ...PROGETTO,
    functions: [{ id: "f1", name: "apri", code: "tags.write('v', True)" }],
    global_scripts: [{ id: "g1", trigger: { kind: "interval", interval_s: 60 },
                       code: "pass", enabled: true }],
  } as unknown as ProjectInfo;

  function resetConScript() {
    reset();
    // Come `setProject`: gli script appena letti sono quelli su disco.
    useAppStore.setState({ project: structuredClone(CON_SCRIPT), savedGlobalScripts: JSON.stringify(CON_SCRIPT.global_scripts) });
  }

  beforeEach(() => { resetConScript(); vi.clearAllMocks(); });

  it("una proposta che non parla di script non li cancella", async () => {
    const p = proposta();
    // Il progetto proposto è quello del bersaglio: parla di tag e sorgenti e
    // non nomina né functions né global_scripts.
    const esito = await useAppStore.getState().applyAiProposal(p);
    expect(esito.ok).toBe(true);
    expect(esito.avviso).toMatch(/script/i);

    const dopo = useAppStore.getState().project!;
    expect(dopo.functions).toHaveLength(1);
    expect(dopo.functions![0].code).toBe("tags.write('v', True)");
    expect(dopo.global_scripts).toHaveLength(1);

    // E il Salva non deve azzerarli.
    await useAppStore.getState().saveAll();
    const scritte = vi.mocked(api.updateFunctions).mock.calls;
    for (const [arg] of scritte) {
      expect(arg, "updateFunctions([]) è il difetto: mai su una proposta che non li tocca")
        .toHaveLength(1);
    }
  });

  it("ma svuotarli resta possibile, se è esplicito", async () => {
    const p = proposta();
    p.project = { ...p.project!, functions: [], global_scripts: [] } as unknown as ProjectInfo;
    const esito = await useAppStore.getState().applyAiProposal(p);
    expect(esito.ok).toBe(true);
    expect(esito.avviso ?? "").not.toMatch(/script/i);
    expect(useAppStore.getState().project!.functions).toHaveLength(0);
  });

  it("uno script globale modificato arriva davvero al disco", async () => {
    const p = proposta();
    p.project = {
      ...p.project!,
      functions: CON_SCRIPT.functions,
      global_scripts: [{ id: "g1", trigger: { kind: "interval", interval_s: 60 },
                         code: "tags.write('v', False)", enabled: true }],
    } as unknown as ProjectInfo;

    await useAppStore.getState().applyAiProposal(p);
    expect(api.saveGlobalScripts, "prima di Salva non si scrive niente").not.toHaveBeenCalled();

    await useAppStore.getState().saveAll();
    expect(api.saveGlobalScripts).toHaveBeenCalledTimes(1);
    expect(vi.mocked(api.saveGlobalScripts).mock.calls[0][0][0].code)
      .toBe("tags.write('v', False)");
  });

  it("e se non li tocca, non li riscrive", async () => {
    const p = proposta();
    p.project = { ...p.project!, functions: CON_SCRIPT.functions,
                  global_scripts: CON_SCRIPT.global_scripts } as unknown as ProjectInfo;
    await useAppStore.getState().applyAiProposal(p);
    await useAppStore.getState().saveAll();
    expect(api.saveGlobalScripts).not.toHaveBeenCalled();
  });

  // Un sinottico intero dell'assistente (03-11-2026): un tipo nuovo, la sua
  // istanza, e il simbolo disegnato per la macchina.
  it("tipi e simboli nuovi arrivano al disco, i tipi prima delle variabili", async () => {
    const ordine: string[] = [];
    vi.mocked(api.updateTypes).mockImplementation(async () => { ordine.push("types"); });
    vi.mocked(api.updateTags).mockImplementation(async () => { ordine.push("tags"); });
    vi.mocked(api.updateSimboli).mockImplementation(async () => { ordine.push("simboli"); });
    const p = proposta();
    p.project = {
      ...p.project!,
      types: [{ id: "laminatoio", members: [{ name: "marcia", data_type: "bool" }] }],
      tags: [...p.project!.tags, { id: "laminatoio1", data_type: "float", type_ref: "laminatoio", description: "" }],
      simboli: [{ slug: "gabbia", w: 120, h: 100, body: "steel", it: "Gabbia", en: "Stand", ops: [] }],
    } as unknown as ProjectInfo;

    await useAppStore.getState().applyAiProposal(p);
    expect(api.updateTypes).not.toHaveBeenCalled();
    await useAppStore.getState().saveAll();
    expect(ordine.indexOf("types")).toBeGreaterThanOrEqual(0);
    expect(ordine.indexOf("types")).toBeLessThan(ordine.indexOf("tags"));
    expect(vi.mocked(api.updateSimboli).mock.calls[0][0][0].slug).toBe("gabbia");
  });

  // Il confronto Opus/Kimi del 04-11-2026: la pagina usava `{{t0002}}`… e al
  // reload le voci non c'erano, perché il Salva non scriveva la tabella lingue.
  it("le voci nuove della tabella lingue arrivano al disco", async () => {
    const p = proposta();
    p.project = {
      ...p.project!,
      languages: { default: "it", langs: ["it", "en"],
                   entries: [{ key: "t0002", values: { it: "Luce", en: "Light" } }] },
    } as unknown as ProjectInfo;
    await useAppStore.getState().applyAiProposal(p);
    expect(api.updateLanguages).not.toHaveBeenCalled();
    await useAppStore.getState().saveAll();
    expect(vi.mocked(api.updateLanguages).mock.calls[0][0].entries[0].key).toBe("t0002");
  });

  // F6, 04-11-2026: gli sfondi generati arrivano con la proposta e si scrivono
  // in images/ al Salva, non prima.
  it("gli sfondi della proposta si scrivono nelle immagini al Salva", async () => {
    const p = proposta();
    p.sfondi = [{ file: "ai-sfondo-1.jpg", jpg: btoa("JPEG") }];
    await useAppStore.getState().applyAiProposal(p);
    expect(api.uploadProjectImage).not.toHaveBeenCalled();
    await useAppStore.getState().saveAll();
    const [nome, blob] = vi.mocked(api.uploadProjectImage).mock.calls[0];
    expect(nome).toBe("ai-sfondo-1.jpg");
    expect((blob as Blob).type).toBe("image/jpeg");
    expect((blob as Blob).size).toBe(4);
  });

  it("due proposte con i loro sfondi, applicate prima del Salva, li scrivono tutti", async () => {
    const a = proposta();
    a.id = "pa";
    a.sfondi = [{ file: "ai-sfondo-aaaaaa.jpg", jpg: btoa("A") }];
    await useAppStore.getState().applyAiProposal(a);
    const b = proposta();
    b.id = "pb";
    b.impronta = null;
    b.sfondi = [{ file: "ai-sfondo-bbbbbb.jpg", jpg: btoa("B") }];
    await useAppStore.getState().applyAiProposal(b);
    await useAppStore.getState().saveAll();
    const nomi = vi.mocked(api.uploadProjectImage).mock.calls.map((c) => c[0]).sort();
    expect(nomi).toEqual(["ai-sfondo-aaaaaa.jpg", "ai-sfondo-bbbbbb.jpg"]);
  });

  // G2, 16-11-2026: a page on its floor plan. The plan goes to planimetrie/
  // and its drawing — an SVG, not a JPEG — to images/, both at Save.
  it("the floor plan of a proposal and its drawing are written at Save", async () => {
    const p = proposta();
    p.sfondi = [{ file: "ai-floor-plan-casa.svg", svg: "<svg/>" }];
    p.floor_plans = [{ id: "casa", nome: "Casa", unita_px_m: 50, muri: [], aperture: [], aree: [], blocchi: [] }];
    await useAppStore.getState().applyAiProposal(p);
    expect(api.uploadProjectImage).not.toHaveBeenCalled();
    expect(api.salvaPlanimetria).not.toHaveBeenCalled();
    await useAppStore.getState().saveAll();
    const [name, blob] = vi.mocked(api.uploadProjectImage).mock.calls[0];
    expect(name).toBe("ai-floor-plan-casa.svg");
    expect((blob as Blob).type).toBe("image/svg+xml");
    expect((blob as Blob).size).toBe(6);
    expect(vi.mocked(api.salvaPlanimetria).mock.calls.map((c) => c[0].id)).toEqual(["casa"]);
    // Written once: a second Save does not write it again.
    await useAppStore.getState().saveAll();
    expect(api.salvaPlanimetria).toHaveBeenCalledTimes(1);
  });

  // G3, 16-11-2026: a symbol the assistant drew as free SVG is a custom
  // symbol of the project. The canvas and the Save read `customSymbols`.
  it("a custom symbol of a proposal reaches the canvas, the pipes and the Save", async () => {
    const imported = { id: "logo", label: "Logo", url: "", svg: "<svg/>",
      attribution: { author: "me", source: "", license: "" } };
    const cyclone = { id: "cyclone", label: "Ciclone", url: "", svg: "<svg viewBox='0 0 80 120'/>",
      attribution: { author: "SWS assistant", source: "bozza_simbolo", license: "" },
      view_box: [80, 120] as [number, number],
      ports: [{ id: "n-left", x: 0, y: 20, side: "left" as const, d: 10 }] };
    useAppStore.setState({ customSymbols: [imported] });
    const p = proposta();
    p.project = { ...p.project!, custom_symbols: [imported, cyclone] };
    await useAppStore.getState().applyAiProposal(p);

    let s = useAppStore.getState();
    expect(s.customSymbols.map((x) => x.id)).toEqual(["logo", "cyclone"]);
    expect(s.customSymbols[0]).toBe(imported);
    expect(s.project?.custom_symbols).toBe(s.customSymbols);
    const onPage = { id: "c", type: "symbol", x: 0, y: 0, width: 80, height: 120, symbol_id: "custom:cyclone" } as const;
    expect(bocchePer(onPage)?.porte.map((b) => b.id)).toEqual(["n-left"]);

    expect(api.updateCustomSymbols).not.toHaveBeenCalled();
    await useAppStore.getState().saveAll();
    expect(vi.mocked(api.updateCustomSymbols).mock.calls.at(-1)![0].map((x) => x.id)).toEqual(["logo", "cyclone"]);

    // Undone, the page goes back; the symbol stays among the ones of the
    // project, unused: a list the Save writes whole is never made shorter.
    useAppStore.getState().undo();
    s = useAppStore.getState();
    expect(s.pages[0].objects.map((o) => o.id)).not.toContain("btn_luce");
    expect(s.customSymbols.map((x) => x.id)).toEqual(["logo", "cyclone"]);
  });

  it("a proposal never removes a custom symbol, and an equal list is not a change", async () => {
    const imported = { id: "logo", label: "Logo", url: "", svg: "<svg/>",
      attribution: { author: "me", source: "", license: "" } };
    const list = [imported];
    useAppStore.setState({ customSymbols: list });
    // A proposal that arrives without the list, or with an emptied one.
    const p = proposta();
    p.project = { ...p.project!, custom_symbols: [] };
    await useAppStore.getState().applyAiProposal(p);
    expect(useAppStore.getState().customSymbols).toBe(list);
    expect(mergeCustomSymbols(list, undefined)).toBe(list);
    expect(mergeCustomSymbols(list, [structuredClone(imported)])).toBe(list);
    // One redrawn takes the place of the one with its id.
    const redrawn = { ...imported, svg: "<svg><rect/></svg>" };
    expect(mergeCustomSymbols(list, [redrawn])).toEqual([redrawn]);
    expect(list).toEqual([imported]);
  });

  it("una proposta senza simboli non li riscrive", async () => {
    await useAppStore.getState().applyAiProposal(proposta());
    await useAppStore.getState().saveAll();
    expect(api.updateSimboli).not.toHaveBeenCalled();
    expect(api.updateTypes).not.toHaveBeenCalled();
    expect(api.updateLanguages).not.toHaveBeenCalled();
    expect(api.uploadProjectImage).not.toHaveBeenCalled();
    expect(api.salvaPlanimetria).not.toHaveBeenCalled();
  });
});
