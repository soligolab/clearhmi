import { useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { Trans, useTranslation } from "react-i18next";
import i18n from "i18next";
import { editorLocale, NESSUNA_CONFERMA, type EditorAi } from "@/ai/editor";
import { useAppStore } from "@/store";
import { approvaSfondo, ascolta, chiedi, exportConversation, mandaFoto, nuovaConversazione, suConversazioneNuova, type AiChannelApi, type QuestionExtras } from "@/ws/aiStream";
import { pictureForModel } from "@/images/optimize";
import { SymbolSheetCard } from "@/symbols/editor/SymbolSheetCard";
import { blobInBase64 } from "@/ai/fotoDalBrowser";
import { aiErrorText } from "@/ai/errorCodes";
import type { AttachedPhoto, MsgIn, Riga } from "@/types/ai";
import { Icona } from "@/components/Icona";
import { BarraAvviso } from "@/components/BarraAvviso";
import { Markdown } from "@/ai/Markdown";
import { chosenByKey, downloadChatExport } from "@/ai/chatExport";
import { markOwnProjectWrite } from "@/api/client";
import { SymbolStates } from "@/symbols/editor/SymbolStates";
import { FONT_IDE_MONO } from "@/ui/fontIde";

/**
 * La chat dell'assistente di progettazione (T-50).
 *
 * Ricalca `LogPanel`: aperta/chiusa da App, ricordata in localStorage, voce nel
 * menu ☰. È però un cassetto **laterale** e non in basso — una conversazione è
 * alta, non larga.
 *
 * Tre cose sono deliberate e vale la pena dirle:
 *
 *  * **le chiamate a strumento si vedono mentre accadono.** Metà della fiducia
 *    in un assistente è sapere cosa sta guardando; l'altra metà è il diff.
 *  * **il diff non è YAML.** Sono tre elenchi — tag, sorgenti, oggetti in
 *    pagina — perché una proposta che nessuno rilegge davvero passa lo stesso,
 *    ed è il rischio vero di tutta questa funzione.
 *  * **Applica non salva.** Applica allo store: da lì c'è Ctrl+Z, e il disco
 *    aspetta che qualcuno prema Salva.
 *
 * # Lo stesso componente in due posti
 *
 * Questo pannello è il cassetto dell'IDE **e** il contenuto della finestra
 * staccata. La sola differenza è chi calcola il diff e chi applica, e arriva
 * dalla prop `editor`: `editorLocale` (default) parla allo store di questa
 * finestra, `editorViaPonte` chiede alla finestra dell'editor. Nel cassetto
 * dell'IDE non cambia niente.
 */
/** 1234 → "1.2k": la riga risorse deve restare una riga. */
/** Le tracce della chat in console (`console.debug`, livello «Dettagliato»):
 *  il clic, l'invio, la risposta. Nate dagli sfondi del 05-11-2026, quando «Usa
 *  come base» sembrava non rispondere e non si sapeva dove si fosse fermato. */
function traccia(...a: unknown[]): void {
  console.debug("[chat]", ...a);
}

function kTok(n: number): string {
  return n >= 10000 ? `${Math.round(n / 1000)}k`
       : n >= 1000  ? `${(n / 1000).toFixed(1)}k`
       : String(n);
}

export function ChatPanel({ open, onClose, editor = editorLocale, avviso, bloccaInvio, variant = "drawer", channel, title }: {
  open: boolean;
  /** The heading, when it is not the project's assistant. */
  title?: string;
  onClose: () => void;
  /** The conversation (23-11-2026): the project's by default; the symbol
   *  editor passes the one of its symbol. */
  channel?: AiChannelApi;
  /** Chi calcola il diff e chi applica. Default: lo store di questa finestra. */
  editor?: EditorAi;
  /** Riga di avviso extra in testa alla lista (la usa la finestra staccata per
   *  dire che l'editor non risponde). Disabilita anche «Applica», perché in
   *  quello stato non può riuscire. */
  avviso?: string | null;
  /** Disabilita anche il **compositore**, e non solo «Applica».
   *
   *  Sono due stati diversi e vanno tenuti tali: con l'editor assente conviene
   *  poter ancora chiedere qualcosa (una spiegazione non ha bisogno dell'editor)
   *  e solo l'applicazione è impossibile; **senza un progetto aperto** invece gli
   *  strumenti leggerebbero il vuoto, e spendere token per quello è peggio di un
   *  rifiuto. */
  bloccaInvio?: boolean;
  /** `drawer` = cassetto laterale dell'IDE, 380 px fissi. `window` = riempie la
   *  finestra staccata, che la dimensiona il sistema operativo. Stessa scelta di
   *  `LogPanel`, e per la stessa ragione. */
  variant?: "drawer" | "window";
}) {
  const { t } = useTranslation();
  // The project's conversation through the module's functions, as before,
  // each read only when called.
  const ch: AiChannelApi = useMemo(() => channel ?? {
    chiedi: (testo, _symbol, extras) => chiedi(testo, extras),
    approvaSfondo: (id) => approvaSfondo(id),
    mandaFoto: (id, esito) => mandaFoto(id, esito),
    ascolta: (fn) => ascolta(fn),
    nuovaConversazione: () => nuovaConversazione(),
    exportConversation: () => exportConversation(),
    suConversazioneNuova: (fn) => suConversazioneNuova(fn),
  }, [channel]);
  /** A question, with the open symbol when the editor is the symbol editor. */
  const domanda = (testo: string, extras?: QuestionExtras) => ch.chiedi(testo, editor.symbol?.read(), extras);
  // A photo to send with the next question (23-11-2026, both chats): the
  // machine to draw, a panel to copy. Reduced for the model before sending.
  const [photo, setPhoto] = useState<AttachedPhoto | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const attach = async (f: File | undefined) => {
    if (!f) return;
    const p = await pictureForModel(f);
    if (p) setPhoto(p);
    else setRighe((r) => [...r, { tipo: "errore", testo: t("chat.photoUnreadable") }]);
  };
  // Lo store restituisce chiavi `storeErr.*`, non frasi: si traducono qui, nella lingua di adesso.
  const traduciEsito = (m?: string) => (m && m.startsWith("storeErr.") ? t(m) : m);
  const remoteConnected = useAppStore((s) => s.remoteConnected);

  const [righe, setRighe]     = useState<Riga[]>([]);
  const [bozza, setBozza]     = useState("");
  const [attesa, setAttesa]   = useState(false);
  // The green bar «chat exported»: it goes away after 6 seconds.
  const [esportata, setEsportata] = useState(false);
  useEffect(() => {
    if (!esportata) return;
    const id = setTimeout(() => setEsportata(false), 6000);
    return () => clearTimeout(id);
  }, [esportata]);
  // The turn is over and the chat waits for the person (17-11-2026): when the
  // waiting line goes away, nothing else said so, and a model that closed
  // without writing looked like a chat that stopped.
  const [toccaATe, setToccaATe] = useState(false);
  const compositore = useRef<HTMLTextAreaElement>(null);
  // Da quando si aspetta, e da quando il modello ragiona (11-11-2026): fra uno
  // strumento e l'altro la chat mostrava «…» immobili, e sembrava morta. Il
  // ragionamento non si mostra (vedi `pensiero`), ma che ci sia sì.
  const attesaDa = useRef<number | null>(null);
  const pensaDa = useRef<number | null>(null);
  const [, battito] = useState(0);
  useEffect(() => {
    if (!attesa) { attesaDa.current = null; pensaDa.current = null; return; }
    attesaDa.current ??= Date.now();
    const timer = setInterval(() => battito((n) => n + 1), 1000);
    return () => clearInterval(timer);
  }, [attesa]);
  const [stato, setStato]     = useState<{ attivo: boolean; modello: string; motivo?: string | null } | null>(null);
  // Q41 — token della conversazione e saldo dell'account, con la preferenza
  // «nascondi» per-utente nel browser (è una preferenza di chi guarda, non
  // una decisione del progetto — scheda, domanda 5).
  const [risorse, setRisorse] = useState({ input: 0, output: 0, cache: 0 });
  // La spesa della conversazione la somma il server (è lui che fa scattare il
  // tetto): qui si mostra l'ultimo valore che ha mandato.
  const [spesa, setSpesa] = useState<{ speso: number; tetto: number; stimata: boolean } | null>(null);
  const [saldo, setSaldo]     = useState<number | null>(null);
  // Who answers. A local model costs nothing, and «0.00 $ / 10 $» would say
  // nothing: only its tokens are shown (plan 2026-11-17, F3).
  const [fornitore, setFornitore] = useState<string | null>(null);
  // Who chose the provider and whose key answers: said next to the model.
  const [origine, setOrigine] = useState<{ chosenBy: string | null; key: string | null }>({ chosenBy: null, key: null });
  const [mostraRisorse, setMostraRisorse] = useState(() => {
    try { return localStorage.getItem("hmi.chat.risorse") !== "no"; } catch { return true; }
  });
  const toggleRisorse = () => setMostraRisorse((m) => {
    try { localStorage.setItem("hmi.chat.risorse", m ? "no" : "si"); } catch { /* per-sessione */ }
    return !m;
  });
  const fondo = useRef<HTMLDivElement | null>(null);
  // La base scelta mentre il modello sta ancora lavorando: parte a fine turno.
  // Prima il bottone era spento per tutto il turno, senza dirlo, e il clic
  // sembrava perso (collaudo degli sfondi, 05-11-2026).
  const [baseInCoda, setBaseInCoda] = useState<string | null>(null);
  const baseInCodaRef = useRef<string | null>(null);

  /** Approva la base e chiede le varianti: due messaggi, nell'ordine. */
  function mandaBase(id: string) {
    const okApprova = ch.approvaSfondo(id);
    traccia("approva_sfondo", id, okApprova);
    if (!okApprova) {
      setRighe((x) => [...x, { tipo: "errore", testo: t("chat.noConnection") }]);
      return;
    }
    const testo = t("chat.sfondoScelto", { id });
    if (domanda(testo)) {
      setRighe((x) => [...x, { tipo: "utente", testo }]);
      setAttesa(true);
    }
  }

  // Uscita o utente diverso (10-11-2026): conversazione nuova, e quello che
  // era sullo schermo non resta a chi entra dopo. Anche a cassetto chiuso.
  useEffect(() => ch.suConversazioneNuova(() => {
    setRighe([]);
    setAttesa(false);
    baseInCodaRef.current = null;
    setBaseInCoda(null);
    setRisorse({ input: 0, output: 0, cache: 0 });
    setSpesa(null);
  }), [ch]);

  useEffect(() => {
    if (!open) return;
    return ch.ascolta((m: MsgIn) => {
      switch (m.t) {
        case "pronto":
          setStato({ attivo: m.attivo, modello: m.modello, motivo: m.motivo });
          setFornitore(m.fornitore ?? null);
          setOrigine({ chosenBy: m.chosen_by ?? null, key: m.chiave ?? null });
          // Una riconnessione con lo stesso id ritrova la conversazione sul
          // server (10-11-2026): i contatori restano, e la spesa è quella che
          // il tetto sta già contando. Socket nuovo e conversazione nuova:
          // ripartono da zero.
          if (m.ripresa) {
            if (m.speso !== undefined && m.tetto != null) {
              setSpesa((s) => ({ speso: m.speso!, tetto: m.tetto!, stimata: s?.stimata ?? false }));
            }
          } else {
            setRisorse({ input: 0, output: 0, cache: 0 });
            setSpesa(null);
          }
          break;
        case "export":
          downloadChatExport(m.data);
          setEsportata(true);
          break;
        case "risorse":
          if (m.fornitore) setFornitore(m.fornitore);
          setRisorse((r) => ({
            input: r.input + m.input,
            output: r.output + m.output,
            cache: r.cache + m.cache_lettura + m.cache_scrittura,
          }));
          if (m.speso !== undefined && m.tetto !== undefined) {
            setSpesa({ speso: m.speso, tetto: m.tetto, stimata: m.prezzi_noti === false });
          }
          break;
        case "tetto":
          setSpesa({ speso: m.speso, tetto: m.tetto, stimata: false });
          break;
        case "saldo":
          setSaldo(m.disponibile);
          break;
        case "testo":
          pensaDa.current = null;
          setRighe((r) => appendiTesto(r, m.delta));
          break;
        case "pensiero":
          // Il ragionamento non si mostra: è rumore per chi sta disegnando, e
          // mostrarlo invita a leggerlo invece del diff. Si mostra **che** c'è.
          // The first piece switches the line at once, not at the next tick.
          if (pensaDa.current == null) {
            pensaDa.current = Date.now();
            battito((n) => n + 1);
          }
          break;
        case "strumento":
          pensaDa.current = null;
          setRighe((r) => aggiornaStrumento(r, m.nome, m.stato, m.messaggio, m.byte, m.secondi));
          break;
        case "proposta": {
          // Il diff si chiede **adesso**, contro lo stato di adesso, e resta
          // quello. Ricalcolandolo a ogni render, dopo l'applicazione
          // confronterebbe la proposta con sé stessa e direbbe «non cambia
          // niente» — cioè cancellerebbe dallo schermo la cosa che l'utente ha
          // appena approvato.
          //
          // È asincrono perché nella finestra staccata lo calcola l'editor. La
          // riga nasce con `diff: null` («sto calcolando») e diventa un elenco
          // oppure un errore: mai `[]` per un calcolo mancato.
          setRighe((r) => [...r, { tipo: "proposta", msg: m, diff: null }]);
          void editor
            .diff({ id: m.id, motivo: m.motivo, project: m.project, faceplates: m.faceplates,
                    pages: m.pages, impronta: m.impronta, sfondi: m.sfondi, floor_plans: m.floor_plans,
                    replaced_floor_plans: m.replaced_floor_plans })
            .then((diff) => {
              setRighe((r) => r.map((x) =>
                x.tipo === "proposta" && x.msg.id === m.id ? { ...x, diff } : x));
            })
            .catch((e) => {
              setRighe((r) => r.map((x) =>
                x.tipo === "proposta" && x.msg.id === m.id
                  ? { ...x, diff: null, diffErrore: String(e?.message ?? e) }
                  : x));
            });
          break;
        }
        case "errore":
          setRighe((r) => [...r, { tipo: "errore", testo: aiErrorText(m.codice, m.messaggio) }]);
          break;
        case "domande":
          // One answer per question, and one for «how do I go on» with a plan.
          setRighe((r) => [...r, { tipo: "domande", domande: m.domande, piano: m.piano,
            risposte: Array.from({ length: m.domande.length + (m.piano.length ? 1 : 0) }, () => ""), inviate: false }]);
          break;
        case "symbol_proposal":
          setRighe((r) => [...r, { tipo: "symbol_proposal", msg: m }]);
          break;
        case "symbol_sheet":
          setRighe((r) => [...r, { tipo: "symbol_sheet", id: m.id, sheet: m.sheet, confirmed: false }]);
          break;
        case "simbolo":
          // Ridisegnato con lo stesso slug: la miniatura nuova prende il posto
          // della vecchia, così la chat non diventa un album di prove.
          setRighe((r) => [...r.filter((x) => !(x.tipo === "simbolo" && x.slug === m.slug)),
            { tipo: "simbolo", slug: m.slug, nome: (i18n.language ?? "it").startsWith("it") ? m.it : m.en, svg: m.svg }]);
          break;
        case "floor_plan":
          // Redrawn with the same id: the new drawing takes the place of the old one.
          setRighe((r) => [...r.filter((x) => !(x.tipo === "floor_plan" && x.id === m.id)),
            { tipo: "floor_plan", id: m.id, name: m.name, svg: m.svg }]);
          break;
        case "immagine":
          setRighe((r) => [...r, { tipo: "immagine", png: m.png, testo: m.testo }]);
          break;
        case "fotografa":
          // La foto di una pagina web (10-11-2026): la fa il browser, col
          // canvas dell'editor. Nella finestra staccata la chiede all'editor.
          traccia("fotografa", m.id);
          void editor.fotografa(m)
            .then(async (f) => ch.mandaFoto(m.id, { png: await blobInBase64(f.png), avvisi: f.avvisi }))
            .catch((e: unknown) => ch.mandaFoto(m.id, { errore: String((e as Error)?.message ?? e) }));
          break;
        case "sfondo":
          // A photo of the symbol is already in the project's images: our
          // own write, not an external change (29-11-2026).
          if (m.mime) markOwnProjectWrite();
          // Una variante rifatta con la stessa luce prende il posto della vecchia.
          setRighe((r) => [...r.filter((x) => !(x.tipo === "sfondo" && x.id === m.id)),
            { tipo: "sfondo", id: m.id, base: m.base, luce: m.luce, approvata: m.approvata, jpg: m.jpg,
              w: m.w, h: m.h, facing: m.facing, twin_of: m.twin_of, mime: m.mime }]);
          break;
        case "sfondo_approvato":
          traccia("sfondo_approvato", m.id, m.ok);
          // The twin (the other orientation) is chosen with its base.
          if (m.ok) setRighe((r) => r.map((x) => x.tipo === "sfondo" && (x.id === m.id || x.twin_of === m.id)
            ? { ...x, approvata: true } : x));
          break;
        case "risorse_extra":
          setSpesa((s) => s ? { ...s, speso: m.speso } : s);
          break;
        case "fine": {
          traccia("fine", baseInCodaRef.current ?? "");
          setAttesa(false);
          setToccaATe(true);
          compositore.current?.focus();
          const id = baseInCodaRef.current;
          if (id) {
            baseInCodaRef.current = null;
            setBaseInCoda(null);
            mandaBase(id);
          }
          break;
        }
      }
    });
  }, [open, editor, ch]);

  useEffect(() => {
    fondo.current?.scrollIntoView({ behavior: "smooth", block: "end" });
  }, [righe.length, open]);

  if (!open) return null;

  /** Sends a message as the person's: what they typed, or their answers;
   *  with the photo waiting to go, and the extras asked. */
  const manda = (testo: string, extras?: QuestionExtras): boolean => {
    if (!testo || attesa) return false;
    const conFoto = photo ? { ...extras, photo } : extras;
    if (!domanda(testo, conFoto)) {
      setRighe((r) => [...r, { tipo: "errore", testo: t("chat.noConnection") }]);
      return false;
    }
    const preview = photo ? `data:${photo.media_type};base64,${photo.data}` : undefined;
    setPhoto(null);
    setRighe((r) => [...r, { tipo: "utente", testo, photo: preview }]);
    setToccaATe(false);
    setAttesa(true);
    return true;
  };
  const invia = () => { if (manda(bozza.trim() || (photo ? t("chat.photoText") : ""))) setBozza(""); };
  /** «Confirm» on the sheet: it goes with the question, as corrected. */
  const confermaScheda = (indice: number) => {
    const riga = righe[indice];
    if (riga?.tipo !== "symbol_sheet" || riga.confirmed) return;
    if (manda(t("chat.sheetConfirmed"), { sheet: riga.sheet })) {
      setRighe((r) => r.map((x, k) => (k === indice && x.tipo === "symbol_sheet" ? { ...x, confirmed: true } : x)));
    }
  };
  const rispondi = (indice: number) => {
    const riga = righe[indice];
    if (riga?.tipo !== "domande" || riga.inviate) return;
    if (manda(testoRisposte(riga, t))) {
      setRighe((r) => r.map((x, k) => (k === indice && x.tipo === "domande" ? { ...x, inviate: true } : x)));
    }
  };
  const scriviRisposta = (indice: number, n: number, valore: string) =>
    setRighe((r) => r.map((x, k) => (k === indice && x.tipo === "domande"
      ? { ...x, risposte: x.risposte.map((v, j) => (j === n ? valore : v)) } : x)));

  /** `comunque`: senza il controllo dell'impronta, dopo un «il progetto è
   *  cambiato». Rifare la domanda costa minuti e denaro, e a volte il cambio su
   *  disco non tocca niente della proposta (immagini copiate, un salvataggio
   *  da un'altra scheda): lo decide la persona. */
  const applica = async (indice: number, comunque = false) => {
    const riga = righe[indice];
    if (riga?.tipo !== "proposta") return;
    const esito = await editor.applica({
      id: riga.msg.id,
      motivo: riga.msg.motivo,
      project: riga.msg.project,
      pages: riga.msg.pages,
      impronta: comunque ? null : riga.msg.impronta,
      sfondi: riga.msg.sfondi,
      floor_plans: riga.msg.floor_plans,
      faceplates: riga.msg.faceplates,
    });
    setRighe((r) => r.map((x, i) => i !== indice || x.tipo !== "proposta" ? x : {
      ...x,
      esito: esito.ok ? "applicata" : "rifiutata",
      motivoRifiuto: esito.ok ? undefined : esito.motivo,
      // La sentinella del ponte scaduto diventa la frase che dice la verità:
      // un timeout non dimostra che la proposta non sia stata applicata.
      nota: esito.ok ? traduciEsito(esito.avviso)
          : esito.motivo === NESSUNA_CONFERMA ? t("chat.noConfirm")
          : traduciEsito(esito.motivo),
    }));
  };

  /** «Apply» on a drawing proposed for the open symbol: the symbol editor
   *  takes it as one undoable step. */
  const applicaSimbolo = (indice: number) => {
    const riga = righe[indice];
    if (riga?.tipo !== "symbol_proposal") return;
    const esito = editor.symbol
      ? editor.symbol.apply(riga.msg.symbol)
      : { ok: false as const, reason: t("chat.symbolNoEditor") };
    setRighe((r) => r.map((x, i) => i !== indice || x.tipo !== "symbol_proposal" ? x : {
      ...x, esito: esito.ok ? "applicata" : "rifiutata", nota: esito.ok ? undefined : esito.reason,
    }));
  };

  const scartaSimbolo = (indice: number) => {
    setRighe((r) => r.map((x, i) =>
      i !== indice || x.tipo !== "symbol_proposal" ? x : { ...x, esito: "scartata" }));
  };

  const scarta = (indice: number) => {
    setRighe((r) => r.map((x, i) =>
      i !== indice || x.tipo !== "proposta" ? x : { ...x, esito: "scartata" }));
  };

  // The model line: «kimi-k2.7-code · from the project», with the provider and
  // the owner of the key in the tooltip.
  const chiaveOrigine = chosenByKey(origine.chosenBy);
  const titoloModello = stato?.attivo && chiaveOrigine
    ? t("chat.modelTitle", {
        provider: fornitore ?? "-",
        model: stato.modello,
        chosenBy: t(`${chiaveOrigine}Long`),
        key: t(origine.key === "user" ? "chat.keyUser" : "chat.keyProject"),
      })
    : undefined;
  const esporta = () => {
    setEsportata(false);
    if (!ch.exportConversation?.()) {
      setRighe((r) => [...r, { tipo: "errore", testo: t("chat.noConnection") }]);
    }
  };

  return (
    <aside style={variant === "window"
                  ? { ...PANNELLO, width: "100%", borderLeft: "none" }
                  : PANNELLO}>
      <div style={INTESTAZIONE}>
        <strong style={{ fontSize: 12, letterSpacing: 0.5, color: "var(--brand-text, #e2e8f0)" }}>
          {title ?? t("chat.title")}
        </strong>
        <span data-testid="chat-model" title={titoloModello}
              style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)",
                       overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {stato?.modello ?? "…"}
          {chiaveOrigine && <> · {t(chiaveOrigine)}</>}
        </span>
        <div style={{ flex: 1 }} />
        <button style={BTN} data-testid="chat-export" disabled={attesa}
                onClick={esporta} title={t("chat.export")}>⤓</button>
        <button style={BTN} onClick={toggleRisorse}
                title={mostraRisorse ? t("chat.risorseHide") : t("chat.risorseShow")}>◔</button>
        <button style={BTN} onClick={() => { setRighe([]); setAttesa(false); ch.nuovaConversazione(); }} title={t("chat.clear")}>⌫</button>
        <button style={BTN} onClick={onClose} title={t("chat.close")}>✕</button>
      </div>

      {/* Q41 — la riga risorse: token della conversazione (sommati dai frame
          `risorse`, zero chiamate extra) e, dove il fornitore lo espone, il
          saldo dell'account. Presente di default, nascondibile col ◔ in alto:
          il credito è un dato dell'ACCOUNT, non del progetto, e chi allestisce
          un pannello può non volerlo in vista (scheda Q41). */}
      {esportata && (
        <div data-testid="chat-exported" role="status">
          <BarraAvviso tono="successo" icona="✓" stileBottone={BTN} compatta
                       onChiudi={() => setEsportata(false)} titoloChiudi={t("chat.close")}>
            {t("chat.exported")}
          </BarraAvviso>
        </div>
      )}
      {mostraRisorse && (
        <div style={{ display: "flex", gap: 10, alignItems: "baseline",
                      padding: "3px 10px", fontSize: 11,
                      color: "var(--brand-text-subtle, #64748b)",
                      borderBottom: "1px solid var(--brand-surface-2, #1e293b)" }}>
          <span title={t("chat.conversationTokens")}>
            ◔ {kTok(risorse.input)} {t("chat.risorseIn")} · {kTok(risorse.output)} {t("chat.risorseOut")}
            {risorse.cache > 0 && <> · {kTok(risorse.cache)} {t("chat.risorseCache")}</>}
          </span>
          {/* Hidden for a local model while nothing is spent: a symbol drawn
              by a paid provider in the same conversation still shows. */}
          {spesa && !(fornitore === "local" && spesa.speso === 0) && (
            <span title={t("chat.risorseSpesaTitolo")}
                  style={spesa.speso >= spesa.tetto ? { color: "var(--brand-danger, #ef4444)" } : undefined}>
              {spesa.stimata ? "≈ " : ""}{spesa.speso.toFixed(2)} $ / {spesa.tetto.toFixed(0)} $
            </span>
          )}
          <div style={{ flex: 1 }} />
          {saldo !== null && (
            <span title={t("chat.accountBalanceWithTheProvider")}>
              {t("chat.risorseSaldo")} {saldo.toFixed(2)}
            </span>
          )}
        </div>
      )}

      {stato && !stato.attivo && (
        <div style={AVVISO}>{stato.motivo ?? t("chat.inactive")}</div>
      )}

      {/* Lo dice la finestra staccata quando l'editor non risponde o non ha un
          progetto aperto. Rosso e in cima, perché in quello stato «Applica» non
          può funzionare e leggere la conversazione senza saperlo è peggio. */}
      {avviso && (
        <div style={{ ...AVVISO, background: "rgba(239,68,68,0.12)",
                      color: "var(--brand-danger, #ef4444)" }}>
          {avviso}
        </div>
      )}

      {/* Con un runtime remoto collegato è naturale credere che l'assistente
          guardi il dispositivo. Non è così, ed è giusto così: il progetto che si
          sta modificando è quello locale — il deploy ne manda una copia al
          device — quindi l'assistente legge e propone sul locale. Dirlo costa
          una riga; non dirlo lascia credere che stia leggendo l'impianto. */}
      {remoteConnected && (
        <div style={{ ...AVVISO, background: "var(--brand-surface, #131c2e)",
                      color: "var(--brand-text-subtle, #94a3b8)" }}>
          {t("chat.localProject")}
        </div>
      )}

      <div style={LISTA}>
        {righe.length === 0 && (
          <div style={{ color: "var(--brand-text-subtle, #64748b)", fontSize: 12, padding: "12px 10px", lineHeight: 1.6 }}>
            {t("chat.empty")}
            <div style={{ marginTop: 10, fontStyle: "italic", opacity: 0.85 }}>
              {t("chat.example")}
            </div>
          </div>
        )}

        {righe.map((r, i) => {
          if (r.tipo === "utente") {
            return (
              <div key={i} style={BOLLA_UTENTE}>
                {r.photo && <img src={r.photo} alt="" data-testid="chat-user-photo"
                  style={{ display: "block", maxWidth: 160, maxHeight: 120, borderRadius: 4, marginBottom: 4 }} />}
                {r.testo}
              </div>
            );
          }
          if (r.tipo === "symbol_sheet") {
            return (
              <SymbolSheetCard key={i} sheet={r.sheet} confirmed={r.confirmed} disabled={attesa}
                onChange={(sheet) => setRighe((x) => x.map((y, k) => (k === i && y.tipo === "symbol_sheet" ? { ...y, sheet } : y)))}
                onConfirm={() => confermaScheda(i)} />
            );
          }
          if (r.tipo === "assistente") {
            return <div key={i} style={BOLLA_ASSISTENTE} data-testid="chat-assistente"><Markdown text={r.testo} /></div>;
          }
          if (r.tipo === "domande") {
            return <Domande key={i} riga={r} bloccate={attesa} onRisposta={(n, v) => scriviRisposta(i, n, v)} onInvia={() => rispondi(i)} />;
          }
          if (r.tipo === "errore") {
            return <div key={i} style={BOLLA_ERRORE}>{r.testo}</div>;
          }
          if (r.tipo === "symbol_proposal") {
            return (
              <div key={i} style={CARTA} data-testid="chat-symbol-proposal">
                <div style={{ fontSize: 12, fontWeight: 600, color: "var(--brand-text, #e2e8f0)", marginBottom: 6 }}>
                  {r.msg.reason}
                </div>
                <img src={svgComeImmagine(r.msg.svg)} alt="" style={{ width: "100%", maxHeight: 160, objectFit: "contain", marginBottom: 8 }} />
                {!r.esito && <SymbolStates symbol={r.msg.symbol} prefix={`chat-prop-${i}`} />}
                {r.esito ? (
                  <div style={{ fontSize: 11, color: r.esito === "applicata"
                                    ? "var(--brand-success, #22c55e)" : "var(--brand-text-subtle, #64748b)" }}>
                    {t(`chat.outcome.${r.esito}`)}
                    {r.nota ? <div style={{ marginTop: 4, color: "var(--brand-warning, #f59e0b)" }}>{r.nota}</div> : null}
                  </div>
                ) : (
                  <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                    <button style={{ ...BTN_PRIMARIO, opacity: avviso ? 0.5 : 1 }} disabled={!!avviso}
                            data-testid="chat-apply-symbol"
                            onClick={() => applicaSimbolo(i)}>{t("chat.apply")}</button>
                    <button style={BTN} onClick={() => scartaSimbolo(i)}>{t("chat.discard")}</button>
                  </div>
                )}
                <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", marginTop: 6 }}>
                  {t("chat.symbolApplyNote")}
                </div>
              </div>
            );
          }
          if (r.tipo === "simbolo") {
            return (
              <div key={i} style={CARTA_SIMBOLO} title={`prj:${r.slug}`}>
                <img src={svgComeImmagine(r.svg)} alt="" style={{ width: 72, height: 60, objectFit: "contain" }} />
                <div>
                  <div style={{ fontSize: 12, color: "var(--brand-text, #e2e8f0)" }}>{r.nome}</div>
                  <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)" }}>
                    {t("chat.bozzaSimbolo")} · prj:{r.slug}
                  </div>
                </div>
              </div>
            );
          }
          if (r.tipo === "floor_plan") {
            // The flat drawing of a floor plan: wide, so the image over its caption.
            return (
              <div key={i} data-testid="chat-floor-plan" style={{ ...CARTA_SIMBOLO, flexDirection: "column", alignItems: "stretch" }}>
                <img src={svgComeImmagine(r.svg)} alt="" style={{ width: "100%", borderRadius: 4, background: "#e2e8f0" /* fixed-colour: the paper the drawing was made for */ }} />
                <div>
                  <div style={{ fontSize: 12, color: "var(--brand-text, #e2e8f0)" }}>{r.name}</div>
                  <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)" }}>
                    {t("chat.floorPlanDraft")} · {r.id}
                  </div>
                </div>
              </div>
            );
          }
          if (r.tipo === "sfondo") {
            // Uno sfondo generato. Sotto una base c'è «Usa come base»: è la
            // persona che sceglie, e senza la sua scelta le varianti di luce non
            // partono (regola dei due passi, 04-11-2026).
            const src = `data:${r.mime ?? "image/jpeg"};base64,${r.jpg}`;
            const usa = () => {
              if (attesa) {
                traccia("approva_sfondo:coda", r.id);
                baseInCodaRef.current = r.id;
                setBaseInCoda(r.id);
                return;
              }
              mandaBase(r.id);
            };
            const gemella = !!r.twin_of;
            const misura = r.w && r.h
              ? t("chat.sfondoMisura", { w: r.w, h: r.h,
                  verso: t(r.facing === "portrait" ? "chat.versoPortrait" : "chat.versoLandscape") })
              : null;
            return (
              <div key={i} style={{ margin: gemella ? "2px 10px 4px 28px" : "4px 10px" }} data-testid={`sfondo-${r.id}`}>
                <a href={src} target="_blank" rel="noreferrer">
                  <img src={src} alt={r.id}
                       style={{ width: "100%", borderRadius: 4, border: "1px solid var(--brand-surface-2, #1e293b)" }} />
                </a>
                <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 11, flexWrap: "wrap",
                              color: "var(--brand-text-subtle, #64748b)" }}>
                  <span>{gemella ? t("chat.sfondoGemella", { id: r.id })
                    : r.base ? t("chat.sfondoBase", { id: r.id }) : t("chat.sfondoVariante", { id: r.id, luce: r.luce ?? "" })}</span>
                  {misura && <span data-testid={`sfondo-misura-${r.id}`}>{misura}</span>}
                  {gemella && r.base && !r.approvata && <span>{t("chat.sfondoGemellaNota")}</span>}
                  {r.base && !gemella && (r.approvata
                    ? <span style={{ color: "var(--brand-success, #22c55e)" }}>✓ {t("chat.sfondoApprovato")}</span>
                    : baseInCoda === r.id
                      ? <span data-testid={`base-in-coda-${r.id}`}><Icona emoji="⏳" /> {t("chat.sfondoInCoda")}</span>
                      : <button style={BOTTONE_PICCOLO} onClick={usa}
                                data-testid={`usa-base-${r.id}`}>{t("chat.usaComeBase")}</button>)}
                </div>
              </div>
            );
          }
          if (r.tipo === "immagine") {
            // L'istantanea che il modello sta guardando: un clic la apre a
            // grandezza piena.
            const src = `data:image/png;base64,${r.png}`;
            return (
              <a key={i} href={src} target="_blank" rel="noreferrer" title={r.testo ?? ""}
                 style={{ display: "block", margin: "4px 10px" }}>
                <img src={src} alt={t("chat.istantanea")}
                     style={{ width: "100%", borderRadius: 4, border: "1px solid var(--brand-surface-2, #1e293b)" }} />
              </a>
            );
          }
          if (r.tipo === "strumento") {
            const icona = r.stato === "errore" ? "✗" : r.stato === "fatto" ? "✓"
              : <span style={PUNTINO_VIVO}>●</span>;
            return (
              <div key={i} style={{ ...RIGA_STRUMENTO,
                    color: r.stato === "errore" ? "var(--brand-danger, #ef4444)"
                                                : "var(--brand-text-subtle, #64748b)" }}>
                {icona} {r.nome}{r.messaggio ? ` — ${r.messaggio}` : ""}
                {r.stato === "scrivo" && r.byte != null
                  ? ` — ${t("chat.toolWriting", avanzamento(r.byte, r.secondi ?? 0))}` : ""}
              </div>
            );
          }
          return (
            <Proposta key={i} riga={r} bloccato={!!avviso}
                      onApplica={() => applica(i)} onApplicaComunque={() => applica(i, true)}
                      onScarta={() => scarta(i)} />
          );
        })}
        {attesa && (() => {
          const ora = Date.now();
          const secondi = (da: number | null) => Math.floor((ora - (da ?? ora)) / 1000);
          const tempo = (da: number | null) => avanzamento(0, secondi(da)).tempo;
          return (
            // Shown for the whole turn, tool rows in progress included: a
            // turn that ends silent must not look like a chat that stopped.
            <div style={RIGA_ATTESA} data-testid="chat-attesa">
              <span className="sws-chat-sparkle" style={SCINTILLA} aria-hidden>✻</span>
              <span>
                {pensaDa.current != null
                  ? <Trans i18nKey="chat.thinking" values={{ tempo: tempo(pensaDa.current) }}
                           components={{ dots: <Puntini /> }} />
                  : <Trans i18nKey="chat.waitingModel" values={{ tempo: tempo(attesaDa.current) }}
                           components={{ dots: <Puntini /> }} />}
              </span>
            </div>
          );
        })()}
        {!attesa && toccaATe && (
          <div style={RIGA_TOCCA_A_TE} data-testid="chat-tocca-a-te">✓ {t("chat.yourTurn")}</div>
        )}
        <style>{`@keyframes hmi-pulsa { 0%, 100% { opacity: 0.25; } 50% { opacity: 1; } }
          @keyframes hmi-sparkle { 0% { transform: rotate(0deg) scale(1); opacity: 0.7; }
            50% { transform: rotate(180deg) scale(1.15); opacity: 1; }
            100% { transform: rotate(360deg) scale(1); opacity: 0.7; } }
          @keyframes hmi-dot { 0%, 80%, 100% { opacity: 0.15; } 40% { opacity: 1; } }
          .sws-chat-sparkle { animation: hmi-sparkle 2.4s ease-in-out infinite; }
          .sws-chat-dot { animation: hmi-dot 1.4s ease-in-out infinite; }`}</style>
        <div ref={fondo} />
      </div>

      <div style={COMPOSITORE}>
        {photo && (
          <div style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}
               data-testid="chat-photo-waiting">
            <img src={`data:${photo.media_type};base64,${photo.data}`} alt="" style={{ height: 36, borderRadius: 3 }} />
            {t("chat.photoWaiting")}
            <button style={{ ...BTN, marginLeft: "auto" }} onClick={() => setPhoto(null)} title={t("chat.photoRemove")}>✕</button>
          </div>
        )}
        <input ref={fileInput} type="file" accept="image/jpeg,image/png,image/webp" hidden data-testid="chat-photo-input"
          onChange={(e) => { void attach(e.target.files?.[0]); e.target.value = ""; }} />
        <textarea
          ref={compositore}
          value={bozza}
          onChange={(e) => setBozza(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); invia(); }
          }}
          placeholder={t("chat.placeholder")}
          rows={3}
          style={TESTO_INPUT}
          disabled={bloccaInvio || (stato != null && !stato.attivo)}
        />
        <div style={{ display: "flex", gap: 6 }}>
          <button style={BTN} onClick={() => fileInput.current?.click()} title={t("chat.photoAttach")}
                  disabled={attesa || bloccaInvio} data-testid="chat-photo-attach">📎</button>
          <button style={{ ...BTN_PRIMARIO, flex: 1, opacity: attesa || bloccaInvio || !(bozza.trim() || photo) ? 0.5 : 1 }}
                  disabled={attesa || bloccaInvio || !(bozza.trim() || photo)} onClick={invia}>
            {attesa ? t("chat.working") : t("chat.send")}
          </button>
        </div>
      </div>
    </aside>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// La proposta e il suo diff
// ─────────────────────────────────────────────────────────────────────────────

function Proposta({ riga, bloccato, onApplica, onApplicaComunque, onScarta }: {
  riga: Extract<Riga, { tipo: "proposta" }>;
  /** L'editor non è raggiungibile: si legge, ma non si applica. */
  bloccato?: boolean;
  onApplica: () => void;
  onApplicaComunque: () => void;
  onScarta: () => void;
}) {
  const { t } = useTranslation();
  const diff = riga.diff;
  const nuovi = (riga.msg.giudizio?.rilievi ?? []).filter((x) => !x.preesistente);

  return (
    <div style={CARTA}>
      <div style={{ fontSize: 12, fontWeight: 600, color: "var(--brand-text, #e2e8f0)", marginBottom: 6 }}>
        {riga.msg.motivo}
      </div>

      {/* I simboli disegnati che entrano nel progetto: si giudicano guardandoli. */}
      {(riga.msg.simboli?.length ?? 0) > 0 && (
        <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginBottom: 8 }}>
          {riga.msg.simboli!.map((s) => (
            <div key={s.symbol_id ?? s.slug} title={s.symbol_id ?? `prj:${s.slug}`} style={{ textAlign: "center", width: 76 }}>
              <img src={svgComeImmagine(s.svg)} alt="" style={{ width: 72, height: 56, objectFit: "contain" }} />
              <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", overflow: "hidden",
                            textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{s.it}</div>
            </div>
          ))}
        </div>
      )}

      {/* Tre casi, e tenerli distinti è il punto: `null` senza errore = si sta
          calcolando; `null` con errore = **non lo sappiamo**; `[]` = nessuna
          modifica. Collassare i primi due sul terzo direbbe «questa proposta non
          cambia niente» davanti a una proposta che cambia il progetto. */}
      {diff === null ? (
        <div style={{ fontSize: 12, color: riga.diffErrore ? "var(--brand-danger, #ef4444)"
                                                           : "var(--brand-text-subtle, #64748b)" }}>
          {riga.diffErrore ? t("chat.diffUnavailable", { err: riga.diffErrore }) : t("chat.diffWorking")}
        </div>
      ) : diff.length === 0 ? (
        <div style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>{t("chat.noChanges")}</div>
      ) : (
        <ul style={{ margin: "0 0 8px", paddingLeft: 16, fontSize: 12, lineHeight: 1.6,
                     color: "var(--brand-text-muted, #94a3b8)" }}>
          {diff.map((d, i) => (
            <li key={i}>
              <span style={{ color: d.verso === "+" ? "var(--brand-success, #22c55e)"
                                   : d.verso === "-" ? "var(--brand-danger, #ef4444)"
                                                     : "var(--brand-warning, #f59e0b)" }}>
                {d.verso}
              </span>{" "}
              {d.testo}
              {/* Il diff riga per riga, che c'è solo per le voci di codice.
                  «funzione modificata» non dice se è stata aggiunta una riga o
                  riscritta da capo, e chi approva non ha modo di accorgersi che
                  metà del corpo è sparita. */}
              {d.righe && d.righe.length > 0 && (
                <pre style={CODICE}>
                  {d.righe.map((r, k) => (
                    <div key={k} style={{
                      color: r.verso === "+" ? "var(--brand-success, #22c55e)"
                           : r.verso === "-" ? "var(--brand-danger, #ef4444)"
                                             : "var(--brand-text-subtle, #64748b)",
                      background: r.verso === "+" ? "rgba(34,197,94,0.10)"
                                : r.verso === "-" ? "rgba(239,68,68,0.10)" : "transparent",
                      whiteSpace: "pre-wrap", wordBreak: "break-word",
                    }}>
                      {r.verso}{r.testo || " "}
                    </div>
                  ))}
                </pre>
              )}
              {d.righeNota && (
                <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)",
                              marginTop: 2 }}>
                  {d.righeNota}
                </div>
              )}
            </li>
          ))}
        </ul>
      )}

      {nuovi.length > 0 && (
        <div style={{ marginBottom: 8 }}>
          {nuovi.map((x, i) => (
            <div key={i} style={{ fontSize: 11, lineHeight: 1.5,
                  color: x.severity === "error" ? "var(--brand-danger, #ef4444)"
                                                : "var(--brand-warning, #f59e0b)" }}>
              {x.severity === "error" ? "✗" : "!"} {x.path} — {x.message}
            </div>
          ))}
        </div>
      )}

      {riga.esito ? (
        <div style={{ fontSize: 11, color: riga.esito === "applicata"
                          ? "var(--brand-success, #22c55e)" : "var(--brand-text-subtle, #64748b)" }}>
          {t(`chat.outcome.${riga.esito}`)}
          {riga.nota ? <div style={{ marginTop: 4, color: "var(--brand-warning, #f59e0b)" }}>{riga.nota}</div> : null}
          {riga.motivoRifiuto === "storeErr.projectChanged" && (
            <div style={{ marginTop: 6 }}>
              <button style={{ ...BTN, opacity: bloccato ? 0.5 : 1 }} disabled={bloccato}
                      onClick={onApplicaComunque}>{t("chat.applyAnyway")}</button>
              <div style={{ marginTop: 4, color: "var(--brand-text-subtle, #64748b)" }}>
                {t("chat.applyAnywayHint")}
              </div>
            </div>
          )}
        </div>
      ) : (
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          {/* Disabilitato col **motivo** nel titolo, non nascosto: un pulsante
              che spariesce lascia credere che la proposta sia già stata gestita. */}
          <button style={{ ...BTN_PRIMARIO, opacity: bloccato ? 0.5 : 1 }}
                  disabled={bloccato}
                  title={bloccato ? t("chat.applyBlocked") : undefined}
                  onClick={onApplica}>{t("chat.apply")}</button>
          <button style={BTN} onClick={onScarta}>{t("chat.discard")}</button>
        </div>
      )}
      <div style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)", marginTop: 6 }}>
        {t("chat.applyNote")}
      </div>
    </div>
  );
}

// `riassumi` vive in `@/ai/riassunto`: da quando la chat può stare in una
// finestra separata, quel calcolo lo fa la finestra dell'editor e non deve
// passare per un componente React. Vedi `@/ai/editor`.

// ─────────────────────────────────────────────────────────────────────────────

/** Un SVG compilato dal runtime come `src` di un'immagine: dentro un `<img>`
 *  non esegue niente, e i gradienti e i `<use>` funzionano. */
function svgComeImmagine(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const CARTA_SIMBOLO: CSSProperties = {
  display: "flex", gap: 10, alignItems: "center", margin: "4px 10px", padding: "6px 8px",
  borderRadius: 6, background: "var(--brand-surface-2, #1e293b)",
};

function appendiTesto(righe: Riga[], delta: string): Riga[] {
  const ultima = righe[righe.length - 1];
  if (ultima?.tipo === "assistente") {
    return [...righe.slice(0, -1), { tipo: "assistente", testo: ultima.testo + delta }];
  }
  return [...righe, { tipo: "assistente", testo: delta }];
}

/** Uno strumento che passa da «eseguo» a «fatto» aggiorna la sua riga invece
 *  di aggiungerne una: altrimenti una conversazione di dieci strumenti diventa
 *  venti righe di rumore. */
export function aggiornaStrumento(righe: Riga[], nome: string, stato: string, messaggio?: string,
                                  byte?: number, secondi?: number): Riga[] {
  const nuova: Riga = { tipo: "strumento", nome, stato, messaggio, byte, secondi };
  for (let i = righe.length - 1; i >= 0; i--) {
    const r = righe[i];
    if (r.tipo !== "strumento") break;
    if (r.nome === nome && r.stato !== "fatto" && r.stato !== "errore") {
      const copia = [...righe];
      copia[i] = nuova;
      return copia;
    }
  }
  return [...righe, nuova];
}

/** «38 kB · 2:14»: quanto ha scritto il modello e da quanto. Serve a dire che
 *  sta lavorando: una proposta su sei pagine sono minuti di silenzio, e la chat
 *  ferma su «… valida» sembrava morta (11-11-2026). */
export function avanzamento(byte: number, secondi: number): { kb: string; tempo: string } {
  const m = Math.floor(secondi / 60);
  const s = String(secondi % 60).padStart(2, "0");
  return { kb: String(Math.max(1, Math.round(byte / 1024))), tempo: `${m}:${s}` };
}

// ── Stili, sulla falsariga di LogPanel ───────────────────────────────────────

const PANNELLO: React.CSSProperties = {
  width: 380,
  flexShrink: 0,
  background: "var(--brand-bg, #0b1220)",
  borderLeft: "1px solid var(--brand-surface-2, #334155)",
  display: "flex",
  flexDirection: "column",
  overflow: "hidden",
};

const INTESTAZIONE: React.CSSProperties = {
  display: "flex", alignItems: "center", gap: 6, padding: "6px 8px",
  background: "var(--brand-bg, #0f172a)",
  borderBottom: "1px solid var(--brand-surface-2, #334155)", flexShrink: 0,
};

const LISTA: React.CSSProperties = {
  flex: 1, overflowY: "auto", padding: "8px 10px",
  display: "flex", flexDirection: "column", gap: 8,
};

const COMPOSITORE: React.CSSProperties = {
  borderTop: "1px solid var(--brand-surface-2, #334155)", padding: 8,
  display: "flex", flexDirection: "column", gap: 6, flexShrink: 0,
};

const TESTO_INPUT: React.CSSProperties = {
  background: "var(--brand-bg, #0f172a)", color: "var(--brand-text, #e2e8f0)",
  border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4,
  padding: "6px 8px", fontSize: 12, fontFamily: "inherit", resize: "vertical",
};

const BTN: React.CSSProperties = {
  background: "var(--brand-surface, #1e293b)", color: "var(--brand-text, #e2e8f0)",
  border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 4,
  padding: "4px 10px", fontSize: 12, cursor: "pointer",
};

const BTN_PRIMARIO: React.CSSProperties = { ...BTN, background: "var(--hmi-accent, #1d4ed8)", color: "var(--hmi-on-accent, #fff)" };
const BOTTONE_PICCOLO: React.CSSProperties = { ...BTN_PRIMARIO, padding: "2px 8px", fontSize: 11, marginLeft: "auto" };

/** The person on the right, in a bubble of the brand's colour; the assistant
 *  on the left, full text with a bar (20-11-2026, the maintainer: «c'è poca
 *  distinzione tra il testo dell'assistente e quello dell'utente»). */
const BOLLA_UTENTE: React.CSSProperties = {
  alignSelf: "flex-end", maxWidth: "85%",
  background: "color-mix(in srgb, var(--hmi-accent, #1d4ed8) 28%, var(--brand-surface, #1e293b))",
  border: "1px solid color-mix(in srgb, var(--hmi-accent, #1d4ed8) 55%, transparent)",
  borderRadius: "12px 12px 3px 12px", padding: "7px 11px", fontSize: 12.5, lineHeight: 1.5,
  color: "var(--brand-text, #e2e8f0)", whiteSpace: "pre-wrap", wordBreak: "break-word",
};

const BOLLA_ASSISTENTE: React.CSSProperties = {
  alignSelf: "stretch", fontSize: 12.5, lineHeight: 1.6, wordBreak: "break-word",
  color: "var(--brand-text, #e2e8f0)",
  borderLeft: "2px solid var(--brand-accent, #38bdf8)", padding: "2px 0 0 10px",
};

const BOLLA_ERRORE: React.CSSProperties = {
  fontSize: 12, lineHeight: 1.5, color: "var(--brand-danger, #ef4444)",
  border: "1px solid var(--brand-danger, #ef4444)", borderRadius: 6, padding: "6px 8px",
};

/** Il puntino che pulsa: la chat è viva anche quando i kB crescono piano. */
const PUNTINO_VIVO: React.CSSProperties = {
  color: "var(--brand-accent, #38bdf8)", animation: "hmi-pulsa 1.2s ease-in-out infinite",
};

/** The waiting line, as coding agents in a terminal show it: a sparkle that turns, the phrase
 *  with an ellipsis that runs, the time. Bigger than the tool rows and not
 *  monospace: it is the one sign that the turn is still alive. */
const RIGA_ATTESA: React.CSSProperties = {
  display: "flex", alignItems: "center", gap: 6, padding: "2px 0",
  fontSize: 12.5, color: "var(--brand-text-muted, #94a3b8)",
};

const SCINTILLA: React.CSSProperties = {
  display: "inline-block", fontSize: 15, lineHeight: 1,
  color: "var(--brand-accent, #38bdf8)",
};

/** «Your turn»: the line that closes a turn, quieter than the waiting one. */
const RIGA_TOCCA_A_TE: React.CSSProperties = {
  fontSize: 11.5, padding: "4px 0", color: "var(--brand-text-subtle, #64748b)",
};

/** The animated ellipsis of the waiting line: three dots lighting in turn. */
function Puntini() {
  return (
    <span aria-hidden>
      {[0, 0.2, 0.4].map((delay) => (
        <span key={delay} className="sws-chat-dot" style={{ animationDelay: `${delay}s` }}>.</span>
      ))}
    </span>
  );
}

const RIGA_STRUMENTO: React.CSSProperties = {
  fontSize: 11, fontFamily: FONT_IDE_MONO,
  color: "var(--brand-text-subtle, #64748b)",
};

const AVVISO: React.CSSProperties = {
  fontSize: 11, lineHeight: 1.5, padding: "6px 10px",
  background: "rgba(245,158,11,0.12)", color: "var(--brand-warning, #f59e0b)",
  borderBottom: "1px solid var(--brand-surface-2, #334155)",
};

const CARTA: React.CSSProperties = {
  border: "1px solid var(--brand-surface-2, #334155)", borderRadius: 6,
  padding: "8px 10px", background: "var(--brand-surface, #1e293b)",
};

const CODICE: React.CSSProperties = {
  margin: "4px 0 2px",
  padding: "4px 6px",
  maxHeight: 240,
  overflow: "auto",
  fontSize: 11,
  lineHeight: 1.45,
  fontFamily: FONT_IDE_MONO,
  background: "var(--brand-bg, #0f172a)",
  border: "1px solid var(--brand-surface-2, #334155)",
  borderRadius: 4,
};

/** The answers to `fai_domande`, as the message the assistant reads next. */
function testoRisposte(r: Extract<Riga, { tipo: "domande" }>, t: (k: string) => string): string {
  const voce = (domanda: string, i: number) => `- ${domanda} → ${r.risposte[i]?.trim() || t("chat.domande.decidiTu")}`;
  const righe = r.domande.map((d, i) => voce(d.testo, i));
  if (r.piano.length) righe.push(voce(t("chat.domande.comeProcedo"), r.domande.length));
  return `${t("chat.domande.risposte")}\n${righe.join("\n")}`;
}

/** The questions of the assistant before it works (20-11-2026): likely answers
 *  to click, a field for one's own, and, for a big job, the steps it would
 *  split it into and how to go on. */
function Domande({ riga, bloccate, onRisposta, onInvia }: {
  riga: Extract<Riga, { tipo: "domande" }>; bloccate: boolean;
  onRisposta: (n: number, valore: string) => void; onInvia: () => void;
}) {
  const { t } = useTranslation();
  const spento = riga.inviate || bloccate;
  const voci = [
    ...riga.domande,
    ...(riga.piano.length ? [{ testo: t("chat.domande.comeProcedo"), scelte: [t("chat.domande.tutto"), t("chat.domande.unPasso")] }] : []),
  ];
  return (
    <div style={{ ...CARTA, display: "flex", flexDirection: "column", gap: 8, opacity: riga.inviate ? 0.75 : 1 }} data-testid="chat-domande">
      <div style={{ fontWeight: 700, fontSize: 12 }}>{t("chat.domande.titolo")}</div>
      {riga.piano.length > 0 && (
        <div style={{ fontSize: 12 }}>
          <div style={{ color: "var(--brand-text-muted, #94a3b8)", marginBottom: 2 }}>{t("chat.domande.piano")}</div>
          <ol style={{ margin: 0, paddingLeft: 18 }}>{riga.piano.map((p, i) => <li key={i}>{p}</li>)}</ol>
        </div>
      )}
      {voci.map((d, n) => (
        <div key={n} style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 12 }} data-testid={`chat-domanda-${n}`}>
          <span>{d.testo}</span>
          {d.scelte.length > 0 && (
            <div style={{ display: "flex", gap: 4, flexWrap: "wrap" }}>
              {d.scelte.map((c) => {
                const scelta = riga.risposte[n] === c;
                return (
                  <button key={c} type="button" disabled={spento} aria-pressed={scelta}
                    style={{ ...BTN, padding: "2px 8px", fontSize: 11, borderRadius: 10,
                      ...(scelta ? { background: "var(--hmi-accent, #1d4ed8)", color: "var(--hmi-on-accent, #fff)" } : {}) }}
                    onClick={() => onRisposta(n, c)}>{c}</button>
                );
              })}
            </div>
          )}
          <input style={{ ...TESTO_INPUT, resize: undefined }} value={riga.risposte[n] ?? ""} disabled={spento}
            data-testid={`chat-risposta-${n}`} placeholder={t("chat.domande.risposta")}
            onChange={(e) => onRisposta(n, e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter" && !spento) { e.preventDefault(); onInvia(); } }} />
        </div>
      ))}
      <div style={{ display: "flex", justifyContent: "flex-end" }}>
        {riga.inviate
          ? <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>{t("chat.domande.inviate")}</span>
          : <button type="button" style={BTN_PRIMARIO} disabled={spento} data-testid="chat-rispondi" onClick={onInvia}>{t("chat.domande.rispondi")}</button>}
      </div>
    </div>
  );
}
