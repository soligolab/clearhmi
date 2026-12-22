← [Indice](MAIN.md) | [← Protocolli](06_protocols.md) | [Successivo → Historian](08_historian.md) →

---

# 07 — Sistema Allarmi

> Come si definiscono gli allarmi, come cambiano di stato, come si confermano e sospendono, chi viene avvisato e
> dove resta traccia. Per chi configura un impianto. I widget che li mostrano sono nel
> [capitolo 05](05_widget_reference.md#allarmi).
>
> Misurato sul codice il 20-10-2026.

ClearHMI implementa il sistema di allarmi secondo lo standard **ISA-18.2**
(Management of Alarm Systems for the Process Industries).

---

## Modello a stati ISA-18.2

Ogni allarme passa attraverso quattro stati:

```
                    condizione vera
NORMAL ─────────────────────────────► ACTIVE_UNACKED
                                           │
                              operatore    │   condizione falsa
                              riconosce    │   (ma non riconosciuto)
                                   ▼       ▼
                         ACTIVE_ACKED    NORMAL_UNACKED
                                │             │
                    condizione  │    operatore │
                    falsa       │    riconosce │
                                ▼             ▼
                              NORMAL ◄────────┘
```

| Stato | Icona | Colore | Descrizione |
|-------|-------|--------|-------------|
| `normal` | — | — | Condizione non verificata |
| `active_unacked` | 🔴 | Rosso lampeggiante | Attivo, non riconosciuto |
| `active_acked` | 🟠 | Arancione | Attivo, riconosciuto dall'operatore |
| `normal_unacked` | 🟡 | Giallo | Tornato normale ma non riconosciuto |

---

## Definizione allarmi

Gli allarmi sono definiti in **Configurazione → Progetto → Allarmi → + Aggiungi** (`hmi-core/src/alarm.rs`, `AlarmDef`).

### Configurazione YAML

```yaml
alarms:
  - id: pressione_alta
    tag: sensore.pressione
    condition:
      kind: above
      threshold: 10.0
    message: "Pressione alta (>10 bar)"
    severity: Warning
    dead_band: 0.5
    on_delay_s: 5
    off_delay_s: 2
    notify_url: "https://hooks.slack.com/..."
    email_mode: propri
    notify_email:
      - "responsabile@impianto.it"
      - { indirizzo: "manutenzione@impianto.it", lingua: en }
    escalate_after_s: 300
    escalate_to:
      - "direttore@impianto.it"
    telegram_mode: global
```

### Più livelli sullo stesso tag

Al posto di `condition`, `severity` e `message` si possono dare dei **livelli** (`levels`): ognuno ha la sua
condizione, la sua severità, il suo messaggio e, se serve, la sua banda morta. Vince il livello più grave fra quelli
veri, e a parità di severità l'ultimo dichiarato (`livello_vincente`): i livelli si scrivono in scala crescente, e il
validatore avvisa se due hanno la stessa severità. Lo storico tiene il massimo raggiunto (vedi [Storico allarmi](#storico-allarmi)).

```yaml
alarms:
  - id: batteria
    tag: casa.batteria_pct
    levels:
      - condition: { kind: below, threshold: 15 }
        severity: Warning
        message: "Batteria sotto il 15%"
        dead_band: 3
      - condition: { kind: below, threshold: 5 }
        severity: Critical
        message: "Batteria sotto il 5%"
        dead_band: 1
```

### Parametri

| Parametro | Descrizione |
|-----------|-------------|
| `id` | Identificatore univoco |
| `tag` | Tag da monitorare |
| `condition` | Condizione di attivazione (vedi sotto) |
| `message` | Testo mostrato agli operatori |
| `severity` | `Info`, `Warning`, `Critical` |
| `dead_band` | Isteresi: la condizione deve essere falsa di `dead_band` per disattivarsi |
| `on_delay_s` | Secondi di condizione vera continua prima dell'attivazione. Con il tag incerto o non valido il ritardo non scade: decide il primo valore buono |
| `off_delay_s` | Secondi di condizione falsa continua prima della disattivazione. Vale solo per un allarme attivo. Con il tag incerto o non valido il ritardo non scade |
| `levels` | Più livelli sullo stesso tag, al posto di `condition`/`severity`/`message` (vedi sopra) |
| `inhibit_tag` | Tag che inibisce l'allarme quando vero: l'allarme è **soppresso per progetto** (vedi [Inibizione](#inibizione-soppresso-per-progetto-dal-17-12-2026)) |
| `inhibit_condition` | Condizione sull'`inhibit_tag`, se non basta «vero» |
| `notify_url` | Webhook POST su attivazione |
| `email_mode` | `progetto` (i destinatari di Configurazione → Progetto → Notifiche), `propri` (solo `notify_email`), `off` |
| `notify_email` | Destinatari propri: un indirizzo, o `{ indirizzo, lingua }` per scrivere in un'altra lingua |
| `escalate_after_s` | Secondi dopo i quali, se non confermato, si invia l'email di escalation |
| `escalate_to` | Destinatari dell'escalation, nella stessa forma |
| `telegram_mode` | `global` (le chat del progetto, il predefinito), `chats` (solo `telegram_chat_ids`), `off` |
| `telegram_chat_ids` | Le chat per `telegram_mode: chats` |

Un allarme scritto prima del 29-09-2026 senza `email_mode` manda ai suoi `notify_email` se li ha, altrimenti ai
destinatari del progetto.

---

## Condizioni di attivazione

Le condizioni supportano la composizione logica:

### Condizioni base

```yaml
# Valore sopra soglia
condition:
  kind: above
  threshold: 100.0

# Valore sotto soglia
condition:
  kind: below
  threshold: 5.0

# Booleano uguale a valore
condition:
  kind: bool_equals
  value: true

# Booleano vero
condition:
  kind: bool_true

# Booleano falso
condition:
  kind: bool_false
```

### Condizioni composte

```yaml
# AND — tutte le condizioni devono essere vere
condition:
  kind: and
  conditions:
    - kind: above
      threshold: 80.0
    - kind: below
      threshold: 120.0

# OR — almeno una condizione vera
condition:
  kind: or
  conditions:
    - kind: bool_true
    - kind: above
      threshold: 95.0

# NOT — inverte la condizione
condition:
  kind: not
  condition:
    kind: bool_true
```

---

## Un allarme quando una sorgente non risponde

Ogni sorgente ha un tag booleano **`<sorgente>.disponibile`**, che il runtime scrive da solo: vero quando c'è
qualcuno dall'altra parte (vedi [Protocolli](06_protocols.md#chi-sta-dallaltra-parte-la-disponibilità-dal-29-10-2026)).
Un allarme su quel tag avvisa quando un dispositivo, un PLC o un bridge come Zigbee2MQTT smette di rispondere — che è
il caso in cui altrimenti non se ne accorge nessuno, perché i valori restano fermi all'ultimo letto.

**Non serve una condizione nuova**: è un allarme `bool_false` come gli altri. Il pulsante **Crea l'allarme di
disponibilità**, sotto la card della sorgente in Configurazione → Protocolli, lo prepara già compilato:

```yaml
alarms:
  - id: disponibilita-zigbee2mqtt
    tag: zigbee2mqtt.disponibile
    levels:
      - condition: { kind: bool_false }
        severity: Warning
        message: "La sorgente «zigbee2mqtt» non risponde da un minuto"
    on_delay_s: 60
```

È nella forma **a livelli**, come ogni allarme nuovo della scheda Allarmi: la forma a condizione singola è quella
vecchia, e la scheda chiede di convertirla.

- **`severity: Warning`**, non `Critical`: un dispositivo che non risponde va guardato, ma non è ancora un
  guasto d'impianto. Se per quell'impianto lo è, si alza.
- **`on_delay_s: 60`** perché una rete che va e viene per qualche secondo non è un guasto, e un allarme che suona a
  ogni riconnessione smette di essere ascoltato. Si può cambiare come qualunque altro campo.
- L'allarme si apre nella **bozza** della scheda Allarmi, non viene scritto nel progetto da fuori: si guarda, si
  corregge, e si salva come gli altri. Una volta creato, il pulsante diventa **Vai all'allarme**.
- Da lì vale tutto: la severità, la tabella eventi × canali, Telegram, email, SMS e voce, lo storico. Il caso che ha
  fatto nascere questa funzione è proprio un Zigbee2MQTT spento da trenta ore senza che nessuno lo sapesse: con un
  allarme collegato a Telegram, il messaggio sarebbe arrivato dopo un minuto.

### Una sorgente con l'assenza prevista (dal 18-12-2026)

Una sorgente Modbus con l'**assenza prevista** (l'inverter di notte, vedi
[Protocolli](06_protocols.md#spegnere-tolleranza-e-assenza-prevista)) è «a riposo» quando i suoi dispositivi tacciono
per natura. A riposo `disponibile` **dice la verità**: è falso, e l'allarme di disponibilità scatterebbe ogni notte.
Per questo la sorgente ha un secondo tag, **`<sorgente>.expected_absence`**, vero durante il riposo. È il tag di
inibizione dell'allarme:

```yaml
alarms:
  - id: disponibilita-inverter_sorgente
    tag: inverter_sorgente.disponibile
    inhibit_tag: inverter_sorgente.expected_absence
    levels:
      - condition: { kind: bool_false }
        severity: Warning
        message: "La sorgente «inverter_sorgente» non risponde da un minuto"
    on_delay_s: 60
```

- **L'allarme nuovo.** Per una sorgente con l'assenza prevista, **Crea l'allarme di disponibilità** prepara l'allarme
  già con `inhibit_tag: <sorgente>.expected_absence`, e dichiara il tag.
- **L'allarme che c'è già.** Se l'allarme su `disponibile` non ha l'inibizione, la sezione DISPONIBILITÀ della card
  mostra **Aggiungi l'inibizione**. Il pulsante mette l'inibizione nella **bozza** della scheda Allarmi: poi si salva.
  Un allarme con un'altra inibizione resta com'è: l'ha scelta qualcuno.
- **Il validatore del progetto** dà un avviso per un allarme su `disponibile` di una sorgente con l'assenza prevista
  e senza `inhibit_tag`.

Con l'inibizione, all'inizio del riposo un allarme attivo torna normale senza conferma, e il ritardo `on_delay_s`
riparte da zero alla fine del riposo (vedi [Inibizione](#inibizione-soppresso-per-progetto-dal-17-12-2026)). Se al
mattino l'inverter non si sveglia, `disponibile` resta falso con qualità buona, e l'allarme scatta dopo il suo
ritardo: è il guasto vero.

---

## Inibizione: soppresso per progetto (dal 17-12-2026)

`inhibit_tag` dice quando un allarme non ha senso: la notte per un inverter, una macchina ferma per manutenzione.
Quando la condizione di inibizione è vera, l'allarme è **soppresso per progetto** («suppressed by design» di
ISA-18.2). La regola vale per **tutti** gli allarmi con `inhibit_tag`, anche nei progetti che ci sono già.

```yaml
alarms:
  - id: produzione-nulla
    tag: inverter.main.potenza
    inhibit_tag: inverter_sorgente.expected_absence
    on_delay_s: 1800
    levels:
      - condition: { kind: below, threshold: 10 }
        severity: Warning
        message: "L'inverter non produce da 30 minuti"
```

Mentre l'inibizione vale:

- l'allarme **non scatta**, anche con la condizione vera;
- un allarme **attivo** torna normale e **non chiede la conferma**. La sua riga di storico si chiude come
  **soppressa** (vedi [Storico allarmi](#storico-allarmi)). Non parte una notifica di rientro, perché la condizione
  può essere ancora vera. Parte invece una notifica **«soppresso per progetto»** (dal 18-12-2026, vedi
  [Notifica di soppressione](#notifica-di-soppressione-dal-18-12-2026));
- un allarme **rientrato e non confermato** resta da confermare: lo scatto è venuto prima dell'inibizione;
- i ritardi `on_delay_s` e `off_delay_s` si azzerano. Un ritardo cominciato prima dell'inibizione non scatta alla
  fine.

Quando l'inibizione finisce, l'allarme si valuta **da zero**, e solo con un valore **buono** (Good) del suo tag:

- se l'ultimo valore del tag è buono, l'allarme lo valuta subito. Un `on_delay_s` comincia in quel momento;
- se l'ultimo valore è **incerto** o **non valido** (per esempio la sorgente è ancora a riposo), l'allarme aspetta il
  primo valore buono.

**Esempio.** La sera alle 17:00 comincia l'assenza prevista dell'inverter. L'allarme «produzione nulla» era in attesa
del suo ritardo di 30 minuti: il ritardo si azzera. Di notte i valori restano incerti. Al mattino l'inverter risponde,
e il primo valore buono fa ripartire il ritardo da zero. Prima di questa regola l'allarme scattava ogni mattina alla
fine dell'inibizione, con il valore della sera prima.

Dopo un ricaricamento degli allarmi (un salvataggio dall'IDE, un deploy) il runtime legge subito il valore buono del
tag di inibizione. Così un allarme a cui l'IDE ha appena aggiunto l'inibizione è soppresso subito, anche se il tag di
inibizione non cambia. Se il tag non ha un valore buono, un allarme soppresso resta soppresso.

**Inibizione e shelving: la differenza.** Dal 18-12-2026 i due meccanismi si comportano allo stesso modo sul motore:
l'allarme torna normale senza conferma, il motore lo valuta ancora, e alla fine si valuta da zero. Cambia chi li
comanda e quanto durano:

| | Inibizione | [Shelving](#shelving-messa-in-silenzio-isa-182) |
|---|---|---|
| Chi la comanda | un tag del progetto (`inhibit_tag`) | un Supervisor o un Admin, con un motivo |
| Quanto dura | finché vale la condizione di inibizione | i minuti o le ore scelti, o senza scadenza |
| Notifica all'inizio | «soppresso per progetto», se l'allarme era attivo | nessuna |
| Riga di storico | chiusa come **Soppresso** | chiusa come **In silenzio** |
| Allarme rientrato e non confermato | resta da confermare | non chiede più la conferma |

Fino al 17-12-2026 l'inibizione impediva solo di scattare: un allarme attivo prima dell'inibizione restava attivo per
tutta l'inibizione.

**Correzione dello stesso giorno.** `off_delay_s` teneva attivo anche un allarme normale: un allarme con
`off_delay_s` scattava al primo valore con la condizione falsa. Ora `off_delay_s` vale solo per un allarme attivo.

---

## Severità

| Severità | Colore | Priorità | Uso tipico |
|----------|--------|---------|-----------|
| `Info` | Blu | Bassa | Notifiche informative, eventi attesi |
| `Warning` | Giallo | Media | Condizioni anomale, intervento consigliato |
| `Critical` | Rosso | Alta | Emergenze, arresto macchina, sicurezza |

---

### Il segno della priorità (dal 10-12-2026)

Nella campanella, nella fascia allarmi e sul telefono ogni allarme ha un **segno**: forma, colore e numero dicono la
priorità, così si legge anche senza distinguere i colori.

| Severità | Segno |
|---|---|
| Critical | ■ 1, rosso |
| Warning | ◆ 2, ambra |
| Info | ● 3, grigio-blu |

Il riempimento dice lo stato ISA-18.2: **pieno** = attivo da riconoscere, **bordato** = attivo e riconosciuto,
**tratteggiato** = rientrato e da riconoscere. Sul telefono non lampeggia niente: lo stato si legge dal segno e dal
testo.

## Alarm Banner

La barra allarmi (`alarm_banner`) è un oggetto da mettere nelle pagine, come la campanella (`alarm_bell`) e il
visualizzatore (`alarm_viewer`): dal T-46 non c'è più una barra fissa sopra tutte le pagine, e una pagina senza
nessuno di questi oggetti non mostra allarmi. Di solito la si mette in una [cornice](04_editor_guide.md#cornici-testata-e-piede-comuni-a-più-pagine),
così compare su tutte le pagine che la usano. Mostra gli allarmi attivi con colore, messaggio e pulsante ACK.

```
No active alarms                         ← nessun allarme attivo

⚠️ Pressione alta (>10 bar)  [ACK]      ← Warning attivo non riconosciuto
🔴 Emergenza arresto macchina  [ACK]    ← Critical attivo
```

Dove c'è, il banner non si chiude dall'operatore.

---

## Riconoscimento (ACK)

### Dalla UI

1. Click su **[ACK]** nel banner o nella lista allarmi
2. L'allarme passa da `active_unacked` → `active_acked`
3. L'evento di ACK viene registrato nell'audit log con username e timestamp

### Dall'Alarm Viewer (widget)

Il widget Alarm Viewer embedded nel sinottico ha un pulsante ACK inline per ogni riga.
Richiede ruolo **Operator** o superiore.

### Via API

```bash
curl -k -X POST https://localhost:7443/api/alarms/pressione_alta/ack \
  -H "Authorization: Bearer $TOKEN"
```

---

## Shelving: messa in silenzio (ISA-18.2)

Lo shelving («messa in silenzio») toglie un allarme dall'elenco per un periodo, per esempio durante una manutenzione.
È un comando del **Supervisor** (o dell'Admin) e chiede un motivo. Dal 18-12-2026 segue ISA-18.2: l'allarme non si
vede e non suona, ma il motore lo **valuta ancora**.

**Chi può.** Dal 18-12-2026 (decisione 17) lo shelving chiede il ruolo **Supervisor**, come dice la tabella dei ruoli
del [capitolo 09](09_auth_rbac.md). Prima bastava Operator. Un Operator conferma gli allarmi e vede quelli in silenzio,
con lo stato della condizione, ma non ha il pulsante 🔇 dell'alarm viewer, né 🔧 e «Riattiva» nella campanella. Il
server risponde 403 a un Operator. Dallo schermo remoto lo Sviluppatore dell'azienda è Operator e non mette in
silenzio; l'Amministratore dell'azienda è Admin e può.

Quando un Supervisor mette in silenzio un allarme:

- l'allarme torna **normale** e **non chiede la conferma**. Esce dall'elenco degli attivi, dalla campanella, dalla
  barra allarmi e dagli elenchi del pannello LVGL;
- la sua riga di storico si chiude come **In silenzio**, con l'ora della messa in silenzio come rientro (vedi
  [Storico allarmi](#storico-allarmi));
- non parte nessuna notifica: né rientro, né «soppresso per progetto»;
- i ritardi `on_delay_s` e `off_delay_s` si azzerano;
- anche un allarme **rientrato e non confermato** torna normale e non chiede più la conferma: chi lo mette in
  silenzio lo ha visto e lo toglie dall'elenco apposta (decisione 18 del 18-12-2026).

Mentre l'allarme è in silenzio:

- il motore legge i valori del suo tag e valuta la condizione, ma l'allarme **non scatta** e **non notifica**;
- la campanella dice per ogni allarme in silenzio se la condizione è **ancora vera**, **rientrata** o
  **sconosciuta**. Il controllo è quello della fine del silenzio: la soglia di scatto sull'ultimo valore buono, senza
  banda morta. Se il valore del tag non è buono (Uncertain o Bad), la condizione è sconosciuta;
- se la condizione rientra, l'allarme resta normale. Alla fine del silenzio non succede niente.

Quando il silenzio finisce (pulsante «Riattiva», o scade la durata), l'allarme mostra il suo stato di adesso. Si
valuta **da zero**, con le regole della fine di un'inibizione:

- se l'ultimo valore del tag è buono (Good) e la condizione è vera, l'allarme **scatta di nuovo**. È uno scatto
  nuovo: una riga di storico nuova, la conferma da dare, le notifiche come a ogni scatto;
- un `on_delay_s` comincia in quel momento;
- se l'ultimo valore è incerto o non valido, l'allarme aspetta il primo valore buono;
- se in quel momento vale l'inibizione, l'allarme resta soppresso.

La scadenza si controlla ogni secondo, anche se il tag non cambia.

Il registro di audit scrive chi mette in silenzio un allarme, con motivo e durata (`alarm.shelve`), e chi toglie
il silenzio (`alarm.unshelve`). La fine per scadenza va nel log del runtime.

Il silenzio resta dopo un salvataggio degli allarmi o un deploy dello stesso progetto, se l'allarme non cambia. Un
riavvio del runtime lo toglie: l'allarme si valuta da zero al primo valore buono.

**Prima del 18-12-2026** un allarme in silenzio non si valutava: restava fermo nel suo stato, anche «attivo» negli
elenchi che non lo nascondevano. Alla fine del silenzio non succedeva niente fino al valore successivo del tag. Un
allarme ancora vero non scattava di nuovo.

### Da UI

Dal pulsante di messa in silenzio dell'alarm viewer o della campanella (`alarm_viewer_show_shelve`,
`alarm_bell_show_shelve`). I pulsanti si vedono solo a un Supervisor o a un Admin. L'alarm viewer usa i minuti
impostati nel widget (`alarm_shelve_minutes`); la campanella chiede le ore (0 = senza scadenza). Gli allarmi in
silenzio si leggono con `GET /api/alarms/shelved`, con il ruolo Operator o superiore.

### API

```bash
curl -k -X POST https://localhost:7443/api/alarms/pressione_alta/shelve \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "reason": "Manutenzione programmata pompa P1",
    "duration_ms": 3600000
  }'

# Togliere il silenzio
curl -k -X DELETE https://localhost:7443/api/alarms/pressione_alta/shelve \
  -H "Authorization: Bearer $TOKEN"
```

`duration_ms` è la durata del silenzio in millisecondi; `0` (o assente) lo mette senza scadenza. Lo stato
dell'allarme (`GET /api/alarms`, `/ws/alarms`) ha `shelved: true` mentre è in silenzio. Il campo `shelved_condition`
vale `true` o `false` secondo la condizione in quel momento, e manca se il valore del tag non è buono.

---

## Notifiche

### Webhook

Su attivazione, ClearHMI fa una POST al `notify_url` con payload JSON:

```json
{
  "id": "pressione_alta",
  "message": "Pressione alta (>10 bar)",
  "severity": "Warning",
  "tag": "sensore.pressione",
  "ts_ms": 1735600000000,
  "value": 10.5
}
```

La chiamata è «best effort»: se il server non risponde, ClearHMI lo scrive nel log e non riprova
(`runtime/crates/hmi-runtime/src/main.rs`).

### SMTP (email)

Configura il server SMTP in **Configurazione → Progetto → Notifiche → SMTP**, con i destinatari di progetto
(`destinatari_email`):

```yaml
notifications:
  smtp:
    host: "smtp.impianto.it"
    port: 587
    from: "scada@impianto.it"
    username: "scada"
    password: "..."
    starttls: true
  destinatari_email:
    - "reparto@impianto.it"
```

Le email di notifica contengono: messaggio allarme, valore del tag, timestamp di attivazione.
Le email di escalation includono anche il tempo trascorso dall'attivazione.

### Telegram

Un canale in uscita per ricevere i messaggi su Telegram (allarmi + escalation) e per inviare
messaggi dagli script. Configura in **Configurazione → Progetto → Notifiche → Telegram**:

```yaml
notifications:
  telegram:
    bot_token: "123456789:ABCdef..."   # da @BotFather
    chat_ids: ["111206798", "-1001234567890"]   # destinatari (chat globali)
```

Passi guidati nel pannello:

1. Su Telegram crea un bot con **@BotFather** (`/newbot`) e copia il **token**. Incollalo nel campo.
2. Scrivi `/start` al bot (o aggiungilo a un gruppo/canale e manda un messaggio lì).
3. Premi **Rileva chat**: ClearHMI elenca le chat che hanno scritto al bot → **Aggiungi** quelle volute
   (i gruppi hanno ID negativo `-100…`). In alternativa inserisci le chat ID a mano.
4. Premi **Invia test** per verificare, poi **Salva**.

> **Nota**: *Invia test* e *Rileva chat* passano dal runtime che serve l'IDE
> (`POST /api/notifications/test-telegram`, `/telegram-chats`), quindi è quella macchina a dover raggiungere
> `api.telegram.org`; l'invio effettivo su allarme parte dal **runtime del dispositivo**, che deve raggiungerlo
> anche lui. Il `bot_token` è mascherato (`********`) nelle risposte del server.

**Ogni allarme che si attiva** (e le escalation) va per default a tutte le `chat_ids` del progetto
(`telegram_mode: global`); un allarme può mandare solo a chat sue (`chats`) o a nessuna (`off`). La scheda
**Cosa e dove**, accanto, decide quali eventi vanno su email e quali su Telegram: scatto, escalation, rientro,
esito di un aggiornamento, versione nuova (`eventi`, `TabellaEventi`). Una riga non impostata fa quello che si faceva
prima: scatto ed escalation su tutti e due, rientro su nessuno. La soppressione di un allarme attivo usa la riga
scatto (vedi [Notifica di soppressione](#notifica-di-soppressione-dal-18-12-2026)).

#### Invio da script

La funzione **`send_telegram("testo")`** è disponibile negli **script globali** e nelle **funzioni**:

```python
if tags["serbatoio.livello"] > 95:
    send_telegram(f"⚠️ Serbatoio quasi pieno: {tags['serbatoio.livello']}%")
```

Se Telegram non è configurato, la chiamata solleva un errore leggibile ("Telegram non configurato").

### Notifica di soppressione (dal 18-12-2026)

Quando l'[inibizione](#inibizione-soppresso-per-progetto-dal-17-12-2026) fa rientrare un allarme **attivo**, ClearHMI
manda un messaggio **«soppresso per progetto»**. Il messaggio va a chi ha ricevuto lo scatto:

- i canali sono l'email e Telegram della riga **scatto** della scheda **Cosa e dove**. La riga **rientro** non
  conta;
- i destinatari sono quelli dello scatto. Per l'email vale il modo dell'allarme (`email_mode`), per Telegram il suo
  instradamento (`telegram_mode`). Un allarme con il modo `off` non manda niente;
- la lingua è quella del canale, come per lo scatto.

Il messaggio ha il titolo «⚪ SOPPRESSO PER PROGETTO: allarme inibito», le righe del messaggio di scatto e la riga
**Inibito da** con il tag di inibizione. L'oggetto dell'email comincia con `[ClearHMI SUPPRESSED]` in ogni lingua, così
un filtro di posta lo riconosce.

```text
⚪ SOPPRESSO PER PROGETTO: allarme inibito

Allarme:   produzione-nulla
Messaggio: L'inverter non produce da 30 minuti
...
Inibito da: inverter_sorgente.expected_absence
```

Il messaggio **non** parte:

- per un allarme normale quando l'inibizione comincia: nessuno scatto è stato annunciato;
- per un allarme rientrato e non confermato: l'allarme resta da confermare, e il rientro è già passato;
- per SMS e chiamate, anche se la riga **scatto** ha **SMS** o **Voce**: la catena dei reperibili si ferma, come al
  rientro (decisione 20 del 18-12-2026).

Un allarme ripreso dallo storico dopo un riavvio conta come annunciato, come per il rientro. Alla fine
dell'inibizione, se la condizione è ancora vera, l'allarme scatta di nuovo e parte un messaggio di scatto nuovo.

### SMS, voce e reperibilità

ClearHMI manda SMS e fa telefonate con sintesi vocale attraverso **Twilio** (un servizio esterno: niente modem sul
pannello). Si configura in **Configurazione → Progetto → Notifiche → Telefono**:

```yaml
notifications:
  twilio:
    account_sid: "AC…"          # dalla console Twilio
    auth_token: "…"             # sta in secrets.yaml, mascherato nelle risposte
    numero: "+39…"              # il numero Twilio che manda e chiama
  reperibili:                   # l'ordine è l'ordine di escalation
    - { nome: "Anna", telefono: "+39333…", giorni: [1,2,3,4,5], dalle: "08:00", alle: "18:00" }
    - { nome: "Bruno", telefono: "+39347…", dalle: "18:00", alle: "08:00" }   # a cavallo della mezzanotte
  telefono_attesa_min: 10       # dopo quanto si passa al reperibile successivo
```

- **Chi viene avvisato**: i reperibili **di turno adesso** (giorni 1 = lunedì … 7 = domenica, vuoto = tutti; fascia
  `dalle`–`alle`, vuota = tutto il giorno), nell'ordine dell'elenco. Nessuno di turno = nessuna chiamata, e il log
  lo dice.
- **Quando**: la scheda **Cosa e dove** ha le colonne **SMS** e **Voce**, solo per lo scatto e l'escalation. Si
  avvisa il primo reperibile di turno; se dopo `telefono_attesa_min` l'allarme non è riconosciuto, il secondo, e
  così via. Un riconoscimento — dal pannello, dall'IDE o dal telefono — ferma la catena.
- **Invia SMS di prova**, nella scheda, verifica account e numero (salvare prima).

**Riconoscere dal telefono** funziona solo se il pannello è **collegato al cloud**: Twilio deve poter richiamare un
indirizzo pubblico, e quell'indirizzo è il gateway. Nella chiamata si sente «premi 1 per riconoscere»; il
riconoscimento finisce nel registro come `telefono: <nome>`. Per gli SMS, una risposta **OK** (oppure 1, SI, YES)
riconosce l'ultimo allarme mandato a quel numero, ma serve un passo a mano: nella console di Twilio, sul numero, alla
voce *A message comes in*, impostare il webhook

```
https://<gateway>/telefono/<nome-del-pannello>/sms        (HTTP POST)
```

Il pannello verifica la firma di Twilio (`X-Twilio-Signature`) con il proprio token: una richiesta che non viene da
Twilio è rifiutata. Le chiamate portano anche un gettone monouso che scade dopo un'ora.

---

## Storico allarmi

Lo storico ha **una riga per ogni scatto** di un allarme. Si legge nel widget `alarm_history` (web e
pannello LVGL), nel pannello della campanella e via API.

**La riga nasce allo scatto** (dal 2026-09-25), nello stesso momento in cui parte la notifica, e si
aggiorna a ogni passaggio:

| cosa succede | nella riga |
|---|---|
| l'allarme scatta | nasce, con messaggio e severità del livello scattato |
| sale a un livello più grave | severità e messaggio del livello più grave raggiunto; se era già confermato, la conferma si azzera (va confermato di nuovo, come sul pannello) |
| scende a un livello meno grave | niente: la riga tiene il massimo raggiunto |
| qualcuno conferma | ora e utente della conferma |
| rientra | ora del rientro e durata (dallo scatto al rientro) |
| riscatta prima di essere confermato | è lo stesso scatto: la riga torna attiva |
| viene soppresso mentre è attivo (inibizione) | ora della soppressione e durata; la riga è **soppressa** e chiusa, anche senza conferma |
| un Supervisor lo mette in silenzio (shelving) | ora della messa in silenzio e durata; la riga è **in silenzio** e chiusa, anche senza conferma |
| il silenzio finisce con la condizione ancora vera | è uno scatto nuovo: nasce una riga nuova |

Una riga resta **aperta** finché l'allarme non è rientrato **e** confermato: nel widget web si legge
«Attivo» / «Non confermato», sul pannello LVGL nella colonna **Stato** (Attivo, Da confermare, Chiuso).

**Dopo un riavvio** (dal 30-11-2026). Quando il runtime riparte, un allarme che era attivo riprende la sua riga
aperta: stessa ora d'inizio, stessa conferma, **nessuna notifica nuova**. Il primo valore buono decide come sempre: se
la condizione è ancora vera l'allarme resta attivo, se è falsa rientra. Lo stesso vale quando un deploy rinomina il
progetto sul pannello. Prima, ogni riavvio faceva riscattare gli allarmi ancora veri, con un Telegram ogni volta.

**Righe soppresse** (dal 17-12-2026). Una riga si chiude come **soppressa** quando l'inibizione comincia mentre
l'allarme è attivo. Un allarme soppresso non chiede la conferma (ISA-18.2): la riga è chiusa anche senza. L'ora di
rientro è l'inizio della soppressione, non un rientro del valore. Il widget web scrive «Soppresso» nella colonna del
rientro e «Non serve» nella colonna della conferma. Il pannello LVGL scrive «Soppr.» nella colonna **Stato**. Il
campo `suppressed` dell'API è vero. Dopo un riavvio una riga soppressa non si riprende e non diventa interrotta.

**Righe in silenzio** (dal 18-12-2026). Una riga si chiude come **in silenzio** quando un Supervisor mette in silenzio
l'allarme mentre la riga è aperta (attivo, o rientrato e non confermato). La riga è chiusa anche senza conferma. L'ora
di rientro è l'ora della messa in silenzio, se l'allarme era ancora attivo. Il widget web scrive «In silenzio» nella
colonna del rientro e «Non serve» nella colonna della conferma. Il pannello LVGL scrive «Silenz.» nella colonna
**Stato**. Il campo `shelved` dell'API è vero. Dopo un riavvio una riga in silenzio non si riprende e non diventa
interrotta.

**Righe interrotte.** Una riga si chiude come **interrotta** quando non si può riprendere: l'allarme è stato tolto o
la sua definizione è cambiata (anche una modifica dagli allarmi nell'IDE). Il rientro indicato è l'ora
dell'interruzione, non un rientro vero. Se l'allarme è ancora vero, riscatta subito e apre una riga nuova.

Fino al 2026-09-25 la riga nasceva solo a evento completo, cioè dopo la conferma: un allarme che
scattava, notificava e rientrava senza che nessuno lo confermasse non compariva mai nello storico.

```bash
# Via API
curl -k -H "Authorization: Bearer $TOKEN" \
  "https://localhost:7443/api/alarms/history?limit=50"
```

---

← [Indice](MAIN.md) | [← Protocolli](06_protocols.md) | [Successivo → Historian](08_historian.md) →
