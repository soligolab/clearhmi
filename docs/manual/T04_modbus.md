← [Indice](MAIN.md) | [← Tag e tipi](T03_tag_e_tipi.md) | [OPC UA →](T05_opcua.md)

---

# T04 — Modbus TCP verso OpenPLC

> **Parte II — Tutorial.** Le variabili del [T03](T03_tag_e_tipi.md) prendono vita: una sorgente Modbus TCP legge il PLC
> del laboratorio e le riempie. Eseguito il 03-11-2026 con ClearHMI 2.24.1 e OpenPLC Runtime v4.3.1, laboratorio acceso e
> impianto caricato ([T01](T01_laboratorio.md)).

---

## Sorgente, dispositivo, mappatura

In ClearHMI un protocollo è una **sorgente**. Una sorgente Modbus TCP è un collegamento — un indirizzo e una porta — con
sopra uno o più **dispositivi** (le *unit* Modbus: di solito una, più d'una dietro un gateway verso RS-485). Ogni
dispositivo ha le sue **mappature**: questa variabile sta in quel registro.

| Livello | Qui |
|---|---|
| Sorgente | `openplc`, `127.0.0.1:1502` |
| Dispositivo | unit 1, `impianto` |
| Mappature | sei, una per variabile |

## 1. La sorgente

**Progetto → Protocolli → + Aggiungi Modbus TCP**. Nasce una sorgente con valori di esempio:

![Una sorgente Modbus TCP appena aggiunta](screenshots/tutorial/T04-01-sorgente.png)

| Campo | Valore | Perché |
|---|---|---|
| Host / IP | `127.0.0.1` | il laboratorio è sullo stesso PC |
| Porta | `1502` | la porta Modbus di OpenPLC nel laboratorio, come sul pannello |
| Intervallo poll (ms) | `1000` | una lettura al secondo basta per un serbatoio |
| ID sorgente | `openplc` | il nome con cui la sorgente compare ovunque: nei log, nell'albero, nel tag di disponibilità |
| Trasporto | **Modbus TCP** | le altre due voci sono per i gateway seriali e le chiavette Solarman degli inverter |

Il riquadro **Disponibilità** mostra già il tag `openplc.disponibile`: vale vero finché il dispositivo risponde.
**Crea l'allarme di disponibilità** ne fa un allarme in un clic; lo si vedrà al [T09](T09_allarmi_e_storico.md).

## 2. Il dispositivo e le mappature

**+ Aggiungi dispositivo**: Unit ID `1`, Nome `impianto`. Gli altri campi — ordine delle parole, intervallo e timeout
propri — restano vuoti e prendono quelli della sorgente.

Poi **+ Aggiungi registro**, una riga per variabile, con gli indirizzi del [T01](T01_laboratorio.md#limpianto):

| Variabile (ID tag) | Area | Indirizzo reg. |
|---|---|---|
| `pompa1.comando` | Coil | 0 |
| `pompa1.in_marcia` | Coil | 1 |
| `allarme_livello` | Coil | 2 |
| `livello` | Holding | 0 |
| `soglia_alta` | Holding | 1 |
| `pompa1.portata` | Holding | 2 |

![Le sei mappature del dispositivo impianto](screenshots/tutorial/T04-02-mappature.png)

Tre cose da notare nella tabella:

- **Le parti di un'istanza si mappano una per una**: `pompa1.comando` e `pompa1.portata` stanno in due aree diverse, e
  ognuna ha la sua riga.
- **Formato «dal tipo»**: quanti registri leggere lo decide il tipo della variabile. La colonna **Registri** lo dice:
  `1 × 16 bit · i16` per le holding, `1 bit · bool` per le coil. Un `f32` ne leggerebbe due, e l'ordine delle parole
  del dispositivo direbbe come metterli insieme.
- **Il ＋ accanto al nome** crea una variabile che non esiste ancora, proponendo il tipo giusto per l'area: `bool` su
  una coil, `i16` su una holding. È la strada più corta quando si parte dalla mappa di un dispositivo invece che dalle
  variabili.

Il campo **R** (sola lettura) rifiuta le scritture su quella riga anche se l'area le permetterebbe. Qui resta spento:
`pompa1.comando` lo scriveremo dal pannello, e le altre il PLC le riscrive a ogni ciclo.

## 3. Salvare e accendere

**Salva progetto**: le sorgenti si ricollegano da sole al salvataggio, senza riavviare niente, e la nuova parte
subito.

I due pulsanti **RUN / STOP** in alto comandano l'acquisizione di tutte le sorgenti. È accesa di default; **STOP** la
ferma — utile per non interrogare un impianto vero mentre si lavora al progetto — e resta ferma, anche dopo un
salvataggio, finché non premi **RUN**.

![La sorgente risponde: pallino verde su sorgente e dispositivo](screenshots/tutorial/T04-03-risponde.png)

Il pallino della sorgente diventa verde, **risponde**, e così quello del dispositivo. Il log del runtime dice lo stesso:

```text
Modbus TCP: connessione   source=openplc indirizzo=127.0.0.1:1502 trasporto=Mbap dispositivi=1
Modbus TCP: connesso      source=openplc
Modbus: il dispositivo risponde   source=openplc unit_id=1
```

## 4. I valori dal vivo

**Progetto → Variabili**. La colonna **Valore live** mostra quello che arriva dal PLC; il triangolo accanto a
`pompa1` apre le sue parti:

![I valori dal vivo: livello 0, soglia 900, pompa ferma](screenshots/tutorial/T04-04-valori.png)

| Variabile | Valore | Perché |
|---|---|---|
| `livello` | 0 | la pompa non è mai partita |
| `soglia_alta` | 900 | il programma la imposta al primo ciclo |
| `allarme_livello` | false | |
| `pompa1.comando` | false | nessuno ha ancora dato il comando |
| `pompa1.portata` | 0 l/min | l'unità viene dal membro del tipo |

Il comando lo daremo da un pulsante della pagina, al [T08](T08_pagine.md): è lì che si vede la scrittura.

---

## 5. Un modulo dal catalogo: configurazione e messa in servizio

> Questa parte non usa il laboratorio: OpenPLC non ha un setup. Serve un modulo vero su un bus RTU, per esempio
> l'analizzatore di rete Pixsys 2000.35.021. Le funzioni sono del 17-12-2026
> ([piano](../plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md)). Il catalogo e i suoi file sono nel
> [06 — Protocolli](06_protocols.md) e in HOWTO §22.

Un dispositivo nato da **«+ Dal catalogo…»** porta con sé quello che il catalogo sa del modello. Due cose servono a
configurare il modulo:

- i **parametri di configurazione** (tipo di sonda, filtri, ritardi): il progetto dice il valore che vuole, e il
  runtime lo scrive a ogni collegamento;
- la **messa in servizio**: l'indirizzo, il baud e la parità del modulo. Il configuratore non li scrive, perché il bus
  perderebbe il modulo. Li scrive una procedura guidata, con l'operatore ai dip e all'alimentazione.

### 5.1 La configurazione del modulo: leggere il modulo

La card del dispositivo ha la sezione **«Configurazione del modulo»**, con una tendina o un campo per ogni parametro.
All'apertura la sezione legge **una volta** i parametri dal modulo. Non legge a intervalli.

| Cosa si vede | Cosa vuol dire |
|---|---|
| «Nel modulo: 10» sotto il controllo | il valore che il modulo ha adesso |
| il segno **≠** | il modulo ha un valore diverso da quello del progetto |
| «Nel modulo: non letto» | il modulo non ha risposto per quel parametro |
| «Il modulo non si legge: …» | il bus non si raggiunge: il motivo segue i due punti |

- **Rileggi** legge di nuovo il modulo.
- **Usa i valori del modulo** copia nella bozza i valori letti, solo per i parametri gestiti. Il pulsante si vede
  quando la copia cambia la bozza. Un parametro «— non gestito —» resta non gestito: per gestirlo, sceglilo dalla sua
  tendina.
- Il **Save** resta uno, in alto a destra: salva la bozza nel progetto.

Nel cloud legge il pannello collegato, che vede il campo. Senza un pannello collegato, una riga dice il motivo.

Il 2000.35.021 al banco (17-12-2026) propone quattro parametri: ritardo della risposta, filtro DC, flag di misura e
cicli di misura AC. La sezione mostra «Nel modulo: 1, 10, 2, 50». Indirizzo, baud e parità non ci sono: li scrive la
messa in servizio (§5.3). Nemmeno i rapporti TV e TA ci sono: sono `f32`, e il configuratore scrive un registro solo.

### 5.2 Applica ora

Senza questo pulsante il setup arriva al modulo solo al collegamento seguente del bus. **Applica ora** scrive subito
nel modulo i parametri gestiti della **bozza**, senza riavvio e senza Save.

- Il runtime legge ogni parametro e scrive solo quelli diversi. Senza parametri gestiti il pulsante è spento.
- Dopo la scrittura la sezione rilegge il modulo, e i segni ≠ si aggiornano. Sugli MCM260X non rilegge: l'area di
  lettura può mostrare ancora il valore di prima.
- Sotto ogni parametro c'è l'esito:

| Esito | Cosa vuol dire |
|---|---|
| «Già uguale, non scritto» | il modulo aveva già il valore della bozza |
| «Scritto: da 10 a 20» | il valore di prima e quello nuovo |
| «Il modulo rifiuta il parametro» | il modulo risponde con un'eccezione Modbus |
| «Nessuna risposta» | il modulo non risponde nel timeout; i parametri dopo non si provano |

- Il pulsante si vede solo per **Admin**: scrive in un modulo vero. Il registro di audit ha una riga `modbus.setup`
  con l'utente.
- Il Save resta necessario: senza Save il progetto ha ancora i valori di prima, e il runtime li riscrive al
  collegamento seguente.
- Sugli MCM260X un avviso dice di **non spegnere il modulo per 10 s**: il modulo salva i valori in memoria 10 s dopo
  l'ultima scrittura.
- Una seconda scrittura sulla stessa linea, mentre la prima è in corso, riceve «Un'altra scrittura dei moduli è in
  corso su questa linea».

### 5.3 La messa in servizio

Il pulsante **«Messa in servizio…»** sta nell'intestazione della card del dispositivo. Si vede solo per **Admin**, su
un bus **Modbus RTU**, e solo se il catalogo descrive la messa in servizio del modello (`modbus.messa_in_servizio`,
HOWTO §22). Oggi c'è per il Pixsys 2000.35.021.

**I valori da scrivere vengono sempre dal progetto**: l'indirizzo dalla card del dispositivo, il baud e la parità dalla
card del bus. La finestra li mostra in sola lettura. Per cambiarli, chiudi la finestra e cambia la bozza.

Il 2000.35.021 legge i dip switch **solo all'accensione** (prove al banco del 17-12-2026). Il dip 1 è «Addr», il dip 2
è «Baud» (manuale 2300.35.219 §7.1):

| Dip | Il modulo risponde a | Modo della finestra |
|---|---|---|
| 0-0 | indirizzo, baud e parità salvati nella sua memoria | «attuali» |
| 1-0 | indirizzo 1, 9600 baud | `dip_1_0` |
| 1-1 | indirizzo 1, 38400 baud | `dip_1_1` |

**Il disegno dei dip** (dal 18-12-2026). Accanto a ogni modo dei dip, nel passo 2 e nel passo 5 la finestra disegna il
banco dei dip come il manuale del prodotto: un rettangolo con «ON» in alto a sinistra, una fessura per ogni dip, i numeri
sotto e i nomi del modulo («Addr», «Baud») in verticale sopra. La leva piena in alto è ON, la leva piena in basso è OFF.
Il disegno viene dal catalogo (`dip`, `dip_dopo` e `dip_nomi`, HOWTO §22). Un modello senza queste chiavi mostra solo
il testo.

La finestra ha sei passi:

1. **Come risponde adesso il modulo.** Scegli il modo. «Indirizzo e seriale attuali» usa l'indirizzo del dispositivo
   e la seriale del bus del **progetto salvato**, non della bozza. Un modo dei dip usa l'indirizzo 1: la finestra chiede la
   conferma «in setup c'è solo il modulo nuovo», perché un altro modulo all'indirizzo 1 riceverebbe le stesse
   scritture.
2. **Prima della scrittura.** L'istruzione del catalogo, per esempio «Spegni il modulo, metti i dip a 1-1 e
   riaccendilo», con il disegno dei dip nella posizione del modo. Fai l'operazione, poi premi **Fatto**. Il modo
   «attuali» salta questo passo.
3. **Prova d'identità.** Il runtime legge `id_macchina` all'indirizzo attuale: il 2000.35.021 risponde 7. Non scrive
   niente. Se il modulo parla a un'altra seriale del bus (i dip a 1-1 con il bus a 9600), la prova si fa all'inizio
   del passo 4.
4. **Scrittura e salvataggio.** **Scrivi e salva**: il runtime rilegge l'identità, scrive un registro alla volta
   (indirizzo, baud, parità) e poi il salvataggio (0xC1C0 nel registro `comando`). Ogni passo ha il suo esito. Il primo
   passo che non riesce ferma la sequenza. Durante la scrittura la finestra non si chiude.
5. **Dopo la scrittura.** «Spegni il modulo, metti i dip a 0-0 e riaccendilo», con il disegno dei dip a 0-0, poi
   **Fatto**. Il 2000.35.021 usa i
   valori nuovi solo dopo la riaccensione.
6. **Verifica.** Il runtime legge il modulo all'indirizzo nuovo ogni 2 s, per al massimo 2 minuti. «Riprova» ripete.
   Se il progetto salvato ha ancora l'indirizzo o la seriale di prima, un avviso chiede il **Save**.

**Esempio: il 2000.35.021 dall'indirizzo 1 all'indirizzo 2**, bus a 9600 e dip a 0-0:

1. Nella card del dispositivo cambia l'indirizzo da 1 a 2. Non salvare.
2. **Messa in servizio…** → «Indirizzo e seriale attuali: indirizzo 1, 9600 8N1». I valori da scrivere sono
   «Indirizzo 2, seriale 9600 8N1».
3. La prova d'identità dice «`id_macchina` vale 7». **Scrivi e salva**: identità, `indirizzo_modbus` = 2,
   `baudrate` = 3 (il codice di 9600), `parita` = 0, salvataggio = 49600. Tutti «fatto».
4. Spegni e riaccendi il modulo. La verifica dice «Il modulo risponde all'indirizzo 2».
5. **Save**: il bus legge il modulo all'indirizzo nuovo.

**Con i dip in setup a un'altra seriale** (dip 1-1 a 38400, bus a 9600) il bus **presta la porta**:

- il bus chiude la porta e aspetta che la messa in servizio la restituisca, al massimo 5 minuti. Poi la riprende da
  solo;
- durante il prestito il pallino del bus è azzurro, «in messa in servizio», e i tag del bus sono Incerti;
- una lettura di prova riceve un errore chiaro e non apre la porta. Una scrittura di tag va persa, con un WARN nel log;
- un deploy o un Save delle sorgenti aspetta la fine del prestito, al massimo 90 s. Lo STOP non aspetta.

Altre protezioni:

- Il runtime rifiuta quando un altro dispositivo del bus risponde all'indirizzo attuale con la stessa seriale: «Sul bus
  c'è già … all'indirizzo …». Il runtime non scrive niente.
- La finestra rifiuta un bus con un baud o una parità che il modulo non conosce (per esempio 14400).
- Una porta occupata da un altro programma dà «La porta … è occupata».
- Mentre la finestra è aperta, i valori live della tabella delle mappature restano in pausa.
- Il registro di audit ha una riga `modbus.commissioning` con l'utente e l'esito dei passi.

Le rotte di «Applica ora» e della messa in servizio sono nel [13 — API Reference](13_api_reference.md#admin--i-moduli-modbus).

---

## Se non risponde

| Sintomo | Dove guardare |
|---|---|
| Pallino grigio, **non attiva** | l'acquisizione è stata fermata con STOP: **RUN** in alto |
| Pallino rosso, timeout | `./laboratorio.sh stato` dice se la 1502 è aperta; se il PLC è in STOP, `./laboratorio.sh carica` |
| Valori sbagliati di un fattore enorme | il tipo della variabile: un `f64` su una holding legge 4 registri |
| Eccezione «illegal data address» | l'indirizzo: OpenPLC espone coil e holding da 0, non da 1 |

Il riferimento completo — RTU, gateway, catalogo dei dispositivi, blocchi, ordine delle parole — è nel
[06 — Protocolli](06_protocols.md).

---

## Cosa c'è su disco

```yaml
sources:
- kind: modbus_tcp
  id: openplc
  host: 127.0.0.1
  port: 1502
  poll_interval_ms: 1000
  devices:
  - unit_id: 1
    nome: impianto
    registers:
    - tag: pompa1.comando
      address: 0
      scale: 1.0
      area: coil
    # … in_marcia (coil 1), allarme_livello (coil 2)
    - tag: livello
      address: 0
      scale: 1.0
    # … soglia_alta (1), pompa1.portata (2): holding, che è l'area di default
```

---

← [Indice](MAIN.md) | [← Tag e tipi](T03_tag_e_tipi.md) | [OPC UA →](T05_opcua.md)
