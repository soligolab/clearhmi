# Informativa sul trattamento dei dati personali — servizio SWS in cloud

Versione del 22 dicembre 2026

Questa informativa spiega come trattiamo i dati personali di chi visita il sito **sws.soligo.net** (pagina iniziale,
pagina di accesso, manuale), di chi ci scrive, e di chi si registra e usa il servizio SWS, ai sensi dell'art. 13 del
Regolamento (UE) 2016/679 («**GDPR**»). Il servizio è in fase di sviluppo ed è offerto gratis a scopo di test (vedi
le condizioni d'uso): questo non cambia i tuoi diritti sui dati.

## 1. Titolare del trattamento

**Mauro Soligo**, Via Molino Nuovo 31A, 35012 Camposampiero (PD), Italia, che pubblica SWS con il nome «**Soligonet**» («Soligonet», «noi»).
Contatto per la privacy e per esercitare i diritti: **privacy@clearhmi.com**.

Non abbiamo nominato un Responsabile della protezione dei dati (RPD/DPO), perché la nostra attività non rientra nei
casi in cui è obbligatorio (art. 37 GDPR).

## 2. Quali dati trattiamo

**Dati di chi visita il sito**

- i **registri tecnici** del server (data e ora, indirizzo richiesto, esito, indirizzo IP da cui arriva la
  richiesta), per ogni visita, anche senza un account;
- le scelte che il browser ricorda, descritte al punto 9.

**Dati di chi ci scrive**

Se ci scrivi (a info@clearhmi.com o a privacy@clearhmi.com, anche con i pulsanti «Avvisami» e «Contattaci» della pagina
iniziale) trattiamo il tuo indirizzo e-mail, il nome se lo scrivi, e il testo del messaggio.

**Dati dell'account**

- l'indirizzo **e-mail**, che è anche il nome con cui si accede;
- la **password**, che non conserviamo mai in chiaro ma solo come impronta (algoritmo Argon2);
- lo **spazio di lavoro personale** creato alla conferma (il suo nome è il tuo indirizzo e-mail) e il ruolo che vi hai;
- la data di registrazione e dell'ultimo accesso; la versione delle condizioni d'uso che hai accettato e quando; la
  data dell'eventuale avviso di inattività e della chiusura dell'account;
- le **chiavi dei fornitori di IA** che salvi, cifrate (AES-256-GCM): di ogni chiave si vedono solo le ultime 4
  cifre. Con le chiavi, il modello e il fornitore che preferisci;
- se attivi la **verifica in due passaggi**: il segreto che genera i codici, cifrato; l'impronta dei 10 codici di
  recupero, mai il codice in chiaro; il periodo dell'ultimo codice usato, perché lo stesso codice non valga due volte;
- le **preferenze dell'IDE** (per esempio tema, lingua, scorciatoie, ordine dei progetti), salvate con l'account;
- i **pannelli che colleghi**: l'identificativo dell'hardware (numero di serie, indirizzo MAC o un numero casuale
  del pannello), il nome, la data dell'abbinamento e dell'ultimo collegamento;
- la data dell'ultima apertura di ogni progetto.

**Dati di accesso e sicurezza**

- i **codici di verifica** e i **PIN** inviati via e-mail: restano solo in memoria e valgono 10 minuti;
- le **sessioni**: un gettone casuale, la sua scadenza (8 ore, o 30 giorni con «ricordami») e il momento dell'ultimo uso;
- il **registro delle attività** (chi ha fatto cosa e quando: registrazione, accessi riusciti e falliti, creazione e
  cancellazione di progetti, operazioni di amministrazione): serve a ricostruire gli eventi e a dimostrare chi ha fatto
  cosa;
- i **registri tecnici** del server: data e ora, indirizzo richiesto, esito e indirizzo IP da cui arriva la richiesta;
  nelle righe di registrazione e di accesso compare anche l'indirizzo e-mail. Servono al funzionamento e alla
  sicurezza.

**Dati nei progetti**

I progetti possono contenere dati personali messi dall'utente (destinatari di e-mail, numeri dei reperibili,
identificativi Telegram, utenti dei pannelli). Per questi dati **il titolare è l'utente** e noi li trattiamo per suo
conto, come responsabili: le regole sono al punto 7 delle condizioni d'uso. Questa informativa non li riguarda, se non
per dire chi li riceve (punto 4) e dove sono conservati (punto 6).

Non raccogliamo dati da altre fonti, e non chiediamo categorie particolari di dati (art. 9 GDPR).

## 3. Perché li trattiamo, e su quale base

| Finalità | Base giuridica |
|---|---|
| Creare e gestire l'account, farti accedere, erogare il servizio | esecuzione del contratto (art. 6.1.b) |
| Mandarti codici di verifica, PIN e comunicazioni sul servizio (manutenzioni, modifiche delle condizioni, avviso di inattività) | esecuzione del contratto (art. 6.1.b) |
| Ricevere e gestire le tue segnalazioni di difetti, e risponderti | esecuzione del contratto (art. 6.1.b) |
| Rispondere ai messaggi che ci mandi, e avvisarti quando un profilo che hai chiesto con «Avvisami» è disponibile | misure precontrattuali prese su tua richiesta (art. 6.1.b) |
| Proteggere il servizio e il sito: registrare le visite, limitare i tentativi di accesso, ricostruire gli eventi, prevenire abusi | legittimo interesse alla sicurezza del servizio e degli altri utenti (art. 6.1.f) |
| Rispondere alle richieste sui tuoi diritti, rispettare obblighi di legge e richieste delle autorità | obbligo legale (art. 6.1.c) |

**Non** usiamo i dati per pubblicità, non li vendiamo, e non facciamo profilazione né decisioni automatizzate.

Fornire l'indirizzo e-mail e una password è necessario per registrarsi: senza, l'account non si può creare.

## 4. A chi li comunichiamo

I dati sono trattati da noi e da questi fornitori, che agiscono come **responsabili del trattamento** per nostro conto,
con un contratto che li vincola (art. 28 GDPR):

| Fornitore | Cosa fa | Dove |
|---|---|---|
| OVH SAS | ospita il server del servizio | Francia (UE) |
| Infomaniak Network SA | invia le e-mail del servizio (codici, PIN, comunicazioni) e le e-mail dei progetti che non hanno un loro server di posta (per esempio la prova delle notifiche) | Svizzera |

Non ci sono altri fornitori che trattano i dati per nostro conto. Le pagine del sito, manuale compreso, non caricano
niente da altri siti: niente font, script o strumenti di statistica di terzi. Il nome del dominio è gestito da
Cloudflare solo come servizio DNS: il traffico del servizio **non** passa dai suoi server.

I dati possono essere comunicati alle autorità quando la legge lo impone.

**Servizi che attivi tu.** Se nei tuoi progetti configuri servizi di terzi — Twilio (SMS e chiamate), Telegram
(messaggi), il tuo server di posta (SMTP, per le notifiche del progetto), la traduzione automatica con un tuo server
LibreTranslate o con Google Cloud Translation, l'assistente IA (Anthropic, Moonshot/Kimi, Mistral, oppure un modello
su un server scelto dall'utente) e le immagini che genera (OpenAI o Black Forest Labs), i tuoi broker e server — il
servizio manda loro i dati che servono alla funzione che hai scelto. Il rapporto con quei fornitori è tuo, alle loro
condizioni e con le loro informative.

**Traduzione senza un tuo server.** Se non scegli un traduttore, il servizio usa MyMemory. Se scegli LibreTranslate
senza un tuo server, usa l'istanza pubblica libretranslate.com. In questi due casi la richiesta parte dal nostro
server e porta solo i testi da tradurre e le due lingue. A MyMemory non serve un tuo account; a libretranslate.com
mandiamo anche la tua chiave, se l'hai messa. Non mettere dati personali nei testi da tradurre.

All'assistente IA mandiamo, con la tua chiave e solo quando lo usi, le parti del progetto che servono alla richiesta:
escono verso il fornitore che hai scelto. Senza una tua chiave l'assistente non manda niente a nessuno.

Le risposte dei reperibili che Twilio ci richiama (il tasto premuto in una chiamata, l'SMS di conferma) passano dal
nostro server solo per essere inoltrate al tuo pannello: non le conserviamo, e le trattiamo per tuo conto (punto 7
delle condizioni).

**Immagini con un indirizzo esterno.** Se nelle pagine di un progetto metti un'immagine che sta su un altro sito, la
scarica il browser di chi guarda la pagina: quel sito riceve il suo indirizzo IP. Lo decidi tu, nei tuoi progetti.

## 5. Trasferimenti fuori dall'Unione europea

Per il servizio noi non trasferiamo dati fuori dall'UE, con un'eccezione: le e-mail passano da Infomaniak, in Svizzera,
paese per cui la Commissione europea ha adottato una **decisione di adeguatezza** (art. 45 GDPR).

I servizi che attivi tu possono comportare trasferimenti fuori dall'UE: per esempio Twilio, Google, Anthropic e OpenAI
hanno sede negli Stati Uniti (dove si applica l'EU-US Data Privacy Framework alle aziende certificate), Telegram
negli Emirati Arabi Uniti, Moonshot/Kimi in Cina (paesi senza decisione di adeguatezza). Valuta questo aspetto prima di
attivarli.

## 6. Per quanto tempo li conserviamo

| Dati | Per quanto |
|---|---|
| Account e progetti | finché l'account esiste. Se lo chiudi, l'account si disattiva subito e, con i progetti, si cancella 30 giorni dopo; entro quei 30 giorni puoi chiederci di riattivarlo |
| Progetti cancellati | 30 giorni nel cestino, poi si cancellano |
| Registrazioni non confermate | 30 giorni dalla richiesta, poi l'indirizzo si cancella |
| Registrazioni in attesa di approvazione | fino alla nostra decisione. Se la rifiutiamo, l'account e il suo spazio si cancellano subito |
| Account inattivi | dopo **12 mesi** senza accessi ti mandiamo un avviso; se nei **30 giorni** successivi nessuno accede, account e progetti si cancellano |
| E-mail che ci mandi | il tempo che serve a rispondere e a seguire la richiesta. Una richiesta «Avvisami» resta al massimo 12 mesi, poi si cancella |
| Codici di verifica e PIN | 10 minuti, solo in memoria |
| Sessioni | fino alla scadenza (8 ore dall'ultimo uso, o 30 giorni con «ricordami»), o fino all'uscita |
| Registro delle attività | 12 mesi: ogni giorno si tolgono le voci più vecchie |
| Registri tecnici del server, anche delle visite al sito | al massimo 12 mesi |
| Copie di sicurezza | una copia automatica al giorno dei dati degli account e dei progetti, sul server stesso e, cifrata, in una seconda sede in Italia presso il titolare. Ogni copia si conserva 30 giorni. Un dato cancellato resta nelle copie al massimo 30 giorni dall'ultima copia riuscita, poi sparisce |

Possiamo conservare più a lungo solo quello che serve per obblighi di legge o per difendere un diritto in giudizio.

## 7. Come li proteggiamo

- tutte le connessioni sono cifrate (HTTPS/TLS), comprese quelle con i pannelli collegati;
- le password sono conservate solo come impronta Argon2;
- le chiavi dei fornitori di IA e il segreto della verifica in due passaggi sono cifrati; la chiave che li apre non
  entra nelle copie di sicurezza. Dei codici di recupero conserviamo solo l'impronta;
- i tentativi di accesso sono limitati, e una richiesta di PIN non dice se l'indirizzo è registrato;
- ogni spazio di lavoro vede solo i propri progetti, e ogni progetto gira in un contenitore separato;
- il server è in un centro dati dell'Unione europea, con accesso amministrativo riservato;
- la seconda copia di sicurezza è cifrata, e la chiave per aprirla non sta nella copia.

## 8. I tuoi diritti

Puoi chiedere in ogni momento di **accedere** ai tuoi dati, di **correggerli**, di **cancellarli**, di **limitarne** il
trattamento, di **riceverli** in un formato leggibile (portabilità), e di **opporti** ai trattamenti basati sul
legittimo interesse (artt. 15-22 GDPR). Scrivi a **privacy@clearhmi.com**: rispondiamo entro un mese.

Se ritieni che il trattamento violi la legge, puoi presentare un **reclamo al Garante per la protezione dei dati
personali** (www.garanteprivacy.it) o all'autorità del paese dell'UE in cui vivi o lavori.

## 9. Cookie e archiviazione nel browser

Il sito e il servizio **non usano cookie di profilazione né strumenti di statistica**, nostri o di terzi. Nel tuo
browser conservano solo quello che serve a farli funzionare. Niente di questo parte verso altri siti.

**Pagina iniziale.** Se premi IT o EN, la pagina ricorda la lingua scelta (`localStorage`). Guarda anche se nel
browser c'è già una sessione, solo per cambiare il testo del pulsante di accesso. Lo script della pagina non manda
niente al server.

**Manuale.** Le pagine del manuale non scrivono niente nel browser. Leggono solo, se ci sono, le scelte di
visualizzazione salvate dal tema.

**Dopo l'accesso**, in `localStorage`:

- il gettone della sessione, con il tuo indirizzo e-mail, il ruolo e la scadenza, per restare collegato;
- le preferenze dell'interfaccia (tema, lingua, disposizione dei riquadri, scorciatoie). Le principali stanno anche
  sul server con l'account (punto 2);
- se colleghi un pannello dall'IDE, il suo indirizzo e il nome utente con cui vi accedi — mai la password.

E in `sessionStorage`, che il browser svuota quando chiudi la scheda:

- identificativi casuali della scheda, per il blocco di un progetto aperto e per la chat dell'assistente IA;
- il codice di abbinamento di un pannello letto da un QR, solo finché serve;
- un avviso da mostrare una volta dopo l'accesso.

**Quanto restano.** Il gettone resta nel browser finché esci dal servizio o entri di nuovo; dopo la scadenza della
sessione non vale più. Le preferenze e gli indirizzi dei pannelli restano finché li cancelli dalle impostazioni del
browser.

**Schermo di un pannello.** Quando apri lo schermo di un pannello dal servizio, usa anche un cookie tecnico
(`sws_schermo`), valido solo per lo schermo di quel pannello e al massimo per 8 ore, non leggibile dagli script della
pagina, che ti riconosce mentre lo guardi. Se in quello schermo accedi al pannello, il browser conserva anche il
gettone e il nome utente di quel pannello, in `localStorage`, finché ne esci.

Sono tutti strumenti tecnici, necessari al funzionamento. Per questo non serve il consenso e non c'è un banner (Garante
per la protezione dei dati personali, linee guida sui cookie del 10 giugno 2021).

## 10. Modifiche a questa informativa

Se questa informativa cambia, lo diciamo nel servizio e, se il cambiamento è importante, via e-mail. La data
dell'ultimo aggiornamento è in testa.
