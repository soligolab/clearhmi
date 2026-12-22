# Deploy del runtime in container podman su device aarch64

> Percorso per i device **Pixsys OS** (aarch64) dove il runtime deve girare in
> un container podman rootless, invece che come servizio systemd nativo.
>
> **In breve**: `build_container.sh --push` sulla macchina di sviluppo,
> `install-container.sh --pull` sul dispositivo. Il resto di questo documento
> spiega il perché di ogni pezzo — serve quando qualcosa non torna, non per un
> aggiornamento di routine.
>
> Per un device **x86_64** (non aarch64), stesso installer e stessa esperienza, vedi
> `docs/DEPLOY_CONTAINER_X86_64.md`.
>
> **Dal 2026-09-10 (Q53) l'immagine aarch64 è una sola** e vale per qualunque
> dispositivo arm64, Pixsys o no: il binario si cross-compila da x86_64 in un
> container Ubuntu (§«Come nasce il binario»), senza SDK Pixsys e senza QEMU.
> `latest-arm64-generic` è un alias della stessa immagine, per i dispositivi
> installati con quel riferimento.
>
> Non sostituisce il percorso **binario nativo Yocto**
> (`docs/YOCTO_CROSSCOMPILE.md`) — resta preferibile quando si può installare come
> servizio di sistema invece che in container.
>
> **Il container legacy non esiste più.** C'era un secondo percorso — `compose.yaml`,
> `runtime/docker/Dockerfile`, `editor/docker/Dockerfile`,
> `scripts/build-images.sh`, `docs/DEPLOY_PX30.md` — dichiarato storico nel luglio
> 2026 e **cancellato il 2026-09-02**: costruiva un'immagine che non parte
> all'indirizzo che il README pubblicizzava (il `CMD` non passava `--viewer-port`,
> quindi nessuno era in ascolto sulla porta pubblicata), la sua pubblicazione in CI
> era già disattivata, e il servizio che si chiamava `editor` serviva in realtà il
> bundle del **viewer**. Chi arriva qui da un vecchio rimando: quello che funziona è
> questo documento. Il vecchio si recupera dalla history di git.

## Come è fatta l'immagine

`deploy/container/Containerfile.aarch64` **non compila nulla**. Copia dentro il binario
già cross-compilato dall'SDK Pixsys, la SPA e i template. Una build Rust dentro
un'immagine arm64 emulata richiederebbe ore; così dura secondi (a parte
l'`apt-get`, che sotto QEMU resta lento la prima volta).

### Perché `ubuntu:24.04` e non `debian:bookworm-slim`

Non è una preferenza: il binario cross-compilato lo impone. Verificabile con

```bash
readelf -d runtime/target/aarch64-unknown-linux-gnu/release/clearhmi-runtime | grep NEEDED
readelf -V runtime/target/aarch64-unknown-linux-gnu/release/clearhmi-runtime | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1
```

che danno `libpython3.12.so.1.0` e `GLIBC_2.39`. Quindi la base deve avere
**insieme** Python 3.12 e glibc ≥ 2.39:

| Base | glibc | Python | Esito |
|---|---|---|---|
| `debian:bookworm-slim` | 2.36 | 3.11 | ❌ doppiamente incompatibile |
| `debian:trixie-slim` | 2.41 | 3.13 | ❌ manca `libpython3.12` |
| **`ubuntu:24.04`** | **2.39** | **3.12** | ✅ |

Se l'SDK Pixsys passa a un'altra minor di Python, questa scelta va rifatta:
ricontrollare con `readelf -d` e aggiornare base e pacchetto `libpython3.12t64`
nel Containerfile.

### Vincolo sul kernel dell'host

Il binario è marcato `for GNU/Linux 5.15.0` e **i container condividono il
kernel dell'host**: su un BSP con kernel più vecchio non parte, né in container
né nativo. Verificare con `uname -r` prima di iniziare. (Su Pixsys OS 2.0.0-dev
il kernel è 6.12, quindi il vincolo è ampiamente soddisfatto.)

### Differenze rispetto all'immagine legacy

Il Dockerfile legacy ha quattro difetti che questo percorso evita:

| Legacy | Qui |
|---|---|
| compila Rust nell'immagine (ore in emulazione) | binario precompilato, copia |
| builder senza `libpython3-dev` → link pyo3 fallisce | nessuna compilazione |
| `CMD` senza `--viewer-port`/`--www` → viewer mai in ascolto, healthcheck su 7443 sempre rosso | flag completi nel `CMD`, healthcheck su **http** (il runtime parte in HTTP finché non c'è `config/tls.crt`) |
| entrypoint che pretende `HMI_ADMIN_PASSWORD` (precede il no-auth mode) | nessun entrypoint script |
| template non copiati → `GET /api/templates` sempre vuoto | `examples/templates` dentro l'immagine |

Inoltre l'immagine installa **RestrictedPython**: senza, il motore script parte
non sandboxato con un warning all'avvio.

## La procedura in tre fasi

**Compilare** sulla macchina di sviluppo (l'unica con l'SDK) → **pubblicare** sul
registry → **installare** sul dispositivo con un comando. La strada offline con
l'archivio resta, per i dispositivi che il registry non lo vedono.

```
 macchina di sviluppo                 ghcr.io                   dispositivo
 ────────────────────                 ───────                   ───────────
 build_container.sh --push  ────────►  immagine  ────────────►  install-container.sh --pull
   (SDK Yocto + podman)                pubblica                   (nessuna credenziale)
```

## 1. Compilare

Prerequisiti: `podman`, binfmt aarch64 registrato per il solo `apt-get`
dell'immagine finale (`ls /proc/sys/fs/binfmt_misc/qemu-aarch64`), `pnpm` per la
SPA, rete verso Docker Hub (`ubuntu:24.04`), `ports.ubuntu.com` e crates.io.
Nessun SDK: vedi §«Come nasce il binario».

```bash
./scripts/build_container.sh                     # cross-build + immagine + archivio
./scripts/build_container.sh --no-rust           # riusa il binario aarch64 esistente
./scripts/build_container.sh --no-spa            # riusa editor/dist così com'è
./scripts/build_container.sh --no-save --push    # solo pubblicazione, niente archivio
```

L'immagine contiene **tutto ciò che serve**: binario, template e la SPA. Un solo
artefatto, quindi nessun modo di ritrovarsi sul dispositivo una SPA di una
versione diversa dal binario — è già costato una caccia al fantasma quando
viaggiavano separate.

| Artefatto | Quando serve | Dimensione |
|---|---|---|
| immagine sul registry | strada normale (`--push`) | 64,8 MB in totale, ma vedi sotto |
| `dist/clearhmi-runtime-<versione>-aarch64-image.tar.gz` | dispositivi senza rete | ~59 MB |

Lo script rifiuta di procedere se il binario non è ARM aarch64, se richiede una
glibc più nuova della 2.39 dell'immagine o se non linka `libpython3.12`: senza
quei controlli un binario sbagliato finirebbe nell'immagine e l'errore salterebbe
fuori solo al `podman run` sul device.

### Come nasce il binario: cross-build da x86_64 (Q53, 2026-09-10)

`deploy/container/Containerfile.aarch64-cross.builder` ha **due stadi**. Il primo
è un `ubuntu:24.04` **arm64** (emulato con QEMU solo per `apt-get`, pochi minuti,
una volta) con le librerie di sviluppo contro cui il binario linka: `libc6-dev`,
`libpython3.12-dev`, `libsdl2-dev`, `libdrm-dev`, `libfreetype-dev`. Il secondo
è il builder **x86_64** con `crossbuild-essential-arm64` (gcc per aarch64), che
riceve l'intero primo stadio in `/sysroot/aarch64` e lo passa a gcc, clang
(bindgen), pkg-config e pyo3 con `--sysroot`. È lo stesso ruolo del sysroot
dell'SDK Pixsys, ma da Ubuntu, riproducibile su qualunque PC — e la stessa base
dell'immagine finale (glibc 2.39, Python 3.12), quindi combaciano per
costruzione. `build_container.sh` costruisce il builder con `--platform
linux/amd64`, monta il repo in `/src` e lancia `cargo build --release --target
aarch64-unknown-linux-gnu` per `sws-runtime` e, con la cartella del crate come
cwd, per `sws-lvgl-viewer`. Il compilatore gira nativo: il runtime in ~8 minuti
la prima volta, poi incrementale (`target-container-aarch64-cross/`,
`.cargo-container-aarch64-cross/`, in `.gitignore`). Ottimizzato: `[optimized]`
nel registro, non `[unoptimized]`.

Le cose che hanno richiesto una scelta, tutte nel Containerfile con il perché:

- **Perché due stadi e non il multiarch** (`apt-get install libc6-dev:arm64 …`
  nello stesso sistema x86_64, la prima forma): i pacchetti `Multi-Arch: same`
  si installano per due architetture solo alla **stessa versione**, e amd64 e
  arm64 stanno su mirror diversi (archive e ports) che ricevono gli aggiornamenti
  in momenti diversi. Il 2026-09-10 a mezzogiorno `libpython3.12-stdlib` era già
  alla 0.17 su archive e ancora alla 0.16 su ports: «held broken packages». La
  mattina funzionava. Con il sysroot separato nessuna versione deve combaciare.
- **`--platform` esplicito**, nel `FROM` e nello script: il tag locale
  `ubuntu:24.04` cambia architettura a ogni pull (l'immagine finale lo tira per
  arm64), e senza dirlo podman ha costruito il builder sulla base arm64 e apt ha
  chiesto pacchetti amd64 a ports (quattro 404, 2026-09-10).
- **pyo3** in cross vuole il `_sysconfigdata*.py` del target: si dà a pyo3 la
  configurazione scritta (`PYO3_CONFIG_FILE=/opt/pyo3-aarch64.cfg`).
- **bindgen**: `BINDGEN_EXTRA_CLANG_ARGS_aarch64_unknown_linux_gnu` con `--target`
  e `--sysroot`, per-target e non globale perché `lvgl-sys` si compila anche per
  l'host (stessa lezione dell'SDK, 2026-09-03); `OECORE_TARGET_SYSROOT` è il nome
  che il `build.rs` del viewer già conosce dall'SDK.
- **FreeType anche per l'host**: il build script di `lvgl` linka lvgl-sys per
  x86_64 e lvgl-sys linka `-lfreetype`.

**È l'unico percorso, dal 14-09-2026.** Fino a quel giorno ne convivevano altri
due: `build_container.sh --sdk`, che usava l'SDK Yocto Pixsys, e
`build_container_aarch64_generic.sh`, che compilava **dentro** un container arm64
emulato con QEMU. Erano tenuti «finché il cross-build non avrà girato abbastanza
sui dispositivi», ed è la fase due di Q53 ad averli chiusi — vedi
«Perché il percorso QEMU è stato abbandonato» più sotto. Nessuno dei tre «linkava
la libc del dispositivo»: in un container il binario gira contro la glibc
dell'immagine, e del pannello conta solo il kernel.

### L'ordine dei layer non è estetico

| Layer | Dimensione | Cambia |
|---|---|---|
| base `ubuntu:24.04` | 103 MB | mai |
| apt + python + RestrictedPython | 59 MB | quasi mai |
| **binario** | 35 MB (14,3 compressi) | a ogni modifica Rust |
| **SPA** | 0,4 MB | a ogni modifica frontend |

Dal 27-11-2026 i primi due layer sono l'**immagine base** `clearhmi-base`, fissata al digest in
`deploy/container/BASE`: il Containerfile del runtime non ha più `apt-get` e comincia con `FROM ${BASE}`. Prima la
cache del layer `apt` stava solo sulla macchina di build, e una build da un'altra macchina faceva riscaricare il
sistema a tutti i pannelli. Come si cambia la base: `docs/HOWTO.md` §36.

Un layer che cambia invalida tutti quelli **sotto** di sé, e col registry si
trasferisce solo ciò che è cambiato. Da qui due regole già pagate a caro prezzo:
la SPA sta **dopo** il binario (invertirli farebbe ritrasferire 14 MB per un
ritocco al frontend) e le `LABEL` stanno **in fondo** — messe dopo il `FROM`
invalidano il layer `apt`, che sotto emulazione QEMU si ricostruisce in 15
minuti contro i 2,7 secondi di una build con la cache calda. Misurato, non
supposto.

### Perché il percorso QEMU è stato abbandonato

Rimosso il 14-09-2026 con la fase due di Q53, insieme a `--sdk`. Il referto resta
qui perché il motivo non è ovvio e qualcuno, prima o poi, riproverà la stessa
strada.

Compilare **dentro** un container arm64 emulato è attraente sulla carta: niente
cross-compilazione, niente sysroot, l'ambiente di build è l'ambiente di
esecuzione. In pratica due cose lo rendevano inservibile.

1. **Durata**: ~51 minuti, contro i minuti del cross-build, perché sotto
   emulazione gira *tutta* la compilazione e non il solo layer `apt`.
2. **`cc` andava in SIGSEGV compilando `aws-lc-sys`** (dietro `rustls`, via
   `reqwest`): la sua assembly ARM scritta a mano per NEON+SHA3 fa crashare
   l'assemblatore in emulazione — limite noto di QEMU con certe estensioni
   crypto ARM, non un bug del codice ClearHMI. Il ripiego era `AWS_LC_SYS_NO_ASM=1`
   con builder CMake, che però accetta `NO_ASM` **solo a `opt-level` esattamente
   0** (verificato leggendo `builder/cmake_builder.rs` di aws-lc-sys, non
   assunto). Risultato: il binario `-arm64-generic` pubblicato fino alla 2.7.1
   era **non ottimizzato**, e nessuno lo sapeva guardando il nome del tag.

Chiedeva anche `sudo` (su podman rootless l'emulazione QEMU non attraversa la
user namespace: l'exec del binario arm64 fallisce con «Exec format error» anche
a binfmt registrato correttamente), e da lì tutto un giro di `chown` di ritorno
sui bind mount. Quel `sudo` è la ragione per cui `build_containers_all.sh` ha
ancora oggi la protezione contro l'essere lanciato da root.

**Il nome sopravvive come alias.** `build_container.sh --push` pubblica sempre
anche `<versione>-arm64-generic` e `latest-arm64-generic`, che puntano alla
**stessa** immagine cross-compilata: i dispositivi installati con quel
riferimento continuano ad aggiornarsi. L'alias cade quando nessun dispositivo lo
usa più — e per saperlo servono i pull del registry, non un'ipotesi.

### Costruire tutte le immagini in un colpo solo

`scripts/build_containers_all.sh` richiama in sequenza `build_container.sh`
(aarch64, cross-build) e `build_container_x86_64.sh`, inoltrando a ciascuno gli
stessi argomenti (`--push`, `--no-rust`, `--no-spa`, `--registry`, `--out`).

```bash
./scripts/build_containers_all.sh                # aarch64 + x86_64
./scripts/build_containers_all.sh --push         # ...e pubblica
```

`--sdk`, `--require-sdk` e `--with-generic` sono state rimosse il 14-09-2026: chi
le passa non riceve un «flag non riconosciuta» ma un messaggio che dice cosa è
successo e cosa usare al suo posto.

Ogni script (compreso questo) accetta anche `-h`/`--help` per un riepilogo
rapido delle flag senza dover aprire il file.

## 2. Pubblicare

Serve una volta sola: un token GitHub e il login sulla macchina di sviluppo.

**Token**: `github.com` → Settings → Developer settings → Personal access tokens
→ **Tokens (classic)** → *Generate new token (classic)*, scope **`write:packages`**
(spuntandolo arriva anche `read:packages`; `repo` solo se il repository è
privato). Scadenza a termine, non "No expiration". I token *fine-grained* hanno
un supporto disomogeneo per i package: per GHCR usare i classic.

**Login** (una volta, sulla macchina che pubblica):

```bash
podman login ghcr.io -u <utente-github>
# incolla il token alla richiesta Password: — MAI in --password, che lo
# lascerebbe nella history della shell e nell'output di ps
```

**Pubblicazione**:

```bash
./scripts/build_container.sh --push
```

Due tag per la stessa immagine:

| Tag | A cosa serve |
|---|---|
| `ghcr.io/soligolab/clearhmi-runtime:<versione>-arm64` | mobile: è quello che i dispositivi seguono |
| `ghcr.io/soligolab/clearhmi-runtime:<sha>-arm64` | immutabile: dice da quale commit nasce |

Il suffisso `-arm64` è deliberato: l'immagine **non** è una manifest list
multi-arch, e un tag nudo farebbe fallire un pull su x86 con un `no matching
manifest` incomprensibile invece di dire che quell'immagine è solo per arm64.

Lo script si rifiuta di pubblicare **con l'albero di lavoro sporco** o senza
login, e controlla entrambe le cose *prima* della cross-compilazione: scoprire
dopo minuti di build che manca il login è tempo buttato. La ragione della prima
guardia: il tag di provenienza indicherebbe un commit che non contiene ciò che
stai pubblicando, e fra sei mesi «cosa c'è sul dispositivo» non avrebbe risposta.

### Rendere pubblico il package (solo la prima volta)

I package su GHCR nascono **privati**, e un package privato costringerebbe a
mettere un token anche sui dispositivi. Da rendere pubblico a mano:

`https://github.com/users/soligolab/packages/container/sws-runtime/settings` →
Danger Zone → *Change visibility* → **Public** (chiede di riscrivere
`clearhmi-runtime` per conferma).

> Il percorso `github.com/orgs/soligolab/...` dà 404: `soligolab` è un account
> utente, non un'organizzazione.

**Come si verifica che sia davvero pubblico.** Non con un `curl` nudo: GHCR
pretende un bearer token anche per le immagini pubbliche, quindi risponde `401`
in ogni caso e quel `401` **non dimostra niente**. La verifica giusta, da
eseguire dal dispositivo:

```bash
TOK=$(curl -s "https://ghcr.io/token?scope=repository:soligolab/sws-runtime:pull&service=ghcr.io" \
      | sed -n 's/.*"token":"\([^"]*\)".*/\1/p')
curl -s -o /dev/null -w "%{http_code}\n" -H "Authorization: Bearer $TOK" \
     https://ghcr.io/v2/soligolab/sws-runtime/manifests/latest-arm64   # 200 = pubblico
```

## 3. Installare sul dispositivo

```bash
scp deploy/container/install-container.sh \
    deploy/container/clearhmi-runtime.container \
    deploy/container/clearhmi-lvgl-viewer.container  user@<device>:/tmp/
ssh user@<device> 'cd /tmp && ./install-container.sh --pull'
```

Nessuna credenziale sul dispositivo: l'immagine è pubblica. **Verificato**: il
dispositivo di prova non è loggato su `ghcr.io` (`podman login --get-login`
risponde *not logged into*) e scarica lo stesso.

Un **aggiornamento** successivo è lo stesso comando: base e apt sono già lì,
quindi si trasferisce solo il layer cambiato.

```bash
ssh user@<device> 'cd /tmp && ./install-container.sh --pull'                    # ultima versione
ssh user@<device> 'cd /tmp && ./install-container.sh --pull <registry>:<sha>-arm64'  # versione precisa
```

L'installer gira **come utente normale, senza sudo** (podman rootless) ed è
idempotente: prepara le directory dati, procura l'immagine, verifica che
contenga la SPA, installa l'unit quadlet, abilita il linger e attende `/health`.
I dati esistenti non si toccano; il container precedente **va** rimosso, perché
continuerebbe a usare l'immagine vecchia anche dopo aver scaricato la nuova
sullo stesso tag.

Il pull avviene **prima** di fermare il servizio: se la rete non c'è, il
dispositivo resta esattamente com'era invece di restare senza runtime.

### Ripiego offline

Per un dispositivo che il registry non lo raggiunge, l'immagine viaggia come
archivio: la SPA è dentro, ma accanto vanno comunque i file di
`deploy/container/` che l'installer legge dalla propria directory.

```bash
./scripts/build_container.sh                    # produce dist/…-aarch64-image.tar.gz
scp dist/clearhmi-runtime-<versione>-aarch64-image.tar.gz \
    deploy/container/install-container.sh \
    deploy/container/clearhmi-runtime.container \
    deploy/container/clearhmi-lvgl-viewer.container  user@<device>:/tmp/
ssh user@<device> 'cd /tmp && ./install-container.sh --image clearhmi-runtime-<versione>-aarch64-image.tar.gz'
```

### Aggiornare il dispositivo automaticamente: perché non lo facciamo

`podman auto-update` funzionerebbe: basterebbe
`Label=io.containers.autoupdate=registry` nella unit e
`systemctl --user enable --now podman-auto-update.timer` (Pixsys OS fornisce già
quelle unit, disabilitate). **Scelta esplicita di non attivarlo**: su una
macchina in servizio un riavvio del runtime che nessuno ha chiesto è peggio di
un aggiornamento tardivo, e un push sbagliato arriverebbe sul campo da solo.
Gli aggiornamenti si fanno a comando.

### Dove stanno i dati

Bind mount su un percorso esplicito dell'host, non volumi nominati: i dati
restano visibili e copiabili senza passare da `podman volume inspect`, e `/data`
è la partizione scrivibile sui device Pixsys — stessa collocazione
dell'installazione nativa.

```
/data/user/hmi/projects   progetti (dati utente)
/data/user/hmi/config     certificati TLS, registro progetti
/data/user/hmi/logs       log JSONL rotati
```

Qui ci sono **solo i dati**. La SPA non è più fra questi: dal 2026-07-30 sta
nell'immagine, e la unit non monta più `www` — montare una directory dell'host
sopra `/var/hmi/www` nasconderebbe la SPA dell'immagine, con l'effetto di una
interfaccia vuota e nessun indizio del perché. Una `/data/user/hmi/www` lasciata
da un'installazione precedente è innocua: l'installer la segnala e **non** la
tocca.

Funziona sotto rootless perché il container gira come root e in rootless
l'UID 0 del container è mappato sull'utente dell'host: i file creati risultano
di `user`, proprietario di `/data/user/hmi`. Con podman **rootful** il mapping
sarebbe diverso e i permessi andrebbero rivisti.

`/data/user` è scrivibile dall'utente, `/data` no: da qui la scelta del percorso.

### Aggiornare il frontend

Non esiste più una strada separata: si aggiorna l'immagine, e basta.

```bash
ssh user@<device> 'cd /tmp && ./install-container.sh --pull'
```

Trasferisce il solo layer della SPA (~0,4 MB) e riavvia il container, che
impiega un paio di secondi. Il prezzo rispetto al vecchio `--www-only`, che
scriveva nel bind mount senza riavviare, è quel riavvio; in cambio non esiste
più il modo di avere sul dispositivo una SPA e un binario di versioni diverse.

### Recuperare i progetti da un'installazione pre-2026-07-28

Le versioni precedenti tenevano i dati in volumi nominati
(`sws-projects`, `sws-config`, `sws-logs`) invece che in bind mount. Se dopo un
aggiornamento i progetti sembrano spariti, sono lì:

```bash
./install-container.sh --pull --migrate-volumes
```

**È opt-in di proposito.** Prima la migrazione scattava da sola quando la
cartella di destinazione era vuota — che è esattamente lo stato in cui
`--uninstall --purge` lascia il dispositivo. Risultato visto dal vivo il
2026-07-30: un deploy che doveva essere pulito si è ritrovato in servizio un
progetto di due giorni prima, ripescato dal vecchio volume. Quando i volumi
esistono ancora, l'installer lo dice senza toccarli.

Opzioni:

| Flag | Effetto |
|---|---|
| `--pull [REF]` | scarica dal registry. Senza `REF`: `ghcr.io/soligolab/clearhmi-runtime:latest-<arch>`, con `<arch>` dedotta **qui sul dispositivo** da `uname -m` |
| `--pull-only [REF]` | procura l'immagine ed esce, senza toccare il servizio in esecuzione |
| `--image ARCHIVIO` | carica da archivio: dispositivi senza rete verso il registry |
| `--data DIR` | directory dati alternativa (default `/data/user/hmi`) |
| `--migrate-volumes` | recupera i dati dai volumi nominati pre-2026-07-28 |
| `--bridge` | rete bridge con porte pubblicate, **al prezzo della discovery mDNS** (vedi sotto) |
| `--host-network` | non serve più: `Network=host` è il default. Accettata per compatibilità |
| `--no-autostart` | solo `podman run`, nessuna unit systemd: non riparte dopo il reboot |
| `--uninstall` | rimuove servizio e container, **conserva i dati** |
| `--uninstall --purge` | rimuove anche i dati, quindi i progetti |
| `--www`, `--www-only` | dismesse: falliscono spiegando che la SPA è nell'immagine |

Senza né `--pull` né `--image` l'installer riusa l'immagine già presente sul
dispositivo: utile per riscrivere la unit (per esempio passando a `--bridge`)
senza ritrasferire niente.

### Dall'IDE, senza toccare il terminale

Configurazione → Istanza → Device → **Installazione** → *Container (Podman)*
fa le stesse cose via SSH. La sorgente si sceglie lì:

- **Registry** (default): sul dispositivo arrivano solo l'installer e la unit
  (pochi kB) e il resto lo scarica lui. Il campo *Riferimento immagine* è
  facoltativo — vuoto significa `latest-<arch>`, con l'architettura decisa dal
  dispositivo.
- **Archivio locale**: copia via `scp` un `.tar.gz` da `dist/` (~59 MB). Serve
  dove il registry non si raggiunge.

La spunta **Installazione pulita** aggiunge un `--uninstall --purge` prima
dell'installazione, con conferma. Dal registry l'immagine viene procurata prima
di cancellare (`--pull-only`): se il pull fallisce non si cancella niente e il
dispositivo resta com'è, invece di restare senza dati **e** senza runtime.

### Avvio automatico al boot

Un container rootless **non** riparte dopo un reboot, nemmeno con
`--restart=unless-stopped`: quel flag vale finché il servizio utente di podman è
vivo, e al boot nessuno lo avvia. Servono due cose, che l'installer configura:

1. `loginctl enable-linger <utente>` — senza, i servizi utente muoiono al logout
   e non partono al boot;
2. l'unit **quadlet** `deploy/container/clearhmi-runtime.container`, copiata in
   `~/.config/containers/systemd/`, da cui systemd genera `clearhmi-runtime.service`.

Da lì il container si gestisce come qualunque servizio, sempre senza sudo:

```bash
systemctl --user status  clearhmi-runtime
systemctl --user restart clearhmi-runtime
journalctl --user -u clearhmi-runtime -f
```

Quadlet e non `podman generate systemd`: è il meccanismo supportato da podman
4.4+ e l'unit non va rigenerata quando cambia l'immagine.

### Discovery mDNS: la rete host è il default

Sulla rete rootless di podman (`slirp4netns`) il multicast non esce verso la
LAN, quindi "Cerca runtime" nell'IDE non trova il dispositivo. Per questo
`Network=host` è il **default** dell'installer dal 2026-07-30: chi installa
senza flag ottiene la configurazione che funziona. `--bridge` torna al
comportamento precedente, e l'installer in quel caso lo dice esplicitamente.

Misurato sul dispositivo il 2026-07-30, dallo stesso editor e a pochi minuti di
distanza: in bridge `GET /api/discover` risponde `[]`; in host network
restituisce il runtime con `admin_url http://10.0.1.84:7444`. Un altro
indizio che la rete host è effettiva: l'istanza annunciata passa dall'ID del
container (`e6ddc6b11b87`) all'hostname del dispositivo.

Attenzione a due dettagli emersi provandolo:

- Il runtime annuncia lo **schema** reale (`http` finché non c'è un
  certificato). Le versioni precedenti annunciavano sempre `https`, quindi anche
  quando la discovery funzionava l'URL offerto non rispondeva.
- Lo stesso runtime compare **due volte** in `/api/discover`. La causa non è
  "un'entry per indirizzo" come si era annotato: misurato il 2026-07-30, le due
  voci portano lo **stesso** indirizzo. È `browse_mdns_blocking`
  (`hmi-web/src/discover.rs`) che accumula una voce per ogni evento
  `ServiceResolved` senza deduplicare per `fullname`, e mDNS ne emette più di
  uno. Difetto solo cosmetico, non ancora corretto.

## 4. Modalità LVGL (companion opzionale, non un'immagine diversa)

`clearhmi-lvgl-viewer` (motore di rendering LVGL, `docs/adr/0002-lvgl-rendering-engine.md`) non è un
prodotto separato: con `scripts/build_container.sh --with-lvgl`, la **stessa** immagine
`clearhmi-runtime` contiene anche il binario `clearhmi-lvgl-viewer` in `/usr/local/bin/`, senza toccare
l'`ENTRYPOINT` di default (resta `clearhmi-runtime`) né il comportamento di chi non usa il flag. Chi
vuole anche un display LVGL locale lancia un **secondo** container dalla stessa immagine con
l'entrypoint alternativo, puntato al primo container via rete host o indirizzo del device:

```bash
podman run -d --name clearhmi-lvgl-viewer \
  --userns=keep-id \
  -v /run/user/1000:/run/user/1000 \
  -e XDG_RUNTIME_DIR=/run/user/1000 \
  -e WAYLAND_DISPLAY=wayland-1 \
  -e SDL_VIDEODRIVER=wayland \
  --entrypoint clearhmi-lvgl-viewer \
  localhost/sws-runtime:<versione>-arm64 \
  --base-url https://127.0.0.1:7443 --page "<pagina iniziale>"
```

**`--userns=keep-id` non è opzionale**: senza, il socket Wayland dell'host (proprietario
`user`/uid reale del device) risulta "Permission denied" dentro il container, perché rootless
podman per default rimappa gli UID in un namespace separato — verificato di persona il 2026-08-09
su un TC620 reale (`tc620-a-p3-c6-0a1b2c.local`), non assunto dalla documentazione podman. Con
`--userns=keep-id` l'UID del processo dentro il container combacia con quello host, il socket
diventa visibile e scrivibile.

**`WAYLAND_DISPLAY` non è sempre `wayland-0`**: sul device di verifica il socket reale era
`/run/user/1000/wayland-1` — controllare con `ls /run/user/1000/wayland-*` prima di lanciare,
non dare per scontato il nome (anche `deploy/yocto/clearhmi-kiosk.service`, mai verificato su hardware
reale finché non cross-compila, ha lo stesso `wayland-0` non confermato).

**Cosa è stato verificato e cosa no** (2026-08-09): confermato che un container rootless con
`--userns=keep-id` vede e può aprire il socket Wayland reale del device — provato con l'immagine
`clearhmi-runtime` esistente (nessun binario LVGL coinvolto, solo la meccanica di accesso al socket).
Restava non verificato il rendering LVGL vero, perché nessuna macchina disponibile allora aveva
l'SDK Yocto Pixsys.

> **Aggiornamento 2026-08-24 — il binario aarch64 ora esiste.** Su una macchina con l'SDK la
> cross-compilazione riesce: `clearhmi-lvgl-viewer` 8,1 MB, ELF aarch64, che linka `libSDL2-2.0.so.0` e
> `libdrm.so.2` — entrambe presenti nel rootfs dei pannelli WP/TC. È stata la **prima** volta che il
> crate veniva cross-compilato, e sono serviti due fix (vedi `docs/YOCTO_CROSSCOMPILE.md` §1):
> gli header libdrm vanno presi dal sysroot del target e non dall'host, e la compilazione **host**
> di `lvgl-sys` — che esiste perché `lvgl` lo dichiara fra le sue `[build-dependencies]` — va
> forzata su `HOST_CC=gcc`, altrimenti eredita il `CC` cross dell'SDK e muore su `-m64`.
>
> L'avvertenza «SDL2 nel sysroot Pixsys non è verificato», che script e documenti si portavano
> dietro dalla nascita del crate, è **chiusa**: header, `.so` e `sdl2.pc` ci sono, e con essi
> libdrm. Da qui il viewer LVGL è incluso **per default** in tutte le immagini.

## Verifica

Esito misurato sul device il 2026-07-28 (Pixsys OS 2.0.0-dev, kernel 6.12.19,
podman 5.0.2-dev rootless):

| Verifica | Esito |
|---|---|
| `podman ps` → `healthy` | ok |
| `podman stop` | **1,3 s**, exit code 0 — prima 10 s e SIGKILL |
| deploy dall'IDE su `:7444` | ok — export, pulizia, upload, attivazione |
| connect su `:7443` (viewer) | rifiutato con il messaggio che indica la porta admin |
| progetto dopo reinstall dell'immagine | conservato (volumi nominati) |
| log in `/var/hmi/logs` nel volume | ok — `runtime-2026-07-28.jsonl` |
| unit systemd utente | `active`, `NRestarts=0` |
| discovery mDNS da altra macchina della LAN | ok in rete host, `[]` in bridge |

Aggiunte il **2026-07-30**, sullo stesso dispositivo (WP620, `10.0.1.84`):

| Verifica | Esito |
|---|---|
| immagine sul dispositivo = immagine costruita | stesso ID, da `main` con albero pulito verificato prima e dopo |
| deploy pulito (`--uninstall --purge` + install) | ok, ma **ripescava i dati dai volumi nominati** — corretto con `--migrate-volumes` |
| `--bridge` → `GET /api/discover` dall'editor | `[]` (nessun rilevamento) |
| default host network → `GET /api/discover` | trova il runtime, `admin_url http://10.0.1.84:7444` |
| `healthy` in rete host | ok, ~1 s dopo l'avvio |
| avvio al boot dopo un riavvio reale | ok (2026-07-29, container già `healthy` a 1h07 di uptime) |

Procedura dal registry, provata la sera del **2026-07-30** sullo stesso device:

| Verifica | Esito |
|---|---|
| `--push` con albero sporco | **rifiutato**, nessuna pubblicazione |
| pull con ogni immagine locale cancellata (`podman rmi -f` + `image prune -af`) | scarica davvero, 1 min 05 s per l'installazione completa |
| **credenziali sul dispositivo** | nessuna: `podman login --get-login ghcr.io` → *not logged into*, e il pull riesce lo stesso |
| SPA servita dall'immagine | mount solo `projects`/`logs`/`config`, bundle nuovo servito su `:7444` |
| progetto e storico dopo l'aggiornamento | `Test034` intatto, `historian: swapped to project SQLite samples=386` |
| `healthy` dopo il pull | 13 s |
| discovery dall'editor del dev server | trova il runtime (due voci: difetto cosmetico noto) |
| ripiego offline `--image` | ok, stessa installazione dall'archivio |
| `--www` / `--www-only` | falliscono con il messaggio che rimanda a `--pull` |
| `--pull` insieme a `--image` | rifiutato |
| `--host-network` (compatibilità) | accettata, nessun errore |

Non provato di proposito: `--uninstall --purge` seguito da installazione, che
sarebbe la prova diretta della correzione sui volumi. Il dispositivo aveva sopra
il progetto di prova del maintainer e distruggerlo per un test non valeva il
prezzo; i volumi nominati su quel device non esistono più, quindi la trappola lì
non è nemmeno riproducibile. Da rifare sul prossimo dispositivo che debba essere
azzerato davvero.


```bash
podman ps                    # STATUS deve diventare "healthy" entro ~20 s
podman logs clearhmi-runtime      # nessun errore di init Python; controllare
                             # se compare il warning RestrictedPython
curl -fs http://localhost:7443/health
curl -fs http://localhost:7444/health
```

Poi dal browser: `http://<device>:7443` (viewer) e `http://<device>:7444` (IDE).
Un runtime appena installato non ha progetti: si carica dall'editor con
Configurazione → Istanza → Device → Connessione → Connetti su `http://<device>:7444` → Deploy. Nota la
porta: le route di lifecycle progetto esistono **solo** sulla 7444, e `http`,
non `https`, finché non si genera un certificato.

Per verificare la persistenza: `podman restart clearhmi-runtime` e ricontrollare che
il progetto ci sia ancora.

## Nota: `/` sulla porta admin risponde 404 (ma funziona)

`curl http://<device>:7444/` restituisce **404 con il corpo di
`index-admin.html`**: è il comportamento di `ServeDir::not_found_service` di
tower-http, che serve il file di fallback conservando lo status. Il browser
rende il body e l'IDE si carica regolarmente — non è un problema del container,
si riproduce identico sull'editor di sviluppo. Va saputo perché rende inutile
`curl -f` come test di vivacità dell'IDE: usare `/health`, che risponde 200 su
entrambe le porte. Effetto collaterale minore: il service worker cacha solo le
risposte 200, quindi `/` non entra nella cache offline.

## Limiti noti

- **Modbus RTU**: la seriale non è passata al container. Serve
  `--device /dev/ttyUSB0` (l'utente del device è già nel gruppo `dialout`).
- **mDNS**: funziona in rete host, che è il default (vedi sopra). Con `--bridge`
  il multicast non esce e il dispositivo non viene rilevato.
- **TLS**: il runtime parte in HTTP. Si abilita da Configurazione → Istanza → Device → Stato →
  Certificato TLS; il certificato finisce in `/data/user/hmi/config` e
  sopravvive al riavvio e alla sostituzione del container.
- L'immagine gira come **root nel container** (che sotto rootless è comunque un
  utente non privilegiato sull'host), coerente con `User=root` dell'unit
  systemd nativa. Da stringere quando il PoC diventa prodotto.
