/** Le schede della Configurazione, dichiarate **una volta sola**.
 *
 *  ## Perché esiste
 *
 *  Fino al 24-09-2026 l'elenco delle schede era scritto in quattro posti che
 *  nessuno teneva allineati: il tipo `AppConfigTab` nello store, la sua copia
 *  letterale `ConfigTab` in `ConfigView`, le due varianti admin/non-admin di
 *  `visibleTabs` (con tre `useEffect` di rimbalzo e una condizione
 *  `projectLoading` che elencava a mano le schede «indipendenti»), e
 *  `VALID_TABS` in `App.tsx` per il deep link `#config/<tab>`. Quest'ultimo ne
 *  conteneva sette su sedici: `#config/faceplates` apriva la scheda precedente,
 *  e nessuno se n'era accorto — che è esattamente il difetto di un elenco in più.
 *
 *  Da qui derivano tutti e quattro. È anche il registro da cui l'albero della
 *  Configurazione prenderà rami e foglie (piano
 *  `docs/archive/2026-09-24-configurazione-ad-albero-piano.md`).
 *
 *  Niente JSX e niente import: lo importano sia lo store sia `ConfigView`, e un
 *  modulo di sole dichiarazioni non può creare cicli.
 */

/** `logica` (08-11-2026) non è un ramo dell'albero ⚙: script e ricette stanno
 *  nella sezione Logica del pannello sinistro, con le funzioni. Per questo non
 *  è in `RAMI`. */
export type RamoConfig = "progetto" | "dati" | "sicurezza" | "istanza" | "ia" | "ide" | "logica";

/** Un raggruppamento **dentro** un ramo (25-09-2026). Nasce perché il ramo
 *  Istanza aveva cinque foglie piatte di cui tre parlavano tutte del
 *  dispositivo, e una — il pacchetto runtime — riguarda solo chi sviluppa SWS,
 *  non chi lo usa. */
export type SottoRamo = "device" | "sviluppatore" | "notifiche";
// «notifiche» è il primo sotto-ramo fuori da Istanza (30-09-2026): la scheda
// Notifiche era diventata cinque sezioni in colonna — lingua, SMTP,
// destinatari, tabella eventi, Telegram — e il maintainer ha chiesto di
// dividerla. Le tre foglie condividono **una sola bozza**, con il meccanismo
// che già tiene insieme «Variabili» e «Tipi»: una scheda porta il componente,
// le altre sono sue `ospite`. Un salvataggio parziale qui ha già cancellato
// sezioni una volta, e tre schede con tre bozze sarebbero tre occasioni di
// rifarlo.

export interface SchedaConfig {
  /** L'id della rotta `#config/<id>` e della chiave `config.tabs.<id>`. */
  id: string;
  ramo: RamoConfig;
  /** Il sotto-ramo dentro `ramo`, se la scheda ne sta in uno. Senza, è una
   *  foglia diretta del ramo e si disegna **dopo** i sotto-rami. */
  sottoRamo?: SottoRamo;
  /** Il glifo della foglia nell'albero della Configurazione. */
  icona: string;
  /** The concept of the sober-style icon, when the emoji alone is ambiguous
   *  (the same emoji for the notification events and for version control). */
  iconName?: string;
  /** Una scheda che non ha un componente suo ma vive dentro un'altra: «types»
   *  sta dentro «tags», perché variabili e tipi condividono bozza, Salva e CSV
   *  (22-09-2026). Nell'albero è una foglia come le altre. */
  ospite?: string;
  /** Ha un elenco di elementi (sorgenti, faceplate, utenti…) che nell'albero
   *  diventano foglie di secondo livello (24-09-2026). */
  elementi?: boolean;
  /** La chiave con cui la scheda registra la sua bozza fra le
   *  `pendingSections` dello store: se c'è, la foglia porta il pallino
   *  «modificato» (25-09-2026). Non sempre è l'id — Protocolli registra
   *  `sources`, Python `global_scripts`. */
  sezione?: string;
  /** Visibile solo all'Admin; un non-admin che ci arriva torna a «tags». */
  soloAdmin: boolean;
  /** Ha senso solo se il runtime gira da un checkout del repo (Q51): senza,
   *  la scheda — e il sotto-ramo che la contiene — non si disegna affatto. */
  richiedeRepo?: boolean;
  /** Non ha senso dal cloud (15-11-2026): la scheda — e il sotto-ramo, se resta
   *  vuoto — non si disegna, invece di restare lì a dire che non c'è niente da
   *  fare. «Non è bello vedere menù disattivi.» */
  nonNelCloud?: boolean;
  /** Porta una bozza del progetto: resta montata una volta vista (`Tenuta`),
   *  così il Salva unico la trova anche a scheda cambiata. */
  portaBozza: boolean;
  /** Inizializza il suo stato da `project`: finché il progetto non è caricato
   *  non si disegna, o un Salva scriverebbe campi vuoti sopra lo YAML pieno. */
  richiedeProgetto: boolean;
}

/** In ordine di barra. */
export const SCHEDE = [
  // Le impostazioni che valgono per tutte le pagine (08-11-2026): un
  // riepilogo e il bottone che apre la finestra «Impostazioni progetto».
  { id: "impostazioni",  ramo: "progetto",  icona: "⚙", soloAdmin: false, portaBozza: false, richiedeProgetto: true },
  { id: "tags",          ramo: "progetto",  icona: "🏷", soloAdmin: false, portaBozza: true,  richiedeProgetto: true, sezione: "tags"  },
  { id: "types",         ramo: "progetto",  icona: "🧬", soloAdmin: false, portaBozza: true,  richiedeProgetto: true,  ospite: "tags", sezione: "types" },
  { id: "protocols",     ramo: "progetto",  icona: "🔌", soloAdmin: false, portaBozza: true,  richiedeProgetto: true,  elementi: true, sezione: "sources" },
  { id: "alarms",        ramo: "progetto",  icona: "🔔", soloAdmin: false, portaBozza: true,  richiedeProgetto: true, sezione: "alarms"  },
  // Gli script si scrivono nell'editor della logica (08-11-2026): la scheda
  // resta per i collegamenti `#config/scripts` e rimanda lì.
  { id: "scripts",       ramo: "logica",    icona: "🐍", soloAdmin: false, portaBozza: false, richiedeProgetto: false },
  // I faceplate non sono più una scheda (29-10-2026): si disegnano sul canvas,
  // dal ramo Faceplate dell'albero delle pagine.
  // I report programmati (P3, 26-10-2026).
  { id: "reports",       ramo: "progetto",  icona: "📑", soloAdmin: false, portaBozza: true,  richiedeProgetto: true, sezione: "reports" },
  // The energy of the plant (05-12-2026, plan 2026-11-01-gestione-energia).
  { id: "energy",        ramo: "progetto",  icona: "⚡", soloAdmin: false, portaBozza: true,  richiedeProgetto: true, sezione: "energy" },
  { id: "recipes",       ramo: "logica",    icona: "📋", soloAdmin: false, portaBozza: true,  richiedeProgetto: false, elementi: true, sezione: "recipes" },
  { id: "notifications", ramo: "progetto",  icona: "✉", soloAdmin: false, portaBozza: true,  richiedeProgetto: false, sezione: "notifications", sottoRamo: "notifiche" },
  { id: "telegram",      ramo: "progetto",  icona: "💬", soloAdmin: false, portaBozza: true,  richiedeProgetto: false, sezione: "notifications", sottoRamo: "notifiche", ospite: "notifications" },
  // SMS, chiamate e reperibilità (P4, 26-10-2026).
  { id: "telefono",      ramo: "progetto",  icona: "📞", soloAdmin: false, portaBozza: true,  richiedeProgetto: false, sezione: "notifications", sottoRamo: "notifiche", ospite: "notifications" },
  { id: "eventi",        ramo: "progetto",  icona: "🔀", soloAdmin: false, portaBozza: true,  richiedeProgetto: false, sezione: "notifications", sottoRamo: "notifiche", ospite: "notifications" },
  { id: "stile",         ramo: "progetto",  icona: "🎨", soloAdmin: false, portaBozza: true,  richiedeProgetto: true, sezione: "symbol_style" },
  { id: "languages",     ramo: "progetto",  icona: "🌐", soloAdmin: false, portaBozza: true,  richiedeProgetto: true, sezione: "languages"  },
  { id: "git",           ramo: "progetto",  icona: "🔀", iconName: "git", soloAdmin: false, portaBozza: false, richiedeProgetto: false },
  { id: "datastores",    ramo: "dati",      icona: "🗄", soloAdmin: true,  portaBozza: true,  richiedeProgetto: false, elementi: true, sezione: "datastores" },
  { id: "users",         ramo: "sicurezza", icona: "👤", soloAdmin: true,  portaBozza: true,  richiedeProgetto: false, elementi: true, sezione: "users" },
  // La vista dei certificati (25-10-2026, decisione 3 del piano dei certificati).
  { id: "certificati",   ramo: "sicurezza", icona: "🔏", soloAdmin: true,  portaBozza: false, richiedeProgetto: false },
  // Dove se ne va il tempo (26-10-2026): i lavori di questa istanza e del pannello.
  { id: "prestazioni",   ramo: "istanza",   icona: "⏱", soloAdmin: true,  portaBozza: false, richiedeProgetto: false },
  { id: "resources",     ramo: "istanza",   icona: "📦", soloAdmin: false, portaBozza: false, richiedeProgetto: false },
  { id: "backups",       ramo: "istanza",   icona: "💾", soloAdmin: true,  portaBozza: false, richiedeProgetto: false },
  { id: "system",        ramo: "istanza",   icona: "📊", soloAdmin: false, portaBozza: false, richiedeProgetto: false, sottoRamo: "device" },
  // The project fields about how the device behaves (14-11-2026): moved out of
  // the «Project settings» window, which keeps how the pages look.
  { id: "runtime",       ramo: "istanza",   icona: "🔗", soloAdmin: true,  portaBozza: false, richiedeProgetto: false, sottoRamo: "device" },
  // The runtime update in an entry of its own (04-12-2026, phase E): it was at
  // the bottom of «Connection». «Devices», the address book, is now inside
  // «Connection» («Saved panels») and no longer in the Device menu.
  { id: "update",        ramo: "istanza",   icona: "⬆", soloAdmin: true,  portaBozza: false, richiedeProgetto: false, sottoRamo: "device" },
  // The device firewall (26-11-2026): firewalld on the connected panel.
  { id: "firewall",      ramo: "istanza",   icona: "🔐", soloAdmin: true,  portaBozza: false, richiedeProgetto: false, sottoRamo: "device" },
  { id: "install",       ramo: "istanza",   icona: "⬇", soloAdmin: true,  portaBozza: false, richiedeProgetto: false, sottoRamo: "device" },
  { id: "container",     ramo: "istanza",   icona: "🧱", soloAdmin: true,  portaBozza: false, richiedeProgetto: false, sottoRamo: "device", nonNelCloud: true },
  { id: "devpackage",    ramo: "istanza",   icona: "🏗", soloAdmin: true,  portaBozza: false, richiedeProgetto: false, sottoRamo: "sviluppatore", richiedeRepo: true },
  // Il menù IA (04-11-2026, piano 2026-11-04-un-modello-per-ogni-scopo): la
  // chat, i fornitori con le chiavi, un modello per scopo. Le chiavi e gli scopi
  // sono dell'installazione, non del progetto.
  { id: "ia_assistente", ramo: "ia",        icona: "💬", iconName: "assistant", soloAdmin: true,  portaBozza: false, richiedeProgetto: false },
  { id: "ia_fornitori",  ramo: "ia",        icona: "🔑", soloAdmin: true,  portaBozza: false, richiedeProgetto: false },
  { id: "ia_scopi",      ramo: "ia",        icona: "🎯", soloAdmin: true,  portaBozza: false, richiedeProgetto: false },
  // The spending history of the installation (G5, 16-11-2026).
  { id: "ia_spending",   ramo: "ia",        icona: "💶", soloAdmin: true,  portaBozza: false, richiedeProgetto: false },
  // Le regole stanno nel progetto, non nell'installazione (decisione del maintainer).
  { id: "ia_regole",     ramo: "ia",        icona: "📜", soloAdmin: true,  portaBozza: true,  richiedeProgetto: true, sezione: "ai" },
  { id: "ide",           ramo: "ide",       icona: "🎛", soloAdmin: false, portaBozza: false, richiedeProgetto: false },
] as const satisfies readonly SchedaConfig[];

export type IdScheda = (typeof SCHEDE)[number]["id"];

/** Gli id delle schede **ospitate**: non hanno un componente loro, le disegna
 *  chi le ospita. Derivato dal registro e non scritto a mano: il 30-09-2026 le
 *  foglie nuove di Notifiche hanno fatto fallire la compilazione contro un
 *  `Exclude<IdScheda, "types">` che elencava un ospite solo — un elenco in più
 *  da tenere allineato, cioè esattamente quello che questo file esiste per
 *  evitare. */
export type IdOspitato = Extract<(typeof SCHEDE)[number], { ospite: string }>["id"];

export type AppConfigTab = IdScheda;

export const eSchedaValida = (x: string): x is AppConfigTab => SCHEDE.some((s) => s.id === x);

/** `repo` non ha un default di proposito: il 25-09-2026 il default `false` ha
 *  fatto sì che `ConfigView` non montasse la scheda di sviluppo mentre
 *  l'albero la disegnava — la foglia si apriva su un pannello vuoto. Chi
 *  chiede le schede visibili deve dire se il repo c'è. */
export const schedeVisibili = (isAdmin: boolean, repo: boolean, nelCloud = false) =>
  SCHEDE.filter((s) =>
    (isAdmin || !s.soloAdmin)
    && (repo || !("richiedeRepo" in s && s.richiedeRepo))
    && (!nelCloud || !("nonNelCloud" in s && s.nonNelCloud)));

/** Un id sconosciuto (un valore salvato da una versione con schede diverse)
 *  ricade sulle variabili invece di lasciare il pannello vuoto. */
export const schedaDa = (id: string): SchedaConfig =>
  SCHEDE.find((s) => s.id === id) ?? SCHEDE[0];

/** I sotto-rami, nell'ordine in cui compaiono **dentro** il loro ramo. Le
 *  foglie dirette del ramo vengono dopo: Device si apre tutti i giorni,
 *  Risorse e Backup si toccano di rado (scelta del maintainer, 25-09-2026).
 *  Un sotto-ramo senza foglie visibili non si disegna, come i rami vuoti. */
export const SOTTORAMI: readonly { id: SottoRamo; ramo: RamoConfig; icona: string }[] = [
  { id: "notifiche",    ramo: "progetto", icona: "✉" },
  { id: "device",       ramo: "istanza", icona: "📟" },
  { id: "sviluppatore", ramo: "istanza", icona: "🧪" },
];

/** I rami dell'albero, nell'ordine in cui compaiono. */
export const RAMI: readonly { id: RamoConfig; icona: string }[] = [
  { id: "progetto",  icona: "📁" },
  { id: "dati",      icona: "🗃" },
  { id: "sicurezza", icona: "🔐" },
  { id: "istanza",   icona: "🖥" },
  { id: "ia",        icona: "✨" },
  { id: "ide",       icona: "🛠" },
];
