//! Dice se una modifica al progetto è accettabile, **senza salvarla**.
//!
//! # Perché esiste
//!
//! Fino a oggi le validazioni vivevano dentro i singoli `PUT`: si scopriva che
//! qualcosa era sbagliato *salvandolo*. Per una persona che disegna a mano va
//! bene — vede il risultato e torna indietro. Per un assistente che propone una
//! modifica non va: senza un giudizio prima del salvataggio, l'unico modo di
//! sapere se ha scritto bene è scrivere sul disco e guardare il pannello.
//!
//! Questo modulo è quel giudizio. Restituisce rilievi strutturati — percorso
//! del campo, cosa non va, come si aggiusta — perché il destinatario non è un
//! umano che legge un messaggio d'errore ma un modello che deve correggersi da
//! solo. Un `anyhow` appiattito non serve a niente a nessuno dei due.
//!
//! # Le due metà
//!
//! [`unknown_fields`] guarda il JSON **grezzo**: i campi inventati. È la metà
//! che conta di più, perché serde scarta in silenzio ciò che non conosce — il
//! modello scrive `objects:` dentro una cella di griglia, la cella resta vuota,
//! e nessuno collega le due cose. Sono due difetti veri del 2026-08-31.
//!
//! [`semantic`] guarda il progetto già tipizzato: riferimenti che non
//! risolvono, tipi che non tornano, comandi che non arriveranno mai al device.
//!
//! # Cosa NON fa
//!
//! Non dice se una pagina è *bella*, né se il pannello LVGL la disegnerà come
//! il browser. La prima non è verificabile; la seconda vuole l'istantanea del
//! viewer, che è un'altra cosa (`docs/HOWTO.md` §6).

use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

use hmi_core::alarm::AlarmSeverity;
use hmi_core::project::ProjectTargetKind;
use hmi_core::{Project, SourceDef, TopicMapping};

use crate::synoptic::{SynopticObject, SynopticPage};
use crate::synoptic_schema::{
    FIELD_ENUMS, OBJECT_FIELDS, OBJECT_TYPES, PAGE_FIELDS, SYMBOL_PORTS, TAG_FIELDS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Il progetto è rotto: qualcosa non funzionerà, o sparirà nel salvataggio.
    Error,
    /// Il progetto funziona ma probabilmente non fa quel che si voleva.
    Warning,
}

/// Un rilievo. `path` è pensato per essere letto da un modello e usato per
/// tornare esattamente sul campo giusto, non per essere mostrato a un umano.
#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub severity: Severity,
    /// Percorso puntato, es. `pages[Indicatori].objects[btn_luce].write_value`.
    pub path: String,
    pub message: String,
    /// Come si aggiusta. È la parte che chiude il ciclo di autocorrezione:
    /// senza, il modello sa di aver sbagliato ma non cosa scrivere al posto.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl Finding {
    fn err(path: impl Into<String>, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Finding {
            severity: Severity::Error,
            path: path.into(),
            message: message.into(),
            hint: Some(hint.into()),
        }
    }
    fn warn(path: impl Into<String>, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Finding {
            severity: Severity::Warning,
            path: path.into(),
            message: message.into(),
            hint: Some(hint.into()),
        }
    }
}

/// I tipi di oggetto che scrivono su un tag quando l'operatore li tocca.
/// `navbutton` e `lang_button` non ci sono: cambiano pagina o lingua, non tag.
const INTERATTIVI: &[&str] = &["button", "checkbox", "radio", "slider", "setpoint"];

/// Campi stringa di un oggetto che contengono un id di tag. Elencati a mano
/// perché il mirror non li distingue da qualunque altra stringa — ma sbagliarne
/// uno costa un riferimento morto che nessuno segnala.
const CAMPI_TAG: &[&str] = &[
    "tag",
    "blink_tag",
    "visible_tag",
    "state_tag",
    "alarm_tag",
    "motion_tag",
    "pipe_flow_tag",
    "symbol_spin_tag",
    "fill_level_tag",
    "command_tag",
    "gauge_sp_tag",
    "pie_center_tag",
    "y_tag",
    "slider_pv_tag",
];

/// Un id di tag che contiene `{` è un segnaposto di faceplate (`{motore}.stato`),
/// non un riferimento: si risolve all'istanza, non qui.
fn e_segnaposto(s: &str) -> bool {
    s.contains('{')
}

/// Vero se `id` non è un problema: vuoto (campo non usato), un segnaposto di
/// faceplate, o un tag che esiste davvero. Fattorizzato per i controlli 0a
/// sotto — le collezioni, i binding e le celle di griglia ripetono lo stesso
/// giudizio di `CAMPI_TAG` sopra, un livello più in profondità.
fn tag_riferimento_valido(id: &str, tags: &HashMap<&str, &hmi_core::TagDef>) -> bool {
    id.is_empty() || e_segnaposto(id) || tags.contains_key(id)
}

/// Campi "a collezione" con riferimenti a tag: nome del campo (un array
/// JSON) → le chiavi che, dentro ogni elemento, portano un id di tag. Stesso
/// spirito di `CAMPI_TAG`, un livello più sotto: questi campi arrivano lato
/// server come `Value` generico (il frontend possiede la forma — trend, xy
/// plot, tabella, barre e torta), quindi `CAMPI_TAG` (campi stringa di primo
/// livello) non li vede: un tag inesistente in una serie non diceva niente e
/// la traccia restava piatta.
const CAMPI_TAG_COLLEZIONE: &[(&str, &[&str])] = &[
    ("trend_tags", &["tag"]),
    ("xy_series", &["tag", "y_tag"]),
    ("pipe_labels", &["tag"]),
    ("table_rows", &["tag"]),
    ("bar_series", &["tag"]),
    ("pie_slices", &["tag"]),
];

// ─────────────────────────────────────────────────────────────────────────────
// Metà 1 — i campi inventati
// ─────────────────────────────────────────────────────────────────────────────

/// Campi presenti nel JSON che nessuna struct dichiara: serde li butta via
/// senza dire niente, e la modifica sembra applicata.
///
/// `raw_pages` e `raw_project` sono il corpo della proposta **come è arrivato**,
/// prima di qualunque deserializzazione tipizzata — dopo, l'informazione non
/// esiste più.
pub fn unknown_fields(raw_project: Option<&Value>, raw_pages: &[Value]) -> Vec<Finding> {
    let mut out = Vec::new();
    let campi_pagina: HashSet<&str> = PAGE_FIELDS.iter().map(|f| f.name).collect();
    let campi_oggetto: HashSet<&str> = OBJECT_FIELDS.iter().map(|f| f.name).collect();
    let campi_tag: HashSet<&str> = TAG_FIELDS.iter().map(|f| f.name).collect();

    for page in raw_pages {
        let nome = page.get("name").and_then(Value::as_str).unwrap_or("?");
        if let Some(map) = page.as_object() {
            for k in map.keys() {
                if !campi_pagina.contains(k.as_str()) {
                    out.push(Finding::err(
                        format!("pages[{nome}].{k}"),
                        format!("il campo `{k}` non esiste su una pagina"),
                        suggerisci(k, &campi_pagina),
                    ));
                }
            }
        }
        for obj in page
            .get("objects")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let id = obj.get("id").and_then(Value::as_str).unwrap_or("?");
            let Some(map) = obj.as_object() else { continue };
            for k in map.keys() {
                if !campi_oggetto.contains(k.as_str()) {
                    out.push(Finding::err(
                        format!("pages[{nome}].objects[{id}].{k}"),
                        format!("il campo `{k}` non esiste su un oggetto sinottico"),
                        suggerisci(k, &campi_oggetto),
                    ));
                }
            }
        }
    }

    if let Some(tags) = raw_project
        .and_then(|p| p.get("tags"))
        .and_then(Value::as_array)
    {
        for t in tags {
            let id = t.get("id").and_then(Value::as_str).unwrap_or("?");
            let Some(map) = t.as_object() else { continue };
            for k in map.keys() {
                if !campi_tag.contains(k.as_str()) {
                    out.push(Finding::err(
                        format!("project.tags[{id}].{k}"),
                        format!("il campo `{k}` non esiste su una definizione di tag"),
                        suggerisci(k, &campi_tag),
                    ));
                }
            }
        }
    }
    out.extend(campi_inventati_script(raw_project));
    out
}

/// Campi di una `FunctionDef` e di un `GlobalScriptDef`, elencati a mano.
///
/// Non vengono da `synoptic_schema.rs` di proposito: quel file è **generato**
/// (`gen_synoptic_schema.py`, e `check_synoptic_schema.sh` lo confronta byte a
/// byte), quindi toccarlo a mano fa fallire una guardia. Il disaccoppiamento si
/// tiene onesto con un test che serializza le due struct e confronta le chiavi:
/// aggiungere un campo e non aggiornare queste costanti fa diventare rosso
/// `cargo test`, non silenzioso il validatore.
const CAMPI_FUNZIONE: &[&str] = &["id", "name", "description", "code", "params", "min_role"];
const CAMPI_SCRIPT_GLOBALE: &[&str] = &["id", "trigger", "code", "enabled", "description"];

/// Campi inventati dentro `functions` e `global_scripts`. Stessa logica di
/// [`unknown_fields`], tenuta separata perché lavora sul progetto e non sulle
/// pagine, e perché serve **prima** della ricomposizione (dopo, un `codice:`
/// scritto male sarebbe indistinguibile da un corpo non mandato).
fn campi_inventati_script(raw_project: Option<&Value>) -> Vec<Finding> {
    let mut out = Vec::new();
    let coppie: [(&str, &[&str]); 2] = [
        ("functions", CAMPI_FUNZIONE),
        ("global_scripts", CAMPI_SCRIPT_GLOBALE),
    ];
    for (collezione, validi) in coppie {
        let validi: HashSet<&str> = validi.iter().copied().collect();
        let Some(arr) = raw_project
            .and_then(|p| p.get(collezione))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for e in arr {
            let id = e
                .get("id")
                .and_then(Value::as_str)
                .or_else(|| e.get("name").and_then(Value::as_str))
                .unwrap_or("?");
            let Some(map) = e.as_object() else { continue };
            for k in map.keys() {
                if !validi.contains(k.as_str()) {
                    out.push(Finding::err(
                        format!("project.{collezione}[{id}].{k}"),
                        format!("il campo `{k}` non esiste qui"),
                        suggerisci(k, &validi),
                    ));
                }
            }
        }
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// Metà 1-bis — il round-trip degli script
// ─────────────────────────────────────────────────────────────────────────────

/// Rimette nel progetto proposto gli script che la proposta non porta.
///
/// # Perché esiste, e perché sta prima della deserializzazione
///
/// Due difetti opposti nascevano dallo stesso punto, e nessuno dei due era
/// raggiungibile da una regola semantica — perché una regola gira su un
/// progetto già tipizzato, e qui il progetto o non si legge o si legge male.
///
/// **Uno cancellava.** `Project.functions` ha `#[serde(default)]`: un progetto
/// proposto che *omette* `functions` diventa una lista vuota. Da lì
/// `applyAiProposal` lo mette nello store e il Salva scrive
/// `updateFunctions([])`: tutte le funzioni via dal disco, senza un avviso e
/// senza niente nel diff. È lo stesso modo di perdere dati già pagato il
/// 2026-07-28 sui tag, e per cui tag/sorgenti/allarmi non si salvano più da
/// `saveAll`.
///
/// **L'altro bloccava.** `FunctionDef.code` è obbligatorio, ma `leggi_progetto`
/// lo rimuove: un modello che rimanda le funzioni *come le ha lette* fa fallire
/// la deserializzazione con «missing field `code`» su qualunque progetto che
/// abbia almeno una funzione. Cioè: il caso normale.
///
/// La cura è una sola e sta al confine — qui, sul JSON grezzo, prima che serde
/// abbia l'occasione di decidere per conto suo. Vale per ogni client, non solo
/// per l'editor.
///
/// # Assente e vuoto non sono la stessa cosa
///
/// `functions` **mancante** significa «non ne ho parlato»: si rimette quella del
/// disco. `functions: []` **presente** significa «via tutte»: si rispetta. Sul
/// JSON grezzo i due casi si distinguono; sul `Project` tipizzato no, ed è
/// esattamente l'informazione che serve.
///
/// # I due avvisi non sono decorativi
///
/// Ricomporre apre un buco nuovo: se il modello scrive `codice:` invece di
/// `code:`, serde scarta il campo ignoto, la ricomposizione rimette il corpo
/// vecchio, e la modifica **sparisce in silenzio** — la famiglia di difetti che
/// questo modulo esiste per impedire. Gli avvisi la rendono visibile al modello
/// e alla persona che approva; `campi_inventati_script` prende il refuso.
pub fn ricomponi_script(proposta: &mut Value, disco: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    let Some(obj) = proposta.as_object_mut() else {
        return out;
    };

    // ── functions ────────────────────────────────────────────────────────────
    if !obj.contains_key("functions") {
        if !disco.functions.is_empty() {
            out.push(Finding::warn(
                "project.functions",
                format!(
                    "la proposta non conteneva `functions`: restano le {} del progetto",
                    disco.functions.len()
                ),
                "se volevi cambiarle, mandale nel progetto; se volevi cancellarle tutte, \
                 scrivi `functions: []` — omettere significa «non ne ho parlato»",
            ));
        }
        if let Ok(v) = serde_json::to_value(&disco.functions) {
            obj.insert("functions".into(), v);
        }
    } else if let Some(arr) = obj.get_mut("functions").and_then(Value::as_array_mut) {
        for e in arr.iter_mut() {
            let (id, nome) = (stringa(e, "id"), stringa(e, "name"));
            let etichetta = id
                .clone()
                .or_else(|| nome.clone())
                .unwrap_or_else(|| "?".into());
            if e.get("code").and_then(Value::as_str).is_some() {
                continue;
            }
            let sul_disco = disco.functions.iter().find(|f| {
                id.as_deref().is_some_and(|i| f.id == i)
                    || nome.as_deref().is_some_and(|n| f.name == n)
            });
            match sul_disco {
                Some(f) => {
                    out.push(Finding::warn(
                        format!("project.functions[{etichetta}].code"),
                        "il corpo non era nella proposta: resta quello del progetto".to_string(),
                        "`leggi_progetto` non porta i corpi Python. Per leggerne uno usa \
                         `leggi_script`; per cambiarlo, mandalo intero",
                    ));
                    if let Some(m) = e.as_object_mut() {
                        m.insert("code".into(), Value::String(f.code.clone()));
                    }
                }
                None => {
                    // Riempito con "" per far girare le regole tipizzate, che
                    // lo bocciano a loro volta: due guardie indipendenti sulla
                    // stessa cosa, perché un corpo vuoto sul disco è peggio di
                    // un errore in più.
                    out.push(Finding::err(
                        format!("project.functions[{etichetta}].code"),
                        "una funzione che il progetto non ha deve portare il suo `code`"
                            .to_string(),
                        "manda il corpo Python della funzione nuova; se volevi modificarne una \
                         esistente, usa il suo `id`",
                    ));
                    if let Some(m) = e.as_object_mut() {
                        m.insert("code".into(), Value::String(String::new()));
                    }
                }
            }
        }
    }

    // ── global_scripts ───────────────────────────────────────────────────────
    if !obj.contains_key("global_scripts") {
        if !disco.global_scripts.is_empty() {
            out.push(Finding::warn(
                "project.global_scripts",
                format!(
                    "la proposta non conteneva `global_scripts`: restano i {} del progetto",
                    disco.global_scripts.len()
                ),
                "come per `functions`: omettere significa «non ne ho parlato», \
                 `global_scripts: []` significa «via tutti»",
            ));
        }
        if let Ok(v) = serde_json::to_value(&disco.global_scripts) {
            obj.insert("global_scripts".into(), v);
        }
    } else if let Some(arr) = obj.get_mut("global_scripts").and_then(Value::as_array_mut) {
        for e in arr.iter_mut() {
            let id = stringa(e, "id");
            let etichetta = id.clone().unwrap_or_else(|| "?".into());
            if e.get("code").and_then(Value::as_str).is_some() {
                continue;
            }
            let sul_disco = disco
                .global_scripts
                .iter()
                .find(|g| id.as_deref().is_some_and(|i| g.id == i));
            match sul_disco {
                Some(g) => {
                    out.push(Finding::warn(
                        format!("project.global_scripts[{etichetta}].code"),
                        "il corpo non era nella proposta: resta quello del progetto".to_string(),
                        "per cambiarlo, mandalo intero; per leggerlo, `leggi_script`",
                    ));
                    if let Some(m) = e.as_object_mut() {
                        m.insert("code".into(), Value::String(g.code.clone()));
                    }
                }
                None => {
                    out.push(Finding::err(
                        format!("project.global_scripts[{etichetta}].code"),
                        "uno script globale nuovo deve portare il suo `code`".to_string(),
                        "manda il corpo Python; e ricorda `trigger`, senza cui non partirebbe",
                    ));
                    if let Some(m) = e.as_object_mut() {
                        m.insert("code".into(), Value::String(String::new()));
                    }
                }
            }
        }
    }

    out
}

fn stringa(v: &Value, chiave: &str) -> Option<String> {
    v.get(chiave).and_then(Value::as_str).map(str::to_string)
}

/// «Volevi dire…?». Distanza di Levenshtein contro i campi veri: un campo
/// inventato di solito è un campo vero storpiato, e dirlo risparmia un giro.
fn suggerisci(sbagliato: &str, validi: &HashSet<&str>) -> String {
    let mut best: Option<(usize, &str)> = None;
    for v in validi {
        let d = distanza(sbagliato, v);
        if d <= sbagliato.len() / 2 + 1 && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, v));
        }
    }
    match best {
        Some((_, v)) => format!(
            "il campo esistente più simile è `{v}` — se intendevi altro, \
                                 chiedi lo schema del tipo prima di riscriverlo"
        ),
        None => "chiedi lo schema del tipo: i campi validi sono solo quelli".to_string(),
    }
}

fn distanza(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prec: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let costo = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prec[j] + 1).min(cur[j - 1] + 1).min(prec[j - 1] + costo);
        }
        std::mem::swap(&mut prec, &mut cur);
    }
    prec[b.len()]
}

// ─────────────────────────────────────────────────────────────────────────────
// Metà 2 — le regole semantiche
// ─────────────────────────────────────────────────────────────────────────────

/// I rilievi delle cornici di pagina (15-10-2026, `cornici.rs`): cornici
/// che una pagina chiede e non esistono, misure diverse dalla pagina, oggetti
/// della cornice fuori dalle fasce e oggetti della pagina dentro le fasce.
/// Perché un progetto non ha la barra del viewer, se non ce l'ha (B14).
///
/// Su LVGL la barra non esiste mai (il motore disegna la pagina e basta,
/// verificato il 24-09-2026 sul WP630); sul web manca a schermo pieno. LVGL per
/// primo: quando valgono tutti e due, la ragione vera è il motore.
fn motivo_senza_barra(project: &Project) -> Option<(&'static str, &'static str)> {
    let lvgl = matches!(
        project.target.as_ref().map(|t| t.kind),
        Some(ProjectTargetKind::LvglFramebuffer | ProjectTargetKind::LvglWayland)
    );
    let pieno = project
        .page_layout
        .as_ref()
        .and_then(|l| l.hide_viewer_chrome)
        == Some(true);
    if lvgl {
        Some((
            "il progetto è per LVGL",
            "il viewer LVGL non ha una barra propria",
        ))
    } else if pieno {
        Some((
            "il progetto è a schermo pieno",
            "a schermo pieno il viewer non mostra la sua barra",
        ))
    } else {
        None
    }
}

/// Una pagina fra cui si naviga: non l'immagine di accensione, non una finestra
/// popup (P1), che si apre da un bottone e si chiude col suo.
/// Gemello di `pagineNavigabili` nell'IDE: una pagina speciale (boot, cornice,
/// faceplate) non si naviga, qualunque sia il suo `kind` — un tipo di pagina
/// nuovo nasce già escluso (29-10-2026).
fn da_navigare(p: &SynopticPage) -> bool {
    p.kind.is_none() && p.finestra.is_none()
}

fn pagine_da_navigare(pages: &[SynopticPage]) -> usize {
    pages.iter().filter(|p| da_navigare(p)).count()
}

fn ha_uscita(objs: &[crate::synoptic::SynopticObject]) -> bool {
    objs.iter()
        .any(|o| matches!(o.obj_type.as_str(), "page_navigator" | "navbutton"))
}

// La rotazione automatica non salva il caso: porta via dalla pagina da sola, ma
// chi guarda non può **scegliere** dove andare, e la rotazione si attiva solo se
// qualcuno l'accende. Resta nel suggerimento come una delle tre vie d'uscita.
fn senza_uscita(pg: &SynopticPage, perche: &str, spiegazione: &str) -> Finding {
    Finding::warn(
        format!("pages[{}].objects", pg.name),
        format!(
            "«{}» non ha né navigatore né navbutton, e {perche}",
            pg.name
        ),
        format!(
            "{spiegazione}: da questa pagina non si esce. Mettici un `page_navigator`, un \
             `navbutton` (anche nella cornice), oppure lasciala nella rotazione automatica"
        ),
    )
}

pub fn rilievi_cornici(
    project: &Project,
    pages: &[SynopticPage],
    cornici: &[crate::cornici::Cornice],
) -> Vec<Finding> {
    let mut out = Vec::new();
    let per_id: HashMap<&str, &crate::cornici::Cornice> =
        cornici.iter().map(|c| (c.id.as_str(), c)).collect();
    let predefinita = project
        .page_layout
        .as_ref()
        .and_then(|l| l.cornice_predefinita.as_deref())
        .filter(|s| !s.is_empty());
    if let Some(id) = predefinita.filter(|id| !per_id.contains_key(id)) {
        out.push(Finding::err(
            "page_layout.cornice_predefinita",
            format!("la cornice predefinita `{id}` non esiste"),
            "scegline una che c'è nelle impostazioni del progetto, oppure nessuna",
        ));
    }
    // The project object style: an unknown name draws as `classic`, in silence.
    if let Some(name) = project
        .object_style
        .as_ref()
        .map(|o| o.name.as_str())
        .filter(|n| !hmi_core::object_style::is_known(n))
    {
        out.push(Finding::warn(
            "object_style.name",
            format!(
                "lo stile degli oggetti `{name}` non esiste: le pagine si disegnano con `classic`"
            ),
            format!(
                "scegli uno stile in Configurazione → Progetto → Stile: {}",
                hmi_core::object_style::names().join(", ")
            ),
        ));
    }
    for c in cornici {
        for o in crate::cornici::oggetti_fuori_dalle_fasce(c) {
            out.push(Finding::warn(
                format!("cornici[{}].oggetti[{o}]", c.id),
                format!("l'oggetto `{o}` esce dalle fasce della cornice"),
                "un oggetto della cornice deve stare tutto nella testata o tutto nel piede: \
                 fuori finirebbe sopra il contenuto delle pagine",
            ));
        }
    }
    // B14 per le pagine con cornice: le uscite possono stare nella cornice. Le
    // pagine senza cornice le guarda `semantic`.
    let motivo = motivo_senza_barra(project).filter(|_| pagine_da_navigare(pages) > 1);
    for p in pages {
        let Some(id) = crate::cornici::cornice_della_pagina(p, predefinita) else {
            continue;
        };
        let Some(c) = per_id.get(id.as_str()) else {
            if let Some((perche, spiegazione)) = motivo {
                if !ha_uscita(&p.objects) {
                    out.push(senza_uscita(p, perche, spiegazione));
                }
            }
            // La predefinita mancante è già detta una volta sopra.
            if p.cornice.is_some() {
                out.push(Finding::err(
                    format!("pages[{}].cornice", p.name),
                    format!("la cornice `{id}` non esiste"),
                    "scegline un'altra nelle proprietà della pagina, oppure nessuna",
                ));
            }
            continue;
        };
        if let Some((perche, spiegazione)) = motivo {
            if !ha_uscita(&p.objects) && !ha_uscita(&c.oggetti) {
                out.push(senza_uscita(p, perche, spiegazione));
            }
        }
        if p.width.is_some_and(|w| (w - c.larghezza).abs() > 0.5)
            || p.height.is_some_and(|h| (h - c.altezza).abs() > 0.5)
        {
            out.push(Finding::warn(
                format!("pages[{}].cornice", p.name),
                format!(
                    "la pagina è {}×{}, la cornice `{}` è {}×{}",
                    p.width.unwrap_or(0.0),
                    p.height.unwrap_or(0.0),
                    c.id,
                    c.larghezza,
                    c.altezza
                ),
                "una cornice si applica a pagine delle sue stesse misure: il piede finirebbe nel posto sbagliato",
            ));
        }
        // Con i numeri veri (10-11-2026): «la parte libera della pagina» non
        // diceva dove fosse, e l'assistente ha messo tre faceplate sul piede.
        let a = crate::cornici::area_libera(c);
        for i in crate::cornici::oggetti_nelle_fasce(p, c) {
            let fascia = match (i.testata, i.piede) {
                (true, true) => format!(
                    "la testata (y da 0 a {}) e il piede (y da {} a {})",
                    a.y,
                    a.y + a.h,
                    c.altezza
                ),
                (true, false) => format!("la testata (y da 0 a {})", a.y),
                _ => format!("il piede (y da {} a {})", a.y + a.h, c.altezza),
            };
            let copre = if i.copre {
                "copre un oggetto della cornice, che ci sta sotto. "
            } else {
                ""
            };
            out.push(Finding::warn(
                format!("pages[{}].objects[{}]", p.name, i.id),
                format!(
                    "l'oggetto `{}` invade {fascia} della cornice `{}`",
                    i.id, c.id
                ),
                format!(
                    "{copre}l'area libera è y da {} a {} (x da {} a {}): sposta o \
                     rimpicciolisci l'oggetto lì dentro. Il titolo della pagina, la data e la \
                     navigazione li mostra già la cornice",
                    a.y,
                    a.y + a.h,
                    a.x,
                    a.x + a.w
                ),
            ));
        }
    }
    out
}

/// I rilievi delle finestre popup (P1, 17-10-2026): un `open_popup` verso una
/// pagina che non c'è, o che non si apre come finestra.
///
/// **Dal 22-10-2026 il rilievo su LVGL dice il contrario di prima.** Fino a
/// ieri avvisava che «le finestre su LVGL non ci sono ancora: il tocco naviga
/// alla pagina, senza parametri» — ed era vero. Adesso la finestra c'è, col
/// velo, la barra e i parametri sostituiti, e quell'avviso diceva a chi
/// disegna di non usare una funzione che funziona.
///
/// Resta **una** differenza, ed è l'unica che vale la pena dire: una pagina
/// dichiarata `modale: false` sul pannello si apre modale lo stesso. È una
/// decisione del maintainer, non una mancanza — la variante non modale del
/// web esiste per lavorare *con* la finestra aperta usando il mouse sulla
/// pagina sotto, e su un vetro da 7" la pagina sotto non la raggiungi
/// comunque.
/// Un dispositivo del catalogo sul trasporto sbagliato (25-10-2026, seme «Modbus
/// TCP senza bus»): un MCM280X (solo TCP) su un bus RTU, o un ATR121 (solo RTU)
/// su un bus TCP, nasce, non comunica, e per capire perché bisogna già sapere
/// che quel modello la seriale non ce l'ha. `trasporti` è `id del catalogo →
/// tcp|rtu|entrambi`; un modello che il catalogo non conosce non si giudica.
pub fn rilievi_trasporto(project: &Project, trasporti: &HashMap<String, String>) -> Vec<Finding> {
    let mut out = Vec::new();
    for src in &project.sources {
        let (id, bus, devices) = match src {
            SourceDef::ModbusTcp(c) => (c.id.as_str(), "tcp", &c.devices),
            SourceDef::ModbusRtu(c) => (c.id.as_str(), "rtu", &c.devices),
            _ => continue,
        };
        for (i, d) in devices.iter().enumerate() {
            let Some(modello) = d.modello.as_deref() else {
                continue;
            };
            let voce = modello.split('@').next().unwrap_or(modello);
            let Some(t) = trasporti.get(voce) else {
                continue;
            };
            if t != "entrambi" && t != bus {
                out.push(Finding::err(
                    format!("project.sources[{id}].devices[{i}].modello"),
                    format!(
                        "`{voce}` parla Modbus {}, ma sta su un bus {}",
                        t.to_uppercase(),
                        bus.to_uppercase()
                    ),
                    "spostalo su un bus del trasporto giusto: così com'è non comunica, e il motivo \
                     non si vede da nessun'altra parte",
                ));
            }
        }
    }
    out
}

/// Una sorgente Solarman V5 senza il numero di serie della chiavetta (01-11-2026,
/// piano `docs/archive/2026-11-01-inverter-solarman.md`): la chiavetta non risponde
/// a un pacchetto col seriale sbagliato, e da fuori sembra solo spenta. Il
/// runtime la ferma; qui lo si dice prima, dove si corregge.
pub fn rilievi_solarman(project: &Project) -> Vec<Finding> {
    project
        .sources
        .iter()
        .filter_map(|s| match s {
            SourceDef::ModbusTcp(c) if c.trasporto == hmi_core::TrasportoTcp::SolarmanV5 && c.seriale_logger.is_none() => Some(Finding::err(
                format!("project.sources[{}].seriale_logger", c.id),
                format!("la sorgente `{}` usa Solarman V5 ma non ha il numero di serie della chiavetta", c.id),
                "scrivilo nella card della sorgente: sta sull'etichetta della chiavetta o nella sua pagina web. \
                 Senza, la chiavetta non risponde",
            )),
            _ => None,
        })
        .collect()
}

/// Un blocco Modbus che non si può chiedere (01-11-2026): rovesciato, o più
/// lungo di quanto una richiesta porti (125 registri, 2000 bit). Il dispositivo
/// risponderebbe con un'eccezione a ogni giro, e tutti i tag del blocco
/// resterebbero Bad senza che si capisca perché.
pub fn rilievi_blocchi(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for src in &project.sources {
        let (id, devices) = match src {
            SourceDef::ModbusTcp(c) => (c.id.as_str(), &c.devices),
            SourceDef::ModbusRtu(c) => (c.id.as_str(), &c.devices),
            _ => continue,
        };
        for (i, d) in devices.iter().enumerate() {
            for (j, b) in d.blocchi.iter().enumerate() {
                let massimo = if b.area.a_bit() { 2000 } else { 125 };
                let problema = if b.a < b.da {
                    Some(format!("finisce ({}) prima di cominciare ({})", b.a, b.da))
                } else if (b.a - b.da) as u32 + 1 > massimo {
                    Some(format!(
                        "è lungo {} e una richiesta ne porta al massimo {massimo}",
                        b.a - b.da + 1
                    ))
                } else {
                    None
                };
                if let Some(p) = problema {
                    out.push(Finding::err(
                        format!("project.sources[{id}].devices[{i}].blocchi[{j}]"),
                        format!("il blocco {}..{} {p}", b.da, b.a),
                        "dividilo in due blocchi: così com'è il dispositivo lo rifiuta a ogni giro",
                    ));
                }
            }
        }
    }
    out
}

/// Una pubblicazione MQTT che non può partire (01-11-2026): senza topic, con un
/// carattere jolly (`+`, `#`: si sottoscrivono, non si pubblicano — il broker
/// chiude la connessione e con lei l'intera sorgente), senza tag, o un valore
/// nudo per più tag.
pub fn rilievi_pubblicazioni(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for src in &project.sources {
        let SourceDef::Mqtt(c) = src else { continue };
        for (i, p) in c.pubblica.iter().enumerate() {
            let dove = format!("project.sources[{}].pubblica[{i}]", c.id);
            let mut topic = |t: &str, cosa: &str| {
                if t.trim().is_empty() || t.contains(['+', '#']) {
                    out.push(Finding::err(
                        format!("{dove}.{cosa}"),
                        format!("il topic «{t}» non si può pubblicare"),
                        "un topic di pubblicazione non è vuoto e non ha + né #: quelli servono a sottoscrivere, \
                         e il broker chiuderebbe la connessione dell'intera sorgente",
                    ));
                }
            };
            topic(&p.topic, "topic");
            if let Some(d) = &p.disponibilita {
                topic(&d.topic, "disponibilita.topic");
            }
            if p.tags.iter().all(|t| t.trim().is_empty()) {
                out.push(Finding::err(
                    format!("{dove}.tags"),
                    "una pubblicazione senza tag",
                    "scegli almeno un tag, una variabile o un suo ramo",
                ));
            } else if p.formato == hmi_core::FormatoPubblicazione::Valore && p.tags.len() > 1 {
                out.push(Finding::err(
                    format!("{dove}.formato"),
                    "il valore nudo porta un tag solo",
                    "usa il formato JSON per pubblicare più tag sullo stesso topic",
                ));
            }
        }
    }
    out
}

/// The pipe ends on a child of a faceplate instance (`<instance>/<child>`,
/// phase B4 point 4, 02-12-2026): the child is in the definition, and
/// `at:<t>` sits on a child that is a pipe. `semantic` does not see the
/// faceplates, so these checks live here, next to `rilievi_faceplate`.
pub fn rilievi_figli_agganciati(
    pages: &[SynopticPage],
    faceplates: &[crate::synoptic::FaceplateDef],
) -> Vec<Finding> {
    let mut out = Vec::new();
    for p in pages {
        for o in p.objects.iter().filter(|o| o.obj_type == "pipe") {
            for (campo, rif, porta) in [
                ("from_obj_id", &o.from_obj_id, &o.from_port),
                ("to_obj_id", &o.to_obj_id, &o.to_port),
            ] {
                let Some((istanza, figlio)) = rif.as_deref().and_then(|r| r.split_once('/')) else {
                    continue;
                };
                let base = format!("pages[{}].objects[{}].{campo}", p.name, o.id);
                let Some(fid) = p
                    .objects
                    .iter()
                    .find(|x| x.id == istanza && x.obj_type == "faceplate")
                    .and_then(|x| x.faceplate_id.as_deref())
                else {
                    continue; // `semantic` already says the instance is missing
                };
                let Some(def) = faceplates.iter().find(|f| f.id == fid) else {
                    continue; // an unknown faceplate has its own finding
                };
                let tipo = def
                    .objects
                    .iter()
                    .find(|c| c.get("id").and_then(Value::as_str) == Some(figlio))
                    .map(|c| c.get("type").and_then(Value::as_str).unwrap_or(""));
                match tipo {
                    None => out.push(Finding::err(
                        base,
                        format!("il faceplate `{fid}` non ha un oggetto `{figlio}`"),
                        "il capo resterà dove è scritto: scegli un oggetto del faceplate, o \
                         sgancia il capo",
                    )),
                    Some(t)
                        if hmi_core::tubazioni::frazione_lungo(porta.as_deref()).is_some()
                            && t != "pipe" =>
                    {
                        out.push(Finding::warn(
                            base,
                            format!(
                                "`{}` vale solo su un tubo, e `{figlio}` è un `{t}`",
                                porta.as_deref().unwrap_or("")
                            ),
                            "il capo resterà dove è scritto",
                        ))
                    }
                    Some(_) => {}
                }
            }
        }
    }
    out
}

/// Un faceplate con dentro un altro faceplate (29-10-2026). Dall'editor non
/// si crea più — la palette non lo offre, aggiungere e incollare lo
/// rifiutano — ma un progetto nato prima, o scritto a mano, può averlo. Il
/// web lo disegna e non ha una guardia di ciclo; il pannello lo salta. Non
/// blocca il salvataggio: rifiutarlo romperebbe i progetti che lo hanno già.
/// A pipe with `routing: bezier`: the panel LVGL does not draw it.
fn e_bezier(tipo: &str, routing: Option<&str>) -> bool {
    tipo == "pipe" && routing == Some("bezier")
}

fn bezier_su_lvgl(path: String, id: &str) -> Finding {
    Finding::warn(
        path,
        format!("il progetto è per LVGL e il tubo `{id}` è `bezier`"),
        "il pannello LVGL non disegna i tubi `bezier`: quel tubo non comparirà. Usa `straight`, \
         `orthogonal` o `diagonal`",
    )
}

pub fn rilievi_faceplate(
    project: &Project,
    faceplates: &[crate::synoptic::FaceplateDef],
) -> Vec<Finding> {
    let lvgl = matches!(
        project.target.as_ref().map(|t| t.kind),
        Some(ProjectTargetKind::LvglFramebuffer | ProjectTargetKind::LvglWayland)
    );
    let mut out = Vec::new();
    for fp in faceplates {
        for o in &fp.objects {
            let tipo = o.get("type").and_then(Value::as_str).unwrap_or("");
            let figlio = o.get("id").and_then(Value::as_str).unwrap_or("?");
            if lvgl && e_bezier(tipo, o.get("routing").and_then(Value::as_str)) {
                out.push(bezier_su_lvgl(
                    format!("faceplates[{}].objects[{figlio}].routing", fp.id),
                    figlio,
                ));
            }
            if tipo != "faceplate" {
                continue;
            }
            out.push(Finding::warn(
                format!("faceplates[{}].objects[{figlio}]", fp.id),
                format!("il faceplate «{}» ha dentro un altro faceplate (`{figlio}`)", fp.label),
                if lvgl {
                    "il pannello non disegna un faceplate dentro un faceplate: quell'oggetto non comparirà. \
                     Copia i suoi oggetti dentro questo faceplate"
                } else {
                    "il web lo disegna, ma un faceplate che contiene sé stesso non finisce mai, e il \
                     pannello non lo disegna affatto. Copia i suoi oggetti dentro questo faceplate"
                },
            ));
        }
    }
    out
}

pub fn rilievi_finestre(project: &Project, pages: &[SynopticPage]) -> Vec<Finding> {
    let mut out = Vec::new();
    let per_id: HashMap<&str, &SynopticPage> = pages.iter().map(|p| (p.id.as_str(), p)).collect();
    let lvgl = matches!(
        project.target.as_ref().map(|t| t.kind),
        Some(ProjectTargetKind::LvglFramebuffer | ProjectTargetKind::LvglWayland)
    );
    for p in pages {
        for o in &p.objects {
            let Some(a) = o.button_action.as_ref() else {
                continue;
            };
            if a.get("type").and_then(Value::as_str) != Some("open_popup") {
                continue;
            }
            let dove = format!("pages[{}].objects[{}].button_action", p.name, o.id);
            let bersaglio = a.get("page").and_then(Value::as_str).unwrap_or("");
            match per_id.get(bersaglio) {
                None => out.push(Finding::err(
                    dove,
                    format!("la finestra `{bersaglio}` non esiste"),
                    "scegli una pagina-finestra nell'azione del bottone",
                )),
                Some(t) if t.finestra.is_none() => out.push(Finding::warn(
                    dove,
                    format!("la pagina «{}» non è una finestra", t.name),
                    "nelle proprietà di quella pagina spunta «Si apre come finestra»",
                )),
                // Solo per le NON modali: una finestra modale sul pannello si
                // comporta come nel browser, e un avviso che non dice niente è
                // rumore che insegna a ignorare gli avvisi.
                Some(t) if lvgl && t.finestra_non_modale() => out.push(Finding::warn(
                    dove,
                    format!("sul pannello la finestra «{}» si apre comunque modale", t.name),
                    "su LVGL il velo c'è sempre e la pagina sotto non si tocca: «non modale» vale solo nel browser",
                )),
                Some(_) => {}
            }
        }
    }
    out
}

pub fn semantic(project: &Project, pages: &[SynopticPage]) -> Vec<Finding> {
    let mut out = rilievi_solarman(project);
    out.extend(rilievi_blocchi(project));
    out.extend(rilievi_pubblicazioni(project));
    out.extend(rilievi_regole_ia(project));
    out.extend(custom_symbol_ports_findings(project));
    let tipi: HashSet<&str> = OBJECT_TYPES.iter().copied().collect();
    let enums: HashMap<&str, &[&str]> = FIELD_ENUMS.iter().copied().collect();

    // ── Pagine senza via d'uscita (B14, 23-09-2026; esteso a LVGL il
    //    24-09-2026) ────────────────────────────────────────────────────────
    //
    // Una pagina senza navigatore e senza navbutton è una pagina da cui non si
    // esce, **quando il viewer non mette una barra sua**. Nell'IDE non si vede
    // mai, perché lì la barra c'è sempre: se ne accorge chi sta davanti al
    // pannello, e a quel punto non ha nemmeno una barra indirizzi per rimediare.
    //
    // I due motivi per cui quella barra non c'è sono diversi e vanno detti
    // diversi, perché mandano a guardare in posti diversi:
    //
    // - `hide_viewer_chrome`: è una **scelta** del progetto, e si disfa
    //   togliendo la spunta;
    // - **target LVGL**: non è una scelta, è il motore. Il viewer LVGL disegna
    //   la pagina e basta, a schermo pieno o no — verificato il 24-09-2026 sul
    //   WP630, dove una pagina senza navigatore ha intrappolato il maintainer
    //   davanti allo schermo mentre la regola qui sotto taceva perché
    //   `hide_viewer_chrome` non era impostato.
    // Le pagine con una cornice le guarda `rilievi_cornici`, che ne conosce gli
    // oggetti: un navigatore nel piede della cornice è un'uscita (18-10-2026,
    // CasaDemo: cinque avvisi falsi su un progetto col navigatore nella cornice).
    let predefinita = project
        .page_layout
        .as_ref()
        .and_then(|l| l.cornice_predefinita.as_deref())
        .filter(|s| !s.is_empty());
    if let Some((perche, spiegazione)) = motivo_senza_barra(project) {
        if pagine_da_navigare(pages) > 1 {
            for pg in pages.iter().filter(|p| da_navigare(p)) {
                if crate::cornici::cornice_della_pagina(pg, predefinita).is_some() {
                    continue;
                }
                if !ha_uscita(&pg.objects) {
                    out.push(senza_uscita(pg, perche, spiegazione));
                }
            }
        }
    }

    // ── LVGL e `size_mode` (18-10-2026) ─────────────────────────────────────
    // Il viewer LVGL disegna le pagine 1:1 e le centra nello schermo: è
    // `fixed`. In `ratio` e `fluid` il web scala la pagina a riempire, LVGL no,
    // e la divergenza era silenziosa (seme `2026-09-24-lvgl-ignora-size-mode`).
    // La scalatura vera su LVGL è un lavoro a parte; intanto lo si dice.
    let lvgl = matches!(
        project.target.as_ref().map(|t| t.kind),
        Some(ProjectTargetKind::LvglFramebuffer | ProjectTargetKind::LvglWayland)
    );
    if let Some(modo) = project.page_layout.as_ref().map(|l| l.size_mode) {
        if lvgl && modo != hmi_core::project::PageSizeMode::Fixed {
            let nome = if modo == hmi_core::project::PageSizeMode::Ratio {
                "ratio"
            } else {
                "fluid"
            };
            out.push(Finding::warn(
                "page_layout.size_mode",
                format!("il progetto è per LVGL e la dimensione delle pagine è `{nome}`"),
                "sul pannello LVGL le pagine si disegnano alla loro misura, centrate: non si \
                 allargano a riempire lo schermo come nel browser. Usa `fixed` con le misure del \
                 pannello, oppure aspettati la pagina alla sua misura",
            ));
        }
    }

    // LVGL draws a pipe only as a polyline: `render_pipe` refuses
    // `routing: bezier`, and the pipe does not show on the panel. Before, the
    // refusal was only in the log of the panel (defect 11 of sws-validator,
    // 03-12-2026).
    if lvgl {
        for pg in pages {
            for o in pg
                .objects
                .iter()
                .filter(|o| e_bezier(&o.obj_type, o.routing.as_deref()))
            {
                out.push(bezier_su_lvgl(
                    format!("pages[{}].objects[{}].routing", pg.name, o.id),
                    &o.id,
                ));
            }
        }
    }

    // ── Tipi struttura (Fase 1b) ────────────────────────────────────────────
    let mut visti_tipo: HashSet<&str> = HashSet::new();
    for td in &project.types {
        if td.id.trim().is_empty() {
            out.push(Finding::err(
                "project.types[]",
                "un tipo ha id vuoto",
                "l'id del tipo è la chiave con cui lo citano le variabili (`type_ref`)",
            ));
        } else if !visti_tipo.insert(td.id.as_str()) {
            out.push(Finding::err(
                format!("project.types[{}]", td.id),
                format!("il tipo `{}` è dichiarato due volte", td.id),
                "la seconda dichiarazione vince in silenzio, e una delle due sparisce",
            ));
        }
        let mut visti_membro: HashSet<&str> = HashSet::new();
        for (i, m) in td.members.iter().enumerate() {
            if m.name.trim().is_empty() {
                out.push(Finding::err(
                    format!("project.types[{}].members[{i}].name", td.id),
                    "un membro non ha nome",
                    "il nome del membro è il segmento del percorso: `motore1.velocita`",
                ));
            } else if !visti_membro.insert(m.name.as_str()) {
                out.push(Finding::err(
                    format!("project.types[{}].members[{i}].name", td.id),
                    format!("il membro `{}` è dichiarato due volte", m.name),
                    "i nomi dei membri sono chiavi dentro il tipo",
                ));
            }
            if let (None, None) = (&m.data_type, &m.type_ref) {
                out.push(Finding::err(
                    format!("project.types[{}].members[{i}]", td.id),
                    format!("il membro `{}` non dice di che tipo è", m.name),
                    "serve `data_type` (uno scalare) oppure `type_ref` (un altro tipo)",
                ));
            }
            if let Some(dt) = &m.data_type {
                if hmi_core::TipoScalare::parse(dt).is_none() {
                    out.push(Finding::err(
                        format!("project.types[{}].members[{i}].data_type", td.id),
                        format!("`{dt}` non è un tipo di dato valido"),
                        "stessi nomi di data_type su una variabile",
                    ));
                }
            }
        }
    }

    // The tags the energy engine writes (05-12-2026): a page may show them.
    let energy_tags: Vec<hmi_core::TagDef> = project
        .energy
        .as_ref()
        .map(|e| {
            crate::energy::tag_ids(e)
                .into_iter()
                .map(|(id, unit)| {
                    let mut t = hmi_core::TagDef::nuovo(id, "f64");
                    t.unit = Some(unit.to_string());
                    t
                })
                .collect()
        })
        .unwrap_or_default();
    // Tag: indice per id, e quali sono di sola lettura.
    let mut per_id: HashMap<&str, &hmi_core::TagDef> = HashMap::new();
    for t in &project.tags {
        if t.id.trim().is_empty() {
            out.push(Finding::err(
                "project.tags[]",
                "un tag ha id vuoto",
                "ogni tag deve avere un id non vuoto: è la chiave con cui lo cercano \
                 gli oggetti, gli allarmi e i driver",
            ));
            continue;
        }
        if per_id.insert(t.id.as_str(), t).is_some() {
            out.push(Finding::err(
                format!("project.tags[{}]", t.id),
                format!("il tag `{}` è dichiarato due volte", t.id),
                "gli id dei tag sono chiavi: la seconda dichiarazione sovrascrive la prima \
                 in silenzio, e uno dei due comportamenti sparisce",
            ));
        }
        // D5 (22-09-2026): i tipi scalari ricchi, con gli alias storici.
        if t.tipo().is_none() {
            out.push(Finding::err(
                format!("project.tags[{}].data_type", t.id),
                format!("`{}` non è un tipo di dato valido", t.data_type),
                format!(
                    "i tipi sono {}, string(N) e gli alias int (= i64) e float (= f64)",
                    hmi_core::tipo::NOMI.join(", ")
                ),
            ));
        }
        if let Some(w) = &t.write_data_type {
            if hmi_core::TipoScalare::parse(w).is_none() {
                out.push(Finding::err(
                    format!("project.tags[{}].write_data_type", t.id),
                    format!("`{w}` non è un tipo di dato valido"),
                    "stessi nomi di data_type",
                ));
            }
        }
    }

    // ── Istanze: forma valida, nessuna collisione, e le foglie contano come
    //    riferimenti (Fase 1b) ─────────────────────────────────────────────
    let mut foglie_sintetiche: Vec<hmi_core::TagDef> = Vec::new();
    for t in &project.tags {
        if !t.e_composito() {
            continue;
        }
        if t.is_computed() {
            out.push(Finding::err(
                format!("project.tags[{}]", t.id),
                "un'istanza non può essere un tag calcolato",
                "espressione e generatore producono un valore scalare: mettili su una \
                 variabile piatta, oppure togli `type_ref`/`array`",
            ));
        }
        match hmi_core::Forma::da_tag(t, &project.types) {
            Err(e) => out.push(Finding::err(
                format!("project.tags[{}]", t.id),
                format!("la forma non è valida: {e}"),
                "controlla `type_ref` (il tipo deve esistere e non contenersi) e \
                 `array` (dimensioni maggiori di zero)",
            )),
            Ok(None) => {}
            Ok(Some(forma)) => {
                let foglie = forma.foglie(&t.id, &project.types);
                // An entry of the history map whose leaf is not there any more
                // (a renamed or removed member) does nothing: say so (phase C2).
                let orfane = |keys: Vec<&String>, campo: &str, cosa: &str| {
                    keys.into_iter()
                        .filter(|k| !foglie.iter().any(|f| t.percorso_relativo(&f.percorso) == k.as_str()))
                        .map(|k| {
                            Finding::warn(
                                format!("project.tags[{}].{campo}", t.id),
                                format!("the {cosa} for `{k}` points to a leaf that does not exist"),
                                "the member was renamed or removed: remove the entry, or set it again \
                                 on the leaf in the Tags tab",
                            )
                        })
                        .collect::<Vec<_>>()
                };
                if let Some(map) = &t.member_history {
                    out.extend(orfane(
                        map.keys().collect(),
                        "member_history",
                        "history choice",
                    ));
                }
                // Phase C3: the same for the write role of a leaf.
                if let Some(map) = &t.member_write_roles {
                    out.extend(orfane(
                        map.keys().collect(),
                        "member_write_roles",
                        "write role",
                    ));
                    for (k, r) in map {
                        if !matches!(r.as_str(), "Viewer" | "Operator" | "Supervisor" | "Admin") {
                            out.push(Finding::warn(
                                format!("project.tags[{}].member_write_roles", t.id),
                                format!("`{r}` for `{k}` is not a role"),
                                "use Viewer, Operator, Supervisor or Admin",
                            ));
                        }
                    }
                }
                for f in foglie {
                    let mut sint = t.clone();
                    sint.id = f.percorso;
                    sint.data_type = f.tipo.nome();
                    sint.type_ref = None;
                    sint.array = None;
                    sint.expression = None;
                    sint.generator = None;
                    if let Some(m) = &f.membro {
                        sint.description = m.description.clone();
                        sint.unit = m.unit.clone();
                        sint.decimals = m.decimals;
                        sint.raw_min = m.raw_min;
                        sint.raw_max = m.raw_max;
                        sint.eng_min = m.eng_min;
                        sint.eng_max = m.eng_max;
                        sint.range_lo = m.range_lo;
                        sint.range_hi = m.range_hi;
                        sint.limit_lo_lo = m.limit_lo_lo;
                        sint.limit_lo = m.limit_lo;
                        sint.limit_hi = m.limit_hi;
                        sint.limit_hi_hi = m.limit_hi_hi;
                        sint.write_min_role = m.write_min_role.clone().or(t.write_min_role.clone());
                    }
                    // Phase C3: the role of this instance's leaf wins.
                    if let Some(r) = t
                        .member_write_roles
                        .as_ref()
                        .and_then(|map| map.get(t.percorso_relativo(&sint.id)))
                    {
                        sint.write_min_role = Some(r.clone());
                    }
                    foglie_sintetiche.push(sint);
                }
            }
        }
    }
    // Un id piatto che coincide con un percorso di un'istanza è ambiguo: la
    // risoluzione prova l'esatto per primo, quindi il piatto vincerebbe e la
    // foglia diventerebbe irraggiungibile — in silenzio.
    for f in &foglie_sintetiche {
        if let Some(piatto) = per_id.get(f.id.as_str()) {
            out.push(Finding::err(
                format!("project.tags[{}]", piatto.id),
                format!(
                    "l'id `{}` è anche un percorso di un'istanza: uno dei due non si \
                     raggiunge più",
                    f.id
                ),
                "rinomina la variabile piatta, oppure togli il membro dal tipo",
            ));
        }
    }
    // Un id piatto **sotto** un'istanza, che però non è una sua foglia
    // (`sala.comfort_index` con `sala` di tipo `stanza` senza quel membro):
    // il runtime lo risolve come percorso dell'istanza (`TagDb::risolvi`, il
    // piatto esiste nello store solo dopo la prima scrittura), non trova il
    // membro e scarta il valore. Il pannello mostra l'id e niente lo dice.
    // Trovato il 04-11-2026 portando i template Home Assistant a tipi e istanze.
    let radici_composte: HashSet<&str> = project
        .tags
        .iter()
        .filter(|t| t.e_composito())
        .map(|t| t.id.as_str())
        .collect();
    let foglie_vere: HashSet<&str> = foglie_sintetiche.iter().map(|f| f.id.as_str()).collect();
    for t in project.tags.iter().filter(|t| !t.e_composito()) {
        let Some(fine) = t.id.find(['.', '[']) else {
            continue;
        };
        let radice = &t.id[..fine];
        if radici_composte.contains(radice) && !foglie_vere.contains(t.id.as_str()) {
            out.push(Finding::err(
                format!("project.tags[{}]", t.id),
                format!(
                    "l'id `{}` sta sotto l'istanza `{radice}` ma non è una sua foglia: il \
                     runtime lo cerca nell'istanza e il valore non arriva mai",
                    t.id
                ),
                "rinomina la variabile piatta fuori dalla radice dell'istanza, oppure \
                 aggiungi il membro al tipo",
            ));
        }
    }
    for f in &foglie_sintetiche {
        per_id.entry(f.id.as_str()).or_insert(f);
    }

    // A derived tag that reads by name a tag that does not exist (04-12-2026,
    // plan docs/archive/2026-11-29-calcolati-con-ingressi-inesistenti.md): on
    // the panel it is Bad, and here a warning, not an error, so a plant with
    // an old expression still deploys (decision 2). The names are the ones the
    // runtime follows (`expression_reads`); an expression it cannot follow
    // (`tags[k]` with a name in a variable) is not checked.
    for t in &project.tags {
        let Some(expr) = t.expression.as_deref() else {
            continue;
        };
        let Some(reads) = hmi_pyscript::expression_reads(expr) else {
            continue;
        };
        let mut mancanti: Vec<&str> = reads
            .iter()
            .map(String::as_str)
            .filter(|n| *n != t.id && !e_segnaposto(n) && !per_id.contains_key(n))
            .collect();
        mancanti.sort_unstable();
        mancanti.dedup();
        if !mancanti.is_empty() {
            let elenco = mancanti
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ");
            out.push(Finding::warn(
                format!("project.tags[{}].expression", t.id),
                format!(
                    "il tag calcolato legge {} tag che non esistono: {elenco}",
                    mancanti.len()
                ),
                "correggi i nomi nell'espressione (dopo una rinomina, per esempio): sul pannello \
                 il calcolato è Bad finché legge un tag che non c'è",
            ));
        }
    }

    // A persistent tag that the runtime writes by itself (05-12-2026, plan
    // docs/archive/2026-12-05-tag-persistenti.md): a computed or generated tag
    // gets its value again at once, the saved one is overwritten. A warning:
    // nothing breaks, the field does nothing.
    for t in project
        .tags
        .iter()
        .filter(|t| t.persistent && t.is_computed())
    {
        out.push(Finding::warn(
            format!("project.tags[{}].persistent", t.id),
            "un tag calcolato o generato non tiene il valore: il runtime lo riscrive subito"
                .to_string(),
            "togli «Persistente» da questo tag; serve ai tag che scrive uno script o un operatore",
        ));
    }

    // The energy section (05-12-2026, plan docs/plans/2026-11-01-gestione-energia.md):
    // ids once each (the energy database keeps them), tags that exist, and no
    // project tag in the `energy.` names the engine writes.
    if let Some(e) = &project.energy {
        let mut items: Vec<(String, String, Vec<Option<&String>>)> = Vec::new();
        if let Some(g) = &e.grid {
            items.push((
                "grid".into(),
                g.id.clone(),
                vec![
                    g.power_tag.as_ref(),
                    g.counter_in.as_ref(),
                    g.counter_out.as_ref(),
                ],
            ));
        }
        for (k, list) in [("production", &e.production), ("storage", &e.storage)] {
            for m in list {
                items.push((
                    format!("{k}[{}]", m.id),
                    m.id.clone(),
                    vec![
                        m.power_tag.as_ref(),
                        m.counter_in.as_ref(),
                        m.counter_out.as_ref(),
                    ],
                ));
            }
        }
        for (n, _) in e.consumer_nodes() {
            items.push((
                format!("consumers[{}]", n.id),
                n.id.clone(),
                vec![n.power_tag.as_ref(), n.counter_tag.as_ref()],
            ));
            if n.power_tag.is_none() && n.counter_tag.is_none() && n.children.is_empty() {
                out.push(Finding::warn(
                    format!("project.energy.consumers[{}]", n.id),
                    format!("l'utilizzatore `{}` non ha né un tag né dei figli", n.id),
                    "dagli la potenza o il contatore, oppure mettici sotto gli utilizzatori del gruppo",
                ));
            }
        }
        if let Some(h) = &e.house_power_tag {
            items.push((
                "house_power_tag".into(),
                crate::energy::HOUSE.into(),
                vec![Some(h)],
            ));
        }
        // `house` is the id of the house: no element may take it.
        let mut seen: HashSet<String> = HashSet::from([crate::energy::HOUSE.to_string()]);
        for (path, id, tags) in &items {
            if path == "house_power_tag" {
                // The house itself.
            } else if id.trim().is_empty() {
                out.push(Finding::err(
                    format!("project.energy.{path}"),
                    "un elemento dell'energia ha l'id vuoto",
                    "dagli un id: i totali si salvano per id",
                ));
            } else if !seen.insert(id.clone()) {
                out.push(Finding::err(
                    format!("project.energy.{path}"),
                    format!("due elementi dell'energia hanno lo stesso id `{id}`"),
                    "ogni elemento ha un id suo: i totali si salvano per id, e due elementi uguali si sommerebbero",
                ));
            }
            for t in tags.iter().flatten() {
                if !per_id.contains_key(t.as_str()) {
                    out.push(Finding::warn(
                        format!("project.energy.{path}"),
                        format!("l'energia legge il tag `{t}`, che non esiste"),
                        "correggi il nome: un tag che non c'è non dà energia, e i totali restano a zero",
                    ));
                }
            }
        }
        for t in &energy_tags {
            per_id.entry(t.id.as_str()).or_insert(t);
        }
        for t in project.tags.iter().filter(|t| t.id.starts_with("energy.")) {
            out.push(Finding::warn(
                format!("project.tags[{}]", t.id),
                format!(
                    "il tag `{}` sta nei nomi `energy.` che scrive il modulo energia",
                    t.id
                ),
                "rinomina il tag: il modulo energia scrive i suoi totali in energy.<id>.*",
            ));
        }
    }

    // The reports (06-12-2026): their tags are checked on the same index as
    // the pages and the energy, so a leaf of an instance (`inverter.main.pv_power`,
    // `host.cpu.cpu0`) and an `energy.*` total are known. Before, the check read
    // only `project.tags`, and every leaf of an instance was «not declared».
    out.extend(rilievi_report(project, |t| per_id.contains_key(t)));

    // Sorgenti: id univoci, e i tag mappati devono esistere.
    let mut visti_src: HashSet<String> = HashSet::new();
    // Per ogni tag: se una sorgente MQTT lo mappa, sa anche scriverlo?
    // Le bocche dei simboli del progetto, compilate una volta per chiamata: lo
    // schema conosce solo quelle della libreria (`SYMBOL_PORTS`).
    let mut bocche_prj: HashMap<String, Vec<String>> = project
        .simboli
        .iter()
        .filter_map(|d| {
            let c = hmi_core::simboli_prj::compila_e_controlla(d).ok()?;
            let porte = c.voce["ports"].as_array().map(|a| {
                a.iter()
                    .filter_map(|p| p["id"].as_str().map(str::to_string))
                    .collect()
            });
            Some((d.id(), porte.unwrap_or_default()))
        })
        .collect();
    // A variant of a library symbol is drawn in its place, ports included
    // (symbol editor, 19-11-2026): a pipe on `lib:…`, or on its old alias, is
    // checked against the variant's ports, not the library's.
    let varianti: Vec<(String, Vec<String>)> = project
        .simboli
        .iter()
        .filter_map(|d| Some((d.overrides.clone()?, bocche_prj.get(&d.id())?.clone())))
        .collect();
    for (lib, ports) in varianti {
        if let Some(alias) = crate::simboli_progetto::library_alias(&lib) {
            bocche_prj.insert(alias, ports.clone());
        }
        bocche_prj.insert(lib, ports);
    }
    // The custom symbols drawn as free SVG declare their ports too (G3): in
    // the same map, under their `custom:` id.
    for symbol in &project.custom_symbols {
        if let Some((_, ports)) = symbol.ports_with_view_box() {
            bocche_prj.insert(
                symbol.symbol_id(),
                ports.iter().map(|p| p.id.clone()).collect(),
            );
        }
    }
    let mut mqtt_per_tag: HashMap<&str, bool> = HashMap::new();
    // Porta seriale → la prima sorgente RTU che la usa (bus e dispositivi).
    let mut porte_rtu: HashMap<&str, &str> = HashMap::new();
    for src in &project.sources {
        let id = source_id(src);
        controlli_modbus(src, id, &mut porte_rtu, &mut out);
        controlli_disponibilita(src, id, &mut out);
        http_probe_checks(src, id, &mut out);
        ssh_exec_checks(src, id, &project.tags, &mut out);
        expected_absence_checks(project, src, id, &per_id, &mut out);
        if id.trim().is_empty() {
            out.push(Finding::err(
                "project.sources[]",
                "una sorgente ha id vuoto",
                "il supervisor indicizza le sorgenti per id: un id vuoto è una chiave \
                 inutilizzabile",
            ));
        } else if !visti_src.insert(id.to_string()) {
            out.push(Finding::err(
                format!("project.sources[{id}]"),
                format!("id sorgente duplicato: `{id}`"),
                "il supervisor tiene l'ultima e scarta la prima, senza dirlo",
            ));
        }
        for (i, m) in topic_mappings(src).into_iter().enumerate() {
            // Trovato su Sandokan il 2026-09-07: una riga col topic vuoto fa
            // chiudere la connessione al broker (filtro a lunghezza zero =
            // errore di protocollo) e si porta dietro TUTTI gli altri topic
            // della sorgente. Nei log si legge solo «broken pipe».
            if m.topic.trim().is_empty() {
                out.push(Finding::err(
                    format!("project.sources[{id}].topics[{i}].topic"),
                    "riga senza topic".to_string(),
                    "togli la riga: il broker chiude la connessione appena riceve una \
                     sottoscrizione con un filtro vuoto, e muore l'intera sorgente — \
                     non solo questa riga",
                ));
            } else if m.tag.trim().is_empty() {
                out.push(Finding::warn(
                    format!("project.sources[{id}].topics[{i}].tag"),
                    format!("la riga sottoscrive `{}` ma non ha un tag", m.topic),
                    "scegli il tag di destinazione, oppure togli la riga: così si \
                     riceve e si butta",
                ));
            }
            if !m.tag.is_empty() && !per_id.contains_key(m.tag.as_str()) {
                out.push(Finding::err(
                    format!("project.sources[{id}].topics[{i}].tag"),
                    format!(
                        "la sorgente scrive nel tag `{}`, che non è dichiarato",
                        m.tag
                    ),
                    "dichiara il tag in project.tags, oppure correggi il riferimento: \
                     un mapping verso un tag inesistente riceve dati e li butta",
                ));
            }
            // La richiesta di stato (25-10-2026) si pubblica: un topic vuoto o
            // con caratteri jolly è un errore di protocollo, e il broker chiude
            // la connessione dell'intera sorgente. Il runtime la scarta, ma in
            // silenzio: qui lo si dice.
            if let Some(r) = &m.richiesta_stato {
                if !hmi_plugin_mqtt::pubblicabile(&r.topic) {
                    out.push(Finding::err(
                        format!("project.sources[{id}].topics[{i}].richiesta_stato.topic"),
                        format!(
                            "richiesta di stato su un topic non pubblicabile: `{}`",
                            r.topic
                        ),
                        "scrivi un topic senza `+` né `#` (per Zigbee2MQTT è `<topic>/get`), \
                         oppure togli la richiesta: il runtime non la manda",
                    ));
                }
            }
            let scrive = m.publish_topic.is_some();
            let e = mqtt_per_tag.entry(m.tag.as_str()).or_insert(false);
            *e = *e || scrive;
        }
        // Fase 0d (22-09-2026): il controllo «il tag mappato esiste» valeva
        // solo per MQTT. Per gli altri protocolli è un **avviso**: il runtime
        // crea la voce al primo dato e il progetto funziona, ma senza tipo,
        // scala né storico — e l'editor ora crea i tag al salvataggio, quindi
        // dall'IDE non dovrebbe più capitare; capita da YAML a mano o da git.
        for (percorso, tag) in mappature_tag(src) {
            // Un colore (11-10-2026) è un testo `#rrggbb`: su MQTT viaggia come
            // testo, su un registro o un nodo di un PLC non ha un posto.
            // The condition of the expected absence is read, not mapped: its
            // wrong type is told by `expected_absence_checks`, as a warning.
            if !matches!(src, SourceDef::Mqtt(_))
                && percorso != EXPECTED_ABSENCE_TAG
                && per_id.get(tag).is_some_and(|t| {
                    matches!(
                        hmi_core::TipoScalare::parse(&t.data_type),
                        Some(hmi_core::TipoScalare::Colore)
                    )
                })
            {
                out.push(Finding::err(
                    format!("project.sources[{id}].{percorso}"),
                    format!(
                        "la variabile `{tag}` è un colore: non si mappa su un protocollo di campo"
                    ),
                    "un colore vive nelle variabili interne (o in MQTT, come testo): \
                     togli la mappatura o cambia il tipo della variabile",
                ));
            }
            if !tag.is_empty() && !per_id.contains_key(tag) {
                out.push(Finding::warn(
                    format!("project.sources[{id}].{percorso}"),
                    format!("la sorgente mappa il tag `{tag}`, che non è dichiarato"),
                    "dichiara il tag in project.tags (nell'IDE basta salvare: le variabili \
                     referenziate si creano da sole), oppure correggi il riferimento",
                ));
            }
        }
    }

    // Allarmi.
    //
    // Un tag si aggancia a **un solo** allarme, che dentro ha i suoi livelli
    // (decisione del maintainer, 23-09-2026). Niente migrazione automatica:
    // «sono progetti di test/prova, basta correggere i template e non
    // permettermi di salvare un progetto riaperto se non correggo io gli
    // allarmi». Quindi questi due rilievi sono **errori**, non avvisi: un
    // progetto nel formato vecchio si apre e si legge — e gli allarmi
    // continuano a scattare, il runtime legge il vecchio campo — ma non si
    // salva finché qualcuno non lo converte.
    let mut alarm_per_tag: HashMap<&str, Vec<&str>> = HashMap::new();
    for a in &project.alarms {
        if !a.tag.is_empty() && !per_id.contains_key(a.tag.as_str()) {
            out.push(Finding::err(
                format!("project.alarms[{}].tag", a.id),
                format!("l'allarme osserva il tag `{}`, che non è dichiarato", a.tag),
                "un allarme su un tag inesistente non scatterà mai, e non lo dirà",
            ));
        }
        if !a.tag.is_empty() {
            alarm_per_tag.entry(a.tag.as_str()).or_default().push(&a.id);
        }

        if a.formato_vecchio() {
            out.push(Finding::err(
                format!("project.alarms[{}].condition", a.id),
                format!(
                    "l'allarme `{}` è nel formato vecchio (una `condition` sola invece dei `levels`)",
                    a.id
                ),
                "aprilo nella scheda Allarmi e ridichiara la condizione come livello: un allarme \
                 adesso ne ha più d'uno, e vince quello con la severità più alta",
            ));
        } else if a.levels.is_empty() {
            out.push(Finding::err(
                format!("project.alarms[{}].levels", a.id),
                format!("l'allarme `{}` non ha nessun livello", a.id),
                "senza condizioni non scatterà mai: aggiungi almeno un livello",
            ));
        }

        // Due livelli con la stessa severità (24-09-2026). Non è un errore —
        // le due soglie restano distinte finché una sola è vera, e il progetto
        // si salva — ma di solito è un refuso: chi voleva una scala ha
        // dimenticato di abbassare la gravità del primo. Sul pannello le due
        // soglie diventano indistinguibili, ed è lì che si paga.
        // Contate su un Vec e non su una mappa: `AlarmSeverity` non è `Hash`,
        // e i livelli di un allarme sono pochi. L'ordine è per gravità
        // decrescente, così l'avviso non cambia posto a ogni giro.
        let mut severita: Vec<AlarmSeverity> = a.levels.iter().map(|l| l.severity).collect();
        severita.sort_by_key(|s| std::cmp::Reverse(*s));
        let mut ripetute: Vec<(AlarmSeverity, usize)> = Vec::new();
        for s in severita {
            match ripetute.last_mut() {
                Some((prec, n)) if *prec == s => *n += 1,
                _ => ripetute.push((s, 1)),
            }
        }
        for (sev, n) in ripetute.into_iter().filter(|(_, n)| *n > 1) {
            out.push(Finding::warn(
                format!("project.alarms[{}].levels", a.id),
                format!("l'allarme `{}` ha {n} livelli con severità {sev:?}", a.id),
                "due soglie con la stessa gravità sono di solito un refuso: sul pannello si \
                 leggono uguali, e chi guarda non si accorge di essere passato alla peggiore. \
                 Dai al livello più alto una severità più alta. Se invece le vuoi così, quando \
                 sono vere insieme vince l'ultima dichiarata",
            ));
        }
    }
    for (tag, ids) in &alarm_per_tag {
        if ids.len() > 1 {
            out.push(Finding::err(
                format!("project.alarms[{}].tag", ids[0]),
                format!(
                    "il tag `{tag}` è osservato da {} allarmi ({}): adesso ne vuole uno solo",
                    ids.len(),
                    ids.join(", ")
                ),
                "uniscili in un allarme con più livelli — così scatta una riga sola con la                  severità giusta, invece di tre insieme per lo stesso fenomeno",
            ));
        }
    }

    // ── Script globali ───────────────────────────────────────────────────────
    //
    // Nessuno di questi rilievi impedisce un salvataggio: sono cose che il
    // runtime accetta e poi non fa, che è la forma peggiore. Uno script globale
    // che non parte mai non lascia traccia da nessuna parte — non c'è un errore,
    // non c'è una riga di log, non c'è un pulsante che diventi rosso.
    let mut visti_gs: HashSet<&str> = HashSet::new();
    for g in &project.global_scripts {
        let base = format!("project.global_scripts[{}]", g.id);

        if g.id.trim().is_empty() {
            out.push(Finding::err(
                "project.global_scripts[]",
                "uno script globale ha id vuoto",
                "l'id è la chiave con cui il supervisore lo indicizza e lo ferma",
            ));
        } else if !visti_gs.insert(g.id.as_str()) {
            out.push(Finding::err(
                format!("{base}.id"),
                format!("lo script globale `{}` è dichiarato due volte", g.id),
                "il supervisore ne avvia due con lo stesso nome: fermarne uno \
                 diventa ambiguo",
            ));
        }

        if g.code.trim().is_empty() && g.enabled {
            out.push(Finding::warn(
                format!("{base}.code"),
                "lo script è abilitato ma il corpo è vuoto",
                "verrà schedulato e non farà niente: metti del codice, oppure \
                 `enabled: false`",
            ));
        }

        // Il cap sui byte è imposto dal `PUT /api/project/functions`, ma **solo
        // per le funzioni**: sui `global_scripts` nessuno lo controlla. Qui si
        // dice, così l'asimmetria non resta invisibile.
        if g.code.len() > hmi_core::MAX_FUNCTION_CODE_BYTES {
            out.push(Finding::err(
                format!("{base}.code"),
                format!(
                    "il corpo è {} byte, oltre il tetto di {}",
                    g.code.len(),
                    hmi_core::MAX_FUNCTION_CODE_BYTES
                ),
                "è lo stesso tetto delle funzioni, e serve a non far gonfiare \
                 project.yaml: spezza lo script o spostane una parte in una funzione",
            ));
        }

        match &g.trigger {
            hmi_core::ScriptTrigger::Startup => {}
            hmi_core::ScriptTrigger::Interval {
                interval_s,
                interval_ms,
            } => {
                if interval_ms.is_none() && *interval_s == 0 {
                    out.push(Finding::err(
                        format!("{base}.trigger.interval_s"),
                        "un intervallo di 0 secondi",
                        "il supervisore girerebbe senza pause: metti almeno 1",
                    ));
                }
                if let Some(0) = interval_ms {
                    out.push(Finding::err(
                        format!("{base}.trigger.interval_ms"),
                        "un intervallo di 0 millisecondi",
                        "il supervisore girerebbe senza pause: metti almeno 50",
                    ));
                }
            }
            hmi_core::ScriptTrigger::TagChange { tag, edge } => {
                if !tag.is_empty() && !per_id.contains_key(tag.as_str()) {
                    out.push(Finding::err(
                        format!("{base}.trigger.tag"),
                        format!("lo script osserva il tag `{tag}`, che non è dichiarato"),
                        "non scatterà mai, e non lo dirà: dichiara il tag o correggi \
                         il riferimento",
                    ));
                }
                const EDGE: &[&str] = &["rising", "falling", "any"];
                if !EDGE.contains(&edge.as_str()) {
                    out.push(Finding::err(
                        format!("{base}.trigger.edge"),
                        format!("`{edge}` non è un fronte valido"),
                        "i valori sono \"rising\", \"falling\" e \"any\" (default)",
                    ));
                }
            }
            hmi_core::ScriptTrigger::Cron { schedule } => {
                for f in cron_rilievi(&base, schedule) {
                    out.push(f);
                }
            }
        }
    }

    let funzioni: HashSet<&str> = project.functions.iter().map(|f| f.name.as_str()).collect();

    // Pagine: nomi e id univoci, e ogni pagina è un bersaglio di navigazione.
    let mut nomi_pagina: HashSet<&str> = HashSet::new();
    let mut id_pagina: HashSet<&str> = HashSet::new();
    for p in pages {
        if !nomi_pagina.insert(p.name.as_str()) {
            out.push(Finding::err(
                format!("pages[{}]", p.name),
                format!("due pagine si chiamano `{}`", p.name),
                "il nome è il nome del file su disco: la seconda sovrascrive la prima",
            ));
        }
        id_pagina.insert(p.id.as_str());
    }

    for p in pages {
        let mut id_oggetti: HashSet<&str> = HashSet::new();
        for o in &p.objects {
            if !id_oggetti.insert(o.id.as_str()) {
                out.push(Finding::err(
                    format!("pages[{}].objects[{}]", p.name, o.id),
                    format!("due oggetti hanno lo stesso id `{}`", o.id),
                    "gli id devono essere univoci nella pagina: le pipe e i gruppi si \
                     ancorano per id, e con un doppione si ancorano al primo che capita",
                ));
            }
        }
        let ids: HashSet<&str> = p.objects.iter().map(|o| o.id.as_str()).collect();
        // T-52 — un oggetto portato interamente fuori dal foglio è parcheggiato:
        // resta nel file ma non viene disegnato, quindi i suoi rilievi semantici
        // (tag inesistente, `target_page` che non risolve, funzione mancante)
        // parlerebbero di qualcosa che non c'è. Si spegne quel pacco e basta:
        // gli **id duplicati** restano accesi, nel ciclo qui sopra, perché un id
        // doppio rompe l'ancoraggio delle pipe che sono rimaste dentro.
        //
        // Il controllo sta **prima** della chiamata e non dentro
        // `controlla_oggetto`, che comincia con un `serde_json::to_value(o)`:
        // è l'operazione costosa, e su una pagina con molti oggetti parcheggiati
        // si pagherebbe per niente.
        let mut fuori = 0usize;
        for o in &p.objects {
            if o.is_off_page(p) {
                fuori += 1;
                continue;
            }
            controlla_oggetto(
                &mut out,
                p,
                o,
                &tipi,
                &enums,
                &per_id,
                &ids,
                &id_pagina,
                &nomi_pagina,
                &funzioni,
                &mqtt_per_tag,
                &bocche_prj,
            );
        }
        simboli_sovrapposti(&mut out, p);
        // Lo sfondo da variabile (11-10-2026): la variabile esiste ed è un colore.
        if let Some(tag) = p.background_tag.as_deref().filter(|t| !t.trim().is_empty()) {
            match per_id.get(tag) {
                None => out.push(Finding::err(
                    format!("pages[{}].background_tag", p.name),
                    format!("la variabile `{tag}` non è dichiarata"),
                    "dichiarala come `color`, oppure correggi il nome",
                )),
                Some(td)
                    if !matches!(
                        hmi_core::TipoScalare::parse(&td.data_type),
                        Some(hmi_core::TipoScalare::Colore)
                    ) =>
                {
                    out.push(Finding::warn(
                        format!("pages[{}].background_tag", p.name),
                        format!("la variabile `{tag}` è `{}`, non `color`", td.data_type),
                        "lo sfondo cambia solo quando il valore è un colore #rrggbb: \
                         dichiarala `color`",
                    ))
                }
                Some(_) => {}
            }
        }
        // Rischio R8 — e la ragione per cui questo avviso esiste. Rimpicciolire
        // una pagina, o aggiornare un progetto disegnato quando il fuori pagina
        // non voleva dire niente, disabilita in silenzio tutto quello che resta
        // oltre il bordo. Un avviso **per pagina**, col numero: nessun rilievo
        // per-oggetto, che sarebbe l'inizio di una famiglia intera di controlli
        // geometrici che il validatore non ha mai fatto (Q39).
        if fuori > 0 {
            out.push(Finding::warn(
                format!("pages[{}]", p.name),
                if fuori == 1 {
                    "un oggetto è interamente fuori dal foglio e non verrà disegnato".to_string()
                } else {
                    format!("{fuori} oggetti sono interamente fuori dal foglio e non verranno disegnati")
                },
                "restano nel file e si rivedono in editor, in grigio: trascinali dentro il bordo \
                 tratteggiato per riattivarli, o allarga la pagina. Se li hai messi lì apposta \
                 per toglierli dalla grafica, va bene così"));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
/// I rilievi su un'espressione cron di uno script globale.
///
/// # Il guasto che questa funzione esiste per cogliere
///
/// `global_scripts::parse_cron` accetta **cinque** campi, e per ciascuno solo
/// `*` oppure una lista di interi separati da virgola. Non ci sono passi
/// (`*/5`) e non ci sono intervalli (`1-5`): `parse_field` fa
/// `filter_map(parse::<u8>)`, quindi un campo che non capisce non è un errore —
/// diventa un **insieme vuoto**, e un insieme vuoto non combacia con nessun
/// minuto. Lo script viene schedulato regolarmente e non parte mai.
///
/// Non c'è niente che lo segnali: nessun errore all'avvio, nessuna riga di log,
/// nessuna spia. `*/5 * * * *` è la prima cosa che chiunque scriverebbe per
/// «ogni cinque minuti», ed è precisamente il caso che tace.
///
/// Vedi `docs/OPEN_QUESTIONS.md` Q34: se il parser debba imparare passi e
/// intervalli, o se il limite vada solo documentato, è una decisione del
/// maintainer. Finché non è presa, il validatore lo dice.
/// I rilievi su un'espressione cron. **Non** reimplementa le regole: le chiede
/// a `crate::cron`, che è lo stesso parser che poi schedula.
///
/// Prima erano due elenchi. Questo, fino al 2026-09-03, diceva «questo cron non
/// capisce né i passi (`*/n`) né gli intervalli (`n-m`)» e suggeriva di
/// scrivere i dodici minuti a mano: era vero, ed è diventato falso nel momento
/// in cui il parser li ha imparati. Un validatore che mente su cosa il runtime
/// accetta è peggio di nessun validatore, perché fa riscrivere codice che
/// andava bene.
/// I report programmati (P3, 26-10-2026): id unici e sicuri (diventano una
/// cartella), cron leggibile, tag che esistono, formati conosciuti, qualcosa
/// da riportare.
/// Le regole IA del progetto troppo lunghe (04-11-2026): entrano in ogni
/// chiamata al modello, e un testo di pagine intere costa a ogni messaggio.
/// The names of the files in the project's `images/`.
pub fn project_image_names(project_dir: &std::path::Path) -> HashSet<String> {
    std::fs::read_dir(crate::router::images_dir_at(project_dir))
        .map(|d| {
            d.flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// A project symbol that names a photo not in `images/` (plan
/// `2026-11-21-simboli-fase-3-foto`): the symbol is drawn without it, on the
/// web and on the panel. A warning, not an error: the rest of the symbol is
/// there.
pub fn symbol_photo_findings(project: &Project, images: &HashSet<String>) -> Vec<Finding> {
    let mut out = Vec::new();
    for d in &project.simboli {
        let Ok(c) = hmi_core::simboli_prj::compila(d) else {
            continue;
        };
        for name in c.voce["images"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !images.contains(name) {
                out.push(Finding::warn(
                    format!("project.simboli[{}]", d.slug),
                    format!(
                        "the symbol «{}» uses the photo «{name}», which is not among the project's images: it is drawn without it",
                        d.it
                    ),
                    "upload the photo with that name (Risorse → Immagini), or choose another one in the symbol editor",
                ));
            }
        }
    }
    out
}

pub fn rilievi_regole_ia(project: &Project) -> Vec<Finding> {
    let Some(r) = project.ai.as_ref() else {
        return Vec::new();
    };
    r.troppo_lunghi()
        .into_iter()
        .map(|(campo, n)| {
            Finding::err(
                format!("ai.{campo}"),
                format!(
                    "la regola IA «{campo}» è lunga {n} caratteri: il massimo è {}",
                    hmi_core::project::REGOLE_IA_MAX
                ),
                "accorciala: entra in ogni chiamata al modello, e costa a ogni messaggio",
            )
        })
        .collect()
}

/// The ports of the custom symbols (`view_box` and `ports`, plan
/// 2026-11-10-assistente-secondo-giro, G3): they must be inside the drawing
/// and have ids of their own, or a pipe would attach in the wrong place on
/// both engines.
///
/// Only what cannot be placed is an error (`free_symbol::check_ports`), for a
/// symbol written by hand too; the `PUT` of the custom symbols refuses
/// exactly these (`router::custom_symbol_ports_errors`). Ports the engines
/// ignore — no size of the drawing, or not a positive one — are a warning.
pub fn custom_symbol_ports_findings(project: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for symbol in &project.custom_symbols {
        if symbol.ports.as_deref().is_none_or(|p| p.is_empty()) {
            continue;
        }
        let base = format!("project.custom_symbols[{}]", symbol.id);
        let Some((view_box, ports)) = symbol.ports_with_view_box() else {
            out.push(Finding::warn(
                format!("{base}.ports"),
                "the symbol has ports but no `view_box` (or not a positive one): the ports are \
                 ignored"
                    .to_string(),
                "add view_box: [w, h], the size of the drawing the ports are measured in",
            ));
            continue;
        };
        out.extend(
            hmi_core::free_symbol::check_ports(view_box, ports)
                .into_iter()
                .map(|e| {
                    Finding::err(
                        format!("{base}.ports"),
                        e,
                        "a pipe attached to this port would end in the wrong place",
                    )
                }),
        );
    }
    out
}

/// The findings of the reports. `known` says if a tag id exists: `semantic`
/// gives its full index (instance leaves and `energy.*` totals included).
pub fn rilievi_report(project: &Project, known: impl Fn(&str) -> bool) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut visti = HashSet::new();
    for r in &project.reports {
        let base = format!("project.reports[{}]", r.id);
        if !crate::report::file_sicuro(&r.id) || r.id.trim().is_empty() {
            out.push(Finding::err(
                format!("{base}.id"),
                format!("id di report non valido: `{}`", r.id),
                "l'id diventa il nome di una cartella: lettere, cifre, `-` e `_`",
            ));
        }
        if !visti.insert(r.id.as_str()) {
            out.push(Finding::err(
                format!("{base}.id"),
                format!("report `{}` ripetuto", r.id),
                "due report con lo stesso id scriverebbero nella stessa cartella",
            ));
        }
        let (_, problemi) = crate::cron::analizza(r.cron());
        for p in problemi {
            match p.gravita {
                crate::cron::Gravita::Errore => out.push(Finding::err(
                    format!("{base}.quando"),
                    format!("{} — il report NON partirebbe", p.messaggio),
                    p.suggerimento,
                )),
                crate::cron::Gravita::Avviso => out.push(Finding::warn(
                    format!("{base}.quando"),
                    p.messaggio,
                    p.suggerimento,
                )),
            }
        }
        if r.sections.is_empty() && r.tags.is_empty() && !r.allarmi {
            out.push(Finding::warn(
                format!("{base}.tags"),
                "il report non ha né tag né allarmi",
                "senza niente da riportare, partirebbe un file vuoto",
            ));
        }
        // A tag without history gives an empty row and no error at run time
        // (15-12-2026, seen on the validator: `p11.pv_w`). Only the plain
        // tags of the project are checked: a leaf of an instance and an
        // `energy.*` total have their own rules.
        for t in r.all_tags() {
            if project.tags.iter().any(|x| x.id == t && !x.history) {
                out.push(Finding::warn(
                    format!("{base}.history[{t}]"),
                    format!("il tag `{t}` non ha lo storico"),
                    "il report legge lo storico: senza `history: true` sul tag la sua riga resta vuota",
                ));
            }
        }
        // The sections (15-12-2026, plan 2026-12-15-report-a-sezioni).
        for (i, sec) in r.sections.iter().enumerate() {
            let at = format!("{base}.sections[{i}]");
            for t in sec.tags() {
                if !known(t) {
                    out.push(Finding::err(
                        at.clone(),
                        format!("il tag `{t}` non è dichiarato"),
                        "nel report resterebbe una riga vuota: correggi il riferimento o toglilo",
                    ));
                }
            }
            match sec {
                hmi_core::ReportSection::Summary { rows, .. } => {
                    for (j, row) in rows.iter().enumerate() {
                        if row.measure.needs_threshold() && row.threshold.is_none() {
                            out.push(Finding::err(
                                format!("{at}.rows[{j}].threshold"),
                                format!(
                                    "la misura della riga sul tag `{}` vuole una soglia",
                                    row.tag
                                ),
                                "aggiungi `threshold`: senza, la riga resta vuota",
                            ));
                        }
                    }
                    if rows.is_empty() {
                        out.push(Finding::warn(
                            format!("{at}.rows"),
                            "la sezione riepilogo non ha righe",
                            "nel report resterebbe una tabella vuota",
                        ));
                    }
                }
                hmi_core::ReportSection::Statistics { tags, .. }
                | hmi_core::ReportSection::Chart { tags, .. }
                | hmi_core::ReportSection::Table { tags, .. } => {
                    if tags.is_empty() {
                        out.push(Finding::warn(
                            format!("{at}.tags"),
                            "la sezione non ha tag",
                            "nel report resterebbe una tabella vuota",
                        ));
                    }
                }
                hmi_core::ReportSection::Energy { .. } => {
                    if project.energy.is_none() {
                        out.push(Finding::warn(
                            at.clone(),
                            "la sezione energia non ha una sezione `energy` nel progetto",
                            "configura l'energia del progetto, o togli la sezione dal report",
                        ));
                    }
                }
                hmi_core::ReportSection::Alarms { .. } | hmi_core::ReportSection::Text { .. } => {}
            }
        }
        if let Some(look) = &r.look {
            if !look.orientation.is_empty()
                && look.orientation != "portrait"
                && look.orientation != "landscape"
            {
                out.push(Finding::err(
                    format!("{base}.look.orientation"),
                    format!("orientamento `{}` sconosciuto", look.orientation),
                    "gli orientamenti sono `portrait` e `landscape`",
                ));
            }
            if !look.accent_color.is_empty() && !colore_esadecimale(&look.accent_color) {
                out.push(Finding::err(
                    format!("{base}.look.accent_color"),
                    format!("colore `{}` non valido", look.accent_color),
                    "il colore si scrive `#rrggbb`",
                ));
            }
        }
        for (i, t) in r.tags.iter().enumerate() {
            if !known(t.as_str()) {
                out.push(Finding::err(
                    format!("{base}.tags[{i}]"),
                    format!("il tag `{t}` non è dichiarato"),
                    "nel report resterebbe una riga vuota: correggi il riferimento o toglilo",
                ));
            }
        }
        for f in &r.formati {
            if f != "pdf" && f != "xlsx" {
                out.push(Finding::err(
                    format!("{base}.formati"),
                    format!("formato `{f}` sconosciuto"),
                    "i formati sono `pdf` e `xlsx`",
                ));
            }
        }
    }
    out
}

/// `#rrggbb`.
fn colore_esadecimale(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

fn cron_rilievi(base: &str, schedule: &str) -> Vec<Finding> {
    let campo = format!("{base}.trigger.schedule");
    let (_, problemi) = crate::cron::analizza(schedule);
    problemi
        .into_iter()
        .map(|p| {
            let messaggio = p.messaggio;
            match p.gravita {
                // La conseguenza va detta a lettere: un cron che non si capisce
                // non è un dettaglio di stile, è uno script che non parte.
                crate::cron::Gravita::Errore => Finding::err(
                    campo.clone(),
                    format!("{messaggio} — lo script NON verrebbe schedulato"),
                    p.suggerimento,
                ),
                crate::cron::Gravita::Avviso => {
                    Finding::warn(campo.clone(), messaggio, p.suggerimento)
                }
            }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
/// `font_family` è un id dell'elenco dei font, un alias, o il primo nome di una
/// pila CSS che lo è (`tests/fixtures/font.json`, la stessa tabella del browser e
/// del pannello).
fn font_conosciuto(ff: &str) -> bool {
    static ELENCO: std::sync::OnceLock<(HashSet<String>, HashSet<String>)> =
        std::sync::OnceLock::new();
    let (ids, alias) = ELENCO.get_or_init(|| {
        let v: Value = serde_json::from_str(include_str!("../../../../tests/fixtures/font.json"))
            .expect("tests/fixtures/font.json non si legge");
        let ids = v["famiglie"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["id"].as_str().map(str::to_owned))
            .collect();
        let alias = v["alias"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, _)| k.clone())
            .collect();
        (ids, alias)
    });
    let primo = ff
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(|c| c == '\'' || c == '"')
        .to_lowercase();
    ids.contains(&primo) || alias.contains(&primo)
}

/// Due simboli che si coprono per più di un quarto del più piccolo
/// (03-11-2026, piano 2026-11-03-assistente-genera-simboli-e-sinottici).
///
/// Nessun motore lo impedisce, e su una pagina composta da un assistente è il
/// difetto più probabile: le coordinate sono assolute, e il modello le scrive
/// senza vedere. Un avviso, non un errore: un simbolo sopra un altro può
/// essere voluto (una spia sopra un quadro), ma va guardato.
fn simboli_sovrapposti(out: &mut Vec<Finding>, page: &SynopticPage) {
    let simboli: Vec<&SynopticObject> = page
        .objects
        .iter()
        .filter(|o| o.obj_type == "symbol" && !o.is_off_page(page))
        .collect();
    let riquadro =
        |o: &SynopticObject| (o.x, o.y, o.width.unwrap_or(80.0), o.height.unwrap_or(80.0));
    for (i, a) in simboli.iter().enumerate() {
        for b in &simboli[i + 1..] {
            let (ax, ay, aw, ah) = riquadro(a);
            let (bx, by, bw, bh) = riquadro(b);
            let w = (ax + aw).min(bx + bw) - ax.max(bx);
            let h = (ay + ah).min(by + bh) - ay.max(by);
            if w <= 0.0 || h <= 0.0 {
                continue;
            }
            let minore = (aw * ah).min(bw * bh);
            if minore > 0.0 && w * h > minore * 0.25 {
                out.push(Finding::warn(
                    format!("pages[{}].objects[{}]", page.name, b.id),
                    format!(
                        "il simbolo `{}` copre `{}` per il {:.0}%",
                        b.id,
                        a.id,
                        100.0 * w * h / minore
                    ),
                    "spostane uno: due macchine una sopra l'altra non si leggono",
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn controlla_oggetto(
    out: &mut Vec<Finding>,
    page: &SynopticPage,
    o: &SynopticObject,
    tipi: &HashSet<&str>,
    enums: &HashMap<&str, &[&str]>,
    tags: &HashMap<&str, &hmi_core::TagDef>,
    ids_pagina: &HashSet<&str>,
    id_pagine: &HashSet<&str>,
    nomi_pagine: &HashSet<&str>,
    funzioni: &HashSet<&str>,
    mqtt_scrivibile: &HashMap<&str, bool>,
    bocche_prj: &HashMap<String, Vec<String>>,
) {
    let base = format!("pages[{}].objects[{}]", page.name, o.id);
    let t = o.obj_type.as_str();

    if !tipi.contains(t) {
        out.push(Finding::err(
            format!("{base}.type"),
            format!("`{t}` non è un tipo di oggetto conosciuto"),
            "l'editor non lo disegnerà affatto: i tipi validi sono quelli dello schema",
        ));
        return; // senza il tipo, le regole che dipendono dal tipo non dicono niente
    }

    // Lo slider (revisione, fase 1, 30-10-2026): con `min >= max` o un passo
    // non positivo la traccia non ha posizioni, e su LVGL il numero di passi
    // diventa una divisione per zero. Una deadband negativa non filtra niente.
    if t == "slider" {
        let (min, max) = (o.min.unwrap_or(0.0), o.max.unwrap_or(100.0));
        if min >= max {
            out.push(Finding::err(
                format!("{base}.max"),
                format!("lo slider va da {min} a {max}: il massimo deve stare sopra il minimo"),
                "correggi `min` o `max`",
            ));
        }
        if let Some(step) = o.step.filter(|s| s.is_nan() || *s <= 0.0) {
            out.push(Finding::err(
                format!("{base}.step"),
                format!("il passo dello slider è {step}: deve essere maggiore di zero"),
                "togli `step` (vale 1) o scrivine uno positivo",
            ));
        }
        // La molla (fase 6) scrive di continuo mentre si tiene: con una
        // conferma o una password a ogni scrittura la leva non si usa.
        if o.slider_rest_value.is_some()
            && (o.require_confirm == Some(true) || o.critical == Some(true))
        {
            out.push(Finding::err(
                format!("{base}.slider_rest_value"),
                "uno slider a molla non può chiedere conferma: la chiederebbe a ogni scrittura mentre lo si tiene",
                "togli la molla, o togli `require_confirm` e `critical`",
            ));
        }
        if let Some(db) = o.write_deadband.filter(|d| *d < 0.0) {
            out.push(Finding::err(
                format!("{base}.write_deadband"),
                format!("la deadband di scrittura è {db}: non può essere negativa"),
                "togli `write_deadband` o scrivi 0 o più",
            ));
        }
    }

    // Un font che non è nell'elenco (18-10-2026): il browser lo cerca fra i
    // suoi, il pannello LVGL disegna in Sans. Gli alias si riconducono da soli
    // all'apertura nell'IDE, quindi qui arrivano solo i nomi sconosciuti.
    if let Some(ff) = o.font_family.as_deref().filter(|s| !s.trim().is_empty()) {
        if !font_conosciuto(ff) {
            out.push(Finding::warn(
                format!("{base}.font_family"),
                format!("il font `{ff}` non è nell'elenco dei font di ClearHMI"),
                "vale solo nel browser, e solo se c'è: il pannello lo disegna in Sans. Scegline uno \
                 dell'elenco (Sans, Mono, Serif, 7 e 14 segmenti, matrice di punti)",
            ));
        }
    }

    // Il JSON dell'oggetto: serve per le regole generiche sui campi.
    let json = serde_json::to_value(o).unwrap_or(Value::Null);
    let map = json.as_object();

    // Valori fuori dagli insiemi chiusi. 29 enum coperti da una regola sola.
    if let Some(map) = map {
        for (k, v) in map {
            let Some(s) = v.as_str() else { continue };
            let Some(validi) = enums.get(k.as_str()) else {
                continue;
            };
            // Un simbolo custom del progetto non è nell'elenco chiuso (lo
            // dichiara il progetto, non lo schema): fino al 14-10-2026 ogni
            // `custom:` era segnalato come valore non ammesso.
            if k == "symbol_id" && s.starts_with("custom:") {
                continue;
            }
            // Un simbolo disegnato nel progetto: deve esserci, e compilare.
            if k == "symbol_id" && s.starts_with("prj:") {
                if !bocche_prj.contains_key(s) {
                    out.push(Finding::err(
                        format!("{base}.{k}"),
                        format!("il simbolo del progetto `{s}` non c'è (o non compila)"),
                        "i simboli `prj:` stanno in project.simboli: il disegno resterebbe un segnaposto",
                    ));
                }
                continue;
            }
            if !validi.contains(&s) {
                out.push(Finding::err(
                    format!("{base}.{k}"),
                    format!("`{s}` non è un valore ammesso per `{k}`"),
                    format!("i valori sono: {}", validi.join(", ")),
                ));
            }
        }
    }

    // Riferimenti a tag.
    if let Some(map) = map {
        for campo in CAMPI_TAG {
            let Some(v) = map.get(*campo).and_then(Value::as_str) else {
                continue;
            };
            if v.is_empty() || e_segnaposto(v) {
                continue;
            }
            if !tags.contains_key(v) {
                out.push(Finding::err(
                    format!("{base}.{campo}"),
                    format!("il tag `{v}` non è dichiarato nel progetto"),
                    "dichiaralo in project.tags oppure usa un tag esistente: un oggetto \
                     legato a un tag inesistente resta fermo e non dice perché",
                ));
            }
        }
    }
    for extra in o.extra_tags.iter().flatten() {
        if !extra.is_empty() && !e_segnaposto(extra) && !tags.contains_key(extra.as_str()) {
            out.push(Finding::err(
                format!("{base}.extra_tags"),
                format!("il tag `{extra}` non è dichiarato nel progetto"),
                "ogni traccia in più deve puntare a un tag che esiste",
            ));
        }
    }

    // Le stesse serie, ma dentro una collezione (0a): un tag inesistente in
    // trend_tags/xy_series/table_rows/bar_series/pie_slices restava piatto e
    // non diceva perché.
    if let Some(map) = map {
        for (campo, sotto_campi) in CAMPI_TAG_COLLEZIONE {
            let Some(voci) = map.get(*campo).and_then(Value::as_array) else {
                continue;
            };
            for (i, voce) in voci.iter().enumerate() {
                for sotto in *sotto_campi {
                    let Some(v) = voce.get(*sotto).and_then(Value::as_str) else {
                        continue;
                    };
                    if !tag_riferimento_valido(v, tags) {
                        out.push(Finding::err(
                            format!("{base}.{campo}[{i}].{sotto}"),
                            format!("il tag `{v}` non è dichiarato nel progetto"),
                            "dichiaralo in project.tags oppure usa un tag esistente: una \
                             serie legata a un tag inesistente resta piatta e non dice perché",
                        ));
                    }
                }
            }
        }

        // The live parts bound in the page (`symbol_parts`, 19-11-2026, plan
        // 2026-11-19-animazioni-dei-simboli): `{tag?, value?, min?, max?}` per
        // part. Until today neither their tags nor anything else was checked.
        if let Some(parts) = map.get("symbol_parts").and_then(Value::as_object) {
            for (id, l) in parts {
                let at = format!("{base}.symbol_parts.{id}");
                let tag = l
                    .get("tag")
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty());
                if let Some(t) = tag {
                    if !tag_riferimento_valido(t, tags) {
                        out.push(Finding::err(
                            format!("{at}.tag"),
                            format!("il tag `{t}` non è dichiarato nel progetto"),
                            "declare it in project.tags or use an existing tag: a part bound to a \
                             missing tag stays as drawn and doesn't say why",
                        ));
                    }
                }
                match l.get("value") {
                    None
                    | Some(Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)) => {}
                    Some(_) => out.push(Finding::err(
                        format!("{at}.value"),
                        "the fixed value of a part is yes/no, a number or a text",
                        "a list or an object never matches: the part would stay as drawn",
                    )),
                }
                if tag.is_some() && l.get("value").is_some_and(|v| !v.is_null()) {
                    out.push(Finding::warn(
                        format!("{at}.value"),
                        "the part has both a tag and a fixed value: the tag wins",
                        "keep one: the fixed value is never used while the tag is there",
                    ));
                }
                let n = |k: &str| l.get(k).and_then(Value::as_f64);
                if let (Some(lo), Some(hi)) = (n("min"), n("max")) {
                    if lo == hi {
                        out.push(Finding::warn(
                            format!("{at}.max"),
                            "the scale of the part starts and ends at the same value",
                            "with min equal to max the part stays as drawn",
                        ));
                    }
                }
            }
        }

        // `bindings`: `{campo: "tag_id"}` (forma storica) oppure
        // `{campo: {tag: "tag_id", ...}}` (BindingSpec). `{expr: "..."}` non è
        // controllato: le dipendenze sono dentro una stringa di espressione,
        // non un id nudo — stesso limite dichiarato per script e funzioni
        // Python in `editor/src/search/tagUsage.ts`.
        if let Some(bindings) = map.get("bindings").and_then(Value::as_object) {
            for (campo, v) in bindings {
                let id = v.as_str().or_else(|| {
                    v.as_object()
                        .and_then(|o| o.get("tag"))
                        .and_then(Value::as_str)
                });
                let Some(id) = id else { continue };
                if !tag_riferimento_valido(id, tags) {
                    out.push(Finding::err(
                        format!("{base}.bindings.{campo}"),
                        format!("il tag `{id}` non è dichiarato nel progetto"),
                        "dichiaralo in project.tags oppure usa un tag esistente: un binding \
                         legato a un tag inesistente resta fermo e non dice perché",
                    ));
                }
            }
        }
    }

    // Il valore SCRITTO deve stare nel tipo del tag. Il server non lo fa
    // rispettare (Q27): se non lo diciamo qui non lo dice nessuno, e un
    // `write_value: 'true'` su un tag bool funziona per caso finché smette.
    //
    // Scrivere e confrontare non sono la stessa cosa, e all'inizio li avevo
    // messi insieme — sbagliando. Questi quattro campi finiscono in
    // `PUT /api/tags` (per la checkbox: `guardedWrite`, SvgCanvas.tsx:4276);
    // `on_value` no, e sta nel blocco dopo.
    let tag_def = o.tag.as_deref().and_then(|id| tags.get(id)).copied();
    // Un simbolo che comanda scrive `command_tag`, non `tag` (che sul simbolo è
    // la qualità): i valori da scrivere si misurano su quello.
    let simbolo_comanda = t == "symbol"
        && (o.command_tag.is_some() || o.assegnazioni.as_ref().is_some_and(|a| !a.is_empty()));
    let (campo_scritto, tag_scritto) = if t == "symbol" {
        ("command_tag", o.command_tag.as_deref())
    } else {
        ("tag", o.tag.as_deref())
    };
    let tag_scritto_def = tag_scritto.and_then(|id| tags.get(id)).copied();
    for (campo, valore) in [
        ("write_value", &o.write_value),
        ("release_value", &o.release_value),
        ("checked_value", &o.checked_value),
        ("unchecked_value", &o.unchecked_value),
    ] {
        let (Some(v), Some(td)) = (valore.as_ref(), tag_scritto_def) else {
            continue;
        };
        let tipo_scrittura = td.write_data_type.as_deref().unwrap_or(&td.data_type);
        if let Some(msg) = incompatibile(v, tipo_scrittura) {
            out.push(Finding::err(
                format!("{base}.{campo}"),
                format!(
                    "{msg} ma il tag `{}` è dichiarato `{}`",
                    td.id, tipo_scrittura
                ),
                atteso_per(tipo_scrittura),
            ));
        }
    }

    // Le assegnazioni di un bottone (11-10-2026): ogni variabile esiste e ogni
    // valore sta nel suo tipo — stessa regola di `write_value`, per riga.
    for (i, a) in o.assegnazioni.iter().flatten().enumerate() {
        let dove = format!("{base}.assegnazioni[{i}]");
        if a.tag.trim().is_empty() {
            out.push(Finding::err(
                format!("{dove}.tag"),
                "un'assegnazione senza variabile",
                "scegli la variabile, oppure togli la riga",
            ));
            continue;
        }
        let Some(td) = tags.get(a.tag.as_str()).copied() else {
            out.push(Finding::err(
                format!("{dove}.tag"),
                format!("la variabile `{}` non è dichiarata", a.tag),
                "dichiarala in project.tags, oppure correggi il nome",
            ));
            continue;
        };
        let tipo_scrittura = td.write_data_type.as_deref().unwrap_or(&td.data_type);
        if let Some(msg) = incompatibile(&a.valore, tipo_scrittura) {
            out.push(Finding::err(
                format!("{dove}.valore"),
                format!(
                    "{msg} ma la variabile `{}` è dichiarata `{}`",
                    td.id, tipo_scrittura
                ),
                atteso_per(tipo_scrittura),
            ));
        }
    }

    // `on_value` invece CONFRONTA, e il confronto è bimodale per progetto: con
    // un booleano i due motori confrontano booleani, con una stringa
    // confrontano stringhe (`led_state` in lvgl_render.rs:2212, e il ramo
    // gemello in SvgCanvas.tsx:3690). Quindi `on_value: 'true'` su un tag bool
    // funziona davvero — nei modelli demo è così da sempre.
    //
    // Non è però quello che si voleva scrivere: regge perché i due motori
    // stringificano un bool allo stesso modo, non perché sia giusto. Avviso,
    // non errore: bocciarlo vorrebbe dire bocciare i nostri stessi modelli per
    // qualcosa che funziona.
    if let (Some(v), Some(td)) = (o.on_value.as_ref(), tag_def) {
        if td.data_type == "bool" && v.is_string() {
            out.push(Finding::warn(
                format!("{base}.on_value"),
                format!("`{}` è un tag bool ma il confronto è su una stringa", td.id),
                "scrivi `true` senza virgolette: funziona anche così, ma solo perché i due \
                 motori stringificano un booleano allo stesso modo",
            ));
        } else if let Some(msg) = incompatibile(v, &td.data_type) {
            out.push(Finding::warn(
                format!("{base}.on_value"),
                format!(
                    "{msg} ma il tag `{}` è dichiarato `{}`",
                    td.id, td.data_type
                ),
                "il confronto avverrà fra stringhe: assicurati che sia quello che vuoi",
            ));
        }
    }

    // Un comando verso un tag calcolato non arriva da nessuna parte.
    // Il simbolo che comanda segue le stesse regole, sul suo `command_tag`.
    let ha_assegnazioni = o.assegnazioni.as_ref().is_some_and(|a| !a.is_empty());
    // Un oggetto in sola lettura non comanda (30-10-2026): uno slider che mostra
    // una rampa calcolata è un indicatore, non un comando rifiutato.
    let solo_lettura = o.read_only == Some(true);
    if (INTERATTIVI.contains(&t) || simbolo_comanda) && !solo_lettura {
        match tag_scritto_def {
            Some(td) if td.is_computed() => out.push(Finding::err(
                format!("{base}.{campo_scritto}"),
                format!(
                    "`{}` è un tag calcolato ({}): le scritture su di esso vengono rifiutate",
                    td.id,
                    if td.is_derived() {
                        "ha un'espressione"
                    } else {
                        "ha un generatore attivo"
                    }
                ),
                "lega il comando al tag che il driver scrive davvero, non al calcolato",
            )),
            // Un bottone con un'azione predefinita (finestra, login, navigazione,
            // faceplate) fa già qualcosa: il tag non gli serve (18-10-2026). Lo
            // stesso vale per uno che chiama una funzione (07-11-2026: due avvisi
            // falsi sulla pagina «Collaudo 2.26» di CasaDemo).
            None if tag_scritto.unwrap_or("").is_empty()
                && !ha_assegnazioni
                && !(t == "button"
                    && (o.button_action.is_some()
                        || [&o.on_press_fn, &o.on_release_fn]
                            .iter()
                            .any(|f| f.as_deref().is_some_and(|n| !n.is_empty())))) =>
            {
                out.push(Finding::warn(
                    format!("{base}.{campo_scritto}"),
                    format!("un `{t}` senza tag non comanda niente"),
                    "indica il tag su cui scrivere",
                ))
            }
            _ => {}
        }
        // Il bersaglio: un comando MQTT senza canale di ritorno.
        if let Some(id) = tag_scritto {
            if mqtt_scrivibile.get(id) == Some(&false) {
                out.push(Finding::warn(
                    format!("{base}.{campo_scritto}"),
                    format!(
                        "il tag `{id}` arriva da MQTT ma il suo mapping non ha \
                             `publish_topic`: il comando resta dentro ClearHMI"
                    ),
                    "aggiungi `publish_topic` al mapping della sorgente, altrimenti il \
                     valore cambia sullo schermo e il device non lo sa",
                ));
            }
        }
    }

    // Navigazione verso una pagina che non c'è. Sedici pulsanti così nei due
    // modelli demo, il 2026-08-28: schermo nero e nessun messaggio.
    if let Some(target) = o.target_page.as_deref() {
        if !target.is_empty() && !id_pagine.contains(target) && !nomi_pagine.contains(target) {
            out.push(Finding::err(
                format!("{base}.target_page"),
                format!("la pagina `{target}` non esiste"),
                "premendo il pulsante lo schermo diventa nero, senza nessun messaggio: \
                 usa l'id di una pagina esistente",
            ));
        }
    }

    // Funzioni agganciate agli eventi.
    for (campo, nome) in [
        ("on_press_fn", &o.on_press_fn),
        ("on_release_fn", &o.on_release_fn),
    ] {
        let Some(n) = nome.as_deref() else { continue };
        if !n.is_empty() && !funzioni.contains(n) {
            out.push(Finding::err(
                format!("{base}.{campo}"),
                format!("la funzione `{n}` non esiste nel progetto"),
                "il gesto non farà niente: usa il nome di una funzione dichiarata",
            ));
        }
    }

    // Ancoraggi delle pipe.
    for (campo, riferimento) in [("from_obj_id", &o.from_obj_id), ("to_obj_id", &o.to_obj_id)] {
        let Some(r) = riferimento.as_deref() else {
            continue;
        };
        // Phase B4 point 4: `<instance>/<child>` joins a child of a faceplate
        // instance of this page. The child itself is checked against the
        // definition in `rilievi_figli_agganciati`, which reads the faceplates.
        let figlio_di_istanza = r.split_once('/').is_some_and(|(istanza, figlio)| {
            !figlio.is_empty()
                && page
                    .objects
                    .iter()
                    .any(|x| x.id == istanza && x.obj_type == "faceplate")
        });
        if !r.is_empty() && !ids_pagina.contains(r) && !figlio_di_istanza {
            out.push(Finding::err(
                format!("{base}.{campo}"),
                format!("l'oggetto `{r}` non esiste in questa pagina"),
                "la pipe finirà dove capita, di solito nell'angolo",
            ));
        }
    }

    // Phase B4 (02-12-2026): a branch on a pipe that hangs, through its own
    // ends, on this pipe again is a cycle. The panel and the IDE stop at a
    // depth limit and draw it crooked; here it is an error.
    if o.obj_type == "pipe" && tubo_in_ciclo(o, &page.objects) {
        out.push(Finding::err(
            format!("{base}.from_obj_id"),
            "il tubo è agganciato a un tubo che, attraverso i suoi capi, è agganciato a lui"
                .to_string(),
            "sgancia uno dei capi: un ramo deve partire da un tubo che non dipende da lui",
        ));
    }

    // La bocca a cui si aggancia un capo (15-10-2026): uno dei cinque punti del
    // riquadro, oppure una bocca che il simbolo ha davvero. Avviso, non errore:
    // un nome sconosciuto ricade sul centro, e il tubo si vede comunque.
    for (campo_obj, campo, porta) in [
        ("from_obj_id", "from_port", &o.from_port),
        ("to_obj_id", "to_port", &o.to_port),
    ] {
        let Some(porta) = porta.as_deref().filter(|p| !p.is_empty()) else {
            continue;
        };
        if ["top", "bottom", "left", "right", "center"].contains(&porta) {
            continue;
        }
        let rif = if campo_obj == "from_obj_id" {
            &o.from_obj_id
        } else {
            &o.to_obj_id
        };
        let bersaglio = rif
            .as_deref()
            .and_then(|id| page.objects.iter().find(|x| x.id == id));
        // A child of a faceplate: `rilievi_figli_agganciati` checks its port.
        if rif.as_deref().is_some_and(|id| id.contains('/')) {
            continue;
        }
        // Phase B4 (02-12-2026): `at:<t>` is a place along another pipe.
        if porta.starts_with(hmi_core::tubazioni::PORTA_LUNGO) {
            let su_tubo = bersaglio.is_some_and(|b| b.obj_type == "pipe");
            if !su_tubo || hmi_core::tubazioni::frazione_lungo(Some(porta)).is_none() {
                out.push(Finding::warn(
                    format!("{base}.{campo}"),
                    format!("`{porta}` vale solo su un altro tubo, con un numero da 0 a 1"),
                    "il capo resterà dove è scritto",
                ));
            }
            continue;
        }
        let sid = bersaglio
            .filter(|b| b.obj_type == "symbol")
            .and_then(|b| b.symbol_id.as_deref());
        let bocche: Vec<&str> = match sid {
            Some(sid)
                if sid.starts_with("prj:")
                    || sid.starts_with("custom:")
                    || bocche_prj.contains_key(sid) =>
            {
                bocche_prj
                    .get(sid)
                    .map(|v| v.iter().map(String::as_str).collect())
                    .unwrap_or_default()
            }
            Some(sid) => SYMBOL_PORTS
                .iter()
                .find(|(k, _)| *k == sid)
                .map(|(_, v)| v.to_vec())
                .unwrap_or_default(),
            None => Vec::new(),
        };
        if !bocche.contains(&porta) {
            let valide = if bocche.is_empty() {
                "top, bottom, left, right, center".to_string()
            } else {
                format!(
                    "{}, oppure top, bottom, left, right, center",
                    bocche.join(", ")
                )
            };
            out.push(Finding::warn(
                format!("{base}.{campo}"),
                format!("`{porta}` non è una bocca dell'oggetto agganciato"),
                format!("il capo ricade sul centro del riquadro: usa {valide}"),
            ));
        }
    }

    // `points` su una `line`: nessuno dei due motori lo legge. Difetto
    // introdotto e trovato lo stesso giorno, il 2026-08-31.
    if t == "line" && o.points.is_some() {
        out.push(Finding::err(
            format!("{base}.points"),
            "una `line` non legge `points`: nessun motore lo disegna",
            "una linea va da (x,y) a (x2,y2); per una spezzata c'è la `polyline` \
             (dal 26-09-2026; prima serviva una `pipe`)",
        ));
    }

    // Una polilinea con meno di due punti non si vede su nessun motore, e
    // non si riprende col mouse: è quasi sempre un disegno interrotto.
    if t == "polyline"
        && o.points
            .as_ref()
            .and_then(|p| p.as_array())
            .map_or(0, |a| a.len())
            < 2
    {
        out.push(Finding::warn(
            format!("{base}.points"),
            "una `polyline` con meno di due punti non si disegna",
            "aggiungi almeno due punti (`points: [{x, y}, {x, y}]`), o togli l'oggetto",
        ));
    }

    // Celle di griglia che non disegnano niente: il campo è `child`, non
    // `objects`. Le celle dei modelli demo erano vuote da mesi, anche nel browser.
    if let Some(celle) = o.grid_cells.as_ref().and_then(Value::as_array) {
        for (i, c) in celle.iter().enumerate() {
            let Some(cm) = c.as_object() else { continue };
            if cm.contains_key("objects") {
                out.push(Finding::err(
                    format!("{base}.grid_cells[{i}].objects"),
                    "`objects` non è un campo di una cella di griglia: la cella resta vuota",
                    "il campo è `child`, e contiene UN oggetto",
                ));
            }
            // # La cella stessa, e ciò che contiene — prima nessuno le guardava
            //
            // Il ciclo che chiama questa funzione scorre `SynopticPage.objects`,
            // cioè il primo livello. `visible_tag` è un campo della CELLA (non
            // del suo `child`); il `child` è un oggetto a tutti gli effetti —
            // con un `tag`, un `type`, un `on_press_fn`; `sub.a`/`sub.b` sono
            // sotto-celle, ricorsive senza limite di profondità (una cella
            // divisa può dividersi di nuovo). Tutti e tre vivono dentro un
            // `Value` opaco e non passavano da nessun controllo: un bottone in
            // una sotto-cella che punta a una funzione inesistente, o una
            // cella la cui visibilità dipende da un tag mai dichiarato, era
            // **muta**. Il gesto (o la visibilità) non fa niente e non dice
            // perché — `controlla_cella` fattorizza la discesa perché la
            // stessa forma (`visible_tag`/`child`/`sub`) vale sia per la cella
            // di primo livello sia per ogni sotto-cella.
            controlla_cella(
                out,
                &format!("{base}.grid_cells[{i}]"),
                c,
                page,
                tipi,
                enums,
                tags,
                ids_pagina,
                id_pagine,
                nomi_pagine,
                funzioni,
                mqtt_scrivibile,
                bocche_prj,
            );
        }
    }
}

/// Visita una cella di griglia o una sotto-cella (`GridCell`/`SubCellEntry`
/// lato TS: `visible_tag`, `child` — un oggetto vero — e `sub.a`/`sub.b`,
/// ricorsivi senza limite di profondità). Vedi il commento nel chiamante.
#[allow(clippy::too_many_arguments)]
fn controlla_cella(
    out: &mut Vec<Finding>,
    path: &str,
    cella: &Value,
    page: &SynopticPage,
    tipi: &HashSet<&str>,
    enums: &HashMap<&str, &[&str]>,
    tags: &HashMap<&str, &hmi_core::TagDef>,
    ids_pagina: &HashSet<&str>,
    id_pagine: &HashSet<&str>,
    nomi_pagine: &HashSet<&str>,
    funzioni: &HashSet<&str>,
    mqtt_scrivibile: &HashMap<&str, bool>,
    bocche_prj: &HashMap<String, Vec<String>>,
) {
    let Some(cm) = cella.as_object() else { return };

    if let Some(v) = cm.get("visible_tag").and_then(Value::as_str) {
        if !tag_riferimento_valido(v, tags) {
            out.push(Finding::err(
                format!("{path}.visible_tag"),
                format!("il tag `{v}` non è dichiarato nel progetto"),
                "dichiaralo in project.tags oppure usa un tag esistente: la cella resta \
                 sempre visibile (o sempre nascosta) e non dice perché",
            ));
        }
    }

    if let Some(child) = cm.get("child").filter(|c| !c.is_null()) {
        match serde_json::from_value::<SynopticObject>(child.clone()) {
            Ok(figlio) => controlla_oggetto(
                out,
                page,
                &figlio,
                tipi,
                enums,
                tags,
                ids_pagina,
                id_pagine,
                nomi_pagine,
                funzioni,
                mqtt_scrivibile,
                bocche_prj,
            ),
            Err(e) => out.push(Finding::warn(
                format!("{path}.child"),
                format!("il contenuto della cella non si legge come oggetto: {e}"),
                "la cella non disegnerà niente; controlla `type` e i campi obbligatori",
            )),
        }
    }

    if let Some(sub) = cm.get("sub").and_then(Value::as_object) {
        for lato in ["a", "b"] {
            if let Some(entry) = sub.get(lato) {
                controlla_cella(
                    out,
                    &format!("{path}.sub.{lato}"),
                    entry,
                    page,
                    tipi,
                    enums,
                    tags,
                    ids_pagina,
                    id_pagine,
                    nomi_pagine,
                    funzioni,
                    mqtt_scrivibile,
                    bocche_prj,
                );
            }
        }
    }
}

/// `None` se il valore sta nel tipo dichiarato, altrimenti cosa c'è invece.
fn incompatibile(v: &Value, data_type: &str) -> Option<String> {
    let descrizione = match v {
        Value::Bool(_) => "booleano",
        Value::String(_) => "stringa",
        Value::Number(n) if n.is_f64() && n.as_i64().is_none() => "numero con virgola",
        Value::Number(_) => "numero intero",
        Value::Null => return None,
        _ => "struttura",
    };
    // Per categoria del tipo (D5): un `u16` vuole un intero, un `f32` un
    // numero, un `datetime` un intero (ms) — il tipo che non si legge non
    // vincola, lo segnala già la regola sui tag.
    use hmi_core::Categoria;
    let ok = match hmi_core::TipoScalare::parse(data_type).map(|t| t.categoria()) {
        Some(Categoria::Bool) => v.is_boolean(),
        Some(Categoria::Intero) | Some(Categoria::Tempo) => v.as_i64().is_some(),
        Some(Categoria::Reale) => v.is_number(),
        Some(Categoria::Testo) => v.is_string(),
        Some(Categoria::Colore) => v
            .as_str()
            .is_some_and(|c| hmi_core::tipo::normalizza_colore(c).is_some()),
        None => true,
    };
    if ok {
        None
    } else {
        Some(format!("il valore è un {descrizione}"))
    }
}

fn atteso_per(data_type: &str) -> String {
    use hmi_core::Categoria;
    match hmi_core::TipoScalare::parse(data_type).map(|t| t.categoria()) {
        Some(Categoria::Bool) => {
            "scrivi `true` / `false` senza virgolette: in YAML `'true'` è una stringa, \
                   e un tag bool che contiene una stringa funziona per caso finché smette"
        }
        Some(Categoria::Intero) => "scrivi un intero senza virgolette",
        Some(Categoria::Tempo) => {
            "scrivi i millisecondi UTC dall'epoca, un intero senza virgolette"
        }
        Some(Categoria::Reale) => "scrivi un numero senza virgolette",
        Some(Categoria::Colore) => "scrivi un colore esadecimale, tra virgolette: '#1e293b'",
        _ => "scrivi una stringa",
    }
    .to_string()
}

/// I mapping tag↔topic di una sorgente, per le sole sorgenti che ne hanno.
/// Le altre varianti non entrano in queste regole e non fingiamo che lo facciano.
fn topic_mappings(src: &SourceDef) -> Vec<&TopicMapping> {
    match src {
        SourceDef::Mqtt(c) => c.topics.iter().collect(),
        _ => Vec::new(),
    }
}

fn mappature_modbus<'a>(
    devices: &'a [hmi_core::DispositivoModbus],
    registers: &'a [hmi_core::RegisterMapping],
    out: &mut Vec<(String, &'a str)>,
) {
    if devices.is_empty() {
        for (i, r) in registers.iter().enumerate() {
            out.push((format!("registers[{i}].tag"), r.tag.as_str()));
        }
    }
    for (d, dev) in devices.iter().enumerate() {
        for (i, r) in dev.registers.iter().enumerate() {
            out.push((format!("devices[{d}].registers[{i}].tag"), r.tag.as_str()));
        }
    }
}

/// Bus e dispositivi Modbus (04-10-2026): unit id unici nel bus, formato di
/// prima non mescolato al nuovo, una porta seriale aperta da un bus solo.
fn controlli_modbus<'a>(
    src: &'a SourceDef,
    id: &'a str,
    porte_rtu: &mut HashMap<&'a str, &'a str>,
    out: &mut Vec<Finding>,
) {
    let (devices, registers) = match src {
        SourceDef::ModbusTcp(c) => (&c.devices, &c.registers),
        SourceDef::ModbusRtu(c) => {
            if let Some(prima) = porte_rtu.insert(c.device.as_str(), id) {
                out.push(Finding::warn(
                    format!("project.sources[{id}].device"),
                    format!("la porta `{}` è anche della sorgente `{prima}`", c.device),
                    "una porta seriale si apre una volta sola: le due sorgenti si contendono la \
                     linea. Metti tutti gli slave come dispositivi di un solo bus",
                ));
            }
            (&c.devices, &c.registers)
        }
        _ => return,
    };
    // Il setup del modulo (configuratore, 25-10-2026): un valore va in un
    // registro a 16 bit, e un parametro ripetuto si scriverebbe due volte con
    // due valori — vincerebbe l'ultimo, senza che nessuno l'abbia deciso.
    for (d, dev) in devices.iter().enumerate() {
        let mut visti = std::collections::HashSet::new();
        for (i, p) in dev.setup.iter().enumerate() {
            let dove = format!("project.sources[{id}].devices[{d}].setup[{i}]");
            if !(-32768..=65535).contains(&p.valore) {
                out.push(Finding::err(
                    dove.clone(),
                    format!(
                        "`{}` = {}: non sta in un registro a 16 bit",
                        p.nome, p.valore
                    ),
                    "un parametro di configurazione è un registro holding: da -32768 a 65535",
                ));
            }
            if !visti.insert(p.nome.as_str()) {
                out.push(Finding::err(dove, format!("`{}` compare due volte nel setup", p.nome),
                    "tieni una voce sola: il runtime le scriverebbe tutte e due, e vincerebbe l'ultima"));
            }
        }
    }
    if !devices.is_empty() && !registers.is_empty() {
        out.push(Finding::warn(
            format!("project.sources[{id}].registers"),
            "la sorgente ha sia `devices` sia `registers` del formato di prima",
            "con `devices` i `registers` sulla sorgente sono ignorati: spostali in un \
             dispositivo, oppure toglili",
        ));
    }
    // Formato sul filo e bit (catalogo dei dispositivi, 04-10-2026).
    let mut righe: Vec<(String, &hmi_core::RegisterMapping)> = Vec::new();
    if devices.is_empty() {
        righe.extend(
            registers
                .iter()
                .enumerate()
                .map(|(i, r)| (format!("registers[{i}]"), r)),
        );
    }
    for (d, dev) in devices.iter().enumerate() {
        righe.extend(
            dev.registers
                .iter()
                .enumerate()
                .map(|(i, r)| (format!("devices[{d}].registers[{i}]"), r)),
        );
    }
    for (dove, r) in righe {
        let formato = r
            .formato
            .as_deref()
            .map(|f| (f, hmi_core::TipoScalare::parse(f)));
        if let Some((f, t)) = &formato {
            if !matches!(t, Some(t) if !matches!(t, hmi_core::TipoScalare::Stringa { .. } | hmi_core::TipoScalare::DateTime | hmi_core::TipoScalare::Colore))
            {
                out.push(Finding::err(
                    format!("project.sources[{id}].{dove}.formato"),
                    format!("formato `{f}` non è un tipo numerico"),
                    "usa un tipo scalare numerico: i16, u16, i32, u32, f32, i64, u64, f64",
                ));
            }
        }
        if let Some(b) = r.bit {
            if b > 15 {
                out.push(Finding::err(
                    format!("project.sources[{id}].{dove}.bit"),
                    format!("bit {b}: un registro ne ha 16, da 0 a 15"),
                    "correggi il numero del bit",
                ));
            }
            if r.area.a_bit() {
                out.push(Finding::err(
                    format!("project.sources[{id}].{dove}.bit"),
                    "`bit` su un'area a bit (coil, discrete)",
                    "`bit` estrae un bit da un registro: su coil e discrete ogni indirizzo è già un bit, toglilo",
                ));
            }
            if let Some((f, _)) = &formato {
                if !matches!(*f, "u16" | "i16") {
                    out.push(Finding::err(
                        format!("project.sources[{id}].{dove}.formato"),
                        format!("`bit` con formato `{f}`"),
                        "un bit si estrae da un registro a 16 bit: togli il formato o usa u16",
                    ));
                }
            }
        }
    }
    let mut visti = HashSet::new();
    for (d, dev) in devices.iter().enumerate() {
        if !visti.insert(dev.unit_id) {
            out.push(Finding::err(
                format!("project.sources[{id}].devices[{d}].unit_id"),
                format!("unit id {} ripetuto nello stesso bus", dev.unit_id),
                "due dispositivi con lo stesso indirizzo rispondono alla stessa richiesta: \
                 dai a ciascuno il suo unit id",
            ));
        }
    }
}

/// Le mappature (percorso, tag) delle sorgenti **non MQTT**: registri Modbus,
/// nodi OPC-UA (client e server), entità Home Assistant, tag S7 ed
/// EtherNet/IP, metriche Host. MQTT ha la sua regola sopra, con l'errore.
fn mappature_tag(src: &SourceDef) -> Vec<(String, &str)> {
    let mut out = Vec::new();
    match src {
        // Il percorso punta dove il registro sta davvero nel YAML: nel formato di
        // prima (`registers`) o dentro un dispositivo (`devices`). Stessa regola
        // di `dispositivi()`: con `devices` i campi di prima sono ignorati.
        SourceDef::ModbusTcp(c) => {
            mappature_modbus(&c.devices, &c.registers, &mut out);
            if let Some(t) = &c.host_tag {
                out.push(("host_tag".into(), t.as_str()));
            }
        }
        SourceDef::ModbusRtu(c) => mappature_modbus(&c.devices, &c.registers, &mut out),
        SourceDef::OpcUaClient(c) => {
            for (i, n) in c.nodes.iter().enumerate() {
                out.push((format!("nodes[{i}].tag"), n.tag.as_str()));
            }
        }
        SourceDef::OpcUaServer(c) => {
            for (i, n) in c.nodes.iter().enumerate() {
                out.push((format!("nodes[{i}].tag"), n.tag.as_str()));
            }
        }
        SourceDef::HomeAssistant(c) => {
            for (i, e) in c.entities.iter().enumerate() {
                out.push((format!("entities[{i}].tag"), e.tag.as_str()));
            }
        }
        SourceDef::S7(c) => {
            for (i, t) in c.tags.iter().enumerate() {
                out.push((format!("tags[{i}].tag"), t.tag.as_str()));
            }
        }
        SourceDef::EnIp(c) => {
            for (i, t) in c.tags.iter().enumerate() {
                out.push((format!("tags[{i}].tag"), t.tag.as_str()));
            }
        }
        SourceDef::Host(c) => {
            for (i, m) in c.metrics.iter().enumerate() {
                out.push((format!("metrics[{i}].tag"), m.tag.as_str()));
            }
        }
        SourceDef::Plx800Io(c) => {
            for (i, m) in c.points.iter().enumerate() {
                out.push((format!("points[{i}].tag"), m.tag.as_str()));
            }
        }
        SourceDef::LogicLab(c) => {
            for (i, m) in c.points.iter().enumerate() {
                out.push((format!("points[{i}].tag"), m.tag.as_str()));
            }
        }
        SourceDef::HttpProbe(c) => {
            for (i, t) in c.targets.iter().enumerate() {
                for (field, tag) in [
                    ("url_tag", &t.url_tag),
                    ("enabled_tag", &t.enabled_tag),
                    ("online_tag", &t.online_tag),
                    ("last_ok_tag", &t.last_ok_tag),
                    ("response_ms_tag", &t.response_ms_tag),
                    ("http_status_tag", &t.http_status_tag),
                ] {
                    if let Some(tag) = tag {
                        out.push((format!("targets[{i}].{field}"), tag.as_str()));
                    }
                }
            }
        }
        SourceDef::SshExec(c) => {
            if !c.command_tag.is_empty() {
                out.push(("command_tag".to_string(), c.command_tag.as_str()));
            }
            for (i, t) in c.targets.iter().enumerate() {
                for (field, tag) in [
                    ("host_tag", &t.host_tag),
                    ("enabled_tag", &t.enabled_tag),
                    ("ok_tag", &t.ok_tag),
                    ("last_error_tag", &t.last_error_tag),
                ] {
                    if let Some(tag) = tag {
                        out.push((format!("targets[{i}].{field}"), tag.as_str()));
                    }
                }
            }
        }
        SourceDef::Mqtt(_) => {}
    }
    // The tag of the expected absence (17-12-2026): the source reads it, as
    // `host_tag`. It must exist like every other mapped tag.
    if let Some(t) = src.expected_absence().and_then(|a| a.condition_tag()) {
        out.push((EXPECTED_ABSENCE_TAG.into(), t));
    }
    out
}

/// The path of the tag of the expected absence in [`mappature_tag`].
const EXPECTED_ABSENCE_TAG: &str = "expected_absence.tag";

/// The expected absence of a source (17-12-2026, plan
/// `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`, phase P6).
/// All warnings: the project saves, but the source is never at rest, or is
/// at rest for ever, or its alarm goes active during the absence. A missing
/// tag is told by the check of the mapped tags.
fn expected_absence_checks(
    project: &Project,
    src: &SourceDef,
    id: &str,
    per_id: &HashMap<&str, &hmi_core::TagDef>,
    out: &mut Vec<Finding>,
) {
    let Some(a) = src.expected_absence() else {
        return;
    };
    let path = format!("project.sources[{id}].expected_absence");
    let written = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let (from, to) = (written(&a.from), written(&a.to));
    for (field, value) in [("from", &from), ("to", &to)] {
        if let Some(v) = value {
            if hmi_core::daily_window::parse_hhmm(v).is_none() {
                out.push(Finding::warn(
                    format!("{path}.{field}"),
                    format!("`{v}` is not a time «HH:MM»: the window never holds"),
                    "write the local time of the panel, from 00:00 to 23:59, for example 17:30",
                ));
            }
        }
    }
    match (&from, &to) {
        (Some(_), None) | (None, Some(_)) => out.push(Finding::warn(
            path.clone(),
            "the daily window has only one end: it never holds",
            "write both `from` and `to`, or remove the window",
        )),
        _ => {}
    }
    if let Some(w) = a.window() {
        if w.is_empty() {
            out.push(Finding::warn(
                format!("{path}.to"),
                "`from` and `to` are the same time: the window never holds",
                "for a source that is always at rest, use a constant true tag, not a window",
            ));
        } else if (w.to_minute() + 1) % hmi_core::daily_window::MINUTES_PER_DAY == w.from_minute() {
            // `00:00`-`23:59` looks like «always», but `to` is excluded: one
            // minute a day the source is not at rest, and its alarm goes active.
            out.push(Finding::warn(
                format!("{path}.to"),
                format!(
                    "the window leaves out the minute {} of every day: in that minute the \
                     source is not at rest",
                    hmi_core::daily_window::format_hhmm(w.to_minute())
                ),
                "for a source that is always at rest, use a constant true tag, not a window",
            ));
        }
    }
    let tag = a.condition_tag();
    if tag.is_none() && from.is_none() && to.is_none() {
        out.push(Finding::warn(
            path.clone(),
            "the expected absence has no tag and no window: the source is never at rest",
            "set a bool tag, or `from` and `to`; or remove the expected absence",
        ));
    }
    if let Some(t) = tag {
        if let Some(td) = per_id.get(t) {
            if hmi_core::TipoScalare::parse(&td.data_type) != Some(hmi_core::TipoScalare::Bool) {
                out.push(Finding::warn(
                    format!("{path}.tag"),
                    format!(
                        "«{t}» is `{}`, not `bool`: the tag never puts the source at rest",
                        td.data_type
                    ),
                    "use a bool tag",
                ));
            }
        }
        if is_tag_of_source(src, id, t) {
            out.push(Finding::warn(
                format!("{path}.tag"),
                format!(
                    "«{t}» comes from this source: while the devices are silent it keeps its \
                     last value, and the rest does not end"
                ),
                "use a tag that another source, a script or a constant writes",
            ));
        }
    }
    let available = hmi_core::tag_disponibilita(id);
    for alarm in project.alarms.iter().filter(|al| al.tag == available) {
        let inhibited = alarm
            .inhibit_tag
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty());
        if !inhibited {
            out.push(Finding::warn(
                format!("project.alarms[{}].inhibit_tag", alarm.id),
                format!(
                    "the alarm watches «{available}», and the source has an expected absence: \
                     the alarm goes active during the absence"
                ),
                format!("set `inhibit_tag: {}`", hmi_core::tag_expected_absence(id)),
            ));
        }
    }
}

/// A tag that the source itself writes: a mapped register, or one of the
/// tags the runtime writes for it (`disponibile`, `expected_absence`,
/// `diagnostics.*`). As the condition of the expected absence it is circular.
fn is_tag_of_source(src: &SourceDef, id: &str, tag: &str) -> bool {
    tag == hmi_core::tag_disponibilita(id)
        || tag == hmi_core::tag_expected_absence(id)
        || tag.starts_with(&format!("{id}.diagnostics."))
        || mappature_tag(src)
            .iter()
            .any(|(p, t)| *t == tag && p != EXPECTED_ABSENCE_TAG && p != "host_tag")
}

/// The `http_probe` source (09-12-2026): a target without an address is never
/// asked, and a target without output tags is asked for nothing. Warnings:
/// the project saves, but the target does nothing.
fn http_probe_checks(src: &SourceDef, id: &str, out: &mut Vec<Finding>) {
    let SourceDef::HttpProbe(c) = src else { return };
    for (i, t) in c.targets.iter().enumerate() {
        let no_url = t.url.as_deref().is_none_or(|u| u.trim().is_empty());
        if no_url && t.url_tag.is_none() {
            out.push(Finding::warn(
                format!("project.sources[{id}].targets[{i}]"),
                "the target has no `url` and no `url_tag`: it is never asked".to_string(),
                "write the URL of the device, or the tag that holds it",
            ));
        }
        if t.output_tags().next().is_none() {
            out.push(Finding::warn(
                format!("project.sources[{id}].targets[{i}]"),
                "the target has no output tag: its answer goes nowhere".to_string(),
                "set at least `online_tag`",
            ));
        }
    }
}

/// The `ssh_exec` source (09-12-2026): without a command or a command tag it
/// does nothing; a target without an address always fails; and the command
/// tag runs a command on other machines, so a write needs a high role.
fn ssh_exec_checks(src: &SourceDef, id: &str, tags: &[hmi_core::TagDef], out: &mut Vec<Finding>) {
    let SourceDef::SshExec(c) = src else { return };
    let path = format!("project.sources[{id}]");
    if c.command.trim().is_empty() {
        out.push(Finding::warn(
            path.clone(),
            "the source has no `command`: it never runs anything".to_string(),
            "write the command for the remote shell, for example `reboot`",
        ));
    }
    if c.command_tag.trim().is_empty() {
        out.push(Finding::warn(
            path.clone(),
            "the source has no `command_tag`: nothing can start the command".to_string(),
            "set a bool tag; a write of true runs the command",
        ));
    } else {
        let role = tags
            .iter()
            .find(|t| t.id == c.command_tag)
            .and_then(|t| t.write_min_role.as_deref());
        if !matches!(role, Some("Supervisor" | "Admin")) {
            out.push(Finding::warn(
                format!("{path}.command_tag"),
                format!(
                    "«{}» runs a command on other machines, and an Operator can write it",
                    c.command_tag
                ),
                "give the tag `write_min_role: Supervisor` or `Admin`; scripts write it anyway",
            ));
        }
    }
    for (i, t) in c.targets.iter().enumerate() {
        let no_host = t.host.as_deref().is_none_or(|h| h.trim().is_empty());
        if no_host && t.host_tag.is_none() {
            out.push(Finding::warn(
                format!("{path}.targets[{i}]"),
                "the target has no `host` and no `host_tag`: the command always fails there"
                    .to_string(),
                "write the address of the device, or the tag that holds it",
            ));
        }
    }
}

/// Il topic di disponibilità MQTT (28-10-2026, piano «chi sta dall'altra
/// parte»). Tre modi di scriverlo che non funzioneranno mai, e che nessuno
/// noterebbe finché il dispositivo non si spegne davvero: il `{nome}` delle
/// impostazioni pronte lasciato lì, un topic vuoto o con i caratteri jolly,
/// un valore «vivo» vuoto. Avvisi: il progetto si salva, ma la sorgente
/// direbbe «non risponde» per sempre.
fn controlli_disponibilita(src: &SourceDef, id: &str, out: &mut Vec<Finding>) {
    let SourceDef::Mqtt(c) = src else { return };
    if let Some(d) = c.disponibilita.as_ref() {
        controlli_un_topic(d, &format!("project.sources[{id}].disponibilita"), out);
    }
    controlli_dispositivi(c, id, out);
}

/// I dispositivi di una sorgente MQTT (08-11-2026): ognuno coi tre controlli
/// del topic, più i modi di sbagliare il legame con le righe — un id ripetuto
/// (due dispositivi, un tag solo), una riga che nomina un dispositivo che non
/// c'è (non diventerebbe mai `Bad`), un dispositivo senza righe (si guarda
/// senza che niente dipenda da lui).
fn controlli_dispositivi(c: &hmi_core::MqttConfig, id: &str, out: &mut Vec<Finding>) {
    let mut visti = std::collections::HashSet::new();
    for (i, d) in c.dispositivi.iter().enumerate() {
        let campo = format!("project.sources[{id}].dispositivi[{i}]");
        if !visti.insert(d.id.as_str()) {
            out.push(Finding::warn(
                &campo,
                format!("il dispositivo `{}` compare due volte", d.id),
                "togli il doppione: i due avrebbero lo stesso tag di disponibilità",
            ));
        }
        controlli_un_topic(&d.disponibilita, &format!("{campo}.disponibilita"), out);
        if !c
            .topics
            .iter()
            .any(|t| t.dispositivo.as_deref() == Some(d.id.as_str()))
        {
            out.push(Finding::warn(
                &campo,
                format!(
                    "nessuna riga della mappatura appartiene al dispositivo `{}`",
                    d.id
                ),
                "assegna le sue righe nella colonna «Dispositivo», o togli il dispositivo",
            ));
        }
    }
    for (i, t) in c.topics.iter().enumerate() {
        if let Some(dev) = t.dispositivo.as_deref() {
            if !visti.contains(dev) {
                out.push(Finding::warn(
                    format!("project.sources[{id}].topics[{i}].dispositivo"),
                    format!(
                        "la riga di `{}` nomina il dispositivo `{dev}`, che non c'è",
                        t.tag
                    ),
                    "aggiungi il dispositivo nella sezione «Dispositivi», o togli il riferimento",
                ));
            }
        }
    }
}

fn controlli_un_topic(d: &hmi_core::DisponibilitaMqtt, campo: &str, out: &mut Vec<Finding>) {
    let campo = campo.to_string();
    if d.topic.contains("{nome}") {
        out.push(Finding::warn(
            &campo,
            format!(
                "il topic di disponibilità `{}` contiene ancora `{{nome}}`",
                d.topic
            ),
            "sostituisci `{nome}` col nome del dispositivo: così com'è nessuno ci pubblica, e la \
             sorgente risulterebbe sempre non disponibile",
        ));
    } else if d.topic.trim().is_empty() || d.topic.contains('#') || d.topic.contains('+') {
        out.push(Finding::warn(
            &campo,
            format!("il topic di disponibilità `{}` non è un topic preciso", d.topic),
            "serve il topic esatto su cui il dispositivo pubblica il suo stato (vuoto o con `#`/`+` \
             non dice di chi si parla)",
        ));
    }
    if d.vivo.trim().is_empty() {
        out.push(Finding::warn(
            &campo,
            "il valore che vuol dire «vivo» è vuoto",
            "scrivi il valore che il dispositivo pubblica quando è acceso (`online`, `true`…)",
        ));
    }
}

#[cfg(test)]
mod prove_disponibilita {
    use super::*;

    fn con(topic: &str, vivo: &str) -> SourceDef {
        let y = format!("kind: mqtt\nid: m\nhost: h\ntopics: []\ndisponibilita:\n  topic: '{topic}'\n  vivo: '{vivo}'\n");
        serde_yaml::from_str(&y).unwrap()
    }

    #[test]
    fn i_tre_modi_che_non_funzionano_mai() {
        for (topic, vivo, attesi) in [
            ("tele/{nome}/LWT", "online", 1),
            ("zigbee2mqtt/#", "online", 1),
            ("", "online", 1),
            ("zigbee2mqtt/bridge/state", "", 1),
            ("zigbee2mqtt/bridge/state", "online", 0),
        ] {
            let mut out = Vec::new();
            controlli_disponibilita(&con(topic, vivo), "m", &mut out);
            assert_eq!(out.len(), attesi, "{topic:?} / {vivo:?}");
        }
    }

    #[test]
    fn ssh_exec_without_command_address_or_high_role() {
        let y = "kind: ssh_exec\nid: s\nusername: root\ncommand: ''\ncommand_tag: bench.ssh\ntargets:\n\
                 - {host: 10.0.0.1}\n\
                 - {host_tag: d2.ip}\n\
                 - {ok_tag: d3.ok}\n";
        let src: SourceDef = serde_yaml::from_str(y).unwrap();
        let tag = |role: Option<&str>| hmi_core::TagDef {
            id: "bench.ssh".into(),
            write_min_role: role.map(str::to_string),
            ..serde_yaml::from_str("id: x").unwrap()
        };
        let paths = |tags: &[hmi_core::TagDef]| {
            let mut out = Vec::new();
            ssh_exec_checks(&src, "s", tags, &mut out);
            out.into_iter().map(|f| f.path).collect::<Vec<_>>()
        };
        assert_eq!(
            paths(&[tag(Some("Operator"))]),
            [
                "project.sources[s]",
                "project.sources[s].command_tag",
                "project.sources[s].targets[2]"
            ]
        );
        assert_eq!(
            paths(&[tag(Some("Admin"))]),
            ["project.sources[s]", "project.sources[s].targets[2]"]
        );
    }

    #[test]
    fn http_probe_targets_without_address_or_outputs() {
        let y = "kind: http_probe\nid: p\ntargets:\n\
                 - {url: 'https://10.0.0.1/', online_tag: d1.online}\n\
                 - {url_tag: d2.url, online_tag: d2.online}\n\
                 - {online_tag: d3.online}\n\
                 - {url: 'https://10.0.0.4/'}\n";
        let src: SourceDef = serde_yaml::from_str(y).unwrap();
        let mut out = Vec::new();
        http_probe_checks(&src, "p", &mut out);
        let paths: Vec<&str> = out.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "project.sources[p].targets[2]",
                "project.sources[p].targets[3]"
            ]
        );
        // Every tag of a target is a reference the validator checks.
        let refs: Vec<String> = mappature_tag(&src)
            .into_iter()
            .map(|(p, t)| format!("{p}={t}"))
            .collect();
        assert!(
            refs.contains(&"targets[1].url_tag=d2.url".to_string()),
            "{refs:?}"
        );
    }

    #[test]
    fn i_dispositivi_e_le_righe() {
        let y = "kind: mqtt\nid: m\nhost: h\ntopics:\n\
                 - {tag: a, topic: x, dispositivo: presa}\n\
                 - {tag: b, topic: y, dispositivo: fantasma}\n\
                 dispositivi:\n\
                 - {id: presa, disponibilita: {topic: x/availability, vivo: online}}\n\
                 - {id: presa, disponibilita: {topic: x/availability, vivo: online}}\n\
                 - {id: muto, disponibilita: {topic: 'tele/{nome}/LWT', vivo: online}}\n";
        let src: SourceDef = serde_yaml::from_str(y).unwrap();
        let mut out = Vec::new();
        controlli_disponibilita(&src, "m", &mut out);
        let testi: Vec<String> = out.iter().map(|f| format!("{f:?}")).collect();
        // doppione, `{nome}` e «nessuna riga» del muto, la riga fantasma.
        assert_eq!(out.len(), 4, "{testi:#?}");
        assert!(testi.iter().any(|t| t.contains("due volte")));
        assert!(testi.iter().any(|t| t.contains("fantasma")));
        assert!(testi.iter().any(|t| t.contains("muto")));
    }
}

/// Copia locale di `source_supervisor::source_id`, che è `pub(crate)` e vive in
/// un modulo che non vogliamo tirare dentro per una riga.
fn source_id(s: &SourceDef) -> &str {
    match s {
        SourceDef::ModbusTcp(c) => &c.id,
        SourceDef::ModbusRtu(c) => &c.id,
        SourceDef::OpcUaServer(c) => &c.id,
        SourceDef::Mqtt(c) => &c.id,
        SourceDef::OpcUaClient(c) => &c.id,
        SourceDef::HomeAssistant(c) => &c.id,
        SourceDef::S7(c) => &c.id,
        SourceDef::EnIp(c) => &c.id,
        SourceDef::Host(c) => &c.id,
        SourceDef::Plx800Io(c) => &c.id,
        SourceDef::LogicLab(c) => &c.id,
        SourceDef::HttpProbe(c) => &c.id,
        SourceDef::SshExec(c) => &c.id,
    }
}

/// Il motivo per cui questo progetto **non si può salvare**, se ce n'è uno.
///
/// Quasi tutti i rilievi di `semantic` sono avvisi: si dicono e si va avanti.
/// Questi due no, per decisione del maintainer del 23-09-2026: gli allarmi
/// sono passati al modello «un tag, un allarme, più livelli dentro» e non c'è
/// migrazione automatica — «sono progetti di test/prova, basta correggere i
/// template e non permettermi di salvare un progetto riaperto se non correggo
/// io gli allarmi».
///
/// Quindi un progetto scritto prima **si apre**, si legge e continua a far
/// scattare i suoi allarmi (il motore legge ancora il campo vecchio), ma il
/// primo salvataggio si ferma qui finché qualcuno non converte la scheda
/// Allarmi. Senza questo blocco, il formato vecchio sopravvivrebbe per anni
/// nei progetti veri, e ogni lettore dovrebbe continuare a saperlo gestire.
pub fn blocco_salvataggio(project: &Project) -> Option<String> {
    let vecchi: Vec<&str> = project
        .alarms
        .iter()
        .filter(|a| a.formato_vecchio())
        .map(|a| a.id.as_str())
        .collect();
    let mut per_tag: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    for a in &project.alarms {
        if !a.tag.is_empty() {
            per_tag.entry(a.tag.as_str()).or_default().push(&a.id);
        }
    }
    let doppi: Vec<String> = per_tag
        .iter()
        .filter(|(_, ids)| ids.len() > 1)
        .map(|(tag, ids)| format!("`{tag}` → {}", ids.join(", ")))
        .collect();

    if vecchi.is_empty() && doppi.is_empty() {
        return None;
    }
    let mut m = String::from(
        "Gli allarmi di questo progetto sono nel formato vecchio e vanno convertiti a mano \
         prima di poter salvare (non c'è migrazione automatica).\n\n",
    );
    if !vecchi.is_empty() {
        m.push_str(&format!(
            "· {} allarmi hanno una `condition` sola invece dei livelli: {}.\n",
            vecchi.len(),
            vecchi.join(", ")
        ));
    }
    if !doppi.is_empty() {
        m.push_str(&format!(
            "· {} con più di un allarme, e adesso ne vuole uno con più livelli: {}.\n",
            if doppi.len() == 1 {
                "1 tag".to_string()
            } else {
                format!("{} tag", doppi.len())
            },
            doppi.join("; ")
        ));
    }
    m.push_str(
        "\nNella scheda Allarmi: tieni un allarme per tag e mettici dentro un livello per \
         soglia, con la sua severità. Scatta quello con la severità più alta fra le condizioni vere.",
    );
    Some(m)
}

/// Il blocco del formato vecchio detto a una sezione che **non** sta salvando
/// gli allarmi: una frase, con il numero e il posto dove si sistema. Il testo
/// intero di [`blocco_salvataggio`] va solo a chi salva la scheda Allarmi.
pub fn blocco_salvataggio_altrove(project: &Project) -> String {
    let vecchi = project
        .alarms
        .iter()
        .filter(|a| a.formato_vecchio())
        .count();
    let mut tag = std::collections::HashMap::<&str, usize>::new();
    for a in project.alarms.iter().filter(|a| !a.tag.is_empty()) {
        *tag.entry(a.tag.as_str()).or_default() += 1;
    }
    let doppi = tag.values().filter(|n| **n > 1).count();
    let mut cosa = Vec::new();
    if vecchi > 0 {
        cosa.push(format!("{vecchi} allarmi nel formato vecchio"));
    }
    if doppi > 0 {
        cosa.push(format!("{doppi} tag con più di un allarme"));
    }
    format!(
        "Salvataggio bloccato dalla scheda Allarmi ({}). Sistemala lì («Converti tutti») e salvala \
         per prima: poi anche questa sezione si salva.",
        cosa.join(", ")
    )
}

#[cfg(test)]
mod symbol_photo_tests {
    use super::*;

    #[test]
    fn a_symbol_photo_not_among_the_images_is_a_warning() {
        let mut p: Project = serde_yaml::from_str(
            "meta: { name: p, version: '1' }\ntags: []\nsources: []\nalarms: []\n",
        )
        .unwrap();
        p.simboli.push(
            serde_json::from_str(include_str!(
                "../../../../tests/fixtures/simboli-prj/photo-boiler.json"
            ))
            .unwrap(),
        );
        let all: HashSet<String> = [
            "boiler.jpg",
            "fan-cutout.png",
            "flame-off.png",
            "flame-low.png",
            "flame-high.png",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert!(symbol_photo_findings(&p, &all).is_empty());
        let mut some = all.clone();
        some.remove("flame-high.png");
        let f = symbol_photo_findings(&p, &some);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].severity, Severity::Warning);
        assert!(f[0].message.contains("flame-high.png"), "{}", f[0].message);
        assert_eq!(f[0].path, "project.simboli[photo-boiler]");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The energy section (05-12-2026): ids once each and not `house`, tags
    /// that exist, no empty node, no project tag in the `energy.` names.
    #[test]
    fn the_energy_section_is_checked() {
        let p: Project = serde_yaml::from_str(
            r#"
meta: { name: p, version: "1" }
tags:
  - { id: tv.power, data_type: f64 }
  - { id: energy.mine, data_type: f64 }
energy:
  consumers:
    - { id: tv, power_tag: tv.power }
    - { id: tv, power_tag: hob.power }
    - { id: house, power_tag: tv.power }
    - { id: empty }
"#,
        )
        .unwrap();
        let f = semantic(&p, &[]);
        let has = |part: &str| f.iter().any(|x| x.message.contains(part));
        assert!(has("lo stesso id `tv`"), "{f:#?}");
        assert!(has("lo stesso id `house`"));
        assert!(has("`hob.power`, che non esiste"));
        assert!(has("`empty` non ha né un tag né dei figli"));
        assert!(has("`energy.mine` sta nei nomi"));
        assert!(!has("`tv.power`, che non esiste"));
    }

    fn carica(dir: &std::path::Path) -> (Project, Vec<SynopticPage>) {
        let project = Project::load(dir).unwrap_or_else(|e| panic!("{}: {e:#}", dir.display()));
        let mut pages = Vec::new();
        let sdir = dir.join("synoptics");
        if sdir.is_dir() {
            let mut files: Vec<_> = std::fs::read_dir(&sdir)
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "yaml"))
                .collect();
            files.sort();
            for f in files {
                let testo = std::fs::read_to_string(&f).unwrap();
                match serde_yaml::from_str::<SynopticPage>(&testo) {
                    Ok(p) => pages.push(p),
                    Err(e) => panic!("{} non si legge come pagina: {e}", f.display()),
                }
            }
        }
        (project, pages)
    }

    /// `symbol_id`: i builtin e i `lib:` del manifesto passano, i `custom:` pure
    /// (li dichiara il progetto), un id inventato no. Prima del 14-10-2026
    /// anche ogni `custom:` era segnalato come valore non ammesso.
    #[test]
    fn i_simboli_di_libreria_e_custom_sono_ammessi() {
        let project = con_script();
        let pagina = |id: &str| -> SynopticPage {
            serde_yaml::from_str(&format!(
                "id: p\nname: P\nwidth: 100\nheight: 100\nobjects:\n  - {{ id: s, type: symbol, x: 0, y: 0, symbol_id: \"{id}\" }}\n"
            ))
            .unwrap()
        };
        let sul_simbolo = |id: &str| {
            semantic(&project, &[pagina(id)])
                .into_iter()
                .filter(|f| f.path.ends_with(".symbol_id"))
                .count()
        };
        assert_eq!(sul_simbolo("pump"), 0);
        assert_eq!(sul_simbolo("lib:process/centrifugal-pump"), 0);
        assert_eq!(sul_simbolo("custom:valvola-cliente"), 0);
        assert_eq!(sul_simbolo("lib:process/non-esiste"), 1);
        assert_eq!(sul_simbolo("pompa"), 1);
    }

    // ─────────────────────────────────────────────────────────────────────
    // Il round-trip degli script
    // ─────────────────────────────────────────────────────────────────────

    /// Un progetto con due funzioni e uno script globale, il minimo che serve.
    fn con_script() -> Project {
        serde_yaml::from_str(
            r#"
meta: { name: prova, version: "1.0" }
tags: []
functions:
  - { id: f1, name: apri,   code: "tags.write('v', True)" }
  - { id: f2, name: chiudi, code: "tags.write('v', False)" }
global_scripts:
  - { id: g1, trigger: { kind: interval, interval_s: 60 }, code: "pass" }
"#,
        )
        .expect("il progetto di prova deve caricarsi")
    }

    /// Il difetto che cancellava: una proposta che non parla di `functions` non
    /// deve farle sparire. Il verso rotto è nella seconda metà del test, e non è
    /// decorativo — è lo stato in cui il ramo era.
    #[test]
    fn funzioni_omesse_non_spariscono() {
        let disco = con_script();
        let mut proposta = serde_json::json!({
            "meta": { "name": "prova", "version": "1.0" },
            "tags": [{ "id": "v", "data_type": "bool" }],
        });

        let rilievi = ricomponi_script(&mut proposta, &disco);
        let dopo: Project = serde_json::from_value(proposta).expect("si deve leggere");
        assert_eq!(
            dopo.functions.len(),
            2,
            "le funzioni del disco devono restare"
        );
        assert_eq!(dopo.global_scripts.len(), 1, "e anche gli script globali");
        assert!(
            rilievi
                .iter()
                .any(|f| f.path == "project.functions" && f.severity == Severity::Warning),
            "e la ricomposizione deve dirlo, altrimenti la modifica sparita è invisibile"
        );

        // Il verso rotto: senza ricomposizione, `#[serde(default)]` su
        // `Project.functions` le fa diventare zero. Da lì `applyAiProposal` le
        // mette nello store e il Salva scrive `updateFunctions([])`.
        let crudo: Project = serde_json::from_value(serde_json::json!({
            "meta": { "name": "prova", "version": "1.0" }, "tags": [],
        }))
        .unwrap();
        assert_eq!(
            crudo.functions.len(),
            0,
            "se questo cambia, `serde(default)` è stato toccato: rileggi il commento \
                    di ricomponi_script prima di cancellare il test"
        );
    }

    /// Il difetto gemello, quello che bloccava: `leggi_progetto` toglie il corpo
    /// delle funzioni, quindi un modello che le rimanda come le ha lette faceva
    /// fallire la deserializzazione su qualunque progetto con almeno una
    /// funzione — cioè nel caso normale.
    #[test]
    fn codice_assente_si_ricompone() {
        let disco = con_script();
        let come_le_legge_il_modello = serde_json::json!({
            "meta": { "name": "prova", "version": "1.0" },
            "tags": [],
            "functions": [
                { "id": "f1", "name": "apri" },
                { "id": "f2", "name": "chiudi" },
            ],
            "global_scripts": [{ "id": "g1", "trigger": { "kind": "interval", "interval_s": 60 } }],
        });

        // Il verso rotto, prima: senza ricomposizione non si legge affatto.
        let e = serde_json::from_value::<Project>(come_le_legge_il_modello.clone())
            .expect_err("senza ricomposizione deve fallire");
        assert!(
            e.to_string().contains("missing field `code`"),
            "la dizione di serde è cambiata: era «missing field `code`», ora «{e}»"
        );

        let mut proposta = come_le_legge_il_modello;
        let rilievi = ricomponi_script(&mut proposta, &disco);
        let dopo: Project = serde_json::from_value(proposta).expect("ora si deve leggere");
        assert_eq!(
            dopo.functions[0].code, "tags.write('v', True)",
            "il corpo deve tornare quello del disco, non una stringa vuota"
        );
        assert_eq!(dopo.global_scripts[0].code, "pass");
        assert_eq!(
            rilievi
                .iter()
                .filter(|f| f.severity == Severity::Warning)
                .count(),
            3,
            "un avviso per ogni corpo rimesso: senza, un `codice:` storpiato \
                    rimetterebbe il corpo vecchio in silenzio"
        );
    }

    /// Una funzione che il progetto non ha e che non porta il corpo è un errore,
    /// non una funzione vuota: riempirla con "" la manderebbe sul disco muta.
    #[test]
    fn funzione_nuova_senza_code_e_un_errore() {
        let disco = con_script();
        let mut proposta = serde_json::json!({
            "meta": { "name": "prova", "version": "1.0" }, "tags": [],
            "functions": [{ "id": "f9", "name": "nuova" }],
        });
        let rilievi = ricomponi_script(&mut proposta, &disco);
        assert!(
            rilievi
                .iter()
                .any(|f| f.severity == Severity::Error && f.path == "project.functions[f9].code"),
            "rilievi: {rilievi:?}"
        );

        // Il verso giusto: con il corpo, nessun rilievo.
        let mut ok = serde_json::json!({
            "meta": { "name": "prova", "version": "1.0" }, "tags": [],
            "functions": [{ "id": "f9", "name": "nuova", "code": "pass" }],
            "global_scripts": [],
        });
        assert!(ricomponi_script(&mut ok, &disco).is_empty());
    }

    /// Assente e vuoto non sono la stessa cosa: `functions: []` è un'intenzione
    /// esprimibile, e va rispettata.
    #[test]
    fn vuoto_esplicito_si_rispetta() {
        let disco = con_script();
        let mut proposta = serde_json::json!({
            "meta": { "name": "prova", "version": "1.0" }, "tags": [],
            "functions": [], "global_scripts": [],
        });
        let rilievi = ricomponi_script(&mut proposta, &disco);
        let dopo: Project = serde_json::from_value(proposta).unwrap();
        assert!(dopo.functions.is_empty(), "svuotare deve restare possibile");
        assert!(
            rilievi.is_empty(),
            "e non deve produrre rilievi: {rilievi:?}"
        );
    }

    /// Le due costanti dei campi sono scritte a mano perché `synoptic_schema.rs`
    /// è generato. Questo test è ciò che tiene onesto il disaccoppiamento:
    /// aggiungere un campo alla struct e non alla costante diventa rosso qui.
    #[test]
    fn i_campi_degli_script_sono_tutti_elencati() {
        let f = hmi_core::FunctionDef {
            id: "i".into(),
            name: "n".into(),
            description: Some("d".into()),
            code: "c".into(),
            params: vec![hmi_core::FunctionParam {
                name: "p".into(),
                default: None,
            }],
            // Every optional field set: a `None` is not serialized, and the
            // test would not see the field (`min_role` was missed this way).
            min_role: Some("Viewer".into()),
        };
        let v = serde_json::to_value(&f).unwrap();
        let mut chiavi: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        chiavi.sort();
        let mut attesi: Vec<&str> = CAMPI_FUNZIONE.to_vec();
        attesi.sort();
        assert_eq!(
            chiavi, attesi,
            "CAMPI_FUNZIONE non combacia con FunctionDef"
        );

        let g = hmi_core::GlobalScriptDef {
            id: "i".into(),
            trigger: hmi_core::ScriptTrigger::Startup,
            code: "c".into(),
            enabled: true,
            description: Some("d".into()),
        };
        let v = serde_json::to_value(&g).unwrap();
        let mut chiavi: Vec<&str> = v
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .filter(|k| *k != "kind")
            .collect();
        chiavi.sort();
        let mut attesi: Vec<&str> = CAMPI_SCRIPT_GLOBALE.to_vec();
        attesi.sort();
        assert_eq!(
            chiavi, attesi,
            "CAMPI_SCRIPT_GLOBALE non combacia con GlobalScriptDef"
        );
    }

    /// Il buco che la ricomposizione stessa apre: un `codice:` invece di `code:`
    /// verrebbe scartato da serde e il corpo vecchio rimesso. Deve saltare qui.
    #[test]
    fn campo_storpiato_in_una_funzione() {
        let raw = serde_json::json!({
            "functions": [{ "id": "f1", "name": "apri", "codice": "pass" }],
        });
        let rilievi = unknown_fields(Some(&raw), &[]);
        assert!(
            rilievi
                .iter()
                .any(|f| f.path == "project.functions[f1].codice" && f.severity == Severity::Error),
            "rilievi: {rilievi:?}"
        );
        // Verso giusto.
        let raw = serde_json::json!({
            "functions": [{ "id": "f1", "name": "apri", "code": "pass" }],
        });
        assert!(unknown_fields(Some(&raw), &[]).is_empty());
    }

    fn templates() -> Vec<std::path::PathBuf> {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/templates");
        let mut out: Vec<_> = std::fs::read_dir(&dir)
            .expect("examples/templates deve esistere")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir() && p.join("project.yaml").exists())
            .collect();
        out.sort();
        assert!(
            out.len() >= 10,
            "trovati solo {} template: il percorso è sbagliato",
            out.len()
        );
        out
    }

    /// Ogni template che spediamo deve passare il giudizio che diamo
    /// all'assistente. Gemello di `tutti_i_template_si_caricano` in hmi-core:
    /// se le nostre regole bocciano i nostri progetti, o le regole sono
    /// sbagliate o i progetti lo sono — e in entrambi i casi lo vogliamo sapere
    /// qui, non da un modello che ci gira intorno per tre turni.
    ///
    /// Fino a Q29 qui c'era `ECCEZIONI_NOTE`: i dodici pulsanti dei rulli di
    /// `casa-locale` scrivono `"open"`/`"stop"`/`"close"` su tag dichiarati
    /// `float` (la posizione 0-100 in lettura), ed erano elencati uno per uno
    /// perché il validatore non aveva un modo di saperlo legittimo. Deciso il
    /// 2026-09-12: `write_data_type: string` sui quattro tag delle tapparelle
    /// dichiara l'asimmetria, il validatore la rispetta da solo (vedi sopra),
    /// e l'elenco non serve più — un'eccezione lasciata lì dopo che il motivo
    /// è sparito sarebbe un segnalibro morto, non una garanzia.
    #[test]
    fn i_template_non_hanno_errori() {
        let mut rotti = Vec::new();
        for dir in templates() {
            let nome = dir.file_name().unwrap().to_string_lossy().to_string();
            let (project, pages) = carica(&dir);
            for f in semantic(&project, &pages) {
                if f.severity != Severity::Error {
                    continue;
                }
                rotti.push(format!("{nome}: {} — {}", f.path, f.message));
            }
        }
        assert!(
            rotti.is_empty(),
            "{} errori nei template che spediamo:\n  {}",
            rotti.len(),
            rotti.join("\n  ")
        );
    }

    /// Gli avvisi non fanno fallire nulla, ma restare ciechi su quanti sono è
    /// il modo di svegliarsi con duecento avvisi che nessuno guarda più.
    #[test]
    fn gli_avvisi_dei_template_sono_pochi_e_noti() {
        let mut avvisi = Vec::new();
        for dir in templates() {
            let nome = dir.file_name().unwrap().to_string_lossy().to_string();
            let (project, pages) = carica(&dir);
            for f in semantic(&project, &pages) {
                if f.severity == Severity::Warning {
                    avvisi.push(format!("{nome}: {} — {}", f.path, f.message));
                }
            }
        }
        assert!(
            avvisi.len() <= 40,
            "{} avvisi nei template (soglia 40):\n  {}",
            avvisi.len(),
            avvisi.join("\n  ")
        );
    }

    /// Nessun template ha oggetti di pagina che invadono le fasce della sua
    /// cornice (10-11-2026). Le fasce sono riservate alla cornice: anche i
    /// sottotitoli che `homeassistant-demo` teneva in testata sono scesi
    /// nell'area libera.
    #[test]
    fn nessun_template_invade_le_fasce_della_cornice() {
        let mut invasioni = Vec::new();
        for dir in templates() {
            let nome = dir.file_name().unwrap().to_string_lossy().to_string();
            let (project, pages) = carica(&dir);
            let mut cornici = Vec::new();
            if let Ok(rd) = std::fs::read_dir(dir.join("cornici")) {
                for e in rd.filter_map(Result::ok) {
                    let testo = std::fs::read_to_string(e.path()).unwrap();
                    cornici.push(
                        serde_yaml::from_str::<crate::cornici::Cornice>(&testo)
                            .unwrap_or_else(|err| panic!("{}: {err}", e.path().display())),
                    );
                }
            }
            for f in rilievi_cornici(&project, &pages, &cornici) {
                if f.message.contains("invade") {
                    invasioni.push(format!("{nome}: {} — {}", f.path, f.message));
                }
            }
        }
        assert!(invasioni.is_empty(), "{}", invasioni.join("\n  "));
    }
}

#[cfg(test)]
mod regole {
    //! Ogni regola provata nel verso rotto. Una guardia che non si è mai vista
    //! fallire non è una guardia: è una speranza con un `assert` intorno.
    use super::*;

    /// Progetto minimo con due tag, uno normale e uno calcolato.
    const PROGETTO: &str = r#"
meta: { name: prova, version: "1.0.0" }
tags:
  - { id: luce.salotto, data_type: bool, description: Luce }
  - { id: pos, data_type: float }
  - { id: calcolato, data_type: float, expression: 'tags["pos"] * 2' }
  - { id: generato, data_type: float, generator: { shape: ramp, period_ms: 1000, min: 0.0, max: 100.0 } }
sources: []
alarms: []
"#;

    fn rilievi(progetto: &str, pagina: &str) -> Vec<Finding> {
        let p: Project = serde_yaml::from_str(progetto).expect("progetto di prova");
        let pg: SynopticPage = serde_yaml::from_str(pagina).expect("pagina di prova");
        semantic(&p, &[pg])
    }

    /// Una pagina con un solo oggetto, descritto dalle righe passate.
    fn pagina(corpo: &str) -> String {
        format!("id: pg1\nname: Prova\nobjects:\n{corpo}")
    }

    /// Il rilievo nomina questo pezzo da qualche parte — percorso, messaggio o
    /// suggerimento. Il suggerimento conta: spesso è lì che sta il nome giusto.
    fn cita(rs: &[Finding], pezzo: &str) -> bool {
        rs.iter().any(|f| {
            f.path.contains(pezzo)
                || f.message.contains(pezzo)
                || f.hint.as_deref().is_some_and(|h| h.contains(pezzo))
        })
    }

    fn errori(rs: &[Finding]) -> Vec<Finding> {
        rs.iter()
            .filter(|f| f.severity == Severity::Error)
            .cloned()
            .collect()
    }

    // ── B14: schermo pieno senza via d'uscita ───────────────────────────────

    /// A schermo pieno il viewer non mostra la sua barra: una pagina senza
    /// navigatore e senza navbutton è una pagina da cui non si esce, e nell'IDE
    /// non si vede perché lì la barra c'è sempre.
    #[test]
    fn a_schermo_pieno_una_pagina_senza_uscita_si_dice() {
        let prog = "meta: { name: p, version: '1' }\npage_layout: { size_mode: fixed, hide_viewer_chrome: true }\ntags: []\nsources: []\nalarms: []\n";
        let p: Project = serde_yaml::from_str(prog).unwrap();
        let senza: SynopticPage = serde_yaml::from_str(
            "id: pg1\nname: Chiusa\nobjects:\n- { id: t, type: text, x: 10, y: 10, text: ciao }",
        )
        .unwrap();
        let altra: SynopticPage =
            serde_yaml::from_str("id: pg2\nname: Altra\nobjects: []").unwrap();

        let rs = semantic(&p, &[senza.clone(), altra.clone()]);
        assert!(cita(&rs, "Chiusa"), "{rs:?}");
        assert!(cita(&rs, "non si esce"), "{rs:?}");
        // È un avviso, non un errore: un progetto così si salva lo stesso.
        assert!(errori(&rs).iter().all(|f| !f.message.contains("Chiusa")));

        // L'altra pagina è nominata anche lei: non ha uscite nemmeno quella.
        assert!(cita(&rs, "Altra"), "{rs:?}");

        // Con un navigatore dentro, di «Chiusa» non si parla più.
        let con: SynopticPage = serde_yaml::from_str(
            "id: pg1\nname: Chiusa\nobjects:\n- { id: n, type: page_navigator, x: 0, y: 700, width: 800, height: 40 }",
        )
        .unwrap();
        let rs2 = semantic(&p, &[con, altra.clone()]);
        assert!(!cita(&rs2, "Chiusa"), "{rs2:?}");

        // E senza schermo pieno non si dice niente: la barra del viewer c'è.
        let normale: Project = serde_yaml::from_str(
            "meta: { name: p, version: '1' }\npage_layout: { size_mode: fixed }\ntags: []\nsources: []\nalarms: []\n",
        )
        .unwrap();
        assert!(!cita(&semantic(&normale, &[senza, altra]), "non si esce"));
        // Una pagina sola: non c'è dove andare, e dirlo sarebbe rumore.
        let unica: SynopticPage =
            serde_yaml::from_str("id: pg1\nname: Unica\nobjects: []").unwrap();
        assert!(!cita(&semantic(&p, &[unica]), "non si esce"));
    }

    #[test]
    fn un_font_fuori_elenco_si_dice() {
        let prog = "meta: { name: p, version: '1' }\ntags: []\nsources: []\nalarms: []\n";
        let p: Project = serde_yaml::from_str(prog).unwrap();
        let pagina: SynopticPage = serde_yaml::from_str(
            "id: pg\nname: P\nobjects:\n- { id: a, type: text, x: 0, y: 0, font_family: segmenti7 }\n- { id: b, type: text, x: 0, y: 30, font_family: monospace }\n- { id: c, type: text, x: 0, y: 60, font_family: 'Comic Sans MS' }",
        )
        .unwrap();
        let rs = semantic(&p, &[pagina]);
        let font: Vec<_> = rs
            .iter()
            .filter(|f| f.path.ends_with(".font_family"))
            .collect();
        assert_eq!(font.len(), 1, "{rs:?}");
        assert!(font[0].path.contains("objects[c]"));
    }

    #[test]
    fn lo_slider_vuole_un_intervallo_e_un_passo_veri() {
        let prog = "meta: { name: p, version: '1' }\ntags: []\nsources: []\nalarms: []\n";
        let p: Project = serde_yaml::from_str(prog).unwrap();
        let pagina: SynopticPage = serde_yaml::from_str(
            "id: pg\nname: P\nobjects:\n- { id: buono, type: slider, x: 0, y: 0, tag: t, min: 0, max: 1, step: 0.05 }\n- { id: rovescio, type: slider, x: 0, y: 60, tag: t, min: 10, max: 10 }\n- { id: fermo, type: slider, x: 0, y: 120, tag: t, step: 0, write_deadband: -1 }",
        )
        .unwrap();
        let rs = semantic(&p, &[pagina]);
        let di = |id: &str, campo: &str| {
            rs.iter()
                .any(|f| f.path.contains(&format!("objects[{id}].{campo}")))
        };
        assert!(
            !rs.iter()
                .any(|f| f.path.contains("objects[buono]") && f.path.ends_with("max")),
            "{rs:?}"
        );
        assert!(di("rovescio", "max"), "{rs:?}");
        assert!(di("fermo", "step"), "{rs:?}");
        assert!(di("fermo", "write_deadband"), "{rs:?}");
        let molla: SynopticPage = serde_yaml::from_str(
            "id: pg\nname: P\nobjects:\n- { id: leva, type: slider, x: 0, y: 0, tag: t, min: -50, max: 50, slider_rest_value: 0, require_confirm: true }",
        )
        .unwrap();
        let rs = semantic(&p, &[molla]);
        assert!(
            rs.iter()
                .any(|f| f.path.contains("objects[leva].slider_rest_value")),
            "{rs:?}"
        );
        // In sola lettura su un tag calcolato non è un comando rifiutato.
        let prog = "meta: { name: p, version: '1' }\ntags:\n- { id: rampa, data_type: float, generator: { shape: ramp, period_ms: 1000, min: 0, max: 1 } }\nsources: []\nalarms: []\n";
        let p2: Project = serde_yaml::from_str(prog).unwrap();
        let pagina: SynopticPage = serde_yaml::from_str(
            "id: pg\nname: P\nobjects:\n- { id: ro, type: slider, x: 0, y: 0, tag: rampa, read_only: true }\n- { id: rw, type: slider, x: 0, y: 60, tag: rampa }",
        )
        .unwrap();
        let rs = semantic(&p2, &[pagina]);
        assert!(!rs.iter().any(|f| f.path.contains("objects[ro]")), "{rs:?}");
        assert!(
            rs.iter().any(|f| f.path.contains("objects[rw].tag")),
            "{rs:?}"
        );
    }

    /// LVGL disegna 1:1: in `ratio` e `fluid` la pagina non riempie lo schermo
    /// come nel browser, e lo si dice (seme `2026-09-24-lvgl-ignora-size-mode`).
    #[test]
    fn su_lvgl_ratio_e_fluid_si_dicono() {
        let fa = |modo: &str, kind: &str| {
            let prog = format!(
                "meta: {{ name: p, version: '1' }}\npage_layout: {{ size_mode: {modo} }}\ntarget: {{ kind: {kind} }}\ntags: []\nsources: []\nalarms: []\n"
            );
            let p: Project = serde_yaml::from_str(&prog).unwrap();
            semantic(&p, &[])
        };
        for modo in ["ratio", "fluid"] {
            let rs = fa(modo, "lvgl_wayland");
            assert!(
                rs.iter()
                    .any(|f| f.path == "page_layout.size_mode" && f.message.contains(modo)),
                "{modo}: {rs:?}"
            );
        }
        assert!(!fa("fixed", "lvgl_wayland")
            .iter()
            .any(|f| f.path == "page_layout.size_mode"));
        assert!(!fa("ratio", "web")
            .iter()
            .any(|f| f.path == "page_layout.size_mode"));
    }

    /// Defect 11 of sws-validator (03-12-2026): a `bezier` pipe does not show
    /// on LVGL, and the validator now says it, on a page and in a faceplate.
    #[test]
    fn a_bezier_pipe_gets_a_warning_on_lvgl() {
        let prog = |kind: &str| -> Project {
            serde_yaml::from_str(&format!(
                "meta: {{ name: p, version: '1' }}\npage_layout: {{ size_mode: fixed }}\ntarget: {{ kind: {kind} }}\ntags: []\nsources: []\nalarms: []\n"
            ))
            .unwrap()
        };
        let pg: SynopticPage = serde_yaml::from_str(
            "id: pg1\nname: Tubi\nobjects:\n\
             - { id: curva, type: pipe, x: 0, y: 0, routing: bezier, points: [{x: 0, y: 0}, {x: 9, y: 9}] }\n\
             - { id: dritto, type: pipe, x: 0, y: 0, routing: orthogonal, points: [{x: 0, y: 0}, {x: 9, y: 9}] }",
        )
        .unwrap();
        let fp: crate::synoptic::FaceplateDef = serde_yaml::from_str(
            "id: linea\nlabel: Linea\nobjects:\n\
             - { id: arco, type: pipe, x: 0, y: 0, routing: bezier }\n\
             - { id: testo, type: text, x: 0, y: 0, routing: bezier }",
        )
        .unwrap();
        let bezier = |rs: &[Finding]| -> Vec<String> {
            rs.iter()
                .filter(|f| f.message.contains("`bezier`"))
                .map(|f| f.path.clone())
                .collect()
        };
        for kind in ["lvgl_framebuffer", "lvgl_wayland"] {
            let p = prog(kind);
            assert_eq!(
                bezier(&semantic(&p, std::slice::from_ref(&pg))),
                ["pages[Tubi].objects[curva].routing"],
                "{kind}"
            );
            assert_eq!(
                bezier(&rilievi_faceplate(&p, std::slice::from_ref(&fp))),
                ["faceplates[linea].objects[arco].routing"],
                "{kind}"
            );
        }
        // The web draws the bezier: nothing to say.
        let web = prog("web");
        assert!(bezier(&semantic(&web, &[pg])).is_empty());
        assert!(bezier(&rilievi_faceplate(&web, &[fp])).is_empty());
    }

    /// «Collaudo 2.26» di CasaDemo, 07-11-2026: un bottone che chiama una
    /// funzione fa già qualcosa, come uno con un'azione predefinita.
    #[test]
    fn un_bottone_che_chiama_una_funzione_non_e_senza_tag() {
        let prog = "meta: { name: p, version: '1' }\ntags: []\nsources: []\nalarms: []\nfunctions:\n- { id: f, name: saluta, code: 'pass' }\n";
        let p: Project = serde_yaml::from_str(prog).unwrap();
        let pagina: SynopticPage = serde_yaml::from_str(
            "id: h\nname: Home\nwidth: 1280\nheight: 800\nobjects:\n- { id: b, type: button, x: 10, y: 10, width: 100, height: 40, on_press_fn: saluta }\n- { id: c, type: button, x: 10, y: 60, width: 100, height: 40 }",
        )
        .unwrap();
        let rs = semantic(&p, &[pagina]);
        let senza: Vec<_> = rs
            .iter()
            .filter(|f| f.message.contains("senza tag"))
            .collect();
        assert_eq!(senza.len(), 1, "{rs:?}");
        assert!(senza[0].path.contains("objects[c]"), "{senza:?}");
    }

    /// CasaDemo, 18-10-2026: il navigatore sta nel piede della cornice, la
    /// pagina «Info» è una finestra popup e i bottoni aprono e chiudono la
    /// finestra. Erano sette avvisi falsi: cinque «non si esce» e due «senza tag».
    #[test]
    fn cornice_con_navigatore_e_finestre_non_danno_avvisi_falsi() {
        let prog = "meta: { name: p, version: '1' }\npage_layout: { size_mode: fixed, hide_viewer_chrome: true, cornice_predefinita: frame }\ntags: []\nsources: []\nalarms: []\n";
        let p: Project = serde_yaml::from_str(prog).unwrap();
        let home: SynopticPage = serde_yaml::from_str(
            "id: h\nname: Home\nwidth: 1280\nheight: 800\nobjects:\n- { id: b, type: button, x: 10, y: 300, width: 100, height: 40, button_action: { type: open_popup, page: i, params: {} } }",
        )
        .unwrap();
        let altra: SynopticPage =
            serde_yaml::from_str("id: a\nname: Altra\nwidth: 1280\nheight: 800\nobjects: []")
                .unwrap();
        let info: SynopticPage = serde_yaml::from_str(
            "id: i\nname: Info\nfinestra: { modale: true }\nobjects:\n- { id: c, type: button, x: 10, y: 10, width: 100, height: 40, button_action: { type: close_popup } }",
        )
        .unwrap();
        let cornice: crate::cornici::Cornice = serde_yaml::from_str(
            "id: frame\nnome: Frame\nlarghezza: 1280\naltezza: 800\ntestata: { altezza: 56 }\npiede: { altezza: 60 }\noggetti:\n- { id: n, type: page_navigator, x: 0, y: 742, width: 1280, height: 58 }",
        )
        .unwrap();
        let pagine = [home.clone(), altra.clone(), info];
        let mut rs = semantic(&p, &pagine);
        rs.extend(rilievi_cornici(&p, &pagine, std::slice::from_ref(&cornice)));
        assert!(!cita(&rs, "non si esce"), "{rs:?}");
        assert!(!cita(&rs, "senza tag"), "{rs:?}");

        // Senza navigatore nella cornice, l'avviso torna, una volta per pagina.
        let vuota = crate::cornici::Cornice {
            oggetti: vec![],
            ..cornice
        };
        let rs2 = rilievi_cornici(&p, &pagine, &[vuota]);
        assert_eq!(
            rs2.iter()
                .filter(|f| f.hint.as_deref().unwrap_or("").contains("non si esce"))
                .count(),
            2,
            "{rs2:?}"
        );
        assert!(!cita(&rs2, "«Info»"), "{rs2:?}");
    }

    /// Collaudo del 10-11-2026, Montagna: l'assistente ha messo il titolo
    /// nella testata e tre faceplate sul piede, e niente gliel'ha detto. Un
    /// rilievo per oggetto, con la fascia e l'area libera in numeri; niente
    /// per chi sta nell'area libera, niente per una pagina senza cornice.
    #[test]
    fn gli_oggetti_della_pagina_stanno_nell_area_libera_della_cornice() {
        let prog = "meta: { name: p, version: '1' }\npage_layout: { size_mode: fixed, cornice_predefinita: frame }\ntags: []\nsources: []\nalarms: []\n";
        let p: Project = serde_yaml::from_str(prog).unwrap();
        let cornice: crate::cornici::Cornice = serde_yaml::from_str(
            "id: frame\nnome: Frame\nlarghezza: 1280\naltezza: 800\ntestata: { altezza: 56 }\npiede: { altezza: 60 }\noggetti:\n- { id: titolo, type: text, x: 20, y: 0, width: 700, height: 56, text: '{{pagina.nome}}' }\n- { id: nav, type: page_navigator, x: 10, y: 748, width: 1260, height: 44 }",
        )
        .unwrap();
        let oggetti = "objects:\n\
            - { id: titolo_pagina, type: text, x: 300, y: 10, width: 500, height: 36, text: Vallone }\n\
            - { id: pompa1, type: faceplate, x: 40, y: 560, width: 300, height: 220 }\n\
            - { id: pompa2, type: faceplate, x: 400, y: 100, width: 300, height: 220 }\n";
        let vallone: SynopticPage = serde_yaml::from_str(&format!(
            "id: v\nname: Vallone\nwidth: 1280\nheight: 800\n{oggetti}"
        ))
        .unwrap();
        let senza: SynopticPage = serde_yaml::from_str(&format!(
            "id: s\nname: Senza\nwidth: 1280\nheight: 800\ncornice: null\n{oggetti}"
        ))
        .unwrap();
        let rs = rilievi_cornici(&p, &[vallone, senza], std::slice::from_ref(&cornice));
        let invasioni: Vec<&Finding> = rs.iter().filter(|f| f.message.contains("invade")).collect();
        assert_eq!(invasioni.len(), 2, "{rs:?}");

        let t = invasioni[0];
        assert_eq!(t.path, "pages[Vallone].objects[titolo_pagina]");
        assert!(t.message.contains("la testata (y da 0 a 56)"), "{t:?}");
        let h = t.hint.as_deref().unwrap();
        assert!(h.contains("copre un oggetto della cornice"), "{h}");
        assert!(
            h.contains("l'area libera è y da 56 a 740 (x da 0 a 1280)"),
            "{h}"
        );

        let b = invasioni[1];
        assert_eq!(b.path, "pages[Vallone].objects[pompa1]");
        assert!(b.message.contains("il piede (y da 740 a 800)"), "{b:?}");
        assert_eq!(b.severity, Severity::Warning);
        assert!(!cita(&rs, "pompa2"), "nell'area libera: {rs:?}");
        assert!(!cita(&rs, "pages[Senza]"), "senza cornice: {rs:?}");
    }

    /// Il rilievo sulle finestre di LVGL **dice il contrario di ieri**
    /// (22-10-2026), e senza un test una riga di testo come questa torna a
    /// mentire senza che nessuno se ne accorga: fino a ieri avvisava che «le
    /// finestre su LVGL non ci sono ancora», il che diceva a chi disegna di
    /// non usare una funzione che da oggi funziona.
    ///
    /// Adesso resta **una** differenza vera, e solo quella va detta: una
    /// pagina `modale: false` sul pannello si apre modale lo stesso.
    #[test]
    fn su_lvgl_si_avvisa_solo_per_la_finestra_non_modale() {
        let lvgl: Project = serde_yaml::from_str(
            "meta: { name: p, version: '1' }\ntarget: { kind: lvgl_framebuffer }\ntags: []\nsources: []\nalarms: []\n",
        )
        .unwrap();
        let web: Project = serde_yaml::from_str(
            "meta: { name: p, version: '1' }\ntags: []\nsources: []\nalarms: []\n",
        )
        .unwrap();
        let home: SynopticPage = serde_yaml::from_str(
            "id: h\nname: Home\nobjects:\n- { id: b, type: button, x: 10, y: 10, width: 100, height: 40, button_action: { type: open_popup, page: i, params: {} } }",
        )
        .unwrap();
        let fin = |modale: &str| -> SynopticPage {
            serde_yaml::from_str(&format!(
                "id: i\nname: Info\nfinestra: {{ modale: {modale} }}\nobjects: []"
            ))
            .unwrap()
        };

        // Modale su LVGL: niente da dire, si comporta come nel browser.
        let rs = rilievi_finestre(&lvgl, &[home.clone(), fin("true")]);
        assert!(
            rs.is_empty(),
            "una finestra modale su LVGL non ha niente di diverso: {rs:?}"
        );

        // La vecchia bugia non deve poter tornare.
        let rs = rilievi_finestre(&lvgl, &[home.clone(), fin("false")]);
        assert!(
            !cita(&rs, "non ci sono ancora"),
            "l'avviso vecchio e' falso dal 22-10-2026: {rs:?}"
        );
        assert!(!cita(&rs, "pagina intera"), "{rs:?}");
        assert!(
            cita(&rs, "modale"),
            "la differenza che resta va detta: {rs:?}"
        );

        // Nel browser «non modale» vuol dire davvero non modale: nessun avviso.
        let rs = rilievi_finestre(&web, &[home, fin("false")]);
        assert!(
            rs.is_empty(),
            "sul web non c'e' nessuna differenza da segnalare: {rs:?}"
        );
    }

    /// Su LVGL la barra del viewer **non esiste**, e non solo quando la si
    /// nasconde: il motore disegna la pagina e basta. La regola di sopra
    /// guardava solo `hide_viewer_chrome`, quindi un progetto per il pannello
    /// passava in silenzio — misurato il 24-09-2026 sul WP630, dove una pagina
    /// senza navigatore ha intrappolato il maintainer davanti allo schermo.
    #[test]
    fn su_lvgl_una_pagina_senza_uscita_si_dice_anche_senza_schermo_pieno() {
        let senza: SynopticPage = serde_yaml::from_str(
            "id: pg1\nname: Chiusa\nobjects:\n- { id: t, type: text, x: 10, y: 10, text: ciao }",
        )
        .unwrap();
        let altra: SynopticPage =
            serde_yaml::from_str("id: pg2\nname: Altra\nobjects: []").unwrap();

        // Tutti e due i motori LVGL, perché la commutazione non li distingue.
        for kind in ["lvgl_framebuffer", "lvgl_wayland"] {
            let prog = format!(
                "meta: {{ name: p, version: '1' }}\npage_layout: {{ size_mode: fixed }}\ntarget: {{ kind: {kind} }}\ntags: []\nsources: []\nalarms: []\n"
            );
            let p: Project = serde_yaml::from_str(&prog).unwrap();
            let rs = semantic(&p, &[senza.clone(), altra.clone()]);
            assert!(cita(&rs, "Chiusa"), "{kind}: {rs:?}");
            assert!(cita(&rs, "non si esce"), "{kind}: {rs:?}");
            // Il motivo dev'essere quello giusto: qui non c'entra lo schermo
            // pieno, e dire la ragione sbagliata manda a cercare nel posto
            // sbagliato.
            assert!(cita(&rs, "LVGL"), "{kind}: {rs:?}");
            // Resta un avviso: un progetto così si salva lo stesso.
            assert!(errori(&rs).iter().all(|f| !f.message.contains("Chiusa")));
            // Con un navigatore dentro non se ne parla più.
            let con: SynopticPage = serde_yaml::from_str(
                "id: pg1\nname: Chiusa\nobjects:\n- { id: n, type: page_navigator, x: 0, y: 430, width: 800, height: 46 }",
            )
            .unwrap();
            assert!(!cita(&semantic(&p, &[con, altra.clone()]), "Chiusa"));
        }

        // Sul web, senza schermo pieno, la barra c'è: non si dice niente.
        let web: Project = serde_yaml::from_str(
            "meta: { name: p, version: '1' }\npage_layout: { size_mode: fixed }\ntarget: { kind: web }\ntags: []\nsources: []\nalarms: []\n",
        )
        .unwrap();
        assert!(!cita(&semantic(&web, &[senza, altra]), "non si esce"));
    }

    // ── T-52: il fuori pagina spegne i rilievi semantici ────────────────────

    /// Un oggetto parcheggiato fuori dal foglio non viene disegnato, quindi il
    /// suo tag inesistente non è un problema di nessuno. Dentro, lo stesso
    /// oggetto lo è.
    #[test]
    fn un_oggetto_fuori_pagina_non_genera_rilievi_semantici() {
        let dentro = rilievi(PROGETTO, &format!(
            "id: pg1\nname: Prova\nwidth: 1280\nheight: 800\nobjects:\n{}",
            "  - { id: v1, type: text, x: 100, y: 100, width: 120, height: 40, tag: non.esiste }\n"));
        assert!(cita(&errori(&dentro), "non.esiste"), "{dentro:?}");

        let fuori = rilievi(PROGETTO, &format!(
            "id: pg1\nname: Prova\nwidth: 1280\nheight: 800\nobjects:\n{}",
            "  - { id: v1, type: text, x: 3000, y: 100, width: 120, height: 40, tag: non.esiste }\n"));
        assert!(!cita(&fuori, "non.esiste"), "{fuori:?}");
    }

    /// …ma non si spegne in silenzio: la pagina lo dice, una volta sola e col
    /// numero. È il presidio del rischio R8 — chi rimpicciolisce una pagina
    /// disabilita quel che resta fuori, e deve accorgersene senza aprire il
    /// viewer.
    #[test]
    fn la_pagina_avvisa_di_quanti_ne_sono_fuori() {
        let rs = rilievi(
            PROGETTO,
            &format!(
                "id: pg1\nname: Prova\nwidth: 1280\nheight: 800\nobjects:\n{}{}",
                "  - { id: r1, type: rect, x: 3000, y: 100, width: 120, height: 40 }\n",
                "  - { id: r2, type: rect, x: 100, y: 3000, width: 120, height: 40 }\n"
            ),
        );
        let avvisi: Vec<_> = rs
            .iter()
            .filter(|f| f.severity == Severity::Warning)
            .collect();
        assert_eq!(
            avvisi.len(),
            1,
            "un avviso per pagina, non uno per oggetto: {rs:?}"
        );
        assert_eq!(avvisi[0].path, "pages[Prova]");
        assert!(avvisi[0].message.contains('2'), "{:?}", avvisi[0].message);
    }

    /// Gli id duplicati restano accesi anche fuori pagina: un id doppio rompe
    /// l'ancoraggio delle pipe che sono rimaste dentro, e quella rottura non è
    /// parcheggiata insieme all'oggetto.
    #[test]
    fn gli_id_duplicati_si_vedono_anche_fuori_pagina() {
        let rs = rilievi(
            PROGETTO,
            &format!(
                "id: pg1\nname: Prova\nwidth: 1280\nheight: 800\nobjects:\n{}{}",
                "  - { id: dop, type: rect, x: 3000, y: 100, width: 120, height: 40 }\n",
                "  - { id: dop, type: rect, x: 3200, y: 100, width: 120, height: 40 }\n"
            ),
        );
        assert!(
            errori(&rs).iter().any(|f| f.message.contains("stesso id")),
            "{rs:?}"
        );
    }

    /// Pagina fluida: nessun bordo ⇒ niente è fuori ⇒ i rilievi restano tutti.
    /// È la regola unica dei tre punti di T-52, vista dal validatore.
    #[test]
    fn su_una_pagina_fluida_niente_e_fuori() {
        let rs = rilievi(PROGETTO, &pagina(
            "  - { id: v1, type: text, x: 9000, y: 9000, width: 120, height: 40, tag: non.esiste }\n"));
        assert!(cita(&errori(&rs), "non.esiste"), "{rs:?}");
        assert!(
            !rs.iter().any(|f| f.message.contains("fuori dal foglio")),
            "{rs:?}"
        );
    }

    #[test]
    fn un_campo_inventato_non_passa() {
        let pagine = vec![serde_json::json!({
            "id": "pg1", "name": "Prova",
            "objects": [{ "id": "b1", "type": "button", "x": 0, "y": 0, "etichetta": "Luce" }]
        })];
        let rs = unknown_fields(None, &pagine);
        assert_eq!(rs.len(), 1, "{rs:?}");
        assert!(rs[0].path.ends_with(".etichetta"));
    }

    /// Un campo storpiato deve sentirsi dire il nome giusto: è la differenza
    /// fra un modello che si corregge al primo giro e uno che ne fa tre.
    #[test]
    fn un_campo_storpiato_riceve_il_nome_giusto() {
        let pagine = vec![serde_json::json!({
            "id": "pg1", "name": "Prova",
            "objects": [{ "id": "b1", "type": "button", "x": 0, "y": 0, "lable": "Luce" }]
        })];
        let rs = unknown_fields(None, &pagine);
        assert_eq!(rs.len(), 1, "{rs:?}");
        assert!(
            rs[0].hint.as_ref().unwrap().contains("`label`"),
            "{:?}",
            rs[0].hint
        );
    }

    /// E una parola tutta diversa NON deve ricevere un suggerimento a caso:
    /// «etichetta» non è un refuso di «label», è un'altra lingua. Suggerire
    /// il campo meno lontano sarebbe peggio che tacere.
    #[test]
    fn una_parola_diversa_non_riceve_suggerimenti_a_caso() {
        let pagine = vec![serde_json::json!({
            "id": "pg1", "name": "Prova",
            "objects": [{ "id": "b1", "type": "button", "x": 0, "y": 0, "etichetta": "Luce" }]
        })];
        let rs = unknown_fields(None, &pagine);
        assert!(
            rs[0].hint.as_ref().unwrap().starts_with("chiedi lo schema"),
            "{:?}",
            rs[0].hint
        );
    }

    #[test]
    fn un_campo_giusto_passa() {
        let pagine = vec![serde_json::json!({
            "id": "pg1", "name": "Prova",
            "objects": [{ "id": "b1", "type": "button", "x": 0, "y": 0,
                          "label": "Luce", "tag": "luce.salotto", "write_value": true }]
        })];
        assert!(unknown_fields(None, &pagine).is_empty());
    }

    #[test]
    fn un_tipo_sconosciuto_non_passa() {
        let rs = rilievi(PROGETTO, &pagina("- { id: x, type: bottone, x: 0, y: 0 }"));
        assert!(cita(&errori(&rs), "bottone"), "{rs:?}");
    }

    #[test]
    fn un_tag_non_dichiarato_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: x, type: led, x: 0, y: 0, tag: inesistente }"),
        );
        assert!(cita(&errori(&rs), "inesistente"), "{rs:?}");
    }

    /// Phase B4 point 4: a pipe end on `<instance>/<child>`. `semantic`
    /// accepts it; the child and its port are checked against the definition.
    #[test]
    fn a_pipe_end_on_a_child_of_a_faceplate() {
        let prog = "meta: { name: p, version: '1' }\ntags: []\nsources: []\nalarms: []\n";
        let pg = pagina(
            "- { id: fp1, type: faceplate, x: 0, y: 0, faceplate_id: linea }\n\
             - { id: br, type: pipe, x: 0, y: 0, from_obj_id: fp1/cavo, from_port: 'at:0.5', points: [{x: 0, y: 0}, {x: 10, y: 10}] }\n\
             - { id: b2, type: pipe, x: 0, y: 0, from_obj_id: fp1/etichetta, from_port: 'at:0.5', to_obj_id: fp1/manca, points: [{x: 0, y: 0}, {x: 10, y: 10}] }\n\
             - { id: b3, type: pipe, x: 0, y: 0, from_obj_id: nessuno/cavo, points: [{x: 0, y: 0}, {x: 10, y: 10}] }",
        );
        let rs = rilievi(prog, &pg);
        assert!(!cita(&rs, "fp1/cavo"), "{rs:?}");
        assert!(!cita(&rs, "fp1/etichetta"), "{rs:?}");
        assert!(
            cita(&errori(&rs), "nessuno/cavo"),
            "an instance that is not there: {rs:?}"
        );

        let def: crate::synoptic::FaceplateDef = serde_yaml::from_str(
            "id: linea\nlabel: Linea\nobjects:\n- { id: cavo, type: pipe, x: 0, y: 0 }\n- { id: etichetta, type: text, x: 0, y: 0 }",
        )
        .unwrap();
        let pagina: SynopticPage = serde_yaml::from_str(&pg).unwrap();
        let rs = rilievi_figli_agganciati(&[pagina], &[def]);
        assert_eq!(rs.len(), 2, "{rs:?}");
        assert!(rs
            .iter()
            .any(|f| f.message.contains("manca") && f.severity == Severity::Error));
        assert!(rs
            .iter()
            .any(|f| f.message.contains("etichetta") && f.severity == Severity::Warning));
    }

    #[test]
    fn un_faceplate_dentro_un_faceplate_si_dice() {
        let fp: crate::synoptic::FaceplateDef = serde_yaml::from_str(
            "id: pompa\nlabel: Pompa\nobjects:\n- { id: m, type: faceplate, x: 0, y: 0, faceplate_id: motor_basic }\n- { id: r, type: rect, x: 0, y: 0 }",
        )
        .unwrap();
        let liscio: crate::synoptic::FaceplateDef = serde_yaml::from_str(
            "id: liscio\nlabel: L\nobjects:\n- { id: r, type: rect, x: 0, y: 0 }",
        )
        .unwrap();
        let web: Project = serde_yaml::from_str(
            "meta: { name: p, version: '1' }\ntags: []\nsources: []\nalarms: []\n",
        )
        .unwrap();
        let rs = rilievi_faceplate(&web, &[fp.clone(), liscio]);
        assert_eq!(rs.len(), 1, "{rs:?}");
        assert!(rs[0].message.contains("Pompa"));
        assert!(
            rs.iter().all(|f| f.severity == Severity::Warning),
            "un avviso, non un blocco"
        );
        let pannello: Project = serde_yaml::from_str(
            "meta: { name: p, version: '1' }\ntarget: { kind: lvgl_framebuffer }\ntags: []\nsources: []\nalarms: []\n",
        )
        .unwrap();
        assert!(rilievi_faceplate(&pannello, &[fp]).iter().any(|f| f
            .hint
            .as_deref()
            .unwrap_or("")
            .contains("non comparirà")));
    }

    #[test]
    fn un_segnaposto_di_faceplate_non_e_un_tag_rotto() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: x, type: led, x: 0, y: 0, tag: '{motore}.stato' }"),
        );
        assert!(errori(&rs).is_empty(), "{rs:?}");
    }

    /// Il difetto del 2026-08-31, quello che ha aperto Q27.
    #[test]
    fn una_stringa_su_un_tag_bool_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina(
                "- { id: x, type: button, x: 0, y: 0, tag: luce.salotto, write_value: 'true' }",
            ),
        );
        let e = errori(&rs);
        assert!(cita(&e, "write_value"), "{rs:?}");
        assert!(e[0].hint.as_ref().unwrap().contains("senza virgolette"));
    }

    #[test]
    fn un_booleano_vero_su_un_tag_bool_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: x, type: button, x: 0, y: 0, tag: luce.salotto, write_value: true }"),
        );
        assert!(errori(&rs).is_empty(), "{rs:?}");
    }

    /// Il simbolo che comanda (14-10-2026): i valori si misurano su
    /// `command_tag`, non su `tag` (che sul simbolo è la qualità).
    #[test]
    fn il_simbolo_che_comanda_scrive_nel_tipo_del_suo_command_tag() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: s, type: symbol, x: 0, y: 0, symbol_id: pump, command_tag: luce.salotto, write_value: 'true' }"));
        assert!(cita(&errori(&rs), "write_value"), "{rs:?}");
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: s, type: symbol, x: 0, y: 0, symbol_id: pump, command_tag: luce.salotto, button_mode: toggle }"));
        assert!(errori(&rs).is_empty(), "{rs:?}");
        // Un simbolo senza comando non è un comando: nessun avviso sul tag vuoto.
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: s, type: symbol, x: 0, y: 0, symbol_id: pump }"),
        );
        assert!(
            !rs.iter().any(|f| f.path.ends_with("command_tag")),
            "{rs:?}"
        );
        // Con il comando acceso e la variabile vuota, sì.
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: s, type: symbol, x: 0, y: 0, symbol_id: pump, command_tag: '' }"),
        );
        assert!(rs.iter().any(|f| f.path.ends_with("command_tag")), "{rs:?}");
    }

    /// Le bocche dei tubi (15-10-2026): un lato del riquadro o una bocca vera
    /// del simbolo passano, un nome inventato è un avviso con l'elenco giusto.
    #[test]
    fn la_bocca_di_un_tubo_deve_esistere_sul_simbolo() {
        let pagina_con = |porta: &str| {
            pagina(&format!(
            "- {{ id: pompa, type: symbol, x: 0, y: 0, width: 80, height: 80, symbol_id: \"lib:process/centrifugal-pump\" }}\n\
             - {{ id: t, type: pipe, x: 0, y: 0, from_obj_id: pompa, from_port: {porta}, points: [{{x: 0, y: 0}}, {{x: 100, y: 0}}] }}"))
        };
        let sul_capo =
            |rs: &[Finding]| rs.iter().filter(|f| f.path.ends_with(".from_port")).count();
        assert_eq!(sul_capo(&rilievi(PROGETTO, &pagina_con("n-top"))), 0);
        assert_eq!(sul_capo(&rilievi(PROGETTO, &pagina_con("left"))), 0);
        let rs = rilievi(PROGETTO, &pagina_con("n-bottom"));
        let f = rs
            .iter()
            .find(|f| f.path.ends_with(".from_port"))
            .expect("avviso");
        assert!(matches!(f.severity, Severity::Warning));
        assert!(f.hint.as_deref().unwrap().contains("n-left"), "{f:?}");
    }

    /// The parts bound in the page (19-11-2026): a missing tag and a value
    /// that isn't simple are errors; a tag with a value, or an empty scale,
    /// are warnings.
    #[test]
    fn the_bound_parts_of_a_symbol_are_checked() {
        let with = |parts: &str| {
            rilievi(PROGETTO, &pagina(&format!(
                "- {{ id: s, type: symbol, x: 0, y: 0, width: 80, height: 80, symbol_id: \"lib:process/centrifugal-pump\", symbol_parts: {parts} }}"
            )))
            .into_iter()
            .filter(|f| f.path.contains("symbol_parts"))
            .map(|f| (f.path.rsplit('.').next().unwrap().to_string(), matches!(f.severity, Severity::Error)))
            .collect::<Vec<_>>()
        };
        assert!(with(
            "{ rotor: { tag: luce.salotto }, gate: { value: true }, glow: { value: 0.5 } }"
        )
        .is_empty());
        assert_eq!(
            with("{ rotor: { tag: non.esiste } }"),
            [("tag".to_string(), true)]
        );
        assert_eq!(
            with("{ gate: { value: [1, 2] } }"),
            [("value".to_string(), true)]
        );
        assert_eq!(
            with("{ gate: { tag: pos, value: 1 } }"),
            [("value".to_string(), false)]
        );
        assert_eq!(
            with("{ gate: { tag: pos, min: 5, max: 5 } }"),
            [("max".to_string(), false)]
        );
    }

    /// A pump with a variant in the project: a pipe on `lib:…/centrifugal-pump`
    /// (or on `pump`) is checked against the variant's ports.
    #[test]
    fn a_pipe_on_a_library_symbol_with_a_variant_uses_the_variants_ports() {
        let mut v =
            crate::simboli_progetto::library_variant("lib:process/centrifugal-pump").unwrap();
        v = hmi_core::simboli_prj::explicit_ports(&v).unwrap();
        for op in v.ops.iter_mut() {
            if let hmi_core::simboli_prj::Op::Bocca { id: Some(id), .. } = op {
                *id = format!("inlet-{id}");
            }
        }
        let mut p: Project = serde_yaml::from_str(PROGETTO).unwrap();
        p.simboli = vec![v];
        for sid in ["lib:process/centrifugal-pump", "pump"] {
            let pagina_con = |porta: &str| -> SynopticPage {
                serde_yaml::from_str(&pagina(&format!(
                    "- {{ id: pompa, type: symbol, x: 0, y: 0, width: 80, height: 80, symbol_id: \"{sid}\" }}\n\
                     - {{ id: t, type: pipe, x: 0, y: 0, from_obj_id: pompa, from_port: {porta}, points: [{{x: 0, y: 0}}, {{x: 100, y: 0}}] }}"
                )))
                .unwrap()
            };
            let sul_capo =
                |rs: &[Finding]| rs.iter().filter(|f| f.path.ends_with(".from_port")).count();
            assert_eq!(
                sul_capo(&semantic(&p, &[pagina_con("inlet-n-top")])),
                0,
                "{sid}"
            );
            assert_eq!(
                sul_capo(&semantic(&p, &[pagina_con("n-top")])),
                1,
                "{sid}: the library's port is gone"
            );
        }
    }

    /// I simboli disegnati nel progetto (`prj:`): ci devono essere, e le loro
    /// bocche sono quelle compilate dalla descrizione.
    #[test]
    fn un_simbolo_del_progetto_deve_esistere_e_ha_le_sue_bocche() {
        let gabbia: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/simboli-prj/gabbia-laminazione.json"
        ))
        .unwrap();
        let mut p: Project = serde_yaml::from_str(PROGETTO).unwrap();
        p.simboli = vec![serde_json::from_value(gabbia).unwrap()];
        let pagina_con = |sid: &str, porta: &str| -> SynopticPage {
            serde_yaml::from_str(&pagina(&format!(
                "- {{ id: g, type: symbol, x: 0, y: 0, width: 120, height: 100, symbol_id: \"{sid}\" }}\n\
                 - {{ id: t, type: pipe, x: 0, y: 0, from_obj_id: g, from_port: {porta}, points: [{{x: 0, y: 0}}, {{x: 100, y: 0}}] }}"
            )))
            .unwrap()
        };
        let rs = semantic(&p, &[pagina_con("prj:gabbia-laminazione", "n-right")]);
        assert!(errori(&rs).is_empty(), "{rs:?}");
        assert!(
            !rs.iter().any(|f| f.path.ends_with(".from_port")),
            "n-right è una bocca: {rs:?}"
        );
        let rs = semantic(&p, &[pagina_con("prj:gabbia-laminazione", "n-top")]);
        let f = rs
            .iter()
            .find(|f| f.path.ends_with(".from_port"))
            .expect("n-top non c'è");
        assert!(f.hint.as_deref().unwrap().contains("n-left"), "{f:?}");
        // Uno che il progetto non ha è un errore, non un valore fuori enum.
        let rs = semantic(&p, &[pagina_con("prj:non-esiste", "left")]);
        let e = errori(&rs);
        assert!(
            e.iter().any(|f| f.message.contains("prj:non-esiste")),
            "{rs:?}"
        );
    }

    /// A custom symbol drawn as free SVG (G3): its ports are the ones it
    /// declares, and ports that cannot be placed are said.
    #[test]
    fn a_custom_symbol_has_the_ports_it_declares() {
        let mut p: Project = serde_yaml::from_str(PROGETTO).unwrap();
        p.custom_symbols = serde_yaml::from_str(
            "- id: cyclone\n  label: Cyclone\n  attribution: { author: a, source: s, license: l }\n  \
               svg: <svg/>\n  view_box: [80, 120]\n  ports:\n    \
               - { id: n-left, x: 0, y: 20, side: left, d: 10 }\n    \
               - { id: n-bottom, x: 40, y: 120, side: bottom, d: 10 }\n\
             - id: plain\n  label: Plain\n  attribution: { author: a, source: s, license: l }\n  svg: <svg/>\n",
        )
        .unwrap();
        let page_with = |sid: &str, port: &str| -> SynopticPage {
            serde_yaml::from_str(&pagina(&format!(
                "- {{ id: c, type: symbol, x: 0, y: 0, width: 80, height: 120, symbol_id: \"{sid}\" }}\n\
                 - {{ id: t, type: pipe, x: 0, y: 0, from_obj_id: c, from_port: {port}, points: [{{x: 0, y: 0}}, {{x: 100, y: 0}}] }}"
            )))
            .unwrap()
        };
        let on_end = |rs: &[Finding]| -> Option<Finding> {
            rs.iter().find(|f| f.path.ends_with(".from_port")).cloned()
        };
        let rs = semantic(&p, &[page_with("custom:cyclone", "n-bottom")]);
        assert!(errori(&rs).is_empty(), "{rs:?}");
        assert!(on_end(&rs).is_none(), "n-bottom is a port: {rs:?}");
        let f = on_end(&semantic(&p, &[page_with("custom:cyclone", "n-top")])).expect("no n-top");
        assert!(matches!(f.severity, Severity::Warning));
        assert!(
            f.hint.as_deref().unwrap().contains("n-left, n-bottom"),
            "{f:?}"
        );
        // A custom symbol without ports keeps the five anchors of its box.
        assert!(on_end(&semantic(&p, &[page_with("custom:plain", "left")])).is_none());
        assert!(on_end(&semantic(&p, &[page_with("custom:plain", "n-left")])).is_some());

        // Ports outside the drawing are an error of the project; ports with
        // no size of the drawing are ignored, and said.
        p.custom_symbols[0].ports.as_mut().unwrap()[0].x = 200.0;
        p.custom_symbols[1].ports = p.custom_symbols[0].ports.clone();
        let rs = custom_symbol_ports_findings(&p);
        assert!(
            rs.iter().any(|f| matches!(f.severity, Severity::Error)
                && f.path == "project.custom_symbols[cyclone].ports"
                && f.message.contains("outside the drawing")),
            "{rs:?}"
        );
        assert!(
            rs.iter().any(|f| matches!(f.severity, Severity::Warning)
                && f.path == "project.custom_symbols[plain].ports"),
            "{rs:?}"
        );
        // The Save of the IDE refuses what is an error here, and only that:
        // ignored ports pass, they are a warning.
        let refused = |s: &hmi_core::CustomSymbol| crate::router::custom_symbol_ports_errors(s);
        assert!(refused(&p.custom_symbols[0]).unwrap()[0].contains("outside the drawing"));
        assert!(refused(&p.custom_symbols[1]).is_none());

        // A drawing imported by hand, 64 × 64, with ports added in
        // project.yaml: off the grid of 10, and both engines place its ports.
        // Neither the validator nor the Save has anything to say.
        p.custom_symbols[0].view_box = Some([64.0, 64.0]);
        {
            let ports = p.custom_symbols[0].ports.as_mut().unwrap();
            ports[0].x = 0.0;
            ports[1].y = 64.0;
        }
        p.custom_symbols.truncate(1);
        assert!(
            custom_symbol_ports_findings(&p).is_empty(),
            "{:?}",
            custom_symbol_ports_findings(&p)
        );
        assert!(refused(&p.custom_symbols[0]).is_none());
    }

    #[test]
    fn due_simboli_uno_sopra_l_altro_sono_un_avviso() {
        let pagina_con = |x2: i32| {
            pagina(
                &format!(
            "- {{ id: a, type: symbol, x: 0, y: 0, width: 100, height: 100, symbol_id: pump }}\n\
             - {{ id: b, type: symbol, x: {x2}, y: 0, width: 100, height: 100, symbol_id: pump }}"),
            )
        };
        let copre = |rs: &[Finding]| rs.iter().any(|f| f.message.contains("copre"));
        assert!(
            copre(&rilievi(PROGETTO, &pagina_con(50))),
            "metà sopra: avviso"
        );
        assert!(
            !copre(&rilievi(PROGETTO, &pagina_con(90))),
            "un bordo che si tocca non conta"
        );
        assert!(!copre(&rilievi(PROGETTO, &pagina_con(200))));
        let rs = rilievi(PROGETTO, &pagina_con(50));
        assert!(rs
            .iter()
            .filter(|f| f.message.contains("copre"))
            .all(|f| matches!(f.severity, Severity::Warning)));
    }

    #[test]
    fn un_valore_fuori_dall_enum_non_passa() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: x, type: button, x: 0, y: 0, tag: luce.salotto, button_mode: interruttore }"));
        let e = errori(&rs);
        assert!(cita(&e, "button_mode"), "{rs:?}");
        // L'elenco dei valori validi è la parte che permette di correggersi.
        assert!(
            e[0].hint.as_ref().unwrap().contains("toggle"),
            "{:?}",
            e[0].hint
        );
    }

    /// I sedici pulsanti rotti dei modelli demo, il 2026-08-28.
    #[test]
    fn una_navigazione_verso_il_nulla_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: x, type: navbutton, x: 0, y: 0, target_page: pagina_che_non_ce }"),
        );
        assert!(cita(&errori(&rs), "pagina_che_non_ce"), "{rs:?}");
    }

    #[test]
    fn una_navigazione_verso_la_propria_pagina_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: x, type: navbutton, x: 0, y: 0, target_page: pg1 }"),
        );
        assert!(errori(&rs).is_empty(), "{rs:?}");
    }

    #[test]
    fn points_su_una_line_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: x, type: line, x: 0, y: 0, points: [[0,0],[10,10]] }"),
        );
        assert!(cita(&errori(&rs), "points"), "{rs:?}");
    }

    #[test]
    fn una_cella_di_griglia_con_objects_non_passa() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: g, type: grid, x: 0, y: 0, grid_cells: [{ row: 0, col: 0, objects: [] }] }"));
        assert!(cita(&errori(&rs), "child"), "{rs:?}");
    }

    #[test]
    fn una_pipe_ancorata_al_nulla_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: p, type: pipe, x: 0, y: 0, from_obj_id: fantasma }"),
        );
        assert!(cita(&errori(&rs), "fantasma"), "{rs:?}");
    }

    #[test]
    fn a_branch_on_a_pipe_passes_and_a_cycle_does_not() {
        // Phase B4 (02-12-2026).
        let ramo = "- { id: a, type: pipe, x: 0, y: 0, points: [{x: 0, y: 0}, {x: 100, y: 0}] }\n\
                    - { id: b, type: pipe, x: 0, y: 0, from_obj_id: a, from_port: 'at:0.5', points: [{x: 0, y: 0}, {x: 50, y: 80}] }";
        let rs = rilievi(PROGETTO, &pagina(ramo));
        assert!(!cita(&rs, "at:0.5"), "{rs:?}");
        assert!(errori(&rs).is_empty(), "{rs:?}");
        let ciclo = "- { id: a, type: pipe, x: 0, y: 0, from_obj_id: b, from_port: 'at:0.5', points: [{x: 0, y: 0}, {x: 100, y: 0}] }\n\
                     - { id: b, type: pipe, x: 0, y: 0, from_obj_id: a, from_port: 'at:0.5', points: [{x: 0, y: 0}, {x: 50, y: 80}] }";
        let rs = rilievi(PROGETTO, &pagina(ciclo));
        assert!(cita(&errori(&rs), "agganciato a lui"), "{rs:?}");
        let fuori = "- { id: r, type: rect, x: 0, y: 0, width: 10, height: 10 }\n\
                     - { id: b, type: pipe, x: 0, y: 0, from_obj_id: r, from_port: 'at:0.5', points: [{x: 0, y: 0}, {x: 50, y: 80}] }";
        let rs = rilievi(PROGETTO, &pagina(fuori));
        assert!(cita(&rs, "vale solo su un altro tubo"), "{rs:?}");
    }

    #[test]
    fn un_calcolato_che_legge_un_tag_inesistente_e_un_avviso() {
        let progetto = r#"
meta: { name: prova, version: "1.0.0" }
tags:
  - { id: pos, data_type: float }
  - { id: somma, data_type: float, expression: "(tags.get('pos') or 0) + (tags.get('vecchio') or 0) + tags['altro']" }
  - { id: dinamico, data_type: float, expression: "tags[k]" }
sources: []
alarms: []
"#;
        let rs = rilievi(progetto, &pagina("- { id: x, type: text, x: 0, y: 0 }"));
        let avvisi: Vec<_> = rs
            .iter()
            .filter(|f| {
                f.severity == Severity::Warning && f.path == "project.tags[somma].expression"
            })
            .collect();
        assert_eq!(avvisi.len(), 1, "{rs:?}");
        assert!(
            avvisi[0].message.contains("`altro`, `vecchio`"),
            "{:?}",
            avvisi[0]
        );
        assert!(!rs.iter().any(|f| f.path.contains("dinamico")), "{rs:?}");
        assert!(!cita(&errori(&rs), "somma"), "{rs:?}");
    }

    #[test]
    fn un_comando_su_un_tag_calcolato_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: x, type: button, x: 0, y: 0, tag: calcolato }"),
        );
        assert!(cita(&errori(&rs), "calcolato"), "{rs:?}");
    }

    /// T-69 Fase D — stessa guardia del tag con espressione, per un tag con
    /// generatore attivo.
    #[test]
    fn un_comando_su_un_tag_generato_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: x, type: button, x: 0, y: 0, tag: generato }"),
        );
        assert!(cita(&errori(&rs), "generato"), "{rs:?}");
    }

    // ── Script globali e cron ────────────────────────────────────────────────

    /// **Il verso che è cambiato il 2026-09-03.** `*/5 * * * *` è la prima cosa
    /// che chiunque scrive per «ogni cinque minuti»: prima il parser non lo
    /// capiva, il campo diventava un insieme vuoto e lo script non partiva mai
    /// in silenzio, quindi il validatore lo bocciava — giustamente. Ora il
    /// parser lo capisce, e **il validatore deve tacere**: un validatore che
    /// boccia un cron valido fa riscrivere codice che andava bene, e insegna a
    /// ignorarlo.
    ///
    /// Questo test è lo stesso di prima con l'aspettativa rovesciata, e lo dice
    /// apposta: è il punto in cui le due copie delle regole avrebbero divergiuto
    /// se il parser fosse rimasto in due posti.
    #[test]
    fn un_cron_con_i_passi_ora_passa_pulito() {
        let prog = format!("{PROGETTO}global_scripts:\n              - {{ id: ogni5, trigger: {{ kind: cron, schedule: \"*/5 * * * *\" }},                  code: \"print(1)\" }}\n");
        let rs = rilievi(&prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(
            !cita(&rs, "schedule"),
            "nessun rilievo atteso su `*/5`: {rs:?}"
        );
    }

    /// Ciò che il parser **non** capisce resta un errore, e deve dire la
    /// conseguenza — non che l'espressione è invalida, ma che lo script non
    /// verrebbe schedulato.
    #[test]
    fn un_cron_illeggibile_non_passa_e_dice_la_conseguenza() {
        let prog = format!("{PROGETTO}global_scripts:\n              - {{ id: rotto, trigger: {{ kind: cron, schedule: \"*/0 pippo * * *\" }},                  code: \"print(1)\" }}\n");
        let rs = rilievi(&prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        let e = errori(&rs);
        assert!(
            cita(&e, "NON verrebbe schedulato"),
            "deve dire la conseguenza, non solo che è invalido: {rs:?}"
        );
    }

    /// Il verso opposto, altrettanto importante: la forma che il parser capisce
    /// deve passare **pulita**. Un validatore che si lamenta di un cron valido
    /// insegna a ignorarlo.
    #[test]
    fn un_cron_a_lista_di_interi_passa_pulito() {
        let prog = format!("{PROGETTO}global_scripts:\n              - {{ id: ogni5, trigger: {{ kind: cron,                  schedule: \"0,5,10,15,20,25,30,35,40,45,50,55 * * * *\" }},                  code: \"print(1)\" }}\n");
        let rs = rilievi(&prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(
            !cita(&rs, "schedule"),
            "nessun rilievo atteso sul cron: {rs:?}"
        );
    }

    /// Un cron corto è un **avviso**, non un errore: `30 4` gira davvero, solo
    /// molto più spesso di quanto chi l'ha scritto pensasse. Bocciarlo
    /// fermerebbe uno script che oggi funziona, e togliere di mezzo in silenzio
    /// qualcosa che andava è peggio del difetto che stiamo correggendo.
    #[test]
    fn un_cron_con_meno_di_cinque_campi_avvisa_ma_non_e_errore() {
        let prog = format!("{PROGETTO}global_scripts:\n              - {{ id: corto, trigger: {{ kind: cron, schedule: \"30 4\" }},                  code: \"print(1)\" }}\n");
        let rs = rilievi(&prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(cita(&rs, "cinque"), "l'avviso ci deve essere: {rs:?}");
        assert!(
            !cita(&errori(&rs), "cinque"),
            "ma non come errore, o si blocca un salvataggio buono: {rs:?}"
        );
    }

    #[test]
    fn uno_script_su_un_tag_inesistente_non_passa() {
        let prog = format!("{PROGETTO}global_scripts:\n              - {{ id: s1, trigger: {{ kind: tag_change, tag: mai.dichiarato }},                  code: \"print(1)\" }}\n");
        let rs = rilievi(&prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(cita(&errori(&rs), "mai.dichiarato"), "{rs:?}");
    }

    #[test]
    fn un_intervallo_di_zero_secondi_non_passa() {
        let prog = format!("{PROGETTO}global_scripts:\n              - {{ id: s1, trigger: {{ kind: interval, interval_s: 0 }},                  code: \"print(1)\" }}\n");
        let rs = rilievi(&prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(cita(&errori(&rs), "interval_s"), "{rs:?}");
    }

    /// T-69 fase B: `interval_ms` è additivo — quando presente vince su
    /// `interval_s`, quindi `interval_s: 0` accanto a un `interval_ms` valido
    /// non deve far scattare l'errore pensato per il caso senza `interval_ms`.
    #[test]
    fn interval_ms_valido_copre_interval_s_a_zero() {
        let prog = format!("{PROGETTO}global_scripts:\n              - {{ id: s1, trigger: {{ kind: interval, interval_s: 0, interval_ms: 100 }},                  code: \"print(1)\" }}\n");
        let rs = rilievi(&prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(
            !cita(&errori(&rs), "interval_s"),
            "interval_ms presente e valido, interval_s non conta: {rs:?}"
        );
    }

    #[test]
    fn un_intervallo_di_zero_millisecondi_non_passa() {
        let prog = format!("{PROGETTO}global_scripts:\n              - {{ id: s1, trigger: {{ kind: interval, interval_s: 1, interval_ms: 0 }},                  code: \"print(1)\" }}\n");
        let rs = rilievi(&prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(cita(&errori(&rs), "interval_ms"), "{rs:?}");
    }

    #[test]
    fn due_script_globali_con_lo_stesso_id_non_passano() {
        let prog = format!("{PROGETTO}global_scripts:\n              - {{ id: doppio, trigger: {{ kind: startup }}, code: \"print(1)\" }}\n              - {{ id: doppio, trigger: {{ kind: startup }}, code: \"print(2)\" }}\n");
        let rs = rilievi(&prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(cita(&errori(&rs), "due volte"), "{rs:?}");
    }

    /// Il buco delle griglie: un bottone **dentro una cella** che punta a una
    /// funzione inesistente. Prima passava — il ciclo guardava solo il primo
    /// livello — e il gesto restava muto sul pannello.
    #[test]
    fn una_funzione_inesistente_dentro_una_cella_di_griglia_non_passa() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: g, type: grid, x: 0, y: 0, grid_cells: [{ row: 0, col: 0, child: { id: b, type: button, x: 0, y: 0, tag: luce.salotto, on_press_fn: mai_scritta } }] }"));
        assert!(
            cita(&errori(&rs), "mai_scritta"),
            "l'oggetto dentro la cella deve essere controllato: {rs:?}"
        );
    }

    /// E lo stesso per un tag: dentro una cella non c'è nessuna ragione per cui
    /// un riferimento sbagliato debba passare.
    #[test]
    fn un_tag_inesistente_dentro_una_cella_di_griglia_non_passa() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: g, type: grid, x: 0, y: 0, grid_cells: [{ row: 0, col: 0, child: { id: l, type: led, x: 0, y: 0, tag: mai.dichiarato } }] }"));
        assert!(cita(&errori(&rs), "mai.dichiarato"), "{rs:?}");
    }

    // ── 0a: i campi-tag "a collezione" — mai controllati finché la validazione
    // guardava solo CAMPI_TAG (campi stringa di primo livello). Un trend con un
    // tag inesistente in `trend_tags` non dice niente e resta piatto.

    #[test]
    fn un_tag_inesistente_in_trend_tags_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina(
                "- { id: t, type: trend, x: 0, y: 0, width: 200, height: 100, \
                 trend_tags: [{ tag: pos, label: a }, { tag: mai.in.trend, label: b }] }",
            ),
        );
        assert!(cita(&errori(&rs), "mai.in.trend"), "{rs:?}");
    }

    /// `xy_series` porta DUE tag per voce: `tag` (X) e `y_tag` (Y), non uno.
    #[test]
    fn un_tag_inesistente_in_xy_series_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina(
                "- { id: p, type: xy_plot, x: 0, y: 0, width: 200, height: 100, \
                 xy_series: [{ tag: pos, y_tag: mai.in.xy, label: a }] }",
            ),
        );
        assert!(cita(&errori(&rs), "mai.in.xy"), "{rs:?}");
    }

    #[test]
    fn un_tag_inesistente_in_table_rows_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina(
                "- { id: tb, type: table, x: 0, y: 0, width: 200, height: 100, \
                 table_rows: [{ tag: mai.in.tabella, label: a }] }",
            ),
        );
        assert!(cita(&errori(&rs), "mai.in.tabella"), "{rs:?}");
    }

    #[test]
    fn un_tag_inesistente_in_bar_series_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina(
                "- { id: bc, type: bar_chart, x: 0, y: 0, width: 200, height: 100, \
                 bar_series: [{ tag: mai.in.barre, label: a }] }",
            ),
        );
        assert!(cita(&errori(&rs), "mai.in.barre"), "{rs:?}");
    }

    #[test]
    fn un_tag_inesistente_in_pie_slices_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina(
                "- { id: pc, type: pie_chart, x: 0, y: 0, width: 200, height: 100, \
                 pie_slices: [{ tag: mai.in.torta, label: a }] }",
            ),
        );
        assert!(cita(&errori(&rs), "mai.in.torta"), "{rs:?}");
    }

    /// `bindings` in forma stringa: il valore È l'id di tag (forma storica).
    #[test]
    fn un_binding_stringa_su_un_tag_inesistente_non_passa() {
        let rs = rilievi(
            PROGETTO,
            &pagina("- { id: r, type: rect, x: 0, y: 0, bindings: { fill: mai.in.binding } }"),
        );
        assert!(cita(&errori(&rs), "mai.in.binding"), "{rs:?}");
    }

    /// `bindings` in forma oggetto: `{tag, in_min…out_max, clamp}`.
    #[test]
    fn un_binding_oggetto_su_un_tag_inesistente_non_passa() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: r, type: rect, x: 0, y: 0, bindings: { fill: { tag: mai.in.binding, in_min: 0, in_max: 100 } } }"));
        assert!(cita(&errori(&rs), "mai.in.binding"), "{rs:?}");
    }

    /// Un binding a espressione (`{expr}`) non è controllato: le dipendenze
    /// sono dentro una stringa di espressione, non un id nudo, e cercarle per
    /// sottostringa darebbe falsi positivi — lo stesso limite dichiarato per
    /// script e funzioni Python in `search/tagUsage.ts`.
    #[test]
    fn un_binding_a_espressione_non_e_controllato() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: r, type: rect, x: 0, y: 0, bindings: { fill: { expr: 'tags[\"mai.dichiarato\"]' } } }"));
        assert!(!cita(&errori(&rs), "mai.dichiarato"), "{rs:?}");
    }

    /// Il `visible_tag` di una CELLA (non del suo `child`) non passava da
    /// nessun controllo: è un campo della cella stessa, dentro il `Value`
    /// opaco di `grid_cells`.
    #[test]
    fn il_visible_tag_di_una_cella_inesistente_non_passa() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: g, type: grid, x: 0, y: 0, grid_cells: [{ row: 0, col: 0, visible_tag: mai.in.cella }] }"));
        assert!(cita(&errori(&rs), "mai.in.cella"), "{rs:?}");
    }

    /// Una sotto-cella (`sub.a`/`sub.b`, ricorsiva senza limite di profondità)
    /// non veniva mai visitata: solo `child` di primo livello lo era.
    #[test]
    fn un_tag_inesistente_dentro_una_sotto_cella_non_passa() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: g, type: grid, x: 0, y: 0, grid_cells: [{ row: 0, col: 0, \
                 sub: { a: { visible_tag: mai.in.subcella }, \
                        b: { sub: { a: { child: { id: l, type: led, x: 0, y: 0, tag: mai.annidato } } } } } }] }"));
        let e = errori(&rs);
        assert!(cita(&e, "mai.in.subcella"), "{rs:?}");
        assert!(cita(&e, "mai.annidato"), "{rs:?}");
    }

    #[test]
    fn una_funzione_inesistente_non_passa() {
        let rs = rilievi(PROGETTO, &pagina(
            "- { id: x, type: button, x: 0, y: 0, tag: luce.salotto, on_press_fn: mai_scritta }"));
        assert!(cita(&errori(&rs), "mai_scritta"), "{rs:?}");
    }

    /// Phase C2: a history entry for a leaf that is not there is a warning.
    #[test]
    fn a_history_entry_for_a_missing_leaf_is_a_warning() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
types:
  - id: Motore
    members: [{ name: giri, data_type: f32 }]
tags:
  - { id: m1, type_ref: Motore, member_history: { giri: true, vecchio: false } }
"#;
        let rs = rilievi(prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        let w: Vec<_> = rs
            .iter()
            .filter(|x| x.path.ends_with("member_history"))
            .collect();
        assert_eq!(w.len(), 1, "{rs:?}");
        assert!(w[0].message.contains("vecchio"));
        assert!(errori(&rs)
            .iter()
            .all(|f| !f.path.ends_with("member_history")));
    }

    /// Phase C3: a role for a missing leaf, or a word that is not a role, is
    /// a warning.
    #[test]
    fn a_write_role_for_a_missing_leaf_or_a_bad_role_is_a_warning() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
types:
  - id: Motore
    members: [{ name: giri, data_type: f32 }]
tags:
  - { id: m1, type_ref: Motore, member_write_roles: { giri: Boss, vecchio: Viewer } }
"#;
        let rs = rilievi(prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        let w: Vec<_> = rs
            .iter()
            .filter(|x| x.path.ends_with("member_write_roles"))
            .collect();
        assert_eq!(w.len(), 2, "{rs:?}");
        assert!(w.iter().any(|f| f.message.contains("vecchio")));
        assert!(w.iter().any(|f| f.message.contains("Boss")));
    }

    /// Fase 1b: un'istanza dichiara le sue foglie, e una foglia vale come un
    /// tag dichiarato. Senza, ogni oggetto legato a `motore1.velocita`
    /// risulterebbe rotto.
    #[test]
    fn le_foglie_di_unistanza_sono_riferimenti_validi() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
types:
  - id: Motore
    members:
      - { name: velocita, data_type: f32 }
      - { name: marcia, data_type: bool }
tags:
  - { id: motore1, type_ref: Motore }
sources: []
alarms: [{ id: al, tag: motore1.velocita, levels: [{ condition: { kind: above, threshold: 10 }, message: troppo veloce }] }]
"#;
        let rs = rilievi(
            prog,
            &pagina("- { id: t, type: text, x: 0, y: 0, tag: motore1.velocita }"),
        );
        assert!(errori(&rs).is_empty(), "{rs:?}");
        // una foglia che non esiste invece si vede
        let rs = rilievi(
            prog,
            &pagina("- { id: t, type: text, x: 0, y: 0, tag: motore1.inesistente }"),
        );
        assert!(cita(&errori(&rs), "motore1.inesistente"), "{rs:?}");
    }

    /// Un id piatto sotto la radice di un'istanza, che non è un suo membro, il
    /// runtime non lo raggiunge mai (04-11-2026, `sala.comfort_index`).
    #[test]
    fn un_piatto_sotto_un_istanza_e_un_errore() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
types:
  - id: stanza
    members:
      - { name: temperatura, data_type: f32 }
tags:
  - { id: sala, type_ref: stanza }
  - { id: sala.comfort_index, data_type: f32 }
  - { id: salame.x, data_type: f32 }
sources: []
"#;
        let rs = rilievi(prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(cita(&errori(&rs), "sala.comfort_index"), "{rs:?}");
        // `salame.x` non sta sotto `sala`: la radice si legge fino al punto.
        assert!(!cita(&errori(&rs), "salame.x"), "{rs:?}");
    }

    /// Due livelli dello stesso allarme con la **stessa severità** sono di
    /// solito un refuso — misurato il 24-09-2026 sul progetto del maintainer,
    /// che aveva Critical a 70 e Critical a 80. Non è un errore: si salva, e
    /// le due soglie restano distinte finché una sola è vera. È un avviso
    /// perché sul pannello le due soglie diventano indistinguibili.
    #[test]
    fn due_livelli_con_la_stessa_severita_si_dicono() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
tags: [{ id: t1, data_type: f32 }]
sources: []
alarms:
  - id: al
    tag: t1
    levels:
      - { condition: { kind: above, threshold: 70 }, severity: Critical, message: settanta }
      - { condition: { kind: above, threshold: 80 }, severity: Critical, message: ottanta }
"#;
        let rs = rilievi(prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(cita(&rs, "Critical"), "{rs:?}");
        assert!(cita(&rs, "al"), "{rs:?}");
        // Avviso, non errore: il progetto si salva lo stesso.
        assert!(
            errori(&rs).iter().all(|f| !f.message.contains("Critical")),
            "{rs:?}"
        );

        // Severità diverse: nessun rilievo. È il caso normale.
        let ok = prog.replace(
            "- { condition: { kind: above, threshold: 70 }, severity: Critical, message: settanta }",
            "- { condition: { kind: above, threshold: 70 }, severity: Warning, message: settanta }",
        );
        let rs = rilievi(&ok, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        assert!(!cita(&rs, "stessa severità"), "{rs:?}");
    }

    /// Un id piatto che coincide con un percorso: la risoluzione prova
    /// l'esatto per primo, quindi la foglia diventerebbe irraggiungibile.
    #[test]
    fn un_id_piatto_che_collide_con_un_percorso_non_passa() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
types:
  - id: Motore
    members: [{ name: velocita, data_type: f32 }]
tags:
  - { id: motore1, type_ref: Motore }
  - { id: motore1.velocita, data_type: f64 }
sources: []
alarms: []
"#;
        let rs = rilievi(prog, &pagina("- { id: x, type: rect, x: 0, y: 0 }"));
        assert!(cita(&errori(&rs), "non si raggiunge"), "{rs:?}");
    }

    #[test]
    fn i_tipi_malformati_si_vedono() {
        let base = |types: &str, tags: &str| {
            format!("meta: {{ name: prova, version: \"1.0.0\" }}\ntypes:\n{types}tags:\n{tags}sources: []\nalarms: []\n")
        };
        // ciclo
        let rs = rilievi(
            &base("  - { id: A, members: [{ name: b, type_ref: B }] }\n  - { id: B, members: [{ name: a, type_ref: A }] }\n", "  - { id: x, type_ref: A }\n"),
            &pagina("- { id: r, type: rect, x: 0, y: 0 }"),
        );
        assert!(cita(&errori(&rs), "ciclo"), "{rs:?}");
        // type_ref inesistente
        let rs = rilievi(
            &base(
                "  - { id: A, members: [{ name: v, data_type: f32 }] }\n",
                "  - { id: x, type_ref: Bho }\n",
            ),
            &pagina("- { id: r, type: rect, x: 0, y: 0 }"),
        );
        assert!(cita(&errori(&rs), "Bho"), "{rs:?}");
        // membro senza tipo, e tipo scalare inventato
        let rs = rilievi(
            &base(
                "  - { id: A, members: [{ name: v }, { name: w, data_type: real }] }\n",
                "  - { id: x, type_ref: A }\n",
            ),
            &pagina("- { id: r, type: rect, x: 0, y: 0 }"),
        );
        assert!(cita(&errori(&rs), "non dice di che tipo"), "{rs:?}");
        assert!(cita(&errori(&rs), "real"), "{rs:?}");
        // array con dimensione zero
        let rs = rilievi(
            &base(
                "  - { id: A, members: [{ name: v, data_type: f32 }] }\n",
                "  - { id: x, type_ref: A, array: [0] }\n",
            ),
            &pagina("- { id: r, type: rect, x: 0, y: 0 }"),
        );
        assert!(cita(&errori(&rs), "dimensione zero"), "{rs:?}");
        // un'istanza non può essere calcolata
        let rs = rilievi(
            &base(
                "  - { id: A, members: [{ name: v, data_type: f32 }] }\n",
                "  - { id: x, type_ref: A, expression: \"1\" }\n",
            ),
            &pagina("- { id: r, type: rect, x: 0, y: 0 }"),
        );
        assert!(cita(&errori(&rs), "calcolato"), "{rs:?}");
    }

    #[test]
    fn un_blocco_troppo_lungo_o_rovesciato_e_un_errore() {
        let prog = |blocchi: &str| {
            format!(
                "meta: {{ name: prova, version: \"1.0.0\" }}\ntags: []\nsources:\n  - {{ kind: modbus_tcp, id: inv, host: h, devices: [{{ unit_id: 1, blocchi: [{blocchi}] }}] }}\nalarms: []\n"
            )
        };
        let p = pagina("- { id: x, type: rect, x: 0, y: 0 }");
        assert!(!cita(
            &errori(&rilievi(&prog("{ da: 512, a: 597 }"), &p)),
            "blocchi"
        ));
        assert!(cita(
            &errori(&rilievi(&prog("{ da: 0, a: 125 }"), &p)),
            "blocchi[0]"
        ));
        assert!(cita(
            &errori(&rilievi(&prog("{ da: 10, a: 5 }"), &p)),
            "blocchi[0]"
        ));
        assert!(!cita(
            &errori(&rilievi(&prog("{ area: coil, da: 0, a: 999 }"), &p)),
            "blocchi"
        ));
    }

    #[test]
    fn pubblicazioni_che_non_possono_partire() {
        let prog = |pubblica: &str| {
            format!(
                "meta: {{ name: prova, version: \"1.0.0\" }}\ntags: []\nsources:\n  - {{ kind: mqtt, id: casa, host: h, topics: [], pubblica: [{pubblica}] }}\nalarms: []\n"
            )
        };
        let p = pagina("- { id: x, type: rect, x: 0, y: 0 }");
        assert!(!cita(
            &errori(&rilievi(
                &prog("{ topic: inverter/zcs/state, tags: [inverter.main] }"),
                &p
            )),
            "pubblica"
        ));
        assert!(cita(
            &errori(&rilievi(
                &prog("{ topic: inverter/+/state, tags: [inverter] }"),
                &p
            )),
            "pubblica[0].topic"
        ));
        assert!(cita(
            &errori(&rilievi(&prog("{ topic: a, tags: [] }"), &p)),
            "pubblica[0].tags"
        ));
        assert!(cita(
            &errori(&rilievi(
                &prog("{ topic: a, tags: [x, y], formato: valore }"),
                &p
            )),
            "pubblica[0].formato"
        ));
        assert!(cita(
            &errori(&rilievi(
                &prog("{ topic: a, tags: [x], disponibilita: { topic: '', tag: d } }"),
                &p
            )),
            "disponibilita.topic"
        ));
    }

    /// Solarman V5 senza il seriale della chiavetta: errore; col seriale, e
    /// sugli altri trasporti, niente (01-11-2026).
    #[test]
    fn solarman_senza_seriale_e_un_errore() {
        let prog = |extra: &str| {
            format!(
                "meta: {{ name: prova, version: \"1.0.0\" }}\ntags: []\nsources:\n  - {{ kind: modbus_tcp, id: inv, host: h, port: 8899{extra} }}\nalarms: []\n"
            )
        };
        let p = pagina("- { id: x, type: rect, x: 0, y: 0 }");
        assert!(cita(
            &errori(&rilievi(&prog(", trasporto: solarman_v5"), &p)),
            "seriale_logger"
        ));
        assert!(!cita(
            &errori(&rilievi(
                &prog(", trasporto: solarman_v5, seriale_logger: 1786079474"),
                &p
            )),
            "seriale_logger"
        ));
        assert!(!cita(
            &errori(&rilievi(&prog(", trasporto: rtu_su_tcp"), &p)),
            "seriale_logger"
        ));
    }

    /// Fase 0d: il controllo «il tag mappato esiste» valeva solo per MQTT.
    /// Una riga Modbus verso un tag non dichiarato passava senza un rilievo,
    /// e così S7, OPC-UA, EtherNet/IP, Home Assistant, Host. Avviso e non
    /// errore: il runtime crea la voce al primo dato, il progetto funziona,
    /// ma non c'è tipo, scala né storico — «probabilmente non fa quel che si
    /// voleva».
    #[test]
    fn una_mappatura_non_mqtt_verso_un_tag_non_dichiarato_avvisa() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
tags: [{ id: dichiarato, data_type: float }]
sources:
  - { kind: modbus_tcp, id: plc, host: h, registers: [{ tag: dichiarato, address: 1 }, { tag: fantasma.modbus, address: 2 }] }
  - { kind: host, id: h1, metrics: [{ tag: fantasma.host, metric: cpu_pct }] }
alarms: []
"#;
        let rs = rilievi(prog, &pagina("- { id: x, type: rect, x: 0, y: 0 }"));
        let avvisi: Vec<&Finding> = rs
            .iter()
            .filter(|f| f.severity == Severity::Warning)
            .collect();
        assert!(cita(&rs, "fantasma.modbus"), "{rs:?}");
        assert!(cita(&rs, "fantasma.host"), "{rs:?}");
        assert!(
            !cita(&rs, "dichiarato`"),
            "il tag dichiarato non va segnalato: {rs:?}"
        );
        assert!(
            avvisi
                .iter()
                .any(|f| f.path.contains("sources[plc].registers[1].tag")),
            "{rs:?}"
        );
        assert!(errori(&rs).is_empty(), "sono avvisi, non errori: {rs:?}");
    }

    /// Bus e dispositivi (04-10-2026).
    #[test]
    fn i_dispositivi_modbus_si_controllano() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
tags: [{ id: a, data_type: u16 }]
sources:
  - kind: modbus_rtu
    id: linea
    device: /dev/ttyS1
    registers: [{ tag: a, address: 0 }]
    devices:
      - { unit_id: 2, registers: [{ tag: a, address: 1 }, { tag: fantasma, address: 2 }] }
      - { unit_id: 2 }
  - { kind: modbus_rtu, id: linea2, device: /dev/ttyS1, devices: [{ unit_id: 9 }] }
alarms: []
"#;
        let rs = rilievi(prog, &pagina("- { id: x, type: rect, x: 0, y: 0 }"));
        assert!(
            errori(&rs)
                .iter()
                .any(|f| f.path == "project.sources[linea].devices[1].unit_id"),
            "unit id doppio: {rs:?}"
        );
        assert!(
            rs.iter()
                .any(|f| f.path == "project.sources[linea].registers"),
            "formati mescolati: {rs:?}"
        );
        assert!(
            rs.iter()
                .any(|f| f.path == "project.sources[linea2].device" && f.message.contains("linea")),
            "porta doppia: {rs:?}"
        );
        assert!(
            rs.iter()
                .any(|f| f.path == "project.sources[linea].devices[0].registers[1].tag"),
            "il tag non dichiarato dentro un dispositivo: {rs:?}"
        );
    }

    /// Tipi annidati dal catalogo (04-10-2026): una mappatura su una foglia di
    /// un sotto-tipo (`io.ingressi.di1`) è dichiarata, non un tag fantasma.
    #[test]
    fn una_foglia_di_un_tipo_annidato_e_dichiarata() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
types:
  - { id: m__ingressi, members: [{ name: di1, data_type: bool }] }
  - { id: m, members: [{ name: ingressi, type_ref: m__ingressi }] }
tags: [{ id: io, type_ref: m }]
sources:
  - kind: modbus_rtu
    id: linea
    device: /dev/ttyCOM2
    devices:
      - { unit_id: 2, registers: [{ tag: io.ingressi.di1, address: 1000, bit: 0 }] }
alarms: []
"#;
        let rs = rilievi(prog, &pagina("- { id: x, type: rect, x: 0, y: 0 }"));
        assert!(!cita(&rs, "io.ingressi.di1"), "{rs:?}");
    }

    /// Formato sul filo e bit (catalogo dei dispositivi, 04-10-2026).
    #[test]
    fn formato_e_bit_si_controllano() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
tags: [{ id: a, data_type: f32 }]
sources:
  - kind: modbus_tcp
    id: plc
    host: h
    devices:
      - unit_id: 1
        registers:
          - { tag: a, address: 0, formato: i16, scale: 0.1 }
          - { tag: a, address: 1, formato: string(4) }
          - { tag: a, address: 2, bit: 16 }
          - { tag: a, address: 3, bit: 2, area: coil }
          - { tag: a, address: 4, bit: 2, formato: f32 }
alarms: []
"#;
        let rs = rilievi(prog, &pagina("- { id: x, type: rect, x: 0, y: 0 }"));
        let e = errori(&rs);
        let su = |p: &str| {
            e.iter()
                .any(|f| f.path == format!("project.sources[plc].devices[0].{p}"))
        };
        assert!(!su("registers[0].formato"), "i16 va bene: {rs:?}");
        assert!(su("registers[1].formato"), "{rs:?}");
        assert!(su("registers[2].bit"), "{rs:?}");
        assert!(su("registers[3].bit"), "{rs:?}");
        assert!(su("registers[4].formato"), "{rs:?}");
    }

    #[test]
    fn due_sorgenti_con_lo_stesso_id_non_passano() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
tags: [{ id: luce.salotto, data_type: bool }]
sources:
  - { kind: mqtt, id: broker, host: h, topics: [] }
  - { kind: mqtt, id: broker, host: h2, topics: [] }
alarms: []
"#;
        let rs = rilievi(prog, &pagina("- { id: x, type: rect, x: 0, y: 0 }"));
        assert!(cita(&errori(&rs), "duplicato"), "{rs:?}");
    }

    /// Il bersaglio di T-50, nel verso rotto: il bottone c'è, il tag c'è, la
    /// sorgente c'è — ma il comando non esce dal broker.
    #[test]
    fn un_comando_mqtt_senza_publish_topic_avvisa() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
tags: [{ id: luce.salotto, data_type: bool }]
sources:
  - kind: mqtt
    id: broker
    host: 10.0.1.50
    topics: [{ tag: luce.salotto, topic: casa/salotto/luce/stato }]
alarms: []
"#;
        let rs = rilievi(
            prog,
            &pagina("- { id: x, type: button, x: 0, y: 0, tag: luce.salotto, write_value: true }"),
        );
        assert!(
            errori(&rs).is_empty(),
            "non è un errore, il progetto è valido: {rs:?}"
        );
        assert!(
            rs.iter()
                .any(|f| f.severity == Severity::Warning && f.message.contains("publish_topic")),
            "{rs:?}"
        );
    }

    /// I report: tag inesistente, cron illeggibile, id ripetuto, formato ignoto.
    #[test]
    fn i_report_si_validano() {
        let prog: Project = serde_yaml::from_str(
            r#"
meta: { name: prova, version: "1.0.0" }
tags: [{ id: temp, data_type: f32 }]
sources: []
alarms: []
reports:
  - { id: giorno, tags: [temp] }
  - { id: giorno, tags: [manca], quando: "99 * * * *", formati: [doc] }
"#,
        )
        .unwrap();
        let rs = rilievi_report(&prog, |t| t == "temp");
        let e = errori(&rs);
        assert!(
            cita(&e, "ripetuto")
                && cita(&e, "`manca`")
                && cita(&e, "NON partirebbe")
                && cita(&e, "`doc`"),
            "{rs:?}"
        );
        assert_eq!(
            rs.iter()
                .filter(|f| f.path.starts_with("project.reports[giorno].tags[0]"))
                .count(),
            1,
            "solo il secondo ha il tag sbagliato"
        );
    }

    /// The sections of a report (15-12-2026): unknown tags, a measure without
    /// its threshold, a wrong look. A report with only sections has no
    /// warning «neither tags nor alarms».
    #[test]
    fn the_sections_of_a_report_are_checked() {
        let prog: Project = serde_yaml::from_str(
            r##"
meta: { name: prova, version: "1.0.0" }
tags: [{ id: temp, data_type: f32, history: true }, { id: cold, data_type: f32 }]
sources: []
alarms: []
reports:
  - id: nohistory
    allarmi: false
    sections: [{ type: chart, tags: [cold, temp] }]
  - id: good
    allarmi: false
    look: { accent_color: "#2563eb", orientation: landscape }
    sections:
      - { type: summary, rows: [{ tag: temp, measure: time_above, threshold: 24 }] }
      - { type: chart, tags: [temp] }
      - { type: alarms }
  - id: bad
    look: { accent_color: blue, orientation: sideways }
    sections:
      - { type: summary, rows: [{ tag: temp, measure: time_above }, { tag: missing, measure: max }] }
      - { type: table, tags: [] }
      - { type: energy }
"##,
        )
        .unwrap();
        let rs = rilievi_report(&prog, |t| t == "temp" || t == "cold");
        // A tag without history is a warning, once, with its name.
        let senza: Vec<&str> = rs
            .iter()
            .filter(|f| f.path.starts_with("project.reports[nohistory]"))
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(senza, ["project.reports[nohistory].history[cold]"]);
        assert!(
            !rs.iter()
                .any(|f| f.path.starts_with("project.reports[good]")),
            "{rs:?}"
        );
        let e = errori(&rs);
        assert!(
            cita(&e, "vuole una soglia")
                && cita(&e, "`missing`")
                && cita(&e, "`blue`")
                && cita(&e, "`sideways`"),
            "{rs:?}"
        );
        let warns: Vec<&str> = rs
            .iter()
            .filter(|f| f.path.starts_with("project.reports[bad].sections"))
            .map(|f| f.path.as_str())
            .collect();
        assert!(
            warns.contains(&"project.reports[bad].sections[1].tags")
                && warns.contains(&"project.reports[bad].sections[2]"),
            "{warns:?}"
        );
    }

    /// A report reads a leaf of an instance and an energy total (06-12-2026):
    /// both are known, as on a page. Seen on CasaDemo, where every
    /// `inverter.main.*` of the weekly report was «not declared».
    #[test]
    fn a_report_reads_instance_leaves_and_energy_totals() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
types:
  - id: Motore
    members: [{ name: giri, data_type: f32 }]
tags:
  - { id: m1, type_ref: Motore }
  - { id: p_w, data_type: f64 }
energy:
  consumers: [{ id: pump, name: Pump, power_tag: p_w }]
reports:
  - { id: settimana, tags: [m1.giri, energy.pump.today, manca] }
"#;
        let rs = rilievi(prog, &pagina("- { id: t, type: text, x: 0, y: 0 }"));
        let r: Vec<_> = rs
            .iter()
            .filter(|f| f.path.starts_with("project.reports[settimana].tags"))
            .collect();
        assert_eq!(r.len(), 1, "only `manca` is unknown: {rs:?}");
        assert!(r[0].message.contains("`manca`"), "{rs:?}");
    }

    /// Il setup del modulo: un valore fuori dai 16 bit e un parametro ripetuto
    /// sono errori; il setup giusto passa.
    #[test]
    fn il_setup_del_modulo_si_valida() {
        let prog = |setup: &str| {
            format!(
                r#"
meta: {{ name: prova, version: "1.0.0" }}
tags: []
sources:
  - kind: modbus_rtu
    id: linea
    device: /dev/ttyS1
    devices:
      - unit_id: 1
        setup: {setup}
alarms: []
"#
            )
        };
        let pagina0 = pagina("- { id: x, type: rect, x: 0, y: 0 }");
        let giusto = rilievi(&prog("[{ nome: tipo_sensore_ai1, indirizzo: 2021, valore: 12, indirizzo_scrittura: 4021 }]"), &pagina0);
        assert!(errori(&giusto).is_empty(), "{giusto:?}");
        let fuori = rilievi(
            &prog("[{ nome: a, indirizzo: 1, valore: 70000 }]"),
            &pagina0,
        );
        assert!(cita(&errori(&fuori), "16 bit"), "{fuori:?}");
        let doppio = rilievi(
            &prog("[{ nome: a, indirizzo: 1, valore: 1 }, { nome: a, indirizzo: 1, valore: 2 }]"),
            &pagina0,
        );
        assert!(cita(&errori(&doppio), "due volte"), "{doppio:?}");
    }

    /// Il trasporto del catalogo (25-10-2026): un MCM280X (solo TCP) su un bus
    /// RTU è un errore; sul bus TCP no; un modello che il catalogo non conosce
    /// non si giudica.
    #[test]
    fn un_dispositivo_del_catalogo_sul_trasporto_sbagliato() {
        let prog: Project = serde_yaml::from_str(
            r#"
meta: { name: prova, version: "1.0.0" }
tags: []
sources:
  - kind: modbus_rtu
    id: rs485
    device: /dev/ttyCOM1
    devices:
      - { unit_id: 1, modello: "pixsys/mcm280x@1" }
      - { unit_id: 2, modello: "pixsys/atr121@1" }
      - { unit_id: 3, modello: "altro/sconosciuto@1" }
  - kind: modbus_tcp
    id: rete
    host: 10.0.1.20
    devices:
      - { unit_id: 1, modello: "pixsys/mcm280x@1" }
alarms: []
"#,
        )
        .unwrap();
        let trasporti: HashMap<String, String> =
            [("pixsys/mcm280x", "tcp"), ("pixsys/atr121", "rtu")]
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect();
        let rs = rilievi_trasporto(&prog, &trasporti);
        assert_eq!(rs.len(), 1, "{rs:?}");
        assert!(
            rs[0].path.contains("rs485") && rs[0].message.contains("mcm280x"),
            "{rs:?}"
        );
    }

    /// La richiesta di stato su un topic con caratteri jolly è un errore: il
    /// runtime la scarterebbe in silenzio. Quella giusta di Zigbee2MQTT passa.
    #[test]
    fn una_richiesta_di_stato_col_jolly_e_un_errore() {
        let prog = |topic: &str| {
            format!(
                r#"
meta: {{ name: prova, version: "1.0.0" }}
tags: [{{ id: garage.l1, data_type: bool }}]
sources:
  - kind: mqtt
    id: z2m
    host: 10.0.1.50
    topics:
      - tag: garage.l1
        topic: zigbee2mqtt/garage
        json_path: state_l1
        richiesta_stato: {{ topic: "{topic}", payload: '{{"state_l1":""}}' }}
alarms: []
"#
            )
        };
        let rs = rilievi(
            &prog("zigbee2mqtt/+/get"),
            &pagina("- { id: x, type: rect, x: 0, y: 0 }"),
        );
        assert!(cita(&errori(&rs), "richiesta di stato"), "{rs:?}");
        let rs = rilievi(
            &prog("zigbee2mqtt/garage/get"),
            &pagina("- { id: x, type: rect, x: 0, y: 0 }"),
        );
        assert!(errori(&rs).is_empty(), "{rs:?}");
    }

    /// E nel verso giusto: con `publish_topic`, silenzio.
    #[test]
    fn il_bersaglio_di_t50_non_ha_rilievi() {
        let prog = r#"
meta: { name: prova, version: "1.0.0" }
tags: [{ id: luce.salotto, data_type: bool, description: Luce del salotto }]
sources:
  - kind: mqtt
    id: broker-casa
    host: 10.0.1.50
    port: 1883
    topics:
      - tag: luce.salotto
        topic: casa/salotto/luce/stato
        publish_topic: casa/salotto/luce/set
alarms: []
"#;
        let rs = rilievi(
            prog,
            &pagina(
                "- { id: btn_luce, type: button, x: 40, y: 40, width: 120, height: 48, \
                 label: Luce salotto, tag: luce.salotto, button_mode: toggle }",
            ),
        );
        assert!(
            rs.is_empty(),
            "il bersaglio deve passare pulito, invece: {rs:?}"
        );
    }

    /// Le sezioni che non salvano gli allarmi ricevono una frase sola, con il
    /// conto e il posto dove si sistema; il testo intero resta per gli allarmi.
    #[test]
    fn blocco_detto_alle_altre_sezioni_in_una_frase() {
        let p: Project = serde_yaml::from_str(
            "meta: {name: p, version: '1'}
alarms:
- id: a
  tag: t1
  condition: {kind: above, threshold: 1.0}
- id: b
  tag: t2
  levels:
  - condition: {kind: above, threshold: 1.0}
- id: c
  tag: t2
  levels:
  - condition: {kind: below, threshold: 0.0}
",
        )
        .unwrap();
        assert!(blocco_salvataggio(&p).is_some());
        let breve = blocco_salvataggio_altrove(&p);
        assert!(breve.contains("1 allarmi nel formato vecchio"), "{breve}");
        assert!(breve.contains("1 tag con più di un allarme"), "{breve}");
        assert!(breve.contains("scheda Allarmi"), "{breve}");
        assert!(breve.len() < blocco_salvataggio(&p).unwrap().len());
    }
}

/// Phase B4: true when following the ends of `o` on other pipes (`at:<t>`)
/// comes back to `o`.
fn tubo_in_ciclo(
    o: &crate::synoptic::SynopticObject,
    objects: &[crate::synoptic::SynopticObject],
) -> bool {
    let mut visti: Vec<&str> = Vec::new();
    let mut da_vedere: Vec<&crate::synoptic::SynopticObject> = vec![o];
    while let Some(p) = da_vedere.pop() {
        for (id, porta) in [(&p.from_obj_id, &p.from_port), (&p.to_obj_id, &p.to_port)] {
            let (Some(id), true) = (
                id.as_deref(),
                hmi_core::tubazioni::frazione_lungo(porta.as_deref()).is_some(),
            ) else {
                continue;
            };
            if id == o.id {
                return true;
            }
            if visti.contains(&id) {
                continue;
            }
            visti.push(id);
            if let Some(t) = objects.iter().find(|x| x.id == id && x.obj_type == "pipe") {
                da_vedere.push(t);
            }
        }
    }
    false
}

#[cfg(test)]
mod expected_absence_tests {
    //! The expected absence of a source (17-12-2026, plan
    //! `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`, phase P6).
    use super::*;

    /// A project with an inverter on Modbus TCP; `absence` is the YAML of its
    /// `expected_absence`, `alarms` the YAML list of the alarms.
    fn project(absence: &str, alarms: &str) -> Project {
        let y = format!(
            "meta: {{ name: p, version: '1' }}
tags:
  - {{ id: night, data_type: bool }}
  - {{ id: power, data_type: f32 }}
  - {{ id: inv.pv_power, data_type: f32 }}
  - {{ id: inv.disponibile, data_type: bool }}
sources:
  - kind: modbus_tcp
    id: inv
    host: 10.0.1.20
    port: 502
    poll_interval_ms: 1000
    devices:
      - {{ unit_id: 1, registers: [{{ tag: inv.pv_power, address: 0 }}] }}
    expected_absence: {absence}
alarms: {alarms}
"
        );
        serde_yaml::from_str(&y).expect("test project")
    }

    /// The findings about the expected absence and the alarms, as
    /// «path: message».
    fn findings(absence: &str, alarms: &str) -> Vec<String> {
        semantic(&project(absence, alarms), &[])
            .into_iter()
            .filter(|f| f.path.contains("expected_absence") || f.path.contains("alarms["))
            .map(|f| {
                assert_eq!(f.severity, Severity::Warning, "{f:?}");
                format!("{}: {}", f.path, f.message)
            })
            .collect()
    }

    #[test]
    fn a_good_tag_or_window_gives_no_finding() {
        assert_eq!(findings("{ tag: night }", "[]"), Vec::<String>::new());
        assert_eq!(
            findings("{ tag: night, when: false }", "[]"),
            Vec::<String>::new()
        );
        assert_eq!(
            findings("{ from: '17:00', to: '07:30' }", "[]"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_tag_must_exist() {
        let f = findings("{ tag: missing }", "[]");
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].starts_with("project.sources[inv].expected_absence.tag:"));
        assert!(f[0].contains("missing"), "{f:?}");
    }

    #[test]
    fn the_tag_must_be_bool() {
        let f = findings("{ tag: power }", "[]");
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].contains("`f32`, not `bool`"), "{f:?}");
    }

    #[test]
    fn a_tag_of_the_same_source_is_circular() {
        for tag in [
            "inv.pv_power",
            "inv.disponibile",
            "inv.diagnostics.timeouts",
        ] {
            let f = findings(&format!("{{ tag: {tag} }}"), "[]");
            assert!(
                f.iter().any(|m| m.contains("comes from this source")),
                "{tag}: {f:?}"
            );
        }
        let f = findings("{ tag: night }", "[]");
        assert!(!f.iter().any(|m| m.contains("comes from this source")));
    }

    #[test]
    fn a_wrong_time_is_told_on_its_field() {
        let f = findings("{ from: '25:00', to: '06:00' }", "[]");
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].starts_with("project.sources[inv].expected_absence.from:"));
        let f = findings("{ from: '22:00', to: '7:5' }", "[]");
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].starts_with("project.sources[inv].expected_absence.to:"));
    }

    #[test]
    fn half_a_window_is_told() {
        for absence in ["{ from: '22:00' }", "{ tag: night, to: '06:00' }"] {
            let f = findings(absence, "[]");
            assert_eq!(f.len(), 1, "{absence}: {f:?}");
            assert!(f[0].contains("only one end"), "{f:?}");
        }
    }

    #[test]
    fn from_equal_to_is_told() {
        let f = findings("{ from: '05:00', to: '05:00' }", "[]");
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(
            f[0].contains("never holds") && f[0].contains(".to:"),
            "{f:?}"
        );
    }

    #[test]
    fn a_window_that_leaves_one_minute_out_is_told() {
        for (absence, minute) in [
            ("{ from: '00:00', to: '23:59' }", "23:59"),
            ("{ from: '07:00', to: '06:59' }", "06:59"),
        ] {
            let f = findings(absence, "[]");
            assert_eq!(f.len(), 1, "{absence}: {f:?}");
            assert!(
                f[0].starts_with("project.sources[inv].expected_absence.to:")
                    && f[0].contains(&format!("minute {minute}")),
                "{f:?}"
            );
        }
        // One minute shorter is an ordinary window.
        assert_eq!(
            findings("{ from: '00:00', to: '23:58' }", "[]"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_colour_tag_as_condition_is_only_the_warning_of_the_type() {
        let mut p = project("{ tag: lamp }", "[]");
        p.tags
            .push(serde_yaml::from_str("{ id: lamp, data_type: color }").unwrap());
        let f: Vec<_> = semantic(&p, &[])
            .into_iter()
            .filter(|f| f.path.contains("expected_absence"))
            .collect();
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(f[0].severity, Severity::Warning, "{f:?}");
        assert!(f[0].message.contains("not `bool`"), "{f:?}");
    }

    #[test]
    fn a_block_without_tag_and_window_is_told() {
        for absence in ["{}", "{ tag: '' }", "{ when: false }"] {
            let f = findings(absence, "[]");
            assert_eq!(f.len(), 1, "{absence}: {f:?}");
            assert!(f[0].contains("no tag and no window"), "{f:?}");
        }
    }

    #[test]
    fn an_availability_alarm_without_inhibition_is_told() {
        let alarm = |inhibit: &str| {
            format!(
                "[{{ id: inv_down, tag: inv.disponibile, {inhibit} levels: [{{ condition: {{ kind: bool_false }}, message: down }}] }}]"
            )
        };
        let f = findings("{ tag: night }", &alarm(""));
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].starts_with("project.alarms[inv_down].inhibit_tag:"));
        assert!(semantic(&project("{ tag: night }", &alarm("")), &[])
            .iter()
            .any(|x| x.hint.as_deref() == Some("set `inhibit_tag: inv.expected_absence`")),);
        let f = findings(
            "{ tag: night }",
            &alarm("inhibit_tag: inv.expected_absence,"),
        );
        assert_eq!(f, Vec::<String>::new());
    }

    #[test]
    fn without_expected_absence_nothing_changes() {
        let y = "meta: { name: p, version: '1' }
tags: [{ id: inv.disponibile, data_type: bool }]
sources:
  - { kind: modbus_tcp, id: inv, host: h, port: 502, poll_interval_ms: 1000 }
alarms:
  - { id: inv_down, tag: inv.disponibile, levels: [{ condition: { kind: bool_false }, message: down }] }
";
        let p: Project = serde_yaml::from_str(y).unwrap();
        let f: Vec<_> = semantic(&p, &[])
            .into_iter()
            .filter(|f| f.path.contains("expected_absence") || f.path.contains("inhibit_tag"))
            .collect();
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn the_rtu_source_has_the_same_checks() {
        let y = "meta: { name: p, version: '1' }
tags: [{ id: level, data_type: i32 }]
sources:
  - kind: modbus_rtu
    id: line
    device: /dev/ttyS1
    baud_rate: 9600
    parity: N
    data_bits: 8
    stop_bits: 1
    poll_interval_ms: 1000
    expected_absence: { tag: level, from: '24:00', to: '06:00' }
alarms: []
";
        let p: Project = serde_yaml::from_str(y).unwrap();
        let paths: Vec<String> = semantic(&p, &[])
            .into_iter()
            .filter(|f| f.path.contains("expected_absence"))
            .map(|f| f.path)
            .collect();
        assert_eq!(
            paths,
            [
                "project.sources[line].expected_absence.from",
                "project.sources[line].expected_absence.tag"
            ]
        );
    }
}
