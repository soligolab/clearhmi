← [Indice](MAIN.md) | [← Historian](08_historian.md) | [Successivo → Deployment](10_deployment.md) →

---

# 09 — Autenticazione e Controllo Accessi

> Per chi installa e per chi amministra: **chi può entrare in un'istanza ClearHMI, con che credenziale e
> con quali poteri**. Qui c'è il modello; le intestazioni, i token di servizio e i canali che li
> usano stanno nel [capitolo 18](18_container_e_comunicazione.md).
>
> Misurato sul codice il 19-10-2026.

---

## In breve

**Non esiste un'istanza aperta a tutti.** Un pannello appena installato non ha utenti, e proprio
per questo è **chiuso**: non entra nessuno, nemmeno in lettura, e mostra un **codice di
abbinamento** che chi sta davanti usa per creare la prima credenziale. Lo stesso vale per un'IDE
appena installata, che stampa all'avvio un **codice di primo accesso** da usare una volta sola.
Fanno eccezione le due **installazioni native** (Yocto e Linux generico, [capitolo 10](10_deployment.md)): il loro
installatore crea ancora un Admin `admin` con password `admin`, da cambiare subito. E il **pannello di controllo del
dispositivo** (rete, ora, riavvio, reset) non usa gli utenti del progetto: lo apre un PIN di servizio
([capitolo 17](17_sicurezza.md)).

> **Cambiato l'11-10-2026.** Fino al 10-10 un progetto senza utenti girava in «no-auth mode»:
> tutte le rotte aperte e un Admin sintetico per chiunque passasse. Non esiste più. Un pannello
> già in servizio senza utenti, dopo l'aggiornamento, si chiude finché non lo si abbina una volta.
> La scorciatoia `--senza-autenticazione` esiste ancora per lo sviluppo locale, e il runtime
> **rifiuta di partire** se la trova su una macchina con un indirizzo raggiungibile da Internet.

**Da fuori la rete del pannello serve sempre il login** (dal 18-12-2026). Dentro la rete del pannello il viewer resta
anonimo in sola lettura. Da Internet, da un'altra LAN o da una VPN su un'altra sottorete entra solo un utente con la
spunta «Accesso remoto», o l'Admin del dispositivo. Lo schermo remoto del cloud fa entrare l'utente cloud col ruolo
che ha nell'azienda del pannello. I dettagli sono nel §3.

Chi può entrare dipende da che cosa è questa istanza. Il runtime lo decide una volta sola, e la
stessa decisione vale per tutte le rotte:

| Istanza | Fonte dell'identità | Dove vivono le credenziali |
|---|---|---|
| Pannello **senza utenti** | nessuna: **in attesa di abbinamento** | — (c'è il codice) |
| Pannello **con utenti** | utenti del progetto + Admin del dispositivo | `users.yaml` del progetto, `utenti_dispositivo.yaml` della config |
| **IDE** (PC, server, cloud) | utenti dell'installazione | `identita.db` della config |
| **Container di progetto** nel cloud | la dice il gateway, firmata | nessuna: `X-SWS-Gateway` + `X-SWS-Utente` |
| `--senza-autenticazione` | nessuna: Admin sintetico | — (rifiutata su una macchina con un indirizzo pubblico) |

Riferimento: `fonte_autenticazione` in `runtime/crates/hmi-web/src/router.rs:1644`, usata da
`require_auth` (`:2166`) e `optional_auth` (`:2351`).

---

## 1. Un pannello nuovo è chiuso: l'abbinamento

Un pannello senza nessun utente risponde **401 `abbinamento_richiesto`** a ogni rotta di dati,
viewer compreso. Restano aperte solo quelle che servono proprio ad abbinarlo o a sapere che è
vivo: `GET /api/abbinamento`, `POST /api/abbinamento/rivendica`, `POST /api/abbinamento/nome`,
`POST /api/auth/login`, `/health`, `/cert`, `/.well-known/security.txt` e — sulla sola 7443 —
`GET /api/project`. I file statici dell'interfaccia si servono comunque: è così che il browser
riesce a disegnare la schermata col codice invece di una pagina bianca.

### Il codice

```
7KQ2-M9XD-3HWP-T4BZ
```

- **16 caratteri in quattro gruppi**, alfabeto Crockford base32 maiuscolo (niente `I L O U`):
  80 bit. In ingresso si perdonano minuscole, spazi, trattini e le lettere che si scambiano per
  cifre (`O` vale `0`, `I` e `L` valgono `1`).
- **Casuale, generato al primo avvio** e salvato in `<config>/abbinamento.json` con permessi
  `0600`: resta lo stesso fra reinstallazioni del container e aggiornamenti, e ne nasce uno nuovo
  dopo «Eliminare progetto e abbinamento» (Impostazioni dispositivo → Restituire il dispositivo).
  Con «Eliminare solo il progetto, restando nel cloud» il file resta e il codice non cambia.
- **Monouso**: appena viene usato se ne genera un altro, che si mostra solo se il pannello torna
  senza utenti.
- **Dieci tentativi sbagliati in cinque minuti** e il pannello smette di accettarne finché la
  finestra non scade. Ogni tentativo sbagliato finisce nel log e nell'audit log.

**Dove si legge**: nel log all'avvio, al posto di ogni pagina del pannello, sullo schermo del
viewer LVGL, e in coda all'output di `install-container.sh`. Vederlo è la prova di «possesso
fisico»: chi sta davanti allo schermo, o raggiunge la pagina in rete locale, può abbinare il
pannello.

### Abbinare in rete locale

Dall'IDE, **Configurazione → Istanza → Device → Connessione → «Connetti»**: se il pannello è in
attesa compare il campo del codice. Oppure direttamente dalla pagina del pannello. Si inseriscono
codice, nome utente e una password di **almeno 8 caratteri**, e nasce l'**Admin del dispositivo**.

### L'Admin del dispositivo

Vive in `<config>/utenti_dispositivo.yaml`, **fuori dal progetto**: un deploy non se lo porta via
e non lo sovrascrive. Vale accanto agli utenti del progetto — il login prova prima gli uni, poi
gli altri — e ha ruolo `Admin` senza restrizioni di zona.

È la differenza che conta quando un progetto viene sostituito: gli utenti del progetto arrivano e
se ne vanno col deploy, l'Admin del dispositivo resta ed è la credenziale di servizio di quella
scatola.

L'Admin del dispositivo **entra anche da fuori** la rete del pannello, senza spunte: è la credenziale di servizio,
e chi ha abbinato il pannello deve poterlo raggiungere. Vedi «Accesso da fuori la rete del pannello» nel §3.

### Abbinare dal cloud

Un pannello che non è ancora abbinato chiama da solo il gateway (l'indirizzo sta nell'immagine) e
si presenta **in attesa**, col suo codice e la sua identità hardware. Dall'IDE nel cloud,
**«Abbina un pannello»** manda il codice al gateway, che gira la rivendica al pannello
attraverso il tunnel insieme a nome e token.

Due casi diversi, e la differenza è voluta:

| Il pannello | Cosa serve per abbinarlo al cloud | Cosa succede |
|---|---|---|
| **non ha utenti** | il solo codice | prende nome e token, e **resta senza utenti**: chiuso in rete locale, raggiungibile solo dal gateway, in attesa del primo progetto |
| **ha già utenti** | il codice **e** le credenziali di un suo Admin | prende nome e token; gli utenti restano quelli |

Il secondo caso esiste perché chi legge il codice sullo schermo di un pannello già in servizio
non deve poterselo portare nella propria azienda.

Finché il pannello abbinato non ha utenti lo raggiunge solo il gateway, che firma le richieste nel
tunnel con `X-SWS-Dal-Gateway`. Il **primo deploy si ferma** (428 `serve-admin`) se il progetto
non porta almeno un Admin, e l'IDE offre di aprire la scheda Utenti.

Il meccanismo del tunnel, l'identità hardware e i token sono descritti nel
[capitolo 18](18_container_e_comunicazione.md#3-nel-cloud).

---

## 2. Il primo accesso di un'installazione IDE

Un'IDE (`start_editor.sh`, il container sul VPS, il gateway) non usa gli utenti di un progetto:
ha il suo archivio, `identita.db`, nella cartella di configurazione.

Quando l'archivio è vuoto il runtime stampa all'avvio un **codice di primo accesso** monouso:

```
  ════════════════════════════════════════════════════════════
  PRIMO ACCESSO — nessun utente in questa installazione.

    codice: 3f9a1c7e5b2d4086a1f3c9d7e5b20486

  Aprilo nell'IDE e crea l'amministratore. Il codice vale
  finche non esiste un utente, poi smette da se.
  ════════════════════════════════════════════════════════════
```

La schermata del primo amministratore chiede quel codice, un'email, un nome e una password. Due
condizioni, e servono entrambe: **non deve esistere ancora nessun utente** (appena ne esiste uno
la rotta smette di funzionare per sempre) e **il codice deve combaciare**, confrontato a tempo
costante. Il codice vive solo in memoria: un riavvio ne genera un altro.

Insieme al primo amministratore nasce l'**azienda implicita**, con lui dentro.

---

## 3. Gli utenti del progetto

Sono gli utenti che stanno sul dispositivo e viaggiano col deploy: operatori, manutentori,
ingegneri d'impianto.

### Dove stanno

In `users.yaml`, **accanto** a `project.yaml` nella cartella del progetto — non dentro di esso.

```yaml
# <progetto>/users.yaml
users:
  - username: operatore1
    password_hash: "$argon2id$v=19$m=65536,t=3,p=4$..."
    role: Operator
    allowed_zones: ["sala_a", "sala_b"]
    session_ttl_secs: 28800    # 8 ore (predefinito)
    must_change_password: false
    remote_access: true        # entra anche da fuori la rete del pannello (spenta se manca)
```

Si gestiscono da **Configurazione → Sicurezza → Utenti**.

### Accesso da fuori la rete del pannello

Dal 18-12-2026 il pannello distingue **dove** sta chi chiama.

- **Dentro** = il loopback del pannello, oppure un indirizzo in una sottorete delle sue schede di rete. Esempio: il
  pannello ha `10.0.0.201/23`; un PC con `10.0.1.77` è dentro.
- **Da fuori** = tutto il resto: Internet, un'altra LAN, una VPN su un'altra sottorete.
- **IPv6**: dentro solo il loopback `::1` e i link-local `fe80::/10`. Ogni altro indirizzo IPv6 è da fuori.
- Le schede dei container (`veth`, `podman`, `docker`, `br-`…) e delle VPN (`tun`, `wg`, `ppp`…) non sono la rete
  del pannello. Anche una scheda punto-punto non lo è, con qualunque nome: il kernel marca così WireGuard e OpenVPN.
- La lista delle sottoreti si rilegge ogni 60 s: un DHCP che cambia rete si vede entro un minuto.

Dentro non cambia niente: il viewer è anonimo in sola lettura, come prima. Da fuori valgono tre regole:

1. Senza un token valido, ogni API e ogni WebSocket risponde **401 `login_richiesto`**. Non c'è il Viewer anonimo.
   La pagina del viewer si carica e mostra la schermata di accesso, che non si chiude.
2. Il login riesce solo per un utente con la spunta **«Accesso remoto»** (`remote_access: true`). Per un utente
   senza la spunta, dopo la password giusta, il login risponde **403 `accesso_remoto_negato`** e lo dice. Con una
   password sbagliata la risposta è il 401 di sempre, e conta per il blocco dei 5 tentativi.
3. Un token di un utente senza la spunta, preso in rete locale e portato fuori, risponde **403** su tutte e due le
   porte. La spunta si legge a ogni richiesta: toglierla ferma la richiesta successiva. Un socket dei tag o degli
   allarmi già aperto da fuori rilegge la spunta e la sessione ogni 2 s: quando non valgono più, si chiude con il
   codice `4403`. Ogni scrittura sul socket dei tag rilegge la spunta prima di scrivere. Il viewer aperto torna alla
   schermata di accesso.

La spunta sta in **Configurazione → Sicurezza → Utenti**, colonna «Accesso remoto». È **spenta di default**, anche
per gli utenti dei progetti che esistono già. L'**Admin del dispositivo** (§1) entra anche senza. Un utente LDAP non
ha la spunta: da fuori non entra.

> ⚠ **Prima di aggiornare un pannello raggiunto da Internet** (per esempio con un port forwarding sul router), date
> l'«Accesso remoto» a chi entra da lì. Dopo l'aggiornamento chi non ce l'ha vede la schermata di accesso.

Cosa resta dentro:

- il **kiosk** e il **viewer LVGL** sul pannello: parlano col runtime su `127.0.0.1`;
- la pagina di accettazione del certificato sulla porta HTTP (`8080`): non ha dati.

### Lo schermo remoto dal cloud: l'utente cloud e il suo ruolo

Dal 18-12-2026 lo **schermo remoto** (il tasto Viewer dell'IDE o della console, capitolo 18 §5.3) conta **sempre da
fuori**, anche se il tunnel arriva sul loopback. Chi apre lo schermo entra così:

1. **L'utente cloud** che ha aperto lo schermo entra senza un altro login, come `cloud:<email>`. Il ruolo viene dal
   suo ruolo nell'**azienda del pannello**, letto a ogni richiesta:

   | Nel cloud | Sul pannello |
   |---|---|
   | Amministratore dell'azienda | Admin |
   | Sviluppatore dell'azienda | Operator |
   | Amministratore di piattaforma | Admin |

2. **Un utente del pannello** può fare l'accesso dentro lo schermo. Segue le regole di sopra: serve la spunta
   «Accesso remoto». Il suo login vince sull'utente cloud. Il token di un utente senza la spunta non vale: con
   l'utente cloud si entra come l'utente cloud, senza l'utente cloud la risposta è 403. Un browser può avere ancora
   un login di prima del 18-12-2026, quando lo schermo remoto contava «dentro».
3. **Senza l'utente cloud** (per esempio un gateway di una versione precedente) lo schermo chiede il login del
   pannello, come da fuori.
4. **Dal link** `https://<gateway>/open/<pannello>#pagina=<id>` si entra con il login del cloud (punto 1), oppure con
   «Entra con un utente del pannello» (punto 2: serve la spunta). Il link non porta segreti: chi lo apre fa il login.
   Il link, il QR e l'origine dello schermo sono nel [capitolo 18](18_container_e_comunicazione.md) §5.3.

`cloud:<email>` vale come un utente del pannello per le soglie di scrittura dei tag, il `min_role` delle funzioni,
le conferme e il registro di audit (`tag.write`, `tag.write_denied`, `script.run`). Due differenze:

- un comando **critico** chiede la conferma e il motivo, ma non la password: il pannello non conosce la password del
  cloud. Chi ha aperto lo schermo ha già fatto il login del cloud, con la verifica in due passaggi se è accesa;
- il **reset completo** del pannello resta vietato dallo schermo remoto (capitolo 17).

**Come il pannello sa chi è.** Il gateway manda il nome e il ruolo (`X-SWS-Remote-User`, `X-SWS-Remote-Role`) con
una **firma** che copre tutti e due (`X-SWS-Remote-Signature`, HMAC col token del pannello). Un ruolo cambiato per
strada non passa la firma. La porta di gestione controlla la firma, toglie le firme e gira la richiesta alla porta
del viewer con un **segreto interno** (`X-SWS-Remote-Secret`): un valore casuale, nuovo a ogni avvio del runtime. La
porta del viewer crede alle intestazioni `X-SWS-Remote-*` **solo** con quel segreto **e** da `127.0.0.1`. Mandate
dalla LAN, da Internet o senza il segreto, non contano niente.

> ⚠ Un socket dei tag aperto dall'utente cloud tiene il ruolo che aveva all'apertura. Il gateway ricontrolla la
> sessione cloud a ogni richiesta HTTP, non dentro un socket già aperto. Un cambio di ruolo nell'azienda vale per i
> socket aperti dopo.

### I limiti della regola «da fuori»

Il pannello decide «dentro» o «da fuori» con l'indirizzo della connessione, e basta. Tre limiti, voluti:

- **Un viewer LVGL su un altro dispositivo**, fuori dalla rete del pannello, non ha un login: è rifiutato. Mettilo
  in una sottorete di una scheda del pannello. Il viewer LVGL sul pannello stesso usa `127.0.0.1` e non cambia.
- **Un reverse proxy nella LAN** davanti al pannello fa sembrare dentro tutte le richieste, perché il pannello vede
  l'indirizzo del proxy. `X-Forwarded-For` non si legge mai: lo scrive il client, quindi si può falsificare. Chi
  mette un proxy davanti al pannello deve chiedere lui il login.
- **Un container in rete bridge** (`install-container.sh --bridge`) può non vedere l'indirizzo vero di chi chiama:
  dipende dalla rete rootless di podman. Allora tutte le richieste sembrano dentro, come col proxy. L'installazione
  di default usa `Network=host` e vede l'indirizzo vero.

Il registro di audit scrive `auth.login_remote_refused` per ogni login rifiutato da fuori.

**Come si prova.** Il progetto di prova `sws-validator` ha la pagina «Remote link» (`v_p39`, gruppo «Phone»): mostra
chi è entrato e con che ruolo, e ha tre comandi: soglia Operator, soglia Admin e un comando critico. Il suo README dice quali utenti creare e cosa
guardare, dalla LAN, da fuori, dal link e dallo schermo del cloud. Un template non porta utenti (`users.yaml`): li
crei a mano, con password che usi solo per la prova.

### Password

Hash **Argon2id**, mai in chiaro né nei log né su disco. Un utente creato da un amministratore
nasce con `must_change_password`: al primo accesso l'API lo obbliga a cambiarla prima di
lasciargli fare altro. Ogni utente cambia la propria da **Utente → Cambia password**; un Admin
può reimpostare quella di chiunque.

**L'occhio.** Ogni campo password — nell'IDE, nella console, nel viewer web del pannello e sul
pannello LVGL — ha a destra un'icona a forma di occhio: un tocco mostra quello che si sta
scrivendo, un secondo lo nasconde. La password parte sempre nascosta e torna nascosta quando il
modulo si invia o la finestra si chiude; un valore già salvato e mascherato dal server resta
mascherato. Serve soprattutto col touch e la tastiera a schermo, dove una password si sbaglia
senza vedere dove: è chi scrive a decidere quando mostrarla, in condizioni di sicurezza. Da
tastiera Tab salta l'occhio e va al pulsante.

### Login

```bash
curl -k -X POST https://localhost:7444/api/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"username":"admin","password":"mia_password"}'
```

```json
{
  "token": "…",
  "expires_at_ms": 1735689600000,
  "role": "Admin"
}
```

Il token si manda come `Authorization: Bearer …`; i WebSocket, che dal browser non possono mandare
intestazioni, lo passano come `?token=…`.

```bash
curl -k -H "Authorization: Bearer $TOKEN" https://localhost:7444/api/project
```

### Sessioni e limiti

| | |
|---|---|
| Durata | 8 ore (`HMI_SESSION_TTL_SECS`), sovrascrivibile per utente con `session_ttl_secs` |
| Dove vivono | **in memoria**: un riavvio del runtime invalida tutti i token |
| Login sbagliati | **5 in 60 secondi** sullo stesso nome utente e si resta fuori (`HMI_LOGIN_RATE_LIMIT`, `HMI_LOGIN_RATE_WINDOW_SECS`) |

Le sessioni degli **utenti dell'installazione** sono invece persistite in `identita.db` e durano
8 ore scorrevoli, rinnovate a ogni uso: dietro un gateway che avvia e ferma container, una
sessione che muore al riavvio del processo butterebbe fuori chi sta lavorando.

Un deploy **non** butta fuori chi è collegato: riaprendo il progetto il runtime conserva le
sessioni degli utenti che esistono ancora con la stessa password, ruolo e zone.

---

## 4. I quattro ruoli (RBAC)

| Ruolo | Livello | Descrizione |
|-------|---------|-------------|
| **Viewer** | 1 | Sola lettura, nessuna interazione |
| **Operator** | 2 | Può interagire (pulsanti, ACK allarmi, slider) |
| **Supervisor** | 3 | Può modificare configurazione, ricette, funzioni |
| **Admin** | 4 | Accesso completo, gestione utenti, deploy |

| Azione | Viewer | Operator | Supervisor | Admin |
|--------|--------|---------|-----------|-------|
| Visualizzare sinottici | ✅ | ✅ | ✅ | ✅ |
| Visualizzare tag live | ✅ | ✅ | ✅ | ✅ |
| Visualizzare trend/storico | ✅ | ✅ | ✅ | ✅ |
| Scrivere tag (pulsanti/slider) | ❌ | ✅ | ✅ | ✅ |
| ACK allarmi | ❌ | ✅ | ✅ | ✅ |
| Shelving allarmi | ❌ | ❌ | ✅ | ✅ |
| Applicare ricette | ❌ | ✅ | ✅ | ✅ |
| Modificare configurazione | ❌ | ❌ | ✅ | ✅ |
| Git commit / tag | ❌ | ❌ | ✅ | ✅ |
| Git push / init / fork | ❌ | ❌ | ❌ | ✅ |
| Gestire utenti | ❌ | ❌ | ❌ | ✅ |
| Deploy / packaging | ❌ | ❌ | ❌ | ✅ |
| Eliminare progetto | ❌ | ❌ | ❌ | ✅ |

I ruoli sono gerarchici: un controllo scritto come «almeno Supervisor» lascia passare anche
l'Admin.

Lo shelving degli allarmi segue questa tabella dal 18-12-2026 (decisione 17). Prima il codice lo dava anche a
Operator. Vedi [Allarmi, «Shelving»](07_alarms.md#shelving-messa-in-silenzio-isa-182).

---

## 5. Le zone (ABAC)

Le zone limitano **quali pagine** un utente vede, dentro il ruolo che ha. Sono un secondo asse,
indipendente dal primo.

```yaml
# synoptics/sala_controllo.yaml
zones:
  - "sala_a"
  - "supervisore"
```

```yaml
# users.yaml
users:
  - username: operatore_a
    role: Operator
    allowed_zones: ["sala_a", "comune"]
  - username: supervisore
    role: Supervisor
    allowed_zones: ["sala_a", "sala_b", "comune", "supervisore"]
```

Vede la pagina chi ha **almeno una** zona in comune con quelle della pagina. Due liste vuote
valgono entrambe «nessuna restrizione»: una pagina con `zones: []` la vedono tutti, e un utente
con `allowed_zones: []` vede tutte le pagine.

Le zone decidono anche da quale pagina si apre il viewer, quando la pagina iniziale del progetto
non è fra quelle permesse.

---

## 6. Gli utenti dell'installazione, le aziende e la console

Gli utenti di `identita.db` sono un modello diverso da quelli del progetto: non stanno su un
impianto, stanno su un'installazione dell'IDE, e sono quelli che il cloud usa.

### Due ruoli, più un asse a parte

| Ruolo | Cosa può fare |
|---|---|
| **Sviluppatore** | lavora sui progetti dell'azienda |
| **Amministratore** | più i membri e le impostazioni dell'azienda |

Sono due e non quattro per scelta: sono i ruoli **dell'azienda**, non quelli dell'impianto.

A parte, su un asse suo, c'è l'**amministratore di piattaforma**: una spunta su un utente, non un
grado più alto. È chi approva le aziende. Un Admin di progetto non amministra la piattaforma, e
un amministratore d'azienda non deve poter approvare sé stesso.

### Le aziende

| Stato | Cosa comporta |
|---|---|
| `in_prova` | chi si registra prova l'editor con quote piccole |
| `approvata` | i pannelli si possono abbinare |
| `sospesa` | — |

Uno stato illeggibile vale `in_prova`: nel dubbio, il meno potente.

Ogni azienda ha una cartella sotto la radice dei progetti, un marchio facoltativo e tre quote:
`max_progetti_aperti` (quanti progetti può tenere **aperti insieme**, perché ogni progetto aperto
è un container da avviare — non il numero totale), `max_pannelli` e `max_byte`.

### Entrare: password, PIN, «ricordami»

Un utente dell'installazione entra con email e password. Nel cloud la schermata d'accesso sta su
**`/login`** (per esempio `https://sws.soligo.net/login`): salva questo indirizzo tra i segnalibri. Fino
al 18-12-2026 stava su `/accedi`. Il vecchio indirizzo funziona ancora: risponde **308** verso
`/login` e tiene la query (`/accedi?registrati` apre `/login?registrati`). I link già spediti per
posta, per esempio «il tuo account è attivo», portano quindi alla pagina giusta.

Dalla 2.23.8, nella stessa schermata:

- **«Ricordami su questo browser per 30 giorni»**: la sessione dura 30 giorni invece di 8 ore, e
  come quella normale si rinnova a ogni uso;
- **«Entra con un PIN via e-mail»**, se l'installazione ha la posta configurata (console → Posta):
  arriva un codice di otto simboli, valido 10 minuti e una volta sola. La password non cambia.

I tentativi sbagliati di password e di PIN si contano **insieme**: cinque in cinque minuti
bloccano quell'indirizzo per cinque minuti, e il PIN in volo si butta.

### La posta dell'azienda (gateway)

Ogni azienda può avere la sua posta: console → Aziende → la scheda dell'azienda → «Posta
dell'azienda». La imposta anche chi amministra l'azienda, non solo la piattaforma, e il pulsante
«Invia» manda una prova con la posta salvata. La usano i progetti dell'azienda nel cloud che non
hanno una posta propria nelle Notifiche; se l'azienda non ne ha una, si usa quella
dell'installazione (console → Posta). Il PIN e il codice della registrazione partono sempre dalla
posta dell'installazione.

### Registrarsi da soli (gateway)

Un gateway acceso con **`--gateway-registrazione`** (o `HMI_GATEWAY_REGISTRAZIONE=1`) e con la
posta configurata mostra anche **«Crea un account»**. Chi si registra accetta le condizioni d'uso e
approva a parte le clausole del punto 14, riceve un codice per posta e, scrivendolo, entra: nasce
con **un'azienda sua**, di cui è Sviluppatore, con 3 progetti, 1 pannello e 1 GB di spazio. Vede solo i suoi
progetti, non entra nella console e non invita nessuno. Nella prima casella dichiara anche di agire
per la sua attività di impresa o professionale e di essere maggiorenne.

Le condizioni e l'informativa sono in `/condizioni` e `/privacy`. Dal 17-12-2026 esistono solo sul
gateway con i testi legali accesi: **`--gateway-testi-legali`** (o `HMI_GATEWAY_TESTI_LEGALI=1`).
`--gateway-registrazione` li accende anche da sola, perché chi si registra li accetta. Con
`--gateway-testi-legali` i due testi restano anche a registrazione chiusa: chi ha un account li
può rileggere. Un pannello, un IDE locale o il gateway di un cliente rispondono 404: i testi sono
quelli del servizio di Soligonet. Dove i testi esistono, la schermata d'accesso mostra
«Privacy · Condizioni d'uso» sotto il modulo della password e sotto la richiesta del PIN. In
inglese aggiunge «(in Italian; the Italian text prevails)».

La pagina iniziale del gateway (`/`) segue la stessa regola dal 18-12-2026. Legge `testi_legali` da
`/api/identita/stato`. Se il valore è `false`, toglie i link Privacy e Condizioni dal piè di pagina e
dall'avviso sotto i profili, con la nota in inglese. Senza JavaScript, o se la richiesta non riesce,
i link restano: sono solo link.

Per costruzione la schermata non dice mai se un indirizzo è iscritto: registrarsi con un
indirizzo che ha già un account, o chiedere un PIN per uno che non ce l'ha, risponde allo stesso
modo, e all'iscritto arriva una e-mail che lo avvisa.

L'interruttore è spento di default, e va acceso di proposito: i testi di `docs/legale/` sono
ancora una bozza da rivedere.

**Quanto dura un account registrato.** Solo per chi si è registrato da sé; gli utenti creati da un
amministratore d'azienda li gestisce l'azienda.

- **Dopo 12 mesi senza accessi** parte un'e-mail di avviso (con la posta d'installazione). Se nei
  30 giorni seguenti nessuno entra, l'account si cancella con la sua azienda personale e i suoi
  progetti. Basta entrare una volta per fermare il conto. Senza posta l'avviso non parte, e quindi
  nessuno si cancella per inattività.
- **Chiudere l'account**: dal menu col proprio nome, «Chiudi l'account…», con la password. Da
  subito non si entra più; dopo 30 giorni l'account si cancella. Entro quei 30 giorni la
  piattaforma può riattivarlo dalla console, e la riattivazione annulla la chiusura.
- **Una registrazione mai confermata** sparisce dopo 30 giorni.
- **Il registro delle attività** del gateway si tiene 12 mesi: le voci più vecchie si tolgono.

Tutto questo lo fa un giro quotidiano del gateway, che parte cinque minuti dopo l'avvio.

### Lo spazio di un'azienda (gateway)

Il limite di spazio è `max_byte` dell'azienda: si scrive dalla console (Aziende), in GB da 1024³ byte. Chi si
registra ha **1 GB**. Dal 18-12-2026 hanno 1 GB anche le aziende personali nate prima, una volta sola: un
«nessun limite» scritto dopo dalla console resta.

Lo spazio usato è la somma dei file nella cartella dell'azienda: progetti, immagini, backup, la libreria dei
simboli e lo storico (`history/`). Lo vedono:

- chi lavora, nell'elenco dei progetti: «Spazio: X di Y», sempre. Sopra l'85% c'è anche un avviso colorato;
- chi amministra la piattaforma, in console → Risorse: usato e totale per ogni azienda, con progetti e storico
  separati.

Con lo spazio pieno:

- **si rifiuta** quello che aggiunge file: un progetto nuovo (anche con «Duplica» e con l'upload), una pagina,
  un'immagine, una sezione del progetto, un import, un backup nuovo, un commit, un report generato a mano, un
  simbolo della libreria. L'IDE mostra «Lo spazio è esaurito: X di Y»;
- **passa sempre** il resto: leggere, cancellare, scrivere i tag, confermare gli allarmi, applicare una ricetta,
  pulire lo storico, ripristinare un backup, cambiare la ritenzione e i backup (servono a liberare spazio);
- **lo storico non si ferma mai**: conta nello spazio, ma fermarlo perderebbe dati dell'impianto. Per questo
  un'azienda può passare il limite anche da sola;
- il controllo chiede «è già pieno?» **prima** della scrittura: una scrittura sola può passare il limite della
  sua misura, e la successiva è rifiutata. Niente si cancella.

Il gateway tiene la misura 30 secondi solo se è sotto l'85%; vicino al limite misura a ogni salvataggio, così
chi libera spazio salva subito. Ogni scrittura che passa aggiunge la sua misura (`Content-Length`) a quella
tenuta: una raffica di upload arriva all'85% e fa misurare di nuovo. Una scrittura senza misura e un progetto
nuovo fanno dimenticare la misura tenuta. Un IDE locale o un pannello (senza gateway) controlla lo spazio solo quando
nasce un progetto.

**L'interruttore.** `--gateway-quota-spazio off` (o `HMI_GATEWAY_QUOTA_SPAZIO=0`) spegne i rifiuti: lo spazio si
misura e si mostra lo stesso, l'avviso dell'elenco dei progetti non compare e la console dice che la quota è
spenta. Acceso per difetto. Serve quando un'area supera già il suo limite il giorno in cui la quota arriva.

### La console

Aziende, persone, pannelli, marchi, risorse, posta e impostazioni dell'installazione si governano
dalla **console**. Ci entra chi è **amministratore di piattaforma** oppure amministratore di
almeno un'azienda; su un dispositivo la console non esiste e nessuno ci entra.

---

## 7. Le due porte

| Porta | Senza utenti | Con utenti |
|-------|---|---|
| **7443** viewer | 401 `abbinamento_richiesto`, salvo le rotte pre-auth del §1 | dentro la rete del pannello autenticazione **facoltativa** — senza token si è Viewer anonimo; **da fuori obbligatoria**, e solo per chi ha «Accesso remoto» (§3) |
| **7444** gestione | 401 `abbinamento_richiesto`, salvo le rotte pre-auth del §1 | **obbligatoria** — senza token 401; da fuori solo per chi ha «Accesso remoto» |

I file della SPA (le pagine, gli script, i font, le immagini) non chiedono un token, su tutte e due le porte: senza
di loro non si vede la pagina di accesso. Fra questi file c'è `/THIRD-PARTY-NOTICES.txt`, le licenze dei componenti
di terze parti: anche chi non ha un account deve poterle leggere. Con `--no-admin` la 7444 non serve la SPA: il
fascicolo resta sulla 7443.

**Viewer anonimo** (7443 con utenti, senza token, dalla rete del pannello): vede i sinottici e i tag live nei limiti
delle zone, non scrive tag, non riconosce allarmi e non entra in configurazione. Un token scaduto o sconosciuto vale
come nessun token: si resta anonimi, e le rotte che scrivono continuano a chiedere il ruolo. Da fuori la rete del
pannello l'anonimo non c'è: vedi «Accesso da fuori la rete del pannello» nel §3. Anche `GET /api/project`, pre-auth
per il viewer della rete locale, da fuori vuole il login.

Non esiste un'impostazione per spegnere l'accesso anonimo sulla 7443 dalla rete del pannello. Se la 7443 non deve essere
raggiungibile, la si chiude a livello di rete; sul pannello la **7444 ascolta già solo su
`127.0.0.1`** (`--no-admin`) e si raggiunge con un tunnel SSH o dal cloud. Vedi il
[capitolo 17](17_sicurezza.md).

---

## 8. Audit log

| Evento | Cosa viene registrato |
|--------|----------------------|
| Login / Logout | Username, IP, timestamp, esito |
| Login rifiutato da fuori la rete del pannello (`auth.login_remote_refused`) | Username, timestamp |
| Codice di abbinamento sbagliato | timestamp |
| Abbinamento riuscito | utente creato, se locale o dal cloud |
| Primo amministratore dell'installazione | email |
| Scrittura tag | Username, tag ID, valore scritto, timestamp |
| ACK allarme | Username, alarm ID, timestamp |
| Modifica progetto | Username, tipo modifica, timestamp |
| Deploy | Username, target, esito, timestamp |

Il log è un JSONL append-only in `<config>/audit.jsonl`, concatenato per hash — dove `<config>`
è `--config`, cioè `/var/hmi/config` di default, `/data/user/hmi/config` sul pannello e `.run/config`
nello stack di sviluppo. Con `HMI_AUDIT_KEY` è anche firmato; senza, resta *tamper-evident* ma non
*tamper-resistant*, e il runtime lo dice all'avvio.

```bash
tail -f /data/user/hmi/config/audit.jsonl | jq '.'
```

---

## 9. Le credenziali del progetto (`secrets.yaml`)

Le password e i token che il progetto usa per **collegarsi** (broker MQTT, HomeAssistant, OPC-UA, Postgres,
ODBC, SMTP, bot Telegram) non stanno in `project.yaml`: vivono in `secrets.yaml`, nella stessa cartella, con
permessi `0600`. Sono sette campi, con una chiave stabile per id:

```yaml
# secrets.yaml — 0600, mai in git, mai in un export condiviso
datastores.pg1.password: ...
notifications.smtp.password: ...
notifications.telegram.bot_token: ...
sources.broker.password: ...
sources.casa.token: ...
```

Il runtime li rimette a posto al caricamento, quindi per tutto il resto del codice il progetto è quello di
sempre. **Un solo punto scrive**: `scrivi_progetto` estrae i segreti, scrive `secrets.yaml` e poi
`project.yaml`, entrambi in modo atomico.

**Fuori dal runtime escono mascherati.** Ogni lettura via HTTP (`GET /api/project`) e ogni lettura
dell'assistente IA sostituisce i sette valori con `********`: il browser non li vede mai, e nemmeno il
fornitore del modello. Rimandare indietro il segnaposto vuol dire «non toccare»; il valore vero lo rimette il
runtime prima di scrivere.

**Dove viaggiano**: col deploy e col backup sì (un dispositivo senza credenziali non si collega a niente), con
l'export condiviso no — a meno della casella «Includi i segreti», spenta di default. In git mai:
`secrets.yaml` finisce in `.gitignore`, e se un repository lo aveva già tracciato il commit successivo lo toglie
dall'indice e lo dice.

**Un progetto salvato prima del 22-09-2026** ha ancora i valori in chiaro dentro `project.yaml`: alla prima
apertura il runtime fa un backup dell'intera cartella e poi li sposta, lasciando una riga nell'audit log. Quello
che era già finito in un backup, in un export o in un commit **resta in chiaro**: la storia non si riscrive, e
il rimedio è ruotare le credenziali.

Da non confondere con le password **degli utenti** di questo capitolo, che sono hash Argon2id e non sono
recuperabili: quelle dicono chi può entrare, queste dicono come il progetto parla con il mondo.

---

## Riferimenti nel codice

| Cosa | Dove |
|---|---|
| La decisione sulla fonte | `runtime/crates/hmi-web/src/router.rs:1644` (`fonte_autenticazione`) |
| I due middleware | `router.rs:2166` (`require_auth`), `router.rs:2351` (`optional_auth`) |
| Abbinamento, codice, Admin del dispositivo | `runtime/crates/hmi-web/src/abbinamento.rs` |
| Primo accesso dell'installazione | `router.rs:1811` (`identita_stato`), `router.rs:1851` |
| Utenti del progetto, Argon2id, ruoli | `runtime/crates/hmi-auth/src/lib.rs` |
| «Da fuori» e la spunta «Accesso remoto» | `router.rs` (`regola_da_fuori`, `rifiuto_da_fuori`), `hmi-web/src/netif.rs` (`richiesta_esterna`) |
| L'utente cloud dello schermo remoto e il suo ruolo | `schermo.rs` (`verso_il_viewer`, `fiducia_interna`, `SchermoRemoto`), `abbinamento.rs` (`firma_identita`), `tunnel/gateway.rs` (`ruolo_cloud`) |
| Utenti dell'installazione, aziende, quote | `runtime/crates/hmi-identita/src/lib.rs` |
| Zone | `router.rs:6623` (`zone_allowed`) |
| La scorciatoia di sviluppo e il suo rifiuto | `runtime/crates/hmi-runtime/src/main.rs:1139` |

---

← [Indice](MAIN.md) | [← Historian](08_historian.md) | [Successivo → Deployment](10_deployment.md) →
