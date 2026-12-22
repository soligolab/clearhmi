import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderHook } from "@testing-library/react";
import { rebaselineProjectWatcher, useProjectWatcher } from "../src/ws/projectWatcher";
import {
  api, AuthError, NoProjectError, PairingRequiredError, PanelOfflineError, PasswordChangeRequiredError,
  RuntimeUnavailableError,
} from "../src/api/client";

// Il sorvegliante del progetto, e il falso allarme che rendeva rumoroso l'IDE.
//
// Il 2026-09-07 il maintainer ha segnalato che creando un progetto vuoto, appena
// si entrava, compariva «Il progetto sul runtime è cambiato (deploy o modifica
// esterna)». Non era un deploy: era la sua stessa creazione.
//
// Il sorvegliante gira anche sulla schermata di benvenuto, quindi fissa la
// baseline quando NON c'è progetto (impronta assente). Creare o aprire un
// progetto cambia l'impronta, e al tick successivo il cambio veniva attribuito a
// una modifica esterna. La guardia che esisteva in App.tsx copriva solo i
// salvataggi (`saveStatus === "ok"`), e una creazione non passa da lì.
//
// La correzione: il client API emette `hmi:project-switched` da ogni percorso
// che cambia il progetto attivo, e qui la baseline si rifissa in silenzio.
// Questi test difendono le due metà che contano — che il nostro cambio NON
// avvisi, e che un cambio esterno continui ad avvisare.

const impronta = (sha: string | null) =>
  vi.spyOn(api, "getProjectFingerprint").mockResolvedValue(
    { sha256: sha, computed_at_ms: 0 } as Awaited<ReturnType<typeof api.getProjectFingerprint>>,
  );

/** Lascia girare i timer finti e le promesse che ne discendono. */
async function tick(ms: number) {
  await vi.advanceTimersByTimeAsync(ms);
}

describe("sorvegliante del progetto", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("non avvisa al primo rilevamento: quello fissa solo la baseline", async () => {
    impronta("aaa");
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    expect(avvisato).not.toHaveBeenCalled();
  });

  // 26-11-2026, collaudo on the PLX800: after «Delete project on the runtime»
  // the panel answered 401 `abbinamento_richiesto`, and the monitor kept the
  // old synoptic with frozen values and a running clock.
  it("a panel that waits for a pairing has no project: the screen leaves the old one", async () => {
    const spia = impronta("aaa");
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    spia.mockRejectedValue(new PairingRequiredError());
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledWith(null);
    // The deploy brings the project back: a change again.
    spia.mockResolvedValue({ sha256: "bbb", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).toHaveBeenLastCalledWith("bbb");
  });

  it("a plain 401 is still not a fact about the project", async () => {
    const spia = impronta("aaa");
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    spia.mockRejectedValue(new AuthError());
    await tick(3_000);
    expect(avvisato).not.toHaveBeenCalled();
  });

  it("avvisa quando l'impronta cambia sotto i piedi — un deploy esterno", async () => {
    const spia = impronta("aaa");
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);

    spia.mockResolvedValue({ sha256: "bbb", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledWith("bbb");
  });

  // Il cuore della correzione.
  it("NON avvisa quando il cambio di progetto è nostro", async () => {
    // Baseline sulla schermata di benvenuto: nessun progetto attivo.
    const spia = impronta(null);
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);

    // Creiamo/apriamo noi un progetto: il client lo segnala…
    window.dispatchEvent(new CustomEvent("hmi:project-switched"));
    // …e da quel momento l'impronta esiste.
    spia.mockResolvedValue({ sha256: "nuovo", computed_at_ms: 0 } as never);

    await tick(3_000);
    expect(avvisato).not.toHaveBeenCalled();
  });

  it("dopo un cambio nostro, un cambio ESTERNO successivo avvisa lo stesso", async () => {
    const spia = impronta(null);
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);

    window.dispatchEvent(new CustomEvent("hmi:project-switched"));
    spia.mockResolvedValue({ sha256: "nostro", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).not.toHaveBeenCalled();

    // Ora qualcun altro fa un deploy: questo deve arrivare.
    spia.mockResolvedValue({ sha256: "altrui", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledWith("altrui");
  });

  it("smontando, l'ascoltatore viene rimosso", async () => {
    impronta("aaa");
    const avvisato = vi.fn();
    const { unmount } = renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    const rimuovi = vi.spyOn(window, "removeEventListener");
    unmount();
    expect(rimuovi).toHaveBeenCalledWith("hmi:project-switched", expect.any(Function));
  });

  // Il falso allarme dopo il login (visto il 20-09-2026 nelle schermate del manuale).
  it("NON avvisa quando l'impronta compare perché ci si è appena autenticati", async () => {
    const spia = vi.spyOn(api, "getProjectFingerprint").mockRejectedValue(new AuthError());
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    await tick(3_000);
    // Login fatto: da qui l'impronta esiste.
    spia.mockResolvedValue({ sha256: "primo", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).not.toHaveBeenCalled();
  });

  it("stesso se la password è ancora da cambiare", async () => {
    const spia = vi.spyOn(api, "getProjectFingerprint").mockRejectedValue(new PasswordChangeRequiredError());
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    spia.mockResolvedValue({ sha256: "primo", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).not.toHaveBeenCalled();
  });

  it("dopo l'accesso, un cambio esterno avvisa ancora", async () => {
    const spia = vi.spyOn(api, "getProjectFingerprint").mockRejectedValue(new AuthError());
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    spia.mockResolvedValue({ sha256: "primo", computed_at_ms: 0 } as never);
    await tick(3_000);
    spia.mockResolvedValue({ sha256: "secondo", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledWith("secondo");
  });

  // Il kiosk del TC620 il 18-10-2026: il deploy sostituisce gli utenti, la sessione
  // muore con un 401, il client prosegue anonimo e l'impronta è già quella nuova.
  it("un deploy che fa morire la sessione avvisa lo stesso", async () => {
    const spia = impronta("vecchia");
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    spia.mockRejectedValueOnce(new AuthError());
    await tick(3_000);
    spia.mockResolvedValue({ sha256: "nuova", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledWith("nuova");
  });

  it("uscire e rientrare senza cambi non avvisa", async () => {
    const spia = impronta("stessa");
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    spia.mockRejectedValue(new AuthError());
    await tick(3_000);
    await tick(3_000);
    spia.mockResolvedValue({ sha256: "stessa", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).not.toHaveBeenCalled();
  });

  it("un tick partito prima di un nostro salvataggio e finito dopo non lo fa passare per esterno", async () => {
    const onChange = vi.fn();
    let sblocca!: (v: { sha256: string | null; computed_at_ms: number }) => void;
    const spy = vi.spyOn(api, "getProjectFingerprint");
    spy.mockResolvedValueOnce({ sha256: "A", computed_at_ms: 0 } as never); // baseline
    renderHook(() => useProjectWatcher(onChange, 1000));
    await tick(0);
    // Il secondo tick resta in volo, con l'impronta vecchia.
    spy.mockImplementationOnce(() => new Promise((res) => { sblocca = res as typeof sblocca; }));
    await tick(1000);
    // Nel frattempo salviamo noi: la baseline riparte.
    window.dispatchEvent(new CustomEvent("hmi:project-switched"));
    sblocca({ sha256: "A", computed_at_ms: 0 });
    await tick(0);
    // Dopo il nostro salvataggio l'impronta è quella nuova: è la baseline, non un avviso.
    spy.mockResolvedValue({ sha256: "B", computed_at_ms: 0 } as never);
    await tick(1000); // fissa la baseline su B
    await tick(1000);
    expect(onChange).not.toHaveBeenCalled();
    // Un cambio esterno vero continua ad avvisare.
    spy.mockResolvedValue({ sha256: "C", computed_at_ms: 0 } as never);
    await tick(1000);
    expect(onChange).toHaveBeenCalledTimes(1);
  });
});

// Il runtime fermato 15 s sul WP630 (10-11-2026): un errore di rete valeva
// «progetto chiuso», e il viewer mostrava «No active project».
describe("sorvegliante del progetto — runtime che non risponde", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); });

  it("un runtime fermo non è un cambio, e al ritorno chiama onRitorno", async () => {
    const spia = impronta("aaa");
    const avvisato = vi.fn();
    const tornato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000, tornato));
    await tick(0);

    spia.mockRejectedValue(new RuntimeUnavailableError());
    await tick(15_000);
    expect(avvisato).not.toHaveBeenCalled();
    expect(tornato).not.toHaveBeenCalled();

    spia.mockResolvedValue({ sha256: "aaa", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).not.toHaveBeenCalled();
    expect(tornato).toHaveBeenCalledTimes(1);
    await tick(9_000);
    expect(tornato).toHaveBeenCalledTimes(1);
  });

  it("un progetto cambiato durante il fermo si vede al ritorno", async () => {
    const spia = impronta("aaa");
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    spia.mockRejectedValue(new RuntimeUnavailableError());
    await tick(6_000);
    spia.mockResolvedValue({ sha256: "bbb", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledTimes(1);
    expect(avvisato).toHaveBeenCalledWith("bbb");
  });

  // 21-12-2026: the remote screen of a panel out of the cloud tunnel keeps
  // its page and waits, like a runtime that restarts.
  it("a panel out of the tunnel keeps the baseline and calls onRitorno when back", async () => {
    const spia = impronta("aaa");
    const avvisato = vi.fn();
    const tornato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000, tornato));
    await tick(0);
    spia.mockRejectedValue(new PanelOfflineError("plx800"));
    await tick(9_000);
    expect(avvisato).not.toHaveBeenCalled();
    spia.mockResolvedValue({ sha256: "aaa", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).not.toHaveBeenCalled();
    expect(tornato).toHaveBeenCalledTimes(1);
  });

  it("il 503 resta un cambio a null: nessun progetto aperto", async () => {
    const spia = impronta("aaa");
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    spia.mockRejectedValue(new NoProjectError());
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledTimes(1);
    expect(avvisato).toHaveBeenCalledWith(null);
  });

  it("un ricarico fallito non si dà per visto: si richiama al giro dopo", async () => {
    const spia = impronta("aaa");
    let prima = true;
    const avvisato = vi.fn(() => {
      if (prima) { prima = false; return Promise.reject(new RuntimeUnavailableError()); }
      return Promise.resolve();
    });
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    spia.mockResolvedValue({ sha256: "bbb", computed_at_ms: 0 } as never);
    await tick(3_000);
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledTimes(2);
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledTimes(2);
  });

  // rc.30: a write of ours made from another page (the symbol editor's own
  // window), announced through the bridge (test of the rc.29, 23-11-2026).
  it("rebaselineProjectWatcher(): the change that follows is ours, a later one is external", async () => {
    const spia = impronta("aaa");
    const avvisato = vi.fn();
    renderHook(() => useProjectWatcher(avvisato, 3_000));
    await tick(0);
    rebaselineProjectWatcher("symbol-window");
    spia.mockResolvedValue({ sha256: "nostro", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).not.toHaveBeenCalled();
    spia.mockResolvedValue({ sha256: "altrui", computed_at_ms: 0 } as never);
    await tick(3_000);
    expect(avvisato).toHaveBeenCalledWith("altrui");
  });
});

describe("the 401 of a panel that waits for a pairing", () => {
  afterEach(() => { vi.restoreAllMocks(); });

  it("becomes a PairingRequiredError, still an AuthError", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response(
      JSON.stringify({ abbinamento_richiesto: true, error: "abbinamento_richiesto" }), { status: 401 }));
    const e = await api.getProjectFingerprint().catch((x) => x);
    expect(e).toBeInstanceOf(PairingRequiredError);
    expect(e).toBeInstanceOf(AuthError);
  });

  it("a plain 401 stays an AuthError", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(new Response("unauthorized", { status: 401 }));
    const e = await api.getProjectFingerprint().catch((x) => x);
    expect(e).toBeInstanceOf(AuthError);
    expect(e).not.toBeInstanceOf(PairingRequiredError);
  });
});
