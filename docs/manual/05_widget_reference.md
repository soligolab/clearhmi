← [Indice](MAIN.md) | [← Editor](04_editor_guide.md) | [Successivo → Protocolli](06_protocols.md) →

---

# 05 — Riferimento Widget

> Ogni oggetto che si mette in una pagina, con le sue proprietà e come si comporta a runtime. Per chi disegna le
> pagine e cerca il nome di un campo. Dove sono nell'albero degli strumenti lo dice il
> [capitolo 04](04_editor_guide.md#i-gruppi); qui sono ordinati per famiglia.
>
> Misurato sul codice il 19-10-2026.

Elenco completo di tutti i widget disponibili nella palette dell'editor, con descrizione,
proprietà configurabili e comportamento in runtime.

Le proprietà **comuni a tutti gli oggetti** sono descritte in [04 — Guida all'Editor](04_editor_guide.md#binding-tag).

---

## FORME

### Rettangolo (`rect`)

Forma geometrica base con bordo e riempimento.

| Proprietà | Descrizione |
|-----------|-------------|
| `fill` | Colore riempimento |
| `stroke` | Colore bordo |
| `stroke_width` | Spessore bordo (px) |
| `tag` | Tag che controlla il colore di riempimento (valore numerico mappato) |

---

### Ellisse (`ellipse`)

Cerchio o ovale. Stesse proprietà del rettangolo.

---

### Linea (`line`)

Segmento con punto iniziale e finale separati.

| Proprietà | Descrizione |
|-----------|-------------|
| `stroke` | Colore |
| `stroke_width` | Spessore (px) |
| `x2, y2` | Coordinate punto finale |

---

### Polilinea (`polyline`)

Spezzata di quanti punti si vuole, aperta o chiusa. Si disegna **a clic**: dalla palette si entra in
modalità disegno, ogni clic aggiunge un punto, doppio clic o Invio finisce, Esc annulla. Sul canvas i punti
si trascinano; un clic su un segmento offre «Dividi qui» e «Aggiungi in coda»; Canc toglie il punto scelto
(mai sotto i due).

I percorsi sul canvas (polilinea, pipe e percorso di movimento) hanno anche questi comandi:

- il «+» al centro di un segmento aggiunge un punto in quel posto;
- un segmento si trascina: i suoi due punti si spostano insieme;
- il clic destro su un punto apre «Togli il punto». Su un tubo con più di due punti vale anche per
  un'estremità: il punto prima diventa l'estremità, e se il tubo era su una bocca si stacca. Su un tubo instradato,
  se il router rimetterebbe lo stesso angolo, se ne va anche l'angolo vicino: il tubo si raccorda davvero;
- Canc su un punto scelto lo toglie come «Togli il punto»; Canc su un segmento scelto unisce i suoi due punti in
  uno, a metà strada (su un tubo le estremità restano dove sono). Con un punto o un segmento scelto, Canc non
  cancella l'oggetto.

| Proprietà | Descrizione |
|-----------|-------------|
| `points` | I punti, in coordinate pagina (`[{x, y}, …]`, almeno due) |
| `closed` | Chiusa: l'ultimo punto torna al primo, e si può riempire |
| `fill` | Riempimento, solo da chiusa |
| `stroke`, `stroke_width`, `stroke_dasharray` | Tratto |

---

### Poligono (`polygon`)

Poligono regolare (3…24 lati) o stella, inscritto nel suo riquadro. La rotazione e lo specchio stanno nei
vertici, quindi valgono uguali sul web e sul pannello LVGL.

| Proprietà | Descrizione |
|-----------|-------------|
| `sides` | Numero di lati, 3…24 (default 6) |
| `star` | Stella: i vertici raddoppiano, alternati fra esterno e interno |
| `star_inner` | Raggio interno della stella, in % (default 50) |
| `fill`, `stroke`, `stroke_width`, `stroke_dasharray` | Come il rettangolo |
| `rotation`, `flip_h`, `flip_v` | Rotazione e specchio |

Su LVGL polilinea e poligono si disegnano come un SVG rasterizzato (resvg): stesse forme, bordi e tratteggi
del browser, anche quando sono concavi.

### Lo specchio sul pannello LVGL

`flip_h` e `flip_v` funzionano sul pannello per gli oggetti in cui lo specchio si vede: **simboli** (quelli
della libreria e quelli caricati nel progetto), **immagini**, **polilinee e poligoni**, il **gauge** — dove
l'arco si ribalta e il valore cresce dall'altra parte — e la **barra di avanzamento**, che si riempie dal lato
opposto. Su rettangoli, ellissi e led non cambia niente, perché specchiati sono identici a sé stessi.

**Non** si specchiano, e questa è una differenza voluta rispetto al browser: **testo, tabella, pulsanti,
selettore lingua e navigatore pagine**. Specchiare quei widget vorrebbe dire ribaltarne anche le scritte, e
un'etichetta allo specchio su un impianto non serve a nessuno; farlo costerebbe un secondo motore tipografico
nel pannello accanto a quello che già disegna tutti gli altri testi.

---

### Testo (`text`)

Etichetta statica o dinamica.

| Proprietà | Descrizione |
|-----------|-------------|
| `text` | Testo statico |
| `tag` | Tag il cui valore sovrascrive il testo |
| `format` | Formato col segnaposto `{value}` (`{value:.1f} bar`, `{value:hms}`…) — vedi [04](04_editor_guide.md#binding-tag) |
| `font_size` | Dimensione font (px) |
| `font_family` | Famiglia font, dall'elenco qui sotto |
| `font_weight` | Peso: `normal`, `bold`, 100-900 (grassetto da 600) |
| `font_style` | `normal`, `italic` |
| `text_anchor` | Allineamento: `start`, `middle`, `end` |
| `color` | Colore testo |

#### Chi ha fatto l'accesso (dal 22-11-2026)

In ogni testo — e nelle etichette, nelle unità e nei formati — si possono scrivere i dati di chi sta usando lo
schermo. Si inseriscono dal pulsante 👤 accanto al campo:

| Segnaposto | Diventa |
|---|---|
| `{{user.name}}` | il nome visualizzato (Configurazione → Utenti, o `displayName` del dominio LDAP), altrimenti il nome di accesso |
| `{{user.username}}` | il nome di accesso |
| `{{user.role}}` | il ruolo, nella lingua dei contenuti |
| `{{user.last_login}}` | l'accesso **precedente** su questo pannello, `GG-MM-AAAA HH:MM`; vuoto al primo |

Senza nessuno collegato diventano testo vuoto: «Benvenuto {{user.name}}» mostra «Benvenuto». Valgono uguali sul web e
sul pannello LVGL, anche in un progetto senza tabella delle lingue. Le funzioni Python ricevono lo stesso dato come
`user` (`user.name`, `user.username`, `user.role`), `None` se nessuno ha fatto l'accesso.

#### I font (dal 18-10-2026)

Sei famiglie, **uguali nel browser e sul pannello LVGL**, con grassetto vero:

| `font_family` | Nel menu | File | Grassetto |
|---|---|---|---|
| `sans` | Sans | DejaVu Sans | sì |
| `mono` | Mono (larghezza fissa) | DejaVu Sans Mono | sì |
| `serif` | Serif | DejaVu Serif | sì |
| `segmenti7` | Display a 7 segmenti | DSEG7 Classic | sì |
| `segmenti14` | Display a 14 segmenti | DSEG14 Classic | sì |
| `matrice` | Matrice di punti | DotGothic16 | no: resta normale in entrambi i motori |

- I caratteri che un font non ha (le accentate e µ nei display a segmenti) si disegnano in Sans.
- Vuoto (Predefinito) vuol dire il font dell'interfaccia nel browser e Sans sul pannello.
- I nomi scritti a mano nei progetti di prima (`monospace`, `Arial`, `Times New Roman`…) all'apertura diventano la
  famiglia corrispondente. Un nome che non corrisponde a niente resta, compare nel menu come «(solo browser)» e il
  validatore lo segnala: sul pannello esce in Sans.
- Le immagini di accensione restano in Sans: un SVG trasformato in immagine non carica font esterni.
- L'elenco è `tests/fixtures/font.json`; `scripts/check_font.sh` controlla che browser, pannello e licenze non si
  separino.

---

### Immagine (`image`)

Un'immagine del progetto (PNG, JPG, WebP, GIF, SVG), un'icona inclusa in ClearHMI, o un indirizzo esterno.

**Mettere un'immagine in pagina.** Strumenti ▸ Immagine apre la **libreria immagini** sulla scheda «Del progetto».
La prima casella è **«+ Carica immagine…»**: si scelgono uno o più file, o li si trascina sulla finestra. Per ogni
file una scheda mostra anteprima, nome e misura, con **«Ottimizza per il pannello»** già spuntato quando l'immagine è
grande: il lato lungo scende a 1920 px, le foto diventano JPEG, un PNG con trasparenza resta PNG, SVG e GIF non si
toccano. Serve al deploy, che porta tutto il progetto in un pacchetto da al più 8 MB, e ai pannelli piccoli, che
decodificano l'immagine a ogni visita della pagina. Se il nome c'è già: **sostituisci ovunque**, **tieni tutte e
due** (`foto-2.png`) o annulla. L'immagine caricata è già scelta: **«Inserisci»** (o doppio clic) la mette al centro
della vista **con le sue proporzioni**, lato lungo 240 px, adattata «contieni». Le icone incluse entrano 64×64.

**Scorciatoie.** Un file trascinato sul canvas apre la stessa scheda e mette l'immagine dove è caduto. Ctrl+V con
un'immagine negli appunti (una schermata, un'immagine copiata da un altro programma) fa lo stesso al centro della
vista; se negli appunti dell'editor ci sono oggetti copiati e non si è passati da un altro programma, Ctrl+V incolla
quelli, come sempre.

**Gestire le immagini del progetto.** Nella libreria, un'immagine scelta mostra dove si usa (pagina e oggetto,
cliccabili) e ha **Rinomina…** (le pagine che la usano seguono il nome nuovo; il progetto deve essere salvato),
**Sostituisci…** (un file dello stesso tipo prende il suo posto in ogni pagina) ed **Elimina** (dice prima quante
pagine la usano). Le immagini **non usate** sono segnate; in fondo il totale rispetto agli 8 MB del deploy e gli
eventuali **riferimenti a immagini mancanti**. La libreria si apre anche da Configurazione ▸ Risorse.

| Proprietà | Descrizione |
|-----------|-------------|
| `src` | L'immagine: nel pannello proprietà la miniatura con il nome e «Cambia…»; sotto, l'indirizzo, legabile a un tag |
| `image_fit` | Come riempie il riquadro: «contieni» (predefinito per le immagini nuove), «copri», «stira» |

L'oggetto Immagine non ha l'immagine di sfondo (finiva **dietro** all'immagine): chi l'aveva la vede in sola lettura,
con «Togli». Il colore di sfondo resta.

---

## CONTROLLI

### Pulsante (`button`)

Elemento interattivo che scrive sui tag, o fa un'azione, al click (`editor/src/types/index.ts`).

| Proprietà | Descrizione |
|-----------|-------------|
| `label` | Testo del pulsante |
| `tag` | Tag da scrivere |
| `button_mode` | Cosa scrive — vedi sotto. Predefinito `write` |
| `write_value` | Valore da scrivere (`true`, `false`, numero, stringa) |
| `release_value` | Valore scritto al rilascio, in modalità `momentary` (predefinito `false`) |
| `step`, `min`, `max` | Passo e limiti di `increment`/`decrement` |
| `assegnazioni` | Elenco di coppie tag → valore: se non è vuoto, il clic le scrive tutte, in ordine, **al posto di** `button_mode` e `write_value` |
| `on_press_fn`, `on_release_fn` | Funzione Python da chiamare alla pressione e al rilascio |
| `button_action` | Azione built-in, al posto della scrittura — vedi sotto |
| `require_confirm`, `confirm_message` | Una conferma prima di scrivere (una sola per tutte le assegnazioni) |
| `critical`, `require_reason` | Comando critico: chiede di nuovo la password e, se richiesto, un motivo che finisce nell'audit |
| `min_role`, `min_role_effect` | Ruolo minimo per usarlo; sotto, il pulsante si disabilita (`disable`, predefinito) o sparisce (`hide`) |
| `corner_radius` | Raggio degli angoli, in px (dalla 2.28.0). Assente: 6 px sul web, il raggio del tema sul pannello LVGL |
| `stroke`, `stroke_width` | Colore e spessore del bordo (dalla 2.28.0). `stroke_width: 0` toglie il bordo. Assenti tutti e due: il disegno di prima, cioè sul web un bordo blu di 1 px e sul pannello LVGL nessun bordo |

**`button_mode`**:

| Valore | Cosa scrive |
|---|---|
| `write` | `write_value` |
| `momentary` | `write_value` alla pressione, `release_value` al rilascio |
| `toggle` | il contrario del valore attuale |
| `set` / `reset` | `true` / `false` |
| `increment` / `decrement` | il valore attuale ± `step`, entro `min` e `max` |

**Azioni built-in** (`button_action`):
- `login` — apre il form di autenticazione sovrapposto al sinottico
- `logout` — disconnette l'utente
- `navigate` — apre un URL: in una scheda nuova (predefinito, il sinottico resta aperto sotto) o al suo posto
- `open_faceplate` — apre un faceplate come finestra, con i suoi parametri
- `open_popup` — apre una pagina-finestra con i suoi parametri; `close_popup` la chiude

Modalità, assegnazioni e conferma valgono uguali sul pannello LVGL.

---

### NavButton (`navbutton`)

Pulsante di navigazione tra pagine del sinottico.

| Proprietà | Descrizione |
|-----------|-------------|
| `label` | Testo del pulsante |
| `target_page` | ID della pagina di destinazione |

---

### Navigatore di pagine (`page_navigator`)

Un bottone per pagina, **generato dall'albero delle pagine**: aggiungendo una pagina il bottone compare da solo, senza rieditare le altre.
Quello della pagina corrente è evidenziato. Si mette su uno dei quattro lati della pagina (barra in alto/in basso, colonna a destra/sinistra).
Disponibile su web e LVGL, con le stesse voci e gli stessi pixel.

| Proprietà | Descrizione |
|-----------|-------------|
| `nav_orientation` | `horizontal` (predefinito) o `vertical` |
| `nav_source` | Da dove vengono le voci: `drill` (**predefinito** dal 13-12-2026, anche quando il campo manca: una riga che scende nell'albero, vedi sotto), `all` (tutte, nell'ordine dell'albero), `roots` (primo livello), `children_of` (figli di `nav_node`), `children_of_current` (figli della pagina in cui ci si trova; se è una foglia, le sue sorelle), `levels` (livelli: la prima riga ha le pagine principali, la riga sotto le sottopagine della pagina accesa sopra; vedi `nav_lines`) |
| `nav_back_label` | Con `drill`, il testo di «indietro» (accetta `{{token}}`). Vuoto: «‹ Indietro» nella lingua dei contenuti |
| `nav_lines` | Righe di bottoni, da 1 a 4 (colonne col navigatore verticale). Con `drill` non vale: la riga è una. Con le altre sorgenti le voci riempiono una riga e poi la successiva, coi bottoni in colonna; con `levels` ogni riga è un livello e divide lo spazio fra le sue voci, e una riga senza sottopagine resta vuota |
| `nav_node` | Id della pagina di cui mostrare i figli (con `children_of`) |
| `nav_breadcrumb` | Con `children_of*`, mostra prima il percorso dalla radice al genitore delle voci |
| `nav_fill` | `true` (predefinito): i bottoni si dividono lo spazio e si restringono; `false`: misura fissa `nav_btn_size` |
| `nav_btn_size`, `nav_align`, `nav_gap` | Misura fissa, allineamento del blocco (`start`/`center`/`end`), spazio fra i bottoni |
| `nav_active_fill`, `nav_active_color` | Sfondo e testo della pagina corrente (`fill`, `color`, `stroke` valgono per gli altri) |
| `nav_items` | Eccezioni per pagina: `{ page_id, label?, order?, hidden? }` — etichetta (accetta `{{token}}`), posizione fra le voci visibili, esclusione da **questo** navigatore |
| `nav_links` | **Pulsanti in più**, che non vengono dall'albero: `{ page_id, label?, order? }` — aprono la pagina scelta. Etichetta vuota = nome della pagina; posizione fra le voci visibili, vuota = in fondo |

**La riga singola (`drill`)** mostra un livello dell'albero alla volta, sempre a partire dalla pagina in cui ci si
trova, senza stato:
1. Su una pagina con sottopagine la riga mostra le sottopagine, nessuna accesa.
2. Su una pagina senza sottopagine la riga mostra le sue sorelle, lei accesa.
3. Fuori dal primo livello, il primo bottone è **«‹ Indietro»**: apre la pagina di sopra. Su un gruppo di primo livello
   apre la pagina iniziale, se è una pagina di primo livello senza sottopagine; altrimenti la prima pagina così.
4. I pulsanti in più (`nav_links`) e le eccezioni (`nav_items`) valgono su ogni livello. Il percorso (`nav_breadcrumb`)
   non vale.

Fino al 13-12-2026 un navigatore senza `nav_source` mostrava tutte le pagine: chi lo vuole così scrive `nav_source: all`.
Su web e su LVGL un tocco su un bottone acceso perché contiene la pagina corrente apre la sua pagina; il bottone della
pagina corrente non fa niente.

Con `children_of_current` si costruisce un menù a livelli: le pagine di un ramo compaiono solo quando si è nel ramo. Una pagina nascosta a un
navigatore resta raggiungibile da un altro. Il nome mostrato è quello della pagina (anche `{{token}}`) salvo etichetta propria.

**Entrare in un sotto-menù e uscirne** (pannello proprietà → «Pulsanti in più»). Esempio: le pagine «Idrico - …» sono figlie di
«Sistema», e la barra della cornice mostra le pagine di primo livello.
- Nella barra della cornice, un pulsante in più verso «Idrico - Sinottico» con etichetta «Idro»: è l'**ingresso**, e si sceglie da
  quale pagina del sotto-menù si parte. Resta acceso su **tutte** le pagine del sotto-menù, perché un pulsante in più si accende
  sulla sua pagina e sulle pagine sorelle (stesso genitore).
- Nelle pagine Idrico, un navigatore verticale «Figli di una pagina» → Sistema, con un pulsante in più verso «Sistema» ed etichetta
  «← Sistema»: è l'**uscita**. Verso una pagina di primo livello il pulsante si accende solo su quella pagina.

> **Quando la barra del viewer non c'è.** In due casi sul pannello resta **solo la pagina**, e
> l'unico modo di cambiarla è ciò che hai messo tu *dentro* la pagina: un `page_navigator`, dei
> `navbutton`, o la rotazione automatica.
>
> - **Viewer a schermo pieno** (`hide_viewer_chrome`): il viewer nasconde la propria barra e la
>   fascia allarmi. È una scelta, e si disfa togliendo la spunta.
> - **Progetto per LVGL** (`target` = LVGL): non è una scelta, è il motore. Il viewer LVGL disegna
>   la pagina e basta, a schermo pieno o no, e non esiste una barra indirizzi da cui rimediare.
>
> Una pagina senza nessuna delle tre vie d'uscita, in uno di questi due casi, è una pagina da cui
> non si esce più — e il validatore lo dice, ma solo dopo il salvataggio. Il posto naturale per il
> navigatore è uno dei quattro bordi; tieni libera la sua fascia, perché un banner allarmi che ci
> finisce sopra copre i bottoni proprio quando servono.

---

### Checkbox (`checkbox`)

Toggle binario che scrive un valore al tag.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag da scrivere |
| `checked_value` | Valore scritto quando selezionato (default `true`) |
| `unchecked_value` | Valore scritto quando deselezionato (default `false`) |
| `label` | Etichetta a fianco |

---

### Radio (`radio`)

Selezione singola tra opzioni predefinite.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag da scrivere |
| `options` | Lista `{label, value}` delle opzioni |

---

### Slider (`slider`)

Cursore per impostare un valore numerico trascinandolo. Lo stesso tag è letto e scritto.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag da leggere e scrivere |
| `min`, `max` | Estremi; se mancano, `range_lo` e `range_hi` del tag. `min` deve stare sotto `max` |
| `step` | Passo (predefinito 1, maggiore di zero). Con un passo frazionario, o un `min` frazionario, si scrive un numero con la virgola; altrimenti un intero |
| `orientation` | `horizontal` (predefinito) o `vertical`, col minimo in basso |
| `label` | Etichetta sopra la traccia |
| `font_size`, `label_font_size` | Corpo del valore (12) e dell'etichetta (11) |
| `show_value` | Il valore sotto la traccia, centrato; mostrato salvo `false` |
| `unit`, `decimals` | Unità e decimali del valore; se mancano, quelli del tag. Decimali predefiniti: 2 con un passo sotto l'unità, altrimenti 0 |
| `fill` | Colore della parte piena e del cursore |
| `slider_track_color` | Colore della parte vuota della traccia. Se manca, il colore di `fill` al 20 %, che lascia vedere lo sfondo |
| `slider_track_thickness` | Spessore della traccia in px (predefinito 16). Il cursore tondo sborda di 5 px per lato |
| `slider_value_position` | Dove sta il valore: `sotto` (predefinito), `sopra`, `dentro` la traccia (con una traccia spessa), `cursore` (un fumetto che segue il cursore mentre lo si trascina) |
| `read_only` | Il cursore mostra il valore ma non si muove. Uno slider **senza tag** si comporta allo stesso modo, sul web e sul pannello: non ha niente da comandare |
| `write_on_release` | Scrive solo quando si lascia il cursore (predefinito). `false` scrive durante il trascinamento |
| `write_deadband` | Non scrive se il valore è cambiato meno di così dall'ultima scrittura (0 o più) |
| `slider_style` | `classico` (predefinito), `pillola` (traccia spessa, cursore bianco dentro), `piastra` (la traccia è tutto il riquadro, senza cursore, con icona, etichetta e valore dentro: per la domotica) o `isa` (ISA-101: grigi, traccia sottile, cursore rettangolare, nessun colore acceso) |
| `slider_icon` | Con `piastra`: `lampadina`, `tapparella`, `termometro`, `ventola`, `presa`, `volume`, `goccia` o `sole` |
| `slider_track_opacity` | Opacità della parte vuota della traccia, 0–100 |
| `slider_tick_major`, `slider_tick_minor` | Una tacca marcata e una di divisione ogni tanto, nelle unità del valore: «marcata ogni 10, divisione ogni 2». Stanno sui multipli: 15..30 con la marcata ogni 5 dà 15, 20, 25, 30 |
| `slider_tick_labels` | I numeri sotto le tacche marcate (predefinito: sì, se ci sono) |
| `slider_snap_ticks` | Il cursore si aggancia alla divisione, o alla marcata se c'è solo quella |
| `slider_bands` | Le bande dei limiti sotto la traccia: `mai` (predefinito), `sempre`, `in_allarme` (solo quando il valore è fuori). I limiti sono `warn_low`, `warn_high`, `alarm_low`, `alarm_high`, o quelli del tag; rosso per gli allarmi, giallo per gli avvisi |
| `slider_origin` | Slider bipolare: il riempimento parte da qui invece che dal minimo, con una linea sull'origine (−50..50 con origine 0) |
| `slider_pv_tag`, `slider_pv_color` | Il valore misurato (PV): un triangolino sulla traccia e il valore accanto, «21.5 °C · PV 20.8 °C». Il colore, se manca, è quello del testo della pagina |
| `slider_rest_value` | Il ritorno a molla: mentre si tiene il cursore scrive al massimo cinque volte al secondo, al rilascio torna a questo valore in 150 ms e lo scrive. Il pannello lo propone all'origine, o al minimo. Non si usa con `require_confirm` o `critical`: il validatore lo segnala come errore |
| `bg_color`, `bg_image` | Sfondo dietro tutto il riquadro, come per gli altri oggetti. `bg_image_opacity` (0–100, per tutti gli oggetti) la mette in trasparenza |
| `require_confirm`, `critical` | Chiede conferma prima di scrivere, come i bottoni. Con `write_on_release: false` la chiede a ogni passo: si usano insieme alla scrittura al rilascio |

Dopo una scrittura il cursore resta dove l'ha lasciato l'operatore, col bordo tratteggiato, finché il tag non riporta quel valore (al massimo 3 secondi). Un valore non numerico si mostra come «—».

Si muove col dito, col mouse e con la tastiera: le frecce di un passo, Pag↑ e Pag↓ di un decimo dell'intervallo, Inizio e Fine agli estremi. L'area di tocco è tutto il riquadro, mai meno di 44 px di spessore.

Sul pannello LVGL il disegno è lo stesso, con gli stessi numeri: traccia, cursore, posizione del valore. `critical` chiede conferma ma non la password, come per i bottoni.

---

### Setpoint (`setpoint`)

Campo numerico con incremento e decremento: l'operatore **imposta** un valore invece di leggerlo. Scrive sul tag a ogni conferma.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag scritto (e riletto, per mostrare il valore corrente) |
| `label` | Etichetta sopra il campo |
| `min` / `max` | Estremi ammessi: il tastierino rifiuta un valore fuori, e lo dice |
| `step` | Passo dei pulsanti + e − |
| `confirm_fill` | Colore del ✓, nella riga e nel tastierino (predefinito `#DD5D21`) |

Si scrive col **tastierino**: lo apre il tocco sul campo o sul ⌨, ed è una scheda al centro dello schermo con l'etichetta, il
numero con l'unità, «min · max» e i tasti; il suo ✓ scrive subito. Sul web il campo si può anche digitare, e allora il ✓
accanto scrive quello che c'è nel campo. Se il setpoint chiede conferma (`require_confirm`) o è un comando critico
(`critical`), la scrittura passa da lì, sul web e sul pannello.

```yaml
id: o_setpoint
type: setpoint
x: 960.0
y: 254.0
width: 290.0
height: 48.0
label: Consegna
tag: demo.cmd.setpoint
min: 0.0
max: 200.0
step: 5.0
```

---
### Pulsante lingua (`lang_button`)

Cambia la lingua dell'interfaccia con un clic. Serve su un pannello, dove l'operatore non ha un menu di sistema a cui rivolgersi.

| Proprietà | Descrizione |
|-----------|-------------|
| `target_lang` | Codice della lingua da attivare (`it`, `en`, …) |
| `label` | Testo del pulsante |

```yaml
id: o_langbtn_it
type: lang_button
x: 960.0
y: 202.0
width: 90.0
height: 36.0
label: IT
target_lang: it
```

---
### Selettore lingua (`lang_selector`)

Come il pulsante lingua ma a tendina, con tutte le lingue dichiarate nel progetto. Non ha proprietà proprie: l'elenco lo prende dalla tabella lingue.

| Proprietà | Descrizione |
|-----------|-------------|
| `—` | Nessuna proprietà specifica |

---

## DISPLAY

### Gauge (`gauge`)

Strumento analogico ad arco: un arco di fondo, l'arco del valore e una lancetta. L'arco è di 270° (da −135° a 135°,
con l'apertura in basso); gli angoli si cambiano. Il browser e il pannello LVGL disegnano il gauge con la stessa
disposizione: stessa geometria, stessi decimali, stessi colori.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag da visualizzare |
| `min, max` | Range (default 0..100) |
| `decimals` | Decimali del valore (default 1) |
| `unit` | Unità di misura, sotto il valore |
| `label` | Etichetta, in alto |
| `show_value` | Mostra il valore e l'unità (default vero) |
| `warn_low/high` | Soglie warning: tacca gialla sull'arco, arco giallo oltre la soglia |
| `alarm_low/high` | Soglie allarme: tacca rossa sull'arco, arco rosso oltre la soglia |
| `fill` | Colore dell'arco del valore (default `#22c55e`) |
| `stroke` | Colore della lancetta e del perno |
| `color` | Colore del valore; anche unità, etichetta e numeri della scala, se scritto |
| `bg_color` | Sfondo del riquadro, con gli angoli di 4 px |
| `gauge_style` | Lo stile: `classic` (assente), `arc`, `ring`, `instrument` o `isa`. Vedi sotto |
| `gauge_start_angle`, `gauge_end_angle` | Inizio e fine dell'arco in gradi da nord, in senso orario (dallo stile; il classico −135, 135) |
| `gauge_ticks` | Circa quante tacche numerate: i valori sono tondi (0, 50, 100…), e la scala finisce su un numero se un conteggio vicino lo permette (0–120 con 6 dà 0, 20 … 120). 0 o 1: solo minimo e massimo alle estremità (dallo stile: il classico 0, lo strumento 6) |
| `gauge_zones` | Fasce colorate sull'arco (`from`, `to`, `color`) |
| `gauge_sp_tag`, `gauge_sp_color` | Tag del setpoint, disegnato come un segmento corto attraverso l'arco |
| `font_size`, `unit_font_size`, `label_font_size` | Corpi del valore (20), dell'unità (11) e dell'etichetta (11); i numeri della scala seguono l'etichetta |
| `transition_duration_ms` | La lancetta e l'arco scorrono fino al valore nuovo in questo tempo, sui due motori |

**Lo stile** (`gauge_style`) dà il valore di ogni parametro di disegno che il file non scrive:

| Stile | Aspetto |
|-------|---------|
| `classic` (assente) | L'arco di 270° con la lancetta, il valore sotto il centro, l'etichetta in alto |
| `arc` | Un arco spesso aperto in basso (da −120° a 120°), senza lancetta; il valore grande al centro, l'etichetta nell'apertura in basso |
| `ring` | Un anello di 360° con gli estremi piatti, senza lancetta, senza minimo e massimo; il valore al centro, l'etichetta sotto l'anello |
| `instrument` | Un manometro: il quadrante con la ghiera, le bande delle soglie nella scala, le tacche e i numeri all'interno, la lancetta affusolata; l'etichetta e l'unità sopra il perno, il valore in una finestrella sotto |
| `isa` | ISA-101 (High Performance HMI): un fondo scala grigio sottile, la banda grigia del campo normale, tacche grigie alle soglie, un puntatore a triangolo fuori dal fondo scala; il valore al centro, l'etichetta in basso. Il colore arriva solo in avviso e in allarme |

Negli stili `arc` e `ring`:
- le tacche delle soglie e il setpoint (un piccolo triangolo) stanno fuori dall'arco;
- in avviso e in allarme un triangolo con «!», del colore della soglia, sta sopra il valore: il significato non è solo
  nel colore (ISA-101);
- il valore e l'unità diventano più piccoli finché il valore più largo della scala sta nel cerchio, mai sotto i 6 px;
- il fondo scala, le tacche, l'unità e l'etichetta seguono lo sfondo della pagina: scuri su una pagina chiara, chiari su
  una pagina scura.

Nello stile `instrument`:
- non c'è il fondo scala né l'arco del valore: la scala è fatta dalle tacche e dalle bande delle soglie. La banda gialla
  va dalla soglia di avviso a quella di allarme (o alla fine della scala), la rossa dalla soglia di allarme alla fine;
  lo stesso in basso con `warn_low` e `alarm_low`. Le soglie non hanno le tacche;
- senza `gauge_minor_ticks`, una tacca minore fra due numeri quando il passo è 2·10ⁿ (20, 200…), quattro negli altri
  casi;
- il bordo della finestrella prende il colore della soglia in avviso e in allarme, con il triangolo «!» dentro, a
  sinistra del valore. Il posto del triangolo c'è sempre: il valore non si sposta quando arriva l'avviso;
- la finestrella sta sotto il perno, stretta quanto chiedono i numeri di fondo scala accanto, oppure sotto quei numeri,
  larga 0,8 del quadrante: vince il posto dove il valore è più grande. Il valore diventa più piccolo finché il valore
  più largo della scala ci sta, mai sotto i 6 px;
- l'etichetta diventa più piccola finché non tocca i numeri della scala, mai sotto i 6 px; poi si accorcia con «…»;
- con `gauge_value_position: center` il valore va al centro come nell'arco, senza finestrella;
- il quadrante, la ghiera, la finestrella, le tacche e i testi seguono lo sfondo della pagina.

Nello stile `isa`:
- nello stato normale non c'è nessun colore saturo: il fondo scala, la banda, le tacche delle soglie e il puntatore sono
  grigi. Il puntatore ha il colore della lancetta (`stroke`);
- la banda del campo normale sta appena dentro il fondo scala, larga 7 px, fra le soglie più vicine: da `warn_low` (o
  `alarm_low`, o il minimo) a `warn_high` (o `alarm_high`, o il massimo). Senza soglie non c'è la banda;
- le tacche delle soglie sono grigie, del colore del fondo scala, e attraversano la banda e il fondo scala;
- in avviso il puntatore diventa giallo e il valore ha un riquadro con il bordo giallo; in allarme il puntatore è rosso
  e il riquadro è pieno rosso, con il valore bianco. Il triangolo «!» sta sopra il riquadro. Il posto del riquadro c'è
  sempre: il valore non si sposta quando arriva l'avviso;
- il segno di fuori scala prende il colore del puntatore;
- il setpoint resta un segmento attraverso il fondo scala, del suo colore (`gauge_sp_color`).

Cambiare stile nel pannello toglie dal file i parametri uguali al valore dello stile di prima: per esempio gli angoli
−135 e 135, che l'IDE scriveva in ogni gauge fino alla 2.28.0-dev.48.

**I parametri di disegno.** Un campo assente prende il valore dello stile, e il pannello delle proprietà lo mostra in
grigio. Scegliere il valore dello stile scrive «assente». Le parti che lo stile non usa (la lancetta e il quadrante
dell'arco e dell'anello) stanno dietro un pulsante «+». I valori fra parentesi sono quelli del classico; R è il raggio.

| Parametro | Arco | Anello | Strumento | ISA |
|-----------|------|--------|-----------|-----|
| Angoli | −120, 120 | 0, 360 | −135, 135 | −135, 135 |
| `gauge_track_thickness` | 0,24·R | 0,2·R | 0,083·R (le bande) | 2 |
| `gauge_track_cap` | `round` | `flat` | `flat` | `flat` |
| `gauge_track_color` | `#1e293b` (pagina scura), `#cbd5e1` (pagina chiara) | come l'arco | nessuno | `#64748b` (pagina scura), `#9ca3af` (pagina chiara) |
| `gauge_needle_shape`, `gauge_hub_size` | `none`, 0 | `none`, 0 | `tapered`, 0,095·R | `triangle`, 0 |
| `gauge_needle_width`, `gauge_needle_length` | — | — | 0,06·R, 102 | 2,5 (un puntatore di 10 px), — |
| `gauge_minor_ticks` | 0 | 0 | 1 o 4, secondo il passo | 0 |
| `gauge_tick_length`, `gauge_tick_width` | 8, 1 | 8, 1 | 0,19·R, 1,5 | 8, 1 |
| `gauge_tick_color` | `#94a3b8` (pagina scura), `#475569` (pagina chiara) | come l'arco | come l'arco | come l'arco |
| `gauge_tick_labels` | vero | falso | vero | vero |
| `gauge_ticks` | 0 | 0 | 6 | 0 |
| `gauge_dial_color` | nessuno | nessuno | `#1e293b` (pagina scura), `#ffffff` (pagina chiara) | nessuno |
| `gauge_bezel_color`, `gauge_bezel_width` | nessuno, 0 | nessuno, 0 | `#64748b` (pagina scura), `#94a3b8` (pagina chiara), 2 | nessuno, 0 |
| `gauge_value_position`, `gauge_label_position` | `center`, `bottom` | `center`, `bottom` | `below`, `top` | `center`, `bottom` |

Nello strumento il raggio del quadrante è circa 0,44 del lato più corto, centrato a 0,52 dell'altezza; il perno ha il
colore della ghiera, senza foro. Il colore dell'arco (`fill`) non serve, e il pannello non lo mostra.

Nello stile ISA il raggio della scala è `min(0,38·w, 0,42·h)`, centrato a 0,56 dell'altezza. Il colore della banda
del campo normale (`#334155` su una pagina scura, `#d1d5db` su una chiara) non è un campo. Neanche l'ISA ha l'arco del
valore, e il pannello non mostra `fill`.

| Parte | Proprietà | Descrizione |
|-------|-----------|-------------|
| Arco | `gauge_track_thickness` | Spessore del fondo scala e dell'arco del valore, px (10). Tacche, soglie e setpoint lo seguono |
| Arco | `gauge_track_cap` | Estremi dell'arco: `round` o `flat` (`round`) |
| Arco | `gauge_track_color` | Colore del fondo scala (`#334155`) |
| Arco | `gauge_zone_opacity` | Opacità delle zone, 0–100 (55) |
| Lancetta | `gauge_needle_shape` | `line`, `tapered` (affusolata, con la coda), `triangle` (un puntatore fuori dall'arco, lungo `max(8, 4·gauge_needle_width)` px: i numeri della scala stanno fuori dal puntatore) o `none` (`line`) |
| Lancetta | `gauge_needle_width` | Spessore della lancetta, px (2) |
| Lancetta | `gauge_needle_length` | Lunghezza della lancetta, in % del raggio (82) |
| Lancetta | `gauge_hub_size` | Raggio del perno, px; 0: niente perno (6) |
| Tacche e numeri | `gauge_minor_ticks` | Tacche minori fra due tacche numerate (0) |
| Tacche e numeri | `gauge_tick_length` | Lunghezza delle tacche, px; le minori sono lunghe la metà (8) |
| Tacche e numeri | `gauge_tick_width` | Spessore delle tacche, px (1) |
| Tacche e numeri | `gauge_tick_color` | Colore delle tacche (`#64748b`) |
| Tacche e numeri | `gauge_tick_labels` | I numeri delle tacche, e il minimo e il massimo (vero) |
| Quadrante | `gauge_dial_color` | Colore di un disco sotto la scala (nessuno) |
| Quadrante | `gauge_bezel_color`, `gauge_bezel_width` | Colore e spessore, px, dell'anello attorno al disco (nessuno, 0) |
| Testo | `gauge_value_position` | `below` (sotto il centro) o `center` (`below`) |
| Testo | `gauge_label_position` | `top` o `bottom` (`top`) |

**Le misure piccole.** Il disegno si adatta da solo. Sotto i 120 px di lato non ci sono le tacche minori né i numeri
delle tacche; il minimo e il massimo, senza tacche, restano. Un numero che tocca un altro numero non si disegna.

**Il valore che manca.** Un tag mai ricevuto, un valore che non è un numero o un gauge senza tag mostrano «?» al
posto del valore, senza arco del valore e senza lancetta. Un valore con qualità Bad resta disegnato: lo grigia
l'effetto generico (`bad_value_style`).

**Il fuori scala.** Sopra `max` l'arco è pieno, sotto `min` è vuoto. Il valore mostra il numero vero, e un piccolo
triangolo pieno, del colore dell'arco, sta dopo l'estremità superata.

**Gli specchi.** `flip_h` e `flip_v` specchiano l'arco: il valore cresce dall'altra parte. I testi restano diritti.

---

### LED (`led`)

Spia di stato binaria (accesa/spenta).

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag che controlla lo stato |
| `on_value` | Valore del tag che indica "acceso" (default `true`) |
| `on_color` | Colore stato acceso (default verde) |
| `off_color` | Colore stato spento (default grigio) |

---

### Progress Bar (`progress_bar`)

Barra di avanzamento proporzionale.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag da visualizzare |
| `min, max` | Range completo |
| `fill` | Colore barra |
| `orientation` | `horizontal` o `vertical` |
| `show_value` | Mostra percentuale |
| `warn_high, alarm_high` | Soglie colore |

---

### Tabella (`table`)

Griglia di valori multi-tag.

| Proprietà | Descrizione |
|-----------|-------------|
| `table_rows` | Array `{label, tag, format}` — una riga per tag |

Ogni riga mostra l'etichetta nella colonna sinistra e il valore live nella destra.

---

### Trend (`trend`)

Grafico storico multi-traccia. Stesso disegno sul web e sul pannello LVGL (dal 30-09-2026).

| Proprietà | Descrizione |
|-----------|-------------|
| `trend_tags[]` | Tracce: `tag`, `label` (nome in legenda), `color`, `width`, `dash` (`solid`/`dashed`/`dotted`), `fill` + `fill_opacity`, `smooth`, `own_scale` (asse Y proprio a sinistra), `hidden` (spenta alla partenza) |
| `window_s` | Finestra temporale in secondi; oltre 15 minuti i dati arrivano aggregati, con la banda min/max |
| `y_min, y_max` | Range Y fisso (autofit se assenti o entrambi 0) |
| `trend_log_scale` | Scala Y logaritmica (solo scala condivisa, valori > 0) |
| `unit` | Unità sulla tacca più alta dell'asse Y condiviso: campo «Unità dell'asse» nel gruppo «Scala» (dal 13-12-2026) |
| `trend_show_thresholds` | Linee di `warn_low/high` (ambra) e `alarm_low/high` (rosso) |
| `trend_show_alarm_markers` | Marcatori degli allarmi scattati nella finestra |
| `trend_dt_*` | Formato di data e ora dell'asse dei tempi |
| `bg_color`, `bg_image`, `axis_color`, `grid_color` | Aspetto (su LVGL `bg_image` solo SVG) |
| `grid_style`, `grid_line_width`, `grid_major_every` | La griglia, come nel grafico a barre (dal 12-12-2026): `lines` (default), `dashed`, `dots` o `none`; lo spessore in px (default 1); una linea marcata ogni N (default 1), con N−1 linee sottili fra due numeri, nel colore della griglia al 50 % |
| `zero_line` | La linea dello zero, quando la scala comprende lo zero. Sul trend è spenta se il campo manca |
| `pan_step_s` | Passo di ◀/▶ (default un quarto della finestra) |
| `trend_button_pct` | Lato dei pulsanti (↶ ⟲ ⬇ CSV ⤢ ◀ ▶) in % del lato minore del trend, fra 28 e 48 px (default 10). È anche il margine del dito intorno alla linea dei valori |
| `trend_max_markers` | Marker di misura al massimo nella vista espansa, da 2 a 6 (default 2). Oltre il massimo sparisce il più vecchio |
| `opcua_backfill` | Backfill dallo storico OPC-UA al primo caricamento |

Uso: toccare/cliccare una voce della legenda la nasconde o la mostra; ◀/▶ spostano la finestra nel
passato.

**La finestra dei valori** (web e pannello, dall'11-12-2026) si comanda così:
- un tocco o un clic la ferma in quell'istante e la lascia aperta, con una linea piena. Scorre coi dati;
- un tocco lontano dalla sua linea la sposta lì; un tocco sulla linea la chiude. Col dito «sulla linea» vuol dire
  entro il lato dei pulsanti (`trend_button_pct`, almeno 28 px); col mouse entro 10 px;
- trascinare il dito legge i valori, con una linea tratteggiata; al rilascio la finestra resta dove si alza il dito;
- per lo zoom si tiene il dito fermo mezzo secondo e poi si trascina: la finestra fissa resta. Lo zoom è solo nel
  tempo finché il riquadro è più basso di un quarto del grafico; più alto, prende anche i valori. Col mouse basta
  trascinare, e il riquadro prende i valori oltre gli 8 px;
- dentro uno zoom trascinare sposta il grafico nel tempo, mai oltre l'adesso; col mouse **Shift+trascina** fa un altro
  zoom. **↶** torna allo zoom prima, **⟲** torna alla diretta e toglie anche lo spostamento di ◀/▶ (dall'11-12-2026);
- col mouse il passaggio legge i valori solo quando non c'è una finestra fissa;
- i valori della finestra hanno i decimali e l'unità del tag di ogni traccia («Livello: 21.40 m»); un trend con una
  traccia sola scrive così anche il valore attuale in alto a destra (dal 12-12-2026). Senza decimali nel tag restano
  due decimali, come prima.

**L'asse dei valori e la griglia** (dal 12-12-2026, fase G1): i numeri dell'asse condiviso sono tondi, circa cinque
(per esempio 0, 25, 50, 75, 100). Una scala dai valori si allarga al multiplo del passo; una scala fissa (`y_min`,
`y_max`) o uno zoom dei valori tengono i loro estremi, e un estremo non tondo resta senza numero. Le linee orizzontali
stanno sui numeri; quelle verticali sulle 4 divisioni del tempo. Una traccia con `own_scale` ha i suoi numeri tondi
nella sua colonna. La scala logaritmica tiene le 4 divisioni di prima.

Solo web: scarico CSV, vista espansa coi **marker di misura** (dal 12-12-2026; sul pannello arrivano con la fase T5 del
piano). Nella vista espansa un tocco mette un marker (M1, M2, …) e un tocco su un marker lo toglie. Sotto il grafico,
«da» e «a» scelgono la coppia (di default gli ultimi due marker) e una tabella dà le misure di ogni traccia visibile.
Il dettaglio è nel [capitolo dello storico](08_historian.md#marker-di-misura).

---

### Valore

Non è un tipo a parte: un valore si mostra con un [Testo](#testo-text) con `tag` e `format`, o con un
[Riquadro KPI](#riquadro-kpi-kpi_tile) quando deve spiccare.

---

### Text List (`text_list`)

Mappa valori numerici a etichette testuali (lookup table).
Utile per stati macchina: `0 → "Fermo"`, `1 → "Avvio"`, `2 → "In marcia"`.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag da leggere |
| `text_list_entries` | Array `{value, label, color?}` |
| `text_list_default` | Testo mostrato se il valore non è nella lista |
| `text_list_default_color` | Colore testo di default |

**Esempio entries**:
```yaml
- value: 0
  label: "Fermo"
  color: "#94a3b8"
- value: 1
  label: "Avvio"
  color: "#fbbf24"
- value: 2
  label: "In marcia"
  color: "#22c55e"
- value: 99
  label: "Errore"
  color: "#ef4444"
```

---

### Bar Chart (`bar_chart`)

Istogramma multi-serie con tacche, soglie e legenda. Lo disegnano l'IDE, il viewer web e il pannello LVGL.

![Bar chart widget](screenshots/09_widget_bar_chart.png)

| Proprietà | Descrizione |
|-----------|-------------|
| `bar_series` | Array `{tag, label, color, negative_color?, min?, max?}`: una barra (o un segmento) per serie. `negative_color` colora la barra quando il valore è sotto lo zero (assente = `color`) |
| `bar_mode` | `grouped` (default, barre affiancate) o `stacked` (una barra sola fatta dei segmenti) |
| `bar_orientation` | `vertical` (default) o `horizontal` |
| `bar_scale` | `per_series` (default: ogni serie ha la sua scala) o `shared` (una scala tonda per tutte le barre) |
| `min`, `max` | Scala dell'oggetto: vale con `bar_scale: shared` e con `bar_mode: stacked`. Un valore scritto resta esatto |
| `bar_show_values` | Mostra il valore di ogni barra (default acceso) |
| `bar_show_labels` | Mostra il nome di ogni barra (default acceso) |
| `bar_label_angle` | Angolo dei nomi sotto le colonne: 0 (default), 45 o 90 gradi, in senso antiorario. Solo con le barre verticali affiancate |
| `bar_values_vertical` | I valori ruotati di 90°, nelle barre affiancate e nei segmenti delle impilate (default spento). Solo con le barre verticali |
| `bar_show_thresholds` | Mostra le linee delle soglie (default acceso) |
| `bar_show_legend` | Mostra la legenda (default spento) |
| `bar_legend_position` | Dove sta la legenda: `bottom` (default, sotto il grafico), `top` (sopra), `right` (a destra) |
| `bar_legend_order` | Come si riempie: `rows` (default, da sinistra a destra, poi giù) o `columns` (giù, poi a destra) |
| `bar_legend_columns` | Le colonne della legenda: assente = 2 sotto e sopra, 1 a destra; 0 = quante ne stanno; da 1 a 6 |
| `bar_legend_values` | Il valore di ogni serie accanto al suo nome, nella legenda (default spento) |
| `bar_sort` | Ordine delle barre affiancate: `none` (default, l'ordine delle serie), `desc` (dalla più lunga), `asc` (dalla più corta). La legenda tiene l'ordine delle serie |
| `bar_track` | Il binario di ogni barra affiancata, da min a max della sua scala, nel colore della serie al 15 % (default spento) |
| `bad_value_style`, `stale_after_s` | La qualità di ogni barra: una barra Bad o mai ricevuta (non con `bad_value_style: none`), o più vecchia di `stale_after_s` secondi, è grigia e tratteggiata, con «?» |
| `bar_ticks` | Numero di tacche sull'asse dei valori; sotto 2, niente tacche. Assente: nessuna con la scala per serie, dalla lunghezza dell'asse con `bar_scale: shared` |
| `grid_style` | Stile della griglia: `lines` (default), `dashed`, `dots`, `none` |
| `grid_line_width` | Spessore delle linee della griglia in px (default 1) |
| `grid_major_every` | Una linea marcata ogni N: le tacche sono le linee marcate, fra due tacche N − 1 linee al 50 % (default 1) |
| `zero_line` | La linea dello zero (default accesa) |
| `axis_color`, `grid_color` | Colore dei numeri delle tacche (default `#64748b`) e della griglia (default `#1e293b`). Le linee degli assi restano `#334155` |
| `bar_gap` | Parte vuota di ogni posto, da 0 a 0,9: 0,2 lascia vuoto il 20 % (default 0,2) |
| `bar_y_label` | Titolo dell'asse dei valori, ruotato di 90° a sinistra |
| `warn_low`, `warn_high`, `alarm_low`, `alarm_high` | Soglie, disegnate come linee tratteggiate (avviso ambra, allarme rosso) |
| `unit`, `decimals` | Unità e decimali dei valori (default 1 decimale). Fra il numero e l'unità c'è uno spazio (`50 W`, dal 13-12-2026) |
| `font_size` | Corpo del testo: valori, nomi e titolo Y; tacche e legenda un punto meno (default 10) |

**La scala.** Con `bar_scale` assente (`per_series`) e le barre affiancate ogni serie ha la sua scala: il suo
`min`/`max`, da 0 a 100 se non li ha. Con le barre impilate la scala è una sola, quella dell'oggetto. Le tacche, la
griglia, la linea dello zero e le soglie si vedono solo quando una scala sola descrive tutte le barre: con le barre
impilate, o con le serie che hanno tutte lo stesso `min`/`max`.

**La scala comune** (`bar_scale: shared`, dal 12-12-2026). Tutte le barre hanno un asse solo, a numeri tondi. La scala
viene, in quest'ordine:

1. dal `min`/`max` dell'oggetto, che restano esatti;
2. dall'unione dei `min`/`max` delle serie: dal `min` più piccolo al `max` più grande. Una serie senza `min`/`max`
   conta come 0..100;
3. dai valori, se nessuna serie ha `min` o `max`. La scala comprende sempre lo zero.

Le barre impilate prendono la scala dal totale. Gli estremi che vengono dalle serie o dai valori si arrotondano al
passo delle tacche. Il passo è 1, 2, 2,5 o 5 × 10ⁿ, arrotondato per eccesso: le tacche sono al più quelle chieste, e
stanno solo sui numeri tondi. Con `min: 0` e `max: 130` e 5 tacche, i numeri sono 0, 50 e 100, e la cima (130) non ha
numero. Senza `bar_ticks` c'è circa una tacca ogni quattro righe di testo (40 px col corpo 10), da 3 a 11.

**Una disposizione per i due motori** (dal 12-12-2026): l'IDE, il viewer web e il pannello LVGL calcolano le posizioni
con la stessa funzione (`hmi-core/src/bar_layout.rs` e `canvas/barChart/barLayout.ts`). Le fasce dei testi crescono
con `font_size`: 18 + corpo per i nomi sotto le colonne, 25 + (corpo − 1) per le tacche, (corpo − 1) + 4 per una riga
della legenda. Col corpo 10 sono i numeri di prima (28, 34 e 13 px).

**Un testo non si taglia** (dal 12-12-2026). Ogni motore misura i testi col suo font, e un testo ci sta, si accorcia
con «…», o non si disegna:

- il valore sta oltre la punta della barra; se lì non c'è posto, dentro la punta, scuro; se non c'è posto neanche lì,
  non si disegna. Un numero non si accorcia mai. Nelle barre impilate il valore sta al centro del suo segmento, se ci
  sta;
- il nome si accorcia con «…» alla larghezza della colonna. In orizzontale la colonna dei nomi si allarga al nome più
  lungo, fino al 40 % della larghezza;
- il titolo Y ha la sua fascia a sinistra, accanto ai numeri delle tacche, e si accorcia all'altezza del grafico;
- in orizzontale i numeri delle tacche hanno la loro fascia sotto il grafico;
- la legenda sotto o sopra il grafico prende al più il 35 % dell'altezza; a destra prende al più il 40 % della
  larghezza. I nomi si accorciano alla colonna; le serie che non ci stanno diventano l'ultima voce, «+k».

**I testi ruotati** (dal 12-12-2026). Un testo ruotato gira attorno al suo centro, in senso antiorario, e segue le stesse
regole: ci sta, si accorcia con «…», o non si disegna. Un grafico orizzontale non usa i due campi.

- Con `bar_label_angle` i nomi scendono a sinistra (45°) o si leggono dal basso in alto (90°). La fascia dei nomi
  cresce col nome più lungo, fino al 40 % dell'altezza. Un nome più lungo della fascia, o che uscirebbe dal riquadro a
  sinistra, si accorcia con «…». Se le colonne sono troppo strette anche per il nome ruotato, i nomi non si disegnano.
  Le barre impilate hanno i nomi nella legenda: l'angolo non vale.
- Con `bar_values_vertical` il valore si legge dal basso in alto: oltre la punta della barra, poi dentro la punta, poi
  niente, come in orizzontale. Il valore di una barra negativa sta sotto la barra. Nelle barre impilate il valore sta
  al centro del segmento, se il segmento è alto quanto il testo.

**La legenda** (dal 12-12-2026). Sotto e sopra il grafico le colonne sono larghe la stessa parte del riquadro; a destra
la colonna è larga quanto la voce più lunga, fino al 40 % della larghezza, e comincia all'altezza del grafico. Con
`bar_legend_columns: 0` le colonne sono quante ne permette la voce più lunga, al più 6 (a destra: le meno che
contengono tutte le voci). Con `bar_legend_values` il valore sta a destra della voce, con unità e decimali delle barre;
il nome ha il posto che resta. Un valore che non ci sta non si disegna, e il nome prende tutto il posto.

**Un tocco sulla legenda** (dal 12-12-2026). Nel viewer, sul web e sul pannello LVGL, un tocco su una voce nasconde la
sua barra, e un secondo tocco la mostra. La scelta non si salva: alla prossima apertura della pagina tutte le barre si
vedono. Nell'editor un clic sulla legenda seleziona il grafico. Una barra nascosta tiene il suo posto, senza lunghezza
e senza valore; la sua voce diventa grigia e tiene il valore. Nelle barre impilate il segmento nascosto esce dal
totale. Con la scala comune presa dai valori, una serie nascosta non conta per l'asse. Un dito che scorre sul grafico
fa ancora scorrere la pagina.

**La qualità di ogni barra** (dal 12-12-2026). Una barra il cui valore non si conosce (il tag è Bad, non è mai arrivato,
o è più vecchio di `stale_after_s`) è grigia e tratteggiata, lunga quanto il suo binario, con «?» al posto del valore,
anche con `bar_show_values` spento. Il suo valore non conta per l'asse preso dai valori. Nelle barre impilate il
segmento non si disegna e sopra la colonna c'è «?»: il totale non è più vero. Nella legenda coi valori la voce ha «?».
Nell'editor si vede solo con «Anteprima effetti». `bad_value_style: none` toglie il segno per Bad e mai ricevuto; l'età
conta solo con `stale_after_s`. Nel cloud, che non raggiunge le sorgenti di un impianto, le barre diventano tutte «?»:
è il dato vero.

**Ordine, binario e colori** (dal 12-12-2026). `bar_sort` ordina le barre sulla lunghezza disegnata: con la scala per
serie conta la parte della sua scala, non il numero. Le barre senza valore vanno in fondo; una barra nascosta con un
tocco tiene il posto del suo valore vero, così il tocco non riordina. `bar_sort` e `bar_track` valgono solo con le barre
affiancate. Il pulsante «Colori automatici» del pannello (sezione delle serie) scrive in ogni serie un colore di 8 tinte
provate sullo sfondo del grafico, chiaro o scuro; oltre 8 serie la tavolozza ricomincia, e due barre vicine non hanno
mai lo stesso colore.

---

### Pie / Donut Chart (`pie_chart`)

Grafico a torta o ciambella con valori live da tag multipli.

| Proprietà | Descrizione |
|-----------|-------------|
| `pie_slices` | Array `{tag, label, color}` — una fetta per tag |
| `pie_mode` | `pie` (torta) o `donut` (ciambella) |
| `pie_inner_ratio` | Raggio interno della ciambella (0.0-0.9; default 0.55) |
| `pie_show_labels` | Mostra percentuali sulle fette |
| `pie_show_legend` | Mostra legenda laterale |
| `pie_center_text` | Testo statico al centro (solo donut) |
| `pie_center_tag` | Tag il cui valore appare al centro |
| `pie_center_format` | Formato del valore centrale |

**Nota**: se una sola fetta ha valore > 0 (100%), viene disegnato un cerchio pieno
invece di un arco degenere.

---

### Sparkline (`sparkline`)

Mini-trend senza assi per embedding in griglie o dashboard compatte.
Accumula campioni in una finestra mobile e li visualizza come polilinea.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag da monitorare |
| `spark_window_s` | Finestra temporale in secondi (default 60) |
| `spark_color` | Colore linea |
| `spark_fill` | Area sotto la curva riempita |
| `spark_fill_opacity` | Opacità riempimento (0.0-1.0) |
| `spark_show_last` | Mostra il valore corrente in angolo |
| `spark_stroke_width` | Spessore linea (px) |

---

### Alarm Viewer (`alarm_viewer`)

Visualizzatore allarmi attivi embedded nel sinottico.
Due modalità: lista scrollabile o banner ticker orizzontale.

| Proprietà | Descrizione |
|-----------|-------------|
| `alarm_viewer_mode` | `list` (tabella) o `banner` (ticker animato) |
| `alarm_viewer_max_rows` | Max righe mostrate in modalità lista |
| `alarm_viewer_id_prefix` | Filtra per prefisso ID allarme (es. `"pompa_"`) |
| `alarm_viewer_severities` | Filtra severità: `["Info","Warning","Critical"]` |
| `alarm_viewer_show_ack` | Pulsante ACK inline (richiede ruolo Operator+) |
| `alarm_viewer_show_ts` | Colonna timestamp |
| `alarm_viewer_show_empty` | Messaggio "Nessun allarme" quando lista vuota |
| `alarm_viewer_bg_color` | Colore sfondo widget |

---

### Spia di stato (`state_lamp`)

Una spia che cambia colore **e testo** secondo il valore del tag: fermo, in marcia, in allarme. È il modo di mostrare uno stato a più valori senza allineare tre LED.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag che determina lo stato |
| `text_list_entries` | Elenco valore → testo e colore, nello stesso formato del Text List |

```yaml
id: o_lamp
type: state_lamp
x: 340.0
y: 96.0
width: 90.0
height: 56.0
tag: demo.sim.mode
text_list_entries:
- value: Auto
  label: Auto
  color: '#22c55e'
- value: Manuale
  label: Manuale
  color: '#f59e0b'
- value: Fermo
  label: Fermo
  color: '#64748b'
```

---
### Riquadro KPI (`kpi_tile`)

Un numero grande con etichetta e unità: la grandezza che si deve leggere da lontano, in sala controllo o da un pannello a parete.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag mostrato |
| `label` | Etichetta sopra il numero |
| `unit` | Unità di misura accanto al valore |

```yaml
id: o_kpi
type: kpi_tile
x: 30.0
y: 542.0
width: 290.0
height: 110.0
label: Pressione
tag: demo.sim.pressure
unit: bar
```

---
### Energia (`energy_view`)

Dal 06-12-2026 (piano `docs/plans/2026-11-01-gestione-energia.md`, fase 2). L'energia della casa, o di un gruppo di
utilizzatori, in un giorno, un mese o un anno. Legge la sezione **Energia** del progetto (Configurazione → Report →
Energia) e i dati che il runtime del dispositivo salva in `energy.db`. Senza la sezione, l'oggetto scrive «Nessun dato
di energia». Dal 15-12-2026 lo disegna anche il **pannello LVGL**, senza il flusso (vedi «Sul pannello LVGL» qui
sotto).

Le parti, dall'alto:

1. **La testata**: il nodo (la casa, o il percorso «Casa › Rack» quando si scende), i pulsanti **Giorno**, **Mese**,
   **Anno**, le frecce ◀ ▶ con la data del periodo, e **Oggi**, che torna al periodo corrente.
2. **Le tessere dei totali** del periodo: alla casa Consumo, Prelievo, Immissione, Produzione, Autoconsumo e
   Autosufficienza (solo i ruoli che il progetto ha); sotto un gruppo, il Consumo del gruppo.
3. **Le barre**: le ore del giorno, i giorni del mese, i mesi dell'anno. Ogni barra è impilata per figlio del nodo,
   con il grigio del «non attribuito» in cima. Il contorno tratteggiato è lo stesso periodo prima (la stessa ora di
   ieri, lo stesso giorno del mese prima). Un clic su una barra scende di un periodo: dall'anno al mese, dal mese al
   giorno.
4. **Il flusso**, alla casa: rete, produzione e accumulo verso la casa, con la potenza viva dei tag `energy.*.power`.
   La freccia segue il segno: la rete verso la casa quando preleva, verso la rete quando immette; la batteria verso la
   batteria quando carica.
5. **La ripartizione**: i figli del nodo nel periodo, dal più grande, con la percentuale e il «non attribuito». Un
   clic su un figlio che ha figli scende nell'albero.

Nel viewer l'oggetto rilegge i dati ogni 60 s mentre il periodo è quello corrente. Nell'editor li legge una volta
(regola WYSIWYG): dal runtime, o dal pannello collegato per l'IDE nel cloud.

| Proprietà | Descrizione |
|-----------|-------------|
| `energy_node` | Il nodo di partenza: un utilizzatore o un gruppo. Assente = la casa |
| `energy_period` | Il periodo all'apertura: `day`, `month` o `year`. Assente = `day` |
| `energy_show_totals` | Le tessere dei totali. Assente = visibili; `false` le toglie |
| `energy_show_flow` | Il flusso con la potenza viva (solo alla casa). Assente = visibile |
| `energy_show_breakdown` | La ripartizione per utilizzatore. Assente = visibile |
| `font_size` | Il corpo del testo (12); le tessere e le etichette ne sono multipli |

Sotto i 560 px di larghezza le barre vanno sopra il flusso e la ripartizione.

**Sul pannello LVGL** (dal 15-12-2026) l'oggetto ha le stesse parti, con tre differenze:

1. Il flusso non c'è. `energy_show_flow` si legge e non si disegna.
2. Un tocco su una barra **fissa il suo valore** («15:00: 0.03 kWh») fino al tocco dopo. Non scende di un periodo:
   per quello ci sono i pulsanti Giorno, Mese e Anno.
3. I numeri hanno il punto come separatore decimale, come gli altri oggetti del pannello.

La ripartizione, quando ha più righe dello spazio, scorre col dito. Il pannello mostra solo righe intere.

```yaml
id: o_energy
type: energy_view
x: 30.0
y: 96.0
width: 900.0
height: 600.0
```

---
### Data e ora (`clock`)

La data e l'ora **del dispositivo che mostra la pagina**: l'orologio del browser sul viewer web, quello del pannello su LVGL. Si aggiorna ogni secondo e non legge nessuna variabile. I nomi di giorni e mesi seguono la lingua dei contenuti (italiano, inglese, spagnolo; le altre lingue usano l'inglese). È l'oggetto pensato per la testata comune delle pagine.

| Proprietà | Descrizione |
|-----------|-------------|
| `clock_formato` | `ora` (default), `data`, `data_ora`, `giorno` (giovedì 15 ottobre 2026) o `personalizzato` |
| `clock_secondi` | Mostra anche i secondi, nei formati `ora` e `data_ora` |
| `clock_modello` | Il modello del formato personalizzato: `%d` giorno, `%m` mese, `%Y` anno, `%y` anno a due cifre, `%H` ore, `%M` minuti, `%S` secondi, `%A`/`%a` giorno della settimana per esteso/breve, `%B`/`%b` mese per esteso/breve, `%%` il simbolo |
| `font_size`, `color`, `text_anchor`, `bg_color` | Corpo, colore, allineamento nel riquadro (default al centro), sfondo |

```yaml
id: o_clock
type: clock
x: 650.0
y: 600.0
width: 290.0
height: 40.0
clock_formato: data_ora
clock_secondi: true
font_size: 18.0
```

---

### Grafico X-Y (`xy_plot`)

Traccia un tag **contro un altro**, non contro il tempo: portata su pressione, coppia su velocità. La scia mostra dov'è stato il punto di lavoro negli ultimi secondi.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` / `y_tag` | I due tag: ascissa e ordinata |
| `xy_trail_s` | Durata della scia, in secondi |
| `xy_x_min` … `xy_y_max` | Estremi dei due assi (assenti = automatici) |

```yaml
id: o_xy
type: xy_plot
x: 960.0
y: 96.0
width: 290.0
height: 250.0
tag: demo.sim.pressure
y_tag: demo.sim.flow
xy_x_min: 0.0
xy_x_max: 120.0
xy_y_min: 0.0
xy_y_max: 100.0
xy_trail_s: 60.0
```

---
### Registro dati (`data_log`)

La tabella dei campioni storici di un tag, paginata. Serve a guardare i numeri quando il grafico non basta.

| Proprietà | Descrizione |
|-----------|-------------|
| `tag` | Tag di cui si mostrano i campioni |
| `datalog_page_size` | Righe per pagina |

```yaml
id: o_datalog
type: data_log
x: 30.0
y: 442.0
width: 600.0
height: 320.0
tag: demo.sim.pressure
datalog_page_size: 12.0
```

---

## ALLARMI

Quattro widget per gli allarmi, e conviene sapere quale serve quando: l'**Alarm Viewer** (sopra,
fra i display) è la tabella completa degli allarmi attivi e vuole spazio; la **banda** ne mostra
uno solo e sta in una riga; la **campanella** non mostra niente finché non serve, e suona; lo
**storico** guarda indietro invece che adesso.

### Banda allarmi (`alarm_banner`)

Una riga che mostra l'allarme attivo più grave, col pulsante di riconoscimento. Occupa poco e sta in testa a una pagina.

| Proprietà | Descrizione |
|-----------|-------------|
| `alarm_banner_severities` | Quali gravità mostrare (assente = tutte) |
| `alarm_banner_id_prefix` | Solo gli allarmi il cui id comincia così — per fare una banda per zona |

```yaml
id: cl1_alarm_banner
type: alarm_banner
x: 20.0
y: 590.0
width: 760.0
height: 70.0
```

---
### Campanella allarmi (`alarm_bell`)

L'icona col contatore degli allarmi attivi, e il **suono**. Cliccandola si apre l'elenco.

| Proprietà | Descrizione |
|-----------|-------------|
| `alarm_bell_sound` | Suona quando c'è un allarme non riconosciuto |
| `alarm_bell_sound_severities` | Per quali gravità suonare |
| `alarm_bell_sound_repeat_s` | Ogni quanti secondi ripetere il suono |
| `alarm_bell_severities` | Quali gravità contare |
| `alarm_bell_id_prefix` | Conta solo gli allarmi di una zona |
| `alarm_bell_show_history` | Mostra anche lo storico nel pannello |
| `alarm_bell_show_shelve` | Permette di mettere a tacere un allarme (shelve). Il pulsante si vede solo a Supervisor e Admin (dal 18-12-2026) |

```yaml
id: cl1_alarm_bell
type: alarm_bell
x: 20.0
y: 536.0
width: 130.0
height: 34.0
alarm_bell_show_history: true
alarm_bell_show_shelve: true
```

---
### Storico allarmi (`alarm_history`)

L'elenco degli allarmi passati: quando sono scattati, quando sono rientrati, chi li ha riconosciuti.

| Proprietà | Descrizione |
|-----------|-------------|
| `alarm_history_id` | Limita a un allarme specifico |
| `alarm_viewer_max_rows` | Righe massime mostrate |

```yaml
id: o_history
type: alarm_history
x: 650.0
y: 182.0
width: 600.0
height: 250.0
alarm_viewer_max_rows: 6.0
```

---

## SCADA

### Simbolo (`symbol`)

Un simbolo SVG industriale dalla libreria, o uno dei simboli del progetto. La libreria ha **138 simboli** in
quattro famiglie (`process` 68, `machines` 34, `electrical` 26, `building` 10), descritti da
`editor/public/symbols/lib/manifest.json` — lo stesso file che legge il pannello LVGL
(`hmi-core/src/simboli_lib.rs`). Gli id hanno la forma `lib:<famiglia>/<nome>`, per esempio
`lib:process/ball-valve`.

Selezionato un simbolo, il pannello proprietà («Parametri → Simbolo») offre per il cambio **solo i simboli della stessa
tipologia**: una pompa mostra le pompe, una valvola le valvole. In testa quelli del progetto di quella tipologia; una pompa
della libreria modificata nel progetto si vede col disegno modificato (✎). La tipologia di un simbolo del progetto è la
sua «Categoria» nell'editor dei simboli, da un elenco delle tipologie della libreria. Per mettere un simbolo di un altro
tipo si aggiunge un oggetto nuovo.

**L'editor dei simboli** (pannello proprietà → «Modifica simbolo», oppure Strumenti ▸ Simboli → «+ Nuovo simbolo», in
cima al ramo). Una pompa della libreria modificata diventa una variante che la sostituisce in tutto il progetto; «Salva
come…» ne fa un simbolo nuovo.
- **Strumenti**: seleziona (anche a riquadro, Maiusc aggiunge e toglie, Alt+clic passa alla forma sotto, Ctrl+A tutto),
  rettangolo, ellisse, cerchio, linea, polilinea (un clic per punto; doppio clic o Invio finisce una linea, un clic sul
  primo punto chiude la forma), bocca. Ctrl+C/X/V copia, taglia e incolla anche fra simboli diversi; Ctrl+D duplica;
  le frecce spostano.
- **Vista**: rotella o + e − per lo zoom, «Adatta», spazio+trascina o tasto centrale per spostarsi. Griglia con passo
  5/10/20 e aggancio: con l'aggancio, spostando, l'angolo in alto a sinistra di ciò che si sposta cade sulla griglia.
  La calamita allinea bordi e centri alle altre forme e al bordo del simbolo, con le guide rosse.
- **Ruota di 90° e specchia**, **allinea e distribuisci**: sulla selezione, scritti nella geometria.
- **Vista esplosa**: le forme si allontanano dal centro (il cursore dice quanto) per vederle e sceglierle una per una;
  le modifiche valgono per il simbolo vero.
- **Strati**: l'ordine dell'elenco è l'ordine del disegno, quelli in alto stanno dietro. ▲ e ▼ spostano uno strato
  intero più dietro o più avanti, con le sue forme e la sua animazione; dentro uno strato «Su» e «Giù» spostano una
  forma. Nascondi (◉/○) e blocca (□/■) valgono solo nell'editor; «Sposta nello strato» nel pannello «Pezzo», anche in
  uno strato fisso nuovo in cima («+ Nuovo strato fisso»).
- **Raggruppa** (⧉ accanto allo strato): le forme dello strato diventano un oggetto solo. Un clic sul disegno le sceglie
  tutte, il riquadro le prende insieme, e nella vista esplosa restano unite. Dall'elenco degli strati si sceglie ancora
  una forma sola. Il raggruppamento vale finché l'IDE resta aperto: non è salvato nel simbolo.
- **Pezzo**: materiale, colore proprio o nessun riempimento; contorno dello strato, proprio o nessuno; spessore,
  opacità, tratteggio, estremità; il tracciato `d` di una linea o di una forma libera, come testo.
- **Bocche dei tubi** («Attacchi dei tubi» nella scheda «Struttura»): sono i punti dove si agganciano i tubi in pagina.
  Aprendo un simbolo le bocche che il disegno aveva diventano punti veri con lo stesso nome, quindi i tubi già
  agganciati restano dove sono. Lo strumento «Bocca» ne mette una sul bordo più vicino; si trascinano (una sul bordo
  scorre lungo il suo lato), si rinominano, si cambia lato e diametro. L'elenco dice quanti tubi ha ognuna; salvando,
  una bocca tolta o rinominata con tubi agganciati chiede conferma, e i tubi della pagina seguono la rinomina.
- **Misura**: con «scala il disegno» acceso, cambiare larghezza o altezza scala forme, pezzi e bocche.
- **Anima…** (scheda «Pezzo», con delle forme scelte): le forme diventano un **pezzo animato**, cioè uno strato col suo
  ingresso. Le famiglie:
  - *rotazione*: gira mentre l'ingresso è vero (anche antioraria), ruota fino a un valore (come una lancetta), ruota fra
    posizioni (come una leva);
  - *colore e visibilità*: il **segnale**. Le sue voci, come gli «Stati», dicono per un valore o un intervallo il colore,
    se lampeggia, se è nascosto; vale la prima. Le forme del segnale non hanno materiale: prendono il colore della voce,
    o quello disegnato se nessuna vale. **«Dissolvenza fra le voci»** fa passare una voce nella successiva: vale fra le
    voci con minimo e massimo, in ordine di minimo. Dentro l'intervallo di una voce, la voce dopo compare sopra, in
    proporzione al valore; l'ultima non sfuma. Serve per le foto che cambiano con un numero (la luce del giorno da 0
    a 100). **Solo il viewer web la disegna: sul pannello LVGL il passaggio resta a gradini.** Nella scheda «Prova»
    un cursore dà il valore dell'ingresso;
  - *movimento e riempimento*: si sposta fra due posizioni (la sagoma tratteggiata è l'arrivo, si trascina dalla
    maniglia al centro; con un tag vero/falso va da un capo all'altro, con un numero si ferma a metà strada), si riempie
    da un lato (sotto, sopra, destra, sinistra);
  - *vibrazione e pulsazione*: vibra a scatti, o respira (la trasparenza scende e torna), mentre l'ingresso è vero.

  Sulle forme di un pezzo la stessa scheda mostra il tipo, i parametri e «Togli animazione». I parametri si cambiano
  anche in «Struttura ▸ Ingressi». **«Segue l'ingresso»** fa muovere il pezzo con un altro ingresso del simbolo: due spie che si
  accendono con `accesa`, una lancetta che segue lo stesso valore delle cifre. In pagina si collega solo quell'ingresso.
  Un pezzo non segue sé stesso, né un pezzo che segue a sua volta un altro ingresso. Rinominando l'ingresso il pezzo lo
  segue; togliendolo, il pezzo torna al suo nome. Un pannello con una versione di ClearHMI precedente alla 2.28 non conosce
  il campo: lì il pezzo resta come disegnato. Salvando, un pezzo rinominato o tolto che gli oggetti in pagina collegano chiede
  conferma; gli oggetti della pagina seguono la rinomina.
- **Valore** («Struttura ▸ Ingressi ▸ Aggiungi ▸ Valore»): il simbolo scrive il valore del tag legato all'ingresso,
  in un riquadro sopra tutto il disegno. Il numero ha il font scelto (Sans se vuoto; per esempio «HMI Segmenti 7»),
  il colore e l'allineamento del riquadro; l'unità del tag sta dopo, più piccola, in Sans. Unità e decimali vengono
  dal tag; i decimali scelti nel simbolo hanno la precedenza. «Visibile solo quando…» lo mostra solo se un ingresso
  soddisfa un confronto (per una TV: il consumo solo con `accesa = 1`). Senza valore si legge «--». Nell'editor il
  riquadro si vede sempre; nella scheda «Prova» si sceglie il numero.
- **In pagina** ogni pezzo si collega in «Collegamenti ▸ Parti» a un **tag** o a un **valore fisso** (sì/no, numero,
  testo). Un pezzo che segue un altro ingresso non ha una riga sua: la riga di quell'ingresso dice «Muove
  anche: …». Una girante o un livello compaiono lì solo se il simbolo ne ha più di uno: con uno solo valgono «Rotazione» e
  «Livello» del simbolo. Gli effetti a tempo (rotazione, vibrazione, pulsazione, lampeggio) nell'editor si vedono con
  «Anteprima effetti»; movimento, livello e colore si vedono sempre. Sul pannello ogni pagina ha un budget di memoria
  per le animazioni: oltre, una girante gira a scatti più larghi o resta ferma, e un colore del segnale resta quello
  disegnato.
- **Prova**: la scheda mostra il simbolo coi valori dei suoi ingressi (stato, livello, girante, lancetta, leva, spia, e
  i pezzi animati), come in pagina; «Anima» accende gli effetti a tempo. Non salva niente.
- **Assistente IA** (barra degli strumenti): apre la chat dell'assistente accanto al disegno. La chat vede il
  simbolo aperto, anche non salvato. Il lavoro va in quest'ordine:
  1. **L'intervista.** L'assistente chiede quello che la richiesta lascia aperto, con le risposte da cliccare.
  2. **La scheda.** In chat compare la scheda del simbolo: nome, misura, stile (vettoriale, fotorealistico o misto),
     ingressi, parti, bocche dei tubi, effetti e valori. La si corregge nella scheda e si preme **«Conferma»**.
  3. **Le foto** (stile fotorealistico o misto). Arrivano due foto base: **«Usa come base»** ne sceglie una. Poi
     arrivano le varianti, una per stato o per gradino dell'ingresso che cambia la foto.
  4. **Il disegno.** La bozza compare in chat. Dopo il disegno l'assistente chiude con una domanda e i suoi pulsanti.
  5. **La proposta.** Sotto il disegno la scheda della proposta mostra gli stati del simbolo: spento, acceso e, se una
     parte si muove per frazione, a metà. **«Applica»** mette il disegno nell'editor come un passo che Ctrl+Z toglie;
     nome ed etichette restano quelli dell'editor. Il simbolo si scrive su disco solo con «Salva».

  Si può allegare la foto di una macchina: il modello la disegna vista di fronte, nello stile della libreria. Risponde
  il modello dello scopo «Disegno dei simboli» (Configurazione → IA → Un modello per scopo), o quello dell'assistente se
  lo scopo non ne ha uno; per una foto serve un modello che veda le immagini. La testata della chat dice il modello e
  chi lo ha scelto (il progetto, il tuo account, l'ambiente del runtime, o nessuno). Il pulsante **⤓** esporta la chat
  in un file JSON: messaggi, chiamate agli strumenti, modello e costo, senza le immagini e senza le chiavi. Serve a
  mandare una chat a chi sviluppa ClearHMI.
- **Importa SVG…** (barra degli strumenti; oppure si trascina il file `.svg` sul disegno, o si incolla il codice SVG
  con Ctrl+V): ogni forma del disegno diventa una forma del simbolo, coi suoi colori, e si modifica come le altre. Le
  forme importate restano scelte, così si spostano e si scalano insieme. I cerchi, le ellissi e i rettangoli scritti
  come tracciati (lo fanno molti siti di icone) tornano cerchi, ellissi e rettangoli, coi loro campi. Vanno in uno strato fermo in cima; in un
  simbolo nuovo prendono il posto del riquadro di partenza, nel corpo, e il simbolo prende le proporzioni del disegno.
  Hanno colori propri: non seguono lo stato né lo stile del progetto finché non si sceglie per loro un materiale o il
  colore dello stato. Quello che un simbolo non sa disegnare si approssima o si lascia fuori, e una finestra lo dice:
  le sfumature diventano un colore pieno con l'effetto «Volume» più simile; testi, immagini, ritagli, maschere e filtri non
  ci sono. Al più 300 operazioni per simbolo e 2 MB di file.
- **Esporta** (in alto) scarica il simbolo come file `.swsym`. In un altro progetto, Strumenti ▸ Simboli →
  **«Importa un simbolo…»** lo apre nell'editor come simbolo nuovo (mai come variante di un simbolo della libreria);
  lo stesso comando apre anche un file `.svg`, come simbolo nuovo col nome del file. Si salva con «Salva».

| Proprietà | Descrizione |
|-----------|-------------|
| `symbol_id` | Il simbolo |
| `state_tag` | Tag dello stato: spento, acceso, o la voce di `symbol_states` che corrisponde |
| `alarm_tag` | Tag che forza lo stato di allarme: vince su tutto |
| `state_off_color`, `state_on_color`, `state_alarm_color` | I colori dei tre stati |
| `symbol_states` | Mappa valore → stato (valore esatto o intervallo, come in `text_list`): ogni voce colora il simbolo, può lampeggiare e mostrare un'etichetta sotto |
| `symbol_parts` | Le **parti vive** del disegno, ognuna col suo tag — vedi sotto |
| `symbol_spin`, `symbol_spin_tag`, `symbol_spin_s` | Rotazione continua: sempre, quando lo stato è acceso, o quando un tag è vero; periodo in secondi (predefinito 2) |
| `symbol_body_color`, `symbol_content_color`, `symbol_volume`, `symbol_outline_color`, `symbol_outline_width`, `symbol_blink_ms`, `symbol_level_transition_ms` | Sovrascrivono, per questo simbolo, lo **stile del progetto** (Configurazione → Progetto → Stile) |
| `command_tag` | Se presente, anche vuoto, il simbolo **comanda** — vedi sotto |

**Tutti i simboli cambiano colore.** Fino al 14-10-2026 la libreria aveva 40 simboli di due specie, e 11 tenevano i
propri colori; quei 40 sono stati ridisegnati, e ognuno ha nella libreria nuova il suo sostituto (`replaces` nel
manifesto). Un progetto vecchio che usa un id di allora apre il simbolo nuovo, sul web e su LVGL. Lo stato si
calcola con una regola sola per tutti i simboli e per i due motori (`symbols/statoSimbolo.ts`, casi in
`tests/fixtures/stato-simbolo.json`).

**Le parti vive.** Molti disegni hanno parti che si muovono con un tag, dichiarate nel manifesto:

| Parte | Cosa fa | Simboli che ce l'hanno |
|---|---|---|
| `lamp` | si accende quando il tag è vero | 59 |
| `rotor` | gira (ventole, giranti, agitatori) | 18 |
| `level` | mostra il livello del contenuto (serbatoi, silos) | 12 |
| `lever` | passa da aperto a chiuso (leve, valvole) | 16 |
| `needle` | la lancetta di uno strumento, fra `min` e `max` (predefiniti 0 e 100) | 4 |

Ogni parte si lega a un tag suo, in **Collegamenti** insieme allo stato e al comando. Il tag di stato colora il corpo e
non muove le parti, con un'eccezione: **inserendo il tag di stato, la leva a due posizioni lo prende come suo**, se non
ne ha già uno scelto apposta — un interruttore a levetta legato allo stato mostra da solo on e off, e il tag della leva
si può cambiare. Una parte senza tag resta ferma — la leva a metà, la spia sempre accesa — e il pannello lo dice sopra
le parti (decisioni del maintainer del 02-11-2026).

**Le bocche.** 92 simboli dichiarano le bocche dove si aggancia una tubazione: trascinando il capo di una pipe
vicino a una bocca, ci si aggancia.

**«Adatta le proporzioni al disegno»** riporta il riquadro dell'oggetto alle proporzioni del simbolo.

**Il simbolo che comanda.** Con `command_tag` presente (anche vuoto) o con delle `assegnazioni`, un clic sul simbolo
scrive come un [pulsante](#pulsante-button): stesso `button_mode`, stesso `write_value`, stesse assegnazioni e stessa
conferma. `command_tag` è separato da `state_tag` apposta: un pulsante di marcia scrive START e mostra RUNNING.
Funziona anche sul pannello LVGL.

**Simboli del progetto**: SVG caricati da Configurazione → Istanza → Risorse, salvati in `custom_symbols` del
progetto.

---

### Pipe / Tubazione (`pipe`)

Connettore multi-waypoint con animazione di livello fluido.
Ideale per diagrammi P&ID.

| Proprietà | Descrizione |
|-----------|-------------|
| `points` | Array `{x, y}` — waypoint del percorso (min 2) |
| `routing` | `straight`, `orthogonal`, `diagonal`, `bezier` |
| `pipe_style` | `flat`, `tube` (3D), `wire` (linea fine) |
| `pipe_gradient` | Abilita gradiente 3D (auto per `tube`) |
| `stroke` | Colore base della tubazione |
| `stroke_width` | Diametro esterno, in px veri: anche dentro un faceplate in «fit» o con zoom il tubo ha questo spessore |
| `fill_level` | Livello fluido statico (0.0-1.0) |
| `fill_level_tag` | Tag che controlla il livello dinamicamente |
| `fill_level_scale` | Scala tag: `0-1` o `0-100` |
| `fill_color` | Colore fluido |
| `fill_direction` | `start-to-end` o `end-to-start` |
| `start_marker / end_marker` | `none`, `arrow`, `dot`, `flange` |
| `pipe_labels` | Le etichette lungo il tubo: `[{text, tag, format, position, offset, color, font_size}]`. `position` va da 0 a 1 lungo il percorso (0,5 = a metà); `offset` è la distanza dal tubo in px, verso l'alto (a destra su un tratto verticale). Senza `format`, il valore usa i decimali e l'unità del tag |
| `stroke_dasharray` | Tratteggio SVG (es. `"6,3"`) |
| `pipe_flow` / `pipe_flow_tag` | Il flusso: un tratteggio che scorre lungo il tubo. Con `pipe_flow_tag` scorre solo quando il tag è vero o diverso da zero, e un valore negativo lo fa scorrere all'indietro |
| `from_obj_id / to_obj_id` | Aggancia la pipe a un altro oggetto |
| `from_port / to_port` | Porta di ancoraggio: `top`, `bottom`, `left`, `right`, `center`, una bocca del simbolo, oppure `at:0.42` su un altro tubo |

**Il flusso avanza a scatti** (dal 12-12-2026): 10 scatti per ogni giro del tratteggio, circa 12 al secondo, e i
tubi della pagina scattano insieme. Prima scorreva a ogni fotogramma, e la pagina si ridisegnava tutta 60 volte al
secondo: su un pannello il processo grafico del browser arrivava al 100 % (piano
`docs/plans/2026-12-12-pannello-lento-sui-grafici.md`).

Le etichette si aggiungono nella sezione «Etichette sul tubo» del pannello proprietà. Sul canvas ogni etichetta ha un
quadratino azzurro: trascinato, sposta l'etichetta lungo il tubo e di lato. Fino alla 2.28.0-dev.21 il tubo aveva
un'etichetta sola (`pipe_label`, `pipe_label_tag`, `pipe_label_format`, `pipe_label_offset`). Quei campi non si
leggono più: un progetto che li usa va aggiornato a mano.

**Diramazioni.** Un capo trascinato vicino a un altro tubo ci si aggancia: `from_obj_id` (o `to_obj_id`) è quel tubo, e
la porta `at:0.42` dice dove, da 0 (inizio) a 1 (fine) della sua lunghezza. Il ramo segue il tubo quando il tubo si
sposta o cambia percorso, ed esce perpendicolare al tratto. Con gli stili 2.5D e l'estremità «auto», nel punto
d'innesto c'è l'estremità propria dello stile (per esempio la flangia di `metallo`); niente per `cavo` e `segnale`. Un
tubo non si aggancia a un tubo che dipende da lui: il validatore lo segnala come errore.

**Un ramo dal tubo di un faceplate.** Un capo si aggancia anche a un oggetto dentro un faceplate: `from_obj_id` è
`<istanza>/<figlio>`, per esempio `o_fp_linea/tubo`. Il capo sta dove il figlio si vede, anche con il faceplate
ingrandito o rimpicciolito (`fit`, `stretch`, zoom). Nell'editor la calamita offre i tubi e le bocche dei simboli dentro
i faceplate, non i lati del riquadro dei figli. Il validatore segnala un figlio che non c'è nella definizione. Un limite:
il capo segue la posizione scritta dell'istanza, non una posizione legata a una variabile. Esempio nei template
`demo-items`, pagina «Allarmi e composizione».

Con `orthogonal` e `diagonal` le maniglie stanno sugli angoli che si vedono. Al primo tocco quegli angoli diventano
punti del tubo. Con `orthogonal`, un segmento trascinato resta orizzontale o verticale.

---

### Faceplate (`faceplate`)

Istanza di un faceplate parametrico definito nel progetto. Il faceplate stesso si disegna sul canvas, dal ramo
**Faceplate** dell'albero delle pagine (capitolo 04).

| Proprietà | Descrizione |
|-----------|-------------|
| `faceplate_id` | ID del FaceplateDef da istanziare |
| `faceplate_params` | Mappa `{parametro: valore}` sostituita nel template |
| `faceplate_scale` | Scala i figli al riquadro dell'istanza, rispetto alla misura del faceplate |

La definizione, in `faceplates/<id>.yaml`, ha `id`, `label`, `params`, `objects` e — dal 29-10-2026 — `width` e
`height`, la misura del foglio. Un faceplate che non la dichiara usa il riquadro dei suoi oggetti. Un faceplate dentro
un faceplate il pannello non lo disegna, e il validatore lo dice.

---

### Pannello ricette (`recipe_panel`)

L'elenco delle ricette del progetto col pulsante per applicarle: l'operatore sceglie un formato e i setpoint vanno al campo in un colpo.

| Proprietà | Descrizione |
|-----------|-------------|
| `recipe_panel_id_prefix` | Mostra solo le ricette il cui id comincia così |

```yaml
id: o_recipe
type: recipe_panel
x: 650.0
y: 474.0
width: 600.0
height: 250.0
```

---

## LAYOUT

### Grid (`grid`)

Griglia con celle configurabili individualmente.
Ogni cella può contenere un oggetto, un'immagine di sfondo, una funzione Python,
e può essere suddivisa ricorsivamente.

| Proprietà | Descrizione |
|-----------|-------------|
| `grid_rows / grid_cols` | Dimensioni griglia |
| `col_widths` | Array larghezze colonne (px) |
| `row_heights` | Array altezze righe (px) |
| `grid_cells` | Array `GridCell` — configurazione per ogni cella |
| `grid_show_borders` | Mostra bordi celle |
| `grid_border_color` | Colore bordi |

**Ogni GridCell può avere**:
- `bg_color` — colore sfondo cella
- `bg_image` — immagine sfondo cella
- `visible_tag` — tag che controlla visibilità
- `on_press_fn` — funzione Python al click sulla cella
- `child` — un oggetto SVG al centro della cella
- `sub` — suddivisione della cella in due slot (ricorsivo)

---

## Proprietà cross-cutting

Queste proprietà sono disponibili su quasi tutti gli oggetti:

### Quality dot

Un piccolo indicatore di qualità nell'angolo superiore destro di ogni widget che mostra un tag:

| Colore | Significato |
|--------|-------------|
| Verde (●) | `Good` — dato valido |
| Rosso (●) | `Bad` — errore comunicazione, tag non disponibile |
| Giallo (●) | `Uncertain` — dato di qualità incerta |

I colori sono quelli predefiniti, e si cambiano oggetto per oggetto:

| Proprietà | Descrizione |
|-----------|-------------|
| `quality_dot` | Abilita/disabilita il dot (default: `true`) |
| `quality_dot_good_color` | Override colore Good |
| `quality_dot_bad_color` | Override colore Bad |
| `quality_dot_uncertain_color` | Override colore Uncertain |

### Transizione CSS

Anima il cambio di `fill`, `stroke`, `opacity`, `transform`:

| Proprietà | Descrizione |
|-----------|-------------|
| `transition_duration_ms` | Durata animazione in ms (0 = nessuna) |

### Binding attivi

Permette di legare una proprietà dell'oggetto a un tag (sezione **Binding attivi**). Il valore è il nome del tag,
copiato così com'è, oppure una specifica con scala lineare o espressione (`BindingSpec`, `types/index.ts`):

```yaml
bindings:
  fill: "tag_colore"          # il colore è il valore del tag
  opacity:                    # 0..100 del tag → 0..1 dell'opacità
    tag: livello
    in_min: 0
    in_max: 100
    out_min: 0
    out_max: 1                # clamp: true per default
  rotation:
    expr: "{motore.giri} > 0 ? 45 : 0"   # un'espressione al posto della scala
```

Le espressioni (`editor/src/expr/engine.ts`) citano i tag fra graffe (`{tag.id}`) e hanno aritmetica,
confronti, ternario e funzioni. `tag` ed `expr` si escludono.

### Bad e dato vecchio

| Proprietà | Descrizione |
|-----------|-------------|
| `bad_value_style` | Dalla 2.28.0-dev.7 un valore Bad si vede **di default** su tutti gli oggetti con un tag: l'oggetto diventa grigio e un «?» bianco su un cerchio scuro sta nell'angolo in alto a sinistra. `none` lo toglie. `gray`, la scelta di prima, vale come il default. Su un led e in una tabella il Bad non è più rosso: il rosso è dell'allarme |
| `stale_after_s` | Se l'ultimo aggiornamento del tag è più vecchio di N secondi, l'oggetto si attenua ed è marcato ⌛ |

### Angoli, bordi e testi interni

Dalla 2.28.0. Questi campi servono allo [stile degli oggetti](04_editor_guide.md#lo-stile-degli-oggetti) del
progetto, e li puoi scrivere anche a mano su un oggetto. Un campo scritto sull'oggetto vince sullo stile.

| Proprietà | Oggetti | Descrizione |
|---|---|---|
| `corner_radius` | `kpi_tile`, `table`, `data_log`, `recipe_panel`, `alarm_history`, `trend`, `bar_chart`, `pie_chart`, `xy_plot`, `progress_bar` | Raggio degli angoli del riquadro, in px («Raggio angoli»). Assente: il raggio di prima. Il web e il pannello LVGL disegnano lo stesso raggio |
| `corner_radius`, `stroke`, `stroke_width` | `button` | Gli angoli e il bordo del pulsante: vedi [Pulsante](#pulsante-button) |

**I testi dentro gli oggetti seguono il loro fondo.** Il fondo che l'oggetto disegna decide il colore dei suoi testi:
su un fondo chiaro (luminanza oltre 0,5) il testo è scuro; su un fondo scuro il testo resta chiaro, come prima. Un
oggetto senza fondo segue il tono della pagina. La regola vale sul web e sul pannello LVGL per 14 tipi: `table`,
`data_log`, `recipe_panel`, `alarm_history`, `alarm_bell`, `kpi_tile`, `trend`, `bar_chart`, `pie_chart`,
`setpoint`, `lang_selector`, `energy_view`, e le etichette di `pipe` e `slider`. I colori che hanno un significato
(verde, rosso, giallo) non cambiano.

---

← [Indice](MAIN.md) | [← Editor](04_editor_guide.md) | [Successivo → Protocolli](06_protocols.md) →
