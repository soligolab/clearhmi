//! Aggiornamento del runtime (piano `docs/archive/2026-09-27-aggiornamento-runtime-e-bus-utente.md`, Fase 1).
//!
//! Il runtime sa **che versione è** (compilata dentro) e, dalla variabile
//! `HMI_IMAGE` che l'installer scrive nel quadlet, **che immagine esegue**. Il
//! tag dell'immagine è il **canale**: `latest-<arch>` è lo stabile, `rc-<arch>`
//! la prova. Il registry elenca i tag senza credenziali, quindi il runtime può
//! dire se nel suo canale c'è una versione più nuova.
//!
//! Aggiornare non lo fa lui: un container non può riavviare se stesso. Avvia
//! `podman-auto-update.service` attraverso il **bus utente** di systemd (montato
//! nel container, provato sul TC620 il 27-09-2026); podman scarica l'immagine
//! nuova dietro lo stesso tag, riavvia il servizio e — con `Notify=healthy` nel
//! quadlet — torna alla precedente se la nuova non diventa *healthy*.

use serde::Serialize;
use std::cmp::Ordering;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

/// The version of this runtime: read at start-up from `HMI_VERSION`
/// (`hmi_core::project::runtime_version`), no longer compiled in (22-11-2026).
pub fn version() -> &'static str {
    hmi_core::project::runtime_version()
}

/// Da dove viene l'immagine che gira, e quindi come si aggiorna.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Canale {
    /// `latest-<arch>`: le release.
    Stabile,
    /// `rc-<arch>`: le release e le immagini di prova `-rc`.
    Prova,
    /// `dev-<arch>` (22-11-2026): everything, the `-dev` builds of the next
    /// release included. For the test panels and the development portal.
    Sviluppo,
    /// Un tag di versione preciso (`2.11.0-arm64`): non segue niente.
    Fissata,
    /// `localhost/…`: installata da archivio, si aggiorna dall'IDE con un archivio.
    Archivio,
    /// `HMI_IMAGE` assente: un PC di sviluppo, un'installazione nativa, un quadlet vecchio.
    Sconosciuto,
}

/// Il riferimento a un'immagine, scomposto: `ghcr.io/soligolab/sws-runtime:latest-arm64`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Riferimento {
    pub host: String,
    pub repo: String,
    pub tag: String,
}

pub fn scomponi(rif: &str) -> Option<Riferimento> {
    let (nome, tag) = rif.rsplit_once(':')?;
    if tag.contains('/') {
        return None; // era la porta di un host, non un tag
    }
    let (host, repo) = nome.split_once('/')?;
    Some(Riferimento {
        host: host.into(),
        repo: repo.into(),
        tag: tag.into(),
    })
}

/// Canale e architettura (il suffisso dei tag: `arm64`, `amd64`, `arm64-generic`).
pub fn canale(rif: Option<&str>) -> (Canale, Option<String>) {
    let Some(r) = rif.and_then(scomponi) else {
        return (Canale::Sconosciuto, None);
    };
    if r.host == "localhost" {
        return (Canale::Archivio, None);
    }
    if let Some(arch) = r.tag.strip_prefix("latest-") {
        return (Canale::Stabile, Some(arch.into()));
    }
    if let Some(arch) = r.tag.strip_prefix("rc-") {
        return (Canale::Prova, Some(arch.into()));
    }
    if let Some(arch) = r.tag.strip_prefix("dev-") {
        return (Canale::Sviluppo, Some(arch.into()));
    }
    (Canale::Fissata, None)
}

/// `X.Y.Z` con una pre-release facoltativa (`-rc.N`, `-dev.N`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versione {
    pub numeri: (u64, u64, u64),
    /// `None` per una release; `Some(("rc", 2))` per `-rc.2`.
    pub pre: Option<(String, u64)>,
}

impl Versione {
    pub fn leggi(s: &str) -> Option<Self> {
        let (base, pre) = match s.split_once('-') {
            Some((b, p)) => (b, Some(p)),
            None => (s, None),
        };
        let mut n = base.split('.').map(|x| x.parse::<u64>().ok());
        let numeri = (n.next()??, n.next()??, n.next()??);
        if n.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => None,
            Some(p) => {
                let (nome, num) = p.split_once('.')?;
                if !nome.chars().all(|c| c.is_ascii_lowercase()) {
                    return None;
                }
                Some((nome.to_string(), num.parse().ok()?))
            }
        };
        Some(Versione { numeri, pre })
    }
}

impl Ord for Versione {
    /// Semver: a parità di numeri una release viene **dopo** ogni sua
    /// pre-release, e `dev` < `rc` (quindi `2.12.0-dev.5` < `2.12.0-rc.1`).
    fn cmp(&self, o: &Self) -> Ordering {
        self.numeri
            .cmp(&o.numeri)
            .then_with(|| match (&self.pre, &o.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}
impl PartialOrd for Versione {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// What a channel admits: the stable one only releases, the test one releases
/// and `-rc`, the development one also `-dev`.
fn ammette(canale: &Canale, v: &Versione) -> bool {
    match (&v.pre, canale) {
        (None, Canale::Stabile | Canale::Prova | Canale::Sviluppo) => true,
        (Some((p, _)), Canale::Prova) => p == "rc",
        (Some((p, _)), Canale::Sviluppo) => p == "rc" || p == "dev",
        _ => false,
    }
}

/// La versione più alta, fra i tag del registry, che il canale ammette per
/// quell'architettura: lo stabile solo release, la prova release e `-rc`.
pub fn migliore_nel_canale(tags: &[String], canale: &Canale, arch: &str) -> Option<Versione> {
    let suffisso = format!("-{arch}");
    tags.iter()
        .filter_map(|t| t.strip_suffix(&suffisso))
        .filter_map(Versione::leggi)
        // La vecchia numerazione a calendario (`2026.7.0`, fino a luglio 2026)
        // è ancora nel registry e in semver batterebbe ogni `2.x`: il TC620, il
        // 28-09, dava «disponibile: 2026.7.0» a una 2.12.0-rc.1.
        .filter(|v| v.numeri.0 < 1000)
        .filter(|v| ammette(canale, v))
        .max()
}

/// Le versioni del canale **più nuove di quella installata**, dalla più
/// vecchia alla più nuova.
///
/// Saltando da una 2.12.0 a una 2.12.3 le novità — e soprattutto gli avvisi di
/// compatibilità — delle due versioni in mezzo sono quelle che nessuno
/// leggerebbe mai, ed è esattamente il caso in cui servono (decisione 42).
pub fn versioni_dopo(
    tags: &[String],
    canale: &Canale,
    arch: &str,
    questa: Option<&Versione>,
) -> Vec<Versione> {
    let suffisso = format!("-{arch}");
    let mut v: Vec<Versione> = tags
        .iter()
        .filter_map(|t| t.strip_suffix(&suffisso))
        .filter_map(Versione::leggi)
        .filter(|v| v.numeri.0 < 1000)
        .filter(|v| ammette(canale, v))
        .filter(|v| questa.map(|q| v > q).unwrap_or(true))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// What the head of a channel is for the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Not higher than the version that runs.
    Nothing,
    /// Higher, and not above the cap: «available».
    Available,
    /// Higher, but above the version cap of the platform (26-11-2026). Not
    /// offered: `podman auto-update` installs the head of the channel, never
    /// a lower version, so nothing of this channel can be installed.
    AboveCap,
}

/// The offer of the channel head `best` to a panel that runs `running`.
pub fn offer(best: &Versione, running: Option<&Versione>, cap: Option<&Versione>) -> Offer {
    if running.is_some_and(|r| best <= r) {
        Offer::Nothing
    } else if crate::update_cap::allows(cap, best) {
        Offer::Available
    } else {
        Offer::AboveCap
    }
}

/// Lo stato per l'IDE.
#[derive(Debug, Clone, Serialize)]
pub struct StatoAggiornamento {
    pub versione: String,
    pub immagine: Option<String>,
    pub canale: Canale,
    /// La versione più nuova del canale, se è più nuova di questa.
    pub disponibile: Option<String>,
    /// Perché `disponibile` non si è potuto sapere (registry irraggiungibile…).
    pub errore: Option<String>,
    /// Cosa cambia, letto dalle etichette delle versioni da attraversare:
    /// una voce per versione, dalla più vecchia alla più nuova.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub novita: Vec<NovitaVersione>,
    /// L'ultimo aggiornamento concluso, riuscito o no (Fase 3): pannello e IDE
    /// lo mostrano finché qualcuno non lo chiude.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evento: Option<crate::aggiornamento_esito::Evento>,
    /// Le Novità della versione che gira, per «Aggiornato alla Y: cosa cambia».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub novita_installata: Option<NovitaVersione>,
    /// Un aggiornamento chiesto e non ancora concluso: l'esito «riuscito»
    /// arriva dopo un paio di minuti di vita della versione nuova, e chi
    /// mostra l'esito deve sapere che vale la pena richiedere.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub in_corso: bool,
    /// La versione che chi sta davanti al pannello ha scelto di ignorare
    /// (`POST /api/update/ignora`): l'avviso di quella versione non si ripropone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub versione_ignorata: Option<String>,
    /// The channel chosen from the IDE that waits for a version higher than
    /// the one that runs (`update_channel.rs`, 25-11-2026). When it is set,
    /// `disponibile` and `novita` are those of this channel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canale_scelto: Option<Canale>,
    /// This runtime knows `POST /api/update/channel` (25-11-2026): the IDE
    /// shows the channel choice only to panels that answer it.
    pub cambio_canale: bool,
    /// The version cap of the platform (`update_cap.rs`, 26-11-2026): the
    /// panel does not go above it. `disponibile` never does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cap: Option<String>,
    /// The channel has a higher version, but it is above the cap: it is not
    /// offered, and the IDE says why.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub above_cap: Option<String>,
}

/// Le novità di una versione, come viaggiano dentro la sua immagine.
#[derive(Debug, Clone, Serialize)]
pub struct NovitaVersione {
    pub versione: String,
    /// Le Novità di quella versione, in italiano (NOVITA.yaml; per le immagini
    /// costruite prima del 28-09-2026, la sezione del CHANGELOG).
    pub testo: String,
    /// I soli avvisi di compatibilità, che la finestra mette in cima.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub compatibilita: String,
    /// Le stesse in inglese (decisione 57): chi mostra sceglie la lingua
    /// dell'interfaccia, e se manca ripiega sull'italiano.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub testo_en: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub compatibilita_en: String,
}

/// A label of an image, by its name without the family: `novita.it`, `quadlet`.
///
/// The family is `net.soligo.hmi.*` since 2.29.0 (the rename, plan
/// `docs/plans/2026-12-20-rinomina-clearhmi.md`). The images published before
/// carry `net.soligo.sws.*`. Until 2.30 the long texts stay under the old name
/// only, because a panel on 2.28 reads only that one. Step B5 removes the fallback.
pub fn label<'a>(
    labels: &'a std::collections::HashMap<String, String>,
    name: &str,
) -> Option<&'a str> {
    ["net.soligo.hmi", "net.soligo.sws"]
        .iter()
        .find_map(|family| labels.get(&format!("{family}.{name}")))
        .map(String::as_str)
}

/// Le Novità dalle etichette di un'immagine. Prima le brevi di NOVITA.yaml
/// (`novita.{it,en}`, dal 28-09-2026), poi il ripiego sulla sezione di
/// CHANGELOG delle immagini di quel giorno (rc.3-rc.8). `None` se l'immagine
/// non porta niente.
pub fn novita_da_etichette(
    versione: &str,
    e: &std::collections::HashMap<String, String>,
) -> Option<NovitaVersione> {
    let leggi = |k: &str| label(e, k).unwrap_or_default().to_string();
    let (testo, compatibilita) = if label(e, "novita.it").is_some() {
        (leggi("novita.it"), leggi("compat.it"))
    } else {
        (leggi("changelog"), leggi("compat"))
    };
    let n = NovitaVersione {
        versione: versione.to_string(),
        testo,
        compatibilita,
        testo_en: leggi("novita.en"),
        compatibilita_en: leggi("compat.en"),
    };
    (!n.testo.is_empty() || !n.compatibilita.is_empty()).then_some(n)
}

/// Le rc portano tutte le Novità della release a cui arrivano (decisione 56):
/// saltando dalla rc.8 alla rc.11 lo stesso testo arriverebbe tre volte. Resta
/// una volta sola, sotto la versione più nuova che lo porta.
///
/// The block of a release only grows from one rc to the next, so the newest
/// version of the same release carries everything the older ones said: they
/// collapse into it even when the text changed. On 22-11-2026 the TC620,
/// updated from rc.23 to rc.28, showed the same seven compatibility warnings
/// five times, once per rc, because each rc had added a line to the notes.
pub fn senza_ripetizioni(voci: Vec<NovitaVersione>) -> Vec<NovitaVersione> {
    let mut fuori: Vec<NovitaVersione> = Vec::new();
    for n in voci {
        match fuori.last_mut() {
            Some(prec)
                if (prec.testo == n.testo && prec.compatibilita == n.compatibilita)
                    || same_release(&prec.versione, &n.versione) =>
            {
                *prec = n
            }
            _ => fuori.push(n),
        }
    }
    fuori
}

/// `2.26.0-rc.24` and `2.26.0-rc.28` (or `2.26.0`) belong to the same release.
fn same_release(a: &str, b: &str) -> bool {
    let base = |v: &str| v.split('-').next().unwrap_or(v).to_string();
    base(a) == base(b)
}

pub(crate) fn formatta(v: &Versione) -> String {
    let (a, b, c) = v.numeri;
    match &v.pre {
        None => format!("{a}.{b}.{c}"),
        Some((p, n)) => format!("{a}.{b}.{c}-{p}.{n}"),
    }
}

/// Una GET al registry (API v2), prendendo un token anonimo se il registry lo
/// chiede — come fa ghcr.io per le immagini pubbliche.
///
/// Sta in una funzione sua perché i chiamanti sono due — l'elenco dei tag e le
/// etichette di un'immagine — e la danza del 401 è la parte che si sbaglia:
/// scritta due volte, la seconda copia non riceve le correzioni della prima.
async fn get_registry(
    r: &Riferimento,
    percorso: &str,
    accept: Option<&str>,
) -> Result<reqwest::Response, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("https://{}/v2/{}/{}", r.host, r.repo, percorso);
    let con_accept = |b: reqwest::RequestBuilder| match accept {
        Some(a) => b.header(reqwest::header::ACCEPT, a),
        None => b,
    };
    let risposta = con_accept(client.get(&url))
        .send()
        .await
        .map_err(|e| format!("registry non raggiungibile: {e}"))?;
    if risposta.status() != reqwest::StatusCode::UNAUTHORIZED {
        return Ok(risposta);
    }
    let sfida = risposta
        .headers()
        .get("www-authenticate")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let campo = |k: &str| {
        sfida
            .split([',', ' '])
            .find_map(|p| p.strip_prefix(&format!("{k}=")))
            .map(|v| v.trim_matches('"').to_string())
    };
    let realm = campo("realm").ok_or("il registry chiede un token ma non dice dove")?;
    let mut q = vec![("scope", format!("repository:{}:pull", r.repo))];
    if let Some(s) = campo("service") {
        q.push(("service", s));
    }
    let token: serde_json::Value = client
        .get(&realm)
        .query(&q)
        .send()
        .await
        .map_err(|e| format!("token del registry: {e}"))?
        .json()
        .await
        .map_err(|e| format!("token del registry: {e}"))?;
    let token = token["token"]
        .as_str()
        .or(token["access_token"].as_str())
        .unwrap_or_default()
        .to_string();
    con_accept(client.get(&url))
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| format!("registry non raggiungibile: {e}"))
}

/// Elenca i tag dal registry, **tutte le pagine** (22-11-2026): ghcr ne dà al
/// più `n` per risposta e indica la pagina dopo nell'intestazione `Link`. Erano
/// 376 il 22-11-2026, e con le build dev arrivano presto oltre i 1000: senza
/// pagine, le versioni più nuove potevano restare fuori dalla lista.
pub(crate) async fn tag_del_registry(r: &Riferimento) -> Result<Vec<String>, String> {
    let mut tutti = Vec::new();
    let mut percorso = "tags/list?n=1000".to_string();
    // A ceiling, so a registry that keeps answering with the same link cannot
    // keep the update check busy forever.
    for _ in 0..20 {
        let risposta = get_registry(r, &percorso, None).await?;
        if !risposta.status().is_success() {
            return Err(format!("il registry ha risposto {}", risposta.status()));
        }
        let dopo = risposta
            .headers()
            .get(reqwest::header::LINK)
            .and_then(|v| v.to_str().ok())
            .and_then(|l| pagina_dopo(l, &r.repo));
        let corpo: serde_json::Value = risposta.json().await.map_err(|e| e.to_string())?;
        if let Some(a) = corpo["tags"].as_array() {
            tutti.extend(a.iter().filter_map(|t| t.as_str().map(String::from)));
        }
        match dopo {
            Some(p) => percorso = p,
            None => break,
        }
    }
    Ok(tutti)
}

/// The next page from a `Link` header (`</v2/<repo>/tags/list?last=x&n=1000>;
/// rel="next"`), as the path after `/v2/<repo>/` that `get_registry` wants.
fn pagina_dopo(link: &str, repo: &str) -> Option<String> {
    if !link.contains("rel=\"next\"") {
        return None;
    }
    let url = link.split('<').nth(1)?.split('>').next()?;
    let prefisso = format!("/v2/{repo}/");
    let i = url.find(&prefisso)?;
    Some(url[i + prefisso.len()..].to_string())
}

/// I tipi di manifest che ghcr può rispondere. Senza questo `Accept` il
/// registry manda la v1 deprecata, che non ha il config blob dove vivono le
/// etichette.
const ACCETTA_MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json,\
application/vnd.docker.distribution.manifest.v2+json,\
application/vnd.oci.image.index.v1+json,\
application/vnd.docker.distribution.manifest.list.v2+json";

/// Le etichette OCI di un'immagine del registry, **senza scaricarla**.
///
/// Le etichette non stanno nel manifest ma nel *config blob*, che il manifest
/// nomina: due richieste e pochi KB, contro le centinaia di MB di un pull.
/// È così che il runtime legge le novità di una versione prima di installarla
/// (decisione 42, 28-09-2026).
pub(crate) async fn etichette(
    r: &Riferimento,
    tag: &str,
) -> Result<std::collections::HashMap<String, String>, String> {
    let risposta = get_registry(r, &format!("manifests/{tag}"), Some(ACCETTA_MANIFEST)).await?;
    if !risposta.status().is_success() {
        return Err(format!(
            "manifest {tag}: il registry ha risposto {}",
            risposta.status()
        ));
    }
    let manifest: serde_json::Value = risposta.json().await.map_err(|e| e.to_string())?;
    let digest = manifest["config"]["digest"]
        .as_str()
        .ok_or("il manifest non nomina un config blob")?
        .to_string();
    let blob = get_registry(r, &format!("blobs/{digest}"), None).await?;
    if !blob.status().is_success() {
        return Err(format!(
            "config blob: il registry ha risposto {}",
            blob.status()
        ));
    }
    let config: serde_json::Value = blob.json().await.map_err(|e| e.to_string())?;
    let mappa = config["config"]["Labels"]
        .as_object()
        .or_else(|| config["config"]["labels"].as_object())
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();
    Ok(mappa)
}

pub async fn stato() -> StatoAggiornamento {
    let immagine = std::env::var("HMI_IMAGE").ok().filter(|s| !s.is_empty());
    let (canale, arch) = canale(immagine.as_deref());
    let mut st = StatoAggiornamento {
        versione: version().to_string(),
        immagine: immagine.clone(),
        canale: canale.clone(),
        disponibile: None,
        errore: None,
        novita: Vec::new(),
        evento: None,
        novita_installata: None,
        in_corso: false,
        versione_ignorata: None,
        canale_scelto: None,
        cambio_canale: true,
        cap: None,
        above_cap: None,
    };
    let cap = crate::update_cap::current().await;
    st.cap = cap.as_ref().map(formatta);
    // A channel chosen from the IDE that waits (25-11-2026): what is available
    // is read on that channel, also for a fixed or archive image.
    if let (Some(dir), Some(img)) = (crate::istantanea_dati::config_dir(), immagine.as_deref()) {
        if let Some(chosen) = crate::update_channel::waiting(&dir, &canale).await {
            st.canale_scelto = Some(chosen.clone());
            // `disponibile` is what the switch would install: the version
            // behind the channel's moving tag, only if it is higher.
            match crate::update_channel::decide_now(img, &canale, &chosen, cap.as_ref()).await {
                Ok((_, crate::update_channel::Decision::Wait, Some(top)))
                    if !crate::update_cap::allows(cap.as_ref(), &top) =>
                {
                    st.above_cap = Some(formatta(&top));
                }
                Ok((r, crate::update_channel::Decision::SwitchNow, Some(top))) => {
                    st.disponibile = Some(formatta(&top));
                    if let (Ok(tags), Some((_, arch))) = (
                        tag_del_registry(&r).await,
                        crate::update_channel::target(img, &chosen),
                    ) {
                        let questa = Versione::leggi(version());
                        st.novita =
                            novita_da_attraversare(&r, &tags, &chosen, &arch, questa.as_ref())
                                .await;
                    }
                }
                Ok(_) => {}
                Err(e) => st.errore = Some(e),
            }
            return st;
        }
    }
    let (Some(arch), Some(r)) = (arch, immagine.as_deref().and_then(scomponi)) else {
        return st;
    };
    match tag_del_registry(&r).await {
        Ok(tags) => {
            let questa = Versione::leggi(version());
            if let Some(m) = migliore_nel_canale(&tags, &canale, &arch) {
                let offer = offer(&m, questa.as_ref(), cap.as_ref());
                if offer == Offer::AboveCap {
                    st.above_cap = Some(formatta(&m));
                }
                if offer == Offer::Available {
                    st.disponibile = Some(formatta(&m));
                    st.novita =
                        novita_da_attraversare(&r, &tags, &canale, &arch, questa.as_ref()).await;
                }
            }
        }
        Err(e) => st.errore = Some(e),
    }
    st
}

/// Lo stato con l'esito dell'ultimo aggiornamento (Fase 3) e, se c'è un esito
/// da mostrare, le Novità della versione che gira. Le Novità si leggono dal
/// registry solo in quel caso: sono due richieste in più.
pub async fn stato_con_esito(config_dir: &std::path::Path) -> StatoAggiornamento {
    let mut st = stato().await;
    let p = crate::aggiornamento_finestra::carica(config_dir).await;
    st.evento = p
        .evento
        .filter(|e| riguarda_questa_versione(e, version()))
        .filter(|e| !esito_gia_visto(e, p.esito_visto));
    st.in_corso = p.in_corso.is_some() || in_preparazione();
    st.versione_ignorata = p.versione_ignorata.clone();
    if st.evento.is_some() {
        st.novita_installata = novita_di_questa().await;
    }
    st
}

/// L'esito è già stato chiuso sullo schermo del pannello? Pura. Un esito nuovo ha un
/// `id` nuovo, quindi si mostra di nuovo anche dopo aver chiuso il precedente.
pub(crate) fn esito_gia_visto(e: &crate::aggiornamento_esito::Evento, visto: Option<i64>) -> bool {
    visto == Some(e.id)
}

/// Segna l'esito `id` come visto (rotta `POST /api/update/esito/:id/visto`).
pub async fn segna_esito_visto(config_dir: &std::path::Path, id: i64) -> std::io::Result<()> {
    let mut p = crate::aggiornamento_finestra::carica(config_dir).await;
    if p.esito_visto != Some(id) {
        p.esito_visto = Some(id);
        crate::aggiornamento_finestra::salva(config_dir, &p).await?;
    }
    Ok(())
}

/// Ricorda la versione ignorata dallo schermo (rotta `POST /api/update/ignora`).
pub async fn ignora_versione(
    config_dir: &std::path::Path,
    versione: Option<String>,
) -> std::io::Result<()> {
    let mut p = crate::aggiornamento_finestra::carica(config_dir).await;
    if p.versione_ignorata != versione {
        p.versione_ignorata = versione;
        crate::aggiornamento_finestra::salva(config_dir, &p).await?;
    }
    Ok(())
}

/// Un esito parla della versione che gira **adesso**: se ne gira un'altra, è
/// storia vecchia e non va più mostrato.
///
/// # Perché (30-09-2026)
///
/// Il maintainer aggiorna il pannello dalla rc.12 alla rc.13 e legge sullo
/// schermo «aggiornato dalla rc.11 alla rc.12»: era l'esito del giorno prima,
/// che non aveva chiuso. «Chiuso una volta non ricompare» (decisione 54) dice
/// cosa fare quando qualcuno lo chiude, e nessuno aveva detto cosa fare quando
/// **arriva una versione nuova** — così restava lì a raccontare un
/// aggiornamento che non era più l'ultimo, contraddicendo il pannello sotto.
///
/// Le due condizioni non sono la stessa: dopo un aggiornamento **riuscito**
/// gira la versione di arrivo, dopo uno **non riuscito** gira quella di
/// partenza, perché podman è tornato indietro. Confrontare sempre con `a`
/// butterebbe via ogni «non riuscito» appena scritto — che è l'esito che più
/// conta far vedere.
pub(crate) fn riguarda_questa_versione(
    e: &crate::aggiornamento_esito::Evento,
    versione_adesso: &str,
) -> bool {
    use crate::aggiornamento_esito::Esito;
    match e.esito {
        Esito::Riuscito => e.a.as_deref() == Some(versione_adesso),
        Esito::NonRiuscito => e.da == versione_adesso,
    }
}

async fn novita_di_questa() -> Option<NovitaVersione> {
    let immagine = std::env::var("HMI_IMAGE").ok()?;
    let (_, arch) = canale(Some(&immagine));
    let r = scomponi(&immagine)?;
    let e = etichette(&r, &format!("{}-{}", version(), arch?))
        .await
        .ok()?;
    novita_da_etichette(version(), &e)
}

/// Il massimo di versioni di cui si leggono le etichette in un colpo.
///
/// Ognuna costa due richieste al registry. Un dispositivo rimasto indietro di
/// venti versioni non deve far aspettare mezzo minuto chi apre la scheda: si
/// leggono le più recenti, che sono quelle che descrivono dove si arriva.
const TETTO_NOVITA: usize = 5;

/// Le novità delle versioni da attraversare, dalla più vecchia alla più nuova.
///
/// Un errore su una singola versione non è un errore dell'aggiornamento: si
/// salta quella voce. Meglio mostrare tre novità su quattro che una finestra
/// rossa al posto di tutto.
async fn novita_da_attraversare(
    r: &Riferimento,
    tags: &[String],
    canale: &Canale,
    arch: &str,
    questa: Option<&Versione>,
) -> Vec<NovitaVersione> {
    let mut da_leggere = versioni_dopo(tags, canale, arch, questa);
    if da_leggere.len() > TETTO_NOVITA {
        da_leggere = da_leggere.split_off(da_leggere.len() - TETTO_NOVITA);
    }
    let mut fuori = Vec::new();
    // La versione di quadlet più alta fra quelle in arrivo (02-10-2026).
    let mut quadlet_nuovo: Option<(String, u32)> = None;
    for v in da_leggere {
        let nome = formatta(&v);
        let Ok(e) = etichette(r, &format!("{nome}-{arch}")).await else {
            continue;
        };
        if let Some(q) = label(&e, "quadlet").and_then(|q| q.trim().parse::<u32>().ok()) {
            if quadlet_nuovo.as_ref().is_none_or(|(_, n)| q >= *n) {
                quadlet_nuovo = Some((nome.clone(), q));
            }
        }
        // Un'immagine costruita prima della decisione 42 non porta niente: si salta.
        if let Some(n) = novita_da_etichette(&nome, &e) {
            fuori.push(n);
        }
    }
    let mut fuori = senza_ripetizioni(fuori);
    // Se la versione nuova vuole un quadlet più recente di quello di adesso, lo
    // si dice fra gli avvisi di compatibilità, una volta, sotto quella versione:
    // la doppia conferma lo mostra prima di aggiornare.
    if let Some((nome, q)) = quadlet_nuovo {
        if let Some((it, en)) = nota_quadlet(crate::quadlet::versione_attesa().await, q) {
            match fuori.iter_mut().find(|n| n.versione == nome) {
                Some(n) => {
                    aggiungi_riga(&mut n.compatibilita, it);
                    aggiungi_riga(&mut n.compatibilita_en, en);
                }
                None => fuori.push(NovitaVersione {
                    versione: nome,
                    testo: String::new(),
                    compatibilita: format!("- {it}"),
                    testo_en: String::new(),
                    compatibilita_en: format!("- {en}"),
                }),
            }
        }
    }
    fuori
}

fn aggiungi_riga(testo: &mut String, riga: &str) {
    if !testo.is_empty() && !testo.ends_with('\n') {
        testo.push('\n');
    }
    testo.push_str("- ");
    testo.push_str(riga);
}

/// La riga di compatibilità quando la versione in arrivo porta quadlet più
/// recenti di quelli che questa immagine si aspetta. Senza un numero attuale
/// (fuori da un container) non si dice niente.
pub fn nota_quadlet(
    attesa_adesso: Option<u32>,
    nuova: u32,
) -> Option<(&'static str, &'static str)> {
    (attesa_adesso? < nuova).then_some((
        "Dopo l'aggiornamento la configurazione del servizio va aggiornata: Device → \
         Connessione → «Configurazione del servizio» → Aggiorna (il pannello si riavvia una seconda volta).",
        "After the update the service configuration must be updated: Instance → Device → Connection → \
         «Service configuration» → Update (the panel restarts a second time).",
    ))
}

/// Prima l'istantanea dei dati, poi «in corso», poi l'aggiornamento
/// (03-10-2026). L'unico passaggio da cui partono finestra, pilota automatico e
/// «Aggiorna ora»: se l'istantanea non si può prendere (spazio), l'aggiornamento
/// non parte — senza, «Torna alla versione precedente» riporterebbe l'immagine
/// ma non i dati, e una versione che ha cambiato il formato dei dati lascerebbe
/// quella vecchia senza poterli leggere.
pub async fn prepara_e_avvia(
    config_dir: &std::path::Path,
    da: &str,
    a: Option<String>,
) -> Result<(), String> {
    let _preparazione = prenota(config_dir).await?;
    crate::istantanea_dati::prendi(da).await?;
    crate::aggiornamento_esito::segna_in_corso(config_dir, da, a).await;
    avvia_scelto().await
}

/// L'aggiornamento chiesto in questo processo e non ancora consegnato a
/// systemd (10-11-2026). Fra «Aggiorna ora» e `in_corso` c'è l'istantanea dei
/// dati, che con uno storico grande dura minuti: senza questo segnale lo stato
/// diceva «disponibile» e un secondo «Aggiorna ora» partiva in parallelo al primo.
static PREPARAZIONE: AtomicBool = AtomicBool::new(false);

/// Il messaggio di chi arriva secondo.
pub const GIA_IN_CORSO: &str =
    "Un aggiornamento è già in corso sul pannello: l'esito arriva fra qualche minuto.";

/// Tiene acceso [`PREPARAZIONE`]; si spegne quando esce di scena, anche per un errore.
pub struct Preparazione(());

impl Drop for Preparazione {
    fn drop(&mut self) {
        PREPARAZIONE.store(false, AtomicOrdering::SeqCst);
    }
}

pub fn in_preparazione() -> bool {
    PREPARAZIONE.load(AtomicOrdering::SeqCst)
}

/// Il posto per un aggiornamento, o [`GIA_IN_CORSO`] se uno è già in
/// preparazione qui o già consegnato a systemd (`in_corso`, che scade da sé).
pub async fn prenota(config_dir: &std::path::Path) -> Result<Preparazione, String> {
    if crate::aggiornamento_finestra::carica(config_dir)
        .await
        .in_corso
        .is_some()
    {
        return Err(GIA_IN_CORSO.to_string());
    }
    PREPARAZIONE
        .compare_exchange(false, true, AtomicOrdering::SeqCst, AtomicOrdering::SeqCst)
        .map(|_| Preparazione(()))
        .map_err(|_| GIA_IN_CORSO.to_string())
}

/// Copia dei dati, `in_corso` e avvio in un task che non dipende da chi l'ha
/// chiesto (11-11-2026). Dentro la richiesta HTTP, chiudere il progetto
/// nell'IDE durante la copia interrompeva tutto appena finita: niente
/// `in_corso`, niente avvio, il posto liberato, e l'IDE che riproponeva
/// «disponibile». Il ricevitore dà l'esito della copia a chi è rimasto ad
/// aspettarlo; se nessuno aspetta, si va avanti lo stesso.
pub fn prepara_e_avvia_staccato<P, A>(
    preparazione: Preparazione,
    config_dir: std::path::PathBuf,
    da: String,
    a: Option<String>,
    prendi: P,
    avvia: A,
) -> tokio::sync::oneshot::Receiver<Result<(), String>>
where
    P: std::future::Future<Output = Result<(), String>> + Send + 'static,
    A: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        // Il posto si libera dopo la consegna a systemd: da lì vale `in_corso`.
        let _preparazione = preparazione;
        if let Err(e) = prendi.await {
            tracing::warn!("aggiornamento non avviato: {e}");
            let _ = tx.send(Err(e));
            return;
        }
        crate::aggiornamento_esito::segna_in_corso(&config_dir, &da, a).await;
        let _ = tx.send(Ok(()));
        // Il tempo perché la risposta parta: se l'aggiornamento c'è, questo
        // processo viene fermato.
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        match avvia.await {
            Ok(()) => {
                tracing::info!("aggiornamento del runtime avviato (podman-auto-update.service)")
            }
            Err(e) => tracing::warn!("aggiornamento del runtime non avviato: {e}"),
        }
    });
    rx
}

/// The update of «Update now», the window and the autopilot (25-11-2026):
/// with a channel chosen from the IDE that waits, the switch to that channel
/// (`update_channel::start_switch`); otherwise `podman auto-update` on the
/// image's own channel. The caller must have **already answered**.
pub async fn avvia_scelto() -> Result<(), String> {
    let immagine = std::env::var("HMI_IMAGE").ok().filter(|s| !s.is_empty());
    let (canale_immagine, _) = canale(immagine.as_deref());
    if let (Some(dir), Some(img)) = (crate::istantanea_dati::config_dir(), immagine.as_deref()) {
        if let Some(chosen) = crate::update_channel::waiting(&dir, &canale_immagine).await {
            // Decided again here, when the switch really starts (review of
            // 25-11-2026): a banner days old, or a choice changed during the
            // snapshot, must never take the panel down a version. And never
            // `podman auto-update` instead: that follows the old channel.
            let cap = crate::update_cap::current().await;
            let (r, d, top) =
                crate::update_channel::decide_now(img, &canale_immagine, &chosen, cap.as_ref())
                    .await?;
            if let (Some(c), Some(t)) = (cap.as_ref(), top.as_ref()) {
                if !crate::update_cap::allows(Some(c), t) {
                    return Err(crate::update_cap::refusal(&formatta(t), c));
                }
            }
            if d != crate::update_channel::Decision::SwitchNow {
                return Err(
                    "Il canale scelto non ha una versione più alta di quella che gira: niente \
                     cambia (un pannello non scende di versione)."
                        .into(),
                );
            }
            return crate::update_channel::start_switch(
                &dir,
                &crate::update_channel::image_ref(&r),
            )
            .await;
        }
    }
    // The cap, checked again where the update really starts: the version
    // behind the image's moving tag is what `podman auto-update` installs.
    if let Some(cap) = crate::update_cap::current().await {
        let r = immagine
            .as_deref()
            .and_then(scomponi)
            .ok_or("immagine sconosciuta: con un blocco di versione non si aggiorna")?;
        let head = crate::update_channel::moving_version(&r).await?;
        if !crate::update_cap::allows(Some(&cap), &head) {
            return Err(crate::update_cap::refusal(&formatta(&head), &cap));
        }
    }
    avvia().await
}

/// Avvia `podman-auto-update.service` sul bus utente. Il chiamante deve aver
/// **già risposto**: se l'aggiornamento c'è, questo processo verrà fermato.
pub async fn avvia() -> Result<(), String> {
    let conn = zbus::Connection::session()
        .await
        .map_err(|e| format!("bus utente non raggiungibile (manca il mount nel quadlet?): {e}"))?;
    conn.call_method(
        Some("org.freedesktop.systemd1"),
        "/org/freedesktop/systemd1",
        Some("org.freedesktop.systemd1.Manager"),
        "StartUnit",
        &("podman-auto-update.service", "replace"),
    )
    .await
    .map_err(|e| format!("StartUnit: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    /// `PREPARAZIONE` è una sola per il processo: i test che la toccano non
    /// girano insieme.
    static UNO_ALLA_VOLTA: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[tokio::test]
    async fn chi_preme_e_se_ne_va_non_ferma_l_aggiornamento() {
        let _uno = UNO_ALLA_VOLTA.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let avviato = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let segno = avviato.clone();
        let rx = prepara_e_avvia_staccato(
            prenota(dir.path()).await.unwrap(),
            dir.path().to_path_buf(),
            "1.0.0".into(),
            Some("1.0.1".into()),
            async {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                Ok(())
            },
            async move {
                segno.store(true, AtomicOrdering::SeqCst);
                Ok(())
            },
        );
        // Il progetto chiuso nell'IDE: nessuno aspetta più la risposta.
        drop(rx);
        assert!(
            stato_con_esito(dir.path()).await.in_corso,
            "durante la copia è in corso"
        );
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        assert!(
            avviato.load(AtomicOrdering::SeqCst),
            "l'aggiornamento parte lo stesso"
        );
        assert!(crate::aggiornamento_finestra::carica(dir.path())
            .await
            .in_corso
            .is_some());
        assert!(!in_preparazione());
    }

    #[tokio::test]
    async fn una_copia_che_fallisce_lo_dice_e_libera_il_posto() {
        let _uno = UNO_ALLA_VOLTA.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let rx = prepara_e_avvia_staccato(
            prenota(dir.path()).await.unwrap(),
            dir.path().to_path_buf(),
            "1.0.0".into(),
            None,
            async { Err("spazio insufficiente".to_string()) },
            async { panic!("non deve partire") },
        );
        assert_eq!(rx.await.unwrap(), Err("spazio insufficiente".to_string()));
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert!(!in_preparazione());
        assert!(crate::aggiornamento_finestra::carica(dir.path())
            .await
            .in_corso
            .is_none());
    }

    #[tokio::test]
    async fn un_secondo_aggiornamento_aspetta_il_primo() {
        let _uno = UNO_ALLA_VOLTA.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let primo = prenota(dir.path()).await.expect("il primo passa");
        assert!(in_preparazione());
        assert_eq!(
            prenota(dir.path()).await.err().as_deref(),
            Some(GIA_IN_CORSO)
        );
        drop(primo);
        assert!(!in_preparazione());
        // Consegnato a systemd: vale `in_corso`, finché non scade.
        crate::aggiornamento_esito::segna_in_corso(dir.path(), "1.0.0", None).await;
        assert_eq!(
            prenota(dir.path()).await.err().as_deref(),
            Some(GIA_IN_CORSO)
        );
        assert!(stato_con_esito(dir.path()).await.in_corso);
    }

    #[test]
    fn available_never_goes_above_the_cap() {
        let v = |s: &str| Versione::leggi(s).unwrap();
        let running = v("2.27.0");
        assert_eq!(offer(&v("2.28.0"), Some(&running), None), Offer::Available);
        assert_eq!(
            offer(&v("2.28.0"), Some(&running), Some(&v("2.28.0"))),
            Offer::Available
        );
        assert_eq!(
            offer(&v("2.29.0"), Some(&running), Some(&v("2.28.0"))),
            Offer::AboveCap
        );
        assert_eq!(
            offer(&v("2.27.0"), Some(&running), Some(&v("2.26.0"))),
            Offer::Nothing,
            "a panel already above the cap: nothing, and it stays"
        );
        assert_eq!(
            offer(&v("2.29.0"), None, Some(&v("2.28.0"))),
            Offer::AboveCap
        );
    }

    #[test]
    fn la_nota_del_quadlet_solo_se_la_versione_nuova_lo_alza() {
        assert!(nota_quadlet(Some(1), 2).is_some());
        assert!(nota_quadlet(Some(2), 2).is_none());
        assert!(nota_quadlet(None, 5).is_none());
    }

    use super::*;

    fn v(s: &str) -> Versione {
        Versione::leggi(s).unwrap()
    }

    /// Le versioni da attraversare per arrivare all'ultima: servono perché gli
    /// avvisi di compatibilità di una versione **saltata** sono quelli che
    /// nessuno leggerebbe mai (decisione 42, 28-09-2026).
    #[test]
    fn le_versioni_da_attraversare_sono_quelle_in_mezzo() {
        let tags: Vec<String> = [
            "2.12.0-arm64",
            "2.12.1-arm64",
            "2.12.2-arm64",
            "2.11.0-arm64",
            "2.12.1-amd64",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let dopo = versioni_dopo(&tags, &Canale::Stabile, "arm64", Some(&v("2.12.0")));
        let nomi: Vec<String> = dopo.iter().map(formatta).collect();
        assert_eq!(
            nomi,
            vec!["2.12.1", "2.12.2"],
            "dalla più vecchia alla più nuova, e senza l'installata"
        );

        // L'architettura sbagliata non entra: `2.12.1-amd64` c'era apposta.
        assert!(!nomi.iter().any(|n| n.contains("amd")));
    }

    #[test]
    fn il_canale_stabile_non_attraversa_le_rc() {
        let tags: Vec<String> = ["2.12.1-rc.1-arm64", "2.12.1-arm64"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let stabile = versioni_dopo(&tags, &Canale::Stabile, "arm64", Some(&v("2.12.0")));
        assert_eq!(
            stabile.iter().map(formatta).collect::<Vec<_>>(),
            vec!["2.12.1"]
        );
        let prova = versioni_dopo(&tags, &Canale::Prova, "arm64", Some(&v("2.12.0")));
        assert_eq!(prova.len(), 2, "il canale di prova attraversa anche le rc");
    }

    /// La numerazione a calendario è ancora nel registry e in semver batterebbe
    /// ogni 2.x: la stessa trappola che il 28-09 dava «disponibile: 2026.7.0».
    #[test]
    fn la_numerazione_a_calendario_non_si_attraversa() {
        let tags: Vec<String> = ["2026.7.0-arm64", "2.12.1-arm64"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let dopo = versioni_dopo(&tags, &Canale::Stabile, "arm64", Some(&v("2.12.0")));
        assert_eq!(
            dopo.iter().map(formatta).collect::<Vec<_>>(),
            vec!["2.12.1"]
        );
    }

    #[test]
    fn le_versioni_si_ordinano_come_semver() {
        assert!(v("2.12.0") > v("2.12.0-rc.9"));
        assert!(
            v("2.12.0-rc.1") > v("2.12.0-dev.5"),
            "rc viene dopo dev: si riparte da rc.1"
        );
        assert!(
            v("2.12.0-rc.10") > v("2.12.0-rc.9"),
            "numerico, non alfabetico"
        );
        assert!(v("2.12.1-rc.1") > v("2.12.0"));
        assert!(
            v("2.10.0") > v("2.9.9"),
            "numerico anche nei numeri di versione"
        );
        assert_eq!(Versione::leggi("latest"), None);
        assert_eq!(Versione::leggi("2.12"), None);
        assert_eq!(Versione::leggi("a360500"), None);
    }

    #[test]
    fn il_canale_viene_dal_tag() {
        let c = |s: &str| canale(Some(s));
        assert_eq!(
            c("ghcr.io/soligolab/sws-runtime:latest-arm64"),
            (Canale::Stabile, Some("arm64".into()))
        );
        assert_eq!(
            c("ghcr.io/soligolab/sws-runtime:rc-amd64"),
            (Canale::Prova, Some("amd64".into()))
        );
        assert_eq!(
            c("ghcr.io/soligolab/sws-runtime:dev-amd64"),
            (Canale::Sviluppo, Some("amd64".into()))
        );
        assert_eq!(
            c("ghcr.io/soligolab/sws-runtime:2.11.0-arm64").0,
            Canale::Fissata
        );
        assert_eq!(
            c("localhost/sws-runtime:2.12.0-dev.5-arm64").0,
            Canale::Archivio
        );
        assert_eq!(canale(None).0, Canale::Sconosciuto);
        // Un host con la porta non va scambiato per un tag.
        assert_eq!(scomponi("registro:5000/sws-runtime"), None);
        assert_eq!(
            scomponi("registro:5000/sws-runtime:rc-arm64").unwrap().host,
            "registro:5000"
        );
    }

    #[test]
    fn la_pagina_dopo_viene_dall_intestazione_link() {
        assert_eq!(
            pagina_dopo(
                r#"</v2/soligolab/sws-runtime/tags/list?last=2.26.0-rc.9-arm64&n=1000>; rel="next""#,
                "soligolab/sws-runtime"
            ),
            Some("tags/list?last=2.26.0-rc.9-arm64&n=1000".into())
        );
        // An absolute URL works too.
        assert_eq!(
            pagina_dopo(
                r#"<https://ghcr.io/v2/soligolab/sws-runtime/tags/list?last=x&n=1000>; rel="next""#,
                "soligolab/sws-runtime"
            ),
            Some("tags/list?last=x&n=1000".into())
        );
        assert_eq!(pagina_dopo("", "soligolab/sws-runtime"), None);
        assert_eq!(
            pagina_dopo(
                r#"</v2/altro/tags/list?last=x>; rel="next""#,
                "soligolab/sws-runtime"
            ),
            None
        );
    }

    #[test]
    fn ogni_canale_prende_solo_cio_che_gli_spetta() {
        let tags: Vec<String> = [
            "2.11.0-arm64",
            "2.12.0-rc.2-arm64",
            "2.12.0-rc.2-amd64",
            "2.13.0-dev.1-arm64",
            "2.11.0-arm64-generic",
            "latest-arm64",
            "rc-arm64",
            "a360500-arm64",
            "2.12.0-rc.1-arm64",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            migliore_nel_canale(&tags, &Canale::Stabile, "arm64"),
            Some(v("2.11.0"))
        );
        // La prova vede le rc, non le vecchie dev.
        assert_eq!(
            migliore_nel_canale(&tags, &Canale::Prova, "arm64"),
            Some(v("2.12.0-rc.2"))
        );
        // The development channel (22-11-2026) sees the dev builds too.
        assert_eq!(
            migliore_nel_canale(&tags, &Canale::Sviluppo, "arm64"),
            Some(v("2.13.0-dev.1"))
        );
        assert_eq!(migliore_nel_canale(&tags, &Canale::Archivio, "arm64"), None);
        // La numerazione a calendario di luglio non è «più nuova».
        let con_calendario: Vec<String> = tags
            .iter()
            .cloned()
            .chain(["2026.7.0-arm64".to_string()])
            .collect();
        assert_eq!(
            migliore_nel_canale(&con_calendario, &Canale::Stabile, "arm64"),
            Some(v("2.11.0"))
        );
        // L'architettura conta: niente amd64 per un pannello arm64.
        assert_eq!(migliore_nel_canale(&tags, &Canale::Stabile, "amd64"), None);
    }

    /// Contro ghcr.io vero: `cargo test -p hmi-web --lib aggiornamento -- --ignored`.
    #[tokio::test]
    #[ignore = "richiede la rete"]
    async fn il_registry_pubblico_elenca_i_tag_senza_credenziali() {
        let r = scomponi("ghcr.io/soligolab/sws-runtime:latest-arm64").unwrap();
        let tags = tag_del_registry(&r).await.unwrap();
        assert!(
            tags.len() > 100,
            "con ?n=1000 non ci si ferma a 100: {}",
            tags.len()
        );
        assert!(migliore_nel_canale(&tags, &Canale::Stabile, "arm64").is_some());
    }

    #[test]
    fn le_novita_brevi_prima_e_il_changelog_come_ripiego() {
        use std::collections::HashMap;
        let e = |c: &[(&str, &str)]| {
            c.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<HashMap<_, _>>()
        };
        let nuove = novita_da_etichette(
            "2.12.0-rc.9",
            &e(&[
                ("net.soligo.sws.novita.it", "- breve"),
                ("net.soligo.sws.novita.en", "- short"),
                ("net.soligo.sws.changelog", "63 000 caratteri"),
            ]),
        )
        .unwrap();
        assert_eq!(
            (nuove.testo.as_str(), nuove.testo_en.as_str()),
            ("- breve", "- short")
        );
        // The new family wins (2.31 and later); the old one stays readable.
        let renamed = novita_da_etichette(
            "2.31.0",
            &e(&[
                ("net.soligo.hmi.novita.it", "- nuova"),
                ("net.soligo.sws.novita.it", "- vecchia"),
                ("net.soligo.sws.compat.it", "- avviso"),
            ]),
        )
        .unwrap();
        assert_eq!(
            (renamed.testo.as_str(), renamed.compatibilita.as_str()),
            ("- nuova", "- avviso")
        );
        // Un'immagine del 28-09 (rc.3-rc.8): solo la sezione del CHANGELOG.
        let vecchia = novita_da_etichette(
            "2.12.0-rc.5",
            &e(&[("net.soligo.sws.changelog", "- lungo")]),
        )
        .unwrap();
        assert_eq!(
            (vecchia.testo.as_str(), vecchia.testo_en.as_str()),
            ("- lungo", "")
        );
        assert!(novita_da_etichette("2.12.0-rc.2", &e(&[])).is_none());
    }

    #[test]
    fn le_rc_con_le_stesse_novita_si_leggono_una_volta() {
        let n = |v: &str, t: &str| NovitaVersione {
            versione: v.into(),
            testo: t.into(),
            compatibilita: String::new(),
            testo_en: String::new(),
            compatibilita_en: String::new(),
        };
        let fuori = senza_ripetizioni(vec![
            n("2.11.3", "A"),
            n("2.12.0-rc.9", "A"),
            n("2.12.0-rc.10", "B"),
            n("2.12.0", "C"),
        ]);
        let nomi: Vec<_> = fuori.iter().map(|x| x.versione.as_str()).collect();
        assert_eq!(
            nomi,
            ["2.12.0"],
            "same text, then the same release: one entry"
        );
        assert_eq!(fuori[0].testo, "C", "the newest block wins");
    }

    /// 22-11-2026, TC620 from rc.23 to rc.28: the 2.26.0 warnings five times.
    #[test]
    fn the_rcs_of_one_release_show_their_warnings_once() {
        let n = |v: &str, t: &str| NovitaVersione {
            versione: v.into(),
            testo: t.into(),
            compatibilita: "- ports 7443".into(),
            testo_en: String::new(),
            compatibilita_en: String::new(),
        };
        let fuori = senza_ripetizioni(vec![
            n("2.26.0-rc.24", "- a"),
            n("2.26.0-rc.25", "- a\n- b"),
            n("2.26.0-rc.28", "- a\n- b\n- c"),
            n("2.27.0-rc.1", "- d"),
        ]);
        let nomi: Vec<_> = fuori.iter().map(|x| x.versione.as_str()).collect();
        assert_eq!(nomi, ["2.26.0-rc.28", "2.27.0-rc.1"]);
    }
    /// Il 30-09-2026: aggiornato il pannello dalla rc.12 alla rc.13, sullo
    /// schermo restava «aggiornato dalla rc.11 alla rc.12» — l'esito del
    /// giorno prima, mai chiuso.
    #[test]
    fn un_esito_chiuso_non_si_ripropone_ma_uno_nuovo_si() {
        use crate::aggiornamento_esito::{Esito, Evento};
        let e = Evento {
            id: 7,
            da: "2.19.0".into(),
            a: Some("2.20.0".into()),
            esito: Esito::Riuscito,
        };
        assert!(!esito_gia_visto(&e, None), "mai chiuso: si mostra");
        assert!(
            esito_gia_visto(&e, Some(7)),
            "chiuso: non si ripropone a ogni avvio del kiosk"
        );
        assert!(
            !esito_gia_visto(&e, Some(6)),
            "chiuso quello di prima: questo è nuovo"
        );
    }

    #[test]
    fn un_esito_di_due_versioni_fa_non_si_mostra_piu() {
        use crate::aggiornamento_esito::{Esito, Evento};
        let vecchio = Evento {
            id: 1,
            da: "2.12.0-rc.11".into(),
            a: Some("2.12.0-rc.12".into()),
            esito: Esito::Riuscito,
        };
        assert!(
            !riguarda_questa_versione(&vecchio, "2.12.0-rc.13"),
            "un esito che parla di una versione che non gira più è storia vecchia"
        );
        assert!(
            riguarda_questa_versione(&vecchio, "2.12.0-rc.12"),
            "finché gira quella versione, l'esito è suo e va mostrato"
        );
    }

    #[test]
    fn un_non_riuscito_appena_scritto_si_mostra_eccome() {
        use crate::aggiornamento_esito::{Esito, Evento};
        // Dopo un ritorno indietro gira la versione di PARTENZA: confrontare
        // con `a` butterebbe via proprio l'esito che più conta far vedere.
        let fallito = Evento {
            id: 2,
            da: "2.12.0-rc.12".into(),
            a: Some("2.12.0-rc.13".into()),
            esito: Esito::NonRiuscito,
        };
        assert!(riguarda_questa_versione(&fallito, "2.12.0-rc.12"));
        assert!(!riguarda_questa_versione(&fallito, "2.13.0"));
    }
}
