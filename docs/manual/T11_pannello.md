← [Indice](MAIN.md) | [← Utenti e ruoli](T10_utenti_e_ruoli.md) | [Il pannello dal cloud →](T12_cloud.md)

---

# T11 — Il pannello: abbinamento, deploy, e chi comanda

> **Parte II — Tutorial.** Il progetto lascia l'IDE e va su un pannello: l'abbinamento col codice, il deploy, e
> sul pannello l'operatore che entra, cambia la password e avvia la pompa. Eseguito il 03-11-2026 con ClearHMI 2.24.1 (più
> le correzioni di quel giorno), contro un runtime di prova sullo stesso PC che fa da pannello.

---

## Il pannello

Un pannello è un runtime ClearHMI con lo schermo davanti: un TC620, un WP630, un PC in reparto. Si installa col container
([02 — Quick Start](02_quickstart.md)): appena acceso **non ha utenti**, non lascia entrare nessuno, e stampa un
**codice di abbinamento** sul suo schermo e nel log:

```text
pannello in attesa di abbinamento: nessun utente, non entra nessuno.
Codice di abbinamento: X8TX-NMBV-EPKC-7BSH — inseriscilo nell'IDE («Connetti») o nella pagina di questo pannello
per creare l'amministratore
```

Nel tutorial il pannello è un runtime avviato sullo stesso PC, con il viewer sulla **7643** e la gestione sulla
**7644** (un pannello vero usa 7443 e 7444). Legge il PLC del laboratorio da sé, come farebbe in reparto.

## 1. L'abbinamento

**Istanza → Device → Connessione**:

1. **URL del runtime**: `http://127.0.0.1:7644` — la porta di **gestione**, non quella del viewer. Su un pannello
   vero è `https://<indirizzo>:7444`, e **Accetta cert TLS ↗** apre la pagina per fidarsi del suo certificato.
2. **Connetti**: l'IDE riconosce un pannello nuovo e chiede il **codice di abbinamento**.
3. Scegli **utente e password dell'amministratore del pannello** (qui `admin`) e scrivi il codice.

![Il pannello nuovo: codice di abbinamento e amministratore](screenshots/tutorial/T11-01-abbinamento.png)

**Connetti** di nuovo: «abbinato: «admin» è il suo amministratore», e il pallino diventa **Connesso**.

L'amministratore dell'abbinamento è un **utente del dispositivo**: resta sul pannello qualunque progetto ci arrivi.
Gli utenti del progetto ([T10](T10_utenti_e_ruoli.md)) gli si affiancano.

## 2. Il deploy

Sotto, **Deploy progetto**: **Sostituisci anche gli utenti** è acceso (gli utenti del progetto vanno sul pannello),
poi **Deploy progetto attivo ▸**.

```text
✓ Esportato (33.1 KB)
Utenti: verranno sostituiti con quelli del progetto (visitatore, operatore).
✓ Caricato come "impianto-lab"
✓ "impianto-lab" attivo sul runtime
✓ Il dispositivo richiede il login.
🚀 Deploy completato!
```

![Il deploy completato](screenshots/tutorial/T11-02-deploy.png)

Il progetto viaggia intero: pagine, cornice, variabili, sorgenti, allarmi, storico, lingue, utenti e i certificati
OPC UA di cui si fida. Il pannello si collega da sé al PLC e al broker.

## 3. Sul pannello

Il viewer (`http://127.0.0.1:7643`, sul pannello vero lo schermo stesso) mostra la pagina a chiunque sia nella rete
del pannello, in sola lettura, con i valori veri. Da fuori la rete del pannello chiede prima il login, e fa entrare
solo un utente con «Accesso remoto» ([09](09_auth_rbac.md) §3):

![Il pannello: la pagina Impianto con i dati del PLC](screenshots/tutorial/T11-03-pannello.png)

Premendo **Marcia / Arresto** senza essere entrati, il pannello chiede di entrare. Con `operatore` / `operatore1`:

1. il pannello chiede di **cambiare la password** (la casella del [T10](T10_utenti_e_ruoli.md)), e finché non la
   cambia l'operatore vede ma non comanda;
2. nuova password, **Change password**;
3. **Marcia / Arresto**: la conferma («Confirm the command? Value to be written: true»), **OK**, e la pompa parte.

![Il cambio password obbligatorio al primo accesso](screenshots/tutorial/T11-04-cambio-password.png)

Con `visitatore` (Viewer) lo stesso bottone non comanda: il pannello chiede di entrare con un utente che ne abbia il
permesso, e la pompa resta com'è. Il setpoint della soglia, nella finestra **Parametri…**, lo cambia solo un
Supervisor o l'amministratore.

---

## 4. Il viewer sul telefono (dal 10-12-2026)

Il viewer web si apre anche da un telefono. Sotto **600 px** di larghezza la pagina dell'integratore non si ridispone:
il viewer le mette intorno una **cornice dell'operatore**.

- **Testata** di 56 px: impianto, «Pagina n di N» (un tocco apre l'elenco delle pagine), il **chip del collegamento**
  e la campanella con il numero degli allarmi da riconoscere.
- **Palco**: la pagina in scala. **Adatta** la mostra tutta in larghezza, **100 %** con i pixel veri. Due dita
  ingrandiscono da 50 a 400 %, il doppio tocco ingrandisce 2× sul punto. Il palco **non manda mai un comando**: un tocco,
  anche tenuto, su un comando disegnato (un pulsante, un setpoint, un selettore) apre il suo foglio di conferma quando il dito si alza, lo stesso di
  «In questa pagina». Uno scorrimento o due dita non aprono niente.
- **In questa pagina**: i valori e i comandi degli oggetti della pagina che hanno un tag. Un comando apre un foglio con
  lo stato ora e dopo, e parte solo con **Tieni premuto** per 1,5 s. Se il dito esce dal pulsante, o la connessione
  cade, non parte niente. Senza il ruolo giusto la riga dice quale ruolo serve.
- **Sezioni**: Pagine, Allarmi (con «Riconosci» su ogni riga), Trend (i tag degli oggetti trend del progetto, su 1 h,
  8 h, 24 h o 7 giorni), Altro (lingua, tema, accesso).
- **Collegamento**: dopo 5 s senza dati il chip dice «Ricollego…»; dopo 10 s «Non collegato», con un banner rosso e
  **Riprova ora**; il palco diventa grigio, i valori mostrano «—» con l'ultimo valore e la sua ora, e i comandi si
  spengono. Al ritorno un banner verde resta 3 s.
- Col telefono **in orizzontale** la pagina riempie lo schermo e la testata è una riga di 32 px. Nella testata,
  «In questa pagina» e la campanella aprono un pannello da destra: i comandi e gli allarmi ci sono anche qui.
- **«⤢ Ruota»**, accanto a «Fit» e «100 %», mette lo schermo intero bloccato in orizzontale. «⤡ In verticale», nella
  testata, lo chiude. Il pulsante c'è solo dove il browser sa bloccare l'orientamento (Chrome su Android); su un
  iPhone non compare, e basta girare il telefono.

**Pagine per telefono.** Nell'editor una pagina col formato **Telefono (390×844)** e la casella **Pagina per telefono**
(Proprietà della pagina → Navigazione) è disegnata per un telefono: sotto 600 px il viewer apre solo quelle pagine,
adattate alla larghezza, e la cornice non c'è.

## Se qualcosa non va

| Sintomo | Cosa guardare |
|---|---|
| «Connetti» non risponde | la porta: la **7444** (gestione), non la 7443; con HTTPS, prima **Accetta cert TLS** |
| Il codice è rifiutato | il codice cambia a ogni riavvio del pannello: rileggilo dal log o dallo schermo |
| Il deploy chiede conferma | sta per sostituire progetti o utenti diversi: leggi cosa e conferma |
| Il deploy chiede cosa fare di un progetto con un altro nome | è un altro impianto, o una copia senza identità: vedi [HOWTO §35](../HOWTO.md#35-una-copia-del-progetto-e-il-pannello) |
| Il pannello non legge il PLC | dal pannello, l'indirizzo del PLC deve essere raggiungibile (`127.0.0.1` vale solo se stanno sulla stessa macchina) |

Le porte, i certificati e cosa passa sulla rete sono nel [18 — Container e comunicazione](18_container_e_comunicazione.md).

---

← [Indice](MAIN.md) | [← Utenti e ruoli](T10_utenti_e_ruoli.md) | [Il pannello dal cloud →](T12_cloud.md)
