← [Indice](MAIN.md) | [← Allarmi](07_alarms.md) | [Successivo → Autenticazione](09_auth_rbac.md) →

---

# 08 — Historian e Trend

> Come ClearHMI registra i valori dei tag nel tempo, dove li tiene, come si leggono nei trend, via API e in CSV. Per chi
> configura lo storico di un impianto.
>
> Misurato sul codice il 20-10-2026.

ClearHMI include un sistema historian integrato che registra i valori dei tag nel tempo
e li rende disponibili per analisi e visualizzazione.

---

## Architettura historian

```
Tag update (da plugin PLC)
        │
        ▼
        ├──► Ring buffer in-memory (ultimi N campioni per ogni tag)
        │
        ▼
   history: true?  banda morta?  intervallo minimo?
        │ sì
        ▼
  Datastore su disco
  (SQLite del progetto: history/historian.db, oppure PostgreSQL)
```

Il ring buffer garantisce bassa latenza per il trend; una richiesta più vecchia del ring si legge dal disco. Su disco
scrive solo il datastore, per i tag con `history: true` e con i loro filtri (`hmi-historian/src/lib.rs`). I trend
dal vivo si aggiornano dal WebSocket dei tag (`/ws/tags`), non da un canale dello storico.

### Il formato del file (dal 03-10-2026)

`history/historian.db` tiene il nome di ogni tag una volta sola (tabella `tag_storico`) e i campioni in
`campioni (tag_id, ts_ms, tipo, valore, qualita)`: il valore col suo tipo (booleano, intero esatto, reale, testo, o
JSON per array e strutture), la qualità come numero (0 Good, 1 Uncertain, 2 Bad). Occupa circa la metà del formato
di prima (CasaDemo: 36 → 18 MB; la copia da 7 milioni di righe 547 → 227 MB). Un file del formato di prima si
converte da solo alla prima apertura, **in sottofondo**: il runtime parte subito, registra già nel formato nuovo, e un
thread sposta le righe vecchie a lotti (una transazione ciascuno: se il pannello si spegne a metà, riprende da lì),
poi compatta. Finché non ha finito — un minuto o due per un milione di righe — i trend mostrano il passato in parte. La vista `samples (tag, ts_ms, value, quality)` rifà la
forma di prima per chi legge il file con `sqlite3`. Un pannello aggiornato a questa versione e poi riportato alla
precedente con «Torna alla …» riprende lo storico dall'istantanea presa prima dell'aggiornamento (HOWTO §21): la
versione di prima non sa leggere il formato nuovo.

### Backup e storico

I backup automatici (ogni N minuti) **non** contengono lo storico: lo copiavano intero a ogni giro (CasaDemo: 7
backup, 3,8 GB). «Crea backup» lo contiene, copiato in modo coerente anche mentre il runtime registra, e senza le
copie `historian-prima-della-pulizia-*`. Ripristinare un backup senza storico lascia lo storico com'è.

### Un tag rinominato (dal 27-11-2026)

«Rinomina ovunque» porta lo storico al nome nuovo. Il runtime scrive la rinomina in `project.yaml`:

```yaml
tag_renames:
  - { id: "…", from: "Temperatura", to: "TempMandata" }
```

All'apertura del progetto il runtime applica ogni voce una volta sola, anche sul pannello dopo il deploy. Se il nome
nuovo ha già dei campioni, i campioni si fondono; alla stessa ora resta quello del nome nuovo. Per un tag rinominato a
mano, la scheda Datastore mostra il nome vecchio fra i tag orfani, con «Assegna a un tag…».

---

## Configurazione campionamento

Ogni tag definisce la propria strategia di campionamento:

```yaml
tags:
  - id: pressione
    description: "Pressione impianto"
    data_type: float
    history: true              # abilita la storicizzazione
    history_deadband: 0.1      # varia solo se cambia di > 0.1
    history_min_interval_ms: 1000  # max 1 campione al secondo
    datastore_id: "default"    # datastore di destinazione (opzionale)
```

### Modalità di campionamento

| Modalità | Configurazione | Descrizione |
|----------|---------------|-------------|
| **Deadband** | `history_deadband > 0` | Campiona solo se il valore cambia di più di `deadband` |
| **On-change** | `history_deadband: 0` o assente | Campiona ad ogni cambiamento |
| **Intervallo minimo** | `history_min_interval_ms` | **Al massimo** un campione ogni N ms |

Combinando `deadband` e `min_interval_ms` si ottiene: campiona se il valore cambia abbastanza,
ma non più spesso di N ms. Non c'è un campionamento periodico: un valore fermo non scrive righe nuove.

---

## Datastores

ClearHMI supporta più datastores configurabili per tag diversi:

```yaml
datastores:
  - id: default
    label: "Storico principale"
    backend:
      kind: sqlite
      path: "history/historian.db"   # il predefinito; relativo alla cartella del progetto
    retention_rows: 1000000  # max righe per tag
    retention_days: 365      # max giorni
```

| Backend | Stato |
|---|---|
| `sqlite` | completo: il file del progetto, il predefinito |
| `postgres` | completo (anche TimescaleDB): `host`, `port`, `database`, `username`, `password`, `ssl_mode` (`disable`/`prefer`/`require`), `schema` |
| `odbc` | uno stub: risponde «non compilato» finché non c'è un caso concreto (`odbc_backend.rs`) |

### La ritenzione automatica (dal 20-10-2026)

`retention_rows` e `retention_days` si applicano **ogni notte**, all'ora del progetto (`ritenzione_ora`, `"HH:MM"`
nell'ora locale del dispositivo; assente = 03:00). Si imposta in **Configurazione → Dati → Datastore →
«Ritenzione automatica»**.

- **Prima i giorni, poi le righe**: si tolgono i campioni più vecchi di `retention_days`, poi per ogni tag quelli
  oltre i `retention_rows` più recenti.
- **Il primo giro aspetta una conferma**, datastore per datastore. Finché manca, la scheda dice all'Admin quante
  righe e quanti MB cancellerà, e la testata lo segnala fra gli avvisi. Dopo la conferma il giro è automatico. Se un
  limite diventa **più stretto** (365 giorni portati a 30, un limite che prima non c'era), la conferma decade e si
  richiede: è un altro primo giro.
- **VACUUM** solo quando il giro ha cancellato almeno il **10 %** delle righe: su SQLite un `DELETE` non restituisce
  spazio su disco, e il VACUUM riscrive il file e blocca le scritture per il tempo che serve.
- **Il giro è dovuto** quando l'ora di oggi è passata e l'ultimo giro è di prima: una conferma data la sera pulisce
  stanotte, non subito; un pannello spento all'ora del giro recupera alla prima accensione del giorno; non si pulisce
  mai due volte nello stesso giorno. La prima volta che un runtime vede il progetto segna «adesso» e non pulisce.
- **Quanto costa l'anteprima**: si conta quando l'Admin apre la scheda, sugli indici; su 6 milioni di righe (243 MB)
  0,6 s su un PC x86, di più su un pannello. Finché conta, le scritture dello storico aspettano.
- **Nel cloud** il container di progetto è spento quando nessuno lavora: il giro avviene alla prima apertura dopo
  l'ora, non all'ora esatta.
- Lo stato (ultimo giro, conferme) sta in `history/ritenzione.json`, fuori da git e dal deploy: la conferma vale per
  lo storico del dispositivo che lo cancellerà. Con un pannello collegato, la scheda ne mostra lo stato **coi suoi
  numeri**.
- Nell'audit: `datastore.ritenzione_confermata`, `datastore.ritenzione_auto` (righe cancellate, VACUUM),
  `datastore.purge` per la pulizia a mano.

Il ring in memoria ha sempre il suo tetto per tag, indipendente da questi limiti.

Riferimenti: `hmi-historian/src/ritenzione.rs` (anteprima, «è dovuto?», conferma), `hmi-web/src/ritenzione.rs`
(stato, giro, rotte), il task in `runtime/src/main.rs`.

---

## Trend interattivo

Il widget **Trend** visualizza la storia di uno o più tag in un grafico Canvas 2D.

### Operazioni di navigazione

| Azione | Risultato |
|--------|-----------|
| **Tocco o clic** | Ferma la finestra dei valori in quell'istante. Un tocco sulla sua linea la chiude, uno lontano la sposta. Col dito la linea si prende entro il lato dei pulsanti |
| **Trascina col dito** | Legge i valori; al rilascio la finestra resta dove si alza il dito |
| **Tieni il dito 500 ms e trascina**, o **trascina col mouse** | Seleziona un intervallo e lo ingrandisce; la finestra fissa resta. Col dito lo zoom è solo nel tempo finché il riquadro è più basso di un quarto del grafico |
| **Trascina dentro uno zoom** | Sposta il grafico nel tempo, mai oltre l'adesso. Col mouse, **Shift+trascina** fa un altro zoom; col dito, tieni 500 ms e trascina |
| **↶** | Torna allo zoom prima: dopo due zoom, due ↶ tornano alla finestra di partenza |
| **⟲** | Torna alla diretta: toglie tutti gli zoom e anche lo spostamento di ◀/▶. Si vede quando la vista non è in diretta |
| **◀/▶** | Spostano la finestra nel passato e indietro, solo senza zoom |
| **⤢** | Apre la vista espansa |
| **CSV** | Scarica i dati della finestra visibile |

I pulsanti crescono col trend: il lato è il 10 % del lato minore, fra 28 e 48 px, e si cambia col campo
`trend_button_pct` («Pulsanti (% del lato minore)» nella sezione Scala). ⤢ sta nella stessa fila, a destra.

I valori della finestra hanno i decimali e l'unità del tag di ogni traccia; con una traccia sola anche il valore
attuale in alto a destra (dal 12-12-2026). Il pannello li riceve dal server nella pagina composta.

### Vista espansa

La vista espansa offre:
- Canvas a schermo intero
- Asse X con timestamp leggibili
- Asse Y con range auto o configurato
- Multi-serie (tag principale + tag extra in overlay)
- Legenda interattiva (click per nascondere/mostrare serie)
- Preset di tempo: Diretta, 1 h, 8 h, 24 h, 7 giorni, Tutto, e un intervallo «dal … al …» (`TrendExpanded.tsx`).
  Dall'11-12-2026 un preset come «1 h» resta in diretta e si aggiorna da solo, come sul pannello; ◀/▶ della barra
  spostano la sua finestra. Uno zoom, ↶ e ⟲ funzionano come nel riquadro; ⟲ tiene il preset scelto, tranne «Tutto» e
  «dal … al …», che tornano a «Diretta»
- I marker di misura, al posto della finestra dei valori e dei vecchi cursori A/B (dal 12-12-2026)

Con la vista espansa aperta, le animazioni della pagina sotto (lampeggi, rotazioni, flusso nei tubi) si fermano, e
ripartono alla chiusura: la vista copre la pagina, e il pannello non deve ridisegnarla. Una mossa del dito o del
mouse sul grafico ridisegna solo la linea e la finestra dei valori sopra una copia del grafico; le tracce si
ridisegnano quando arrivano dati nuovi o cambia la vista (dal 12-12-2026).

### Marker di misura

Nella vista espansa del web un tocco sul grafico mette un marker: una linea tratteggiata con l'etichetta «M1», «M2», …
Le regole:

1. Un tocco mette un marker; il numero è il successivo.
2. Oltre il massimo sparisce il marker più vecchio. Il massimo è il campo `trend_max_markers`, da 2 a 6 (default 2),
   nella sottosezione «Marker di misura» della sezione Scala.
3. Un tocco su un marker lo toglie. Col dito vale il lato dei pulsanti, come per la linea dei valori.
4. «Pulisci marker» li toglie tutti; il marker dopo è di nuovo M1.

Sotto il grafico, **«da»** e **«a»** scelgono la coppia. Dopo ogni marker nuovo la coppia sono gli ultimi due marker.
I due marker della coppia sono ambra, gli altri grigi, e l'intervallo fra i due è ombreggiato. Le misure vanno
**sempre dal marker prima a quello dopo**, in qualunque ordine li nominano «da» e «a»: l'intestazione lo dice
(«M2 → M1 · Δt 10m»).

La tabella ha una riga per ogni traccia visibile; una traccia nascosta esce dalla tabella. Le colonne:

| Colonna | Cosa dice |
|---|---|
| M*n* e M*m* | Il valore in vigore ai due marker, con l'unità e i decimali del tag |
| Δ | Il valore dopo meno il valore prima |
| Min, Max, Media | Sull'intervallo; la media è pesata sul tempo |
| Integrale | Il valore per le ore: W → Wh (e kWh, MWh), una portata «/h», «/min», «/s» → la quantità, le altre unità «unità·h» |
| Pendenza | Δ all'ora |
| Acceso, Commutazioni | Solo se c'è una traccia on/off: il tempo acceso (con la percentuale) e quante volte cambia |

Una traccia on/off ha «—» nelle colonne dei numeri. Le misure vengono dal server
([`GET /api/history/measures`](#get-apihistorymeasures)), dai campioni veri dell'intervallo: un gateway più vecchio
non le calcola, e la riga sotto il grafico lo dice.

**Sul pannello LVGL** (dal 18-10-2026) il trend ha lo stesso ⤢ nell'angolo in alto a destra: il grafico copre tutto
lo schermo e in basso compaiono i preset di tempo — Diretta (la finestra del progetto), 1 h, 8 h, 24 h, 7 giorni. Un
secondo tocco su ⤢ lo rimette nel suo riquadro, con la finestra del progetto. «Tutto» e «personalizzato» restano del
web, perché vogliono un calendario.

**Le medie dei secchi** (finestre oltre 15 minuti) si calcolano su tutti i campioni dell'intervallo. Fino al 18-10-2026
si calcolavano dopo averne scartata una parte a passo fisso, e la parte recente, densa, «oscillava» rispetto a quella
più vecchia letta dal disco.

---

## Dati storici via API

### GET /api/history/:tag

```bash
TOKEN=$(curl -sk -X POST https://localhost:7443/api/auth/login \
  -H 'Content-Type: application/json' \
  -d "{\"username\":\"admin\",\"password\":\"$HMI_ADMIN_PASSWORD\"}" | jq -r .token)

# Ultimi 100 campioni
curl -k -H "Authorization: Bearer $TOKEN" \
  "https://localhost:7443/api/history/pressione?limit=100"

# Finestra temporale specifica
curl -k -H "Authorization: Bearer $TOKEN" \
  "https://localhost:7443/api/history/pressione?from_ms=1735000000000&to_ms=1735600000000"
```

**Risposta**:
```json
[
  { "ts_ms": 1735600000000, "value": 9.8, "quality": "Good" },
  { "ts_ms": 1735600001000, "value": 9.9, "quality": "Good" },
  ...
]
```

### GET /api/history/:tag/stats

Statistiche aggregate (min, max, media, deviazione standard):

```bash
curl -k -H "Authorization: Bearer $TOKEN" \
  "https://localhost:7443/api/history/pressione/stats?from_ms=1735000000000"
```

**Risposta**:
```json
{
  "tag": "pressione",
  "count": 86400,
  "min": 8.1,
  "max": 12.3,
  "avg": 9.7,
  "stddev": 0.8,
  "first_ts": 1735000000000,
  "last_ts": 1735600000000
}
```

### GET /api/history/measures

Le misure fra due istanti, per i [marker del trend](#marker-di-misura) (dal 12-12-2026). Si calcolano
dai campioni veri dell'intervallo, non dai secchi del grafico: il web e il pannello danno gli stessi numeri.

```bash
curl -k -H "Authorization: Bearer $TOKEN" \
  "https://localhost:7443/api/history/measures?tags=potenza,pompa&from_ms=1735000000000&to_ms=1735001800000"
```

**Risposta** (un elemento per tag, al più 16 tag; `to_ms` si ferma all'adesso):
```json
{
  "from_ms": 1735000000000,
  "to_ms": 1735001800000,
  "measures": [
    { "tag": "potenza", "boolean": false, "samples": 4, "covered_ms": 1800000,
      "value_from": 1200.0, "value_to": 1200.0, "delta": 0.0, "min": 1200.0, "max": 1200.0, "mean": 1200.0,
      "integral_h": 600.0, "slope_per_h": 0.0, "on_ms": null, "switches": null },
    { "tag": "pompa", "boolean": true, "samples": 7, "covered_ms": 1800000,
      "value_from": 0.0, "value_to": 1.0, "delta": null, "min": 0.0, "max": 1.0, "mean": 0.5,
      "integral_h": null, "slope_per_h": null, "on_ms": 900000, "switches": 3 }
  ]
}
```

Le regole:
- un valore vale fino al campione dopo, al più 11 minuti (il battito dello storico più un minuto); l'ultimo vale
  fino a `to_ms`, con lo stesso limite. `value_from` e `value_to` sono i valori in vigore ai due istanti;
- un campione Bad chiude il valore prima e lascia un buco; un campione Uncertain conta come buono; un testo non conta;
- `mean` e `integral_h` sono pesati sul tempo. `integral_h` è il valore per le ore: 1200 W per mezz'ora danno 600
  (Wh). `slope_per_h` è `delta` diviso per le ore;
- una traccia è on/off (`boolean`) se tutti i campioni buoni sono booleani: allora `on_ms` e `switches`, e niente
  `delta`, `integral_h` e `slope_per_h`;
- `null` è un valore che non c'è: un buco a un istante, o nessun campione.

Un runtime più vecchio legge la rotta come lo storico di un tag «measures» e risponde `[]`.

---

## Export CSV

Dal pulsante **CSV** di un trend (anche nella vista espansa), oppure da **Configurazione → Dati → Datastore**:

1. Scegli il tag (o più tag)
2. Imposta il range temporale
3. Scarica il file `.csv`

L'API è `GET /api/history/export?tags=a,b&from_ms=&to_ms=`. Formato CSV:
```
ts_ms,ts_iso,tag_id,value,quality
1735600000000,2026-01-01T10:00:00.000Z,pressione,9.8,Good
1735600001000,2026-01-01T10:00:01.000Z,pressione,9.9,Good
```

Un valore composto (array o struttura) esce come JSON fra virgolette.

**Lo storico di un pannello** (dal 18-10-2026): il pannello non ha dove salvare un file. Con l'IDE collegato al
dispositivo, **Configurazione → Istanza → Device → Storico del dispositivo (CSV)**: scegli uno dei trend delle pagine e
un intervallo (ultima ora, 8 ore, 24 ore, 7 giorni), e il CSV arriva dal pannello, con i suoi dati
(`/api/remote/history/export`).

---

## Backfill OPC-UA

Per tag da sorgenti OPC-UA che supportano dati storici,
attiva l'opzione `opcua_backfill: true` nel widget Trend:

```yaml
# proprietà del widget trend
opcua_backfill: true
```

Al mount del widget, ClearHMI interroga il server OPC-UA per i dati storici
nel range della finestra temporale corrente, completando i vuoti nel
buffer locale.

---

## Monitoraggio datastore

**Configurazione → Dati → Datastore → [nome]** mostra:
- Numero di tag con storia
- Numero totale di campioni
- Timestamp primo e ultimo campione
- Dimensione database su disco
- Stato connessione

```bash
# Via API
curl -k -H "Authorization: Bearer $TOKEN" \
  "https://localhost:7443/api/datastores/default/stats"
```

---

← [Indice](MAIN.md) | [← Allarmi](07_alarms.md) | [Successivo → Autenticazione](09_auth_rbac.md) →
