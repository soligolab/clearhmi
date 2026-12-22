//! `clearhmi-lvgl-viewer` — motore di rendering LVGL con finestra SDL2 interattiva
//! (Fase 2, `docs/adr/0002-lvgl-rendering-engine.md`).
//!
//! Si connette a un runtime `hmi-web` già in esecuzione (stesso ruolo che ha
//! oggi il browser/`clearhmi-kiosk`), legge una pagina synottico + resta iscritto
//! a `/ws/tags` e `/ws/alarms` per tutta la durata della finestra
//! (`client::spawn_tag_subscription`/`spawn_alarm_subscription`),
//! interpreta il sottoinsieme di widget supportato (vedi `lvgl_render.rs`) e
//! li disegna in una finestra SDL2, aggiornando i widget tag-dipendenti dal
//! vivo (`lvgl_render::update_bindings`) a ogni frame — non solo lo snapshot
//! iniziale. Bottone/checkbox/radio/slider sono cliccabili/trascinabili
//! (`lvgl_indev.rs`) e scrivono i tag corrispondenti sul backend; il
//! pulsante ACK di un `alarm_viewer` manda un id allarme su un canale
//! dedicato (`ack_tx`/`ack_rx`, stesso principio di `tag_tx`/`nav_tx`).
//!
//! **Multi-pagina**: un `navbutton` cliccato manda l'`id:` della pagina di
//! destinazione su un canale (`nav_rx`, separato da `tag_rx`); il loop
//! principale (`run_window`) lo riceve, risolve l'id nella pagina giusta
//! (`client::resolve_page_by_id` — l'id non è il nome file usato dall'API
//! REST, vedi lì per il perché) e richiama
//! `lvgl_render::render_page_objects` sullo **stesso** display già
//! registrato (pulendo prima lo schermo) — un pannello fisico ha un solo
//! display, la navigazione lo ridisegna, non ne apre un altro. La
//! risoluzione è quella della prima pagina caricata per l'intera sessione
//! (vedi `lvgl_render::resolve_resolution`): le pagine raggiunte per
//! navigazione la ereditano anche se il loro `width`/`height` fosse diverso.
//!
//! La registrazione del display bypassa `lvgl::Display::register()` (bug di
//! lifetime confermato, `docs/OPEN_QUESTIONS.md` Q14) — vedi `lvgl_display.rs`.

/// Dove il viewer tiene quel che deve sopravvivere a un riavvio: l'esito
/// dell'aggiornamento già chiuso, la versione ignorata, la sessione.
///
/// # Perché non è più `$HOME/.config/sws` e basta (02-10-2026)
///
/// Nel container del pannello `HOME` è `/home/ubuntu`, dentro il filesystem
/// effimero: il quadlet del viewer monta solo il socket X11 e
/// `/run/user/1000`. Ogni deploy di progetto riavvia il viewer, il container
/// si ricrea e quella cartella riparte vuota — così l'esito «Aggiornamento
/// completato» ricompariva a ogni deploy, già chiuso quella mattina, e
/// «Ignora questa versione» non ignorava un bel niente oltre il riavvio.
///
/// Ora il quadlet monta una cartella vera e la **dichiara** qui dentro:
/// dipendere da `HOME` voleva dire dipendere da quale utente l'immagine usa,
/// che è un dettaglio dell'immagine e non una scelta di nessuno. Fuori dal
/// container — sviluppo, `--istantanea` — la variabile non c'è e si ripiega su
/// `$HOME/.config/sws`, dove stava prima.
pub fn cartella_stato() -> Option<std::path::PathBuf> {
    cartella_da(
        std::env::var_os("HMI_VIEWER_DATA"),
        std::env::var_os("HOME"),
    )
}

/// La regola, separata dall'ambiente perché si possa provarla: la variabile
/// vince se c'è e non è vuota, altrimenti `$HOME/.config/sws`, e senza
/// nemmeno `HOME` non c'è posto dove scrivere.
fn cartella_da(
    dichiarata: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<std::path::PathBuf> {
    if let Some(d) = dichiarata {
        if !d.is_empty() {
            return Some(std::path::PathBuf::from(d));
        }
    }
    Some(std::path::PathBuf::from(home?).join(".config/sws"))
}

#[cfg(test)]
mod prove_cartella_stato {
    use super::cartella_da;
    use std::ffi::OsString;

    fn s(x: &str) -> Option<OsString> {
        Some(OsString::from(x))
    }

    #[test]
    fn la_cartella_dichiarata_vince_su_home() {
        // Nel container HOME è /home/ubuntu, dentro il filesystem effimero:
        // scrivere lì vuol dire perdere tutto al riavvio del container, che
        // avviene a ogni deploy di progetto.
        assert_eq!(
            cartella_da(s("/var/hmi/viewer"), s("/home/ubuntu")).unwrap(),
            std::path::Path::new("/var/hmi/viewer")
        );
    }

    #[test]
    fn senza_la_variabile_si_ripiega_dove_stava_prima() {
        // Sviluppo e `--istantanea`: nessun quadlet, nessuna variabile.
        assert_eq!(
            cartella_da(None, s("/home/user")).unwrap(),
            std::path::Path::new("/home/user/.config/sws")
        );
        // Una variabile vuota non è una dichiarazione.
        assert_eq!(
            cartella_da(s(""), s("/home/user")).unwrap(),
            std::path::Path::new("/home/user/.config/sws")
        );
    }

    #[test]
    fn senza_niente_non_cè_posto_dove_scrivere() {
        assert!(cartella_da(None, None).is_none());
    }
}

mod abbinamento;
mod aggiornamento;
mod barre;
mod client;
mod control_panel;
mod control_panel_about;
mod control_panel_firewall;
mod control_panel_licenses;
mod drm_display;
mod effects;
mod energia;
mod gauge;
mod keyboard_layout;
mod lvgl_avviso;
mod lvgl_control_panel;
mod lvgl_display;
mod lvgl_font;
mod lvgl_indev;
mod lvgl_log;
mod lvgl_render;
mod lvgl_ritardo;
mod mini_serie;
mod model;
mod net_worker;
mod numeric_keypad;
mod parametri;
mod pixel;
mod riavvio;
mod ritardo;
mod ritmo;
mod rotation;
mod schermo;
mod session;
mod simbolo_lib;
mod svg_assets;
mod svg_raster;
mod tabella;
mod tempi;
mod testi_sistema;
mod tls;
mod touch_calibration;
mod touch_indev;
mod trend;
mod tubo;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use clap::Parser;
use sdl2::event::Event;
use sdl2::keyboard::Keycode;
use sdl2::mouse::MouseButton;
use sdl2::pixels::PixelFormatEnum;
use sdl2::surface::Surface;

use client::SharedTagSnapshot;
use lvgl_render::TagCommand;

/// Interpreta una pagina synottico SWS con il motore LVGL e la mostra in una
/// finestra SDL2, aggiornata dal vivo.
#[derive(Parser, Debug)]
#[command(version)]
struct Args {
    /// URL base del runtime hmi-web (porta viewer, es. https://127.0.0.1:7443)
    #[arg(long, default_value = "https://127.0.0.1:7443")]
    base_url: String,

    /// Nome della pagina synottico da interpretare all'avvio (es. "Page 1") —
    /// pagina di partenza: la navigazione con i navbutton può portare altrove.
    ///
    /// **Omettendolo** si parte dalla *home page* dichiarata dal progetto, e
    /// in mancanza dalla prima pagina in elenco (vedi
    /// `client::resolve_start_page`). È così che va avviato da una unit
    /// systemd: un nome cablato smette di esistere al primo progetto diverso,
    /// e il viewer non parte più senza che si capisca perché.
    #[arg(long)]
    page: Option<String>,

    /// Disegna la pagina, salva un'immagine e esce — nessuna finestra.
    ///
    /// Serve a **guardare cosa disegna davvero questo motore** senza avere un
    /// pannello sotto mano. Fino a oggi l'unico modo era andare fisicamente
    /// davanti al dispositivo: le differenze rispetto al browser si scoprivano
    /// per caso, guardando lo schermo, spesso settimane dopo averle
    /// introdotte — è così che sono venuti fuori il label del gauge fuori dal
    /// cerchio, il navbutton che dava schermo nero e la pipe che non si
    /// riempiva.
    ///
    /// Il rendering di LVGL è già interamente software (`lvgl_display.rs`
    /// scrive in un buffer RGB888): SDL2 e DRM servono solo a *mostrare* quel
    /// buffer. Qui lo si salva invece di mostrarlo.
    ///
    /// Formato **PPM** (P6, RGB888 grezzo) e non PNG di proposito: nessun
    /// encoder da aggiungere, quindi nessun peso in più nel binario che finisce
    /// sul dispositivo — e qualunque strumento lo converte:
    ///
    /// ```text
    /// clearhmi-lvgl-viewer --base-url ... --istantanea /tmp/p.ppm
    /// convert /tmp/p.ppm /tmp/p.png      # ImageMagick
    /// pnmtopng /tmp/p.ppm > /tmp/p.png   # netpbm
    /// ```
    #[arg(long)]
    istantanea: Option<String>,

    /// Prima dell'istantanea, tocca lo schermo in questi punti — `x,y` in
    /// coordinate di pagina, più tocchi separati da `;`.
    ///
    /// Serve a fotografare quello che si vede **dopo** un tocco: la finestra di
    /// conferma di un comando, un pulsante premuto, una pagina raggiunta da un
    /// navbutton. Senza, si può guardare solo lo stato a riposo, e le parti
    /// interattive resterebbero da provare a mano davanti a un pannello — che è
    /// esattamente il modo di lavorare da cui `--istantanea` serve a uscire.
    ///
    /// Più tocchi servono a percorrere una sequenza breve: aprire la finestra
    /// di conferma di un comando **e poi rispondere**. Con un tocco solo si può
    /// fotografare la domanda, non la risposta — e la risposta è la parte che
    /// esegue il comando.
    ///
    /// Esempio: `--tocca 160,277` (apre la conferma)
    ///          `--tocca "160,277;661,459"` (apre e conferma)
    #[arg(long, value_name = "X,Y")]
    tocca: Option<String>,

    /// Con `--istantanea`: dopo la pagina di partenza apre **questa** (per nome),
    /// come farebbe una navigazione, e fotografa quella. Serve a vedere il
    /// display che segue la misura della pagina (18-10-2026): l'istantanea esce
    /// alla misura della pagina d'arrivo, non di quella di partenza.
    #[arg(long, value_name = "PAGINA")]
    poi: Option<String>,

    /// Con `--istantanea`: a metà del tempo cambia questi tag, e continua a
    /// disegnare. `nome=valore`, separati da `;`.
    ///
    /// Perché esiste. Il tempo di `--istantanea` è **simulato**
    /// (`lvgl::tick_inc`): 60 secondi di LVGL costano 0,15 secondi di orologio,
    /// quindi scrivere un tag «mentre il viewer lavora» da uno script non si
    /// può — il viewer ha già finito. Senza questa opzione tutto ciò che vive
    /// in `update_bindings` è fuori dalla portata di qualunque guardia: si
    /// potrebbe misurare solo com'è fatta una pagina appena aperta, mai cosa
    /// succede quando un valore cambia. È la stessa famiglia di `--tocca`:
    /// non passa dal runtime, mette il valore dove il WS lo metterebbe.
    ///
    /// Esempio: `--cambia-tag "carrello.x=600"` (misurato il 22-10-2026 per il
    /// tubo che segue l'oggetto a cui è agganciato).
    #[arg(long, value_name = "NOME=VALORE")]
    cambia_tag: Option<String>,

    /// Fotografa **N fotogrammi dopo** il cambio di `--cambia-tag`, invece che
    /// alla fine.
    ///
    /// Serve a vedere i **transitori**, che altrimenti non si misurano: la
    /// foto di default arriva a cose ferme, quando tutto si e' assestato. Il
    /// 26-10-2026 il maintainer ha visto sul TC620 un tubo che durante il
    /// trascinamento restava indietro dalla bocca della pompa di 2-3 mm
    /// (10-15 pixel su quello schermo) e tornava attaccato appena l'oggetto si
    /// fermava: la guardia era verde perche' guardava solo la fine.
    ///
    /// Un fotogramma e' 16 ms di tempo LVGL simulato, quindi `1` vuol dire
    /// «il giro subito dopo».
    #[arg(long)]
    istantanea_dopo_cambio: Option<u64>,

    /// Quanti millisecondi lasciar lavorare LVGL prima dell'istantanea.
    ///
    /// Non è un'attesa di cortesia: LVGL disegna dentro `task_handler()`, e
    /// widget come il gauge o i grafici hanno bisogno di più di un giro. Il
    /// default copre abbondantemente una pagina piena; serve alzarlo solo per
    /// cogliere una fase precisa di un lampeggio.
    #[arg(long, default_value_t = 500)]
    istantanea_ms: u64,

    /// Mostra un avviso di aggiornamento **finto**, per guardarlo senza
    /// aspettare che esista una versione nuova davvero: `nuova`, `riuscito`,
    /// `non-riuscito`, `quadlet` (la configurazione del servizio da
    /// aggiornare, 02-10-2026), `conferma` o `ritorno` (la domanda dopo un
    /// aggiornamento e il suo secondo passo, 03-10-2026). Funziona anche con `--istantanea`, che è l'unico modo
    /// di vedere questo overlay senza un pannello davanti — la rete
    /// l'istantanea non la esercita. Senza questa opzione l'avviso è quello
    /// vero e nient'altro.
    #[arg(long)]
    avviso_di_prova: Option<String>,

    /// Opens the device control panel at start and types this PIN, to look at
    /// it with `--istantanea` without touching a device: `PIN` or
    /// `PIN:sezione` (`network`, `wifi`, `time`, `screen`, `device`, `calibration`
    /// for the crosses, `timezone`, `timezone-america`, `timezone-us` or
    /// `timezone-filter` for the time zone picker), or `pin` alone for the PIN
    /// screen. The runtime must answer `/api/control-panel` — a test runtime
    /// with `HMI_CONTROL_PANEL_FAKE=1` does.
    #[arg(long)]
    pannello_di_prova: Option<String>,

    /// Accende la fascia «Dati in ritardo» con un ritardo **finto** di tanti
    /// secondi (09-11-2026), per guardarla senza staccare la rete del pannello.
    /// Come `--avviso-di-prova`, funziona anche con `--istantanea`. Vince sulla
    /// misura vera solo quando è più grande.
    #[arg(long, value_name = "SECONDI")]
    ritardo_di_prova: Option<u64>,

    /// Backend di rendering. "sdl2" (default) apre una finestra SDL2 — vedi
    /// docs/OPEN_QUESTIONS.md Q14 per i bug noti su Wayland/X11/kmsdrm reali.
    /// "drm" scrive direttamente sul framebuffer via libdrm (API legacy, non
    /// atomica — bypassa SDL2 del tutto, vedi drm_display.rs). Touch via
    /// tslib (vedi touch_indev.rs) se --touch-device è impostato.
    #[arg(long, default_value = "sdl2")]
    backend: String,

    /// Device DRM da usare col backend "drm" (es. /dev/dri/card1 — NON è
    /// sempre card0, verificato su tc620-a-p3-c6-0a1b2c.local: quello è
    /// card1, il device di test/sviluppo di questo repo).
    #[arg(long, default_value = "/dev/dri/card0")]
    drm_card: String,

    /// Device touch da leggere (solo backend "drm").
    ///
    /// Default `auto`: prova `/dev/input/ts_uinput` e ripiega su
    /// `/dev/input/ts`. Sono i due symlink che PixsysOS crea da sé, e vanno
    /// usati **al posto di un `/dev/input/eventN`**, il cui numero cambia da
    /// prodotto a prodotto e anche fra due avvii.
    ///
    /// I due link non sono equivalenti, misurato su wp630-a-p3-0d0e0f.local:
    /// `find-touchscreen.service` crea `/dev/input/ts` → il pannello **grezzo**
    /// (lì `event1`, "ILITEK ILITEK-TP"), e `ts-uinput.service` lo filtra con
    /// tslib producendo `/dev/input/ts_uinput` → il device virtuale
    /// **calibrato** (lì `event3`, "ts_uinput"). Su quel dispositivo
    /// `/etc/pointercal` non è identitario e `/etc/ts.conf` carica il modulo
    /// `linear`, quindi leggere il grezzo darebbe coordinate spostate: qui non
    /// linkiamo tslib e non applichiamo `pointercal` a mano (vedi
    /// touch_indev.rs), quindi ci serve l'uscita già filtrata.
    ///
    /// Conferma indipendente: **è `ts_uinput` che apre Weston** su quel
    /// dispositivo, non il pannello grezzo — cioè è la scelta dell'OS stesso.
    ///
    /// Valore esplicito = quel percorso e basta. `off` = nessun touch, solo
    /// rendering.
    #[arg(long, default_value = "auto")]
    touch_device: String,

    /// La retroilluminazione che SWS può regolare (solo backend "drm"): una
    /// cartella di `/sys/class/backlight/`, con `brightness` e
    /// `max_brightness`. La passa l'installazione del Tiny TY
    /// (`deploy/tiny-ty/`); senza, luce e riposo del progetto non fanno
    /// niente e la luce resta del sistema.
    #[arg(long, value_name = "CARTELLA")]
    retroilluminazione: Option<String>,

    /// Il cicalino per il beep al tocco (solo backend "drm"): un chip PWM di
    /// sysfs, es. `/sys/class/pwm/pwmchip3`; si usa il canale 0. Senza, il
    /// beep del progetto non fa niente.
    #[arg(long, value_name = "CARTELLA")]
    cicalino: Option<String>,
}

/// Risolve `--touch-device`.
///
/// `None` significa "nessun touch". Il ripiego sul device grezzo esiste perché
/// un dispositivo senza `ts-uinput.service` attivo resti comunque usabile, ma
/// chi ci finisce va avvisato: le coordinate non saranno calibrate.
fn resolve_touch_device(arg: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    match arg {
        "off" | "" => None,
        "auto" => {
            if exists("/dev/input/ts_uinput") {
                Some("/dev/input/ts_uinput".to_string())
            } else if exists("/dev/input/ts") {
                eprintln!(
                    "[touch] /dev/input/ts_uinput assente, uso /dev/input/ts (pannello grezzo): \
                     le coordinate NON sono calibrate. Verifica ts-uinput.service."
                );
                Some("/dev/input/ts".to_string())
            } else {
                eprintln!("[touch] nessun symlink ts/ts_uinput: nessun input, solo rendering");
                None
            }
        }
        esplicito => Some(esplicito.to_string()),
    }
}

/// Dove va disegnata la pagina dentro la finestra: centrata.
///
/// Il viewer web mette la pagina in un contenitore centrato, e il motore LVGL
/// rispecchia il web (vedi `lvgl_render.rs`). Senza questo, una pagina più
/// piccola dello schermo finiva nell'angolo in alto a sinistra: la stessa
/// pagina in due posti diversi a seconda del motore.
///
/// Mai negativo: una pagina più grande della finestra parte dall'angolo e viene
/// ritagliata: spostarla in negativo taglierebbe anche il lato opposto,
/// nascondendo il doppio delle cose.
fn page_offset(page_w: u32, page_h: u32, win_w: u32, win_h: u32) -> (i32, i32) {
    let dx = (win_w as i32 - page_w as i32) / 2;
    let dy = (win_h as i32 - page_h as i32) / 2;
    (dx.max(0), dy.max(0))
}

/// Porta le coordinate del puntatore da spazio-finestra a spazio-pagina.
///
/// Serve perché la pagina è centrata: senza la traslazione, toccare un pulsante
/// disegnato al centro dello schermo scriverebbe un tocco spostato in alto a
/// sinistra della metà del margine, e il pulsante non reagirebbe. Il difetto
/// sarebbe "il touch non funziona bene", non "manca una sottrazione".
///
/// `None` per i tocchi fuori dalla pagina: sono i margini attorno, dove non c'è
/// niente da toccare. Consegnarli comunque a LVGL produceva i 314 avvisi
/// `X is 1631 which is greater than hor. res` per sessione.
fn pointer_to_page(
    x: i32,
    y: i32,
    off_x: i32,
    off_y: i32,
    page_w: u32,
    page_h: u32,
) -> Option<(i32, i32)> {
    let (px, py) = (x - off_x, y - off_y);
    if px < 0 || py < 0 || px >= page_w as i32 || py >= page_h as i32 {
        return None;
    }
    Some((px, py))
}

/// Le due porte che il runtime ha avuto: la 7443 di oggi e la 8443 di prima
/// della 2.16. Ogni voce è il ripiego dell'altra, nei due sensi — vale anche a
/// scendere, per un pannello che venisse riportato a un'immagine vecchia.
const PORTE_NOTE: [(u16, u16); 2] = [(8443, 7443), (7443, 8443)];

/// Gli indirizzi da provare quando quello configurato non risponde, in ordine.
///
/// **Due cose possono essere rimaste indietro** nell'`Exec=` del quadlet, e sono
/// indipendenti fra loro: la **porta** — il runtime è passato dalla 8443 alla
/// 7443 con la 2.16.0 — e lo **schema**, perché un pannello su cui si accende il
/// TLS comincia a parlare HTTPS sulla stessa porta. Il quadlet si riscrive solo
/// quando un operatore lo conferma, quindi restano tutti e due come erano.
///
/// Prima lo schema, poi la porta: accendere il TLS è una cosa che si fa **oggi**,
/// dalla card dell'IDE, mentre il salto di porta è successo una volta sola.
///
/// La porta **non** si cambia se non è una delle due note: chi ne ha scelta una
/// sua non se la vede spostare sotto. Lo schema invece si prova sempre, perché è
/// una sonda e non una riconfigurazione — una richiesta allo schema sbagliato
/// fallisce subito, e il costo è quello.
fn ripieghi_di(configurata: &str) -> Vec<String> {
    let Ok(url) = reqwest::Url::parse(configurata) else {
        return Vec::new();
    };
    let altro_schema = match url.scheme() {
        "http" => "https",
        "https" => "http",
        _ => return Vec::new(),
    };
    let porta_alt = PORTE_NOTE
        .iter()
        .find(|(da, _)| Some(*da) == url.port())
        .map(|(_, a)| *a);
    let scrivi = |schema: &str, porta: Option<u16>| -> Option<String> {
        let mut u = url.clone();
        u.set_scheme(schema).ok()?;
        if let Some(p) = porta {
            u.set_port(Some(p)).ok()?;
        }
        let s = u.to_string();
        Some(s.strip_suffix('/').unwrap_or(&s).to_string())
    };
    [
        scrivi(altro_schema, None),
        porta_alt.and_then(|p| scrivi(url.scheme(), Some(p))),
        porta_alt.and_then(|p| scrivi(altro_schema, Some(p))),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// L'indirizzo del runtime con cui parlare davvero, che può non essere quello
/// scritto nel quadlet.
///
/// **Perché esiste.** Con la 2.16.0 il runtime è passato dalla 8443 alla 7443,
/// per lasciare la 8443 all'API REST di OpenPLC. Le porte del runtime viaggiano
/// con l'immagine, perché stanno nel suo `CMD`; questa no: sta nell'`Exec=` del
/// quadlet del viewer, e **un quadlet si riscrive solo quando un operatore lo
/// conferma** (`hmi-web/src/quadlet.rs`: `aggiorna` ha un chiamante solo, la
/// rotta `POST /api/quadlet/aggiorna`).
///
/// Senza questo ripiego, su un pannello LVGL già installato l'aggiornamento
/// avrebbe spostato il runtime e non il viewer: `resolve_start_page` sarebbe
/// uscita con `?`, il processo sarebbe morto, `Restart=always` lo avrebbe
/// rilanciato ogni cinque secondi, e lo schermo sarebbe rimasto nero. Il
/// pannello web si ripara da sé perché `display_target::publish` riscrive
/// l'URL del browser a ogni avvio del runtime; la via LVGL non aveva
/// l'equivalente, e l'avviso che spiega come rimediare lo disegna proprio il
/// viewer che non si collega più.
///
/// Non sostituisce l'aggiornamento dei quadlet: lo rende non urgente. Il log
/// dice a voce alta che la configurazione del servizio è rimasta indietro.
async fn base_url_viva(configurata: &str) -> String {
    const SONDA: std::time::Duration = std::time::Duration::from_secs(2);
    if client::risponde(configurata, SONDA).await {
        return configurata.to_string();
    }
    for alt in ripieghi_di(configurata) {
        if client::risponde(&alt, SONDA).await {
            eprintln!(
                "[base-url] {configurata} non risponde, {alt} sì: uso quello.\n\
                 [base-url] La configurazione del servizio di questo pannello è rimasta indietro: \
                 porta di prima della 2.16, oppure TLS acceso dopo l'installazione.\n\
                 [base-url] Per allinearla: Device → Connessione → Aggiorna."
            );
            return alt;
        }
    }
    configurata.to_string()
}

fn main() -> anyhow::Result<()> {
    // The SWS_* names before the rename become HMI_* (step B3 of the rename),
    // before any thread. The viewer writes its log with eprintln.
    for old in hmi_core::env::adopt_old_names() {
        eprintln!(
            "[ambiente] {old}: nome di prima della 2.29, vale fino alla 2.30: usa HMI_{}",
            &old[hmi_core::env::OLD_PREFIX.len()..]
        );
    }
    // Stesso belt-and-suspenders di runtime/src/main.rs: rustls 0.23 va in
    // panic se più provider crypto finiscono nel grafo delle dipendenze
    // (reqwest + tokio-tungstenite + il nostro rustls diretto potrebbero
    // altrimenti ognuno provare a impostarne uno di default).
    let _ = rustls::crypto::ring::default_provider().install_default();

    // Prima di qualunque cosa tocchi LVGL: gli avvisi cominciano da `lv_init`,
    // e senza il filtro sono loro a decidere cosa resta leggibile nel log
    // (Q24 — 10.284 righe in 44 s sul WP630, che cancellavano le righe
    // d'avvio del viewer).
    lvgl_log::install();

    let mut args = Args::parse();
    if let Some(s) = args.ritardo_di_prova {
        ritardo::di_prova(s);
    }

    // Q55: le scritture di rete girano su un thread loro, non sul runtime condiviso.
    net_worker::avvia();

    // Il runtime tokio NON viene droppato dopo block_on: il task di lettura
    // WS in background (avviato dentro spawn_tag_subscription) deve restare
    // vivo per tutta la finestra, non solo per la fetch iniziale.
    let rt = tokio::runtime::Runtime::new()?;
    // Prima di qualunque richiesta: l'indirizzo scritto nel quadlet può essere
    // quello di prima della 2.16 (vedi `base_url_viva`).
    args.base_url = rt.block_on(base_url_viva(&args.base_url));
    // At power-on, wait for the runtime before the screen is taken: before the
    // pairing check, which needs an answer too.
    if args.istantanea.is_none() {
        rt.block_on(riavvio::wait_at_boot(&args.base_url));
    }
    // Le fasi del fotogramma, mandate al runtime solo se qualcuno le guarda.
    tempi::avvia(args.base_url.clone());
    // Il pannello in attesa di abbinamento (11-10-2026): niente utenti, quindi
    // pagine, tag e allarmi rispondono 401. Si mostra il codice al loro posto
    // e si aspetta; ad abbinamento fatto il viewer riparte da sé.
    let in_attesa = abbinamento::da_mostrare(&rt.block_on(abbinamento::stato(&args.base_url)));
    if let Some(schermata) = in_attesa.clone() {
        abbinamento::avvia_attesa(rt.handle().clone(), args.base_url.clone(), schermata);
    }
    // Il runtime non è in ascolto (10-11-2026): al boot prima di lui, o durante
    // un suo riavvio. Invece di uscire e lasciare lo schermo vuoto fra un
    // rilancio e l'altro, si dice «si sta riavviando» e si riparte quando
    // risponde (`riavvio.rs`). Nessun `--istantanea`: lì serve la pagina vera.
    let in_riavvio = in_attesa.is_none()
        && args.istantanea.is_none()
        && rt.block_on(riavvio::runtime_fermo(&args.base_url));
    if in_riavvio {
        eprintln!(
            "[riavvio] {} non risponde: mostro «si sta riavviando» e riprovo",
            args.base_url
        );
        riavvio::avvia_attesa(rt.handle().clone(), args.base_url.clone());
    }
    let (page, shared_tags, reload_flag, shared_alarms, lang_table, auth_required) =
        rt.block_on(async {
            if in_riavvio {
                return anyhow::Ok((
                    riavvio::pagina(&riavvio::lingua())?,
                    std::sync::Arc::new(std::sync::Mutex::new(client::TagSnapshot::default())),
                    std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
                    model::LanguageTable::default(),
                    false,
                ));
            }
            if let Some(schermata) = &in_attesa {
                eprintln!("[abbinamento] pannello in attesa: {schermata:?}");
                return anyhow::Ok((
                    abbinamento::pagina_per(schermata)?,
                    std::sync::Arc::new(std::sync::Mutex::new(client::TagSnapshot::default())),
                    std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
                    model::LanguageTable::default(),
                    // Nessun login da offrire: in attesa non esiste nessuno con
                    // cui entrare, e il pulsante sarebbe un vicolo cieco.
                    false,
                ));
            }
            let page = match args.page.as_deref() {
                Some(nome) => client::fetch_page(&args.base_url, nome).await?,
                None => client::resolve_start_page(&args.base_url).await?,
            };
            let (shared_tags, reload_flag) =
                client::spawn_tag_subscription(&args.base_url).await?;
            let shared_alarms = client::spawn_alarm_subscription(&args.base_url).await?;
            // Non fatale: un progetto senza T-40 configurato (la maggioranza)
            // non ha nulla da tradurre — `LanguageTable::default()` (entries
            // vuoto) fa sì che `resolve_msg`/`localize_object` siano dei no-op
            // a costo quasi zero, stesso comportamento di un fetch riuscito ma
            // con `entries: []`.
            let lang_table = match client::fetch_languages(&args.base_url).await {
                Ok((lingue, pannello)) => {
                    imposta_pannello(pannello);
                    lingue
                }
                Err(e) => {
                    eprintln!(
                        "[lang] impossibile leggere project.languages, nessuna traduzione attiva: {e}"
                    );
                    model::LanguageTable::default()
                }
            };
            // Q36 — sapere se il runtime ha utenti definiti decide se il
            // controllo login/logout ha senso di esistere.
            //
            // `GET /api/system` è dietro `require_operator` (`router.rs`,
            // tutti e tre gli assemblaggi del router) — un client anonimo
            // ANCORA SENZA fare login non è mai "Admin sintetico" a meno che
            // il runtime non abbia affatto utenti. Quindi: su un runtime
            // SENZA utenti la richiesta passa (Admin sintetico ≥ Operator) e
            // torna `auth_required: false`; su un runtime CON utenti la
            // richiesta fallisce con 403 (Viewer anonimo < Operator) — e
            // quel fallimento **è già la risposta**, non un errore di rete
            // da tollerare: significa "sì, servono credenziali". `unwrap_or
            // (true)` non è quindi un ripiego per il caso raro, è il
            // percorso NORMALE su ogni runtime con utenti — motivo in più
            // per non trattarlo come rumore.
            let auth_required = client::fetch_system(&args.base_url)
                .await
                .map(|s| s.auth_required)
                .unwrap_or(true);
            anyhow::Ok((
                page,
                shared_tags,
                reload_flag,
                shared_alarms,
                lang_table,
                auth_required,
            ))
        })
        // Q49 — un'impronta TLS cambiata qui è fatale (niente pagina, niente
        // programma): il messaggio dice dove correggere a mano, non solo che
        // la connessione è fallita.
        // `{e:?}` (Debug), non `{e}`: il messaggio di `e_certificato_cambiato`
        // vive nella catena di cause di anyhow, che solo Debug stampa per
        // intero — stesso motivo per cui `remote_relay.rs` fa lo stesso
        // controllo su `{e:?}` e non su `e.to_string()`.
        .map_err(|e| match tls::spiega_certificato_cambiato(&format!("{e:?}")) {
            Some(spiegato) => anyhow::anyhow!(spiegato),
            None => e,
        })?;
    // La lingua scelta l'ultima volta su QUESTO pannello vince sul default del
    // progetto: il viewer riparte a ogni riavvio del dispositivo, e un
    // operatore non deve ritrovarsi la lingua cambiata sotto ogni mattina.
    let shared_lang: client::SharedLang = std::sync::Arc::new(std::sync::Mutex::new(
        client::lingua_salvata(&lang_table).unwrap_or_else(|| lang_table.default.clone()),
    ));

    // Q36 — sessione utente, caricata da disco se ce n'è una valida
    // (`~/.config/sws/lvgl_session.json`), altrimenti anonima come sempre.
    // Condivisa fra il thread di rendering (letta/scritta dai click su
    // login/logout) e i task async che chiamano `client::login`/`put_tag`/…
    let mut loaded_session = session::SessionState::load();
    loaded_session.auth_required = auth_required;
    let shared_session: session::SharedSession =
        std::sync::Arc::new(std::sync::Mutex::new(loaded_session));
    // Il token letto da disco vale ancora? (22-10-2026). Copre il pannello
    // riacceso dopo un deploy avvenuto mentre era spento: senza, il file
    // tornerebbe buono per sempre, perché l'unica cosa che lo invalida è la
    // data di scadenza.
    verifica_sessione(&args.base_url, rt.handle(), &shared_session);

    let initial_tags = shared_tags
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    eprintln!(
        "pagina '{}' caricata: {} oggetti, {} tag nello snapshot iniziale",
        page.name,
        page.objects.len(),
        initial_tags.len()
    );

    let (tag_tx, tag_rx) = mpsc::channel::<TagCommand>();
    let (nav_tx, nav_rx) = mpsc::channel::<lvgl_render::Navigazione>();
    let (ack_tx, ack_rx) = mpsc::channel::<String>();
    let (summary, styles, mut live_bindings, hor_res, ver_res) = lvgl_render::interpret_page(
        &page,
        &initial_tags,
        &tag_tx,
        &nav_tx,
        &args.base_url,
        rt.handle(),
        &shared_alarms,
        &ack_tx,
        &lang_table,
        &shared_lang,
        &shared_session,
    )?;

    // The pairing QR is not a synoptic object: it is drawn over the white
    // square the pairing page reserves for it (13-11-2026).
    if let Some(abbinamento::Schermata::Codice {
        link: Some(link), ..
    }) = &in_attesa
    {
        abbinamento::draw_qr(link);
    }

    eprintln!(
        "widget LVGL creati correttamente ({}): {}",
        summary.rendered.len(),
        summary.rendered.join(", ")
    );
    if !summary.skipped_unsupported.is_empty() {
        eprintln!(
            "non supportati/ignorati ({}): {}",
            summary.skipped_unsupported.len(),
            summary.skipped_unsupported.join(", ")
        );
    }
    // T-52 — è la riga che spiega una pagina più vuota del previsto senza far
    // aprire l'editor: quegli oggetti ci sono nel file, sono solo parcheggiati
    // fuori dal foglio.
    if !summary.skipped_off_page.is_empty() {
        eprintln!(
            "fuori pagina, non disegnati ({}): {}",
            summary.skipped_off_page.len(),
            summary.skipped_off_page.join(", ")
        );
    }
    // Q36 parte 2 — stessa riga, stesso motivo: "hide" non crea l'oggetto,
    // quindi va detto qui o una pagina più vuota del previsto sembrerebbe un
    // bug invece di un ruolo insufficiente.
    if !summary.skipped_role.is_empty() {
        eprintln!(
            "nascosti per ruolo insufficiente ({}): {}",
            summary.skipped_role.len(),
            summary.skipped_role.join(", ")
        );
    }
    // La memoria delle bitmap SVG, se ce ne sono: è il numero su cui si
    // giocava la decisione D2, e vederlo a ogni caricamento costa una riga —
    // molto meno che andarlo a cercare il giorno in cui una pagina esagera.
    let svg_bytes = lvgl_render::svg_bitmap_bytes(&live_bindings);
    if svg_bytes > 0 {
        eprintln!("bitmap SVG di questa pagina: {} KB", svg_bytes / 1024);
    }
    // The animated pieces of the symbols (19-11-2026): what they took of
    // their budget, the number to fix with the measures on the TY570.
    let anim = simbolo_lib::anim_budget_used();
    if anim > 0 {
        eprintln!(
            "animations: {} KB of {} KB",
            anim / 1024,
            simbolo_lib::anim_budget() / 1024
        );
    }

    // Deve seguire interpret_page (che chiama lvgl_display::init_display):
    // lv_indev_drv_register si aggancia da solo al display di default, che
    // deve quindi esistere già — vedi commento di modulo in lvgl_indev.rs.
    // Comune a entrambi i backend: touch_indev.rs (backend "drm") alimenta
    // lo stesso indev del mouse SDL2, non ne registra uno diverso.
    lvgl_indev::init_pointer_indev()?;
    // The device control panel: boot button, corner gesture, action. Over the
    // pairing screen too — that is where a device without a network is.
    control_panel::start(&args.base_url);
    if let Some(pin) = args.pannello_di_prova.as_deref() {
        control_panel::try_out(pin);
    }

    // L'avviso di aggiornamento a schermo (decisione 41: «in web **e** in
    // LVGL»). Fino al 20-10-2026 si mostrava **solo** su un pannello senza
    // utenti, e dall'11-10 quel caso non esiste più: un pannello senza utenti
    // è in attesa di abbinamento, e appena lo si abbina nasce l'Admin del
    // dispositivo. Ora si mostra sempre, e le credenziali si chiedono al
    // momento di applicare (decisione del maintainer, 20-10-2026).
    let avviso: aggiornamento::SharedAvviso =
        std::sync::Arc::new(std::sync::Mutex::new(aggiornamento::StatoAvviso {
            visto: aggiornamento::Visto::carica(),
            ..Default::default()
        }));
    match args.avviso_di_prova.as_deref() {
        None => aggiornamento::avvia_controllo(
            avviso.clone(),
            args.base_url.clone(),
            shared_session.clone(),
        ),
        Some(quale) => {
            // La configurazione del servizio da aggiornare: nessuno stato
            // dell'aggiornamento, solo il quadlet vecchio.
            // La domanda dopo un aggiornamento (03-10-2026): `conferma`, e
            // `ritorno` per il secondo passo di «Torna alla …».
            let conferma =
                matches!(quale, "conferma" | "ritorno").then(|| client::DomandaSistema {
                    da: "2.12.0-rc.17".into(),
                    a: "2.12.0-rc.18".into(),
                    istantanea: true,
                });
            let (finto, quadlet) = if quale == "quadlet" {
                (
                    None,
                    Some(client::QuadletSistema {
                        installata: Some(0),
                        attesa: Some(1),
                        da_aggiornare: true,
                        si_puo_aggiornare: true,
                    }),
                )
            } else if conferma.is_some() {
                (None, None)
            } else {
                let Some(finto) = aggiornamento::stato_di_prova(quale) else {
                    anyhow::bail!(
                        "--avviso-di-prova vuole `nuova`, `riuscito`, `non-riuscito`, `quadlet`, `conferma` o `ritorno`, non '{quale}'"
                    );
                };
                (Some(finto), None)
            };
            // Niente thread di controllo: il primo giro sovrascriverebbe il
            // finto con quel che dice il runtime, che è appunto niente.
            let mut g = avviso.lock().unwrap_or_else(|e| e.into_inner());
            g.stato = finto;
            g.quadlet = quadlet;
            g.ritorno_chiesto = quale == "ritorno";
            g.conferma = conferma;
            g.visto = aggiornamento::Visto::default();
            g.generazione += 1;
        }
    }

    // Istantanea: disegna, salva, esce. Prima di registrare l'indev e prima
    // di qualunque backend — non serve né un puntatore né una finestra.
    if let Some(percorso) = args.istantanea.clone() {
        // `--poi`: una navigazione vera, con lo stesso `render_page_objects` del
        // ciclo normale. Gli stili della pagina nuova vivono fino all'uscita.
        let mut _stili_poi = Vec::new();
        if let Some(nome) = args.poi.as_deref() {
            let arrivo = rt.block_on(client::fetch_page(&args.base_url, nome))?;
            let tags = shared_tags
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let (s, st, live) = lvgl_render::render_page_objects(
                &arrivo,
                &tags,
                &tag_tx,
                &nav_tx,
                &args.base_url,
                rt.handle(),
                &shared_alarms,
                &ack_tx,
                &lang_table,
                &shared_lang,
                &shared_session,
            )?;
            eprintln!(
                "--poi: aperta '{}' ({} oggetti)",
                arrivo.name,
                s.rendered.len()
            );
            _stili_poi = st;
            live_bindings = live;
        }
        // Il puntatore serve a `--tocca`, ed è già registrato qui sopra:
        // `init_pointer_indev` va chiamata una volta sola (e lo dice).
        scrivi_istantanea(
            &percorso,
            hor_res,
            ver_res,
            args.istantanea_ms,
            args.tocca.as_deref(),
            args.cambia_tag.as_deref(),
            args.istantanea_dopo_cambio,
            &shared_tags,
            &mut live_bindings,
            &tag_rx,
            &nav_rx,
            &lang_table,
            &shared_lang,
            &avviso,
            &shared_session,
            &args.base_url,
            rt.handle(),
            &tag_tx,
            &nav_tx,
            &shared_alarms,
            &ack_tx,
        )?;
        drop(rt);
        return Ok(());
    }

    if args.backend == "drm" {
        // Solo il backend DRM apre /dev/input: su SDL2/Wayland gli eventi li
        // consegna il compositor, che li legge già calibrati per conto suo.
        match resolve_touch_device(&args.touch_device, |p| std::path::Path::new(p).exists()) {
            Some(dev) => {
                eprintln!("[touch] device: {dev}");
                touch_indev::spawn(&dev, hor_res, ver_res)?;
                schermo::avvia(
                    args.retroilluminazione.as_deref(),
                    args.cicalino.as_deref(),
                    true,
                );
            }
            None => {
                eprintln!("[drm] nessun touch: solo rendering");
                schermo::avvia(
                    args.retroilluminazione.as_deref(),
                    args.cicalino.as_deref(),
                    false,
                );
            }
        }
        run_drm(
            &args.drm_card,
            hor_res,
            ver_res,
            shared_tags,
            reload_flag,
            (page.id.clone(), page.name.clone()),
            styles,
            live_bindings,
            tag_tx,
            tag_rx,
            nav_tx,
            nav_rx,
            ack_tx,
            ack_rx,
            rt.handle().clone(),
            args.base_url.clone(),
            shared_alarms,
            lang_table,
            shared_lang,
            shared_session,
            avviso,
        )?;
        drop(rt);
        return Ok(());
    }

    run_window(
        hor_res,
        ver_res,
        shared_tags,
        reload_flag,
        (page.id.clone(), page.name.clone()),
        styles,
        live_bindings,
        tag_tx,
        tag_rx,
        nav_tx,
        nav_rx,
        ack_tx,
        ack_rx,
        rt.handle().clone(),
        args.base_url.clone(),
        shared_alarms,
        lang_table,
        shared_lang,
        shared_session,
        avviso,
    )?;
    drop(rt);
    Ok(())
}

/// Loop di rendering per il backend "drm" — scrive direttamente sul
/// framebuffer via `DrmDisplay` (API DRM legacy), senza SDL2. Stessa
/// gestione tag/navigazione/allarmi di `run_window` (vedi lì per i
/// commenti, qui non ripetuti) — l'unica differenza reale è la sorgente dei
/// pixel (DRM invece di Canvas/Surface SDL2) e degli eventi di input (il
/// thread di `touch_indev.rs`, se avviato, invece del loop eventi SDL2:
/// entrambi alimentano lo stesso `lvgl_indev::set_pointer_state`, il resto
/// del ciclo non sa/non gli importa quale dei due).
/// Perché il backend DRM non può funzionare qui, se non può.
///
/// `None` = nessun ostacolo noto, si prova ad aprire il device.
///
/// Pura (l'ambiente arriva come parametro) per poterla verificare senza un
/// compositore acceso e senza un `/dev/dri` vero: è logica di diagnosi, e una
/// diagnosi che nessuno prova è una diagnosi di cui non ci si può fidare.
/// `"130,277"` → `(130, 277)`.
///
/// Rifiuta invece di indovinare: un `--tocca` scritto male che venisse letto
/// come `(0, 0)` toccherebbe l'angolo in alto a sinistra, e l'istantanea
/// mostrerebbe una pagina a riposo che si scambierebbe per «il tocco non fa
/// niente».
fn punto_tocco(s: &str) -> Option<(i32, i32)> {
    let (a, b) = s.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// Fa disegnare LVGL per un po' e salva il frame in un file PPM.
///
/// Il `task_handler()` in un ciclo, e non una chiamata sola, per una ragione
/// concreta: LVGL disegna a pezzi (`sws_flush_cb` riceve un'area alla volta) e
/// alcuni widget — il gauge, i grafici — arrivano a schermo solo dopo qualche
/// giro. Un'istantanea presa subito coglierebbe una pagina a metà, e la si
/// scambierebbe per un difetto di rendering.
///
/// `update_bindings` gira dentro il ciclo perché la pagina mostri i valori tag
/// veri e non quelli con cui è nata — è il compito che nel loop normale svolge
/// Mostra sul vetro il rifiuto di un comando, se ce n'è uno in attesa, e
/// azzera la sessione (22-10-2026).
///
/// Il rifiuto lo registra il thread di rete, che LVGL non lo può toccare; qui
/// si è dentro il ciclo di rendering, quindi si può. Un `lv_msgbox` sul layer
/// superiore, come già fa la finestra di conferma di un comando critico.
///
/// La sessione si azzera perché un 401/403 su una scrittura vuol dire che il
/// server non riconosce più chi siamo: il pannello deve tornare a mostrarsi
/// scollegato invece di continuare a far credere che i comandi passino.
/// «Comando non eseguito»: la funzione di un bottone che il runtime non ha
/// eseguito (11-11-2026, piano parità LVGL §2.1, decisione 6). Un riquadro sul
/// layer superiore che si chiude col ✕, come il rifiuto qui sotto.
fn mostra_non_eseguito() {
    let Some(msg) = net_worker::NON_ESEGUITO
        .lock()
        .ok()
        .and_then(|mut r| r.take())
    else {
        return;
    };
    unsafe {
        let titolo = lvgl_render::text_cstring("Comando non eseguito");
        let testo = lvgl_render::text_cstring(&msg);
        let mbox = lvgl_sys::lv_msgbox_create(
            core::ptr::null_mut(),
            titolo.as_ptr(),
            testo.as_ptr(),
            core::ptr::null_mut(),
            true,
        );
        if !mbox.is_null() {
            lvgl_sys::lv_obj_align(
                mbox,
                lvgl_sys::LV_ALIGN_CENTER as lvgl_sys::lv_align_t,
                0,
                0,
            );
        }
    }
}

fn mostra_rifiuto(shared_session: &session::SharedSession, avviso: &aggiornamento::SharedAvviso) {
    let Some(msg) = net_worker::RIFIUTO.lock().ok().and_then(|mut r| r.take()) else {
        return;
    };
    let era_dentro = {
        let mut s = shared_session.lock().unwrap_or_else(|e| e.into_inner());
        let dentro = s.is_logged_in();
        s.clear();
        dentro
    };
    // Dal 25-10-2026 un comando rifiutato apre il pannellino d'accesso
    // dell'avviso — sul layer superiore, con la tastiera — invece di dire
    // soltanto «rifiutato»: su un pannello senza widget di login nella pagina
    // non c'era modo di entrare. Il motivo si scrive solo se si era già
    // dentro con un utente che non basta; anonimi, il titolo dice tutto.
    if avviso.lock().is_ok() {
        aggiornamento::chiedi_accesso_per_comando(avviso, era_dentro.then_some(msg));
        return;
    }
    unsafe {
        let titolo = lvgl_render::text_cstring("Comando rifiutato");
        let testo = lvgl_render::text_cstring(&msg);
        let mbox = lvgl_sys::lv_msgbox_create(
            core::ptr::null_mut(), // layer superiore: si vede sopra la pagina
            titolo.as_ptr(),
            testo.as_ptr(),
            core::ptr::null_mut(), // nessun pulsante: si chiude col ✕
            true,
        );
        if !mbox.is_null() {
            lvgl_sys::lv_obj_align(
                mbox,
                lvgl_sys::LV_ALIGN_CENTER as lvgl_sys::lv_align_t,
                0,
                0,
            );
        }
    }
}

/// Controlla che il token del pannello valga ancora, e lo butta se non vale
/// (22-10-2026, piano
/// `docs/archive/2026-10-22-sessione-che-non-sopravvive-al-deploy.md`).
///
/// Si chiama in due momenti soli, gli unici in cui il token può essere morto
/// senza che il pannello lo sappia: dopo un deploy, e all'avvio — che copre il
/// pannello riacceso dopo un deploy avvenuto a pannello spento, il caso in cui
/// oggi il file su disco torna buono per sempre.
///
/// Niente controllo periodico: una richiesta ogni tot su un pannello acceso
/// h24 è traffico, e nasconderebbe la prossima causa invece di mostrarla.
fn verifica_sessione(
    base_url: &str,
    rt_handle: &tokio::runtime::Handle,
    shared_session: &session::SharedSession,
) {
    let token = {
        let g = shared_session.lock().unwrap_or_else(|e| e.into_inner());
        g.token.clone()
    };
    let Some(token) = token else {
        return; // anonimo: non c'è niente da verificare
    };
    let esito = rt_handle.block_on(client::whoami(base_url, &token));
    match &esito {
        Ok(nome) if nome.is_empty() => {
            eprintln!("[sessione] il runtime non riconosce più questo token: si riparte anonimi")
        }
        Ok(_) => {}
        Err(e) => eprintln!("[sessione] non verificata ({e}): si tiene quella che c'è"),
    }
    if da_buttare(&esito) {
        shared_session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

/// La sessione va buttata? La decisione di `verifica_sessione`, staccata dalla
/// rete per poterla provare (22-10-2026).
///
/// Un **nome vuoto** è l'unico caso: sulla porta del viewer `whoami` sta sotto
/// `optional_auth`, quindi un token morto non dà 401 — risponde 200 con
/// `username: ""`. È lo stesso declassamento silenzioso che lasciava
/// l'interfaccia web a dire di essere Admin.
///
/// Un **errore no**, ed è la parte che conta: rete giù o runtime che non
/// risponde non vogliono dire «non sei più tu». Un pannello che si scollega da
/// solo perché il cavo ha fatto i capricci sarebbe peggio del difetto che
/// stiamo chiudendo.
fn da_buttare(esito: &anyhow::Result<String>) -> bool {
    matches!(esito, Ok(nome) if nome.is_empty())
}

/// Serve una richiesta di finestra: apre, sostituisce, chiude (22-10-2026,
/// piano `docs/archive/2026-10-22-finestre-modali-su-lvgl.md`).
///
/// Ritorna la finestra che resta aperta dopo l'azione. **Una alla volta**,
/// come sul web: una seconda apertura chiude la prima — che è anche l'unico
/// modo di non accumulare veli sul layer superiore.
///
/// Quello che non si vede qui ma conta: i parametri si sostituiscono sul JSON
/// **grezzo**, prima di deserializzare. Un `{nome}` dentro un campo numerico
/// non deve diventare un errore di parsing, e la pagina intera andrebbe persa
/// per un segnaposto in un campo che nessuno guarda.
#[allow(clippy::too_many_arguments)]
fn servi_finestra(
    azione: &lvgl_render::Navigazione,
    aperta: Option<lvgl_render::FinestraViva>,
    base_url: &str,
    rt_handle: &tokio::runtime::Handle,
    tags: &client::TagSnapshot,
    tag_tx: &mpsc::Sender<lvgl_render::TagCommand>,
    nav_tx: &mpsc::Sender<lvgl_render::Navigazione>,
    shared_alarms: &client::SharedAlarms,
    ack_tx: &mpsc::Sender<String>,
    lang_table: &model::LanguageTable,
    shared_lang: &client::SharedLang,
    shared_session: &session::SharedSession,
) -> Option<lvgl_render::FinestraViva> {
    use lvgl_render::Navigazione;

    // Qualunque azione chiude quella che c'è: aprire ne sostituisce una,
    // chiudere la toglie e basta.
    if let Some(f) = aperta {
        f.chiudi();
    }
    if matches!(azione, Navigazione::ChiudiFinestra) {
        eprintln!("finestra chiusa");
        return None;
    }

    // Il JSON grezzo della pagina, e i parametri dichiarati da chi la ospita.
    let (mut grezzo, passati, nome_di_ripiego) = match azione {
        Navigazione::ApriFinestra { pagina, parametri } => {
            match rt_handle.block_on(client::resolve_page_raw_by_id(base_url, pagina)) {
                Ok(v) => (v, parametri.clone(), pagina.clone()),
                Err(e) => {
                    eprintln!("[finestra] pagina '{pagina}' non letta: {e}");
                    return None;
                }
            }
        }
        Navigazione::ApriFaceplate {
            faceplate,
            parametri,
        } => {
            match rt_handle.block_on(client::fetch_faceplate(base_url, faceplate)) {
                Ok(d) => {
                    // Un faceplate non è una pagina: se ne costruisce una
                    // attorno, con i suoi oggetti e i suoi parametri. La misura
                    // la decide `resolve_resolution` dal riquadro degli
                    // oggetti, come per una pagina senza width/height.
                    let dich = parametri::dichiarati_da_faceplate(d.params.as_ref());
                    let mut v = serde_json::json!({
                        "id": faceplate,
                        "name": d.label.clone().unwrap_or_else(|| faceplate.clone()),
                        "objects": d.objects,
                        "finestra_parametri": dich
                            .iter()
                            .map(|p| serde_json::json!({ "name": p.name, "default": p.default }))
                            .collect::<Vec<_>>(),
                    });
                    // The project object style (S3): these objects do not
                    // pass through `get_synoptic`. The page has no background,
                    // so the tone is the dark one of the window, as on the web.
                    // No surface rule: the web draws them as faceplate children.
                    if let Some(nome) = simbolo_lib::stile_oggetti(base_url, rt_handle) {
                        hmi_core::object_style::apply_window(&mut v, nome.as_deref());
                    }
                    (
                        v,
                        parametri.clone(),
                        d.label.unwrap_or_else(|| faceplate.clone()),
                    )
                }
                Err(e) => {
                    eprintln!("[finestra] faceplate '{faceplate}' non letto: {e}");
                    return None;
                }
            }
        }
        // Accedi ed Esci non sono finestre: le serve il giro di disegno prima di arrivare qui.
        Navigazione::Pagina(_)
        | Navigazione::ChiudiFinestra
        | Navigazione::Accedi
        | Navigazione::Esci
        | Navigazione::ControlPanel => return None,
    };

    // I valori effettivi: quelli passati da chi apre, poi i default dichiarati
    // dalla pagina — stessa precedenza del web.
    let dichiarati: Vec<model::ParametroFinestra> = serde_json::from_value(
        grezzo
            .get("finestra_parametri")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
    )
    .unwrap_or_default();
    let effettivi = parametri::effettivi(&dichiarati, Some(&passati));
    let lingua = shared_lang
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    parametri::traduci(&mut grezzo, &|s| {
        lvgl_render::resolve_msg(s, &lingua, lang_table)
    });
    parametri::sostituisci(&mut grezzo, &effettivi);

    let pagina: model::SynopticPage = match serde_json::from_value(grezzo) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("[finestra] '{nome_di_ripiego}' non si legge come pagina: {e}");
            return None;
        }
    };
    let titolo = parametri::titolo_finestra(
        pagina.finestra.as_ref().and_then(|f| f.titolo.as_deref()),
        if pagina.name.is_empty() {
            &nome_di_ripiego
        } else {
            &pagina.name
        },
        &effettivi,
    );

    match lvgl_render::apri_finestra(
        &pagina,
        &titolo,
        tags,
        tag_tx,
        nav_tx,
        base_url,
        rt_handle,
        shared_alarms,
        ack_tx,
        lang_table,
        shared_lang,
        shared_session,
    ) {
        Ok((f, summary)) => {
            eprintln!(
                "finestra '{titolo}': {} oggetti creati, {} non supportati",
                summary.rendered.len(),
                summary.skipped_unsupported.len()
            );
            Some(f)
        }
        Err(e) => {
            eprintln!("[finestra] '{titolo}' non aperta: {e}");
            None
        }
    }
}

/// a ogni frame.
#[allow(clippy::too_many_arguments)]
/// `--cambia-tag`: il testo dopo l'uguale diventa un valore. Numero se si
/// legge come numero, booleano per `true`/`false`, stringa altrimenti — le
/// stesse tre forme che un tag può avere.
fn valore_di_prova(s: &str) -> hmi_core::tag::TagValue {
    if let Ok(b) = s.parse::<bool>() {
        return hmi_core::tag::TagValue::Bool(b);
    }
    if let Ok(i) = s.parse::<i64>() {
        return hmi_core::tag::TagValue::Int(i);
    }
    if let Ok(f) = s.parse::<f64>() {
        return hmi_core::tag::TagValue::Float(f);
    }
    hmi_core::tag::TagValue::Str(s.to_string())
}

#[allow(clippy::too_many_arguments)]
fn scrivi_istantanea(
    percorso: &str,
    hor_res: u32,
    ver_res: u32,
    per_ms: u64,
    tocca: Option<&str>,
    cambia_tag: Option<&str>,
    dopo_cambio: Option<u64>,
    shared_tags: &client::SharedTagSnapshot,
    live_bindings: &mut [lvgl_render::LiveBinding],
    tag_rx: &mpsc::Receiver<lvgl_render::TagCommand>,
    nav_rx: &mpsc::Receiver<lvgl_render::Navigazione>,
    // Anche l'istantanea deve vedere gli allarmi nella lingua giusta: è la
    // prova di regressione visiva, e una prova che guarda una lingua diversa
    // da quella del pannello non prova niente.
    lang_table: &model::LanguageTable,
    shared_lang: &client::SharedLang,
    // L'avviso di aggiornamento entra anche qui: con `--avviso-di-prova` è
    // l'unico modo di vederlo disegnato senza un pannello davanti.
    avviso: &aggiornamento::SharedAvviso,
    shared_session: &session::SharedSession,
    base_url: &str,
    // Le finestre modali si aprono anche qui (22-10-2026). Senza, un tocco su
    // un bottone «Apri finestra» produrrebbe la richiesta e nessuno la
    // servirebbe: l'istantanea mostrerebbe la pagina sotto e darebbe per
    // buono un difetto. È la prova che il piano chiede, e doveva arrivare
    // fino in fondo.
    rt_handle: &tokio::runtime::Handle,
    tag_tx: &mpsc::Sender<lvgl_render::TagCommand>,
    nav_tx: &mpsc::Sender<lvgl_render::Navigazione>,
    shared_alarms: &client::SharedAlarms,
    ack_tx: &mpsc::Sender<String>,
) -> anyhow::Result<()> {
    const PASSO_MS: u64 = 16;
    let mut finestra: Option<lvgl_render::FinestraViva> = None;
    let mut comandi_nav = 0;
    let mut overlay_avviso = lvgl_avviso::Overlay::new();
    // The device control panel, above everything (`lvgl_control_panel`).
    let mut overlay_pannello = lvgl_control_panel::Overlay::new();
    // La fascia «Dati in ritardo» (09-11-2026): con `--ritardo-di-prova` è
    // l'unico modo di vederla disegnata senza staccare la rete di un pannello.
    let mut fascia_ritardo = lvgl_ritardo::Fascia::new();
    let giri = (per_ms / PASSO_MS).max(1);
    let punti: Vec<(i32, i32)> = match tocca {
        None => Vec::new(),
        Some(s) => s
            .split(';')
            .map(|p| {
                punto_tocco(p).ok_or_else(|| {
                    anyhow::anyhow!(
                        "--tocca vuole coppie `x,y` separate da `;` (es. \"160,277;661,459\"), non '{p}'"
                    )
                })
            })
            .collect::<anyhow::Result<_>>()?,
    };
    let cambi: Vec<(String, hmi_core::tag::TagValue)> = match cambia_tag {
        None => Vec::new(),
        Some(s) => s
            .split(';')
            .filter(|p| !p.trim().is_empty())
            .map(|p| {
                let (nome, valore) = p.split_once('=').ok_or_else(|| {
                    anyhow::anyhow!(
                        "--cambia-tag vuole coppie `nome=valore` separate da `;`, non '{p}'"
                    )
                })?;
                Ok((nome.trim().to_string(), valore_di_prova(valore.trim())))
            })
            .collect::<anyhow::Result<_>>()?,
    };

    // I tocchi si distribuiscono nella seconda metà del tempo: la prima metà
    // serve a far disegnare la pagina (LVGL costruisce a pezzi), e dopo l'ultimo
    // tocco restano giri perché ciò che fa apparire faccia in tempo a comparire.
    //
    // `giu`/`su` distinti e non un tocco istantaneo: LVGL riconosce il click al
    // **rilascio** (`LV_EVENT_CLICKED` da `lv_indev`), quindi un dito che tocca
    // e non stacca non preme niente.
    // **Dove si ferma il tempo.** Di default alla fine, a cose assestate. Con
    // `--istantanea-dopo-cambio N` al giro N dopo il cambio del tag: e' li'
    // che si vedono i transitori, e un transitorio che nessuno fotografa e'
    // un difetto che si scopre davanti al pannello.
    let giro_cambio = giri / 2;
    let ultimo_giro = match dopo_cambio {
        Some(n) if cambi.is_empty() => {
            eprintln!("  --istantanea-dopo-cambio {n} senza --cambia-tag: non c'e' nessun cambio da seguire");
            giri
        }
        Some(n) => (giro_cambio + n).min(giri),
        None => giri,
    };
    let inizio = giri / 3;
    let passo = ((giri.saturating_sub(inizio + 3)) / punti.len().max(1) as u64).max(3);
    for giro in 0..giri {
        // A metà: come se il WS avesse consegnato un valore nuovo a pagina già
        // aperta. Prima metà per disegnare, seconda per far vedere l'effetto.
        if !cambi.is_empty() && giro == giro_cambio {
            let mut g = shared_tags.lock().unwrap_or_else(|e| e.into_inner());
            for (nome, valore) in &cambi {
                eprintln!("  cambio tag: '{nome}' = {valore:?}");
                g.insert(
                    nome.clone(),
                    client::TagSnapshotValue {
                        value: valore.clone(),
                        quality: hmi_core::tag::TagQuality::Good,
                        ts: 0,
                    },
                );
            }
        }
        for (i, (x, y)) in punti.iter().enumerate() {
            let giu = inizio + passo * i as u64;
            if giro == giu {
                lvgl_indev::set_pointer_state(*x, *y, true);
            } else if giro == giu + 2 {
                lvgl_indev::set_pointer_state(*x, *y, false);
            }
        }
        {
            let eta = ritardo::al_fotogramma(client::now_unix_ms());
            let tags = shared_tags
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            lvgl_render::update_bindings(live_bindings, &tags, lang_table, shared_lang);
            if let Some(f) = finestra.as_mut() {
                lvgl_render::update_bindings(&mut f.live, &tags, lang_table, shared_lang);
            }
            fascia_ritardo.sincronizza(
                eta,
                shared_lang,
                finestra.as_ref().map(|f| f.area()),
                overlay_avviso.credenziali(),
            );
            // Anche nell'istantanea, così `--tocca` fotografa l'esito.
            mostra_non_eseguito();
            // Le finestre si servono DENTRO il ciclo, fra un tocco e l'altro:
            // il secondo tocco di `--tocca "a;b"` deve poter cadere su un
            // bottone che esiste solo perché il primo ha aperto la finestra.
            // Servirle alla fine mostrerebbe la pagina sotto e darebbe per
            // buono il difetto che si sta cercando.
            while let Ok(n) = nav_rx.try_recv() {
                match &n {
                    lvgl_render::Navigazione::Pagina(p) => {
                        eprintln!("  navigazione richiesta: pagina '{p}'");
                        comandi_nav += 1;
                    }
                    // Come nei cicli veri (29-10-2026): l'istantanea deve poter
                    // fotografare il pannellino che il bottone «Accedi» apre.
                    lvgl_render::Navigazione::Accedi => {
                        eprintln!("  accesso richiesto");
                        comandi_nav += 1;
                        aggiornamento::chiedi_accesso(
                            avviso,
                            aggiornamento::AzioneRichiesta::Accesso,
                        );
                    }
                    lvgl_render::Navigazione::ControlPanel => {
                        eprintln!("  pannello di controllo richiesto");
                        comandi_nav += 1;
                        control_panel::open(false);
                    }
                    lvgl_render::Navigazione::Esci => {
                        eprintln!("  uscita richiesta");
                        comandi_nav += 1;
                        shared_session
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clear();
                    }
                    a => {
                        match a {
                            lvgl_render::Navigazione::ApriFinestra { pagina, .. } => {
                                eprintln!("  finestra richiesta: pagina '{pagina}'")
                            }
                            lvgl_render::Navigazione::ApriFaceplate { faceplate, .. } => {
                                eprintln!("  finestra richiesta: faceplate '{faceplate}'")
                            }
                            _ => eprintln!("  chiusura della finestra richiesta"),
                        }
                        comandi_nav += 1;
                        finestra = servi_finestra(
                            a,
                            finestra.take(),
                            base_url,
                            rt_handle,
                            &tags,
                            tag_tx,
                            nav_tx,
                            shared_alarms,
                            ack_tx,
                            lang_table,
                            shared_lang,
                            shared_session,
                        );
                    }
                }
            }
        }
        overlay_avviso.sincronizza(
            avviso,
            &shared_lang
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            base_url,
            shared_session,
            hor_res,
            ver_res,
        );
        overlay_pannello.sincronizza(
            &shared_lang
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        );
        lvgl::task_handler();
        lvgl::tick_inc(Duration::from_millis(PASSO_MS));
        if giro + 1 >= ultimo_giro {
            if ultimo_giro < giri {
                eprintln!(
                    "  foto al giro {} ({} dopo il cambio)",
                    giro + 1,
                    giro + 1 - giro_cambio
                );
            }
            break;
        }
    }

    // Cosa ha PRODOTTO il tocco, non solo cosa si vede.
    //
    // In modalità istantanea nessuno svuota le code dei comandi (il ciclo
    // normale non gira), quindi qui dentro c'è esattamente ciò che il tocco ha
    // generato. Senza questo, `--tocca` direbbe solo che qualcosa è comparso a
    // schermo: un pulsante che apre la finestra giusta e poi scrive il valore
    // sbagliato sembrerebbe funzionare.
    let mut comandi = 0;
    while let Ok(c) = tag_rx.try_recv() {
        eprintln!("  comando prodotto: scrivere {:?} su '{}'", c.value, c.tag);
        comandi += 1;
    }
    comandi += comandi_nav;
    if !punti.is_empty() && comandi == 0 {
        eprintln!("  il tocco non ha prodotto nessun comando");
    }

    // La misura del display adesso: segue la pagina aperta (18-10-2026).
    let (hor_res, ver_res) = match lvgl_display::dims() {
        (w, h) if w > 0 && h > 0 => (w, h),
        _ => (hor_res, ver_res),
    };
    let mut frame = vec![0u8; (hor_res * ver_res * 3) as usize];
    if !lvgl_display::copy_frame_rgb888(&mut frame) {
        anyhow::bail!("nessun frame: il display LVGL non è stato inizializzato");
    }

    // PPM binario (P6): intestazione di testo, poi i pixel RGB888 così come
    // stanno nel frame buffer. Nessun encoder, nessuna dipendenza in più.
    let mut out = format!("P6\n{hor_res} {ver_res}\n255\n").into_bytes();
    out.extend_from_slice(&frame);
    std::fs::write(percorso, &out)
        .map_err(|e| anyhow::anyhow!("scrittura di '{percorso}' fallita: {e}"))?;

    eprintln!(
        "istantanea: {percorso} ({hor_res}x{ver_res}, {} KB, dopo {} ms di rendering)",
        out.len() / 1024,
        giri * PASSO_MS
    );
    eprintln!(
        "            convertila con `convert {percorso} out.png` o `pnmtopng {percorso} > out.png`"
    );
    Ok(())
}

fn drm_backend_blocker(card_path: &str, env: impl Fn(&str) -> Option<String>) -> Option<String> {
    let non_vuota = |k: &str| env(k).filter(|v| !v.trim().is_empty());

    // Un compositore attivo tiene il DRM master: nessun altro processo può
    // fare il modeset, permessi o no. Si controlla prima dei permessi perché è
    // la causa che resta anche dopo averli sistemati.
    if let Some(d) = non_vuota("WAYLAND_DISPLAY") {
        return Some(format!(
            "c'è un compositore Wayland attivo (WAYLAND_DISPLAY={d}) e il DRM master è suo — \
             ce n'è uno solo per seat, quindi servirebbe fermarlo"
        ));
    }
    if let Some(d) = non_vuota("DISPLAY") {
        return Some(format!(
            "c'è un server X attivo (DISPLAY={d}) e il DRM master è suo — \
             servirebbe fermarlo"
        ));
    }

    // `seatd` significa che i device li distribuisce lui, e questo backend non
    // sa chiederglieli: fa `open()` diretto.
    if std::path::Path::new("/run/seatd.sock").exists() {
        return Some(
            "il sistema usa seatd (/run/seatd.sock) per distribuire i device grafici, \
             mentre questo backend apre /dev/dri direttamente e non sa chiederglieli"
                .to_string(),
        );
    }

    if !std::path::Path::new(card_path).exists() {
        return Some(format!("{card_path} non esiste"));
    }
    None
}

// allow(unused_assignments) su `styles`: stesso motivo di `run_window`, il
// compilatore non vede che LVGL tiene puntatori al suo contenuto via FFI —
// qui più visibile perché il loop non ha mai un `break` che lo "consumi".
#[allow(clippy::too_many_arguments, unused_variables, unused_assignments)]
fn run_drm(
    card_path: &str,
    hor_res: u32,
    ver_res: u32,
    shared_tags: SharedTagSnapshot,
    reload_flag: client::ReloadFlag,
    mut current_page: (Option<String>, String),
    mut styles: Vec<lvgl::style::Style>,
    mut live_bindings: Vec<lvgl_render::LiveBinding>,
    tag_tx: mpsc::Sender<TagCommand>,
    tag_rx: mpsc::Receiver<TagCommand>,
    nav_tx: mpsc::Sender<lvgl_render::Navigazione>,
    nav_rx: mpsc::Receiver<lvgl_render::Navigazione>,
    ack_tx: mpsc::Sender<String>,
    ack_rx: mpsc::Receiver<String>,
    rt_handle: tokio::runtime::Handle,
    base_url: String,
    shared_alarms: client::SharedAlarms,
    mut lang_table: model::LanguageTable,
    shared_lang: client::SharedLang,
    shared_session: session::SharedSession,
    // L'avviso di aggiornamento: il thread di controllo lo aggiorna, il loop
    // lo disegna. Vedi `lvgl_avviso`.
    avviso: aggiornamento::SharedAvviso,
) -> anyhow::Result<()> {
    // Diagnosi PRIMA di aprire il device.
    //
    // Su un pannello PixsysOS questo backend non può funzionare, e non per un
    // difetto correggibile: i device li distribuisce `seatd`, e il DRM master
    // ce l'ha Weston (ce n'è uno solo per seat). Un `open()` diretto fallisce
    // con "Permission denied", che è vero e inutile — chi lo legge cerca il
    // permesso mancante, e il permesso non è il punto. Vedi OPEN_QUESTIONS Q19.
    //
    // Il backend resta perché su hardware **senza** compositore sarebbe la
    // strada giusta; ma deve dire da sé quando non lo è.
    if let Some(motivo) = drm_backend_blocker(card_path, |k| std::env::var(k).ok()) {
        anyhow::bail!(
            "il backend DRM non è utilizzabile qui: {motivo}\n\
             \n\
             Su questi pannelli usa il backend predefinito SDL2, che passa dal\n\
             compositore e funziona senza privilegi:\n\
             \n\
                 clearhmi-lvgl-viewer --base-url … --page … (senza --backend drm)\n\
             \n\
             Vedi docs/OPEN_QUESTIONS.md Q19 per il perché."
        );
    }

    let mut drm = drm_display::DrmDisplay::open(card_path)?;
    // On the framebuffer the glass is ours: a portrait project and a device
    // mounted upside down are turned here (`rotation.rs`).
    rotation::activate();
    drm.rotation = rotation::current();
    // F2 — la pagina e il display possono non coincidere, e prima questo era un
    // avviso seguito da un panic: il buffer si dimensionava sulla **pagina** e
    // `flush_rgb888` iterava sul **display**. Ora il frame si centra e si
    // ritaglia come già fa il backend SDL2, e l'avviso dice cosa succede invece
    // di dire che «potrebbe» succedere qualcosa.
    let (mut hor_res, mut ver_res) = (hor_res, ver_res);
    let (seen_w, seen_h) = drm.seen();
    let mut drm_off = page_offset(hor_res, ver_res, seen_w, seen_h);
    if (seen_w, seen_h) != (hor_res, ver_res) {
        let (dw, dh) = (seen_w, seen_h);
        if hor_res > dw || ver_res > dh {
            eprintln!(
                "[drm] la pagina {hor_res}x{ver_res} è più grande del display {dw}x{dh}: \
                 quello che avanza NON si vede (vedi Q37)"
            );
        } else {
            // Q37 — la cornice è un colore deliberato, lo stesso neutro delle
            // bande del letterbox nel viewer web (#0f172a). Una volta sola:
            // la pagina la sovrascrive a ogni flush, la cornice resta.
            {
                let (r, g, b) = lvgl_display::as_rendered(0x0f, 0x17, 0x2a);
                drm.riempi(r, g, b);
            }
            eprintln!(
                "[drm] la pagina {hor_res}x{ver_res} è più piccola del display {dw}x{dh}: \
                 viene centrata, con attorno il neutro dichiarato (Q37)"
            );
        }
    }
    eprintln!(
        "[drm] framebuffer aperto su {card_path}: {}x{}",
        drm.width, drm.height
    );

    // Vive quanto il loop: dentro ci sono i contesti delle callback, che LVGL
    // tiene per puntatore.
    let mut overlay_avviso = lvgl_avviso::Overlay::new();
    // The device control panel, above everything (`lvgl_control_panel`).
    let mut overlay_pannello = lvgl_control_panel::Overlay::new();
    // La fascia «Dati in ritardo» (09-11-2026). Vedi `run_window`.
    let mut fascia_ritardo = lvgl_ritardo::Fascia::new();

    // La finestra modale aperta, al più una (22-10-2026): vive quanto il
    // ciclo, e la pagina sotto resta dov'è.
    let mut finestra: Option<lvgl_render::FinestraViva> = None;
    let mut orologio = ritmo::Orologio::nuovo();
    loop {
        let frame_start = Instant::now();

        let t_tag = Instant::now();
        let eta = ritardo::al_fotogramma(client::now_unix_ms());
        let tags_now = {
            let tags = shared_tags
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            lvgl_render::update_bindings(&mut live_bindings, &tags, &lang_table, &shared_lang);
            // I collegamenti della finestra aperta: si aggiornano mentre c'è
            // e muoiono con lei. Senza questa riga una finestra mostrerebbe i
            // valori del momento in cui è stata aperta, e basta.
            if let Some(f) = finestra.as_mut() {
                lvgl_render::update_bindings(&mut f.live, &tags, &lang_table, &shared_lang);
            }
            mostra_rifiuto(&shared_session, &avviso);
            mostra_non_eseguito();
            tags
        };
        fascia_ritardo.sincronizza(
            eta,
            &shared_lang,
            finestra.as_ref().map(|f| f.area()),
            overlay_avviso.credenziali(),
        );
        tempi::registra("tag", t_tag.elapsed());

        tempi::misura("lvgl", lvgl::task_handler);
        lvgl::tick_inc(orologio.passo());
        // Oscura o spegne lo schermo a riposo, se il progetto lo chiede.
        schermo::giro();

        // L'avviso di aggiornamento, se c'è qualcosa da dire. Costa un lock e
        // un confronto di interi per frame: ridisegna solo quando lo stato
        // cambia davvero (vedi `Overlay::sincronizza`).
        overlay_avviso.sincronizza(
            &avviso,
            &shared_lang
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            &base_url,
            &shared_session,
            hor_res,
            ver_res,
        );
        overlay_pannello.sincronizza(
            &shared_lang
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        );

        while let Ok(cmd) = tag_rx.try_recv() {
            let base_url = base_url.clone();
            let token = shared_session
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .token
                .clone();
            // Q55: non più `rt_handle.spawn` — thread di rete dedicato, vedi `net_worker`.
            net_worker::invia(net_worker::Comando::PutTag {
                base_url,
                tag: cmd.tag,
                value: cmd.value,
                token,
            });
        }

        while let Ok(alarm_id) = ack_rx.try_recv() {
            let base_url = base_url.clone();
            let token = shared_session
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .token
                .clone();
            net_worker::invia(net_worker::Comando::AckAlarm {
                base_url,
                alarm_id,
                token,
            });
        }

        let richiesta = nav_rx.try_recv().ok();
        // Accedi ed Esci dai bottoni del progetto (29-10-2026), come sul web.
        match richiesta.as_ref() {
            Some(lvgl_render::Navigazione::Accedi) => {
                aggiornamento::chiedi_accesso(&avviso, aggiornamento::AzioneRichiesta::Accesso)
            }
            Some(lvgl_render::Navigazione::Esci) => {
                shared_session
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clear();
                session::chiedi_ridisegno();
            }
            Some(lvgl_render::Navigazione::ControlPanel) => control_panel::open(false),
            _ => {}
        }
        // Le tre richieste di finestra si servono qui e non toccano la pagina
        // sotto: resta viva, coi suoi widget e i suoi collegamenti, e ricompare
        // da sé quando la finestra si chiude.
        if let Some(
            a @ (lvgl_render::Navigazione::ApriFinestra { .. }
            | lvgl_render::Navigazione::ApriFaceplate { .. }
            | lvgl_render::Navigazione::ChiudiFinestra),
        ) = richiesta.as_ref()
        {
            let tags_ora = shared_tags
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            finestra = servi_finestra(
                a,
                finestra.take(),
                &base_url,
                &rt_handle,
                &tags_ora,
                &tag_tx,
                &nav_tx,
                &shared_alarms,
                &ack_tx,
                &lang_table,
                &shared_lang,
                &shared_session,
            );
        }
        if let Some(lvgl_render::Navigazione::Pagina(target_page)) = richiesta {
            match rt_handle.block_on(client::resolve_page_by_id(&base_url, &target_page)) {
                Ok(new_page) => match lvgl_render::render_page_objects(
                    &new_page,
                    &tags_now,
                    &tag_tx,
                    &nav_tx,
                    &base_url,
                    &rt_handle,
                    &shared_alarms,
                    &ack_tx,
                    &lang_table,
                    &shared_lang,
                    &shared_session,
                ) {
                    Ok((summary, new_styles, new_live)) => {
                        eprintln!(
                            "navigato a '{}': {} oggetti creati, {} non supportati, {} fuori pagina, {} nascosti per ruolo",
                            target_page,
                            summary.rendered.len(),
                            summary.skipped_unsupported.len(),
                            summary.skipped_off_page.len(),
                            summary.skipped_role.len()
                        );
                        styles = new_styles;
                        live_bindings = new_live;
                        current_page = (new_page.id.clone(), new_page.name.clone());
                    }
                    Err(e) => eprintln!("[nav] rendering di '{target_page}' fallito: {e}"),
                },
                Err(e) => eprintln!("[nav] impossibile caricare pagina '{target_page}': {e}"),
            }
        }

        // Ricarica: il progetto o la sessione sono cambiati (Q20).
        if let Some((nuovi_stili, nuovi_live)) = ricarica_se_chiesto(
            &reload_flag,
            &current_page,
            &tags_now,
            &tag_tx,
            &nav_tx,
            &base_url,
            &rt_handle,
            &shared_alarms,
            &ack_tx,
            &mut lang_table,
            &shared_lang,
            &shared_session,
        ) {
            styles = nuovi_stili;
            live_bindings = nuovi_live;
        }

        // Il display segue la pagina aperta (18-10-2026): misura e margine si
        // rileggono, e il margine si ridipinge perché la pagina di prima
        // poteva coprirne una parte.
        let ora = lvgl_display::dims();
        // The same when the picture turns: another project, or the device
        // set upside down from the control panel.
        let turned = rotation::current() != drm.rotation;
        if (ora != (hor_res, ver_res) || turned) && ora.0 > 0 && ora.1 > 0 {
            (hor_res, ver_res) = ora;
            drm.rotation = rotation::current();
            let (seen_w, seen_h) = drm.seen();
            drm_off = page_offset(hor_res, ver_res, seen_w, seen_h);
            {
                let (r, g, b) = lvgl_display::as_rendered(0x0f, 0x17, 0x2a);
                drm.riempi(r, g, b);
            }
            lvgl_display::segna_tutto();
            eprintln!("[drm] pagina {hor_res}x{ver_res}, margine {drm_off:?}");
        }
        // La copia sul display: solo la zona che LVGL ha ridisegnato, e niente
        // a pagina ferma (12-11-2026, piano Tiny TY passo 2). Fino a oggi era lo
        // schermo intero a ogni giro: l'83 % di un core sul Tiny TY.
        let t_display = Instant::now();
        lvgl_display::con_zona_cambiata(|page, zona| {
            drm.flush_zona(page, hor_res, ver_res, drm_off, zona)
        });

        tempi::registra("display", t_display.elapsed());
        let elapsed = frame_start.elapsed();
        tempi::registra("giro", elapsed);
        let target = ritmo::periodo();
        if elapsed < target {
            std::thread::sleep(target - elapsed);
        }
    }
}

/// Le impostazioni dello schermo dal progetto: fotogrammi al secondo, luce,
/// riposo e beep.
fn imposta_pannello(pannello: Option<hmi_core::project::PannelloConfig>) {
    let fps = hmi_core::project::PannelloConfig::fps_effettivi(pannello.as_ref());
    ritmo::imposta(fps);
    eprintln!("[ritmo] {fps} fotogrammi al secondo (pannello.fps del progetto)");
    schermo::configura(pannello.unwrap_or_default());
}

/// Il progetto è cambiato (un deploy) o la sessione è cambiata: si rilegge e
/// si ridisegna la pagina corrente. `None` se non c'era niente da fare o se la
/// pagina non si è potuta rileggere — allora resta quella di prima.
///
/// Comune ai due cicli (12-11-2026): il ciclo DRM del Tiny TY non ce l'aveva, e
/// un deploy arrivava sul disco senza che lo schermo cambiasse.
#[allow(clippy::too_many_arguments)]
fn ricarica_se_chiesto(
    reload_flag: &client::ReloadFlag,
    current_page: &(Option<String>, String),
    tags_now: &client::TagSnapshot,
    tag_tx: &mpsc::Sender<TagCommand>,
    nav_tx: &mpsc::Sender<lvgl_render::Navigazione>,
    base_url: &str,
    rt_handle: &tokio::runtime::Handle,
    shared_alarms: &client::SharedAlarms,
    ack_tx: &mpsc::Sender<String>,
    lang_table: &mut model::LanguageTable,
    shared_lang: &client::SharedLang,
    shared_session: &session::SharedSession,
) -> Option<(Vec<lvgl::style::Style>, Vec<lvgl_render::LiveBinding>)> {
    // Ricarica: il progetto è cambiato mentre lo stavamo guardando (Q20).
    //
    // `swap` e non `load` + `store`: fra le due ci starebbe una notifica, e
    // andrebbe persa. Così, se ne arriva un'altra durante il ridisegno, il
    // flag resta alzato e si ricarica di nuovo al frame successivo.
    //
    // Si rilegge la pagina CORRENTE, non quella di partenza: chi ha
    // navigato altrove deve restare dov'è, col contenuto aggiornato.
    // Anche quando la sessione cambia (29-10-2026): chi entra o esce vede
    // gli oggetti col loro `min_role` rimessi a posto. Tutte e due le
    // letture, sempre: con `||` la seconda resterebbe alzata per il giro dopo.
    let progetto_cambiato = reload_flag.swap(false, std::sync::atomic::Ordering::Relaxed);
    let sessione_cambiata = session::ridisegno_chiesto();
    if !(progetto_cambiato || sessione_cambiata) {
        return None;
    }
    // A deploy may have turned the control panel on or off.
    if progetto_cambiato {
        control_panel::refresh_status();
    }
    // Fotogrammi, luce, riposo e beep viaggiano col deploy (13-11-2026): si
    // rileggono qui, senza aspettare che il viewer riparta. The language table
    // too: a token added by a deploy (the assistant writing `{{t0001}}` for a
    // unit) stayed on screen as `{{t0001}}` until the viewer restarted
    // (TY570, 13-11-2026).
    if progetto_cambiato {
        match rt_handle.block_on(client::fetch_languages(base_url)) {
            Ok((tabella, pannello)) => {
                *lang_table = tabella;
                imposta_pannello(pannello);
            }
            Err(e) => eprintln!("[reload] impostazioni del pannello non rilette: {e}"),
        }
    }
    // Gli SVG già scaricati vanno buttati: un deploy può aver
    // cambiato un simbolo custom o un'immagine **sotto lo stesso
    // URL**, e una cache che non se ne accorge ridisegna la pagina
    // nuova col disegno vecchio — cioè proprio l'inganno che il
    // ricaricamento automatico doveva togliere di mezzo.
    svg_assets::invalidate();
    // **Questo token vale ancora?** (22-10-2026). Un deploy può aver
    // cambiato gli utenti del progetto, e sul pannello la sessione è
    // un file su disco riconvalidato solo contro l'orologio: finché la
    // data non scade il token è «buono», e il pannello continua a
    // mostrarsi collegato mentre i comandi vengono rifiutati.
    //
    // È il momento esatto: il pannello sa già che il progetto è
    // cambiato, qui impara anche che non è più lui. Il ridisegno che
    // segue mostra «Login» al posto del nome e rimette i `min_role` al
    // loro posto da sé.
    verifica_sessione(base_url, rt_handle, shared_session);
    // Stessa ragione, per l'elenco del navigatore: un deploy può aver
    // aggiunto, tolto o riordinato pagine, e il menù resterebbe quello
    // di prima. È l'unico punto in cui si rilegge — a ogni render
    // sarebbe una richiesta bloccante per navigatore disegnato (B8).
    client::invalida_pagine_nav();
    let (id, nome) = (&current_page.0, &current_page.1);
    let letta = match id {
        Some(id) => rt_handle.block_on(client::resolve_page_by_id(base_url, id)),
        None => rt_handle.block_on(client::fetch_page(base_url, nome)),
    };
    match letta {
        Ok(new_page) => match lvgl_render::render_page_objects(
            &new_page,
            tags_now,
            tag_tx,
            nav_tx,
            base_url,
            rt_handle,
            shared_alarms,
            ack_tx,
            lang_table,
            shared_lang,
            shared_session,
        ) {
            Ok((summary, new_styles, new_live)) => {
                eprintln!(
                    "[reload] '{}' ridisegnata: {} oggetti, {} non supportati, {} fuori pagina, {} nascosti per ruolo",
                    new_page.name,
                    summary.rendered.len(),
                    summary.skipped_unsupported.len(),
                    summary.skipped_off_page.len(),
                    summary.skipped_role.len()
                );
                return Some((new_styles, new_live));
            }
            Err(e) => {
                eprintln!("[reload] rendering fallito: {e} — resto sulla pagina di prima")
            }
        },
        // La pagina può essere sparita insieme al progetto vecchio: si
        // resta su quella che c'è, sbagliata ma visibile, invece di
        // lasciare lo schermo vuoto.
        Err(e) => {
            eprintln!("[reload] impossibile rileggere '{nome}': {e} — resto sulla pagina di prima")
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn run_window(
    hor_res: u32,
    ver_res: u32,
    shared_tags: SharedTagSnapshot,
    // Alzato dal task WS quando il runtime dice che il progetto è cambiato
    // (Q20): il ridisegno avviene QUI, nel thread del rendering, perché LVGL
    // non è thread-safe e il task WS gira su tokio.
    //
    // Solo su questo backend, non su `run_drm`: quello è dichiarato non
    // supportato su questi pannelli (Q19) e non vale la pena duplicarci il
    // meccanismo finché resta tale.
    reload_flag: client::ReloadFlag,
    // Pagina mostrata adesso — id e nome — aggiornata a ogni navigazione:
    // serve a sapere COSA rileggere quando arriva la notifica.
    //
    // Servono entrambi perché `id` è opzionale nello schema: i navbutton
    // risolvono per id (chiave stabile), ma una pagina che non ne ha si può
    // rileggere solo per nome, che è ciò che usa l'API REST. Sono cose diverse
    // anche quando coincidono — vedi `client::resolve_page_by_id`.
    mut current_page: (Option<String>, String),
    // `styles`/`live_bindings` presi per valore, non `&mut`: la navigazione
    // li sostituisce per intero (pagina nuova = widget nuovi), non li
    // aggiorna sul posto come fa `update_bindings` per i valori tag.
    mut styles: Vec<lvgl::style::Style>,
    mut live_bindings: Vec<lvgl_render::LiveBinding>,
    // Cloni dei Sender: quelli passati a interpret_page hanno già cablato i
    // widget della prima pagina, ma render_page_objects ne serve un altro
    // paio identico per cablare i widget di ogni pagina successiva raggiunta
    // navigando.
    tag_tx: mpsc::Sender<TagCommand>,
    tag_rx: mpsc::Receiver<TagCommand>,
    nav_tx: mpsc::Sender<lvgl_render::Navigazione>,
    nav_rx: mpsc::Receiver<lvgl_render::Navigazione>,
    // Manda id allarme da ackare — stesso principio di tag_tx/nav_tx: la
    // callback FFI del pulsante ACK (lvgl_render.rs) accoda qui, niente I/O
    // di rete dentro la callback sincrona.
    ack_tx: mpsc::Sender<String>,
    ack_rx: mpsc::Receiver<String>,
    rt_handle: tokio::runtime::Handle,
    base_url: String,
    shared_alarms: client::SharedAlarms,
    mut lang_table: model::LanguageTable,
    shared_lang: client::SharedLang,
    shared_session: session::SharedSession,
    // L'avviso di aggiornamento: il thread di controllo lo aggiorna, il loop
    // lo disegna. Vedi `lvgl_avviso`.
    avviso: aggiornamento::SharedAvviso,
) -> anyhow::Result<()> {
    let sdl_context = sdl2::init().map_err(|e| anyhow::anyhow!("sdl2::init: {e}"))?;
    let video = sdl_context
        .video()
        .map_err(|e| anyhow::anyhow!("sdl2 video subsystem: {e}"))?;
    // Storia completa di questa finestra, verificata su hardware reale
    // (tc620-a-p3-c6-0a1b2c.local, 2026-08-09) perché nessuna delle scelte
    // sotto è ovvia — vedi anche docs/OPEN_QUESTIONS.md Q14:
    // 1) Canvas/Renderer (SDL_CreateRenderer) crashava sempre (SIGSEGV) su
    //    Wayland nativo, con o senza accelerazione GPU (questo container non
    //    ha alcun driver Mali/EGL) — bug noto upstream (libsdl-org/SDL#4650,
    //    #5386, libsdl-org/sdl2-compat#266).
    // 2) Passare alla Surface diretta (SDL_GetWindowSurface) non è bastato:
    //    stesso identico crash, stesso punto della classe di bug — Wayland
    //    nativo su questo hardware/SDL2 non regge nessuna delle due vie.
    // 3) SDL_VIDEODRIVER=x11 (via XWayland, che Weston 13 su questo device
    //    avvia on-demand) elimina il crash del tutto, ma senza `.borderless()`
    //    fallisce con un errore X11 pulito ("BadValue" su MIT-SHM
    //    X_ShmPutImage): il window manager aggiunge una barra del titolo,
    //    l'area disegnabile reale diventa più piccola di hor_res×ver_res, e
    //    il blit alla dimensione piena esce dai bordi — stesso meccanismo
    //    descritto su discourse.libsdl.org per SDL_UpdateWindowRects.
    //    `.borderless()` è comunque quello che vogliamo per un pannello HMI
    //    che non deve avere alcuna cornice.
    let window = video
        // Niente em-dash: il titolo finestra passa per WM_NAME (X11/XWayland),
        // non per il font LVGL — stesso genere di problema dei glyph mancanti
        // U+2014 nel synottico (vedi Q14), ma un percorso di rendering
        // completamente diverso (mojibake nella title bar, non un quadratino
        // mancante). ASCII puro evita entrambe le classi di problema. Il
        // titolo comunque non si vede mai con `.borderless()` — lasciato per
        // quando/se si tornerà a una finestra decorata.
        .window("LVGL viewer", hor_res, ver_res)
        // Schermo intero, non una finestra posizionata. Su un pannello HMI la
        // pagina deve occupare tutto e partire dall'angolo, e **chiedere una
        // posizione non funziona**: misurato su wp630-a-p3-0d0e0f.local il
        // 2026-08-24, né `.position_centered()` né `.position(0, 0)` mettono la
        // finestra all'angolo — resta spostata in basso a destra. È il
        // comportamento normale di X11: il window manager decide dove mettere
        // le finestre e ignora la richiesta del client (solo una finestra
        // override-redirect potrebbe imporsi, e SDL2 non la espone).
        // `fullscreen_desktop` invece è una richiesta che il WM onora.
        //
        // Conseguenza da tenere d'occhio: la finestra prende la dimensione del
        // desktop, che può non coincidere con quella della pagina. Il blit è
        // ritagliato all'intersezione e la riga di ATTENZIONE qui sotto lo dice.
        .fullscreen_desktop()
        .borderless()
        .build()?;
    let mut event_pump = sdl_context
        .event_pump()
        .map_err(|e| anyhow::anyhow!("event_pump: {e}"))?;

    let mut frame_buf = vec![0u8; (hor_res * ver_res * 3) as usize];
    // Vive quanto il loop: dentro ci sono i contesti delle callback, che LVGL
    // tiene per puntatore.
    let mut overlay_avviso = lvgl_avviso::Overlay::new();
    // The device control panel, above everything (`lvgl_control_panel`).
    let mut overlay_pannello = lvgl_control_panel::Overlay::new();
    // La fascia «Dati in ritardo» (09-11-2026, stessa regola del viewer web):
    // nasce spenta e si accende da sé quando i valori a schermo hanno più di
    // 5 s, o il socket è giù da più di 5 s.
    let mut fascia_ritardo = lvgl_ritardo::Fascia::new();
    // Mutabili: il display segue la pagina aperta (18-10-2026), quindi misura,
    // passo di riga e margine si rileggono quando la pagina cambia misura.
    let (mut hor_res, mut ver_res) = (hor_res, ver_res);
    let mut pitch = (hor_res * 3) as usize;
    let mut mouse_pressed = false;

    // La dimensione ottenuta non è quella chiesta finché non la si guarda.
    // Su wp630-a-p3-0d0e0f.local (2026-08-24) `SDL_UpdateWindowSurface` moriva
    // con `BadValue` su `X_ShmPutImage` e valore 0x780 = 1920, cioè la larghezza
    // richiesta: segno che il drawable X vero era più stretto. Il commento qui
    // sopra attribuiva quel sintomo alla barra del titolo, ma `.borderless()`
    // c'è già — quindi la causa è un'altra e va misurata, non dedotta.
    let (win_w, win_h) = window.size();
    let (draw_w, draw_h) = window.drawable_size();
    let (pos_x, pos_y) = window.position();
    eprintln!("[sdl2] geometria: pagina {hor_res}x{ver_res}, finestra {win_w}x{win_h} a ({pos_x},{pos_y}), area disegnabile {draw_w}x{draw_h}");
    // L'avviso solo quando la pagina è più GRANDE della finestra, che è
    // l'unico caso in cui qualcosa si perde davvero. Una pagina più piccola
    // viene centrata e si vede tutta: avvisare anche lì — com'era prima —
    // faceva sembrare un guasto la situazione normale di un pannello
    // 1920x1080 con una pagina 1280x800, e chi legge il log impara a ignorare
    // gli avvisi.
    if hor_res > win_w || ver_res > win_h || hor_res > draw_w || ver_res > draw_h {
        eprintln!(
            "[sdl2] ATTENZIONE: la pagina è {hor_res}x{ver_res} ma la finestra è {win_w}x{win_h} \
             — quello che avanza NON si vede, la pagina risulta tagliata"
        );
    }
    if (pos_x, pos_y) != (0, 0) {
        eprintln!("[sdl2] ATTENZIONE: la finestra non è all'angolo ma a ({pos_x},{pos_y}) — il window manager ha ignorato la richiesta");
    }
    // La finestra non cambia dimensione per tutta la sessione (è a schermo
    // intero su un pannello); il margine cambia quando cambia la pagina.
    let (mut off_x, mut off_y) = page_offset(hor_res, ver_res, win_w, win_h);
    if (off_x, off_y) != (0, 0) {
        eprintln!(
            "[sdl2] pagina centrata con un margine di ({off_x},{off_y}) px — come fa il viewer web"
        );
    }
    eprintln!("finestra SDL2 aperta — click/drag sui widget interattivi, chiudi la finestra o premi Esc per uscire");

    // La finestra modale aperta, al più una (22-10-2026): vive quanto il
    // ciclo, e la pagina sotto resta dov'è.
    let mut finestra: Option<lvgl_render::FinestraViva> = None;
    let mut orologio = ritmo::Orologio::nuovo();
    'running: loop {
        let frame_start = Instant::now();

        // Prima gli eventi SDL2 (incluso il mouse, che alimenta l'indev
        // LVGL): task_handler() più sotto deve vedere lo stato del puntatore
        // più fresco possibile per questo frame, non quello di un frame fa.
        for event in event_pump.poll_iter() {
            match event {
                Event::Quit { .. }
                | Event::KeyDown {
                    keycode: Some(Keycode::Escape),
                    ..
                } => break 'running,
                Event::MouseButtonDown {
                    x,
                    y,
                    mouse_btn: MouseButton::Left,
                    ..
                } => {
                    if let Some((px, py)) = pointer_to_page(x, y, off_x, off_y, hor_res, ver_res) {
                        mouse_pressed = true;
                        lvgl_indev::set_pointer_state(px, py, mouse_pressed);
                    }
                }
                Event::MouseButtonUp {
                    x,
                    y,
                    mouse_btn: MouseButton::Left,
                    ..
                } => {
                    // Il rilascio si consegna SEMPRE, anche fuori dalla pagina:
                    // trascinando uno slider fuori dal bordo e rilasciando lì,
                    // ignorare il rilascio lascerebbe LVGL convinto che il dito
                    // sia ancora premuto — e lo slider seguirebbe il puntatore
                    // per il resto della sessione.
                    mouse_pressed = false;
                    let (px, py) =
                        pointer_to_page(x, y, off_x, off_y, hor_res, ver_res).unwrap_or((
                            (x - off_x).clamp(0, hor_res as i32 - 1),
                            (y - off_y).clamp(0, ver_res as i32 - 1),
                        ));
                    lvgl_indev::set_pointer_state(px, py, mouse_pressed);
                }
                Event::MouseMotion { x, y, .. } => {
                    if let Some((px, py)) = pointer_to_page(x, y, off_x, off_y, hor_res, ver_res) {
                        lvgl_indev::set_pointer_state(px, py, mouse_pressed);
                    }
                }
                _ => {}
            }
        }

        let t_tag = Instant::now();
        // L'età dei valori che questo giro mette a schermo. **Prima** di
        // `update_bindings`: gli oggetti con effetti la leggono lì, per il
        // grigio della fascia accesa.
        let eta = ritardo::al_fotogramma(client::now_unix_ms());
        let tags_now = {
            // Lock breve: solo per clonare lo stato corrente, mai tenuto
            // durante le chiamate FFI a LVGL più sotto.
            let tags = shared_tags
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            lvgl_render::update_bindings(&mut live_bindings, &tags, &lang_table, &shared_lang);
            // I collegamenti della finestra aperta: si aggiornano mentre c'è
            // e muoiono con lei. Senza questa riga una finestra mostrerebbe i
            // valori del momento in cui è stata aperta, e basta.
            if let Some(f) = finestra.as_mut() {
                lvgl_render::update_bindings(&mut f.live, &tags, &lang_table, &shared_lang);
            }
            mostra_rifiuto(&shared_session, &avviso);
            mostra_non_eseguito();
            tags
        };
        fascia_ritardo.sincronizza(
            eta,
            &shared_lang,
            finestra.as_ref().map(|f| f.area()),
            overlay_avviso.credenziali(),
        );
        tempi::registra("tag", t_tag.elapsed());

        // Qui LVGL processa l'indev (click/drag) e può invocare sincronamente
        // le callback registrate in lvgl_render.rs, che accodano su tag_tx/
        // nav_tx — niente I/O di rete dentro quelle callback, solo dopo, qui
        // sotto.
        tempi::misura("lvgl", lvgl::task_handler);
        lvgl::tick_inc(orologio.passo());

        // L'avviso di aggiornamento, se c'è qualcosa da dire. Costa un lock e
        // un confronto di interi per frame: ridisegna solo quando lo stato
        // cambia davvero (vedi `Overlay::sincronizza`).
        overlay_avviso.sincronizza(
            &avviso,
            &shared_lang
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            &base_url,
            &shared_session,
            hor_res,
            ver_res,
        );
        overlay_pannello.sincronizza(
            &shared_lang
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        );

        // Scrittura tag generate da click/drag in questo frame: girate a un
        // task async sul runtime tokio del processo (già vivo per il task WS
        // in background) invece che bloccare il loop di rendering su una PUT
        // HTTP. `try_recv` drena tutto ciò che è pronto senza aspettare.
        while let Ok(cmd) = tag_rx.try_recv() {
            let base_url = base_url.clone();
            let token = shared_session
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .token
                .clone();
            // Q55: non più `rt_handle.spawn` — thread di rete dedicato, vedi `net_worker`.
            net_worker::invia(net_worker::Comando::PutTag {
                base_url,
                tag: cmd.tag,
                value: cmd.value,
                token,
            });
        }

        // ACK allarme dal pulsante di un alarm_viewer: stesso pattern di
        // tag_rx, girato a un task async invece di bloccare il loop.
        while let Ok(alarm_id) = ack_rx.try_recv() {
            let base_url = base_url.clone();
            let token = shared_session
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .token
                .clone();
            net_worker::invia(net_worker::Comando::AckAlarm {
                base_url,
                alarm_id,
                token,
            });
        }

        // Navigazione: al più una per frame (un click è un evento discreto,
        // non un flusso continuo come il drag) — se ce ne fosse più di una in
        // coda, le successive si processano ai frame dopo, senza problemi di
        // correttezza. A differenza della scrittura tag, qui si blocca
        // davvero il loop di rendering per la durata della fetch: accettabile
        // per un runtime locale (tipicamente pochi millisecondi), non lo
        // sarebbe per una pagina servita da lontano.
        let richiesta = nav_rx.try_recv().ok();
        // Accedi ed Esci dai bottoni del progetto (29-10-2026), come sul web.
        match richiesta.as_ref() {
            Some(lvgl_render::Navigazione::Accedi) => {
                aggiornamento::chiedi_accesso(&avviso, aggiornamento::AzioneRichiesta::Accesso)
            }
            Some(lvgl_render::Navigazione::Esci) => {
                shared_session
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clear();
                session::chiedi_ridisegno();
            }
            Some(lvgl_render::Navigazione::ControlPanel) => control_panel::open(false),
            _ => {}
        }
        // Le tre richieste di finestra si servono qui e non toccano la pagina
        // sotto: resta viva, coi suoi widget e i suoi collegamenti, e ricompare
        // da sé quando la finestra si chiude.
        if let Some(
            a @ (lvgl_render::Navigazione::ApriFinestra { .. }
            | lvgl_render::Navigazione::ApriFaceplate { .. }
            | lvgl_render::Navigazione::ChiudiFinestra),
        ) = richiesta.as_ref()
        {
            let tags_ora = shared_tags
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            finestra = servi_finestra(
                a,
                finestra.take(),
                &base_url,
                &rt_handle,
                &tags_ora,
                &tag_tx,
                &nav_tx,
                &shared_alarms,
                &ack_tx,
                &lang_table,
                &shared_lang,
                &shared_session,
            );
        }
        if let Some(lvgl_render::Navigazione::Pagina(target_page)) = richiesta {
            match rt_handle.block_on(client::resolve_page_by_id(&base_url, &target_page)) {
                Ok(new_page) => match lvgl_render::render_page_objects(
                    &new_page,
                    &tags_now,
                    &tag_tx,
                    &nav_tx,
                    &base_url,
                    &rt_handle,
                    &shared_alarms,
                    &ack_tx,
                    &lang_table,
                    &shared_lang,
                    &shared_session,
                ) {
                    Ok((summary, new_styles, new_live)) => {
                        eprintln!(
                            "navigato a '{}': {} oggetti creati, {} non supportati, {} fuori pagina, {} nascosti per ruolo",
                            target_page,
                            summary.rendered.len(),
                            summary.skipped_unsupported.len(),
                            summary.skipped_off_page.len(),
                            summary.skipped_role.len()
                        );
                        // Sostituzione, non fusione: gli Style/LiveBinding
                        // vecchi puntano a widget appena distrutti da
                        // render_page_objects (lv_obj_clean). Droppare gli
                        // Style dopo è sicuro (nessun Drop personalizzato che
                        // tocchi LVGL — verificato nel crate prima di
                        // affidarcisi), ma i contesti Box::leak delle
                        // callback dei widget vecchi restano orfani per
                        // sempre: limite noto, accettabile per una sessione
                        // di test — vedi Q14.
                        styles = new_styles;
                        live_bindings = new_live;
                        current_page = (new_page.id.clone(), new_page.name.clone());
                    }
                    Err(e) => eprintln!("[nav] rendering di '{target_page}' fallito: {e}"),
                },
                Err(e) => eprintln!("[nav] impossibile caricare pagina '{target_page}': {e}"),
            }
        }

        // Ricarica: il progetto o la sessione sono cambiati (Q20).
        if let Some((nuovi_stili, nuovi_live)) = ricarica_se_chiesto(
            &reload_flag,
            &current_page,
            &tags_now,
            &tag_tx,
            &nav_tx,
            &base_url,
            &rt_handle,
            &shared_alarms,
            &ack_tx,
            &mut lang_table,
            &shared_lang,
            &shared_session,
        ) {
            styles = nuovi_stili;
            live_bindings = nuovi_live;
        }

        // La pagina nuova può avere un'altra misura: il display l'ha già
        // seguita (`render_page_objects`), qui la seguono buffer e margine.
        let ora = lvgl_display::dims();
        if ora != (hor_res, ver_res) && ora.0 > 0 && ora.1 > 0 {
            (hor_res, ver_res) = ora;
            frame_buf = vec![0u8; (hor_res * ver_res * 3) as usize];
            pitch = (hor_res * 3) as usize;
            (off_x, off_y) = page_offset(hor_res, ver_res, win_w, win_h);
            eprintln!("[sdl2] pagina {hor_res}x{ver_res} nella finestra {win_w}x{win_h}, margine ({off_x},{off_y})");
        }

        // La copia sul display: lo schermo intero a ogni giro, anche fermo —
        // è la prima ipotesi del piano «dove se ne va il tempo».
        let t_display = Instant::now();
        if lvgl_display::copy_frame_rgb888(&mut frame_buf) {
            let mut window_surface = window
                .surface(&event_pump)
                .map_err(|e| anyhow::anyhow!("window.surface: {e}"))?;
            let src_surface = Surface::from_data(
                &mut frame_buf,
                hor_res,
                ver_res,
                pitch as u32,
                PixelFormatEnum::RGB24,
            )
            .map_err(|e| anyhow::anyhow!("Surface::from_data: {e}"))?;
            // Ritaglio esplicito all'intersezione fra il frame LVGL e la
            // superficie reale della finestra. `blit(None, .., None)` si
            // affiderebbe al clipping di SDL, che protegge la memoria ma non
            // impedisce a `SDL_UpdateWindowSurface` di chiedere a X un
            // `ShmPutImage` più largo del drawable — che è come muore su
            // XWayland qui.
            let (dst_w, dst_h) = (window_surface.width(), window_surface.height());
            let src_rect = sdl2::rect::Rect::new(0, 0, hor_res.min(dst_w), ver_res.min(dst_h));
            // Centrata, non in alto a sinistra: è ciò che fa il viewer web, che
            // mette la pagina in un contenitore `align/justify: center`. Una
            // pagina 1280x800 su un pannello 1920x1080 appariva centrata nel
            // browser e schiacciata nell'angolo sul dispositivo — la stessa
            // pagina, due posti diversi.
            let (off_x, off_y) = page_offset(hor_res, ver_res, dst_w, dst_h);
            // Q37 — la cornice attorno al foglio è DELIBERATA: il neutro scuro
            // che il viewer web usa per le bande del letterbox (#0f172a,
            // `--brand-bg`). Prima nessuno la riempiva né azzerava: il suo
            // contenuto era la memoria della finestra, «quel che capita».
            // Si paga il fill solo quando la cornice esiste — sul pannello
            // tipico (pagina = schermo) non si entra mai in questo ramo.
            if off_x > 0 || off_y > 0 || dst_w > hor_res || dst_h > ver_res {
                window_surface
                    .fill_rect(None, sdl2::pixels::Color::RGB(0x0f, 0x17, 0x2a))
                    .map_err(|e| anyhow::anyhow!("fill_rect cornice: {e}"))?;
            }
            let dst_rect = sdl2::rect::Rect::new(off_x, off_y, src_rect.width(), src_rect.height());
            src_surface
                .blit(src_rect, &mut window_surface, dst_rect)
                .map_err(|e| anyhow::anyhow!("blit: {e}"))?;
            window_surface
                .update_window()
                .map_err(|e| anyhow::anyhow!("update_window: {e}"))?;
        }

        tempi::registra("display", t_display.elapsed());
        let elapsed = frame_start.elapsed();
        tempi::registra("giro", elapsed);
        let target = ritmo::periodo();
        if elapsed < target {
            std::thread::sleep(target - elapsed);
        }
    }
    // `styles`/`live_bindings` vivono fino a qui (fine del loop, fine del
    // processo in pratica) — LVGL tiene puntatori ai loro contenuti, non
    // copie, per tutta la durata della finestra.
    drop(styles);
    drop(live_bindings);
    // Chiude il cerchio sulla strozzatura del log: senza questo riepilogo,
    // "quell'avviso non c'è" e "quell'avviso è uscito 9.000 volte" si
    // somigliano troppo (Q24).
    lvgl_log::print_summary();
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Il caso vero: pagina 1280x800 della demo su un pannello 1920x1080.
    /// Prima finiva nell'angolo, mentre il browser la centrava.
    #[test]
    fn la_pagina_si_centra_nella_finestra() {
        assert_eq!(super::page_offset(1280, 800, 1920, 1080), (320, 140));
    }

    #[test]
    fn combaciando_non_ce_margine() {
        assert_eq!(super::page_offset(1920, 1080, 1920, 1080), (0, 0));
    }

    /// Una pagina più grande della finestra parte dall'angolo: un margine
    /// negativo taglierebbe anche il lato opposto, nascondendo il doppio.
    #[test]
    fn una_pagina_piu_grande_dello_schermo_resta_nellangolo() {
        assert_eq!(super::page_offset(2560, 1440, 1920, 1080), (0, 0));
    }

    #[test]
    fn il_tocco_viene_traslato_nello_spazio_pagina() {
        // Il centro dello schermo è il centro della pagina.
        assert_eq!(
            super::pointer_to_page(960, 540, 320, 140, 1280, 800),
            Some((640, 400))
        );
        // L'angolo in alto a sinistra della pagina disegnata.
        assert_eq!(
            super::pointer_to_page(320, 140, 320, 140, 1280, 800),
            Some((0, 0))
        );
    }

    /// I margini attorno alla pagina non contengono niente da toccare.
    /// Consegnarli comunque produceva 314 avvisi per sessione sul WP630.
    #[test]
    fn i_tocchi_fuori_dalla_pagina_si_scartano() {
        for (x, y, dove) in [
            (10, 540, "margine sinistro"),
            (1900, 540, "margine destro"),
            (960, 10, "margine alto"),
            (960, 1070, "margine basso"),
        ] {
            assert_eq!(
                super::pointer_to_page(x, y, 320, 140, 1280, 800),
                None,
                "{dove}"
            );
        }
    }

    /// Il bordo destro/inferiore è esclusivo: l'ultimo pixel valido è
    /// `page_w - 1`, e accettare `page_w` rimetterebbe l'avviso che si voleva
    /// togliere.
    #[test]
    fn il_bordo_e_esclusivo() {
        assert_eq!(
            super::pointer_to_page(320 + 1279, 140 + 799, 320, 140, 1280, 800),
            Some((1279, 799))
        );
        assert_eq!(
            super::pointer_to_page(320 + 1280, 140 + 799, 320, 140, 1280, 800),
            None
        );
    }

    use super::{drm_backend_blocker, resolve_touch_device};

    /// Il caso normale su un Pixsys sano: entrambi i symlink esistono e va
    /// scelto quello calibrato da tslib, non il pannello grezzo.
    #[test]
    fn auto_preferisce_il_device_calibrato() {
        let ci_sono_entrambi = |p: &str| p == "/dev/input/ts_uinput" || p == "/dev/input/ts";
        assert_eq!(
            resolve_touch_device("auto", ci_sono_entrambi).as_deref(),
            Some("/dev/input/ts_uinput")
        );
    }

    /// Dispositivo senza ts-uinput.service attivo: meglio un touch con
    /// coordinate grezze che nessun touch, ma l'utente va avvisato (lo fa la
    /// funzione su stderr).
    #[test]
    fn auto_ripiega_sul_grezzo_quando_manca_il_filtrato() {
        assert_eq!(
            resolve_touch_device("auto", |p| p == "/dev/input/ts").as_deref(),
            Some("/dev/input/ts")
        );
    }

    #[test]
    fn auto_senza_nessun_symlink_non_apre_niente() {
        assert_eq!(resolve_touch_device("auto", |_| false), None);
    }

    /// Un percorso esplicito non viene messo in discussione: chi lo passa sa
    /// cosa sta facendo, e potrebbe puntare a un device che non esiste ancora.
    #[test]
    fn un_percorso_esplicito_vince_e_non_viene_sondato() {
        assert_eq!(
            resolve_touch_device("/dev/input/event7", |_| false).as_deref(),
            Some("/dev/input/event7")
        );
    }

    // `off` e la stringa vuota disattivano il touch. La stringa vuota era il
    // vecchio default: chi la passa ancora da uno script non deve trovarsi
    // un comportamento diverso da prima.
    // ── Diagnosi del backend DRM (Q19) ──────────────────────────────────

    fn amb<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    /// Il caso del WP630: compositore acceso. Il messaggio deve parlare del DRM
    /// master, non dei permessi — è lì che si perde tempo altrimenti.
    #[test]
    fn un_compositore_wayland_blocca_il_drm() {
        let m = drm_backend_blocker("/dev/dri/card0", amb(&[("WAYLAND_DISPLAY", "wayland-1")]))
            .expect("dovrebbe segnalare un ostacolo");
        assert!(
            m.contains("DRM master"),
            "il messaggio deve dire di chi è il master: {m}"
        );
        assert!(m.contains("wayland-1"), "e quale compositore: {m}");
    }

    #[test]
    fn anche_un_server_x_blocca_il_drm() {
        let m = drm_backend_blocker("/dev/dri/card0", amb(&[("DISPLAY", ":0")])).unwrap();
        assert!(m.contains("server X") && m.contains(":0"), "{m}");
    }

    /// Una variabile presente ma vuota non è un compositore acceso.
    #[test]
    fn variabili_vuote_non_contano_come_compositore() {
        let r = drm_backend_blocker(
            "/dev/dri/card-inesistente",
            amb(&[("WAYLAND_DISPLAY", ""), ("DISPLAY", "   ")]),
        );
        let m = r.expect("il device non esiste, quindi un ostacolo c'è");
        assert!(
            m.contains("non esiste"),
            "l'ostacolo dev'essere il device, non il compositore: {m}"
        );
    }

    #[test]
    fn un_device_mancante_viene_detto_chiaramente() {
        let m = drm_backend_blocker("/dev/dri/card-inesistente", amb(&[])).unwrap();
        assert!(
            m.contains("/dev/dri/card-inesistente") && m.contains("non esiste"),
            "{m}"
        );
    }

    #[test]
    fn off_e_stringa_vuota_disattivano_il_touch() {
        assert_eq!(resolve_touch_device("off", |_| true), None);
        assert_eq!(resolve_touch_device("", |_| true), None);
    }
}

#[cfg(test)]
mod prove_sessione {
    /// Quando il pannello butta la sessione, e quando no (22-10-2026, piano
    /// `docs/archive/2026-10-22-sessione-che-non-sopravvive-al-deploy.md`).
    ///
    /// Il caso che vale il test non è il primo ma il terzo: un errore di rete
    /// **non** deve scollegare il pannello. Senza questa riga, un cavo che fa i
    /// capricci durante un deploy butterebbe fuori l'operatore — e sarebbe un
    /// difetto peggiore di quello che stiamo chiudendo.
    #[test]
    fn solo_un_nome_vuoto_butta_la_sessione() {
        assert!(
            super::da_buttare(&Ok(String::new())),
            "nome vuoto = il runtime non riconosce piu' il token: si riparte anonimi"
        );
        assert!(
            !super::da_buttare(&Ok("admin".into())),
            "nome pieno: la sessione vale, non si tocca"
        );
        assert!(
            !super::da_buttare(&Err(anyhow::anyhow!("connection refused"))),
            "rete giu' NON vuol dire «non sei piu' tu»"
        );
    }
}

#[cfg(test)]
mod prove_base_url {
    use super::ripieghi_di;

    #[test]
    fn la_porta_vecchia_propone_quella_nuova_e_viceversa() {
        assert!(ripieghi_di("http://127.0.0.1:8443").contains(&"http://127.0.0.1:7443".to_string()));
        assert!(
            ripieghi_di("https://127.0.0.1:7443").contains(&"https://127.0.0.1:8443".to_string())
        );
    }

    /// Il ripiego che ripara un pannello su cui qualcuno ha acceso il TLS dalla
    /// card dell'IDE: il quadlet dice ancora `http://`, il runtime risponde solo
    /// in HTTPS, e lo schermo resterebbe nero finché un operatore non conferma
    /// l'aggiornamento dei quadlet. È il **primo** da provare.
    #[test]
    fn lo_schema_si_prova_per_primo() {
        assert_eq!(
            ripieghi_di("http://127.0.0.1:7443")[0],
            "https://127.0.0.1:7443"
        );
        assert_eq!(
            ripieghi_di("https://127.0.0.1:7443")[0],
            "http://127.0.0.1:7443"
        );
    }

    #[test]
    fn una_porta_scelta_da_chi_installa_non_si_tocca() {
        // Chi ha messo una porta sua sa quello che fa: la porta non si sposta.
        // Lo schema sì — è una sonda, e non riconfigura niente.
        assert_eq!(
            ripieghi_di("http://127.0.0.1:9443"),
            vec!["https://127.0.0.1:9443"]
        );
        assert_eq!(
            ripieghi_di("http://pannello.local"),
            vec!["https://pannello.local"]
        );
        assert!(ripieghi_di("non-un-url").is_empty());
        assert!(
            ripieghi_di("ftp://127.0.0.1:7443").is_empty(),
            "schema che non conosciamo"
        );
    }

    #[test]
    fn l_host_resta_quello_e_le_combinazioni_sono_tre() {
        assert_eq!(
            ripieghi_di("https://pannello.local:8443"),
            vec![
                "http://pannello.local:8443",
                "https://pannello.local:7443",
                "http://pannello.local:7443",
            ],
        );
    }
}
