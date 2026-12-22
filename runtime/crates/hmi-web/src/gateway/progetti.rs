//! Quali progetti sono aperti, e per quanto ancora.
//!
//! Il gateway avvia un container per ogni progetto aperto e lo spegne quando
//! non lo usa più nessuno. Qui c'è chi lo decide; in [`super::podman`] c'è
//! chi lo esegue.
//!
//! TRE REGOLE, TUTTE DECISE DAL MAINTAINER IL 09-10-2026
//!
//! 1. **Il tetto si rifiuta, non si fa posto.** Se un'azienda ha già aperti
//!    tutti i progetti che le spettano, il successivo non si apre. Non si
//!    spegne il più vecchio: chi sta lavorando non deve ritrovarsi il
//!    progetto chiuso perché un collega ne voleva un altro.
//! 2. **Fermo vuol dire nessun browser collegato.** Finché una finestra è
//!    aperta su quel progetto c'è un WebSocket attivo. Chiusa l'ultima, parte
//!    un timer. Si è scartato «nessuna richiesta HTTP»: una scheda dimenticata
//!    ne manda da sola, e il container non si spegnerebbe mai.
//! 3. **Riavvio e pulizia li fa il gateway.** Con l'API di podman systemd non
//!    sorveglia niente: al proprio avvio il gateway ritrova i container che
//!    aveva lasciato e li **riadotta**, o restano orfani a occupare il tetto
//!    senza che nessuno li conti.

use hmi_core::prodotto::container_path;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

use super::podman::{nome_container, Podman, ETICHETTA_RIFERIMENTO};

/// Da quanto dev'essere fermo un progetto prima di spegnerlo.
///
/// Venti minuti: abbastanza perché una pausa non chiuda il lavoro, abbastanza
/// poco perché una scheda chiusa non tenga un container acceso tutta la notte.
pub const FERMO_PREDEFINITO: Duration = Duration::from_secs(20 * 60);

/// Quanta memoria puo' prendere il container di un progetto (28-10-2026).
///
/// Misura dal VPS: 23-41 MB per container in esercizio, 86 MB di RSS in
/// debug. **256 MB e' largo**, e il punto non e' stringere: e' che senza
/// nessun tetto un progetto che perde memoria si porta giu' la macchina
/// intera — gateway, Traefik e tutti gli altri progetti — invece di morire da
/// solo. Il VPS ha 2 vCore e 3,7 GiB.
///
/// Si applica a ogni container di progetto, non solo a quelli degli esterni:
/// un tetto che vale per alcuni e non per altri e' un tetto che non si prova
/// mai sul caso che conta.
pub const MEMORIA_PREDEFINITA: &str = "256m";

/// Quanti processi puo' avere dentro. Un fork bomb in uno script Python e'
/// il modo piu' economico di rendere una macchina inservibile, e `pids` e'
/// l'unica difesa che non costa niente.
pub const PROCESSI_MASSIMI: i64 = 512;

/// The CPU of a project container (18-11-2026, decision D21 of the CRA
/// sessions): at most one core, so a script stuck in a loop cannot take the
/// whole VPS (2 vCore).
///
/// No weight here: a container the gateway creates through podman's API lands
/// in the `user.slice` of the user's systemd, the gateway and Traefik (quadlet
/// services) in `app.slice`, so a weight would only weigh projects against each
/// other. Between the two slices the CPU is shared by systemd, half and half
/// under load (both at weight 100: measured on 18-11-2026, on a development
/// machine and on the VPS).
///
/// Only where podman can apply them (`cpu` among its cgroup controllers):
/// rootless, that needs systemd to delegate the controller, and a limit podman
/// cannot apply would make every project fail to start. On the VPS it is
/// delegated (Debian 13, measured on 18-11-2026).
pub fn cpu_limits() -> serde_json::Value {
    serde_json::json!({ "quota": 100_000, "period": 100_000 })
}

/// The limits of a project container, in the form podman's API wants
/// (`memory.limit` in bytes, `pids.limit` as a number); the CPU only when
/// `cpu` says podman can apply it.
pub fn resource_limits(cpu: bool) -> serde_json::Value {
    let mut r = serde_json::json!({
        "memory": { "limit": byte_di(MEMORIA_PREDEFINITA) },
        "pids": { "limit": PROCESSI_MASSIMI },
    });
    if cpu {
        r["cpu"] = cpu_limits();
    }
    r
}

// Quanti container di progetto possono stare accesi **insieme**, in tutto.
//
// Diverso da `max_progetti_aperti`, che e' per azienda: venti aziende da un
// progetto ciascuna non si fermano a vicenda, e sul VPS venti container
// insieme sono gia' troppi. `None` = nessun tetto globale, che e' il caso di
// un'installazione a un cliente.
//
// **Rifiuta, non spegne il piu' vecchio** — stessa scelta della regola 1 qui
// sopra, e per la stessa ragione: chi sta lavorando non deve ritrovarsi il
// progetto chiuso perche' e' arrivato qualcun altro.

/// Da `256m` ai byte che vuole l'API di podman.
///
/// Si scrive il tetto come lo scriverebbe un umano in un quadlet, e lo si
/// converte in un punto solo: un numero di byte in mezzo al codice non si
/// rilegge, e `268435456` e' esattamente il genere di costante che fra sei
/// mesi nessuno sa piu' da dove venga.
fn byte_di(misura: &str) -> i64 {
    let (numero, scala) = match misura.as_bytes().last() {
        Some(b'k') | Some(b'K') => (&misura[..misura.len() - 1], 1024),
        Some(b'm') | Some(b'M') => (&misura[..misura.len() - 1], 1024 * 1024),
        Some(b'g') | Some(b'G') => (&misura[..misura.len() - 1], 1024 * 1024 * 1024),
        _ => (misura, 1),
    };
    numero.parse::<i64>().unwrap_or(0) * scala
}

/// Un progetto aperto, dal punto di vista del gateway.
#[derive(Debug, Clone)]
pub struct Aperto {
    /// `<azienda>/<nome>`.
    pub riferimento: String,
    pub azienda: String,
    pub nome_progetto: String,
    /// Il nome del container su podman.
    pub contenitore: String,
    /// Dove raggiungerlo: `http://127.0.0.1:34567` o `http://sws-p-…:8444`.
    pub indirizzo: String,
    /// Quante finestre sono collegate adesso. Zero fa partire il timer.
    pub collegati: u32,
    /// Quando l'ultima finestra si è staccata. `None` se ce n'è ancora una.
    pub fermo_da: Option<Instant>,
}

impl Aperto {
    fn scaduto(&self, limite: Duration) -> bool {
        self.collegati == 0 && self.fermo_da.is_some_and(|t| t.elapsed() >= limite)
    }
}

/// Come il gateway raggiunge i container dei progetti.
///
/// Dipende da **dove gira il gateway**, e sono due mondi diversi:
///
/// - un processo sulla macchina non può raggiungere l'indirizzo interno di un
///   container rootless, perché vive in un'altra rete: gli serve una porta
///   pubblicata su `127.0.0.1`;
/// - un container sulla stessa rete podman lo raggiunge per nome, e le porte
///   non servono affatto.
///
/// In produzione vale il secondo (il gateway è un container dietro Traefik,
/// decisione del 09-10-2026). Il primo serve a svilupparlo e provarlo senza
/// impacchettare niente.
#[derive(Debug, Clone)]
pub enum ComeRaggiungere {
    /// Porta scelta da podman e pubblicata su `127.0.0.1`.
    PortaPubblicata,
    /// Stessa rete podman: il figlio si chiama per nome.
    Rete(String),
}

/// La porta su cui ascolta il runtime dentro il container.
pub const PORTA_FIGLIO: u16 = 8444;

/// Quanto si aspetta che un progetto appena avviato risponda.
///
/// Misurato il 09-10-2026 su questa macchina: un progetto piccolo risponde in
/// poco piu' di mezzo secondo. Quindici secondi non sono una stima di quanto
/// ci mette, sono il punto oltre il quale non ci sta mettendo: e' partito male
/// e tenerlo acceso occuperebbe il tetto dell'azienda senza servire a nessuno.
const ATTESA_AVVIO: Duration = Duration::from_secs(15);

/// `true` appena `GET <indirizzo>/health` risponde qualunque cosa.
///
/// Qualunque cosa e non 200: se il processo risponde, il listener c'e' — ed e'
/// l'unica domanda a cui questa attesa deve rispondere. Il resto lo dira' la
/// richiesta vera, con il suo stato e il suo corpo.
async fn raggiungibile_entro(indirizzo: &str, limite: Duration) -> bool {
    let scadenza = Instant::now() + limite;
    let cliente = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap_or_default();
    let url = format!("{indirizzo}/health");
    loop {
        if cliente.get(&url).send().await.is_ok() {
            return true;
        }
        if Instant::now() >= scadenza {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

pub struct Regia {
    podman: Podman,
    /// L'immagine da avviare per un progetto.
    immagine: String,
    /// La radice dei progetti, che deve essere **lo stesso percorso
    /// sull'host e qui dentro**.
    ///
    /// Due letture diverse dello stesso valore, e questo e' il motivo del
    /// vincolo: `apri` controlla che la cartella esista — e quel controllo
    /// avviene dove gira il gateway — poi passa lo stesso percorso a podman
    /// come sorgente del bind mount, e podman lo risolve **sull'host**. Se il
    /// gateway gira in un container e vede i progetti sotto `/var/hmi/...`
    /// mentre sull'host stanno sotto `/home/debian/...`, il controllo passa e
    /// il mount punta a una cartella che non esiste: il container del
    /// progetto parte vuoto. Montare la radice allo stesso percorso in tutti
    /// e due i posti toglie la differenza invece di gestirla.
    radice: std::path::PathBuf,
    come: ComeRaggiungere,
    fermo_dopo: Duration,
    /// Quanti container accesi insieme, in tutto il gateway. Vedi
    /// [`MEMORIA_PREDEFINITA`] e il commento del tetto globale.
    massimo_container: Option<usize>,
    /// Chiunque puo registrarsi da solo (`--gateway-registrazione`, 30-10-2026).
    /// Spenta di default: un gateway e aperto agli sconosciuti solo quando
    /// lo si decide — condizioni d'uso riviste, posta che non finisce nello
    /// spam (`docs/archive/2026-10-26-aprire-sws-soligo-net.md`, ramo C).
    registrazione_aperta: bool,
    /// This gateway shows the service's terms of use and privacy notice at
    /// `/condizioni` and `/privacy` (`--gateway-testi-legali`, 17-12-2026).
    /// Off by default: a customer's own gateway does not show Soligonet's
    /// texts. See [`Self::testi_legali`].
    testi_legali: bool,
    /// The space quota of the companies refuses the writes that grow
    /// (`--gateway-quota-spazio`, 18-12-2026). On by default; off, the space
    /// is still measured and shown. See `quota.rs`.
    quota_spazio: bool,
    /// Who gets the mail when a new account waits for approval (07-12-2026).
    approval_email: Option<String>,
    /// The public address of this gateway, for the console link in that mail.
    public_url: Option<String>,
    /// The host of the panel screens (`--gateway-schermo-host`, phase L5 of
    /// the remote link, 18-12-2026): `/screen/*` answers only there, and
    /// nothing else does. `None` = the screens stay on every host of the
    /// gateway, as before. See `schermo::per_host`.
    schermo_host: Option<String>,
    /// The key of the project containers (D10): see `container_key()`.
    container_key: Arc<String>,
    /// Il segreto che il figlio pretende a ogni richiesta (`--auth-delegata`).
    /// Uno solo per tutto il gateway: i figli non si parlano fra loro, e un
    /// segreto per container vorrebbe dire tenerne traccia senza guadagno.
    segreto: Arc<String>,
    aperti: RwLock<HashMap<String, Aperto>>,
    /// Un'apertura alla volta, in tutto il gateway.
    ///
    /// Non e' prudenza astratta: caricare l'IDE manda **una decina** di
    /// richieste insieme, e se il progetto e' chiuso ognuna vorrebbe aprirlo.
    /// Senza questo lucchetto si arriverebbe in dieci dentro `apri`, e la
    /// prima riga utile di `apri` e' «togli di mezzo un container che si
    /// chiama cosi'» — cioe' il secondo arrivato cancellerebbe il container
    /// che il primo ha appena creato.
    ///
    /// Uno solo per tutto il gateway e non uno per progetto: un'apertura dura
    /// un secondo, e una mappa di lucchetti sarebbe un secondo posto dove
    /// tenere traccia dei progetti, da ripulire a mano quando si chiudono.
    apertura: tokio::sync::Mutex<()>,
    /// The gateway's resolved AI price list (`ai/price_list.rs`), copied into
    /// every container's configuration like the mail: the containers never
    /// download nor merge prices themselves.
    price_list: Option<std::path::PathBuf>,
}

impl Regia {
    pub fn nuova(
        podman: Podman,
        immagine: impl Into<String>,
        radice: impl Into<std::path::PathBuf>,
        come: ComeRaggiungere,
        segreto: impl Into<String>,
        container_key: impl Into<String>,
    ) -> Self {
        Self {
            container_key: Arc::new(container_key.into()),
            podman,
            immagine: immagine.into(),
            radice: radice.into(),
            come,
            fermo_dopo: FERMO_PREDEFINITO,
            massimo_container: None,
            registrazione_aperta: false,
            testi_legali: false,
            quota_spazio: true,
            approval_email: None,
            public_url: None,
            schermo_host: None,
            segreto: Arc::new(segreto.into()),
            aperti: RwLock::new(HashMap::new()),
            apertura: tokio::sync::Mutex::new(()),
            price_list: None,
        }
    }

    /// Where the gateway keeps the resolved AI price list.
    pub fn with_price_list(mut self, file: impl Into<std::path::PathBuf>) -> Self {
        self.price_list = Some(file.into());
        self
    }

    pub fn con_fermo_dopo(mut self, d: Duration) -> Self {
        self.fermo_dopo = d;
        self
    }

    /// Il tetto globale di container accesi. `0` vale «nessun tetto», come
    /// per gli altri limiti di questo gateway.
    pub fn con_massimo_container(mut self, quanti: usize) -> Self {
        self.massimo_container = (quanti > 0).then_some(quanti);
        self
    }

    pub fn con_registrazione(mut self, aperta: bool) -> Self {
        self.registrazione_aperta = aperta;
        self
    }

    pub fn con_testi_legali(mut self, accesi: bool) -> Self {
        self.testi_legali = accesi;
        self
    }

    /// `false` turns the refusals of the space quota off (18-12-2026): the
    /// maintainer's way out when a workspace is already over its quota on the
    /// day the quota arrives.
    pub fn con_quota_spazio(mut self, applicata: bool) -> Self {
        self.quota_spazio = applicata;
        self
    }

    /// The space quota refuses the writes that grow. See `quota.rs`.
    pub fn quota_spazio(&self) -> bool {
        self.quota_spazio
    }

    /// Where to announce a new account. The link in the mail comes from
    /// `public_url`, never from a request header.
    pub fn with_approval_notice(
        mut self,
        email: Option<String>,
        public_url: Option<String>,
    ) -> Self {
        let clean = |v: Option<String>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        self.approval_email = clean(email);
        self.public_url = clean(public_url);
        self
    }

    pub fn approval_email(&self) -> Option<&str> {
        self.approval_email.as_deref()
    }

    pub fn public_url(&self) -> Option<&str> {
        self.public_url.as_deref()
    }

    /// The panel screens on a host of their own (phase L5 of the remote
    /// link): the value already checked by `schermo::host_dello_schermo`.
    pub fn con_schermo_host(mut self, host: Option<String>) -> Self {
        self.schermo_host = host;
        self
    }

    /// The host of the panel screens, if this gateway has one.
    pub fn schermo_host(&self) -> Option<&str> {
        self.schermo_host.as_deref()
    }

    pub fn registrazione_aperta(&self) -> bool {
        self.registrazione_aperta
    }

    /// The gateway serves `/condizioni` and `/privacy`: with
    /// `--gateway-testi-legali`, also while registration is closed
    /// (decision of 17-12-2026). `--gateway-registrazione` turns them on
    /// too: whoever signs up accepts these two texts and must be able to
    /// read them first.
    pub fn testi_legali(&self) -> bool {
        self.testi_legali || self.registrazione_aperta
    }

    pub fn segreto(&self) -> &str {
        &self.segreto
    }

    /// The key of the project containers (decision D10): their secrets and
    /// their return keys come from here, never from [`Self::segreto`].
    pub fn container_key(&self) -> &str {
        &self.container_key
    }
}

/// Un container acceso si adotta solo se gira **la nostra** immagine
/// (27-10-2026).
///
/// L'immagine vuota vuol dire che podman non l'ha detta: allora si adotta.
/// Buttare via il lavoro di qualcuno per un campo mancante sarebbe la
/// reazione sbagliata a un'informazione che non c'è — e un campo vuoto non
/// è una prova che l'immagine sia diversa.
fn si_adotta(immagine_container: &str, immagine_gateway: &str) -> bool {
    immagine_container.is_empty() || immagine_container == immagine_gateway
}

/// The container was made with this gateway's container key (D10). Unlike the
/// image, a missing label is **not** a pass: a container without it was made
/// before 18-11-2026, with the gateway's secret in its environment.
fn same_key(container_fingerprint: Option<&str>, container_key: &str) -> bool {
    container_fingerprint == Some(crate::gateway::ritorno::key_fingerprint(container_key).as_str())
}

impl Regia {
    /// I container nostri che erano già accesi, ripresi in carico.
    ///
    /// Si chiama all'avvio del gateway. Senza, dopo un riavvio quei container
    /// resterebbero accesi e invisibili: occuperebbero memoria e il tetto dei
    /// progetti aperti senza comparire da nessuna parte, e il tentativo di
    /// riaprire quel progetto fallirebbe con «esiste già».
    ///
    /// Chi viene riadottato parte con zero collegati e il timer avviato: se
    /// nessuno torna, si spegne da sé al primo giro di pulizia. È il
    /// comportamento giusto — dopo un riavvio del gateway nessun browser è
    /// più collegato a niente. Ed è anche il motivo per cui qui si può
    /// **buttare** un container di un'immagine vecchia senza togliere la
    /// sedia a nessuno.
    pub async fn riadotta(&self) -> anyhow::Result<usize> {
        let trovati = self.podman.elenca_nostri().await?;
        let mut aperti = self.aperti.write().await;
        let mut quanti = 0;
        for c in trovati {
            let Some(rif) = c.riferimento.clone() else {
                // Senza etichetta non si sa di che progetto sia. Non lo si
                // adotta e non lo si uccide: lo si lascia e lo si dice, che è
                // meglio che indovinare.
                tracing::warn!(
                    contenitore = %c.nome,
                    "container del gateway senza etichetta «{ETICHETTA_RIFERIMENTO}»: non lo adotto"
                );
                continue;
            };
            let Some((az, nome)) = rif
                .split_once('/')
                .map(|(a, n)| (a.to_string(), n.to_string()))
            else {
                continue;
            };
            if c.stato != "running" {
                // Fermo: non c'è niente da adottare, e tenerlo occuperebbe il
                // nome. Si rimuove, così la prossima apertura lo ricrea.
                let _ = self.podman.rimuovi(&c.nome).await;
                continue;
            }
            // **Un container di un'altra immagine non si adotta** (27-10-2026).
            //
            // Fino a oggi si adottava qualunque container acceso, qualunque
            // immagine avesse: e un progetto lasciato aperto non vedeva mai un
            // aggiornamento del gateway. CasaDemo è rimasta sulla 2.22.0
            // attraverso **quattro** versioni del gateway, e il maintainer ha
            // passato due volte un'ora a inseguire difetti già corretti,
            // perché l'IDE che aveva davanti era vecchio di giorni.
            //
            // Gateway e container di progetto devono essere la stessa
            // versione: parlano fra loro, e due versioni diverse sono due
            // protocolli che si assomigliano.
            //
            // Si ferma e si rimuove, invece di adottarlo: la prossima apertura
            // lo ricrea con l'immagine giusta. Non si toglie una sessione a
            // nessuno — questa funzione gira all'**avvio del gateway**, quando
            // nessun browser è collegato, e il commento della funzione lo dice
            // già. I dati stanno nel volume del progetto, non nel container.
            // **Nor one made with another container key** (18-11-2026, D10):
            // its environment holds a secret this gateway no longer sends, so
            // every request to it would be refused. Same remedy as an old image.
            if !si_adotta(&c.immagine, &self.immagine)
                || !same_key(c.key_fingerprint.as_deref(), &self.container_key)
            {
                tracing::info!(
                    contenitore = %c.nome,
                    aveva = %c.immagine,
                    adesso = %self.immagine,
                    "container di progetto su un'immagine vecchia: lo rifaccio alla prossima apertura"
                );
                let _ = self.podman.ferma(&c.nome, 5).await;
                let _ = self.podman.rimuovi(&c.nome).await;
                continue;
            }
            let indirizzo = match self.indirizzo_di(&c.nome).await {
                Some(i) => i,
                None => {
                    tracing::warn!(contenitore = %c.nome, "non so come raggiungerlo: lo fermo");
                    let _ = self.podman.ferma(&c.nome, 5).await;
                    let _ = self.podman.rimuovi(&c.nome).await;
                    continue;
                }
            };
            aperti.insert(
                rif.clone(),
                Aperto {
                    riferimento: rif,
                    azienda: az,
                    nome_progetto: nome,
                    contenitore: c.nome,
                    indirizzo,
                    collegati: 0,
                    fermo_da: Some(Instant::now()),
                },
            );
            quanti += 1;
        }
        if quanti > 0 {
            tracing::info!(
                quanti,
                "container ripresi in carico dopo un riavvio del gateway"
            );
        }
        Ok(quanti)
    }

    async fn indirizzo_di(&self, contenitore: &str) -> Option<String> {
        match &self.come {
            ComeRaggiungere::Rete(rete) => {
                // Per **nome**, non per IP (25-10-2026, idea del maintainer): un
                // `podman restart` del container gli dà un IP nuovo, e il gateway
                // restava sul vecchio — «runtime unavailable» finché non si
                // ricreava il container e si riavviava il gateway. Il DNS della
                // rete podman risolve il nome (l'alias lo mette `apri`) a ogni
                // connessione. L'IP si chiede ancora, ma solo per sapere che il
                // container sta davvero su quella rete.
                let ip = self.podman.ip_sulla_rete(contenitore, rete).await.ok()??;
                Some(match alias_dns(contenitore) {
                    Some(alias) => format!("http://{alias}:{PORTA_FIGLIO}"),
                    // Un nome troppo lungo per un'etichetta DNS: l'IP, come prima.
                    None => format!("http://{ip}:{PORTA_FIGLIO}"),
                })
            }
            ComeRaggiungere::PortaPubblicata => {
                let porta = self
                    .podman
                    .porta_pubblicata(contenitore, PORTA_FIGLIO)
                    .await
                    .ok()??;
                Some(format!("http://127.0.0.1:{porta}"))
            }
        }
    }

    pub async fn elenco(&self) -> Vec<Aperto> {
        self.aperti.read().await.values().cloned().collect()
    }

    /// La posta di un'azienda e cambiata (10-11-2026): si riscrive
    /// `smtp.yaml` nei container gia accesi di quell'azienda, cosi la prova
    /// e i prossimi invii usano quella nuova senza riaprire il progetto.
    /// `azienda` e il segmento dell'URL, come in [`Aperto::azienda`]: `-` per
    /// l'implicita, che ha la cartella vuota.
    pub async fn aggiorna_posta(&self, azienda: &str, posta: Option<&hmi_core::SmtpConfig>) {
        let cartella = if azienda == crate::project_registry::AZIENDA_IMPLICITA {
            ""
        } else {
            azienda
        };
        let progetti: Vec<String> = self
            .aperti
            .read()
            .await
            .values()
            .filter(|a| a.azienda == azienda)
            .map(|a| a.nome_progetto.clone())
            .collect();
        for nome in progetti {
            let config = cartella_config(&self.radice, cartella, &nome);
            if !config.is_dir() {
                continue;
            }
            if let Err(e) = scrivi_posta_del_container(&config, posta) {
                tracing::warn!(cartella = %config.display(), "posta del progetto non aggiornata: {e}");
            }
        }
    }

    /// The AI price list changed (a download, a manual row saved from the
    /// console): it is copied into the containers already open, of every
    /// company, and counts from their next turn.
    pub async fn update_prices(&self) {
        let Some(source) = &self.price_list else {
            return;
        };
        let open: Vec<(String, String)> = self
            .aperti
            .read()
            .await
            .values()
            .map(|a| (a.azienda.clone(), a.nome_progetto.clone()))
            .collect();
        for (company, name) in open {
            let folder = if company == crate::project_registry::AZIENDA_IMPLICITA {
                ""
            } else {
                company.as_str()
            };
            let config = cartella_config(&self.radice, folder, &name);
            if !config.is_dir() {
                continue;
            }
            if let Err(e) = write_prices_to_container(&config, source) {
                tracing::warn!(folder = %config.display(), "AI price list of the project not updated: {e}");
            }
        }
    }

    /// Quanti progetti di quell'azienda sono aperti adesso.
    pub async fn aperti_di(&self, azienda: &str) -> usize {
        self.aperti
            .read()
            .await
            .values()
            .filter(|a| a.azienda == azienda)
            .count()
    }

    /// Una finestra si è collegata a quel progetto.
    pub async fn collegato(&self, riferimento: &str) {
        if let Some(a) = self.aperti.write().await.get_mut(riferimento) {
            a.collegati += 1;
            a.fermo_da = None;
        }
    }

    /// Una finestra se n'è andata. Se era l'ultima, parte il timer.
    pub async fn scollegato(&self, riferimento: &str) {
        if let Some(a) = self.aperti.write().await.get_mut(riferimento) {
            a.collegati = a.collegati.saturating_sub(1);
            if a.collegati == 0 {
                a.fermo_da = Some(Instant::now());
            }
        }
    }

    /// Spegne i progetti fermi da troppo. Ritorna quali.
    pub async fn spegni_i_fermi(&self) -> Vec<String> {
        let scaduti: Vec<Aperto> = {
            let aperti = self.aperti.read().await;
            aperti
                .values()
                .filter(|a| a.scaduto(self.fermo_dopo))
                .cloned()
                .collect()
        };
        let mut spenti = Vec::new();
        for a in scaduti {
            if let Err(e) = self.podman.ferma(&a.contenitore, 10).await {
                tracing::warn!(contenitore = %a.contenitore, "non si ferma: {e}");
                continue;
            }
            let _ = self.podman.rimuovi(&a.contenitore).await;
            self.aperti.write().await.remove(&a.riferimento);
            tracing::info!(progetto = %a.riferimento, "spento perche fermo");
            spenti.push(a.riferimento);
        }
        spenti
    }

    /// Apre un progetto: lo trova gia aperto, oppure crea e avvia il suo
    /// container.
    ///
    /// `tetto` e quanti progetti quell'azienda puo tenere aperti insieme,
    /// `None` = nessun limite. Lo passa chi chiama, perche la regia non deve
    /// conoscere l'archivio delle identita: sapere **quanti** sono aperti e
    /// cosa suo, sapere **quanti puo** tenerne un'azienda no.
    ///
    /// Al tetto si **rifiuta** (decisione del maintainer): non si spegne il
    /// piu vecchio per far posto, perche chi sta lavorando non deve ritrovarsi
    /// il progetto chiuso.
    ///
    /// `posta` e la posta che il container usa quando il progetto non ne ha
    /// una sua: quella dell'azienda, o in mancanza quella dell'installazione
    /// (10-11-2026). Anche questa la passa chi chiama, per lo stesso motivo
    /// del tetto. Si scrive in `smtp.yaml` nella configurazione del figlio
    /// (vedi [`scrivi_posta_del_container`]) solo quando il container nasce, e
    /// per questo arriva come un `async` da aspettare: `apri` si chiama a ogni
    /// richiesta inoltrata, e un progetto gia aperto non deve rileggere la
    /// posta ogni volta.
    pub async fn apri(
        &self,
        azienda: &str,
        nome: &str,
        cartella_azienda: &str,
        tetto: Option<i64>,
        posta: impl std::future::Future<Output = Option<hmi_core::SmtpConfig>>,
    ) -> Result<Aperto, Apertura> {
        let riferimento = format!("{azienda}/{nome}");

        if let Some(gia) = self.aperti.read().await.get(&riferimento) {
            return Ok(gia.clone());
        }

        // Da qui in giu' si apre, e si apre in uno per volta.
        let _turno = self.apertura.lock().await;
        // Chi aspettava il turno puo' trovarlo gia' aperto da chi lo aveva
        // prima: e' il caso normale, non un'eccezione.
        if let Some(gia) = self.aperti.read().await.get(&riferimento) {
            return Ok(gia.clone());
        }

        // Assente = nessun limite, zero = nessun progetto aperto. La stessa
        // lettura dello spazio (`StatoQuota`), perche' due letture opposte
        // dello stesso valore prima o poi finiscono sul posto sbagliato.
        if let Some(max) = tetto {
            let ora = self.aperti_di(azienda).await as i64;
            if ora >= max {
                return Err(Apertura::TettoPieno { ora, max });
            }
        }

        // **E il tetto globale**, che e' un'altra domanda: `max_progetti_aperti`
        // e' per azienda, e venti aziende da un progetto ciascuna non si
        // fermano a vicenda pur mettendo in ginocchio la macchina.
        if let Some(max) = self.massimo_container {
            let ora = self.aperti.read().await.len();
            if ora >= max {
                return Err(Apertura::MacchinaPiena { ora, max });
            }
        }

        // La cartella vera del progetto, che e l'unica cosa che il figlio
        // vedra del disco (decisione 25). L'azienda implicita ha la cartella
        // vuota: il progetto sta nella radice.
        let sul_disco = if cartella_azienda.is_empty() {
            self.radice.join(nome)
        } else {
            self.radice.join(cartella_azienda).join(nome)
        };
        if !sul_disco.is_dir() {
            return Err(Apertura::NonTrovato);
        }

        // La configurazione del figlio, persistente (25-10-2026): `/var/hmi/config`
        // stava nel filesystem del container, che si ricrea a ogni apertura — la
        // chiave dell'IA inserita in un progetto spariva alla riapertura, o al primo
        // riavvio del gateway. Una cartella per progetto, **fuori** dal progetto
        // (scelta del maintainer): così una chiave non può finire in un commit git,
        // in un backup o in un deploy. Se non si riesce a crearla si apre lo stesso,
        // con la configurazione di prima, che dura quanto il container.
        let config = cartella_config(&self.radice, cartella_azienda, nome);
        let config_ok = match std::fs::create_dir_all(&config) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    let _ =
                        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o700));
                }
                true
            }
            Err(e) => {
                tracing::warn!(cartella = %config.display(), "configurazione del progetto non persistente: {e}");
                false
            }
        };
        // La posta dell'azienda o dell'installazione (10-11-2026). Un errore
        // non ferma l'apertura: il progetto si apre lo stesso, senza una posta
        // di ripiego.
        if config_ok {
            let posta = posta.await;
            if let Err(e) = scrivi_posta_del_container(&config, posta.as_ref()) {
                tracing::warn!(cartella = %config.display(), "posta del progetto non scritta: {e}");
            }
            // The AI price list: without it the container charges at its own
            // built-in table, which may be older than the gateway's.
            if let Some(source) = &self.price_list {
                if let Err(e) = write_prices_to_container(&config, source) {
                    tracing::warn!(folder = %config.display(), "AI price list of the project not written: {e}");
                }
            }
        }

        let contenitore = nome_container(azienda, nome);
        // Un avanzo di un giro precedente occuperebbe il nome.
        let _ = self.podman.rimuovi(&contenitore).await;
        let cpu = self
            .podman
            .cgroup_controllers()
            .await
            .is_ok_and(|c| c.iter().any(|x| x == "cpu"));
        if !cpu {
            static WARNED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                tracing::warn!(
                    "podman cannot limit the CPU here (no `cpu` cgroup controller): project containers open without a CPU limit"
                );
            }
        }

        let mut spec = serde_json::json!({
            "image": self.immagine,
            "name": contenitore,
            // **I tetti** (28-10-2026). Senza, un progetto che perde memoria
            // o che forka si porta giu' la macchina intera invece di morire
            // da solo. `resource_limits` e' la forma che vuole l'API di
            // podman: `memory.limit` in byte, `pids.limit` come numero.
            "resource_limits": resource_limits(cpu),
            // Il riferimento del progetto, e le etichette pesanti dell'immagine
            // azzerate: qui i container sono uno per progetto aperto, quindi il
            // peso nel journal si moltiplica (vedi `ETICHETTE_DA_SVUOTARE`).
            "labels": super::podman::etichette_container(
                &riferimento,
                &crate::gateway::ritorno::key_fingerprint(&self.container_key),
            ),
            // Il fuso dell'host, come `Timezone=local` nei quadlet (20-10-2026): senza,
            // il container è in UTC, e la ritenzione «alle 03:00» girava alle 05:00 in
            // Italia d'estate.
            "timezone": "local",
            "env": ambiente_container(self.container_key.as_str(), &riferimento),
            "mounts": [{
                "type": "bind",
                "source": sul_disco.to_string_lossy(),
                "destination": "/progetto",
                "options": ["rw"],
            }],
            // Gli argomenti dell'immagine, sostituiti: niente `--viewer-port`
            // (un progetto nel cloud non serve un impianto) e niente
            // `--no-admin` (l'IDE serve tutto).
            "command": [
                "--config", container_path("config"),
                "--projects-root", container_path("projects"),
                "--templates-root", container_path("templates"),
                "--catalog-root", container_path("catalogo/dispositivi"),
                "--www", container_path("www"),
                "--project", "/progetto",
                "--admin-port", PORTA_FIGLIO.to_string(),
                "--auth-delegata",
            ],
        });
        if config_ok {
            spec["mounts"]
                .as_array_mut()
                .expect("mounts è un elenco")
                .push(serde_json::json!({
                    "type": "bind",
                    "source": config.to_string_lossy(),
                    "destination": container_path("config"),
                    "options": ["rw"],
                }));
        }

        match &self.come {
            ComeRaggiungere::Rete(rete) => {
                // `Networks` da solo non basta, e podman lo dice chiaro:
                // «networks and static ip/mac address can only be used with
                // Bridge mode networking». Il modo predefinito di un
                // container creato via API non e' bridge, quindi va chiesto —
                // visto il 09-10-2026 alla prima prova del gateway dentro un
                // container, dove ogni apertura finiva in HTTP 500.
                spec["netns"] = serde_json::json!({ "nsmode": "bridge" });
                // Gli alias: il nome del container (per un umano che fa
                // `podman exec … curl http://sws-p-…:8444`) e, dal 25-10-2026,
                // quello pulito per il DNS con cui il gateway stesso lo
                // raggiunge (`alias_dns`). Podman non ne aggiunge nessuno da sé
                // quando il container nasce via API.
                let mut alias = vec![contenitore.clone()];
                if let Some(a) = alias_dns(&contenitore).filter(|a| a != &contenitore) {
                    alias.push(a);
                }
                spec["Networks"] = serde_json::json!({
                    rete.as_str(): { "aliases": alias }
                });
            }
            ComeRaggiungere::PortaPubblicata => {
                // `host_port: 0` = scegli tu. Cercarne una libera da soli
                // vuol dire una corsa fra il trovarla e l'usarla.
                spec["portmappings"] = serde_json::json!([{
                    "container_port": PORTA_FIGLIO,
                    "host_port": 0,
                    "host_ip": "127.0.0.1",
                }]);
            }
        }

        self.podman
            .crea(spec)
            .await
            .map_err(|e| Apertura::Podman(e.to_string()))?;
        self.podman
            .avvia(&contenitore)
            .await
            .map_err(|e| Apertura::Podman(e.to_string()))?;

        let Some(indirizzo) = self.indirizzo_di(&contenitore).await else {
            let _ = self.podman.ferma(&contenitore, 5).await;
            let _ = self.podman.rimuovi(&contenitore).await;
            return Err(Apertura::Podman(
                "avviato ma non so come raggiungerlo".into(),
            ));
        };

        // **Si aspetta che risponda**, prima di dire che e' aperto.
        //
        // `avvia` torna quando podman ha fatto partire il processo, non quando
        // quel processo ascolta: fra le due cose c'e' l'apertura del progetto,
        // che su un progetto grosso non e' istantanea. Senza questa attesa la
        // prima richiesta del browser prende un 502 e la pagina si apre rotta
        // — e al secondo tentativo funziona, che e' il modo peggiore di
        // fallire perche' non lo si riproduce mai.
        if !raggiungibile_entro(&indirizzo, ATTESA_AVVIO).await {
            let _ = self.podman.ferma(&contenitore, 5).await;
            let _ = self.podman.rimuovi(&contenitore).await;
            return Err(Apertura::Podman(format!(
                "avviato ma non risponde su {indirizzo} entro {} secondi",
                ATTESA_AVVIO.as_secs()
            )));
        }

        let aperto = Aperto {
            riferimento: riferimento.clone(),
            azienda: azienda.to_string(),
            nome_progetto: nome.to_string(),
            contenitore,
            indirizzo,
            collegati: 0,
            // Il timer parte subito: se nessuno si collega, questo container
            // non deve restare acceso per sempre.
            fermo_da: Some(Instant::now()),
        };
        self.aperti
            .write()
            .await
            .insert(riferimento, aperto.clone());
        tracing::info!(progetto = %aperto.riferimento, indirizzo = %aperto.indirizzo, "progetto aperto");
        Ok(aperto)
    }

    /// Chiude un progetto adesso, senza aspettare il timer.
    /// Il container di un progetto che il gateway crede aperto esiste ancora
    /// ed è acceso? Se no lo dimentica, e la prossima richiesta lo riaprirà
    /// (15-10-2026). Senza, un container tolto o caduto mentre il gateway lo
    /// credeva vivo restava nella mappa per sempre: ogni richiesta finiva
    /// verso un indirizzo morto («No route to host») e l'unico rimedio era
    /// riavviare il gateway. Si chiama solo quando un inoltro non è partito,
    /// quindi podman non si interroga a ogni richiesta.
    pub async fn verifica_vivo(&self, riferimento: &str) -> bool {
        let Some(a) = self.aperti.read().await.get(riferimento).cloned() else {
            return false;
        };
        let vivo = match self.podman.elenca_nostri().await {
            Ok(tutti) => tutti
                .iter()
                .any(|c| c.nome == a.contenitore && c.stato == "running"),
            // Podman non risponde: non si decide niente, si lascia com'è.
            Err(e) => {
                tracing::warn!(%riferimento, "verifica del container non riuscita: {e}");
                return true;
            }
        };
        if !vivo {
            tracing::warn!(%riferimento, contenitore = %a.contenitore,
                "container del progetto sparito o fermo: lo dimentico, la prossima richiesta lo riapre");
            self.aperti.write().await.remove(riferimento);
            let _ = self.podman.rimuovi(&a.contenitore).await;
        }
        vivo
    }

    pub async fn chiudi(&self, riferimento: &str) -> anyhow::Result<()> {
        let Some(a) = self.aperti.write().await.remove(riferimento) else {
            return Ok(());
        };
        self.podman.ferma(&a.contenitore, 10).await?;
        let _ = self.podman.rimuovi(&a.contenitore).await;
        Ok(())
    }
}

/// Perche' un'apertura non e' riuscita.
///
/// Separati perche' il chiamante risponde in modo diverso: il tetto e' un 409
/// con un messaggio che si legge, un progetto che non c'e' e' un 404, e un
/// guasto di podman e' un 500 con il motivo nei log.
#[derive(Debug)]
pub enum Apertura {
    /// L'azienda ha gia' aperti tutti i progetti che le spettano.
    TettoPieno {
        ora: i64,
        max: i64,
    },
    /// La **macchina** e' piena: il tetto globale di container accesi.
    /// Diverso da `TettoPieno`, e il messaggio lo dice: qui non c'e' niente
    /// che chi legge possa chiudere, perche' i progetti aperti sono di altri.
    MacchinaPiena {
        ora: usize,
        max: usize,
    },
    /// Sul disco quella cartella non c'e'.
    NonTrovato,
    Podman(String),
}

impl std::fmt::Display for Apertura {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TettoPieno { ora, max } => write!(
                f,
                "la tua azienda puo tenere aperti {max} progetti insieme, e sono gia {ora}. \
                 Chiudine uno e riprova."
            ),
            Self::MacchinaPiena { ora, max } => write!(
                f,
                "il server ha gia {ora} progetti aperti su {max} e non ne regge altri adesso. \
                 Riprova fra qualche minuto."
            ),
            Self::NonTrovato => write!(f, "progetto non trovato"),
            Self::Podman(e) => write!(f, "non riesco ad avviare il progetto: {e}"),
        }
    }
}

/// The environment of a project container: what it needs to trust the
/// gateway and to be recognised by it. Never the gateway's secret itself
/// (18-11-2026, CRA session 2): its own, derived (`ritorno::container_secret`).
fn ambiente_container(container_key: &str, riferimento: &str) -> serde_json::Value {
    serde_json::json!({
        "SWS_SEGRETO_GATEWAY": crate::gateway::ritorno::container_secret(container_key, riferimento),
        // La chiave con cui il container si farà riconoscere quando
        // chiama il gateway (i pannelli, `/dev/…`): vedi `ritorno.rs`.
        "SWS_CHIAVE_RITORNO": crate::gateway::ritorno::chiave_per(container_key, riferimento),
    })
}

/// La posta di ripiego del container (10-11-2026): `smtp.yaml` nella sua
/// configurazione, che il container legge con `leggi_smtp` come un'istanza
/// qualunque legge la sua. La scrive il gateway, non il progetto: dentro il
/// container nessuno la riscrive via API, perche `PUT /api/amministrazione/smtp`
/// e della piattaforma e l'utente delegato dal gateway non lo e mai.
///
/// `None` toglie il file: un'azienda che toglie la sua posta, senza una
/// dell'installazione, non deve continuare a usare quella di prima. Permessi
/// 0600, come `smtp.yaml` dell'installazione: dentro c'e una password.
pub(crate) fn scrivi_posta_del_container(
    config: &std::path::Path,
    posta: Option<&hmi_core::SmtpConfig>,
) -> std::io::Result<()> {
    let file = config.join("smtp.yaml");
    let Some(posta) = posta else {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    let testo = serde_yaml::to_string(posta).map_err(std::io::Error::other)?;
    std::fs::write(&file, testo)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Copies the gateway's resolved AI price list into a container's
/// configuration, where its `price_list::load` finds it. Temporary file and
/// rename, since the container may be reading it. No list on the gateway yet
/// (before the first download): nothing to copy, the container uses its table.
pub(crate) fn write_prices_to_container(
    config: &std::path::Path,
    source: &std::path::Path,
) -> std::io::Result<()> {
    let bytes = match std::fs::read(source) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let file = config.join(crate::ai::price_list::FILE);
    let tmp = config.join(format!("{}.tmp", crate::ai::price_list::FILE));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, &file)
}

/// Dove vive la configurazione persistente del container di un progetto:
/// `<radice>/.sws-config/<azienda>/<progetto>`. Il punto la tiene fuori
/// dall'elenco dei progetti (`list_projects` salta le cartelle nascoste); l'azienda
/// implicita, che ha la cartella vuota, va sotto `_`.
///
/// Dal 10-11-2026 ci vive anche `smtp.yaml`, la posta di ripiego del container:
/// la scrive il gateway, la legge il container, il progetto non la vede mai.
pub(crate) fn cartella_config(
    radice: &std::path::Path,
    cartella_azienda: &str,
    nome: &str,
) -> std::path::PathBuf {
    let azienda = if cartella_azienda.is_empty() {
        "_"
    } else {
        cartella_azienda
    };
    radice.join(".sws-config").join(azienda).join(nome)
}

/// La cartella di configurazione persistente di un progetto, dalla sua cartella
/// sotto la radice (`<radice>/<azienda>/<nome>` o `<radice>/<nome>`). `None` se la
/// cartella non sta sotto la radice.
pub(crate) fn config_di_progetto(
    radice: &std::path::Path,
    dir: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let rel = dir.strip_prefix(radice).ok()?;
    let parti: Vec<_> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    match parti.as_slice() {
        [nome] => Some(cartella_config(radice, "", nome)),
        [azienda, nome] => Some(cartella_config(radice, azienda, nome)),
        _ => None,
    }
}

/// Il progetto ha cambiato nome (25-10-2026): la sua configurazione persistente
/// lo segue — la chiave dell'IA e il pannello ricordato restavano col nome
/// vecchio, e il progetto rinominato ripartiva senza. Niente da fare se non
/// c'era (un progetto mai aperto nel cloud).
pub(crate) async fn segui_rinomina(
    radice: &std::path::Path,
    vecchia: &std::path::Path,
    nuova: &std::path::Path,
) {
    let (Some(da), Some(a)) = (
        config_di_progetto(radice, vecchia),
        config_di_progetto(radice, nuova),
    ) else {
        return;
    };
    if !tokio::fs::try_exists(&da).await.unwrap_or(false) {
        return;
    }
    if let Some(su) = a.parent() {
        let _ = tokio::fs::create_dir_all(su).await;
    }
    if let Err(e) = tokio::fs::rename(&da, &a).await {
        tracing::warn!(da = %da.display(), a = %a.display(), "configurazione del progetto non spostata: {e}");
    }
}

/// Il progetto è stato duplicato: la copia eredita le **chiavi** (`*.key`, la
/// chiave dell'IA), non il pannello ricordato. Una copia di prova non deve
/// collegarsi da sola all'impianto vero.
pub(crate) async fn segui_duplicazione(
    radice: &std::path::Path,
    origine: &std::path::Path,
    copia: &std::path::Path,
) {
    let (Some(da), Some(a)) = (
        config_di_progetto(radice, origine),
        config_di_progetto(radice, copia),
    ) else {
        return;
    };
    let Ok(mut voci) = tokio::fs::read_dir(&da).await else {
        return;
    };
    while let Ok(Some(v)) = voci.next_entry().await {
        let nome = v.file_name().to_string_lossy().to_string();
        if !nome.ends_with(".key") {
            continue;
        }
        if tokio::fs::create_dir_all(&a).await.is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o700));
            }
            if let Err(e) = tokio::fs::copy(v.path(), a.join(&nome)).await {
                tracing::warn!(file = %nome, "chiave del progetto non copiata nel duplicato: {e}");
            }
        }
    }
}

/// Il nome con cui il gateway raggiunge un container di progetto sulla rete
/// podman, che il DNS della rete risolve all'IP di adesso. Il nome del
/// container può avere `.` e `_` (`nome_container`), che in un nome DNS non
/// vanno: il punto lo spezzerebbe in due etichette. Diventano `-`. `None` se non
/// sta in un'etichetta sola (63 caratteri): allora si usa l'IP.
fn alias_dns(contenitore: &str) -> Option<String> {
    let a: String = contenitore
        .chars()
        .map(|c| if c == '.' || c == '_' { '-' } else { c })
        .collect();
    (a.len() <= 63).then_some(a)
}

#[cfg(test)]
mod tests {
    /// `256m` sono byte, e il numero non si scrive a mano.
    #[test]
    fn la_misura_del_tetto_si_legge_come_la_scriverebbe_un_umano() {
        assert_eq!(super::byte_di("256m"), 268_435_456);
        assert_eq!(super::byte_di(super::MEMORIA_PREDEFINITA), 268_435_456);
        assert_eq!(super::byte_di("1g"), 1_073_741_824);
        assert_eq!(super::byte_di("512k"), 524_288);
        assert_eq!(super::byte_di("1024"), 1024, "senza suffisso sono byte");
        // Una misura scritta male non diventa «nessun tetto»: diventa zero,
        // cioe' il tetto piu' stretto. Un errore di battitura che TOGLIE il
        // limite sarebbe il modo peggiore di sbagliare.
        assert_eq!(super::byte_di("duecento"), 0);
        assert_eq!(super::byte_di(""), 0);
    }

    /// Il tetto globale e quello per azienda rispondono a due domande
    /// diverse, e i due messaggi lo dicono: uno nomina qualcosa che chi legge
    /// puo' chiudere, l'altro no.
    #[test]
    fn i_due_tetti_dicono_due_cose_diverse() {
        let azienda = super::Apertura::TettoPieno { ora: 3, max: 3 }.to_string();
        let macchina = super::Apertura::MacchinaPiena { ora: 20, max: 20 }.to_string();
        assert!(azienda.contains("Chiudine uno"), "{azienda}");
        assert!(
            !macchina.contains("Chiudine uno"),
            "i progetti aperti sono di altri: non c'e' niente da chiudere — {macchina}"
        );
        assert!(macchina.contains("Riprova"), "{macchina}");
        assert_ne!(azienda, macchina);
    }

    /// La configurazione segue il progetto rinominato; nel duplicato vanno le
    /// chiavi, non il pannello ricordato (25-10-2026).
    #[tokio::test]
    async fn la_configurazione_segue_rinomina_e_duplicazione() {
        let r = tempfile::tempdir().unwrap();
        let radice = r.path();
        let vecchio = radice.join("acme").join("impianto");
        let cfg = cartella_config(radice, "acme", "impianto");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(cfg.join("anthropic.key"), "k").unwrap();
        std::fs::write(cfg.join("dispositivo.yaml"), "url: x").unwrap();
        std::fs::write(cfg.join("smtp.yaml"), "host: x\nfrom: a@x\n").unwrap();

        let nuovo = radice.join("acme").join("impianto2");
        segui_rinomina(radice, &vecchio, &nuovo).await;
        let cfg2 = cartella_config(radice, "acme", "impianto2");
        assert!(
            cfg2.join("anthropic.key").exists(),
            "la chiave segue il nome nuovo"
        );
        assert!(
            cfg2.join("smtp.yaml").exists(),
            "la posta di ripiego segue il nome nuovo (10-11-2026)"
        );
        assert!(!cfg.exists());

        let copia = radice.join("acme").join("prova");
        segui_duplicazione(radice, &nuovo, &copia).await;
        let cfg3 = cartella_config(radice, "acme", "prova");
        assert!(
            cfg3.join("anthropic.key").exists(),
            "la copia ha la chiave dell'IA"
        );
        assert!(
            !cfg3.join("dispositivo.yaml").exists(),
            "ma non si collega da sola all'impianto"
        );

        // L'azienda implicita: `<radice>/<nome>` → `.sws-config/_/<nome>`.
        assert_eq!(
            config_di_progetto(radice, &radice.join("casa")),
            Some(cartella_config(radice, "", "casa"))
        );
    }

    /// La posta di ripiego del container (10-11-2026): si scrive leggibile
    /// solo dal proprietario, si rilegge uguale, e `None` la toglie.
    #[test]
    fn la_posta_del_container_si_scrive_a_0600_e_si_toglie() {
        let d = tempfile::tempdir().unwrap();
        let cfg = hmi_core::SmtpConfig {
            host: "mail.acme.it".into(),
            port: Some(465),
            from: "allarmi@acme.it".into(),
            username: Some("allarmi".into()),
            password: Some("segreta".into()),
            starttls: Some(false),
        };
        scrivi_posta_del_container(d.path(), Some(&cfg)).unwrap();
        let file = d.path().join("smtp.yaml");
        let letta: hmi_core::SmtpConfig =
            serde_yaml::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(letta.host, "mail.acme.it");
        assert_eq!(letta.port, Some(465));
        assert_eq!(letta.password.as_deref(), Some("segreta"));
        assert_eq!(letta.starttls, Some(false));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let modo = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            assert_eq!(modo, 0o600, "dentro c'e una password");
        }
        scrivi_posta_del_container(d.path(), None).unwrap();
        assert!(!file.exists(), "senza posta il file non resta");
        // Togliere quello che non c'e non e un errore.
        scrivi_posta_del_container(d.path(), None).unwrap();
    }

    /// The gateway's AI price list reaches the open containers, of every
    /// company, in the configuration folder they read it from. No list on the
    /// gateway yet: nothing written, and no error.
    #[tokio::test]
    async fn the_price_list_is_pushed_into_the_open_containers() {
        let d = tempfile::tempdir().unwrap();
        let source = d.path().join("gateway-ai-prices.json");
        let regia = Regia::nuova(
            crate::gateway::podman::Podman::nuovo(d.path().join("podman.sock")),
            "immagine-di-prova",
            d.path(),
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        )
        .with_price_list(&source);
        let mut implicit = aperto(1, None);
        implicit.riferimento = "-/casa".into();
        implicit.azienda = crate::project_registry::AZIENDA_IMPLICITA.into();
        implicit.nome_progetto = "casa".into();
        for a in [aperto(1, None), implicit] {
            regia.aperti.write().await.insert(a.riferimento.clone(), a);
        }
        let acme = cartella_config(d.path(), "acme", "impianto");
        let casa = cartella_config(d.path(), "", "casa");
        std::fs::create_dir_all(&acme).unwrap();
        std::fs::create_dir_all(&casa).unwrap();

        regia.update_prices().await;
        assert!(!acme.join(crate::ai::price_list::FILE).exists());

        std::fs::write(&source, r#"{"version":1}"#).unwrap();
        regia.update_prices().await;
        for c in [&acme, &casa] {
            assert_eq!(
                std::fs::read_to_string(c.join(crate::ai::price_list::FILE)).unwrap(),
                r#"{"version":1}"#
            );
        }
    }

    /// Un riavvio del container cambia l'IP, non il nome (25-10-2026).
    #[test]
    fn in_rete_il_progetto_si_raggiunge_per_nome() {
        assert_eq!(
            alias_dns("sws-p---CasaDemo").as_deref(),
            Some("sws-p---CasaDemo")
        );
        assert_eq!(
            alias_dns("sws-p-acme-impianto.v2_b").as_deref(),
            Some("sws-p-acme-impianto-v2-b")
        );
        assert_eq!(
            alias_dns(&format!("sws-p-{}", "x".repeat(60))),
            None,
            "oltre un'etichetta DNS: IP"
        );
    }

    /// La chiave dell'IA di un progetto del cloud sopravvive alla riapertura
    /// (25-10-2026) solo se la configurazione sta fuori dal container — e fuori
    /// dal progetto, e fuori dall'elenco dei progetti.
    #[test]
    fn la_configurazione_del_progetto_sta_fuori_dal_progetto_e_nascosta() {
        let r = std::path::Path::new("/srv/progetti");
        assert_eq!(
            cartella_config(r, "acme", "impianto"),
            r.join(".sws-config/acme/impianto")
        );
        assert_eq!(cartella_config(r, "", "casa"), r.join(".sws-config/_/casa"));
        assert!(!cartella_config(r, "acme", "impianto").starts_with(r.join("acme/impianto")));
    }

    use super::*;

    /// D21 (18-11-2026): one core at most, only where podman can apply it;
    /// memory and processes always.
    #[test]
    fn the_cpu_limit_only_where_podman_can_apply_it() {
        let with = resource_limits(true);
        assert_eq!(with["cpu"]["quota"], 100_000);
        assert_eq!(with["cpu"]["period"], 100_000);
        assert!(with["cpu"].get("shares").is_none());
        assert_eq!(with["pids"]["limit"], PROCESSI_MASSIMI);
        let without = resource_limits(false);
        assert!(without.get("cpu").is_none());
        assert_eq!(without["memory"], with["memory"]);
    }

    /// Il difetto del 27-10-2026: CasaDemo è rimasta sulla 2.22.0
    /// attraverso **quattro** versioni del gateway, perché il progetto era
    /// aperto e `riadotta` adottava qualunque container acceso. Il maintainer
    /// ha inseguito due volte difetti già corretti, con davanti un IDE vecchio
    /// di giorni.
    /// A container made before the container key, or with another one, is
    /// not adopted again: its environment holds a secret no longer sent.
    #[test]
    fn a_container_made_with_another_key_is_not_adopted() {
        let k = "chiave-dei-container";
        let right = crate::gateway::ritorno::key_fingerprint(k);
        assert!(same_key(Some(&right), k));
        assert!(!same_key(None, k), "made before 18-11-2026");
        assert!(!same_key(
            Some(&crate::gateway::ritorno::key_fingerprint("altra")),
            k
        ));
        let labels = super::super::podman::etichette_container("acme/forno", &right);
        assert_eq!(
            labels[super::super::podman::KEY_LABEL],
            serde_json::Value::String(right)
        );
    }

    /// The gateway's secret never reaches a container's environment: what a
    /// tag expression could read there opens that container only.
    #[test]
    fn a_container_gets_its_own_secret_not_the_gateways() {
        let env = ambiente_container("radice-del-gateway", "acme/forno");
        let inside = env.to_string();
        assert!(!inside.contains("radice-del-gateway"), "{inside}");
        assert_eq!(
            env["SWS_SEGRETO_GATEWAY"],
            crate::gateway::ritorno::container_secret("radice-del-gateway", "acme/forno")
        );
        assert_ne!(
            env["SWS_SEGRETO_GATEWAY"],
            ambiente_container("radice-del-gateway", "beta/forno")["SWS_SEGRETO_GATEWAY"]
        );
        assert_eq!(
            env["SWS_CHIAVE_RITORNO"],
            crate::gateway::ritorno::chiave_per("radice-del-gateway", "acme/forno")
        );
    }

    #[test]
    fn un_container_di_un_altra_immagine_non_si_adotta() {
        let nostra = "ghcr.io/soligolab/sws-runtime:2.23.3-amd64";
        assert!(si_adotta(nostra, nostra), "la stessa immagine si adotta");
        assert!(
            !si_adotta("ghcr.io/soligolab/sws-runtime:2.22.0-amd64", nostra),
            "una versione precedente no: gateway e progetto devono parlare la stessa lingua"
        );
        // Podman non ha detto l'immagine: si adotta lo stesso. Un campo vuoto
        // non è la prova che sia diversa, e buttare il container di qualcuno
        // per un'informazione mancante sarebbe la reazione sbagliata.
        assert!(si_adotta("", nostra), "immagine ignota: si adotta");
    }

    fn aperto(collegati: u32, fermo_da_s: Option<u64>) -> Aperto {
        Aperto {
            riferimento: "acme/impianto".into(),
            azienda: "acme".into(),
            nome_progetto: "impianto".into(),
            contenitore: nome_container("acme", "impianto"),
            indirizzo: "http://127.0.0.1:1".into(),
            collegati,
            fermo_da: fermo_da_s.map(|s| Instant::now() - Duration::from_secs(s)),
        }
    }

    /// Finche' una finestra e' collegata non si spegne niente, per quanto
    /// tempo sia passato: il segnale e' il browser, non l'orologio.
    #[test]
    fn con_qualcuno_collegato_non_scade_mai() {
        let limite = Duration::from_secs(60);
        assert!(!aperto(1, None).scaduto(limite));
        // Anche se per qualche motivo il timer risultasse avviato.
        assert!(!aperto(1, Some(9999)).scaduto(limite));
        assert!(!aperto(3, Some(9999)).scaduto(limite));
    }

    /// Staccata l'ultima finestra parte il timer, e scade solo quando e'
    /// passato il tempo intero.
    #[test]
    fn senza_nessuno_scade_quando_passa_il_tempo() {
        let limite = Duration::from_secs(60);
        assert!(
            !aperto(0, Some(10)).scaduto(limite),
            "dieci secondi non bastano"
        );
        assert!(!aperto(0, Some(59)).scaduto(limite));
        assert!(aperto(0, Some(60)).scaduto(limite));
        assert!(aperto(0, Some(600)).scaduto(limite));
    }

    /// Il giro vero: apre un progetto in un container, lo raggiunge, lo
    /// chiude.
    ///
    /// `#[ignore]` perche' tocca podman e vuole l'immagine del runtime gia'
    /// scaricata. Si lancia a mano:
    /// `cargo test -p hmi-web --lib -- --ignored apre_un_progetto --nocapture`
    /// e si puo' puntare a un'altra immagine con `HMI_IMMAGINE_PROVA`.
    #[tokio::test]
    #[ignore]
    async fn apre_un_progetto_vero_in_un_container() {
        let Some(podman) = Podman::predefinito() else {
            eprintln!("nessun socket podman: prova saltata");
            return;
        };
        if !podman.raggiungibile().await {
            eprintln!("podman non risponde: prova saltata");
            return;
        }
        let immagine = std::env::var("HMI_IMMAGINE_PROVA")
            .unwrap_or_else(|_| "localhost/sws-runtime:2.13.0-rc.1-amd64".into());

        // Un progetto vero, copiato: il container lo monta in scrittura e non
        // deve poter toccare quello del maintainer.
        let temp = std::env::temp_dir().join(format!("sws-regia-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        let dentro = temp.join("acme").join("impianto");
        std::fs::create_dir_all(&dentro).unwrap();
        std::fs::write(
            dentro.join("project.yaml"),
            "version: 1\nmeta:\n  name: impianto\n",
        )
        .unwrap();

        let regia = Regia::nuova(
            podman,
            immagine,
            &temp,
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        );

        // Il tetto si rispetta PRIMA di avviare qualunque cosa.
        match regia
            .apri("acme", "impianto", "acme", Some(0), async { None })
            .await
        {
            Err(Apertura::TettoPieno { .. }) => {}
            altro => panic!("un tetto a zero doveva fermarlo: {altro:?}"),
        }

        let aperto = match regia
            .apri("acme", "impianto", "acme", Some(3), async { None })
            .await
        {
            Ok(a) => a,
            Err(e) => panic!("apertura fallita: {e}"),
        };
        assert!(
            aperto.indirizzo.starts_with("http://127.0.0.1:"),
            "{}",
            aperto.indirizzo
        );

        // Il figlio deve rispondere. Qualche secondo per partire.
        let mut vivo = false;
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if let Ok(r) = reqwest::get(format!("{}/health", aperto.indirizzo)).await {
                if r.status().is_success() {
                    vivo = true;
                    break;
                }
            }
        }
        assert!(
            vivo,
            "il container e partito ma non risponde su {}",
            aperto.indirizzo
        );

        // E pretende il segreto: senza, 401.
        let cl = reqwest::Client::new();
        let senza = cl
            .get(format!("{}/api/system", aperto.indirizzo))
            .send()
            .await
            .unwrap();
        assert_eq!(senza.status(), 401, "il figlio si fida di chiunque");
        // The gateway's own secret no longer opens a container (18-11-2026):
        // each one has its own, derived from it.
        let radice = cl
            .get(format!("{}/api/system", aperto.indirizzo))
            .header("X-SWS-Gateway", regia.segreto())
            .header("X-SWS-Utente", "tizio@acme.it")
            .send()
            .await
            .unwrap();
        assert_eq!(
            radice.status(),
            401,
            "the gateway's secret must not open a container"
        );
        let con = cl
            .get(format!("{}/api/system", aperto.indirizzo))
            .header(
                "X-SWS-Gateway",
                crate::gateway::ritorno::container_secret(
                    regia.container_key(),
                    &aperto.riferimento,
                ),
            )
            .header("X-SWS-Utente", "tizio@acme.it")
            .send()
            .await
            .unwrap();
        assert_eq!(con.status(), 200, "col segreto giusto doveva rispondere");

        // Riaprire non crea un secondo container.
        let di_nuovo = regia
            .apri("acme", "impianto", "acme", Some(3), async { None })
            .await
            .unwrap();
        assert_eq!(di_nuovo.contenitore, aperto.contenitore);
        assert_eq!(regia.aperti_di("acme").await, 1);

        regia.chiudi(&aperto.riferimento).await.unwrap();
        assert_eq!(regia.aperti_di("acme").await, 0);
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// Un container tolto mentre il gateway lo crede aperto (15-10-2026, il
    /// guasto visto su sws.soligo.net): `verifica_vivo` se ne accorge, lo
    /// dimentica, e la riapertura ne crea uno nuovo. `#[ignore]` come quella
    /// sopra: `cargo test -p hmi-web --lib -- --ignored container_sparito --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn un_container_sparito_si_dimentica_e_si_riapre() {
        let Some(podman) = Podman::predefinito() else {
            return;
        };
        if !podman.raggiungibile().await {
            return;
        }
        let immagine = std::env::var("HMI_IMMAGINE_PROVA")
            .unwrap_or_else(|_| "localhost/sws-runtime:2.13.0-rc.3-amd64".into());
        let temp = std::env::temp_dir().join(format!("sws-regia-sparito-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        let dentro = temp.join("acme").join("impianto");
        std::fs::create_dir_all(&dentro).unwrap();
        std::fs::write(
            dentro.join("project.yaml"),
            "version: 1\nmeta:\n  name: impianto\n",
        )
        .unwrap();
        let regia = Regia::nuova(
            podman,
            immagine,
            &temp,
            ComeRaggiungere::PortaPubblicata,
            "segretolungoabbastanza0123",
            "test-container-key",
        );

        let primo = regia
            .apri("acme", "impianto", "acme", None, async { None })
            .await
            .unwrap();
        assert!(
            regia.verifica_vivo(&primo.riferimento).await,
            "appena aperto è vivo"
        );

        // Qualcuno lo toglie da fuori (Portainer, un `podman rm`, un OOM).
        regia.podman.ferma(&primo.contenitore, 1).await.unwrap();
        regia.podman.rimuovi(&primo.contenitore).await.unwrap();

        assert!(!regia.verifica_vivo(&primo.riferimento).await, "sparito");
        assert_eq!(regia.aperti_di("acme").await, 0, "dimenticato");

        let secondo = regia
            .apri("acme", "impianto", "acme", None, async { None })
            .await
            .unwrap();
        let mut risponde = false;
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if reqwest::get(format!("{}/health", secondo.indirizzo))
                .await
                .is_ok_and(|r| r.status().is_success())
            {
                risponde = true;
                break;
            }
        }
        assert!(
            risponde,
            "riaperto ma non risponde su {}",
            secondo.indirizzo
        );
        regia.chiudi(&secondo.riferimento).await.unwrap();
        let _ = std::fs::remove_dir_all(&temp);
    }

    /// Zero collegati ma timer mai avviato: non scade. E il caso di un
    /// container appena creato, prima che qualcuno si colleghi — spegnerlo
    /// subito vorrebbe dire non riuscire mai ad aprire un progetto.
    #[test]
    fn appena_creato_non_si_spegne() {
        assert!(!aperto(0, None).scaduto(Duration::from_secs(60)));
    }
}
