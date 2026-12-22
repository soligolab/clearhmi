//! L'avviso di aggiornamento **disegnato** sul pannello: il gemello LVGL di
//! `AvvisoAggiornamento.tsx`.
//!
//! Qui c'è solo il disegno. *Quando* mostrare qualcosa, cosa ricordare e come
//! si parla col runtime stanno in [`crate::aggiornamento`], che è testabile
//! senza uno schermo — e in questo crate uno schermo nei test non c'è.
//!
//! # Perché sul layer superiore
//!
//! Nel viewer ci sono due modi di sovrapporre qualcosa alla pagina, e non
//! sono equivalenti:
//!
//! - `lv_msgbox_create(NULL)` sta sul layer superiore e **sopravvive al
//!   cambio pagina**, ma è una finestra con una `lv_btnmatrix`: testo e
//!   pulsanti li decide lei;
//! - l'overlay di login (`render_auth_widget`) è figlio dello *screen*, ha
//!   libertà di layout, ma la navigazione ricostruisce lo screen e va
//!   **ridisegnato a ogni pagina**.
//!
//! Qui servono tre pulsanti, un testo scorrevole e la sopravvivenza alla
//! navigazione: quindi un overlay costruito a mano come quello di login, ma
//! agganciato al layer superiore (`lv_disp_get_layer_top`). Chi naviga se lo
//! ritrova davanti, che è il punto — un avviso che sparisce cambiando pagina
//! non è un avviso.
//!
//! # Le due trappole già pagate
//!
//! 1. **La mappa dei pulsanti di una `lv_btnmatrix` deve essere `static`**
//!    (vedi `BOTTONI_CONFERMA` in `lvgl_render.rs`): LVGL ne conserva il
//!    puntatore. Qui il problema non si pone perché i pulsanti sono
//!    `lv_btn` separati, ognuno con la sua etichetta — che è anche il motivo
//!    per cui si possono scrivere in cinque lingue senza toccare una mappa.
//! 2. **LVGL tiene i puntatori, non copie.** I contesti delle callback vivono
//!    in `contesti`, e si liberano **dopo** `lv_obj_del` della radice, mai
//!    prima: l'ordine è la sicurezza.

use std::ffi::c_void;
use std::time::Instant;

use lvgl::style::Style;
use lvgl::Color;

use crate::aggiornamento::{self, Avviso, SharedAvviso};
use crate::client::EsitoAggiornamento;
use crate::lvgl_render::text_cstring;
use crate::session::SharedSession;
use hmi_core::testi_sistema::{testo, testo_con, Testo};

/// Cosa fa un pulsante. Nessuna di queste azioni tocca LVGL o la rete in
/// modo bloccante: scrivono uno stato condiviso e, per l'avvio, accodano al
/// thread di rete — il minimo che si possa fare dentro una callback FFI
/// sincrona.
enum Azione {
    Aggiorna,
    PiuTardi,
    /// La configurazione del servizio (02-10-2026).
    AggiornaQuadlet,
    PiuTardiQuadlet,
    /// «Più tardi» on the question after an update: closes the window only.
    PiuTardiConferma,
    /// Dopo un aggiornamento (03-10-2026): la risposta che va al runtime
    /// (`pulisci`, `dopo_riavvio`, `piu_tardi`, `ritorna`)…
    Conferma(&'static str),
    /// …e il passo intermedio del ritorno, avanti e indietro.
    ChiediRitorno(bool),
    Ignora(String),
    ChiudiEsito(i64),
    /// Chiude il pannellino di accesso senza fare niente.
    AnnullaAccesso,
}

struct CtxAvviso {
    stato: SharedAvviso,
    base_url: String,
    sessione: SharedSession,
    azione: Azione,
}

unsafe extern "C" fn sws_avviso_cb(e: *mut lvgl_sys::lv_event_t) {
    let user_data = unsafe { lvgl_sys::lv_event_get_user_data(e) };
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { &*(user_data as *const CtxAvviso) };
    // Il token di adesso, se c'è. **Vedere l'avviso non richiede di essere
    // entrati; applicarlo sì** (decisione del maintainer, 20-10-2026): chi
    // preme senza sessione finisce nel pannellino di accesso, e il gesto
    // riparte da solo appena il token arriva.
    let token = || {
        ctx.sessione
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .token
            .clone()
            .filter(|t| !t.is_empty())
    };
    match &ctx.azione {
        Azione::Aggiorna => match token() {
            Some(t) => aggiornamento::avvia(&ctx.stato, &ctx.base_url, Some(t)),
            None => {
                aggiornamento::chiedi_accesso(&ctx.stato, aggiornamento::AzioneRichiesta::Aggiorna)
            }
        },
        Azione::PiuTardi => aggiornamento::rimanda(&ctx.stato),
        Azione::AggiornaQuadlet => match token() {
            Some(t) => aggiornamento::aggiorna_quadlet(&ctx.stato, &ctx.base_url, Some(t)),
            None => {
                aggiornamento::chiedi_accesso(&ctx.stato, aggiornamento::AzioneRichiesta::Quadlet)
            }
        },
        Azione::PiuTardiQuadlet => aggiornamento::rimanda_quadlet(&ctx.stato),
        Azione::PiuTardiConferma => aggiornamento::rimanda_conferma(&ctx.stato),
        Azione::Conferma(scelta) => match token() {
            Some(t) => aggiornamento::rispondi_conferma(&ctx.stato, &ctx.base_url, Some(t), scelta),
            None => aggiornamento::chiedi_accesso(
                &ctx.stato,
                aggiornamento::AzioneRichiesta::Conferma((*scelta).to_string()),
            ),
        },
        Azione::AnnullaAccesso => aggiornamento::annulla_accesso(&ctx.stato),
        Azione::ChiediRitorno(si) => aggiornamento::chiedi_ritorno(&ctx.stato, *si),
        Azione::Ignora(v) => aggiornamento::ignora(&ctx.stato, v),
        Azione::ChiudiEsito(id) => aggiornamento::chiudi_esito(&ctx.stato, *id),
    }
    // Il ridisegno lo fa il loop al giro dopo, vedendo la generazione
    // cambiata: distruggere qui l'oggetto che ha appena generato l'evento
    // vorrebbe dire cancellarlo da dentro la sua stessa callback.
}

// La raccolta delle credenziali usa la schermata a due campi di `lvgl_render`
// (`apri_credenziali`) invece di costruirne una qui: è già sul layer superiore
// — quindi niente problemi di z-order — ha già il giro dei font che va rifatto
// a ogni creazione, ed è **non bloccante**, cioè restituisce una cella che si
// guarda a ogni giro. Il login della pagina non si tocca: il suo callback fa
// un `block_on` che ha una ragione documentata.
//
// **Fino al 26-10-2026 erano due schermate in fila**, perché si riusava la
// tastiera generica a un campo solo: prima l'utente, poi — a conferma data —
// la password. Il maintainer l'ha trovata sbagliata, e aveva ragione: chi sta
// davanti a un pannello vuole vedere cosa gli si sta chiedendo, tutto insieme.

/// L'overlay, con quel che gli serve per non essere ricostruito a ogni frame.
#[derive(Default)]
pub struct Overlay {
    radice: Option<*mut lvgl_sys::lv_obj_t>,
    /// La radice è la card «Accesso in corso»: per la fascia vale come la
    /// schermata delle credenziali.
    radice_di_accesso: bool,
    /// La raccolta delle credenziali, quando è in corso.
    accesso: Option<crate::lvgl_render::Credenziali>,
    /// La generazione di [`crate::aggiornamento::StatoAvviso`] già disegnata.
    disegnata: Option<u64>,
    /// Vivi quanto la radice: LVGL ne tiene i puntatori. Il `Box` è voluto
    /// (clippy `vec_box` qui sbaglia): senza, il vettore che cresce sposterebbe
    /// gli elementi e LVGL resterebbe con puntatori a memoria vecchia.
    #[allow(clippy::vec_box)]
    contesti: Vec<Box<CtxAvviso>>,
    #[allow(clippy::vec_box)]
    stili: Vec<Box<Style>>,
}

impl Overlay {
    pub fn new() -> Overlay {
        Overlay::default()
    }

    /// L'accesso a schermo: la raccolta delle credenziali, o la card che
    /// aspetta la risposta. La fascia «Dati in ritardo» gli passa sotto
    /// (`lvgl_ritardo`), come sul web passa sotto il login (9550 contro 9600):
    /// i campi in alto non vanno coperti. Sopra la card «Versione nuova» invece
    /// ci sta, come sul web (9550 contro 9000).
    pub fn credenziali(&self) -> Option<*mut lvgl_sys::lv_obj_t> {
        self.accesso
            .as_ref()
            .and_then(|c| c.radice())
            .or(self.radice.filter(|_| self.radice_di_accesso))
    }

    /// Da chiamare a ogni giro del loop di rendering, dopo `task_handler()`.
    /// Non fa niente finché lo stato non cambia — un `lock` e un confronto di
    /// interi per frame.
    pub fn sincronizza(
        &mut self,
        stato: &SharedAvviso,
        lingua: &str,
        base_url: &str,
        sessione: &SharedSession,
        hor_res: u32,
        ver_res: u32,
    ) {
        // `avvio_chiesto` qui vale «Aggiorna ora non si può premere»: anche
        // con un aggiornamento già in corso secondo il runtime (09-11-2026).
        let (generazione, avviso, avvio_chiesto, in_avvio) = {
            let mut g = stato.lock().unwrap_or_else(|e| e.into_inner());
            // Le attese del login (09-11-2026, come il web): a 10 s la card
            // dice che il pannello è lento, a 60 s si rinuncia. Prima del
            // confronto di generazione, perché è lui a cambiarla.
            g.avanza_attesa(Instant::now(), testo(Testo::AccessoSenzaRisposta, lingua));
            (
                g.generazione,
                g.avviso(),
                g.aggiornamento_spento(),
                g.avvio_in_volo,
            )
        };
        // **Prima del confronto di generazione**: la tastiera va guardata a
        // ogni giro, e la generazione non cambia mentre si digita.
        self.avanza_accesso(&avviso, stato, lingua, base_url, sessione);
        if self.disegnata == Some(generazione) {
            return;
        }
        self.disegnata = Some(generazione);
        self.distruggi();
        if avviso == Avviso::Niente {
            return;
        }
        // **Mentre si digitano le credenziali la card non si disegna.**
        //
        // Quello che aveva da dire — perché ti si chiede di entrare, l'errore
        // dell'ultimo tentativo, il pulsante per rinunciare — sta dentro la
        // schermata di accesso, che è a schermo intero. Disegnarla comunque la
        // metteva **sopra i due campi**: misurato il 26-10-2026 su
        // un'istantanea a 1280×800, la card andava da y=72 a y=218 e i campi
        // stavano a 75-110 e 190-226.
        //
        // Con `in_corso: true` invece la card serve ancora: la schermata si è
        // chiusa e quella riga è l'unica cosa che dice che si sta aspettando.
        if matches!(
            avviso,
            Avviso::Accesso {
                in_corso: false,
                ..
            }
        ) {
            return;
        }
        if let Err(e) = self.costruisci(
            &avviso,
            (avvio_chiesto, in_avvio),
            stato,
            lingua,
            base_url,
            sessione,
            hor_res,
            ver_res,
        ) {
            eprintln!("[aggiornamento] avviso non disegnato: {e}");
            self.distruggi();
        }
    }

    /// Un giro della raccolta credenziali. Costa un `borrow` per frame.
    fn avanza_accesso(
        &mut self,
        avviso: &Avviso,
        stato: &SharedAvviso,
        lingua: &str,
        base_url: &str,
        sessione: &SharedSession,
    ) {
        let in_accesso = matches!(
            avviso,
            Avviso::Accesso {
                in_corso: false,
                ..
            }
        );
        if !in_accesso {
            // Annullato, riuscito, o un avviso diverso: la tastiera non serve
            // più, e **va chiusa qui**.
            //
            // Fino al 23-10-2026 qui c'era solo `self.accesso = None`, con il
            // commento «se è ancora aperta la chiude il suo stesso Annulla».
            // Non succede: quel tasto lo preme solo chi lo vede, e a cambiare
            // idea è spesso il programma — l'«Annulla» della card, un errore
            // di rete. La tastiera restava sullo schermo, a schermo intero e
            // cliccabile, e si mangiava ogni tocco. Sul WP630 il pannello
            // risultava bloccato.
            if let Some(schermata) = self.accesso.take() {
                schermata.chiudi();
            }
            return;
        }
        match self.accesso.take() {
            // Appena chiesto: si apre la schermata, col nome già scritto se lo
            // si sa. Il lock sulla sessione si prende e si molla subito: resta
            // una `String`, perché `apri_credenziali` tocca LVGL e tenere un
            // lock attraverso quella chiamata non serve a niente.
            None => {
                let ultimo = sessione
                    .lock()
                    .ok()
                    .and_then(|s| s.ultimo_utente().map(str::to_owned))
                    .unwrap_or_default();
                // I testi che prima stavano sulla card: adesso vivono qui,
                // perché la card durante l'accesso non si disegna più.
                let (motivo, errore) = match avviso {
                    Avviso::Accesso { motivo, errore, .. } => (
                        motivo.as_str(),
                        errore.as_deref().map(|e| error_text(e, lingua)),
                    ),
                    _ => ("", None),
                };
                let titolo = format!("🔑 {}", testo(titolo_accesso(motivo), lingua,));
                // The new password right after the access (CRA D17): the same
                // screen, two hidden fields, «Later» instead of «Cancel».
                let change = motivo == crate::aggiornamento::PASSWORD_CHANGE;
                let t = |a: Testo, b: Testo| testo(if change { a } else { b }, lingua);
                self.accesso =
                    crate::lvgl_render::apri_credenziali(crate::lvgl_render::TestiAccesso {
                        titolo: &titolo,
                        errore: errore.as_deref(),
                        utente: if change { "" } else { &ultimo },
                        annulla: t(Testo::PasswordLater, Testo::ConfAnnulla),
                        accedi: t(Testo::PasswordChange, Testo::ConfAccedi),
                        utente_etichetta: t(Testo::PasswordNew, Testo::ConfUtente),
                        password_etichetta: t(Testo::PasswordRepeat, Testo::ConfPassword),
                        two_passwords: change,
                    });
                if self.accesso.is_none() {
                    aggiornamento::accesso_fallito(stato, "tastiera non disponibile".into());
                }
            }
            Some(schermata) => {
                let letto = schermata.esito.borrow().clone();
                let change = aggiornamento::password_change(stato);
                match (letto, change) {
                    (None, _) => self.accesso = Some(schermata),
                    // «Later»: the server lifts the change for this session.
                    (Some(None), Some(change)) => {
                        let tentativo = aggiornamento::accesso_in_corso(stato, Instant::now());
                        crate::net_worker::invia(
                            crate::net_worker::Comando::PostponePasswordChange {
                                base_url: base_url.to_string(),
                                token: change.token,
                                sessione: sessione.clone(),
                                avviso: stato.clone(),
                                tentativo,
                            },
                        );
                    }
                    (Some(Some((new, repeated))), Some(change)) => {
                        match new_password_problem(&new, &repeated) {
                            Some(problem) => {
                                aggiornamento::accesso_fallito(
                                    stato,
                                    testo(problem, lingua).to_string(),
                                );
                            }
                            None => {
                                let tentativo =
                                    aggiornamento::accesso_in_corso(stato, Instant::now());
                                crate::net_worker::invia(
                                    crate::net_worker::Comando::ChangePassword {
                                        base_url: base_url.to_string(),
                                        change,
                                        new_password: new,
                                        sessione: sessione.clone(),
                                        avviso: stato.clone(),
                                        tentativo,
                                    },
                                );
                            }
                        }
                    }
                    (Some(None), None) => aggiornamento::annulla_accesso(stato),
                    (Some(Some((utente, password))), None) => {
                        let adesso = Instant::now();
                        let tentativo = aggiornamento::accesso_in_corso(stato, adesso);
                        crate::net_worker::invia(crate::net_worker::Comando::Accedi {
                            base_url: base_url.to_string(),
                            utente,
                            password,
                            sessione: sessione.clone(),
                            avviso: stato.clone(),
                            tentativo,
                            scadenza: adesso + aggiornamento::ACCESSO_MASSIMO,
                        });
                    }
                }
            }
        }
    }

    fn distruggi(&mut self) {
        if let Some(r) = self.radice.take() {
            unsafe { lvgl_sys::lv_obj_del(r) };
        }
        self.radice_di_accesso = false;
        // **Dopo** la distruzione degli oggetti, mai prima.
        self.contesti.clear();
        self.stili.clear();
    }

    #[allow(clippy::too_many_arguments)]
    fn costruisci(
        &mut self,
        avviso: &Avviso,
        (avvio_chiesto, in_avvio): (bool, bool),
        stato: &SharedAvviso,
        lingua: &str,
        base_url: &str,
        sessione: &SharedSession,
        hor_res: u32,
        ver_res: u32,
    ) -> anyhow::Result<()> {
        let top = unsafe { lvgl_sys::lv_disp_get_layer_top(core::ptr::null_mut()) };
        if top.is_null() {
            anyhow::bail!("il layer superiore non c'è");
        }
        let radice = unsafe { lvgl_sys::lv_obj_create(top) };
        if radice.is_null() {
            anyhow::bail!("lv_obj_create della radice ha restituito null");
        }
        self.radice = Some(radice);
        self.radice_di_accesso = matches!(avviso, Avviso::Accesso { .. });
        // Durante la raccolta delle credenziali questa radice copre tutto lo
        // schermo **sopra** la tastiera, e un oggetto LVGL nasce cliccabile:
        // si mangiava ogni tocco diretto ai tasti, che quindi non scrivevano
        // niente (WP630, 23-10-2026 — provato con `--tocca` su un tasto: il
        // campo restava vuoto). Qui lo sfondo smette di essere cliccabile e i
        // tocchi scendono alla tastiera; la card e i suoi pulsanti sono oggetti
        // a parte e restano cliccabili.
        //
        // Niente paura per gli altri avvisi: lì la radice resta cliccabile, ed
        // è quello che impedisce di toccare l'impianto sotto. Qui a fare da
        // schermo c'è la tastiera, che è anch'essa a schermo intero.
        if matches!(avviso, Avviso::Accesso { .. }) {
            unsafe {
                lvgl_sys::lv_obj_clear_flag(
                    radice,
                    lvgl_sys::LV_OBJ_FLAG_CLICKABLE as lvgl_sys::lv_obj_flag_t,
                )
            };
        }
        // **The outcome greys the whole screen** (maintainer, 26-11-2026).
        // Until then it was a strip one third high, with a veil: on the
        // PLX800 monitor the edge of the veil cut the page in two, and the
        // page looked moved down. Now a light grey veil covers the whole
        // screen, the plant stays visible below it, and the card is in the
        // middle, with the colour of the outcome.
        let esito = matches!(avviso, Avviso::Esito { .. });
        let altezza = ver_res as i16;
        unsafe {
            lvgl_sys::lv_obj_set_pos(radice, 0, 0);
            lvgl_sys::lv_obj_set_size(radice, hor_res as i16, altezza);
            lvgl_sys::lv_obj_set_style_bg_color(radice, colore(2, 6, 23), 0);
            // Non del tutto opaco: sotto si intravede la pagina, così è chiaro
            // che l'impianto sta ancora funzionando e questo è solo un avviso.
            //
            // Tranne durante l'accesso, dove sotto non c'è la pagina ma **la
            // tastiera**: un velo all'86 % la dimezzava, e i tasti finivano a
            // (24, 28, 41) su un fondo di (0, 8, 16) — un contrasto che su un
            // monitor si intravede e sul vetro di un pannello no. È questo il
            // motivo vero per cui il 23-10-2026 sembrava che la tastiera non
            // ci fosse: c'era, sotto una tenda. La tastiera ha un fondo suo a
            // schermo intero, quindi togliere il velo non scopre niente.
            let velo = if matches!(avviso, Avviso::Accesso { .. }) {
                0
            } else if esito {
                // Grey, not black: the plant below stays readable.
                lvgl_sys::lv_obj_set_style_bg_color(radice, colore(71, 85, 105), 0);
                150
            } else {
                220
            };
            lvgl_sys::lv_obj_set_style_bg_opa(radice, velo, 0);
            lvgl_sys::lv_obj_set_style_border_width(radice, 0, 0);
            lvgl_sys::lv_obj_set_style_radius(radice, 0, 0);
            pad(radice, 0);
            lvgl_sys::lv_obj_clear_flag(radice, lvgl_sys::LV_OBJ_FLAG_SCROLLABLE);
        }

        let card_w = (hor_res as i16 - 32).clamp(200, 560);
        // The outcome card keeps the size it had in the strip: one third of
        // the screen, title, versions and the button to close.
        let card_h = if esito {
            (altezza / 3 - 24).clamp(100, 340)
        } else {
            (altezza - 24).clamp(100, 340)
        };
        let rosso = matches!(
            avviso,
            Avviso::Esito { evento, .. } if evento.esito == EsitoAggiornamento::NonRiuscito
        );
        let card = unsafe { lvgl_sys::lv_obj_create(radice) };
        if card.is_null() {
            anyhow::bail!("lv_obj_create della finestra ha restituito null");
        }
        unsafe {
            lvgl_sys::lv_obj_set_size(card, card_w, card_h);
            // Durante la raccolta delle credenziali la tastiera occupa la metà
            // bassa dello schermo: una card centrata le finisce sopra la prima
            // fila di tasti (visto all'istantanea, 20-10-2026). Si sposta in
            // alto, nello spazio fra il campo di testo della tastiera e i tasti.
            if matches!(avviso, Avviso::Accesso { .. }) {
                lvgl_sys::lv_obj_align(
                    card,
                    lvgl_sys::LV_ALIGN_TOP_MID as lvgl_sys::lv_align_t,
                    0,
                    96,
                );
            } else {
                lvgl_sys::lv_obj_align(
                    card,
                    lvgl_sys::LV_ALIGN_CENTER as lvgl_sys::lv_align_t,
                    0,
                    0,
                );
            }
            lvgl_sys::lv_obj_set_style_bg_color(card, colore(30, 41, 59), 0);
            lvgl_sys::lv_obj_set_style_bg_opa(card, lvgl_sys::LV_OPA_COVER as u8, 0);
            lvgl_sys::lv_obj_set_style_radius(card, 8, 0);
            lvgl_sys::lv_obj_set_style_border_width(card, 1, 0);
            lvgl_sys::lv_obj_set_style_border_color(
                card,
                if rosso {
                    colore(239, 68, 68)
                } else if esito {
                    // The colour of a good outcome.
                    colore(34, 197, 94)
                } else {
                    colore(51, 65, 85)
                },
                0,
            );
            if esito {
                lvgl_sys::lv_obj_set_style_border_width(card, 3, 0);
            }
            pad(card, 12);
            lvgl_sys::lv_obj_clear_flag(card, lvgl_sys::LV_OBJ_FLAG_SCROLLABLE);
        }
        let interna = card_w - 24;

        let Contenuto {
            titolo,
            sotto,
            compatibilita,
            corpo,
            pulsanti,
        } = self.contenuto(avviso, lingua, avvio_chiesto, in_avvio);

        etichetta(
            card,
            &titolo,
            0,
            0,
            interna,
            16,
            if rosso {
                colore(252, 165, 165)
            } else {
                colore(226, 232, 240)
            },
        )?;
        etichetta(card, &sotto, 0, 24, interna, 12, colore(148, 163, 184))?;

        // Il corpo scorre: le Novità di più versioni non stanno su un pannello
        // da 272 pixel, e tagliarle in silenzio sarebbe peggio che non averle.
        //
        // L'area si crea sempre alta il massimo e **poi** si rimpicciolisce a
        // quel che serve davvero: LVGL sa dire quanto è alta un'etichetta a
        // capo solo dopo averla disposta (`lv_obj_update_layout`), quindi
        // l'altezza giusta si può solo misurare, non prevedere. Senza questo,
        // «Aggiornamento non riuscito» — tre righe in tutto — apriva una
        // finestra alta 340 pixel con due terzi di vuoto.
        let alto_max = card_h - 24 - 44 - 52;
        let mut alto_usato = 0i16;
        if alto_max > 24 && (!compatibilita.is_empty() || !corpo.is_empty()) {
            let area = unsafe { lvgl_sys::lv_obj_create(card) };
            if area.is_null() {
                anyhow::bail!("lv_obj_create dell'area novità ha restituito null");
            }
            unsafe {
                lvgl_sys::lv_obj_set_pos(area, 0, 44);
                lvgl_sys::lv_obj_set_size(area, interna, alto_max);
                lvgl_sys::lv_obj_set_style_bg_opa(area, 0, 0);
                lvgl_sys::lv_obj_set_style_border_width(area, 0, 0);
                pad(area, 0);
                lvgl_sys::lv_obj_set_scroll_dir(area, lvgl_sys::LV_DIR_VER as u8);
            }
            let largo_testo = interna - 8;
            // Gli avvisi di compatibilità in rosso e in cima, come nel web:
            // sono l'unica parte per cui vale la pena fermarsi, e scritti del
            // colore di tutto il resto non lo direbbero a nessuno.
            let mut y = 0i16;
            if !compatibilita.is_empty() {
                let l = etichetta(
                    area,
                    &compatibilita,
                    0,
                    0,
                    largo_testo,
                    12,
                    colore(252, 165, 165),
                )?;
                y = misura(card, l) + 8;
            }
            if !corpo.is_empty() {
                let l = etichetta(area, &corpo, 0, y, largo_testo, 12, colore(148, 163, 184))?;
                y += misura(card, l);
            }
            alto_usato = y.min(alto_max);
            unsafe { lvgl_sys::lv_obj_set_height(area, alto_usato) };
        }

        // La finestra si stringe su quel che ha davvero dentro.
        let card_h = (44 + alto_usato + 8 + 44 + 24).min(card_h);
        unsafe {
            lvgl_sys::lv_obj_set_height(card, card_h);
            // Dopo che la finestra si è stretta va riallineata, e qui vale la
            // stessa regola di sopra: con la tastiera aperta non si sta al
            // centro. (È il secondo allineamento della stessa card: spostare
            // solo il primo non produce nulla — provato.)
            if matches!(avviso, Avviso::Accesso { .. }) {
                lvgl_sys::lv_obj_align(
                    card,
                    lvgl_sys::LV_ALIGN_TOP_MID as lvgl_sys::lv_align_t,
                    0,
                    96,
                );
            } else {
                lvgl_sys::lv_obj_align(
                    card,
                    lvgl_sys::LV_ALIGN_CENTER as lvgl_sys::lv_align_t,
                    0,
                    0,
                );
            }
        }

        // I pulsanti in fondo, a larghezza uguale: su un touch la fila è il
        // posto dove il dito va a cercarli, e uno più largo degli altri
        // suggerirebbe una scelta preferita che qui non c'è.
        let n = pulsanti.len() as i16;
        let largo = (interna - 8 * (n - 1)) / n;
        for (i, (testo_pulsante, azione, evidenziato)) in pulsanti.into_iter().enumerate() {
            let x = (largo + 8) * i as i16;
            let b = unsafe { lvgl_sys::lv_btn_create(card) };
            if b.is_null() {
                anyhow::bail!("lv_btn_create ha restituito null");
            }
            unsafe {
                lvgl_sys::lv_obj_set_pos(b, x, card_h - 24 - 44);
                lvgl_sys::lv_obj_set_size(b, largo, 44);
                lvgl_sys::lv_obj_set_style_bg_color(
                    b,
                    if evidenziato {
                        colore(29, 78, 216)
                    } else {
                        colore(51, 65, 85)
                    },
                    0,
                );
                lvgl_sys::lv_obj_set_style_radius(b, 5, 0);
                pad(b, 2);
            }
            etichetta_centrata(b, &testo_pulsante, largo - 6, 11)?;
            // Un pulsante che non fa niente non si mostra attivo: ad avvio
            // chiesto il runtime sta già per essere sostituito.
            if avvio_chiesto {
                unsafe { lvgl_sys::lv_obj_clear_flag(b, lvgl_sys::LV_OBJ_FLAG_CLICKABLE) };
                continue;
            }
            let ctx = Box::new(CtxAvviso {
                stato: stato.clone(),
                base_url: base_url.to_string(),
                sessione: sessione.clone(),
                azione,
            });
            let p = &*ctx as *const CtxAvviso as *mut c_void;
            self.contesti.push(ctx);
            unsafe {
                lvgl_sys::lv_obj_add_event_cb(
                    b,
                    Some(sws_avviso_cb),
                    lvgl_sys::lv_event_code_t_LV_EVENT_CLICKED,
                    p,
                );
            }
        }
        Ok(())
    }

    /// Titolo, sottotitolo, avvisi di compatibilità, corpo scorrevole e
    /// pulsanti, nella lingua dei contenuti. Le parole vengono dalla tabella
    /// condivisa col web (`hmi_core::testi_sistema`), il **contenuto** delle
    /// Novità arriva già bilingue dall'API.
    fn contenuto(
        &self,
        avviso: &Avviso,
        lingua: &str,
        avvio_chiesto: bool,
        in_avvio: bool,
    ) -> Contenuto {
        match avviso {
            Avviso::Niente => Contenuto::default(),
            Avviso::Esito { evento, novita } => {
                let ok = evento.esito == EsitoAggiornamento::Riuscito;
                let a = evento.a.clone().unwrap_or_else(|| "?".into());
                // Il titolo dice in due parole **cosa è successo**, le versioni
                // stanno nella riga sotto. Fino al 30-09-2026 erano tutte
                // insieme nel titolo — «Updated from X to Y» — e il maintainer,
                // leggendolo sul WP630 con un solo pulsante «Chiudi», ha capito
                // che gli si annunciasse un aggiornamento *disponibile*. Un
                // messaggio che va decifrato alla prima lettura è un messaggio
                // sbagliato, anche quando ogni parola è vera.
                let titolo = format!(
                    "{} {}",
                    if ok { "✅" } else { "⚠" },
                    testo(
                        if ok {
                            Testo::EsitoTitoloOk
                        } else {
                            Testo::EsitoTitoloKo
                        },
                        lingua,
                    )
                );
                let (sotto, compatibilita, corpo) = if ok {
                    let n = novita
                        .as_ref()
                        .map(|n| aggiornamento::novita_nella_lingua(n, lingua))
                        .unwrap_or_default();
                    (
                        testo_con(
                            Testo::EsitoVersioni,
                            lingua,
                            &[("da", &evento.da), ("a", &a)],
                        ),
                        if n.1.is_empty() {
                            String::new()
                        } else {
                            format!("⚠ {}", n.1)
                        },
                        n.0,
                    )
                } else {
                    // Il «non riuscito» non ha Novità da dare: la versione nuova
                    // non è mai partita. Al loro posto la spiegazione, che nomina
                    // tutte e due le versioni e quindi si regge da sola.
                    (
                        String::new(),
                        String::new(),
                        testo_con(Testo::EsitoSpiega, lingua, &[("da", &evento.da), ("a", &a)]),
                    )
                };
                Contenuto {
                    titolo,
                    sotto,
                    compatibilita,
                    corpo,
                    pulsanti: vec![(
                        testo(Testo::EsitoChiudi, lingua).to_string(),
                        Azione::ChiudiEsito(evento.id),
                        true,
                    )],
                }
            }
            Avviso::Accesso {
                motivo,
                errore,
                in_corso,
                lento,
            } => Contenuto {
                // Da un comando rifiutato il titolo è suo: «per aggiornare serve
                // un amministratore» lì sarebbe falso (25-10-2026).
                titolo: format!("🔑 {}", testo(titolo_accesso(motivo), lingua)),
                sotto: String::new(),
                // Un rifiuto si legge qui, in rosso, e il pannellino resta
                // aperto: riprovare non deve voler dire ricominciare.
                compatibilita: errore
                    .as_deref()
                    .map(|e| format!("⚠ {}", error_text(e, lingua)))
                    .unwrap_or_default(),
                // Mentre le credenziali viaggiano: per «Aggiorna ora»
                // l'aggiornamento non è ancora partito, e per un comando della
                // pagina o un «Accedi» non c'è nessun aggiornamento. Dopo 10 s
                // senza risposta vince «Il pannello risponde lentamente…», come
                // sul pulsante del login web (09-11-2026).
                corpo: match (*in_corso, *lento, motivo.as_str()) {
                    (true, true, _) => testo(Testo::AccessoLento, lingua).to_string(),
                    (false, ..)
                    | (
                        true,
                        false,
                        "cmd_serve_accesso" | "conf_accedi" | crate::aggiornamento::PASSWORD_CHANGE,
                    ) => String::new(),
                    (true, false, "agg_accesso_aggiorna") => {
                        testo(Testo::AggInAvvio, lingua).to_string()
                    }
                    (true, false, _) => testo(Testo::AggInCorso, lingua).to_string(),
                },
                pulsanti: vec![(
                    testo(Testo::ConfAnnulla, lingua).to_string(),
                    Azione::AnnullaAccesso,
                    false,
                )],
            },
            Avviso::Quadlet { da, a } => Contenuto {
                titolo: format!("⚙ {}", testo(Testo::QuadletTitolo, lingua)),
                sotto: String::new(),
                compatibilita: String::new(),
                corpo: testo_con(Testo::QuadletSpiega, lingua, &[("da", da), ("a", a)]),
                pulsanti: vec![
                    (
                        testo(Testo::AggPiuTardi, lingua).to_string(),
                        Azione::PiuTardiQuadlet,
                        false,
                    ),
                    (
                        testo(
                            if avvio_chiesto {
                                Testo::AggInCorso
                            } else {
                                Testo::AggAggiorna
                            },
                            lingua,
                        )
                        .to_string(),
                        Azione::AggiornaQuadlet,
                        true,
                    ),
                ],
            },
            Avviso::Conferma {
                da,
                a,
                istantanea,
                ritorno_chiesto,
            } => {
                let v = [("da", da.as_str()), ("a", a.as_str())];
                let corpo = if *istantanea {
                    format!(
                        "{}\n\n{}",
                        testo_con(Testo::ConfSpiega, lingua, &v),
                        testo(Testo::ConfDati, lingua)
                    )
                } else {
                    testo_con(Testo::ConfSpiega, lingua, &v)
                };
                let pulsanti = if *ritorno_chiesto {
                    vec![
                        (
                            testo(Testo::ConfAnnulla, lingua).to_string(),
                            Azione::ChiediRitorno(false),
                            false,
                        ),
                        (
                            if avvio_chiesto {
                                testo(Testo::AggInCorso, lingua).to_string()
                            } else {
                                testo_con(Testo::ConfRitorna, lingua, &v)
                            },
                            Azione::Conferma("ritorna"),
                            true,
                        ),
                    ]
                } else {
                    vec![
                        (
                            testo_con(Testo::ConfRitorna, lingua, &v),
                            Azione::ChiediRitorno(true),
                            false,
                        ),
                        (
                            testo(Testo::AggPiuTardi, lingua).to_string(),
                            Azione::PiuTardiConferma,
                            false,
                        ),
                        (
                            testo(Testo::ConfDopoRiavvio, lingua).to_string(),
                            Azione::Conferma("dopo_riavvio"),
                            false,
                        ),
                        (
                            testo(Testo::ConfPulisci, lingua).to_string(),
                            Azione::Conferma("pulisci"),
                            true,
                        ),
                    ]
                };
                Contenuto {
                    titolo: testo(Testo::ConfTitolo, lingua).to_string(),
                    // Il secondo passo del ritorno lo dice in rosso, dove stanno
                    // gli avvisi di compatibilità.
                    sotto: String::new(),
                    compatibilita: if *ritorno_chiesto {
                        format!("⚠ {}", testo_con(Testo::ConfRitornaSicuro, lingua, &v))
                    } else {
                        String::new()
                    },
                    corpo,
                    pulsanti,
                }
            }
            Avviso::VersioneNuova { da, a, novita } => {
                let mut compatibilita = String::new();
                let mut corpo = String::new();
                for n in novita {
                    let (t, compat) = aggiornamento::novita_nella_lingua(n, lingua);
                    // The same warning, carried by several rcs of one release,
                    // is said once (22-11-2026: five times on the TC620).
                    let line = format!("⚠ {compat}");
                    if !compat.is_empty() && !compatibilita.contains(line.as_str()) {
                        if !compatibilita.is_empty() {
                            compatibilita.push('\n');
                        }
                        compatibilita.push_str(&line);
                    }
                    corpo.push_str(&format!("{}\n{}\n\n", n.versione, t));
                }
                Contenuto {
                    titolo: testo_con(Testo::AggTitolo, lingua, &[("a", a)]),
                    sotto: testo_con(Testo::AggDa, lingua, &[("da", da)]),
                    compatibilita,
                    corpo: corpo.trim_end().to_string(),
                    pulsanti: vec![
                        (
                            testo(Testo::AggIgnora, lingua).to_string(),
                            Azione::Ignora(a.clone()),
                            false,
                        ),
                        (
                            testo(Testo::AggPiuTardi, lingua).to_string(),
                            Azione::PiuTardi,
                            false,
                        ),
                        (
                            testo(
                                if in_avvio {
                                    Testo::AggInAvvio
                                } else if avvio_chiesto {
                                    Testo::AggInCorso
                                } else {
                                    Testo::AggAggiorna
                                },
                                lingua,
                            )
                            .to_string(),
                            Azione::Aggiorna,
                            true,
                        ),
                    ],
                }
            }
        }
    }
}

/// Quel che va scritto nella finestra. Una struct e non una tupla di cinque
/// pezzi: tre dei cinque sono `String` e scambiarne due sarebbe un difetto
/// che compila.
#[derive(Default)]
struct Contenuto {
    titolo: String,
    sotto: String,
    /// Gli avvisi di compatibilità, già con il loro ⚠: vanno in rosso e in
    /// cima, separati dal resto.
    compatibilita: String,
    corpo: String,
    pulsanti: Vec<(String, Azione, bool)>,
}

/// L'altezza vera di un'etichetta a capo. LVGL la sa solo dopo aver disposto
/// il ramo: `lv_obj_update_layout` sul contenitore, poi la si legge.
fn misura(contenitore: *mut lvgl_sys::lv_obj_t, obj: *mut lvgl_sys::lv_obj_t) -> i16 {
    unsafe {
        lvgl_sys::lv_obj_update_layout(contenitore);
        lvgl_sys::lv_obj_get_height(obj)
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.distruggi();
    }
}

fn colore(r: u8, g: u8, b: u8) -> lvgl_sys::lv_color_t {
    Color::from_rgb((r, g, b)).into()
}

/// `lv_obj_set_style_pad_all` è una macro inline di LVGL e non arriva nei
/// binding: i quattro lati a mano.
fn pad(obj: *mut lvgl_sys::lv_obj_t, v: i16) {
    unsafe {
        lvgl_sys::lv_obj_set_style_pad_left(obj, v, 0);
        lvgl_sys::lv_obj_set_style_pad_right(obj, v, 0);
        lvgl_sys::lv_obj_set_style_pad_top(obj, v, 0);
        lvgl_sys::lv_obj_set_style_pad_bottom(obj, v, 0);
    }
}

fn etichetta(
    parent: *mut lvgl_sys::lv_obj_t,
    testo: &str,
    x: i16,
    y: i16,
    larghezza: i16,
    font_px: u16,
    colore: lvgl_sys::lv_color_t,
) -> anyhow::Result<*mut lvgl_sys::lv_obj_t> {
    let l = unsafe { lvgl_sys::lv_label_create(parent) };
    if l.is_null() {
        anyhow::bail!("lv_label_create ha restituito null");
    }
    let c = text_cstring(testo);
    unsafe {
        lvgl_sys::lv_label_set_long_mode(l, lvgl_sys::LV_LABEL_LONG_WRAP as u8);
        lvgl_sys::lv_obj_set_width(l, larghezza);
        lvgl_sys::lv_obj_set_pos(l, x, y);
        lvgl_sys::lv_label_set_text(l, c.as_ptr());
        lvgl_sys::lv_obj_set_style_text_color(l, colore, 0);
        if let Some(f) = crate::lvgl_font::at_size(font_px) {
            lvgl_sys::lv_obj_set_style_text_font(l, f, 0);
        }
    }
    Ok(l)
}

/// L'etichetta di un pulsante: a capo se serve, centrata sul pulsante — su
/// 480×272 «Ignora questa versione» su un terzo di schermo non ci sta in una
/// riga sola, e troncarla lascerebbe «Ignora questa…», che vuol dire un'altra
/// cosa.
fn etichetta_centrata(
    parent: *mut lvgl_sys::lv_obj_t,
    testo: &str,
    larghezza: i16,
    font_px: u16,
) -> anyhow::Result<()> {
    let l = etichetta(
        parent,
        testo,
        0,
        0,
        larghezza,
        font_px,
        colore(226, 232, 240),
    )?;
    unsafe {
        lvgl_sys::lv_obj_set_style_text_align(l, lvgl_sys::LV_TEXT_ALIGN_CENTER as u8, 0);
        lvgl_sys::lv_obj_align(l, lvgl_sys::LV_ALIGN_CENTER as lvgl_sys::lv_align_t, 0, 0);
    }
    Ok(())
}

/// Il titolo del pannellino d'accesso, secondo chi l'ha chiesto: un comando
/// rifiutato, il bottone «Accedi» del progetto (29-10-2026), o l'avviso
/// d'aggiornamento — «per aggiornare serve un amministratore» negli altri due
/// casi sarebbe falso.
fn titolo_accesso(motivo: &str) -> Testo {
    match motivo {
        "cmd_serve_accesso" => Testo::CmdServeAccesso,
        "conf_accedi" => Testo::ConfAccedi,
        crate::aggiornamento::PASSWORD_CHANGE => Testo::PasswordChangeTitle,
        _ => Testo::AggServeAdmin,
    }
}

/// An access error as the screen shows it: the two reasons of the password
/// change that the panel names itself, in its language; the rest as it came.
fn error_text(e: &str, lingua: &str) -> String {
    match e {
        aggiornamento::ERROR_FACTORY_PASSWORD => testo(Testo::PasswordFactory, lingua).into(),
        aggiornamento::ERROR_SESSION_LOST => testo(Testo::PasswordSessionLost, lingua).into(),
        other => other.into(),
    }
}

/// What is wrong with a new password typed on the panel, before it leaves:
/// the two fields differ, or it is shorter than the web page accepts (4).
fn new_password_problem(new: &str, repeated: &str) -> Option<Testo> {
    if new != repeated {
        Some(Testo::PasswordMismatch)
    } else if new.chars().count() < 4 {
        Some(Testo::PasswordTooShort)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_password_is_checked_before_it_leaves() {
        assert_eq!(
            new_password_problem("abcd", "abce"),
            Some(Testo::PasswordMismatch)
        );
        assert_eq!(
            new_password_problem("abc", "abc"),
            Some(Testo::PasswordTooShort)
        );
        assert_eq!(new_password_problem("abcd", "abcd"), None);
    }

    fn corpo(motivo: &str, in_corso: bool, lento: bool, lingua: &str) -> String {
        let a = Avviso::Accesso {
            motivo: motivo.into(),
            errore: None,
            in_corso,
            lento,
        };
        Overlay::new().contenuto(&a, lingua, false, false).corpo
    }

    /// Dopo 10 s senza risposta la card dell'accesso lo dice, nella lingua
    /// dei contenuti, qualunque cosa avesse chiesto l'accesso (09-11-2026,
    /// come il pulsante del login web, dove vince anche su «in avvio»).
    #[test]
    fn la_card_dell_accesso_lento_dice_che_il_pannello_e_lento() {
        for motivo in ["conf_accedi", "cmd_serve_accesso", "agg_accesso_aggiorna"] {
            assert_eq!(
                corpo(motivo, true, true, "it"),
                "Il pannello risponde lentamente…",
                "{motivo}"
            );
            assert_eq!(
                corpo(motivo, true, true, "en"),
                "The panel is responding slowly…",
                "{motivo}"
            );
        }
        // Prima dei 10 s resta quel che diceva.
        assert_eq!(corpo("conf_accedi", true, false, "it"), "");
        assert_eq!(
            corpo("agg_accesso_aggiorna", true, false, "it"),
            "Aggiornamento in avvio…"
        );
    }
}
