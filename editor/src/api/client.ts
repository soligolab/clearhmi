import type { FirewallView, Op as FirewallOp } from "@/firewall/core";
import type {
  AlarmDef,
  BucketSample,
  AlarmEvent,
  AlarmState,
  AuditEntry,
  AuditVerifyReport,
  BrowseDirsResponse,
  CustomSymbol,
  DescrizioneSimbolo,
  SimboloCompilato,
  DatastoreConfig,
  DatastoreStats,
  StatoRitenzione,
  FaceplateDef,
  FileReport,
  ReportDef,
  EnergyConfig,
  ReportElenco,
  Cornice,
  CorniceInElenco,
  FaceplateInElenco,
  FunctionDef,
  GlobalScriptDef,
  HaBrowsedEntity,
  HistoryMeasures,
  HistoryStats,
  LogEvent,
  LogFileEntry,
  MqttBrowseRequest,
  ModbusApplySetupRequest,
  ModbusApplySetupResponse,
  ModbusMessaInServizioRequest,
  ModbusMessaInServizioResponse,
  ModbusTestReadRequest,
  ModbusTestReadResponse,
  MqttBrowseResponse,
  NotificationConfig,
  SmtpConfig,
  PageLayoutConfig,
  PannelloConfig,
  OpcUaBrowseRequest,
  OpcUaBrowseResponse,
  OpcUaCertEntry,
  OpcUaDetectEuromapRequest,
  OpcUaEuromapDetection,
  OpcUaHistoricalSample,
  OpcUaHistoryRequest,
  ProjectInfo,
  ProjectListEntry,
  ProjectTargetKind,
  Sample,
  SourceDef,
  StatoSorgente,
  PorteSeriali,
  ElencoCatalogo,
  VoceCatalogo,
  XyPoint,
  RecipeApplyEvent,
  RecipeApplyResult,
  RecipeDef,
  RecipeSummary,
  ShelvedAlarm,
  SynopticPage,
  LanguageTable,
  TagDef,
  TemplateEntry,
  AiConfig,
  AiPriceList,
  AiSpending,
  MyAiKey,
  MyAiPreferences,
  ScopoIa,
  ScopoIaCfg,
  ConfigTraduzione,
  TypeDef,
  TagRename,
} from "@/types";
import { prefissoGateway, prefissoSchermo } from "./prefisso";
import { corniceAPagina } from "@/cornici/modello";
import type { Planimetria } from "@/planimetrie/modello";
import type { AiErrorCode } from "@/ai/errorCodes";
import { faceplateAPagina } from "@/faceplate/modello";
import i18n from "i18next";

/** The answer of `POST /api/remote/connect`. */
export interface RemoteConnectResult {
  ok: boolean; error?: string; nota?: string; azione?: string;
  /** What `error` or `nota` says, as a code with a sentence in the language
   *  files (`remoteConnect.<codice>`, 29-11-2026): the runtime wrote these
   *  sentences in Italian, also in an IDE in English. */
  codice?: string;
  /** L'impronta SHA-256 del certificato del dispositivo, solo su https.
   *  Si mostra perché la fiducia al primo contatto era muta: l'impronta
   *  entrava nell'archivio prima ancora che il codice di abbinamento
   *  venisse chiesto (decisione del 23-10-2026). */
  impronta?: string;
  /** `true` se è stata memorizzata adesso: l'unico momento in cui vale la
   *  pena guardare lo schermo del pannello. */
  impronta_nuova?: boolean;
}

/** The sentence of `codice` in the language of the IDE, in place of the
 *  runtime's: in `error` when the connection failed, in `nota` when it worked.
 *  An unknown code keeps the runtime's sentence. */
export function remoteConnectTradotto(r: RemoteConnectResult, url: string, username?: string): RemoteConnectResult {
  if (!r.codice || !i18n.exists(`remoteConnect.${r.codice}`)) return r;
  const testo = i18n.t(`remoteConnect.${r.codice}`, { url, username: username ?? "" });
  return r.ok ? { ...r, nota: testo } : { ...r, error: testo };
}

/** A refusal the runtime sends as `{ code, … }` with a sentence in the language
 *  files (`apiError.<code>`): shown translated, not as the server's raw English
 *  with «API /api/…: 422» in front (collaudo of 2.26.0-rc.23, 21-11-2026: a
 *  function parameter called `state`). Anything else stays as before. */
export function erroreTradotto(bodyText: string): string | null {
  try {
    const v = JSON.parse(bodyText) as Record<string, unknown>;
    const code = typeof v?.code === "string" ? v.code : null;
    if (!code || !i18n.exists(`apiError.${code}`)) return null;
    return i18n.t(`apiError.${code}`, v as Record<string, string>);
  } catch {
    return null;
  }
}

/** The refusal of an answer read with a raw `fetch` (uploads, PNGs): the body
 *  translated when it carries a `code`, the full space for example
 *  (`quota_spazio`, 18-12-2026), otherwise `altrimenti(body)`. Before, those
 *  calls showed the raw JSON, or took the 409 of a full space for «exists». */
async function rifiutoDaRisposta(res: Response, altrimenti: (body: string) => string): Promise<Error> {
  let body = "";
  try { body = await res.text(); } catch { /* ignore */ }
  return new Error(erroreTradotto(body) ?? altrimenti(body));
}

import { pannelloCollegato } from "./pannello";

/** Le chiamate che toccano l'**impianto** — scoperte dei protocolli, prove di
 *  collegamento, certificati OPC-UA — le fa il pannello collegato, che lo vede
 *  (25-10-2026, piano 2026-10-25-impianto-dal-dispositivo). Con un pannello
 *  collegato `/api/X` diventa `/api/remote/X`; nel cloud senza pannello si dice
 *  cosa fare invece di cercare dal VPS, che l'impianto non lo vede; in locale
 *  senza pannello resta com'era, sulla macchina dell'IDE. */
/** One bucket of energy: `start_ms` is the start in the local time of the panel. */
export interface EnergyBucket { start_ms: number; kwh_in: number; kwh_out?: number; covered_s?: number }
export interface EnergySeries {
  node: string; grain: string; buckets: EnergyBucket[];
  children?: { id: string; name: string; buckets: EnergyBucket[] }[];
  unattributed?: EnergyBucket[];
}
export interface EnergyBreakdown {
  node: string; kwh_in: number; kwh_out: number; covered_s: number;
  children: { id: string; name: string; kwh: number }[]; unattributed: number | null;
}
/** The totals of a period by role; a role the project does not have is `null`. */
export interface EnergySummary {
  house: number; grid_import: number | null; grid_export: number | null; production: number | null;
  storage_charge: number | null; storage_discharge: number | null;
  self_consumption: number | null; self_sufficiency_pct: number | null;
}
function energyQuery(q: Record<string, string | number | boolean | undefined>): string {
  return new URLSearchParams(Object.entries(q).filter(([, v]) => v !== undefined)
    .map(([k, v]) => [k, String(v)])).toString();
}

export function suImpianto<T>(path: string, init?: RequestInit): Promise<T> {
  if (pannelloCollegato()) return request<T>(path.replace(/^\/api\//, "/api/remote/"), init);
  if (prefissoGateway()) return Promise.reject(new Error(i18n.t("impianto.nessunPannello")));
  return request<T>(path, init);
}

// Runtime URL resolution order (ARCH-002):
//
//   1. localStorage `hmi.runtimeBaseUrl` — nessuna UI la scrive più (vedi sotto
//      e `setForceLocalApi`); resta letta, quindi vale per chi la imposta a mano
//      e per i bundle che non forzano same-origin, cioè il **viewer**.
//   2. `VITE_RUNTIME_URL` env var — build-time default for dev workflows
//      that always target a fixed remote runtime.
//   3. Empty string → same-origin (Vite proxy in dev, single-binary in
//      production where the runtime itself serves the SPA).
//
// Read on every request so a localStorage change takes effect on the next call.
const RUNTIME_BASE_URL_KEY = "hmi.runtimeBaseUrl";

// When true, all API calls use same-origin (ignoring localStorage and VITE_RUNTIME_URL).
//
// Chiamata dai due entry point che servono l'IDE e la sua finestra dei log
// (`admin-main.tsx`, `log-main.tsx`), così la gestione dei progetti punta sempre
// al server locale. **Non** dal viewer (`main.tsx`), che quindi onora il punto 1.
//
// Conseguenza da tenere a mente: nell'IDE il punto 1 è morto per costruzione. È
// la ragione per cui la scheda «Connetti runtime remoto» della WelcomeScreen non
// ha mai funzionato ed è stata rimossa.
let _forceLocalApi = false;
export function setForceLocalApi(v: boolean) { _forceLocalApi = v; }

/** Vero solo nei bundle IDE (`admin-main.tsx`/`log-main.tsx`/`chat-main.tsx`),
 *  dove same-origin è per costruzione la porta admin. Il viewer operatori
 *  (`main.tsx`) non forza mai il local API: sta sulla porta viewer, e le
 *  rotte `admin_routes` (es. `/api/audit`, F7 parte B) lì non esistono —
 *  origin diversa dello stesso processo, non un problema di permessi.
 *  Usarlo per nascondere ciò che chiamerebbe una rotta admin da un contesto
 *  che non può raggiungerla, invece di scoprirlo da un 404 a runtime. */
export function isAdminBundle(): boolean { return _forceLocalApi; }

export function getBaseUrl(): string {
  // Sotto il gateway il prefisso vince su tutto, `_forceLocalApi` compreso:
  // quello dice «stessa origine», e `/p/<azienda>/<progetto>` è la stessa
  // origine — è solo il punto in cui, su quell'origine, vive questo progetto.
  // Lo schermo di un pannello aperto dal cloud (29-10-2026): stessa regola, col
  // suo prefisso. Le API sono quelle del pannello, attraverso il tunnel.
  const pre = prefissoGateway() || prefissoSchermo();
  if (pre) return pre;
  if (_forceLocalApi) return "";
  if (typeof window !== "undefined") {
    try {
      const v = window.localStorage.getItem(RUNTIME_BASE_URL_KEY);
      if (v) return v.replace(/\/$/, "");
    } catch { /* ignore */ }
  }
  return (import.meta.env.VITE_RUNTIME_URL as string | undefined) ?? "";
}

export function getRuntimeBaseUrl(): string {
  return getBaseUrl();
}

// Qui c'era `setRuntimeBaseUrl(url)`, che scriveva la chiave sopra. È stata
// tolta con la scheda «Connetti runtime remoto» della WelcomeScreen: era il suo
// unico chiamante, e in questo bundle non poteva funzionare (vedi
// `_forceLocalApi` sopra). Un setter esportato e mai chiamato non è neutro —
// invita chi lo trova a rifare la stessa strada.
//
// Collegare un runtime remoto si fa in Configurazione → Istanza → Device → Connessione → Connetti,
// che passa dal server: `POST /api/remote/connect` tiene il token nel processo
// locale invece che nel browser, e abilita deploy e relay dei dati vivi.

// Session token cache. Set by `setAuthToken` on login / store hydration;
// read on every `request()` call so that protected routes carry the
// Bearer header. Kept here (not in the Zustand store) so `api.*` can be
// called from non-React contexts and so tests can swap it cleanly.
let TOKEN: string | null = null;
export function setAuthToken(token: string | null) { TOKEN = token; }
export function getAuthToken(): string | null { return TOKEN; }

export class AuthError extends Error {
  /** Il motivo, quando il 401 viene da un **altro** runtime e lo dice
   *  (02-11-2026): «abbina un pannello» dal cloud riceveva dal pannello
   *  `credenziali_admin`, e il messaggio diventava solo «unauthorized» — i campi
   *  utente e password non comparivano mai. */
  constructor(dettaglio?: string) {
    super(dettaglio ? `unauthorized — ${dettaglio}` : "unauthorized");
    this.name = "AuthError";
  }
}

/** A 401 that says the panel waits for a pairing (`abbinamento_richiesto`):
 *  it has no users, because it has no project. On the viewer this means «no
 *  project», not «log in» (26-11-2026, collaudo on the PLX800: after «Delete
 *  project on the runtime» the monitor kept the old synoptic with frozen
 *  values). A subclass, so every `instanceof AuthError` stays true. */
/** The `error` of that 401, as the runtime writes it (`abbinamento.rs`). */
const PAIRING_REQUIRED = ["abbinamento", "richiesto"].join("_");

export class PairingRequiredError extends AuthError {
  constructor(dettaglio?: string) {
    super(dettaglio);
    this.name = "PairingRequiredError";
  }
}

/** The `error` of the 403 a panel gives to a user without «Remote access»
 *  who calls from outside its networks (`router.rs`, phase L1 of the remote
 *  link, 18-12-2026). */
const REMOTE_ACCESS_DENIED = ["accesso", "remoto", "negato"].join("_");

/** From outside the panel's networks, a user without «Remote access»: the
 *  password was right, the place is not. A subclass of `AuthError`, so the
 *  viewer and the IDE treat it as «log in again», with its own message. */
export class RemoteAccessDeniedError extends AuthError {
  constructor() {
    super(REMOTE_ACCESS_DENIED);
    this.name = "RemoteAccessDeniedError";
  }
}

/** The runtime is not reachable (network error, or proxy returned 502/504).
 *  Distinct from AuthError so the UI can show "start the runtime" rather than
 *  "wrong password". */
export class RuntimeUnavailableError extends Error {
  constructor() {
    super("runtime unavailable");
    this.name = "RuntimeUnavailableError";
    // Notifica app-level (vedi certWatcher/App.tsx): quando la SPA punta a un
    // runtime remoto HTTPS self-signed non ancora accettato, ogni fetch dal
    // browser fallisce così. L'evento arma un watcher che rileva quando il
    // runtime torna raggiungibile (cert accettato in un'altra tab, host
    // tornato su) e invita a ricaricare la pagina — senza questo l'IDE
    // "sembra rotto" finché l'utente non ricarica di sua iniziativa.
    try { window.dispatchEvent(new CustomEvent("hmi:runtime-unreachable")); } catch { /* SSR/test */ }
  }
}

/** Segnala che **noi** abbiamo cambiato il progetto attivo (aperto, creato,
 *  importato o chiuso), cosi' i sorveglianti possono rifissare la loro linea di
 *  base invece di leggere il cambio come una modifica esterna.
 *
 *  Perche' sta qui e non nei punti di chiamata: i modi di cambiare progetto sono
 *  otto, sparsi fra WelcomeScreen, ConfigView, MainMenu e App. Un elenco di otto
 *  punti da ricordare e' un elenco che prima o poi diverge — ed e' esattamente la
 *  classe di difetto che questo evento ripara: il banner «il progetto sul runtime
 *  e' cambiato (deploy o modifica esterna)» compariva appena si creava un
 *  progetto, perche' la guardia esistente in `App.tsx` copriva solo i
 *  *salvataggi* (`saveStatus === "ok"`) e una creazione non passa da li'.
 *
 *  Qui invece non si puo' dimenticare: chiunque cambi progetto passa da questo
 *  client, quindi passa da questa funzione. */
function segnalaCambioProgettoNostro(path?: string): void {
  // `detail.path`: the symbol editor's own window forwards some of its writes
  // to the IDE by path (test of the rc.29, 23-11-2026).
  try { window.dispatchEvent(new CustomEvent("hmi:project-switched", path ? { detail: { path } } : undefined)); } catch { /* SSR/test */ }
}

/** A write on the project that did not go through this client: the photos of
 *  the symbol assistant, saved in `images/` by the chat's server as they
 *  arrive (29-11-2026, session 3 of the plan). Without it the watcher saw an
 *  external change at every photo («the project on the runtime changed»). */
export function markOwnProjectWrite(): void {
  segnalaCambioProgettoNostro("/api/project/images");
}

/** Le scritture che questo client fa sul progetto attivo: `project.yaml`
 *  (`/api/project/…`), le pagine, le pagine di boot, i faceplate, le ricette.
 *  Non `/api/projects/…` (plurale): quelle cambiano progetto e hanno il loro
 *  segnale.
 *
 *  Not the lock's heartbeat (`/api/project/lock`, `/lock/release`): it writes
 *  nothing in the project, as the server knows (`project_lock.rs`), and every
 *  15 s it re-fixed the baseline, hiding a real external change for up to one
 *  polling period. The photos of the symbol assistant are saved by the chat's
 *  server, not by this client: the chat calls `markOwnProjectWrite` (29-11-2026;
 *  until then «Genera foto», `/api/symbols/ai/photo`, was listed here). */
const SCRITTURE_SUL_PROGETTO = /^\/api\/(project\/(?!lock(?:\/|$|\?))|synoptics|boot-pages|faceplates|cornici|planimetrie|recipes)/;

/** Ogni scrittura riuscita sul progetto fatta **da questo client** rifissa la
 *  baseline del sorvegliante, qui e non nei punti di chiamata.
 *
 *  Il 20-09-2026 il pannello proprietà di pagina salvò `page_layout` senza dire
 *  niente al sorvegliante: l'impronta di `project.yaml` cambiò, comparve «il
 *  progetto sul runtime è cambiato», e «Ricarica» buttò una pagina Home non
 *  ancora salvata. Era il terzo incidente della stessa famiglia (dopo le schede
 *  di Configurazione e «Migra i testi»): ogni volta un punto di chiamata che si
 *  era dimenticato di segnalare. Un elenco di punti da ricordare diverge; un
 *  solo posto no. */
function segnalaScritturaNostra(path: string, metodo: string | undefined): void {
  if (!metodo || metodo.toUpperCase() === "GET") return;
  if (!SCRITTURE_SUL_PROGETTO.test(path)) return;
  segnalaCambioProgettoNostro(path);
}

/** Server signals an authenticated user must change their password before
 *  reaching any non-self-service endpoint. The runtime returns 403 with
 *  `{ error: "password_change_required" }`; the UI lifts the
 *  ChangePasswordScreen in response. */
export class PasswordChangeRequiredError extends Error {
  constructor() { super("password change required"); this.name = "PasswordChangeRequiredError"; }
}

/** Server returned 503 — no project is currently open.
 *  The WelcomeScreen should be shown so the user can pick or create one. */
/** Q30: il salvataggio è stato rifiutato perché `project.yaml` è cambiato da
 *  quando lo si è caricato — un'altra scheda, un altro IDE, uno script.
 *
 *  È un rifiuto e non un errore di rete: sul disco non è stato scritto niente,
 *  e il lavoro di chi ha salvato prima è intatto. Chi la riceve deve offrire di
 *  ricaricare, non di ritentare: ritentare con gli stessi dati vecchi
 *  prenderebbe lo stesso rifiuto. */
export class ProjectChangedError extends Error {
  constructor(msg?: string) {
    super(msg ?? i18n.t("errors.projectChangedWhileWorking"));
    this.name = "ProjectChangedError";
  }
}

export class NoProjectError extends Error {
  constructor() { super("no active project"); this.name = "NoProjectError"; }
}

/** The cloud gateway answered 503 «this panel is not connected through the
 *  tunnel now» (21-12-2026). It is not a NoProjectError and must not extend
 *  it: the project is open, only the panel is away (no network, or off), and
 *  it comes back by itself. Before, a plx800 without network gave «No active
 *  project» on the Viewer button. `panel` is `null` when the answer does not
 *  say which panel. */
export class PanelOfflineError extends Error {
  constructor(readonly panel: string | null) {
    super(panel ? i18n.t("errors.panelOffline", { panel }) : i18n.t("errors.panelOfflineNoName"));
    this.name = "PanelOfflineError";
  }
}

/** The event of a PanelOfflineError, with `{ panel }`: the status of the
 *  connected panel follows at once, without waiting for its poll. */
export const PANEL_OFFLINE_EVENT = "hmi:panel-offline";

/** The machine code of the gateway (`tunnel/gateway.rs`, `PANEL_OFFLINE`). */
const PANEL_OFFLINE = "panel_offline";

/** Is `body` the answer «panel not connected»? The panel name, `null` when
 *  the answer does not give it, `undefined` when the body says something
 *  else. It also reads the body inside the 502 of our runtime («Il
 *  dispositivo ha risposto 503 …: <body>»). Exported for the tests. */
export function panelOfflineIn(body: string, path: string): string | null | undefined {
  let panel: string | null = null;
  let offline = body.includes(`"${PANEL_OFFLINE}"`);
  try {
    const v = JSON.parse(body) as Record<string, unknown>;
    if (v?.code === PANEL_OFFLINE || v?.error === PANEL_OFFLINE) offline = true;
    if (offline && typeof v.panel === "string") panel = v.panel;
  } catch { /* plain text */ }
  // The text of the gateways up to 2.29.0-dev.4, which send no code: «il
  // pannello «X» non è collegato» (/dev/, /screen/, ticket), «il pannello non
  // è collegato adesso» (rename). Remove when no gateway is older than the
  // code (added 21-12-2026). The runtime's own 503s never say this.
  const testo = /pannello(?: «([^»]+)»)? non (?:è )?collegato/.exec(body);
  if (testo) {
    offline = true;
    panel = panel ?? testo[1] ?? null;
  }
  if (!offline) return undefined;
  if (panel) return panel;
  const dalPercorso = /^\/api\/pannelli\/([^/]+)\//.exec(path)?.[1];
  return dalPercorso ? decodeURIComponent(dalPercorso) : null;
}

function panelOffline(panel: string | null): PanelOfflineError {
  try { window.dispatchEvent(new CustomEvent(PANEL_OFFLINE_EVENT, { detail: { panel } })); } catch { /* SSR/test */ }
  return new PanelOfflineError(panel);
}

/** An image of the project with this name exists already (409): the caller
 *  asks whether to replace it or keep both (19-11-2026, the image library). */
export class ImageExistsError extends Error {
  constructor(readonly imageName: string) { super(`image ${imageName} exists`); this.name = "ImageExistsError"; }
}

/** An entry of the company's symbol library (`symbol_library.rs`). */
export interface LibraryEntry {
  slug: string;
  version: string;
  updated_by: string;
  updated_ms: number;
  images: string[];
  symbol: DescrizioneSimbolo;
}

/** An image of the project (`GET /api/project/images`). The size in pixels
 *  when the server can read it (PNG, JPEG, SVG). */
export interface ProjectImage {
  name: string;
  size_bytes: number;
  width?: number | null;
  height?: number | null;
}

/** Login returned 429 Too Many Requests. `retryAfterSecs` is the value of
 *  the Retry-After header (defaults to 60 if the header is absent). */
/** La password è giusta, ma l'indirizzo non è ancora confermato: chi si è
 *  registrato da solo deve prima scrivere il codice ricevuto per posta
 *  (30-10-2026). Il server lo dice solo a password giusta. */
export class DaConfermareError extends Error {
  constructor() {
    super("address not confirmed yet");
    this.name = "DaConfermareError";
  }
}

/** The credentials are right, but the account is not usable: it waits for the
 *  approval, or it is suspended (07-12-2026). */
export class AccountHeldError extends Error {
  constructor(public suspended: boolean) {
    super("account not approved");
    this.name = "AccountHeldError";
  }
}

export class RateLimitedError extends Error {
  retryAfterSecs: number;
  constructor(secs: number) {
    super("rate limited");
    this.name = "RateLimitedError";
    this.retryAfterSecs = secs;
  }
}

export type UserRole = "Viewer" | "Operator" | "Supervisor" | "Admin";

/** Q51: `GET /api/build/stato`. `repo` vero solo quando il runtime gira da un
 *  checkout del repo (c'è `scripts/package.sh`): è il fatto da cui l'editor
 *  decide se mostrare gli strumenti di sviluppo (build, deploy binario). */
export interface BuildStato { repo: boolean }

// ── Q52: sondaggio del dispositivo e tabella dei dispositivi in rete ──────────
export type EsitoControllo = "ok" | "avviso" | "errore";
export interface ControlloDispositivo {
  id: string;
  esito: EsitoControllo;
  titolo: string;
  dettaglio: string;
  rimedio: string | null;
}
export type VarianteImmagine = "latest-arm64" | "latest-arm64-generic" | "latest-amd64";
export interface SondaggioDispositivo {
  ok_ssh: boolean;
  chiave_host_cambiata: boolean;
  /** sshpass presente sul PC dell'editor: senza, la password viene ignorata. */
  sshpass: boolean;
  dispositivo: {
    hostname: string; arch: string; os: { name: string; version: string };
    kernel: string; utente: string; uid: number | null;
  } | null;
  controlli: ControlloDispositivo[];
  variante_immagine: VarianteImmagine | null;
  sws: { installato: boolean; versione: string | null; immagine: string | null; attivo: boolean | null; data_path: string | null };
  pronto: boolean;
  /** Righe di ssh quando il collegamento non è riuscito. */
  diagnostica: string[];
}
export interface DispositivoRete {
  hostname: string;
  indirizzo: string;
  servizi: string[];
  sws: { presente: boolean; versione: string | null; container: string | null; admin_url: string | null };
}

/** Riepilogo di un pannello abbinato al cloud (fetta E dell'abbinamento). */
export interface PannelloCloud {
  nome: string;
  url: string;
  collegato: boolean;
  /** Abbinato ma ancora senza utenti: li porterà il primo progetto. */
  senza_utenti?: boolean | null;
  hostname?: string | null;
  versione?: string | null;
  arch?: string | null;
  progetto?: string | null;
}

export interface DiscoveredRuntime {
  name: string;
  /** Hostname mDNS pulito (es. "tc620-a-p3-c6-0a1b2c.local", senza punto
   *  finale) — stabile nel tempo a differenza dell'IP. Usare per campi
   *  risolti lato server (es. Host SSH); admin_url/viewer_url restano
   *  IP-based apposta, risolti dal browser dove il supporto .local è
   *  incoerente. */
  hostname: string;
  admin_url: string;
  viewer_url: string;
  version: string | null;
  /** Motore del container (`podman`, `docker`, o `container` generico) quando il
   *  runtime gira in un container. `null` quando gira nativo sull'host **o**
   *  quando è più vecchio di questa proprietà: i due casi non si distinguono,
   *  quindi l'assenza non va mostrata come "nativo". */
  container: string | null;
  /** Pannello raggiunto attraverso il tunnel del gateway (IDE nel cloud,
   *  10-10-2026): l'URL è `<gateway>/dev/<pannello>`, niente host SSH. Assente
   *  nella ricerca in rete locale e sui runtime più vecchi. */
  tunnel?: boolean;
}

/** Un avviso sullo stato del runtime. Rispecchia `Avviso` in
 *  `hmi-web/src/system.rs`: se cambia lì, cambia qui. */
export interface AvvisoRuntime {
  /** `errore` = qualcosa che credi attivo non lo è. `avviso` = funziona, ma non
   *  come sembra. */
  gravita: "errore" | "avviso";
  /** Dove guardare, in forma leggibile. */
  dove: string;
  messaggio: string;
  /** Cosa fare. Senza, l'avviso dice solo che qualcosa non va. */
  rimedio: string;
}

/** Com'è andata l'installazione dell'immagine di boot sul dispositivo (T-72 F5).
 *  Gemello di `boot_image::BootImageStato` in `hmi-web`. */
/** Gemelli di `aggiornamento_finestra` in `hmi-web` (Fase 2). */
export interface OrologioPannello { locale: string; utc: string; scostamento: string }
export interface ApprovazioneFinestra { versione: string; quando_ms: number }
export interface PilotaFinestra { giorni: number[]; ora: string }
export interface VistaFinestra {
  programma: { approvazione?: ApprovazioneFinestra; pilota?: PilotaFinestra; ultimo_esito?: string };
  orologio: OrologioPannello;
  approvazione_alle: OrologioPannello | null;
  pilota_alle: OrologioPannello | null;
}
export interface RichiestaFinestra {
  approvazione: ApprovazioneFinestra | { versione: string; giorno: "oggi" | "domani" | number; ora: string } | null;
  pilota: PilotaFinestra | null;
}

/** Gemello di `aggiornamento_esito::Evento` (Fase 3). */
export interface EventoAggiornamento {
  id: number;
  da: string;
  a: string | null;
  esito: "riuscito" | "non_riuscito";
}

/** Gemello di `system::TlsStatus`: se il TLS è acceso, e se il browser del
 *  pannello si fida del nostro certificato (26-10-2026). La proposta col
 *  certificato del dispositivo è stata ritirata insieme a quella strada. */
export interface StatoTls { enabled: boolean; fiducia_browser: boolean }

/** Gemelli di `hmi_core::prestazioni` (26-10-2026, piano «dove se ne va il tempo»). */
export interface VocePrestazioni {
  nome: string;
  n: number;
  somma_ms: number;
  max_ms: number;
  /** Un conteggio per secchio, soglie in `SOGLIE_PRESTAZIONI_MS` più «oltre». */
  secchi: number[];
}
export interface RiassuntoPrestazioni {
  intervallo_s: number;
  voci: VocePrestazioni[];
}
export interface Prestazioni {
  runtime: RiassuntoPrestazioni;
  viewer: RiassuntoPrestazioni | null;
  viewer_eta_s: number | null;
}
export const SOGLIE_PRESTAZIONI_MS = [1, 2, 4, 8, 16, 33, 66];

/** Gemelli di `certificati::Inventario` in `hmi-web` (25-10-2026). */
export interface DettagliCertificato {
  soggetto: string;
  emittente: string;
  nomi: string[];
  valido_dal_ms: number;
  valido_al_ms: number;
  impronta: string;
}
export interface RigaImpronta { chiave: string; impronta: string; visto_il_ms: number }
export interface ArchivioImpronte { disponibile: boolean; righe: RigaImpronta[] }
export interface CertificatoFile { file: string; stato: "trusted" | "rejected" | "own"; dettagli: DettagliCertificato | null }
export interface InventarioCertificati {
  tls: DettagliCertificato | null;
  dispositivi: ArchivioImpronte;
  mqtt: ArchivioImpronte;
  viewer_lvgl: ArchivioImpronte;
  opcua_client: { sorgente: string; certificati: CertificatoFile[] }[];
  opcua_server: CertificatoFile[] | null;
  ssh: { known_hosts: string[]; chiave_progetto: string | null };
}

/** The three channels as the API names them (`POST /api/update/channel`). */
export type UpdateChannelName = "stable" | "test" | "dev";

/** Gemello di `aggiornamento::StatoAggiornamento` in `hmi-web`. */
export interface StatoAggiornamento {
  versione: string;
  immagine: string | null;
  canale: "stabile" | "prova" | "sviluppo" | "fissata" | "archivio" | "sconosciuto";
  /** The channel chosen from the IDE that waits for a version higher than the
   *  one that runs (25-11-2026): `disponibile` is that channel's. */
  canale_scelto?: "stabile" | "prova" | "sviluppo";
  /** The runtime knows `POST /api/update/channel` (from 2.27.0): an older
   *  panel answers 404, so the IDE shows the choice only when this is true. */
  cambio_canale?: boolean;
  disponibile: string | null;
  errore: string | null;
  /** Cosa cambia, letto dalle etichette delle immagini da attraversare: una
   *  voce per versione, dalla più vecchia alla più nuova. Assente su un
   *  dispositivo con immagini costruite prima della decisione 42. */
  novita?: NovitaVersione[];
  /** L'ultimo aggiornamento concluso (Fase 3). */
  evento?: EventoAggiornamento;
  /** Le Novità della versione che gira, quando c'è un esito da mostrare. */
  novita_installata?: NovitaVersione;
  /** Un aggiornamento chiesto e non ancora concluso: l'esito arriva fra poco. */
  in_corso?: boolean;
  /** «Ignora questa versione» dato dallo schermo del pannello, ricordato dal
   *  runtime (24-10-2026: il kiosk in incognito perde il `localStorage`). */
  versione_ignorata?: string;
  /** The version cap of the platform (26-11-2026): the panel does not go
   *  above it, and `disponibile` never does. */
  cap?: string;
  /** The channel has a higher version, but it is above the cap. */
  above_cap?: string;
}

/** `GET /api/update/versions` (26-11-2026): the versions the panel can be
 *  fixed to, ascending, from the one that runs up to the cap. */
export interface UpdateVersions {
  running: string;
  arch: string;
  versions: string[];
  cap: string | null;
  /** Per channel (not the image's own): the version behind its moving tag, and
   *  whether choosing it installs that version now (28-11-2026). Missing on an
   *  older panel, or for a channel the registry did not answer for. */
  channels?: Partial<Record<UpdateChannelName, { version: string; now: boolean }>>;
}

/** Gemello di `aggiornamento::NovitaVersione`. */
export interface NovitaVersione {
  versione: string;
  /** Le Novità in italiano (NOVITA.yaml). */
  testo: string;
  /** Gli avvisi di compatibilità, che vanno in cima e chiedono attenzione. */
  compatibilita?: string;
  /** Le stesse in inglese; assenti nelle immagini costruite prima del 28-09-2026. */
  testo_en?: string;
  compatibilita_en?: string;
}

/** Le Novità nella lingua dell'interfaccia (decisione 57): l'inglese se
 *  l'interfaccia è inglese e c'è, altrimenti l'italiano. */
export function novitaNellaLingua(n: NovitaVersione, lingua: string): { testo: string; compatibilita: string } {
  const en = lingua.startsWith("en");
  return {
    testo: (en && n.testo_en) || n.testo,
    compatibilita: (en && n.compatibilita_en) || n.compatibilita || "",
  };
}

/**
 * The rcs of one release carry the whole block of that release (decision 56),
 * and the block only grows: the newest version of the same release says
 * everything the older ones said. Twin of `senza_ripetizioni` in
 * `hmi-web/src/aggiornamento.rs`, repeated here because the list comes from
 * the panel, which may still run a version that doesn't collapse it
 * (22-11-2026: the 2.26.0 warnings five times, rc.24 to rc.28).
 */
export function novitaRaccolte(voci: NovitaVersione[] | undefined): NovitaVersione[] {
  const base = (v: string) => v.split("-")[0];
  const fuori: NovitaVersione[] = [];
  for (const n of voci ?? []) {
    const prec = fuori[fuori.length - 1];
    if (prec && ((prec.testo === n.testo && (prec.compatibilita ?? "") === (n.compatibilita ?? ""))
      || base(prec.versione) === base(n.versione))) {
      fuori[fuori.length - 1] = n;
    } else {
      fuori.push(n);
    }
  }
  return fuori;
}

/** Gemello di `display_target::StatoDisplay` in `hmi-web`. */
export interface StatoDisplay {
  voluto: string;
  /** `web`, `lvgl`, `ripiego_lvgl`, `configurazione`, `indeciso`, `non_supportato`, `errore`. */
  esito: string;
  messaggio: string | null;
  codesys_url_override: boolean | null;
  quando: string;
}

export interface BootImageStato {
  /** `installato`, `non_supportato`, `nessuna_immagine`, `fabbrica`, `errore`. */
  esito: string;
  sha256?: string | null;
  quando?: string | null;
  /** `assoluto` = si appoggia a un comportamento non documentato del launcher. */
  percorso?: string | null;
  messaggio?: string | null;
  /** Lo SHA-256 (o `none`) chiesto per ultimo dal runtime. */
  richiesta?: string | null;
}

/** Il quadlet che viaggia (02-10-2026): `GET /api/system` → `quadlet`. */
/** Dopo un aggiornamento (03-10-2026): la domanda — confermare, rimandare,
 *  tornare indietro — l'ultima pulizia delle immagini e l'ultimo ritorno. */
export interface DomandaConferma {
  /** La versione di prima: quella a cui «ritorna» riporta. */
  da: string;
  a: string;
  /** C'è l'istantanea dei dati: il ritorno riporta anche quelli. */
  istantanea: boolean;
  istantanea_quando_ms: number | null;
  /** Quante immagini toglierebbe «Conferma e pulisci». */
  da_togliere: number;
}

export interface PuliziaImmagini {
  quando_ms: number;
  tolte: { id: string; nomi: string; byte: number }[];
  liberati_byte: number;
  istantanea_tolta: boolean;
}

export interface RitornoVersione {
  quando_ms: number;
  esito: string;
  scartata: string;
  dati: boolean;
  motivo?: string | null;
}

export interface StatoConferma {
  domanda: DomandaConferma | null;
  pulizia_al_prossimo_avvio: boolean;
  ultima_pulizia: PuliziaImmagini | null;
  ultimo_ritorno: RitornoVersione | null;
  in_corso: string | null;
}

export type SceltaConferma = "pulisci" | "dopo_riavvio" | "piu_tardi" | "ritorna";

export interface StatoQuadlet {
  /** Versione installata (la più bassa fra runtime e viewer); null = non leggibile. */
  installata: number | null;
  /** Versione dei quadlet dell'immagine che gira. */
  attesa: number | null;
  da_aggiornare: boolean;
  si_puo_aggiornare: boolean;
  motivo: string | null;
  ultimo_esito: { esito: "in_corso" | "riuscito" | "non_riuscito"; da: number; a: number; quando_ms: number } | null;
}

/** OpenPLC sul pannello (30-10-2026): se risponde, e l'ultima installazione
 *  chiesta dall'IDE. Assente fuori da un pannello in container. */
export interface StatoOpenplc {
  risponde: boolean;
  si_puo_installare: boolean;
  ultimo_esito: { esito: "in_corso" | "riuscito" | "non_riuscito"; messaggio: string; quando_ms: number } | null;
}

export interface SystemStatus {
  runtime_version: string;
  /** The panel's time zone (IANA name), when the system says it: the pages show
   *  their times in it (`canvas/panelTime.ts`). Missing on runtimes before 2.28.0-dev.23. */
  panel_time_zone?: string;
  /** The panel's offset from UTC now, in minutes: the fallback without the name. */
  panel_utc_offset_min?: number;
  /** La revisione git da cui e stato compilato il binario, o «sconosciuta». */
  runtime_git?: string;
  /** Quando il binario e stato scritto su disco (mtime dell'eseguibile). */
  runtime_build_ms?: number | null;
  /** Quando e stato scritto il bundle che questo runtime servirebbe ADESSO.
   *  Confrontandolo con la data incisa nella pagina in esecuzione si vede se
   *  il browser ne sta servendo una vecchia. Vedi `@/versione`. */
  spa_build_ms?: number | null;
  /** Opzionale: un runtime più vecchio, o senza le unit di installazione, non lo manda. */
  boot_image?: BootImageStato | null;
  /** L'ultima commutazione dello schermo del pannello (Fase 4, 29-09-2026). */
  display?: StatoDisplay | null;
  /** La configurazione del servizio (i quadlet) del pannello rispetto a quella
   *  dell'immagine che gira (02-10-2026). Assente fuori da un container. */
  quadlet?: StatoQuadlet | null;
  openplc?: StatoOpenplc | null;
  /** firewalld runs on the device (26-11-2026); absent on an older runtime. */
  firewall?: boolean;
  conferma_aggiornamento?: StatoConferma | null;
  uptime_s: number;
  /** Q52 (dal 2.7.2): architettura del binario (`aarch64`, `x86_64`), nome
   *  della macchina, motore del container o null se nativo. Opzionali perché
   *  un runtime più vecchio non li manda. */
  arch?: string;
  hostname?: string;
  container?: string | null;
  /** `"runtime"` = questa istanza ha un viewer operatori, quindi il progetto che
   *  si sta modificando è quello dell'impianto in servizio e il salvataggio ne
   *  ricarica sorgenti e allarmi. `"ide"` = istanza di sola progettazione, il
   *  progetto è una cartella locale che il dispositivo riceve al deploy.
   *  Opzionale perché `/api/remote/system` può rilanciare la risposta di un
   *  runtime più vecchio, che non ha il campo. */
  mode?: "ide" | "runtime";
  active_project: string | null;
  /** `<azienda>/<nome>` del progetto aperto, `-` per l'azienda implicita.
   *  Dentro l'editor e l'unico modo di sapere a quale azienda appartiene
   *  quello che si sta modificando: l'elenco iniziale ce l'ha, l'editor no. */
  active_project_riferimento?: string | null;
  project_saved_by: string | null;
  project_needs_update: boolean;
  tag_count: number;
  source_count: number;
  sources_running: boolean;
  /** Q33: l'acquisizione è **armata**, cioè l'operatore non ha premuto Stop.
   *
   *  È questo che il pallino di testata deve mostrare, non `sources_running`:
   *  quello è un effetto (`source_count > 0`) e non un'intenzione, quindi un
   *  progetto senza sorgenti si presentava come fermo, e un impianto fermo
   *  tornava «in marcia» appena un salvataggio riavviava le sorgenti.
   *
   *  Opzionale: un runtime anteriore alla correzione non lo manda, e in quel
   *  caso si ripiega su `sources_running` invece di affermare qualcosa. */
  armed?: boolean;
  /** Gli avvisi correnti: «il runtime non sta facendo quello che credi».
   *  Calcolati dallo stato reale a ogni chiamata, quindi spariscono da sé
   *  quando la causa non c'è più. Opzionale: un runtime più vecchio non li
   *  manda, e in quel caso non si mostra niente invece di inventare. */
  avvisi?: AvvisoRuntime[];
  /** Il server ha utenti definiti, quindi pretende un login. Serve a
   *  distinguere «non sei autenticato» da «qui non serve autenticarsi»: senza
   *  utenti il runtime apre tutte le rotte, e i controlli riservati a chi può
   *  configurare sparivano perché il ruolo era `null`. Opzionale per lo stesso
   *  motivo di `armed`. */
  auth_required?: boolean;
  alarm_active_count: number;
  historian_samples: number;
  cpu_usage_pct: number;
  mem_used_mb: number;
  mem_total_mb: number;
  disk_used_gb: number;
  disk_total_gb: number;
}

export interface UserSummary {
  username: string;
  role: UserRole;
  must_change_password: boolean;
  created_at_ms: number;
  updated_at_ms: number;
  /** null = use system default, 0 = never expires, n = n seconds */
  session_ttl_secs: number | null;
  /** Zones this user can access. Empty = all zones. */
  allowed_zones: string[];
  /** The name pages show (`{{user.name}}`, 22-11-2026). */
  display_name?: string;
  /** «Remote access»: the user may sign in from outside the panel's
   *  networks (18-12-2026). Absent on a runtime older than the flag. */
  remote_access?: boolean;
}

export interface CreateUserBody {
  username: string;
  password: string;
  role: UserRole;
  must_change_password?: boolean;
  allowed_zones?: string[];
}

export interface UpdateUserBody {
  role?: UserRole;
  password?: string;
  must_change_password?: boolean;
  /** null = reset to system default, 0 = never expires, n = n seconds */
  session_ttl_secs?: number | null;
  allowed_zones?: string[];
  /** `null` clears it. */
  display_name?: string | null;
  remote_access?: boolean;
}

/** Headers with the Bearer token attached, for the few endpoints (binary
 *  download/upload) that bypass `request()` to keep the raw `Response`/body. */
function authHeaders(extra?: HeadersInit): Headers {
  const headers = new Headers(extra);
  if (getAuthToken()) headers.set("Authorization", `Bearer ${getAuthToken()}`);
  if (LOCK_TAB) headers.set("X-SWS-Tab", LOCK_TAB);
  return headers;
}

/** The project lock (21-11-2026): the id of this IDE tab, sent on every
 *  request once the IDE has a project open. `null` = not sent (the viewer,
 *  scripts), and the server lets the request through as before. */
let LOCK_TAB: string | null = null;
export function setLockTab(tab: string | null) { LOCK_TAB = tab; }

/** Who holds the project lock, as `POST /api/project/lock` says it. */
export interface LockHolder { user: string | null; since_ms: number; same_user: boolean }

/** A project write refused because another IDE tab holds the lock (423). */
export class ProjectLockedError extends Error {
  constructor() { super(i18n.t("projectLock.writeRefused")); this.name = "ProjectLockedError"; }
}

/** Q30: la versione di `project.yaml` da cui vengono i dati che abbiamo in mano.
 *
 *  Vive qui e non in uno store perché nessun componente deve ricordarsi di
 *  passarla: la si prende dall'`ETag` di ogni risposta che riguarda il
 *  progetto, e la si rimanda in `If-Match` su ogni salvataggio di sezione.
 *  `null` = non l'abbiamo ancora vista, e in quel caso non si manda niente e il
 *  server si comporta come prima. */
/** «Save as…» on a repository (21-11-2026): `CopyRepository` in `git_deploy.rs`. */
export type CopyRepository =
  | { mode: "new_repository" }
  | { mode: "no_repository" }
  | { mode: "branch"; name: string };

let VERSIONE_PROGETTO: string | null = null;

/** The version of `project.yaml` this window works on, for the symbol
 *  editor's own window (22-11-2026): the IDE and that window save into the
 *  same project, and pass the version to each other. */
export function versioneProgetto(): string | null { return VERSIONE_PROGETTO; }
export function impostaVersioneProgetto(v: string | null): void { VERSIONE_PROGETTO = v; }

/** I percorsi la cui risposta porta la versione del progetto. Non tutti: un
 *  `ETag` di un'immagine o di un sinottico non c'entra niente con
 *  `project.yaml`, e prenderlo per buono farebbe fallire il salvataggio
 *  successivo con un 409 inventato. */
const PORTA_VERSIONE = (path: string) =>
  path === "/api/project" || PATH_VERSIONATI.some((p) => path === p)
                          || PATH_RIPORTANO_VERSIONE.includes(path);

/** Percorsi che **riscrivono** `project.yaml` senza confrontare `If-Match`, ma
 *  la cui risposta porta comunque la versione nuova.
 *
 *  Sono una lista a parte da `PATH_VERSIONATI` perché le due domande sono
 *  diverse: là c'è «su questo salvataggio mando `If-Match`», qui c'è «da questa
 *  risposta prendo la versione». Mettere `/api/project/migrate` fra i
 *  versionati gli farebbe mandare un `If-Match` che il server ignora — `Q10`
 *  passa `None` di proposito, perché la migrazione deve riuscire anche su un
 *  progetto che qualcun altro ha appena toccato — e chi legge questo file si
 *  troverebbe una riga che dichiara una protezione che non c'è.
 *
 *  **Perché esiste.** Il 2026-09-05 il maintainer ha premuto «⚠ Aggiorna
 *  progetto» e da lì ogni salvataggio di sezione ha preso un 409 con scritto
 *  «qualcun altro ha modificato il progetto mentre lavoravi». Non era qualcun
 *  altro: era questo stesso client, un pulsante prima. Il server mandava
 *  correttamente l'`ETag` nuovo (`patch_project` lo mette su ogni scrittura
 *  riuscita) e qui lo si buttava, perché il percorso non era in nessuna delle
 *  due liste. Un conflitto inventato insegna a ignorare i conflitti veri, che è
 *  precisamente ciò che Q30 esisteva per evitare. */
const PATH_RIPORTANO_VERSIONE = [
  "/api/project/migrate",
  // La traduzione automatica riscrive la tabella lingue **minuti dopo** averla
  // letta: quel tempo lo passa a parlare con un fornitore esterno. Mandare un
  // `If-Match` la farebbe fallire ogni volta che qualcuno salva qualcos'altro
  // nel frattempo — e il chiamante ha appena aspettato venti richieste di rete.
  // Il server passa quindi `None` di proposito, come per `migrate`, e riscrive
  // **solo** `languages`: una modifica concorrente ad altre sezioni sopravvive.
  // Resta scoperta la modifica concorrente alla tabella lingue stessa, che è
  // una finestra stretta e dichiarata.
  //
  // Sta qui e non fra i versionati perché la risposta porta comunque l'ETag
  // nuovo, e buttarlo darebbe la tempesta di 409 del 2026-09-05 descritta
  // sopra: non «qualcun altro ha modificato il progetto», ma questo stesso
  // client, un pulsante prima.
  "/api/project/languages/translate",
  // The tag renames (27-11-2026) only add an entry: no `If-Match`, but the
  // answer has the new version of `project.yaml`.
  "/api/project/tag-renames",
];

/** I salvataggi di sezione, cioè quelli che il server confronta con `If-Match`.
 *  Rispecchia gli handler che in `router.rs` chiamano `patch_project_se`: se
 *  cambia lì, cambia qui. */
const PATH_VERSIONATI = [
  // The panel's users from LDAP (22-11-2026).
  "/api/project/ldap",
  "/api/project/tags", "/api/project/types", "/api/project/languages", "/api/project/sources",
  "/api/project/alarms", "/api/project/functions", "/api/project/custom-symbols",
  "/api/project/datastores", "/api/project/global-scripts", "/api/project/reports", "/api/project/energy",
  "/api/project/notifications", "/api/project/page-layout", "/api/project/target", "/api/project/symbol-style", "/api/project/object-style",
  "/api/project/backup-config", "/api/project/retention-time", "/api/project/tags/import-csv",
  "/api/project/simboli", "/api/project/ai", "/api/project/impostazione-iniziale", "/api/project/pannello",
  "/api/project/control-panel", "/api/project/last-device",
];

/** L'header `If-Match` da mettere su un salvataggio di sezione, se sappiamo su
 *  quale versione stiamo lavorando. */
function seVersionato(path: string): Record<string, string> {
  if (PATH_VERSIONATI.includes(path) && VERSIONE_PROGETTO) {
    return { "If-Match": VERSIONE_PROGETTO };
  }
  const chiave = chiaveFile(path);
  const v = chiave ? VERSIONI_FILE.get(chiave) : undefined;
  return v ? { "If-Match": v } : {};
}

/** Q30: le versioni dei file **per entità** — un sinottico, un faceplate, una
 *  ricetta.
 *
 *  Separate da `VERSIONE_PROGETTO` perché la cosa versionata è diversa: là c'è
 *  un file solo scritto da dodici endpoint, qui ci sono N file con un endpoint
 *  per ciascuno. Tenerle nella stessa variabile farebbe rifiutare il
 *  salvataggio di una pagina perché ne è stata salvata un'altra — un conflitto
 *  inventato, che insegna a ignorare quelli veri.
 *
 *  La chiave è il percorso, che identifica già l'entità. */
const VERSIONI_FILE = new Map<string, string>();

/** I percorsi versionati per entità: `/api/synoptics/:nome`,
 *  `/api/faceplates/:id`, `/api/cornici/:id`, `/api/recipes/:id`.
 *
 *  Non le loro sottorotte (`/export`, `/apply`, `/import`) e non gli elenchi:
 *  un `ETag` preso da un endpoint che non è il file farebbe fallire il
 *  salvataggio successivo con un 409 inventato. */
function chiaveFile(path: string): string | null {
  return /^\/api\/(synoptics|boot-pages|faceplates|cornici|planimetrie|recipes)\/[^/]+$/.test(path) ? path : null;
}

/** La versione ricomincia da zero: si chiama quando si apre o si ricarica un
 *  progetto, così una versione di quello di prima non fa rifiutare il primo
 *  salvataggio su quello nuovo. Azzera anche quelle per file — le pagine del
 *  progetto precedente non c'entrano niente con quelle del nuovo, e due
 *  progetti possono avere una pagina con lo stesso nome. */
export function dimenticaVersioneProgetto() {
  VERSIONE_PROGETTO = null;
  VERSIONI_FILE.clear();
}

/** Le rotte il cui 401 arriva da un runtime DIVERSO da quello che serve questa
 *  pagina — un dispositivo remoto raggiunto per relay. Il loro 401 non dice
 *  niente sulla nostra sessione, e trattarlo come tale chiude l'editor dietro
 *  un modale di riautenticazione che non c'entra. */
const PARLA_CON_UN_ALTRO_RUNTIME = (path: string) => path.startsWith("/api/remote/");

/** Le rotte che riguardano l'**insieme** dei progetti, non il progetto aperto.
 *
 *  Dentro il cloud l'IDE e' servito dal container di **un** progetto, che ha
 *  montata solo la sua cartella: la sua radice dei progetti e' vuota, e non ha
 *  nessun registro. Rinominare o duplicare da li' vorrebbe dire chiedere a chi
 *  non sa niente dell'insieme — e il 12-10-2026 «Salva come» sarebbe nato gia'
 *  rotto nel cloud. Queste vanno al **gateway**, cioe' alla radice del sito,
 *  scavalcando il prefisso.
 *
 *  La regola si legge cosi': cosa c'e' **dentro** un progetto lo sa il
 *  container; chi sono **tutti** i progetti lo sa il gateway. */
export const sullInsiemeDeiProgetti = (path: string) => {
  if (!/^\/api\/projects(\/|$)/.test(path)) return false;
  // `open` e `close` fanno eccezione: non riguardano l'insieme ma il progetto
  // **attivo** di chi serve questa pagina, che nel cloud e' il container. Nel
  // cloud aprire un progetto e' per di piu' una navigazione, non una chiamata.
  return !/\/(open|close)$/.test(path);
};

/** Le rotte che nel cloud vanno al **gateway**, alla radice del sito: l'insieme
 *  dei progetti e il **login**.
 *
 *  Il login perché nel cloud chi sei lo sa solo il gateway: il container del
 *  progetto gira con `--auth-delegata` e non ha né utenti né password. Il
 *  25-10-2026 la finestra «Sessione scaduta» mandava la password al container
 *  e rispondeva «password errata» a qualunque password: dopo un riavvio del
 *  gateway non si rientrava più senza tornare alla pagina iniziale. */
export const sulGateway = (path: string) =>
  sullInsiemeDeiProgetti(path) || path === "/api/auth/login"
  // Il marchio dell'azienda lo sa il gateway, che ha le identità: il
  // container del progetto non le ha, e rispondeva «nessun marchio» — nel
  // cloud un utente Pixsys non vedeva i preset dei pannelli (25-10-2026).
  || path === "/api/identita/marchio" || path === "/api/identita/marchio/privato"
  // Il biglietto dello schermo di un pannello (29-10-2026): lo dà il gateway a
  // una **persona**, e dal container del progetto arriverebbe a nome suo.
  || /^\/api\/pannelli\/[^/]+\/schermo$/.test(path)
  // The user's own AI keys (15-11-2026): the account is the gateway's, the
  // project's container knows nothing of it.
  || path === "/api/identity/ai-keys" || path.startsWith("/api/identity/ai-keys/")
  // And the providers they prefer (17-11-2026), for the same reason.
  || path === "/api/identity/ai-preferences"
  // The IDE preferences of the account (04-12-2026): the same reason.
  || path === "/api/identity/ide-preferences"
  // The company's symbol library (21-11-2026): the company is the gateway's.
  || path.startsWith("/api/library/")
  // Two-factor authentication (22-11-2026): the accounts are the gateway's.
  || path.startsWith("/api/auth/second-factor") || path.startsWith("/api/identity/2fa");

/** La base a cui mandare una richiesta: il prefisso del progetto, o la radice
 *  per le rotte del gateway quando siamo nel cloud. */
export function baseDi(path: string): string {
  if (prefissoGateway() && sulGateway(path)) return "";
  return getBaseUrl();
}

/** Le prossime esecuzioni di un cron, calcolate dal runtime (`cron.rs`). */
export interface AnteprimaCron {
  /** `Europe/Rome`, se la macchina lo dice; altrimenti c'è solo lo scostamento. */
  fuso: string | null;
  /** Lo scostamento da UTC adesso, `+01:00`. */
  scostamento: string;
  /** Sul quadrante del fuso (`2026-11-11 07:00`), in UTC, e lo scostamento di quell'istante. */
  prossime: { locale: string; utc: string; scostamento: string }[];
  avvisi: string[];
  /** Chi ha risposto è la macchina che fa partire gli script. */
  pannello: boolean;
}

/** The answer of the two calls of the link page `/open/<panel>` (phase L3 of
 *  the remote link): the address of the screen, or the status of the refusal
 *  with its code (`schermo_spento`, `accesso_remoto_negato`, …) and, for a
 *  429, the seconds to wait. */
export type EsitoLinkSchermo =
  | { ok: true; url: string }
  | { ok: false; stato: number; codice: string | null; riprovaFra: number | null };

const percorsoSchermoPannello = (nome: string) => `/api/pannelli/${encodeURIComponent(nome)}/schermo`;

async function esitoLinkSchermo(res: Response): Promise<EsitoLinkSchermo> {
  let corpo: unknown = null;
  try { corpo = await res.json(); } catch { /* a text answer: the status says it */ }
  const campo = (k: string) => {
    const v = corpo && typeof corpo === "object" ? (corpo as Record<string, unknown>)[k] : undefined;
    return typeof v === "string" ? v : null;
  };
  const url = campo("url");
  if (res.ok && url) return { ok: true, url };
  const secondi = parseInt(res.headers.get("Retry-After") ?? "", 10);
  return {
    ok: false,
    stato: res.ok ? 502 : res.status,
    codice: campo("error"),
    riprovaFra: Number.isFinite(secondi) ? secondi : null,
  };
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  if (TOKEN) headers.set("Authorization", `Bearer ${TOKEN}`);
  if (LOCK_TAB) headers.set("X-SWS-Tab", LOCK_TAB);
  // Un corpo senza tipo dichiarato: axum risponde **415** e la chiamata
  // fallisce per un motivo che non c'entra niente con ciò che si stava
  // facendo. È successo il 15-09-2026 alla prima prova della traduzione
  // automatica, e ogni chiamata nuova con un corpo è una nuova occasione di
  // rifarlo: il default sta qui, dove si scrive una volta sola.
  //
  // `application/json` e non altro perché è ciò che manda tutto questo client
  // tranne l'importazione CSV, che dichiara il proprio `text/plain` — e questo
  // default non lo tocca, perché scrive solo quando l'intestazione manca.
  if (init?.body !== undefined && init?.body !== null && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  let res: Response;
  try {
    res = await fetch(`${baseDi(path)}${path}`, { ...init, headers });
  } catch (e) {
    // Una richiesta annullata da chi l'ha fatta (il login che si ferma a 60 s,
    // 09-11-2026) non è un runtime irraggiungibile: l'errore torna com'è.
    if (init?.signal?.aborted) throw e;
    // Network error (ECONNREFUSED, DNS failure, …) — runtime is not reachable.
    throw new RuntimeUnavailableError();
  }
  // Q30: la versione arriva sia dalla GET del progetto sia dalla risposta di un
  // salvataggio riuscito. Aggiornarla anche sul secondo caso è necessario, non
  // un'ottimizzazione: senza, la scheda che ha appena salvato terrebbe quella
  // vecchia e il **suo** salvataggio successivo prenderebbe un 409 contro se
  // stessa.
  if (res.ok && PORTA_VERSIONE(path)) {
    const et = res.headers.get("ETag");
    if (et) VERSIONE_PROGETTO = et.replace(/"/g, "");
  }
  const chiave = chiaveFile(path);
  if (res.ok && chiave) {
    const et = res.headers.get("ETag");
    // Un DELETE riuscito non porta versione, e la voce va tolta: se il file
    // torna a esistere è un file nuovo, non quello di prima.
    if (et) VERSIONI_FILE.set(chiave, et.replace(/"/g, ""));
    else if (init?.method === "DELETE") VERSIONI_FILE.delete(chiave);
  }
  if (res.status === 423 && res.headers.get("x-sws-conflitto") === "lock") {
    throw new ProjectLockedError();
  }
  if (res.status === 409 && res.headers.get("x-sws-conflitto") === "versione") {
    let testo = "";
    try { testo = await res.text(); } catch { /* il messaggio è un extra */ }
    throw new ProjectChangedError(testo || undefined);
  }
  if (res.status === 502 && path.startsWith("/api/remote/") && !res.headers.get("x-sws-progetto-non-raggiunto")) {
    // Da `/api/remote/…` un 502 lo scrive il **nostro** runtime e vuol dire «il
    // dispositivo ha risposto così» (rifiuto, valore non valido, tunnel giù), con
    // il motivo nel testo. Leggerlo come «runtime irraggiungibile» lo buttava via:
    // il 15-10-2026 l'autopilota del tc620-magazzino diceva solo «runtime
    // unavailable» mentre l'IDE era vivo e vegeto. Il 502 del gateway per un
    // progetto non raggiunto porta la sua intestazione e resta quello di sotto.
    let testo = "";
    try { testo = await res.text(); } catch { /* il motivo è un extra */ }
    // The gateway's 503 for a panel out of the tunnel, inside our 502.
    const fuori = panelOfflineIn(testo, path);
    if (fuori !== undefined) throw panelOffline(fuori);
    if (testo.trim()) throw new Error(testo.trim());
    throw new RuntimeUnavailableError();
  }
  if (res.status === 502 || res.status === 504) {
    // Vite proxy / reverse proxy couldn't reach the upstream runtime.
    throw new RuntimeUnavailableError();
  }
  if (res.status === 401) {
    // If we had a token, the session expired mid-use — signal the UI to show
    // a re-auth overlay rather than fully clearing and redirecting.
    //
    // Tranne sulle rotte che parlano con un ALTRO runtime: lì un 401 è del
    // dispositivo remoto, non nostro, e l'overlay «Sessione scaduta» sbatteva
    // in faccia una richiesta di password che non poteva riuscire mentre la
    // sessione locale era perfettamente viva. Segnalato il 2026-09-08:
    // connessione a un pannello senza utenti → 401 dal pannello → «✗
    // unauthorized» *e* il modale di riautenticazione, insieme.
    if (TOKEN && !PARLA_CON_UN_ALTRO_RUNTIME(path)) {
      window.dispatchEvent(new CustomEvent("hmi:session-expired"));
    }
    // Il 401 di un altro runtime porta il suo motivo: si tiene.
    let corpo = "";
    try { corpo = (await res.text()).trim(); } catch { /* il motivo è un extra */ }
    const motivo = PARLA_CON_UN_ALTRO_RUNTIME(path) ? corpo : "";
    // This runtime waits for a pairing: it has no project and no users.
    if (corpo.includes(`"${PAIRING_REQUIRED}"`)) throw new PairingRequiredError(motivo || undefined);
    throw new AuthError(motivo || undefined);
  }
  if (res.status === 503) {
    // A panel out of the cloud tunnel (21-12-2026): the gateway says it in
    // the body. Every other 503 stays as before: the runtime has no active
    // project (empty body or «no active project»), or in the cloud the
    // container restarts — the WelcomeScreen or «restarting» take over.
    let corpo = "";
    try { corpo = await res.text(); } catch { /* the body is an extra */ }
    const fuori = panelOfflineIn(corpo, path);
    if (fuori !== undefined) throw panelOffline(fuori);
    throw new NoProjectError();
  }
  if (res.status === 403) {
    // The runtime gates everything but auth self-service when the session
    // user still has `must_change_password`. Peek at the JSON envelope so
    // the UI can react with a forced-change screen instead of a toast.
    let bodyText = "";
    try { bodyText = await res.text(); } catch { /* ignore */ }
    if (bodyText.includes("password_change_required")) {
      throw new PasswordChangeRequiredError();
    }
    if (bodyText.includes(`"${REMOTE_ACCESS_DENIED}"`)) {
      // A session that may no longer enter from here (the flag was turned
      // off): the page must hear it as a session that ended, like a 401.
      // Before, the viewer's watcher swallowed it and the page stayed on the
      // last values (review of phase L1, 18-12-2026).
      if (TOKEN && !PARLA_CON_UN_ALTRO_RUNTIME(path)) {
        window.dispatchEvent(new CustomEvent("hmi:session-expired"));
      }
      throw new RemoteAccessDeniedError();
    }
    if (bodyText.includes("account_pending_approval")) throw new AccountHeldError(false);
    if (bodyText.includes("account_suspended")) throw new AccountHeldError(true);
    if (bodyText.includes("da_confermare")) {
      throw new DaConfermareError();
    }
    throw new Error(`API ${path}: 403 Forbidden${bodyText ? ` — ${bodyText}` : ""}`);
  }
  if (res.status === 429) {
    const raw = res.headers.get("Retry-After");
    const secs = raw !== null ? parseInt(raw, 10) : NaN;
    throw new RateLimitedError(Number.isFinite(secs) ? secs : 60);
  }
  if (!res.ok) {
    let bodyText = "";
    try { bodyText = await res.text(); } catch { /* ignore */ }
    const tradotto = erroreTradotto(bodyText);
    if (tradotto) throw new Error(tradotto);
    throw new Error(`API ${path}: ${res.status} ${res.statusText}${bodyText ? ` — ${bodyText}` : ""}`);
  }
  segnalaScritturaNostra(path, init?.method);
  if (res.status === 204 || res.headers.get("content-length") === "0") {
    return undefined as T;
  }
  return res.json() as Promise<T>;
}

// Un solo letterale invece di uno per chiamata (GET/PUT/DELETE): non è
// disciplina stilistica, è `check_i18n_ui.sh` — lo scanner non distingue un
// percorso di rotta da un testo utente, e tre occorrenze contano come tre
// stringhe «fuori dal catalogo» invece di una (vedi il tetto dichiarato per
// questo file nella guardia).
const URL_CONFIG_TRADUZIONE = "/api/traduzione/config";
const URL_TAG_RENAMES = "/api/project/tag-renames";
const URL_AZIENDE = "/api/amministrazione/aziende";
const URL_UTENTI = "/api/amministrazione/utenti";

/** Un rilievo di `validate::semantic` (Rust): `path` è per la macchina,
 *  `message` e `hint` per chi legge. */
export interface RilievoProgetto {
  severity: "error" | "warning";
  path: string;
  message: string;
  hint?: string;
}

/** Un commit dell'elenco della scheda Git (`git_deploy::CommitInfo`). */
export interface CommitInfo {
  sha: string;
  short: string;
  author: string;
  email: string;
  date: string;
  message: string;
  files: number;
}

/** Un file cambiato: lettera di git (A, M, D…) o «?» per un file nuovo mai aggiunto. */
/** What a commit recorded, by kind of change (`git_deploy::CommitSummary`). */
export interface CommitSummary {
  sha: string;
  added: string[];
  modified: string[];
  deleted: string[];
}

export interface FileCambiato {
  path: string;
  status: string;
}

/** Query string dei soli parametri presenti. */
const qs = (p: Record<string, string | number | undefined>) => {
  const u = new URLSearchParams();
  for (const [k, v] of Object.entries(p)) if (v !== undefined && v !== "") u.set(k, String(v));
  const s = u.toString();
  return s ? `?${s}` : "";
};

/** Un'azienda, come la vede la console. */
export type Azienda = {
  id: number;
  nome: string;
  stato: "in_prova" | "approvata" | "sospesa";
  marchio: string | null;
  /** Predefinita per i progetti NUOVI, non la versione con cui si apre un
   *  progetto — quella e del progetto (decisione 44). Oggi inerte. */
  versione_predefinita: string | null;
  implicita: boolean;
  /** Quanti progetti l'azienda puo tenere APERTI insieme: ogni progetto
   *  aperto e un container da avviare. Non il numero totale di progetti,
   *  che non e una quota (maintainer, 08-10-2026). */
  max_progetti_aperti: number | null;
  /** Quanti progetti in TUTTO, non quanti aperti insieme (28-10-2026).
   *  `max_progetti_aperti` e un tetto sui container accesi; questo e un tetto
   *  su quanta roba si puo tenere. */
  max_progetti_totali: number | null;
  max_pannelli: number | null;
  max_byte: number | null;
  /** L'azienda di una persona sola, nata con lei alla registrazione. */
  personale?: boolean;
  creata_ms: number;
  /** La posta dell'azienda (10-11-2026): la usano i suoi progetti nel cloud
   *  che non ne hanno una propria; `smtp_host` a null = nessuna, si usa
   *  quella dell'installazione. La password non arriva mai: si sa solo se
   *  c'e (`smtp_password_impostata`). */
  smtp_host: string | null;
  smtp_porta: number | null;
  smtp_da: string | null;
  smtp_utente: string | null;
  smtp_password_impostata: boolean;
  smtp_starttls: boolean | null;
  /** In the trash since `since_ms`, deleted for good at `expires_ms` (30 days). */
  cestino?: InCestino;
};

/** A company or a user in the trash. `with_user`: the company went with that user. */
export type InCestino = { since_ms: number; by: string; expires_ms: number; with_user?: number } | null;

/** What goes with a company to the trash: shown before the confirmation. */
export type RiepilogoCestinoAzienda = {
  id: number;
  nome: string;
  implicita: boolean;
  utenti: string[];
  progetti: { nome: string; cestino: boolean }[];
  /** `null`: this installation pairs no panels (no gateway). */
  pannelli: number | null;
  aperti: number | null;
  cestino: InCestino;
};

/** What goes with a user to the trash: the companies where the user is alone. */
export type RiepilogoCestinoUtente = {
  id: number;
  email: string;
  amministratore_piattaforma: boolean;
  aziende_con_lui: { id: number; nome: string; progetti: number; pannelli: number | null }[];
  altre_aziende: number;
  cestino: InCestino;
};

/** Un utente **dell'installazione**: chi apre l'IDE. Distinto dagli utenti del
 *  progetto, che viaggiano col deploy e proteggono l'impianto. */
/** Un'appartenenza: l'azienda e il ruolo che l'utente vi ha. */
export type Appartenenza = { id: number; nome: string; implicita: boolean; ruolo: string };

/** Quello che il sinottico delle risorse mostra. */
export type RisorseConsole = {
  aziende: {
    id: number;
    nome: string;
    implicita: boolean;
    progetti_byte: number;
    storico_byte: number;
    max_byte: number | null;
    max_progetti_aperti: number | null;
    /** Quanti progetti in tutto, e quanti ne ha adesso (28-10-2026). Il
     *  numero corrente arriva da `quanti_progetti`, la stessa funzione che
     *  usa chi RIFIUTA: un cruscotto che conta in un modo e un rifiuto che
     *  conta in un altro si contraddicono. */
    max_progetti_totali?: number | null;
    progetti?: number;
    /** How many members the company has (11-12-2026). */
    utenti?: number;
    /** L'azienda di una persona sola: serve a non confondere venti curiosi
     *  con venti clienti. */
    personale?: boolean;
    /** Il segmento con cui il gateway la nomina (`-` per l'implicita). */
    segmento?: string;
    /** Quanti suoi progetti sono aperti adesso, sul gateway (20-10-2026). */
    progetti_aperti?: number;
    /** Quanti pannelli ha abbinati, e quanti sono accesi adesso (21-10-2026).
     *  Assenti dove non c'e un gateway: la console non deve dire «0 pannelli»
     *  su un'installazione che non ne puo avere. */
    pannelli?: number;
    pannelli_collegati?: number;
    /** Il tetto concordato. Si **mostra** e non si applica: prima di fermare
     *  un abbinamento va deciso quando una licenza si libera, e non lo e
     *  ancora (decisione del maintainer, 21-10-2026). */
    max_pannelli?: number | null;
  }[];
  /** Solo per l'amministratore di piattaforma: non e di nessuna azienda. */
  macchina: {
    disco_totale_byte: number;
    disco_libero_byte: number;
    ram_totale_byte: number;
    ram_usata_byte: number;
    cpu_percento: number;
  } | null;
  /** Quando la misura e stata presa, e per quanto vale: sommare un albero di
   *  cartelle costa, quindi si misura una volta al minuto. Un dato vecchio
   *  che si dichiara vecchio e utile. */
  misurato_ms: number;
  validita_ms: number;
  progetti_aperti_ora: number;
  /** Vero sul gateway, dove il tetto si applica davvero; falso su un'istanza sola. */
  progetti_aperti_si_applicano: boolean;
  /** `false` on a gateway with `--gateway-quota-spazio off` (18-12-2026): the
   *  sizes are measured and shown, no write is refused. */
  quota_spazio_applicata?: boolean;
  /** Vero dove esiste un archivio di pannelli abbinati, cioe sul gateway. */
  pannelli_si_contano?: boolean;
};

/** Un progetto aperto nel cloud (`GET /api/amministrazione/progetti-aperti`). */
export type ProgettoAperto = {
  riferimento: string;
  azienda: string;
  azienda_id: number;
  azienda_nome: string;
  progetto: string;
  /** Quante finestre sono collegate adesso. */
  collegati: number;
  /** Da quanti secondi nessuno è collegato (se nessuno lo è). */
  fermo_da_s: number | null;
};

export type UtenteInstallazione = {
  /** Le aziende di cui fa parte. Viaggiano con l'utente e non su una chiamata
   *  a parte, perche la pagina deve poterle MOSTRARE accanto al nome: senza,
   *  l'unica cosa che poteva fare era offrire un menu per aggiungere, senza
   *  mai dire a cosa. */
  aziende?: Appartenenza[];
  id: number;
  email: string;
  nome: string;
  ruolo: "Amministratore" | "Sviluppatore";
  attivo: boolean;
  deve_cambiare_password: boolean;
  amministratore_piattaforma: boolean;
  creato_ms: number;
  cestino?: InCestino;
};

/** Un marchio del catalogo. `dispositivi` dice quanti pannelli porta con se:
 *  un marchio non e solo aspetto (decisione 43). */
export type Marchio = { id: string; nome: string; dispositivi: number };

/** Un marchio come lo vede la console, col suo contenuto per intero.
 *  `proprio` distingue i marchi dell'INSTALLAZIONE (modificabili) da quelli
 *  del PRODOTTO, che un aggiornamento dell'immagine riscriverebbe. */
export type MarchioCompleto = Marchio & {
  proprio: boolean;
  contenuto: Record<string, unknown>;
};

/** Un riferimento `<azienda>/<nome>` nei due segmenti di percorso che e.
 *
 * `encodeURIComponent` sull'intera stringa trasformerebbe la barra in `%2F`,
 * che molti reverse proxy normalizzano o rifiutano: i segmenti si codificano
 * uno per uno e la barra resta una barra.
 */
function rotta(riferimento: string): string {
  return riferimento.split("/").map(encodeURIComponent).join("/");
}

/** La rotta dei progetti aperti nel cloud (console). */
const PROGETTI_APERTI = "/api/amministrazione/progetti-aperti";

/** La risposta di ogni strada che fa entrare: password, PIN, conferma della
 *  registrazione. Il server la scrive in un posto solo (`entra`). */
export interface LoginOk {
  token: string;
  username: string;
  role: UserRole;
  expires_at_ms: number | null;
  must_change_password: boolean;
  /** Solo per gli utenti dell'installazione: decide se offrire la console. */
  amministratore_piattaforma?: boolean;
  /** Dopo l'accesso c'è ancora un progetto aperto. Lo guarda il modale
   *  «Sessione scaduta»: chi rientra nel progetto che aveva aperto lui lo
   *  ritrova, chiunque altro torna all'elenco (30-10-2026). */
  progetto_aperto?: boolean;
}

/** The second factor at login (plan 2026-11-21-p6-2fa-e-ldap): a right
 *  password of an account with 2FA answers with a challenge, and the window
 *  of `auth/secondFactor.tsx` turns it into the session. Every way in passes
 *  here, so their callers still get a `LoginOk`. */
async function passSecondFactor(r: LoginOk | { second_factor: "code" | "setup"; challenge: string }, riautentica: boolean): Promise<LoginOk> {
  if (!("second_factor" in r) || typeof r.second_factor !== "string") return r as LoginOk;
  const { askSecondFactor } = await import("@/auth/secondFactor");
  const post = <T,>(path: string, body: unknown) =>
    request<T>(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  return askSecondFactor(r, {
    code: (challenge, code) => post<LoginOk>("/api/auth/second-factor", { challenge, code, riautentica }),
    setup: (challenge) => post<{ secret: string; uri: string }>("/api/auth/second-factor/setup", { challenge }),
    setupConfirm: (challenge, code) =>
      post<LoginOk & { recovery_codes?: string[] }>("/api/auth/second-factor/setup/confirm", { challenge, code, riautentica }),
  });
}

/** The panel's users from LDAP (`project.yaml`, `ldap`). */
export interface LdapGroup { dn: string; role: string; zones?: string[] }
export interface LdapConfig {
  enabled: boolean;
  url: string;
  starttls: boolean;
  bind_dn?: string;
  bind_password?: string;
  password_env?: string;
  user_base: string;
  user_filter: string;
  groups: LdapGroup[];
  timeout_ms: number;
  /** The attribute with the name pages show; none = displayName, then givenName. */
  name_attribute?: string;
}

/** The state of an account's two-factor authentication. */
export interface TwoFactorStatus { enabled: boolean; recovery_left: number; required: boolean }

export const api = {
  // Auth
  /** `ricordami` vale solo per gli utenti dell'installazione: 30 giorni
   *  invece di 8 ore, scorrevoli. `riautentica` lo manda solo il modale
   *  «Sessione scaduta»: chi rientra nel progetto che ha aperto lui non se lo
   *  vede chiudere. `segnale` lo passa la schermata di login, che dopo 60 s
   *  senza risposta si ferma (09-11-2026): è l'unica chiamata che lo prende,
   *  un tempo massimo per tutte non c'è. */
  login: async (username: string, password: string, ricordami = false, riautentica = false, segnale?: AbortSignal) =>
    passSecondFactor(await request<LoginOk>("/api/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username, password, ricordami, riautentica }),
      signal: segnale,
    }), riautentica),

  /** «Mandami un PIN». Risponde uguale per chiunque: non dice chi è iscritto. */
  chiediPin: (email: string, lingua: string) =>
    request<void>("/api/auth/pin", { method: "POST", body: JSON.stringify({ email, lingua }) }),

  accediConPin: async (email: string, pin: string, ricordami: boolean, riautentica = false) =>
    passSecondFactor(await request<LoginOk>("/api/auth/pin/accesso", { method: "POST", body: JSON.stringify({ email, pin, ricordami, riautentica }) }), riautentica),

  /** The account's own two-factor authentication (`/api/identity/2fa…`). */
  twoFactorStatus: () => request<TwoFactorStatus>("/api/identity/2fa"),
  twoFactorStart: () => request<{ secret: string; uri: string }>("/api/identity/2fa/start", { method: "POST" }),
  twoFactorConfirm: (code: string) =>
    request<{ recovery_codes: string[] }>("/api/identity/2fa/confirm", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code }) }),
  twoFactorDisable: (password: string, code: string) =>
    request<void>("/api/identity/2fa/disable", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ password, code }) }),
  twoFactorNewCodes: (code: string) =>
    request<{ recovery_codes: string[] }>("/api/identity/2fa/recovery-codes", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code }) }),
  /** The console: a company (or the platform) requires it; a reset. */
  companyRequires2fa: (id: number) => request<{ on: boolean }>(`/api/amministrazione/aziende/${id}/require-2fa`),
  setCompanyRequires2fa: (id: number, on: boolean) =>
    request<void>(`/api/amministrazione/aziende/${id}/require-2fa`, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ on }) }),
  platformRequires2fa: () => request<{ on: boolean }>("/api/amministrazione/require-2fa"),
  setPlatformRequires2fa: (on: boolean) =>
    request<void>("/api/amministrazione/require-2fa", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ on }) }),
  resetUser2fa: (userId: number) =>
    request<void>(`/api/amministrazione/utenti/${userId}/2fa/reset`, { method: "POST" }),

  /** Registrazione da sé: parte un codice per posta. Anche qui la risposta è la
   *  stessa per un indirizzo nuovo e per uno già iscritto. */
  registrati: (email: string, password: string, condizioni: boolean, clausole: boolean, lingua: string) =>
    request<void>("/api/identita/registrazione", {
      method: "POST",
      body: JSON.stringify({ email, password, condizioni, clausole, lingua }),
    }),

  confermaRegistrazione: (email: string, codice: string) =>
    request<LoginOk>("/api/identita/registrazione/conferma", {
      method: "POST",
      body: JSON.stringify({ email, codice }),
    }),

  /// Il primo accesso di un'installazione: serve a sapere QUALE schermata
  /// mostrare, quindi si chiama prima che un token possa esistere.
  identitaStato: () =>
    request<{
      gestita: boolean;
      serve_primo_amministratore?: boolean;
      /** Questo processo è il gateway: i progetti si aprono in un container. */
      gateway?: boolean;
      /** Ci si può registrare da soli (gateway con `--gateway-registrazione`). */
      registrazione?: boolean;
      /** Si può entrare con un PIN per posta. */
      pin?: boolean;
      /** The gateway serves `/privacy` and `/condizioni` (17-12-2026). */
      testi_legali?: boolean;
    }>("/api/identita/stato"),

  /// Crea il primo amministratore. Il `codice` è quello stampato all'avvio nei
  /// log del servizio: dimostra accesso alla macchina, non solo alla pagina.
  creaPrimoAmministratore: (
    codice: string,
    email: string,
    nome: string,
    password: string,
  ) =>
    request<{ email: string }>("/api/identita/primo-amministratore", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ codice, email, nome, password }),
    }),

  // ── Console di amministrazione ─────────────────────────────────────────
  // Tutte dietro `require_amministratore_piattaforma`: un utente senza quel
  // ruolo riceve 403, ed e cosi che la console scopre di non essere per lui.
  /// Le aziende di chi e collegato. Non l'elenco della console, che e di
  /// tutte e lo vede solo l'amministratore di piattaforma: queste sono le
  /// proprie, e servono a decidere se mostrare una scelta.
  /** Il marchio dell'azienda di chi e collegato: `null` = quello standard.
   *  Si sa solo dopo l'accesso — prima del login non si sa di chi sara la
   *  sessione, e `active.json` e uno per installazione. */
  marchioMio: () =>
    request<{ marchio: string | null }>("/api/identita/marchio"),

  /** I campi del marchio che non si servono prima dell'accesso (25-10-2026):
   *  preset dei pannelli, percorsi dei dati, e il resto oltre la lista bianca
   *  pubblica. Del marchio di chi è entrato, o dell'installazione. */
  marchioPrivato: () =>
    request<{ marchio: string; campi: Record<string, unknown> }>("/api/identita/marchio/privato"),

  /** Lo spazio delle MIE aziende, solo quelle con un tetto. Distinta da
   *  `/api/amministrazione/risorse`, che e della console: questa la chiama
   *  chiunque, perche l'avviso va in cima alla schermata progetti e quella
   *  la vede anche uno sviluppatore. */
  spazioMio: () =>
    request<{
      nome: string | null;
      usato_byte: number;
      max_byte: number;
      vicina: boolean;
      piena: boolean;
      /** `false` on a gateway with the space quota off (18-12-2026). */
      applicata?: boolean;
    }[]>("/api/identita/spazio"),

  mieAziende: () =>
    request<{ id: number; nome: string; implicita: boolean; ruolo: string; cartella?: string }[]>(
      "/api/identita/mie-aziende",
    ),

  /** The name a panel waiting with this code proposes (gateway, 13-11-2026):
   *  shown before confirming, so one sees *which* panel is being paired. */
  waitingPanel: (code: string) =>
    request<{ nome_proposto: string }>(`/api/pannelli/in-attesa/${encodeURIComponent(code)}`),

  /** Pairs a waiting panel to one of the user's companies, with no project
   *  open (QR link and user menu). `azienda` is the company folder (`-` =
   *  the root); with a single company it may be left out. */
  pairPanel: (p: { codice: string; nome?: string; azienda?: string; username?: string; password?: string }) =>
    request<{ nome: string; azienda: string; url?: string }>("/api/pannelli/abbina", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        ...p,
        nome: p.nome || undefined,
        username: p.username || undefined,
        password: p.password || undefined,
      }),
    }),

  /** Le risorse: la prima pagina della console. Chi amministra un'azienda ne
   *  riceve una sola, e senza lo stato della macchina — quello non e di
   *  nessuna azienda. */
  amministrazioneRisorse: () =>
    request<RisorseConsole>("/api/amministrazione/risorse"),

  /** I progetti aperti nel cloud, confinati all'azienda di chi chiede. */
  progettiAperti: () =>
    request<{ si_applica: boolean; progetti: ProgettoAperto[] }>(PROGETTI_APERTI),

  /** Chiude a mano un progetto aperto. Con qualcuno collegato serve `ancheConCollegati`:
   *  senza, il server risponde 409 col numero dei collegati. */
  chiudiProgettoAperto: (azienda: string, nome: string, ancheConCollegati = false) =>
    request<void>(
      `${PROGETTI_APERTI}/${encodeURIComponent(azienda)}/${encodeURIComponent(nome)}${ancheConCollegati ? "?anche_con_collegati=true" : ""}`,
      { method: "DELETE" },
    ),

  amministrazioneAziende: () =>
    request<Azienda[]>("/api/amministrazione/aziende"),

  amministrazioneCreaAzienda: (nome: string) =>
    request<Azienda>("/api/amministrazione/aziende", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ nome }),
    }),

  /// Campo **assente** = non toccare, campo a **`null`** = metti a vuoto. La
  /// distinzione la regge `doppia_opzione` lato Rust: qui basta non mandare
  /// cio che non si sta cambiando. Per `smtp_password` (10-11-2026): assente
  /// = tieni quella di prima, `null` = toglila; anche il segnaposto
  /// `********` vuol dire «tieni quella di prima», come per la posta
  /// dell'installazione.
  /** Refuses a sign-up that waits: account, workspace and projects go. */
  rejectSignUp: (id: number) =>
    request<void>(`/api/amministrazione/aziende/${id}/sign-up`, { method: "DELETE" }),

  amministrazioneModificaAzienda: (id: number, m: Record<string, unknown>) =>
    request<void>(`/api/amministrazione/aziende/${id}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(m),
    }),

  /** Trash (11-12-2026): a company or a user waits 30 days before it goes for good. */
  aziendaCestinoRiepilogo: (id: number) =>
    request<RiepilogoCestinoAzienda>(`${URL_AZIENDE}/${id}/trash`),

  /** `conferma` is the name typed again; `spostaIn` moves the projects and the panels first. */
  aziendaNelCestino: (id: number, conferma: string, spostaIn?: number) =>
    request<{ cestino: InCestino; progetti_nel_cestino: number; progetti_spostati: string[]; pannelli_spostati: string[] }>(
      `${URL_AZIENDE}/${id}/trash`,
      { method: "POST", body: JSON.stringify({ conferma, sposta_in: spostaIn ?? null }) },
    ),

  aziendaRipristina: (id: number) =>
    request<{ progetti_ripristinati: number }>(`${URL_AZIENDE}/${id}/restore`, { method: "POST" }),

  utenteCestinoRiepilogo: (id: number) =>
    request<RiepilogoCestinoUtente>(`${URL_UTENTI}/${id}/trash`),

  utenteNelCestino: (id: number, conferma: string) =>
    request<{ aziende: { id: number; nome: string }[]; progetti_nel_cestino: number }>(
      `${URL_UTENTI}/${id}/trash`,
      { method: "POST", body: JSON.stringify({ conferma }) },
    ),

  utenteRipristina: (id: number) =>
    request<{ aziende: number; progetti_ripristinati: number }>(`${URL_UTENTI}/${id}/restore`, { method: "POST" }),

  amministrazioneUtenti: () =>
    request<UtenteInstallazione[]>("/api/amministrazione/utenti"),

  amministrazioneCreaUtente: (u: { email: string; nome: string; password: string; amministratore?: boolean; azienda_id?: number }) =>
    request<UtenteInstallazione>("/api/amministrazione/utenti", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(u),
    }),

  amministrazioneModificaUtente: (id: number, m: Record<string, unknown>) =>
    request<void>(`/api/amministrazione/utenti/${id}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(m),
    }),

  amministrazioneSmtp: () =>
    request<{ configurata: boolean; smtp?: { host?: string; port?: number; from?: string; username?: string; password?: string; starttls?: boolean } }>(
      "/api/amministrazione/smtp",
    ),

  /// La password arriva mascherata e si rimanda com'e: il server la legge come
  /// «tieni quella di prima». Cosi si cambia l'host senza ridigitare un
  /// segreto che non si e mai visto.
  amministrazioneSalvaSmtp: (c: Record<string, unknown>) =>
    request<void>("/api/amministrazione/smtp", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(c),
    }),

  amministrazioneProvaSmtp: (a: string) =>
    request<void>("/api/amministrazione/smtp/prova", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ a }),
    }),

  /// La prova con la posta **dell'azienda** salvata (10-11-2026).
  amministrazioneProvaSmtpAzienda: (id: number, a: string) =>
    request<void>(`/api/amministrazione/aziende/${id}/smtp/prova`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ a }),
    }),

  amministrazioneMarchi: () =>
    request<MarchioCompleto[]>("/api/amministrazione/marchi"),

  /// Scrive SEMPRE fra i marchi dell'installazione, anche quando l'id e di uno
  /// del prodotto: «modificare Pixsys» vuol dire crearne una versione propria
  /// che lo copre, e l'originale resta sotto.
  amministrazioneSalvaMarchio: (id: string, contenuto: Record<string, unknown>) =>
    request<void>(`/api/amministrazione/marchi/${encodeURIComponent(id)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(contenuto),
    }),

  amministrazioneEliminaMarchio: (id: string) =>
    request<void>(`/api/amministrazione/marchi/${encodeURIComponent(id)}`, { method: "DELETE" }),

  /// Il corpo sono i byte del file: un file per richiesta, il nome nel
  /// percorso. Le estensioni ammesse e il tetto di dimensione li impone il
  /// server (marchi.rs), non questo client.
  amministrazioneCaricaFileMarchio: (id: string, nome: string, file: Blob) =>
    request<void>(
      `/api/amministrazione/marchi/${encodeURIComponent(id)}/file/${encodeURIComponent(nome)}`,
      { method: "PUT", body: file },
    ),

  logout: () =>
    request<void>("/api/auth/logout", { method: "POST" }),

  /// Il logout **del gateway**, chiamato dalla radice del sito.
  ///
  /// Serve perche' dentro un progetto del cloud `request()` antepone il
  /// prefisso `/p/<azienda>/<progetto>`, e la richiesta finirebbe sul
  /// container di quel progetto — che con `--auth-delegata` non ha nessuna
  /// sessione da invalidare. Risultato: il browser dimenticava il token e
  /// sembrava fatta, ma la sessione sul gateway restava viva. E' l'unica
  /// chiamata che deve scavalcare il prefisso di proposito, quindi sta qui con
  /// scritto il perche' invece che in mezzo a un handler.
  logoutDalGateway: async () => {
    const token = getAuthToken();
    await fetch("/api/auth/logout", {
      method: "POST",
      headers: token ? { Authorization: `Bearer ${token}` } : undefined,
    });
  },

  refresh: () =>
    request<{ expires_at_ms: number | null }>("/api/auth/refresh", { method: "POST" }),

  whoami: () =>
    request<{
      username: string;
      role: UserRole;
      must_change_password: boolean;
      amministratore_piattaforma?: boolean;
      /** Signed in with a PIN in the last ten minutes (22-11-2026). */
      recent_pin_login?: boolean;
      /** The name pages show (`{{user.name}}`), when there is one. */
      display_name?: string;
      /** The login before this one on this device (`{{user.last_login}}`). */
      previous_login_ms?: number;
      /** The cloud user of the remote screen (`cloud:<name>`, phase L2 of the
       *  remote link): no panel session behind it. */
      dal_cloud?: boolean;
    }>("/api/auth/whoami"),

  /** L'account si può chiudere da sé: solo chi si è registrato (30-10-2026). */
  statoAccount: () => request<{ chiudibile: boolean }>("/api/identita/account"),

  /** Chiude il proprio account: fuori subito, cancellato fra 30 giorni. */
  chiudiAccount: (password: string) =>
    request<void>("/api/identita/chiudi-account", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ password }),
    }),

  /** «Più tardi» (questa sessione) o, per un Admin, «Non chiedere più»
   *  (07-11-2026): il cambio password obbligatorio si rimanda. */
  /** Un messaggio comparso a video, nel registro del server (07-11-2026):
   *  prima avvisi e toast nascevano e morivano nel browser, e il log non ne
   *  sapeva niente. `fetch` diretta e non `request`: non deve mai fallire con
   *  un errore né aprire il «Sessione scaduta» — un avviso sull'avviso. */
  rigaSchermo: (livello: "info" | "errore", testo: string, dove: string): void => {
    const path = "/api/registro/schermo";
    const headers: Record<string, string> = { "Content-Type": "application/json" };
    if (TOKEN) headers.Authorization = `Bearer ${TOKEN}`;
    void fetch(`${baseDi(path)}${path}`, {
      method: "POST",
      headers,
      body: JSON.stringify({ livello, testo: testo.slice(0, 500), dove }),
    }).catch(() => { /* il registro è un di più */ });
  },

  rimandaCambioPassword: (perSempre: boolean) =>
    request<void>("/api/auth/rimanda-cambio-password", {
      method: "POST",
      body: JSON.stringify({ per_sempre: perSempre }),
    }),

  changePassword: (oldPassword: string, newPassword: string) =>
    request<void>("/api/auth/change-password", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ old_password: oldPassword, new_password: newPassword }),
    }),

  // User management (Admin only)
  listUsers: () => request<UserSummary[]>("/api/auth/users"),

  createUser: (body: CreateUserBody) =>
    request<UserSummary>("/api/auth/users", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }),

  updateUser: (username: string, body: UpdateUserBody) =>
    request<UserSummary>(`/api/auth/users/${encodeURIComponent(username)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }),

  deleteUser: (username: string) =>
    request<void>(`/api/auth/users/${encodeURIComponent(username)}`, {
      method: "DELETE",
    }),

  // Project config
  getProject: () =>
    request<ProjectInfo>("/api/project"),

  updateTags: (tags: TagDef[]) =>
    request<void>("/api/project/tags", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/tags") },
      body: JSON.stringify(tags),
    }),

  /** PUT /api/project/types — i tipi struttura (Fase 2). Cambiarne uno cambia
   *  **tutte le sue istanze**: il runtime ne rifà forma, valore iniziale,
   *  scale, tipi e rotte dello storico. */
  updateTypes: (types: TypeDef[]) =>
    request<void>("/api/project/types", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/types") },
      body: JSON.stringify(types),
    }),

  importTagsCsv: (csvText: string) =>
    request<{ imported: number; tipi?: number }>("/api/project/tags/import-csv", {
      method: "POST",
      headers: { "Content-Type": "text/plain; charset=utf-8" },
      body: csvText,
    }),

  updateLanguages: (table: LanguageTable) =>
    request<void>("/api/project/languages", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/languages") },
      body: JSON.stringify(table),
    }),

  /** Traduce la tabella lingue del progetto verso `a`.
   *
   *  **Esiste solo sull'istanza IDE**: tradurre è progettazione, e il
   *  dispositivo in campo è spesso senza Internet. Su un runtime risponde 404,
   *  non 403 — lì la funzione non deve esistere, non «non ti è permessa». */
  translateLanguages: (body: {
    a: string;
    da?: string;
    sovrascrivi?: boolean;
    config?: { fornitore: string; url?: string; chiave?: string };
  }): Promise<{ tradotte: number; saltate: number; proposte: number; problemi: string[] }> =>
    request("/api/project/languages/translate", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }),

  updateSources: (sources: SourceDef[]) =>
    request<void>("/api/project/sources", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/sources") },
      body: JSON.stringify(sources),
    }),

  updateAlarms: (alarms: AlarmDef[]) =>
    request<void>("/api/project/alarms", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/alarms") },
      body: JSON.stringify(alarms),
    }),

  updateFunctions: (functions: FunctionDef[]) =>
    request<void>("/api/project/functions", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/functions") },
      body: JSON.stringify(functions),
    }),

  /** POST /api/simboli/compila — compila senza salvare: l'editor disegna i
   *  simboli del progetto che ha in memoria. */
  /** `trace`: every drawn element carries `data-op="<n>"` (the symbol editor). */
  compilaSimboli: (descrizioni: DescrizioneSimbolo[], opts?: { trace?: boolean }) =>
    request<SimboloCompilato[]>(`/api/simboli/compila${opts?.trace ? "?trace=true" : ""}`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(descrizioni),
    }),

  /** GET /api/symbols/library/:family/:slug — a library symbol as a project
   *  variant to edit (`overrides` set, family dropped). */
  librarySymbolDescription: (family: string, slug: string) =>
    request<DescrizioneSimbolo>(
      `/api/symbols/library/${encodeURIComponent(family)}/${encodeURIComponent(slug)}`,
    ),

  /** GET /api/symbols/catalog — materials, veils and limits of a description. */
  /** POST /api/symbols/explicit-ports — the description with its pipe ports written out as `bocca`
   *  operations with the ids the compiler gave them (symbol editor phase 2). */
  symbolExplicitPorts: (d: DescrizioneSimbolo) =>
    request<DescrizioneSimbolo>("/api/symbols/explicit-ports", { method: "POST", body: JSON.stringify(d) }),

  /** The AI on one IDE field (plan 2026-11-20-ia-sui-campi): a proposal for
   *  the field and its neighbours, or one question. Nothing is saved. */
  aiField: (req: {
    kind: string; field: string; value: string; entity: unknown; live_value: unknown;
    allowed: string[]; tags: string[]; request: string; rounds: { question: string; answer: string }[];
  }) =>
    request<{
      ok: boolean; code?: string; message?: string;
      kind?: "proposal" | "question";
      changes?: { field: string; value: string }[]; note?: string;
      question?: string; choices?: string[];
      cost_usd?: number; model?: string;
    }>("/api/ai/field", { method: "POST", body: JSON.stringify(req) }),

  /** «Genera foto» (plan 2026-11-21-simboli-fase-3-foto): the photo is
   *  already saved in the project's images when it answers. */
  symbolCatalog: () =>
    request<{ materials: { name: string; color: string }[]; veils: { name: string; type: string }[] }>("/api/symbols/catalog"),

  /** PUT /api/project/simboli — i simboli disegnati nel progetto, tutti. */
  updateSimboli: (simboli: DescrizioneSimbolo[]) =>
    request<void>("/api/project/simboli", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/simboli") },
      body: JSON.stringify(simboli),
    }),

  updateCustomSymbols: (symbols: CustomSymbol[]) =>
    request<void>("/api/project/custom-symbols", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/custom-symbols") },
      body: JSON.stringify(symbols),
    }),

  // Project import / export (Admin)
  //
  // Both endpoints speak `application/zip`. We expose the raw `Response`
  // for export so the caller can read the Content-Disposition header
  // before turning the body into a Blob for download.
  /** `segreti`: Passo 2 (2d). Assente/`false` = il bundle NON porta
   *  `secrets.yaml` (il default per «Esporta» — un condivisione normale non
   *  deve portare le credenziali). `true` = lo include: usato sia dalla
   *  casella «Includi i segreti» dell'IDE sia dal deploy via browser
   *  (`deployToTarget`, `ConfigView.tsx`), che i segreti li vuole SEMPRE. */
  exportProjectZip: async (segreti = false): Promise<Response> => {
    const headers = new Headers();
    if (getAuthToken()) headers.set("Authorization", `Bearer ${getAuthToken()}`);
    const url = `${getBaseUrl()}/api/project/export${segreti ? "?segreti=1" : ""}`;
    const res = await fetch(url, { headers });
    if (res.status === 401) throw new AuthError();
    if (res.status === 403) throw new Error(`API /api/project/export: 403 Forbidden`);
    if (!res.ok) throw new Error(`API /api/project/export: ${res.status} ${res.statusText}`);
    return res;
  },

  /** `segreti`: applica `secrets.yaml` del bundle, se presente. Assente/`false`
   *  (il default) = ignorato anche se il bundle lo porta — importare il
   *  progetto di qualcun altro non deve sostituire le proprie credenziali
   *  senza che lo si chieda esplicitamente (Passo 2, 2d). */
  importProjectZip: async (file: Blob, segreti = false): Promise<void> => {
    const headers = new Headers({ "Content-Type": "application/zip" });
    if (getAuthToken()) headers.set("Authorization", `Bearer ${getAuthToken()}`);
    const url = `${getBaseUrl()}/api/project/import${segreti ? "?segreti=1" : ""}`;
    const res = await fetch(url, {
      method: "PUT",
      headers,
      body: file,
    });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      throw await rifiutoDaRisposta(res, (body) => `API /api/project/import: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    segnalaCambioProgettoNostro();
  },

  /** La logica PLC del progetto (`<progetto>/openplc/`, 23-10-2026) come zip
   *  nudo, da aprire con l'Editor di OpenPLC. `null` se il progetto non ne ha. */
  scaricaLogicaPlc: async (): Promise<Blob | null> => {
    const percorso = "/api/project/logica-plc";
    const headers = new Headers();
    if (getAuthToken()) headers.set("Authorization", `Bearer ${getAuthToken()}`);
    const res = await fetch(getBaseUrl() + percorso, { headers });
    if (res.status === 401) throw new AuthError();
    if (res.status === 404) return null;
    if (!res.ok) throw new Error(`API ${percorso}: ${res.status} ${res.statusText}`);
    return res.blob();
  },

  /** Rimette la logica PLC da uno zip: **sostituisce** la cartella. */
  caricaLogicaPlc: async (file: Blob): Promise<void> => {
    const percorso = "/api/project/logica-plc";
    const headers = new Headers({ "Content-Type": "application/zip" });
    if (getAuthToken()) headers.set("Authorization", `Bearer ${getAuthToken()}`);
    const res = await fetch(getBaseUrl() + percorso, { method: "PUT", headers, body: file });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      throw await rifiutoDaRisposta(res, (body) => body || `API ${percorso}: ${res.status} ${res.statusText}`);
    }
    segnalaCambioProgettoNostro();
  },

  // Synoptics
  listSynoptics: () =>
    request<string[]>("/api/synoptics"),

  getSynoptic: (name: string) =>
    request<SynopticPage>(`/api/synoptics/${encodeURIComponent(name)}`),

  /** La pagina **composta** con la sua cornice (`hmi-web/src/cornici.rs`): per
   *  i viewer, mai per l'editor, che salva la pagina com'è nel file. */
  getPaginaComposta: (name: string) =>
    request<SynopticPage>(`/api/synoptics/${encodeURIComponent(name)}?cornice=1`),

  saveSynoptic: (page: SynopticPage) =>
    request<void>(`/api/synoptics/${encodeURIComponent(page.name)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato(`/api/synoptics/${encodeURIComponent(page.name)}`) },
      body: JSON.stringify(page),
    }),

  // Pagine di boot (T-72): documenti a sé in `boot/`, mai visti dai viewer.
  listBootPages: () =>
    request<string[]>("/api/boot-pages"),

  getBootPage: (name: string) =>
    request<SynopticPage>(`/api/boot-pages/${encodeURIComponent(name)}`),

  saveBootPage: (page: SynopticPage) =>
    request<void>(`/api/boot-pages/${encodeURIComponent(page.name)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato(`/api/boot-pages/${encodeURIComponent(page.name)}`) },
      body: JSON.stringify(page),
    }),

  /** Il PNG di una pagina di boot, come Blob (l'anteprima e «Scarica PNG»). */
  getBootPng: async (name: string): Promise<Blob | null> => {
    const path = `/api/boot-pages/${encodeURIComponent(name)}/png`;
    const res = await fetch(`${getBaseUrl()}${path}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    if (res.status === 404) return null;
    if (!res.ok) throw new Error(`API ${path}: ${res.status} ${res.statusText}`);
    return res.blob();
  },

  putBootPng: async (name: string, png: Blob): Promise<void> => {
    const path = `/api/boot-pages/${encodeURIComponent(name)}/png`;
    const res = await fetch(`${getBaseUrl()}${path}`, { method: "PUT", headers: authHeaders(), body: png });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      throw await rifiutoDaRisposta(res, (body) => `API ${path}: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    segnalaScritturaNostra(path, "PUT");
  },

  /** La miniatura della pagina iniziale del progetto aperto (29-10-2026). */
  putAnteprima: async (png: Blob): Promise<void> => {
    const path = "/api/project/anteprima";
    const res = await fetch(`${getBaseUrl()}${path}`, {
      method: "PUT", headers: authHeaders({ "Content-Type": "image/png" }), body: png,
    });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) throw await rifiutoDaRisposta(res, () => `API ${path}: ${res.status} ${res.statusText}`);
    segnalaScritturaNostra(path, "PUT");
  },

  /** La miniatura di un progetto dell'elenco, o `null` se non ce l'ha. Va al
   *  gateway nel cloud, come l'elenco: `?v=` è la sua data, così il browser
   *  tiene in cache quella giusta. */
  scaricaAnteprima: async (riferimento: string, v: number): Promise<Blob | null> => {
    const path = `/api/projects/${rotta(riferimento)}/anteprima`;
    const res = await fetch(`${baseDi(path)}${path}?v=${v}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    return res.ok ? await res.blob() : null;
  },

  deleteBootPage: async (name: string) => {
    try {
      await request<void>(`/api/boot-pages/${encodeURIComponent(name)}`, { method: "DELETE" });
    } catch (e) {
      // Idempotente, come `deleteSynoptic`: dopo una rinomina il vecchio file
      // è già stato tolto dal server.
      if (e instanceof Error && e.message.includes(": 404 ")) return;
      throw e;
    }
  },

  /** Tutte le pagine del progetto attivo: sinottici e pagine di boot (queste
   *  ultime in coda). Un runtime che non ha le rotte di boot — o un utente che
   *  non le può leggere — dà semplicemente zero pagine di boot. */
  loadAllPages: async (): Promise<SynopticPage[]> => {
    const names = await request<string[]>("/api/synoptics");
    const sinottici = await Promise.all(names.map((n) => request<SynopticPage>(`/api/synoptics/${encodeURIComponent(n)}`)));
    let boot: SynopticPage[] = [];
    try {
      const bootNames = await request<string[]>("/api/boot-pages");
      boot = await Promise.all(bootNames.map((n) => request<SynopticPage>(`/api/boot-pages/${encodeURIComponent(n)}`)));
    } catch { /* nessuna pagina di boot */ }
    // Le cornici (15-10-2026) entrano come pagine `kind: "cornice"`; un runtime
    // che non ha la rotta ne dà zero.
    let cornici: SynopticPage[] = [];
    try {
      const elenco = await request<CorniceInElenco[]>("/api/cornici");
      cornici = (await Promise.all(elenco.map((c) => request<Cornice>(`/api/cornici/${encodeURIComponent(c.id)}`))))
        .map(corniceAPagina);
    } catch { /* nessuna cornice */ }
    // I faceplate (29-10-2026) entrano come pagine `kind: "faceplate"`, con
    // l'origine: un predefinito si ripristina e non si elimina.
    let faceplate: SynopticPage[] = [];
    try {
      // Un runtime di prima del 29-10-2026 ignora `dettagli` e dà gli id nudi.
      const elenco = (await request<(FaceplateInElenco | string)[]>("/api/faceplates?dettagli=1"))
        .map((f) => (typeof f === "string" ? { id: f, predefinito: false, personalizzato: false } : f));
      faceplate = await Promise.all(elenco.map(async (f) => {
        const def = await request<FaceplateDef>(`/api/faceplates/${encodeURIComponent(f.id)}`);
        return faceplateAPagina(def, f.predefinito ? (f.personalizzato ? "personalizzato" : "intatto") : undefined);
      }));
    } catch { /* nessun faceplate */ }
    return [...sinottici, ...boot, ...cornici, ...faceplate];
  },

  deleteSynoptic: async (name: string) => {
    try {
      await request<void>(`/api/synoptics/${encodeURIComponent(name)}`, { method: "DELETE" });
    } catch (e) {
      // Idempotent: saveSynoptic already removes a stale same-id file left
      // behind by a rename (see save_synoptic on the backend), so the old
      // name's file may already be gone by the time this runs in parallel
      // with the rest of saveAll() — a 404 here is not a real failure.
      if (e instanceof Error && e.message.includes(": 404 ")) return;
      throw e;
    }
  },

  // Single-page YAML export — returns the file body + filename pulled from
  // the Content-Disposition header so the UI can trigger a browser download
  // with the same name the runtime produced.
  exportSynopticYaml: async (name: string): Promise<{ blob: Blob; filename: string }> => {
    const headers = new Headers();
    if (getAuthToken()) headers.set("Authorization", `Bearer ${getAuthToken()}`);
    const res = await fetch(`${getBaseUrl()}/api/synoptics/${encodeURIComponent(name)}/export`, { headers });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) throw new Error(`API export synoptic ${name}: ${res.status} ${res.statusText}`);
    const cd = res.headers.get("Content-Disposition") ?? "";
    const m = cd.match(/filename="([^"]+)"/);
    const filename = m?.[1] ?? `${name}.yaml`;
    const blob = await res.blob();
    return { blob, filename };
  },

  importSynopticYaml: (yamlText: string) =>
    request<{ id: string; name: string; filename: string }>(`/api/synoptics/import`, {
      method: "POST",
      headers: { "Content-Type": "application/x-yaml" },
      body: yamlText,
    }),

  // ── Faceplate API ────────────────────────────────────────────────────────
  listFaceplates: () => request<string[]>("/api/faceplates"),
  listFaceplatesDettagli: () => request<FaceplateInElenco[]>("/api/faceplates?dettagli=1"),
  getFaceplate: (id: string) => request<FaceplateDef>(`/api/faceplates/${encodeURIComponent(id)}`),
  saveFaceplate: (fp: FaceplateDef) =>
    request<void>(`/api/faceplates/${encodeURIComponent(fp.id)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato(`/api/faceplates/${encodeURIComponent(fp.id)}`) },
      body: JSON.stringify(fp),
    }),
  deleteFaceplate: (id: string) =>
    request<void>(`/api/faceplates/${encodeURIComponent(id)}`, { method: "DELETE" }),

  // ── Cornici di pagina (15-10-2026) ────────────────────────────────────────
  listCornici: () => request<CorniceInElenco[]>("/api/cornici"),
  getCornice: (id: string) => request<Cornice>(`/api/cornici/${encodeURIComponent(id)}`),
  saveCornice: (c: Cornice) =>
    request<void>(`/api/cornici/${encodeURIComponent(c.id)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato(`/api/cornici/${encodeURIComponent(c.id)}`) },
      body: JSON.stringify(c),
    }),
  deleteCornice: (id: string) =>
    request<void>(`/api/cornici/${encodeURIComponent(id)}`, { method: "DELETE" }),

  // ── Planimetrie (29-10-2026): il server le archivia, le disegna l'IDE ─────
  planimetrie: () => request<{ id: string; nome: string }[]>("/api/planimetrie"),
  planimetria: (id: string) => request<Planimetria>(`/api/planimetrie/${encodeURIComponent(id)}`),
  salvaPlanimetria: (p: Planimetria) =>
    request<void>(`/api/planimetrie/${encodeURIComponent(p.id)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato(`/api/planimetrie/${encodeURIComponent(p.id)}`) },
      body: JSON.stringify(p),
    }),
  eliminaPlanimetria: (id: string) =>
    request<void>(`/api/planimetrie/${encodeURIComponent(id)}`, { method: "DELETE" }),

  // ── Recipe API ───────────────────────────────────────────────────────────
  listRecipes: () => request<RecipeSummary[]>("/api/recipes"),
  getRecipe: (id: string) => request<RecipeDef>(`/api/recipes/${encodeURIComponent(id)}`),
  saveRecipe: (r: RecipeDef) =>
    request<void>(`/api/recipes/${encodeURIComponent(r.id)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato(`/api/recipes/${encodeURIComponent(r.id)}`) },
      body: JSON.stringify(r),
    }),
  deleteRecipe: (id: string) =>
    request<void>(`/api/recipes/${encodeURIComponent(id)}`, { method: "DELETE" }),
  applyRecipe: (id: string, applied_by: string) =>
    request<RecipeApplyResult>(`/api/recipes/${encodeURIComponent(id)}/apply`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ applied_by }),
    }),
  getRecipeHistory: () => request<RecipeApplyEvent[]>("/api/recipes/history"),

  // Backups — admin-only. The list is sorted newest-first by the server.
  listBackups: () =>
    request<Array<{ name: string; created_at_ms: number; size_bytes: number }>>(
      "/api/backups",
    ),

  createBackup: () =>
    request<{ name: string }>("/api/backups", { method: "POST" }),

  restoreBackup: (name: string) =>
    request<void>(`/api/backups/${encodeURIComponent(name)}/restore`, { method: "POST" }),

  deleteBackup: (name: string) =>
    request<void>(`/api/backups/${encodeURIComponent(name)}`, { method: "DELETE" }),

  /** GET /api/backups/:name/download — zip di uno snapshot. Ritorna la
   *  `Response` grezza come `exportProjectZip`, così il chiamante ne fa un
   *  Blob da scaricare. */
  /** Certificato TLS di un runtime remoto, scaricato VIA BACKEND: la fetch
   *  browser->remoto fallirebbe proprio finche' il cert non e' accettato
   *  (uovo-e-gallina che costringeva a curl -k). */
  downloadRemoteCert: async (url: string): Promise<Response> => {
    const path = `/api/remote/cert?url=${encodeURIComponent(url)}`;
    const res = await fetch(`${getBaseUrl()}${path}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      throw new Error(`API ${path}: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    return res;
  },

  /** Immagini di progetto (<progetto>/images/): viaggiano nel bundle
   *  export/deploy e nei backup; i widget le referenziano con l'URL relativo
   *  restituito dall'upload. */
  listProjectImages: () =>
    request<ProjectImage[]>("/api/project/images"),

  /** `replace: false` (the image library, 19-11-2026): an image with the same
   *  name is not overwritten, the call throws `ImageExistsError`. The callers
   *  that write their own unique names (AI pictures, floor plans) replace. */
  uploadProjectImage: async (name: string, file: Blob, opts: { replace?: boolean } = {}): Promise<{ name: string; url: string }> => {
    const replace = opts.replace ?? true;
    const path = `/api/project/images/${encodeURIComponent(name)}${replace ? "?replace=1" : ""}`;
    const res = await fetch(`${getBaseUrl()}${path}`, {
      method: "POST",
      headers: authHeaders(),
      body: file,
    });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      // A full space is a 409 too (18-12-2026): it carries a `code`, the
      // «already exists» of the library does not.
      const tradotto = erroreTradotto(body);
      if (tradotto) throw new Error(tradotto);
      if (res.status === 409) throw new ImageExistsError(name);
      throw new Error(`API ${path}: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    // A raw fetch, so not seen by `request`: `images/` is in the fingerprint,
    // and an upload gave the «project changed» bar (test of the rc.29, 23-11-2026).
    segnalaScritturaNostra(path, "POST");
    return res.json();
  },

  /** The company's symbol library (plan 2026-11-21-simboli-fase-7-libreria-aziendale).
   *  `company` is the company's folder, `-` for the implicit one. */
  libraryList: (company: string) =>
    request<LibraryEntry[]>(`/api/library/${encodeURIComponent(company)}/symbols`),
  libraryEntry: (company: string, slug: string) =>
    request<LibraryEntry>(`/api/library/${encodeURIComponent(company)}/symbols/${encodeURIComponent(slug)}`),
  libraryPut: (company: string, slug: string, symbol: DescrizioneSimbolo, images: Record<string, string>) =>
    request<LibraryEntry>(`/api/library/${encodeURIComponent(company)}/symbols/${encodeURIComponent(slug)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ symbol, images }),
    }),
  libraryDelete: (company: string, slug: string) =>
    request<void>(`/api/library/${encodeURIComponent(company)}/symbols/${encodeURIComponent(slug)}`, { method: "DELETE" }),
  libraryImageBytes: async (company: string, slug: string, name: string): Promise<Uint8Array> => {
    const path = `/api/library/${encodeURIComponent(company)}/symbols/${encodeURIComponent(slug)}/images/${encodeURIComponent(name)}`;
    const res = await fetch(`${baseDi(path)}${path}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) throw new Error(`API ${path}: ${res.status} ${res.statusText}`);
    return new Uint8Array(await res.arrayBuffer());
  },

  /** The bytes of a project image, as stored (a symbol file carries them). */
  projectImageBytes: async (name: string): Promise<Uint8Array> => {
    const path = `/api/project/images/${encodeURIComponent(name)}`;
    const res = await fetch(`${getBaseUrl()}${path}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) throw new Error(`API ${path}: ${res.status} ${res.statusText}`);
    return new Uint8Array(await res.arrayBuffer());
  },

  deleteProjectImage: (name: string) =>
    request<void>(`/api/project/images/${encodeURIComponent(name)}`, { method: "DELETE" }),

  /** Renames the file only: the IDE rewrites the objects that use it. A name
   *  taken answers 409 (`ImageExistsError`). */
  renameProjectImage: async (name: string, to: string): Promise<{ name: string; url: string }> => {
    try {
      return await request<{ name: string; url: string }>(`/api/project/images/${encodeURIComponent(name)}/rename`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ to }),
      });
    } catch (e) {
      if (e instanceof Error && / 409 /.test(e.message)) throw new ImageExistsError(to);
      throw e;
    }
  },

  downloadBackup: async (name: string): Promise<Response> => {
    const path = `/api/backups/${encodeURIComponent(name)}/download`;
    const res = await fetch(`${getBaseUrl()}${path}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      throw new Error(`API ${path}: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    return res;
  },

  /** GET /api/remote/backups — elenco snapshot sul **dispositivo remoto
   *  connesso** (proxy lato backend locale, stesso principio di
   *  `pushUsersToRuntime`/`remoteDownloadDatastoreDb`). */
  remoteListBackups: () =>
    request<Array<{ name: string; created_at_ms: number; size_bytes: number }>>(
      "/api/remote/backups",
    ),

  /** Come `downloadBackup`, ma per uno snapshot sul dispositivo remoto connesso. */
  /** Il CSV dello storico del dispositivo collegato (18-10-2026): i dati dei
   *  trend del pannello, che sul pannello non ha dove salvarli. */
  remoteExportHistoryCsv: async (tags: string[], fromMs: number, toMs: number): Promise<Blob> => {
    const params = new URLSearchParams({ tags: tags.join(","), from_ms: String(fromMs), to_ms: String(toMs) });
    const path = `/api/remote/history/export?${params}`;
    const res = await fetch(`${getBaseUrl()}${path}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      throw new Error(`${res.status}${body ? ` — ${body}` : ""}`);
    }
    return res.blob();
  },
  remoteDownloadBackup: async (name: string): Promise<Response> => {
    const path = `/api/remote/backups/${encodeURIComponent(name)}/download`;
    const res = await fetch(`${getBaseUrl()}${path}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      throw new Error(`API ${path}: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    return res;
  },

  /** Come `createBackup`, ma crea lo snapshot sul dispositivo remoto connesso. */
  remoteCreateBackup: () =>
    request<{ name: string }>("/api/remote/backups", { method: "POST" }),

  /** Come `restoreBackup`, ma ripristina sul dispositivo remoto connesso —
   *  non tocca in alcun modo il progetto locale aperto in questo editor. */
  remoteRestoreBackup: (name: string) =>
    request<void>(`/api/remote/backups/${encodeURIComponent(name)}/restore`, { method: "POST" }),

  /** Come `deleteBackup`, ma elimina sul dispositivo remoto connesso. */
  remoteDeleteBackup: (name: string) =>
    request<void>(`/api/remote/backups/${encodeURIComponent(name)}`, { method: "DELETE" }),

  /** PUT /api/project/backup-config — override per-progetto dell'intervallo/
   *  retention di auto-backup. `null`/`undefined` per un campo torna a
   *  ereditare il default di processo (`--auto-backup-interval-minutes`/
   *  `--auto-backup-retention`). Nessun riavvio necessario: il loop lo
   *  rilegge a ogni tick (max 1 minuto di ritardo). */
  updateBackupConfig: (config: { interval_minutes?: number | null; retention?: number | null }) =>
    request<void>("/api/project/backup-config", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/backup-config") },
      body: JSON.stringify(config),
    }),

  // Tags
  writeTag: (id: string, value: number | string | boolean, reason?: string) =>
    request<void>(`/api/tags/${encodeURIComponent(id)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(reason ? { value, reason } : { value }),
    }),

  /** F3.3: re-verifica la password della sessione corrente (comandi critici).
   *  204 = ok (o no-auth mode), 403 = password sbagliata. */
  verifyPassword: (password: string) =>
    request<void>("/api/auth/verify-password", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ password }),
    }),

  // Alarms
  getAlarms: () =>
    request<AlarmState[]>("/api/alarms"),

  /** F7.5 — `reason`: commento della conferma, registrato nel journal di audit
   *  (non nell'evento di storico: vedi AckRequest in router.rs). */
  ackAlarm: (id: string, by?: string, reason?: string) =>
    request<void>(`/api/alarms/${encodeURIComponent(id)}/ack`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ by: by ?? null, reason: reason ?? null }),
    }),

  getAlarmHistory: (params?: { alarm_id?: string; from_ms?: number; to_ms?: number; limit?: number }) => {
    const q = new URLSearchParams();
    if (params?.alarm_id) q.set("alarm_id", params.alarm_id);
    if (params?.from_ms != null) q.set("from_ms", String(params.from_ms));
    if (params?.to_ms != null) q.set("to_ms", String(params.to_ms));
    if (params?.limit != null) q.set("limit", String(params.limit));
    return request<AlarmEvent[]>(`/api/alarms/history?${q}`);
  },

  shelveAlarm: (id: string, reason: string, durationMs: number, shelvedBy: string) =>
    request<void>(`/api/alarms/${encodeURIComponent(id)}/shelve`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ reason, duration_ms: durationMs, shelved_by: shelvedBy }),
    }),

  unshelveAlarm: (id: string) =>
    request<void>(`/api/alarms/${encodeURIComponent(id)}/shelve`, { method: "DELETE" }),

  listShelved: () =>
    request<ShelvedAlarm[]>("/api/alarms/shelved"),

  // Runtime logs (Operator+)
  getLogs: () => request<LogEvent[]>("/api/logs"),
  listLogFiles: () => request<LogFileEntry[]>("/api/logs/files"),
  getLogFile: (date: string) => request<LogEvent[]>(`/api/logs/file?date=${encodeURIComponent(date)}`),

  // Historian
  getHistory: (tag: string, opts?: { fromMs?: number; toMs?: number; limit?: number; backfill?: boolean; ancora?: boolean }) => {
    const params = new URLSearchParams();
    if (opts?.fromMs   !== undefined) params.set("from",     String(opts.fromMs));
    if (opts?.toMs     !== undefined) params.set("to",       String(opts.toMs));
    if (opts?.limit    !== undefined) params.set("limit",    String(opts.limit));
    if (opts?.backfill)               params.set("backfill", "true");
    // Trend e sparkline (1-10-2026): un valore fermo si disegna lo stesso.
    if (opts?.ancora)                 params.set("ancora",   "true");
    const qs = params.toString();
    return request<Sample[]>(
      `/api/history/${encodeURIComponent(tag)}${qs ? "?" + qs : ""}`,
    );
  },

  /** F5.3x/T-70: backfill di un xy_plot. `x`/`y` sono due tag storicizzati
   *  indipendentemente — il server li accoppia per riempimento (forward-fill,
   *  vedi `merge_xy` in hmi-historian), non per timestamp identici. */
  getHistoryXy: (x: string, y: string, opts?: { fromMs?: number; toMs?: number; limit?: number }) => {
    const params = new URLSearchParams({ x, y });
    if (opts?.fromMs !== undefined) params.set("from", String(opts.fromMs));
    if (opts?.toMs   !== undefined) params.set("to",   String(opts.toMs));
    if (opts?.limit  !== undefined) params.set("limit", String(opts.limit));
    return request<XyPoint[]>(`/api/history/xy?${params.toString()}`);
  },

  /** F5.1: storico aggregato a bucket — ~un bucket per pixel qualunque sia
   *  la finestra; min/max preservano i picchi che la media nasconderebbe. */
  getHistoryBuckets: (tag: string, opts: { fromMs: number; toMs: number; bucketMs: number; backfill?: boolean; ancora?: boolean }) => {
    const params = new URLSearchParams({
      from: String(opts.fromMs), to: String(opts.toMs), bucket_ms: String(opts.bucketMs),
    });
    if (opts.backfill) params.set("backfill", "true");
    if (opts.ancora) params.set("ancora", "true");
    return request<BucketSample[]>(
      `/api/history/${encodeURIComponent(tag)}?${params.toString()}`,
    );
  },

  /** GET /api/history/export?tags=a,b&from_ms=&to_ms=
   *  Triggers a browser download of a CSV file with all samples for the given tags. */
  exportHistoryCsv: (tags: string[], fromMs?: number, toMs?: number): void => {
    const params = new URLSearchParams({ tags: tags.join(",") });
    if (fromMs !== undefined) params.set("from_ms", String(fromMs));
    if (toMs   !== undefined) params.set("to_ms",   String(toMs));
    const url = `${getBaseUrl()}/api/history/export?${params}`;
    const a = document.createElement("a");
    a.href = url;
    a.download = "export.csv";
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
  },

  /** GET /api/history/measures?tags=&from_ms=&to_ms= — the measures of the
   *  trend between two markers (phase T3 of the trend plan). `null` from a
   *  runtime without the route: it answers 404, or (an older one) reads
   *  «measures» as the name of a tag and answers a list of samples. */
  getHistoryMeasures: async (tags: string[], fromMs: number, toMs: number): Promise<HistoryMeasures | null> => {
    const params = new URLSearchParams({ tags: tags.join(","), from_ms: String(fromMs), to_ms: String(toMs) });
    try {
      const r = await request<unknown>(`/api/history/measures?${params.toString()}`);
      const ok = typeof r === "object" && r !== null && Array.isArray((r as HistoryMeasures).measures);
      return ok ? (r as HistoryMeasures) : null;
    } catch (e) {
      if (e instanceof Error && / 404 /.test(e.message)) return null;
      throw e;
    }
  },

  /** GET /api/history/:tag/stats?from_ms=&to_ms= */
  getHistoryStats: (tag: string, opts?: { fromMs?: number; toMs?: number }) => {
    const params = new URLSearchParams();
    if (opts?.fromMs !== undefined) params.set("from_ms", String(opts.fromMs));
    if (opts?.toMs   !== undefined) params.set("to_ms",   String(opts.toMs));
    const qs = params.toString();
    return request<HistoryStats>(
      `/api/history/${encodeURIComponent(tag)}/stats${qs ? "?" + qs : ""}`,
    );
  },


  /** Compila senza eseguire (`POST /api/script/check`): nessun tag letto o
   *  scritto. Il bottone «Controlla» dell'editor della logica (08-11-2026). */
  checkScript: (code: string) =>
    request<{
      ok: boolean;
      sandbox_verificata: boolean;
      rilievi: { riga?: number; colonna?: number; messaggio: string; vietato: boolean }[];
    }>("/api/script/check", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code }),
    }),

  /** I nomi che uno script trova già pronti (`GET /api/script/nomi`, L0):
   *  l'elenco unico del runtime, per il completamento dell'editor (L2). */
  nomiScript: () =>
    request<{ forniti: { nome: string; uso: string }[]; builtin_aggiunti: string[]; sandbox_attiva: boolean }>("/api/script/nomi"),

  runFunction: (name: string, args?: Record<string, string | number | boolean>) =>
    request<{
      ok: boolean;
      stdout: string;
      stderr: string;
      sandboxed: boolean;
      error?: string;
    }>(`/api/script/run/${encodeURIComponent(name)}`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ args: args ?? {} }),
    }),

  // Multi-project management (pre-auth — no Bearer needed)
  listProjects: () =>
    request<ProjectListEntry[]>("/api/projects"),

  createProject: async (req: { name: string; template?: string; parent_path?: string; lang?: string; azienda_id?: number; impostazione_iniziale?: boolean }) => {
    const r = await request<{ name: string; riferimento: string }>("/api/projects", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    });
    segnalaCambioProgettoNostro();
    return r;
  },

  browseDirs: (path?: string) =>
    request<BrowseDirsResponse>(
      `/api/fs/browse-dirs${path ? `?path=${encodeURIComponent(path)}` : ""}`,
    ),

  /** Create one folder inside `parent` (which must already exist). */
  createDir: (parent: string, name: string) =>
    request<{ path: string }>("/api/fs/mkdir", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ parent, name }),
    }),

  /**
   * `riferimento` e `<azienda>/<nome>` — l'indirizzo del progetto, non il suo
   * nome: dal 07-10-2026 due aziende possono avere un «impianto» ciascuna, e
   * il nome da solo non dice piu quale. `-` e l'azienda implicita.
   *
   * I due segmenti si codificano **separatamente**: la barra fra loro deve
   * restare una barra, mentre una barra dentro un nome non deve esistere e
   * comunque non passerebbe (`safe_project_name` la rifiuta a monte).
   */
  openProject: async (riferimento: string) => {
    const r = await request<{ name: string; must_login: boolean }>(
      `/api/projects/${rotta(riferimento)}/open`,
      { method: "POST" },
    );
    segnalaCambioProgettoNostro();
    return r;
  },

  closeProject: async () => {
    await request<void>("/api/projects/close", { method: "POST" });
    segnalaCambioProgettoNostro();
  },

  /** Archivia / ripristina (18-10-2026, solo Admin): il progetto resta al suo
   *  posto con un segno, sparisce dall'elenco e non si apre. */
  archiveProject: (riferimento: string) =>
    request<unknown>(`/api/projects/${rotta(riferimento)}/archive`, { method: "POST" }),
  unarchiveProject: (riferimento: string) =>
    request<unknown>(`/api/projects/${rotta(riferimento)}/unarchive`, { method: "POST" }),

  /** The trash (13-11-2026): the X moves a project there; it is deleted for
   *  good after 30 days, or at once with `deleteProject` («Delete now»). */
  trashProject: (riferimento: string) =>
    request<unknown>(`/api/projects/${rotta(riferimento)}/trash`, { method: "POST" }),
  untrashProject: (riferimento: string) =>
    request<unknown>(`/api/projects/${rotta(riferimento)}/untrash`, { method: "POST" }),

  deleteProject: (riferimento: string) =>
    request<void>(`/api/projects/${rotta(riferimento)}`, { method: "DELETE" }),

  renameProject: (riferimento: string, newName: string) =>
    request<{ name: string }>(`/api/projects/${rotta(riferimento)}/rename`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ new_name: newName }),
    }),

  /** `git`: what the copy does with the repository (21-11-2026); absent on a
   *  repository the server makes it a new one. */
  /** `newPlant` (27-11-2026): the copy is another plant — a new `plant_id`,
   *  and no `history/` or `backups/`. Absent = a copy of the same plant. */
  duplicateProject: (riferimento: string, newName: string, git?: CopyRepository, newPlant?: boolean) =>
    request<{ name: string }>(`/api/projects/${rotta(riferimento)}/duplicate`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ new_name: newName, ...(git ? { git } : {}), ...(newPlant ? { new_plant: true } : {}) }),
    }),

  // Template gallery (pre-auth)
  /** The templates, with name and description in `lang` (the IDE language);
   *  the server falls back to English, then Italian. */
  listTemplates: (lang?: string) =>
    request<TemplateEntry[]>(lang ? `/api/templates?lang=${encodeURIComponent(lang)}` : "/api/templates"),

  // Upload a project ZIP to create a new project (pre-auth).
  // `name` is optional — falls back to the name in manifest.json inside the ZIP.
  // Il catalogo dei dispositivi noti, riletto dal runtime a ogni richiesta (04-10-2026).
  catalogoDispositivi: () => request<ElencoCatalogo>("/api/catalogo/dispositivi"),
  voceCatalogo: (id: string) => request<VoceCatalogo>(`/api/catalogo/dispositivi/${id}`),
  /** L'icona di una voce: un file accanto al suo JSON, servito pre-auth (un <img> non porta il token). */
  urlFileCatalogo: (marca: string, file: string) => [getBaseUrl(), "api/catalogo/dispositivi", marca, file].join("/"),

  // Stato delle sorgenti avviate e dei loro dispositivi (04-10-2026).
  statoSorgenti: () =>
    request<Record<string, StatoSorgente>>("/api/sources/stato"),
  /** Lo stesso, del **dispositivo connesso** (dalla 2.12.0-rc.23). */
  remoteStatoSorgenti: () =>
    request<Record<string, StatoSorgente>>("/api/remote/sources/stato"),

  /** The test read of a Modbus device (05-12-2026, plan
   *  docs/plans/2026-12-05-valori-live-dei-dispositivi.md): the runtime that
   *  sees the field reads the rows once, with no tag. */
  modbusTestRead: (req: ModbusTestReadRequest): Promise<ModbusTestReadResponse> =>
    suImpianto<ModbusTestReadResponse>("/api/sources/modbus/read", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    }),

  /** «Applica ora» (17-12-2026, plan
   *  docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase
   *  2): the runtime that sees the field writes the setup of one device now,
   *  and says what happened to each parameter. Admin only. */
  modbusApplySetup: (req: ModbusApplySetupRequest): Promise<ModbusApplySetupResponse> =>
    suImpianto<ModbusApplySetupResponse>("/api/sources/modbus/setup", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    }),

  /** The commissioning of a module (17-12-2026, plan
   *  docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase
   *  4): the runtime that sees the field runs the recipe (identity read, FC06
   *  writes one at a time, save) and says what happened to each step. Admin
   *  only. A refusal before the wire comes back as a 409 with a code. */
  modbusMessaInServizio: (req: ModbusMessaInServizioRequest): Promise<ModbusMessaInServizioResponse> =>
    suImpianto<ModbusMessaInServizioResponse>("/api/sources/modbus/messa-in-servizio", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    }),

  // MQTT broker browse: connect ephemerally, subscribe #, return discovered topics.
  browseMqttTopics: (req: MqttBrowseRequest): Promise<MqttBrowseResponse> =>
    suImpianto<MqttBrowseResponse>("/api/sources/mqtt/browse", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    }),

  browseOpcUa: (req: OpcUaBrowseRequest): Promise<OpcUaBrowseResponse> =>
    suImpianto<OpcUaBrowseResponse>("/api/sources/opcua/browse", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    }),

  browseHaEntities: (sourceId: string, domainFilter?: string): Promise<HaBrowsedEntity[]> =>
    suImpianto<HaBrowsedEntity[]>("/api/sources/ha/browse", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ source_id: sourceId, domain_filter: domainFilter ?? null }),
    }),

  detectOpcUaEuromap: (req: OpcUaDetectEuromapRequest): Promise<OpcUaEuromapDetection> =>
    suImpianto<OpcUaEuromapDetection>("/api/sources/opcua/detect-euromap", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    }),

  // OPC-UA historical read — fetches raw data directly from the server's historian (Operator+)
  readOpcUaHistory: (req: OpcUaHistoryRequest) =>
    request<OpcUaHistoricalSample[]>("/api/sources/opcua/history", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    }),

  // OPC-UA certificate trust management — **tutto Admin** dal 23-10-2026
  // (decisione 7 del piano dei certificati): l'elenco era Supervisor, ma chi lo
  // vede vede le impronte dei server a cui il progetto si collega.
  // ── La vista dei certificati (25-10-2026, decisioni 3, 4 e 8) ──────────────
  // Funzioni esplicite per lato, **non** `suImpianto`: le due colonne della
  // vista parlano ciascuna col suo, anche con un pannello collegato.
  // ── Dove se ne va il tempo (26-10-2026): leggerle accende il viewer ────────
  prestazioni: (remoto: boolean) =>
    request<Prestazioni>(remoto ? "/api/remote/prestazioni" : "/api/prestazioni"),
  certificati: (remoto: boolean) =>
    request<InventarioCertificati>(remoto ? "/api/remote/certificati" : "/api/certificati"),
  dimenticaImpronta: (remoto: boolean, archivio: "dispositivi" | "mqtt", chiave: string) =>
    request<{ tolta: boolean }>(remoto ? "/api/remote/certificati/dimentica" : "/api/certificati/dimentica", {
      method: "POST", body: JSON.stringify({ archivio, chiave }),
    }),
  fidatiCertificatoOpcUa: (remoto: boolean, sourceId: string, filename: string) =>
    request<void>(
      `${remoto ? "/api/remote" : "/api"}/sources/${encodeURIComponent(sourceId)}/opcua/certs/${encodeURIComponent(filename)}/trust`,
      { method: "POST" },
    ),
  eliminaCertificatoOpcUa: (remoto: boolean, sourceId: string, filename: string) =>
    request<void>(
      `${remoto ? "/api/remote" : "/api"}/sources/${encodeURIComponent(sourceId)}/opcua/certs/${encodeURIComponent(filename)}`,
      { method: "DELETE" },
    ),

  listOpcUaCerts: (sourceId: string) =>
    suImpianto<OpcUaCertEntry[]>(`/api/sources/${encodeURIComponent(sourceId)}/opcua/certs`),

  trustOpcUaCert: (sourceId: string, filename: string) =>
    suImpianto<void>(
      `/api/sources/${encodeURIComponent(sourceId)}/opcua/certs/${encodeURIComponent(filename)}/trust`,
      { method: "POST" },
    ),

  deleteOpcUaCert: (sourceId: string, filename: string) =>
    suImpianto<void>(
      `/api/sources/${encodeURIComponent(sourceId)}/opcua/certs/${encodeURIComponent(filename)}`,
      { method: "DELETE" },
    ),

  getSystemStatus: (): Promise<SystemStatus> => request("/api/system"),

  /** Come `getSystemStatus`, ma per il dispositivo remoto connesso — usata da
   *  `SystemTab` al posto della locale quando `remoteConnected` è vero: "il
   *  runtime" da mostrare è quello a cui si è connessi, non un secondo
   *  riquadro affiancato. */
  remoteGetSystemStatus: (): Promise<SystemStatus> => request("/api/remote/system"),

  systemStop:   () => request<void>("/api/system/stop",   { method: "POST" }),
  systemStart:  () => request<void>("/api/system/start",  { method: "POST" }),
  systemReboot: () => request<void>("/api/system/reboot", { method: "POST" }),
  getTlsStatus:      () => request<StatoTls>("/api/system/tls"),
  generateTlsCert:   () => request<void>("/api/system/tls/generate", { method: "POST" }),
  uploadTlsCert:     (cert_pem: string, key_pem: string) =>
    request<void>("/api/system/tls", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ cert_pem, key_pem }),
    }),
  removeTlsCert:     () => request<void>("/api/system/tls",          { method: "DELETE" }),

  // Le stesse quattro **sul dispositivo connesso** (decisione 2 del piano dei
  // certificati, 23-10-2026). Prima non esistevano, e con un pannello collegato
  // la card «Certificato TLS» governava il PC su cui gira l'IDE mentre tutto il
  // resto della scheda Device parlava col pannello.
  remoteGetTlsStatus:    () => request<StatoTls>("/api/remote/system/tls"),
  remoteGenerateTlsCert: () => request<void>("/api/remote/system/tls/generate", { method: "POST" }),
  remoteUploadTlsCert:   (cert_pem: string, key_pem: string) =>
    request<void>("/api/remote/system/tls", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ cert_pem, key_pem }),
    }),
  remoteRemoveTlsCert:   () => request<void>("/api/remote/system/tls",         { method: "DELETE" }),

  // ── Assistente IA (T-50) ──────────────────────────────────────────────────
  // Esistono **solo** sull'istanza IDE (avviata senza viewer): su un runtime
  // che serve un impianto rispondono 404, e il pannello lo tratta come «qui non
  // si configura», non come un errore.
  getAiConfig: () => request<AiConfig>("/api/ai/config"),
  /** The AI spending history of the installation, by month, purpose and provider. */
  getAiSpending: () => request<AiSpending>("/api/ai/spending"),
  /** Gli scopi da cambiare: `null` toglie la scelta (simboli e traduzione
   *  tornano all'assistente). Le chiavi hanno la loro rotta. */
  putAiScopi: (scopi: Partial<Record<ScopoIa, ScopoIaCfg | null>>) =>
    request<{ ok: boolean; riconnetti: boolean }>("/api/ai/config", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ scopi }),
    }),
  /** The AI keys of the logged-in user (cloud): provider and last four letters, never the value. */
  getMyAiKeys: () => request<MyAiKey[]>("/api/identity/ai-keys"),
  putMyAiKey: (provider: string, key: string) =>
    request<void>(`/api/identity/ai-keys/${encodeURIComponent(provider)}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ key }),
    }),
  deleteMyAiKey: (provider: string) =>
    request<void>(`/api/identity/ai-keys/${encodeURIComponent(provider)}`, { method: "DELETE" }),
  /** «Test the key» with the user's own key: the provider's models, in alphabetical order. */
  testMyAiKey: (provider: string) =>
    request<{ ok: boolean; models?: string[]; error?: string }>(`/api/identity/ai-keys/${encodeURIComponent(provider)}/test`, { method: "POST" }),
  /** The model preferred for a provider; null = the provider's default. */
  putMyAiModel: (provider: string, model: string | null) =>
    request<void>(`/api/identity/ai-keys/${encodeURIComponent(provider)}/model`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ model }),
    }),
  putAiChiave: (fornitore: string, chiave: string) =>
    request<{ ok: boolean; cambiata: boolean }>("/api/ai/chiavi", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ fornitore, chiave }),
    }),
  deleteAiChiave: (fornitore: string) =>
    request<{ ok: boolean; cera: boolean }>("/api/ai/chiavi", {
      method: "DELETE",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ fornitore }),
    }),
  /** «Prova la chiave»: l'elenco dei modelli del fornitore, gratis. For the
   *  local model, `local` tests the address typed and not saved yet. */
  provaAiChiave: (fornitore: string, local?: { url: string; chiave?: string }) =>
    request<{ ok: boolean; modelli?: string[]; errore?: string; codice?: AiErrorCode }>("/api/ai/chiavi/prova", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ fornitore, ...local }),
    }),
  /** The local model: an empty `url` removes it, key included. A `key` left
   *  out keeps the saved one. */
  putAiLocal: (local: { url: string; model: string; key?: string; sees_images: boolean }) =>
    request<{ ok: boolean; riconnetti: boolean }>("/api/ai/local", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(local),
    }),
  /** The providers the account prefers where a project chose none (cloud). */
  getMyAiPreferences: () => request<MyAiPreferences>("/api/identity/ai-preferences"),
  /** A field left out is not touched; null takes the preference away. */
  putMyAiPreferences: (p: Partial<MyAiPreferences>) =>
    request<void>("/api/identity/ai-preferences", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(p),
    }),
  /** The IDE preferences of the account (theme, language, layout…): `null`
   *  when none was saved. 404 on an installation without accounts. */
  getIdePreferences: () => request<{ prefs: Record<string, unknown> | null }>("/api/identity/ide-preferences"),
  putIdePreferences: (prefs: object) =>
    request<void>("/api/identity/ide-preferences", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ prefs }),
    }),
  /** The AI price list of the platform: the prices in effect, and the manual
   *  rows as they were written. */
  getAiPrices: () =>
    request<{ resolved: AiPriceList; manual: unknown }>("/api/amministrazione/ai-prices"),
  /** The manual rows, whole: the server refuses them all on a wrong price. */
  putAiPrices: (manual: unknown) =>
    request<AiPriceList>("/api/amministrazione/ai-prices", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(manual),
    }),
  /** «Update now»: downloads models.dev without waiting for the daily round. */
  refreshAiPrices: () =>
    request<AiPriceList>("/api/amministrazione/ai-prices/refresh", { method: "POST" }),

  // ── Fornitore di traduzione automatica (F5) ───────────────────────────────
  // Stesso principio dell'assistente IA sopra: solo istanza IDE, 404 altrove.
  getConfigTraduzione: () => request<ConfigTraduzione>(URL_CONFIG_TRADUZIONE),
  putConfigTraduzione: (fornitore: string, url?: string, chiave?: string) =>
    request<{ ok: boolean }>(URL_CONFIG_TRADUZIONE, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      // `chiave` si omette per lasciare quella salvata — stessa convenzione
      // di `putAiConfig`.
      body: JSON.stringify({ fornitore, url, chiave }),
    }),
  deleteConfigTraduzioneChiave: (fornitore: string) =>
    request<void>(URL_CONFIG_TRADUZIONE, {
      method: "DELETE",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ fornitore }),
    }),

  getAuditTail: (limit = 200): Promise<AuditEntry[]> =>
    request(`/api/audit?limit=${limit}`),
  getAuditVerify: (): Promise<AuditVerifyReport> =>
    request("/api/audit/verify"),

  // Datastores (runtime stats + admin ops)
  datastoreStats: (id: string) =>
    request<DatastoreStats>(`/api/datastores/${encodeURIComponent(id)}/stats`),

  testDatastore: (id: string) =>
    suImpianto<string>(`/api/datastores/${encodeURIComponent(id)}/test`, { method: "POST" }),

  purgeDatastore: (id: string, body: { retention_rows?: number; retention_days?: number }) =>
    request<{ deleted: number }>(`/api/datastores/${encodeURIComponent(id)}/purge`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    }),

  /** GET /api/datastores/:id/tags — tag con campioni nel DB, con quelli
   *  **orfani** già individuati: hanno storico ma il runtime non conosce più
   *  quel tag (rinominato o rimosso). Il confronto lo fa il backend contro i tag
   *  che ha davvero in memoria, non contro la sola lista dichiarata. */
  listDatastoreTags: (id: string) =>
    request<{ db_tags: string[]; orphan_tags: string[] }>(
      `/api/datastores/${encodeURIComponent(id)}/tags`,
    ),

  /** POST /api/project/tag-renames — the history follows a tag rename: the
   *  runtime adds the entry to `project.yaml` and applies it at once to the
   *  history of the active project. The deploy takes it to the panel. */
  addTagRename: (from: string, to: string) =>
    request<{ rename: TagRename; applied: number }>(URL_TAG_RENAMES, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ from, to }),
    }),

  /** POST /api/datastores/:id/delete-tag — cancella lo storico di un tag.
   *  Irreversibile, audit-logged lato runtime. */
  deleteTagHistory: (id: string, tag: string) =>
    request<{ deleted: number }>(`/api/datastores/${encodeURIComponent(id)}/delete-tag`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ tag }),
    }),

  /** POST /api/datastores/:id/clean-history — con `anteprima` conta e basta;
   *  senza, copia di sicurezza accanto al database, poi toglie i campioni dei
   *  tag senza storico e le ripetizioni, e compatta. `remoto`: sul dispositivo
   *  collegato, via `/api/remote/database/:id/clean-history`. */
  /** Versione, canale e versione disponibile del runtime collegato. */
  /** Lo stato dell'aggiornamento di **questo** runtime, non di uno remoto: lo
   *  chiede il viewer sul pannello, che parla col runtime su cui gira. */
  statoAggiornamento: () => request<StatoAggiornamento>("/api/update/status"),
  avviaAggiornamento: () => request<StatoAggiornamento>("/api/update/apply", { method: "POST" }),
  /** L'esito `id` è stato chiuso sullo schermo: il runtime non lo ripropone. */
  esitoVisto: (id: number) => request<void>(`/api/update/esito/${id}/visto`, { method: "POST" }),
  /** «Ignora questa versione» (Admin); `null` smette di ignorare. */
  ignoraVersione: (versione: string | null) =>
    request<void>("/api/update/ignora", { method: "POST", body: JSON.stringify({ versione }) }),
  /** Il pannello riscrive i suoi quadlet e si riavvia (02-10-2026). */
  aggiornaQuadlet: () => request<StatoQuadlet>("/api/quadlet/aggiorna", { method: "POST" }),
  /** La risposta alla domanda dopo un aggiornamento, sul pannello stesso. */
  confermaAggiornamento: (scelta: SceltaConferma) =>
    request<{ scelta: string }>("/api/aggiornamento/conferma", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ scelta }),
    }),
  /** The firewall of the connected panel (26-11-2026). */
  remoteFirewall: () => request<FirewallView>("/api/remote/firewall"),
  remoteFirewallApply: (ops: FirewallOp[]) =>
    request<{ confirm_within_secs: number }>("/api/remote/firewall/apply", {
      method: "POST",
      body: JSON.stringify({ ops }),
    }),
  remoteFirewallConfirm: () => request<void>("/api/remote/firewall/confirm", { method: "POST", body: "{}" }),
  remoteFirewallRollback: () => request<void>("/api/remote/firewall/rollback", { method: "POST", body: "{}" }),
  /** Le origini ammesse a mostrare il dispositivo collegato in un iframe (C6). */
  remoteOriginiIframe: () => request<{ origini_iframe: string[] }>("/api/remote/security/frame-origins"),
  remoteScriviOriginiIframe: (origini_iframe: string[]) =>
    request<{ origini_iframe: string[] }>("/api/remote/security/frame-origins", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ origini_iframe }),
    }),
  remoteStatoAggiornamento: () => request<StatoAggiornamento>("/api/remote/update/status"),
  /** La finestra dell'aggiornamento e l'orologio del pannello collegato. */
  remoteFinestra: () => request<VistaFinestra>("/api/remote/update/schedule"),
  remoteScriviFinestra: (r: RichiestaFinestra) =>
    request<VistaFinestra>("/api/remote/update/schedule", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(r),
    }),
  /** «Aggiorna ora»: il dispositivo avvia podman-auto-update e si riavvia. */
  remoteAvviaAggiornamento: () =>
    request<StatoAggiornamento>("/api/remote/update/apply", { method: "POST" }),
  /** The update channel of the connected device (25-11-2026). With a version
   *  higher than the one that runs on that channel the device switches now
   *  (`disponibile` set in the answer); otherwise the choice waits. */
  remoteCambiaCanale: (channel: UpdateChannelName | "none") =>
    request<StatoAggiornamento>("/api/remote/update/channel", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ channel }),
    }),
  /** The versions the connected device can be fixed to (26-11-2026). An
   *  older device answers with an error: the IDE hides the choice. */
  remoteUpdateVersions: () => request<UpdateVersions>("/api/remote/update/versions"),
  /** Fixes the connected device to a version (26-11-2026): the data
   *  snapshot, then the installer and a restart of about one minute. */
  remoteFixVersion: (pin: string) =>
    request<StatoAggiornamento>("/api/remote/update/channel", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ pin }),
    }),
  /** Riscrive i quadlet del pannello dai template della sua immagine (02-10-2026):
   *  il pannello si riavvia. */
  remoteAggiornaQuadlet: () =>
    request<StatoQuadlet>("/api/remote/quadlet/aggiorna", { method: "POST" }),
  remoteInstallaOpenplc: () =>
    request<{ avviata: boolean }>("/api/remote/openplc/installa", { method: "POST" }),
  /** La risposta alla domanda dopo un aggiornamento, sul pannello collegato. */
  remoteConfermaAggiornamento: (scelta: SceltaConferma) =>
    request<{ scelta: string }>("/api/remote/aggiornamento/conferma", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ scelta }),
    }),
  /** L'istantanea dei dati sul pannello collegato, prima di un deploy da archivio. */
  remoteIstantanea: () =>
    request<{ versione: string; quando_ms: number; byte: number }>("/api/remote/aggiornamento/istantanea", { method: "POST" }),

  /** Ripristina l'immagine di accensione di fabbrica sul dispositivo collegato
   *  (`ResetBackgroundImage`). Risponde con lo stato nuovo. */
  ripristinaImmagineFabbrica: () =>
    request<BootImageStato>("/api/remote/boot-image/reset", { method: "POST" }),

  pulisciStorico: (id: string, anteprima: boolean, remoto = false) =>
    request<{
      anteprima: boolean;
      esito: { non_storicizzati: number; ripetuti: number; restanti: number };
      copia?: string; bytes_before?: number; bytes_after?: number;
    }>(remoto
      ? `/api/remote/database/${encodeURIComponent(id)}/clean-history`
      : `/api/datastores/${encodeURIComponent(id)}/clean-history`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ anteprima }),
    }),

  /** Ritenzione automatica (20-10-2026): lo stato per datastore, con l'anteprima di
   *  quelli da confermare. `remoto` = quello del dispositivo collegato, coi suoi numeri. */
  statoRitenzione: (remoto = false) =>
    request<StatoRitenzione>(remoto ? "/api/remote/datastores/retention" : "/api/datastores/retention"),

  /** Conferma del primo giro di ritenzione di un datastore (Admin, nell'audit). */
  confermaRitenzione: (id: string, remoto = false) =>
    request<StatoRitenzione>(remoto
      ? `/api/remote/datastores/${encodeURIComponent(id)}/retention/confirm`
      : `/api/datastores/${encodeURIComponent(id)}/retention/confirm`, { method: "POST" }),

  /** PUT /api/project/retention-time — `null` torna all'ora predefinita (03:00). */
  updateRitenzioneOra: (ora: string | null) =>
    request<void>("/api/project/retention-time", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/retention-time") },
      body: JSON.stringify({ ora }),
    }),

  /** POST /api/datastores/:id/vacuum — recupera spazio su disco (SQLite).
   *  Ritorna le dimensioni prima/dopo: senza quelle non si distingue un VACUUM
   *  riuscito da uno che non aveva nulla da liberare. */
  vacuumDatastore: (id: string) =>
    request<{ bytes_before: number; bytes_after: number; bytes_freed: number }>(
      `/api/datastores/${encodeURIComponent(id)}/vacuum`, { method: "POST" },
    ),

  exportDatastore: (id: string, opts?: { tags?: string[]; fromMs?: number; toMs?: number }) => {
    const params = new URLSearchParams();
    if (opts?.tags?.length)    params.set("tags",    opts.tags.join(","));
    if (opts?.fromMs != null)  params.set("from_ms", String(opts.fromMs));
    if (opts?.toMs   != null)  params.set("to_ms",   String(opts.toMs));
    const qs = params.toString();
    return request<{ tag_id: string; samples: Sample[] }[]>(
      `/api/datastores/${encodeURIComponent(id)}/export${qs ? "?" + qs : ""}`,
    );
  },

  /** GET /api/datastores/:id/download — file SQLite grezzo (copia consistente
   *  via VACUUM INTO lato server), per archiviarlo. Ritorna la `Response` grezza
   *  come `exportProjectZip`, così il chiamante ne fa un Blob da scaricare. */
  downloadDatastoreDb: async (id: string): Promise<Response> => {
    const path = `/api/datastores/${encodeURIComponent(id)}/download`;
    const res = await fetch(`${getBaseUrl()}${path}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      throw new Error(`API ${path}: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    return res;
  },

  /** POST /api/datastores/:id/upload — sostituisce il file database (backup
   *  automatico del precedente lato server). `requires_restart` è sempre
   *  `true`: nessun hot-swap della connessione live, va riavviato il runtime. */
  uploadDatastoreDb: async (
    id: string, file: Blob,
  ): Promise<{ bytes_written: number; backup_path: string; requires_restart: boolean }> => {
    const path = `/api/datastores/${encodeURIComponent(id)}/upload`;
    const res = await fetch(`${getBaseUrl()}${path}`, {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/octet-stream" }),
      body: file,
    });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      throw await rifiutoDaRisposta(res, (body) => `API ${path}: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    return res.json();
  },

  /** Come `downloadDatastoreDb`, ma per il datastore del **dispositivo remoto
   *  connesso** (proxy lato backend locale — il browser non parla mai
   *  direttamente col device, stesso principio di `pushUsersToRuntime`). */
  remoteDownloadDatastoreDb: async (id: string): Promise<Response> => {
    const path = `/api/remote/database/${encodeURIComponent(id)}/download`;
    const res = await fetch(`${getBaseUrl()}${path}`, { headers: authHeaders() });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      throw new Error(`API ${path}: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    return res;
  },

  /** Come `uploadDatastoreDb`, ma per il dispositivo remoto connesso. */
  remoteUploadDatastoreDb: async (
    id: string, file: Blob,
  ): Promise<{ bytes_written: number; backup_path: string; requires_restart: boolean }> => {
    const path = `/api/remote/database/${encodeURIComponent(id)}/upload`;
    const res = await fetch(`${getBaseUrl()}${path}`, {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/octet-stream" }),
      body: file,
    });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      throw new Error(`API ${path}: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    return res.json();
  },

  // Project datastores config (saved as part of PUT /api/project/tags — uses existing endpoint)
  saveDatastores: (datastores: DatastoreConfig[]) =>
    request<void>("/api/project/datastores", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/datastores") },
      body: JSON.stringify(datastores),
    }),

  saveGlobalScripts: (scripts: GlobalScriptDef[]) =>
    request<void>("/api/project/global-scripts", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/global-scripts") },
      body: JSON.stringify(scripts),
    }),

  /** The energy section (05-12-2026): `null` takes it away. */
  saveEnergy: (energy: EnergyConfig | null) =>
    request<void>("/api/project/energy", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/energy") },
      body: JSON.stringify(energy),
    }),
  /** The engine of the energy, of this instance or of the linked panel. */
  energyStatus: (remoto: boolean) =>
    request<{ elements: { id: string; coverage_7d_pct: number }[]; minute_days: number }>(
      remoto ? "/api/remote/energy/status" : "/api/energy/status"),
  /** The energy of a node per bucket; with `children`, each child and the part
   *  not attributed (06-12-2026, the object «Energy»). */
  energySeries: (remoto: boolean, q: { node: string; from: number; to: number; grain: string; children?: boolean }) =>
    request<EnergySeries>((remoto ? "/api/remote/energy/series" : "/api/energy/series") + "?" + energyQuery(q)),
  /** The node, its children and the part not attributed, over a period. */
  energyBreakdown: (remoto: boolean, q: { node: string; from: number; to: number }) =>
    request<EnergyBreakdown>((remoto ? "/api/remote/energy/breakdown" : "/api/energy/breakdown") + "?" + energyQuery(q)),
  /** The totals of a period by role, for the tiles. */
  energySummary: (remoto: boolean, q: { from: number; to: number }) =>
    request<EnergySummary>((remoto ? "/api/remote/energy/summary" : "/api/energy/summary") + "?" + energyQuery(q)),
  saveReports: (reports: ReportDef[]) =>
    request<void>("/api/project/reports", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/reports") },
      body: JSON.stringify(reports),
    }),
  /** I report coi loro file, di questa istanza o del pannello collegato. */
  reports: (remoto: boolean) => request<ReportElenco[]>(remoto ? "/api/remote/reports" : "/api/reports"),
  generaReport: (remoto: boolean, id: string) =>
    request<FileReport[]>(`${remoto ? "/api/remote/reports" : "/api/reports"}/${encodeURIComponent(id)}/genera`, { method: "POST" }),
  /** The PDF of a report of the form, saved or not: the panel makes it from
   *  its history, and writes nothing. */
  previewReport: async (remoto: boolean, def: ReportDef): Promise<Blob> => {
    const res = await fetch(`${getBaseUrl()}${remoto ? "/api/remote/reports" : "/api/reports"}/preview`, {
      method: "POST", headers: authHeaders({ "Content-Type": "application/json" }), body: JSON.stringify(def),
    });
    if (!res.ok) throw new Error(`${res.status} ${await res.text()}`);
    return new Blob([await res.arrayBuffer()], { type: "application/pdf" });
  },
  scaricaReport: async (remoto: boolean, id: string, file: string): Promise<Blob> => {
    const res = await fetch(`${getBaseUrl()}${remoto ? "/api/remote/reports" : "/api/reports"}/${encodeURIComponent(id)}/${encodeURIComponent(file)}`, { headers: authHeaders() });
    if (!res.ok) throw new Error(`${res.status} ${await res.text()}`);
    return res.blob();
  },

  /** Un SMS di prova col Twilio del progetto (P4). */
  provaSms: (numero: string) =>
    request<void>("/api/telefono/prova", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ numero }) }),

  /** PUT /api/project/ldap — `null` removes it. */
  saveLdap: (config: LdapConfig | null) =>
    request<void>("/api/project/ldap", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/ldap") },
      body: JSON.stringify(config),
    }),
  /** «Prova connessione»: the server and the service account; with a user, also their role. */
  testLdap: (config: LdapConfig | null, username?: string, password?: string) =>
    request<{ ok: boolean; code?: string; message?: string; role?: string; zones?: string[] }>("/api/auth/ldap/test", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ config, username, password }),
    }),

  saveNotifications: (config: NotificationConfig | null) =>
    request<void>("/api/project/notifications", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/notifications") },
      body: JSON.stringify(config),
    }),

  /** PUT /api/project/target — il motore di rendering del progetto (T-58).
   *  `null` toglie il campo, cioè torna al default: un progetto senza `target`
   *  è web, come tutti quelli creati prima che il campo esistesse.
   *
   *  Non è decorativo: il runtime del pannello commuta lo schermo fra browser e
   *  viewer LVGL (via D-Bus, dal 29-09-2026) al deploy successivo. */
  updateProjectTarget: (target: { kind: ProjectTargetKind } | null) =>
    request<void>("/api/project/target", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/target") },
      body: JSON.stringify(target),
    }),

  /** Lo stile dei simboli del progetto; `null` = tutto predefinito. */
  /** Le regole IA del progetto; `null` = nessuna. */
  updateProjectAi: (regole: import("@/types").RegoleIa | null) =>
    request<void>("/api/project/ai", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/ai") },
      body: JSON.stringify(regole),
    }),
  updateSymbolStyle: (stile: import("@/symbols/stileProgetto").StileSimboliProgetto | null) =>
    request<void>("/api/project/symbol-style", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/symbol-style") },
      body: JSON.stringify(stile),
    }),

  /** The object style of the project: `null` = classic, the key leaves the file. */
  updateObjectStyle: (style: import("@/objectStyle").ObjectStyle | null) =>
    request<void>("/api/project/object-style", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/object-style") },
      body: JSON.stringify(style),
    }),

  /** La finestra «Impostazioni progetto» aperta da sola su un progetto appena
   *  creato è stata chiusa: non si riapre più da sola (08-11-2026). */
  fineImpostazioneIniziale: () =>
    request<void>("/api/project/impostazione-iniziale", {
      method: "DELETE",
      headers: { ...seVersionato("/api/project/impostazione-iniziale") },
    }),

  /** Lo schermo del pannello (12-11-2026): fotogrammi al secondo; dal 13-11
   *  luce, riposo e beep. Sostituisce tutto `pannello`: chi salva un campo
   *  passa anche gli altri (`salvaPannello` in `EditorShell.tsx`). */
  updatePannello: (pannello: PannelloConfig | null) =>
    request<void>("/api/project/pannello", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/pannello") },
      body: JSON.stringify(pannello),
    }),

  /** The panel this project remembers (`null` forgets it). Never a password. */
  setLastDevice: (device: { url: string; username?: string } | null) =>
    request<void>("/api/project/last-device", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/last-device") },
      body: JSON.stringify(device),
    }),

  /** The device control panel of the project: the switch and, when given, a
   *  new service PIN (sent in plain, stored hashed). `reset_pin` goes back to
   *  the device's initial PIN. */
  updateControlPanel: (body: { enabled: boolean; gesture_enabled?: boolean; button_enabled?: boolean; pin?: string; reset_pin?: boolean; reboot_corner_enabled?: boolean }) =>
    request<void>("/api/project/control-panel", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/control-panel") },
      body: JSON.stringify(body),
    }),

  updatePageLayout: (config: PageLayoutConfig | null) =>
    request<void>("/api/project/page-layout", {
      method: "PUT",
      headers: { "Content-Type": "application/json", ...seVersionato("/api/project/page-layout") },
      body: JSON.stringify(config),
    }),

  /** Manda un'email di prova e **aspetta** l'esito: a differenza degli invii
   *  veri, qui l'errore è il prodotto — è quello che dice se host, porta,
   *  credenziali e STARTTLS sono giusti. Risolve con l'elenco dei destinatari
   *  a cui è partita. La password si passa così com'è: se è il placeholder
   *  mascherato (o vuota) il server usa quella salvata, e la prova percorre la
   *  stessa catena degli allarmi. */
  testEmail: (req: { smtp: SmtpConfig; to?: string[] }) =>
    request<string>("/api/notifications/test-email", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    }),

  /** Send a one-off Telegram test message. Resolves on success; rejects with
   *  the server's error text (bad token / chat id / network) on failure. */
  testTelegram: (req: { bot_token: string; chat_ids: string[]; text?: string }) =>
    request<void>("/api/notifications/test-telegram", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    }),

  /** Elenca le chat che hanno scritto al bot, chiedendolo al runtime. Passare
   *  il token così com'è: se è il placeholder mascherato (o vuoto) il server
   *  usa quello salvato — il browser non ha mai il segreto in chiaro dopo un
   *  cambio di tab. */
  /** Chi è il bot di questo token: serve a dire all'utente a chi scrivere. */
  telegramBotIdentity: (botToken: string) =>
    request<{ username: string; nome: string }>("/api/notifications/telegram-bot", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ bot_token: botToken }),
    }),

  detectTelegramChats: (botToken: string) =>
    request<{ id: string; label: string; type: string }[]>("/api/notifications/telegram-chats", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ bot_token: botToken }),
    }),

  /** Claim the project lock for this tab, or keep it alive (21-11-2026). */
  projectLock: (tab: string, take = false) =>
    request<{ held: boolean; holder?: LockHolder }>("/api/project/lock", {
      method: "POST", body: JSON.stringify({ tab, take }),
    }),

  releaseProjectLock: (tab: string) =>
    request<void>("/api/project/lock/release", { method: "POST", body: JSON.stringify({ tab }) }),

  /** The same release when the page goes away: `keepalive` outlives it, and
   *  unlike `sendBeacon` it carries the token. */
  releaseProjectLockOnExit: (tab: string) => {
    try {
      void fetch(`${getBaseUrl()}/api/project/lock/release`, {
        method: "POST", keepalive: true,
        headers: authHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ tab }),
      }).catch(() => {});
    } catch { /* the page is going away anyway */ }
  },

  getGitStatus: () =>
    request<import("../types").GitStatus>("/api/project/git-status"),

  triggerDeploy: () =>
    request<{ message: string }>("/api/project/deploy", { method: "POST" }),

  triggerRollback: () =>
    request<{ message: string }>("/api/project/rollback", { method: "POST" }),

  /** Q48: installa il runtime come container rootless su un dispositivo, via
   *  ssh — lo stesso endpoint di Configurazione → Istanza → Device → Connessione. Restituisce la
   *  Response grezza perché il corpo è un registro in streaming; il chiamante
   *  legge le righe e riconosce quelle «a macchina» (AZIONE: …). */
  /** POST /api/remote/deploy — distribuisce il progetto al runtime remoto
   *  connesso. Restituisce la `Response` **grezza**: il corpo è un registro in
   *  streaming che il chiamante legge riga per riga.
   *
   *  Non lancia sul 428: quello non è un errore ma «serve una conferma» (vedi
   *  `store/conferme428.ts`) — per esempio il progetto non ha utenti e il
   *  dispositivo ne ha. Il corpo dice quale. Vedi `cfg.deployNoUsersConfirm`.
   *
   *  Unico punto in cui si compone il corpo: prima la `fetch` era scritta due
   *  volte (qui e nell'auto-deploy dello store), ed è così che i due percorsi
   *  divergono senza che nessuno se ne accorga. */
  deployToRuntime: async (opts: { replaceUsers: boolean; keepPasswords?: boolean; confirmNoUsers?: boolean; conSegreti?: boolean; confirmReplace?: boolean; confirmMissingSymbols?: boolean; confirmUsersChange?: boolean; confirmRotation?: boolean; replaceMode?: string | null; mode?: DeployMode }): Promise<Response> => {
    const headers: Record<string, string> = { "Content-Type": "application/json" };
    if (TOKEN) headers["Authorization"] = `Bearer ${TOKEN}`;
    return fetch(`${getBaseUrl()}/api/remote/deploy`, {
      method: "POST",
      headers,
      body: JSON.stringify({
        replace_users: opts.replaceUsers,
        // The users that the panel already has keep their password (19-12-2026,
        // anomaly A1 of the collaudo on the TC620). On unless the person said no.
        keep_passwords: opts.keepPasswords ?? true,
        confirm_no_users: opts.confirmNoUsers ?? false,
        // Senza, il server porta i segreti (default storico). Il deploy «del
        // progetto» li lascia sul dispositivo: vedi `deployOra` nello store.
        con_segreti: opts.conSegreti ?? true,
        // Il deploy cancellerebbe dal pannello progetti con un altro nome: la
        // conferma l'ha data l'utente (03-10-2026).
        confirm_replace: opts.confirmReplace ?? false,
        // Il pannello non conosce dei simboli di libreria e l'utente procede (M9).
        confirm_missing_symbols: opts.confirmMissingSymbols ?? false,
        // Arrivano utenti col cambio password obbligatorio (07-11-2026).
        confirm_users_change: opts.confirmUsersChange ?? false,
        // The device restarts to turn the screen, and the user knows (rc.30).
        confirm_rotation: opts.confirmRotation ?? false,
        // The answer about the panel project with another name (27-11-2026).
        // Only when there is one: the body is checked field by field.
        ...(opts.replaceMode ? { replace_mode: opts.replaceMode } : {}),
        // The hot deploy (13-12-2026): the differences only. Absent = restart.
        ...(opts.mode === "hot" ? { mode: "hot" } : {}),
      }),
    });
  },

  /** POST /api/remote/deploy/preview — what a hot deploy of the open project
   *  would do on the connected panel (13-12-2026). Changes nothing. */
  previewHotDeploy: (opts: { replaceUsers: boolean; conSegreti: boolean }) =>
    request<HotDeployPreview>("/api/remote/deploy/preview", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ replace_users: opts.replaceUsers, con_segreti: opts.conSegreti }),
    }),

  deployDeviceContainer: async (payload: Record<string, unknown>): Promise<Response> => {
    const headers: Record<string, string> = { "Content-Type": "application/json" };
    if (TOKEN) headers["Authorization"] = `Bearer ${TOKEN}`;
    return fetch(`${getBaseUrl()}/api/deploy/device-container`, {
      method: "POST",
      headers,
      body: JSON.stringify(payload),
    });
  },

  uploadProjectZip: async (file: Blob, name?: string, parentPath?: string, aziendaId?: number): Promise<{ name: string; riferimento: string }> => {
    const params = new URLSearchParams();
    if (name) params.set("name", name);
    if (parentPath) params.set("parent_path", parentPath);
    // L'azienda scelta nel modale (08-11-2026): senza, lo ZIP finiva sempre
    // nell'azienda implicita.
    if (aziendaId !== undefined) params.set("azienda_id", String(aziendaId));
    const qs = params.toString();
    const url = `${getBaseUrl()}/api/projects/upload${qs ? `?${qs}` : ""}`;
    const headers = new Headers({ "Content-Type": "application/zip" });
    if (TOKEN) headers.set("Authorization", `Bearer ${TOKEN}`);
    const res = await fetch(url, { method: "POST", headers, body: file });
    if (res.status === 503) throw new NoProjectError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      // The two quotas are a 409 too (18-12-2026), with a `code`: until then
      // a full space or the third project read «a project with this name exists».
      const tradotto = erroreTradotto(body);
      if (tradotto) throw new Error(tradotto);
      if (res.status === 409) throw new Error("Esiste già un progetto con questo nome.");
      throw new Error(`Upload ZIP: ${res.status} ${res.statusText}${body ? ` — ${body}` : ""}`);
    }
    return res.json();
  },

  /** GET /api/discover — browse mDNS for SWS runtimes on the LAN (~2 s). */
  discoverRuntimes: () => request<DiscoveredRuntime[]>("/api/discover"),

  /** Q52: GET /api/discover/dispositivi — tutti gli host mDNS della LAN che
   *  annunciano ssh/sftp/workstation/sws, con o senza SWS (~3 s). Admin. */
  discoverDispositivi: () => request<DispositivoRete[]>("/api/discover/dispositivi"),

  /** Q52: POST /api/device/probe — una sessione ssh che guarda che macchina è e
   *  se è pronta per il container (fino a 30 s, risposta unica). La password
   *  viaggia solo in questa richiesta. */
  deviceProbe: (b: { host: string; port: number; user: string; password: string; data_path?: string }) =>
    request<SondaggioDispositivo>("/api/device/probe", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(b),
    }),

  /** GET /api/project/fingerprint — SHA256 of project.yaml + all synoptics. */
  getProjectFingerprint: () => request<import("../types").ProjectFingerprint>("/api/project/fingerprint"),

  /** POST /api/project/git/commit — git add -A && git commit -m <message>. */
  commitProject: (message: string) =>
    request<{ message: string; warnings?: string[]; summary?: CommitSummary | null }>("/api/project/git/commit", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ message }),
    }),

  /** POST /api/project/git/amend — a new message for the last commit, if it is
   *  not published (409 if it is). */
  amendCommit: (message: string) =>
    request<{ summary: CommitSummary }>("/api/project/git/amend", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ message }),
    }),

  /** POST /api/project/git/undo-commit — the last commit goes, its changes stay
   *  in the project (409 if it is published). */
  undoCommit: () =>
    request<{ message: string }>("/api/project/git/undo-commit", { method: "POST" }),

  /** POST /api/project/git/push — git push to default remote/branch. */
  pushProject: () =>
    request<{ message: string }>("/api/project/git/push", { method: "POST" }),

  /** POST /api/project/git/init — aggancia il progetto (non l'app SWS) a un
   *  repository: `git init` (idempotente) + opzionale `remote_url`. Prima
   *  di questo, un progetto senza `.git` non aveva alcun percorso per
   *  iniziare a versionarlo da qui. */
  initProjectGit: (remoteUrl?: string, sshKey?: string) =>
    request<void>("/api/project/git/init", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ remote_url: remoteUrl || null, ssh_key: sshKey || null }),
    }),

  /** GET /api/project/git/log — i commit del ramo corrente, dal più recente. */
  gitLog: (limit: number, skip: number) =>
    request<CommitInfo[]>(`/api/project/git/log${qs({ limit, skip })}`),

  /** GET /api/project/git/changes — i file cambiati. Nessun estremo = non
   *  committato; solo `to` = quel commit contro il precedente; entrambi = due commit. */
  gitChanges: (e: { from?: string; to?: string }) =>
    request<FileCambiato[]>(`/api/project/git/changes${qs(e)}`),

  /** GET /api/project/git/diff — il diff unificato, di un file o di tutto. */
  gitDiff: (e: { from?: string; to?: string; path?: string }) =>
    request<{ diff: string }>(`/api/project/git/diff${qs(e)}`),

  /** POST /api/project/git/prova — riporta il progetto al commit `sha`, in
   *  prova: il runtime rifiuta ogni salvataggio finché non si esce. */
  gitProva: (sha: string) =>
    request<import("../types").ProvaInfo>("/api/project/git/prova", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ sha }),
    }),

  /** POST /api/project/git/fork — un progetto nuovo nato dal commit `sha`, con
   *  la sua storia e senza `origin`. Non lo apre. */
  gitFork: (sha: string, newName: string, copiaSegreti: boolean) =>
    request<{ name: string; riferimento: string }>("/api/project/git/fork", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ sha, new_name: newName, copia_segreti: copiaSegreti }),
    }),

  /** POST /api/project/git/prova/esci — torna all'ultima versione. */
  gitProvaEsci: () =>
    request<{ message: string }>("/api/project/git/prova/esci", { method: "POST" }),

  /** POST /api/project/git/prova/riparti — «Riparti da qui»: un commit nuovo
   *  con la versione provata, senza riscrivere la storia. */
  gitProvaRiparti: () =>
    request<{ message: string }>("/api/project/git/prova/riparti", { method: "POST" }),

  /** GET /api/project/git/ssh-keys — chiavi private in `~/.ssh` della macchina
   *  del runtime (è lì che gira git, non nel browser). */
  listGitSshKeys: () => request<string[]>("/api/project/git/ssh-keys"),

  /** GET /api/project/git/ssh-key/progetto — la chiave pubblica del progetto
   *  (15-10-2026), `null` se non è ancora stata generata. */
  getChiaveProgetto: () => request<{ pubblica: string | null }>("/api/project/git/ssh-key/progetto"),

  /** POST /api/project/git/ssh-key/progetto — la genera (se non c'è) e
   *  restituisce la pubblica, da registrare come deploy key. */
  generaChiaveProgetto: () =>
    request<{ pubblica: string | null }>("/api/project/git/ssh-key/progetto", { method: "POST" }),

  /** PUT /api/project/git/identity — nome ed email dei commit di questo
   *  progetto; vuoti = quelli globali di git. */
  setGitIdentity: (name: string, email: string) =>
    request<void>("/api/project/git/identity", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name: name.trim() || null, email: email.trim() || null }),
    }),

  /** PUT /api/project/git/ssh-key — chiave SSH del repository del progetto
   *  (`core.sshCommand`); vuota = quella predefinita di ssh. */
  setGitSshKey: (sshKey: string | null) =>
    request<void>("/api/project/git/ssh-key", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ssh_key: sshKey || null }),
    }),

  /** GET /api/project/git/tags — elenco tag, più recente prima. */
  listGitTags: () => request<string[]>("/api/project/git/tags"),

  /** POST /api/project/git/tags — crea un tag (annotato se `message` è dato). */
  createGitTag: (name: string, message?: string) =>
    request<void>("/api/project/git/tags", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name, message: message || null }),
    }),

  /** POST /api/project/git/tags/:name/push — pubblica un tag su `origin`. */
  pushGitTag: (name: string) =>
    request<{ message: string }>(`/api/project/git/tags/${encodeURIComponent(name)}/push`, { method: "POST" }),

  /** DELETE /api/project/git/tags/:name — elimina un tag (locale + remote se configurato). */
  deleteGitTag: (name: string) =>
    request<void>(`/api/project/git/tags/${encodeURIComponent(name)}`, { method: "DELETE" }),

  /** Q50: la lista dei dispositivi registrati, sul server
   *  (<cartella progetti>/.ambiente/dispositivi.yaml). Etichetta, URL, utente:
   *  mai la password — il server rifiuta un campo in più. Admin. */
  listDevices: () => request<import("../types").SavedDevice[]>("/api/devices"),
  saveDevices: (lista: import("../types").SavedDevice[]) =>
    request<import("../types").SavedDevice[]>("/api/devices", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(lista),
    }),

  /** Q51: GET /api/build/stato — il runtime gira da un checkout del repo? */
  buildStato: () => request<BuildStato>("/api/build/stato"),

  /** GET /api/build/packages — list built tarballs in dist/. */
  listPackages: () =>
    request<import("../types").PackageFile[]>("/api/build/packages"),

  /** GET /api/build/container-packages — list built container image archives in dist/. */
  listContainerPackages: () =>
    request<import("../types").ContainerPackage[]>("/api/build/container-packages"),

  // ── Remote runtime bridge ─────────────────────────────────────────────────
  // These calls hit the *local* runtime's proxy endpoints (see remote.rs).
  // The local runtime handles the actual connection to the remote device.

  /** Console del gateway: i pannelli abbinati, dichiarati e in attesa. */
  pannelliAmministrazione: () => request<unknown>("/api/amministrazione/pannelli"),
  /** Lo schermo remoto di un pannello, acceso o spento (29-10-2026). */
  schermoPannello: (nome: string, acceso: boolean) =>
    request<void>(`/api/amministrazione/pannelli/${encodeURIComponent(nome)}/schermo`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ acceso }),
    }),
  /** The version cap of a panel (26-11-2026): `null` removes it. `sent`
   *  says if the panel got it now (otherwise at its next connection). */
  versionCapPanel: (nome: string, max: string | null) =>
    request<{ sent: boolean; detail?: string }>(`/api/amministrazione/pannelli/${encodeURIComponent(nome)}/blocco`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ max }),
    }),
  /** The versions published on the public registry, ascending (26-11-2026). */
  publishedVersions: () => request<{ versions: string[] }>("/api/amministrazione/versioni"),
  /** Il biglietto per aprire lo schermo di un pannello: l'indirizzo da aprire
   *  in una scheda (29-10-2026). Lo dà il gateway, a nome di chi chiede. */
  bigliettoSchermo: (nome: string) =>
    request<{ url: string }>(`/api/pannelli/${encodeURIComponent(nome)}/schermo`, { method: "POST" }),
  /** The ticket of the screen for the page of the link `/open/<panel>`
   *  (phase L3 of the remote link): the same call, with the status of a
   *  refusal for the page to explain. Always at the root: the link is served
   *  there. Without a session it asks anyway (a gateway without
   *  authentication answers), and a 401 means «sign in». */
  apriSchermoDalLink: async (nome: string): Promise<EsitoLinkSchermo> => {
    const headers = new Headers();
    if (TOKEN && TOKEN !== "no-auth") headers.set("Authorization", `Bearer ${TOKEN}`);
    const res = await fetch(`${percorsoSchermoPannello(nome)}`, { method: "POST", headers });
    return esitoLinkSchermo(res);
  },
  /** «Sign in with a user of the panel» on the page of the link (phase L3):
   *  the gateway sends the login to the panel, which wants «Remote access».
   *  The cloud session goes too, if there is one: only with it does the
   *  gateway give the clear refusals (decision 13, phase D7). */
  accessoSchermoPannello: async (nome: string, username: string, password: string): Promise<EsitoLinkSchermo> => {
    const headers = new Headers({ "Content-Type": "application/json" });
    if (TOKEN && TOKEN !== "no-auth") headers.set("Authorization", `Bearer ${TOKEN}`);
    const res = await fetch(`${percorsoSchermoPannello(nome)}/accesso`, {
      method: "POST",
      headers,
      body: JSON.stringify({ username, password }),
    });
    return esitoLinkSchermo(res);
  },
  statoPannello: (nome: string, stato: "attivo" | "sospeso" | "bandito") =>
    request<void>(`/api/amministrazione/pannelli/${encodeURIComponent(nome)}/stato`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ stato }),
    }),
  /** Sposta un pannello a un'altra azienda: il segmento del gateway, `-` per
   *  la radice. Solo chi amministra la piattaforma, ed e l'unica strada - un
   *  pannello non cambia azienda facendosi rivendicare (21-10-2026). */
  spostaPannelloAzienda: (nome: string, azienda: string) =>
    request<void>(`/api/amministrazione/pannelli/${encodeURIComponent(nome)}/azienda`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ azienda }),
    }),
  /** Questo IDE gira nel cloud, dietro il gateway? (abbinamento, fetta D) */
  remoteCloud: () => request<{ cloud: boolean }>("/api/remote/cloud"),
  /** Abbina al gateway il pannello che mostra `codice`: va all'azienda del
   *  progetto, e il suo amministratore nasce con `username`/`password` (o, se ha
   *  già utenti, sono quelli di un suo Admin). */
  abbinaPannelloCloud: (codice: string, nome?: string, username?: string, password?: string) =>
    request<{ nome: string; azienda: string; url?: string }>("/api/remote/abbina-cloud", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ codice, nome, username: username || undefined, password: password || undefined }),
    }),
  /** Il riepilogo di un pannello del cloud (nome, versione, progetto…). */
  pannelloCloud: (nome: string) =>
    request<PannelloCloud>(`/api/remote/pannello-cloud/${encodeURIComponent(nome)}`),
  /** Rinomina nel cloud un pannello della stessa azienda del progetto. */
  rinominaPannelloCloud: (nome: string, nuovo: string) =>
    request<{ nome: string }>(`/api/remote/pannello-cloud/${encodeURIComponent(nome)}/rinomina`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ nuovo }),
    }),
  /** Console del gateway: rinomina da amministratore della piattaforma. */
  rinominaPannelloGateway: (nome: string, nuovo: string) =>
    request<{ nome: string }>(`/api/pannelli/${encodeURIComponent(nome)}/rinomina`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ nuovo }),
    }),

  /** `codice`: il codice di abbinamento, per un pannello in attesa (11-10-2026):
   *  con utente e password crea il suo amministratore e si collega. */
  remoteConnect: (url: string, username?: string, password?: string, codice?: string) =>
    request<RemoteConnectResult>("/api/remote/connect", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        url,
        username: username || undefined,
        password: password || undefined,
        codice: codice || undefined,
      }),
    }).then((r) => remoteConnectTradotto(r, url, username)),

  /** Toglie dal known_hosts di QUESTO PC la chiave di un dispositivo che ha
   *  cambiato identità (factory reset). Mai automatico. */
  deviceHostKeyForget: (host: string, port: number) =>
    request<{ tolte: string[]; messaggio: string }>("/api/device/hostkey/forget", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ host, port }),
    }),

  /** Q49: dimentica l'impronta TLS memorizzata per un dispositivo (tutte le
   *  porte). Gemello di /api/device/hostkey/forget: mai automatico. */
  remoteCertForget: (host: string) =>
    request<{ tolte: string[]; messaggio: string }>("/api/device/cert/forget", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ host }),
    }),

  remoteDisconnect: () =>
    request<void>("/api/remote/connect", { method: "DELETE" }),

  remoteStatus: () =>
    request<{
      connected: boolean;
      url?: string;
      connected_at_ms?: number;
      /** `false` quando il collegamento c'e' ma le credenziali non valgono
       *  piu' — tipicamente dopo un deploy che ha portato gli utenti del
       *  progetto. Assente da un runtime piu' vecchio: vale `true`. */
      autenticato?: boolean;
    }>("/api/remote/status"),

  /** GET /api/remote/users-pending — should the next deploy carry the users?
   *  Yes on the first deploy to a panel without users and when they changed
   *  since last sent from here (16-11-2026). */
  remoteUsersPending: () => request<{ send: boolean; reason: "first_deploy" | "never_sent" | "changed" | "same" | "declined" }>("/api/remote/users-pending"),

  /** GET /api/project/findings — i rilievi semantici del progetto com'è su
   *  disco (tag non dichiarati, allarmi su tag inesistenti, comandi MQTT
   *  senza publish_topic…): avvisi dopo il salvataggio, mai un blocco. */
  projectFindings: () => request<RilievoProgetto[]>("/api/project/findings"),

  /** GET /api/host/catalog — zone termiche, mount, interfacce e core di
   *  **questa** macchina (quella dell'editor). */
  hostCatalog: () =>
    request<{ temperature: string[]; mount: string[]; interfacce: string[]; core: number }>("/api/host/catalog"),

  /** GET /api/remote/host/catalog — lo stesso catalogo, ma del **dispositivo
   *  connesso**: è lì che il progetto girerà. Fallisce senza dispositivo o
   *  con un runtime anteriore al 21-09-2026, che non ha la rotta. */
  remoteHostCatalog: () =>
    request<{ temperature: string[]; mount: string[]; interfacce: string[]; core: number }>("/api/remote/host/catalog"),

  /** GET /api/plx800/status — the PLX800 I/O segment of **this** machine. */
  plx800Status: () => request<import("@/config/sourcePlx800").Plx800Status>("/api/plx800/status"),

  /** GET /api/remote/plx800/status — the same, of the **connected device**.
   *  Fails without a device, or with a runtime older than 23-11-2026. */
  remotePlx800Status: () => request<import("@/config/sourcePlx800").Plx800Status>("/api/remote/plx800/status"),

  /** POST /api/logiclab/symbols — the variables of the LogicLab PLC of
   *  **this** machine, or of an uploaded PLC.sym.xml (`xml`). */
  logiclabSymbols: (body: Record<string, unknown>) =>
    request<import("@/config/sorgenti/logiclab/discovery").RispostaSimboli>("/api/logiclab/symbols", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  /** POST /api/remote/logiclab/symbols — the same, of the **connected device**. */
  remoteLogiclabSymbols: (body: Record<string, unknown>) =>
    request<import("@/config/sorgenti/logiclab/discovery").RispostaSimboli>("/api/remote/logiclab/symbols", {
      method: "POST",
      body: JSON.stringify(body),
    }),

  /** GET /api/cron/prossime — le prossime esecuzioni di un cron nel fuso di
   *  **questa** macchina (10-11-2026). Un'espressione non valida è un 400 col
   *  perché nel testo. */
  cronProssime: (espressione: string) =>
    request<AnteprimaCron>(`/api/cron/prossime?espressione=${encodeURIComponent(espressione)}`),

  /** GET /api/remote/cron/prossime — lo stesso, nel fuso del **dispositivo
   *  connesso**, dove gli script partono davvero. */
  remoteCronProssime: (espressione: string) =>
    request<AnteprimaCron>(`/api/remote/cron/prossime?espressione=${encodeURIComponent(espressione)}`),

  /** GET /api/host/seriali — le porte seriali che il runtime di **questa**
   *  macchina vede e può aprire (04-10-2026). */
  porteSeriali: () => request<PorteSeriali>("/api/host/seriali"),

  /** GET /api/remote/host/seriali — le porte del **dispositivo connesso**,
   *  viste dal suo runtime (dentro il container). Fallisce con un runtime
   *  anteriore alla 2.12.0-rc.22, che non ha la rotta. */
  remotePorteSeriali: () => request<PorteSeriali>("/api/remote/host/seriali"),

  /** POST /api/remote/project/delete — delete the active project on the
   *  connected remote runtime. Resolves on success, throws with the runtime's
   *  message on failure. */
  remoteDeleteProject: () =>
    request<void>("/api/remote/project/delete", { method: "POST" }),

  /** GET /api/remote/project/export — scarica il bundle del progetto che gira
   *  sul dispositivo connesso. Il verso opposto del deploy.
   *
   *  Ritorna la `Response` grezza come `exportProjectZip`: il chiamante legge
   *  `X-Project-Name` (nome proposto per l'import, letto dal manifest lato
   *  backend) prima di fare il Blob.
   *
   *  ⚠️ Il bundle contiene `users.yaml` e i segreti: importarlo sostituisce
   *  anche le credenziali locali. Chi chiama deve dirlo prima di procedere. */
  pullRemoteProject: async (): Promise<Response> => {
    const headers = new Headers();
    if (getAuthToken()) headers.set("Authorization", `Bearer ${getAuthToken()}`);
    const res = await fetch(`${getBaseUrl()}/api/remote/project/export`, { headers });
    if (res.status === 401) throw new AuthError();
    if (!res.ok) {
      let body = "";
      try { body = await res.text(); } catch { /* ignore */ }
      // A panel out of the cloud tunnel, not «no project» (21-12-2026).
      const fuori = panelOfflineIn(body, "/api/remote/project/export");
      if (fuori !== undefined) throw panelOffline(fuori);
      throw new Error(body || `API /api/remote/project/export: ${res.status} ${res.statusText}`);
    }
    return res;
  },

  /** POST /api/remote/users — invia `users.yaml` del progetto locale al runtime
   *  remoto connesso, sostituendo gli account del dispositivo.
   *
   *  Dall'11-09-2026 il deploy porta già gli utenti (appartengono al progetto);
   *  questa resta la via per mandarli **da soli**, senza ridistribuire il
   *  progetto. Trasferisce il file (hash Argon2 inclusi), non le password in
   *  chiaro. Invalida le sessioni aperte sul dispositivo. */
  pushUsersToRuntime: (keepPasswords = false) =>
    request<{ users: number; note?: string }>(
      `/api/remote/users${keepPasswords ? "?keep_passwords=true" : ""}`, { method: "POST" }),

  /** POST /api/remote/users/compare — the users of the open project against
   *  those of the connected panel (19-12-2026). `supported: false` from a panel
   *  older than the comparison. Never a password hash. */
  compareUsersWithRuntime: () =>
    request<{ supported: boolean; users: UserDiff[] }>("/api/remote/users/compare", { method: "POST" }),

  /** POST /api/remote/mqtt-client-id — invia al dispositivo connesso un
   *  client_id esplicito per una sorgente MQTT del progetto locale, senza
   *  toccare project.yaml (persistito sul device, esterno al progetto).
   *  `clientId: null` rimuove un override già impostato. Il device rifiuta
   *  con errore se quella sorgente ha "Random Client ID" attivo. */
  pushMqttClientIdOverride: (sourceId: string, clientId: string | null) =>
    request<{ applied: boolean }>("/api/remote/mqtt-client-id", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ source_id: sourceId, client_id: clientId }),
    }),

  /** POST /api/project/migrate — re-save the active project in the current
   *  runtime format (clears the version-mismatch warning). */
  migrateProject: () =>
    request<void>("/api/project/migrate", { method: "POST" }),
};

/** How a deploy goes (13-12-2026): `hot` applies the differences without
 *  closing the project, `restart` closes it and opens it again. */
export type DeployMode = "hot" | "restart";

/** A source in the summary of a hot deploy. `outputs`: it drives physical
 *  outputs (the PLX800), and its restart passes through the safe state. */
export interface HotSourceChange { id: string; kind: string; outputs: boolean }

/** The answer of the panel to the preview of a hot deploy (`hot_deploy.rs`). */
/** One user that would change on the panel (`hmi_auth::user_files::UserDiff`). */
export interface UserDiff {
  username: string;
  added: boolean;
  removed: boolean;
  password_differs: boolean;
  must_change_arrives: boolean;
  fields: string[];
}

export interface HotDeployPreview {
  possible: boolean;
  reasons: { code: string; text: string }[];
  summary: {
    sources_restarted: HotSourceChange[];
    sources_started: HotSourceChange[];
    sources_stopped: HotSourceChange[];
    tags_added: string[];
    tags_removed: string[];
    tags_reseeded: string[];
    scripts: { kept: string[]; restarted: string[]; started: string[]; stopped: string[] };
    alarms_changed: boolean;
    functions_changed: boolean;
    notifications_restart: boolean;
    energy_restart: boolean;
    users_replaced: boolean;
  } | null;
}
