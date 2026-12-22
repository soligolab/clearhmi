//! Mirror dello schema `SynopticObject`/`SynopticPage` per il motore LVGL.
//!
//! **Dal 2026-08-26 è un mirror COMPLETO**: dichiara tutti i 238 campi di
//! `hmi-web/src/synoptic.rs`, che resta la definizione autorevole. Prima ne
//! conosceva 101, e i restanti 137 venivano scartati in silenzio da serde —
//! un oggetto che li usava si disegnava sbagliato senza che niente lo
//! segnalasse. È già costato caro: la migrazione a `trend_tags[]` della 2.1.0
//! lasciò i trend del pannello a disegnare grafici vuoti per settimane.
//!
//! `scripts/check_lvgl_parity.sh` confronta le due struct e **fallisce** se il
//! web aggiunge un campo e questo file resta indietro. È il controllo che
//! sarebbe servito allora.
//!
//! ## Dichiarato non vuol dire disegnato
//!
//! Conoscere un campo e renderlo sono due cose diverse, e vanno tenute
//! distinte anche nel modo di parlarne:
//!
//! * **conosciuto** — il valore attraversa il modello intero, quindi
//!   sopravvive a un round-trip e può essere reso quando qualcuno lo
//!   implementerà. Lo garantisce il controllo di parità;
//! * **reso** — esiste il codice nel `render_*` corrispondente. Dove LVGL non
//!   ha un equivalente (SVG, gradienti, tipografia arbitraria) il limite è
//!   scritto accanto al campo: un gap dichiarato, non un difetto muto.
//!
//! Il parser resta deliberatamente tollerante (`#[serde(default)]` ovunque):
//! un campo che NESSUNO dei due conosce non deve far fallire l'apertura di una
//! pagina, altrimenti un pannello non aggiornato smetterebbe di aprire i
//! progetti salvati da un IDE più recente.
//!
//! Vedi ADR 0002 ("duplicazione accettata") per il perché di un mirror
//! separato invece di un tipo condiviso.

use serde::Deserialize;

// width/height determinano la risoluzione del display LVGL, letti dalla
// PRIMA pagina caricata in una sessione (vedi lvgl_render::resolve_resolution)
// — un display fisico reale non cambia risoluzione a ogni cambio pagina,
// quindi le pagine successive raggiunte per navigazione la ereditano anche se
// il loro campo width/height dicesse altro.
#[derive(Debug, Deserialize)]
pub struct SynopticPage {
    /// Identificatore stabile della pagina — quello a cui puntano i
    /// `navbutton.target_page` (**non** il nome file: `GET /api/synoptics/:name`
    /// risolve per nome file, i navbutton per `id`, sono cose diverse anche
    /// se spesso coincidono per abitudine — vedi `client::resolve_page_by_id`).
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub background: Option<String>,
    /// Sfondo da una variabile `color` (11-10-2026): vince su `background`
    /// finché il valore è un colore.
    #[serde(default)]
    pub background_tag: Option<String>,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    #[serde(default)]
    pub objects: Vec<SynopticObject>,
    /// Presente = la pagina si apre **solo** come finestra, da un bottone
    /// «Apri finestra» (P1, 17-10-2026; su questo motore dal 22-10-2026).
    /// Il server la esclude già dai navigatori (`GET /api/pages/nav`), quindi
    /// qui serve solo a sapere come disegnarla: modale o no, e con che titolo.
    #[serde(default)]
    pub finestra: Option<Finestra>,
    /// I parametri della finestra, `{nome}` nei suoi campi: stessa forma di
    /// quelli dei faceplate. I valori arrivano dal bottone; quelli che il
    /// bottone non passa prendono il `default` dichiarato qui.
    ///
    /// Nessuno lo legge **da qui**, ed è voluto: la sostituzione si fa sul JSON
    /// grezzo prima di deserializzare (`main.rs`, `finestra_parametri`), perché
    /// un `{nome}` dentro un campo numerico non deve diventare un errore di
    /// parsing. Il campo resta nel modello perché il modello descrive il
    /// documento, non ciò che questo binario ne usa.
    #[allow(dead_code)]
    #[serde(default)]
    pub finestra_parametri: Option<Vec<ParametroFinestra>>,
}

/// Come si apre una pagina-finestra. `modale` è l'unico campo che il web
/// dichiara obbligatorio, ma qui ha un `default` come tutto il resto: un campo
/// senza default rende illeggibile l'**intero** documento a un binario più
/// vecchio, e il documento qui è la pagina — cioè uno schermo nero.
#[derive(Debug, Deserialize, Clone, Default)]
pub struct Finestra {
    /// Il web tratta l'assenza come `true` (`pagina.finestra?.modale !== false`).
    ///
    /// Su questo motore non lo legge nessuno, per decisione del maintainer: il
    /// velo c'è **sempre** (vedi `apri_finestra`), perché `modale: false` serve
    /// a lavorare col mouse sulla pagina sotto e su un vetro da 7" quella
    /// pagina non la raggiungi comunque. Il campo resta per leggere senza
    /// errori un documento che lo dichiara.
    #[allow(dead_code)]
    #[serde(default = "vero")]
    pub modale: bool,
    #[serde(default)]
    pub titolo: Option<String>,
}

fn vero() -> bool {
    true
}

/// Un parametro dichiarato da una pagina-finestra o da un faceplate.
#[derive(Debug, Deserialize, Clone)]
pub struct ParametroFinestra {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub default: Option<String>,
}

/// «variabile = valore» di un bottone che assegna.
#[derive(Debug, Deserialize, Clone)]
pub struct Assegnazione {
    pub tag: String,
    pub valore: serde_json::Value,
}

/// Valore grezzo di `on_value`: in TS è `boolean | string`. Confrontato con
/// il valore live del tag secondo la stessa logica di `SvgCanvas.tsx` (riga
/// ~2637): se booleano, confronto booleano; altrimenti confronto stringa.
#[derive(Debug, Deserialize, Clone)]
#[serde(untagged)]
pub enum OnValue {
    Bool(bool),
    Str(String),
}

// stroke/color/font_size/text_color_by_threshold: letti per completezza dello
// schema ma non ancora disegnati (styling di dettaglio rimandato oltre l'MVP
// dei 5 tipi widget — vedi commento in lvgl_render::render_text).
#[allow(dead_code)]
#[derive(Debug, Deserialize, Default, Clone)]
pub struct SynopticObject {
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub obj_type: Option<String>,

    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    /// The edges of the free area of the frame that the object follows when
    /// the frame changes (16-12-2026). The editor moves the object: the panel
    /// keeps the field and does not use it.
    pub area_anchor: Option<Vec<String>>,

    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub color: Option<String>,

    pub tag: Option<String>,
    pub visible: Option<bool>,
    pub visible_tag: Option<String>,

    /// F2 — binding generici proprietà→tag: `{ "x": "slideX" }`, oppure
    /// `{ "x": {tag, in_min, in_max, out_min, out_max, clamp} }`, oppure
    /// `{ "x": {expr} }`. Il runtime non li interpreta, li serve così come
    /// sono (vedi `hmi-web/src/synoptic.rs`), quindi il valore resta opaco
    /// anche qui e lo risolve `lvgl_render::resolve_binding_value`.
    ///
    /// Mancava del tutto fino al 2026-08-24: un'ellisse con
    /// `bindings: {x: "slideX"}` su LVGL restava immobile mentre sul web
    /// seguiva lo slider — visto sul pannello, non dedotto.
    pub bindings: Option<std::collections::HashMap<String, serde_json::Value>>,

    // ── text ──
    pub text: Option<String>,
    pub format: Option<String>,
    pub font_size: Option<f64>,
    /// Corpo dell'**etichetta** di un oggetto a due testi — l'intestazione di
    /// un `radio`, il nome sopra la traccia di uno `slider`. `font_size` resta
    /// il corpo del testo primario (le opzioni, il valore). Scelta del
    /// maintainer del 21-10-2026: «un campo per testo».
    pub label_font_size: Option<f64>,
    /// Corpo dei pulsantini di comando dentro un oggetto — il ✓ e il ⌨ di un
    /// `setpoint` (22-10-2026).
    pub button_font_size: Option<f64>,
    pub confirm_fill: Option<String>,
    /// Corpo dell'unità di misura (25-10-2026): `gauge` e `kpi_tile`.
    #[serde(default)]
    pub unit_font_size: Option<f64>,
    pub text_color_by_threshold: Option<bool>,
    pub alarm_low: Option<f64>,
    pub warn_low: Option<f64>,
    pub warn_high: Option<f64>,
    pub alarm_high: Option<f64>,

    // ── button ──
    pub label: Option<String>,
    /// Valore scritto sul tag al click, come in `SvgCanvas.tsx`
    /// (`onWriteTag(obj.tag, obj.write_value ?? true)`) — un bottone LVGL
    /// segue la stessa semantica del bottone web, non un contatore o altro
    /// comportamento inventato apposta per LVGL.
    pub write_value: Option<serde_json::Value>,
    /// Assegnazioni del bottone (11-10-2026, piano colore-e-assegnazioni): se
    /// non vuoto, il clic scrive ognuna di queste variabili, in ordine, al
    /// posto di `write_value` sul `tag` — come `SvgCanvas.tsx`.
    pub assegnazioni: Option<Vec<Assegnazione>>,
    /// La variabile che un simbolo scrive al clic (14-10-2026): presente,
    /// anche vuota = il simbolo comanda. Come `SvgCanvas.tsx`.
    pub command_tag: Option<String>,

    // ── checkbox / radio ──
    /// Valore che rappresenta lo stato "checked" (default `true`, come
    /// `SvgCanvas.tsx`: `obj.checked_value ?? true`) — confrontato per
    /// stringa col valore del tag, non un booleano fisso: un progetto può
    /// usare `"ON"`/`"OFF"` invece di `true`/`false`.
    pub checked_value: Option<serde_json::Value>,
    /// Valore scritto sul tag quando l'utente deseleziona (default `false`,
    /// `obj.unchecked_value ?? false`).
    pub unchecked_value: Option<serde_json::Value>,

    // ── led ──
    pub on_value: Option<OnValue>,
    pub on_color: Option<String>,
    pub off_color: Option<String>,

    // ── slider / gauge ──
    pub min: Option<f64>,
    pub max: Option<f64>,

    // ── gauge ──
    pub unit: Option<String>,

    // ── line ──
    pub x2: Option<f64>,
    pub y2: Option<f64>,
    pub stroke_width: Option<f64>,

    // ── state_lamp ── (stesso modello dati di text_list: value→label→color)
    pub text_list_entries: Option<Vec<TextListEntry>>,
    pub text_list_default: Option<String>,
    pub text_list_default_color: Option<String>,

    // ── table ──
    pub table_rows: Option<Vec<TableRow>>,

    // ── navbutton ──
    pub target_page: Option<String>,

    // ── page_navigator ── (un bottone per pagina, dall'albero delle pagine)
    pub nav_orientation: Option<String>,
    pub nav_fill: Option<bool>,
    pub nav_btn_size: Option<f64>,
    pub nav_align: Option<String>,
    pub nav_gap: Option<f64>,
    pub nav_active_fill: Option<String>,
    pub nav_active_color: Option<String>,
    pub nav_source: Option<String>,
    pub nav_node: Option<String>,
    pub nav_breadcrumb: Option<bool>,
    /// Lines of buttons, 1–4 (03-12-2026).
    pub nav_lines: Option<f64>,
    /// The lines in the opposite order (04-12-2026).
    pub nav_lines_reversed: Option<bool>,
    pub nav_items: Option<Vec<NavItem>>,
    pub nav_links: Option<Vec<NavLink>>,
    /// The text of «back» with `nav_source: drill` (13-12-2026); absent = the
    /// system text `nav_back`.
    pub nav_back_label: Option<String>,

    // ── trend ──
    /// Secondi di storico visibili nella finestra (default 60, come
    /// `SvgCanvas.tsx`/`TrendCanvas`).
    pub window_s: Option<f64>,
    /// Range Y fisso quando entrambi impostati; autofit sui dati ricevuti
    /// quando assenti (stessa semantica di `TrendCanvas`, non un default
    /// arbitrario).
    pub y_min: Option<f64>,
    pub y_max: Option<f64>,
    /// Colore della serie 0 — fallback legacy quando
    /// `trend_series_styles[0].color` non è impostato (stessa precedenza di
    /// `resolveSeriesColor()` in `TrendCanvas.tsx`).
    pub line_color: Option<String>,
    /// Tag aggiuntivi sovrapposti sullo stesso trend (serie 1, 2, ...).
    pub extra_tags: Option<Vec<String>>,
    /// Backfill dallo storico OPC-UA, solo al primo poll — passthrough del
    /// parametro querystring `backfill` di `GET /api/history/:tag`.
    pub opcua_backfill: Option<bool>,
    /// Stili per indice del formato legacy (0 = `tag`, i = `extra_tags[i-1]`).
    pub trend_series_styles: Option<Vec<TrendSeriesStyle>>,
    /// Tracce del trend nel formato introdotto dalla 2.1.0, che ha unificato
    /// tag e stile in un elenco solo. La migrazione riscrive le pagine al primo
    /// salvataggio, quindi su un progetto aggiornato `tag`/`extra_tags` non ci
    /// sono più: questo motore continuava a cercarle lì, e i trend disegnavano
    /// un grafico **vuoto**. Non una rifinitura mancante — una regressione.
    ///
    /// `tag` + `extra_tags` restano come ripiego per i progetti non ancora
    /// migrati, che sono esattamente quelli che girano sui dispositivi in
    /// servizio finché nessuno li riapre nell'IDE.
    pub trend_tags: Option<Vec<TrendTrace>>,

    // ── alarm_viewer ──
    pub alarm_viewer_max_rows: Option<f64>,
    /// Severità ammesse (`"Info"`/`"Warning"`/`"Critical"`, i nomi delle
    /// varianti Rust di `AlarmSeverity` — nessun `#[serde(rename_all)]` lato
    /// server, verificato prima di assumerlo); assente o vuoto = tutte.
    pub alarm_viewer_severities: Option<Vec<String>>,
    pub alarm_viewer_id_prefix: Option<String>,
    pub alarm_viewer_show_ack: Option<bool>,
    pub alarm_viewer_show_ts: Option<bool>,
    pub alarm_viewer_show_empty: Option<bool>,
    /// Solo `"list"` (il default web) è disegnato — `"banner"`/`"table"`
    /// vengono segnalati come non supportati invece di renderizzare qualcosa
    /// di diverso da quanto configurato, vedi `render_alarm_viewer`.
    pub alarm_viewer_mode: Option<String>,
    pub alarm_viewer_bg_color: Option<String>,

    // ── alarm_banner (riusa SharedAlarms già letto per alarm_viewer) ──
    pub alarm_banner_id_prefix: Option<String>,
    pub alarm_banner_severities: Option<Vec<String>>,

    // ── bar_chart ──
    pub bar_series: Option<Vec<BarChartSeries>>,
    pub bar_orientation: Option<String>,
    pub bar_gap: Option<f64>,
    pub bar_show_values: Option<bool>,
    pub bar_show_labels: Option<bool>,

    // ── sparkline ── (riusa lo stesso poller storico di trend, vedi
    // render_sparkline: una sola serie, nessuna decorazione asse/griglia)
    pub spark_window_s: Option<f64>,
    pub spark_color: Option<String>,
    /// `kpi_tile`: a line under the value with the time-weighted mean of the
    /// window `spark_window_s` (29-11-2026). Off when absent.
    pub show_mean: Option<bool>,

    // ── faceplate ── (composito di oggetti ordinari, non contiene SVG — non
    // bloccato dal vincolo che ferma `symbol`, Q15)
    pub faceplate_id: Option<String>,
    pub faceplate_params: Option<std::collections::HashMap<String, String>>,

    // ── symbol ── (solo i 17 builtin, vedi Q15 — Decided 2026-08-11, opzione B)
    pub symbol_id: Option<String>,
    pub state_tag: Option<String>,
    pub alarm_tag: Option<String>,
    pub state_off_color: Option<String>,
    pub state_on_color: Option<String>,
    pub state_alarm_color: Option<String>,

    // ── grid ── (contenitore ricorrente: ogni cella può avere un `child`
    // proprio o una `sub` — vedi render_grid, unico tipo di questo motore
    // i cui "figli" non compaiono affatto in page.objects)
    pub grid_rows: Option<f64>,
    pub grid_cols: Option<f64>,
    pub col_widths: Option<Vec<f64>>,
    pub row_heights: Option<Vec<f64>>,
    pub grid_cells: Option<Vec<GridCell>>,
    pub grid_show_borders: Option<bool>,
    pub grid_border_color: Option<String>,

    // ── lang_button ── (lang_selector non ha campi propri oltre a
    // width/height, la lista lingue viene dalla LanguageTable del progetto)
    pub target_lang: Option<String>,

    // ── energy_view ── (06-12-2026; on the panel from 15-12-2026, `energia.rs`).
    pub energy_node: Option<String>,
    pub energy_period: Option<String>,
    pub energy_show_totals: Option<bool>,
    /// The flow is web only: the panel reads the field and does not draw it.
    /// It is here so that check_lvgl_parity.sh stays the guard of every field.
    #[allow(dead_code)]
    pub energy_show_flow: Option<bool>,
    pub energy_show_breakdown: Option<bool>,

    // ── pipe ── (solo routing "straight", vedi render_pipe — gap dichiarati:
    // niente gradient/marker/animazione di riempimento).
    //
    // `fill_level` riempie progressivamente dal 2026-08-26 (`apply_pipe_fill`),
    // e i capi si agganciano agli oggetti dal 2026-08-31 (`punti_ancorati`):
    // prima il motore leggeva solo `points`, così una pipe tirata da un oggetto
    // all'altro nell'IDE finiva sul pannello dove capitava.
    pub points: Option<Vec<PipePoint>>,
    pub closed: Option<bool>,
    pub sides: Option<f64>,
    pub star: Option<bool>,
    pub star_inner: Option<f64>,
    pub routing: Option<String>,
    pub pipe_style: Option<String>,
    pub fill_level: Option<f64>,
    pub fill_level_tag: Option<String>,
    pub fill_level_scale: Option<String>,
    /// L'intervallo del livello (03-11-2026); il server lo scrive dal tag.
    pub fill_level_min: Option<f64>,
    pub fill_level_max: Option<f64>,
    pub fill_color: Option<String>,

    // ── alarm_bell ── (badge conteggio + un solo pannello "attivi", niente
    // storico/shelve — vedi render_alarm_bell)
    pub alarm_bell_id_prefix: Option<String>,
    pub alarm_bell_severities: Option<Vec<String>>,

    // ── recipe_panel ──
    pub recipe_panel_id_prefix: Option<String>,

    // ── clock ── (Data e ora: testo da hmi_core::data_ora, rinfrescato ogni secondo)
    pub clock_formato: Option<String>,
    pub clock_secondi: Option<bool>,
    pub clock_modello: Option<String>,

    // ── setpoint ──
    pub step: Option<f64>,
    pub read_only: Option<bool>,

    // ── xy_plot ──
    /// Coppie multiple (F5.3x/T-70, 2026-09-12). `dash` non ha equivalente
    /// disegnato qui — gap dichiarato, stesso principio di `TrendTrace` sopra:
    /// `lv_chart_series` non espone un tratteggio per serie nell'API usata da
    /// questo motore. `y_tag` sotto resta come ripiego per i progetti non
    /// ancora migrati (una coppia sola, formato pre-2026-09-12).
    /// `xy_x_label`/`xy_y_label` (etichette assi, web) sono dichiarati ma
    /// mai letti dal rendering — gap dichiarato: `lv_chart` non ha un
    /// titolo asse nativo nell'API usata da questo motore. Dichiararli
    /// comunque è ciò che `check_lvgl_parity.sh` richiede: un campo del web
    /// assente qui verrebbe scartato da serde in silenzio, non con un
    /// errore — l'esatto difetto per cui esiste quella guardia.
    pub xy_series: Option<Vec<XySeries>>,
    pub y_tag: Option<String>,
    pub xy_trail_s: Option<f64>,
    pub xy_sample_ms: Option<f64>,
    pub xy_x_label: Option<String>,
    pub xy_y_label: Option<String>,
    pub xy_x_min: Option<f64>,
    pub xy_x_max: Option<f64>,
    pub xy_y_min: Option<f64>,
    pub xy_y_max: Option<f64>,

    // ── pie_chart ── (solo modalità "donut", vedi render_pie_chart — "pie"
    // pieno-al-centro richiederebbe disegno custom oltre lv_canvas_draw_arc)
    pub pie_slices: Option<Vec<PieSlice>>,
    pub pie_mode: Option<String>,
    pub pie_inner_ratio: Option<f64>,

    // ══════════════════════════════════════════════════════════════════════
    // F9c — parità col mirror autorevole (`hmi-web/src/synoptic.rs`)
    // ══════════════════════════════════════════════════════════════════════
    //
    // I 137 campi qui sotto erano dichiarati dal web e ASSENTI da questo
    // modello. Serde li scartava in silenzio: un oggetto che li usa si
    // disegnava sbagliato, e nessuno lo collegava alla modifica che li aveva
    // introdotti. È già costato caro una volta — la migrazione a `trend_tags[]`
    // della 2.1.0 lasciò i trend del pannello a disegnare grafici vuoti per
    // settimane.
    //
    // **Dichiarato non vuol dire disegnato.** Sono due garanzie diverse:
    //
    //   * che il campo sia conosciuto → lo verifica `scripts/check_lvgl_parity.sh`,
    //     che fallisce se il web ne aggiunge uno e questo modello resta indietro;
    //   * che il campo sia reso → si vede nel `render_*` corrispondente, e dove
    //     non c'è equivalente in LVGL è un limite noto, non un difetto muto.
    //
    // Conoscere un campo senza disegnarlo ha comunque valore: il dato
    // sopravvive al round-trip di un progetto che passa da qui, invece di
    // essere silenziosamente perso.

    // ── Trend — asse dei tempi ──
    pub trend_dt_date_order: Option<String>,
    pub trend_dt_separator: Option<String>,
    pub trend_dt_time_format: Option<String>,
    pub trend_dt_show_seconds: Option<bool>,
    pub trend_dt_show_year: Option<bool>,
    pub trend_dt_two_lines: Option<bool>,
    pub trend_dt_always_show_date: Option<bool>,

    // ── Trend — soglie, marcatori, scala ──
    pub trend_show_thresholds: Option<bool>,
    pub trend_show_alarm_markers: Option<bool>,
    pub trend_log_scale: Option<bool>,

    // ── Storico allarmi ──
    pub alarm_history_id: Option<String>,

    // ── Lista allarmi ──
    pub alarm_viewer_show_ack_all: Option<bool>,
    pub alarm_viewer_show_shelve: Option<bool>,

    // ── Campanella allarmi ──
    pub alarm_bell_sound: Option<bool>,
    pub alarm_bell_sound_severities: Option<serde_json::Value>,
    pub alarm_bell_sound_repeat_s: Option<f64>,
    pub alarm_bell_show_history: Option<bool>,
    pub alarm_bell_show_shelve: Option<bool>,

    // ── Allarmi ──
    pub alarm_shelve_minutes: Option<f64>,

    // ── Grafico a barre ──
    pub bar_mode: Option<String>,
    pub bar_ticks: Option<f64>,
    pub bar_show_legend: Option<bool>,
    pub bar_show_thresholds: Option<bool>,
    pub bar_y_label: Option<String>,
    /// Phase B3: `per_series` (absent) or `shared`.
    pub bar_scale: Option<String>,
    /// Phase B4: the angle of the names, 0 (absent), 45 or 90 degrees; the
    /// values turned by 90 degrees. Vertical charts only.
    pub bar_label_angle: Option<f64>,
    pub bar_values_vertical: Option<bool>,
    /// Phase B5: the legend — position (`bottom` absent, `right`, `top`),
    /// order (`rows` absent, `columns`), columns, values.
    pub bar_legend_position: Option<String>,
    pub bar_legend_order: Option<String>,
    pub bar_legend_columns: Option<f64>,
    pub bar_legend_values: Option<bool>,
    /// Phase B6: `bar_sort` (`none`, `desc`, `asc`) and `bar_track`.
    pub bar_sort: Option<String>,
    pub bar_track: Option<bool>,

    // ── Grafico a torta ──
    pub pie_label_mode: Option<String>,
    pub pie_group_below_pct: Option<f64>,
    pub pie_group_label: Option<String>,
    pub pie_group_color: Option<String>,
    pub pie_explode_px: Option<f64>,
    pub pie_hole_color: Option<String>,
    pub pie_show_labels: Option<bool>,
    pub pie_center_text: Option<String>,
    pub pie_center_tag: Option<String>,
    pub pie_center_format: Option<String>,
    pub pie_show_legend: Option<bool>,

    // ── Griglia ──
    pub grid_color: Option<String>,
    /// The chart grid (phase B3, bar chart): `lines` (absent), `dashed`,
    /// `dots`, `none`; the width in px; a marked line every N; the zero line.
    pub grid_style: Option<String>,
    pub grid_line_width: Option<f64>,
    pub grid_major_every: Option<f64>,
    pub zero_line: Option<bool>,
    pub grid_gap: Option<f64>,
    pub grid_padding: Option<f64>,

    // ── Indicatore analogico ──
    pub gauge_zones: Option<Vec<GaugeZone>>,
    pub gauge_ticks: Option<f64>,
    pub gauge_start_angle: Option<f64>,
    pub gauge_end_angle: Option<f64>,
    pub gauge_sp_tag: Option<String>,
    pub gauge_sp_color: Option<String>,
    // The drawing fields of phase 2 of the gauge plan, and the style of
    // phase 3 (`classic` | `arc` | `ring`).
    pub gauge_style: Option<String>,
    pub gauge_track_thickness: Option<f64>,
    pub gauge_track_cap: Option<String>,
    pub gauge_track_color: Option<String>,
    pub gauge_zone_opacity: Option<f64>,
    pub gauge_needle_shape: Option<String>,
    pub gauge_needle_width: Option<f64>,
    pub gauge_needle_length: Option<f64>,
    pub gauge_hub_size: Option<f64>,
    pub gauge_minor_ticks: Option<f64>,
    pub gauge_tick_length: Option<f64>,
    pub gauge_tick_width: Option<f64>,
    pub gauge_tick_color: Option<String>,
    pub gauge_number_color: Option<String>,
    pub gauge_tick_labels: Option<bool>,
    pub gauge_dial_color: Option<String>,
    pub gauge_bezel_color: Option<String>,
    pub gauge_bezel_width: Option<f64>,
    pub gauge_value_position: Option<String>,
    pub gauge_label_position: Option<String>,

    // ── LED ──
    pub led_shape: Option<String>,

    // ── Tabella ──
    pub table_columns: Option<serde_json::Value>,
    pub table_sortable: Option<bool>,
    pub table_filterable: Option<bool>,
    pub table_font_size: Option<f64>,
    pub table_label_header: Option<String>,

    // ── Testo ──
    pub text_wrap: Option<bool>,
    pub text_valign: Option<String>,
    pub text_anchor: Option<String>,

    // ── Simboli ──
    pub symbol_states: Option<serde_json::Value>,
    pub symbol_spin: Option<String>,
    pub symbol_spin_tag: Option<String>,
    pub symbol_spin_s: Option<f64>,
    /// Simboli di libreria: parte del manifesto → `{tag, min?, max?}` (Fase 3).
    pub symbol_parts: Option<serde_json::Value>,
    /// Fase 4 (M7): sovrascritture dello stile del progetto.
    pub symbol_body_color: Option<String>,
    pub symbol_content_color: Option<String>,
    pub symbol_volume: Option<f64>,
    pub symbol_outline_color: Option<String>,
    pub symbol_outline_width: Option<f64>,
    pub symbol_blink_ms: Option<f64>,
    pub symbol_level_transition_ms: Option<f64>,

    // ── Tubazioni ──
    pub pipe_flow: Option<bool>,
    pub pipe_flow_tag: Option<String>,
    pub pipe_gradient: Option<bool>,
    /// The labels along the pipe (phase B3, 02-12-2026).
    pub pipe_labels: Option<Vec<PipeLabel>>,

    // ── Sparkline ──
    pub spark_stroke_width: Option<f64>,
    pub spark_fill: Option<bool>,
    pub spark_fill_opacity: Option<f64>,
    pub spark_show_last: Option<bool>,

    // ── Registro dati (solo web) ──
    pub datalog_page_size: Option<f64>,

    // ── Faceplate ──
    /// `true` or `"stretch"`, `"fit"`, absent (25-11-2026): see
    /// `scala_del_faceplate` in `lvgl_render.rs`.
    pub faceplate_scale: Option<serde_json::Value>,
    /// The content at its own size times this factor (25-11-2026).
    pub faceplate_zoom: Option<f64>,
    pub faceplate_overrides: Option<serde_json::Value>,
    /// On an instance, from the server (`predefiniti_dei_figli`): the unit
    /// and the decimals of the tags its children read, by tag id. The labels
    /// of a pipe child take them (defect 14 of sws-validator, 02-12-2026).
    pub child_tag_defaults: Option<serde_json::Value>,

    // ── Animazione di movimento ──
    pub motion_path: Option<serde_json::Value>,
    pub motion_tag: Option<String>,
    pub motion_min: Option<f64>,
    pub motion_max: Option<f64>,
    pub motion_anchor: Option<String>,

    // ── Tipografia ──
    pub font_family: Option<String>,
    pub font_weight: Option<serde_json::Value>,
    pub font_style: Option<String>,

    // ── Riempimento ──
    pub fill_gradient: Option<String>,
    pub fill_direction: Option<String>,

    // ── Bordo ──
    pub stroke_dasharray: Option<String>,

    // ── Azioni al tocco ──
    pub on_press_fn: Option<String>,
    pub on_press_args: Option<serde_json::Value>,

    // ── Scrittura tag ──
    pub write_on_release: Option<bool>,
    pub write_deadband: Option<f64>,

    // ── Slider (revisione, fase 2) ──
    pub slider_track_color: Option<String>,
    pub slider_track_thickness: Option<f64>,
    pub slider_value_position: Option<String>,
    pub slider_style: Option<String>,
    pub slider_icon: Option<String>,
    pub slider_track_opacity: Option<f64>,
    pub slider_tick_major: Option<f64>,
    pub slider_tick_minor: Option<f64>,
    pub slider_tick_labels: Option<bool>,
    pub slider_snap_ticks: Option<bool>,
    pub slider_bands: Option<String>,
    pub slider_origin: Option<f64>,
    pub slider_pv_tag: Option<String>,
    pub slider_pv_color: Option<String>,
    pub slider_rest_value: Option<f64>,
    /// Universale (fase 3 dello slider): l'opacità di `bg_image`, 0-100.
    pub bg_image_opacity: Option<f64>,

    // ── Limiti ──
    /// Gate per ruolo (Q36 parte 2, `lvgl_render::render_page_objects`):
    /// "hide" non crea l'oggetto, qualunque altro valore (o l'assenza del
    /// campo) lo crea attenuato (0.45) e non cliccabile — porto di F3.1 in
    /// `SvgCanvas.tsx`, stesso confronto `role >= min_role` via
    /// `session::role_allowed`. Non è un buco di sicurezza — l'enforcement
    /// vero è per-tag e sta sul server (`TagDef.write_min_role`), come
    /// dichiara `hmi-core/src/project.rs`: *«il min_role degli oggetti è
    /// UX»* — questa è quella UX, ora anche qui.
    pub min_role: Option<String>,
    pub min_role_effect: Option<String>,

    // ── Visibilità di parti ──
    pub show_alarm_state: Option<bool>,
    pub show_value: Option<bool>,

    // ── Aspetto e comportamento generale ──
    pub name: Option<String>,
    pub bg_color: Option<String>,
    pub bg_image: Option<String>,
    pub axis_color: Option<String>,
    pub src: Option<String>,
    pub button_mode: Option<String>,
    pub release_value: Option<serde_json::Value>,
    pub require_confirm: Option<bool>,
    pub confirm_message: Option<String>,
    pub blink_mode: Option<String>,
    pub blink_tag: Option<String>,
    pub blink_rate_ms: Option<f64>,
    pub blink_style: Option<String>,
    pub blink_fade_depth: Option<f64>,
    pub bad_value_style: Option<String>,
    pub stale_after_s: Option<f64>,
    pub critical: Option<bool>,
    pub require_reason: Option<bool>,
    pub decimals: Option<u8>,
    pub orientation: Option<String>,
    pub options: Option<Vec<RadioOption>>,
    pub pan_step_s: Option<f64>,
    pub trend_button_pct: Option<f64>,
    /// Maximum number of measure markers in the full screen view (2..6,
    /// default 2). Phase T5 reads it.
    #[allow(dead_code)]
    pub trend_max_markers: Option<f64>,
    pub corner_radius: Option<f64>,
    pub image_fit: Option<String>,
    pub line_height: Option<f64>,
    pub z_index: Option<i32>,
    pub on_release_fn: Option<String>,
    pub on_release_args: Option<serde_json::Value>,
    pub rotation: Option<f64>,
    pub flip_h: Option<bool>,
    pub flip_v: Option<bool>,
    pub opacity: Option<f64>,
    pub brightness: Option<f64>,
    pub transition_duration_ms: Option<u64>,
    pub quality_dot: Option<bool>,
    pub quality_dot_good_color: Option<String>,
    pub quality_dot_bad_color: Option<String>,
    pub quality_dot_uncertain_color: Option<String>,
    pub locked: Option<bool>,
    pub group_id: Option<String>,
    pub button_action: Option<serde_json::Value>,
    pub gradient_light_color: Option<String>,
    pub gradient_dark_color: Option<String>,
    pub start_marker: Option<String>,
    pub end_marker: Option<String>,
    pub marker_size: Option<f64>,
    pub from_obj_id: Option<String>,
    pub from_port: Option<String>,
    pub to_obj_id: Option<String>,
    pub to_port: Option<String>,
}

// ── T-52: il fuori pagina ────────────────────────────────────────────────────
//
// Adattatore sottile verso `hmi_core::geometry`, dove sta la definizione, con
// il gemello TypeScript in `editor/src/pageLayout.ts`. Sta **fuori** dalla
// struct di proposito: `check_lvgl_parity.sh` legge solo il corpo di
// `pub struct SynopticObject`, quindi un `impl` qui non le fa credere che sia
// comparso un campo nuovo.
//
// Il mirror web ha la stessa coppia di metodi ma non lo stesso corpo: là `x`/`y`
// sono `f64` nudi e `points` un `serde_json::Value`. È il motivo per cui
// `hmi_core::bbox_of` prende numeri invece di un tratto condiviso (ADR 0002).
impl SynopticObject {
    pub fn bbox(&self) -> hmi_core::BBox {
        let punti: Vec<(f64, f64)> = self
            .points
            .as_ref()
            .map(|v| v.iter().map(|p| (p.x, p.y)).collect())
            .unwrap_or_default();
        hmi_core::bbox_of(
            self.obj_type.as_deref().unwrap_or(""),
            self.x.unwrap_or(0.0),
            self.y.unwrap_or(0.0),
            self.width.unwrap_or(0.0),
            self.height.unwrap_or(0.0),
            self.x2,
            self.y2,
            &punti,
        )
    }

    /// Vero se l'oggetto è interamente fuori dal foglio: non va creato.
    ///
    /// Le pipe **agganciate** non lo sono mai — la loro geometria vera è dove
    /// stanno i capi, e una pipe ancorata con `points` vuoti vive nel file come
    /// [(0,0),(0,0)], che `punti_ancorati` riempie più tardi. Identico ai due
    /// gemelli.
    pub fn is_off_page(&self, page: &SynopticPage) -> bool {
        if self.from_obj_id.is_some() || self.to_obj_id.is_some() {
            return false;
        }
        hmi_core::is_off_page(&self.bbox(), page.width, page.height)
    }
}

/// Porta `GridCell` di `types/index.ts`. `child`/`sub` sono `Box` perché
/// `SynopticObject`/`SubGrid` non hanno una dimensione nota a compile-time
/// dentro un tipo che li contiene (ricorsione) — serde li deserializza
/// comunque senza differenze di comportamento rispetto a un campo diretto.
#[derive(Debug, Deserialize, Clone)]
pub struct GridCell {
    pub row: f64,
    pub col: f64,
    pub rowspan: Option<f64>,
    pub colspan: Option<f64>,
    pub bg_color: Option<String>,
    /// F7 — bordo di questa cella, indipendente da `grid_show_borders`
    /// (`obj.grid_show_borders` resta il colore condiviso di default).
    pub border_color: Option<String>,
    pub visible: Option<bool>,
    pub visible_tag: Option<String>,
    pub child: Option<Box<SynopticObject>>,
    pub sub: Option<Box<SubGrid>>,
}

/// Porta `SubGrid` di `types/index.ts` — suddivisione 1×2/2×1 locale di una
/// `GridCell`, ricorsiva (`SubCellEntry::sub` può ripetersi).
#[derive(Debug, Deserialize, Clone)]
pub struct SubGrid {
    pub orientation: String,
    pub ratio: f64,
    pub a: Option<Box<SubCellEntry>>,
    pub b: Option<Box<SubCellEntry>>,
}

/// Porta `SubCellEntry` di `types/index.ts`.
#[derive(Debug, Deserialize, Clone)]
pub struct SubCellEntry {
    pub bg_color: Option<String>,
    /// F7 — stesso campo di `GridCell::border_color`.
    pub border_color: Option<String>,
    pub visible: Option<bool>,
    pub visible_tag: Option<String>,
    pub child: Option<Box<SynopticObject>>,
    pub sub: Option<Box<SubGrid>>,
}

/// Porta `PipePoint` di `types/index.ts`.
#[derive(Debug, Deserialize, Clone, Copy)]
pub struct PipePoint {
    pub x: f64,
    pub y: f64,
    /// Il tratto che **arriva** qui va dritto invece che a gomito (20-10-2026).
    #[serde(default)]
    pub dritto: bool,
}

/// Voce di `GET /api/recipes` — non `RecipeDef` completo, l'endpoint non
/// espone i setpoint (vedi `hmi-web/src/router.rs::list_recipes`).
#[derive(Debug, Deserialize, Clone)]
pub struct RecipeListEntry {
    pub id: String,
    pub name: String,
}

/// Porta `PieSlice` di `types/index.ts`.
/// `label` non è ancora disegnato: `pie_show_legend` (legenda testuale) non
/// è implementato in questo giro — gap dichiarato, vedi Q14 seguito 14.
#[allow(dead_code)]
#[derive(Debug, Deserialize, Clone)]
pub struct PieSlice {
    pub tag: String,
    pub label: String,
    /// Facoltativo come in `types/index.ts`: vuoto = la tavolozza per indice.
    #[serde(default)]
    pub color: String,
}

/// Sottoinsieme di `FaceplateDef` (`hmi-web/src/synoptic.rs`): solo
/// `objects` serve a questo motore (`params` è implicito — i nomi che
/// contano sono quelli usati davvero dentro le stringhe `{param}` dei
/// figli, non serve validare l'elenco dichiarato).
#[derive(Debug, Deserialize)]
pub struct FaceplateDef {
    #[serde(default)]
    pub objects: Vec<serde_json::Value>,
    /// Il riquadro dichiarato, per `faceplate_scale` (11-11-2026): senza, si
    /// ricava dagli oggetti come `faceplateDefBBox` del web.
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    /// Il nome leggibile, per la barra del titolo quando un faceplate si apre
    /// come finestra (22-10-2026). Come ogni campo di questo modello ha il suo
    /// `default`: senza, un faceplate che non lo dichiara renderebbe
    /// illeggibile l'intera definizione.
    #[serde(default)]
    pub label: Option<String>,
    /// I parametri dichiarati, nella forma ricca o come stringa nuda — il web
    /// normalizza le due con `normalizeFaceplateParams`.
    #[serde(default)]
    pub params: Option<serde_json::Value>,
}

/// Porta `GaugeZone` di `types/index.ts`. Fino al 2026-09-12 `gauge_zones`
/// era dichiarato ma mai letto da `lvgl_render.rs`: il web disegna fasce
/// colorate fisse sulla scala (verde/giallo/rosso di processo), LVGL
/// coloriva solo l'arco del valore corrente in base alle soglie standard —
/// due meccanismi diversi, non un dettaglio mancante. Trovato nella verifica
/// dal vivo F9c, ora tipato perché serve davvero.
#[derive(Debug, Deserialize, Clone)]
pub struct GaugeZone {
    pub from: f64,
    pub to: f64,
    pub color: String,
}

/// Porta `RadioOption` di `types/index.ts`. Fino al 2026-09-12 `options` era
/// un passthrough non tipato (mai letto da `lvgl_render.rs`, un `radio` con
/// N scelte collassava in un solo checkbox a 2 stati) — trovato nella
/// verifica dal vivo F9c, ora tipato perché serve davvero.
#[derive(Debug, Deserialize, Clone)]
pub struct RadioOption {
    pub label: String,
    pub value: serde_json::Value,
}

/// Porta `BarChartSeries` di `types/index.ts`.
#[derive(Debug, Deserialize, Clone)]
pub struct BarChartSeries {
    pub tag: String,
    pub label: String,
    /// Facoltativo come in `types/index.ts` (16-10-2026): una serie senza
    /// colore rendeva **illeggibile l'intera pagina** — SystemInfo di
    /// CasaDemo non si apriva dal navigatore del pannello (404 sul
    /// ripiego per id). Vuoto = la tavolozza per indice (`barre.rs`).
    #[serde(default)]
    pub color: String,
    /// The colour of the bar while its value is under 0 (phase B6). Empty:
    /// `color`.
    #[serde(default)]
    pub negative_color: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// Porta `TrendSeriesStyle` di `types/index.ts` (formato legacy, stili per
/// indice). Dal 30-09-2026 il trend LVGL disegna tutti i campi.
#[derive(Debug, Deserialize, Clone, Default)]
pub struct TrendSeriesStyle {
    pub color: Option<String>,
    pub width: Option<f64>,
    pub dash: Option<String>,
    pub fill: Option<bool>,
    pub fill_opacity: Option<f64>,
    pub smooth: Option<bool>,
    pub own_scale: Option<bool>,
    pub hidden: Option<bool>,
}

/// Porta `TrendTrace` di `types/index.ts` — il formato con cui la 2.1.0 ha
/// unificato tag e stile in un elenco solo. Dal 30-09-2026 il trend LVGL
/// (`trend.rs`) disegna tutti i campi: nome in legenda, spessore, tratteggio,
/// riempimento, smussatura, scala propria, visibilità di partenza.
#[derive(Debug, Deserialize, Clone, Default)]
pub struct TrendTrace {
    pub tag: String,
    pub label: Option<String>,
    /// Visibilità **di partenza**: l'operatore la cambia toccando la legenda.
    pub hidden: Option<bool>,
    pub color: Option<String>,
    pub width: Option<f64>,
    pub dash: Option<String>,
    pub fill: Option<bool>,
    pub fill_opacity: Option<f64>,
    pub smooth: Option<bool>,
    pub own_scale: Option<bool>,
    /// The unit and the decimals of the tag, for the readings. The server
    /// writes them (`applica_predefiniti_tag`, phase T3 of the trend plan).
    pub unit: Option<String>,
    pub decimals: Option<f64>,
}

/// One label on a pipe (phase B3, 02-12-2026), twin of `PipeLabel` in
/// `editor/src/types/index.ts`. `unit` and `decimals` come from the
/// server (`applica_predefiniti_tag`) when the label has a tag and no format.
#[derive(Debug, Deserialize, Clone, Default)]
pub struct PipeLabel {
    pub text: Option<String>,
    pub tag: Option<String>,
    pub format: Option<String>,
    pub position: Option<f64>,
    pub offset: Option<f64>,
    pub color: Option<String>,
    pub font_size: Option<f64>,
    pub decimals: Option<f64>,
    pub unit: Option<String>,
}

/// Una coppia X/Y del `xy_plot` (F5.3x/T-70). `label`/`width`/`dash` esistono
/// nello schema web ma non hanno equivalente disegnato qui — vedi il
/// commento su `xy_series` in `SynopticObject`.
#[derive(Debug, Deserialize, Clone)]
pub struct XySeries {
    pub tag: String,
    pub y_tag: String,
    pub color: Option<String>,
}

/// Porta `NavItem` di `types/index.ts`: l'eccezione del navigatore di pagine per una pagina.
#[derive(Debug, Deserialize, Clone)]
pub struct NavItem {
    pub page_id: String,
    pub label: Option<String>,
    pub order: Option<f64>,
    pub hidden: Option<bool>,
}

/// Port of `NavLink` in `types/index.ts`: an extra button of the page navigator.
#[derive(Debug, Deserialize, Clone)]
pub struct NavLink {
    pub page_id: String,
    pub label: Option<String>,
    pub order: Option<f64>,
}

/// Porta `TextListEntry` di `types/index.ts` — un valore scalare o un range
/// (`value_min`/`value_max`, half-open) mappato a `label`/`color`.
#[derive(Debug, Deserialize, Clone)]
pub struct TextListEntry {
    pub value: serde_json::Value,
    pub label: String,
    pub color: Option<String>,
    /// Lampeggio di questo stato (`symbol_states`): sul web c'era, qui no (M10).
    #[serde(default)]
    pub blink: Option<bool>,
    pub value_min: Option<f64>,
    pub value_max: Option<f64>,
}

/// Porta `TableRow` di `types/index.ts`: una riga statica (label fisso, tag
/// letto dal vivo) — non una tabella dati dinamica (niente sort/pagine).
#[derive(Debug, Deserialize, Clone)]
pub struct TableRow {
    pub label: String,
    pub tag: String,
    pub format: Option<String>,
    /// F7.1 (Table 2.0): dal 1-10-2026 anche sul pannello (Fase 4 dei
    /// predefiniti espliciti) — unità, decimali, cella scrivibile, soglie
    /// per riga, come `TableRow` di `types/index.ts`.
    pub unit: Option<String>,
    pub decimals: Option<u8>,
    pub writable: Option<bool>,
    pub warn_low: Option<f64>,
    pub warn_high: Option<f64>,
    pub alarm_low: Option<f64>,
    pub alarm_high: Option<f64>,
}

/// Porta `LanguageTable` di `types/index.ts` (`hmi-core::project::LanguageTable`
/// lato Rust) — mappa token `{{key}}` → traduzioni per codice lingua. Letta
/// una sola volta all'avvio (`client::fetch_languages`, `GET /api/project`),
/// non cambia durante la sessione (a differenza della lingua *corrente*,
/// che invece è mutabile — vedi `lvgl_render::SharedLang`).
#[derive(Debug, Deserialize, Clone, Default)]
pub struct LanguageTable {
    #[serde(default)]
    pub default: String,
    #[serde(default)]
    pub langs: Vec<String>,
    #[serde(default)]
    pub entries: Vec<LangEntry>,
}

/// Porta `LangEntry` di `types/index.ts`.
#[derive(Debug, Deserialize, Clone)]
pub struct LangEntry {
    pub key: String,
    #[serde(default)]
    pub values: std::collections::HashMap<String, String>,
}

/// Porta `CustomSymbol` di `hmi-core/src/project.rs` — i simboli SVG che
/// l'utente aggiunge al progetto, che il viewer LVGL rasterizza con
/// `svg_raster` (vedi `svg_assets`).
///
/// Si dichiarano solo i campi che servono a disegnare. `attribution`,
/// `colorable_ids` e il resto restano fuori: `colorable_ids` in particolare
/// serve alla ricolorazione per stato, che qui non facciamo — rasterizzare
/// una variante per colore costerebbe una bitmap per stato, e sui simboli
/// custom lo stato lo si mostra col bordo di allarme come per gli altri
/// oggetti.
#[derive(Debug, Deserialize, Clone, Default, PartialEq)]
pub struct CustomSymbol {
    pub id: String,
    /// SVG inline. Presente quasi sempre: è la copia che viaggia col progetto.
    #[serde(default)]
    pub svg: Option<String>,
    /// URL d'origine, usato solo se `svg` manca.
    #[serde(default)]
    pub url: String,
    /// The size of the drawing, `[w, h]`: the units of `ports` (a symbol drawn
    /// as free SVG, plan 2026-11-10-assistente-secondo-giro, G3).
    #[serde(default)]
    pub view_box: Option<[f64; 2]>,
    /// Where pipes attach, like the ports of a library symbol.
    #[serde(default)]
    pub ports: Option<Vec<hmi_core::simboli_lib::PortaLib>>,
}

impl CustomSymbol {
    /// The symbol as an entry of the manifest, **only for its ports**: a pipe
    /// finds them where it finds the ones of a library symbol
    /// (`simbolo_lib::manifest_for_pipe`). `None` without ports or without
    /// the size of the drawing. The drawing itself stays an SVG to rasterize.
    pub fn port_entry(&self) -> Option<hmi_core::simboli_lib::SimboloLib> {
        let view_box = self.view_box.filter(|v| v[0] > 0.0 && v[1] > 0.0)?;
        let ports = self.ports.clone().filter(|p| !p.is_empty())?;
        Some(hmi_core::simboli_lib::SimboloLib {
            id: format!("custom:{}", self.id),
            file: String::new(),
            family: "project".into(),
            kind: "custom".into(),
            label: self.id.clone(),
            view_box,
            body: String::new(),
            materials: Vec::new(),
            parts: Vec::new(),
            ports,
            replaces: None,
            overrides: None,
            images: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests_fuori_pagina {
    use super::*;

    fn pagina(w: Option<f64>, h: Option<f64>) -> SynopticPage {
        let mut p: SynopticPage =
            serde_json::from_str(r#"{"id":"p","name":"P","objects":[]}"#).expect("pagina minima");
        p.width = w;
        p.height = h;
        p
    }

    fn oggetto(json: &str) -> SynopticObject {
        serde_json::from_str(json).expect("oggetto di prova")
    }

    /// R13 — questo gate non si vede a occhio sul pannello: LVGL già ritagliava
    /// da sé un oggetto oltre il bordo, quindi accenderlo o spegnerlo non
    /// cambia l'immagine. Si prova qui, e i casi che contano sono quelli
    /// **estremi**: le coordinate negative e quelle oltre i 32767 che
    /// `set_pos_size` castrerebbe a `i16` facendo rientrare l'oggetto dalla
    /// parte sbagliata dello schermo.
    #[test]
    fn le_coordinate_estreme_sono_fuori_pagina() {
        let pg = pagina(Some(1280.0), Some(800.0));
        assert!(
            oggetto(r#"{"id":"a","type":"rect","x":66000,"y":10,"width":100,"height":50}"#)
                .is_off_page(&pg),
            "66000 castrato a i16 rientrerebbe a 464: deve essere fuori prima"
        );
        assert!(
            oggetto(r#"{"id":"a","type":"rect","x":-5000,"y":10,"width":100,"height":50}"#)
                .is_off_page(&pg)
        );
        assert!(
            !oggetto(r#"{"id":"a","type":"rect","x":100,"y":100,"width":100,"height":50}"#)
                .is_off_page(&pg)
        );
        // A cavallo del bordo resta dentro: si spegne solo ciò che è stato
        // portato via del tutto.
        assert!(
            !oggetto(r#"{"id":"a","type":"rect","x":1250,"y":100,"width":100,"height":50}"#)
                .is_off_page(&pg)
        );
    }

    #[test]
    fn una_pipe_agganciata_non_e_mai_fuori_pagina() {
        let pg = pagina(Some(1280.0), Some(800.0));
        // Con `points` a [(0,0)] e i capi ancorati la geometria vera arriva più
        // tardi, da `punti_ancorati`: spegnerla qui la farebbe sparire ovunque
        // stiano davvero i suoi estremi.
        let sciolta = r#"{"id":"p1","type":"pipe","points":[{"x":9000,"y":9000}]}"#;
        assert!(oggetto(sciolta).is_off_page(&pg));
        let agganciata =
            r#"{"id":"p1","type":"pipe","points":[{"x":9000,"y":9000}],"from_obj_id":"pump"}"#;
        assert!(!oggetto(agganciata).is_off_page(&pg));
    }

    /// Pagina senza dimensioni: nessun bordo ⇒ niente è fuori.
    #[test]
    fn una_pagina_fluida_non_ha_un_fuori() {
        let pg = pagina(None, None);
        assert!(
            !oggetto(r#"{"id":"a","type":"rect","x":9000,"y":9000,"width":10,"height":10}"#)
                .is_off_page(&pg)
        );
    }
}

#[cfg(test)]
mod tests_serie_senza_colore {
    use super::*;

    /// Il colore di una serie è facoltativo come sul web: senza, la pagina
    /// intera non si leggeva (SystemInfo di CasaDemo, 16-10-2026).
    #[test]
    fn una_serie_o_una_fetta_senza_colore_non_rompe_la_pagina() {
        let p: SynopticPage = serde_json::from_str(
            r##"{"id":"p","name":"P","objects":[
                {"id":"b","type":"bar_chart","x":0,"y":0,"bar_series":[
                    {"tag":"a","label":"A","color":"#3b82f6"},{"tag":"c","label":"LOAD"}]},
                {"id":"t","type":"pie_chart","x":0,"y":0,"pie_slices":[{"tag":"a","label":"A"}]}]}"##,
        )
        .expect("la pagina si legge anche con un colore mancante");
        let serie = p.objects[0].bar_series.as_ref().unwrap();
        assert_eq!(serie[1].color, "");
    }
}
