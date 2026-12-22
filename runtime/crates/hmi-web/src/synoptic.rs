use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Mirror of the TypeScript SynopticPage / SynopticObject types in the editor.
/// Used for JSON API and YAML persistence.
/// Fields use skip_serializing_if so YAML files stay compact.

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynopticPage {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub objects: Vec<SynopticObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Dark-theme override of `background`. Same drop-on-round-trip gap as
    /// `auto_rotate_skip` below — found during a systematic TS↔Rust field
    /// audit, not from a specific bug report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_dark: Option<String>,
    /// Sfondo da una variabile `color` (11-10-2026, piano
    /// colore-e-assegnazioni): vince su `background`/`background_dark` finché
    /// il valore è un colore valido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_tag: Option<String>,
    /// Immagine di sfondo dell'**area attiva** (25-10-2026): fra testata e
    /// piede della cornice, o su tutta la pagina se non ne ha. Un URL, di
    /// solito `/api/project/images/…` caricata nel progetto. La compone il server in
    /// `cornici::sfondo_area`; l'editor ha il gemello per il WYSIWYG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfondo_immagine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub groups: Option<Value>,
    /// Zone restriction: if set, only users whose `allowed_zones` intersects this list
    /// can view or load this page. Empty list or None = accessible to all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zones: Option<Vec<String>>,
    /// When true, this page is skipped by the kiosk auto-rotate cycle. Was
    /// missing from this mirror (pre-existing gap: GET /api/synoptics/:name
    /// deserializes through this struct and would silently drop it on
    /// round-trip) — added here alongside `locked` since both are read via
    /// the same endpoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_rotate_skip: Option<bool>,
    /// A page drawn for a phone (phase 2c, 10-12-2026): under 600 px of
    /// width the web viewer opens the phone pages and shows only those.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<bool>,
    /// When true, the page is read-only in the editor (no object/property edits).
    /// Does not block duplicate/delete (already confirm-gated separately).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// Tipo di pagina. Assente = pagina sinottica normale; `"boot"` = immagine
    /// di boot del pannello (T-72), che vive in `boot/` e non in `synoptics/`,
    /// quindi nessun viewer la vede mai. Un campo assente qui **si perde in
    /// silenzio** al round-trip: per questo sta nel mirror.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// La cornice della pagina (15-10-2026, `cornici.rs`): assente = la
    /// predefinita del progetto, `null` = nessuna, un id = quella cornice.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::cornici::tre_stati"
    )]
    pub cornice: Option<Option<String>>,
    /// P1 (17-10-2026): presente = la pagina si apre solo come finestra, da un
    /// bottone `open_popup`; non entra nei navigatori. `{modale, titolo?}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finestra: Option<Value>,
    /// I parametri della finestra (`[{name, default?}]`, come i faceplate).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finestra_parametri: Option<Value>,
}

impl SynopticPage {
    /// La pagina è una finestra dichiarata **non modale**?
    ///
    /// `finestra` è un `Value` grezzo qui dentro (questo è lo specchio del
    /// tipo TS, non il modello del motore), quindi si legge il campo invece di
    /// deserializzare. Il web tratta l'assenza di `modale` come `true`, e si
    /// fa lo stesso: solo un `modale: false` scritto è non modale.
    pub fn finestra_non_modale(&self) -> bool {
        self.finestra
            .as_ref()
            .and_then(|f| f.get("modale"))
            .and_then(Value::as_bool)
            == Some(false)
    }
}

/// «variabile = valore» di un bottone che assegna (11-10-2026).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Assegnazione {
    pub tag: String,
    pub valore: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynopticObject {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub obj_type: String,
    pub x: f64,
    pub y: f64,
    // Geometry
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// The edges of the free area of the frame that the object follows when
    /// the frame changes (16-12-2026): `top`, `bottom`, `left`, `right`. The
    /// editor moves the object; the runtime only keeps the field. Absent: the
    /// top left corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area_anchor: Option<Vec<String>>,
    // Appearance
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    // Universal background layer (color + image URL) drawn behind the
    // object's own content — same convention grid cells already used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_image: Option<String>,
    // Chart axes/grid colors (trend today, shared by future chart widgets).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axis_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_color: Option<String>,
    /// Chart grid (bar chart since phase B3): the style of the lines. Absent = lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_style: Option<String>,
    /// Chart grid: the width of the lines in px. Absent = 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_line_width: Option<f64>,
    /// Chart grid: one marked line every N; N-1 thin lines between two ticks. Absent = 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_major_every: Option<f64>,
    /// Chart grid: the line of the zero. Absent = true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zero_line: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<f64>,
    // Line endpoint
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x2: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y2: Option<f64>,
    // Tag binding
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// Come si legge il valore del tag. Il segnaposto è `{value}`, e il testo
    /// attorno resta: `"{value:.1f} bar"` → `12.3 bar`.
    ///
    /// Numeri: `{value:.2f}` decimali fissi, `{value:+.1f}` col segno,
    /// `{value:,.2f}` con le migliaia, `{value:.2e}` esponenziale,
    /// `{value:.1%}` percentuale.
    ///
    /// Durate, su un numero di **secondi**: `{value:hms}` → `5372:04:37`
    /// (le ore non si azzerano a 24), `{value:hm}` → `5372:04`,
    /// `{value:dhms}` → `223d 20:04:37`.
    ///
    /// Istanti, su **millisecondi dall'epoca** (il tipo `datetime`):
    /// `{value:date}` → `2026-09-22`, `{value:time}` → `11:04:39`,
    /// `{value:datetime}` → entrambi. Sempre in **UTC**: il pannello non
    /// linka una libreria di fusi orari.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    // Text / label
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    // Control write
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_value: Option<Value>,
    // F3 — pipeline di comando
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button_mode: Option<String>,
    /// Assegnazioni del bottone (11-10-2026, piano colore-e-assegnazioni):
    /// `[{ tag, valore }]`, scritte in ordine al clic al posto di
    /// `write_value`. Opaco qui come gli altri valori da scrivere: lo leggono
    /// il viewer web e LVGL, lo controlla il validatore.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assegnazioni: Option<Vec<Assegnazione>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_confirm: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_role_effect: Option<String>,
    // F4 — allarmi e qualità per-oggetto
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blink_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blink_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blink_rate_ms: Option<f64>,
    /// Come lampeggia: "step" acceso/spento (default) o "fade", la luminosità
    /// che respira fino a `blink_fade_depth`. Stesse condizioni di `blink_mode`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blink_style: Option<String>,
    /// Fondo del respiro del lampeggio sfumato, −100…0 % (default −60).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blink_fade_depth: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_alarm_state: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bad_value_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stale_after_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critical: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_reason: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_on_release: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write_deadband: Option<f64>,
    /// Slider (revisione, fase 2): colore della parte vuota della traccia,
    /// spessore in px, posizione del valore (`sotto|sopra|dentro|cursore`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_track_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_track_thickness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_value_position: Option<String>,
    /// Slider (fase 3): lo stile, l'icona della piastra, l'opacità della traccia vuota.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_track_opacity: Option<f64>,
    /// Slider (fase 4): tacche marcate e di divisione nelle unità del valore,
    /// i loro numeri, l'aggancio, le bande dei limiti (`sempre|in_allarme|mai`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_tick_major: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_tick_minor: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_tick_labels: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_snap_ticks: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_bands: Option<String>,
    /// Slider (fase 5): l'origine del riempimento (bipolare), il tag del
    /// valore misurato e il colore del suo segno.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_origin: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_pv_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_pv_color: Option<String>,
    /// Slider (fase 6): il valore di riposo della molla; presente = la molla c'è.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider_rest_value: Option<f64>,
    /// Universale: l'opacità di `bg_image`, 0-100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_image_opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unchecked_value: Option<Value>,
    // Navigation
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_page: Option<String>,
    // Page navigator (`page_navigator`): un bottone per pagina, dall'albero delle pagine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_orientation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_fill: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_btn_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_gap: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_active_fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_active_color: Option<String>,
    /// Where the entries come from. Absent or unknown: `drill` (13-12-2026), one
    /// line that goes down the tree with «back»; `all` is every page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_node: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_breadcrumb: Option<bool>,
    /// Lines of buttons of the page navigator, 1–4 (03-12-2026): rows, or
    /// columns when vertical; with `nav_source: levels`, one level per line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_lines: Option<f64>,
    /// The lines in the opposite order (04-12-2026): line 1 at the bottom, or
    /// on the right when vertical.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_lines_reversed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_items: Option<Value>,
    /// Extra buttons of the page navigator, `[{page_id, label?, order?}]`: they
    /// open the chosen page (to enter a sub-menu or to leave it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_links: Option<Value>,
    /// The text of the «back» button of a navigator with `nav_source: drill`
    /// (13-12-2026). Absent: «‹ Back» in the language of the contents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nav_back_label: Option<String>,
    // Numeric range
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// The unit of measure: a unit of the list of units
    /// (`tests/fixtures/units.json`: «kW», «°C», «m³/h», «bar») or a free
    /// text. Without the field, the unit of the tag; an empty text, no unit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    // Thresholds
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warn_low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warn_high: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_high: Option<f64>,
    // LED
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_value: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off_color: Option<String>,
    // Flags
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_value: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation: Option<String>,
    // Radio options / table rows (generic JSON arrays)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_rows: Option<Value>,
    // Trend chart
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y_min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y_max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra_tags: Option<Vec<String>>,
    /// When true, backfills from the OPC-UA server's historian on mount.
    /// Was missing from this mirror (same round-trip-drop gap as
    /// `auto_rotate_skip` above) — the checkbox in the editor appeared to
    /// work until the next save/reload silently reset it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opcua_backfill: Option<bool>,
    /// Per-trace style overrides (width/dash/fill/smooth/color), parallel to
    /// [tag, ...extra_tags]. Generic JSON passthrough like `options`/`table_rows`
    /// above — the frontend owns the shape (see TrendSeriesStyle in types/index.ts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_series_styles: Option<Value>,
    /// Seconds moved per ◀/▶ pan click on the compact Trend widget. Defaults
    /// to 25% of window_s when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pan_step_s: Option<f64>,
    /// Side of the buttons of the trend (↶ ⟲ ⬇ CSV ⤢ ◀ ▶), in % of the shorter
    /// side of the object, from 28 to 48 px. It is also the margin of a finger
    /// tap on the pinned values line. Default 10.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_button_pct: Option<f64>,
    /// Maximum number of measure markers in the expanded view, from 2 to 6.
    /// Past the maximum, the oldest marker goes away. Default 2.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_max_markers: Option<f64>,
    // Trend date/time format (axis labels + hover tooltip)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_dt_date_order: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_dt_separator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_dt_time_format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_dt_show_seconds: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_dt_show_year: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_dt_two_lines: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_dt_always_show_date: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_show_thresholds: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_show_alarm_markers: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_log_scale: Option<bool>,
    /// Tracce unificate del trend (migrazione 2026-08-23): [{tag,label,color,…}].
    /// I campi legacy tag/extra_tags/trend_series_styles/line_color restano per
    /// i progetti non ancora ri-salvati.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trend_tags: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub datalog_page_size: Option<f64>,
    // F6.6/F6.10 — simboli N-stati, rotazione, flusso pipe
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_states: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_spin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_spin_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_spin_s: Option<f64>,
    /// The live parts of a symbol bound to a tag or to a fixed value: part id
    /// of the manifest → `{tag?, value?, min?, max?}`. The tag wins; without
    /// it, the fixed value. min/max scale a number to the fraction (needle and
    /// level 0..100 by default, slide 0..1). Needle proportional to the value,
    /// lever open and lamp lit if true; rotor, vibrate and pulse move while
    /// true; signal takes the entry the value matches. A rotor or a level
    /// left out follows the symbol's own setting (symbol_spin, fill_level_tag).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_parts: Option<Value>,
    /// Fase 4 (M7): sovrascritture dello stile del progetto per questo simbolo
    /// di libreria. Assenti = vale `project.symbol_style`, poi il disegno.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_body_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_content_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_volume: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_outline_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_outline_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_blink_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_level_transition_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipe_flow: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipe_flow_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion_path: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion_min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion_max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion_anchor: Option<String>,
    // F7.6 — rifiniture di forma (rect/ellipse, gauge, led, grid, image)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_gradient: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_zones: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_ticks: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_start_angle: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_end_angle: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_sp_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_sp_color: Option<String>,
    // Phase 2 of the gauge plan: the drawing fields. Absent: the value of
    // the style (`hmi-core/src/gauge_style.rs`).
    /// `classic` | `arc` | `ring` (phase 3); absent: classic.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_track_thickness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_track_cap: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_track_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_zone_opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_needle_shape: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_needle_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_needle_length: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_hub_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_minor_ticks: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_tick_length: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_tick_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_tick_color: Option<String>,
    /// The colour of the numbers of the scale (13-12-2026, the gauge presets).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_number_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_tick_labels: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_dial_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_bezel_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_bezel_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_value_position: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge_label_position: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub led_shape: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_gap: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_padding: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_fit: Option<String>,
    // F7.4 — testo multiriga
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_wrap: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_valign: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    // F7.2 — bar chart
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_mode: Option<String>,
    /// Bar chart: the number of ticks on the value axis. Per series: absent or 0 = none. Shared scale: absent = from the length of the axis, 0 or 1 = none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_ticks: Option<f64>,
    /// Bar chart (phase B3): per_series (absent, each series has its own min/max) or shared (one round scale for all the bars).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_scale: Option<String>,
    /// Bar chart (phase B4): the angle of the names under the columns, 0 (absent), 45 or 90 degrees counterclockwise. Vertical charts with the bars side by side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_label_angle: Option<f64>,
    /// Bar chart (phase B4): the values turned by 90 degrees, side by side and in the segments of a stacked bar. Vertical charts only. Absent = false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_values_vertical: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_show_legend: Option<bool>,
    /// Bar chart (phase B5): where the legend is, bottom (absent), right or top.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_legend_position: Option<String>,
    /// Bar chart (phase B5): the legend entries in rows (absent) or in columns.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_legend_order: Option<String>,
    /// Bar chart (phase B5): the columns of the legend. Absent = 2 under and over the chart, 1 at its right; 0 = as many as fit; 1 to 6.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_legend_columns: Option<f64>,
    /// Bar chart (phase B5): the value of each series beside its name in the legend. Absent = false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_legend_values: Option<bool>,
    /// Bar chart (phase B6), side by side only: the order of the bars, `none` (absent), `desc` or `asc`, on their drawn
    /// length.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_sort: Option<String>,
    /// Bar chart (phase B6), side by side only: the track of each bar, the colour of its series at 15 %. Absent = false.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_track: Option<bool>,
    // F7.3 — pie chart
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_label_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_group_below_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_group_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_group_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_explode_px: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_hole_color: Option<String>,
    // F7.1 — table 2.0 (le opzioni per-riga viaggiano dentro table_rows, Value)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_columns: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_sortable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_filterable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_font_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_label_header: Option<String>,
    // F7.5 — allarmi: ACK massivo, messa in silenzio, storico piazzabile
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_show_ack_all: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_show_shelve: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_shelve_minutes: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_history_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_bell_sound: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_bell_sound_severities: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_bell_sound_repeat_s: Option<f64>,
    // XY plot (live point + trail, not a time series).
    /// Coppie multiple (F5.3x/T-70, 2026-09-12): [{tag,y_tag,label,color,width,dash}].
    /// Il legacy `tag`(sopra)/`y_tag`(sotto) — una coppia sola — resta per i
    /// progetti non ancora ri-salvati, stesso taglio di `trend_tags`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy_series: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy_trail_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy_sample_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy_x_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy_y_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy_x_min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy_x_max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy_y_min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy_y_max: Option<f64>,
    // Layer / visibility (cross-cutting)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z_index: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_tag: Option<String>,
    // Event handlers — function name to invoke on press/release.
    // Previous inline-Python `on_press` / `on_release` strings are now
    // function references resolved against `Project.functions` at run time.
    // (The legacy raw-code form is intentionally not honoured anymore.)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_press_fn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_release_fn: Option<String>,
    /// Per-binding overrides for the picked function's parameters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_press_args: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_release_args: Option<Value>,
    // Text object styling
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    /// Corpo dell'etichetta di un oggetto a due testi (21-10-2026): `radio`,
    /// `slider`. `font_size` resta il corpo del testo primario. Senza questo
    /// campo qui, la GET di un sinottico lo lascerebbe per strada.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_font_size: Option<f64>,
    /// Corpo dei pulsantini di comando dentro un oggetto (22-10-2026): il ✓ e
    /// il ⌨ di un `setpoint`. Qui per lo stesso motivo di `label_font_size`:
    /// senza, la GET di un sinottico lo lascia per strada.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button_font_size: Option<f64>,
    /// Background of the ✓ of a `setpoint`, in the row and in the keypad
    /// (19-11-2026). Default `#DD5D21` on both engines (`colori-predefiniti.json`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_fill: Option<String>,
    /// Corpo dell'unità di misura (25-10-2026): `gauge` e `kpi_tile`, dove
    /// valore e unità hanno corpi diversi. Stesso motivo di `label_font_size`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit_font_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<Value>, // string ("bold") or number (700)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_anchor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color_by_threshold: Option<bool>,
    // Built-in SCADA symbol (type === "symbol")
    /// Quale simbolo disegnare: un builtin (`pump`, `valve`…), un simbolo della
    /// libreria SCADA 2.5D (`lib:<famiglia>/<slug>`, con parti vive: il corpo
    /// prende il colore di stato, `fill_level_tag` riempie i serbatoi,
    /// `symbol_spin` fa girare i rotori) — l'elenco completo è in
    /// `FIELD_ENUMS` — oppure `custom:<id>` per un simbolo caricato nel
    /// progetto. Per un impianto nuovo preferire i `lib:`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_off_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_on_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_alarm_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_tag: Option<String>,
    /// Rotation in degrees around the bounding-box centre.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    /// Mirror along the vertical axis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip_h: Option<bool>,
    /// Mirror along the horizontal axis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip_v: Option<bool>,
    /// Opacity 0..1 (default 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    /// Luminosità −100…+100 % (default 0): negativa verso il nero, positiva
    /// verso il bianco, su tutto l'oggetto. Legabile con `bindings.brightness`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f64>,
    /// Optional CSS transition duration (ms) for CSS-animatable bound props
    /// (fill / stroke / opacity / transform). 0 or absent → no animation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transition_duration_ms: Option<u64>,
    /// Generic prop-to-tag bindings. Keys are SynopticObject prop names.
    /// F2: il valore può essere una stringa (tag id, forma storica) oppure un
    /// oggetto BindingSpec {tag, in_min…out_max, clamp} / {expr}. Passthrough
    /// opaco: il runtime non lo interpreta, lo conserva e lo serve alla SPA.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bindings: Option<std::collections::HashMap<String, serde_json::Value>>,
    // Grid layout object (type === "grid")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_rows: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_cols: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub col_widths: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_heights: Option<Value>,
    // `grid_cells` is an opaque JSON array of GridCell records. Recent
    // additions on the TS side (`sub` mini-grids for split cells, merge
    // spans via rowspan/colspan) ride along without schema changes here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_cells: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_show_borders: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid_border_color: Option<String>,
    // Quality dot
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_dot: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_dot_good_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_dot_bad_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_dot_uncertain_color: Option<String>,
    // Editor-only metadata
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    // Built-in runtime action — opaque JSON so we don't need to mirror the
    // TypeScript discriminated union on the Rust side. The runtime SPA reads
    // the raw `type` field directly; the backend never interprets it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button_action: Option<Value>,
    // Alarm viewer (type === "alarm_viewer") — pre-existing widget, these 8
    // fields were never mirrored here: every save silently dropped them, the
    // same class of bug documented above for auto_rotate_skip/opcua_backfill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_max_rows: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_severities: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_id_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_show_ack: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_show_ts: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_show_empty: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_viewer_bg_color: Option<String>,
    // Alarm bell (type === "alarm_bell") — new in this session (T-42), mirrored
    // from day one so it doesn't repeat the alarm_viewer gap above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_bell_id_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_bell_severities: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_bell_show_history: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_bell_show_shelve: Option<bool>,
    // Alarm banner (type === "alarm_banner") — new in this session (T-43),
    // mirrored from day one, same reasoning as alarm_bell above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_banner_id_prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm_banner_severities: Option<Value>,
    // Recipe panel (type === "recipe_panel") — new in this session, mirrored
    // from day one, same reasoning as alarm_bell/alarm_banner above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recipe_panel_id_prefix: Option<String>,
    // Data e ora (type === "clock"), piano cornici di pagina del 15-10-2026.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_formato: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_secondi: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_modello: Option<String>,
    // Sparkline (type === "sparkline") — same pre-existing gap as alarm_viewer above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spark_window_s: Option<f64>,
    /// `kpi_tile`: a line under the value with the time-weighted mean of the
    /// window `spark_window_s` (29-11-2026). Off when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_mean: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spark_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spark_stroke_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spark_fill: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spark_fill_opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spark_show_last: Option<bool>,
    /// Polilinea: chiusa (l'ultimo punto torna al primo, e si può riempire).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<bool>,
    /// Poligono: numero di lati, 3…24 (default 6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sides: Option<f64>,
    /// Poligono: stella, vertici alternati fra raggio pieno e `star_inner`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub star: Option<bool>,
    /// Poligono a stella: raggio interno in % (default 50).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub star_inner: Option<f64>,
    // Pipe / connector (type === "pipe") — same pre-existing gap.
    // Anche i punti della polilinea (`polyline`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub points: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipe_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipe_gradient: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient_light_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient_dark_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_level_tag: Option<String>,
    /// La variabile che un **simbolo** scrive al clic (14-10-2026, piano
    /// strumenti-simboli-comandi, ramo 2). Separata da `state_tag` perché un
    /// pulsante di marcia scrive START e mostra RUNNING; separata da `tag`
    /// perché sul simbolo quello alimenta qualità e stale. Presente (anche
    /// vuota) = il simbolo comanda, con `button_mode` e le altre regole del bottone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_level_scale: Option<String>,
    /// L'intervallo del livello (03-11-2026): la frazione è
    /// (valore − min) / (max − min), e vince su `fill_level_scale`. Senza scala
    /// e senza questi due, `applica_predefiniti_tag` li prende da `range_lo` e
    /// `range_hi` del tag di livello, per il pannello LVGL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_level_min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_level_max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_marker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_marker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker_size: Option<f64>,
    /// The labels along a pipe (phase B3, 02-12-2026): `[{text, tag, format,
    /// position, offset, color, font_size}]`. The frontend owns the shape, as
    /// for `trend_tags`. It replaces `pipe_label`, `pipe_label_tag`,
    /// `pipe_label_format` and `pipe_label_offset`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipe_labels: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke_dasharray: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_obj_id: Option<String>,
    /// Dove si aggancia il capo iniziale: uno dei cinque punti del riquadro
    /// (`top`, `bottom`, `left`, `right`, `center`) o, su un simbolo di
    /// libreria, l'id di una sua bocca (`n-left`, `n-top-2`…; vedi `SYMBOL_PORTS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_port: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_obj_id: Option<String>,
    /// Dove si aggancia il capo finale: come `from_port`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_port: Option<String>,
    // Faceplate instance (type === "faceplate") — same pre-existing gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faceplate_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faceplate_params: Option<Value>,
    /// How the content follows the instance box (25-11-2026): absent = its own
    /// size (times `faceplate_zoom`); `"stretch"` = positions and sizes per
    /// axis, fonts by the smaller factor; `"fit"` = one factor, the smaller,
    /// centred. `true` (projects saved before 25-11-2026) reads as `"stretch"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faceplate_scale: Option<Value>,
    /// The content at its own size times this factor (25-11-2026). Written by
    /// «Change resolution» with the page factor; absent = 1. Not used when
    /// `faceplate_scale` is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faceplate_zoom: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faceplate_overrides: Option<Value>,
    /// The composed page for a viewer only, never in a file (defect 14 of
    /// sws-validator, 02-12-2026): on a faceplate instance, the unit and the
    /// decimals of the tags its children read, by tag id. The panel has no
    /// `TagDef`; it completes the labels of a pipe child with them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_tag_defaults: Option<Value>,
    // Text list (type === "text_list") — same pre-existing gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_list_entries: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_list_default: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_list_default_color: Option<String>,
    // Bar chart (type === "bar_chart") — same pre-existing gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_series: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_orientation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_show_values: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_show_labels: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_show_thresholds: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_gap: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bar_y_label: Option<String>,
    // Pie / donut chart (type === "pie_chart") — same pre-existing gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_slices: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_inner_ratio: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_show_labels: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_center_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_center_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_center_format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pie_show_legend: Option<bool>,
    // Language selector (type === "lang_selector") — same pre-existing gap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_lang: Option<String>,
    // Energy (type === "energy_view", 06-12-2026, plan 2026-11-01-gestione-energia).
    /// The node the object starts from: a consumer or a group of the energy
    /// section. Absent = the house.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_node: Option<String>,
    /// The period it opens on: `day` (the hours), `month` (the days) or `year`
    /// (the months). Absent = `day`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_period: Option<String>,
    /// The tiles of the totals. Absent = shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_show_totals: Option<bool>,
    /// The flow grid / production / storage / house with the live power.
    /// Absent = shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_show_flow: Option<bool>,
    /// The breakdown by consumer, with «not attributed». Absent = shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_show_breakdown: Option<bool>,
}

// Note: `symbol_kind` and `symbol_path` are NOT stored on the object —
// they are properties of the SymbolMeta registry on the editor side.
// The object carries only `symbol_id`; the renderer looks the kind up.

// ── T-52: il fuori pagina ────────────────────────────────────────────────────
//
// Adattatore sottile verso `hmi_core::geometry`, che è dove sta la definizione.
// Qui non si ridefinisce niente: si estraggono i numeri da questo mirror, che
// ha una forma sua (`x`/`y` sono `f64` nudi, `points` è un `Value` opaco) e non
// coincide con quella del mirror LVGL. Il gemello in TypeScript è `isOffPage`
// in `editor/src/pageLayout.ts`.
impl SynopticObject {
    /// I waypoint di una pipe, letti dal passthrough JSON. Un punto malformato
    /// viene saltato invece di far fallire tutto: questo campo non è tipizzato
    /// da nessuna parte del percorso, e un dato storto in un file non deve
    /// impedire di dire dove sta il resto dell'oggetto.
    fn punti(&self) -> Vec<(f64, f64)> {
        let Some(v) = self.points.as_ref().and_then(|p| p.as_array()) else {
            return Vec::new();
        };
        v.iter()
            .filter_map(|p| Some((p.get("x")?.as_f64()?, p.get("y")?.as_f64()?)))
            .collect()
    }

    pub fn bbox(&self) -> hmi_core::BBox {
        hmi_core::bbox_of(
            &self.obj_type,
            self.x,
            self.y,
            self.width.unwrap_or(0.0),
            self.height.unwrap_or(0.0),
            self.x2,
            self.y2,
            &self.punti(),
        )
    }

    /// Vero se l'oggetto è interamente fuori dal foglio, e quindi non va
    /// disegnato né controllato.
    ///
    /// Le pipe **agganciate** non lo sono mai: con `from_obj_id`/`to_obj_id` la
    /// geometria vera è dove stanno i capi, e una pipe ancorata con `points`
    /// vuoti vive nel file come [(0,0),(0,0)]. Per parcheggiarne una si
    /// staccano i capi. Identico al gemello TypeScript.
    pub fn is_off_page(&self, page: &SynopticPage) -> bool {
        if self.from_obj_id.is_some() || self.to_obj_id.is_some() {
            return false;
        }
        hmi_core::is_off_page(&self.bbox(), page.width, page.height)
    }
}

/// The `tag` of each entry of a list (the labels of a pipe, the traces of a
/// trend), without the empty ones.
fn tags_in_list(list: Option<&Value>) -> impl Iterator<Item = String> + '_ {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|l| l.get("tag").and_then(Value::as_str))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

/// Il tag è la fonte di verità (F1.2): unità, decimali, intervallo e limiti
/// del `TagDef` diventano i predefiniti dell'oggetto, e quello che l'oggetto
/// scrive resta suo. Gemello di `applyTagDefaults` in `SvgCanvas.tsx`, che il
/// web applica da sé; il pannello LVGL non ha i `TagDef`, e li riceve così
/// nella pagina composta (revisione dello slider, fase 1, 30-10-2026). Solo
/// gli oggetti della pagina: i figli di griglie e faceplate restano come sono.
///
/// **Anche le foglie** (02-11-2026): un oggetto su `inverter.grid_power` non
/// trovava niente, perché quel percorso non è un tag ma una foglia del tipo
/// della variabile `inverter`, e l'unità sta nel suo membro. Il web la
/// prendeva già (`descrizioniDeiTag`); il pannello no.
pub fn applica_predefiniti_tag(
    objects: &mut [SynopticObject],
    tags: &[hmi_core::TagDef],
    types: &[hmi_core::TypeDef],
) {
    let mut foglie: std::collections::HashMap<String, Predefiniti> =
        std::collections::HashMap::new();
    // Gli id da risolvere: il tag dell'oggetto e, per serbatoi e tubi, quello
    // del livello (03-11-2026).
    let ids = |o: &SynopticObject| {
        [o.tag.clone(), o.fill_level_tag.clone()]
            .into_iter()
            .flatten()
            .chain(tags_of_parts(o.symbol_parts.as_ref()))
            .chain(tags_in_list(o.pipe_labels.as_ref()))
            .chain(tags_in_list(o.trend_tags.as_ref()))
            .collect::<Vec<_>>()
    };
    for o in objects.iter() {
        for id in ids(o) {
            if foglie.contains_key(&id) || tags.iter().any(|t| t.id == id) {
                continue;
            }
            let radice = id.split(['.', '[']).next().unwrap_or(&id);
            let Some(t) = tags.iter().find(|t| t.id == radice) else {
                continue;
            };
            let Ok(Some(forma)) = hmi_core::Forma::da_tag(t, types) else {
                continue;
            };
            for f in forma.foglie(&t.id, types) {
                if let Some(m) = f.membro {
                    foglie
                        .entry(f.percorso)
                        .or_insert(Predefiniti::da_membro(&m));
                }
            }
        }
    }
    let def_di = |id: &str| match tags.iter().find(|t| t.id == id) {
        Some(t) => Some(Predefiniti::da_tag(t)),
        None => foglie.get(id).cloned(),
    };
    for o in objects {
        // Il livello: senza una scala scelta e senza un intervallo scritto,
        // quello del tag — lo stesso che il web calcola in `canvas/livello.ts`.
        if o.fill_level_scale.is_none() && o.fill_level_min.is_none() && o.fill_level_max.is_none()
        {
            if let Some(d) = o.fill_level_tag.as_deref().and_then(def_di) {
                if let (Some(lo), Some(hi)) = (d.range_lo, d.range_hi) {
                    if hi > lo {
                        o.fill_level_min = Some(lo);
                        o.fill_level_max = Some(hi);
                    }
                }
            }
        }
        // The parts of a symbol bound to a tag (plan 2026-11-29-valore-nei-
        // simboli): unit and decimals, for the values written in the symbol.
        // The web does the same with `partsWithTagDefaults`.
        // The labels of a pipe (phase B3, 02-12-2026): without a format, the
        // value uses the unit and the decimals of the tag. The web reads the
        // tag (`pipeLabelText`); the panel finds them written in the label.
        if let Some(labels) = o.pipe_labels.as_mut().and_then(Value::as_array_mut) {
            for l in labels.iter_mut().filter_map(Value::as_object_mut) {
                let senza_formato = l
                    .get("format")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty);
                if !senza_formato {
                    continue;
                }
                let Some(d) = l.get("tag").and_then(Value::as_str).and_then(def_di) else {
                    continue;
                };
                if let (None, Some(u)) = (l.get("unit"), d.unit) {
                    l.insert("unit".into(), Value::String(u));
                }
                if let (None, Some(dec)) = (l.get("decimals"), d.decimals) {
                    l.insert("decimals".into(), Value::from(dec));
                }
            }
        }
        // The traces of a trend (phase T3 of the trend plan, 11-12-2026): the
        // readings on the panel use the unit and the decimals of the tag. The
        // web reads the tag (`traceReadingFormats` in `SvgCanvas.tsx`).
        if let Some(traces) = o.trend_tags.as_mut().and_then(Value::as_array_mut) {
            for t in traces.iter_mut().filter_map(Value::as_object_mut) {
                let Some(d) = t.get("tag").and_then(Value::as_str).and_then(def_di) else {
                    continue;
                };
                if let (None, Some(u)) = (t.get("unit"), d.unit) {
                    t.insert("unit".into(), Value::String(u));
                }
                if let (None, Some(dec)) = (t.get("decimals"), d.decimals) {
                    t.insert("decimals".into(), Value::from(dec));
                }
            }
        }
        if let Some(parts) = o.symbol_parts.as_mut().and_then(Value::as_object_mut) {
            for b in parts.values_mut().filter_map(Value::as_object_mut) {
                let Some(d) = b.get("tag").and_then(Value::as_str).and_then(def_di) else {
                    continue;
                };
                if let (None, Some(u)) = (b.get("unit"), d.unit) {
                    b.insert("unit".into(), Value::String(u));
                }
                if let (None, Some(dec)) = (b.get("decimals"), d.decimals) {
                    b.insert("decimals".into(), Value::from(dec));
                }
            }
        }
        let Some(def) = o.tag.as_deref().and_then(def_di) else {
            continue;
        };
        o.unit = o.unit.take().or(def.unit);
        o.decimals = o.decimals.or(def.decimals);
        o.min = o.min.or(def.range_lo);
        o.max = o.max.or(def.range_hi);
        o.warn_low = o.warn_low.or(def.limit_lo);
        o.alarm_low = o.alarm_low.or(def.limit_lo_lo);
        o.warn_high = o.warn_high.or(def.limit_hi);
        o.alarm_high = o.alarm_high.or(def.limit_hi_hi);
    }
}

/// The parameters of an instance with the defaults of the definition: the
/// value of the instance when it is not empty, else the declared `default`.
/// Twin of `parametri_effettivi` (LVGL) and `effectiveFaceplateParams` (web).
fn parametri_effettivi(
    declared: &[Value],
    instance: Option<&Value>,
) -> std::collections::HashMap<String, String> {
    let text = |v: &Value| match v {
        Value::String(s) => Some(s.clone()),
        Value::Null => None,
        other => Some(other.to_string()),
    };
    let given = instance.and_then(Value::as_object);
    let mut out = std::collections::HashMap::new();
    for p in declared {
        let (name, default) = match p {
            Value::String(n) => (n.as_str(), None),
            Value::Object(m) => match m.get("name").and_then(Value::as_str) {
                Some(n) => (n, m.get("default")),
                None => continue,
            },
            _ => continue,
        };
        let value = given
            .and_then(|g| g.get(name))
            .and_then(text)
            .filter(|v| !v.is_empty())
            .or_else(|| default.and_then(text));
        if let Some(v) = value {
            out.insert(name.to_string(), v);
        }
    }
    for (k, v) in given.into_iter().flatten() {
        if let Some(v) = text(v).filter(|v| !v.is_empty()) {
            out.entry(k.clone()).or_insert(v);
        }
    }
    out
}

/// `{param}` replaced in each string of a child, except `id` and `type`.
/// A placeholder without a value stays `{name}`, as on the panel.
fn sostituisci_segnaposti(v: &Value, params: &std::collections::HashMap<String, String>) -> Value {
    match v {
        Value::String(s) => {
            let mut out = s.clone();
            for (k, val) in params {
                out = out.replace(&format!("{{{k}}}"), val);
            }
            Value::String(out)
        }
        Value::Array(a) => Value::Array(
            a.iter()
                .map(|x| sostituisci_segnaposti(x, params))
                .collect(),
        ),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| {
                    let keep = k == "id" || k == "type";
                    (
                        k.clone(),
                        if keep {
                            x.clone()
                        } else {
                            sostituisci_segnaposti(x, params)
                        },
                    )
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Fills `child_tag_defaults` of each faceplate instance: its children with
/// the parameters replaced go through `applica_predefiniti_tag`, and the unit
/// and the decimals it writes in the labels of a pipe are kept by tag.
/// `defs` gives the definition of a faceplate id. For now only the pipe
/// labels: they are what the panel reads from here (defect 14).
pub fn predefiniti_dei_figli(
    objects: &mut [SynopticObject],
    defs: &std::collections::HashMap<String, FaceplateDef>,
    tags: &[hmi_core::TagDef],
    types: &[hmi_core::TypeDef],
) {
    for o in objects.iter_mut().filter(|o| o.obj_type == "faceplate") {
        let Some(def) = o.faceplate_id.as_deref().and_then(|id| defs.get(id)) else {
            continue;
        };
        let params = parametri_effettivi(&def.params, o.faceplate_params.as_ref());
        let mut children: Vec<SynopticObject> = def
            .objects
            .iter()
            .filter(|c| c.get("type").and_then(Value::as_str) == Some("pipe"))
            .filter_map(|c| {
                let mut v = sostituisci_segnaposti(c, &params);
                let m = v.as_object_mut()?;
                for k in ["x", "y"] {
                    m.entry(k).or_insert(Value::from(0.0));
                }
                m.entry("id").or_insert(Value::from(""));
                serde_json::from_value(v).ok()
            })
            .collect();
        if children.is_empty() {
            continue;
        }
        applica_predefiniti_tag(&mut children, tags, types);
        let mut out = serde_json::Map::new();
        for c in &children {
            for l in c
                .pipe_labels
                .as_ref()
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(tag) = l
                    .get("tag")
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty())
                else {
                    continue;
                };
                let mut d = serde_json::Map::new();
                for k in ["unit", "decimals"] {
                    if let Some(x) = l.get(k) {
                        d.insert(k.into(), x.clone());
                    }
                }
                if !d.is_empty() {
                    out.entry(tag.to_string()).or_insert(Value::Object(d));
                }
            }
        }
        if !out.is_empty() {
            o.child_tag_defaults = Some(Value::Object(out));
        }
    }
}

/// The tags bound to the parts of a symbol (`symbol_parts`).
fn tags_of_parts(parts: Option<&Value>) -> Vec<String> {
    parts
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|b| b.get("tag").and_then(Value::as_str))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// I campi che passano dal tag (o dal membro di una foglia) all'oggetto.
#[derive(Clone, Default)]
struct Predefiniti {
    unit: Option<String>,
    decimals: Option<u8>,
    range_lo: Option<f64>,
    range_hi: Option<f64>,
    limit_lo_lo: Option<f64>,
    limit_lo: Option<f64>,
    limit_hi: Option<f64>,
    limit_hi_hi: Option<f64>,
}

impl Predefiniti {
    fn da_tag(t: &hmi_core::TagDef) -> Self {
        Predefiniti {
            unit: t.unit.clone(),
            decimals: t.decimals,
            range_lo: t.range_lo,
            range_hi: t.range_hi,
            limit_lo_lo: t.limit_lo_lo,
            limit_lo: t.limit_lo,
            limit_hi: t.limit_hi,
            limit_hi_hi: t.limit_hi_hi,
        }
    }

    fn da_membro(m: &hmi_core::Membro) -> Self {
        Predefiniti {
            unit: m.unit.clone(),
            decimals: m.decimals,
            range_lo: m.range_lo,
            range_hi: m.range_hi,
            limit_lo_lo: m.limit_lo_lo,
            limit_lo: m.limit_lo,
            limit_hi: m.limit_hi,
            limit_hi_hi: m.limit_hi_hi,
        }
    }
}

/// A reusable parametric component. `objects` use `{param}` placeholders in
/// string fields (tag, label, text…). Each instance supplies concrete values.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceplateDef {
    pub id: String,
    pub label: String,
    /// Parametri del faceplate (F6.2): stringa nuda (forma storica) oppure
    /// oggetto tipizzato {name, type, default, required}. Passthrough opaco.
    #[serde(default)]
    pub params: Vec<serde_json::Value>,
    /// Template objects. Positions are relative to the faceplate origin (0,0).
    #[serde(default)]
    pub objects: Vec<serde_json::Value>,
    /// La misura dichiarata (29-10-2026): il foglio su cui il faceplate si
    /// disegna nell'IDE. Assente nei faceplate nati prima, che usano il
    /// riquadro dei figli; l'IDE la scrive al primo salvataggio, uguale a quel
    /// riquadro, così le istanze che scalano non si spostano.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
}

/// Sanitize a page name to a safe filename stem.
/// Un id per una pagina creata dal server (pagina iniziale di un progetto,
/// pagina importata): il tempo in millisecondi in esadecimale più un contatore,
/// così due chiamate nello stesso millisecondo non collidono.
pub fn nuovo_id_pagina() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{:x}{:x}", ms, N.fetch_add(1, Ordering::Relaxed))
}

pub fn safe_filename(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '/' | '\\' | '\0' => '_',
            _ => c,
        })
        .collect()
}

/// Il file di una pagina chiamata per nome del file, per nome **o per id**.
///
/// Il nome del file non coincide sempre col nome della pagina: un template ha
/// `Impianto.yaml` con dentro `name: '{{t0001}}'`. Chi chiedeva `{{t0001}}` — l'editor
/// che cancella, l'istantanea dell'assistente, il viewer con `--page` — o
/// `p_impianto` prendeva un 404 (misurato il 04-11-2026).
///
/// `Come::Leggere` accetta il nome del file così com'è (è quello che
/// `GET /api/synoptics` elenca), poi il nome della pagina, poi l'id.
/// `Come::Cancellare` vuole che **dentro** il file ci sia proprio quella pagina:
/// un file che si chiama come lei ma contiene un'altra pagina non si tocca, e
/// l'id non basta (revisione del 04-11-2026: una cancellazione per nome poteva
/// togliere la pagina sbagliata).
pub async fn trova_file_pagina(
    dir: &std::path::Path,
    name: &str,
    come: Come,
) -> Option<std::path::PathBuf> {
    #[derive(Deserialize)]
    struct Chi {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
    }
    let leggi = |p: std::path::PathBuf| async move {
        let testo = tokio::fs::read_to_string(&p).await.ok()?;
        serde_yaml::from_str::<Chi>(&testo).ok()
    };
    let diretto = dir.join(format!("{}.yaml", safe_filename(name)));
    if tokio::fs::try_exists(&diretto).await.unwrap_or(false) {
        match come {
            Come::Leggere => return Some(diretto),
            Come::Cancellare => {
                if leggi(diretto.clone()).await.is_some_and(|c| c.name == name) {
                    return Some(diretto);
                }
            }
        }
    }
    let mut voci = tokio::fs::read_dir(dir).await.ok()?;
    let mut per_id = None;
    while let Ok(Some(v)) = voci.next_entry().await {
        let p = v.path();
        if p.extension().and_then(|e| e.to_str()) != Some("yaml") || p == diretto {
            continue;
        }
        let Some(chi) = leggi(p.clone()).await else {
            continue;
        };
        if chi.name == name {
            return Some(p);
        }
        if come == Come::Leggere && per_id.is_none() && !chi.id.is_empty() && chi.id == name {
            per_id = Some(p);
        }
    }
    per_id
}

/// Per che cosa si cerca il file di una pagina: vedi [`trova_file_pagina`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Come {
    Leggere,
    Cancellare,
}

#[cfg(test)]
mod tests_fuori_pagina {
    use super::*;

    fn pagina(w: Option<f64>, h: Option<f64>) -> SynopticPage {
        let mut p: SynopticPage = serde_json::from_str(
            r#"{"id":"p","name":"P","objects":[],"background":null,"background_dark":null}"#,
        )
        .expect("pagina minima");
        p.width = w;
        p.height = h;
        p
    }

    fn oggetto(json: &str) -> SynopticObject {
        serde_json::from_str(json).expect("oggetto di prova")
    }

    /// Il mirror web legge i waypoint da un `serde_json::Value` opaco, quindi
    /// ha un pezzo di codice suo che il gemello LVGL non ha: qui si prova che
    /// dice la stessa cosa.
    #[test]
    fn le_pipe_si_misurano_sui_waypoint() {
        let pg = pagina(Some(1280.0), Some(800.0));
        let dentro = r#"{"id":"p1","type":"pipe","x":0,"y":0,
            "points":[{"x":50,"y":400},{"x":250,"y":100}]}"#;
        assert!(!oggetto(dentro).is_off_page(&pg));
        let fuori = r#"{"id":"p1","type":"pipe","x":0,"y":0,
            "points":[{"x":5000,"y":400},{"x":5200,"y":100}]}"#;
        assert!(oggetto(fuori).is_off_page(&pg));
    }

    /// Un waypoint malformato viene saltato invece di far fallire tutto:
    /// `points` non è tipizzato in nessun punto del percorso, e un dato storto
    /// in un file non deve impedire di dire dove sta il resto dell'oggetto.
    #[test]
    fn un_waypoint_storto_non_fa_esplodere_la_misura() {
        let pg = pagina(Some(1280.0), Some(800.0));
        let misto = r#"{"id":"p1","type":"pipe","x":0,"y":0,
            "points":[{"x":50,"y":400},{"y":100},"boh"]}"#;
        assert!(!oggetto(misto).is_off_page(&pg));
    }

    #[test]
    fn una_pipe_agganciata_non_e_mai_fuori_pagina() {
        let pg = pagina(Some(1280.0), Some(800.0));
        let sciolta = r#"{"id":"p1","type":"pipe","x":0,"y":0,"points":[{"x":9000,"y":9000}]}"#;
        assert!(oggetto(sciolta).is_off_page(&pg));
        let agganciata = r#"{"id":"p1","type":"pipe","x":0,"y":0,
            "points":[{"x":9000,"y":9000}],"to_obj_id":"tank"}"#;
        assert!(!oggetto(agganciata).is_off_page(&pg));
    }
}

#[cfg(test)]
mod tests_assegnazioni {
    use super::*;

    /// Il runtime non tiene i campi che non conosce: senza il campo, le
    /// assegnazioni di un bottone sparivano al primo salvataggio della pagina.
    #[test]
    fn le_assegnazioni_sopravvivono_al_giro_del_runtime() {
        let dentro = serde_json::json!({
            "id": "b1", "type": "button", "x": 0.0, "y": 0.0,
            "assegnazioni": [{ "tag": "sfondo", "valore": "#7f1d1d" }, { "tag": "modo", "valore": 2 }]
        });
        let o: SynopticObject = serde_json::from_value(dentro.clone()).unwrap();
        let fuori = serde_json::to_value(&o).unwrap();
        assert_eq!(fuori["assegnazioni"], dentro["assegnazioni"]);
    }
}

#[cfg(test)]
mod tests_predefiniti_tag {
    use super::*;

    /// Defect 14 of sws-validator: the labels of a pipe in a faceplate get
    /// the unit and the decimals of their tag on the panel too. The server
    /// gives them on the instance, after the substitution of `{flow}`.
    #[test]
    fn a_faceplate_instance_gives_the_unit_of_the_tags_of_its_children() {
        let tags: Vec<hmi_core::TagDef> =
            serde_yaml::from_str("- { id: p3.flow, unit: 'm³/h', decimals: 1 }").unwrap();
        let def: FaceplateDef = serde_yaml::from_str(
            "id: line\nlabel: Line\nparams: [{ name: flow, default: p3.other }]\nobjects:\n\
             - { id: pipe, type: pipe, points: [{x: 0, y: 0}, {x: 100, y: 0}], \
                 pipe_labels: [{ tag: '{flow}' }, { tag: '{flow}', format: '%.0f' }] }\n\
             - { id: t, type: text, x: 0, y: 0, text: '{flow}' }",
        )
        .unwrap();
        let mut objs: Vec<SynopticObject> = serde_yaml::from_str(
            "- { id: a, type: faceplate, x: 0, y: 0, faceplate_id: line, faceplate_params: { flow: p3.flow } }\n\
             - { id: b, type: faceplate, x: 0, y: 0, faceplate_id: line }\n\
             - { id: c, type: faceplate, x: 0, y: 0, faceplate_id: none }",
        )
        .unwrap();
        let defs = std::collections::HashMap::from([("line".to_string(), def)]);
        predefiniti_dei_figli(&mut objs, &defs, &tags, &[]);
        assert_eq!(
            objs[0].child_tag_defaults,
            Some(serde_json::json!({ "p3.flow": { "unit": "m³/h", "decimals": 1 } }))
        );
        // The default parameter names a tag that does not exist: nothing.
        assert_eq!(objs[1].child_tag_defaults, None);
        assert_eq!(objs[2].child_tag_defaults, None);
    }

    /// Phase T3 of the trend plan: each trace of a trend gets the unit and
    /// the decimals of its tag (or of the member, for a leaf), for the
    /// readings on the panel; what the trace writes stays.
    #[test]
    fn the_traces_of_a_trend_get_the_unit_and_the_decimals_of_their_tag() {
        let tags: Vec<hmi_core::TagDef> = serde_yaml::from_str(
            "- { id: room, unit: '°C', decimals: 1 }\n- { id: power, unit: W, decimals: 0 }",
        )
        .unwrap();
        let mut objs: Vec<SynopticObject> = serde_yaml::from_str(
            "- { id: t, type: trend, x: 0, y: 0, trend_tags: [{ tag: room }, { tag: power, unit: kW }, { tag: other }] }",
        )
        .unwrap();
        applica_predefiniti_tag(&mut objs, &tags, &[]);
        assert_eq!(
            objs[0].trend_tags,
            Some(serde_json::json!([
                { "tag": "room", "unit": "°C", "decimals": 1 },
                { "tag": "power", "unit": "kW", "decimals": 0 },
                { "tag": "other" }
            ]))
        );
    }

    #[test]
    fn il_tag_riempie_solo_quello_che_l_oggetto_non_scrive() {
        let tags: Vec<hmi_core::TagDef> = serde_yaml::from_str(
            "- { id: t, unit: '°C', decimals: 1, range_lo: 15, range_hi: 30, limit_hi: 26, limit_hi_hi: 28 }",
        )
        .unwrap();
        let mut objs: Vec<SynopticObject> = serde_yaml::from_str(
            "- { id: a, type: slider, x: 0, y: 0, tag: t, max: 25 }\n- { id: b, type: slider, x: 0, y: 0, tag: altro }",
        )
        .unwrap();
        applica_predefiniti_tag(&mut objs, &tags, &[]);
        let a = &objs[0];
        assert_eq!(
            (a.min, a.max, a.decimals),
            (Some(15.0), Some(25.0), Some(1))
        );
        assert_eq!(a.unit.as_deref(), Some("°C"));
        assert_eq!(
            (a.warn_high, a.alarm_high, a.warn_low),
            (Some(26.0), Some(28.0), None)
        );
        assert_eq!((objs[1].min, objs[1].unit.as_deref()), (None, None));
    }

    /// The parts of a symbol bound to a tag get its unit and decimals (plan
    /// 2026-11-29-valore-nei-simboli), for the values written in the symbol on
    /// LVGL; what the binding writes stays.
    #[test]
    fn the_parts_of_a_symbol_get_unit_and_decimals_from_the_tag() {
        let tags: Vec<hmi_core::TagDef> = serde_yaml::from_str(
            "- { id: tv_power, unit: W, decimals: 0 }\n- { id: room, unit: '°C', decimals: 1 }",
        )
        .unwrap();
        let mut objs: Vec<SynopticObject> = serde_yaml::from_str(
            "- { id: a, type: symbol, x: 0, y: 0, symbol_parts: { power: { tag: tv_power }, \
               t: { tag: room, decimals: 2 }, on: { value: 1 } } }",
        )
        .unwrap();
        applica_predefiniti_tag(&mut objs, &tags, &[]);
        let p = objs[0].symbol_parts.as_ref().unwrap();
        assert_eq!(
            p["power"],
            serde_json::json!({ "tag": "tv_power", "unit": "W", "decimals": 0 })
        );
        assert_eq!(
            p["t"],
            serde_json::json!({ "tag": "room", "unit": "°C", "decimals": 2 })
        );
        assert_eq!(p["on"], serde_json::json!({ "value": 1 }));
    }

    /// Un oggetto su una foglia prende unità e decimali dal membro del tipo
    /// (02-11-2026, l'inverter dal catalogo): sul pannello LVGL non li aveva.
    #[test]
    fn una_foglia_prende_unita_e_decimali_dal_membro() {
        let tags: Vec<hmi_core::TagDef> =
            serde_yaml::from_str("- { id: inverter, type_ref: inv }").unwrap();
        let types: Vec<hmi_core::TypeDef> = serde_yaml::from_str(
            "- { id: inv, members: [ { name: grid_power, data_type: i32, unit: W, decimals: 0 }, \
               { name: pv, type_ref: mppt } ] }\n\
             - { id: mppt, members: [ { name: voltage, data_type: f32, unit: V, decimals: 1, range_hi: 600 } ] }",
        )
        .unwrap();
        let mut objs: Vec<SynopticObject> = serde_yaml::from_str(
            "- { id: a, type: text, x: 0, y: 0, tag: inverter.grid_power }\n\
             - { id: b, type: gauge, x: 0, y: 0, tag: inverter.pv.voltage, unit: kV }\n\
             - { id: c, type: text, x: 0, y: 0, tag: inverter.non_c_e }",
        )
        .unwrap();
        applica_predefiniti_tag(&mut objs, &tags, &types);
        assert_eq!(
            (objs[0].unit.as_deref(), objs[0].decimals),
            (Some("W"), Some(0))
        );
        assert_eq!(
            objs[1].unit.as_deref(),
            Some("kV"),
            "quello scritto sull'oggetto vince"
        );
        assert_eq!((objs[1].decimals, objs[1].max), (Some(1), Some(600.0)));
        assert_eq!(objs[2].unit, None);
    }

    /// Il livello di un serbatoio prende l'intervallo del tag di livello
    /// (03-11-2026, tutorial T08): `livello` 0–1000 mm riempiva tutto a 100.
    /// Una scala scelta o un intervallo scritto vincono.
    #[test]
    fn il_livello_prende_l_intervallo_del_tag() {
        let tags: Vec<hmi_core::TagDef> =
            serde_yaml::from_str("- { id: livello, range_lo: 0, range_hi: 1000 }\n- { id: pct }")
                .unwrap();
        let mut objs: Vec<SynopticObject> = serde_yaml::from_str(concat!(
            "- { id: a, type: symbol, x: 0, y: 0, fill_level_tag: livello }\n",
            "- { id: b, type: symbol, x: 0, y: 0, fill_level_tag: livello, fill_level_scale: '0-100' }\n",
            "- { id: c, type: pipe, x: 0, y: 0, fill_level_tag: livello, fill_level_min: 100, fill_level_max: 900 }\n",
            "- { id: d, type: symbol, x: 0, y: 0, fill_level_tag: pct }\n",
        ))
        .unwrap();
        applica_predefiniti_tag(&mut objs, &tags, &[]);
        assert_eq!(
            (objs[0].fill_level_min, objs[0].fill_level_max),
            (Some(0.0), Some(1000.0))
        );
        assert_eq!(objs[1].fill_level_min, None, "la scala scelta vince");
        assert_eq!(
            (objs[2].fill_level_min, objs[2].fill_level_max),
            (Some(100.0), Some(900.0))
        );
        assert_eq!(objs[3].fill_level_min, None, "senza intervallo resta 0–100");
    }
}

/// La ricerca di una pagina col nome tradotto (rilievi del confronto Opus/Kimi
/// e revisione del 04-11-2026).
#[cfg(test)]
mod tests_file_pagina {
    use super::*;

    fn scrivi(d: &std::path::Path, file: &str, id: &str, name: &str) {
        std::fs::write(
            d.join(file),
            format!("id: {id}\nname: '{name}'\nobjects: []\n"),
        )
        .unwrap();
    }

    #[tokio::test]
    async fn la_pagina_si_trova_per_file_per_nome_e_per_id() {
        let d = tempfile::tempdir().unwrap();
        scrivi(d.path(), "Impianto.yaml", "p_impianto", "{{t0001}}");
        let atteso = Some(d.path().join("Impianto.yaml"));
        assert_eq!(
            trova_file_pagina(d.path(), "Impianto", Come::Leggere).await,
            atteso
        );
        assert_eq!(
            trova_file_pagina(d.path(), "{{t0001}}", Come::Leggere).await,
            atteso
        );
        assert_eq!(
            trova_file_pagina(d.path(), "p_impianto", Come::Leggere).await,
            atteso
        );
        assert_eq!(
            trova_file_pagina(d.path(), "Altro", Come::Leggere).await,
            None
        );
    }

    #[tokio::test]
    async fn per_cancellare_dentro_il_file_ci_deve_essere_quella_pagina() {
        let d = tempfile::tempdir().unwrap();
        // A, col nome tradotto, sta nel file «Impianto.yaml»; B si chiama
        // davvero «Impianto» e sta altrove.
        scrivi(d.path(), "Impianto.yaml", "p_a", "{{t0001}}");
        scrivi(d.path(), "Impianto (copia).yaml", "p_b", "Impianto");
        assert_eq!(
            trova_file_pagina(d.path(), "Impianto", Come::Cancellare).await,
            Some(d.path().join("Impianto (copia).yaml")),
            "cancellare «Impianto» tocca B, non il file di A"
        );
        assert_eq!(
            trova_file_pagina(d.path(), "{{t0001}}", Come::Cancellare).await,
            Some(d.path().join("Impianto.yaml"))
        );
        // L'id non basta per cancellare.
        assert_eq!(
            trova_file_pagina(d.path(), "p_a", Come::Cancellare).await,
            None
        );
    }
}
