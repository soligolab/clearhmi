← [Indice](MAIN.md) | [← Sicurezza](17_sicurezza.md)

---

# 18 — Il container e la comunicazione

> Per chi installa ClearHMI in un impianto o in un cloud aziendale: **cosa gira dove, quali porte aprire, cosa passa
> sulla rete, come si diagnostica**. Ogni sezione finisce con i riferimenti al codice, per chi vuole vedere come è
> fatto davvero. Misurato sul codice il 19-10-2026.

---

## In breve

ClearHMI è **un'immagine sola**, `ghcr.io/soligolab/clearhmi-runtime`, che fa tre mestieri diversi a seconda degli argomenti
con cui parte:

| Ruolo | Dove | Cosa fa | Chi la avvia |
|---|---|---|---|
| **Runtime del pannello** | TC620, WP630, un PC in reparto | acquisisce dal campo, calcola allarmi e storico, serve le pagine agli operatori e la gestione all'IDE | `systemd` dell'utente, dal quadlet `clearhmi-runtime.container` |
| **Gateway del cloud** | il VPS (`sws.soligo.net`) | una porta sola davanti a tutti i progetti: login, console, apertura e chiusura dei container di progetto, tunnel dei pannelli | `systemd` dell'utente, dal quadlet `clearhmi-gateway.container` |
| **Container di progetto** | il VPS, uno per progetto aperto | l'IDE di quel progetto, con la sua acquisizione e il suo storico | il gateway, via API di podman |

Sul pannello, accanto al runtime, può girare un secondo container della **stessa immagine**, il **viewer LVGL**, che
disegna le pagine direttamente sullo schermo invece di passare dal browser.

```mermaid
flowchart LR
  subgraph Impianto["Rete dell'impianto"]
    OP["Operatore<br/>(browser o schermo del pannello)"]
    subgraph Pannello["Pannello (TC620 / WP630)"]
      K["Chromium kiosk"]
      L["Viewer LVGL<br/>(container)"]
      R["clearhmi-runtime<br/>(container)"]
    end
    CAMPO["Campo: PLC, MQTT,<br/>OPC UA, Modbus…"]
    IDEL["IDE in LAN"]
  end
  subgraph Cloud["Cloud (VPS)"]
    T["Traefik<br/>80 / 443"]
    G["clearhmi-gateway"]
    P1["sws-p-…<br/>container di progetto"]
  end
  REG["ghcr.io<br/>(registry)"]
  BROW["Browser dell'ingegnere"]

  OP -->|7443| R
  K -->|127.0.0.1:7443| R
  L -->|127.0.0.1:7443| R
  R <-->|protocolli di campo| CAMPO
  IDEL -->|7444| R
  R -->|"tunnel WSS uscente<br/>tunnel.soligo.net:443"| T
  BROW -->|"HTTPS sws.soligo.net"| T
  T --> G
  G --> P1
  P1 -->|"/dev/&lt;pannello&gt;"| G
  R -.->|aggiornamenti| REG
  G -.->|immagine dei progetti| REG
```

---

## 1. Com'è fatta l'immagine

### 1.1 Base e contenuto

| | aarch64 (pannelli) | x86_64 (server, cloud) |
|---|---|---|
| Base | Ubuntu 24.04 | Ubuntu 24.04 |
| Binari | `clearhmi-runtime`, e con `WITH_LVGL=1` anche `clearhmi-lvgl-viewer` | idem (dal 10-11-2026) |
| Python | `python3` + `RestrictedPython` (la sandbox degli script, obbligatoria) | idem |
| Strumenti | `git`, `openssh-client`, `curl`, `ca-certificates` | idem |
| Grafica (solo con LVGL) | SDL2, EGL/GLES, Mesa, DRM, GBM, FreeType, `fonts-dejavu-core` | DRM, FreeType, `fonts-dejavu-core`: il minimo per far partire il viewer. SDL2 è statico nel binario, niente EGL né Mesa |
| Font extra | `/etc/hmi/fonts/`: Noto Emoji, DSEG7/DSEG14, DotGothic16 (licenze OFL accanto) | idem |

Sull'x86_64 il viewer non disegna su uno schermo: serve all'**istantanea** (`--istantanea`), la foto di una pagina
fatta dallo stesso motore LVGL del pannello. L'assistente dell'IDE la chiede con lo strumento `istantanea_pagina` per
guardare le pagine che compone, e nel cloud gateway e container dei progetti girano su questa immagine. Fino al
10-11-2026 l'immagine x86_64 portava il solo runtime e lo strumento, nel cloud, rispondeva che il viewer mancava.
`build_container_x86_64.sh --no-lvgl` costruisce l'immagine senza.

Le immagini si pubblicano con un tag per architettura: `latest-arm64` / `latest-amd64` (canale stabile),
`rc-arm64` (canale di prova), più un tag per ogni commit (`<hash>-arm64`) e per ogni versione.

### 1.2 Le cartelle

| Percorso nel container | Contenuto | Da dove viene |
|---|---|---|
| `/usr/local/bin/` | `clearhmi-runtime`, `clearhmi-lvgl-viewer` | immagine |
| `/var/hmi/www/` | l'interfaccia (viewer e IDE), già compilata | immagine |
| `/var/hmi/templates/` | i modelli di progetto | immagine |
| `/var/hmi/catalogo/dispositivi/` | il catalogo dei dispositivi di campo | immagine |
| `/usr/share/hmi/quadlet/` | i quadlet e l'installer della **stessa versione** (il «quadlet che viaggia») | immagine |
| `/etc/ssh/ssh_known_hosts` | le chiavi di GitHub e GitLab, per git via SSH | immagine |
| `/var/hmi/config/` | configurazione dell'istanza: certificati, sessioni, utenti del dispositivo, impronte dei dispositivi conosciuti, `sicurezza.yaml`, stato degli aggiornamenti | **volume** |
| `/var/hmi/projects/` | i progetti, ognuno con storico (`history/`), backup e ricette | **volume** |
| `/var/hmi/logs/` | il log del runtime, un file JSONL al giorno (`runtime-AAAA-MM-GG.jsonl`) | **volume** |

Sul pannello i volumi stanno in `/data/user/hmi/{config,projects,logs}`; nel cloud in `~/sws-vps/`.

### 1.3 Avvio, salute, etichette

- **Entrypoint**: `clearhmi-runtime`. Gli argomenti predefiniti dell'immagine sono quelli del **pannello**: viewer sulla
  7443, gestione sulla 7444 in modalità ristretta (`--no-admin`). Gateway e container di progetto li sostituiscono
  (sezioni 3 e 4).
- **Healthcheck**: ogni 30 s, `curl /health` sulla 7443 o sulla 7444. Con `Notify=healthy` nel quadlet, systemd
  considera il servizio avviato solo quando il container è *healthy*: è quello che permette a un aggiornamento
  difettoso di tornare indietro da solo.
- **Licenza**: `LICENSE` e `LICENSING.md` in `/usr/share/hmi/licenza/`; l'etichetta dice
  `AGPL-3.0-only OR LicenseRef-SWS-Commercial` (doppia licenza dalla 2.26.0).
- **Etichette**: versione, licenza, e `net.soligo.sws.novita.{it,en}` / `compat.{it,en}` (le Novità e gli avvisi di
  compatibilità che il pannello mostra **prima** di aggiornare), `net.soligo.hmi.quadlet` (la versione dei quadlet).
- **Variabile `HMI_TUNNEL_URL`** già impostata a `wss://tunnel.soligo.net/tunnel/v1`: un pannello nuovo collegato a
  internet sa da sé dove chiamare per farsi abbinare. `install-container.sh --senza-cloud` la spegne.

> Riferimenti: `deploy/container/Containerfile.aarch64`, `Containerfile.x86_64`, `scripts/build_container.sh`.

---

## 2. Sul pannello

### 2.1 Il servizio `clearhmi-runtime`

> Fino alla 2.28 i servizi, i container e i binari si chiamavano `sws-runtime` e `sws-lvgl-viewer`. Un pannello passa
> ai nomi nuovi quando accetti l'aggiornamento dei servizi; dati, impostazioni e abbinamento restano. Su un pannello
> non ancora passato, nei comandi usa il nome vecchio.

Il quadlet `~/.config/containers/systemd/clearhmi-runtime.container` (lo scrive `install-container.sh`):

| Riga | Perché |
|---|---|
| `Network=host` (predefinito) | il multicast **mDNS** deve raggiungere la LAN, perché l'IDE trovi il pannello con «Cerca». `--bridge` all'installazione usa invece `PublishPort=7443/7444` |
| `Volume=/data/user/hmi/{config,projects,logs}` | i dati sopravvivono a ogni aggiornamento dell'immagine |
| `Volume=/run/dbus/system_bus_socket` e il bus utente `/run/user/1000/bus` | il runtime **commuta lo schermo** (Chromium o LVGL) e **avvia l'aggiornamento** parlando con systemd via D-Bus |
| `AddDevice=-/dev/ttyCOM1…`, `ttyS*`, `ttymxc*`, `ttyUSB*`, `ttyACM*` | le porte seriali per Modbus RTU; il `-` vuol dire «se esiste» |
| `UserNS=keep-id`, `--group-add keep-groups` | il container gira come l'utente del pannello, con i suoi gruppi (`dialout` per le seriali) |
| `AutoUpdate=registry` | `podman auto-update` confronta il tag col registry e scarica l'immagine nuova |
| `Notify=healthy` | il servizio è «partito» solo quando l'healthcheck passa |
| `Environment=SWS_IMAGE=…:latest-arm64` | il runtime sa **quale canale** segue (stabile o prova) |
| `Timezone=local` | l'ora del pannello, non UTC: conta per le finestre di aggiornamento e gli orologi |

### 2.2 Lo schermo: Chromium o LVGL

Il progetto dichiara il motore (`target.kind`: `web`, `lvgl_framebuffer`, `lvgl_wayland`). All'apertura di un
progetto il runtime **commuta da sé** via D-Bus:

- **web**: Chromium in modalità kiosk (`chromium@main-app.service`, unità di sistema) su `http://127.0.0.1:7443`;
- **LVGL**: il container `clearhmi-lvgl-viewer` (unità utente), stessa immagine, `Network=host`, che legge pagine e dati
  da `http://127.0.0.1:7443` come farebbe un browser e disegna con SDL su X11/Wayland.

La modalità di configurazione del pannello (STOP tenuto premuto all'accensione) **non si tocca**: il runtime aspetta
che il launcher si decida e, nel dubbio, non prende lo schermo.

### 2.3 L'installazione

`install-container.sh` (dentro l'immagine e nel repo) installa o aggiorna:

| Opzione | Effetto |
|---|---|
| `--image <archivio>` | installa da un archivio `.tar.gz` (pannello senza internet) |
| `--pull` / `--pull-only` | scarica dal registry |
| `--tag <tag>` | canale o versione (`latest-arm64`, `rc-arm64`, `<versione>-arm64`) |
| `--data <dir>` | dove stanno i volumi (predefinito `/data/user/hmi`) |
| `--bridge` | rete bridge con porte pubblicate invece di `Network=host`. Il runtime potrebbe non riconoscere lo schermo del pannello come locale (dipende da come podman inoltra le porte): allora il PIN del dispositivo non apre il pannello di controllo e il codice di abbinamento si legge solo nel log. Serve il PIN del progetto |
| `--senza-cloud` | il pannello non chiama mai il cloud |
| `--tunnel`, `--tunnel-nome`, `--tunnel-token` | un tunnel configurato a mano (tutti e tre o nessuno) |
| `--solo-unita` | riscrive solo i quadlet, dalla versione dell'immagine (lo lancia il runtime stesso) |
| `--uninstall`, `--purge` | toglie il servizio; con `--purge` anche i dati |

### 2.4 L'aggiornamento

```mermaid
sequenceDiagram
  participant IDE as IDE o schermo del pannello
  participant R as clearhmi-runtime
  participant SD as systemd utente (D-Bus)
  participant PU as podman auto-update
  participant REG as ghcr.io
  R->>REG: elenca i tag del canale (senza credenziali)
  R-->>IDE: «c'è la 2.x.y» + Novità e avvisi (etichette)
  IDE->>R: Aggiorna ora / finestra programmata
  R->>R: istantanea dei dati
  R->>SD: avvia podman-auto-update.service
  SD->>PU: avvia
  PU->>REG: scarica l'immagine nuova (stesso tag)
  PU->>SD: riavvia clearhmi-runtime
  Note over PU,SD: se non diventa healthy → torna alla precedente
  R-->>IDE: «aggiornato: confermi, rimandi, torni indietro?»
```

- **Canali**: il tag dell'immagine *è* il canale — `latest-<arch>` stabile, `rc-<arch>` di prova; un tag di
  versione o di commit è «fissato» e non si aggiorna.
- **Finestra**: si può approvare una versione per un giorno e un'ora, o lasciare il pilota automatico.
- **Dopo**: il pannello chiede conferma; «torna indietro» rimette l'immagine precedente (`immagini.sh`, sull'host) e,
  se serve, i dati dell'istantanea.
- **Quadlet**: se la versione nuova porta quadlet più recenti, il pannello lo dice e li riscrive con
  `install-container.sh --solo-unita` (riavvio in più).

> Riferimenti: `deploy/container/clearhmi-runtime.container`, `clearhmi-lvgl-viewer.container`, `install-container.sh`,
> `immagini.sh`; `hmi-web/src/display_target.rs`, `aggiornamento.rs`, `aggiornamento_finestra.rs`,
> `conferma_aggiornamento.rs`, `istantanea_dati.rs`, `quadlet.rs`.

---

## 3. Nel cloud

### 3.1 Il VPS

```mermaid
flowchart TB
  NET["Internet"] -->|":80 → redirect 443"| T
  NET -->|":443 sws.soligo.net"| T
  NET -->|":443 tunnel.soligo.net"| T
  subgraph VPS["VPS — podman rootless, utente debian"]
    T["Traefik v3<br/>Let's Encrypt"]
    subgraph RETE["rete podman sws-rete"]
      G["clearhmi-gateway :8444"]
      P1["sws-p-&lt;azienda&gt;-&lt;progetto&gt; :8444"]
      P2["sws-p-… :8444"]
    end
    SOCK["socket API di podman"]
    DISK["~/sws-vps/progetti/&lt;azienda&gt;/&lt;progetto&gt;"]
  end
  T -->|"http://clearhmi-gateway:8444"| G
  G -->|"API: crea, avvia, ferma"| SOCK
  G -->|"http, per IP sulla rete"| P1
  G --> P2
  P1 --- DISK
```

| Pezzo | Quadlet | Cosa espone |
|---|---|---|
| **Traefik** | `traefik.container` | **80** (solo redirect a 443) e **443**; certificati Let's Encrypt (sfida HTTP); un router per `sws.soligo.net` e uno per `tunnel.soligo.net`, entrambi verso `http://clearhmi-gateway:8444` |
| **Rete** | `sws-rete.network` | rete interna dei servizi: nessuna porta pubblicata fuori da Traefik |
| **Gateway** | `clearhmi-gateway.container` | niente verso l'esterno; monta i progetti di tutte le aziende e il socket di podman |
| **Container di progetto** | creati dal gateway | niente verso l'esterno; il gateway li raggiunge per IP sulla rete |

Altre regole del VPS: `net.ipv4.ip_unprivileged_port_start = 80` (Traefik lega 80/443 senza root), fail2ban, gli
aggiornamenti di sicurezza automatici del sistema.

### 3.2 Il gateway

Il gateway è `clearhmi-runtime` con `--gateway --gateway-immagine <immagine> --gateway-rete sws-rete`, solo la porta
8444 e nessun viewer.

- **La pagina la serve lui**: login, elenco dei progetti, console delle aziende, e il «guscio» dell'IDE
  (`index-admin.html` e `/assets/`), che è pubblico perché uguale per tutti.
- **La radice e il login**: `/` è la pagina di presentazione; `/login` è l'IDE, che apre il login o l'elenco dei
  progetti. Fino al 18-12-2026 (fase D9) il login stava su `/accedi`. Ora `/accedi` risponde **308** verso `/login`,
  con la query, sullo stesso nome e su un percorso fisso: non porta mai a un altro sito. I segnalibri e le e-mail già
  spedite funzionano ancora.
- **I dati li serve il container**: tutto quello che sta sotto `/p/<azienda>/<progetto>/` e non è il guscio viene
  rigirato al container di quel progetto.
- **Apre su richiesta**: la prima chiamata a un progetto chiuso lo apre e aspetta. Il **tetto** dei progetti aperti
  per azienda **si rifiuta**, non si fa posto chiudendo quello di un altro.
- **Chiude i fermi**: «fermo» vuol dire nessun browser collegato (nessun WebSocket); dopo **20 minuti** il container
  si spegne.
- **Riadotta**: al riavvio ritrova i container lasciati accesi e li riprende in carico.
- **Segreto**: `<config>/segreto_gateway`, generato una volta e tenuto (permessi `0600`): i container riadottati lo
  conoscono, rigenerarlo li renderebbe irraggiungibili.
- **Lo schermo dei pannelli e il suo link**: `/screen/<pannello>/` e `/open/<pannello>` (§5.3). Con
  `--gateway-schermo-host <nome>` gli schermi vanno su un nome loro, separato dall'IDE.

### 3.3 Il container di progetto

Creato dal gateway via API di podman:

| | |
|---|---|
| Nome | `sws-p-<azienda>-<progetto>` (`-` per l'azienda implicita: `sws-p---CasaDemo`) |
| Immagine | quella di `--gateway-immagine` |
| Volume | `~/sws-vps/progetti/<azienda>/<progetto>` → `/progetto` (lettura e scrittura) |
| Argomenti | `--project /progetto --admin-port 8444 --auth-delegata` — niente viewer, niente `--no-admin` |
| Ambiente | `SWS_SEGRETO_GATEWAY` (per riconoscere il gateway: un segreto solo di questo container, ricavato da quello del gateway), `SWS_CHIAVE_RITORNO` (per farsi riconoscere da lui) |
| Rete | `sws-rete`, alias col nome del container |

`--auth-delegata` vuol dire che il container **non fa login**: si fida dell'identità che il gateway gli passa
nelle intestazioni, ma solo se accompagnata dal segreto (sezione 6).

**Quote**: lo spazio di un'azienda è la somma delle cartelle dei suoi progetti (storico compreso, e anche i progetti
archiviati); avvisa avvicinandosi al limite. Quando è pieno rifiuta i progetti nuovi e, dal 18-12-2026, anche i
salvataggi che fanno crescere i file: il gateway li ferma prima di girarli al container, che non ha l'archivio
identità. Lo storico non si ferma mai. Dettagli nel capitolo 9, «Lo spazio di un'azienda».

> Riferimenti: `deploy/vps/` (quadlet, `traefik/`, `sistema/`), `hmi-web/src/gateway/` (`progetti.rs`, `podman.rs`,
> `rotte.rs`, `inoltro.rs`, `ritorno.rs`), `projects.rs` (`quota_spazio`), `quota.rs` (`scrittura_che_cresce`).

---

## 4. Le porte

| Porta | Chi ascolta | Dove | A chi serve | Note |
|---|---|---|---|---|
| **7443** | runtime del pannello | `0.0.0.0` (`127.0.0.1` con `--kiosk`) | operatori: pagine, dati vivi, comandi, login | HTTP, o HTTPS se il TLS è attivo. Da fuori le reti del pannello chiede il login, e solo per chi ha «Accesso remoto» ([capitolo 09](09_auth_rbac.md) §3) |
| **7444** | runtime del pannello (`--no-admin`) | `0.0.0.0` | l'IDE: deploy, utenti, backup, aggiornamento, storico, log | **API ristretta**, nessuna interfaccia; autenticata tranne l'abbinamento e il pannello di controllo del dispositivo (PIN di servizio) |
| **8444** | gateway e container di progetto | rete interna del VPS | Traefik e il gateway | non esposta |
| **8080** | runtime con TLS attivo (`--http-port`) | `0.0.0.0` | browser al primo accesso | pagina per accettare il certificato autofirmato e scaricarlo (`/cert`) |
| **80 / 443** | Traefik | VPS | Internet | `sws.soligo.net` (IDE e console), `tunnel.soligo.net` (pannelli) |
| **5353/udp** | mDNS del runtime | LAN | l'IDE che «Cerca» | servizio `_sws._tcp.local.` |
| 8460 / 8090 | IDE «da cliente» sul PC (`start_editor.sh`) | PC | chi progetta | solo per installazioni dell'IDE su un PC |

> **Erano 8443 e 8444 fino al 21-10-2026.** La coppia si è spostata per lasciare la 8443 all'API REST di OpenPLC,
> che sul dispositivo deve poter girare accanto a ClearHMI e restare usabile anche da sola, con i suoi strumenti. Le due
> porte restano **adiacenti** perché l'IDE deduce la porta del viewer come «admin − 1»: lasciando l'IDE sulla 8444,
> il bottone «Viewer ↗» avrebbe aperto OpenPLC. Il **gateway nel cloud resta sulla 8444**: è una porta interna alla
> rete del VPS, non è esposta e non collide con niente. Un pannello già installato si sposta da sé
> all'aggiornamento, perché il quadlet viaggia con l'immagine; un dispositivo registrato a mano con `:8444`
> nell'URL va corretto una volta.

**Da aprire su un firewall di impianto**: la **7443** verso chi deve vedere le pagine, la **7444** verso chi usa
l'IDE in LAN. Una 7443 aperta verso Internet (un port forwarding) chiede il login a tutti, e fa entrare solo gli
utenti con «Accesso remoto». La **8080** non serve sul pannello in container: l'immagine non la apre. **In uscita**, se il
pannello deve essere raggiungibile dal cloud: **443 verso `tunnel.soligo.net`** e verso `ghcr.io` per gli
aggiornamenti. Nient'altro in entrata: il tunnel lo apre il pannello.

---

## 5. La comunicazione, flusso per flusso

### 5.1 L'operatore e il pannello

```mermaid
sequenceDiagram
  participant B as Browser / kiosk / LVGL
  participant R as runtime :7443
  B->>R: GET /  (l'interfaccia, no-cache)
  B->>R: GET /api/project, /api/synoptics/… (le pagine, con la cornice)
  B->>R: POST /api/auth/login (se il progetto ha utenti e serve un ruolo)
  R-->>B: token di sessione
  B->>R: WS /ws/tags?token=… (sottoscrive i tag della pagina)
  R-->>B: snapshot, poi delta ogni 50 ms
  B->>R: PUT /api/tags/:id (un comando)
  B->>R: GET /api/project/fingerprint ogni 3 s (deploy arrivato?)
```

- **Dati vivi**: un WebSocket per finestra, `/ws/tags`. Il server manda prima uno *snapshot* dei tag sottoscritti,
  poi solo le variazioni, raggruppate ogni **50 ms**. Allarmi su `/ws/alarms`.
- **Comandi**: scritture REST (`PUT /api/tags/:id`) o messaggi sullo stesso WebSocket; servono il ruolo Operator o
  superiore.
- **Deploy**: il viewer si accorge di un progetto cambiato confrontando un'**impronta** (`/api/project/fingerprint`)
  e ricarica le pagine da sé; il viewer LVGL riceve un messaggio `project_changed` sul WebSocket.
- **Anonimo**: senza login si è **Viewer** (vedere, non comandare), **solo dentro la rete del pannello**: il
  loopback e le sottoreti delle sue schede di rete. **Da fuori** ogni API e ogni WebSocket, salvo il login e le rotte aperte, risponde
  401 `login_richiesto`, e il login riesce solo per un utente con «Accesso remoto». Il kiosk e il viewer LVGL del
  pannello usano `127.0.0.1`, quindi sono dentro. La regola e i suoi limiti (un viewer LVGL su un altro dispositivo,
  un reverse proxy nella LAN) sono nel [capitolo 09](09_auth_rbac.md) §3. Un pannello **senza utenti** è chiuso
  finché non viene abbinato.

### 5.2 L'IDE in rete locale e il pannello

```mermaid
sequenceDiagram
  participant IDE as IDE (browser)
  participant RL as runtime dell'IDE
  participant P as pannello :7444
  IDE->>RL: POST /api/remote/connect {url, utente, password}
  RL->>P: TLS: verifica certificato (pubblico o impronta)
  RL->>P: POST /api/auth/login
  P-->>RL: token (resta nel runtime dell'IDE, non nel browser)
  IDE->>RL: GET /api/remote/… (stato, utenti, backup, storico CSV…)
  RL->>P: stessa chiamata, con il token
  IDE->>RL: WS /ws/remote/tags | alarms | logs
  RL->>P: WS /ws/tags | alarms | logs (relay)
  IDE->>RL: Deploy
  RL->>P: POST /api/projects/upload (ZIP) + open
```

- **Il browser non parla mai col pannello**: parla col runtime dell'IDE, che fa da tramite (`/api/remote/*` per le
  chiamate, `/ws/remote/:canale` per i WebSocket). Così il token del pannello resta sul server e un certificato
  autofirmato non deve essere accettato dal browser.
- **Fiducia nel certificato**: un certificato pubblico valido passa con la verifica dei browser; un autofirmato si
  memorizza **al primo contatto** (`dispositivi_conosciuti.yaml`, come `known_hosts`) e un'impronta **cambiata** è
  rifiutata finché non la si dimentica a mano.
- **Il deploy** è un pacchetto ZIP caricato sulla 7444 (`/api/projects/upload?deploy=true`), che sostituisce i file
  di progettazione e conserva storico e backup; poi l'apertura del progetto.
- **Il log del pannello** (`/ws/remote/logs`) arriva nel log dell'IDE da INFO in su; il DEBUG solo per
  l'amministratore di piattaforma, e solo finché lo chiede.

### 5.3 L'IDE nel cloud e il pannello: il tunnel

Un pannello sta nella rete di un cliente, dietro NAT: dal cloud non lo si raggiunge. **Chiama lui**, e tiene aperta
quella chiamata.

```mermaid
sequenceDiagram
  participant P as pannello
  participant T as Traefik :443
  participant G as gateway
  participant C as container di progetto
  P->>T: WSS tunnel.soligo.net/tunnel/v1 (Bearer token del pannello)
  T->>G: /tunnel/v1
  G-->>P: tunnel aperto (yamux sopra il WebSocket)
  Note over P,G: il pannello riprova da 2 a 60 s se cade, ping ogni 30 s
  C->>G: /dev/<pannello>/api/… (X-SWS-Figlio: chiave di ritorno)
  G->>P: uno stream yamux nuovo
  P->>P: TCP verso la propria :7444
  P-->>G: risposta HTTP
  G-->>C: risposta
```

- **Perché un WebSocket**: nasce da una richiesta HTTPS sulla 443, quindi passa dove passa un browser (proxy,
  firewall che guardano i protocolli). Dentro, **yamux** multiplexa tanti stream su quella connessione sola.
- **Il pannello non interpreta niente**: ogni stream diventa una connessione TCP verso la propria porta di gestione
  (7444) e i byte si copiano nei due versi. Dall'altra parte c'è lo stesso server che risponderebbe a un IDE in LAN.
- **`/dev/<pannello>/…`** è l'indirizzo con cui il container di progetto chiama il pannello: lo strato remoto non sa
  che c'è un tunnel, compone `{base}/api/…` come sempre.
- **Abbinamento**: un pannello nuovo si presenta senza nome; il gateway lo tiene in attesa e, quando qualcuno
  inserisce il suo **codice**, gli dà nome e token. Il token è `HMAC(segreto del gateway, identità hardware)`:
  ripetibile (una scatola riformattata rientra sulla stessa riga) e non indovinabile dal seriale. Un pannello
  **sospeso o bandito** è rifiutato prima ancora di guardare il token.
- **Un pannello è di un'azienda sola, e non cambia azienda da sé.** Chi prova ad abbinare un pannello già di
  un'altra azienda riceve 409, **in qualunque stato sia** — anche sospeso. Spostarlo è un atto esplicito di chi
  amministra la piattaforma, dalla pagina *Pannelli* della console (`POST /api/amministrazione/pannelli/:nome/azienda`):
  il tunnel si stacca, il pannello si ricollega da sé, e l'azienda di prima non lo raggiunge più. *(Fino al
  21-10-2026 bastava che un pannello fosse sospeso perché chiunque avesse il codice se lo portasse via:
  sospenderlo per manutenzione voleva dire lasciarlo prendere.)*
- **Vivo, spento o perso.** Il pannello batte ogni 30 s (un byte su uno stream, che attraversa TCP, TLS e
  WebSocket e tiene aperti i NAT). Il gateway **ascolta quei battiti**: se un pannello che ha già battuto tace per
  oltre 95 s, il tunnel si dà per morto e si chiude anche se il socket non è caduto (la *half-open* di un NAT che
  dimentica la connessione senza dirlo). Allo spegnimento ordinato — SIGTERM, che l'UPS del TC620 e del WP630 rende
  possibile anche a corrente mancata — il pannello annuncia «mi spengo» prima di chiudere le sorgenti: nella pagina
  *Pannelli* della console il pallino è **verde** (collegato), **giallo** (spento, annunciato, con l'ora) o
  **grigio** (perso). *(Dal 26-10-2026; prima il verde voleva dire solo «il socket non è ancora caduto».)*
- **Quanti ne ha ogni azienda** si legge nella prima pagina della console, accanto ai progetti aperti: quanti
  abbinati e quanti accesi adesso. Se l'azienda ha un `max_pannelli` concordato, è scritto accanto al numero ma
  **non ferma niente**: prima di rifiutare un abbinamento va deciso quando una licenza si libera.

#### Lo schermo del pannello dal cloud

Dal 29-10-2026 il tunnel porta anche la **pagina operatore** del pannello, quella della 7443: dall'IDE nel cloud
collegato a un pannello, il tasto **Viewer** la apre in una scheda nuova, coi valori veri e i comandi che arrivano al
campo. È un'anteprima dell'accesso remoto, al posto di VNC: si vede il disegno del browser, non quello di LVGL.

```mermaid
sequenceDiagram
  participant B as Browser
  participant G as gateway
  participant P as pannello :7444
  participant V as pagina operatore :7443
  B->>G: POST /api/pannelli/<p>/schermo (Bearer)
  G-->>B: /screen/<p>/?biglietto=… (vale 60 s, una volta)
  B->>G: GET /screen/<p>/?biglietto=…
  G-->>B: 303 + cookie sws_schermo (solo /screen/<p>/)
  B->>G: /screen/<p>/… (cookie)
  G->>P: /schermo/… senza cookie, con la firma del gateway
  P->>V: la stessa richiesta, websocket compresi
```

- **Il biglietto e il cookie**: una scheda nuova e un websocket non possono mandare il gettone `Bearer`, quindi il
  gateway scambia un biglietto monouso con un cookie tecnico (`HttpOnly`, `Secure`, `SameSite=Strict`, ristretto a
  `/screen/<pannello>/`). Il cookie è **legato alla sessione cloud** di chi l'ha aperto: a ogni richiesta il gateway
  ricontrolla quel gettone e l'azienda del pannello. Logout, scadenza, uscita dall'azienda o pannello spostato
  chiudono lo schermo subito; in ogni caso dopo 8 ore.
- **Il pannello non vede le credenziali del cloud**: il gateway toglie il cookie e aggiunge la sua firma
  (`X-SWS-Dal-Gateway`). Sulla 7444 `/schermo/*` senza firma risponde 404: la porta di gestione non diventa una seconda
  porta della pagina operatore.
- **Due percorsi, uno fuori e uno dentro.** Il browser vede `/screen/<pannello>/` (dal 18-12-2026, fase D8; prima
  `/schermo/<pannello>/`). Dentro il tunnel il gateway chiede al pannello sempre `/schermo/…`: questo percorso non
  cambia, così un pannello e un gateway di versioni diverse si parlano ancora.
- **Si entra con l'utente cloud e il ruolo dell'azienda** (dal 18-12-2026): `cloud:<email>`, Admin per chi
  amministra l'azienda del pannello o la piattaforma, Operator per uno sviluppatore. Il gateway firma nome e ruolo
  (`X-SWS-Remote-Signature`); il pannello li crede solo con la firma, e la pagina operatore solo col segreto interno
  del processo e da `127.0.0.1`. Per il pannello lo schermo remoto conta sempre «da fuori»: a un utente del progetto
  che fa l'accesso lì serve la spunta «Accesso remoto». La pagina tiene quel login con una chiave sua
  (`sws.auth@/screen/<pannello>`), separata dal gettone dell'IDE. Dettagli nel [capitolo 09](09_auth_rbac.md) §3.
- **La pagina è quella del pannello**: HTML, script e dati arrivano tutti dal pannello, anche con un pannello di
  una versione diversa dal cloud. Un pannello che non conosce `/schermo` risponde «va aggiornato».
- **Acceso di default, spegnibile per pannello** dalla console (*Pannelli* → colonna *Schermo remoto*); ogni
  apertura si registra (`pannello.schermo` nel registro delle attività). Solo per i pannelli **abbinati col codice**:
  quelli dichiarati a mano non conoscono la firma del gateway.

**Chi entra, e con che ruolo** (dal 18-12-2026):

| Come si arriva | Il login | Chi è per il pannello | Il ruolo |
|---|---|---|---|
| Tasto Viewer dell'IDE nel cloud, ↗ o 🔗 della console, link `/open/<pannello>` | quello del cloud (PIN, «ricordami», verifica in due passaggi) | `cloud:<email>` | dall'azienda del pannello: Amministratore → Admin, Sviluppatore → Operator; amministratore di piattaforma → Admin |
| Link `/open/<pannello>`, «Entra con un utente del pannello» | quello del pannello, attraverso il tunnel | l'utente del pannello | il suo, solo con «Accesso remoto» |
| Accesso dentro lo schermo già aperto | quello del pannello | l'utente del pannello, al posto di `cloud:<email>` | il suo, solo con «Accesso remoto» |
| `https://<pannello>:7443` dalla rete del pannello | nessuno, o quello del pannello | anonimo (Viewer), o l'utente | Viewer, o il suo |
| `https://<pannello>:7443` da fuori la rete del pannello | obbligatorio | l'utente del pannello | il suo, solo con «Accesso remoto»; l'Admin del dispositivo entra sempre |

Un comando critico di `cloud:<email>` chiede la conferma e il motivo, non la password. Il reset completo del pannello
resta vietato dallo schermo remoto.

##### Il link dello schermo: `/open/<pannello>#pagina=<id>`

Dal 18-12-2026 lo schermo si apre anche da un **link**, per esempio salvato sul telefono:
`https://sws.soligo.net/open/<pannello>#pagina=<id>`.

1. La pagina del link chiede al gateway il biglietto dello schermo, con la sessione cloud se c'è.
2. Senza sessione mostra il login del cloud: PIN, «ricordami» 30 giorni e verifica in due passaggi.
3. Col biglietto va allo schermo nella stessa scheda. L'indirizzo lo dà il gateway.
4. Il viewer apre la pagina del link: prima per `id`, poi per nome. Il nome è quello scritto nel file: con una
   tabella lingue è il token (`{{t0039}}`), non il testo tradotto. Se la pagina non c'è, apre la pagina iniziale e
   lo dice con un avviso breve. La pagina del link vince sulle pagine disegnate per il telefono, fino alla prima
   navigazione.

- **Il frammento `#pagina=` non arriva mai a un server.** Il browser lo tiene attraverso il 303 del biglietto, perché
  il `Location` non ne ha uno.
- **Gli errori hanno una pagina**: pannello che non c'è o non è dell'azienda, non abbinato col codice, schermo spento
  dalla console, pannello non collegato. Con «Riprova». Queste pagine si vedono **dopo il login del cloud**.
- **«Entra con un utente del pannello»**: per chi non ha un account cloud. Il gateway manda il login al pannello
  attraverso il tunnel, firmato e marcato come schermo remoto: per il pannello conta «da fuori», quindi serve la spunta
  «Accesso remoto». Il gateway apre lo schermo legato a quella sessione del pannello e la mette in `Authorization`
  quando il browser non ne manda una. Il registro dice `pannello:<utente>`.
- **Prima del login del cloud un rifiuto ha un solo testo** (decisione del 18-12-2026, fase D7): pannello che non c'è,
  schermo spento, pannello non collegato o che non risponde, credenziali sbagliate e utente senza «Accesso remoto»
  danno tutti 401 e «Pannello non raggiungibile o credenziali errate.». Così la pagina pubblica non dice a nessuno
  quali nomi di pannello esistono. Il motivo vero resta nel log del gateway e, per un rifiuto del pannello, nel
  registro delle attività (`pannello.schermo_negato`, con `motivo`). Anche il blocco del pannello (5 errori per
  utente) dà quel testo. Con una sessione cloud che può parlare col pannello, i testi restano chiari.
- **Lo schermo dice chi è entrato.** Un utente del pannello entrato dal link si vede nella scheda «Altro» del
  telefono come «Accesso come <utente> (<ruolo>)», con «Esci», che chiude la sua sessione del pannello. L'utente
  cloud si vede come `cloud:<email>`, senza «Esci»: esce dal cloud.
- **Il limite di tentativi**: 10 errori in 15 minuti per indirizzo, poi 429. Un indirizzo IPv6 conta per la sua rete
  /64. Si somma al blocco del pannello, che conta per utente.
- **Un pannello di una versione precedente non apre niente** con un utente del pannello: il gateway vuole
  l'intestazione `X-SWS-Accesso-Remoto` nella risposta del login, che dice «la regola da fuori è stata applicata».
  Senza, chiude la sessione e risponde «il pannello va aggiornato».
- **Un indirizzo dello schermo salvato**, a sessione scaduta, porta al link `/open/<pannello>`.
- Anche il viewer del pannello legge `#pagina=`: `https://<pannello>:7443/#pagina=<id>`.

**Il link si copia, non si scrive a mano.** Il pulsante «Copia link» sta in due posti:

- **nell'IDE**, accanto a Viewer (nel menù «⋯» quando la testata è stretta). Il link apre la pagina aperta
  nell'editor. Con un pannello del cloud è `https://<gateway>/open/<pannello>#pagina=<id>`; con un pannello in rete
  locale è `https://<pannello>:7443/#pagina=<id>`. Una faceplate, una cornice o una pagina-finestra non si aprono da
  un link: allora il link apre la pagina iniziale;
- **nella console**, scheda Pannelli, accanto a ↗: `https://<gateway>/open/<pannello>`, senza pagina. C'è anche con
  il pannello scollegato, non con lo schermo spento o con il pannello sospeso.

Il clic copia il link negli appunti e apre una finestra con il QR e il link in chiaro, da inquadrare con il telefono.
Se il browser non copia (una pagina `http:`), la finestra lo dice: il link si seleziona e si copia a mano. Se l'IDE è
aperto su `localhost`, il link usa lo stesso indirizzo e dal telefono non si apre: la finestra lo dice. Apri l'IDE con
l'indirizzo di rete del pannello e copia di nuovo il link.

Con un pannello in rete locale, prima di copiare la finestra controlla che il viewer risponda (`/health`), come il
pulsante Viewer. Se non risponde, non copia niente e lo dice: per esempio un IDE solo editor (`start_editor.sh`) senza
un pannello collegato non ha un viewer, e il link non aprirebbe niente. Chiudi la finestra, collega l'IDE al pannello e
premi di nuovo «Copia link». «Riprova» controlla di nuovo lo stesso indirizzo: serve dopo che hai acceso il pannello o
accettato il suo certificato.

##### I percorsi di prima: `/apri` e `/schermo`

Dal 18-12-2026 (fase D8) gli indirizzi pubblici sono in inglese: `/open/<pannello>` per il link e `/screen/<pannello>/`
per lo schermo. Prima erano `/apri/<pannello>` e `/schermo/<pannello>/`. I link salvati, i preferiti e i QR già
stampati funzionano ancora:

- `/apri/<pannello>` risponde **308** verso `/open/<pannello>`, con la query. Il `#pagina=` resta nel browser;
- `/schermo/<pannello>/…` risponde **308** verso lo stesso indirizzo sotto `/screen/`, con il resto del percorso e la
  query. Il browser non tiene questo rimando (`Cache-Control: no-store`). Se la richiesta porta il cookie di uno
  schermo aperto, il 308 posa lo stesso cookie anche sotto `/screen/<pannello>/`: lo schermo non chiede di nuovo il
  login;
- il rimando resta sullo stesso nome e sotto un prefisso fisso: non porta mai a un altro sito.

**Un pannello di prima della D8** (2.28.0-dev.52 e precedenti) parla con il gateway nuovo, perché il percorso nel
tunnel è lo stesso. La sua pagina però conosce solo `/schermo/<pannello>/`: da `/screen/` manderebbe le sue chiamate
alla radice del gateway. Un pannello nuovo marca ogni risposta del suo schermo con `X-SWS-Schermo-Screen`. Senza la
marca il gateway rimanda la pagina a `/schermo/<pannello>/` (307, con il cookie su quel percorso) e la serve lì, solo a
chi ha una sessione valida di quel pannello. Senza sessione `/schermo/` dà lo stesso 308 per ogni nome: non dice
quali pannelli esistono. Dopo
l'aggiornamento del pannello lo schermo torna su `/screen/`. Anche il contrario funziona: la pagina di un pannello
nuovo trova il suo prefisso sotto tutti e due i percorsi, quindi va anche con un gateway di prima.

##### Lo schermo su un'origine sua: `--gateway-schermo-host`

Dal 18-12-2026 il gateway può servire gli schermi su un nome suo, per esempio `hmi.sws.soligo.net`. Senza
l'opzione lo schermo resta sotto il nome dell'IDE, come prima.

- **Perché.** La pagina dello schermo è quella del pannello: i suoi script girano nell'origine che la serve. Sotto il
  nome dell'IDE potrebbero leggere il gettone del cloud (`localStorage`, chiave `sws.auth`). Un pannello nostro non
  lo fa, ma un pannello manomesso potrebbe. Su un'origine dove l'IDE non gira mai, quel gettone non c'è.
- **Come si accende.** `--gateway-schermo-host hmi.sws.soligo.net`, o `HMI_GATEWAY_SCHERMO_HOST`. Il valore è solo
  il nome (una porta è ammessa; `:443` si toglie). Prima servono il record DNS e il certificato del nome. Un valore
  che non è un nome, o che è il nome di `--cloud-url`, ferma il gateway all'avvio.
- **Lo stesso sito.** Usa un nome sotto lo stesso dominio di `--cloud-url` (es. `hmi.sws.soligo.net` con
  `sws.soligo.net`). Il cookie dello schermo è `SameSite=Strict`: con un dominio diverso il browser non lo rimanda
  dopo il biglietto, e lo schermo torna sempre al link. Il gateway lo segnala nel log all'avvio.
- **Cosa cambia:**
  - il biglietto è un indirizzo assoluto, `https://<nome>/screen/<pannello>/?biglietto=…`. L'IDE, la console e la
    pagina del link lo aprono così com'è;
  - `/screen/*` (e il vecchio `/schermo/*`) sugli altri nomi del gateway rimanda allo stesso indirizzo sul nome dello
    schermo (307). Un indirizzo salvato continua a funzionare;
  - sul nome dello schermo rispondono solo `/screen/*` e `/schermo/*`. Una GET o una HEAD va allo stesso indirizzo sotto
    `--cloud-url` (307); gli altri metodi ricevono 404. Così nessuno fa il login del cloud su quell'origine;
  - uno schermo scaduto torna al link `<--cloud-url>/open/<pannello>`. Senza `--cloud-url` riceve il 401 di prima;
  - il cookie `sws_schermo` resta host-only (senza `Domain`): il nome dell'IDE non lo riceve mai;
  - un utente del pannello che entra dal link parte senza i login dello schermo salvati in quel browser: lo scambio
    del biglietto manda `Clear-Site-Data: "storage"`, solo sul nome dello schermo.
- **CSP e cornici.** Lo schermo porta la politica del pannello, con `frame-ancestors 'self'`: sul nome dello schermo
  `'self'` è quel nome. L'IDE apre lo schermo in una scheda, mai in una cornice, quindi non serve altro.
- **Il limite che resta.** Gli schermi dei pannelli diversi condividono il nome: un login del pannello fatto dentro
  uno schermo resta leggibile dallo schermo di un altro pannello. Anche il cookie di uno schermo aperto parte con le
  chiamate che la pagina di un altro pannello fa verso `/screen/<quel pannello>/`. Un nome per pannello vorrebbe un certificato jolly
  (sfida DNS-01).

### 5.4 Il browser, il gateway e il container di progetto

```mermaid
sequenceDiagram
  participant B as Browser
  participant T as Traefik
  participant G as gateway
  participant C as sws-p-… :8444
  B->>T: HTTPS sws.soligo.net
  T->>G: http://clearhmi-gateway:8444 (X-Forwarded-Proto: https)
  B->>G: login (email + password) → token
  B->>G: /p/<azienda>/<progetto>/api/… (Bearer)
  G->>G: verifica token e appartenenza all'azienda
  G->>C: stessa richiesta + X-SWS-Gateway (segreto) + X-SWS-Utente (email)
  C->>C: --auth-delegata: si fida solo col segreto giusto
  C-->>B: risposta (passando da G e T)
```

- Il **token** lo dà il gateway e vale per tutti i progetti a cui l'utente ha accesso.
- Il gateway **toglie** le intestazioni `X-SWS-*` arrivate da fuori e mette le sue: nessuno da Internet può
  spacciarsi per il gateway senza il segreto.
- I **WebSocket** dei progetti (`/ws/tags`, `/ws/alarms`, `/ws/ai`…) passano allo stesso modo; finché ce n'è uno
  aperto, il progetto non è «fermo».

### 5.5 Dentro il pannello

- Chromium kiosk e viewer LVGL parlano col runtime su **`127.0.0.1:7443`**: non escono dal pannello.
- Il runtime parla con **systemd** (bus di sistema e bus utente montati nel container) per lo schermo e per gli
  aggiornamenti, e lancia sull'host i soli script previsti (`install-container.sh --solo-unita`, `immagini.sh`) come
  servizi transitori dell'utente.

### 5.6 Il campo

I protocolli di campo partono **dal runtime** del pannello (o dal container di progetto, per un progetto che
acquisisce nel cloud). Dettagli e configurazione nel [capitolo 06](06_protocols.md).

| Protocollo | Verso | Porta tipica | Note |
|---|---|---|---|
| Modbus TCP | PLC, moduli | 502/tcp | anche gateway TCP→RTU |
| Modbus RTU | moduli seriali | `/dev/tty*` | serve il dispositivo nel quadlet (`AddDevice`) |
| OPC UA | server OPC UA | 4840/tcp | certificato del server fidato al primo contatto, poi bloccato se cambia |
| MQTT / Sparkplug B | broker | 1883/tcp, 8883/tcp (TLS) | anche scrittura sui topic |
| Siemens S7 | PLC S7 | 102/tcp | |
| EtherNet/IP | PLC Rockwell | 44818/tcp | |
| Home Assistant | istanza HA | 8123/tcp | API e WebSocket di HA |
| Host | la macchina stessa | — | CPU, memoria, disco, rete, temperature come tag |

### 5.7 Scoperta e aggiornamenti

- **mDNS**: il runtime si annuncia come `_sws._tcp.local.` con le porte; «Cerca» nell'IDE lo trova sulla stessa LAN
  (serve `Network=host` sul pannello).
- **Registry**: il pannello chiede a `ghcr.io` l'elenco dei tag del suo canale (anonimo, senza credenziali) e, quando
  si aggiorna, scarica l'immagine con `podman auto-update`.

---

## 6. Identità, token e intestazioni

| Chi | Come si prova | Dove vive | Durata |
|---|---|---|---|
| **Utente del progetto** (pannello) | nome e password → token | `users.yaml` del progetto; viaggia col deploy | sessione di 8 h (`HMI_SESSION_TTL_SECS`) |
| **Utente dell'IDE** (cloud, installazione) | email e password → token | `identita.db` dell'installazione | idem |
| **Amministratore di piattaforma** | è un utente dell'IDE con una spunta | `identita.db` | — |
| **Amministratore del dispositivo** | creato all'abbinamento col codice | `utenti_dispositivo.yaml` nella config del pannello | permanente |
| **Gateway → container** | `X-SWS-Gateway: <segreto del container>` + `X-SWS-Utente: <email>` | ricavato da `segreto_gateway` e dal nome del progetto, passato al container in `SWS_SEGRETO_GATEWAY`: un container non conosce il segreto del gateway | finché non si cambia |
| **Container → gateway** | `X-SWS-Figlio: <azienda>/<progetto>:<HMAC>` | calcolata dal segreto, mai salvata | idem |
| **Pannello → gateway** (tunnel) | `Authorization: Bearer HMAC(segreto, identità hardware)` | config del pannello, ricevuto all'abbinamento | idem |
| **Schermo remoto** (browser → gateway) | cookie `sws_schermo`, da un biglietto monouso | memoria del gateway; legato al gettone cloud, o alla sessione del pannello di chi è entrato dal link con un utente del pannello | finché vale quella sessione, al massimo 8 h |
| **Schermo remoto** (gateway → pannello) | `X-SWS-Remote-User` + `X-SWS-Remote-Role` + `X-SWS-Remote-Signature: HMAC(token del pannello, utente e ruolo)` | calcolata a ogni richiesta, col ruolo letto adesso | una richiesta |
| **Schermo remoto** (gestione → viewer, nel pannello) | `X-SWS-Remote-Secret: <segreto interno>`, solo da `127.0.0.1` | memoria del runtime, casuale | fino al riavvio |
| **Prometheus → /metrics** | `Authorization: Bearer <HMI_METRICS_TOKEN>` | variabile d'ambiente | — |

**I token di sessione** si mandano come `Authorization: Bearer …`; i WebSocket, che non possono mandare
intestazioni dal browser, come `?token=…`. Il login si blocca dopo **5 tentativi falliti in un minuto** sullo
stesso nome utente (`HMI_LOGIN_RATE_LIMIT`, `HMI_LOGIN_RATE_WINDOW_SECS`); in più valgono i limiti alle richieste per
indirizzo del capitolo 17.

**Ruoli**: Viewer (guarda), Operator (comanda, riconosce allarmi, applica ricette), Supervisor (modifica le pagine),
Admin (tutto il resto). Dettagli nel [capitolo 09](09_auth_rbac.md).

### I canali WebSocket

| Canale | Dove | Cosa porta | Chi |
|---|---|---|---|
| `/ws/tags` | 7443, 7444 | snapshot e variazioni dei tag sottoscritti; comandi | autenticato, o anonimo (Viewer) solo dentro la rete del pannello. Da fuori: un utente con «Accesso remoto»; il socket si chiude con `4403` quando la spunta o la sessione non valgono più |
| `/ws/alarms` | 7443, 7444 | stato degli allarmi | idem |
| `/ws/logs` | IDE; 7444 del pannello | il log del runtime (pannello: da INFO, DEBUG a richiesta) | Operator nell'IDE; Admin sul pannello |
| `/ws/ai` | IDE | la chat dell'assistente; per un progetto web anche la foto della pagina (`fotografa` → `foto`), che fa il browser | Admin |
| `/ws/remote/{tags,alarms,logs}` | IDE | relay verso il pannello collegato | Admin |
| `/tunnel/v1` | gateway | il tunnel dei pannelli | token del pannello |

### Le intestazioni di ClearHMI

| Intestazione | Chi la mette | Chi la legge |
|---|---|---|
| `X-SWS-Gateway`, `X-SWS-Utente` | gateway | container di progetto (`--auth-delegata`) |
| `X-SWS-Origine` | gateway | container: l'indirizzo pubblico, per comporre i link |
| `X-SWS-Figlio` | container di progetto | gateway, sulle chiamate `/dev/…` |
| `X-SWS-Conflitto` | runtime | IDE: un salvataggio su un file cambiato nel frattempo |
| `X-SWS-Dal-Gateway` | gateway | pannello: la firma del gateway sulle richieste del tunnel (`/schermo/*`, il nome) |
| `X-SWS-Schermo-Screen` | pannello | gateway: la pagina dello schermo di questo pannello va anche sotto `/screen/` (fase D8). Il gateway la toglie |
| `X-SWS-Remote-User`, `X-SWS-Remote-Role`, `X-SWS-Remote-Signature` | gateway | pannello, porta 7444: l'utente cloud dello schermo remoto e il suo ruolo, con la firma che copre tutti e due |
| `X-SWS-Remote-Screen`, `X-SWS-Remote-Secret` | porta 7444 del pannello | porta 7443 dello stesso pannello, solo da `127.0.0.1`: «questa richiesta viene dallo schermo remoto», col segreto interno del processo |
| `X-SWS-Accesso-Remoto` | pannello, nella risposta del login | gateway: «la regola da fuori è stata applicata». Senza, il gateway non apre lo schermo a un utente del pannello |
| `X-Forwarded-Proto`, `X-Forwarded-For` | Traefik | gateway (HSTS; indirizzo del client per i limiti). Il **pannello** non legge mai `X-Forwarded-For`: per la regola «da fuori» conta solo l'indirizzo vero della connessione |

---

## 7. TLS e certificati

| Dove | Come |
|---|---|
| **Cloud** | Traefik con Let's Encrypt; il gateway aggiunge HSTS quando la richiesta arriva in HTTPS |
| **Pannello** | HTTPS da sé al primo avvio dove l'installatore trova `certutil` (i pannelli Pixsys); altrove HTTP finché un Admin non lo attiva dall'IDE (genera o carica `tls.crt`/`tls.key` nella config); Tiny TY in HTTP di default. La **8080** per accettare il certificato autofirmato si accende solo dove chi lancia il runtime passa `--http-port` (lo fa `start_runtime.sh`), non sul pannello in container |
| **IDE → pannello** | certificato pubblico valido: verifica dei browser; autofirmato: impronta memorizzata al primo contatto, rifiuto se cambia |
| **Sorgenti di campo** | MQTT su TLS e il viewer LVGL usano lo stesso meccanismo a impronte dell'IDE; OPC UA ha un trust store suo per sorgente (`opcua-pki/<sorgente>/trusted`), con la stessa regola: fiducia al primo contatto, rifiuto se cambia |

Le intestazioni di sicurezza (CSP, `nosniff`, `Referrer-Policy`, iframe dai soli siti dichiarati) e i limiti alle
richieste per indirizzo valgono su tutte le porte: [capitolo 17](17_sicurezza.md).

---

## 8. Variabili d'ambiente

| Variabile | Effetto |
|---|---|
| `HMI_IMAGE` | l'immagine (e quindi il canale) che il runtime esegue; la scrive l'installer |
| `HMI_TUNNEL_URL` | dove chiamare il cloud (`wss://tunnel.soligo.net/tunnel/v1` nell'immagine) |
| `HMI_TUNNEL_TOKEN` | il token del tunnel configurato a mano |
| `HMI_HOST_CONFIG_DIR` | il percorso **sull'host** della config, per gli script lanciati sull'host |
| `SWS_SEGRETO_GATEWAY`, `SWS_CHIAVE_RITORNO` | il patto fra gateway e container di progetto |
| `HMI_SESSION_TTL_SECS` | durata delle sessioni (8 h) |
| `HMI_LOGIN_RATE_LIMIT`, `HMI_LOGIN_RATE_WINDOW_SECS` | tentativi di login falliti per nome utente prima del blocco (5 in 60 s) |
| `HMI_LIMITE_LETTURE`, `HMI_LIMITE_SCRITTURE` | limiti alle richieste per indirizzo (`<raffica>/<al secondo>`, `0` = spento) |
| `HMI_METRICS_TOKEN` | accesso di Prometheus a `/metrics` |
| `HMI_IP_ALLOWLIST` | da quali reti si può fare login |
| `HMI_LOG_RETENTION_DAYS` | quanti giorni di log JSONL tenere |
| `HMI_SCRIPT_TIMEOUT_MS` | tempo massimo di uno script Python |
| `HMI_SCRIPT_SENZA_SANDBOX` | **solo sviluppo**: script senza sandbox |
| `RUST_LOG` | livello del log (`info` se assente) |
| `DBUS_SESSION_BUS_ADDRESS`, `XDG_RUNTIME_DIR`, `DISPLAY`, `SDL_VIDEODRIVER` | bus utente e schermo (pannello, viewer LVGL) |

---

## 9. Diagnosi

| Sintomo | Dove guardare | Cosa fare |
|---|---|---|
| Il pannello non risponde | sul pannello: `systemctl --user status clearhmi-runtime`, `podman ps`, `podman logs --since 10m clearhmi-runtime` | `curl -fs http://127.0.0.1:7443/health`; se il servizio va in timeout al primo avvio di un'immagine nuova, aspettare il secondo tentativo |
| «Cerca» non trova il pannello | rete: mDNS su 5353/udp | il pannello deve avere `Network=host` e stare nella stessa LAN; altrimenti indirizzo a mano |
| «Connetti» rifiuta il certificato | IDE: messaggio «impronta cambiata» | il pannello ha un certificato nuovo: dimenticare l'impronta (Dispositivi) solo se il cambio è voluto |
| Il pannello non si vede dal cloud | IDE cloud: elenco Pannelli; sul pannello: log `tunnel` | uscita 443 verso `tunnel.soligo.net`; pannello abbinato; non installato con `--senza-cloud` |
| Un progetto nel cloud non si apre | console: tetto dei progetti aperti, spazio | il tetto si rifiuta: chiudere un altro progetto o alzare il tetto dell'azienda |
| Lo schermo non mostra il progetto | `target.kind` del progetto, unità `chromium@main-app` / `clearhmi-lvgl-viewer` | il runtime commuta all'apertura; in modalità configurazione (STOP all'accensione) non tocca lo schermo |
| L'aggiornamento non parte | IDE: Device → Aggiornamento; sul pannello `systemctl --user status podman-auto-update` | canale «fissato» (tag di versione o commit) non si aggiorna; serve accesso a `ghcr.io` |
| Da Internet il viewer chiede il login, o dice «Questo utente non ha l'accesso remoto» | la regola «da fuori» ([capitolo 09](09_auth_rbac.md) §3); `audit.jsonl`: `auth.login_remote_refused` | accendi «Accesso remoto» all'utente in Configurazione → Sicurezza → Utenti, poi porta gli utenti sul pannello con il deploy |
| Dalla LAN il viewer chiede il login | il pannello vede quell'indirizzo come da fuori: un'altra sottorete, una VPN | metti il PC in una sottorete di una scheda del pannello, o dai «Accesso remoto» all'utente |
| Il link `/open/<pannello>` dice che lo schermo non si apre | la pagina del link: pannello non dell'azienda, schermo spento dalla console, pannello non collegato o da aggiornare | console → Pannelli: «Schermo remoto» acceso, pallino verde; aggiorna il pannello |
| «Pannello non raggiungibile o credenziali errate.» con un utente del pannello | il registro delle attività del gateway: `pannello.schermo_negato` col motivo; il log del gateway: «panel login refused, generic answer» | entra prima col cloud per vedere il motivo; controlla nome del pannello, «Schermo remoto», collegamento, password e «Accesso remoto» |
| Risposte `429` | log del runtime: «troppe richieste» | molti client dietro lo stesso indirizzo: alzare `HMI_LIMITE_LETTURE` |
| Cosa succede adesso | IDE collegato: cassetto log (☰ Menu → Log), righe col nome del dispositivo | per il DEBUG serve l'amministratore di piattaforma |
| Numeri | `/metrics` (con sessione o `HMI_METRICS_TOKEN`) | CPU e memoria del processo, richieste HTTP; [capitolo 16](16_prestazioni.md) per i riferimenti |

---

## Riferimenti nel codice

| Argomento | File |
|---|---|
| Immagine e build | `deploy/container/Containerfile.*`, `scripts/build_container.sh`, `scripts/build_container_x86_64.sh` |
| Pannello | `deploy/container/clearhmi-runtime.container`, `clearhmi-lvgl-viewer.container`, `install-container.sh`, `immagini.sh` |
| Cloud | `deploy/vps/` (quadlet, `traefik/`, `sistema/`), `hmi-web/src/gateway/` |
| Avvio, porte, log | `runtime/crates/hmi-runtime/src/main.rs` (listener, mDNS, filtri del log), `hmi-web/src/router.rs` (`build`, `build_runtime_inner`, `deploy_only_app`) |
| Tunnel | `hmi-web/src/tunnel/` (`pannello.rs`, `gateway.rs`, `multiplex.rs`, `filo.rs`, `abbinati.rs`) |
| IDE ↔ dispositivo | `hmi-web/src/remote.rs`, `remote_relay.rs`, `certificati.rs`, `hmi-core/src/pin_tls.rs` |
| Aggiornamento | `hmi-web/src/aggiornamento*.rs`, `conferma_aggiornamento.rs`, `quadlet.rs`, `istantanea_dati.rs` |
| Schermo | `hmi-web/src/display_target.rs` |
| Schermo remoto e link | `hmi-web/src/schermo.rs`, `hmi-web/src/netif.rs` (`richiesta_esterna`), `router.rs` (`regola_da_fuori`); IDE: `src/apri/ApriSchermo.tsx`, `src/components/LinkSchermo.tsx`, `src/viewer/paginaDalLink.ts` |
| Protezioni | `hmi-web/src/sicurezza_http.rs`, `limiti.rs` |

---

← [Indice](MAIN.md) | [← Sicurezza](17_sicurezza.md)
