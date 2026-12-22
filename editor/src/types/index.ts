import type { PortaLib } from "@/symbols/lib/manifest";

export type TagQuality = "Good" | "Bad" | "Uncertain";

export interface TagState {
  value: number | string | boolean;
  quality: TagQuality;
  timestamp_ms: number;
}

/** An edge of the free area of the frame: see `area_anchor`. */
export type AreaEdge = "top" | "bottom" | "left" | "right";

export type SynopticObjectType =
  | "rect"
  | "ellipse"
  | "line"
  | "polyline"
  | "polygon"
  | "text"
  | "image"
  // Controls
  | "button"
  | "navbutton"
  | "page_navigator"
  | "checkbox"
  | "radio"
  | "slider"
  | "setpoint"
  // Displays
  | "gauge"
  | "led"
  | "state_lamp"
  | "progress_bar"
  | "table"
  | "trend"
  | "text_list"
  | "bar_chart"
  | "pie_chart"
  | "sparkline"
  // KPI tile (F5.5): valore grande + micro-trend + confronto vs periodo precedente
  | "kpi_tile"
  // Data log (F5.4): tabella storica paginata (ts/valore/qualità) con export
  | "data_log"
  | "alarm_viewer"
  | "alarm_bell"
  | "alarm_banner"
  // Storico allarmi (F7.5): la stessa tabella della modale, piazzabile
  | "alarm_history"
  // Energy (06-12-2026): totals, bars per period, breakdown, flow
  | "energy_view"
  // Recipe list + apply, promoted from the fixed RecipeModal (RuntimeView.tsx)
  | "recipe_panel"
  // SCADA symbols (pump/valve/motor/tank/fan from the built-in library)
  | "symbol"
  // Pipe / connector (multi-waypoint path with fill-level animation)
  | "pipe"
  // Live point + trailing trail against two tags (trajectory/position, not time)
  | "xy_plot"
  // Layout
  | "grid"
  // Faceplate instance (parametric reusable component)
  | "faceplate"
  // Language switch controls (T-40): change the project content language
  | "lang_selector"
  | "lang_button"
  // Data e ora del dispositivo che mostra la pagina (piano cornici, 15-10-2026)
  | "clock";

/** Identifier of a SCADA symbol: `lib:<famiglia>/<slug>` dalla libreria
 *  (`public/symbols/lib/manifest.json`), un id builtin storico (`pump`…) che ne è
 *  alias, oppure `custom:<id>` per un simbolo del progetto. */
export type SymbolId = string;

/** Una zona colorata sull'arco di un gauge (F7.6): da `from` a `to` in unità
 *  del tag. Le zone si disegnano sul fondo scala, sotto l'arco del valore. */
export interface GaugeZone {
  from: number;
  to: number;
  color: string;
}

/** One cell in a grid layout object. */
export interface GridCell {
  row: number;
  col: number;
  rowspan?: number;
  colspan?: number;
  bg_color?: string;
  bg_image?: string;
  /** F7 — bordo di QUESTA cella, indipendente dall'interruttore
   *  `grid_show_borders` della griglia: assente = nessun bordo (comportamento
   *  invariato), presente = disegnato sempre, anche a griglia "senza bordi". */
  border_color?: string;
  /** Static visibility flag (default true). */
  visible?: boolean;
  /** Tag id whose truthy value controls visibility. */
  visible_tag?: string;
  on_press_fn?: string;
  on_release_fn?: string;
  /** Inline child object rendered centered in this cell. */
  child?: SynopticObject;
  /** Local 1×2 / 2×1 subdivision of this cell. When set, `child` is ignored
   *  and rendering recurses into `sub.a` / `sub.b`. Recursion of `sub` inside
   *  a `SubCellEntry` is intentionally not allowed in this version. */
  sub?: SubGrid;
}

/** Local mini-grid that subdivides a single `GridCell` into two slots. */
export interface SubGrid {
  /** `rows` = top/bottom split (a above, b below); `cols` = left/right split. */
  orientation: "rows" | "cols";
  /** Fractional size of slot `a` (0.05 .. 0.95). Slot `b` is the remainder. */
  ratio: number;
  a?: SubCellEntry;
  b?: SubCellEntry;
}

/** Content of one slot inside a `SubGrid`. Mirrors the customisable bits of a
 *  `GridCell` but without row/col coordinates (the slot is positional).
 *  May itself be subdivided via `sub` (recursive — no depth limit). */
export interface SubCellEntry {
  bg_color?: string;
  bg_image?: string;
  /** F7 — stesso campo di `GridCell.border_color`, stessa indipendenza da
   *  `grid_show_borders`. */
  border_color?: string;
  visible?: boolean;
  visible_tag?: string;
  on_press_fn?: string;
  on_release_fn?: string;
  child?: SynopticObject;
  /** Recursive subdivision. When set, `child` is ignored and the slot
   *  renders as a mini-grid (its two slots may each split again, ad lib). */
  sub?: SubGrid;
}

/** Path of slot keys from a top-level `GridCell` down to a nested sub-cell.
 *  Empty → the cell itself; `["a"]` → first split's slot A; `["a", "b"]` →
 *  slot A's split's slot B; and so on. */
export type SubPath = ("a" | "b")[];

/** One waypoint in a pipe/connector path. */
export interface PipePoint {
  x: number;
  y: number;
  /** Il segmento che **arriva** in questo punto va dritto, invece di girare ad
   *  angolo retto come vuole `routing: "orthogonal"` (20-10-2026). Lo si posa
   *  tenendo Shift mentre si disegna il tubo a clic. Sul primo punto non ha
   *  senso — lì non arriva niente — e viene ignorato. */
  dritto?: boolean;
}

/** One option in a radio-group. */
export interface RadioOption {
  label: string;
  value: string | number | boolean;
}

/** One row in a data table object. */
export interface TableRow {
  label: string;
  tag: string;
  format?: string;
  // ── F7.1 (Table 2.0) ────────────────────────────────────────────────────
  /** Unità mostrata nella colonna dedicata (o accodata al valore). */
  unit?: string;
  /** Decimali del valore numerico. Senza `format` vince questo. */
  decimals?: number;
  /** Cella scrivibile: il valore diventa un campo di input che scrive il tag
   *  (stessa pipeline comandi degli altri controlli, ruolo compreso). */
  writable?: boolean;
  /** Soglie per riga: colorano il valore (giallo/rosso) indipendentemente
   *  dalle soglie del tag, per tabelle di sinossi con limiti locali. */
  warn_low?: number;
  warn_high?: number;
  alarm_low?: number;
  alarm_high?: number;
}

/** Traccia unificata del trend (migrazione 2026-08-23, taglio netto):
 *  tag + stile in un'unica voce. Sostituisce il trio legacy
 *  tag/extra_tags/trend_series_styles (+line_color), che resta nel tipo solo
 *  per la migrazione automatica al load (normalizeTrendObject). */
export interface TrendTrace {
  tag: string;
  /** Nome mostrato in legenda/tooltip (fallback: l'id del tag). */
  label?: string;
  color?: string;
  /** Spessore in px. Default 1.5. */
  width?: number;
  dash?: "solid" | "dashed" | "dotted";
  fill?: boolean;
  fill_opacity?: number;
  smooth?: boolean;
  own_scale?: boolean;
  hidden?: boolean;
  /** The unit and the decimals of the tag, for the readings (phase T3 of the
   *  trend plan). The server writes them for the panel
   *  (`applica_predefiniti_tag`); the web reads the tag, and these win. */
  unit?: string;
  decimals?: number;
}

/** Una coppia X/Y del `xy_plot` (migrazione 2026-09-12, F5.3x/T-70, stesso
 *  taglio netto di `TrendTrace`): tag + stile in un'unica voce. `dash` (già
 *  usato dal trend) è anche il modo di marcare una serie come curva di
 *  riferimento/target — nessun campo `role` a parte, per non duplicare
 *  l'idea di "stile di una serie" già esistente. */
export interface XySeries {
  tag: string;
  y_tag: string;
  label?: string;
  color?: string;
  width?: number;
  dash?: "solid" | "dashed" | "dotted";
}

/** LEGACY (pre trend_tags) — per-trace style override (index 0 = the trend
 *  object's own `tag`, index i = `extra_tags[i-1]`). Migrato al load. */
export interface TrendSeriesStyle {
  color?: string;
  /** Stroke width in px. Default 1.5. */
  width?: number;
  dash?: "solid" | "dashed" | "dotted";
  /** Fill the area under the curve. */
  fill?: boolean;
  /** 0..1. Default 0.15. */
  fill_opacity?: number;
  /** Cosmetic corner-rounding (midpoint quadratic), not resampling. */
  smooth?: boolean;
  /** When true, this trace gets its own Y-axis (autofit on its own samples
   *  only), drawn as an extra labeled column on the left of the plot instead
   *  of sharing the single right-hand axis with the other traces. Default
   *  false — unaffected traces keep today's shared-scale behaviour. */
  own_scale?: boolean;
  /** Start hidden. This is the *persisted* initial visibility (saved with the
   *  synoptic); the operator can still toggle traces at runtime by clicking
   *  the legend, which is ephemeral state on top of this. */
  hidden?: boolean;
}

/**
 * Built-in runtime action for a pressable object.
 * - "login"    → opens the login modal overlay on the synoptic.
 * - "logout"   → logs out and returns to anonymous read-only.
 * - "navigate" → browser navigation to `url` (cross-page or cross-host).
 * When set, Python on_press_fn is NOT called for "login"/"logout" (the built-in
 * action takes precedence). For "navigate", on_press_fn fires first, then navigate.
 */
export type ButtonAction =
  | { type: "login" }
  | { type: "logout" }
  /** `target`: dove si apre l'URL. Assente = "blank" (scheda nuova, il
   *  sinottico resta aperto sotto) — default scelto dal maintainer 2026-08-23. */
  | { type: "navigate"; url: string; target?: "self" | "blank" }
  /** F6.3: apre un faceplate come popup, parametrizzato — il gesto SCADA
   *  "click sulla pompa → finestra della pompa". */
  | { type: "open_faceplate"; faceplate_id: string; params?: Record<string, string> }
  /** P1 (17-10-2026): apre una pagina-finestra (`SynopticPage.finestra`), con i
   *  valori dei suoi parametri. `page` è l'id della pagina. */
  | { type: "open_popup"; page: string; params?: Record<string, string> }
  /** Chiude la finestra aperta (un bottone «Chiudi» dentro la finestra). */
  | { type: "close_popup" }
  /** Opens the device control panel (plan docs/archive/2026-11-13-pannello-di-controllo.md);
   *  does nothing when the project disabled it. */
  | { type: "open_control_panel" };

export interface SynopticObject {
  id: string;
  /** Optional human-friendly name shown in the page object list. Defaults to type+suffix when omitted. */
  name?: string;
  type: SynopticObjectType;
  x: number;
  y: number;
  width?: number;
  height?: number;
  fill?: string;
  /** Universal background color, drawn behind the object's own content —
   *  same convention GridCell/SubCellEntry already used, promoted to every
   *  object. Distinct from `fill` (which is the object's own body color,
   *  e.g. a button face or a rect): this is the layer *behind* it. */
  bg_color?: string;
  /** Universal background image URL, drawn above bg_color, below content.
   *  A URL (external or a path served by the runtime), not an upload — same
   *  model as GridCell.bg_image and CustomSymbol.url. */
  bg_image?: string;
  /** Chart axes color (frame + tick labels). Trend today; meant to be shared
   *  by future chart widgets rather than one field per widget. */
  axis_color?: string;
  /** Chart grid-lines color. Trend today, same sharing intent as axis_color. */
  grid_color?: string;
  /** Chart grid (phase B3, bar chart; the trend in G1): the style of the
   *  lines. Absent = lines. */
  grid_style?: "lines" | "dashed" | "dots" | "none";
  /** Chart grid: the width of the lines in px. Absent = 1. */
  grid_line_width?: number;
  /** Chart grid: one marked line every N. The ticks are the marked lines;
   *  N−1 thin lines between two ticks, in grid_color at 50 %. Absent = 1. */
  grid_major_every?: number;
  /** Chart grid: the line of the zero. Absent = true on the bar chart, false
   *  on the trend (phase G1: the trend stays as it was). */
  zero_line?: boolean;
  /** Trend (F5.2x): scala Y logaritmica sulla scala condivisa (dominio > 0). */
  trend_log_scale?: boolean;
  /** Data log (F5.4): righe per pagina della tabella storica (default 25). */
  datalog_page_size?: number;
  /** Simbolo N-stati (F6.6): mappa valore→stato sul valore di state_tag
   *  (valore esatto o range, come text_list_entries). L'entry attiva colora
   *  il simbolo (e il badge), può lampeggiare e mostrare una label sotto.
   *  alarm_tag vince comunque. Assente = 3 stati truthy storici. */
  symbol_states?: TextListEntry[];
  /** Rotazione continua del simbolo (F6.10): "on_state" = gira quando lo
   *  stato è on, "tag" = quando symbol_spin_tag è truthy, "always" = sempre. */
  symbol_spin?: "always" | "on_state" | "tag";
  symbol_spin_tag?: string;
  /** Periodo di rotazione in secondi (default 2). */
  symbol_spin_s?: number;
  /** Simboli di libreria (`lib:…`): una parte viva del manifesto → il tag che
   *  la comanda. `min`/`max` solo per la lancetta (predefiniti 0 e 100). Piano
   *  docs/archive/2026-10-14-motore-simboli-lib.md, Fase 3 (M8). */
  symbol_parts?: Record<string, ParteLegata>;
  /** Fase 4 (M7): sovrascritture dello stile del progetto per questo simbolo di
   *  libreria. Vuoto = vale il progetto, poi il disegno. */
  symbol_body_color?: string;
  symbol_content_color?: string;
  symbol_volume?: number;
  symbol_outline_color?: string;
  symbol_outline_width?: number;
  symbol_blink_ms?: number;
  symbol_level_transition_ms?: number;
  /** Flusso animato nella pipe (F6.10): tratteggio in movimento quando
   *  pipe_flow_tag è truthy (o sempre, se non impostato); velocità/direzione
   *  dal segno del valore quando numerico. */
  pipe_flow?: boolean;
  pipe_flow_tag?: string;
  /** Movimento su percorso (F6.10): l'oggetto trasla lungo la polilinea in
   *  funzione del valore di motion_tag mappato da motion_min..motion_max a
   *  0..1 (carrelli, ascensori, navette). Punti in coordinate pagina. */
  motion_path?: PipePoint[];
  motion_tag?: string;
  motion_min?: number;
  motion_max?: number;
  /** Punto dell'oggetto agganciato al percorso (default: centro). */
  motion_anchor?: "center" | "top_left";

  // ── F7.6 — rifiniture di forma (rect/ellipse, gauge, led, grid, image) ────
  /** Raggio degli angoli in px: rect, navbutton, page_navigator, button (N1) e i dieci riquadri di N3
   *  (kpi_tile, table, data_log, recipe_panel, alarm_history, trend, bar_chart, pie_chart, xy_plot,
   *  progress_bar). 0 = spigoli vivi; assente = il raggio di oggi del tipo. */
  corner_radius?: number;
  /** Riempimento sfumato invece del colore piatto (rect/ellipse): la sfumatura
   *  va da `gradient_light_color` a `gradient_dark_color`, che se assenti sono
   *  ricavati schiarendo/scurendo `fill` — stessa convenzione della pipe "tube". */
  fill_gradient?: "vertical" | "horizontal" | "radial";
  /** Zone colorate sull'arco del gauge (fondo scala diviso per intervalli). */
  gauge_zones?: GaugeZone[];
  /** Numero di tacche maggiori con etichetta numerica (0/assente = nessuna). */
  gauge_ticks?: number;
  /** Apertura dell'arco in gradi da Nord, senso orario. Default -135 / +135. */
  gauge_start_angle?: number;
  gauge_end_angle?: number;
  /** Tag di un secondo indicatore (tipicamente il setpoint) mostrato come
   *  lancetta sottile sull'arco, oltre al valore. */
  gauge_sp_tag?: string;
  gauge_sp_color?: string;
  // Phase 2 of docs/archive/2026-12-12-revisione-gauge.md: the drawing fields.
  // Absent: the value of the style (`canvas/gauge/gaugeStyle.ts`).
  /** The style (phase 3): it gives the default of every drawing field. Absent: classic. */
  gauge_style?: "classic" | "arc" | "ring" | "instrument" | "isa";
  /** The width of the track and of the value arc, px. */
  gauge_track_thickness?: number;
  /** The ends of the track and of the value arc. */
  gauge_track_cap?: "round" | "flat";
  /** The colour of the track. */
  gauge_track_color?: string;
  /** The opacity of the zones, 0-100. */
  gauge_zone_opacity?: number;
  /** The shape of the needle. */
  gauge_needle_shape?: "line" | "tapered" | "triangle" | "none";
  /** The width of the needle, px. */
  gauge_needle_width?: number;
  /** The length of the needle, percent of the radius. */
  gauge_needle_length?: number;
  /** The radius of the hub, px; 0: no hub. */
  gauge_hub_size?: number;
  /** The minor ticks between two numbered ticks. */
  gauge_minor_ticks?: number;
  /** The length of the ticks, px; the minor ticks are half as long. */
  gauge_tick_length?: number;
  /** The width of the ticks, px. */
  gauge_tick_width?: number;
  /** The colour of the ticks. */
  gauge_tick_color?: string;
  /** The colour of the numbers of the scale (13-12-2026). */
  gauge_number_color?: string;
  /** The numbers of the ticks, and min and max. */
  gauge_tick_labels?: boolean;
  /** The colour of the dial, a disc under the scale. */
  gauge_dial_color?: string;
  /** The colour of the ring around the dial. */
  gauge_bezel_color?: string;
  /** The width of the ring around the dial, px. */
  gauge_bezel_width?: number;
  /** Where the value is: under the centre, or in the centre. */
  gauge_value_position?: "below" | "center";
  /** Where the label is. */
  gauge_label_position?: "top" | "bottom";
  /** Forma del led. Default "circle". */
  led_shape?: "circle" | "square" | "triangle";
  /** Spazio tra le celle e margine interno della griglia, in px. */
  grid_gap?: number;
  grid_padding?: number;
  /** Come l'immagine riempie il box. Default "stretch" (comportamento storico). */
  image_fit?: "stretch" | "contain" | "cover";

  // ── F7.4 — testo multiriga ────────────────────────────────────────────────
  /** Manda a capo il testo dentro width/height invece di scrivere una riga
   *  sola che sfora il box. Con `false`/assente resta il comportamento
   *  storico (una riga, larghezza stimata). */
  text_wrap?: boolean;
  /** Allineamento verticale dentro il box, solo con text_wrap. Default "top". */
  text_valign?: "top" | "middle" | "bottom";
  /** Interlinea come moltiplicatore del corpo. Default 1.25. */
  line_height?: number;

  tag?: string;
  format?: string;
  src?: string;
  label?: string;
  write_value?: string | number | boolean;
  // ── Text object ──────────────────────────────────────────────────────────
  /** Static text content. If `tag` is also set, `format` wins. */
  text?: string;
  font_size?: number;
  /** Corpo dell'**etichetta** di un oggetto che ha due testi — l'intestazione
   *  di un `radio`, il nome sopra la traccia di uno `slider`. `font_size` resta
   *  il corpo del testo primario (le opzioni, il valore).
   *
   *  Dal 21-10-2026, scelta del maintainer: «un campo per testo». Due testi di
   *  dimensione diversa sotto un campo solo non si possono regolare, e quasi
   *  tutti i tipi rimasti ne hanno piu' di uno. */
  label_font_size?: number;
  /** Corpo dei **pulsantini di comando** dentro un oggetto: il ✓ e il ⌨ di un
   *  `setpoint` (22-10-2026). Terzo campo e non quinto, scelta del maintainer:
   *  cinque voci numeriche per un oggetto che è un numero e un'etichetta non
   *  le userebbe nessuno; e due sole farebbero crescere i pulsanti insieme al
   *  valore, con un ⌨ grande quanto il numero che si mangia il riquadro. */
  button_font_size?: number;
  /** Background of the ✓ of a `setpoint`, in the row and in the keypad. Default `#DD5D21` (colour table). */
  confirm_fill?: string;
  /** Corpo dell'unità di misura (25-10-2026): `gauge` (11) e `kpi_tile` (12),
   *  dove valore e unità hanno corpi diversi — «un campo per testo». */
  unit_font_size?: number;
  font_family?: string;
  /** "normal" | "bold" | number (100-900). */
  font_weight?: string | number;
  font_style?: "normal" | "italic";
  text_anchor?: "start" | "middle" | "end";
  /** The edges of the free area of the frame that the object follows when
   *  the frame changes (16-12-2026). The editor moves the object; the runtime
   *  does not read the field. Absent: the top left corner. */
  area_anchor?: AreaEdge[];
  /** Text fill colour (preferred over `fill` for the text object). */
  color?: string;
  /** When true and the text is tag-bound with a numeric value, `color` is
   *  overridden by warn_low/warn_high/alarm_low/alarm_high (same thresholdColor()
   *  used by gauge/progress_bar) whenever a threshold is crossed. */
  text_color_by_threshold?: boolean;
  // Line / stroke
  x2?: number;
  y2?: number;
  stroke?: string;
  stroke_width?: number;
  // Page navigation
  target_page?: string;
  // Page navigator (`page_navigator`): un bottone per pagina, generato dall'albero delle pagine.
  nav_orientation?: "horizontal" | "vertical";
  /** I bottoni si dividono lo spazio (si restringono); se falso hanno misura fissa `nav_btn_size`. */
  nav_fill?: boolean;
  /** Larghezza (orizzontale) o altezza (verticale) di un bottone, quando `nav_fill` è falso. */
  nav_btn_size?: number;
  /** Dove sta il blocco di bottoni quando non riempie l'oggetto (asse principale). */
  nav_align?: "start" | "center" | "end";
  nav_gap?: number;
  nav_active_fill?: string;
  nav_active_color?: string;
  /** Da dove vengono le voci: tutte le pagine, i figli di `nav_node`, i figli della pagina
   *  corrente (le sorelle se è una foglia), o le pagine di primo livello.
   *  `drill` (13-12-2026, the default when absent): one line that goes down the
   *  tree, with «back» towards the page above. */
  nav_source?: "drill" | "all" | "children_of" | "children_of_current" | "roots" | "levels";
  /** Lines of buttons, 1–4 (03-12-2026): rows of a horizontal navigator,
   *  columns of a vertical one. With `nav_source: "levels"` line 1 has the
   *  top pages and line k the children of the lit page of line k−1. */
  nav_lines?: number;
  /** The lines in the opposite order (04-12-2026): line 1 at the bottom of a
   *  horizontal navigator, on the right of a vertical one. For a footer by
   *  levels: the main menu below, the second level above it. */
  nav_lines_reversed?: boolean;
  nav_node?: string;
  /** Prima delle voci, il percorso dalla radice al loro genitore. */
  nav_breadcrumb?: boolean;
  nav_items?: NavItem[];
  /** Extra buttons that don't come from the tree: they open the chosen page (to enter a sub-menu, or to leave it). */
  nav_links?: NavLink[];
  /** The text of «back» with `nav_source: "drill"` (13-12-2026); absent = the
   *  system text `nav_back` in the language of the contents. */
  nav_back_label?: string;
  /** Language switch controls (T-40): the language code this lang_button sets. */
  target_lang?: string;
  // Numeric range (gauge, slider, progress_bar)
  min?: number;
  max?: number;
  unit?: string;
  /** Cifre decimali del valore visualizzato (F1.3). Default: dal TagDef, poi 1. */
  decimals?: number;
  step?: number;
  // ── F3: pipeline di comando ────────────────────────────────────────────────
  /** Comportamento del button (F3.5). Default "write" (scrivi write_value).
   *  momentary: write_value alla pressione, release_value al rilascio;
   *  toggle: inverte il valore corrente; set/reset: scrive true/false;
   *  increment/decrement: corrente ± step, clampato a min/max. */
  button_mode?: "write" | "momentary" | "toggle" | "set" | "reset" | "increment" | "decrement";
  /** Assegnazioni del bottone (11-10-2026, piano colore-e-assegnazioni): se
   *  non vuoto, il clic scrive ognuna di queste variabili col suo valore, in
   *  ordine, **al posto di** `button_mode`/`write_value`. Una conferma sola
   *  (`require_confirm`) per tutto il clic. */
  assegnazioni?: Assegnazione[];
  /** La variabile che un **simbolo** scrive al clic (14-10-2026, piano
   *  strumenti-simboli-comandi, ramo 2). Separata da `state_tag` (un pulsante
   *  di marcia scrive START e mostra RUNNING) e da `tag` (sul simbolo è la
   *  qualità). Presente, anche vuota = il simbolo comanda, con `button_mode`,
   *  `write_value`, le assegnazioni e la conferma del bottone. */
  command_tag?: string;
  /** Valore scritto al rilascio in modalità momentary (default false). */
  release_value?: string | number | boolean;
  /** Chiedi conferma prima di ogni scrittura da questo oggetto (F3.2). */
  require_confirm?: boolean;
  /** Messaggio della conferma (localizzabile, {{token}} ok). */
  confirm_message?: string;
  /** Ruolo minimo per OPERARE l'oggetto (F3.1). Sotto soglia: vedi
   *  min_role_effect. Assente = nessun vincolo (retro-compatibile). */
  min_role?: "Viewer" | "Operator" | "Supervisor" | "Admin";
  /** Effetto sotto soglia: "disable" (visibile ma non operabile, attenuato,
   *  default) oppure "hide" (l'oggetto sparisce del tutto). */
  min_role_effect?: "hide" | "disable";
  /** Comando critico (F3.3): prima di scrivere richiede la password della
   *  sessione (re-auth) — saltato con `--senza-autenticazione`, dove non
   *  esistono password. Un pannello senza utenti non è aperto: è in attesa
   *  di abbinamento (11-10-2026). */
  critical?: boolean;
  /** Comando critico: motivo obbligatorio, registrato nell'audit log. */
  require_reason?: boolean;
  /** Slider (F3.6): scrivi solo al rilascio (default true — prima scriveva
   *  a ogni pixel di trascinamento). */
  write_on_release?: boolean;
  /** Slider: variazione minima rispetto all'ultimo valore scritto perché
   *  parta una nuova scrittura. */
  write_deadband?: number;
  /** Slider (revisione, fase 2): il colore della parte vuota della traccia.
   *  Assente = «auto», il colore dell'indicatore al 20 %, che lascia
   *  trasparire lo sfondo della pagina. */
  slider_track_color?: string;
  /** Slider: lo spessore della traccia in px. Assente = quello dello stile (16
   *  nel classico). */
  slider_track_thickness?: number;
  /** Slider: dove sta il valore. `cursore` = un fumetto sopra il cursore
   *  mentre lo si trascina. Assente = `sotto`. */
  slider_value_position?: "sotto" | "sopra" | "dentro" | "cursore";
  /** Slider (fase 3): lo stile. Assente = `classico`. `piastra` è la traccia
   *  grande quanto il riquadro, da domotica, con icona, etichetta e valore dentro. */
  slider_style?: "classico" | "pillola" | "piastra" | "isa";
  /** Slider, stile piastra: una delle otto icone (`tests/fixtures/icone-slider.json`). */
  slider_icon?: string;
  /** Slider: l'opacità della parte vuota della traccia, 0-100 (predefinito 100). */
  slider_track_opacity?: number;
  /** Slider (fase 4): una tacca marcata ogni tanto e una di divisione ogni
   *  tanto, nelle unità del valore («marcata ogni 10, divisione ogni 2»). */
  slider_tick_major?: number;
  slider_tick_minor?: number;
  /** Slider: i numeri sotto le tacche marcate. Assente = sì, se ci sono. */
  slider_tick_labels?: boolean;
  /** Slider: il cursore si aggancia alle tacche (alla divisione, o alla marcata). */
  slider_snap_ticks?: boolean;
  /** Slider: le bande dei limiti (warn/alarm, anche dal tag) sotto la traccia. */
  slider_bands?: "sempre" | "in_allarme" | "mai";
  /** Slider (fase 5): bipolare — il riempimento parte da qui invece che dal
   *  minimo, con una linea sull'origine (−50..50 con origine 0). */
  slider_origin?: number;
  /** Slider: il valore misurato (PV), un segno sulla traccia e accanto al valore. */
  slider_pv_tag?: string;
  /** Slider: il colore del segno del PV. Assente = il tono testo della pagina. */
  slider_pv_color?: string;
  /** Slider (fase 6): il ritorno a molla. Presente = la molla c'è: mentre si
   *  tiene scrive al massimo 5 volte al secondo, al rilascio torna a questo
   *  valore e lo scrive. Il pannello lo propone all'origine, o al minimo. */
  slider_rest_value?: number;
  /** Universale (fase 3 dello slider): l'opacità di `bg_image`, 0-100
   *  (predefinito 100). Lascia vedere l'immagine in trasparenza dietro l'oggetto. */
  bg_image_opacity?: number;
  // Alarm / warning thresholds
  warn_low?: number;
  warn_high?: number;
  alarm_low?: number;
  alarm_high?: number;
  // LED indicator
  on_value?: string | number | boolean;
  on_color?: string;
  off_color?: string;
  // Shared display flags
  show_value?: boolean;
  read_only?: boolean;
  orientation?: "horizontal" | "vertical";
  // Checkbox
  checked_value?: string | number | boolean;
  unchecked_value?: string | number | boolean;
  // Radio options
  options?: RadioOption[];
  // Data table rows
  table_rows?: TableRow[];
  /** F7.1 — colonne mostrate e in quale ordine. Default ["label","value","quality"]
   *  (le tre di sempre). */
  table_columns?: ("label" | "value" | "unit" | "quality" | "time")[];
  /** F7.1 — intestazioni cliccabili per ordinare (default true) e riga di
   *  filtri sotto l'intestazione (default false: occupa spazio). */
  table_sortable?: boolean;
  table_filterable?: boolean;
  /** F7.1 — corpo del testo della tabella. Default 11.
   *  @deprecated dal 21-10-2026 vale `font_size`, come per ogni altro tipo
   *  (scelta del maintainer: un campo solo). Questo resta **letto** come
   *  ripiego, così i progetti che ce l'hanno si disegnano identici, ma il
   *  pannello non lo scrive più e nessun oggetto nuovo nasce con esso. */
  table_font_size?: number;
  /** F7.1 — etichetta della colonna dei nomi (default "DATI"). */
  table_label_header?: string;
  // Trend chart
  /** Seconds of history to render in the window. */
  window_s?: number;
  /** Y-axis auto-fit when omitted; otherwise hard min/max. */
  y_min?: number;
  y_max?: number;
  line_color?: string;
  /** Additional tags to overlay on the same trend (multi-series). */
  /** Tracce del trend (formato nuovo, vedi TrendTrace). */
  trend_tags?: TrendTrace[];
  /** LEGACY: tracce 2+ del trend — migrato in trend_tags al load. */
  extra_tags?: string[];
  /** When true, backfills from the OPC-UA server's historian on mount. */
  opcua_backfill?: boolean;
  /** Per-trace style (width/dash/fill/smooth), parallel to [tag, ...extra_tags].
   *  `line_color` above remains the legacy fallback for index 0's color. */
  trend_series_styles?: TrendSeriesStyle[];
  /** Seconds moved per ◀/▶ pan click on the compact widget. Defaults to 25%
   *  of window_s when unset. Not used by the "Espandi" modal (its own pan). */
  pan_step_s?: number;
  /** Side of the buttons of the trend (↶ ⟲ ⬇ CSV ⤢ ◀ ▶), in % of the shorter
   *  side of the object, from 28 to 48 px (`buttonSide`, trendGesture.ts). It
   *  is also the margin of a finger tap on the pinned values line. Default 10. */
  trend_button_pct?: number;
  /** Maximum number of measure markers in the expanded view, from 2 to 6.
   *  Past the maximum, the oldest marker goes away. Default 2. */
  trend_max_markers?: number;
  // ── Trend date/time format (axis labels + hover tooltip) ──────────────────
  /** Field order for the date portion. "ymd" only shows a year when
   *  `trend_dt_show_year` is also true — otherwise it degrades to "mdy".
   *  Default "dmy". */
  trend_dt_date_order?: "dmy" | "mdy" | "ymd";
  /** Default "/". */
  trend_dt_separator?: "-" | "/" | ".";
  /** Default "24h". */
  trend_dt_time_format?: "24h" | "12h";
  /** Default false. Applies uniformly to axis ticks and the hover tooltip. */
  trend_dt_show_seconds?: boolean;
  /** Default false (matches the original compact day/month-only format). */
  trend_dt_show_year?: boolean;
  /** Stack date above time on two lines instead of one. Default true. */
  trend_dt_two_lines?: boolean;
  /** Force the date to always render, even when the visible span fits in a
   *  day. Default false = keep the existing ">24h" heuristic. */
  trend_dt_always_show_date?: boolean;
  /** Draw dashed horizontal lines at warn_low/warn_high (amber) and
   *  alarm_low/alarm_high (red) on the shared Y scale — same pattern as
   *  bar_show_thresholds on the bar chart. Thresholds refer to the shared
   *  axis, so nothing is drawn when every trace uses its own scale. */
  trend_show_thresholds?: boolean;
  /** Draw a vertical marker on the timeline at each alarm activation that
   *  falls inside the visible window (from the alarm-events journal). */
  trend_show_alarm_markers?: boolean;
  // ── XY plot (live point + trail, not a time series) ───────────────────────
  /** Serie multiple del xy_plot (formato nuovo, vedi XySeries — vedi xyModel.ts). */
  xy_series?: XySeries[];
  /** LEGACY: singola coppia X/Y — `tag` (generico, X) + `y_tag` (Y). Migrato
   *  in `xy_series` al load, stesso taglio netto del trend (2026-08-23):
   *  i runtime/LVGL più vecchi di questa migrazione mostrano xy_plot vuoti
   *  finché non vengono aggiornati. */
  y_tag?: string;
  /** How long a sample stays in the trail before expiring, in seconds. */
  xy_trail_s?: number;
  /** Campionamento live in ms per ciascuna serie. Default 200 (comportamento
   *  invariato se assente). */
  xy_sample_ms?: number;
  /** Etichette degli assi, mostrate se presenti. */
  xy_x_label?: string;
  xy_y_label?: string;
  /** Axis range; autofit from observed samples when omitted (all four independent
   *  since X and Y need separate ranges, unlike the single y_min/y_max on trend). */
  xy_x_min?: number;
  xy_x_max?: number;
  xy_y_min?: number;
  xy_y_max?: number;
  // ── Layer / visibility (cross-cutting) ────────────────────────────────
  /** Render order. Higher draws on top. Default 0; ties broken by array order. */
  z_index?: number;
  /** Static visibility flag (default true). Overridden by `visible_tag` when set. */
  visible?: boolean;
  /** Tag id whose truthy value controls visibility. Non-zero / non-empty / true → visible. */
  visible_tag?: string;
  // ── Event handlers (Python functions via POST /api/script/run/:name) ──
  /** Name of a project-level FunctionDef to invoke on mousedown in runtime mode. */
  on_press_fn?: string;
  /** Name of a project-level FunctionDef to invoke on mouseup in runtime mode. */
  on_release_fn?: string;
  /** Per-binding overrides for the on_press function's parameter values. */
  on_press_args?: Record<string, string | number | boolean>;
  /** Per-binding overrides for the on_release function's parameter values. */
  on_release_args?: Record<string, string | number | boolean>;
  /** Built-in runtime action triggered on click (takes precedence over on_press_fn
   *  when `type` is "login" or "logout"; combined with on_press_fn for "navigate"). */
  button_action?: ButtonAction;
  // ── Built-in SCADA symbol (type === "symbol") ─────────────────────────
  /** Which symbol from the built-in library this object renders. */
  symbol_id?: SymbolId;
  /** Override the "off" / "idle" state colour. */
  state_off_color?: string;
  /** Override the "on" / "running" state colour. */
  state_on_color?: string;
  /** Override the alarm state colour. */
  state_alarm_color?: string;
  /** Tag id whose truthy value flips off→on. Falsy/missing → off. */
  state_tag?: string;
  /** Tag id whose truthy value forces the alarm style (overrides state_tag). */
  alarm_tag?: string;
  /** Rotation in degrees, applied around the bounding-box centre. */
  rotation?: number;
  /** Mirror along the vertical axis (left↔right). */
  flip_h?: boolean;
  /** Mirror along the horizontal axis (top↔bottom). */
  flip_v?: boolean;
  /** Opacity 0..1, default 1. Applies to all visual types. */
  opacity?: number;
  /** Luminosità −100…+100 %, default 0: negativa verso il nero, positiva verso
   *  il bianco, su tutto l'oggetto (immagini e simboli compresi). Legabile a un
   *  tag con `bindings.brightness`. */
  brightness?: number;
  /** Optional CSS transition duration in ms for CSS-animatable bound props
   *  (fill, stroke, opacity, transform). 0 or undefined → no animation. */
  transition_duration_ms?: number;
  /** Generic prop-to-tag bindings. At render time the resolver overrides the
   *  static value with the live tag value. Keys are SynopticObject prop names.
   *  F2: il valore è la forma storica (stringa = tag id, copia 1:1) oppure un
   *  BindingSpec con scaling lineare o espressione. */
  bindings?: Record<string, string | BindingSpec>;
  // ── F4: allarmi e qualità per-oggetto (opt-in) ────────────────────────────
  /** Lampeggio (F4.1): "always" = fisso, "tag" = quando blink_tag è truthy,
   *  "alarm" = quando il tag dell'oggetto ha un allarme attivo non riconosciuto. */
  blink_mode?: "always" | "tag" | "alarm";
  blink_tag?: string;
  /** Periodo del lampeggio in ms (default 800). */
  blink_rate_ms?: number;
  /** Come lampeggia: "step" acceso/spento (default), "fade" respiro morbido
   *  della luminosità fino a `blink_fade_depth`. Stesse condizioni di `blink_mode`. */
  blink_style?: "step" | "fade";
  /** Fondo del respiro del lampeggio sfumato, −100…0 % (default −60). */
  blink_fade_depth?: number;
  /** Bordo colorato per severità quando il tag dell'oggetto ha un allarme
   *  attivo (F4.2); lampeggia finché non riconosciuto. Opt-in. */
  show_alarm_state?: boolean;
  /** Bad value style (F4.3). Since 2.28.0-dev.7 the Bad mark is the default:
   *  a Bad value greys the object and shows a "?" out of the grey
   *  (`canvas/badMark.ts`). "none" gives it up; "gray" is the old opt-in and
   *  means the same as the default. */
  bad_value_style?: "gray" | "none";
  /** Dato stale (F4.3): se l'ultimo aggiornamento del tag è più vecchio di
   *  N secondi l'oggetto è attenuato e marcato ⌛. */
  stale_after_s?: number;
  // ── Quality dot ───────────────────────────────────────────────────────────
  /** Show the quality-state dot overlay on tagged objects (default true). */
  quality_dot?: boolean;
  /** Override dot colour for the Good quality state (default #22c55e). */
  quality_dot_good_color?: string;
  /** Override dot colour for the Bad quality state (default #ef4444). */
  quality_dot_bad_color?: string;
  /** Override dot colour for the Uncertain quality state (default #eab308). */
  quality_dot_uncertain_color?: string;
  // ── Grid layout object (type === "grid") ──────────────────────────────
  grid_rows?: number;
  grid_cols?: number;
  /** Per-column widths in px. If shorter than grid_cols, remaining columns share the leftover equally. */
  col_widths?: number[];
  /** Per-row heights in px. If shorter than grid_rows, remaining rows share the leftover equally. */
  row_heights?: number[];
  grid_cells?: GridCell[];
  /** Show cell borders (default true). False = invisible grid at runtime. */
  grid_show_borders?: boolean;
  grid_border_color?: string;
  /** When true the object cannot be selected or moved in the editor. */
  locked?: boolean;
  /** Optional group this object belongs to (id from SynopticPage.groups). */
  group_id?: string;
  // ── Polilinea e poligono (26-09-2026) ────────────────────────────────
  /** Polilinea: chiusa (l'ultimo punto torna al primo, e si può riempire). */
  closed?: boolean;
  /** Poligono: numero di lati, 3…24 (default 6). */
  sides?: number;
  /** Poligono: stella — i vertici raddoppiano, alternati fra esterno e interno. */
  star?: boolean;
  /** Poligono a stella: raggio interno in % del raggio pieno (default 50). */
  star_inner?: number;
  // ── Pipe / connector (type === "pipe") ───────────────────────────────
  /** Ordered array of waypoints (min 2). First/last overridden by from/to anchors at render time.
   *  Anche i punti della polilinea (`polyline`). */
  points?: PipePoint[];
  /** How segments between waypoints are routed. Default "straight". */
  routing?: "straight" | "orthogonal" | "diagonal" | "bezier";
  /** Visual style. Default "flat". Dal 15-10-2026 anche gli stili 2.5D della
   *  libreria (`metallo`, `inox`, `coibentato`, `pvc`, `flessibile`, `canale`,
   *  `cavo`, `segnale`: vedi `canvas/stiliTubo.ts`), con le estremità `auto`. */
  pipe_style?: "flat" | "tube" | "wire" | "metallo" | "inox" | "coibentato" | "pvc" | "flessibile" | "canale" | "cavo" | "segnale";
  /** Enable 3D-gradient fill (auto-enabled for "tube" style). */
  pipe_gradient?: boolean;
  /** Highlight colour for the tube gradient (default: lightened stroke). */
  gradient_light_color?: string;
  /** Shadow colour for the tube gradient (default: darkened stroke). */
  gradient_dark_color?: string;
  /** Static fill level 0.0…1.0 (0=empty, 1=full). */
  fill_level?: number;
  /** Tag whose numeric value drives the fill level. Overrides fill_level. */
  fill_level_tag?: string;
  /** How to interpret the fill tag value. Default "0-100". */
  fill_level_scale?: "0-1" | "0-100";
  /** L'intervallo del livello (03-11-2026): con questi due la frazione è
   *  (valore − min) / (max − min). Il server li scrive dal tag di livello per
   *  il pannello LVGL; vince su `fill_level_scale`. Vedi `canvas/livello.ts`. */
  fill_level_min?: number;
  fill_level_max?: number;
  /** Colour of the fluid fill overlay. Default "#3b82f6". */
  fill_color?: string;
  /** Which end the fluid rises from. Default "start-to-end". */
  fill_direction?: "start-to-end" | "end-to-start";
  /** Marker shape at the first waypoint. Default "none". */
  start_marker?: "auto" | "none" | "arrow" | "dot" | "flange" | "welded" | "union" | "quick" | "reducer" | "gland" | "collar";
  /** Marker shape at the last waypoint. Default "none". */
  end_marker?: "auto" | "none" | "arrow" | "dot" | "flange" | "welded" | "union" | "quick" | "reducer" | "gland" | "collar";
  /** Marker size multiplier. Default 1.0. */
  marker_size?: number;
  /** The labels along the pipe (phase B3, 02-12-2026): a fixed text or the
   *  value of a tag, each at its place. They replace `pipe_label`,
   *  `pipe_label_tag`, `pipe_label_format` and `pipe_label_offset`. */
  pipe_labels?: PipeLabel[];
  /** SVG stroke-dasharray value applied to the pipe body (e.g. "6,3" for dashes). */
  stroke_dasharray?: string;
  /** Render only, never in a file: one screen pixel in the units of this
   *  object. `trueStrokeChild` sets it on a pipe, line or polyline in a
   *  scaled faceplate, so that the ends, the outline, the flow and the dashes
   *  keep their pixel size, as on LVGL. Absent = 1. */
  px_unit?: number;
  /** ID of the object the pipe starts from (its first waypoint follows the object). */
  from_obj_id?: string;
  /** Where on the source object the pipe starts: one of the five box points
   *  ("top" | "bottom" | "left" | "right" | "center", default "center") or, on a
   *  library symbol, the id of one of its nozzles (`n-left`, `n-top-2`… — see
   *  `ports` in the symbol manifest). 15-10-2026. */
  from_port?: string;
  /** ID of the object the pipe ends at (its last waypoint follows the object). */
  to_obj_id?: string;
  /** Where on the destination object the pipe ends: like `from_port`. */
  to_port?: string;
  // ── Faceplate instance (type === "faceplate") ─────────────────────────
  /** ID of the FaceplateDef to instantiate. */
  faceplate_id?: string;
  /** Parameter values substituted into the faceplate template (e.g. {tag_prefix: "pump1"}). */
  faceplate_params?: Record<string, string>;
  /** How the content follows the instance box (F6.4; three values since
   *  25-11-2026). Absent: the content keeps its own size (times
   *  `faceplate_zoom`). `"stretch"`: positions and sizes per axis, fonts by the
   *  smaller factor, so a text does not deform. `"fit"`: one factor, the
   *  smaller of the two, centred in the box. `true` is read as `"stretch"`:
   *  projects saved before 25-11-2026 have it. */
  faceplate_scale?: boolean | "stretch" | "fit";
  /** The content drawn at its own size times this factor (25-11-2026). Written
   *  by «Change resolution» with the page factor; absent = 1. Not used when
   *  `faceplate_scale` is set: then the box decides. */
  faceplate_zoom?: number;
  /** F6.4: override per-istanza di proprietà dei figli, per id figlio
   *  (es. { "obj-3": { fill: "#f00" } }) — applicati DOPO la sostituzione
   *  parametri ("link spezzato" rispetto al template). */
  faceplate_overrides?: Record<string, Partial<SynopticObject>>;
  // ── Text List (type === "text_list") ──────────────────────────────────
  text_list_entries?: TextListEntry[];
  text_list_default?: string;
  text_list_default_color?: string;
  // ── Bar Chart (type === "bar_chart") ──────────────────────────────────
  bar_series?: BarChartSeries[];
  bar_orientation?: "vertical" | "horizontal";
  bar_show_values?: boolean;
  bar_show_labels?: boolean;
  bar_show_thresholds?: boolean;
  bar_gap?: number;
  bar_y_label?: string;
  /** F7.2 — "grouped" (default, storico: una barra per serie) o "stacked"
   *  (barra unica composta dai segmenti delle serie: composizione di un totale). */
  bar_mode?: "grouped" | "stacked";
  /** F7.2 — the number of ticks on the value axis. With the scale per series:
   *  0/absent = none. With `bar_scale: shared` (phase B3): absent = from the
   *  length of the axis, 0 or 1 = none, otherwise the wanted number (the
   *  axis takes round numbers, so the count can change by one or two). */
  bar_ticks?: number;
  /** Phase B3 — "per_series" (default: each series has its own min/max) or
   *  "shared" (one round scale for all the bars). */
  bar_scale?: "per_series" | "shared";
  /** Phase B4 — the angle of the names under the columns: 0 (absent), 45 or
   *  90 degrees, counterclockwise. Vertical charts with the bars side by side. */
  bar_label_angle?: 0 | 45 | 90;
  /** Phase B4 — the values turned by 90° (absent = false), side by side and in
   *  the segments of a stacked bar. Vertical charts only. */
  bar_values_vertical?: boolean;
  /** F7.2 — legenda sotto il grafico. */
  bar_show_legend?: boolean;
  /** Phase B5 — where the legend is: under the chart (absent), over it, or
   *  at its right. */
  bar_legend_position?: "bottom" | "right" | "top";
  /** Phase B5 — the entries in rows (absent: left to right, then down) or in
   *  columns (down, then right). */
  bar_legend_order?: "rows" | "columns";
  /** Phase B5 — the columns of the legend: absent = 2 under and over the
   *  chart, 1 at its right; 0 = as many as fit; 1 to 6. */
  bar_legend_columns?: number;
  /** Phase B5 — the value of each series beside its name (absent = false). */
  bar_legend_values?: boolean;
  /** Phase B6, side by side only: `bar_sort` orders the bars on their drawn
   *  length (absent = `none`, the order of the series); `bar_track` draws the
   *  track of each bar, the colour of its series at 15 % (absent = false). */
  bar_sort?: "none" | "desc" | "asc";
  bar_track?: boolean;
  // ── Alarm viewer / history (F7.5) ─────────────────────────────────────
  /** Barra "ACK tutti" sopra l'elenco (conferma solo gli allarmi mostrati). */
  alarm_viewer_show_ack_all?: boolean;
  /** Pulsante di messa in silenzio (shelve) per riga, con motivo obbligatorio. */
  alarm_viewer_show_shelve?: boolean;
  /** Durata della messa in silenzio, in minuti. Default 15. */
  alarm_shelve_minutes?: number;
  /** alarm_history: limita lo storico a un singolo id di allarme. */
  alarm_history_id?: string;
  /** F7.5 — segnalazione acustica sulla campanella: suona alla comparsa di un
   *  allarme non confermato e ripete finché non è confermato o tacitato. */
  alarm_bell_sound?: boolean;
  alarm_bell_sound_severities?: AlarmSeverity[];
  alarm_bell_sound_repeat_s?: number;
  // ── Pie / Donut Chart (type === "pie_chart") ──────────────────────────
  pie_slices?: PieSlice[];
  pie_mode?: "pie" | "donut";
  pie_inner_ratio?: number;
  pie_show_labels?: boolean;
  pie_center_text?: string;
  pie_center_tag?: string;
  pie_center_format?: string;
  pie_show_legend?: boolean;
  /** F7.3 — cosa mostrano le etichette sulle fette. Default "percent". */
  pie_label_mode?: "percent" | "value" | "value_percent" | "label_percent";
  /** F7.3 — le fette sotto questa percentuale (0..100) finiscono in un'unica
   *  fetta "altro", per non riempire il grafico di spicchi illeggibili. */
  pie_group_below_pct?: number;
  pie_group_label?: string;
  pie_group_color?: string;
  /** F7.3 — stacca dal centro la fetta più grande (px). 0/assente = nessuna. */
  pie_explode_px?: number;
  /** F7.3 — colore del foro del donut: prima era fissato a #0f172a, quindi su
   *  uno sfondo chiaro compariva un disco scuro. */
  pie_hole_color?: string;
  // ── Sparkline (type === "sparkline") ──────────────────────────────────
  spark_window_s?: number;
  /** `kpi_tile`: a line under the value with the time-weighted mean of the
   *  window `spark_window_s` (29-11-2026). Off when absent. */
  show_mean?: boolean;
  spark_color?: string;
  spark_fill?: boolean;
  spark_fill_opacity?: number;
  spark_show_last?: boolean;
  spark_stroke_width?: number;
  // ── Alarm Viewer (type === "alarm_viewer") ────────────────────────────
  alarm_viewer_max_rows?: number;
  alarm_viewer_severities?: AlarmSeverity[];
  alarm_viewer_id_prefix?: string;
  alarm_viewer_show_ack?: boolean;
  alarm_viewer_show_ts?: boolean;
  alarm_viewer_show_empty?: boolean;
  alarm_viewer_mode?: "list" | "banner" | "table";
  alarm_viewer_bg_color?: string;
  // ── Alarm Bell (type === "alarm_bell") ────────────────────────────────
  alarm_bell_id_prefix?: string;
  alarm_bell_severities?: AlarmSeverity[];
  alarm_bell_show_history?: boolean;
  alarm_bell_show_shelve?: boolean;
  // ── Alarm Banner (type === "alarm_banner") ────────────────────────────
  alarm_banner_id_prefix?: string;
  alarm_banner_severities?: AlarmSeverity[];
  // ── Recipe Panel (type === "recipe_panel") ─────────────────────────────
  /** Only show recipes whose id starts with this prefix. Unset/empty = all. */
  recipe_panel_id_prefix?: string;
  // ── Data e ora (type === "clock") ──────────────────────────────────────
  /** Formato pronto, o «personalizzato» con `clock_modello`. Default «ora». */
  clock_formato?: "ora" | "data" | "data_ora" | "giorno" | "personalizzato";
  /** Mostra anche i secondi (formati «ora» e «data_ora»). */
  clock_secondi?: boolean;
  /** Modello del formato personalizzato: %d %m %Y %y %H %M %S %A %a %B %b %%. */
  clock_modello?: string;
  // ── Energy (type === "energy_view", 06-12-2026) ─────────────────────────
  /** The node the object starts from (a consumer or a group). Absent = the house. */
  energy_node?: string;
  /** The period it opens on: the hours of a day, the days of a month, the months of a year. Default day. */
  energy_period?: "day" | "month" | "year";
  /** The tiles of the totals. Absent = shown. */
  energy_show_totals?: boolean;
  /** The flow grid / production / storage / house with the live power. Absent = shown. */
  energy_show_flow?: boolean;
  /** The breakdown by consumer, with «not attributed». Absent = shown. */
  energy_show_breakdown?: boolean;
}

// ── Faceplate definitions ─────────────────────────────────────────────────────

/** A reusable parametric component. `objects` may contain `{param}` placeholders
 *  in tag/label/text fields which are replaced at render-time per instance. */
/** Parametro tipizzato di un faceplate (F6.2). La forma storica (stringa
 *  nuda = solo nome) resta valida. */
export interface FaceplateParamDef {
  name: string;
  /** Guida la UI dell'istanza: TagInput, colore, numero, testo libero, o
   *  — dalla Fase 2 dei tag — l'**istanza** di una struttura del progetto:
   *  il valore è la radice (`motore1`) e gli oggetti del faceplate scrivono
   *  `{p}.velocita`, il posto naturale del vecchio `{tag_prefix}` a mano. */
  type?: "tag" | "string" | "number" | "color" | "istanza";
  /** Solo con `type: "istanza"`: restringe la scelta alle istanze di questo
   *  tipo del progetto. Assente, valgono tutte le variabili composite. */
  type_ref?: string;
  default?: string;
  required?: boolean;
}

export interface FaceplateDef {
  id: string;
  label: string;
  /** Names of parameters the faceplate accepts (e.g. ["tag_prefix", "label"]). */
  params: (string | FaceplateParamDef)[];
  /** Template objects. Position is relative to the faceplate origin (0,0). */
  objects: SynopticObject[];
  /** La misura dichiarata (28-10-2026, piano «faceplate disegnato sul
   *  canvas»): il foglio su cui si disegna. Assente nei faceplate nati prima,
   *  che usano il riquadro dei figli (`faceplateDefBBox`). */
  width?: number;
  height?: number;
}

// ── Historian sample (wire shape from GET /api/history/:tag) ──────────────

export interface Sample {
  ts_ms: number;
  value: number | string | boolean;
  quality: TagQuality;
}

/** Bucket aggregato dello storico (F5.1). `ts_ms` è l'inizio del bucket. */
export interface BucketSample {
  ts_ms: number;
  min: number;
  max: number;
  avg: number;
  first: number;
  last: number;
  count: number;
}

/** Punto XY dal backfill (F5.3x/T-70, `GET /api/history/xy`) — già accoppiato
 *  per riempimento (forward-fill) lato server, vedi `merge_xy` in
 *  hmi-historian. */
export interface XyPoint {
  ts_ms: number;
  x: number;
  y: number;
}

/** A logical grouping of objects in the editor panel (UI-only, no canvas effect). */
export interface ObjectGroup {
  id: string;
  name: string;
}

export interface SynopticPage {
  id: string;
  name: string;
  objects: SynopticObject[];
  background?: string;
  /** Background used when the active theme is dark. Falls back to `background`
   *  when unset, so pages saved before this field existed render unchanged. */
  background_dark?: string;
  /** Sfondo da una variabile `color` (11-10-2026): vince su `background` e
   *  `background_dark` finché il valore è un colore valido. */
  background_tag?: string;
  /** Immagine di sfondo dell'**area attiva** (25-10-2026): fra testata e piede
   *  della cornice, o tutta la pagina. La compone il server
   *  (`cornici::sfondo_area`); l'editor ha il gemello `oggettoSfondoArea`. */
  sfondo_immagine?: string;
  /** Canvas design width in px. Undefined = fluid (fills the container). */
  width?: number;
  /** Canvas design height in px. Undefined = fluid (fills the container). */
  height?: number;
  /** Editor-panel groups (logical containers). No canvas rendering effect. */
  groups?: ObjectGroup[];
  /** When true, this page is skipped by the auto-rotate (kiosk) cycle. */
  auto_rotate_skip?: boolean;
  /** A page drawn for a phone (phase 2c, 10-12-2026): under 600 px of width
   *  the web viewer opens the phone pages and shows only those. */
  phone?: boolean;
  /** Zone restriction: if set, only users whose allowed_zones intersects this list can view the page. */
  zones?: string[];
  /** When true, the page is read-only in the editor (no object/property edits). */
  locked?: boolean;
  /** Tipo di pagina (T-72). Assente = sinottica; `"boot"` = immagine di boot del
   *  pannello, salvata in `boot/` e mai vista dai viewer. `"faceplate"`
   *  (29-10-2026): la definizione di un faceplate aperta sul canvas, salvata in
   *  `faceplates/` — `src/faceplate/modello.ts`. */
  kind?: "boot" | "cornice" | "faceplate";
  /** Solo per `kind: "faceplate"`: i parametri della definizione. Come le
   *  fasce della cornice, non arrivano mai su `synoptics/`. */
  faceplate_parametri?: FaceplateParamDef[];
  /** Solo per `kind: "faceplate"`: se è uno dei faceplate che il runtime porta
   *  con sé, e se il progetto ne ha una versione sua. Lo dice il runtime al
   *  caricamento; non si salva. */
  faceplate_predefinito?: "intatto" | "personalizzato";
  /** Solo per `kind: "cornice"` (la cornice aperta sul canvas): le due fasce.
   *  Non arrivano mai su `synoptics/`: una pagina-cornice si salva in `cornici/`. */
  cornice_testata?: FasciaCornice;
  cornice_piede?: FasciaCornice;
  /** P1 (17-10-2026): presente = la pagina si apre **solo** come finestra, da un
   *  bottone «Apri finestra»; esce da navigatori, tab e rotazione kiosk. */
  finestra?: { modale: boolean; titolo?: string };
  /** I parametri della finestra, `{nome}` nei suoi campi: stessa forma di quelli
   *  dei faceplate, con il default. */
  finestra_parametri?: FaceplateParamDef[];
  /** La cornice della pagina (15-10-2026, `hmi-web/src/cornici.rs`): assente =
   *  la predefinita del progetto, `null` = nessuna, un id = quella cornice. */
  cornice?: string | null;
}

/** Una fascia della cornice: altezza in px (0 = assente) e fondo facoltativo. */
export interface FasciaCornice {
  altezza: number;
  sfondo?: string;
}

/** Testata e piede comuni alle pagine che la usano (`cornici/<id>.yaml`). Gli
 *  oggetti sono in coordinate di pagina e stanno dentro le fasce. */
export interface Cornice {
  id: string;
  nome: string;
  larghezza: number;
  altezza: number;
  testata: FasciaCornice;
  piede: FasciaCornice;
  oggetti: SynopticObject[];
}

/** Un faceplate in `GET /api/faceplates?dettagli=1` (29-10-2026). */
export interface FaceplateInElenco {
  id: string;
  /** Uno dei faceplate che il runtime porta con sé. */
  predefinito: boolean;
  /** Predefinito, e il progetto ne ha una versione sua in `faceplates/`. */
  personalizzato: boolean;
}

export interface CorniceInElenco {
  id: string;
  nome: string;
  larghezza: number;
  altezza: number;
}

export interface Project {
  name: string;
  version: string;
}

export interface CustomSymbolAttribution {
  author: string;
  source: string;
  license: string;
}

export interface CustomSymbol {
  /** F6.9 — simbolo multi-stato: markup SVG inline (in alternativa a `url`).
   *  Gli elementi i cui id sono in `colorable_ids` vengono ricolorati con il
   *  colore dello stato corrente (off/on/alarm o symbol_states). */
  svg?: string;
  colorable_ids?: string[];
  /** The size of the drawing, `[w, h]` (the SVG has `viewBox="0 0 w h"`): the
   *  units of `ports`. Both are optional and come with a symbol drawn as free
   *  SVG with ports (plan 2026-11-10-assistente-secondo-giro, G3). */
  view_box?: [number, number];
  /** Where pipes attach, like the ports of a library symbol. */
  ports?: PortaLib[];
  id: string;
  label: string;
  url: string;
  attribution: CustomSymbolAttribution;
}

// ── Project tree types (from GET /api/project) ────────────────────────────

/** Il tipo di una variabile (D5, 22-09-2026): i nomi canonici di
 *  `tag/tipiScalari.ts` più gli alias storici `int` (= i64) e `float` (= f64),
 *  che i progetti esistenti scrivono davvero. `string(N)` è ammesso nel file
 *  ma non enumerabile qui. */
/** «variabile = valore» di un bottone che assegna. Il valore segue il tipo
 *  della variabile (un colore è `#rrggbb`). */
export interface Assegnazione {
  tag: string;
  valore: string | number | boolean;
}

export type TagDataType =
  | "bool" | "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64"
  | "f32" | "f64" | "string" | "datetime" | "color"
  | "int" | "float";

/** Binding avanzato di una proprietà (F2, piano SCADA-widgets).
 *  Due modalità mutuamente esclusive:
 *  - `tag` (+ scaling lineare opzionale in_min/in_max → out_min/out_max);
 *  - `expr` — espressione valutata client-side (vedi expr/engine.ts), con
 *    riferimenti `{tag.id}`, aritmetica, confronti, ternario, funzioni. */
export interface BindingSpec {
  tag?: string;
  in_min?: number;
  in_max?: number;
  out_min?: number;
  out_max?: number;
  /** Clampa il risultato dello scaling dentro out_min..out_max (default true). */
  clamp?: boolean;
  expr?: string;
}

/** Un tipo struttura riusabile (Fase 1b/2): i suoi membri, con i metadati che
 *  su un tag piatto stanno sul tag. Cambiarlo cambia tutte le istanze. */
export interface TypeDef {
  id: string;
  description?: string;
  members: Membro[];
}

/** Un membro di un tipo: scalare (`data_type`), istanza di un altro tipo
 *  (`type_ref`), e in entrambi i casi eventualmente array. */
export interface Membro {
  name: string;
  description?: string;
  data_type?: TagDataType;
  type_ref?: string;
  array?: number[];
  /** As `TagDef.array_start`. */
  array_start?: number[];
  /** As `TagDef.value_labels`. */
  value_labels?: Record<string, string>;
  unit?: string;
  decimals?: number;
  raw_min?: number;
  raw_max?: number;
  eng_min?: number;
  eng_max?: number;
  range_lo?: number;
  range_hi?: number;
  limit_lo_lo?: number;
  limit_lo?: number;
  limit_hi?: number;
  limit_hi_hi?: number;
  write_min_role?: string;
  /** Il membro entra nello storico quando la radice lo ha acceso. Default true. */
  history?: boolean;
  history_deadband?: number;
  history_min_interval_ms?: number;
}

/** One label on a pipe (phase B3, 02-12-2026). */
export interface PipeLabel {
  /** The fixed text, shown when there is no tag. */
  text?: string;
  /** The tag whose value the label shows. */
  tag?: string;
  /** The format of the value (`{value:.1f} kW`). Empty: the decimals and
   *  the unit of the tag. */
  format?: string;
  /** Where along the pipe, from 0 (start) to 1 (end). Default 0.5. */
  position?: number;
  /** The distance from the pipe in px, upwards (to the right on a vertical
   *  segment); negative is the other side. Default 10. */
  offset?: number;
  /** The colour of the text. Default: the `color` of the pipe. */
  color?: string;
  /** The size of the text in px. Default: the `font_size` of the pipe. */
  font_size?: number;
  /** Decimals and unit for the value without `format`. The server fills
   *  them from the tag for the panel; the IDE reads the tag. */
  decimals?: number;
  unit?: string;
}

export interface TagDef {
  id: string;
  description: string;
  /** Fase 1b: il tag è un'**istanza** di un tipo struttura dichiarato in
   *  `project.types`. Le foglie si raggiungono per percorso
   *  (`motore1.velocita`). L'IDE non le crea ancora (scheda «Tipi», Fase 2):
   *  qui servono a **non trattare un percorso come un id sconosciuto**. */
  type_ref?: string;
  /** Il tag è un array, anche a più dimensioni: `[4]`, `[2, 3]`. */
  array?: number[];
  /** The first index of each dimension, when it is not 0 (a PLC
   *  `ARRAY[5..9]`: `array: [5]`, `array_start: [5]`, leaves `[5]`…`[9]`). */
  array_start?: number[];
  /** Labels for the values of an integer tag (an enum of a PLC): value → text.
   *  The viewers show the label in place of the number. */
  value_labels?: Record<string, string>;
  /** Storage type. Optional in the wire format; defaults to "float" server-side. */
  data_type?: TagDataType;
  /** Tipo dichiarato per il valore SCRITTO, quando diverge da `data_type`
   *  (Q29) — es. una tapparella: posizione numerica in lettura, comando
   *  testuale ("open"/"stop"/"close") in scrittura. Assente = stesso tipo
   *  della lettura, comportamento di sempre. */
  write_data_type?: TagDataType;
  /** When true, samples are persisted to `datastore_id` (or the default datastore). */
  history?: boolean;
  /** The last value survives a restart of the runtime (05-12-2026, plan
   *  docs/archive/2026-12-05-tag-persistenti.md): saved in the project folder on
   *  the device and put back when the project opens. */
  persistent?: boolean;
  /** The history choice per leaf of this instance (phase C2, 02-12-2026),
   *  keyed by the path from the tag (`phase1.voltage`). An entry wins over
   *  the member default; a leaf without an entry follows `history` and the
   *  member. A leaf set to true records even when `history` is off. */
  member_history?: Record<string, boolean>;
  /** The write role per leaf of this instance (phase C3, 02-12-2026), keyed
   *  like `member_history`. It wins over the member and the root, both ways. */
  member_write_roles?: Record<string, string>;
  /** Which datastore (by DatastoreConfig.id) stores this tag's history. */
  datastore_id?: string;
  /** Deadband: minimum change in value to trigger a new record. */
  history_deadband?: number;
  /** Minimum ms between two recorded samples. */
  history_min_interval_ms?: number;
  /** Python expression evaluated against a `tags` dict snapshot.
   * Example: `tags["motor.v"] * tags["motor.i"]`.
   * When set, the tag is computed/read-only — it cannot be written via the API. */
  expression?: string;
  /** Onda generata nativamente (T-69 Fase D): il valore è funzione pura del
   *  tempo, ricalcolata da un supervisor a tick fisso — nessuno stato da
   *  ricordare tra un giro e l'altro. Come `expression`, un generatore
   *  attivo rende il tag di sola lettura. */
  generator?: GeneratorSpec;

  // ── F1, piano SCADA-widgets: il tag è la fonte di verità ──────────────────
  // I widget ereditano questi valori come default (override per-oggetto).
  /** Unità di misura ingegneristica (es. "°C"). Solo display. */
  unit?: string;
  /** Cifre decimali di default per la visualizzazione. */
  decimals?: number;
  /** Scaling lineare raw→eng, applicato dal runtime all'ingestione (plugin)
   *  e invertito sulle scritture. Servono tutti e quattro i campi. */
  raw_min?: number;
  raw_max?: number;
  eng_min?: number;
  eng_max?: number;
  /** Range di visualizzazione di default per i widget (gauge, barre…). */
  range_lo?: number;
  range_hi?: number;
  /** Ruolo minimo per scrivere questo tag via API/WS (F3.1) — enforcement
   *  server. Assente = regola storica (Operator+). */
  write_min_role?: "Viewer" | "Operator" | "Supervisor" | "Admin";
  /** Limiti ingegneristici → default delle soglie visive dei widget. */
  limit_lo_lo?: number;
  limit_lo?: number;
  limit_hi?: number;
  limit_hi_hi?: number;
}

/** Forma d'onda generata nativamente su un tag (T-69 Fase D). `enabled` è
 *  un bool semplice per questa prima versione: farlo dipendere da un altro
 *  tag è complessità in più, fuori scope per ora. */
export interface GeneratorSpec {
  shape: "ramp" | "triangle" | "square";
  period_ms: number;
  min: number;
  max: number;
  enabled: boolean;
}

export interface RegisterMapping {
  tag: string;
  address: number;
  scale: number;
  /** Fase 3 (04-10-2026): l'area. Assente = holding, come prima. */
  area?: "holding" | "input" | "coil" | "discrete";
  /** Il tipo sul filo (catalogo, 04-10-2026): decide i registri al posto del
   *  tipo del tag, e la scala si applica sempre. */
  formato?: string;
  /** Un bit (0-15) di un registro → bool. */
  bit?: number;
  /** Scrittura rifiutata anche su holding. */
  sola_lettura?: boolean;
  /** I limiti di plausibilità (01-11-2026): fuori, il tag va Bad. */
  min?: number;
  max?: number;
  /** Il testo al posto del numero: un'enumerazione o una maschera di bit. */
  testi?: TestiRegistro;
}

/** Il testo di un registro (01-11-2026). `voci`: valore, o numero del bit → testo. */
export interface TestiRegistro {
  modo?: "valore" | "bit";
  voci: Record<string, string>;
}

/** Un intervallo di registri letto in una richiesta (01-11-2026). `a` compreso;
 *  `ogni`: un giro su quanti (assente = 1). */
export interface BloccoModbus {
  area?: "holding" | "input" | "coil" | "discrete";
  da: number;
  a: number;
  ogni?: number;
}

/** Ordine di parole e byte dei valori su più registri (Fase 3). Assente = abcd. */
export type OrdineModbus = "abcd" | "cdab" | "badc" | "dcba";

/** Un dispositivo su un bus Modbus (04-10-2026). Autosufficiente: una voce
 *  del futuro catalogo di dispositivi noti è un `DispositivoModbus` senza
 *  `unit_id`. Vedi `config/sorgenti/modbusDispositivi.ts`. */
export interface DispositivoModbus {
  unit_id: number;
  nome?: string;
  /** Da dove viene («marca/prodotto@versione»): lo riempirà il catalogo. */
  modello?: string;
  /** Assente = abcd. */
  ordine?: OrdineModbus;
  /** Assente = quello del bus. */
  poll_interval_ms?: number;
  /** Assente = 3000. */
  timeout_ms?: number;
  registers: RegisterMapping[];
  /** La configurazione del modulo (configuratore, 25-10-2026): il runtime la
   *  legge a ogni sessione e scrive solo le differenze. Gemello di
   *  `hmi_core::ParametroSetup`. */
  setup?: ParametroSetup[];
  /** I blocchi letti con una richiesta sola (01-11-2026). */
  blocchi?: BloccoModbus[];
}

export interface ParametroSetup {
  nome: string;
  indirizzo: number;
  valore: number;
  /** Dove si scrive, se diverso (area a salvataggio ritardato degli MCM260X). */
  indirizzo_scrittura?: number;
}

/** Una porta seriale vista da un runtime (`GET /api/host/seriali`). */
export interface PortaSeriale {
  percorso: string;
  /** Dove porta, se è un collegamento (`ttyCOM1` → `ttyS2`). */
  collegamento?: string;
  accesso: "ok" | "permesso" | "occupata";
}

export interface PorteSeriali {
  porte: PortaSeriale[];
  /** Il runtime gira in un container: vede solo le porte che il servizio gli passa. */
  container: boolean;
}

/** Un testo in due lingue, dal catalogo dei dispositivi. */
export interface TestoIt { it: string; en: string }

/** Un bit di una word del catalogo: diventa un membro bool. */
export interface BitCatalogo { bit: number; nome: string; descrizione?: TestoIt }

/** Un registro di una voce del catalogo (`catalogo/dispositivi/<marca>/*.json`). */
export interface RegistroCatalogo {
  nome: string;
  indirizzo: number;
  area?: "holding" | "input" | "coil" | "discrete";
  formato?: string;
  scala?: number;
  tipo?: string;
  unita?: string;
  accesso: "r" | "rw";
  gruppo?: string;
  predefinito?: boolean;
  /** The leaves of this register go to the history of the variable that «Dal
   *  catalogo» creates (18-12-2026, plan
   *  docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md, phase P9). It is
   *  the same on all the registers of a group (`check_catalogo.sh`): the group
   *  is the unit of the choice. Absent = false. */
  history?: boolean;
  descrizione?: TestoIt;
  bit?: BitCatalogo[];
  /** L'enumerazione per la tendina del configuratore (25-10-2026). */
  valori?: Record<string, TestoIt>;
  /** Limiti di plausibilità (01-11-2026). */
  min?: number;
  max?: number;
  /** Il testo al posto del numero: enumerazione o maschera di bit (01-11-2026). */
  testi?: { modo?: "valore" | "bit"; voci: Record<string, TestoIt> };
  /** `false` = non si configura dal progetto (indirizzo, baud…). */
  setup?: boolean;
}

/** Una voce dell'elenco del catalogo. */
export interface VoceCatalogoElenco {
  id: string;
  marca: string;
  modello: string;
  famiglia?: string;
  descrizione?: TestoIt;
  immagine?: string;
  /** `modbus.trasporto` del file (25-10-2026). Assente su un file utente
   *  vecchio: allora non si filtra. */
  trasporto?: "tcp" | "rtu" | "entrambi";
  origine: "prodotto" | "utente";
}

export interface ElencoCatalogo {
  voci: VoceCatalogoElenco[];
  errori?: { file: string; errore: string }[];
}

/** The serial settings of a line or of a commissioning mode. */
export interface SerialeModbus { baud_rate: number; parity: string; data_bits: number; stop_bits: number }

/** One commissioning mode: the address and serial the module answers at
 *  while it is in setup (dip switches), or `id: "attuali"` = the device
 *  address and the bus serial of the project. */
export interface ModoMessaInServizio {
  id: string;
  unit_id?: number;
  seriale?: SerialeModbus;
  /** What the operator does before the write (set the dips, power cycle). */
  prima?: TestoIt;
  /** The DIP switch positions of this mode (18-12-2026): one value per
   *  switch, switch 1 first, 1 = ON. The window draws them. */
  dip?: number[];
}

/** A register write of the catalog, by register `nome`. */
export interface ScritturaCatalogo { registro: string; valore: number }

/** `modbus.messa_in_servizio` of a catalog entry (17-12-2026, plan
 *  docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 3).
 *  Registers are named by `nome`; `scripts/check_catalogo.sh` checks the
 *  block. */
export interface MessaInServizio {
  /** The registers that take the new address, baud code and parity code. */
  registri: { indirizzo: string; baud?: string; parita?: string };
  /** Code written to `registri.baud` → bps. */
  codifica_baud?: Record<string, number>;
  /** Code written to `registri.parita` → parity (and stop bits, 1 if absent). */
  codifica_parita?: Record<string, { parity: string; stop_bits?: number }>;
  /** The writes that store the new values (in order). */
  salva?: ScritturaCatalogo[];
  /** When the module uses the new values: after a power cycle, at once, or
   *  after a restart of its own. */
  effetto: "riaccensione" | "subito" | "automatico";
  /** A read that proves the right model answers; `valore` absent = any. */
  identita?: { registro: string; valore?: number };
  modi: ModoMessaInServizio[];
  /** What the operator does after the write (dips back, power cycle). */
  dopo?: TestoIt;
  /** The DIP switch positions for the step «after» (18-12-2026), as `dip` of a mode. */
  dip_dopo?: number[];
  /** The name of each switch, as printed on the device (18-12-2026), switch 1 first. */
  dip_nomi?: string[];
}

/** Una voce intera, con gli include risolti dal runtime. */
export interface VoceCatalogo extends VoceCatalogoElenco {
  versione?: number;
  fuori_produzione?: boolean;
  modbus?: {
    ordine?: OrdineModbus;
    timeout_ms?: number;
    seriale?: { baud_rate: number; parity: string; data_bits: number; stop_bits: number };
    trasporto?: "tcp" | "rtu" | "entrambi";
    /** Gli indirizzi letti in `da..a` si scrivono `scostamento` più in là. */
    setup_ritardato?: { da: number; a: number; scostamento: number };
    /** Inverter (01-11-2026): cosa viaggia nel socket, e le impostazioni del bus
     *  che il modello vuole (la chiavetta Solarman: porta 8899, pause, tentativi). */
    trasporto_tcp?: TrasportoTcp;
    porta?: number;
    intervallo_ms?: number;
    pausa_ms?: number;
    tentativi?: number;
    blocchi?: BloccoModbus[];
    /** How address, baud and parity are written into the module (17-12-2026). */
    messa_in_servizio?: MessaInServizio;
  };
  /** «inverter»: i punti del gruppo `principali` parlano il vocabolario canonico. */
  categoria?: string;
  verifica?: { stato: "non_verificata" | "parziale" | "verificata"; data: string; note?: TestoIt };
  registri: RegistroCatalogo[];
}

/** Lo stato di un bus o di un dispositivo (`GET /api/sources/stato`). */
export interface StatoCollegamento {
  /** `in_messa_in_servizio`: a serial bus that lent its port to the commissioning of a module (17-12-2026).
   *  `expected_absence`: the source is in its expected absence, and this bus or
   *  device does not answer (18-12-2026): «at rest», not an error. */
  stato: "mai_connesso" | "ok" | "non_risponde" | "in_messa_in_servizio" | "expected_absence";
  errore?: string;
  da_ms: number;
}

/** Lo stato di una sorgente avviata: il bus, e i dispositivi per unit id. */
export interface StatoSorgente extends StatoCollegamento {
  dispositivi?: Record<string, StatoCollegamento>;
}

export interface ModbusTcpSource {
  /** `false` = kept in the project but not started (21-11-2026); absent = on. */
  enabled?: boolean;
  /** Missed rounds before the tags go Bad; within them the last value stays, Uncertain. */
  tolerance_rounds?: number;
  kind: "modbus_tcp";
  id: string;
  host: string;
  port: number;
  /** Formato di prima (un dispositivo per sorgente): vale solo senza `devices`. */
  unit_id?: number;
  /** Predefinito per i dispositivi del bus. */
  poll_interval_ms: number;
  /** Formato di prima. */
  ordine?: OrdineModbus;
  /** Formato di prima. */
  registers?: RegisterMapping[];
  /** Più unit id dietro lo stesso indirizzo (un gateway). */
  devices?: DispositivoModbus[];
  /** Cosa viaggia nel socket (01-11-2026): MBAP (predefinito), la trama RTU
   *  nuda, o la trama RTU in un pacchetto Solarman V5. */
  trasporto?: TrasportoTcp;
  /** Il numero di serie della chiavetta Solarman: senza, non risponde. */
  seriale_logger?: number;
  /** Pausa minima fra due richieste, in ms. */
  pausa_ms?: number;
  /** Tentativi su una lettura con la risposta rotta. */
  tentativi?: number;
  /** Pubblica i contatori `<id>.diagnostica.*` (01-11-2026). */
  diagnostica?: boolean;
  /** String tag with the address: it wins over `host` when it has a text, and
   *  the session starts again when it changes (09-12-2026). */
  host_tag?: string;
  /** Ceiling of the wait between two connection attempts, in s (default 30). */
  reconnect_max_s?: number;
  /** When the devices are absent by nature (17-12-2026); absent = never. */
  expected_absence?: ExpectedAbsence;
}

/** The expected absence of a source (17-12-2026, plan
 *  `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`). Twin of
 *  `hmi_core::ExpectedAbsence`. The source is at rest when the bool `tag` has
 *  the value `when`, **or** when the local time is in the daily window
 *  `from`–`to`. While at rest a silence is not an error, and the tags keep
 *  the last value as Uncertain. Only Modbus TCP and Modbus RTU have it. */
export interface ExpectedAbsence {
  /** The bool tag of the condition. The source reads it; it does not write it. */
  tag?: string;
  /** The value of `tag` that means «at rest». Absent = `true`. */
  when?: boolean;
  /** «HH:MM» local time of the panel, included. */
  from?: string;
  /** «HH:MM», excluded. Before `from` = across midnight; equal = never. */
  to?: string;
}

export type TrasportoTcp = "mbap" | "rtu_su_tcp" | "solarman_v5";

export interface ModbusRtuSource {
  /** `false` = kept in the project but not started (21-11-2026); absent = on. */
  enabled?: boolean;
  /** Missed rounds before the tags go Bad; within them the last value stays, Uncertain. */
  tolerance_rounds?: number;
  kind: "modbus_rtu";
  id: string;
  /** Serial device path, e.g. /dev/ttyS0 or /dev/ttyUSB0. */
  device: string;
  /** Baud rate, e.g. 9600, 19200, 115200. Default 9600. */
  baud_rate: number;
  /** Parity: "N" (none), "E" (even), "O" (odd). Default "N". */
  parity: string;
  /** Data bits: 7 or 8. Default 8. */
  data_bits: number;
  /** Stop bits: 1 or 2. Default 1. */
  stop_bits: number;
  /** Formato di prima (un dispositivo per sorgente): vale solo senza `devices`. */
  unit_id?: number;
  poll_interval_ms: number;
  ordine?: OrdineModbus;
  /** Formato di prima. */
  registers?: RegisterMapping[];
  /** Gli slave sulla linea: la porta si apre una volta sola. */
  devices?: DispositivoModbus[];
  /** When the devices are absent by nature (17-12-2026); absent = never. */
  expected_absence?: ExpectedAbsence;
}

export interface TopicMapping {
  tag: string;
  topic: string;
  /** Optional dot-separated JSON path to extract a field from the payload. */
  json_path?: string;
  /** When set, a PUT /api/tags/:tag publishes the value to this topic (raw string payload). */
  publish_topic?: string;
  /** Per-mapping QoS override (0 / 1 / 2). Falls back to MqttSource.qos. */
  qos?: number;
  /** Richiesta dello stato al collegamento (25-10-2026): il runtime pubblica
   *  `payload` su `topic` dopo le sottoscrizioni. Gemello di
   *  `hmi_core::RichiestaStato`. */
  richiesta_stato?: RichiestaStato;
  /** L'id del dispositivo (`MqttSource.dispositivi`) a cui la riga appartiene
   *  (08-11-2026): quando è morto, il suo tag diventa Bad. */
  dispositivo?: string;
}

export interface RichiestaStato {
  topic: string;
  payload: string;
}

export interface MqttTlsConfig {
  enabled: boolean;
  ca_cert_path?: string;
  /** Non verificare l'identità del broker. Cifratura sì, autenticazione no:
   *  usare solo su reti fidate. Rende `ca_cert_path` superfluo. */
  insecure_skip_verify?: boolean;
}

export interface MqttLastWill {
  topic: string;
  payload: string;
  qos: number;
  retain: boolean;
}

export interface SparkplugMetricMapping {
  metric_name: string;
  tag: string;
  writable: boolean;
}

export interface SparkplugConfig {
  group_id: string;
  host_id: string;
  metrics: SparkplugMetricMapping[];
}

/** Una pubblicazione MQTT (01-11-2026): dei tag su un topic. `tags`: un tag,
 *  una variabile o un suo ramo; in JSON le chiavi sono le foglie relative. */
export interface PubblicazioneMqtt {
  topic: string;
  tags: string[];
  formato?: "json" | "valore";
  /** Assente = true. */
  retain?: boolean;
  intervallo_ms?: number;
  disponibilita?: { topic: string; tag: string; online?: string; offline?: string };
}

export interface MqttSource {
  /** `false` = kept in the project but not started (21-11-2026); absent = on. */
  enabled?: boolean;
  kind: "mqtt";
  id: string;
  host: string;
  port: number;
  client_id: string;
  topics: TopicMapping[];
  // ── Authentication ─────────────────────────────────────────────────
  username?: string;
  /** Server echoes "********" when a stored password is non-empty. Sending
   *  that exact string back means "leave unchanged"; an empty string clears it. */
  password?: string;
  /** Name of the env var the runtime reads at startup to resolve the password. */
  password_env?: string;
  // ── Connection tuning ──────────────────────────────────────────────
  keep_alive_secs?: number;
  clean_session?: boolean;
  /** Watchdog: if none of this source's tags update within this many seconds,
   *  the SourceSupervisor restarts it even if the connection never errored —
   *  catches a session that's technically alive but the broker has gone
   *  silent. Disabled (no watchdog) when unset. */
  max_silence_secs?: number;
  /** 0 / 1 / 2 — falls back to 0. */
  qos?: number;
  tls?: MqttTlsConfig;
  last_will?: MqttLastWill;
  /** Sparkplug B mode: when set, topics[] is ignored and payloads are protobuf. */
  sparkplug?: SparkplugConfig;
  /** When enabled, the runtime glues a per-instance random id to `client_id`
   *  (used as a prefix/suffix label) instead of using it literally — avoids
   *  collisions when the same project is opened from the IDE and/or
   *  deployed to several devices against the same broker. */
  random_client_id?: {
    enabled: boolean;
    position: "prefix" | "suffix";
  };  /** Chi sta dall'altra parte del broker (28-10-2026, piano «chi sta
   *  dall'altra parte»): il topic che dice se è vivo. Gemello di
   *  `hmi_core::DisponibilitaMqtt`. */
  disponibilita?: DisponibilitaMqtt;
  /** I dispositivi dietro il broker, ognuno col suo topic di disponibilità
   *  (08-11-2026). Gemello di `hmi_core::DispositivoMqtt`. */
  dispositivi?: DispositivoMqtt[];
  /** I tag che SWS pubblica sul broker (01-11-2026). */
  pubblica?: PubblicazioneMqtt[];
}

export interface DispositivoMqtt {
  id: string;
  disponibilita: DisponibilitaMqtt;
}

export interface DisponibilitaMqtt {
  topic: string;
  /** Il campo del JSON da leggere (`state`); senza, si confronta il testo intero. */
  json_path?: string;
  /** Il valore che vuol dire vivo; maiuscole e spazi non contano. */
  vivo: string;
}

// ── OPC-UA client source (BL-005) ─────────────────────────────────────────

export interface OpcUaNodeMapping {
  tag: string;
  node_id: string;
  description?: string;
}

export type OpcUaAuth =
  | { kind: "anonymous" }
  | { kind: "username_password"; username: string; password?: string; password_env?: string };

export interface OpcUaSource {
  /** `false` = kept in the project but not started (21-11-2026); absent = on. */
  enabled?: boolean;
  kind: "opcua_client";
  id: string;
  endpoint_url: string;
  security_policy: string;
  auth: OpcUaAuth;
  subscription_interval_ms: number;
  nodes: OpcUaNodeMapping[];
  /** `true` = qualunque certificato del server (sconsigliato). Default `false` dal 15-10-2026: fiducia al primo contatto, poi trust store. */
  trust_all_certs?: boolean;
}

/** One SWS tag exposed as an OPC-UA Variable node. */
export interface OpcUaServerNodeMapping {
  tag: string;
  /** OPC-UA string node id within the server namespace. Defaults to tag id. */
  node_id?: string;
}

/** OPC-UA server source — exposes SWS tags to OPC-UA clients. */
export interface OpcUaServerSource {
  /** `false` = kept in the project but not started (21-11-2026); absent = on. */
  enabled?: boolean;
  kind: "opcua_server";
  id: string;
  /** TCP port. Default 4840. */
  port: number;
  /** Namespace URI, e.g. urn:soligolab:sws. */
  namespace_uri: string;
  nodes: OpcUaServerNodeMapping[];
}

export interface OpcUaCertEntry {
  filename: string;
  /** "trusted" | "rejected" */
  status: "trusted" | "rejected";
  size_bytes: number;
}

export interface OpcUaHistoricalSample {
  ts_ms: number;
  value: number;
  quality: "Good" | "Bad" | "Uncertain";
}

export interface OpcUaHistoryRequest {
  endpoint_url: string;
  source_id?: string;
  auth?: OpcUaAuth;
  security_policy?: string;
  node_id: string;
  from_ms?: number;
  to_ms?: number;
  /** Max data points from the server (capped at 2000). Default 500. */
  max_values?: number;
}

export interface OpcUaBrowsedNode {
  node_id: string;
  browse_name: string;
  display_name: string;
  /** "Object" | "Variable" | "Method" | ... — only Variable can become a tag. */
  node_class: string;
  /** Il tipo SWS dedotto dal DataType del nodo (`u16`, `f32`, …), letto dal
   *  server (23-10-2026). Assente quando non si indovina: una struttura,
   *  un'enumerazione, un tipo del costruttore. */
  tipo?: string;
  /** -1 scalare, 1 array a una dimensione, n a n dimensioni. */
  rango?: number;
  /** La lunghezza di ogni dimensione, quando il server la dichiara. Uno `0`
   *  vuol dire «variabile»: un array così non si mappa su `array: [n]`. */
  dimensioni?: number[];
}

export interface OpcUaBrowseRequest {
  endpoint_url: string;
  source_id?: string;
  auth?: OpcUaAuth;
  parent_node_id?: string;
  /** "forward" (default) | "inverse" | "both". */
  direction?: "forward" | "inverse" | "both";
  security_policy?: string;
}

export interface OpcUaBrowseResponse {
  nodes: OpcUaBrowsedNode[];
}

export interface OpcUaEuromapVariable {
  spec: string; // "77" or "83"
  canonical_name: string;
  suggested_tag_suffix: string;
  description: string;
  node_id: string;
  browse_name: string;
  display_name: string;
}

export interface OpcUaEuromapDetection {
  nodes_scanned: number;
  truncated: boolean;
  variables: OpcUaEuromapVariable[];
}

export interface OpcUaDetectEuromapRequest {
  endpoint_url: string;
  source_id?: string;
  auth?: OpcUaAuth;
  security_policy?: string;
}

export interface EntityMapping {
  tag: string;
  entity_id: string;
  attribute?: string;
  write_domain?: string;
  write_service?: string;
}

export interface HomeAssistantSource {
  /** `false` = kept in the project but not started (21-11-2026); absent = on. */
  enabled?: boolean;
  kind: 'homeassistant';
  id: string;
  url: string;
  token?: string;
  token_env?: string;
  entities: EntityMapping[];
}

// ── Siemens S7 source ──────────────────────────────────────────────────────

export type S7DataType = 'bool' | 'byte' | 'int' | 'word' | 'dint' | 'real';

export interface S7TagMapping {
  tag: string;
  area: 'db' | 'm' | 'i' | 'q';
  db_num: number;
  byte_offset: number;
  bit_offset: number;
  data_type: S7DataType;
  writable: boolean;
}

export interface S7Source {
  /** `false` = kept in the project but not started (21-11-2026); absent = on. */
  enabled?: boolean;
  kind: 's7';
  id: string;
  ip: string;
  /** Porta ISO-on-TCP; assente = 102 (20-10-2026, per i PLC dietro un port forwarding). */
  port?: number;
  rack: number;
  slot: number;
  poll_interval_ms: number;
  tags: S7TagMapping[];
}

export type EnIpDataType = 'bool' | 'sint' | 'int' | 'dint' | 'lint' | 'real';

export interface EnIpTagMapping {
  tag: string;
  plc_tag: string;
  data_type: EnIpDataType;
  writable: boolean;
}

export interface EnIpSource {
  /** `false` = kept in the project but not started (21-11-2026); absent = on. */
  enabled?: boolean;
  kind: 'enip';
  id: string;
  ip: string;
  slot: number;
  poll_interval_ms: number;
  tags: EnIpTagMapping[];
}

export type HostMetric =
  | 'cpu_pct' | 'cpu_core_pct' | 'load1' | 'load5' | 'load15'
  | 'mem_used_pct' | 'mem_used_mb' | 'mem_available_mb' | 'mem_total_mb' | 'swap_used_pct'
  | 'temp' | 'disk_used_pct' | 'disk_free_gb' | 'net_rx_bps' | 'net_tx_bps' | 'uptime_s'
  | 'hostname' | 'serial_number' | 'model';

export interface HostMetricMapping {
  tag: string;
  metric: HostMetric;
  /** Zona termica, mount, interfaccia o core, secondo la metrica. */
  param?: string;
}

/** Sorgente «host»: risorse di sistema del dispositivo come tag (sola lettura). */
export interface HostSource {
  /** `false` = kept in the project but not started (21-11-2026); absent = on. */
  enabled?: boolean;
  kind: 'host';
  id: string;
  poll_interval_ms: number;
  metrics: HostMetricMapping[];
}

/** A point of the PLX800-IO module (`/dev/shm/qmb800_registers`). Mirror of
 *  `Plx800Point` in `hmi-core/src/project.rs`. */
export type Plx800Point =
  | 'in0' | 'in1' | 'in2' | 'in3' | 'in4' | 'in5' | 'in6' | 'in7'
  | 'dip1' | 'dip2' | 'dip3' | 'dip4' | 'dip5' | 'dip6'
  | 'led_redundant_supply' | 'led_operative_state'
  | 'out0' | 'out1' | 'out2' | 'out3' | 'out4' | 'out5' | 'out6' | 'out7'
  | 'led_run_red' | 'led_run_green' | 'led_error' | 'led_a1_red' | 'led_a1_green' | 'led_a2_red' | 'led_a2_green'
  | 'poe_en' | 'run_led_mode' | 'pwm_mask' | 'pwm_freq_g0' | 'pwm_freq_g1'
  | 'pwm_duty_out0' | 'pwm_duty_out1' | 'pwm_duty_out2' | 'pwm_duty_out3'
  | 'pwm_duty_out4' | 'pwm_duty_out5' | 'pwm_duty_out6' | 'pwm_duty_out7'
  | 'vcap_mv' | 'vcap_switch_mv' | 'supply_cpu_mv' | 'supply_main_mv' | 'supply_sec_mv' | 'board_temp_c'
  | 'diag_rx_total' | 'diag_rx_ok' | 'diag_rx_err' | 'diag_tx_total' | 'diag_tx_ok' | 'diag_tx_err'
  | 'fresh' | 'update_count' | 'fail_count' | 'writer_active' | 'foreign_writer';

export interface Plx800PointMapping {
  tag: string;
  point: Plx800Point;
}

/** Source `plx800_io`: the I/O module of a PLX800. Reads always; commands
 *  outputs, LEDs, PWM and PoE only with `writes`. */
export interface Plx800IoSource {
  /** `false` = kept in the project but not started; absent = on. */
  enabled?: boolean;
  kind: 'plx800_io';
  id: string;
  poll_interval_ms: number;
  /** Absent = read only. */
  writes?: boolean;
  points: Plx800PointMapping[];
  /** What the outputs do when the source stops (a save, a deploy, a close).
   *  Absent = `safe_state`. `hold` keeps them, except at the stop of the
   *  runtime and when the module image has not moved for 5 s (13-12-2026). */
  on_stop?: 'safe_state' | 'hold';
}

/** A variable of a LogicLab PLC bound to a tag: `symbol` as the symbol table
 *  names it (`cnt`, `main.swsReal`, `arr[3]`), not case sensitive. */
export interface LogicLabMapping {
  tag: string;
  symbol: string;
}

/** Source `logiclab`: the PLC on the same device, read from the memory of
 *  LLExec through the plugin LLXPlugin_SwsBridge. Read only (phase 1). */
export interface LogicLabSource {
  /** `false` = kept in the project but not started; absent = on. */
  enabled?: boolean;
  kind: 'logiclab';
  id: string;
  poll_interval_ms: number;
  /** Abstract socket of the plugin; default `sws-llx-0`. */
  socket?: string;
  /** SWS may write the variables of the program (phase 2). The plugin must
   *  allow it too (`install.sh --writes`). Absent = read only. */
  writes?: boolean;
  points: LogicLabMapping[];
}

/** One device that the `http_probe` source asks with an HTTP GET. The URL is
 *  `url`, or the text of the tag `url_tag` (it wins when it has a text). */
export interface HttpProbeTarget {
  url?: string;
  url_tag?: string;
  /** Bool tag: false (or no value) = do not ask. Absent = always ask. */
  enabled_tag?: string;
  /** Bool: true while the device answers 200. */
  online_tag?: string;
  /** datetime (ms) of the last answer 200. */
  last_ok_tag?: string;
  /** Duration of the last answer 200, in ms. */
  response_ms_tag?: string;
  /** HTTP status of the last answer; 0 = no answer. */
  http_status_tag?: string;
}

/** Source `http_probe` (09-12-2026): an HTTP GET to each target, to know if
 *  the device answers. Read only. */
export interface HttpProbeSource {
  /** `false` = kept in the project but not started; absent = on. */
  enabled?: boolean;
  kind: 'http_probe';
  id: string;
  poll_interval_ms: number;
  timeout_ms: number;
  /** Absent = accept self-signed certificates (`curl -k`). */
  verify_tls?: boolean;
  targets: HttpProbeTarget[];
}

/** One device of an `ssh_exec` source. */
export interface SshExecTarget {
  host?: string;
  /** String tag with the address: it wins over `host` when it has a text. */
  host_tag?: string;
  /** Bool tag: false = skip this device. Absent = always included. */
  enabled_tag?: string;
  /** Bool: true when the last command ended with exit status 0. */
  ok_tag?: string;
  /** String: why the last command failed; empty after a success. */
  last_error_tag?: string;
}

/** Source `ssh_exec` (09-12-2026): a write of true to `command_tag` runs
 *  `command` over SSH on every enabled target. */
export interface SshExecSource {
  /** `false` = kept in the project but not started; absent = on. */
  enabled?: boolean;
  kind: 'ssh_exec';
  id: string;
  username: string;
  /** Kept in secrets.yaml; the IDE receives it masked. Absent = keys. */
  password?: string;
  command: string;
  port: number;
  timeout_ms: number;
  command_tag: string;
  /** true = do not check the host key (devices installed again). */
  accept_any_host_key?: boolean;
  targets: SshExecTarget[];
}

export type SourceDef = ModbusTcpSource | ModbusRtuSource | MqttSource | OpcUaSource | OpcUaServerSource | HomeAssistantSource | S7Source | EnIpSource | HostSource | Plx800IoSource | LogicLabSource | HttpProbeSource | SshExecSource;

// ── HomeAssistant entity browser ───────────────────────────────────────────

export interface HaBrowsedEntity {
  entity_id: string;
  state: string;
  friendly_name?: string;
  attributes: string[];
}

// ── MQTT broker browse ─────────────────────────────────────────────────────

/** One row of a Modbus test read (05-12-2026): where and how, as in a mapping row. */
export interface ModbusTestRow {
  area?: string;
  address: number;
  formato?: string;
  bit?: number;
  scale?: number;
  testi?: unknown;
}

export interface ModbusTestReadRequest {
  /** The bus, as in the draft. */
  source: unknown;
  unit_id: number;
  ordine?: string;
  timeout_ms?: number;
  rows: ModbusTestRow[];
}

/** A value, or the reason there is none. */
export interface ModbusTestRowResult { value?: unknown; error?: string }

/** `rows` (one per row, in order), or `error` when the bus cannot be read. */
export interface ModbusTestReadResponse { rows?: ModbusTestRowResult[]; error?: string }

/** «Applica ora» (17-12-2026): the setup of one device, written now. The IDE
 *  sends the bus and the setup of the draft. */
export interface ModbusApplySetupRequest {
  /** The bus, as in the draft. */
  source: unknown;
  unit_id: number;
  timeout_ms?: number;
  setup: ParametroSetup[];
}

/** What happened to one setup parameter (`hmi_plugin_modbus::EsitoSetup`). */
export type EsitoParametroSetup =
  | { nome: string; outcome: "unchanged"; value: number }
  | { nome: string; outcome: "written"; old?: number | null; new: number }
  | { nome: string; outcome: "refused"; error: string }
  | { nome: string; outcome: "no_answer" };

/** `results` (one per parameter, in order), or `error` when the bus cannot be reached. */
export interface ModbusApplySetupResponse { results?: EsitoParametroSetup[]; error?: string }

/** The identity read of a commissioning: one register, and the value the
 *  right model gives (`hmi_plugin_modbus::messa_in_servizio::Identita`). */
export interface IdentitaRicetta {
  nome: string;
  indirizzo: number;
  area: "holding" | "input";
  /** Absent = any answer proves the module is there. */
  valore?: number;
}

/** A self-contained commissioning recipe, compiled by `messaInServizio.ts`:
 *  what the runtime runs, in order (`hmi_plugin_modbus::messa_in_servizio::Ricetta`). */
export interface RicettaMessaInServizio {
  /** The mode it comes from (`dip_1_0`, `attuali`, ...). */
  modo: string;
  /** Where the module answers now. */
  attuale: { unit_id: number; seriale: SerialeModbus };
  /** The current serial is the serial the bus runs at now (`inUso`, else the
   *  bus given): the job runs inside the bus session. Otherwise the runtime
   *  lends the port (phase 5). A hint: the runtime knows its own serial. */
  seriale_del_bus: boolean;
  identita?: IdentitaRicetta;
  /** FC06 one at a time, in this order: address, baud code, parity code. */
  scritture: ParametroSetup[];
  /** The writes that store the values (FC06, in order), after `scritture`. */
  salva: ParametroSetup[];
  effetto: MessaInServizio["effetto"];
  /** Where the module answers when the new values apply: the project. */
  nuovo: { unit_id: number; seriale: SerialeModbus };
}

/** `POST /api/sources/modbus/messa-in-servizio` (17-12-2026, plan
 *  docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 4). */
export interface ModbusMessaInServizioRequest {
  /** The bus, as in the draft: its port, and its serial and devices when no
   *  bus runs on the port. */
  source: unknown;
  ricetta: RicettaMessaInServizio;
  /** The name of the device in the project: the address check skips it. */
  dispositivo?: string;
  /** The wait for one answer, ms (the runtime keeps it within 50-10000). */
  timeout_ms?: number;
}

/** What happened to one step of a commissioning
 *  (`hmi_plugin_modbus::messa_in_servizio::EsitoPasso`). The first step that
 *  does not succeed stops the sequence: the steps after it are `not_done`. */
export type EsitoPassoMessaInServizio = { step: "identity" | "write" | "save"; nome: string; indirizzo: number } & (
  | { outcome: "done"; value: number }
  | { outcome: "mismatch"; expected: number; value: number }
  | { outcome: "refused"; error: string }
  | { outcome: "no_answer" }
  | { outcome: "connection_lost"; error: string }
  | { outcome: "not_done" }
);

/** `steps` (one per step, in order) and `completed` (every step done), or
 *  `error` when the module cannot be reached. A refusal before the wire
 *  (another serial on a running bus, an address conflict, a busy port) is a
 *  409 with a code the client translates (`apiError.<code>`). */
export interface ModbusMessaInServizioResponse {
  steps?: EsitoPassoMessaInServizio[];
  completed?: boolean;
  error?: string;
}

export interface MqttBrowseRequest {
  host: string;
  port: number;
  source_id?: string;
  client_id: string;
  username?: string;
  password?: string;
  tls_enabled?: boolean;
  /** Salta la verifica del certificato del broker, come per la sorgente. */
  insecure_skip_verify?: boolean;
  ca_cert_path?: string;
  /** Seconds to listen (1-15, default 8). */
  duration_secs?: number;
}

export interface BrowsedTopic {
  topic: string;
  sample_payload: string;
}

export interface MqttBrowseResponse {
  topics: BrowsedTopic[];
}

// ── Datastore types ───────────────────────────────────────────────────────

export interface SqliteBackendConfig {
  kind: "sqlite";
  path: string;
}

export interface PostgresBackendConfig {
  kind: "postgres";
  host: string;
  port: number;
  database: string;
  username: string;
  password?: string;
  ssl_mode: string;
  schema: string;
}

export interface OdbcBackendConfig {
  kind: "odbc";
  dsn?: string;
  connection_string?: string;
  table: string;
  col_tag: string;
  col_value: string;
  col_ts: string;
}

export type DatastoreBackendConfig =
  | SqliteBackendConfig
  | PostgresBackendConfig
  | OdbcBackendConfig;

export interface DatastoreConfig {
  id: string;
  label: string;
  backend: DatastoreBackendConfig;
  retention_rows?: number;
  retention_days?: number;
}

/** Ciò che il primo giro di ritenzione cancellerebbe (`hmi_historian::ritenzione::Anteprima`). */
export interface AnteprimaRitenzione {
  righe_per_eta: number;
  righe_per_numero: number;
  righe_totali: number;
  byte_stimati?: number | null;
}

/** Lo stato della ritenzione automatica di un datastore (`GET /api/datastores/retention`). */
export interface StatoRitenzioneDatastore {
  id: string;
  label: string;
  retention_rows?: number | null;
  retention_days?: number | null;
  stato: "non_configurata" | "da_confermare" | "attiva";
  anteprima?: AnteprimaRitenzione;
  errore?: string;
}

export interface StatoRitenzione {
  ora: string;
  ultimo_giro_ms?: number | null;
  datastores: StatoRitenzioneDatastore[];
}

export interface DatastoreStats {
  kind: string;
  tag_count: number;
  sample_count: number;
  oldest_ms: number | null;
  newest_ms: number | null;
  size_bytes: number | null;
  connected: boolean;
  error: string | null;
}


export interface SmtpConfig {
  host: string;
  port?: number;
  from: string;
  username?: string;
  password?: string;
  starttls?: boolean;
}

export interface TelegramConfig {
  /** Bot token from BotFather. Masked ("********") on GET responses. */
  bot_token: string;
  /** Destination chat IDs (numeric or @channelusername). Messages go to all. */
  chat_ids: string[];
}

/** Un destinatario email, con la lingua in cui scrivergli (29-09-2026). */
/** Un report programmato (P3, 26-10-2026). Gemello di `hmi_core::ReportDef`. */
/** A meter of the grid, of a production or of a storage (05-12-2026). The
 *  power's sign gives the direction (grid: + import; storage: + charge); the
 *  counters (kWh or Wh, cumulative) win over the power when present. */
export interface EnergyMeter {
  id: string;
  name?: string;
  power_tag?: string;
  counter_in?: string;
  counter_out?: string;
}

/** A consumer, or a group of consumers when it has no tag. */
export interface EnergyNode {
  id: string;
  name?: string;
  power_tag?: string;
  counter_tag?: string;
  children?: EnergyNode[];
}

/** The energy section of a project: twin of `EnergyConfig` in hmi-core. */
export interface EnergyConfig {
  grid?: EnergyMeter;
  production?: EnergyMeter[];
  storage?: EnergyMeter[];
  house_power_tag?: string;
  consumers?: EnergyNode[];
  /** Days the minutes are kept, then hours (default 365). */
  minute_days?: number;
  /** Seconds without a value after which a power is no longer integrated (default 900). */
  max_gap_s?: number;
}

export interface ReportDef {
  id: string;
  titolo?: string;
  periodo?: "turno" | "giorno" | "settimana" | "mese";
  /** Cron a cinque campi; assente = quello del periodo. */
  quando?: string;
  tags: string[];
  intervallo_min?: number;
  /** Assente = sì. */
  allarmi?: boolean;
  formati?: ("pdf" | "xlsx")[];
  email?: Destinatario[];
  conserva?: number;
  /** The look of the report (15-12-2026). Twin of `hmi_core::ReportLook`. */
  look?: ReportLook;
  /** The sections, in order. Absent = the three tables of before: the
   *  statistics of `tags`, their trend table, the alarms. */
  sections?: ReportSection[];
}

export interface ReportLook {
  /** A PNG or JPEG file of the project. */
  logo?: string;
  /** `#rrggbb`. */
  accent_color?: string;
  subtitle?: string;
  orientation?: "portrait" | "landscape";
}

export type ReportMeasure =
  | "min" | "max" | "mean" | "last" | "consumption" | "max_with_time" | "min_with_time"
  | "time_above" | "time_below" | "time_on" | "daily_max";

export interface ReportSummaryRow {
  tag: string;
  measure: ReportMeasure;
  /** For `time_above` and `time_below`. */
  threshold?: number;
  label?: string;
}

/** One section of a report. Twin of `hmi_core::ReportSection`. */
export type ReportSection =
  | { type: "statistics"; title?: string; tags: string[] }
  | { type: "summary"; title?: string; rows: ReportSummaryRow[] }
  | { type: "chart"; title?: string; kind?: "line" | "bars"; tags: string[]; interval_min?: number }
  | { type: "table"; title?: string; tags: string[]; interval_min?: number }
  | { type: "energy"; title?: string }
  | { type: "alarms"; title?: string }
  | { type: "text"; title?: string; text: string };

export interface FileReport { nome: string; dimensione: number; quando_ms: number }

export interface ReportElenco extends ReportDef {
  file: FileReport[];
  /** Questo processo li genera da solo (il pannello sì, IDE e cloud no). */
  programmati: boolean;
}

export interface Destinatario {
  indirizzo: string;
  /** Assente = la lingua del canale email. */
  lingua?: string;
}

/** Dove va l'email di un allarme, come `telegram_mode` per Telegram. */
export type AlarmEmailMode = "progetto" | "propri" | "off";

export interface CanaliEvento {
  email: boolean;
  telegram: boolean;
  /** SMS e chiamata ai reperibili (P4, 26-10-2026): solo scatto ed escalation. */
  sms?: boolean;
  voce?: boolean;
}

/** L'account Twilio (P4). Il token arriva mascherato dalle GET. */
/** `account_sid` comincia sempre per `AC` e sta nell'URL di ogni chiamata, anche
 *  quando ci si autentica con una chiave API (`api_key_sid`/`api_key_secret`,
 *  28-10-2026). La firma dei webhook in arrivo Twilio la calcola **sempre** col
 *  token dell'account, mai con la chiave. */
export interface TwilioConfig {
  account_sid: string;
  auth_token: string;
  api_key_sid?: string;
  api_key_secret?: string;
  numero: string;
}

/** Una persona reperibile: giorni 1 (lun) - 7 (dom), fascia `HH:MM`. */
export interface Reperibile { nome: string; telefono: string; giorni?: number[]; dalle?: string; alle?: string }

/** La tabella eventi × canali della scheda Notifiche. Assente = i default, che
 *  riproducono il comportamento di prima (vedi `TABELLA_PREDEFINITA`). */
export interface TabellaEventi {
  scatto: CanaliEvento;
  rientro: CanaliEvento;
  escalation: CanaliEvento;
  esito_aggiornamento: CanaliEvento;
  versione_nuova: CanaliEvento;
}

/** Gemello di `TabellaEventi::default()` in `hmi-core`. */
export const TABELLA_PREDEFINITA: TabellaEventi = {
  scatto: { email: true, telegram: true },
  rientro: { email: false, telegram: false },
  escalation: { email: true, telegram: true },
  esito_aggiornamento: { email: false, telegram: true },
  versione_nuova: { email: false, telegram: false },
};

export interface NotificationConfig {
  smtp?: SmtpConfig;
  telegram?: TelegramConfig;
  /** I destinatari email di progetto: l'equivalente dei `chat_ids` di Telegram. */
  destinatari_email?: Destinatario[];
  /** Quali eventi escono su quali canali. */
  eventi?: TabellaEventi;
  /** Lingua predefinita di email e Telegram. Una notifica non ha uno schermo,
   *  quindi non ha «la lingua corrente»: si decide nel progetto. Assente = la
   *  lingua principale della tabella lingue. */
  notify_lang?: string;
  /** Lingua delle sole email, se diversa dalla predefinita (Q57, per canale). */
  notify_lang_email?: string;
  /** Lingua dei soli messaggi Telegram, se diversa dalla predefinita. */
  notify_lang_telegram?: string;
  /** SMS e chiamate (P4, 26-10-2026). */
  twilio?: TwilioConfig;
  /** L'ordine è l'ordine di escalation. */
  reperibili?: Reperibile[];
  /** Minuti prima di avvisare il reperibile successivo. Assente = 10. */
  telefono_attesa_min?: number;
}

/** How synoptic pages are sized/scaled at runtime — project-wide setting. */
export type PageSizeMode = "fixed" | "ratio" | "fluid";

/** Un'eccezione del navigatore di pagine per una pagina: etichetta, posizione, esclusione. */
export interface NavItem {
  page_id: string;
  /** Sovrascrive il nome della pagina; accetta `{{token}}`. Vuoto = nome della pagina. */
  label?: string;
  /** Posizione (1 = prima) fra le voci visibili; vuoto = posizione naturale. */
  order?: number;
  /** Esclude la pagina da questo navigatore (resta raggiungibile da altri). */
  hidden?: boolean;
}

/** An extra button of the page navigator: it opens `page_id`, wherever that page is in the tree. */
export interface NavLink {
  page_id: string;
  /** Button text; `{{token}}` allowed. Empty = page name. */
  label?: string;
  /** Position (1 = first) among the visible entries; empty = at the end. */
  order?: number;
}

/** Un nodo dell'albero delle pagine: l'id di una pagina e i suoi figli, in ordine. */
export interface PageTreeNode {
  id: string;
  children?: PageTreeNode[];
}

export interface PageLayoutConfig {
  size_mode: PageSizeMode;
  /** Aspect ratio label ("16:10" | "16:9" | "4:3" | "21:9" | "1:1" | "custom").
   *  Only meaningful when size_mode === "ratio". Il 16:10 (1280×800) è il default:
   *  è la forma dei pannelli, non dei monitor. */
  aspect_ratio?: string;
  /** Id of the page the viewer opens by default and the kiosk rotation restarts from. */
  home_page_id?: string;
  /** Viewer a schermo pieno: nasconde la barra di navigazione superiore e la
   *  fascia allarmi, così sul pannello viene renderizzata solo l'area della
   *  pagina. Gli allarmi attivi compaiono sovrapposti, senza rubare spazio.
   *  Non riguarda l'header dell'IDE. Con la barra nascosta la navigazione tra
   *  pagine passa dagli oggetti `navbutton` o dalla rotazione automatica. */
  hide_viewer_chrome?: boolean;
  /** The «Test functions» button (🧪) of the viewer, bottom left. Off when
   *  absent (05-12-2026): before, every page of a project with a function
   *  showed it to every operator. */
  show_function_tester?: boolean;
  /** Id della pagina di boot «abilitata» (T-72): quella che il deploy installa
   *  come immagine di avvio del pannello. Una sola, per costruzione. */
  boot_page_id?: string;
  /** Formato predefinito di progetto (T-72 F3): le pagine nuove nascono con queste
   *  misure e questo sfondo. Le riempie la prima impostazione esplicita di una
   *  pagina; il runtime non le legge (contano quelle scritte su ogni pagina). */
  default_width?: number;
  default_height?: number;
  default_background?: string;
  default_background_dark?: string;
  /** Gerarchia e ordine delle pagine. Assente = elenco piatto in ordine
   *  alfabetico (come prima): si legge sempre passando da `riconcilia`. */
  page_tree?: PageTreeNode[];
  /** La cornice delle pagine che non ne dichiarano una (15-10-2026). */
  cornice_predefinita?: string;
  /** L'etichetta del preset scelto per il formato predefinito (08-11-2026):
   *  più preset hanno la stessa misura, e dalla sola misura un WP630 tornava
   *  «Full HD 16:9». Solo per la finestra; contano le misure. */
  dispositivo?: string;
  /** How the panel is mounted for this project; absent = landscape. A
   *  portrait project has pages taller than wide, and the viewer that owns
   *  the screen turns the picture 90° (plan docs/archive/2026-11-15-rotazione-dello-schermo). */
  orientation?: Orientation;
}

export type Orientation = "landscape" | "portrait";

/** Motore di rendering a cui è destinato il progetto — vedi
 *  docs/adr/0002-lvgl-rendering-engine.md. `undefined` = "web" (default
 *  legacy, ogni progetto creato prima di questo campo). */
export type ProjectTargetKind = "web" | "lvgl_framebuffer" | "lvgl_wayland";

export interface ProjectTarget {
  kind: ProjectTargetKind;
}

/** Un simbolo disegnato nel progetto: la descrizione, cioè le chiamate del
 *  disegno (forma, velo, parte, flangia…). La forma esatta delle operazioni la
 *  conosce il runtime; qui viaggia com'è. */
export interface DescrizioneSimbolo {
  slug: string;
  w: number;
  h: number;
  tipo?: string;
  body: string;
  it: string;
  en: string;
  /** Library symbol this one is a project variant of (`lib:<family>/<slug>`):
   *  drawn wherever that symbol is (plan 2026-11-18-editor-dei-simboli). */
  overrides?: string;
  /** The entry of the company's library this symbol is a copy of, and the
   *  version copied (plan 2026-11-21-simboli-fase-7-libreria-aziendale). */
  library?: { slug: string; version: string };
  ops: Record<string, unknown>[];
}

/** Una descrizione compilata dal runtime (`POST /api/simboli/compila`). */
export interface SimboloCompilato {
  slug: string;
  ok: boolean;
  svg?: string;
  voce?: import("@/symbols/lib/manifest").SimboloLib;
  errori: string[];
}

/** `pannello` del progetto: specchio di `PannelloConfig` in `hmi-core`. */
export interface PannelloConfig {
  fps?: number;
  /** Percento, 5-100. Assente = SWS non tocca la luce. */
  luminosita?: number;
  /** Dimmed brightness, percent of the maximum (1-100, below `luminosita`).
   *  Absent = 15 % of the normal one. */
  dimmed_brightness?: number;
  oscura_dopo_min?: number;
  spegni_dopo_min?: number;
  beep?: BeepTocco;
}

/** `control_panel` of the project: mirror of `ControlPanelConfig` in `hmi-core`. */
export interface ControlPanelConfig {
  /** The master; absent = true. Off, neither the gesture nor the synoptic action open it. */
  enabled?: boolean;
  /** Absent = true: the finger held in a corner opens it (under the master). */
  gesture_enabled?: boolean;
  /** Absent = true: the synoptic action `open_control_panel` opens it (under the master). */
  button_enabled?: boolean;
  /** Masked by the server ("********") when the project sets a PIN; absent =
   *  the device's initial PIN. */
  pin_hash?: string;
  /** Absent = true: the device may have a corner that reboots it when held. */
  reboot_corner_enabled?: boolean;
}

export interface BeepTocco {
  frequenza_hz: number;
  durata_ms: number;
  /** Percento, 1-100. */
  volume: number;
}

/** The panel a project remembers: `username` absent = no user. */
export interface LastDevice {
  url: string;
  username?: string;
}

export interface ProjectInfo {
  /** `plant_id`: the identity of the plant (27-11-2026). Same id = a copy of
   *  the same plant: the deploy keeps history and users on the panel. */
  meta: { name: string; version: string; plant_id?: string };
  /** I tipi struttura riusabili (Fase 1b). Assente nei progetti che non ne hanno. */
  types?: TypeDef[];
  tags: TagDef[];
  sources: SourceDef[];
  alarms?: AlarmDef[];
  functions?: FunctionDef[];
  custom_symbols?: CustomSymbol[];
  /** I simboli disegnati nel progetto (`prj:<slug>`): descrizioni che il
   *  runtime compila nello stesso SVG a strati della libreria
   *  (`hmi-core/src/simboli_prj.rs`). Assente nei progetti che non ne hanno. */
  simboli?: DescrizioneSimbolo[];
  datastores?: DatastoreConfig[];
  global_scripts?: GlobalScriptDef[];
  /** I report programmati (P3, 26-10-2026). */
  reports?: ReportDef[];
  /** The energy of the plant (05-12-2026, plan docs/plans/2026-11-01-gestione-energia.md). */
  energy?: EnergyConfig | null;
  notifications?: NotificationConfig;
  /** The panel's users from LDAP (plan 2026-11-21-p6-2fa-e-ldap). */
  ldap?: import("@/api/client").LdapConfig;
  languages?: LanguageTable;
  page_layout?: PageLayoutConfig;
  /** Lo schermo del pannello (12-11-2026): `fps` = quante volte al secondo i
   *  viewer, LVGL e web, ridisegnano al più. Assente = 20. Dal 13-11 luce,
   *  riposo e beep al tocco: valgono dove l'installazione li dà al viewer
   *  (oggi il Tiny TY), altrove non fanno niente. */
  pannello?: PannelloConfig;
  /** The device control panel (plan 2026-11-13-pannello-di-controllo). */
  control_panel?: ControlPanelConfig;
  /** The panel this project was last connected to, without the password
   *  (plan 2026-11-20-dispositivo-ricordato-per-progetto). */
  last_device?: LastDevice;
  /** Lo stile dei simboli del progetto (Fase 4 del piano dei simboli di libreria). */
  symbol_style?: import("@/symbols/stileProgetto").StileSimboliProgetto;
  /** The object style of the project: one named style for all the object
   *  types (plan 2026-10-30-stile-grafico-di-progetto). Absent = `classic`. */
  object_style?: import("@/objectStyle").ObjectStyle;
  /** Le regole di contesto dell'IA (04-11-2026): viaggiano col progetto. */
  ai?: RegoleIa;
  target?: ProjectTarget;
  /** Override per-progetto dell'intervallo di auto-backup (minuti). `undefined`
   *  = eredita il default di processo (`--auto-backup-interval-minutes`). */
  auto_backup_interval_minutes?: number;
  /** Override per-progetto di quanti auto-backup tenere. `undefined` = eredita
   *  il default di processo (`--auto-backup-retention`). */
  auto_backup_retention?: number;
  /** L'ora del giro notturno di ritenzione dei datastore, "HH:MM" locale; assente = 03:00 (20-10-2026). */
  ritenzione_ora?: string;
  /** The tag renames that the history follows (plan
   *  2026-11-27-cambio-di-nome-del-progetto, part C). The runtime adds the
   *  entries (`POST /api/project/tag-renames`) and applies each one once. */
  tag_renames?: TagRename[];
  /** Q58 — le sorgenti non le ha ancora guardate nessuno: il progetto viene da
   *  un template e porta gli indirizzi dell'esempio. Finché è acceso il runtime
   *  **non le avvia**, e salvare dalla scheda Sorgenti lo spegne. */
  sorgenti_da_rivedere?: boolean;
  /** Il progetto è nato vuoto da «Nuovo progetto» e la finestra «Impostazioni
   *  progetto» non è ancora stata chiusa: l'IDE la apre da sé (08-11-2026). */
  impostazione_iniziale?: boolean;
}

/** One tag rename that the history follows: the samples of `from` go to `to`. */
export interface TagRename {
  id: string;
  from: string;
  to: string;
}

// ── Project language table (T-40) ──────────────────────────────────────────
// Traduzioni dei messaggi che l'autore scrive negli oggetti. Il viewer risolve
// i riferimenti `{{token}}` nei campi testo secondo la lingua corrente.

/** Una voce: un token/chiave e le sue traduzioni per codice lingua. */
export interface LangEntry {
  key: string;
  /** codice lingua → testo tradotto */
  values: Record<string, string>;
  /** Lingue riempite dalla macchina (non si sovrascrive il lavoro umano). */
  auto?: string[];
  /** Traduzioni PROPOSTE e non ancora approvate: lingua → testo.
   *  Stanno fuori da `values` di proposito — una proposta non deve poter
   *  raggiungere un pannello. Ci finisce ciò che è tornato mutilato, tipicamente
   *  un segnaposto di formato perso per strada. */
  proposte?: Record<string, string>;
}

export interface LanguageTable {
  /** Codice della lingua sorgente/predefinita (es. "it"). */
  default: string;
  /** Codici lingua presenti, in ordine (es. ["it","en","de"]). */
  langs: string[];
  entries: LangEntry[];
}

// ── Reusable Python functions ──────────────────────────────────────────────

/** One parameter on a `FunctionDef`. The `default` is whatever JSON the
 *  user authored; the server-side validator enforces a Python-identifier
 *  name and rejects keywords. */
export interface FunctionParam {
  name: string;
  default?: string | number | boolean;
}

/** A reusable Python function authored at the project level. Objects
 *  reference it by `name` in their on_press_fn / on_release_fn fields. */
export interface FunctionDef {
  /** Stable client-generated id (survives renames of `name`). */
  id: string;
  /** Display name — also the lookup key used by the run endpoint. */
  name: string;
  description?: string;
  /** Python source — capped at 64 KB by the server. */
  code: string;
  params: FunctionParam[];
  /** The lowest role that may run it from a page ("Viewer" | "Operator" |
   *  "Supervisor" | "Admin"); absent = Operator (22-11-2026). */
  min_role?: string;
}

// ── Alarm types ───────────────────────────────────────────────────────────

export type AlarmSeverity = "Info" | "Warning" | "Critical";

export type AlarmCondition =
  | { kind: "above"; threshold: number }
  | { kind: "below"; threshold: number }
  | { kind: "bool_equals"; value: boolean }
  | { kind: "bool_true" }
  | { kind: "bool_false" }
  | { kind: "and"; conditions: AlarmCondition[] }
  | { kind: "or";  conditions: AlarmCondition[] }
  | { kind: "not"; condition: AlarmCondition };

/** Un livello di un allarme: quando scatta, quanto è grave, cosa dice.
 *
 *  Dal 23-09-2026 un tag si aggancia a **un solo** allarme e i livelli sono le
 *  sue soglie. Prima si dichiaravano N allarmi sullo stesso tag e scattavano
 *  tutti insieme: tre righe per un fenomeno solo. Vince il livello con la
 *  severità più alta fra le condizioni vere. */
export interface AlarmLevel {
  condition: AlarmCondition;
  severity?: AlarmSeverity;
  message?: string;
  /** Isteresi di questo livello; assente = quella dell'allarme. */
  dead_band?: number;
}

export interface AlarmDef {
  id: string;
  tag: string;
  /** I livelli. Vuoto o assente = formato vecchio (`condition` qui sotto): si
   *  legge per poter correggere il progetto, ma il server **rifiuta il
   *  salvataggio** finché non lo si converte. */
  levels?: AlarmLevel[];
  /** Formato vecchio, in sola lettura. */
  condition?: AlarmCondition;
  message?: string;
  severity?: AlarmSeverity;
  notify_url?: string;
  dead_band?: number;
  /** Seconds condition must be continuously true before alarm activates. */
  on_delay_s?: number;
  /** Seconds condition must be continuously false before alarm clears. */
  off_delay_s?: number;
  /** Tag that suppresses this alarm when its value matches inhibit_condition. */
  inhibit_tag?: string;
  /** Condition on inhibit_tag that means "alarm is inhibited" (default: bool_true). */
  inhibit_condition?: AlarmCondition;
  /** I destinatari **propri** dell'allarme, per `email_mode: "propri"`.
   *  Fino al 29-09-2026 erano stringhe; il server li rimanda sempre come oggetti. */
  notify_email?: Destinatario[];
  /** Dove va l'email: assente = i propri se ci sono, altrimenti quelli di progetto
   *  (è ciò che facevano i progetti scritti prima del campo). */
  email_mode?: AlarmEmailMode;
  /** Seconds after which an unacknowledged alarm triggers escalation email. */
  escalate_after_s?: number;
  /** I destinatari dell'escalation. */
  escalate_to?: Destinatario[];
  /**
   * Where this alarm's Telegram message goes. **Absent = "global"**: projects
   * written before this field existed notified every configured chat, and
   * treating absence as "off" would silently mute alarms already in service.
   */
  telegram_mode?: AlarmTelegramMode;
  /** Chats for `telegram_mode: "chats"`. Ignored in the other two modes. */
  telegram_chat_ids?: string[];
}

/** Per-alarm Telegram routing: configured chats / only its own / none. */
export type AlarmTelegramMode = "global" | "chats" | "off";

export interface RecipeSetpoint {
  tag: string;
  value: boolean | number | string;
}

export interface RecipeDef {
  id: string;
  name: string;
  setpoints: RecipeSetpoint[];
}

export interface RecipeSummary {
  id: string;
  name: string;
  setpoints_count: number;
}

export interface RecipeApplyResult {
  recipe_id: string;
  applied: number;
  total: number;
  errors: string[];
  applied_by: string;
  ts_ms: number;
}

export interface RecipeApplyEvent {
  recipe_id: string;
  recipe_name: string;
  ts_ms: number;
  applied_by: string;
  setpoints_count: number;
}

/** Aggregate statistics for a tag's historian samples. */
/** The measures of one trace between two markers of the trend
 *  (`GET /api/history/measures`, phase T3): twin of `Measures` in
 *  `hmi-core/src/trend_measures.rs`. `null` is a value that is not there. */
export interface TraceMeasures {
  tag: string;
  /** All the good samples are booleans: an on/off trace. */
  boolean: boolean;
  samples: number;
  covered_ms: number;
  value_from: number | null;
  value_to: number | null;
  delta: number | null;
  min: number | null;
  max: number | null;
  mean: number | null;
  /** The value multiplied by the hours it held: W → Wh, m³/h → m³. */
  integral_h: number | null;
  slope_per_h: number | null;
  on_ms: number | null;
  switches: number | null;
}

/** The answer of `GET /api/history/measures`. */
export interface HistoryMeasures {
  from_ms: number;
  to_ms: number;
  measures: TraceMeasures[];
}

export interface HistoryStats {
  tag: string;
  count: number;
  min: number;
  max: number;
  avg: number;
  stddev: number;
  /** Time of the window covered by a value in force (28-11-2026): the means
   *  are weighted by time, and a window under an unchanged value has `count` 0
   *  and a mean. Missing from an older runtime. */
  covered_ms?: number;
  first_ts: number | null;
  last_ts: number | null;
}

export type IsaState =
  | "normal"
  | "active_unacked"
  | "active_acked"
  | "normal_unacked";

export interface AlarmState {
  def: AlarmDef;
  /** ISA-18.2 four-state value. */
  isa_state: IsaState;
  /** Convenience booleans derived from isa_state (backward-compat). */
  active: boolean;
  acknowledged: boolean;
  activated_at_ms: number | null;
  ack_at_ms: number | null;
  normalized_at_ms: number | null;
  last_value: number | string | boolean | null;
  /** Severità e messaggio del **livello che sta scattando adesso**: con più
   *  livelli, `def.severity` non è quella in vigore. */
  severity?: AlarmSeverity;
  message?: string;
  level?: number;
  /** True while the inhibit condition holds: suppressed by design (ISA-18.2),
   *  Normal and with no acknowledgement needed (17-12-2026). Absent when false. */
  suppressed?: boolean;
  /** True while an operator has shelved the alarm (ISA-18.2, 18-12-2026): it
   *  is Normal, it does not annunciate, and the engine still evaluates it.
   *  Absent when false, and on older runtimes. */
  shelved?: boolean;
  /** While shelved: whether the condition of the alarm is true now, on the
   *  last Good value (the raise threshold, as the unshelve evaluates it). At
   *  the unshelve an alarm with a true condition fires again. Absent when the
   *  alarm is not shelved, and while shelved when the value is not Good or not
   *  known yet: then nobody knows. */
  shelved_condition?: boolean;
}

export interface AlarmEvent {
  alarm_id: string;
  alarm_message: string;
  severity: AlarmSeverity;
  ts_activated_ms: number;
  ts_acked_ms: number | null;
  ts_normalized_ms: number | null;
  duration_s: number | null;
  acked_by: string | null;
  /** Riga chiusa senza che l'allarme finisse il suo giro: runtime spento o
   *  caduto, o allarmi ricaricati (25-09-2026). Assente sui runtime vecchi. */
  interrotto?: boolean;
  /** Row closed by a suppression by design: the inhibit condition became true
   *  while the alarm was active (17-12-2026). It needs no acknowledgement.
   *  Absent when false, and on older runtimes. */
  suppressed?: boolean;
  /** Row closed by a shelve of the operator (ISA-18.2, 18-12-2026). It needs
   *  no acknowledgement. Absent when false, and on older runtimes. */
  shelved?: boolean;
}

/** One entry of the append-only, hash-chained audit log (OPEN_QUESTIONS Q8). */
export interface AuditEntry {
  seq: number;
  ts_ms: number;
  actor: string | null;
  action: string;
  detail: unknown;
  prev_hash: string;
  hash: string;
  sig?: string | null;
}

export interface AuditVerifyReport {
  ok: boolean;
  entries: number;
  broken_at?: number | null;
  reason?: string | null;
}

export interface ShelvedAlarm {
  alarm_id: string;
  reason: string;
  /** Epoch-ms when shelving expires; 0 = indefinite. */
  until_ms: number;
  shelved_by: string;
  shelved_at_ms: number;
}

// ── Multi-project management ──────────────────────────────────────────────

export interface ProjectListEntry {
  name: string;
  /** Archiviato (18-10-2026): fuori dall'elenco normale, non si apre; conta nella
   *  quota di spazio. Assente = progetto vivo. */
  archiviato?: { quando_ms: number; da: string };
  /** In the trash (13-11-2026): hidden from the list, not openable, deleted
   *  for good at `scade_ms` (30 days, computed by the server). */
  cestino?: { quando_ms: number; da: string; scade_ms: number };
  /** L'azienda a cui appartiene, quando non e quella implicita.
   *  Assente = «questa installazione»: la schermata non la nomina, perche chi
   *  ha un impianto solo non ha motivo di sapere che il concetto esiste. */
  /** `<azienda>/<nome>`, con `-` per l'azienda implicita: e **l'indirizzo**
   *  del progetto, quello che va nelle rotte. Il nome da solo non basta piu
   *  da quando due aziende possono avere un «impianto» ciascuna. */
  riferimento: string;
  azienda?: string;
  /** Vero per i progetti di un'azienda a cui NON appartieni: li vede solo
   *  l'amministratore di piattaforma, in una sezione a parte. */
  altra_azienda?: boolean;
  has_project_yaml: boolean;
  last_modified_ms: number | null;
  /** Absolute path on the runtime's filesystem — may live outside the
   *  editor's default projects_root (custom parent_path chosen at creation). */
  path: string;
  /** Last create/open timestamp (registry-tracked); null for a legacy
   *  project never touched by the recent-projects registry yet. */
  last_opened_ms: number | null;
  /** True when the project's folder lives OUTSIDE projects_root — drives the
   *  softer "remove from list" instead of the destructive "delete".
   *  Dal 07-10-2026 non e piu «non e figlio diretto della radice»: con i
   *  progetti sotto la cartella dell'azienda quella regola li avrebbe
   *  dichiarati esterni tutti. */
  external: boolean;
  /** Quanto pesa lo storico del progetto, in byte. Assente da un runtime
   *  piu vecchio. */
  storico_byte?: number | null;
  /** `"web"` o `"lvgl"`: il motore a cui il progetto e destinato. Serve a
   *  scegliere PRIMA di aprire. Assente da un runtime piu vecchio. */
  motore?: string | null;
  /** `"1024×600"`, oppure il rapporto (`"16:9"`) per i progetti che ragionano
   *  per proporzione. Assente quando il progetto non ne dichiara nessuna. */
  risoluzione?: string | null;
  /** Quando è stata scritta la miniatura della pagina iniziale (29-10-2026):
   *  assente = nessuna miniatura, l'elenco mostra l'icona. */
  anteprima_ms?: number;
  /** `meta.version`, number of tags and of sources, size of the folder
   *  (07-12-2026). All absent from an older runtime. */
  version?: string;
  tag_count?: number;
  source_count?: number;
  size_bytes?: number;
}

export interface BrowseDirEntry {
  name: string;
  path: string;
}

export interface BrowseDirsResponse {
  path: string;
  parent: string | null;
  dirs: BrowseDirEntry[];
}

export interface TemplateEntry {
  id: string;
  label: string;
  description?: string;
}

// ── Runtime log stream (from GET /api/logs + WS /ws/logs) ─────────────────

export type LogLevel = "TRACE" | "DEBUG" | "INFO" | "WARN" | "ERROR";

export interface LogEvent {
  ts_ms: number;
  level: LogLevel;
  target: string;
  message: string;
  /** Free-form structured fields the runtime emitter attached. */
  fields?: Record<string, string | number | boolean>;
}

export interface LogFileEntry {
  date: string;       // "YYYY-MM-DD"
  size_bytes: number;
}

// ── Global scripts (T-09) ─────────────────────────────────────────────────────

export type ScriptTriggerKind =
  | { kind: "startup" }
  | { kind: "interval"; interval_s: number; interval_ms?: number }
  | { kind: "cron"; schedule: string }
  | { kind: "tag_change"; tag: string; edge: "rising" | "falling" | "any" };

export interface GlobalScriptDef {
  id: string;
  trigger: ScriptTriggerKind;
  code: string;
  enabled: boolean;
  /** A cosa serve (08-11-2026): le funzioni l'avevano, gli script no. */
  description?: string;
}

// ── GitOps (T-20) ─────────────────────────────────────────────────────────────

export interface GitStatus {
  sha: string;
  author: string;
  message: string;
  commit_date: string;
  branch: string;
  remote_url: string | null;
  clean: boolean;
  last_deploy_ms: number | null;
  unpushed_commits: number;
  /** Chiave SSH del repository: nome del file in `~/.ssh`, o il comando intero
   *  se `core.sshCommand` non l'ha scritto l'IDE; `null` = quella di ssh. */
  ssh_key: string | null;
  /** Chi firma i commit, come lo vede git (locale, altrimenti globale). */
  author_name: string | null;
  author_email: string | null;
  /** Nome o email impostati per questo repository e non ereditati. */
  identita_locale: boolean;
  /** Prova di un commit vecchio in corso: salvare è bloccato finché dura. */
  prova: ProvaInfo | null;
  /** A remote branch contains the last commit: it can no longer be changed or
   *  undone. Missing from a runtime older than the 2.28.0-dev.15. */
  head_published?: boolean;
}

/** Il commit che si sta provando, e il ramo a cui si torna. */
export interface ProvaInfo {
  sha: string;
  short: string;
  date: string;
  message: string;
  ramo: string;
}

export interface ProjectFingerprint {
  sha256: string;
  computed_at_ms: number;
}

/** Un dispositivo registrato in Configurazione → Istanza → Device → Dispositivi. Vive in
 *  `localStorage`, quindi **senza password**: quella si chiede quando serve e
 *  resta in memoria finché la pagina è aperta (vedi `passwordNelBrowser.ts`). */
export interface SavedDevice {
  label: string;
  url: string;
  user: string;
}

export interface PackageFile {
  name: string;
  size_bytes: number;
  mtime_ms: number;
}

/** Un'immagine container pronta in `dist/`. Dal 2026-07-30 la SPA sta dentro
 *  l'immagine, quindi non c'è più un secondo archivio da abbinare. */
export interface ContainerPackage {
  image_tarball: string;
  arch: string;
  version: string;
  size_bytes: number;
  mtime_ms: number;
}

/** Il legame di una parte viva di un simbolo di libreria (lancetta, leva, spia).
 *  Since 19-11-2026 every live part, and a fixed `value` when there is no tag:
 *  the tag wins (plan docs/archive/2026-11-19-animazioni-dei-simboli.md). */
export interface ParteLegata {
  tag?: string;
  value?: boolean | number | string;
  min?: number;
  max?: number;
  /** Of the tag, for a value written in the symbol (plan 2026-11-29-valore-
   *  nei-simboli): put here by the canvas (`partsWithTagDefaults`) and, for
   *  LVGL, by the server (`applica_predefiniti_tag`). */
  unit?: string;
  decimals?: number;
}

export interface TextListEntry {
  value: number | string | boolean;
  label: string;
  color?: string;
  /** F6.6: l'entry attiva fa lampeggiare l'oggetto (usato dai symbol_states). */
  blink?: boolean;
  /** Optional validity range — when either bound is set, this entry matches
   *  by range (`value_min <= v < value_max`, half-open) instead of by exact
   *  `value`. Lets entries express buckets like "10-20 → marcia lenta"
   *  without breaking existing entries, which keep matching by exact value. */
  value_min?: number;
  value_max?: number;
}

export interface BarChartSeries {
  tag: string;
  label: string;
  /** Falls back to the shared trend PALETTE by index when omitted — same
   *  automatic color assignment the trend uses, so multi-widget pages stay
   *  consistent without hand-picking every color. */
  color?: string;
  /** The colour of the bar while its value is under 0 (phase B6). Absent:
   *  `color`. */
  negative_color?: string;
  min?: number;
  max?: number;
}

export interface PieSlice {
  tag: string;
  label: string;
  /** Falls back to the shared trend PALETTE by index when omitted. */
  color?: string;
}

// ── Configurazione dell'assistente IA (GET /api/ai/config) ────────────────────
//
// Non porta **niente** della chiave, nemmeno mascherata: al pannello serve
// sapere *se* è configurata, non com'è fatta.
/** I quattro fornitori di traduzione automatica (F4/F5 del piano
 *  multilingua-chiusura) — stringhe `snake_case`, come le serializza
 *  `#[serde(rename_all = "snake_case")]` su `Fornitore` in `traduttore.rs`. */
export type FornitoreTraduzione = "my_memory" | "libre_translate" | "google" | "ia";

export interface ConfigTraduzione {
  fornitore: FornitoreTraduzione;
  url?: string;
  ha_chiave: boolean;
}

/** Uno degli scopi del menù IA (piano 2026-11-04-un-modello-per-ogni-scopo). */
export type ScopoIa = "assistente" | "simboli" | "traduzione" | "sfondi" | "fields";

/** La scelta salvata per uno scopo: tutto facoltativo, assente = default. */
export interface ScopoIaCfg {
  fornitore?: string;
  modello?: string;
  tetto_usd?: number;
  /** Solo sfondi con OpenAI: low | medium | high (FLUX has no quality). */
  qualita?: string;
}

/** Le regole IA del progetto (`project.ai`): che impianto è, e cosa sa ogni scopo. */
export interface RegoleIa {
  impianto?: string;
  regole?: Partial<Record<"generali" | ScopoIa, string>>;
}

/** A key of the user in the list: never the value. */
export interface MyAiKey {
  provider: string;
  /** The last four letters; null = a preferred model and no key. */
  last4: string | null;
  /** `false` after a restore without the master key: it has to be written again. */
  readable: boolean;
  /** The model preferred for this provider; null = the provider's default. */
  model?: string | null;
}

/** One month of AI spending of the installation (GET /api/ai/spending). */
export interface AiSpendingMonth {
  /** `YYYY-MM`. */
  month: string;
  usd: number;
  calls: number;
  rows: { purpose: string; provider: string; usd: number; calls: number }[];
}

/** The AI spending history: the months from the newest, the current one first
 *  even when nothing was spent in it. */
export interface AiSpending {
  current_month: string;
  months: AiSpendingMonth[];
  total: { usd: number; calls: number };
  /** How many months the installation keeps. */
  kept_months: number;
}

export interface AiConfig {
  fornitori: {
    id: string; nome: string; scopi: ScopoIa[]; chiave: boolean; modello_default: string;
    /** The model preferred in the account of whoever opens the menu (cloud). */
    modello_account?: string | null;
    /** Which key this project would use for the provider: its own, the user's, or none. */
    source?: "project" | "user" | null;
  }[];
  scopi: Record<ScopoIa, {
    salvato: ScopoIaCfg | null;
    /** C'è un modello pronto per questo scopo (con la sua chiave). */
    attivo: boolean;
    /** Cosa userà davvero, ricadute comprese. */
    effettivo: { fornitore: string | null; modello: string | null; tetto_usd: number | null };
    /** Simboli e traduzione senza scelta propria: sono l'assistente. */
    eredita: boolean;
  }>;
  /** Variabili d'ambiente impostate, che **scavalcano** questa configurazione. */
  da_ambiente: string[];
  tetto_usd_default: number;
  tetto_sfondi_default: number;
  /** In the cloud a local model is counted as an estimate, with its cap;
   *  elsewhere it is free and has none. */
  in_cloud?: boolean;
  /** The local model as saved, even half done (an address without a model);
   *  null = none. Its key only as «there is one». */
  local?: { url: string; model: string; sees_images: boolean; has_key: boolean } | null;
  /** The providers preferred in the account of whoever opens the menu (cloud):
   *  they count where the project chose none. */
  preferito_account?: { testo: string | null; immagini: string | null };
}

/** The account's preferred providers, by kind; null = none. */
export interface MyAiPreferences {
  text: string | null;
  images: string | null;
}

/** Dollars per million tokens. */
export interface AiRates {
  input: number;
  output: number;
  cache_read: number;
  cache_write: number;
}

/** A model of the AI price list: its rates, the dearer ones above sizes of
 *  the request (lowest first), and where the row comes from. */
export interface AiModelPrice extends AiRates {
  tiers?: (AiRates & { above_tokens: number })[];
  origin: "manual" | "models.dev" | "builtin";
}

/** `ai-prices.json`, already resolved (`ai/price_list.rs`). */
export interface AiPriceList {
  version: number;
  /** When models.dev was last downloaded; null = never. */
  at_ms: number | null;
  source: string;
  /** Why the last download failed: the prices stayed as they were. */
  last_error: string | null;
  /** Provider → model → prices. */
  models: Record<string, Record<string, AiModelPrice>>;
  images: {
    /** Quality → dollars per image. */
    openai: Record<string, number>;
    /** Model → dollars per megapixel. */
    bfl: Record<string, { first: number; next: number; input: number }>;
  };
}
