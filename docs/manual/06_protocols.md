← [Indice](MAIN.md) | [← Widget](05_widget_reference.md) | [Successivo → Allarmi](07_alarms.md) →

---

# 06 — Protocolli di Comunicazione

> Le sorgenti di dati del campo, protocollo per protocollo: la configurazione YAML, i parametri, la sicurezza. Per
> chi collega ClearHMI a PLC, broker e server. Dove passano le connessioni e cosa aprire sul firewall sta nel
> [capitolo 18, §5.6](18_container_e_comunicazione.md#56-il-campo).
>
> Misurato sul codice il 20-10-2026.

ClearHMI si connette ai dispositivi industriali tramite plugin di protocollo configurabili.
Ogni sorgente dati è definita nel `project.yaml` e configurabile dall'interfaccia
**Configurazione → Progetto → Protocolli**.

---

## Dove girano le sorgenti e le scoperte

Le sorgenti, le scoperte (sfoglia del broker MQTT, sfoglia OPC-UA, rilevamento Euromap, sfoglia di Home
Assistant), i certificati OPC-UA e la prova di un datastore **le fa chi vede l'impianto**:

- **IDE in locale, senza pannello collegato**: la macchina dell'IDE, come sempre.
- **Con un pannello collegato** (Configurazione → Istanza → Device): il pannello. L'IDE gli manda la richiesta
  con i segreti presi dal **proprio** progetto, quindi funziona anche se il progetto non è ancora stato
  distribuito.
- **Nel cloud**: le sorgenti **non partono** nel container del progetto, perché il VPS l'impianto non lo vede.
  Valori vivi, scoperte e comandi passano dal pannello collegato. Il pannello del progetto si ricorda: alla
  riapertura l'IDE si ricollega da solo, e «Disconnetti» lo fa dimenticare. Senza pannello, una scoperta lo
  dice invece di cercare a vuoto.

Un pannello con una versione precedente risponde «senza questa funzione: aggiornalo».

## Modbus TCP

Connessione a PLC con interfaccia Ethernet tramite protocollo Modbus TCP (porta 502 default).

### Bus e dispositivi (dal 04-10-2026)

Una sorgente Modbus è un **bus**: per TCP un indirizzo, per RTU una porta seriale. Dentro ci sono i **dispositivi**
(`devices`), uno per unit id, e dentro ogni dispositivo le sue mappature. Un gateway Modbus TCP con più apparecchi
dietro, o una linea RS-485 con più slave, è **una** sorgente con più dispositivi: la connessione si apre una volta e i
dispositivi si interrogano a turno, ognuno col suo intervallo, ordine di parole/byte e timeout.

Nell'IDE: Configurazione → Progetto → Protocolli → il bus → i suoi dispositivi, nell'albero a sinistra. La card del bus ha la
connessione, l'intervallo predefinito e l'elenco dei dispositivi («+ Aggiungi dispositivo» prende il primo unit id
libero); la card del dispositivo ha unit id, nome, ordine, intervallo (vuoto = quello del bus), timeout e mappature.

**Un indirizzo TCP con un dispositivo solo è il dispositivo** (dal 25-10-2026). Nel caso normale — un modulo, un IP —
il livello bus non si vede: nell'albero la sorgente non ha figli, e la sua card ha insieme connessione e dispositivo
(unit id, nome, mappature). Sotto c'è **«+ Un altro dispositivo dietro questo indirizzo (gateway)»**: con un secondo
unit id il bus torna un livello, coi dispositivi sotto. Nel progetto non cambia niente: `devices` c'è sempre. Una
sorgente Modbus TCP nuova nasce senza dispositivi, e il primo arriva da «+ Aggiungi dispositivo» o «Dal catalogo». Su
RTU il bus è la porta seriale e resta sempre visibile.

**Stato**: un pallino accanto al bus e a ogni dispositivo, nell'albero e nelle card — verde risponde, ambra risponde ma
qualche registro dà errore, rosso non risponde (il motivo nel tooltip), grigio non attivo (sorgente ferma, mai
collegata o non ancora salvata). È lo stato visto dal runtime con cui l'IDE parla.

**I valori dal vivo, prima dei tag** (dal 05-12-2026). Nelle mappature di un dispositivo la colonna
**«Valore»** dice cosa c'è adesso in ogni registro, letto ogni 2 secondi, anche prima di salvare e anche se i tag non
esistono ancora: serve a riconoscere le variabili giuste e a togliere le altre con la ✕. Verde = letto, ✕ rosso = il
dispositivo ha risposto con un errore (il motivo nel tooltip); sopra la tabella, «Non letto: …» quando non si legge
tutto il dispositivo (porta, connessione, nessun pannello collegato). **«⏸ Ferma lettura»** smette di interrogare il
dispositivo; **«▶ Leggi dal vivo»** riprende. Legge il runtime che vede il campo: dal cloud il **pannello
collegato**. Se il bus gira già, la lettura passa dalla sua connessione, fra un giro e l'altro (la seriale non si apre
due volte); un bus nuovo si legge con una connessione temporanea. La lettura non scrive nessun tag.

**Il tag della riga** (dal 09-12-2026). Ogni riga delle mappature ha la **descrizione** e lo **storico** del suo tag, e
due pulsanti accanto alla ✕: **⚙** apre le proprietà (tipo, decimali, unità, scala raw→eng, etichette dei valori),
**λ** l'espressione. Sono gli stessi pannelli della vista Tags e cambiano lo stesso tag: la modifica si vede subito
anche nella vista Tags, e il Save la scrive con il resto.

- **Un tag che esiste già**: la riga lo cambia.
- **Un nome nuovo**: la riga prepara il tag, che nasce al Save col tipo del ＋.
- **Una foglia di una struttura** (per esempio `pompa1.temperatura`): ⚙ e la descrizione cambiano il **membro del
  tipo**, quindi tutte le variabili di quel tipo. Il pannello dice quante sono. Lo storico vale solo per quella foglia.
  λ non c'è: un membro non ha espressione.
- λ su una variabile che il dispositivo scrive dà un avviso: il driver e l'espressione scrivono lo stesso valore.

La colonna **«Valore»** mostra **il tag** quando esiste e il runtime lo manda, col colore della qualità (verde buono,
ambra incerto, rosso Bad), con i decimali, l'unità e le etichette scelte nella riga. Negli altri casi (tag nuovo, tag
non ancora sul pannello, scala o tipo cambiati e non salvati) mostra **in corsivo un'anteprima**: il valore letto con
la scala e il tipo della riga. Al Save il tag nasce (o cambia) e la colonna passa al tag, con lo stesso valore.

**La colonna «Variabile»** è larga quanto il nome più lungo: i nomi non si tagliano.

**Il formato di prima** (`unit_id`, `ordine` e `registers` sulla sorgente, senza `devices`) si legge ancora come un bus
con un dispositivo; l'IDE lo riscrive nel formato nuovo alla prima modifica di un dispositivo. Con `devices` presenti, i
campi di prima sono ignorati (il validatore lo segnala).

### Il catalogo dei dispositivi

Dentro un bus, **«+ Dal catalogo…»** aggiunge un dispositivo completo e già configurato. Dal 05-12-2026 il dispositivo
va nella **bozza**, con tutte le righe dei gruppi scelti e i loro valori dal vivo: si tolgono con la ✕ le righe che non
servono, e al **Save** nascono il tipo e la variabile **con le sole righe rimaste** (un gruppo senza righe non entra
nel tipo), poi il bus. Prima del Save non esiste niente: togliere il dispositivo, o tutte le sue righe, non lascia
tipi né variabili. Si sceglie il modello (con la
sua icona), l'unit id, il nome della variabile e i gruppi di registri da leggere. La finestra mostra **solo i modelli
che quel bus raggiunge** (dal 25-10-2026, `modbus.trasporto` nei file del catalogo): un MCM280X parla solo TCP, un
ATR121 solo RTU, e un modello messo sul bus sbagliato è un errore di validazione. Nascono dei **tipi annidati** per il modello — un sotto-tipo per gruppo (`pixsys_mcm260x_9ad__ingressi`) e il tipo
della variabile con un membro per gruppo scelto, così le variabili si leggono `mcm260x_9ad.ingressi.di1`,
`mcm260x_9ad.diagnostica.errore_fram` — e, prima di queste righe, nascevano un **tipo** per il modello
(tutti i suoi registri, i bit delle word come membri vero/falso, unità e decimali), una **variabile** istanza di quel
tipo e il **dispositivo** del bus con le mappature, l'ordine dei byte e il timeout del modello. Un secondo dispositivo
dello stesso modello riusa il tipo. Tipo e variabile si salvano subito; il dispositivo si salva coi Protocolli.

**Lo storico dal catalogo** (dal 18-12-2026). Il catalogo dice quali gruppi vanno nello storico: `"history": true` sui
registri del gruppo. Per gli inverter il gruppo `main` sì, `diagnostics` no. La finestra scrive «· storico» accanto a
quei gruppi. La scelta va sulla **variabile**, una voce di `member_history` per ogni foglia, e la radice resta con lo
storico spento. Il tipo non cambia: le altre variabili dello stesso tipo restano come sono. Ogni foglia si cambia nella
sua riga del dispositivo o nella scheda Variabili. Con «Riprendi …» lo storico arriva solo sulle foglie dei gruppi
nuovi, e le scelte già fatte restano. Una variabile con lo storico acceso sulla radice non riceve voci.

**La configurazione del modulo** (dal 25-10-2026). Un dispositivo nato dal catalogo, se il suo modello ha parametri di
configurazione (tipo di sonda di ogni ingresso, unità, tipo di uscita, modo degli encoder…), ha nella card la sezione
**«Configurazione del modulo»**: per ogni parametro si sceglie il valore che il progetto vuole, oppure «— non gestito —»
per lasciarlo com'è sul modulo. A ogni collegamento, alla prima risposta del dispositivo, il runtime **legge** quei
parametri e **scrive solo quelli diversi**: vince il progetto, e un modulo sostituito o resettato torna configurato da
solo. Sugli MCM260X la scrittura va nell'area che salva in memoria dopo 10 secondi (4001-4100) invece che a ogni
scrittura, per non consumarla. Il log del runtime dice cosa ha cambiato («setup del modulo — tipo_sensore_ai1 da 0 a
12») e cosa il modulo ha rifiutato. Indirizzo, baud e parità non si offrono: cambiati dal progetto, il runtime perderebbe
il modulo. Nel YAML è `devices[].setup: [{nome, indirizzo, valore, indirizzo_scrittura}]`, completo: il runtime non
legge il catalogo. Dal 17-12-2026 la sezione legge i valori del modulo all'apertura, **«Applica ora»** li scrive senza
riavvio, e la **«Messa in servizio…»** scrive indirizzo, baud e parità: vedi il
[T04 §5](T04_modbus.md#5-un-modulo-dal-catalogo-configurazione-e-messa-in-servizio).

**Eliminare un dispositivo** salvato chiede cosa fare delle sue variabili: «Dispositivo e variabili» toglie anche le
variabili che nessun altro mappa (e i tipi rimasti senza istanze); «Solo il dispositivo» le tiene, e un dispositivo nuovo
dello stesso modello le riprende dal catalogo scegliendo **«Riprendi …»** al posto di «Variabile nuova»: grafici,
allarmi e storico che le usano restano agganciati.

**Inverter** (dal 02-11-2026): ZCS Azzurro 1PH HYD3000–6000 ZSS e Sofar HYD 3000–6000-ES, dalla definizione
della comunità solarman (Apache-2.0), con i nomi del vocabolario canonico (`catalogo/canonico/inverter.json`) nel
gruppo `main` e i punti grezzi in `diagnostics`. Su un bus senza dispositivi il modello imposta da sé trasporto,
porta, pausa e tentativi.

Oggi il catalogo ha anche i Pixsys ATR121/142/144/244, STR551/561/571, MCM260X nelle sei varianti (1AD, 2AD, 3AD, 4AD,
5AD, 9AD, ognuna coi suoi I/O), MCM280X, DRR245/460, dalla mappa dei registri
fornita da Pixsys — **da verificare sul manuale di ogni prodotto** (i decimali `Dec.P` in particolare: la scala
proposta è 0.1). I file stanno in `catalogo/dispositivi/` e si leggono a ogni apertura: correggerli o aggiungerne è
spiegato in `docs/HOWTO.md`, capitolo 22.

### I trasporti: MBAP, RTU su TCP, Solarman V5 (dal 02-11-2026)

`trasporto` dice come viaggiano le richieste sul socket:

| `trasporto` | Quando |
|---|---|
| `mbap` (predefinito) | Modbus TCP vero e proprio: PLC, gateway, moduli |
| `rtu_su_tcp` | trama RTU nuda nel socket: convertitori seriale/Ethernet in modo «trasparente» |
| `solarman_v5` | chiavette Wi-Fi Solarman degli inverter (porta 8899); vuole `seriale_logger`, il numero di serie della chiavetta |

Per i dispositivi lenti o fragili: `pausa_ms` è la pausa minima fra due richieste, `tentativi` quante volte si
riprova una lettura arrivata rotta (le scritture non si ripetono mai). Con Solarman e i tentativi accesi, una lettura
senza risposta a metà del timeout si rimanda una volta. `diagnostica: true` pubblica tre contatori,
`<sorgente>.diagnostics.timeouts`, `.bad_replies` e `.implausible`, utili per un allarme. Una guida passo per
passo è in `docs/HOWTO.md`, capitolo 31.

### Blocchi, limiti e testi (dal 02-11-2026)

- **`blocchi`** sul dispositivo: `[{area, da, a, ogni}]`. Ogni giro legge i blocchi una volta sola (al massimo 125
  registri o 2000 bit) e le mappature che ci cadono dentro si servono da lì: un inverter da 80 punti sono 2
  richieste invece di 80. `ogni: 6` legge il blocco un giro su sei, per i parametri che non cambiano.
- **`min`/`max`** su una mappatura: un valore fuori è **Bad** e non entra nello storico come buono.
- **`testi`** su una mappatura: `{modo: valore | bit, voci: {0: standby, 2: running}}`. Il tag (stringa) porta il
  testo del valore, o l'elenco dei bit accesi separati da «; » (i registri di guasto). Le chiavi si possono
  scrivere anche fra virgolette.

### Configurazione YAML

```yaml
sources:
  - kind: modbus_tcp
    id: gateway1
    host: "10.0.1.100"
    port: 502
    poll_interval_ms: 500      # predefinito per i dispositivi
    devices:
      - unit_id: 1
        nome: pompa
        registers:
          - tag: pompa.pressione
            address: 0          # Holding register (40001 in notazione Modicon = indirizzo 0)
            scale: 0.1          # Moltiplica il valore grezzo (tipi storici)
      - unit_id: 2
        nome: inverter
        ordine: cdab            # questo dispositivo mette la parola bassa prima
        poll_interval_ms: 200   # il suo intervallo
        timeout_ms: 1000        # default 3000
        registers:
          - tag: inverter.velocita
            address: 10
```

### Parametri

| Parametro | Descrizione | Default |
|-----------|-------------|---------|
| `host` | IP o hostname del PLC o del gateway | — |
| `port` | Porta TCP | `502` |
| `poll_interval_ms` | Intervallo di polling predefinito dei dispositivi | `1000` |
| `devices[]` | I dispositivi sul bus | — |
| `host_tag` | Un tag stringa con l'indirizzo. Quando ha un valore vince su `host`; quando cambia, la sessione si chiude e riparte sul nuovo indirizzo entro 500 ms (dal 09-12-2026) | — |
| `reconnect_max_s` | L'attesa più lunga fra due tentativi di riconnessione, in secondi. Per un dispositivo che si spegne e si riaccende: 1-2 s (dal 09-12-2026) | cresce fino a 30 s |
| `enabled` | `false` = la sorgente resta nel progetto ma non parte. Nell'IDE è l'interruttore «Attiva» nella testata della card (dal 21-11-2026) | `true` |
| `tolerance_rounds` | I giri senza risposta che un tag sopporta prima di diventare `Bad`. Nel frattempo tiene l'ultimo valore, Incerto (dal 21-11-2026) | `0` |
| `expected_absence` | Quando i dispositivi possono tacere per natura: un tag bool, una fascia oraria, o tutti e due (dal 18-12-2026). Vedi sotto | — |

### Parametri del dispositivo

| Parametro | Descrizione | Default |
|-----------|-------------|---------|
| `unit_id` | Indirizzo Modbus (1-247), unico nel bus | `1` |
| `nome` | Etichetta libera | — |
| `modello` | Da dove viene il dispositivo (`marca/prodotto@versione`); lo riempirà il catalogo dei dispositivi noti | — |
| `ordine` | Ordine di parole/byte (vedi sotto) | `abcd` |
| `poll_interval_ms` | Intervallo di questo dispositivo | quello del bus |
| `timeout_ms` | Attesa massima di una risposta | `3000` |
| `registers[]` | Mappature registro→tag | — |

### Mapping registri

| Campo | Descrizione |
|-------|-------------|
| `tag` | ID tag ClearHMI: un tag, una **foglia** (`m1.velocita`) o la **radice** di un'istanza (`m1`) |
| `area` | `holding` (default, FC3/FC6/FC16), `input` (FC4, sola lettura), `coil` (FC1/FC5/FC15, bit), `discrete` (FC2, bit, sola lettura) |
| `address` | Indirizzo di partenza (0-based) |
| `scale` | Per i tipi storici, o con un `formato`: valore_tag = valore_raw × scale |
| `formato` | Il tipo **sul filo** (`i16`, `u32`, `f32`…): decide registri e decodifica al posto del tipo del tag, e la scala si applica sempre — un `i16` × 0.1 dà −12.5 in un tag `f32` |
| `bit` | Un bit (0-15) del registro, letto come vero/falso; in scrittura il registro si legge, si cambia il bit e si riscrive. Più bit della stessa word sono una lettura sola |
| `sola_lettura` | La scrittura è rifiutata anche su un holding register |

E sul dispositivo: `ordine: abcd | cdab | badc | dcba` (default `abcd`), come il dispositivo mette i valori su più
registri — ABCD parola alta e byte alto prima, CDAB parole scambiate, BADC byte scambiati, DCBA tutto rovesciato.

**I registri vengono dal tipo** (dal 04-10-2026). Un tag dichiarato `i16` si legge con segno, un `u32`/`i32`/`f32`
occupa 2 registri, un `u64`/`i64`/`f64` 4, un `string(10)` 5 (due caratteri per registro), un `bool` 1. Mappando la
**radice** di un'istanza (un tipo struttura, Configurazione → Progetto → Tipi) si legge **un blocco**: i membri uno dopo
l'altro, nell'ordine dichiarato; sulle aree a bit ogni membro è un bit. Una scrittura su una foglia scrive solo i suoi
registri. La colonna «Registri» della card dice quanti ne legge ogni riga.

**Compatibilità**: un tag col tipo **storico** (`float`, `int`, `bool`, `string`, o senza tipo — il caso di tutti i
progetti fatti prima) si legge come sempre, un registro `u16` per la scala. Per leggere un `f32` su due registri si
dichiara il tag `f32`.

**Errori**: un registro che il dispositivo rifiuta (indirizzo che non esiste) marca Bad solo i suoi tag, gli altri
continuano; un dispositivo che non risponde marca Bad i suoi tag e diventa rosso, mentre gli altri del bus continuano;
una connessione persa, o nessun dispositivo che risponda per tre giri, marca Bad tutto e il bus riconnette da solo con
un'attesa crescente (1 → 30 s). La notazione Modicon (`40001` = address 0) richiede di sottrarre 40001.

### Spegnere, tolleranza e assenza prevista

Tre campi dicono cosa fare quando un dispositivo non risponde. Sono indipendenti, e valgono per Modbus TCP e Modbus
RTU.

| Caso | Campo | Cosa succede |
|---|---|---|
| La sorgente non serve per ora | `enabled: false` | La sorgente non parte. I suoi tag sono `Bad`, `disponibile` è falso |
| Il collegamento perde una risposta ogni tanto (una chiavetta Wi-Fi) | `tolerance_rounds: 3` | Per 3 giri il tag tiene l'ultimo valore, Incerto. Al quarto giro senza risposta è `Bad` |
| Il dispositivo tace per natura (l'inverter di notte, un modulo del banco a teleruttore aperto) | `expected_absence` | A riposo il silenzio non è un errore |

**L'assenza prevista** (dal 18-12-2026). La sorgente è **a riposo** quando vale la sua condizione: un tag bool,
**oppure** una fascia oraria giornaliera. Con tutti e due, basta uno dei due.

```yaml
sources:
  - kind: modbus_tcp
    id: inverter_sorgente
    host: "10.0.1.29"
    port: 8899
    # … devices, trasporto, seriale_logger
    expected_absence:
      tag: notte            # un tag bool che un'altra sorgente, uno script o una costante scrive
      when: true            # il valore del tag che vuol dire «a riposo» (predefinito true)
      from: "17:30"         # la fascia: ora locale del pannello, «HH:MM», compresa
      to: "07:00"           # esclusa; prima di `from` = la fascia passa la mezzanotte
```

| Campo | Descrizione |
|---|---|
| `tag` | Un tag **bool**. Vale solo con qualità `Good`: un tag che manca, Incerto o `Bad` non mette a riposo. Meglio un avviso in più che un guasto taciuto |
| `when` | Il valore del tag che vuol dire «a riposo». `when: false` = a riposo quando il tag è falso (il banco: «moduli attesi» falso) |
| `from`, `to` | La fascia giornaliera, «HH:MM» da 00:00 a 23:59, ora locale del pannello. `from` è compreso, `to` è escluso. `from` dopo `to` passa la mezzanotte (`22:00`–`06:00`). `from` uguale a `to` vuol dire «mai» |

**Per «sempre a riposo» si usa un tag costante vero**, per esempio un tag calcolato con l'espressione `True`. La
fascia `00:00`–`23:59` sembra «sempre», ma `to` è escluso: alle 23:59 la sorgente non è a riposo, e il suo allarme
scatta ogni notte.

**Mentre la sorgente è a riposo**:

- il runtime interroga come sempre, al ritmo del dispositivo, e ogni 60 s dopo 5 minuti di silenzio;
- un dispositivo che tace **non scrive WARN e INFO** nel registro: le righe vanno al livello DEBUG;
- i tag di un dispositivo che tace tengono l'**ultimo valore** con qualità **Incerto**, e non diventano `Bad`. Un tag
  mai letto (il pannello acceso di notte) non ha un ultimo valore: un tag dichiarato mostra il valore iniziale,
  Incerto;
- se il dispositivo risponde, tutto è normale: i valori sono `Good`;
- `<sorgente>.disponibile` dice la verità (falso se nessuno risponde), e `<sorgente>.expected_absence` è vero (vedi
  [la disponibilità](#chi-sta-dallaltra-parte-la-disponibilità-dal-29-10-2026));
- nell'IDE la card mostra una **luna** grigia e «a riposo (assenza prevista)», con un testo diverso da «non attiva».

**Alla fine del riposo** i conteggi ripartono da zero. Se il dispositivo tace ancora, vale di nuovo la tolleranza, e
dopo 3 giri il registro lo dice **una volta**. È il guasto vero: l'inverter che al mattino non si sveglia.

**Nell'IDE**: card della sorgente, sezione DISPONIBILITÀ, campo «Assenza prevista»: «Mai», «Quando un tag lo dice»
oppure «In una fascia oraria». Il quarto modo, «Un tag oppure una fascia», compare per un blocco scritto a mano con
tutti e due. Il campo si scrive solo lì.

**Il validatore del progetto** dà un avviso quando: il tag non è dichiarato o non è bool; un orario non è «HH:MM»
(`25:00`, `7:5`); la fascia ha un solo estremo; `from` è uguale a `to`; la fascia lascia fuori un minuto al giorno;
il blocco non ha né tag né fascia; il tag viene dalla stessa sorgente (un suo registro, `disponibile`,
`diagnostics.*`: a riposo tiene l'ultimo valore, e il riposo non finisce); un allarme su `<sorgente>.disponibile` non
ha l'inibizione.

**L'allarme di comunicazione.** Un allarme su `<sorgente>.disponibile` scatta anche durante il riposo, perché
`disponibile` dice la verità. Per tenerlo normale si mette `inhibit_tag: <sorgente>.expected_absence` (vedi
[Allarmi](07_alarms.md#un-allarme-quando-una-sorgente-non-risponde)). L'allarme che l'IDE prepara ce l'ha già.

**Attenzione**:

- **una sorgente spenta** (`enabled: false`) vince sul riposo: è spenta, e il suo `expected_absence` è falso. Anche
  la messa in servizio vince sul riposo;
- **la fascia segue l'ora del pannello**, cioè il fuso del container (`Timezone=local` nel quadlet), come la finestra
  dell'aggiornamento;
- **un runtime più vecchio** della 2.28.0-dev.53 ignora il campo senza dirlo: il deploy riesce, ma il riposo non
  vale;
- un cambio di `expected_absence` cambia la sorgente: il salvataggio e il deploy a caldo la riavviano;
- l'assenza prevista vale per la **sorgente intera**. Un inverter, o un modulo del banco, ha una sorgente sua.

La ricetta per un inverter fotovoltaico, con le stagioni e l'allarme «produzione nulla di giorno», è nel capitolo 31
di [HOWTO](../HOWTO.md). La prova è la pagina «Communication ▸ Expected absence» (`v_p38`) del template
`sws-validator`.

---

## Modbus RTU

Connessione seriale RS-485/RS-232. Richiede un convertitore USB→RS485 o una porta seriale nativa.

### Configurazione YAML

```yaml
sources:
  - kind: modbus_rtu
    id: plc_seriale
    device: "/dev/ttyUSB0"    # o /dev/ttyS0 per porta seriale nativa
    baud_rate: 9600
    parity: "N"               # N=nessuna, E=pari, O=dispari
    data_bits: 8
    stop_bits: 1
    poll_interval_ms: 1000
    devices:                  # gli slave sulla linea: la porta si apre una volta sola
      - unit_id: 1
        registers:
          - tag: serbatoio.livello
            address: 0
            scale: 0.1
      - unit_id: 5
        nome: contatore
        registers:
          - tag: contatore.energia
            address: 100
```

**La porta seriale** si sceglie da una tendina con le porte **del dispositivo connesso**, viste dal suo runtime
(`GET /api/host/seriali`): i nomi delle prese Pixsys (`/dev/ttyCOM1` → `ttyS2` sul TC620), le UART, gli adattatori USB,
con accanto se il runtime la può aprire. Senza dispositivo connesso mostra quelle del PC e lo dice; «✎ Inserisci a
mano…» permette di scriverla comunque (pannello spento o non raggiungibile). Nel container il runtime vede solo le
porte che il servizio gli passa: serve la configurazione del servizio **quadlet 2** (dalla 2.12.0-rc.22), che il
pannello propone di aggiornare.

Gli slave sulla stessa linea vanno in **un** bus: due sorgenti RTU sulla stessa porta si contendono la linea (il
validatore lo segnala). I parametri del dispositivo sono quelli di Modbus TCP. Anche `enabled`, `tolerance_rounds` e
`expected_absence` sono gli stessi: vedi [Spegnere, tolleranza e assenza prevista](#spegnere-tolleranza-e-assenza-prevista).
L'assenza prevista vale per tutta la linea: a riposo un'attesa di risposta non scrive avvisi, e su una linea con più
slave un dispositivo muto si interroga ogni 60 s dopo 5 minuti, così non rallenta gli altri.

### Parametri seriali

| Parametro | Valori | Default |
|-----------|--------|---------|
| `device` | `/dev/ttyUSB0`, `/dev/ttyS0`, ecc. | — |
| `baud_rate` | 1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200 | `9600` |
| `parity` | `"N"`, `"E"`, `"O"` | `"N"` |
| `data_bits` | `7`, `8` | `8` |
| `stop_bits` | `1`, `2` | `1` |

---

## MQTT

Client MQTT per broker standard (Mosquitto, EMQX, HiveMQ, AWS IoT, ecc.).
Supporta MQTT 3.1.1 con TLS e autenticazione.

### Configurazione YAML

```yaml
sources:
  - kind: mqtt
    id: broker1
    host: "10.0.1.50"
    port: 1883
    client_id: "sws-runtime-1"
    topics:
      - tag: sensore.temperatura
        topic: "impianto/sensori/temp"
      - tag: sensore.umidita
        topic: "impianto/sensori/umidita"
        json_path: "sensors.humidity"     # estrae un campo JSON dal payload
      - tag: attuatore.valvola
        topic: "impianto/attuatori/valvola/stato"
        publish_topic: "impianto/attuatori/valvola/cmd"   # topic di scrittura
```

### Autenticazione

```yaml
sources:
  - kind: mqtt
    # ...
    username: "sws"
    password: "secret"           # non raccomandato in produzione
    password_env: "HMI_MQTT_PWD" # preferibile — usa variabile d'ambiente
```

### TLS

```yaml
    tls:
      enabled: true
      ca_cert_path: "/etc/hmi/mqtt-ca.crt"
```

### Sparkplug B

Sparkplug B è uno standard industriale (Eclipse Foundation) che fissa come si usa MQTT: i topic stanno tutti sotto
`spBv1.0/<group_id>/…`, il contenuto è binario (protobuf), e ogni nodo all'avvio annuncia l'elenco dei suoi valori,
le **metriche**, poi manda solo i cambi. Serve solo se il dispositivo o il gateway dice di parlare Sparkplug B:
Zigbee2MQTT, Tasmota, Shelly ed ESPHome non lo fanno.

Nell'IDE si sceglie nella sezione **Mappatura** della card MQTT, con l'interruttore `[Topic | Sparkplug B]`. In YAML:

```yaml
    sparkplug:
      group_id: "Impianto1"
      host_id: "SWSHost"
      metrics:
        - metric_name: "Temperatura"
          tag: "sensore.temperatura"
          writable: false
        - metric_name: "Valvola"
          tag: "attuatore.valvola"
          writable: true
```

In modalità Sparkplug B, i `topics` normali vengono ignorati. Cosa fa ClearHMI:

- si iscrive a `spBv1.0/<group_id>/#` e collega ogni metrica, **per nome**, al suo tag (anche quando i dati
  arrivano col solo alias, come fa Ignition);
- pubblica il proprio stato su `spBv1.0/STATE/<host_id>` nella forma di **Sparkplug 3.0**: un JSON
  `{"online": true, "timestamp": …}`, e lo stesso con `false` come testamento. I nodi che seguono la 2.x
  aspettano `STATE/<host_id>` con `ONLINE`/`OFFLINE`: le due forme non si possono servire insieme, perché il
  testamento di una connessione MQTT è uno solo;
- quando un nodo muore (NDEATH) passano a `Bad` i tag delle metriche **di quel nodo e dei suoi dispositivi**;
  quando muore un dispositivo (DDEATH), solo i suoi;
- un tag `writable` manda il comando al nodo (`NCMD/<nodo>`) o al dispositivo (`DCMD/<nodo>/<dispositivo>`) che
  ha annunciato la metrica. Prima che qualcuno l'abbia annunciata il comando **non parte**, e il log lo dice. Verso
  un nodo morto parte lo stesso, come per MQTT, ma il valore mandato non si scrive buono.

Un limite da sapere: la metrica si riconosce per nome. Se due nodi dello stesso gruppo hanno una metrica con lo
stesso nome, il tag riceve i valori di tutti e due.

### Parametri

| Parametro | Descrizione |
|-----------|-------------|
| `host, port` | Indirizzo broker |
| `client_id` | ID client univoco |
| `keep_alive_secs` | Heartbeat (default 60) |
| `clean_session` | Sessione pulita a ogni riconnessione (default true) |
| `qos` | Quality of Service 0/1/2 (default 0) |
| `last_will` | Messaggio LWT `{topic, payload, qos, retain}` |

### Scrittura verso il broker

Quando un tag ha un `publish_topic`, ClearHMI pubblica il valore sul topic ogni volta
che il tag viene scritto tramite `PUT /api/tags/:id` o da un pulsante del sinottico.

### Lo stato all'avvio (dal 25-10-2026)

MQTT è un protocollo a eventi: ClearHMI si iscrive ai topic e riceve un valore quando qualcuno lo pubblica. Alla
sottoscrizione il broker consegna subito l'ultimo valore **solo se era stato pubblicato con `retain`**. Se non è
così, dopo un riavvio del pannello il tag resta senza valore (sul sinottico: bianco, qualità incerta) finché lo
stato non cambia.

Per questi casi una riga della mappatura può avere una **richiesta di stato**: a ogni collegamento al broker,
dopo le sottoscrizioni, ClearHMI pubblica il `payload` sul `topic` indicato, e il dispositivo risponde sul topic di
stato della riga.

```yaml
topics:
  - tag: garage.luce1
    topic: zigbee2mqtt/garage
    json_path: state_l1
    publish_topic: zigbee2mqtt/garage/set
    richiesta_stato:
      topic: zigbee2mqtt/garage/get
      payload: '{"state_l1":""}'
```

Nella scheda della sorgente, il pulsante **⟳** di ogni riga aggiunge o toglie la richiesta (già compilata come
la vuole Zigbee2MQTT, e modificabile), e il pulsante **«⟳ Richiedi lo stato all'avvio»** sotto la tabella la
compila su tutte le righe `zigbee2mqtt/…` che non l'hanno. Più righe con la stessa richiesta la mandano una
volta sola. Il topic della richiesta non può contenere `+` né `#`: il broker chiuderebbe la connessione
dell'intera sorgente, e la validazione del progetto lo segnala come errore.

#### Zigbee2MQTT: cosa sa fare e cosa no

- **Per default Zigbee2MQTT non pubblica con `retain`.** È il motivo per cui serve la richiesta. In alternativa
  si può accendere `retain: true` sul dispositivo (in `configuration.yaml`, sezione `devices:`, o dalla sua
  interfaccia): il broker conserva l'ultimo stato e la richiesta non serve più. Le due cose possono convivere.
- **`…/get` funziona solo per gli attributi che il dispositivo sa rileggere.** Prese, interruttori e luci
  (alimentati dalla rete) rispondono. I **dispositivi a batteria** — sensori di porta, di movimento, di
  temperatura — dormono quasi sempre e non rispondono a una lettura: per quelli l'unica strada è `retain: true`,
  oppure aspettare il loro prossimo invio periodico.
- **Gli interruttori a più canali** (come uno switch a tre vie) hanno un campo per canale: `state_l1`, `state_l2`,
  `state_l3`. Il JSON path della riga è quel campo, e la richiesta chiede proprio quello.
- **Il nome nel topic è il `friendly_name`** del dispositivo: se lo si cambia in Zigbee2MQTT cambiano insieme il
  topic di stato e quello della richiesta, e le righe vanno corrette entrambe.
- Se Zigbee2MQTT usa un `base_topic` diverso da `zigbee2mqtt`, il pulsante che compila tutte le righe non le
  riconosce: si usa il ⟳ riga per riga, che segue il topic della riga qualunque sia.

### Chi sta dall'altra parte: la disponibilità (dal 29-10-2026)

**Un broker raggiungibile non vuol dire che dietro ci sia qualcuno.** Il 28-10-2026 i pulsanti delle luci del
garage non rispondevano più: ClearHMI pubblicava i comandi, il broker li riceveva, ma **Zigbee2MQTT era spento** da oltre
trenta ore — e nell'interfaccia niente lo diceva, perché i tag tenevano l'ultimo valore con qualità buona.

Da questa versione ogni sorgente ha un tag booleano **`<sorgente>.disponibile`**, che il runtime scrive da solo:

| Sorgente | `disponibile` è vero quando |
|---|---|
| MQTT, senza disponibilità impostata | il broker è raggiungibile |
| MQTT, con disponibilità impostata | il broker è raggiungibile **e** il topic di disponibilità dice «vivo» |
| Modbus, S7, OPC-UA, EtherNet/IP, Home Assistant | la sessione col dispositivo è aperta — lo stato che il protocollo già conosce |
| Modbus (dal 18-12-2026) | la sessione è aperta **e** non tutti i dispositivi tacciono: basta che uno risponda. Conta con un gateway (chiavetta Solarman, gateway RTU su TCP) |

**Un gateway vivo non vuol dire un dispositivo vivo** (dal 18-12-2026). Con la chiavetta accesa e l'inverter muto, la
sessione si apre, cade dopo i giri muti e si riapre: prima `disponibile` andava vero e falso a ogni giro, anche sulla
disponibilità pubblicata su MQTT. Ora resta falso finché nessun dispositivo risponde, e almeno uno è già detto muto
(dopo 3 giri senza risposta). Un dispositivo che non ha ancora detto niente non conta.

Una sorgente con l'**assenza prevista** ha anche il tag `<sorgente>.expected_absence`: vero mentre la sorgente è a
riposo. `disponibile` dice sempre la verità, anche a riposo. Per non avere l'allarme su `disponibile` durante il
riposo, si mette `<sorgente>.expected_absence` come tag di inibizione dell'allarme. Il tag passa dallo stesso controllo
di `disponibile`: dopo un salvataggio del progetto il runtime lo riscrive entro 2 s. Una sorgente spenta
(`enabled: false`) non è a riposo: il suo `expected_absence` è falso.

**A riposo i tag di un dispositivo che tace non diventano `Bad`.** Tengono l'ultimo valore con qualità `Uncertain`,
per tutta la durata del riposo. Alla fine del riposo vale di nuovo la tolleranza della sorgente: se il dispositivo
tace ancora, dopo i giri di tolleranza i tag sono `Bad`.

**A riposo il registro tace.** Un dispositivo che non risponde non scrive WARN e non scrive INFO: né «il dispositivo
non risponde», né «risponde di nuovo», né le righe di connessione, né «sessione caduta». Le righe vanno al livello
DEBUG. Il runtime interroga come sempre: al ritmo del dispositivo, e ogni 60 s dopo 5 minuti di silenzio. Una risposta
d'errore del dispositivo (un'eccezione Modbus) resta un WARN: il dispositivo ha risposto. Alla fine del riposo i
conteggi ripartono da zero. Se il dispositivo tace ancora, dopo 3 giri il registro lo dice **una volta**, anche se lo
aveva già detto prima del riposo: è il guasto vero, per esempio l'inverter che al mattino non si sveglia.

**Quando diventa falso, i tag della sorgente passano a qualità `Bad`.** Tengono l'ultimo valore, i sinottici li
mostrano come non aggiornati (lo stale c'è già), e **un allarme di soglia non scatta su un valore `Bad`**: un
sensore di temperatura spento non fa scattare «troppo caldo». Tornano `Good` **col primo valore vero** che arriva,
non al ritorno del bridge: fino ad allora non si sa cosa c'è.

**I comandi si mandano lo stesso.** È una scelta: il segnale di disponibilità può sbagliare, e un comando rifiutato
da ClearHMI per un falso «morto» sarebbe peggio. Il sinottico non aggiornato dice già all'operatore che non sa cosa c'è.

#### Impostarla, per MQTT

Configurazione → Protocolli → la card della sorgente MQTT → sezione **DISPONIBILITÀ** → **Chi dice se è vivo**:

| Scelta | Topic | Campo | Valore «vivo» |
|---|---|---|---|
| Solo il broker | — | — | — |
| Zigbee2MQTT | `zigbee2mqtt/bridge/state` | `state` | `online` |
| Tasmota | `tele/{nome}/LWT` | — | `online` |
| Shelly | `{nome}/online` | — | `true` |
| ESPHome | `{nome}/status` | — | `online` |
| Personalizzato… | a mano | facoltativo | a mano |

Dove c'è `{nome}` va sostituito col nome del dispositivo: Tasmota, Shelly ed ESPHome hanno un topic per apparecchio,
Zigbee2MQTT ne ha uno per tutto il bridge. Il valore «vivo» si confronta **senza badare a maiuscole e spazi**:
`Online` di Tasmota e `online` di Zigbee2MQTT sono la stessa parola. Se il messaggio non è JSON, il campo non serve:
si confronta il testo intero.

In YAML:

```yaml
- kind: mqtt
  id: zigbee2mqtt
  host: 10.0.1.10
  disponibilita:
    topic: zigbee2mqtt/bridge/state
    json_path: state
    vivo: online
```

Accendere la disponibilità **dichiara il tag** `<sorgente>.disponibile` nel progetto, come le metriche della sorgente
host: così lo trovano il selettore dei tag e la validazione. Un topic personalizzato senza valore «vivo» è un avviso
della validazione, perché non direbbe mai che è vivo.

**Il limite di Zigbee2MQTT, da sapere.** Con la configurazione di fabbrica Zigbee2MQTT pubblica la disponibilità
**del bridge**, non di ogni dispositivo (`availability.enabled: false`). Quindi la preimpostazione dice se Zigbee2MQTT
è acceso, non se una singola lampadina risponde. Per il singolo dispositivo c'è la sezione DISPOSITIVI, qui sotto.

#### I dispositivi dietro lo stesso broker (dal 08-11-2026)

Una sorgente sola serve tutta la casa. La sezione **DISPOSITIVI** della card dà a ogni dispositivo il suo topic di
disponibilità. Quando un dispositivo non risponde, passano a qualità Bad solo le righe che hanno quel dispositivo nella
colonna «Dispositivo», e il tag `<sorgente>.<dispositivo>.disponibile` va a falso. Il resto della sorgente non cambia.

Le impostazioni pronte (Zigbee2MQTT, Tuya, Tasmota, Shelly, ESPHome, Bridge Modbus, Frigate) compilano il topic col
nome del dispositivo. Il pulsante **Raggruppa per dispositivo** crea i dispositivi dai topic delle righe e assegna le
righe.

```yaml
    dispositivi:
      - id: presa.sandokan
        disponibilita: { topic: zigbee2mqtt/presa.sandokan/availability, json_path: state, vivo: online }
```

Zigbee2MQTT dichiara `offline` un dispositivo alimentato da rete quando non risponde al suo controllo periodico. Una
caduta breve dà quindi un allarme vero ma breve: per non riceverne la notifica, date all'allarme un'attesa più lunga
(per esempio 600 s).

#### L'allarme

Sotto ogni card c'è la riga **Disponibilità: risponde / non risponde**, col pulsante **Crea l'allarme di
disponibilità**. Lo prepara nella scheda Allarmi — è un allarme normale, descritto nel capitolo
[Allarmi](07_alarms.md#un-allarme-quando-una-sorgente-non-risponde) — e da lì vale tutto quello che c'è: notifiche,
tabella eventi, telefono, storico.

---

### Pubblicare i tag sul broker (dal 02-11-2026)

Oltre a leggere, una sorgente MQTT può **pubblicare** lo stato dei tag: sezione PUBBLICAZIONE della card, campo
`pubblica`. Serve quando un dispositivo regge un client solo (la chiavetta di un inverter) e gli altri devono
leggere da ClearHMI.

```yaml
    pubblica:
      - topic: inverter/zcs/state
        tags: [inverter.main]        # un tag, una variabile o un suo ramo
        formato: json                # json (oggetto piatto) | valore (un tag solo, il valore nudo)
        retain: true                 # predefinito
        intervallo_ms: 60000         # facoltativo: ripubblica anche se non cambia niente
        disponibilita:
          topic: inverter/zcs/availability
          tag: inverter-zcs.disponibile   # online/offline secondo questo tag
```

In JSON le chiavi sono le foglie relative al tag (`battery_soc`, `grid_power`). Gli aggiornamenti di un giro di
lettura si raccolgono in un messaggio solo; la disponibilità si manda quando cambia.

**Quali valori escono** (dal 17-12-2026, la stessa regola dello storico):

| qualità del valore | in JSON | nel formato `valore` |
|---|---|---|
| buono (Good) | il valore | il valore |
| incerto (Uncertain) | il valore | il valore |
| non valido (Bad) | `null` | testo vuoto |
| mai ricevuto (dall'avvio nessuna lettura) | `null` | testo vuoto |

Un valore incerto è l'ultimo valore di una sorgente a riposo (assenza prevista) o dentro la sua tolleranza. Così di
notte Home Assistant mostra i contatori dell'inverter con l'ultimo valore, non «sconosciuto». Prima del 17-12-2026
ogni valore non buono, incerto compreso, usciva come `null`. La disponibilità non cambia: `online` solo con il tag
vero e buono.

## OPC-UA

Client OPC-UA con support per sottoscrizioni, scrittura, browse e security policies.

### Configurazione YAML

```yaml
sources:
  - kind: opcua_client
    id: macchina1
    endpoint_url: "opc.tcp://10.0.1.100:4840"
    security_policy: "None"
    auth:
      kind: anonymous
    subscription_interval_ms: 500
    nodes:
      - tag: macchina1.ciclo
        node_id: "ns=2;s=Machine.CycleTime"
        description: "Tempo di ciclo (s)"
      - tag: macchina1.pezzi
        node_id: "ns=2;i=1001"
```

### Autenticazione

```yaml
auth:
  kind: anonymous

# oppure:
auth:
  kind: username_password
  username: "operator"
  password_env: "HMI_OPCUA_PWD"   # raccomandato
```

### Security Policies

| Valore | Policy | Modalità |
|--------|--------|---------|
| `None` | Plaintext | Nessuna |
| `Basic128Rsa15` | Basic128Rsa15 (deprecato) | SignAndEncrypt |
| `Basic256` | Basic256 | SignAndEncrypt |
| `Basic256Sha256` | Basic256Sha256 (**raccomandato**) | SignAndEncrypt |
| `Aes128Sha256RsaOaep` | AES128-SHA256 | SignAndEncrypt |
| `Aes256Sha256RsaPss` | AES256-SHA256 | SignAndEncrypt |

Per policy non-None, ClearHMI genera automaticamente un certificato client self-signed
in `<progetto>/opcua-pki/<source-id>/`. Il server mostrerà il cert nella lista
"certificati non attendibili" al primo collegamento — approvarlo dall'interfaccia
del server OPC-UA.

### Il certificato client di ClearHMI (dal 18-12-2026)

Un certificato **nuovo** ha il soggetto `CN=ClearHMI Runtime, O=ClearHMI, OU=<source-id>, C=IT`, senza ST, e dura **5 anni**.
Il primo nome alternativo è `urn:sws-runtime`, lo stesso `applicationUri` che il client manda al server.

| Situazione | Cosa fa ClearHMI |
|---|---|
| Nessun certificato (primo avvio della sorgente) | lo genera; log INFO `opcua: new client certificate created`, con l'impronta |
| Certificato valido per più di 30 giorni | lo tiene, anche con il soggetto vecchio (`C=IE, ST=Dublin`) |
| Scaduto, o in scadenza entro 30 giorni | lo rigenera; log INFO `opcua: client certificate renewed`, con la nuova impronta e la nuova scadenza |
| Illeggibile, o con una chiave che non è la sua | lo rigenera, come sopra |

Il controllo si fa prima di ogni sessione, quindi anche a ogni riconnessione. Una sessione che resta aperta tiene
il suo certificato: il rinnovo arriva alla riconnessione dopo. Un certificato rinnovato ha un'**impronta nuova**: un
server rigido lo rifiuta finché qualcuno non lo approva. L'impronta nel log è lo SHA-1, quella che mostrano i server
OPC UA. I client temporanei («Sfoglia server», storico, Euromap) hanno lo stesso soggetto. Il codice è in
`hmi-plugin-opcua/src/client_cert.rs`; il tutorial [T05](T05_opcua.md) §5bis mostra il log.

### Il certificato del server: fiducia al primo contatto

Anche ClearHMI deve fidarsi del server. Dal **15-10-2026** (CRA, onda 1) `trust_all_certs` vale **`false`** per
default (`hmi-core/src/project.rs`, `OpcUaClientConfig`; `fiducia_al_primo_contatto` in
`hmi-plugin-opcua/src/lib.rs`), come per SSH e per il TLS di MQTT:

| Situazione | Cosa fa ClearHMI |
|---|---|
| **Primo contatto**: `trusted/` vuota, un solo certificato in `rejected/` | lo memorizza in `opcua-pki/<source-id>/trusted/` e si connette: da lì vale solo quello |
| **Certificato cambiato**: `trusted/` ha già un certificato, il server ne presenta un altro | la connessione **si ferma** e il log lo dice: un rinnovo legittimo e un attacco non si distinguono, quindi decide una persona |
| `trust_all_certs: true` | qualunque certificato è accettato — **sconsigliato**, solo per prove in laboratorio |

```yaml
sources:
  - kind: opcua_client
    id: macchina1
    endpoint_url: "opc.tcp://10.0.1.100:4840"
    security_policy: "Basic256Sha256"
    trust_all_certs: false     # il default; si può omettere
```

**Il trust store** si vede in Configurazione → Sicurezza → Certificati, una tabella per sorgente (dal 25-10-2026; prima stava nella card della sorgente):
l'elenco dei certificati fidati e rifiutati, con **Trust** per approvare quello nuovo dopo un rinnovo e l'eliminazione
di quello vecchio.

| Rotta | Ruolo minimo |
|---|---|
| `GET /api/sources/:id/opcua/certs` — l'elenco | Supervisor |
| `POST /api/sources/:id/opcua/certs/:filename/trust` — approva | Admin |
| `DELETE /api/sources/:id/opcua/certs/:filename` — elimina | Admin |

Un progetto salvato prima del 15-10 senza il campo riparte con `false`: al primo collegamento dopo
l'aggiornamento memorizza il certificato che trova.

### Tag compositi e nodi struttura (dal 25-10-2026)

Un tag **composito** (istanza di un tipo, vedi capitolo dei tag) si può mappare su un nodo OPC-UA che porta una
**struttura**: ClearHMI la legge e consegna ogni campo alla foglia corrispondente (`motore1.velocita`,
`motore1.marcia`), con la sua scala e il suo tipo. Per farlo, a ogni collegamento la sorgente legge dal server la
definizione dei suoi `DataType` — solo se ha almeno un tag composito, perché su un PLC con migliaia di tipi è una
lettura che altrimenti non serve.

| Caso | Cosa succede |
|---|---|
| Struttura con campi scalari o array di un livello | letta, foglia per foglia |
| Campo opzionale assente | la foglia non riceve niente (resta col valore di prima) |
| **Union** | qualità `Bad`: il dato arriva, ma non si sa quale campo vale |
| Strutture **annidate**, array di strutture alla radice | fuori portata: qualità `Bad` |
| Il server non lascia leggere i suoi tipi (limiti di lettura bassi, permessi) | le strutture restano `Bad`, gli scalari funzionano; il log della sorgente dice «albero dei tipi non costruito» col motivo |

La scrittura passa dal **nodo figlio** del campo, non dalla struttura intera: molti server espongono i campi anche
come nodi a sé. Il server OPC-UA di ClearHMI pubblica i tag compositi come variabili struttura vere, con un nodo figlio
per foglia.

### Formato NodeId

| Forma | Descrizione |
|-------|-------------|
| `ns=2;s=Machine.CycleTime` | Stringa in namespace 2 |
| `ns=2;i=1001` | Numerico in namespace 2 |
| `ns=0;i=2253` | Numerico nel namespace 0 (nodi standard) |

### Browse automatico

In **Configurazione → Progetto → Protocolli → OPC-UA → Browse**, ClearHMI può esplorare la struttura
ad albero del server OPC-UA e aggiungere nodi con un click.

### Euromap 77/83

ClearHMI rileva automaticamente variabili Euromap (iniezione, estrusione) scansionando
i nodi del server. L'auto-detect è disponibile dal pannello Browse.

### Server OPC-UA

ClearHMI può esporre i propri tag come nodi OPC-UA verso sistemi upstream:

```yaml
sources:
  - kind: opcua_server
    id: sws_server
    port: 4840
    namespace_uri: "urn:soligolab:sws"
    nodes:
      - tag: pressione
        node_id: "Pressione"   # opzionale; default = tag id
      - tag: temperatura
```

---

## Siemens S7

Connessione a PLC Siemens S7-300/400/1200/1500 tramite protocollo S7 nativo.

### Configurazione YAML

```yaml
sources:
  - kind: s7
    id: siemens1
    ip: "10.0.1.101"
    port: 102           # opzionale, predefinita 102; un'altra per un PLC dietro un port forwarding
    rack: 0
    slot: 1
    poll_interval_ms: 200
    tags:
      - tag: siemens1.pressione
        area: db          # db, m (merker), i (input), q (output)
        db_num: 10        # numero DB (solo per area = db)
        byte_offset: 0    # offset byte nell'area
        bit_offset: 0     # offset bit (solo per bool)
        data_type: real   # bool, byte, int, word, dint, real
        writable: false
      - tag: siemens1.valvola
        area: m
        db_num: 0
        byte_offset: 0
        bit_offset: 3
        data_type: bool
        writable: true
```

### Aree di memoria

| Area | Descrizione |
|------|-------------|
| `db` | Data Block (richiede `db_num`) |
| `m` | Merker (memorie interne) |
| `i` | Input digitali |
| `q` | Output digitali |

### Tipi di dato

| Tipo | Dimensione | Note |
|------|-----------|------|
| `bool` | 1 bit | richiede `bit_offset` |
| `byte` | 1 byte | unsigned 0-255 |
| `int` | 2 byte | signed -32768..32767 |
| `word` | 2 byte | unsigned 0-65535 |
| `dint` | 4 byte | double int signed |
| `real` | 4 byte | IEEE 754 float |

### Rack e slot

I valori dipendono dall'hardware:
- S7-1200/1500: rack=0, slot=1
- S7-300 con CPU standard: rack=0, slot=2
- S7-400: variabile — consultare la configurazione HW in STEP 7

---

## EtherNet/IP

Connessione a PLC Allen-Bradley (Rockwell) ControlLogix / CompactLogix tramite EtherNet/IP.

### Configurazione YAML

```yaml
sources:
  - kind: en_ip
    id: ab1
    ip: "10.0.1.102"
    slot: 0
    poll_interval_ms: 250
    tags:
      - tag: ab1.portata
        plc_tag: "Flow_Rate"          # nome del tag simbolico nel PLC
        data_type: real
        writable: false
      - tag: ab1.set_point
        plc_tag: "Setpoint_Temp"
        data_type: real
        writable: true
```

### Tipi di dato supportati

`bool`, `sint`, `int`, `dint`, `lint`, `real`

---

## HomeAssistant

Integrazione con HomeAssistant tramite WebSocket API.
Supporta lettura di stati entità e scrittura tramite call_service.

### Configurazione YAML

```yaml
sources:
  - kind: homeassistant
    id: ha1
    url: "http://homeassistant.local:8123"
    token_env: "HA_TOKEN"   # Long-lived access token
    entities:
      - tag: ha1.riscaldamento
        entity_id: "switch.riscaldamento"
        attribute: "state"            # opzionale; default "state"
      - tag: ha1.temp_salone
        entity_id: "sensor.temperatura_salone"
      - tag: ha1.valvola_cucina
        entity_id: "valve.cucina"
        write_domain: "valve"         # dominio per call_service
        write_service: "set_valve_position"
```

### Token di accesso

Genera un **Long-lived access token** in HomeAssistant:
**Profilo → Sicurezza → Token di accesso di lunga durata → Crea token**

Imposta la variabile d'ambiente prima di avviare il runtime:
```bash
export HA_TOKEN="eyJh..."
./scripts/start_runtime.sh
```

---

## Host — le risorse di sistema come tag

La sorgente `host` legge le risorse del dispositivo su cui gira il runtime e le scrive nei tag, **in sola
lettura**. Serve a mostrare con indicatori e trend, o a usare in allarmi e script, CPU, memoria,
temperatura, disco, rete, nome e numero di serie. Non c'è nessun dispositivo da collegare: nel container
il runtime vede già `/proc` e `/sys/class/thermal` dell'host.

```yaml
sources:
  - kind: host
    id: host1
    poll_interval_ms: 2000
    metrics:
      - { tag: host.cpu_pct,       metric: cpu_pct }
      - { tag: host.temp_cpu,      metric: temp,          param: cpu-thermal }
      - { tag: host.disk_data_pct, metric: disk_used_pct, param: /var/hmi/projects }
      - { tag: host.serial,        metric: serial_number }
```

| Metrica | `param` | Note |
|---|---|---|
| `cpu_pct`, `cpu_core_pct` | — / indice del core | 0-100 % |
| `load1`, `load5`, `load15` | — | load average |
| `mem_used_pct`, `mem_used_mb`, `mem_available_mb`, `mem_total_mb`, `swap_used_pct` | — | |
| `temp` | nome della zona (`cpu-thermal`, `gpu-thermal`, `<hwmon>/tempN`) | °C |
| `disk_used_pct`, `disk_free_gb` | mount point | nel container il `/` è un overlay: per i dati usare `/var/hmi/projects` |
| `net_rx_bps`, `net_tx_bps` | interfaccia | byte/s |
| `uptime_s` | — | uptime dell'**host**, non del processo |
| `hostname`, `serial_number`, `model` | — | **testo**: il tag va dichiarato `data_type: string` |

Una metrica non disponibile (zona o mount sconosciuto, scheda senza seriale) lascia il tag con qualità
**Bad**. Il numero di serie e il modello vengono dal device-tree (ARM); nel container `install-container.sh`
monta `/sys/firmware/devicetree/base` in sola lettura su `/host/devicetree`. Su x86 il seriale viene dal DMI
(di solito leggibile solo da root) e il modello resta vuoto. Il template `host-monitor` è un punto di partenza.

---

## PLX800 I/O — il modulo I/O del PLX800 (dal 23-11-2026)

La sorgente `plx800_io` legge il modulo I/O di un Pixsys PLX800: 8 ingressi, 6 DIP, 8 uscite (ognuna fissa o in PWM),
i LED comandabili, il PoE, cinque tensioni, la temperatura della scheda e i contatori diagnostici del collegamento.
PixsysOS (dalla 2.0) pubblica il modulo come memoria condivisa, `/dev/shm/qmb800_registers`, aggiornata circa ogni
millisecondo da un servizio di sistema: non c'è un protocollo né un indirizzo da configurare. Nel container
`install-container.sh` monta `/dev/shm` dell'host quando il segmento c'è.

```yaml
sources:
  - kind: plx800_io
    id: io
    poll_interval_ms: 100      # il modulo si aggiorna ogni ~1 ms
    writes: true               # assente = sola lettura
    points:
      - { tag: io.in0, point: in0 }
      - { tag: io.out0, point: out0 }
      - { tag: io.temp, point: board_temp_c }
```

I punti: `in0..in7`, `dip1..dip6`, `out0..out7`, `led_run_red/green`, `led_error`, `led_a1_red/green`,
`led_a2_red/green`, `led_redundant_supply`, `led_operative_state`, `poe_en`, `run_led_mode`, `pwm_mask`,
`pwm_freq_g0/g1` (Hz), `pwm_duty_out0..7` (‰), `vcap_mv`, `vcap_switch_mv`, `supply_cpu_mv`, `supply_main_mv`,
`supply_sec_mv`, `board_temp_c` (°C), `diag_rx_total/ok/err`, `diag_tx_total/ok/err`; più cinque punti che descrivono
il segmento: `fresh`, `update_count`, `fail_count`, `writer_active`, `foreign_writer`. Nella card, «Aggiungi tutti i
punti» li mappa su `<id sorgente>.<punto>` e dichiara i tag con tipo e unità.

**Freschezza.** Un punto è Good solo se l'immagine del modulo si sta aggiornando (il suo contatore si è mosso negli
ultimi 3 giri di lettura); altrimenti è Bad, e `<id>.disponibile` va a falso. Dopo 5 s senza aggiornamenti la sorgente
riapre il segmento.

**Comandi.** Con `writes: true` ClearHMI diventa l'**unico scrittore** del modulo (un lock su
`/dev/shm/qmb800_registers.lock`). Se un altro programma tiene già il lock, la sorgente resta in sola lettura e
riprova ogni 5 s. Il comando è sempre lo stato completo: ClearHMI parte da quello che il modulo fa in quel momento, e se
qualcuno scrive senza lock (CODESYS, forse LogicLab) se ne accorge (`foreign_writer`) e non ne cancella i comandi.
Quando la sorgente si ferma, se aveva comandato qualcosa: uscite e PWM spenti, LED RUN restituito al sistema, PoE
com'era. Sono comandabili le uscite, i LED A1/A2/ERROR/RUN, il PoE, `run_led_mode` (0–2), la maschera, le frequenze
(0–20000 Hz) e i duty (0–1000) del PWM. Il template `plx800-io` è un punto di partenza.

---

## LogicLab — il PLC dello stesso dispositivo (dal 01-12-2026)

La sorgente `logiclab` legge le variabili del PLC LogicLab che gira **sullo stesso dispositivo** (oggi il PLX800, con
LLExec). Non usa un protocollo: un plugin dentro LLExec, `LLXPlugin_SwsBridge`, legge la memoria del PLC e la passa a
ClearHMI su un socket locale. La mappa delle variabili viene da `PLC.sym.xml`, il file che LogicLab scrive a ogni
download. La sorgente è in **sola lettura**.

**Installazione del plugin** (una volta per dispositivo, come root; il PLC si ferma per alcuni secondi al riavvio):

1. Copia sul dispositivo la cartella del plugin (`LLXPlugin_SwsBridge.so`, `install.sh`, `llx-ensure.sh`).
2. Lancia `sudo sh install.sh`.
3. Lancia `sudo systemctl restart logiclab`.

Prima di ogni avvio di LLExec, `llx-ensure.sh` mette il plugin nella configurazione solo se la libreria c'è e si
carica. Dopo 3 avvii in 10 minuti lo disabilita (`install.sh --enable` lo riaccende). Un plugin guasto non ferma mai il
PLC. `install.sh --remove` toglie tutto.

```yaml
sources:
  - kind: logiclab
    id: plc
    poll_interval_ms: 100        # lettura ogni 100 ms
    points:
      - { tag: plc.cnt, symbol: cnt }                 # una globale
      - { tag: plc_tstSt, symbol: main.tstSt }        # una locale del programma main, struttura intera
      - { tag: plc.inner_b, symbol: main.tstSt.inner.b }
      - { tag: plc_tstOff, symbol: main.tstOff }      # ARRAY[5..9]: il tag ha array: [5], array_start: [5]
      - { tag: plc.m, symbol: "main.tstM2[1,2]" }     # oppure main.tstM2[1][2]
```

**La discovery.** Nella scheda della sorgente, **«Sfoglia le variabili del PLC»** apre l'albero delle variabili: dal
dispositivo connesso all'IDE, oppure da un `PLC.sym.xml` caricato dal PC (per preparare il progetto senza il PLC). Le
variabili globali sono divise per gruppo di LogicLab, le locali per programma; strutture, function block e array si
aprono; ogni riga mostra tipo e valore attuale. Scegli le variabili con le caselle, controlla i nomi proposti
(`plc_tstSt`) e premi **«Collega»**: ClearHMI crea i tipi delle strutture, i tag e le righe della sorgente. Premi Save per
salvarle. Dopo un download in LogicLab, la finestra dice quali variabili collegate non esistono più.

| Tipo LogicLab | In ClearHMI |
|---|---|
| BOOL, SINT…LINT, USINT…ULINT, BYTE…LWORD, REAL, LREAL | il tipo numerico corrispondente (`i16`, `u32`, `f64`…) |
| TIME, TIME_OF_DAY | `u32` in ms |
| LTIME, LTIME_OF_DAY | `i64` in ms |
| DATE, DATE_AND_TIME, LDATE, LDATE_AND_TIME | `datetime`, letto come **ora locale del pannello** |
| STRING, WSTRING | `string` |
| enum | il numero, con le **etichette dei valori** (`value_labels`): testi, tabelle e tubi mostrano il nome |
| struttura, function block | un tag strutturato, con un tipo ClearHMI per ogni tipo di LogicLab |
| ARRAY, anche a 2 o 3 dimensioni | un array, con gli indici di LogicLab (`array_start`) |

**Qualità.** Good mentre il PLC è in marcia; Uncertain a PLC fermo (i valori restano leggibili); Bad senza il plugin.
Dopo un download ClearHMI rilegge i simboli da sola: un download che tiene gli stessi nomi non chiede un nuovo deploy.

**Limiti di oggi.**
- Le variabili di sistema su blocchi che LLExec mette in memoria a ogni avvio (`sysAlarm*`, `FS_LastError`,
  `sysMQTTLastJsonSent`) non si leggono: il loro indirizzo in `PLC.sym.xml` non vale dopo un riavvio.
- Un `datetime` nei widget si legge in UTC (vale per tutte le sorgenti).
- Le scritture verso il PLC arrivano in una fase successiva.

Il template `plx800-io` ha una pagina «PLC LogicLab» con l'orologio del PLC: le variabili di sistema che ogni programma
ha.

---

## Sonda HTTP — chi risponde all'indirizzo (dal 09-12-2026)

La sorgente `http_probe` manda una GET HTTP a ogni destinazione a intervallo fisso. Una destinazione è **online solo
quando risponde 200**: un rifiuto, un timeout o un altro stato la danno offline. Serve a vedere quando un dispositivo
torna su, per esempio in un banco di prova che spegne e riaccende i pannelli. La sorgente non scrive sui dispositivi.

```yaml
sources:
  - kind: http_probe
    id: probe
    poll_interval_ms: 500       # default 500
    timeout_ms: 2000            # default 2000
    verify_tls: false           # default false: un certificato autofirmato va bene (curl -k)
    targets:
      - url: https://10.0.1.20:7443/health
        online_tag: dut1.online
      - url_tag: dut2.url        # l'indirizzo sta in un tag stringa
        enabled_tag: dut2.enabled  # false = la destinazione non si interroga
        online_tag: dut2.online
        last_ok_tag: dut2.last_ok
        response_ms_tag: dut2.response_ms
        http_status_tag: dut2.http_status
```

| Campo di una destinazione | Tipo | Cosa scrive o legge |
|---|---|---|
| `url` / `url_tag` | stringa | L'indirizzo. `url_tag` vince quando ha un valore. Senza nessuno dei due la destinazione resta ferma, e il validatore lo dice |
| `enabled_tag` | bool | Falso o senza valore: la destinazione non si interroga. Assente: si interroga sempre |
| `online_tag` | bool | Vero mentre la destinazione risponde 200 |
| `last_ok_tag` | datetime | L'ora dell'ultima risposta 200, in ms |
| `response_ms_tag` | intero | La durata dell'ultima risposta 200, in ms |
| `http_status_tag` | intero | Lo stato dell'ultima risposta; 0 = nessuna risposta |

Ogni destinazione gira per conto suo: una lenta non rallenta le altre. Il log del runtime scrive una riga quando una
destinazione cambia stato, non a ogni giro. Una destinazione spenta (o senza indirizzo) scrive online falso e stato 0.

Negli script, `tags.quality('id')` e `tags.timestamp_ms('id')` dicono se un valore è buono e quanto è vecchio: per
esempio `now_ms() - tags.timestamp_ms('dut1.last_ok')` sono i ms dall'ultima risposta 200.

La prova è nella pagina «HTTP probe» del template `sws-validator` (`v_p12`).

---

## Comando SSH — un comando su altri dispositivi (dal 09-12-2026)

La sorgente `ssh_exec` lancia **un comando via SSH** su più dispositivi insieme. Una scrittura di `true` sul tag di
comando lo fa partire su ogni destinazione abilitata; il tag resta `true` finché il comando gira. Serve, per esempio,
a spegnere i dispositivi di un banco di prova prima di togliere l'alimentazione.

```yaml
sources:
  - kind: ssh_exec
    id: ssh
    username: root
    password: …                 # va in secrets.yaml, come le altre password
    command: "nohup sh -c 'sleep 1; poweroff' >/dev/null 2>&1 &"
    port: 22                    # default 22
    timeout_ms: 15000           # default 15000, collegamento compreso
    command_tag: bench.ssh_run  # bool; vuole write_min_role Supervisor o Admin
    accept_any_host_key: false  # default false
    targets:
      - host: 10.0.1.20
        ok_tag: dut1.ssh_ok
        last_error_tag: dut1.ssh_error
      - host_tag: dut2.ip       # l'indirizzo sta in un tag stringa
        enabled_tag: dut2.enabled
        ok_tag: dut2.ssh_ok
        last_error_tag: dut2.ssh_error
```

| Campo di una destinazione | Tipo | Cosa scrive o legge |
|---|---|---|
| `host` / `host_tag` | stringa | L'indirizzo. `host_tag` vince quando ha un valore. Un indirizzo con spazi o che comincia con `-` si rifiuta |
| `enabled_tag` | bool | Falso o senza valore: la destinazione si salta e tiene l'esito di prima. Assente: sempre inclusa |
| `ok_tag` | bool | Vero dopo un exit 0 |
| `last_error_tag` | stringa | Il motivo dell'ultimo errore (`exit 255: … Connection refused`, `no end after 15000 ms`); vuoto dopo un successo |

**La password.** Sta in `secrets.yaml`, e l'IDE la riceve mascherata. Non passa sulla riga di comando: `ssh` la chiede
a un piccolo script askpass, che la legge dall'ambiente di quel solo processo. Senza password, `ssh` usa le chiavi.

**La chiave host.** Di default una chiave nuova si accetta una volta, e una chiave cambiata si rifiuta. Con
`accept_any_host_key: true` la chiave non si controlla: serve a un banco i cui dispositivi si reinstallano.

**Un comando che riavvia.** `reboot` o `poweroff` chiudono la connessione, e `ssh` finisce spesso con exit 255. Per
avere exit 0, il comando torna subito e lavora un secondo dopo: `nohup sh -c 'sleep 1; reboot' >/dev/null 2>&1 &`.

**Il ruolo.** Il comando gira su altre macchine: il validatore avvisa se il tag di comando non ha
`write_min_role: Supervisor` o `Admin`, e l'IDE lo crea con `Supervisor`. Gli script lo scrivono comunque.

Una scrittura mentre il comando gira non lo lancia una seconda volta. Su un'istanza IDE la sorgente non lancia niente.
La prova è nella pagina «SSH command» del template `sws-validator` (`v_p13`).

---

## Configurazione tramite UI

Tutte le sorgenti possono essere configurate senza editare YAML:

1. **Configurazione → Progetto → Protocolli → + Aggiungi [tipo]**
2. Compila i campi del form
3. **Salva** → il runtime ricarica la configurazione automaticamente

Il runtime effettua un tentativo di connessione immediato dopo il salvataggio.
Lo stato di ogni sorgente e dei suoi dispositivi (connesso / errore) è visibile nell'albero della configurazione e
nella card della sorgente (`GET /api/sources/stato`).

---

← [Indice](MAIN.md) | [← Widget](05_widget_reference.md) | [Successivo → Allarmi](07_alarms.md) →
